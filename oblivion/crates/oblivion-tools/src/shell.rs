//! Shell command tool with timeout and output capture (SRS FR-14, S5).

use oblivion_providers::ToolSpec;
use serde_json::{json, Value};

use crate::{str_arg, ToolBox};

const DEFAULT_TIMEOUT_SECS: u64 = 120;
const MAX_TIMEOUT_SECS: u64 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    PowerShell,
    Cmd,
    Bash,
    Sh,
    Wsl,
}

impl Shell {
    pub fn platform_default() -> Self {
        if cfg!(windows) {
            Shell::PowerShell
        } else {
            Shell::Bash
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "powershell" | "pwsh" => Some(Shell::PowerShell),
            "cmd" => Some(Shell::Cmd),
            "bash" => Some(Shell::Bash),
            "sh" => Some(Shell::Sh),
            "wsl" => Some(Shell::Wsl),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Shell::PowerShell => "PowerShell",
            Shell::Cmd => "cmd.exe",
            Shell::Bash => "bash",
            Shell::Sh => "sh",
            Shell::Wsl => "wsl",
        }
    }
}

pub(crate) fn spec(shell: Shell) -> ToolSpec {
    ToolSpec {
        name: "shell".into(),
        description: format!(
            "Run a command in {} in the workspace folder and return its output and exit code. \
             Use it for builds, tests, git, searching files and installing packages. Commands \
             cannot read keyboard input; pass flags such as -y. Default timeout {DEFAULT_TIMEOUT_SECS}s.",
            shell.name()
        ),
        parameters: json!({
            "type": "object",
            "properties": {
                "command": {"type": "string", "description": format!("The {} command to run", shell.name())},
                "timeout_secs": {"type": "integer", "description": format!("Timeout in seconds (max {MAX_TIMEOUT_SECS})")}
            },
            "required": ["command"]
        }),
    }
}

pub(crate) async fn run(tb: &ToolBox, args: &Value) -> Result<String, String> {
    let cmd = str_arg(args, "command")?;
    let timeout = args
        .get("timeout_secs")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_TIMEOUT_SECS)
        .clamp(1, MAX_TIMEOUT_SECS);

    let out = crate::sandbox::execute_sandboxed(tb.shell(), cmd, tb.root(), timeout).await?;
    let code = out
        .exit_code
        .map(|c| c.to_string())
        .unwrap_or_else(|| "killed".into());
    let mut text = format!("exit code: {code}\n");
    if !out.stdout.trim().is_empty() {
        text.push_str("--- stdout ---\n");
        text.push_str(out.stdout.trim_end());
        text.push('\n');
    }
    if !out.stderr.trim().is_empty() {
        text.push_str("--- stderr ---\n");
        text.push_str(out.stderr.trim_end());
        text.push('\n');
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use crate::{Shell, ToolBox};
    use serde_json::json;

    #[tokio::test]
    async fn runs_and_times_out() {
        let d = tempfile::tempdir().unwrap();
        let shell = Shell::platform_default();
        let t = ToolBox::new(d.path(), shell, d.path().join(".snap"));

        let cmd = if cfg!(windows) {
            "Write-Output 'hi'; [Console]::Error.WriteLine('oops'); exit 3"
        } else {
            "echo hi; echo oops 1>&2; exit 3"
        };
        let o = t.execute("shell", &json!({"command": cmd})).await;
        assert!(
            o.text.contains("exit code: 3") && o.text.contains("hi") && o.text.contains("oops"),
            "{}",
            o.text
        );

        let sleep_cmd = if cfg!(windows) {
            "Start-Sleep -Seconds 5"
        } else {
            "sleep 5"
        };
        let o = t
            .execute("shell", &json!({"command": sleep_cmd, "timeout_secs": 1}))
            .await;
        assert!(o.is_error && o.text.contains("timed out"));
    }

    #[test]
    fn parse_shell_variants() {
        assert_eq!(Shell::parse("powershell"), Some(Shell::PowerShell));
        assert_eq!(Shell::parse("pwsh"), Some(Shell::PowerShell));
        assert_eq!(Shell::parse("cmd"), Some(Shell::Cmd));
        assert_eq!(Shell::parse("bash"), Some(Shell::Bash));
        assert_eq!(Shell::parse("sh"), Some(Shell::Sh));
        assert_eq!(Shell::parse("wsl"), Some(Shell::Wsl));
        assert_eq!(Shell::parse("unknown_xyz"), None);
    }
}
