use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use oblivion_workflows::{
    RetryPolicy, StepRunState, WorkflowDefinition, WorkflowEngine, WorkflowRunState, WorkflowStep,
    WorkflowStore,
};
use serde_json::{json, Value};
use tempfile::tempdir;

fn make_step(id: &str, deps: &[&str], max_attempts: u32, compensate: Option<&str>) -> WorkflowStep {
    WorkflowStep {
        id: id.to_string(),
        name: format!("Step {id}"),
        action: format!("do_{id}"),
        params: json!({"step": id}),
        depends_on: deps.iter().map(|s| (*s).to_string()).collect(),
        timeout_secs: Some(30),
        requires_approval: false,
        retry: RetryPolicy {
            max_attempts,
            base_delay_ms: 10,
            max_delay_ms: 50,
            jitter_ms: 10,
        },
        compensate_action: compensate.map(|s| s.to_string()),
    }
}

#[test]
fn retry_policy_backoff_is_bounded_and_adds_jitter() {
    let policy = RetryPolicy {
        max_attempts: 5,
        base_delay_ms: 100,
        max_delay_ms: 350,
        jitter_ms: 25,
    };
    let d1 = policy.backoff_ms(1, "run-1:step-a");
    let d2 = policy.backoff_ms(2, "run-1:step-a");
    let d3 = policy.backoff_ms(3, "run-1:step-a");
    let d4 = policy.backoff_ms(4, "run-1:step-a");

    assert!((100..=125).contains(&d1));
    assert!((200..=225).contains(&d2));
    assert!(d3 <= 350, "backoff must be capped at max_delay_ms: {d3}");
    assert!(d4 <= 350, "backoff must be capped at max_delay_ms: {d4}");
}

#[test]
fn idempotency_prevents_duplicate_side_effects_and_resumes_after_crash() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("wf_resume.db");

    let def = WorkflowDefinition::new(
        "wf-resumable",
        1,
        "Resumable",
        "",
        vec![
            make_step("s1", &[], 2, None),
            make_step("s2", &["s1"], 3, None),
        ],
    );

    let s1_calls = Arc::new(AtomicUsize::new(0));
    let s2_calls = Arc::new(AtomicUsize::new(0));

    // First run: s1 succeeds, s2 fails on all 2 attempts? Simulate a crash after s1 completes
    // by persisting s1 via idempotency ledger and failing s2.
    {
        let store = WorkflowStore::open(&db_path).unwrap();
        store.save_definition(&def).unwrap();
        store.create_run("run-r1", &def, json!({})).unwrap();

        let s1c = s1_calls.clone();
        let s2c = s2_calls.clone();
        let run = WorkflowEngine::execute_run(
            &store,
            &def,
            "run-r1",
            move |step, _attempt| {
                if step.id == "s1" {
                    s1c.fetch_add(1, Ordering::SeqCst);
                    Ok(json!({"s1": "ok"}))
                } else {
                    s2c.fetch_add(1, Ordering::SeqCst);
                    Err("simulated crash".to_string())
                }
            },
            |_step, _out| Ok(()),
        )
        .unwrap();
        assert_eq!(run.state, WorkflowRunState::Failed);
        assert_eq!(s1_calls.load(Ordering::SeqCst), 1);
        assert_eq!(s2_calls.load(Ordering::SeqCst), 3);
    }

    // Reopen store after "restart": reset s2 to Pending and resume run-r1.
    // s1 must NOT be executed again (0 additional calls).
    {
        let store = WorkflowStore::open(&db_path).unwrap();
        let mut steps = store.list_step_runs("run-r1").unwrap();
        let s2 = steps.iter_mut().find(|s| s.step_id == "s2").unwrap();
        s2.state = StepRunState::Pending;
        s2.error = None;
        store.update_step_run(s2).unwrap();

        let s1c = s1_calls.clone();
        let s2c = s2_calls.clone();
        let run = WorkflowEngine::execute_run(
            &store,
            &def,
            "run-r1",
            move |step, _attempt| {
                if step.id == "s1" {
                    s1c.fetch_add(1, Ordering::SeqCst);
                    Ok(json!({"s1": "ok"}))
                } else {
                    s2c.fetch_add(1, Ordering::SeqCst);
                    Ok(json!({"s2": "recovered"}))
                }
            },
            |_step, _out| Ok(()),
        )
        .unwrap();
        assert_eq!(run.state, WorkflowRunState::Completed);
        assert_eq!(
            s1_calls.load(Ordering::SeqCst),
            1,
            "s1 must not re-execute on resume"
        );
        assert_eq!(s2_calls.load(Ordering::SeqCst), 4);
    }
}

#[test]
fn failure_triggers_reverse_order_compensation_for_completed_steps() {
    let store = WorkflowStore::in_memory().unwrap();
    let def = WorkflowDefinition::new(
        "wf-saga",
        1,
        "Saga",
        "",
        vec![
            make_step("reserve_a", &[], 1, Some("release_a")),
            make_step("reserve_b", &["reserve_a"], 1, Some("release_b")),
            make_step("charge_c", &["reserve_b"], 2, Some("refund_c")),
        ],
    );
    store.save_definition(&def).unwrap();
    store.create_run("run-saga", &def, json!({})).unwrap();

    let compensated = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let comp_clone = compensated.clone();

    let run = WorkflowEngine::execute_run(
        &store,
        &def,
        "run-saga",
        |step, _attempt| {
            if step.id == "charge_c" {
                Err("payment gateway declined".to_string())
            } else {
                Ok(json!({"reserved": step.id}))
            }
        },
        move |step, _out: Option<&Value>| {
            comp_clone
                .lock()
                .unwrap()
                .push(step.compensate_action.clone().unwrap());
            Ok(())
        },
    )
    .unwrap();

    assert_eq!(run.state, WorkflowRunState::Compensated);
    let comp_order = compensated.lock().unwrap().clone();
    assert_eq!(comp_order, vec!["release_b", "release_a"]);

    let steps: HashMap<String, StepRunState> = store
        .list_step_runs("run-saga")
        .unwrap()
        .into_iter()
        .map(|s| (s.step_id, s.state))
        .collect();
    assert_eq!(steps["reserve_a"], StepRunState::Compensated);
    assert_eq!(steps["reserve_b"], StepRunState::Compensated);
    assert_eq!(steps["charge_c"], StepRunState::Failed);
}
