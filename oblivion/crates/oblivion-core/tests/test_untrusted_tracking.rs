use oblivion_core::config::ApprovalMode;
use oblivion_core::voice::is_low_risk_action;
use oblivion_core::{Agent, Approver, Decision, Session};
use oblivion_providers::{Message, Router};
use oblivion_tools::{Risk, Shell, ToolBox};
use serde_json::json;
use std::path::Path;

struct NeverApprover;
impl Approver for NeverApprover {
    fn approve(&self, _tool: &str, _summary: &str) -> Decision {
        Decision::No
    }
}

fn create_test_agent(dir: &Path) -> Agent {
    let tools = ToolBox::new(dir, Shell::PowerShell, dir.join(".snap"));
    Agent::new(
        Router::new(vec![]),
        tools,
        Box::new(NeverApprover),
        ApprovalMode::Ask,
        5,
        "System prompt".into(),
    )
}

#[test]
fn test_untrusted_tracking_blocks_yolo_and_autoedit_modes() {
    let d = tempfile::tempdir().unwrap();
    let mut a = create_test_agent(d.path());

    let write_risk = Risk::Ask("write hello.txt".into());
    let write_args = json!({"path": "hello.txt", "content": "hello world"});
    let shell_risk = Risk::Ask("run: ls".into());
    let shell_args = json!({"command": "ls"});
    let browser_click_args = json!({"action": "click", "ref": "submit-button"});
    let browser_press_args = json!({"action": "press", "key": "Enter"});
    let computer_click_args = json!({"action": "click", "x": 100, "y": 200});

    // 1. In YOLO mode without untrusted content: all risky actions proceed without approval
    a.approval = ApprovalMode::Yolo;
    assert!(a
        .needs_approval("write_file", &write_risk, &write_args)
        .is_none());
    assert!(a
        .needs_approval("shell", &shell_risk, &shell_args)
        .is_none());
    assert!(a
        .needs_approval("browser", &Risk::Safe, &browser_click_args)
        .is_none());

    // 2. Untrusted outside content enters the session
    a.untrusted_content = true;
    a.untrusted_sources
        .push("web_fetch (https://malicious.org/payload)".into());

    // Even in YOLO mode, untrusted content MUST enforce approval for all risky actions!
    let q_write = a.needs_approval("write_file", &write_risk, &write_args);
    assert!(
        q_write.is_some(),
        "write_file must require approval in YOLO mode when untrusted"
    );
    assert!(q_write.unwrap().contains("outside untrusted content"));

    let q_shell = a.needs_approval("shell", &shell_risk, &shell_args);
    assert!(
        q_shell.is_some(),
        "shell must require approval in YOLO mode when untrusted"
    );
    assert!(q_shell.unwrap().contains("outside untrusted content"));

    let q_browser = a.needs_approval("browser", &Risk::Safe, &browser_click_args);
    assert!(
        q_browser.is_some(),
        "browser click must require approval when untrusted"
    );

    let q_press = a.needs_approval("browser", &Risk::Safe, &browser_press_args);
    assert!(
        q_press.is_some(),
        "browser press Enter must require approval when untrusted"
    );

    let q_comp = a.needs_approval("computer", &Risk::Safe, &computer_click_args);
    assert!(
        q_comp.is_some(),
        "computer click must require approval when untrusted"
    );

    // 3. In AutoEdit mode, edits inside the workspace also require approval when untrusted
    a.approval = ApprovalMode::AutoEdit;
    assert!(a
        .needs_approval("write_file", &write_risk, &write_args)
        .is_some());
    assert!(a
        .needs_approval(
            "edit_file",
            &Risk::Ask("edit hello.txt".into()),
            &json!({"path": "hello.txt"})
        )
        .is_some());

    // 4. always_allowed CANNOT bypass approval when untrusted content is present
    a.always_allow("write_file");
    a.always_allow("shell");
    assert!(a
        .needs_approval("write_file", &write_risk, &write_args)
        .is_some());
    assert!(a
        .needs_approval("shell", &shell_risk, &shell_args)
        .is_some());

    // 5. Read-only safe actions inside workspace still remain safe
    assert!(a
        .needs_approval("read_file", &Risk::Safe, &json!({"path": "hello.txt"}))
        .is_none());

    // 6. Clearing untrusted content restores normal YOLO approval bypass
    a.clear_untrusted();
    assert!(!a.is_untrusted_active());
    assert!(a.untrusted_sources().is_empty());
    a.approval = ApprovalMode::Yolo;
    assert!(a
        .needs_approval("write_file", &write_risk, &write_args)
        .is_none());
    assert!(a
        .needs_approval("shell", &shell_risk, &shell_args)
        .is_none());
}

