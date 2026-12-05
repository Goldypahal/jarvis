//! Durable DAG workflow definitions, runs, and persisted checkpoints (`FR-052`, `FR-053`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// Errors returned during workflow DAG validation.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum WorkflowError {
    #[error("workflow must contain at least one step")]
    EmptySteps,
    #[error("step id cannot be empty")]
    EmptyStepId,
    #[error("duplicate step id: {0}")]
    DuplicateStepId(String),
    #[error("step '{step_id}' depends on missing step '{dependency}'")]
    MissingDependency { step_id: String, dependency: String },
    #[error("workflow DAG contains a cycle")]
    CycleDetected,
}

/// Static definition of a single step inside a workflow DAG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowStep {
    pub id: String,
    pub name: String,
    pub action: String,
    pub params: Value,
    #[serde(default)]
    pub depends_on: Vec<String>,
    pub timeout_secs: Option<u64>,
    #[serde(default)]
    pub requires_approval: bool,
}

/// Versioned workflow DAG definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowDefinition {
    pub id: String,
    pub version: u32,
    pub name: String,
    pub description: String,
    pub steps: Vec<WorkflowStep>,
    pub created_at: String,
}

impl WorkflowDefinition {
    /// Creates a new workflow definition timestamped at the current UTC instant.
    pub fn new(
        id: impl Into<String>,
        version: u32,
        name: impl Into<String>,
        description: impl Into<String>,
        steps: Vec<WorkflowStep>,
    ) -> Self {
        Self {
            id: id.into(),
            version,
            name: name.into(),
            description: description.into(),
            steps,
            created_at: Utc::now().to_rfc3339(),
        }
    }

    /// Validates that steps are non-empty, uniquely identified, reference valid dependencies,
    /// and form an acyclic graph.
    pub fn validate(&self) -> std::result::Result<(), WorkflowError> {
        self.topological_order().map(|_| ())
    }

    /// Computes a deterministic topological execution order via Kahn's algorithm.
    pub fn topological_order(&self) -> std::result::Result<Vec<String>, WorkflowError> {
        if self.steps.is_empty() {
            return Err(WorkflowError::EmptySteps);
        }

        let mut ids = HashSet::with_capacity(self.steps.len());
        for step in &self.steps {
            if step.id.trim().is_empty() {
                return Err(WorkflowError::EmptyStepId);
            }
            if !ids.insert(step.id.as_str()) {
                return Err(WorkflowError::DuplicateStepId(step.id.clone()));
            }
        }

        let mut in_degree: HashMap<&str, usize> = HashMap::with_capacity(self.steps.len());
        let mut dependents: HashMap<&str, Vec<&str>> = HashMap::with_capacity(self.steps.len());
        for step in &self.steps {
            in_degree.insert(step.id.as_str(), 0);
            dependents.insert(step.id.as_str(), Vec::new());
        }

        for step in &self.steps {
            let mut seen_deps = HashSet::new();
            for dep in &step.depends_on {
                if dep == &step.id {
                    return Err(WorkflowError::CycleDetected);
                }
                if !ids.contains(dep.as_str()) {
                    return Err(WorkflowError::MissingDependency {
                        step_id: step.id.clone(),
                        dependency: dep.clone(),
                    });
                }
                if seen_deps.insert(dep.as_str()) {
                    *in_degree.get_mut(step.id.as_str()).unwrap() += 1;
                    dependents
                        .get_mut(dep.as_str())
                        .unwrap()
                        .push(step.id.as_str());
                }
            }
        }

        let mut queue: VecDeque<&str> = self
            .steps
            .iter()
            .filter(|s| in_degree[s.id.as_str()] == 0)
            .map(|s| s.id.as_str())
            .collect();

        let mut order = Vec::with_capacity(self.steps.len());
        while let Some(node) = queue.pop_front() {
            order.push(node.to_string());
            if let Some(children) = dependents.get(node) {
                for &child in children {
                    let deg = in_degree.get_mut(child).unwrap();
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(child);
                    }
                }
            }
        }

        if order.len() != self.steps.len() {
            return Err(WorkflowError::CycleDetected);
        }
        Ok(order)
    }

    /// Returns steps whose dependencies are all in `completed` and that are not yet completed.
    pub fn ready_steps(&self, completed: &HashSet<String>) -> Vec<&WorkflowStep> {
        self.steps
            .iter()
            .filter(|s| {
                !completed.contains(&s.id) && s.depends_on.iter().all(|dep| completed.contains(dep))
            })
            .collect()
    }
}

/// Lifecycle states for a durable `WorkflowRun`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowRunState {
    Queued,
    Running,
    WaitingApproval,
    Completed,
    Failed,
    Cancelled,
    Compensated,
}

