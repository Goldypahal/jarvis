use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use oblivion_workflows::{
    RetryPolicy, WorkflowDefinition, WorkflowEngine, WorkflowRunState, WorkflowStep, WorkflowStore,
};
use serde_json::json;

fn step(id: &str, deps: &[&str]) -> WorkflowStep {
    WorkflowStep {
        id: id.to_string(),
        name: format!("Step {id}"),
        action: format!("act_{id}"),
        params: json!({}),
        depends_on: deps.iter().map(|s| (*s).to_string()).collect(),
        timeout_secs: Some(30),
        requires_approval: false,
        retry: RetryPolicy::default(),
        compensate_action: None,
    }
}

#[test]
fn bounded_parallel_execution_respects_max_concurrency_and_dependencies() {
    let store = WorkflowStore::in_memory().unwrap();
    let def = WorkflowDefinition::new(
        "wf-fanout",
        1,
        "Fanout",
        "",
        vec![
            step("start", &[]),
            step("b1", &["start"]),
            step("b2", &["start"]),
            step("b3", &["start"]),
            step("b4", &["start"]),
            step("join", &["b1", "b2", "b3", "b4"]),
        ],
    );
    store.save_definition(&def).unwrap();
    store.create_run("run-par-1", &def, json!({})).unwrap();

    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));

    let active_c = active.clone();
    let peak_c = peak.clone();

    let run = WorkflowEngine::execute_run_parallel(
        &store,
        &def,
        "run-par-1",
        2,
        move |s, _attempt| {
            let cur = active_c.fetch_add(1, Ordering::SeqCst) + 1;
            peak_c.fetch_max(cur, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(30));
            active_c.fetch_sub(1, Ordering::SeqCst);
            Ok(json!({ "step": s.id }))
        },
        |_, _| Ok(()),
    )
    .unwrap();

    assert_eq!(run.state, WorkflowRunState::Completed);
    let max_seen = peak.load(Ordering::SeqCst);
    assert_eq!(
        max_seen, 2,
        "expected peak concurrency == 2 (bounded), got {max_seen}"
    );
}