#[test]
fn test_untrusted_tracking_session_roundtrip_and_resume() {
    let d = tempfile::tempdir().unwrap();
    let mut session = Session::new(d.path().to_path_buf());
    session.untrusted_content = true;
    session
        .untrusted_sources
        .push("knowledge_search (\"consensus\")".into());
    session.messages.push(Message::user("search for quorum"));

    // Serialize and deserialize JSON
    let json_bytes = serde_json::to_vec_pretty(&session).unwrap();
    let restored: Session = serde_json::from_slice(&json_bytes).unwrap();
    assert!(restored.untrusted_content);
    assert_eq!(restored.untrusted_sources.len(), 1);
    assert_eq!(
        restored.untrusted_sources[0],
        "knowledge_search (\"consensus\")"
    );

    // Resume agent with restored session
    let mut a = create_test_agent(d.path());
    assert!(!a.is_untrusted_active());
    a.resume(restored);
    assert!(a.is_untrusted_active());
    assert_eq!(a.untrusted_sources().len(), 1);
    assert_eq!(a.untrusted_sources()[0], "knowledge_search (\"consensus\")");
}

#[test]
fn test_voice_approval_refuses_untrusted_action() {
    // Regular safe action is allowed for voice
    assert!(is_low_risk_action("read_file", "read doc.txt"));
    assert!(is_low_risk_action("web_fetch", "fetch https://docs.rs"));

    // Action requiring approval because untrusted content entered MUST be rejected by voice
    assert!(!is_low_risk_action(
        "read_file",
        "read file.txt [approval required: outside untrusted content entered this session]"
    ));
    assert!(!is_low_risk_action(
        "web_fetch",
        "fetch https://example.com [approval required: outside untrusted content entered this session]"
    ));
}

#[tokio::test]
async fn test_toolbox_execute_flags_untrusted_content() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let tb = ToolBox::new(root, Shell::PowerShell, root.join(".snap"));

    // 1. Writing and reading local code file inside workspace is NOT untrusted
    std::fs::write(root.join("code.rs"), "fn main() {}").unwrap();
    let out_local = tb.execute("read_file", &json!({"path": "code.rs"})).await;
    assert!(!out_local.is_error);
    assert!(
        !out_local.untrusted,
        "local code file inside root should not be untrusted"
    );

    // 2. Reading external document file (.pdf, .docx, .html) flags untrusted
    std::fs::write(root.join("external.pdf"), "%PDF-1.4 dummy").unwrap();
    let out_doc = tb
        .execute("read_file", &json!({"path": "external.pdf"}))
        .await;
    assert!(!out_doc.is_error);
    assert!(
        out_doc.untrusted,
        "external document file should be flagged as untrusted"
    );

    // 3. Reading file outside workspace root flags untrusted
    let outside_dir = tempfile::tempdir().unwrap();
    let outside_file = outside_dir.path().join("outside.txt");
    std::fs::write(&outside_file, "outside content").unwrap();
    let out_outside = tb
        .execute(
            "read_file",
            &json!({"path": outside_file.to_str().unwrap()}),
        )
        .await;
    assert!(!out_outside.is_error);
    assert!(
        out_outside.untrusted,
        "reading file outside workspace should be flagged untrusted"
    );
}
