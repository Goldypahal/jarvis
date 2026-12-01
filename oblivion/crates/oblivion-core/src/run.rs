//! Run lifecycle state machine, execution budgets, and terminal stop reasons
//! (`FR-008`, `FR-009`, `FR-012`, `FR-014`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Explicit lifecycle state of an agent or workflow run (`FR-008`, `FR-012`, `JR-CORE-002`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    #[default]
    Queued,
    Planning,
    Running,
    WaitingUser,
    WaitingApproval,
    Completed,
    Partial,
    Blocked,
    Failed,
    Cancelled,
    TimedOut,
}

impl RunState {
    /// True if no further state transitions are permitted.
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            RunState::Completed
                | RunState::Partial
                | RunState::Blocked
                | RunState::Failed
                | RunState::Cancelled
                | RunState::TimedOut
        )
    }

    /// Validates whether transitioning from `self` to `next` is legal.
    pub fn can_transition_to(self, next: RunState) -> bool {
        if self.is_terminal() || self == next {
            return false;
        }
        match self {
            RunState::Queued => matches!(
                next,
                RunState::Planning
                    | RunState::Running
                    | RunState::Cancelled
                    | RunState::Failed
                    | RunState::TimedOut
            ),
            RunState::Planning => !matches!(next, RunState::Queued),
            RunState::Running => !matches!(next, RunState::Queued),
            RunState::WaitingUser => matches!(
                next,
                RunState::Running
                    | RunState::WaitingApproval
                    | RunState::Cancelled
                    | RunState::Failed
                    | RunState::TimedOut
            ),
            RunState::WaitingApproval => matches!(
                next,
                RunState::Running
                    | RunState::Blocked
                    | RunState::Cancelled
                    | RunState::Failed
                    | RunState::TimedOut
            ),
            RunState::Completed
            | RunState::Partial
            | RunState::Blocked
            | RunState::Failed
            | RunState::Cancelled
            | RunState::TimedOut => false,
        }
    }
}

/// Machine-readable reason why a run stopped (`FR-009`, `FR-012`, `FR-014`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum StopReason {
    #[default]
    Completed,
    StepLimitReached,
    TokenBudgetExhausted,
    TimeBudgetExhausted,
    ToolCallBudgetExhausted,
    CostBudgetExhausted,
    LoopDetected,
    ApprovalDenied,
    PolicyBlocked,
    Cancelled,
    ProviderError {
        message: String,
    },
    PostconditionFailed {
        message: String,
    },
}

/// Configurable execution budgets enforced during each run (`FR-009`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunBudget {
    pub max_steps: usize,
    pub max_tokens: Option<u64>,
    pub max_duration_secs: Option<u64>,
    pub max_tool_calls: Option<usize>,
    pub max_parallelism: usize,
    pub max_cost_usd: Option<f64>,
}

impl Default for RunBudget {
    fn default() -> Self {
        Self {
            max_steps: 50,
            max_tokens: None,
            max_duration_secs: None,
            max_tool_calls: None,
            max_parallelism: 3,
            max_cost_usd: None,
        }
    }
}

impl RunBudget {
    /// Checks whether any configured budget limit has been reached or exceeded.
    pub fn check_exhausted(
        &self,
        steps: usize,
        tokens: u64,
        elapsed_secs: u64,
        tool_calls: usize,
        cost_usd: f64,
    ) -> Option<(StopReason, RunState)> {
        if self
            .max_duration_secs
            .is_some_and(|limit| elapsed_secs >= limit)
        {
            return Some((StopReason::TimeBudgetExhausted, RunState::TimedOut));
        }
        if self.max_tokens.is_some_and(|limit| tokens >= limit) {
            return Some((StopReason::TokenBudgetExhausted, RunState::Partial));
        }
        if self.max_tool_calls.is_some_and(|limit| tool_calls >= limit) {
            return Some((StopReason::ToolCallBudgetExhausted, RunState::Partial));
        }
        if self.max_cost_usd.is_some_and(|limit| cost_usd >= limit) {
            return Some((StopReason::CostBudgetExhausted, RunState::Partial));
        }
        if steps >= self.max_steps {
            return Some((StopReason::StepLimitReached, RunState::Partial));
        }
        None
    }
}

/// Timestamped state transition record (`FR-008`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateTransition {
    pub from: RunState,
    pub to: RunState,
    pub reason: String,
    pub at: DateTime<Utc>,
}

/// Tracks validated lifecycle transitions for a single run (`FR-008`, `FR-012`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunLifecycle {
    pub run_id: String,
    pub state: RunState,
    pub stop_reason: Option<StopReason>,
    pub transitions: Vec<StateTransition>,
    pub started_at: DateTime<Utc>,
}

impl RunLifecycle {
    /// Initializes a new run in `RunState::Queued`.
    pub fn new(run_id: impl Into<String>) -> Self {
        Self {
            run_id: run_id.into(),
            state: RunState::Queued,
            stop_reason: None,
            transitions: Vec::new(),
            started_at: Utc::now(),
        }
    }

    /// Transitions to `to` if permitted by the state machine; returns an error otherwise.
    pub fn transition(
        &mut self,
        to: RunState,
        reason: impl Into<String>,
    ) -> Result<StateTransition, String> {
        if !self.state.can_transition_to(to) {
            return Err(format!(
                "invalid run state transition from {:?} to {:?} for {}",
                self.state, to, self.run_id
            ));
        }
        let rec = StateTransition {
            from: self.state,
            to,
            reason: reason.into(),
            at: Utc::now(),
        };
        self.state = to;
        self.transitions.push(rec.clone());
        Ok(rec)
    }

    /// Marks the run terminal with an explicit `StopReason`, returning the transition if changed.
    pub fn finish(
        &mut self,
        to: RunState,
        stop_reason: StopReason,
        reason: impl Into<String>,
    ) -> Option<StateTransition> {
        self.stop_reason = Some(stop_reason);
        self.transition(to, reason).ok()
    }
}
