//! Sub-agents (SRS FR-18): the `task` tool starts a fresh agent with its own
//! short conversation, gives it a job, and returns only its final report.
//!
//! Why: small free models do much better on one narrow job with a clean
//! context than on a long, crowded conversation. Several `task` calls in one
//! turn run in parallel.
//!
//! Safety: sub-agents are read-only. They can read and search the workspace,
//! search and fetch web pages, and load skills; they cannot edit files, run
//! commands or call MCP tools. Reading outside the workspace is refused, so a
//! malicious web page cannot make a sub-agent read your secrets.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use oblivion_policy::{Principal, Role as PolicyRole, TrustLabel};
use oblivion_providers::{Router, ToolSpec};
use oblivion_tools::{SearchBackend, Shell, ToolBox, ToolProvider};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent::{Agent, AgentEvent, Approver, Decision};
use crate::config::ApprovalMode;
use crate::rules::Rules;
use crate::worktree::WorktreeInfo;

/// Bounded delegation contract governing every subagent invocation (`FR-016`, `FR-017`, `FR-020`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DelegationContract {
    pub goal: String,
    pub allowed_tools: Vec<String>,
    pub workspace: PathBuf,
    pub max_steps: usize,
    pub max_web_calls: usize,
    pub deadline_secs: u64,
    pub output_schema: Option<Value>,
    pub parent_role: PolicyRole,
    pub parent_tainted: bool,
    pub strict_offline: bool,
}

impl DelegationContract {
    /// Intersects requested tools with `base_allowed` and restricts scopes by `parent_role` (`FR-017`).
    pub fn effective_tools(&self, base_allowed: &[&str]) -> Vec<String> {
        let mut tools: Vec<String> = if self.allowed_tools.is_empty() {
            base_allowed.iter().map(|s| (*s).to_string()).collect()
        } else {
            self.allowed_tools
                .iter()
                .filter(|t| base_allowed.contains(&t.as_str()))
                .cloned()
                .collect()
        };
        if self.parent_role == PolicyRole::Viewer {
            tools.retain(|t| {
                matches!(
                    t.as_str(),
                    "read_file" | "glob" | "grep" | "knowledge_search" | "skill"
                )
            });
        }
        tools
    }
}

/// Output returned by a contracted subagent run (`FR-020`).
#[derive(Debug, Clone)]
pub struct DelegationResult {
    pub report: String,
    pub untrusted: bool,
    pub trust_label: TrustLabel,
    pub timed_out: bool,
}

/// Execution status of a tracked subagent delegation (`FR-019`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DelegationStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
    TimedOut,
}

/// Inspectable metadata for an active or finished subagent delegation (`FR-019`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DelegationRecord {
    pub id: String,
    pub goal: String,
    pub parent_run_id: Option<String>,
    pub status: DelegationStatus,
    pub started_at: String,
    pub finished_at: Option<String>,
}

struct DelegationEntry {
    record: DelegationRecord,
    cancel_flag: Arc<std::sync::atomic::AtomicBool>,
}

/// Thread-safe registry for inspecting and cancelling active subagent delegations (`FR-019`).
#[derive(Default, Clone)]
pub struct DelegationRegistry {
    inner: Arc<std::sync::Mutex<std::collections::HashMap<String, DelegationEntry>>>,
}

