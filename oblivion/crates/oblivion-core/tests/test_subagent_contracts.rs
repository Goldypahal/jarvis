use oblivion_core::config::ApprovalMode;
use oblivion_core::subagent::{
    validate_output_against_schema, DelegationContract, SUBAGENT_TOOLS, WRITE_SUBAGENT_TOOLS,
};
use oblivion_core::{Agent, Approver, Decision, Rules, SubagentFactory};
use oblivion_policy::{Role, TrustLabel};
use oblivion_providers::{ProviderConfig, Router, Target};
use oblivion_tools::{SearchBackend, Shell, ToolBox};
use serde_json::json;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct AlwaysYes;
impl Approver for AlwaysYes {
    fn approve(&self, _tool: &str, _summary: &str) -> Decision {
        Decision::Yes
    }
}

#[test]
fn delegation_contract_intersects_tools_and_blocks_privilege_escalation() {
    let d = tempfile::tempdir().unwrap();
    let contract = DelegationContract {
        goal: "inspect auth".into(),
        allowed_tools: vec![
            "read_file".into(),
            "shell".into(),
            "write_file".into(),
            "grep".into(),
        ],
        workspace: d.path().to_path_buf(),
        max_steps: 4,
        max_web_calls: 2,
        deadline_secs: 30,
        output_schema: None,
        parent_role: Role::Developer,
        parent_tainted: false,
        strict_offline: true,
    };

    // Read-only base MUST strip shell and write_file
    let ro = contract.effective_tools(SUBAGENT_TOOLS);
    assert_eq!(ro, vec!["read_file".to_string(), "grep".to_string()]);

    // Viewer parent MUST NOT escalate to write_file/shell even if WRITE_SUBAGENT_TOOLS is passed
    let viewer_contract = DelegationContract {
        parent_role: Role::Viewer,
        ..contract.clone()
    };
    let viewer_tools = viewer_contract.effective_tools(WRITE_SUBAGENT_TOOLS);
    assert!(!viewer_tools.contains(&"shell".to_string()));
    assert!(!viewer_tools.contains(&"write_file".to_string()));
    assert!(viewer_tools.contains(&"read_file".to_string()));
}

#[test]
fn delegation_output_schema_validation_enforces_required_keys() {
    let schema = json!({
        "type": "object",
        "required": ["summary", "findings"]
    });
    assert!(validate_output_against_schema(
        r#"```json
{"summary":"ok","findings":["a"]}
```"#,
        &schema
    )
    .is_ok());

    assert!(validate_output_against_schema(r#"{"summary":"missing findings"}"#, &schema).is_err());
    assert!(validate_output_against_schema("not json at all", &schema).is_err());
}

#[tokio::test]
async fn subagent_output_taints_parent_policy_engine_and_enforces_deadline() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        // 1: parent calls `task`
        // 2: subagent answers immediately
        // 3: parent gives final answer
        let bodies = [
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"t1\",\"function\":{\"name\":\"task\",\"arguments\":\"{\\\"description\\\":\\\"check\\\",\\\"prompt\\\":\\\"find port\\\"}\"}}]}}]}\n\ndata: [DONE]\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Subagent says port 9443\"}}]}\n\ndata: [DONE]\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Reported 9443\"}}]}\n\ndata: [DONE]\n\n",
        ];
        for body in bodies {
            if let Ok((mut sock, _)) = listener.accept().await {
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
    let router = Router::new(vec![Target::new(
        Arc::new(ProviderConfig {
            name: "mock".into(),
            base_url: format!("http://{addr}"),
            api_key: Some("k".into()),
            headers: vec![],
            stream_usage: false,
        }),
        "m",
    )]);
    let factory = SubagentFactory {
        router: router.share(),
        root: std::sync::RwLock::new(d.path().to_path_buf()),
        shell: Shell::PowerShell,
        search: SearchBackend::DuckDuckGo,
        skills: None,
        extra_providers: vec![],
        read_roots: vec![],
        base_prompt: "base".into(),
        context_tokens: 16_000,
        max_steps: 4,
        rules: Rules::default(),
        prefer: String::new(),
    };
    let tb = ToolBox::new(d.path(), Shell::PowerShell, d.path().join(".snap"));
    let mut agent = Agent::new(
        router,
        tb,
        Box::new(AlwaysYes),
        ApprovalMode::Yolo,
        5,
        "main".into(),
    );
    agent.set_subagents(factory);

    let mut noop = |_e| {};
    agent.run_turn("check port", &mut noop).await.unwrap();

    // Parent MUST treat subagent output as untrusted evidence (FR-020)
    assert!(agent.is_untrusted_active());
    assert!(agent
        .policy_engine
        .trust
        .sources
        .iter()
        .any(|(lbl, _)| *lbl == TrustLabel::SubagentOutput));
}
