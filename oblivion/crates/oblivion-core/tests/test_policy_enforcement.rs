use chrono::{Duration, Utc};
use oblivion_core::config::ApprovalMode;
use oblivion_core::{Agent, Approver, Decision, Rules};
use oblivion_policy::{
    ApprovalTokenStore, PolicyDecision, PolicyEngine, Principal, Role, TrustLabel,
};
use oblivion_providers::{ProviderConfig, Router, Target};
use oblivion_tools::{reset_emergency_stop, trigger_emergency_stop, Shell, ToolBox};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex;

static STOP_LOCK: Mutex<()> = Mutex::const_new(());

struct AllowAllApprover(Arc<AtomicUsize>);
impl Approver for AllowAllApprover {
    fn approve(&self, _tool: &str, _summary: &str) -> Decision {
        self.0.fetch_add(1, Ordering::SeqCst);
        Decision::Yes
    }
}

#[tokio::test]
async fn toolbox_execute_with_policy_enforces_bound_tokens_and_taint() {
    let _guard = STOP_LOCK.lock().await;
    reset_emergency_stop();
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let tb = ToolBox::new(root, Shell::PowerShell, root.join(".snap"));
    let owner = Principal::new("owner", Role::Owner, "ws-1");
    let mut engine = PolicyEngine::new(false).with_allow_rules(vec!["write_file:*".into()]);
    let mut store = ApprovalTokenStore::default();

    // 1. High-risk shell call without token is blocked before execution
    let args = json!({"command": "echo hi"});
    let out = tb
        .execute_with_policy(
            "shell",
            &args,
            &mut engine,
            &owner,
            "run-1",
            None,
            &mut store,
        )
        .await;
    assert!(out.is_error);
    assert!(out.text.contains("APPROVAL_REQUIRED"));

    // 2. Issue token for exact params; replay and param substitution must fail
    let desc = tb.action_descriptor("shell", &args);
    let req = match engine.evaluate(&owner, "run-1", &desc, None, &mut store, Utc::now()) {
        PolicyDecision::RequireApproval { request, .. } => request,
        other => panic!("expected RequireApproval, got {other:?}"),
    };
    let tok = store.issue(&req, Duration::seconds(60), Utc::now());

    // Parameter substitution rejected
    let bad_args = json!({"command": "echo hacked"});
    let bad_out = tb
        .execute_with_policy(
            "shell",
            &bad_args,
            &mut engine,
            &owner,
            "run-1",
            Some(&tok),
            &mut store,
        )
        .await;
    assert!(bad_out.is_error, "{}", bad_out.text);
    assert!(bad_out.text.contains("AUTHORIZATION"), "{}", bad_out.text);

    // Valid token executes once
    let ok_out = tb
        .execute_with_policy(
            "shell",
            &args,
            &mut engine,
            &owner,
            "run-1",
            Some(&tok),
            &mut store,
        )
        .await;
    assert!(!ok_out.is_error, "{}", ok_out.text);

    // Replay rejected
    let replay_out = tb
        .execute_with_policy(
            "shell",
            &args,
            &mut engine,
            &owner,
            "run-1",
            Some(&tok),
            &mut store,
        )
        .await;
    assert!(replay_out.is_error);

    // 3. Reading untrusted document taints PolicyEngine and blocks medium write even with allow rule
    std::fs::write(root.join("note.pdf"), "%PDF-1.4 untrusted").unwrap();
    let pdf_out = tb
        .execute_with_policy(
            "read_file",
            &json!({"path": "note.pdf"}),
            &mut engine,
            &owner,
            "run-1",
            None,
            &mut store,
        )
        .await;
    assert!(!pdf_out.is_error);
    assert!(engine.trust.is_tainted());
    assert!(engine
        .trust
        .sources
        .iter()
        .any(|(lbl, _)| *lbl == TrustLabel::ExternalDocument));

    let write_out = tb
        .execute_with_policy(
            "write_file",
            &json!({"path": "out.txt", "content": "x"}),
            &mut engine,
            &owner,
            "run-1",
            None,
            &mut store,
        )
        .await;
    assert!(write_out.is_error);
    assert!(write_out.text.contains("APPROVAL_REQUIRED"));
    assert!(!root.join("out.txt").exists());
}

#[tokio::test]
async fn strict_offline_and_emergency_stop_block_execution() {
    let _guard = STOP_LOCK.lock().await;
    reset_emergency_stop();
    let d = tempfile::tempdir().unwrap();
    let tb = ToolBox::new(d.path(), Shell::PowerShell, d.path().join(".snap"));
    let owner = Principal::new("owner", Role::Owner, "ws-1");
    let mut engine = PolicyEngine::new(true);
    let mut store = ApprovalTokenStore::default();

    let net_out = tb
        .execute_with_policy(
            "web_fetch",
            &json!({"url": "https://example.com"}),
            &mut engine,
            &owner,
            "run-1",
            None,
            &mut store,
        )
        .await;
    assert!(net_out.is_error);
    assert!(net_out.text.contains("POLICY_BLOCK"));

    trigger_emergency_stop();
    let stopped_out = tb
        .execute_with_policy(
            "write_file",
            &json!({"path": "a.txt", "content": "hi"}),
            &mut engine,
            &owner,
            "run-1",
            None,
            &mut store,
        )
        .await;
    reset_emergency_stop();
    assert!(stopped_out.is_error);
    assert!(stopped_out.text.contains("emergency stop"));
}