impl DelegationRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &self,
        id: impl Into<String>,
        goal: impl Into<String>,
        parent_run_id: Option<&str>,
    ) -> Arc<std::sync::atomic::AtomicBool> {
        let id = id.into();
        let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let record = DelegationRecord {
            id: id.clone(),
            goal: goal.into(),
            parent_run_id: parent_run_id.map(ToString::to_string),
            status: DelegationStatus::Running,
            started_at: chrono::Utc::now().to_rfc3339(),
            finished_at: None,
        };
        self.inner.lock().unwrap().insert(
            id,
            DelegationEntry {
                record,
                cancel_flag: cancel_flag.clone(),
            },
        );
        cancel_flag
    }

    pub fn inspect(&self, id: &str) -> Option<DelegationRecord> {
        self.inner.lock().unwrap().get(id).map(|e| e.record.clone())
    }

    pub fn list(&self) -> Vec<DelegationRecord> {
        self.inner
            .lock()
            .unwrap()
            .values()
            .map(|e| e.record.clone())
            .collect()
    }

    pub fn cancel(&self, id: &str) -> bool {
        let mut guard = self.inner.lock().unwrap();
        if let Some(entry) = guard.get_mut(id) {
            entry
                .cancel_flag
                .store(true, std::sync::atomic::Ordering::SeqCst);
            if entry.record.status == DelegationStatus::Running {
                entry.record.status = DelegationStatus::Cancelled;
                entry.record.finished_at = Some(chrono::Utc::now().to_rfc3339());
            }
            return true;
        }
        false
    }

    pub fn complete(&self, id: &str, status: DelegationStatus) {
        let mut guard = self.inner.lock().unwrap();
        if let Some(entry) = guard.get_mut(id) {
            if entry.record.status == DelegationStatus::Running {
                entry.record.status = status;
                entry.record.finished_at = Some(chrono::Utc::now().to_rfc3339());
            }
        }
    }
}

/// Validates subagent text output against a JSON object schema with `required` fields (`FR-016`).
pub fn validate_output_against_schema(output: &str, schema: &Value) -> Result<Value, String> {
    let trimmed = output.trim();
    let json_slice = if let Some(rest) = trimmed.strip_prefix("```json") {
        rest.trim().strip_suffix("```").unwrap_or(rest).trim()
    } else if let Some(rest) = trimmed.strip_prefix("```") {
        rest.trim().strip_suffix("```").unwrap_or(rest).trim()
    } else {
        trimmed
    };
    let parsed: Value = serde_json::from_str(json_slice)
        .map_err(|e| format!("subagent output is not valid JSON for schema: {e}"))?;
    if schema.get("type").and_then(Value::as_str) == Some("object") && !parsed.is_object() {
        return Err("subagent output does not match required JSON object schema".into());
    }
    if let Some(req) = schema.get("required").and_then(Value::as_array) {
        let obj = parsed
            .as_object()
            .ok_or_else(|| "subagent output must be a JSON object".to_string())?;
        for field in req.iter().filter_map(Value::as_str) {
            if !obj.contains_key(field) {
                return Err(format!(
                    "subagent output missing required schema field '{field}'"
                ));
            }
        }
    }
    Ok(parsed)
}

/// Tools a sub-agent may use.
pub const SUBAGENT_TOOLS: &[&str] = &[
    "read_file",
    "glob",
    "grep",
    "web_search",
    "web_fetch",
    "skill",
    "knowledge_search",
];

/// Tools a write-capable worktree sub-agent may use.
pub const WRITE_SUBAGENT_TOOLS: &[&str] = &[
    "read_file",
    "write_file",
    "edit_file",
    "glob",
    "grep",
    "shell",
    "web_search",
    "web_fetch",
    "skill",
    "knowledge_search",
    "todo",
];

const MAX_REPORT_CHARS: usize = 12_000;

/// Web searches + fetches each sub-agent may make: enough for one sub-question.
pub const SUBAGENT_WEB_CALLS: usize = 8;

/// Allows only web_fetch (read-only network access); everything else that
/// would need approval, such as reading outside the workspace, is refused.
struct SubagentApprover;

impl Approver for SubagentApprover {
    fn approve(&self, tool: &str, _summary: &str) -> Decision {
        if tool == "web_fetch" {
            Decision::Yes
        } else {
            Decision::No
        }
    }
}

/// Allows local edits and shell builds within an isolated git worktree branch.
struct WriteSubagentApprover;

impl Approver for WriteSubagentApprover {
    fn approve(&self, tool: &str, _summary: &str) -> Decision {
        match tool {
            "write_file" | "edit_file" | "shell" | "web_fetch" | "todo" => Decision::Yes,
            _ => Decision::No,
        }
    }
}

