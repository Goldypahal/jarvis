use oblivion_store::{migrations::CURRENT_VERSION, Store};
use rusqlite::Connection;
use tempfile::tempdir;

#[test]
fn pre_migration_backup_integrity_check_and_restore_drill() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("oblivion.db");

    // Seed a v1 database (older than CURRENT_VERSION).
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "PRAGMA user_version = 1;
             CREATE TABLE sessions (
                id TEXT PRIMARY KEY,
                created TEXT NOT NULL,
                updated TEXT NOT NULL,
                workspace TEXT NOT NULL,
                title TEXT NOT NULL,
                messages TEXT NOT NULL
             );
             CREATE TABLE usage (
                day TEXT NOT NULL,
                target TEXT NOT NULL,
                requests INTEGER NOT NULL DEFAULT 0,
                prompt_tokens INTEGER NOT NULL DEFAULT 0,
                completion_tokens INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (day, target)
             );
             INSERT INTO sessions (id, created, updated, workspace, title, messages)
             VALUES ('s-pre', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', 'D:/Jarvis', 'Before migration', '[]');",
        )
        .unwrap();
    }

    // Opening with Store::open must automatically create a pre-migration backup and migrate to CURRENT_VERSION.
    {
        let store = Store::open(&db_path).unwrap();
        store.integrity_check().unwrap();
        let loaded = store.load_session("s-pre").unwrap();
        assert_eq!(loaded.id, "s-pre");
    }

    let backup_dir = dir.path().join("backups");
    let backups: Vec<_> = std::fs::read_dir(&backup_dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();
    assert_eq!(backups.len(), 1, "expected 1 pre-migration backup");
    let backup_path = &backups[0];
    let name = backup_path.file_name().unwrap().to_string_lossy();
    assert!(
        name.contains(&format!("pre_v1_to_v{CURRENT_VERSION}")),
        "unexpected backup name: {name}"
    );

    // Simulate destructive change in live DB, then restore from the backup.
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute("DELETE FROM sessions WHERE id = 's-pre';", [])
            .unwrap();
    }

    Store::restore_from(backup_path, &db_path).unwrap();
    let restored = Store::open(&db_path).unwrap();
    restored.integrity_check().unwrap();
    let session = restored.load_session("s-pre").unwrap();
    assert_eq!(session.id, "s-pre");
}

#[test]
fn restore_from_rejects_corrupt_backup_without_clobbering_target() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("live.db");
    let store = Store::open(&db_path).unwrap();
    store.integrity_check().unwrap();
    drop(store);

    let corrupt = dir.path().join("corrupt.db");
    std::fs::write(&corrupt, b"not a valid sqlite database").unwrap();

    let err = Store::restore_from(&corrupt, &db_path).unwrap_err();
    assert!(
        !err.to_string().is_empty(),
        "expected error on corrupt backup"
    );

    // Live DB must still open and pass integrity_check.
    let still_ok = Store::open(&db_path).unwrap();
    still_ok.integrity_check().unwrap();
}