impl WorkflowRunState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::WaitingApproval => "waiting_approval",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Compensated => "compensated",
        }
    }

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "queued" => Ok(Self::Queued),
            "running" => Ok(Self::Running),
            "waiting_approval" => Ok(Self::WaitingApproval),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            "compensated" => Ok(Self::Compensated),
            other => anyhow::bail!("unknown workflow run state: {other}"),
        }
    }
}

/// Lifecycle states for an individual `StepRun`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepRunState {
    Pending,
    Running,
    WaitingApproval,
    Completed,
    Failed,
    Skipped,
    Compensated,
}

impl StepRunState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::WaitingApproval => "waiting_approval",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
            Self::Compensated => "compensated",
        }
    }

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "pending" => Ok(Self::Pending),
            "running" => Ok(Self::Running),
            "waiting_approval" => Ok(Self::WaitingApproval),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "skipped" => Ok(Self::Skipped),
            "compensated" => Ok(Self::Compensated),
            other => anyhow::bail!("unknown step run state: {other}"),
        }
    }
}

/// Persisted execution record for one workflow run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowRun {
    pub run_id: String,
    pub workflow_id: String,
    pub workflow_version: u32,
    pub state: WorkflowRunState,
    pub input: Value,
    pub output: Option<Value>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Persisted execution record for one step inside a `WorkflowRun`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepRun {
    pub run_id: String,
    pub step_id: String,
    pub state: StepRunState,
    pub attempt: u32,
    pub idempotency_key: String,
    pub input: Value,
    pub output: Option<Value>,
    pub error: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

/// SQLite-backed durable store for workflow definitions, runs, and step checkpoints.
pub struct WorkflowStore {
    conn: Mutex<Connection>,
}

impl WorkflowStore {
    /// Opens (or creates) a durable workflow database at `path` and initializes tables.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("cannot open workflow db {}", path.display()))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "busy_timeout", 3000)?;
        Self::init_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Creates an in-memory workflow store for unit and integration tests.
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn init_schema(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS workflow_definitions (
                id              TEXT NOT NULL,
                version         INTEGER NOT NULL,
                name            TEXT NOT NULL,
                definition_json TEXT NOT NULL,
                created_at      TEXT NOT NULL,
                PRIMARY KEY (id, version)
            );
            CREATE TABLE IF NOT EXISTS workflow_runs (
                run_id           TEXT PRIMARY KEY,
                workflow_id      TEXT NOT NULL,
                workflow_version INTEGER NOT NULL,
                state            TEXT NOT NULL,
                input_json       TEXT NOT NULL,
                output_json      TEXT,
                error            TEXT,
                created_at       TEXT NOT NULL,
                updated_at       TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS workflow_step_runs (
                run_id          TEXT NOT NULL,
                step_id         TEXT NOT NULL,
                state           TEXT NOT NULL,
                attempt         INTEGER NOT NULL DEFAULT 0,
                idempotency_key TEXT NOT NULL,
                input_json      TEXT NOT NULL,
                output_json     TEXT,
                error           TEXT,
                started_at      TEXT,
                finished_at     TEXT,
                PRIMARY KEY (run_id, step_id)
            );",
        )?;
        Ok(())
    }

    /// Validates and persists a `WorkflowDefinition`.
    pub fn save_definition(&self, def: &WorkflowDefinition) -> Result<()> {
        def.validate()?;
        let json = serde_json::to_string(def)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO workflow_definitions
                (id, version, name, definition_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![def.id, def.version, def.name, json, def.created_at],
        )?;
        Ok(())
    }

    /// Loads a persisted `WorkflowDefinition` by `id` and `version`.
    pub fn get_definition(&self, id: &str, version: u32) -> Result<Option<WorkflowDefinition>> {
        let conn = self.conn.lock().unwrap();
        let row: Option<String> = conn
            .query_row(
                "SELECT definition_json FROM workflow_definitions WHERE id = ?1 AND version = ?2",
                params![id, version],
                |r| r.get(0),
            )
            .optional()?;
        match row {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    /// Atomically creates a `WorkflowRun` and its initial `Pending` `StepRun` records.
    pub fn create_run(
        &self,
        run_id: &str,
        def: &WorkflowDefinition,
        input: Value,
    ) -> Result<WorkflowRun> {
        def.validate()?;
        let now = Utc::now().to_rfc3339();
        let run = WorkflowRun {
            run_id: run_id.to_string(),
            workflow_id: def.id.clone(),
            workflow_version: def.version,
            state: WorkflowRunState::Queued,
            input: input.clone(),
            output: None,
            error: None,
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        let input_json = serde_json::to_string(&input)?;

        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO workflow_runs
                (run_id, workflow_id, workflow_version, state, input_json, output_json, error, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL, ?6, ?7)",
            params![
                run.run_id,
                run.workflow_id,
                run.workflow_version,
                run.state.as_str(),
                input_json,
                run.created_at,
                run.updated_at
            ],
        )?;
        for step in &def.steps {
            let step_input_json = serde_json::to_string(&step.params)?;
            let idempotency_key = format!("{}:{}:0", run.run_id, step.id);
            tx.execute(
                "INSERT INTO workflow_step_runs
                    (run_id, step_id, state, attempt, idempotency_key, input_json, output_json, error, started_at, finished_at)
                 VALUES (?1, ?2, ?3, 0, ?4, ?5, NULL, NULL, NULL, NULL)",
                params![
                    run.run_id,
                    step.id,
                    StepRunState::Pending.as_str(),
                    idempotency_key,
                    step_input_json
                ],
            )?;
        }
        tx.commit()?;
        Ok(run)
    }

    /// Loads a `WorkflowRun` by `run_id`.
    pub fn get_run(&self, run_id: &str) -> Result<Option<WorkflowRun>> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT run_id, workflow_id, workflow_version, state, input_json, output_json, error, created_at, updated_at
                 FROM workflow_runs WHERE run_id = ?1",
                params![run_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, u32>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        (
                            r.get::<_, Option<String>>(5)?,
                            r.get::<_, Option<String>>(6)?,
                            r.get::<_, String>(7)?,
                            r.get::<_, String>(8)?,
                        ),
                    ))
                },
            )
            .optional()?;
        match row {
            Some((
                run_id,
                workflow_id,
                workflow_version,
                state_str,
                input_json,
                (output_json, error, created_at, updated_at),
            )) => Ok(Some(WorkflowRun {
                run_id,
                workflow_id,
                workflow_version,
                state: WorkflowRunState::from_str(&state_str)?,
                input: serde_json::from_str(&input_json)?,
                output: output_json
                    .as_deref()
                    .map(serde_json::from_str)
                    .transpose()?,
                error,
                created_at,
                updated_at,
            })),
            None => Ok(None),
        }
    }

    /// Updates a `WorkflowRun`'s state, optional output, and optional error message.
    pub fn update_run_state(
        &self,
        run_id: &str,
        state: WorkflowRunState,
        output: Option<Value>,
        error: Option<String>,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let output_json = output.as_ref().map(serde_json::to_string).transpose()?;
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "UPDATE workflow_runs
             SET state = ?2, output_json = COALESCE(?3, output_json), error = ?4, updated_at = ?5
             WHERE run_id = ?1",
            params![run_id, state.as_str(), output_json, error, now],
        )?;
        if changed == 0 {
            anyhow::bail!("workflow run not found: {run_id}");
        }
        Ok(())
    }

    /// Lists all `StepRun` records for a given `run_id`.
    pub fn list_step_runs(&self, run_id: &str) -> Result<Vec<StepRun>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT run_id, step_id, state, attempt, idempotency_key, input_json, output_json, error, started_at, finished_at
             FROM workflow_step_runs WHERE run_id = ?1 ORDER BY step_id ASC",
        )?;
        let rows = stmt.query_map(params![run_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, u32>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, Option<String>>(8)?,
                r.get::<_, Option<String>>(9)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (
                run_id,
                step_id,
                state_str,
                attempt,
                idempotency_key,
                input_json,
                output_json,
                error,
                started_at,
                finished_at,
            ) = row?;
            out.push(StepRun {
                run_id,
                step_id,
                state: StepRunState::from_str(&state_str)?,
                attempt,
                idempotency_key,
                input: serde_json::from_str(&input_json)?,
                output: output_json
                    .as_deref()
                    .map(serde_json::from_str)
                    .transpose()?,
                error,
                started_at,
                finished_at,
            });
        }
        Ok(out)
    }

    /// Persists updated state, attempt count, output, or error for a `StepRun`.
    pub fn update_step_run(&self, step: &StepRun) -> Result<()> {
        let input_json = serde_json::to_string(&step.input)?;
        let output_json = step
            .output
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "UPDATE workflow_step_runs
             SET state = ?3,
                 attempt = ?4,
                 idempotency_key = ?5,
                 input_json = ?6,
                 output_json = ?7,
                 error = ?8,
                 started_at = ?9,
                 finished_at = ?10
             WHERE run_id = ?1 AND step_id = ?2",
            params![
                step.run_id,
                step.step_id,
                step.state.as_str(),
                step.attempt,
                step.idempotency_key,
                input_json,
                output_json,
                step.error,
                step.started_at,
                step.finished_at
            ],
        )?;
        if changed == 0 {
            anyhow::bail!("step run not found: {}:{}", step.run_id, step.step_id);
        }
        Ok(())
    }
}
