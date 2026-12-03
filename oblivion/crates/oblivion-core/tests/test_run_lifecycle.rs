use oblivion_core::config::ApprovalMode;
use oblivion_core::run::{RunBudget, RunLifecycle, RunState, StopReason};
use oblivion_core::{Agent, AgentEvent, Approver, Decision};
use oblivion_providers::{ProviderConfig, Router, Target};
use oblivion_tools::{Shell, ToolBox};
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
fn lifecycle_validates_transitions_and_rejects_post_terminal() {
    let mut lc = RunLifecycle::new("run-1");
    assert_eq!(lc.state, RunState::Queued);
    assert!(lc.transition(RunState::Planning, "start").is_ok());
    assert!(lc.transition(RunState::Running, "executing").is_ok());
    assert!(lc.transition(RunState::WaitingApproval, "needs ok").is_ok());
    assert!(lc.transition(RunState::Running, "approved").is_ok());
    assert!(lc.transition(RunState::Completed, "done").is_ok());
    assert!(lc.state.is_terminal());

    // Terminal state cannot transition again
    assert!(lc.transition(RunState::Running, "invalid").is_err());
    assert_eq!(lc.transitions.len(), 5);
}

#[test]
fn budget_detects_token_tool_time_and_cost_limits() {
    let b = RunBudget {
        max_steps: 10,
        max_tokens: Some(100),
        max_duration_secs: Some(5),
        max_tool_calls: Some(2),
        max_parallelism: 3,
        max_cost_usd: Some(0.01),
    };
    assert!(b.check_exhausted(1, 50, 1, 1, 0.001).is_none());
    assert_eq!(
        b.check_exhausted(1, 100, 1, 1, 0.001),
        Some((StopReason::TokenBudgetExhausted, RunState::Partial))
    );
    assert_eq!(
        b.check_exhausted(1, 10, 6, 1, 0.001),
        Some((StopReason::TimeBudgetExhausted, RunState::TimedOut))
    );
    assert_eq!(
        b.check_exhausted(1, 10, 1, 2, 0.001),
        Some((StopReason::ToolCallBudgetExhausted, RunState::Partial))
    );
    assert_eq!(
        b.check_exhausted(1, 10, 1, 1, 0.02),
        Some((StopReason::CostBudgetExhausted, RunState::Partial))
    );
}

#[tokio::test]
async fn agent_enforces_token_budget_and_emits_terminal_state() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let body = "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"todo\",\"arguments\":\"{\\\"todos\\\":[]}\"}}]}}],\"usage\":{\"prompt_tokens\":80,\"completion_tokens\":40}}\n\ndata: [DONE]\n\n";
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
    });

    let d = tempfile::tempdir().unwrap();
    let tb = ToolBox::new(d.path(), Shell::PowerShell, d.path().join(".snap"));
    let router = Router::new(vec![Target::new(
        Arc::new(ProviderConfig {
            name: "mock".into(),
            base_url: format!("http://{addr}"),
            api_key: Some("k".into()),
            headers: vec![],
            stream_usage: true,
        }),
        "m",
    )]);
    let mut agent = Agent::new(
        router,
        tb,
        Box::new(AlwaysYes),
        ApprovalMode::Yolo,
        5,
        "sys".into(),
    );
    agent.run_budget.max_tokens = Some(100);

    let mut events = Vec::new();
    let summary = agent
        .run_turn("do work", &mut |e| events.push(e))
        .await
        .unwrap();
    assert!(!summary.run_id.is_empty());
    assert_eq!(summary.state, RunState::Partial);
    assert_eq!(summary.stop_reason, StopReason::TokenBudgetExhausted);
    assert!(events.iter().any(|e| matches!(
        e,
        AgentEvent::RunStateChanged {
            to: RunState::Partial,
            ..
        }
    )));
}
