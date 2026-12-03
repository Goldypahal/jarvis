use oblivion_store::{NewAuditEvent, Store};

#[test]
fn audit_ledger_is_append_only_hash_chained_and_redacts_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("oblivion.db");
    let store = Store::open(&db_path).unwrap();

    let ev1 = store
        .append_audit_event(NewAuditEvent {
            run_id: "run-100".into(),
            actor: "local-owner".into(),
            action: "write_file:a.txt".into(),
            policy_decision: "allow".into(),
            outcome: "ok".into(),
            details: "using token sk-ant-api03-secretvalue1234567890".into(),
        })
        .unwrap();

    assert_eq!(ev1.seq, 1);
    assert!(!ev1.details_redacted.contains("secretvalue1234567890"));
    assert_eq!(ev1.prev_hash, "GENESIS");

    let ev2 = store
        .append_audit_event(NewAuditEvent {
            run_id: "run-100".into(),
            actor: "local-owner".into(),
            action: "shell:cargo test".into(),
            policy_decision: "require_approval:approved".into(),
            outcome: "ok".into(),
            details: "ghp_1234567890abcdefghijklmnopqrstuvwxyz".into(),
        })
        .unwrap();

    assert_eq!(ev2.seq, 2);
    assert_eq!(ev2.prev_hash, ev1.event_hash);
    assert!(!ev2
        .details_redacted
        .contains("1234567890abcdefghijklmnopqrstuvwxyz"));

    assert!(store.verify_audit_chain().unwrap());
    let listed = store.list_audit_events(Some("run-100"), 10).unwrap();
    assert_eq!(listed.len(), 2);

    // Direct SQLite UPDATE/DELETE must be rejected by append-only triggers (FR-076)
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    assert!(conn
        .execute(
            "UPDATE audit_events SET outcome = 'tampered' WHERE seq = 1",
            []
        )
        .is_err());
    assert!(conn
        .execute("DELETE FROM audit_events WHERE seq = 1", [])
        .is_err());
}
