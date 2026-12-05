use chrono::{TimeZone, Utc};
use oblivion_workflows::{
    verify_and_record_webhook, CronSchedule, RetryPolicy, StepRunState, WorkflowDefinition,
    WorkflowEngine, WorkflowPreview, WorkflowRunState, WorkflowStep, WorkflowStore,
};
use serde_json::json;

fn step(id: &str, deps: &[&str], requires_approval: bool) -> WorkflowStep {
    WorkflowStep {
        id: id.to_string(),
        name: format!("Step {id}"),
        action: format!("act_{id}"),
        params: json!({}),
        depends_on: deps.iter().map(|s| (*s).to_string()).collect(),
        timeout_secs: Some(30),
        requires_approval,
        retry: RetryPolicy::default(),
        compensate_action: None,
    }
}

#[test]
fn workflow_pauses_at_approval_step_and_resumes_after_approval() {
    let store = WorkflowStore::in_memory().unwrap();
    let def = WorkflowDefinition::new(
        "wf-deploy",
        1,
        "Deploy",
        "",
        vec![
            step("build", &[], false),
            step("deploy_prod", &["build"], true),
        ],
    );
    store.save_definition(&def).unwrap();
    store.create_run("run-app-1", &def, json!({})).unwrap();

    let paused = WorkflowEngine::execute_run(
        &store,
        &def,
        "run-app-1",
        |s, _| Ok(json!({"done": s.id})),
        |_, _| Ok(()),
    )
    .unwrap();
    assert_eq!(paused.state, WorkflowRunState::WaitingApproval);

    let steps = store.list_step_runs("run-app-1").unwrap();
    let build = steps.iter().find(|s| s.step_id == "build").unwrap();
    let deploy = steps.iter().find(|s| s.step_id == "deploy_prod").unwrap();
    assert_eq!(build.state, StepRunState::Completed);
    assert_eq!(deploy.state, StepRunState::WaitingApproval);

    WorkflowEngine::approve_step(&store, "run-app-1", "deploy_prod").unwrap();

    let resumed = WorkflowEngine::execute_run(
        &store,
        &def,
        "run-app-1",
        |s, _| Ok(json!({"done": s.id})),
        |_, _| Ok(()),
    )
    .unwrap();
    assert_eq!(resumed.state, WorkflowRunState::Completed);
}

#[test]
fn cron_schedule_parses_and_handles_dst_gap_safely() {
    let cron = CronSchedule::parse("30 2 * * *").unwrap();
    // Simulate a spring-forward gap where 02:00..02:59 local does not exist.
    // On a normal day, 02:30 fires at 02:30; during a 02:00->03:00 spring-forward gap,
    // `resolve_local_fire` shifts to 03:00 (first valid instant after gap) rather than skipping or crashing.
    let normal = Utc.with_ymd_and_hms(2026, 3, 7, 1, 0, 0).unwrap();
    let next = cron.next_after(normal).unwrap();
    assert_eq!(next, Utc.with_ymd_and_hms(2026, 3, 7, 2, 30, 0).unwrap());

    let resolved = CronSchedule::resolve_dst_spring_forward(next, true);
    assert_eq!(resolved, Utc.with_ymd_and_hms(2026, 3, 7, 3, 0, 0).unwrap());
}

#[test]
fn webhook_hmac_validation_accepts_valid_and_rejects_tampered_or_replayed() {
    let store = WorkflowStore::in_memory().unwrap();
    let secret = b"super-secret-signing-key";
    let body = br#"{"event":"pr.opened","id":42}"#;
    let now_ts = Utc::now().timestamp();
    let sig = oblivion_workflows::compute_hmac_sha256_hex(secret, now_ts, body);

    assert!(verify_and_record_webhook(
        &store,
        "wh-github",
        "deliv-1",
        now_ts,
        body,
        secret,
        &sig,
        300
    )
    .is_ok());

    // Replay with the same delivery_id must be rejected.
    let replay = verify_and_record_webhook(
        &store,
        "wh-github",
        "deliv-1",
        now_ts,
        body,
        secret,
        &sig,
        300,
    );
    assert!(replay.is_err());

    // Tampered body must be rejected.
    let tampered = verify_and_record_webhook(
        &store,
        "wh-github",
        "deliv-2",
        now_ts,
        br#"{"event":"pr.opened","id":99}"#,
        secret,
        &sig,
        300,
    );
    assert!(tampered.is_err());

    // Stale timestamp outside replay window must be rejected.
    let stale_ts = now_ts - 600;
    let stale_sig = oblivion_workflows::compute_hmac_sha256_hex(secret, stale_ts, body);
    let stale = verify_and_record_webhook(
        &store,
        "wh-github",
        "deliv-3",
        stale_ts,
        body,
        secret,
        &stale_sig,
        300,
    );
    assert!(stale.is_err());
}

#[test]
fn nl_workflow_preview_parses_steps_and_approval_gates_before_activation() {
    let def = WorkflowDefinition::from_natural_language(
        "wf-nl",
        "Release Check",
        "1. Run unit tests\n2. Build release binary\n3. Publish release [approval]",
    )
    .unwrap();
    def.validate().unwrap();
    let preview = WorkflowPreview::from_definition(&def);
    assert_eq!(preview.steps.len(), 3);
    assert_eq!(preview.approval_steps, vec!["step_3"]);
    assert!(preview.summary.contains("Run unit tests"));
    assert!(preview.summary.contains("approval"));
}
