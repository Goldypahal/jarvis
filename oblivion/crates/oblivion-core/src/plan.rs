//! Inspectable execution plans and deterministic postcondition verification
//! (`FR-007`, `FR-010`, `NFR-006`).

use std::path::Path;

use oblivion_policy::Risk;
use oblivion_tools::{TodoItem, TodoStatus};
use serde::{Deserialize, Serialize};

/// Single step inside an inspectable `ExecutionPlan` (`FR-007`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanStep {
    pub id: String,
    pub title: String,
    pub dependencies: Vec<String>,
    pub risk: Risk,
    pub expected_artifact: Option<String>,
    pub completed: bool,
}

/// Deterministic postcondition checked before a run can report `Completed` (`FR-010`, `NFR-006`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Postcondition {
    FileExists { path: String },
    FileContains { path: String, substring: String },
    ToolSucceeded { tool_name: String },
    NonEmptyAnswer,
    NoPendingTodo,
}

/// Result of verifying all `Postcondition`s for a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostconditionReport {
    pub passed: bool,
    pub failures: Vec<String>,
}

/// Evidence-backed revision recorded when an active plan adapts (`FR-018`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanRevision {
    pub evidence: String,
    pub reason: String,
    pub timestamp: String,
}

/// Inspectable execution plan built for complex multi-step requests (`FR-007`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionPlan {
    pub objective: String,
    pub steps: Vec<PlanStep>,
    pub stop_conditions: Vec<String>,
    pub postconditions: Vec<Postcondition>,
    #[serde(default)]
    pub revisions: Vec<PlanRevision>,
}

impl ExecutionPlan {
    /// Builds an inspectable plan when `request` has at least `complexity_threshold` clauses.
    pub fn from_request(request: &str, complexity_threshold: usize) -> Option<Self> {
        let clauses: Vec<String> = split_clauses(request);
        if clauses.len() < complexity_threshold.max(2) {
            return None;
        }
        let mut steps = Vec::with_capacity(clauses.len());
        for (idx, clause) in clauses.iter().enumerate() {
            let id = format!("step-{}", idx + 1);
            let deps = if idx == 0 {
                Vec::new()
            } else {
                vec![format!("step-{idx}")]
            };
            let lower = clause.to_ascii_lowercase();
            let risk = if lower.contains("delete")
                || lower.contains("rm ")
                || lower.contains("shell")
                || lower.contains("run ")
                || lower.contains("push")
            {
                Risk::High
            } else if lower.contains("write")
                || lower.contains("edit")
                || lower.contains("create")
                || lower.contains("update")
                || lower.contains("fix")
            {
                Risk::Medium
            } else {
                Risk::Low
            };
            steps.push(PlanStep {
                id,
                title: clause.clone(),
                dependencies: deps,
                risk,
                expected_artifact: None,
                completed: false,
            });
        }
        Some(Self {
            objective: request.trim().to_string(),
            steps,
            stop_conditions: vec![
                "all plan steps satisfied or explicit stop condition reached".into(),
                "deterministic postconditions verified".into(),
            ],
            postconditions: vec![Postcondition::NonEmptyAnswer],
            revisions: Vec::new(),
        })
    }

    /// Revises remaining incomplete steps based on non-empty runtime `evidence` (`FR-018`),
    /// preserving all already-completed steps.
    pub fn revise(
        &mut self,
        evidence: &str,
        reason: &str,
        pending_updates: Vec<PlanStep>,
    ) -> Result<(), String> {
        if evidence.trim().is_empty() {
            return Err("plan revision requires non-empty evidence".into());
        }
        if reason.trim().is_empty() {
            return Err("plan revision requires non-empty reason".into());
        }
        self.steps.retain(|s| s.completed);
        for mut step in pending_updates {
            step.completed = false;
            self.steps.push(step);
        }
        self.revisions.push(PlanRevision {
            evidence: evidence.trim().to_string(),
            reason: reason.trim().to_string(),
            timestamp: chrono::Utc::now().to_rfc3339(),
        });
        Ok(())
    }
}

fn split_clauses(text: &str) -> Vec<String> {
    let normalized = text
        .replace(", then ", "|")
        .replace(" then ", "|")
        .replace(" and ", "|")
        .replace([';', '\n'], "|");
    normalized
        .split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// Evaluates all `postconditions` deterministically against workspace and tool evidence (`FR-010`, `NFR-006`).
pub fn verify_postconditions(
    root: &Path,
    postconditions: &[Postcondition],
    final_text: &str,
    executed_tools: &[(String, bool)],
    todos: &[TodoItem],
) -> PostconditionReport {
    let mut failures = Vec::new();
    for cond in postconditions {
        match cond {
            Postcondition::FileExists { path } => {
                let p = root.join(path);
                if !p.exists() {
                    failures.push(format!("expected file '{path}' does not exist"));
                }
            }
            Postcondition::FileContains { path, substring } => {
                let p = root.join(path);
                match std::fs::read_to_string(&p) {
                    Ok(body) if body.contains(substring) => {}
                    Ok(_) => failures.push(format!(
                        "file '{path}' does not contain required text '{substring}'"
                    )),
                    Err(e) => failures.push(format!("could not read '{path}': {e}")),
                }
            }
            Postcondition::ToolSucceeded { tool_name } => {
                let ok = executed_tools
                    .iter()
                    .any(|(name, is_err)| name == tool_name && !*is_err);
                if !ok {
                    failures.push(format!(
                        "required tool '{tool_name}' did not execute successfully"
                    ));
                }
            }
            Postcondition::NonEmptyAnswer => {
                if final_text.trim().is_empty() && executed_tools.is_empty() {
                    failures.push("final answer is empty and no tools ran".into());
                }
            }
            Postcondition::NoPendingTodo => {
                if todos.iter().any(|t| t.status != TodoStatus::Completed) {
                    failures.push("one or more todo items remain incomplete".into());
                }
            }
        }
    }
    PostconditionReport {
        passed: failures.is_empty(),
        failures,
    }
}
