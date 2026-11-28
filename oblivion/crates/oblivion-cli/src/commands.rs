//! Slash commands (`/undo`, `/models`, `/<skill>` ...), shared by every interface.
//! They return plain text instead of printing, so the terminal, the full-screen
//! UI and the web UI can each show it their own way.

use anyhow::{Context, Result};
use oblivion_core::{
    Agent, AgentEvent, ApprovalMode, HookActionOnFailure, HookEvent, WorktreeStatus,
};
use oblivion_mcp::McpHub;
use oblivion_skills::SkillSet;
use oblivion_tools::TodoList;

#[derive(Debug)]
pub enum Command {
    Quit,
    /// Finished; show this text.
    Done(String),
    /// Run this as a request to the agent.
    Run(String),
    /// Run this request with image attachments.
    RunWithImages(String, Vec<oblivion_core::ImageAttachment>),
}

/// Load an image from disk and wrap it in an [`ImageAttachment`].
pub fn load_image_attachment(
    path_str: &str,
    root: &std::path::Path,
) -> Result<oblivion_core::ImageAttachment> {
    use base64::Engine;
    let path = std::path::Path::new(path_str);
    let full_path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    if !full_path.exists() {
        anyhow::bail!("image file does not exist: {}", full_path.display());
    }
    let bytes = std::fs::read(&full_path)
        .with_context(|| format!("failed to read image file '{}'", full_path.display()))?;
    let ext = full_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => "image/png",
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let name = full_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("image");
    Ok(oblivion_core::ImageAttachment::new(mime, b64).with_name(name))
}

/// The user message for `/skill-name args`: the skill's instructions are
/// included directly, saving the model a round trip to load them.
pub fn skill_request(skills: &SkillSet, name: &str, arg: &str) -> String {
    let loaded = skills.load_text(name).unwrap_or_default();
    let request = if arg.trim().is_empty() {
        "Follow the skill's instructions."
    } else {
        arg.trim()
    };
    format!("The user ran the /{name} skill. Its instructions are loaded below; follow them.\n\n{loaded}\n\nRequest: {request}")
}

pub const HELP: &str = "\
/undo          revert file changes from the last request
/models        show models, cooldowns and today's usage
/todo          show the agent's task list
/compact       summarize older turns now to free up space
/model <text>  only use models whose label contains <text>
/approval <m>  ask | auto-edit | yolo
/clear         start a fresh conversation
/session       show the session id (resume with --resume <id>)
/resume <id>   resume an earlier session
/workspace <p> change working directory for this session
/new [path]    start a fresh session with optional folder
/agents-md     show or update AGENTS.md project instructions
/hardware      show system specs (RAM, GPU, VRAM) and model recommendation
/ollama        manage local models (list, pull <name>, delete <name>, test <name>)
/offline [on|off] toggle or show offline mode (forces local models only)
/routing       show request classification rules and target priorities
/small-model [on|off] toggle or show small-model mode (short prompt, core tools, strict repair)
/spoken [on|off] toggle or show spoken reply style (short answers, code omitted from speech)
/wake-word [on|off] toggle or show wake word detection (hands-free 'Hey Jarvis' keyword spotting)
/image <path> [prompt] attach an image to your request
/screen [prompt] capture your screen with preview and attach it to your request
/stop          emergency stop all computer use desktop operations (halt immediately)
/computer      show computer use allow list and emergency status
/schedule      manage automations (/schedule list, add, pause, resume, delete)
/collections   manage document collections (/collections list, add, index, search, delete)
/index <path>  index a folder into knowledge collections
/untrusted     show untrusted content status and sources entered in this session
/trust         clear untrusted content status for this session
/secrets       show secrets scanner status and findings for this session
/secrets-toggle toggle outgoing secrets scanning on or off
/network       show or configure network allow list (/network on|off|add <d>|remove <d>)
/review        inspect and merge worktree sub-agents (/review list|diff <id>|merge <id>|reject <id>|spawn <name> <task>)
/worktrees     alias for /review
/hooks         show or toggle configured tool hooks (/hooks list|on|off)
/gallery       browse and install skills & connectors (/gallery list|preview <n>|install <n>|update <n>|remove <n>)
/eval          save a failed run or show weekly report (/eval save <run_id> | /eval report | /eval failed)
/skills        list skills; run one with /<skill-name> [request]
/mcp           list MCP servers and their tools
/exit          quit";

