//! Pre-tool and post-tool hooks defined in config (Month 9).
//!
//! Hooks allow running custom scripts or commands before and after tool calls:
//! - `pre_tool`: check arguments, enforce project boundaries, run security linters.
//!   Can block tool execution with an error or warn.
//! - `post_tool`: format on save (e.g. rustfmt, black, prettier), run test checks,
//!   log executions, or generate metadata.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookEvent {
    PreTool,
    PostTool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HookActionOnFailure {
    #[default]
    Block,
    Warn,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HookEntry {
    /// When the hook triggers: "pre_tool" or "post_tool"
    pub event: HookEvent,
    /// Tool filter: specific tool name (e.g. "write_file", "edit_file", "shell") or "*" for all tools
    #[serde(default = "default_hook_tool")]
    pub tool: String,
    /// Shell command or script to execute (e.g. "cargo fmt", "python scripts/lint.py")
    pub command: String,
    /// Working directory (optional; defaults to current workspace)
    #[serde(default)]
    pub cwd: Option<String>,
    /// Timeout in seconds (default 10)
    #[serde(default = "default_hook_timeout")]
    pub timeout_secs: u64,
    /// Action if hook fails (non-zero exit code): "block" (fail tool call) or "warn" (log warning and proceed)
    #[serde(default)]
    pub on_failure: HookActionOnFailure,
    /// Enabled flag
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_hook_tool() -> String {
    "*".into()
}

fn default_hook_timeout() -> u64 {
    10
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct HookSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub definitions: Vec<HookEntry>,
}

#[derive(Debug, Clone, Default)]
pub struct HookRunner {
    pub settings: HookSettings,
}

impl HookRunner {
    pub fn new(settings: HookSettings) -> Self {
        Self { settings }
    }

    pub fn is_enabled(&self) -> bool {
        self.settings.enabled && !self.settings.definitions.is_empty()
    }

    pub fn matches_tool(pattern: &str, tool: &str) -> bool {
        if pattern == "*" || pattern.is_empty() {
            true
        } else if pattern.contains(',') {
            pattern
                .split(',')
                .map(str::trim)
                .any(|p| p == tool || p == "*")
        } else {
            pattern == tool
        }
    }

    /// Run pre-tool hooks synchronously.
    /// Returns Ok(warnings) if all hooks pass or are configured to warn.
    /// Returns Err(error_message) if a hook fails and is configured to block.
    pub fn run_pre(
        &self,
        tool: &str,
        args: &Value,
        workspace: &Path,
    ) -> Result<Vec<String>, String> {
        if !self.settings.enabled {
            return Ok(Vec::new());
        }

        let mut warnings = Vec::new();
        let args_str = args.to_string();

        for hook in &self.settings.definitions {
            if !hook.enabled || hook.event != HookEvent::PreTool {
                continue;
            }
            if !Self::matches_tool(&hook.tool, tool) {
                continue;
            }

            let cwd = hook
                .cwd
                .as_deref()
                .map(PathBuf::from)
                .unwrap_or_else(|| workspace.to_path_buf());

            let mut cmd = if cfg!(windows) {
                let mut c = Command::new("cmd");
                c.args(["/C", &hook.command]);
                c
            } else {
                let mut c = Command::new("sh");
                c.args(["-c", &hook.command]);
                c
            };

            cmd.current_dir(&cwd);
            cmd.env("OBLIVION_HOOK_EVENT", "pre_tool");
            cmd.env("OBLIVION_TOOL_NAME", tool);
            cmd.env("OBLIVION_TOOL_ARGS", &args_str);
            cmd.env("OBLIVION_WORKSPACE", workspace.to_string_lossy().as_ref());

            let output = match cmd.output() {
                Ok(out) => out,
                Err(e) => {
                    let err = format!("Pre-tool hook '{}' failed to execute: {e}", hook.command);
                    match hook.on_failure {
                        HookActionOnFailure::Block => return Err(err),
                        HookActionOnFailure::Warn => {
                            warnings.push(err);
                            continue;
                        }
                    }
                }
            };

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let detail = if !stderr.is_empty() {
                    stderr
                } else if !stdout.is_empty() {
                    stdout
                } else {
                    format!("exit code {:?}", output.status.code())
                };

                let err = format!("Pre-tool hook blocked '{}' call: {}", tool, detail);
                match hook.on_failure {
                    HookActionOnFailure::Block => return Err(err),
                    HookActionOnFailure::Warn => warnings.push(err),
                }
            }
        }

        Ok(warnings)
    }

    /// Run post-tool hooks synchronously.
    /// Returns Ok(warnings) if all hooks pass or are configured to warn.
    /// Returns Err(error_message) if a hook fails and is configured to block.
    pub fn run_post(
        &self,
        tool: &str,
        args: &Value,
        output_text: &str,
        is_error: bool,
        workspace: &Path,
    ) -> Result<Vec<String>, String> {
        if !self.settings.enabled {
            return Ok(Vec::new());
        }

        let mut warnings = Vec::new();
        let args_str = args.to_string();

        for hook in &self.settings.definitions {
            if !hook.enabled || hook.event != HookEvent::PostTool {
                continue;
            }
            if !Self::matches_tool(&hook.tool, tool) {
                continue;
            }

            let cwd = hook
                .cwd
                .as_deref()
                .map(PathBuf::from)
                .unwrap_or_else(|| workspace.to_path_buf());

            let mut cmd = if cfg!(windows) {
                let mut c = Command::new("cmd");
                c.args(["/C", &hook.command]);
                c
            } else {
                let mut c = Command::new("sh");
                c.args(["-c", &hook.command]);
                c
            };

            cmd.current_dir(&cwd);
            cmd.env("OBLIVION_HOOK_EVENT", "post_tool");
            cmd.env("OBLIVION_TOOL_NAME", tool);
            cmd.env("OBLIVION_TOOL_ARGS", &args_str);
            cmd.env("OBLIVION_TOOL_OUTPUT", output_text);
            cmd.env(
                "OBLIVION_TOOL_ERROR",
                if is_error { "true" } else { "false" },
            );
            cmd.env("OBLIVION_WORKSPACE", workspace.to_string_lossy().as_ref());

            let output = match cmd.output() {
                Ok(out) => out,
                Err(e) => {
                    let err = format!("Post-tool hook '{}' failed to execute: {e}", hook.command);
                    match hook.on_failure {
                        HookActionOnFailure::Block => return Err(err),
                        HookActionOnFailure::Warn => {
                            warnings.push(err);
                            continue;
                        }
                    }
                }
            };

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let detail = if !stderr.is_empty() {
                    stderr
                } else if !stdout.is_empty() {
                    stdout
                } else {
                    format!("exit code {:?}", output.status.code())
                };

                let err = format!("Post-tool hook error for '{}': {}", tool, detail);
                match hook.on_failure {
                    HookActionOnFailure::Block => return Err(err),
                    HookActionOnFailure::Warn => warnings.push(err),
                }
            }
        }

        Ok(warnings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_hook_tool_matching() {
        assert!(HookRunner::matches_tool("*", "write_file"));
        assert!(HookRunner::matches_tool("", "shell"));
        assert!(HookRunner::matches_tool("write_file", "write_file"));
        assert!(!HookRunner::matches_tool("write_file", "edit_file"));
        assert!(HookRunner::matches_tool(
            "write_file, edit_file",
            "edit_file"
        ));
        assert!(!HookRunner::matches_tool("write_file, edit_file", "shell"));
    }

    #[test]
    fn test_pre_hook_blocks_execution() {
        let runner = HookRunner::new(HookSettings {
            enabled: true,
            definitions: vec![HookEntry {
                event: HookEvent::PreTool,
                tool: "shell".into(),
                command: "echo Security policy blocked action & exit 1".into(),
                cwd: None,
                timeout_secs: 5,
                on_failure: HookActionOnFailure::Block,
                enabled: true,
            }],
        });

        let tmp = tempfile::tempdir().unwrap();
        let res = runner.run_pre("shell", &json!({"command": "rm -rf /"}), tmp.path());
        assert!(res.is_err());
        let err = res.unwrap_err();
        assert!(err.contains("Pre-tool hook blocked 'shell' call"));
        assert!(err.contains("Security policy blocked action"));
    }

    #[test]
    fn test_pre_hook_warn_allows_execution() {
        let runner = HookRunner::new(HookSettings {
            enabled: true,
            definitions: vec![HookEntry {
                event: HookEvent::PreTool,
                tool: "shell".into(),
                command: "echo Non-fatal check warning & exit 1".into(),
                cwd: None,
                timeout_secs: 5,
                on_failure: HookActionOnFailure::Warn,
                enabled: true,
            }],
        });

        let tmp = tempfile::tempdir().unwrap();
        let res = runner.run_pre("shell", &json!({"command": "ls"}), tmp.path());
        assert!(res.is_ok());
        let warnings = res.unwrap();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("Non-fatal check warning"));
    }

    #[test]
    fn test_post_hook_executes_successfully() {
        let tmp = tempfile::tempdir().unwrap();
        let marker = tmp.path().join("post_hook_marker.txt");
        let clean_marker = marker.to_string_lossy().replace(r"\\?\", "");
        let cmd = format!("echo hook_success > {}", clean_marker);
        let runner = HookRunner::new(HookSettings {
            enabled: true,
            definitions: vec![HookEntry {
                event: HookEvent::PostTool,
                tool: "write_file".into(),
                command: cmd,
                cwd: None,
                timeout_secs: 5,
                on_failure: HookActionOnFailure::Block,
                enabled: true,
            }],
        });

        let res = runner.run_post(
            "write_file",
            &json!({"path": "test.txt", "content": "hello"}),
            "Saved 5 bytes",
            false,
            tmp.path(),
        );
        assert!(res.is_ok());
        assert!(
            marker.exists(),
            "Post-tool hook should have created marker file"
        );
    }
}