/// Everything needed to start sub-agents like the main agent.
pub struct SubagentFactory {
    pub router: Router,
    pub root: std::sync::RwLock<PathBuf>,
    pub shell: Shell,
    pub search: SearchBackend,
    pub skills: Option<Arc<dyn ToolProvider>>,
    pub extra_providers: Vec<Arc<dyn ToolProvider>>,
    /// Folders readable without approval besides the workspace (skill folders).
    pub read_roots: Vec<PathBuf>,
    /// The main agent's system prompt (environment, skills list, project rules).
    pub base_prompt: String,
    pub context_tokens: usize,
    pub max_steps: usize,
    pub rules: Rules,
    /// Model filter tried first for sub-agents (e.g. "ollama"); empty = normal order.
    pub prefer: String,
}

pub fn task_spec() -> ToolSpec {
    ToolSpec {
        name: "task".into(),
        description: "Start a read-only sub-agent for one focused job (research a question using local documents and web, \
            find where something is implemented, summarize files). It has its own short context and returns \
            a report. Put several task calls in ONE response to run them in parallel. Sub-agents search local documents first, \
            then web pages if needed. They cannot edit files or run commands. Give \
            each a complete, self-contained prompt: it cannot see this conversation."
            .into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "description": {"type": "string", "description": "3-6 word label, e.g. 'Find auth middleware'"},
                "prompt": {"type": "string", "description": "Full instructions, including what the report must contain"},
                "model": {"type": "string", "description": "Optional model filter, e.g. 'ollama' or 'groq'"}
            },
            "required": ["description", "prompt"]
        }),
    }
}

pub fn worktree_task_spec() -> ToolSpec {
    ToolSpec {
        name: "worktree_task".into(),
        description: "Start a write-capable sub-agent in its own isolated git worktree branch. \
            It can read, write, and edit files and run build/test shell commands in isolation without \
            affecting your primary working directory. When done, its changes are committed and staged for \
            review/merge. Put several worktree_task calls in ONE response to run parallel sub-agents across \
            independent branches."
            .into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "task_name": {"type": "string", "description": "Short kebab-case label for branch & review, e.g. 'fix-login-typo'"},
                "prompt": {"type": "string", "description": "Full implementation instructions for the sub-agent"},
                "model": {"type": "string", "description": "Optional model filter, e.g. 'ollama' or 'groq'"}
            },
            "required": ["task_name", "prompt"]
        }),
    }
}

impl SubagentFactory {
    fn system_prompt(&self) -> String {
        format!(
            "{}\n\nYou are a sub-agent. Another agent gave you one job; it sees only your final reply.\n\
             - You can search local indexed documents with `knowledge_search`, read and search files in the workspace, search and fetch web pages, and load skills.\n\
             - Always search local documents first with `knowledge_search` before searching the web.\n\
             - You cannot edit files or run commands. Do not ask the user questions; work with what you have.\n\
             - Be efficient: a few targeted searches and reads, then answer.\n\
             - Final reply: a concise report with the facts found. Clearly distinguish local sources ([Local: file (p. X)]) from web sources ([Web: title (URL)]).\n\
               Say clearly what you could not find.",
            self.base_prompt
        )
    }

    pub fn spawn(&self, model: Option<&str>) -> Agent {
        let snap = std::env::temp_dir().join("oblivion-subagent-snapshots");
        let root = self.root.read().unwrap().clone();
        let mut tools = ToolBox::new(root, self.shell, snap)
            .with_search(self.search.clone())
            .restrict_to(SUBAGENT_TOOLS)
            .allow_reads_in(self.read_roots.clone());
        if let Some(s) = &self.skills {
            tools.add_provider(s.clone());
        }
        for p in &self.extra_providers {
            tools.add_provider(p.clone());
        }
        let mut router = self.router.share().preferring(&self.prefer);
        if let Some(m) = model.filter(|m| !m.trim().is_empty()) {
            // A filter that matches nothing keeps the full list rather than failing.
            let mut pinned = router.share();
            if pinned.pin(m.trim()) {
                router = pinned;
            }
        }
        let mut agent = Agent::new(
            router,
            tools,
            Box::new(SubagentApprover),
            ApprovalMode::Ask,
            self.max_steps,
            self.system_prompt(),
        );
        agent.context_tokens = self.context_tokens;
        agent.max_web_calls = SUBAGENT_WEB_CALLS;
        agent.set_rules(self.rules.clone());
        agent
    }

