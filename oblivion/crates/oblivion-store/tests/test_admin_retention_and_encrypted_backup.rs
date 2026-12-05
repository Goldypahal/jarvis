use oblivion_store::{NewAuditEvent, NewMemory, Store};
use tempfile::tempdir;

#[test]
fn retention_policy_prunes_stale_memories_and_audit_export_writes_jsonl() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("admin.db");
    let store = Store::open(&db_path).unwrap();

    // Add a fresh memory and a stale memory (simulated via -1 day TTL).
    store
        .add_memory(&NewMemory::new("fact", "Old fact to prune", 2))
        .unwrap();
    let report = store.apply_retention_policy(30, -1).unwrap();
    assert_eq!(report.memories_pruned, 1);

    // Record an audit event and export JSONL.
    store
        .append_audit_event(NewAuditEvent {
            run_id: "run-admin-1".into(),
            actor: "admin".into(),
            action: "retention_prune".into(),
            policy_decision: "allow".into(),
            outcome: "ok".into(),
            details: "pruned 1 memory".into(),
        })
        .unwrap();

    let export_path = dir.path().join("audit_export.jsonl");
    let count = store.export_audit_events_jsonl(&export_path).unwrap();
    assert_eq!(count, 1);
    let raw = std::fs::read_to_string(&export_path).unwrap();
    assert!(raw.contains("retention_prune"));
}

#[test]
fn encrypted_backup_and_restore_rejects_wrong_passphrase_and_restores_valid() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("live.db");
    let enc_path = dir.path().join("backup.oblvenc");
    let restored_path = dir.path().join("restored.db");

    {
        let store = Store::open(&db_path).unwrap();
        store
            .add_memory(&NewMemory::new("fact", "Encrypted backup test fact", 5))
            .unwrap();
        store
            .export_encrypted_backup(&enc_path, "correct-horse-battery-staple")
            .unwrap();
    }

    // Encrypted file must not contain plaintext SQLite header.
    let enc_bytes = std::fs::read(&enc_path).unwrap();
    assert!(!enc_bytes.starts_with(b"SQLite format 3"));

    // Wrong passphrase must fail authentication.
    assert!(
        Store::restore_encrypted_backup(&enc_path, &restored_path, "wrong-passphrase").is_err()
    );

    // Correct passphrase restores cleanly and passes integrity check.
    Store::restore_encrypted_backup(&enc_path, &restored_path, "correct-horse-battery-staple")
        .unwrap();
    let restored = Store::open(&restored_path).unwrap();
    restored.integrity_check().unwrap();
    let found = restored
        .search_memories("Encrypted backup", None, 5)
        .unwrap();
    assert_eq!(found.len(), 1);
}
