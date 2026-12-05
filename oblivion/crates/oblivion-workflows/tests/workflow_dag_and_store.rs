use std::collections::HashSet;

use oblivion_workflows::{
    StepRunState, WorkflowDefinition, WorkflowError, WorkflowRunState, WorkflowStep, WorkflowStore,
};
use serde_json::json;
use tempfile::tempdir;

fn step(id: &str, deps: &[&str]) -> WorkflowStep {
    WorkflowStep {
        id: id.to_string(),
        name: format!("Step {id}"),
        action: "noop".to_string(),
        params: json!({}),
        depends_on: deps.iter().map(|s| (*s).to_string()).collect(),
        timeout_secs: Some(30),
        requires_approval: false,
        retry: Default::default(),
        compensate_action: None,
    }
}

#[test]
fn dag_validation_rejects_cycles_missing_deps_and_duplicates() {
    let empty = WorkflowDefinition::new("wf-empty", 1, "Empty", "", vec![]);
    assert!(matches!(empty.validate(), Err(WorkflowError::EmptySteps)));

    let dup = WorkflowDefinition::new("wf-dup", 1, "Dup", "", vec![step("a", &[]), step("a", &[])]);
    assert!(matches!(
        dup.validate(),
        Err(WorkflowError::DuplicateStepId(_))
    ));

    let missing = WorkflowDefinition::new("wf-missing", 1, "Missing", "", vec![step("a", &["z"])]);
    assert!(matches!(
        missing.validate(),
        Err(WorkflowError::MissingDependency { .. })
    ));

    let self_dep = WorkflowDefinition::new("wf-self", 1, "Self", "", vec![step("a", &["a"])]);
    assert!(matches!(
        self_dep.validate(),
        Err(WorkflowError::CycleDetected)
    ));

    let cycle = WorkflowDefinition::new(
        "wf-cycle",
        1,
        "Cycle",
        "",
        vec![step("a", &["b"]), step("b", &["a"])],
    );
    assert!(matches!(
        cycle.validate(),
        Err(WorkflowError::CycleDetected)
    ));
}

#[test]
fn topological_order_and_ready_steps_respect_dependencies() {
    let wf = WorkflowDefinition::new(
        "wf-diamond",
        1,
        "Diamond",
        "Fan-out and fan-in",
        vec![
            step("fetch", &[]),
            step("lint", &["fetch"]),
            step("test", &["fetch"]),
            step("report", &["lint", "test"]),
        ],
    );

    let order = wf.topological_order().unwrap();
    assert_eq!(order[0], "fetch");
    assert_eq!(order[3], "report");

    let mut done = HashSet::new();
    let ready0: Vec<_> = wf
        .ready_steps(&done)
        .into_iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(ready0, vec!["fetch"]);

    done.insert("fetch".to_string());
    let ready1: HashSet<_> = wf
        .ready_steps(&done)
        .into_iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(ready1, HashSet::from(["lint", "test"]));

    done.insert("lint".to_string());
    let ready2: Vec<_> = wf
        .ready_steps(&done)
        .into_iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(ready2, vec!["test"]);

    done.insert("test".to_string());
    let ready3: Vec<_> = wf
        .ready_steps(&done)
        .into_iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(ready3, vec!["report"]);
}

#[test]
fn workflow_store_persists_definitions_runs_and_step_runs_across_reopen() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("workflows.db");

    let wf = WorkflowDefinition::new(
        "wf-ci",
        1,
        "CI Pipeline",
        "Build and test",
        vec![step("checkout", &[]), step("cargo_test", &["checkout"])],
    );

    {
        let store = WorkflowStore::open(&db_path).unwrap();
        store.save_definition(&wf).unwrap();
        let loaded_def = store.get_definition("wf-ci", 1).unwrap().unwrap();
        assert_eq!(loaded_def.name, "CI Pipeline");
        assert_eq!(loaded_def.steps.len(), 2);

        let run = store
            .create_run("run-001", &wf, json!({"branch": "main"}))
            .unwrap();
        assert_eq!(run.state, WorkflowRunState::Queued);

        let mut steps = store.list_step_runs("run-001").unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].state, StepRunState::Pending);

        let checkout = steps.iter_mut().find(|s| s.step_id == "checkout").unwrap();
        checkout.state = StepRunState::Completed;
        checkout.attempt = 1;
        checkout.output = Some(json!({"ok": true}));
        store.update_step_run(checkout).unwrap();

        store
            .update_run_state("run-001", WorkflowRunState::Running, None, None)
            .unwrap();
    }

    // Reopen from disk to prove durability.
    let reopened = WorkflowStore::open(&db_path).unwrap();
    let run = reopened.get_run("run-001").unwrap().unwrap();
    assert_eq!(run.state, WorkflowRunState::Running);
    assert_eq!(run.input, json!({"branch": "main"}));

    let steps = reopened.list_step_runs("run-001").unwrap();
    let checkout = steps.iter().find(|s| s.step_id == "checkout").unwrap();
    assert_eq!(checkout.state, StepRunState::Completed);
    assert_eq!(checkout.attempt, 1);
    assert_eq!(checkout.output, Some(json!({"ok": true})));
}