pub fn models_text(agent: &Agent) -> String {
    agent
        .router
        .status()
        .into_iter()
        .map(|st| {
            let used = match (st.used_today, st.requests_per_day) {
                (Some(u), Some(d)) => format!(" {u}/{d} today"),
                (Some(u), None) => format!(" {u} today"),
                _ => String::new(),
            };
            let checked = match &st.checked {
                Some(c) => format!(" (checked {c})"),
                None => String::new(),
            };
            match st.cooldown {
                Some(d) => format!(
                    "… {} (cooling down {}s){used}{checked}",
                    st.label,
                    d.as_secs()
                ),
                None => format!("✓ {}{used}{checked}", st.label),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub async fn handle_command(
    agent: &mut Agent,
    skills: &SkillSet,
    hub: &McpHub,
    store: Option<&oblivion_store::Store>,
    cmd: &str,
    sink: &mut (dyn FnMut(AgentEvent) + Send),
) -> Result<Command> {
    let (name, arg) = cmd
        .split_once(' ')
        .map(|(a, b)| (a, b.trim()))
        .unwrap_or((cmd, ""));
    let text = match name {
        "exit" | "quit" | "q" => return Ok(Command::Quit),
        name if skills.get(name).is_some() => {
            return Ok(Command::Run(skill_request(skills, name, arg)));
        }
        "skills" => {
            if skills.is_empty() {
                "No skills found.".to_string()
            } else {
                skills
                    .all()
                    .map(|sk| {
                        let d: String = sk.description.chars().take(80).collect();
                        format!("/{:<16} {d}", sk.name)
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        }
        "mcp" => {
            if hub.is_empty() {
                "No MCP servers configured.".to_string()
            } else {
                let mut out = Vec::new();
                for name in hub.names() {
                    match hub.list_tools(&name).await {
                        Ok(t) => out.push(t),
                        Err(e) => out.push(format!("✗ {name}: {e}")),
                    }
                }
                out.join("\n")
            }
        }
        "help" | "h" => HELP.to_string(),
        "stop" => {
            oblivion_tools::trigger_emergency_stop();
            "Emergency stop activated: all desktop computer operations halted.".to_string()
        }
        "computer" => {
            let stopped = oblivion_tools::is_emergency_stopped();
            format!(
                "Computer Use:\n  • Emergency Stop Active: {stopped}\n  • Use `/stop` to halt actions immediately\n  • Use `/reset` or `/resume` to reset emergency stop"
            )
        }
        "reset" | "unstop" => {
            oblivion_tools::reset_emergency_stop();
            "Emergency stop reset: desktop computer operations may resume.".to_string()
        }
        "undo" => match agent.undo_last_turn()? {
            Some(r) => format!(
                "Restored {} file(s), removed {} new file(s).",
                r.restored, r.removed
            ),
            None => "Nothing to undo.".to_string(),
        },
        "models" => models_text(agent),
        "todo" => TodoList::render(&agent.tools.todos().items()),
        "compact" => {
            if agent.compact(true, sink).await? {
                "Earlier turns summarized.".to_string()
            } else {
                "Nothing to compact yet.".to_string()
            }
        }
        "model" => {
            if arg.is_empty() {
                "Usage: /model <text>".to_string()
            } else if agent.router.pin(arg) {
                format!(
                    "Using: {}",
                    agent
                        .router
                        .targets()
                        .iter()
                        .map(|t| t.label())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            } else {
                format!("No model matches '{arg}'.")
            }
        }
        "approval" => match ApprovalMode::parse(arg) {
            Some(m) => {
                agent.approval = m;
                format!("Approval mode: {}", approval_name(m))
            }
            None => "Usage: /approval ask | auto-edit | yolo".to_string(),
        },
        "clear" => {
            agent.clear();
            "Conversation cleared.".to_string()
        }
        "untrusted" => {
            if agent.untrusted_content {
                format!(
                    "Untrusted content status: ACTIVE\nOutside sources entered in this session:\n{}",
                    agent
                        .untrusted_sources
                        .iter()
                        .map(|s| format!("  • {s}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            } else {
                "Untrusted content status: Clean (no outside content in this session).".to_string()
            }
        }
        "trust" | "clear-untrusted" => {
            agent.clear_untrusted();
            "Untrusted content status cleared for this session. Normal approval behavior restored."
                .to_string()
        }
        "secrets" | "scan-secrets" => {
            let findings = agent.secrets_scanner.scan_messages(&agent.session.messages);
            let status = if agent.secrets_scan_enabled {
                "ENABLED"
            } else {
                "DISABLED"
            };
            let always = if agent.secrets_always_allowed {
                " (always allowed in this session)"
            } else {
                ""
            };
            if findings.is_empty() {
                format!("Secrets scanner status: {status}{always}\nNo secrets detected in current session history.")
            } else {
                format!(
                    "Secrets scanner status: {status}{always}\nDetected {} secret(s) in session history:\n{}",
                    findings.len(),
                    findings
                        .iter()
                        .map(|f| format!("  • {} at {} ({})", f.kind, f.location, f.snippet))
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            }
        }
        "secrets-toggle" => {
            agent.secrets_scan_enabled = !agent.secrets_scan_enabled;
            format!(
                "Secrets scanner is now: {}",
                if agent.secrets_scan_enabled {
                    "ENABLED"
                } else {
                    "DISABLED"
                }
            )
        }
        "network" | "network-allow" => {
            let mut list = agent.network_allow_list();
            if arg.is_empty() || arg == "status" {
                let status = if list.enabled {
                    "ENFORCED (Allow list only)"
                } else {
                    "DISABLED (All external domains allowed)"
                };
                format!(
                    "Network allow list status: {status}\nAllowed domains:\n{}",
                    list.allowed_domains
                        .iter()
                        .map(|d| format!("  • {d}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            } else if arg == "on" || arg == "enable" {
                list.enabled = true;
                agent.set_network_allow_list(list);
                "Network allow list enforcement ENABLED.".to_string()
            } else if arg == "off" || arg == "disable" {
                list.enabled = false;
                agent.set_network_allow_list(list);
                "Network allow list enforcement DISABLED.".to_string()
            } else if let Some(domain) = arg.strip_prefix("add ") {
                let d = domain.trim().to_string();
                list.add_domain(&d);
                agent.set_network_allow_list(list);
                format!("Added '{d}' to network allow list.")
            } else if let Some(domain) = arg.strip_prefix("remove ") {
                let d = domain.trim();
                let ok = list.remove_domain(d);
                agent.set_network_allow_list(list);
                if ok {
                    format!("Removed '{d}' from network allow list.")
                } else {
                    format!("Domain '{d}' was not in the network allow list.")
                }
            } else {
                "Usage: /network [status|on|off|add <domain>|remove <domain>]".to_string()
            }
        }
        "worktrees" | "review" => {
            let Some(wm) = agent.worktree_manager() else {
                return Ok(Command::Done(
                    "Worktree sub-agents are not available (workspace is not inside a git repository)."
                        .to_string(),
                ));
            };

            let parts: Vec<&str> = arg.split_whitespace().collect();
            let subcmd = parts.first().copied().unwrap_or("list");

            match subcmd {
                "list" => {
                    let wts = wm.list_worktrees();
                    if wts.is_empty() {
                        "No worktree sub-agents active or staged for review.".to_string()
                    } else {
                        let mut lines = Vec::new();
                        lines.push(format!(
                            "{:<14} {:<16} {:<24} {:<12} DIFF",
                            "ID", "STATUS", "BRANCH", "TASK"
                        ));
                        lines.push("-".repeat(75));
                        for w in wts {
                            let status = match w.status {
                                WorktreeStatus::Running => "running",
                                WorktreeStatus::ReadyForReview => "ready_for_review",
                                WorktreeStatus::Merged => "merged",
                                WorktreeStatus::Rejected => "rejected",
                                WorktreeStatus::Failed(ref err) => err.as_str(),
                            };
                            let diff = w.diff_stat.unwrap_or_else(|| "-".into());
                            let diff_first = diff.lines().next().unwrap_or("-");
                            lines.push(format!(
                                "{:<14} {:<16} {:<24} {:<12} {}",
                                w.id, status, w.branch, w.task_name, diff_first
                            ));
                        }
                        lines.push("\nCommands: /review diff <id> | /review merge <id> | /review reject <id>".into());
                        lines.join("\n")
                    }
                }
                "diff" => {
                    let id = parts.get(1).copied().unwrap_or("");
                    if id.is_empty() {
                        "Usage: /review diff <worktree_id>".to_string()
                    } else {
                        match wm.get_diff(id) {
                            Ok(diff) => {
                                if diff.trim().is_empty() {
                                    format!("No changes in worktree '{id}'.")
                                } else {
                                    format!("--- Diff for worktree {id} ---\n{diff}")
                                }
                            }
                            Err(e) => format!("Error getting diff for '{id}': {e}"),
                        }
                    }
                }
                "merge" => {
                    let id = parts.get(1).copied().unwrap_or("");
                    if id.is_empty() {
                        "Usage: /review merge <worktree_id>".to_string()
                    } else {
                        match wm.merge_worktree(id) {
                            Ok(()) => format!(
                                "✓ Worktree '{id}' successfully merged into {} and cleaned up.",
                                wm.base_branch()
                            ),
                            Err(e) => format!("✗ Merge failed for '{id}': {e}"),
                        }
                    }
                }
                "reject" => {
                    let id = parts.get(1).copied().unwrap_or("");
                    if id.is_empty() {
                        "Usage: /review reject <worktree_id>".to_string()
                    } else {
                        match wm.reject_worktree(id) {
                            Ok(()) => format!("✓ Worktree '{id}' rejected and discarded."),
                            Err(e) => format!("✗ Rejection failed for '{id}': {e}"),
                        }
                    }
                }
                "spawn" => {
                    let task_name = parts.get(1).copied().unwrap_or("");
                    let prompt = parts.get(2..).map(|p| p.join(" ")).unwrap_or_default();
                    if task_name.is_empty() || prompt.trim().is_empty() {
                        "Usage: /review spawn <task-slug> <implementation instructions>".to_string()
                    } else {
                        return Ok(Command::Run(format!(
                            "Start a write-capable worktree sub-agent using the `worktree_task` tool:\ntask_name: {task_name}\nprompt: {prompt}"
                        )));
                    }
                }
                _ => "Usage: /review [list|diff <id>|merge <id>|reject <id>|spawn <name> <prompt>]"
                    .to_string(),
            }
        }
        "hooks" => {
            if arg == "off" {
                agent.hook_runner.settings.enabled = false;
                "Tool hooks DISABLED.".to_string()
            } else if arg == "on" {
                agent.hook_runner.settings.enabled = true;
                "Tool hooks ENABLED.".to_string()
            } else {
                let s = &agent.hook_runner.settings;
                let status = if s.enabled { "ENABLED" } else { "DISABLED" };
                if s.definitions.is_empty() {
                    format!("Hooks are {status}, but no hook definitions are configured in oblivion.toml.")
                } else {
                    let mut lines = Vec::new();
                    lines.push(format!(
                        "Tool hooks ({status}, {} defined):",
                        s.definitions.len()
                    ));
                    lines.push(format!(
                        "{:<10} {:<16} {:<8} {:<10} COMMAND",
                        "EVENT", "TOOL", "ENABLED", "ON_FAILURE"
                    ));
                    lines.push("-".repeat(70));
                    for h in &s.definitions {
                        let ev = match h.event {
                            HookEvent::PreTool => "pre_tool",
                            HookEvent::PostTool => "post_tool",
                        };
                        let on_fail = match h.on_failure {
                            HookActionOnFailure::Block => "block",
                            HookActionOnFailure::Warn => "warn",
                        };
                        lines.push(format!(
                            "{:<10} {:<16} {:<8} {:<10} {}",
                            ev, h.tool, h.enabled, on_fail, h.command
                        ));
                    }
                    lines.join("\n")
                }
            }
        }
        "gallery" => {
            let home = oblivion_core::config::home_dir();
            let cfg_path = oblivion_core::config::default_config_path();
            let config = oblivion_core::Config::load(&cfg_path).unwrap_or_default();
            let parts: Vec<&str> = arg.split_whitespace().collect();
            let subcmd = parts.first().copied().unwrap_or("list");

            match subcmd {
                "list" => {
                    let items = crate::gallery::list_gallery_items(&home, &config);
                    if items.is_empty() {
                        "Gallery is empty.".to_string()
                    } else {
                        let mut lines = Vec::new();
                        lines.push(format!("{:<18} {:<10} {:<12} {:<10} DESCRIPTION", "NAME", "TYPE", "STATUS", "RISK"));
                        lines.push("-".repeat(75));
                        for item in items {
                            let max_risk = if item.permissions.iter().any(|p| p.level == "risky") {
                                "risky"
                            } else if item.permissions.iter().all(|p| p.level == "safe") {
                                "safe"
                            } else {
                                "moderate"
                            };
                            let d: String = item.description.chars().take(35).collect();
                            lines.push(format!("{:<18} {:<10} {:<12} {:<10} {}", item.name, item.item_type, item.status, max_risk, d));
                        }
                        lines.push("\nCommands: /gallery preview <name> | /gallery install <name> | /gallery update <name> | /gallery remove <name>".into());
                        lines.join("\n")
                    }
                }
                "preview" => {
                    let name = parts.get(1).copied().unwrap_or("");
                    if name.is_empty() {
                        "Usage: /gallery preview <name>".to_string()
                    } else {
                        match crate::gallery::get_item_permissions(name, &home, &config) {
                            Ok(perms) => {
                                let mut lines = Vec::new();
                                lines.push(format!("Permissions preview for '{name}':"));
                                for p in perms {
                                    lines.push(format!("  [{}] {}: {}", p.level.to_uppercase(), p.name, p.description));
                                }
                                lines.join("\n")
                            }
                            Err(e) => format!("Error previewing permissions for '{name}': {e}"),
                        }
                    }
                }
                "install" => {
                    let name = parts.get(1).copied().unwrap_or("");
                    if name.is_empty() {
                        "Usage: /gallery install <name>".to_string()
                    } else {
                        match crate::gallery::install_item(name, &home, &cfg_path) {
                            Ok(item) => format!("Successfully installed {} '{}'.", item.item_type, item.name),
                            Err(e) => format!("Error installing '{name}': {e}"),
                        }
                    }
                }
                "update" => {
                    let name = parts.get(1).copied().unwrap_or("");
                    if name.is_empty() {
                        "Usage: /gallery update <name>".to_string()
                    } else {
                        match crate::gallery::update_item(name, &home, &cfg_path) {
                            Ok(item) => format!("Successfully updated {} '{}'.", item.item_type, item.name),
                            Err(e) => format!("Error updating '{name}': {e}"),
                        }
                    }
                }
                "remove" | "uninstall" => {
                    let name = parts.get(1).copied().unwrap_or("");
                    if name.is_empty() {
                        "Usage: /gallery remove <name>".to_string()
                    } else {
                        match crate::gallery::remove_item(name, &home, &cfg_path) {
                            Ok(item) => format!("Successfully removed {} '{}'.", item.item_type, item.name),
                            Err(e) => format!("Error removing '{name}': {e}"),
                        }
                    }
                }
                _ => "Unknown gallery command. Usage: /gallery [list|preview <name>|install <name>|update <name>|remove <name>]".to_string(),
            }
        }
        "eval" => {
            let home = oblivion_core::config::home_dir();
            let traces_dir = home.join("traces");
            let evals_dir = crate::eval_loop::resolve_evals_dir(Some(agent.tools.root()), &home);
            let tasks_dir = evals_dir.join("tasks");
            let parts: Vec<&str> = arg.split_whitespace().collect();
            let subcmd = parts.first().copied().unwrap_or("report");

            match subcmd {
                "save" => {
                    let run_id = parts.get(1).copied().unwrap_or("");
                    if run_id.is_empty() {
                        "Usage: /eval save <run_id> [custom_name]".to_string()
                    } else {
                        let custom = parts.get(2).copied();
                        match crate::eval_loop::save_run_as_eval(&traces_dir, &tasks_dir, run_id, custom, None) {
                            Ok(saved) => format!(
                                "✓ Saved run '{run_id}' as eval case: {}\n  Folder: {}\n  Skill:  {}\n  Model:  {}",
                                saved.task_id, saved.task_dir, saved.skill, saved.model
                            ),
                            Err(e) => format!("Failed to save eval case: {e:#}"),
                        }
                    }
                }
                "report" | "weekly" => {
                    let days: u32 = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(7);
                    match crate::eval_loop::generate_weekly_report(&evals_dir, &traces_dir, days) {
                        Ok(rep) => rep.format_text(),
                        Err(e) => format!("Failed to generate eval report: {e:#}"),
                    }
                }
                "failed" | "recent" => {
                    match crate::eval_loop::list_failed_runs(&traces_dir, &tasks_dir, 10) {
                        Ok(runs) => {
                            if runs.is_empty() {
                                "✓ No recent failed or undone runs found in traces.".to_string()
                            } else {
                                let mut lines = vec![
                                    format!("{:<26} {:<16} {:<10} PROMPT", "RUN ID", "MODEL", "STATUS"),
                                    "-".repeat(75),
                                ];
                                for r in runs {
                                    let status = if r.already_saved { "SAVED" } else { "READY" };
                                    let p_short: String = if r.prompt.len() > 30 {
                                        format!("{}…", &r.prompt[..29])
                                    } else {
                                        r.prompt.clone()
                                    };
                                    lines.push(format!("{:<26} {:<16} {:<10} {}", r.run_id, r.model, status, p_short));
                                }
                                lines.push("\nSave any run as eval: /eval save <run_id>".to_string());
                                lines.join("\n")
                            }
                        }
                        Err(e) => format!("Failed to list failed runs: {e:#}"),
                    }
                }
                "saved" | "list" => {
                    match crate::eval_loop::list_saved_evals(&tasks_dir) {
                        Ok(cases) => {
                            if cases.is_empty() {
                                "No saved eval cases yet. Use /eval save <run_id> to create one.".to_string()
                            } else {
                                let mut lines = vec![
                                    format!("{:<30} {:<16} {:<18} PROMPT", "TASK ID", "SKILL", "SOURCE RUN"),
                                    "-".repeat(75),
                                ];
                                for c in cases {
                                    let p_short: String = if c.prompt.len() > 25 {
                                        format!("{}…", &c.prompt[..24])
                                    } else {
                                        c.prompt.clone()
                                    };
                                    lines.push(format!("{:<30} {:<16} {:<18} {}", c.task_id, c.skill, c.source_run_id, p_short));
                                }
                                lines.join("\n")
                            }
                        }
                        Err(e) => format!("Failed to list saved evals: {e:#}"),
                    }
                }
                _ => "Unknown eval subcommand. Usage: /eval [report [days]|save <run_id>|failed|saved]".to_string(),
            }
        }
        "trace" => {
            let home = oblivion_core::config::home_dir();
            let traces_dir = crate::eval_loop::resolve_traces_dir(&home);
            let parts: Vec<&str> = arg.split_whitespace().collect();
            let subcmd = parts.first().copied().unwrap_or("list");

            match subcmd {
                "list" => match crate::trace::list_trace_summaries(&traces_dir, 20) {
                    Ok(summaries) => {
                        if summaries.is_empty() {
                            format!("No traces recorded yet in {}", traces_dir.display())
                        } else {
                            let mut lines = vec![
                                format!(
                                    "{:<26} {:<10} {:<8} {:<10} PROMPT",
                                    "RUN ID", "OUTCOME", "STEPS", "DURATION"
                                ),
                                "-".repeat(80),
                            ];
                            for s in summaries {
                                let p_short: String = if s.prompt.len() > 30 {
                                    format!("{}…", &s.prompt[..29])
                                } else {
                                    s.prompt.clone()
                                };
                                lines.push(format!(
                                    "{:<26} {:<10} {:<8} {:<10} {}",
                                    s.run_id,
                                    s.outcome.to_uppercase(),
                                    s.total_steps,
                                    format!("{}ms", s.duration_ms),
                                    p_short
                                ));
                            }
                            lines.push(
                                "\nReplay trace step-by-step: /trace replay <run_id>".to_string(),
                            );
                            lines.join("\n")
                        }
                    }
                    Err(e) => format!("Failed to list traces: {e:#}"),
                },
                "replay" => {
                    let run_id = parts.get(1).copied().unwrap_or("");
                    if run_id.is_empty() {
                        "Usage: /trace replay <run_id>".to_string()
                    } else {
                        match crate::trace::format_trace_replay(&traces_dir, run_id) {
                            Ok(text) => text,
                            Err(e) => format!("Replay failed: {e:#}"),
                        }
                    }
                }
                run_id if !run_id.is_empty() => {
                    match crate::trace::format_trace_replay(&traces_dir, run_id) {
                        Ok(text) => text,
                        Err(_) => match crate::trace::print_trace_string(&traces_dir, run_id) {
                            Ok(text) => text,
                            Err(e) => format!("Failed to read trace '{run_id}': {e:#}"),
                        },
                    }
                }
                _ => "Usage: /trace [list | <run_id> | replay <run_id>]".to_string(),
            }
        }
        "phone" => {
            let mgr = crate::phone::PhoneManager::new(None);
            let parts: Vec<&str> = arg.split_whitespace().collect();
            let subcmd = parts.first().copied().unwrap_or("pair");

            match subcmd {
                "pair" | "qr" => {
                    let ip = crate::phone::PhoneManager::local_ip();
                    let base_url = format!("http://{ip}:7878");
                    match mgr.create_pairing(&base_url) {
                        Ok((session, url, _, term_qr)) => {
                            let mut out = String::new();
                            out.push_str("Scan this QR code with your mobile camera:\n\n");
                            out.push_str(&term_qr);
                            out.push_str(&format!(
                                "\n\nPairing link: {url}\nPairing code: {} (valid for 15m)\n",
                                session.code
                            ));
                            out
                        }
                        Err(e) => format!("Failed to generate pairing QR code: {e:#}"),
                    }
                }
                "status" | "list" => {
                    let ip = crate::phone::PhoneManager::local_ip();
                    let st = mgr.status(&format!("http://{ip}:7878"));
                    let mut lines = vec![
                        format!("Phone Link Status (Local LAN IP: {})", st.local_ip),
                        format!("Paired devices: {}", st.paired_devices_count),
                    ];
                    if let Some(code) = st.active_pairing_code {
                        lines.push(format!("Active pairing code: {code}"));
                    }
                    if !st.devices.is_empty() {
                        lines.push("\nPAIRED DEVICES:".to_string());
                        lines.push(format!("{:<16} {:<20} {:<25}", "ID", "NAME", "PAIRED AT"));
                        lines.push("-".repeat(65));
                        for d in st.devices {
                            lines.push(format!(
                                "{:<16} {:<20} {:<25}",
                                d.id,
                                d.name,
                                d.paired_at.format("%Y-%m-%d %H:%M")
                            ));
                        }
                    }
                    lines.join("\n")
                }
                "unpair" => {
                    let dev_id = parts.get(1).copied().unwrap_or("");
                    if dev_id.is_empty() {
                        "Usage: /phone unpair <device_id>".to_string()
                    } else if mgr.unpair_device(dev_id) {
                        format!("✓ Unpaired device '{dev_id}'.")
                    } else {
                        format!("Device '{dev_id}' not found.")
                    }
                }
                _ => "Usage: /phone [pair|status|unpair <device_id>]".to_string(),
            }
        }
        "session" => format!("Session {}", agent.session.id),
        "workspace" | "cd" => {
            if arg.is_empty() {
                format!("Current workspace: {}", agent.tools.root().display())
            } else {
                let p = std::path::PathBuf::from(arg);
                if !p.is_dir() {
                    format!("Directory not found: {}", p.display())
                } else {
                    agent.set_workspace(p.clone());
                    format!("Workspace updated to: {}", p.display())
                }
            }
        }
        "new" => {
            let ws = if arg.is_empty() {
                agent.tools.root().to_path_buf()
            } else {
                std::path::PathBuf::from(arg)
            };
            if !ws.is_dir() {
                format!("Directory not found: {}", ws.display())
            } else {
                agent.new_session(ws.clone());
                format!(
                    "Started new session {} in {}",
                    agent.session.id,
                    ws.display()
                )
            }
        }
        "resume" => {
            if arg.is_empty() {
                if oblivion_tools::is_emergency_stopped() {
                    oblivion_tools::reset_emergency_stop();
                    "Emergency stop reset: desktop computer operations may resume.".to_string()
                } else {
                    "Usage: /resume <session_id>".to_string()
                }
            } else if let Some(st) = store {
                match st.load_session(arg) {
                    Ok(loaded) => {
                        let count = loaded.messages.len();
                        let ws = loaded.workspace.display().to_string();
                        agent.resume(loaded);
                        format!("Resumed session {arg} ({count} messages, workspace: {ws})")
                    }
                    Err(e) => format!("Failed to load session {arg}: {e}"),
                }
            } else {
                "Cannot resume: session store is not available.".to_string()
            }
        }
        "agents-md" => {
            let root = agent.tools.root();
            let current = oblivion_core::prompt::project_instructions(root);
            if arg == "update" || arg == "apply" {
                let recent_memories = if let Some(st) = store {
                    st.list_memories(None, 50).unwrap_or_default()
                } else {
                    Vec::new()
                };
                let proposed: Vec<oblivion_core::extract::ProposedMemory> = recent_memories
                    .into_iter()
                    .map(|m| {
                        oblivion_core::extract::ProposedMemory::new(
                            m.mem_type,
                            m.text,
                            m.importance,
                        )
                    })
                    .collect();
                if let Some(prop) = agent.propose_agents_md_update(&proposed) {
                    let count = prop.additions.len();
                    let filename = prop.path.file_name().unwrap_or_default().to_string_lossy();
                    match agent.apply_agents_md_update(&prop) {
                        Ok(()) => {
                            let items = prop
                                .additions
                                .iter()
                                .map(|a| format!("  + {a}"))
                                .collect::<Vec<_>>()
                                .join("\n");
                            format!(
                                "✓ Updated {filename} with {count} learned instructions:\n{items}"
                            )
                        }
                        Err(e) => format!("✗ Failed to update {filename}: {e}"),
                    }
                } else {
                    "AGENTS.md is already up to date with all learned project facts.".to_string()
                }
            } else if arg == "show" {
                match current {
                    Some((file, content)) => format!("Instructions from {file}:\n\n{content}"),
                    None => format!(
                        "No instructions file (AGENTS.md or OBLIVION.md) found in {}.",
                        root.display()
                    ),
                }
            } else {
                let (file_status, count_text) = match current {
                    Some((file, content)) => (
                        format!("Loaded from {file}"),
                        format!("{} chars, {} lines", content.len(), content.lines().count()),
                    ),
                    None => (
                        "No instructions file active".to_string(),
                        "0 chars".to_string(),
                    ),
                };
                format!(
                    "Project instructions: {file_status} ({count_text})\nWorkspace: {}\n\nCommands:\n/agents-md show   - view current instruction file\n/agents-md update - check learned memories and apply updates to AGENTS.md",
                    root.display()
                )
            }
        }
        "hardware" | "specs" => {
            let hw = oblivion_core::detect_hardware();
            let rec = oblivion_core::recommend_model(&hw);
            let vram_str = match (hw.vram_gb, hw.is_integrated_gpu) {
                (Some(v), true) => format!(" ({v:.1} GB, shared/integrated)"),
                (Some(v), false) => format!(" ({v:.1} GB dedicated VRAM)"),
                (None, _) => String::new(),
            };
            format!(
                "Hardware Specs:\n  • RAM:  {:.1} GB total ({:.1} GB available)\n  • GPU:  {}{vram_str}\n  • Disk: {:.1} GB free\n\nLocal Model Recommendation:\n  • Recommended size:  {}\n  • Suggested models:  {}\n  • Quantization:      {} (~{:.1} GB needed)\n  • Fits in VRAM:      {}\n  • Trade-off:         {}",
                hw.total_ram_gb,
                hw.available_ram_gb,
                hw.gpu_name,
                hw.free_disk_gb,
                rec.recommended_size,
                rec.recommended_models.join(", "),
                rec.recommended_quantization,
                rec.estimated_ram_required_gb,
                if rec.fits_in_vram { "Yes (fully offloaded to GPU)" } else { "No (runs in system RAM)" },
                rec.tradeoff_explanation
            )
        }
        "ollama" | "local-models" => {
            let client = oblivion_core::OllamaClient::new("http://localhost:11434");
            let status = client.check_status().await;
            if !status.running {
                let err = status.error.unwrap_or_else(|| "cannot connect".into());
                format!(
                    "Ollama is not running at {} ({err}).\nInstall or start Ollama (`ollama serve`) to run local models.",
                    client.endpoint()
                )
            } else {
                let parts: Vec<&str> = arg.split_whitespace().collect();
                match parts.first().copied().unwrap_or("") {
                    "" | "list" => match client.list_models().await {
                        Ok(models) if models.is_empty() => {
                            "Ollama is running, but no local models are installed yet. Try `/ollama pull <name>` (e.g. `/ollama pull qwen2.5-coder:7b`).".to_string()
                        }
                        Ok(models) => {
                            let mut lines = vec![format!(
                                "Local models in Ollama (version {}):",
                                status.version.unwrap_or_else(|| "unknown".into())
                            )];
                            for m in models {
                                let param = m
                                    .details
                                    .as_ref()
                                    .and_then(|d| d.parameter_size.clone())
                                    .unwrap_or_else(|| "?".into());
                                let quant = m
                                    .details
                                    .as_ref()
                                    .and_then(|d| d.quantization_level.clone())
                                    .unwrap_or_default();
                                lines.push(format!(
                                    "  • {:<24} {:>8}  {:<6} {:<8}",
                                    m.name, m.size_formatted, param, quant
                                ));
                            }
                            lines.join("\n")
                        }
                        Err(e) => format!("Failed to list Ollama models: {e}"),
                    },
                    "pull" => {
                        let name = parts.get(1).copied().unwrap_or("");
                        if name.is_empty() {
                            "Usage: /ollama pull <model-name> (e.g. /ollama pull qwen2.5-coder:7b)"
                                .to_string()
                        } else {
                            match client.pull_model_stream(name).await {
                                Ok(mut stream) => {
                                    use futures_util::StreamExt;
                                    let mut last_status = String::new();
                                    while let Some(item) = stream.next().await {
                                        match item {
                                            Ok(p) => {
                                                if let Some(pct) = p.percent {
                                                    last_status = format!("{}: {:.1}%", p.status, pct);
                                                } else {
                                                    last_status = p.status;
                                                }
                                            }
                                            Err(e) => {
                                                return Ok(Command::Done(format!("Pull failed: {e}")));
                                            }
                                        }
                                    }
                                    format!("Successfully pulled {name}. Status: {last_status}")
                                }
                                Err(e) => format!("Failed to start pull for {name}: {e}"),
                            }
                        }
                    }
                    "delete" | "rm" => {
                        let name = parts.get(1).copied().unwrap_or("");
                        if name.is_empty() {
                            "Usage: /ollama delete <model-name>".to_string()
                        } else {
                            match client.delete_model(name).await {
                                Ok(()) => format!("Deleted model {name} from Ollama."),
                                Err(e) => format!("Failed to delete {name}: {e}"),
                            }
                        }
                    }
                    "test" | "benchmark" => {
                        let name = parts.get(1).copied().unwrap_or("");
                        if name.is_empty() {
                            "Usage: /ollama test <model-name>".to_string()
                        } else {
                            match client.speed_test(name, None).await {
                                Ok(res) => {
                                    format!(
                                        "Speed test for {name}:\n  • Generation speed:    {:.1} tokens/sec ({} tokens in {:.0}ms)\n  • Prompt evaluation:   {:.1} tokens/sec ({} tokens in {:.0}ms)\n  • Model load duration: {:.0}ms\n  • Total roundtrip:     {:.0}ms\n  • Output sample:       {}",
                                        res.tokens_per_second,
                                        res.eval_count,
                                        res.eval_duration_ms,
                                        res.prompt_eval_tokens_per_second,
                                        res.prompt_eval_count,
                                        res.prompt_eval_duration_ms,
                                        res.load_duration_ms,
                                        res.total_duration_ms,
                                        res.sample_text
                                    )
                                }
                                Err(e) => format!("Failed to run speed test on {name}: {e}"),
                            }
                        }
                    }
                    other => format!(
                        "Unknown /ollama subcommand '{other}'. Try /ollama list, /ollama pull <name>, /ollama delete <name>, /ollama test <name>"
                    ),
                }
            }
        }
        "offline" => match arg {
            "on" | "true" | "enable" | "1" => {
                agent.offline = true;
                "Offline mode enabled. Only local models (Ollama/localhost) will be used."
                    .to_string()
            }
            "off" | "false" | "disable" | "0" => {
                agent.offline = false;
                "Offline mode disabled. Configured cloud and local models will be used.".to_string()
            }
            "" => {
                format!(
                    "Offline mode is currently {}.\nUse `/offline on` or `/offline off` to change.",
                    if agent.offline {
                        "ENABLED (local only)"
                    } else {
                        "DISABLED (cloud + local)"
                    }
                )
            }
            other => format!("Unknown argument '{other}'. Use `/offline on` or `/offline off`."),
        },
        "routing" => {
            let rules = &agent.routing_rules;
            let status = if agent.offline {
                "ENABLED (Forces all requests to local models only)"
            } else {
                "DISABLED (Cloud and local models based on request class)"
            };
            format!(
                "Routing & Privacy Rules:\n  • Offline Mode: {}\n\nRequest Classes & Target Priorities:\n  • Private (sensitive/credentials):  {}\n  • Vision (image inputs):           {}\n  • Long Context (>16k tokens):       {}\n  • Hard Reasoning (math, debug):    {}\n  • Simple (greetings, syntax):       {}",
                status,
                rules.private.join(", "),
                rules.vision.join(", "),
                rules.long_context.join(", "),
                rules.hard.join(", "),
                rules.simple.join(", ")
            )
        }
        "small-model" | "small" => match arg {
            "on" | "true" | "enable" | "1" => {
                agent.small_model = true;
                "Small-model mode enabled (compact system prompt, core tools only, robust argument repair).".to_string()
            }
            "off" | "false" | "disable" | "0" => {
                agent.small_model = false;
                "Small-model mode disabled (full prompt and all tools active).".to_string()
            }
            "" => {
                let status = if agent.is_small_model_active() {
                    if agent.small_model {
                        "ENABLED (manually turned on)"
                    } else {
                        "ENABLED (automatically detected based on model name)"
                    }
                } else {
                    "DISABLED"
                };
                format!(
                    "Small-model mode is currently {status}.\nUse `/small-model on` or `/small-model off` to change."
                )
            }
            other => {
                format!("Unknown argument '{other}'. Use `/small-model on` or `/small-model off`.")
            }
        },
        "spoken" | "voice" => match arg {
            "on" | "true" | "enable" | "1" => {
                agent.spoken_reply = true;
                "Spoken reply style enabled (short conversational answers, code omitted from speech).".to_string()
            }
            "off" | "false" | "disable" | "0" => {
                agent.spoken_reply = false;
                "Spoken reply style disabled.".to_string()
            }
            "" => {
                let status = if agent.spoken_reply {
                    "ENABLED"
                } else {
                    "DISABLED"
                };
                format!(
                    "Spoken reply style is currently {status}.\nUse `/spoken on` or `/spoken off` to change."
                )
            }
            other => {
                format!("Unknown argument '{other}'. Use `/spoken on` or `/spoken off`.")
            }
        },
        "wake-word" | "wakeword" => match arg {
            "on" | "true" | "enable" | "1" => {
                agent.wake_word_enabled = true;
                "Wake word detection enabled (hands-free 'Hey Jarvis' keyword spotting)."
                    .to_string()
            }
            "off" | "false" | "disable" | "0" => {
                agent.wake_word_enabled = false;
                "Wake word detection disabled (push-to-talk only).".to_string()
            }
            "" => {
                let status = if agent.wake_word_enabled {
                    "ENABLED"
                } else {
                    "DISABLED"
                };
                format!(
                    "Wake word detection is currently {status}.\nUse `/wake-word on` or `/wake-word off` to change."
                )
            }
            other => {
                format!("Unknown argument '{other}'. Use `/wake-word on` or `/wake-word off`.")
            }
        },
        "image" => {
            if arg.is_empty() {
                return Ok(Command::Done("Usage: /image <path> [prompt]".to_string()));
            }
            let (path_str, prompt_text) = if let Some(rest) = arg.strip_prefix('"') {
                if let Some(end) = rest.find('"') {
                    let p = &rest[..end];
                    let rem = rest[end + 1..].trim();
                    (p, rem)
                } else {
                    (arg, "")
                }
            } else {
                arg.split_once(' ').unwrap_or((arg, ""))
            };
            let attachment = load_image_attachment(path_str, agent.tools.root())?;
            let prompt = if prompt_text.is_empty() {
                "Describe this image in detail.".to_string()
            } else {
                prompt_text.to_string()
            };
            return Ok(Command::RunWithImages(prompt, vec![attachment]));
        }
        "screen" => {
            let attachment = crate::screen::capture_screen()?;
            let prompt = if arg.is_empty() {
                "Look at my screen and describe what you see.".to_string()
            } else {
                arg.to_string()
            };
            return Ok(Command::RunWithImages(prompt, vec![attachment]));
        }
        "schedule" | "schedules" => {
            let Some(st) = store else {
                return Ok(Command::Done(
                    "Storage is not available for scheduled tasks.".into(),
                ));
            };
            let (subcmd, rest) = arg
                .split_once(' ')
                .map(|(a, b)| (a, b.trim()))
                .unwrap_or((arg, ""));
            match subcmd {
                "list" | "" => {
                    let tasks = st.list_scheduled_tasks(false)?;
                    if tasks.is_empty() {
                        "No scheduled tasks configured. Add one with: /schedule add \"<schedule>\" <prompt>"
                            .to_string()
                    } else {
                        let mut lines = vec![format!("Scheduled Tasks ({}):", tasks.len())];
                        for t in tasks {
                            let status = if t.enabled { "active" } else { "paused" };
                            let next = t
                                .next_run
                                .map(|n| n.format("%Y-%m-%d %H:%M UTC").to_string())
                                .unwrap_or_else(|| "none".to_string());
                            let last = t.last_outcome.as_deref().unwrap_or("never run");
                            lines.push(format!(
                                "  • [{}] {} — \"{}\" (Status: {status}, Next: {next}, Last: {last})",
                                t.id, t.name, t.schedule
                            ));
                        }
                        lines.join("\n")
                    }
                }
                "pause" => {
                    if rest.is_empty() {
                        "Usage: /schedule pause <task_id>".to_string()
                    } else {
                        let update = oblivion_store::UpdateScheduledTask {
                            enabled: Some(false),
                            ..Default::default()
                        };
                        match st.update_scheduled_task(rest, &update) {
                            Ok(t) => format!("Paused task '{}' [{}]", t.name, t.id),
                            Err(e) => format!("Failed to pause task: {e}"),
                        }
                    }
                }
                "resume" => {
                    if rest.is_empty() {
                        "Usage: /schedule resume <task_id>".to_string()
                    } else {
                        let update = oblivion_store::UpdateScheduledTask {
                            enabled: Some(true),
                            ..Default::default()
                        };
                        match st.update_scheduled_task(rest, &update) {
                            Ok(t) => format!("Resumed task '{}' [{}]", t.name, t.id),
                            Err(e) => format!("Failed to resume task: {e}"),
                        }
                    }
                }
                "delete" | "rm" => {
                    if rest.is_empty() {
                        "Usage: /schedule delete <task_id>".to_string()
                    } else {
                        match st.delete_scheduled_task(rest) {
                            Ok(true) => format!("Deleted scheduled task '{rest}'."),
                            Ok(false) => format!("Task not found: '{rest}'"),
                            Err(e) => format!("Failed to delete task: {e}"),
                        }
                    }
                }
                "add" => {
                    let parts = split_quoted_args(rest);
                    if parts.len() < 2 {
                        "Usage: /schedule add \"<schedule>\" <prompt>  OR  /schedule add \"<name>\" \"<schedule>\" <prompt>"
                            .to_string()
                    } else {
                        let (name, sched_expr, prompt) = if parts.len() >= 3 {
                            (parts[0].clone(), parts[1].clone(), parts[2..].join(" "))
                        } else {
                            (
                                format!("Task ({})", parts[0]),
                                parts[0].clone(),
                                parts[1..].join(" "),
                            )
                        };
                        match oblivion_core::schedule::next_run_after(
                            &sched_expr,
                            chrono::Utc::now(),
                        ) {
                            Ok(next_run) => {
                                let mut new_task = oblivion_store::NewScheduledTask::new(
                                    &name,
                                    &prompt,
                                    &sched_expr,
                                )
                                .with_workspace(agent.tools.root().to_string_lossy());
                                if let Some(nr) = next_run {
                                    new_task.next_run = Some(nr);
                                }
                                match st.add_scheduled_task(&new_task) {
                                    Ok(task) => format!(
                                        "Created scheduled task '{}' [{}] with schedule '{}'. Next run: {}",
                                        task.name,
                                        task.id,
                                        task.schedule,
                                        task.next_run
                                            .map(|n| n.to_rfc3339())
                                            .unwrap_or_else(|| "none".to_string())
                                    ),
                                    Err(e) => format!("Failed to create task: {e}"),
                                }
                            }
                            Err(e) => format!("Invalid schedule expression '{sched_expr}': {e}"),
                        }
                    }
                }
                "starters" | "templates" => {
                    let starters = st.starter_automations();
                    let mut lines = vec![format!("Starter Automations ({}):", starters.len())];
                    for s in starters {
                        lines.push(format!(
                            "  {} [{}] {} — \"{}\"\n     {}\n     Schedule: {}\n",
                            s.icon, s.id, s.title, s.name, s.description, s.schedule
                        ));
                    }
                    lines.push("Install any starter with: /schedule install <id>  (or /schedule seed)".to_string());
                    lines.join("\n")
                }
                "install" => {
                    if rest.is_empty() {
                        "Usage: /schedule install <morning_brief | repo_watcher | weekly_report>".to_string()
                    } else {
                        match st.install_starter_automation(rest, Some(&agent.tools.root().to_string_lossy())) {
                            Ok(task) => format!(
                                "Installed starter automation '{}' [{}] with schedule '{}'.",
                                task.name, task.id, task.schedule
                            ),
                            Err(e) => format!("Failed to install starter automation: {e}"),
                        }
                    }
                }
                "seed" => {
                    match st.seed_starter_automations(Some(&agent.tools.root().to_string_lossy())) {
                        Ok(tasks) => {
                            let names: Vec<_> = tasks.iter().map(|t| format!("'{}'", t.name)).collect();
                            format!("Seeded {} starter automations: {}.", tasks.len(), names.join(", "))
                        }
                        Err(e) => format!("Failed to seed starter automations: {e}"),
                    }
                }
                other => format!(
                    "Unknown schedule subcommand '{other}'. Usage: /schedule list | add | pause | resume | delete | starters | install | seed"
                ),
            }
        }
        "collections" | "collection" => {
            let st = match store {
                Some(s) => s,
                None => {
                    return Ok(Command::Done(
                        "Storage is not available for document collections.".into(),
                    ));
                }
            };
            let (subcmd, rest) = match arg.split_once(char::is_whitespace) {
                Some((s, r)) => (s.trim(), r.trim()),
                None => (arg.trim(), ""),
            };
            match subcmd {
                "" | "list" => {
                    let collections = st.list_collections()?;
                    if collections.is_empty() {
                        "No document collections configured. Add one with: /collections add \"<name>\" <folder_path>"
                            .into()
                    } else {
                        let mut lines = vec![format!("{} document collection(s):", collections.len())];
                        for c in collections {
                            let last = c.last_indexed_at.as_deref().unwrap_or("never");
                            lines.push(format!(
                                "  • [{}] {} — {} ({} files, {} chunks, status: {}, indexed: {})",
                                c.id, c.name, c.folder_path, c.file_count, c.chunk_count, c.status, last
                            ));
                        }
                        lines.join("\n")
                    }
                }
                "add" => {
                    let parts = split_quoted_args(rest);
                    if parts.len() < 2 {
                        "Usage: /collections add \"<name>\" <folder_path>".to_string()
                    } else {
                        let name = &parts[0];
                        let folder = parts[1].trim_matches('"').trim_matches('\'').trim();
                        match st.create_collection(name, folder) {
                            Ok(col) => format!("Created collection '{}' [{}] at '{}'. Index it with: /collections index {}", col.name, col.id, col.folder_path, col.id),
                            Err(e) => format!("Failed to create collection: {e}"),
                        }
                    }
                }
                "index" => {
                    if rest.is_empty() {
                        "Usage: /collections index <collection_id_or_name>".to_string()
                    } else {
                        let collections = st.list_collections()?;
                        let target = collections.iter().find(|c| c.id == rest || c.name.eq_ignore_ascii_case(rest));
                        match target {
                            Some(col) => {
                                match st.index_collection(&col.id) {
                                    Ok(stats) => format!(
                                        "Indexed collection '{}' [{}]: {} scanned, {} indexed, {} skipped, {} deleted ({} chunks created).",
                                        col.name, col.id, stats.files_scanned, stats.files_indexed, stats.files_skipped, stats.files_deleted, stats.chunks_created
                                    ),
                                    Err(e) => format!("Failed to index collection '{}': {e}", col.name),
                                }
                            }
                            None => format!("Collection '{rest}' not found. List collections with: /collections list"),
                        }
                    }
                }
                "delete" => {
                    if rest.is_empty() {
                        "Usage: /collections delete <collection_id>".to_string()
                    } else {
                        match st.delete_collection(rest) {
                            Ok(true) => format!("Deleted collection '{rest}'."),
                            Ok(false) => format!("Collection '{rest}' not found."),
                            Err(e) => format!("Failed to delete collection: {e}"),
                        }
                    }
                }
                "search" => {
                    if rest.is_empty() {
                        "Usage: /collections search <query>".to_string()
                    } else {
                        match st.search_documents_fts(None, rest, 5) {
                            Ok(results) => {
                                if results.is_empty() {
                                    format!("No documents matched '{rest}'.")
                                } else {
                                    let mut lines = vec![format!("Found {} result(s) for '{rest}':", results.len())];
                                    for r in results {
                                        let page_str = match r.page_number {
                                            Some(p) => format!(" (p. {})", p),
                                            None => String::new(),
                                        };
                                        let sec_str = match r.section {
                                            Some(s) => format!(" [{}]", s),
                                            None => String::new(),
                                        };
                                        lines.push(format!("  • {}{}{} (collection: {})", r.file_name, page_str, sec_str, r.collection_name));
                                        lines.push(format!("    {}", r.snippet));
                                    }
                                    lines.join("\n")
                                }
                            }
                            Err(e) => format!("Search failed: {e}"),
                        }
                    }
                }
                other => format!(
                    "Unknown collections subcommand '{other}'. Usage: /collections list | add | index | search | delete"
                ),
            }
        }
        "index" => {
            let st = match store {
                Some(s) => s,
                None => {
                    return Ok(Command::Done(
                        "Storage is not available for document indexing.".into(),
                    ));
                }
            };
            let folder_path = arg.trim().trim_matches('"').trim_matches('\'').trim();
            if folder_path.is_empty() {
                "Usage: /index <folder_path>".to_string()
            } else {
                let p = std::path::Path::new(folder_path);
                if !p.exists() || !p.is_dir() {
                    format!("Path does not exist or is not a directory: {folder_path}")
                } else {
                    let folder_name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Documents".to_string());
                    let collections = st.list_collections()?;
                    let col_id = if let Some(existing) =
                        collections.iter().find(|c| c.folder_path == folder_path)
                    {
                        existing.id.clone()
                    } else {
                        let created = st.create_collection(&folder_name, folder_path)?;
                        created.id
                    };
                    match st.index_collection(&col_id) {
                        Ok(stats) => format!(
                            "Indexed '{}' [{}]: {} scanned, {} indexed, {} skipped, {} deleted ({} chunks).",
                            folder_name, col_id, stats.files_scanned, stats.files_indexed, stats.files_skipped, stats.files_deleted, stats.chunks_created
                        ),
                        Err(e) => format!("Indexing failed: {e}"),
                    }
                }
            }
        }
        other => format!("Unknown command /{other}. Try /help or /skills."),
    };
    Ok(Command::Done(text))
}

pub fn approval_name(m: ApprovalMode) -> &'static str {
    match m {
        ApprovalMode::Ask => "ask",
        ApprovalMode::AutoEdit => "auto-edit",
        ApprovalMode::Yolo => "yolo",
    }
}

pub fn split_quoted_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c == '"' || c == '\'' {
            let quote = c;
            chars.next();
            let mut s = String::new();
            while let Some(&ch) = chars.peek() {
                if ch == quote {
                    chars.next();
                    break;
                }
                s.push(ch);
                chars.next();
            }
            args.push(s);
        } else {
            let mut s = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() {
                    break;
                }
                s.push(ch);
                chars.next();
            }
            args.push(s);
        }
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_load_image_attachment_png() {
        let tmp = tempfile::tempdir().unwrap();
        let img_path = tmp.path().join("test_shot.png");
        std::fs::write(&img_path, b"\x89PNG\r\n\x1a\nfakeimagebytes").unwrap();

        let att = load_image_attachment("test_shot.png", tmp.path()).unwrap();
        assert_eq!(att.mime_type, "image/png");
        assert_eq!(att.name.as_deref(), Some("test_shot.png"));
        assert!(!att.data_base64.is_empty());
    }

    #[test]
    fn test_load_image_attachment_jpg() {
        let tmp = tempfile::tempdir().unwrap();
        let img_path = tmp.path().join("photo.jpeg");
        std::fs::write(&img_path, b"fakejpeg").unwrap();

        let att = load_image_attachment(img_path.to_str().unwrap(), tmp.path()).unwrap();
        assert_eq!(att.mime_type, "image/jpeg");
        assert_eq!(att.name.as_deref(), Some("photo.jpeg"));
    }

    #[test]
    fn test_load_image_attachment_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let res = load_image_attachment("nonexistent.png", tmp.path());
        assert!(res.is_err());
    }

    #[tokio::test]
    async fn test_screen_command_runs_with_images() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, _rx) = crate::app::channels();
        let approvals = crate::app::Approvals::new(tx);
        let tools = oblivion_tools::ToolBox::new(
            tmp.path(),
            oblivion_tools::Shell::Cmd,
            tmp.path().join(".snap"),
        );
        let mut a = Agent::new(
            oblivion_providers::Router::new(vec![]),
            tools,
            approvals.approver(),
            ApprovalMode::Ask,
            10,
            "system".into(),
        );
        let skills = SkillSet::default();
        let hub = McpHub::new(vec![]);
        let mut sink = |_e: AgentEvent| {};

        std::env::set_var("OBLIVION_MOCK_SCREEN_CAPTURE", "1");
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            None,
            "screen what is open",
            &mut sink,
        )
        .await
        .unwrap();
        std::env::remove_var("OBLIVION_MOCK_SCREEN_CAPTURE");

        match res {
            Command::RunWithImages(prompt, images) => {
                assert_eq!(prompt, "what is open");
                assert_eq!(images.len(), 1);
                assert_eq!(images[0].mime_type, "image/png");
            }
            other => panic!("expected Command::RunWithImages, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_schedule_command_crud() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, _rx) = crate::app::channels();
        let approvals = crate::app::Approvals::new(tx);
        let tools = oblivion_tools::ToolBox::new(
            tmp.path(),
            oblivion_tools::Shell::Cmd,
            tmp.path().join(".snap"),
        );
        let mut a = Agent::new(
            oblivion_providers::Router::new(vec![]),
            tools,
            approvals.approver(),
            ApprovalMode::Ask,
            10,
            "system".into(),
        );
        let skills = SkillSet::default();
        let hub = McpHub::new(vec![]);
        let mut sink = |_e: AgentEvent| {};
        let store = oblivion_store::Store::in_memory().unwrap();

        // 1. Initial list empty
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            "schedule list",
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("No scheduled tasks"));
        } else {
            panic!("expected Command::Done");
        }

        // 2. Add task
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            "schedule add \"Daily Check\" \"every 1d\" Run healthcheck",
            &mut sink,
        )
        .await
        .unwrap();
        let task_id = if let Command::Done(txt) = res {
            assert!(txt.contains("Created scheduled task 'Daily Check'"));
            let start = txt.find('[').unwrap() + 1;
            let end = txt.find(']').unwrap();
            txt[start..end].to_string()
        } else {
            panic!("expected Command::Done");
        };

        // 3. List shows the task
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            "schedule list",
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Daily Check"));
            assert!(txt.contains("active"));
        } else {
            panic!("expected Command::Done");
        }

        // 4. Pause task
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            &format!("schedule pause {task_id}"),
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Paused task"));
        } else {
            panic!("expected Command::Done");
        }

        // 5. Resume task
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            &format!("schedule resume {task_id}"),
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Resumed task"));
        } else {
            panic!("expected Command::Done");
        }

        // 6. Delete task
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            &format!("schedule delete {task_id}"),
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Deleted scheduled task"));
        } else {
            panic!("expected Command::Done");
        }

        // 7. Starters command lists templates
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            "schedule starters",
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Starter Automations"));
            assert!(txt.contains("morning_brief"));
            assert!(txt.contains("repo_watcher"));
            assert!(txt.contains("weekly_report"));
        } else {
            panic!("expected Command::Done");
        }

        // 8. Install morning_brief
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            "schedule install morning_brief",
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Installed starter automation 'Morning brief'"));
        } else {
            panic!("expected Command::Done");
        }

        // 9. Seed command seeds all 3 starters idempotently
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            "schedule seed",
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Seeded 3 starter automations"));
        } else {
            panic!("expected Command::Done");
        }
    }

    #[tokio::test]
    async fn test_collections_and_index_commands() {
        let tmp = tempfile::tempdir().unwrap();
        let docs_dir = tmp.path().join("docs");
        std::fs::create_dir_all(&docs_dir).unwrap();
        std::fs::write(
            docs_dir.join("architecture.md"),
            "# Oblivion Agent\n\nModular multi-crate architecture.\n",
        )
        .unwrap();

        let (tx, _rx) = crate::app::channels();
        let approvals = crate::app::Approvals::new(tx);
        let tools = oblivion_tools::ToolBox::new(
            tmp.path(),
            oblivion_tools::Shell::Cmd,
            tmp.path().join(".snap"),
        );
        let mut a = Agent::new(
            oblivion_providers::Router::new(vec![]),
            tools,
            approvals.approver(),
            ApprovalMode::Ask,
            10,
            "system".into(),
        );
        let skills = SkillSet::default();
        let hub = McpHub::new(vec![]);
        let mut sink = |_e: AgentEvent| {};
        let store = oblivion_store::Store::in_memory().unwrap();

        // 1. Initial list empty
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            "collections list",
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("No document collections configured"));
        } else {
            panic!("expected Command::Done");
        }

        // 2. Add collection
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            &format!(
                "collections add \"Engineering Docs\" \"{}\"",
                docs_dir.to_string_lossy()
            ),
            &mut sink,
        )
        .await
        .unwrap();
        let col_id = if let Command::Done(txt) = res {
            assert!(txt.contains("Created collection 'Engineering Docs'"));
            let start = txt.find('[').unwrap() + 1;
            let end = txt.find(']').unwrap();
            txt[start..end].to_string()
        } else {
            panic!("expected Command::Done");
        };

        // 3. Index collection
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            &format!("collections index {col_id}"),
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Indexed collection 'Engineering Docs'"));
            assert!(txt.contains("1 scanned, 1 indexed"));
        } else {
            panic!("expected Command::Done");
        }

        // 4. Search
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            "collections search modular",
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("architecture.md"));
            assert!(txt.contains("Engineering Docs"));
        } else {
            panic!("expected Command::Done");
        }

        // 5. Test shorthand /index command
        let other_dir = tmp.path().join("papers");
        std::fs::create_dir_all(&other_dir).unwrap();
        std::fs::write(
            other_dir.join("paper.txt"),
            "Transformers are attention based models.\n",
        )
        .unwrap();

        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            &format!("index \"{}\"", other_dir.to_string_lossy()),
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Indexed 'papers'"));
            assert!(txt.contains("1 scanned, 1 indexed"));
        } else {
            panic!("expected Command::Done");
        }

        // 6. Delete collection
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            Some(&store),
            &format!("collections delete {col_id}"),
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Deleted collection"));
        } else {
            panic!("expected Command::Done");
        }
    }

    #[tokio::test]
    async fn test_hooks_command() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, _rx) = crate::app::channels();
        let approvals = crate::app::Approvals::new(tx);
        let tools = oblivion_tools::ToolBox::new(
            tmp.path(),
            oblivion_tools::Shell::Cmd,
            tmp.path().join(".snap"),
        );
        let mut a = Agent::new(
            oblivion_providers::Router::new(vec![]),
            tools,
            approvals.approver(),
            ApprovalMode::Ask,
            10,
            "system".into(),
        );

        a.set_hook_runner(oblivion_core::HookRunner::new(
            oblivion_core::HookSettings {
                enabled: true,
                definitions: vec![oblivion_core::HookEntry {
                    event: oblivion_core::HookEvent::PreTool,
                    tool: "shell".into(),
                    command: "echo pre-check".into(),
                    cwd: None,
                    timeout_secs: 5,
                    on_failure: oblivion_core::HookActionOnFailure::Block,
                    enabled: true,
                }],
            },
        ));

        let skills = SkillSet::default();
        let hub = McpHub::new(vec![]);
        let mut sink = |_e: AgentEvent| {};

        // 1. /hooks list shows configured hook
        let res = handle_command(&mut a, &skills, &hub, None, "hooks list", &mut sink)
            .await
            .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Tool hooks (ENABLED, 1 defined):"));
            assert!(txt.contains("pre_tool"));
            assert!(txt.contains("shell"));
            assert!(txt.contains("echo pre-check"));
        } else {
            panic!("expected Command::Done");
        }

        // 2. /hooks off disables hooks
        let res = handle_command(&mut a, &skills, &hub, None, "hooks off", &mut sink)
            .await
            .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Tool hooks DISABLED."));
            assert!(!a.hook_runner.settings.enabled);
        } else {
            panic!("expected Command::Done");
        }

        // 3. /hooks on re-enables hooks
        let res = handle_command(&mut a, &skills, &hub, None, "hooks on", &mut sink)
            .await
            .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Tool hooks ENABLED."));
            assert!(a.hook_runner.settings.enabled);
        } else {
            panic!("expected Command::Done");
        }
    }

    #[tokio::test]
    async fn test_gallery_command() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, _rx) = crate::app::channels();
        let approvals = crate::app::Approvals::new(tx);
        let tools = oblivion_tools::ToolBox::new(
            tmp.path(),
            oblivion_tools::Shell::Cmd,
            tmp.path().join(".snap"),
        );
        let mut a = Agent::new(
            oblivion_providers::Router::new(vec![]),
            tools,
            approvals.approver(),
            ApprovalMode::Ask,
            10,
            "system".into(),
        );

        let skills = SkillSet::default();
        let hub = McpHub::new(vec![]);
        let mut sink = |_e: AgentEvent| {};

        // 1. /gallery list shows skills and connectors
        let res = handle_command(&mut a, &skills, &hub, None, "gallery list", &mut sink)
            .await
            .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("refactor"));
            assert!(txt.contains("github"));
            assert!(txt.contains("DESCRIPTION"));
        } else {
            panic!("expected Command::Done");
        }

        // 2. /gallery preview shows permission details
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            None,
            "gallery preview refactor",
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Permissions preview for 'refactor':"));
            assert!(
                txt.contains("Shell Command Execution") || txt.contains("Modify Workspace Files")
            );
        } else {
            panic!("expected Command::Done");
        }
    }

    #[tokio::test]
    async fn test_eval_command() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, _rx) = crate::app::channels();
        let approvals = crate::app::Approvals::new(tx);
        let tools = oblivion_tools::ToolBox::new(
            tmp.path(),
            oblivion_tools::Shell::Cmd,
            tmp.path().join(".snap"),
        );
        let mut a = Agent::new(
            oblivion_providers::Router::new(vec![]),
            tools,
            approvals.approver(),
            oblivion_core::ApprovalMode::Ask,
            10,
            "test".to_string(),
        );
        let skills = SkillSet::default();
        let hub = McpHub::new(vec![]);
        let mut sink = |_e: AgentEvent| {};

        // 1. /eval report generates text report
        let res = handle_command(&mut a, &skills, &hub, None, "eval report", &mut sink)
            .await
            .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("WEEKLY PASS-RATE & QUALITY REPORT"));
            assert!(txt.contains("PASS RATE PER MODEL"));
            assert!(txt.contains("PASS RATE PER SKILL"));
        } else {
            panic!("expected Command::Done");
        }

        // 2. /eval failed returns recent failed runs list
        let res = handle_command(&mut a, &skills, &hub, None, "eval failed", &mut sink)
            .await
            .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("No recent failed") || txt.contains("RUN ID"));
        } else {
            panic!("expected Command::Done");
        }
    }

    #[tokio::test]
    async fn test_phone_command() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, _rx) = crate::app::channels();
        let approvals = crate::app::Approvals::new(tx);
        let tools = oblivion_tools::ToolBox::new(
            tmp.path(),
            oblivion_tools::Shell::Cmd,
            tmp.path().join(".snap"),
        );
        let mut a = Agent::new(
            oblivion_providers::Router::new(vec![]),
            tools,
            approvals.approver(),
            ApprovalMode::Ask,
            10,
            "system".into(),
        );

        let skills = SkillSet::default();
        let hub = McpHub::new(vec![]);
        let mut sink = |_e: AgentEvent| {};

        // 1. /phone pair outputs terminal QR and pairing link
        let res = handle_command(&mut a, &skills, &hub, None, "phone pair", &mut sink)
            .await
            .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Scan this QR code"));
            assert!(txt.contains("Pairing link:"));
            assert!(txt.contains("Pairing code:"));
        } else {
            panic!("expected Command::Done");
        }

        // 2. /phone status shows local LAN IP and devices count
        let res = handle_command(&mut a, &skills, &hub, None, "phone status", &mut sink)
            .await
            .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("Phone Link Status"));
            assert!(txt.contains("Paired devices:"));
        } else {
            panic!("expected Command::Done");
        }
    }

    #[tokio::test]
    async fn test_trace_command() {
        let _env_guard = crate::trace::TEST_ENV_LOCK.lock().await;
        let tmp = tempfile::tempdir().unwrap();
        let traces_dir = tmp.path().join("traces");
        std::fs::create_dir_all(&traces_dir).unwrap();
        std::env::set_var("OBLIVION_TRACES_DIR", &traces_dir);

        let tracer =
            crate::trace::Tracer::start(&traces_dir, "Trace command test run", tmp.path()).unwrap();
        let run_id = tracer.run_id.clone();
        tracer.record_model("groq/llama-3.3-70b");
        tracer.finish(1, 0, 100, 50, "done", None);

        let (tx, _rx) = crate::app::channels();
        let approvals = crate::app::Approvals::new(tx);
        let tools = oblivion_tools::ToolBox::new(
            tmp.path(),
            oblivion_tools::Shell::Cmd,
            tmp.path().join(".snap"),
        );
        let mut a = Agent::new(
            oblivion_providers::Router::new(vec![]),
            tools,
            approvals.approver(),
            ApprovalMode::Ask,
            10,
            "system".into(),
        );

        let skills = SkillSet::default();
        let hub = McpHub::new(vec![]);
        let mut sink = |_e: AgentEvent| {};

        // 1. /trace list lists recorded traces
        let res = handle_command(&mut a, &skills, &hub, None, "trace list", &mut sink)
            .await
            .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("RUN ID"));
            assert!(txt.contains(&run_id));
        } else {
            panic!("expected Command::Done");
        }

        // 2. /trace replay <run_id> produces step replay
        let res = handle_command(
            &mut a,
            &skills,
            &hub,
            None,
            &format!("trace replay {run_id}"),
            &mut sink,
        )
        .await
        .unwrap();
        if let Command::Done(txt) = res {
            assert!(txt.contains("TRACE REPLAY:"));
            assert!(txt.contains("Trace command test run"));
            assert!(txt.contains("Replay complete:"));
        } else {
            panic!("expected Command::Done");
        }
        std::env::remove_var("OBLIVION_TRACES_DIR");
    }
}
