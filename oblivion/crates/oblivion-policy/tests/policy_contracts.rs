use chrono::{Duration, Utc};
use oblivion_policy::{
    evaluate_egress, params_hash, ActionDescriptor, ApprovalTokenStore, EgressDecision,
    PolicyDecision, PolicyEngine, Principal, Risk, Role, Scope, TrustContext, TrustLabel,
};
use serde_json::json;

fn owner() -> Principal {
    Principal::new("local-owner", Role::Owner, "ws-default")
}

#[test]
fn deny_rule_beats_allow_rule() {
    let mut engine = PolicyEngine::new(false)
        .with_allow_rules(vec!["shell:*".into()])
        .with_deny_rules(vec!["shell:rm -rf /*".into()]);
    let mut store = ApprovalTokenStore::default();
    let act = ActionDescriptor {
        action: "shell".into(),
        target: "rm -rf /".into(),
        params: json!({"cmd": "rm -rf /"}),
        risk: Risk::Critical,
        required_scope: Scope::ExecuteShell,
        reversible: false,
        data_to_send: None,
    };

    let dec = engine.evaluate(&owner(), "run-1", &act, None, &mut store, Utc::now());
    assert!(matches!(dec, PolicyDecision::Deny { .. }));
}

#[test]
fn viewer_cannot_perform_side_effecting_actions() {
    let mut engine = PolicyEngine::new(false);
    let mut store = ApprovalTokenStore::default();
    let viewer = Principal::new("viewer-1", Role::Viewer, "ws-default");
    let act = ActionDescriptor {
        action: "write_file".into(),
        target: "notes.txt".into(),
        params: json!({"path": "notes.txt"}),
        risk: Risk::Medium,
        required_scope: Scope::WriteWorkspace,
        reversible: true,
        data_to_send: None,
    };

    let dec = engine.evaluate(&viewer, "run-1", &act, None, &mut store, Utc::now());
    assert!(matches!(dec, PolicyDecision::Deny { .. }));
}

#[test]
fn strict_offline_blocks_non_loopback_egress_but_allows_loopback() {
    assert_eq!(
        evaluate_egress(true, &[], "api.openai.com", false),
        EgressDecision::Deny {
            reason: "strict offline mode blocks non-loopback network egress to api.openai.com"
                .into()
        }
    );
    assert_eq!(
        evaluate_egress(true, &[], "127.0.0.1", true),
        EgressDecision::AllowLoopbackOnly
    );
    assert_eq!(
        evaluate_egress(false, &["api.groq.com".into()], "api.groq.com", false),
        EgressDecision::Allow
    );
}

#[test]
fn approval_token_is_one_time_and_bound_to_params_run_principal_and_expiry() {
    let mut engine = PolicyEngine::new(false);
    let mut store = ApprovalTokenStore::default();
    let now = Utc::now();
    let act = ActionDescriptor {
        action: "shell".into(),
        target: "cargo test".into(),
        params: json!({"cmd": "cargo test"}),
        risk: Risk::High,
        required_scope: Scope::ExecuteShell,
        reversible: false,
        data_to_send: None,
    };

    let req = match engine.evaluate(&owner(), "run-1", &act, None, &mut store, now) {
        PolicyDecision::RequireApproval { request, .. } => request,
        other => panic!("expected RequireApproval, got {other:?}"),
    };
    let tok = store.issue(&req, Duration::seconds(60), now);

    // Parameter substitution must fail
    let tampered = ActionDescriptor {
        params: json!({"cmd": "rm -rf ."}),
        ..act.clone()
    };
    assert!(matches!(
        engine.evaluate(&owner(), "run-1", &tampered, Some(&tok), &mut store, now),
        PolicyDecision::Deny { .. }
    ));

    // Cross-run reuse must fail
    assert!(matches!(
        engine.evaluate(&owner(), "run-2", &act, Some(&tok), &mut store, now),
        PolicyDecision::Deny { .. }
    ));

    // Cross-principal reuse must fail
    let other_user = Principal::new("other", Role::Operator, "ws-default");
    assert!(matches!(
        engine.evaluate(&other_user, "run-1", &act, Some(&tok), &mut store, now),
        PolicyDecision::Deny { .. }
    ));

    // Valid consumption succeeds once
    assert!(matches!(
        engine.evaluate(&owner(), "run-1", &act, Some(&tok), &mut store, now),
        PolicyDecision::Allow { .. }
    ));

    // Replay of consumed token must fail
    assert!(matches!(
        engine.evaluate(&owner(), "run-1", &act, Some(&tok), &mut store, now),
        PolicyDecision::Deny { .. }
    ));
}

#[test]
fn expired_approval_token_is_rejected() {
    let mut engine = PolicyEngine::new(false);
    let mut store = ApprovalTokenStore::default();
    let now = Utc::now();
    let act = ActionDescriptor {
        action: "write_file".into(),
        target: "a.txt".into(),
        params: json!({"path": "a.txt"}),
        risk: Risk::High,
        required_scope: Scope::WriteWorkspace,
        reversible: true,
        data_to_send: None,
    };

    let req = match engine.evaluate(&owner(), "run-1", &act, None, &mut store, now) {
        PolicyDecision::RequireApproval { request, .. } => request,
        other => panic!("expected RequireApproval, got {other:?}"),
    };
    let tok = store.issue(&req, Duration::seconds(5), now);
    let expired_at = now + Duration::seconds(10);

    assert!(matches!(
        engine.evaluate(&owner(), "run-1", &act, Some(&tok), &mut store, expired_at),
        PolicyDecision::Deny { .. }
    ));
}

#[test]
fn untrusted_taint_forces_approval_even_when_allow_rule_matches() {
    let mut taint = TrustContext::default();
    assert!(!taint.is_tainted());
    taint.record(TrustLabel::ExternalWeb, "https://example.com");
    assert!(taint.is_tainted());

    let mut engine = PolicyEngine::new(false)
        .with_allow_rules(vec!["write_file:*".into()])
        .with_trust(taint);
    let mut store = ApprovalTokenStore::default();
    let act = ActionDescriptor {
        action: "write_file".into(),
        target: "out.txt".into(),
        params: json!({"path": "out.txt"}),
        risk: Risk::Medium,
        required_scope: Scope::WriteWorkspace,
        reversible: true,
        data_to_send: None,
    };

    assert!(matches!(
        engine.evaluate(&owner(), "run-1", &act, None, &mut store, Utc::now()),
        PolicyDecision::RequireApproval { .. }
    ));
    assert_ne!(
        params_hash("write_file", "out.txt", &json!({"a": 1})),
        params_hash("write_file", "out.txt", &json!({"a": 2}))
    );
}
