//! Oblivion's agent core: configuration, system prompt, sessions and the loop.

pub mod agent;
pub mod agents_md;
pub mod compact;
pub mod config;
pub mod extract;
pub mod hardware;
pub mod hook;
pub mod ollama;
pub mod plan;
pub mod prompt;
pub mod routing;
pub mod rules;
pub mod run;
pub mod schedule;
pub mod secrets;
pub mod session;
pub mod small_model;
pub mod subagent;
pub mod voice;
pub mod worktree;

pub use agent::{Agent, AgentEvent, Approver, Decision, TurnSummary};
pub use agents_md::AgentsMdProposal;
pub use config::{ApprovalMode, Config};
pub use extract::{
    extract_heuristics, extract_memories, parse_proposals, MemoryRecall, ProposedMemory,
    RecallFuture,
};
pub use hardware::{detect_hardware, recommend_model, HardwareInfo, ModelRecommendation};
pub use hook::{HookActionOnFailure, HookEntry, HookEvent, HookRunner, HookSettings};
pub use oblivion_providers::ImageAttachment;
pub use ollama::{
    format_bytes, OllamaClient, OllamaModel, OllamaModelDetails, OllamaPullProgress,
    OllamaSpeedTestResult, OllamaStatus,
};
pub use plan::{
    verify_postconditions, ExecutionPlan, PlanStep, Postcondition, PostconditionReport,
};
pub use routing::{classify_request, RequestClass, RoutingRules};
pub use rules::Rules;
pub use run::{RunBudget, RunLifecycle, RunState, StateTransition, StopReason};
pub use schedule::{next_run_after, CronExpr, SchedulePattern, UnattendedApprover};
pub use secrets::{mask_secret, SecretFinding, SecretsScanner};
pub use session::{JsonDir, Session, SessionInfo, SessionStore};
pub use small_model::{extract_tool_calls_from_text, is_small_model_name, repair_tool_arguments};
pub use subagent::{
    task_spec, worktree_task_spec, DelegationContract, DelegationResult, SubagentFactory,
    SUBAGENT_TOOLS, WRITE_SUBAGENT_TOOLS,
};
pub use voice::{
    is_low_risk_action, AudioBuffer, CloudWhisperTranscriber, LocalPiperSynthesizer,
    LocalWhisperTranscriber, MockSynthesizer, MockTranscriber, SentenceSplitter,
    TranscriptionResult, VoiceService, VoiceStatus, VoiceSynthesizer, VoiceTranscriber,
    WakeWordConfig, WakeWordDetector,
};
pub use worktree::{WorktreeError, WorktreeInfo, WorktreeManager, WorktreeStatus};