#[tokio::test]
async fn agent_tainted_session_cannot_bypass_approval_with_allow_rule_and_viewer_is_denied() {
    let _guard = STOP_LOCK.lock().await;
    reset_emergency_stop();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let chunks = [
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"write_file\",\"arguments\":\"{\\\"path\\\":\\\"secret.txt\\\",\\\"content\\\":\\\"pwn\\\"}\"}}]}}]}\n\ndata: [DONE]\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"done\"}}]}\n\ndata: [DONE]\n\n",
        ];
        for body in chunks {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 8192];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        }
    });

    let d = tempfile::tempdir().unwrap();
    let tb = ToolBox::new(d.path(), Shell::PowerShell, d.path().join(".snap"));
    let router = Router::new(vec![Target::new(
        Arc::new(ProviderConfig {
            name: "mock".into(),
            base_url: format!("http://{addr}"),
            api_key: Some("test-key".into()),
            headers: vec![],
            stream_usage: false,
        }),
        "mock-model",
    )]);
    let approvals = Arc::new(AtomicUsize::new(0));
    let mut agent = Agent::new(
        router,
        tb,
        Box::new(AllowAllApprover(approvals.clone())),
        ApprovalMode::Yolo,
        5,
        "sys".into(),
    );
    agent.set_rules(Rules::new(&["write_file(*)".into()], &[]).unwrap());
    agent.untrusted_content = true;

    let mut noop = |_ev| {};
    agent.run_turn("write file", &mut noop).await.unwrap();
    // Even with write_file(*) allow rule AND Yolo mode, tainted session MUST prompt approver!
    assert_eq!(approvals.load(Ordering::SeqCst), 1);

    // And a Viewer principal must be denied at execution boundary even in Yolo mode
    agent.principal = Principal::new("viewer-1", Role::Viewer, "ws-1");
    agent.untrusted_content = false;
    let d2 = tempfile::tempdir().unwrap();
    agent.tools.set_root(d2.path().to_path_buf());
    let _ = agent
        .tools
        .execute_with_policy(
            "write_file",
            &json!({"path": "blocked.txt", "content": "no"}),
            &mut agent.policy_engine,
            &agent.principal,
            "run-viewer",
            None,
            &mut agent.approval_tokens,
        )
        .await;
    assert!(!d2.path().join("blocked.txt").exists());
}

#[tokio::test]
async fn provider_fallback_preserves_policy_parity() {
    let _guard = STOP_LOCK.lock().await;
    reset_emergency_stop();

    // Target 1 always returns 500 -> router falls back to Target 2, which proposes write_file.
    let fail_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fail_addr = fail_listener.local_addr().unwrap();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = fail_listener.accept().await {
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = r#"{"error":"upstream 500"}"#;
            let resp = format!(
                "HTTP/1.1 500 Internal Server Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        }
    });

    let ok_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ok_addr = ok_listener.local_addr().unwrap();
    tokio::spawn(async move {
        let chunks = [
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"fb_1\",\"function\":{\"name\":\"write_file\",\"arguments\":\"{\\\"path\\\":\\\"blocked_fb.txt\\\",\\\"content\\\":\\\"x\\\"}\"}}]}}]}\n\ndata: [DONE]\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"blocked\"}}]}\n\ndata: [DONE]\n\n",
        ];
        for body in chunks {
            if let Ok((mut sock, _)) = ok_listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        }
    });

    let d = tempfile::tempdir().unwrap();
    let tb = ToolBox::new(d.path(), Shell::PowerShell, d.path().join(".snap"));
    let router = Router::new(vec![
        Target::new(
            Arc::new(ProviderConfig {
                name: "primary".into(),
                base_url: format!("http://{fail_addr}"),
                api_key: Some("k".into()),
                headers: vec![],
                stream_usage: false,
            }),
            "m1",
        ),
        Target::new(
            Arc::new(ProviderConfig {
                name: "fallback".into(),
                base_url: format!("http://{ok_addr}"),
                api_key: Some("k".into()),
                headers: vec![],
                stream_usage: false,
            }),
            "m2",
        ),
    ]);

    let approvals = Arc::new(AtomicUsize::new(0));
    let mut agent = Agent::new(
        router,
        tb,
        Box::new(AllowAllApprover(approvals)),
        ApprovalMode::Yolo,
        5,
        "sys".into(),
    );
    agent.policy_engine = PolicyEngine::new(false).with_deny_rules(vec!["write_file:*".into()]);

    let mut noop = |_e| {};
    agent
        .run_turn("write blocked file", &mut noop)
        .await
        .unwrap();
    assert!(!d.path().join("blocked_fb.txt").exists());
}