    /// Run one bounded sub-agent job enforcing `DelegationContract` (`FR-016`, `FR-017`, `FR-020`).
    pub async fn run_with_contract(
        &self,
        contract: &DelegationContract,
        model: Option<&str>,
        on_event: &mut (dyn FnMut(AgentEvent) + Send),
    ) -> Result<DelegationResult, String> {
        let effective = contract.effective_tools(SUBAGENT_TOOLS);
        let tool_refs: Vec<&str> = effective.iter().map(String::as_str).collect();
        let snap = std::env::temp_dir().join("oblivion-subagent-snapshots");
        let mut tools = ToolBox::new(contract.workspace.clone(), self.shell, snap)
            .with_search(self.search.clone())
            .restrict_to(&tool_refs)
            .allow_reads_in(self.read_roots.clone());
        if let Some(s) = &self.skills {
            tools.add_provider(s.clone());
        }
        for p in &self.extra_providers {
            tools.add_provider(p.clone());
        }
        let mut router = self.router.share().preferring(&self.prefer);
        if let Some(m) = model.filter(|m| !m.trim().is_empty()) {
            let mut pinned = router.share();
            if pinned.pin(m.trim()) {
                router = pinned;
            }
        }
        let max_steps = contract.max_steps.min(self.max_steps).max(1);
        let mut agent = Agent::new(
            router,
            tools,
            Box::new(SubagentApprover),
            ApprovalMode::Ask,
            max_steps,
            self.system_prompt(),
        );
        agent.context_tokens = self.context_tokens;
        agent.max_web_calls = contract.max_web_calls.min(SUBAGENT_WEB_CALLS);
        agent.offline = contract.strict_offline;
        agent.untrusted_content = contract.parent_tainted;
        agent.principal = Principal::new(
            "subagent",
            contract.parent_role,
            contract.workspace.to_string_lossy().to_string(),
        );
        agent.set_rules(self.rules.clone());

        let deadline = Duration::from_secs(contract.deadline_secs.max(1));
        let turn_res =
            tokio::time::timeout(deadline, agent.run_turn(&contract.goal, on_event)).await;
        let summary = match turn_res {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => return Err(format!("sub-agent failed: {e:#}")),
            Err(_) => {
                return Err(format!(
                    "sub-agent exceeded deadline of {}s",
                    contract.deadline_secs
                ));
            }
        };
        let report = agent
            .session
            .messages
            .iter()
            .rev()
            .find(|m| {
                m.role == oblivion_providers::Role::Assistant
                    && m.content.as_deref().is_some_and(|c| !c.trim().is_empty())
            })
            .and_then(|m| m.content.clone())
            .unwrap_or_else(|| "(the sub-agent finished without a report)".into());
        let mut report: String = if report.chars().count() > MAX_REPORT_CHARS {
            report.chars().take(MAX_REPORT_CHARS).collect::<String>() + "\n[report truncated]"
        } else {
            report
        };
        if summary.hit_step_limit {
            report.push_str(
                "\n[note: the sub-agent hit its step limit; the report may be incomplete]",
            );
        }
        if let Some(ref schema) = contract.output_schema {
            validate_output_against_schema(&report, schema)?;
        }
        Ok(DelegationResult {
            report,
            untrusted: true,
            trust_label: TrustLabel::SubagentOutput,
            timed_out: false,
        })
    }

