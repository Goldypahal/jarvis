//! Durable DAG workflow definitions, runs, and persisted checkpoints (`FR-052`, `FR-053`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, Duration as ChronoDuration, Timelike, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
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

/// Retry policy with bounded exponential backoff and deterministic jitter (`FR-054`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
    pub jitter_ms: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 1,
            base_delay_ms: 100,
            max_delay_ms: 5_000,
            jitter_ms: 25,
        }
    }
}

impl RetryPolicy {
    /// Computes bounded exponential backoff in milliseconds for 1-indexed `attempt`.
    pub fn backoff_ms(&self, attempt: u32, seed: &str) -> u64 {
        let exp = attempt.saturating_sub(1).min(16);
        let base = self.base_delay_ms.saturating_mul(1u64 << exp);
        let jitter = if self.jitter_ms == 0 {
            0
        } else {
            let mut hash: u64 = 14695981039346656037;
            for b in seed.as_bytes() {
                hash ^= *b as u64;
                hash = hash.wrapping_mul(1099511628211);
            }
            hash ^= attempt as u64;
            hash % (self.jitter_ms + 1)
        };
        base.saturating_add(jitter).min(self.max_delay_ms)
    }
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
    #[serde(default)]
    pub retry: RetryPolicy,
    #[serde(default)]
    pub compensate_action: Option<String>,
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
    Approved,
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
            Self::Approved => "approved",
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
            "approved" => Ok(Self::Approved),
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
            );
            CREATE TABLE IF NOT EXISTS idempotency_ledger (
                idempotency_key TEXT PRIMARY KEY,
                run_id          TEXT NOT NULL,
                step_id         TEXT NOT NULL,
                output_json     TEXT NOT NULL,
                created_at      TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS webhook_replay_guard (
                webhook_id  TEXT NOT NULL,
                delivery_id TEXT NOT NULL,
                received_ts INTEGER NOT NULL,
                PRIMARY KEY (webhook_id, delivery_id)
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

    /// Looks up a previously committed idempotent step output.
    pub fn get_idempotent_output(&self, idempotency_key: &str) -> Result<Option<Value>> {
        let conn = self.conn.lock().unwrap();
        let row: Option<String> = conn
            .query_row(
                "SELECT output_json FROM idempotency_ledger WHERE idempotency_key = ?1",
                params![idempotency_key],
                |r| r.get(0),
            )
            .optional()?;
        match row {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    /// Atomically records an idempotent step output so retries/resumes never duplicate side effects.
    pub fn record_idempotent_output(
        &self,
        idempotency_key: &str,
        run_id: &str,
        step_id: &str,
        output: &Value,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let output_json = serde_json::to_string(output)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO idempotency_ledger
                (idempotency_key, run_id, step_id, output_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![idempotency_key, run_id, step_id, output_json, now],
        )?;
        Ok(())
    }

    /// Records a webhook delivery ID if unseen; returns `false` if it is a replay.
    pub fn record_webhook_delivery(
        &self,
        webhook_id: &str,
        delivery_id: &str,
        received_ts: i64,
    ) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO webhook_replay_guard (webhook_id, delivery_id, received_ts)
             VALUES (?1, ?2, ?3)",
            params![webhook_id, delivery_id, received_ts],
        )?;
        Ok(inserted > 0)
    }
}

/// Durable workflow execution engine with retry backoff, idempotency, checkpoint resume,
/// and reverse-order compensation (`FR-011`, `FR-054`, `FR-059`, `NFR-007`).
pub struct WorkflowEngine;

impl WorkflowEngine {
    /// Marks an awaiting step as `Approved` so `execute_run` can resume past the gate (`FR-055`).
    pub fn approve_step(store: &WorkflowStore, run_id: &str, step_id: &str) -> Result<()> {
        let mut steps = store.list_step_runs(run_id)?;
        let sr = steps
            .iter_mut()
            .find(|s| s.step_id == step_id)
            .with_context(|| format!("step run not found: {run_id}:{step_id}"))?;
        if sr.state != StepRunState::WaitingApproval {
            anyhow::bail!("step {run_id}:{step_id} is not waiting for approval");
        }
        sr.state = StepRunState::Approved;
        store.update_step_run(sr)?;
        Ok(())
    }

    /// Executes (or resumes) `run_id` according to `def` using `exec_step` and `compensate_step`.
    pub fn execute_run<F, C>(
        store: &WorkflowStore,
        def: &WorkflowDefinition,
        run_id: &str,
        mut exec_step: F,
        mut compensate_step: C,
    ) -> Result<WorkflowRun>
    where
        F: FnMut(&WorkflowStep, u32) -> std::result::Result<Value, String>,
        C: FnMut(&WorkflowStep, Option<&Value>) -> std::result::Result<(), String>,
    {
        let order = def.topological_order()?;
        store.update_run_state(run_id, WorkflowRunState::Running, None, None)?;

        let step_defs: HashMap<&str, &WorkflowStep> =
            def.steps.iter().map(|s| (s.id.as_str(), s)).collect();
        let mut step_runs: HashMap<String, StepRun> = store
            .list_step_runs(run_id)?
            .into_iter()
            .map(|sr| (sr.step_id.clone(), sr))
            .collect();

        let mut completed_order: Vec<String> = Vec::new();
        for step_id in &order {
            if let Some(sr) = step_runs.get(step_id) {
                if sr.state == StepRunState::Completed {
                    completed_order.push(step_id.clone());
                }
            }
        }

        let mut last_output: Option<Value> = None;
        for step_id in &order {
            let step_def = step_defs[step_id.as_str()];
            let sr = step_runs
                .get_mut(step_id)
                .with_context(|| format!("missing step run for {step_id}"))?;

            if sr.state == StepRunState::Completed {
                last_output = sr.output.clone();
                continue;
            }

            if step_def.requires_approval && sr.state != StepRunState::Approved {
                sr.state = StepRunState::WaitingApproval;
                store.update_step_run(sr)?;
                store.update_run_state(run_id, WorkflowRunState::WaitingApproval, None, None)?;
                return store
                    .get_run(run_id)?
                    .with_context(|| format!("missing run {run_id}"));
            }

            if let Some(cached) = store.get_idempotent_output(&sr.idempotency_key)? {
                sr.state = StepRunState::Completed;
                sr.output = Some(cached.clone());
                sr.finished_at = Some(Utc::now().to_rfc3339());
                store.update_step_run(sr)?;
                completed_order.push(step_id.clone());
                last_output = Some(cached);
                continue;
            }

            let max_attempts = step_def.retry.max_attempts.max(1);
            let mut succeeded = false;
            let mut final_err = None;
            sr.started_at = Some(Utc::now().to_rfc3339());

            for attempt in 1..=max_attempts {
                sr.state = StepRunState::Running;
                sr.attempt = attempt;
                store.update_step_run(sr)?;

                match exec_step(step_def, attempt) {
                    Ok(output) => {
                        store.record_idempotent_output(
                            &sr.idempotency_key,
                            run_id,
                            step_id,
                            &output,
                        )?;
                        sr.state = StepRunState::Completed;
                        sr.output = Some(output.clone());
                        sr.error = None;
                        sr.finished_at = Some(Utc::now().to_rfc3339());
                        store.update_step_run(sr)?;
                        completed_order.push(step_id.clone());
                        last_output = Some(output);
                        succeeded = true;
                        break;
                    }
                    Err(err) => {
                        final_err = Some(err.clone());
                        sr.error = Some(err);
                        if attempt < max_attempts {
                            let delay_ms = step_def.retry.backoff_ms(attempt, &sr.idempotency_key);
                            if delay_ms > 0 {
                                std::thread::sleep(std::time::Duration::from_millis(
                                    delay_ms.min(50),
                                ));
                            }
                        }
                    }
                }
            }

            if !succeeded {
                sr.state = StepRunState::Failed;
                sr.finished_at = Some(Utc::now().to_rfc3339());
                store.update_step_run(sr)?;

                let mut any_compensated = false;
                for done_id in completed_order.iter().rev() {
                    let done_def = step_defs[done_id.as_str()];
                    if done_def.compensate_action.is_some() {
                        let done_sr = step_runs.get_mut(done_id).unwrap();
                        compensate_step(done_def, done_sr.output.as_ref()).map_err(|e| {
                            anyhow::anyhow!("compensation failed for {done_id}: {e}")
                        })?;
                        done_sr.state = StepRunState::Compensated;
                        store.update_step_run(done_sr)?;
                        any_compensated = true;
                    }
                }

                let final_state = if any_compensated {
                    WorkflowRunState::Compensated
                } else {
                    WorkflowRunState::Failed
                };
                store.update_run_state(run_id, final_state, None, final_err)?;
                return store
                    .get_run(run_id)?
                    .with_context(|| format!("missing run {run_id}"));
            }
        }

        store.update_run_state(run_id, WorkflowRunState::Completed, last_output, None)?;
        store
            .get_run(run_id)?
            .with_context(|| format!("missing run {run_id}"))
    }

    /// Executes ready DAG steps in bounded parallel batches of size `max_concurrency.max(1)` (`FR-013`, `FR-015`).
    pub fn execute_run_parallel<F, C>(
        store: &WorkflowStore,
        def: &WorkflowDefinition,
        run_id: &str,
        max_concurrency: usize,
        exec_step: F,
        mut compensate_step: C,
    ) -> Result<WorkflowRun>
    where
        F: Fn(&WorkflowStep, u32) -> std::result::Result<Value, String> + Sync,
        C: FnMut(&WorkflowStep, Option<&Value>) -> std::result::Result<(), String>,
    {
        def.validate()?;
        let limit = max_concurrency.max(1);
        store.update_run_state(run_id, WorkflowRunState::Running, None, None)?;

        let step_defs: HashMap<&str, &WorkflowStep> =
            def.steps.iter().map(|s| (s.id.as_str(), s)).collect();
        let mut step_runs: HashMap<String, StepRun> = store
            .list_step_runs(run_id)?
            .into_iter()
            .map(|sr| (sr.step_id.clone(), sr))
            .collect();

        let mut completed: HashSet<String> = HashSet::new();
        let mut completed_order: Vec<String> = Vec::new();
        let mut last_output: Option<Value> = None;

        for (id, sr) in &step_runs {
            if sr.state == StepRunState::Completed {
                completed.insert(id.clone());
                completed_order.push(id.clone());
                last_output = sr.output.clone();
            }
        }

        while completed.len() < def.steps.len() {
            let ready: Vec<&WorkflowStep> = def.ready_steps(&completed);
            if ready.is_empty() {
                anyhow::bail!("workflow stalled with incomplete steps");
            }

            for chunk in ready.chunks(limit) {
                for s in chunk {
                    let sr = step_runs.get_mut(&s.id).unwrap();
                    if s.requires_approval && sr.state != StepRunState::Approved {
                        sr.state = StepRunState::WaitingApproval;
                        store.update_step_run(sr)?;
                        store.update_run_state(
                            run_id,
                            WorkflowRunState::WaitingApproval,
                            None,
                            None,
                        )?;
                        return store
                            .get_run(run_id)?
                            .with_context(|| format!("missing run {run_id}"));
                    }
                }

                let exec_ref = &exec_step;
                let mut batch_results: Vec<(String, std::result::Result<Value, String>, u32)> =
                    Vec::with_capacity(chunk.len());

                std::thread::scope(|scope| {
                    let mut handles = Vec::with_capacity(chunk.len());
                    for &s in chunk {
                        let sr = &step_runs[&s.id];
                        let idem_key = sr.idempotency_key.clone();
                        handles.push(scope.spawn(move || {
                            if let Ok(Some(cached)) = store.get_idempotent_output(&idem_key) {
                                return (s.id.clone(), Ok(cached), sr.attempt.max(1));
                            }
                            let max_attempts = s.retry.max_attempts.max(1);
                            let mut err_last = String::new();
                            for attempt in 1..=max_attempts {
                                match exec_ref(s, attempt) {
                                    Ok(val) => return (s.id.clone(), Ok(val), attempt),
                                    Err(e) => {
                                        err_last = e;
                                        if attempt < max_attempts {
                                            let d = s.retry.backoff_ms(attempt, &idem_key).min(50);
                                            if d > 0 {
                                                std::thread::sleep(
                                                    std::time::Duration::from_millis(d),
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                            (s.id.clone(), Err(err_last), max_attempts)
                        }));
                    }
                    for h in handles {
                        batch_results.push(h.join().unwrap());
                    }
                });

                let mut failed_err: Option<String> = None;
                for (step_id, res, attempts) in batch_results {
                    let sr = step_runs.get_mut(&step_id).unwrap();
                    sr.attempt = attempts;
                    sr.finished_at = Some(Utc::now().to_rfc3339());
                    match res {
                        Ok(val) => {
                            store.record_idempotent_output(
                                &sr.idempotency_key,
                                run_id,
                                &step_id,
                                &val,
                            )?;
                            sr.state = StepRunState::Completed;
                            sr.output = Some(val.clone());
                            sr.error = None;
                            store.update_step_run(sr)?;
                            completed.insert(step_id.clone());
                            completed_order.push(step_id);
                            last_output = Some(val);
                        }
                        Err(e) => {
                            sr.state = StepRunState::Failed;
                            sr.error = Some(e.clone());
                            store.update_step_run(sr)?;
                            if failed_err.is_none() {
                                failed_err = Some(e);
                            }
                        }
                    }
                }

                if let Some(err) = failed_err {
                    let mut any_compensated = false;
                    for done_id in completed_order.iter().rev() {
                        let done_def = step_defs[done_id.as_str()];
                        if done_def.compensate_action.is_some() {
                            let done_sr = step_runs.get_mut(done_id).unwrap();
                            compensate_step(done_def, done_sr.output.as_ref()).map_err(|e| {
                                anyhow::anyhow!("compensation failed for {done_id}: {e}")
                            })?;
                            done_sr.state = StepRunState::Compensated;
                            store.update_step_run(done_sr)?;
                            any_compensated = true;
                        }
                    }
                    let final_state = if any_compensated {
                        WorkflowRunState::Compensated
                    } else {
                        WorkflowRunState::Failed
                    };
                    store.update_run_state(run_id, final_state, None, Some(err))?;
                    return store
                        .get_run(run_id)?
                        .with_context(|| format!("missing run {run_id}"));
                }
            }
        }

        store.update_run_state(run_id, WorkflowRunState::Completed, last_output, None)?;
        store
            .get_run(run_id)?
            .with_context(|| format!("missing run {run_id}"))
    }
}

/// Parsed 5-field cron schedule (`min hour dom month dow`) with DST-safe helpers (`FR-056`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CronSchedule {
    minutes: Vec<u32>,
    hours: Vec<u32>,
    days_of_month: Vec<u32>,
    months: Vec<u32>,
    days_of_week: Vec<u32>,
}

impl CronSchedule {
    /// Parses a standard 5-field cron expression (`*`, `*/n`, `a-b`, `a,b`).
    pub fn parse(expr: &str) -> Result<Self> {
        let parts: Vec<&str> = expr.split_whitespace().collect();
        if parts.len() != 5 {
            anyhow::bail!("cron expression must have 5 fields, got {}", parts.len());
        }
        Ok(Self {
            minutes: Self::parse_field(parts[0], 0, 59)?,
            hours: Self::parse_field(parts[1], 0, 23)?,
            days_of_month: Self::parse_field(parts[2], 1, 31)?,
            months: Self::parse_field(parts[3], 1, 12)?,
            days_of_week: Self::parse_field(parts[4], 0, 6)?,
        })
    }

    fn parse_field(field: &str, min: u32, max: u32) -> Result<Vec<u32>> {
        let mut values = Vec::new();
        for part in field.split(',') {
            if part == "*" {
                values.extend(min..=max);
            } else if let Some(step_str) = part.strip_prefix("*/") {
                let step: u32 = step_str.parse()?;
                if step == 0 {
                    anyhow::bail!("cron step cannot be 0");
                }
                let mut v = min;
                while v <= max {
                    values.push(v);
                    v += step;
                }
            } else if let Some((a, b)) = part.split_once('-') {
                let start: u32 = a.parse()?;
                let end: u32 = b.parse()?;
                if start < min || end > max || start > end {
                    anyhow::bail!("invalid cron range: {part}");
                }
                values.extend(start..=end);
            } else {
                let v: u32 = part.parse()?;
                if v < min || v > max {
                    anyhow::bail!("cron value {v} out of range {min}..={max}");
                }
                values.push(v);
            }
        }
        values.sort_unstable();
        values.dedup();
        Ok(values)
    }

    /// Finds the next matching UTC instant strictly after `after`.
    pub fn next_after(&self, after: DateTime<Utc>) -> Result<DateTime<Utc>> {
        let mut candidate = after
            .with_second(0)
            .and_then(|d| d.with_nanosecond(0))
            .unwrap_or(after)
            + ChronoDuration::minutes(1);

        // Search up to 366 days ahead (527,040 minutes).
        for _ in 0..527_040 {
            let dow = candidate.weekday().num_days_from_sunday();
            if self.months.contains(&candidate.month())
                && self.days_of_month.contains(&candidate.day())
                && self.days_of_week.contains(&dow)
                && self.hours.contains(&candidate.hour())
                && self.minutes.contains(&candidate.minute())
            {
                return Ok(candidate);
            }
            candidate += ChronoDuration::minutes(1);
        }
        anyhow::bail!("no matching cron instant within 366 days")
    }

    /// Adjusts a scheduled local time that falls inside a DST spring-forward gap to the start
    /// of the next valid hour rather than dropping the job.
    pub fn resolve_dst_spring_forward(
        scheduled: DateTime<Utc>,
        in_spring_forward_gap: bool,
    ) -> DateTime<Utc> {
        if in_spring_forward_gap {
            scheduled
                .with_minute(0)
                .and_then(|d| d.with_second(0))
                .and_then(|d| d.with_nanosecond(0))
                .unwrap_or(scheduled)
                + ChronoDuration::hours(1)
        } else {
            scheduled
        }
    }
}

/// Computes `HMAC-SHA256(secret, "{timestamp}.{body}")` as lowercase hex (`FR-057`).
pub fn compute_hmac_sha256_hex(secret: &[u8], timestamp: i64, body: &[u8]) -> String {
    let mut key = [0u8; 64];
    if secret.len() > 64 {
        let digest = Sha256::digest(secret);
        key[..32].copy_from_slice(&digest);
    } else {
        key[..secret.len()].copy_from_slice(secret);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= key[i];
        opad[i] ^= key[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(timestamp.to_string().as_bytes());
    inner.update(b".");
    inner.update(body);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let mac = outer.finalize();

    let mut hex = String::with_capacity(64);
    for b in mac {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

/// Validates webhook timestamp window, constant-time HMAC-SHA256 signature, and replay guard.
#[allow(clippy::too_many_arguments)]
pub fn verify_and_record_webhook(
    store: &WorkflowStore,
    webhook_id: &str,
    delivery_id: &str,
    timestamp: i64,
    body: &[u8],
    secret: &[u8],
    provided_signature_hex: &str,
    max_skew_secs: i64,
) -> Result<()> {
    let now = Utc::now().timestamp();
    if (now - timestamp).abs() > max_skew_secs {
        anyhow::bail!("webhook timestamp outside allowed replay window");
    }
    let expected = compute_hmac_sha256_hex(secret, timestamp, body);
    if expected.len() != provided_signature_hex.len() {
        anyhow::bail!("invalid webhook signature");
    }
    let mut diff = 0u8;
    for (a, b) in expected.bytes().zip(provided_signature_hex.bytes()) {
        diff |= a ^ b;
    }
    if diff != 0 {
        anyhow::bail!("invalid webhook signature");
    }
    if !store.record_webhook_delivery(webhook_id, delivery_id, timestamp)? {
        anyhow::bail!("replayed webhook delivery_id: {delivery_id}");
    }
    Ok(())
}

/// Structured preview of a workflow before activation (`FR-058`, `FR-060`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowPreview {
    pub workflow_id: String,
    pub steps: Vec<String>,
    pub approval_steps: Vec<String>,
    pub summary: String,
}

impl WorkflowPreview {
    /// Builds a deterministic preview of execution order and approval gates.
    pub fn from_definition(def: &WorkflowDefinition) -> Self {
        let order = def.topological_order().unwrap_or_default();
        let step_map: HashMap<&str, &WorkflowStep> =
            def.steps.iter().map(|s| (s.id.as_str(), s)).collect();
        let mut approval_steps = Vec::new();
        let mut lines = Vec::new();
        for (idx, id) in order.iter().enumerate() {
            if let Some(s) = step_map.get(id.as_str()) {
                let gate = if s.requires_approval {
                    approval_steps.push(s.id.clone());
                    " [approval required]"
                } else {
                    ""
                };
                lines.push(format!("{}. {}{}", idx + 1, s.name, gate));
            }
        }
        Self {
            workflow_id: def.id.clone(),
            steps: order,
            approval_steps,
            summary: lines.join("\n"),
        }
    }
}

impl WorkflowDefinition {
    /// Parses a numbered natural-language specification into a linear `WorkflowDefinition`
    /// for preview before activation (`FR-058`).
    pub fn from_natural_language(
        id: impl Into<String>,
        name: impl Into<String>,
        spec: &str,
    ) -> Result<Self> {
        let mut steps = Vec::new();
        let mut prev_id: Option<String> = None;
        for line in spec.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let cleaned = trimmed
                .trim_start_matches(|c: char| {
                    c.is_ascii_digit() || c == '.' || c == '-' || c == ' '
                })
                .trim();
            if cleaned.is_empty() {
                continue;
            }
            let requires_approval = cleaned.to_ascii_lowercase().contains("[approval]")
                || cleaned.to_ascii_lowercase().contains("requires approval");
            let step_name = cleaned
                .replace("[approval]", "")
                .replace("[APPROVAL]", "")
                .trim()
                .to_string();
            let step_id = format!("step_{}", steps.len() + 1);
            let deps = prev_id.iter().cloned().collect();
            prev_id = Some(step_id.clone());
            steps.push(WorkflowStep {
                id: step_id,
                name: step_name.clone(),
                action: "nl_step".to_string(),
                params: serde_json::json!({ "instruction": step_name }),
                depends_on: deps,
                timeout_secs: Some(60),
                requires_approval,
                retry: RetryPolicy::default(),
                compensate_action: None,
            });
        }
        let def = Self::new(id, 1, name, "Generated from natural language spec", steps);
        def.validate()?;
        Ok(def)
    }
}
