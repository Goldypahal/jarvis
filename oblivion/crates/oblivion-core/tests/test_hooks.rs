use oblivion_core::agent::{Agent, Approver, Decision};
use oblivion_core::config::ApprovalMode;
use oblivion_core::hook::{HookActionOnFailure, HookEntry, HookEvent, HookRunner, HookSettings};
use oblivion_providers::{ProviderConfig, Router, Target};
use oblivion_tools::{Shell, ToolBox};
use serde_json::json;
use std::sync::Arc;

struct AllowAllApprover;
impl Approver for AllowAllApprover {
    fn approve(&self, _tool: &str, _summary: &str) -> Decision {
        Decision::Yes
    }
}

fn create_test_agent(workspace: &std::path::Path, hooks: HookSettings) -> Agent {
    let target = Target::new(
        Arc::new(ProviderConfig {
            name: "fake".into(),
            base_url: "http://127.0.0.1:9".into(),
            api_key: None,
            headers: vec![],
            stream_usage: false,
        }),
        "fake-model",
    );
    let router = Router::new(vec![target]);

    let snap = workspace.join(".snapshots");
    let tools = ToolBox::new(workspace.to_path_buf(), Shell::platform_default(), snap);
    let mut agent = Agent::new(
        router,
        tools,
        Box::new(AllowAllApprover),
        ApprovalMode::Yolo,
        10,
        "System prompt".into(),
    );
    agent.set_hook_runner(HookRunner::new(hooks));
    agent
}

#[tokio::test]
async fn test_pre_hook_blocks_file_write() {
    let tmp = tempfile::tempdir().unwrap();
    let target_file = tmp.path().join("should_never_exist.txt");

    let hooks = HookSettings {
        enabled: true,
        definitions: vec![HookEntry {
            event: HookEvent::PreTool,
            tool: "write_file".into(),
            command: "echo Disallowed file write operation & exit 1".into(),
            cwd: None,
            timeout_secs: 5,
            on_failure: HookActionOnFailure::Block,
            enabled: true,
        }],
    };

    let agent = create_test_agent(tmp.path(), hooks);
    let args = json!({
        "path": target_file.to_string_lossy(),
        "content": "malicious content"
    });

    let res = agent.hook_runner.run_pre("write_file", &args, tmp.path());
    assert!(res.is_err());
    let err = res.unwrap_err();
    assert!(err.contains("Disallowed file write operation"));
    assert!(
        !target_file.exists(),
        "Target file must not have been created"
    );
}

#[tokio::test]
async fn test_pre_hook_warn_permits_execution() {
    let tmp = tempfile::tempdir().unwrap();

    let hooks = HookSettings {
        enabled: true,
        definitions: vec![HookEntry {
            event: HookEvent::PreTool,
            tool: "read_file".into(),
            command: "echo Warning: read auditing enabled & exit 1".into(),
            cwd: None,
            timeout_secs: 5,
            on_failure: HookActionOnFailure::Warn,
            enabled: true,
        }],
    };

    let agent = create_test_agent(tmp.path(), hooks);
    let args = json!({ "path": "test.txt" });

    let res = agent.hook_runner.run_pre("read_file", &args, tmp.path());
    assert!(res.is_ok());
    let warnings = res.unwrap();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("read auditing enabled"));
}

#[tokio::test]
async fn test_post_hook_receives_env_vars_and_runs() {
    let tmp = tempfile::tempdir().unwrap();
    let log_file = tmp.path().join("post_hook_log.txt");
    let clean_path = log_file.to_string_lossy().replace(r"\\?\", "");
    let cmd = format!("echo test_success > {}", clean_path);

    let hooks = HookSettings {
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
    };

    let agent = create_test_agent(tmp.path(), hooks);
    let args = json!({ "path": "out.txt", "content": "test" });

    let res = agent
        .hook_runner
        .run_post("write_file", &args, "Wrote 4 bytes", false, tmp.path());
    assert!(res.is_ok(), "res was err: {:?}", res.as_ref().err());
    assert!(
        log_file.exists(),
        "Log file created by post-hook should exist"
    );

    let content = std::fs::read_to_string(&log_file).unwrap();
    assert!(content.contains("test_success"));
}

#[tokio::test]
async fn test_disabled_hooks_are_skipped() {
    let tmp = tempfile::tempdir().unwrap();

    let hooks = HookSettings {
        enabled: false, // Disabled globally
        definitions: vec![HookEntry {
            event: HookEvent::PreTool,
            tool: "write_file".into(),
            command: "exit 1".into(),
            cwd: None,
            timeout_secs: 5,
            on_failure: HookActionOnFailure::Block,
            enabled: true,
        }],
    };

    let agent = create_test_agent(tmp.path(), hooks);
    let args = json!({ "path": "file.txt", "content": "ok" });

    let res = agent.hook_runner.run_pre("write_file", &args, tmp.path());
    assert!(
        res.is_ok(),
        "Disabled hook runner must not block tool calls"
    );
}
