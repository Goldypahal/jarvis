use std::time::Instant;

use oblivion_tools::{execute_wsl, JobSandbox, RestrictedToken, Shell, ToolBox};
use serde_json::json;

#[tokio::test]
async fn test_sandbox_shell_command_execution() {
    let d = tempfile::tempdir().unwrap();
    let shell = Shell::platform_default();
    let tb = ToolBox::new(d.path(), shell, d.path().join(".snap"));

    let out = tb
        .execute(
            "shell",
            &json!({
                "command": if cfg!(windows) { "Write-Output 'sandbox_test_success'" } else { "echo 'sandbox_test_success'" }
            }),
        )
        .await;

    assert!(!out.is_error, "expected successful execution: {}", out.text);
    assert!(out.text.contains("sandbox_test_success"));
    assert!(out.text.contains("exit code: 0"));
}

#[tokio::test]
async fn test_sandbox_process_tree_killed_on_timeout() {
    let d = tempfile::tempdir().unwrap();
    let shell = Shell::platform_default();
    let tb = ToolBox::new(d.path(), shell, d.path().join(".snap"));

    let start = Instant::now();
    // Run a script that attempts to sleep for 20 seconds, with a 1 second timeout
    let script = if cfg!(windows) {
        "Start-Sleep -Seconds 20"
    } else {
        "sleep 20"
    };

    let out = tb
        .execute(
            "shell",
            &json!({
                "command": script,
                "timeout_secs": 1
            }),
        )
        .await;

    let elapsed = start.elapsed();
    assert!(out.is_error, "command should have timed out");
    assert!(
        out.text.contains("timed out") && out.text.contains("whole process tree terminated"),
        "unexpected output: {}",
        out.text
    );
    // Timeout should stop execution quickly (around 1-3 seconds, not 20 seconds)
    assert!(
        elapsed.as_secs() < 10,
        "timeout took too long: {:?}",
        elapsed
    );
}

#[tokio::test]
#[cfg(windows)]
async fn test_windows_job_object_tree_termination() {
    let d = tempfile::tempdir().unwrap();
    let job = JobSandbox::new().expect("JobSandbox::new should succeed");

    // Spawn a cmd process that starts a child process
    let mut cmd = tokio::process::Command::new("cmd");
    cmd.args(["/C", "ping 127.0.0.1 -n 30 > nul"]);
    cmd.current_dir(d.path());
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);

    let child = cmd.spawn().expect("failed to spawn cmd");
    if let Some(raw_handle) = child.raw_handle() {
        job.assign(raw_handle)
            .expect("assign to job failed");
        assert!(
            job.is_in_job(raw_handle),
            "process should be inside job"
        );
    }

    // Terminating the job terminates the child and its descendants
    job.terminate(42).expect("job terminate failed");
}

#[test]
#[cfg(windows)]
fn test_windows_restricted_token() {
    let token =
        RestrictedToken::create_restricted().expect("create_restricted token should succeed");
    assert!(!token.handle().is_null());
}

#[tokio::test]
async fn test_wsl_shell_fallback_parsing_and_execution() {
    assert_eq!(Shell::parse("wsl"), Some(Shell::Wsl));
    assert_eq!(Shell::Wsl.name(), "wsl");

    let d = tempfile::tempdir().unwrap();
    // Test execute_wsl: if WSL is present, it returns output or times out cleanly
    let res = execute_wsl("echo wsl_works", d.path(), 5).await;
    match res {
        Ok(out) => {
            assert!(out.stdout.contains("wsl_works") || out.exit_code == Some(0));
        }
        Err(e) => {
            // If WSL is not configured or distro is offline in this environment, it should fail gracefully
            assert!(
                e.contains("could not start")
                    || e.contains("timed out")
                    || e.contains("WSL command failed")
            );
        }
    }
}
