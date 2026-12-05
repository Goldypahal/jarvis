use std::sync::atomic::Ordering;

use oblivion_core::plan::{ExecutionPlan, PlanStep};
use oblivion_core::subagent::{DelegationRegistry, DelegationStatus};
use oblivion_policy::Risk;

#[test]
fn evidence_driven_plan_revision_preserves_completed_steps_and_requires_evidence() {
    let mut plan =
        ExecutionPlan::from_request("inspect repo, then run tests, then write report", 2).unwrap();
    plan.steps[0].completed = true;

    // Empty evidence must be rejected.
    let err = plan.revise("   ", "need extra step", vec![]).unwrap_err();
    assert!(err.contains("evidence"));

    let replacement = vec![
        PlanStep {
            id: "step-2".into(),
            title: "run targeted unit tests".into(),
            dependencies: vec!["step-1".into()],
            risk: Risk::Low,
            expected_artifact: None,
            completed: false,
        },
        PlanStep {
            id: "step-3".into(),
            title: "write report".into(),
            dependencies: vec!["step-2".into()],
            risk: Risk::Medium,
            expected_artifact: Some("report.md".into()),
            completed: false,
        },
    ];
    plan.revise(
        "cargo test output showed 2 failing tests in module X",
        "narrow test scope before reporting",
        replacement,
    )
    .unwrap();

    assert!(plan.steps[0].completed, "completed step must be preserved");
    assert_eq!(plan.steps[1].title, "run targeted unit tests");
    assert_eq!(plan.revisions.len(), 1);
    assert!(plan.revisions[0].evidence.contains("2 failing tests"));
}

#[test]
fn delegation_registry_supports_inspection_and_cancellation() {
    let reg = DelegationRegistry::new();
    let cancel_flag = reg.register("del-1", "analyze logs", Some("run-parent-1"));

    let rec = reg.inspect("del-1").unwrap();
    assert_eq!(rec.status, DelegationStatus::Running);
    assert_eq!(rec.parent_run_id.as_deref(), Some("run-parent-1"));
    assert!(!cancel_flag.load(Ordering::SeqCst));

    assert!(reg.cancel("del-1"));
    assert!(cancel_flag.load(Ordering::SeqCst));
    assert_eq!(
        reg.inspect("del-1").unwrap().status,
        DelegationStatus::Cancelled
    );
    assert_eq!(reg.list().len(), 1);
}
