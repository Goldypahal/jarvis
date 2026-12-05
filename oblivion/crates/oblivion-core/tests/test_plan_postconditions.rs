use oblivion_core::config::ApprovalMode;
use oblivion_core::plan::{ExecutionPlan, PlanStep, Postcondition};
use oblivion_core::run::{RunState, StopReason};
use oblivion_core::{Agent, Approver, Decision};
use oblivion_policy::Risk;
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
fn complex_request_builds_inspectable_plan() {
    let plan = ExecutionPlan::from_request(
        "Read Cargo.toml, then inspect src/lib.rs and write summary.md",
        2,
    )
    .expect("multi-step request should produce plan");

    assert!(!plan.objective.is_empty());
    assert!(plan.steps.len() >= 2);
    assert!(plan.steps[1].dependencies.contains(&plan.steps[0].id));
    assert!(!plan.stop_conditions.is_empty());
    assert!(plan.steps.iter().any(|s| s.risk >= Risk::Medium));

    // Simple 1-step request below threshold returns None
    assert!(ExecutionPlan::from_request("Say hello", 2).is_none());
}

#[tokio::test]
async fn fabricated_model_claim_is_rejected_by_postcondition_verification() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        // Model lies and claims it wrote output.txt without calling any write tool
        let body = "data: {\"choices\":[{\"delta\":{\"content\":\"Done! I created output.txt.\"}}]}\n\ndata: [DONE]\n\n";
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
            stream_usage: false,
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
    agent.active_plan = Some(ExecutionPlan {
        objective: "Create output.txt".into(),
        steps: vec![PlanStep {
            id: "step-1".into(),
            title: "Write output.txt".into(),
            dependencies: vec![],
            risk: Risk::Medium,
            expected_artifact: Some("output.txt".into()),
            completed: false,
        }],
        stop_conditions: vec!["output.txt exists".into()],
        postconditions: vec![Postcondition::FileExists {
            path: "output.txt".into(),
        }],
        revisions: Vec::new(),
    });

    let mut noop = |_e| {};
    let summary = agent
        .run_turn("Create output.txt", &mut noop)
        .await
        .unwrap();
    assert_eq!(summary.state, RunState::Failed);
    assert!(matches!(
        summary.stop_reason,
        StopReason::PostconditionFailed { .. }
    ));
}

#[tokio::test]
async fn satisfied_postconditions_allow_completed_state() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let chunks = [
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"write_file\",\"arguments\":\"{\\\"path\\\":\\\"output.txt\\\",\\\"content\\\":\\\"verified-content\\\"}\"}}]}}]}\n\ndata: [DONE]\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Created output.txt\"}}]}\n\ndata: [DONE]\n\n",
        ];
        for body in chunks {
            let (mut sock, _) = listener.accept().await.unwrap();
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
            stream_usage: false,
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
    agent.active_plan = Some(ExecutionPlan {
        objective: "Create output.txt".into(),
        steps: vec![],
        stop_conditions: vec!["output.txt exists".into()],
        postconditions: vec![
            Postcondition::FileExists {
                path: "output.txt".into(),
            },
            Postcondition::FileContains {
                path: "output.txt".into(),
                substring: "verified-content".into(),
            },
            Postcondition::ToolSucceeded {
                tool_name: "write_file".into(),
            },
            Postcondition::NonEmptyAnswer,
        ],
        revisions: Vec::new(),
    });

    let mut noop = |_e| {};
    let summary = agent
        .run_turn("Create output.txt", &mut noop)
        .await
        .unwrap();
    assert_eq!(summary.state, RunState::Completed);
    assert_eq!(summary.stop_reason, StopReason::Completed);
}