    /// Run one sub-agent job and return its report.
    pub async fn run(
        &self,
        prompt: &str,
        model: Option<&str>,
        on_event: &mut (dyn FnMut(AgentEvent) + Send),
    ) -> Result<String, String> {
        let contract = DelegationContract {
            goal: prompt.to_string(),
            allowed_tools: SUBAGENT_TOOLS.iter().map(|s| (*s).to_string()).collect(),
            workspace: self.root.read().unwrap().clone(),
            max_steps: self.max_steps,
            max_web_calls: SUBAGENT_WEB_CALLS,
            deadline_secs: 300,
            output_schema: None,
            parent_role: PolicyRole::Operator,
            parent_tainted: false,
            strict_offline: false,
        };
        self.run_with_contract(&contract, model, on_event)
            .await
            .map(|r| r.report)
    }

    fn worktree_system_prompt(&self, worktree: &WorktreeInfo) -> String {
        format!(
            "{}\n\nYou are an autonomous write-capable sub-agent working inside an isolated git worktree ({}) on branch {}.\n\
             Task: {}\n\
             - You have full access to edit files (write_file, edit_file), read workspace files, run shell commands, and search.\n\
             - Work exclusively within this worktree to implement and test the requested change.\n\
             - When complete, summarize the changes you made so they can be reviewed and merged into the main repository.",
            self.base_prompt,
            worktree.path.display(),
            worktree.branch,
            worktree.task_name,
        )
    }

    pub fn spawn_worktree(&self, worktree: &WorktreeInfo, model: Option<&str>) -> Agent {
        let snap = std::env::temp_dir().join("oblivion-subagent-snapshots");
        let mut tools = ToolBox::new(worktree.path.clone(), self.shell, snap)
            .with_search(self.search.clone())
            .restrict_to(WRITE_SUBAGENT_TOOLS)
            .allow_reads_in(self.read_roots.clone());
        if let Some(s) = &self.skills {
            tools.add_provider(s.clone());
        }
        for p in &self.extra_providers {
            tools.add_provider(p.clone());
        }
        let mut router = self.router.share().preferring(&self.prefer);
        if let Some(m) = model.filter(|m| !m.trim().is_empty()) {
            let mut pinned = router.share();
            if pinned.pin(m.trim()) {
                router = pinned;
            }
        }
        let mut agent = Agent::new(
            router,
            tools,
            Box::new(WriteSubagentApprover),
            ApprovalMode::Yolo,
            self.max_steps,
            self.worktree_system_prompt(worktree),
        );
        agent.context_tokens = self.context_tokens;
        agent.max_web_calls = SUBAGENT_WEB_CALLS;
        agent.set_rules(self.rules.clone());
        agent
    }

    /// Run one write-capable sub-agent job inside a git worktree and return its report.
    pub async fn run_worktree(
        &self,
        worktree: &WorktreeInfo,
        prompt: &str,
        model: Option<&str>,
        on_event: &mut (dyn FnMut(AgentEvent) + Send),
    ) -> Result<String, String> {
        let mut agent = self.spawn_worktree(worktree, model);
        let summary = agent
            .run_turn(prompt, on_event)
            .await
            .map_err(|e| format!("worktree sub-agent failed: {e:#}"))?;
        let report = agent
            .session
            .messages
            .iter()
            .rev()
            .find(|m| {
                m.role == oblivion_providers::Role::Assistant
                    && m.content.as_deref().is_some_and(|c| !c.trim().is_empty())
            })
            .and_then(|m| m.content.clone())
            .unwrap_or_else(|| "(the sub-agent finished without a report)".into());
        let mut report: String = if report.chars().count() > MAX_REPORT_CHARS {
            report.chars().take(MAX_REPORT_CHARS).collect::<String>() + "\n[report truncated]"
        } else {
            report
        };
        if summary.hit_step_limit {
            report.push_str(
                "\n[note: the worktree sub-agent hit its step limit; the report may be incomplete]",
            );
        }
        Ok(report)
    }
}
