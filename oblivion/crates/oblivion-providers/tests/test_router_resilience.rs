use std::sync::Arc;
use std::time::Duration;

use oblivion_providers::{CircuitState, Message, ProviderConfig, Router, StreamEvent, Target};

fn dummy_target(name: &str, port: u16) -> Target {
    Target::new(
        Arc::new(ProviderConfig {
            name: name.into(),
            base_url: format!("http://127.0.0.1:{port}"),
            api_key: None,
            headers: vec![],
            stream_usage: false,
        }),
        "m",
    )
}

#[tokio::test]
async fn circuit_breaker_opens_after_threshold_and_records_routing_trace() {
    let mut router = Router::new(vec![dummy_target("bad-prov", 9)])
        .with_circuit_breaker(2, Duration::from_secs(60));

    assert_eq!(router.circuit_state("bad-prov/m"), CircuitState::Closed);

    let msgs = vec![Message::user("hi")];
    let mut sink = |_: StreamEvent| {};

    // First failure -> still Closed (1/2)
    let _ = router.complete(&msgs, &[], &mut sink).await;
    assert_eq!(router.circuit_state("bad-prov/m"), CircuitState::Closed);

    // Second failure -> Open (2/2)
    // Clear cooldown for test so second call hits the provider again
    router.clear_cooldown("bad-prov/m");
    let _ = router.complete(&msgs, &[], &mut sink).await;
    assert_eq!(router.circuit_state("bad-prov/m"), CircuitState::Open);

    // Third call -> skipped immediately because circuit is Open, recorded in routing trace
    let err = router
        .complete(&msgs, &[], &mut sink)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("circuit open"), "{err}");

    let trace = router.last_routing_trace();
    assert_eq!(trace.len(), 1);
    assert_eq!(trace[0].target, "bad-prov/m");
    assert_eq!(trace[0].outcome, "skipped");
    assert!(trace[0].reason.contains("circuit open"));
}

#[tokio::test]
async fn cost_cap_blocks_requests_once_budget_exhausted_and_health_probe_reports_status() {
    let mut router = Router::new(vec![dummy_target("paid-prov", 9)]).with_cost_cap(1.00);
    router.record_spend(1.00);

    let msgs = vec![Message::user("hi")];
    let mut sink = |_: StreamEvent| {};
    let err = router
        .complete(&msgs, &[], &mut sink)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("cost cap reached"), "{err}");

    let probes = router.probe_health();
    assert_eq!(probes.len(), 1);
    assert_eq!(probes[0].label, "paid-prov/m");
    assert_eq!(probes[0].circuit, CircuitState::Closed);
}
