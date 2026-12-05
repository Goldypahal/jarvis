use oblivion_store::{NewMemory, Store};

#[test]
fn memory_provenance_and_non_resurrection_after_delete() {
    let store = Store::in_memory().unwrap();
    let mem = store
        .add_memory(
            &NewMemory::new("fact", "User prefers Rust over Python for engines", 4)
                .with_provenance("extracted"),
        )
        .unwrap();
    assert_eq!(mem.provenance, "extracted");

    assert!(store.delete_memory(mem.id).unwrap());

    // Attempting to re-add the same deleted fact must fail (non-resurrection).
    let err = store
        .add_memory(&NewMemory::new(
            "fact",
            "User prefers Rust over Python for engines",
            4,
        ))
        .unwrap_err();
    assert!(
        err.to_string().contains("resurrect"),
        "expected non-resurrection error, got: {err}"
    );
}

#[test]
fn secret_redacting_compaction_tombstones_sources_and_redacts_secrets() {
    let store = Store::in_memory().unwrap();
    let m1 = store
        .add_memory(&NewMemory::new("note", "Old note 1", 2).with_project("proj-a"))
        .unwrap();
    let m2 = store
        .add_memory(&NewMemory::new("note", "Old note 2", 2).with_project("proj-a"))
        .unwrap();

    let compacted = store
        .compact_memories(
            Some("proj-a"),
            "Summary includes leaked key ghp_1234567890abcdefghijklmnopqrstuvwxyz",
        )
        .unwrap();

    assert_eq!(compacted.provenance, "compacted");
    assert!(!compacted.text.contains("ghp_1234567890"));
    assert!(store.get_memory(m1.id).unwrap().is_none());
    assert!(store.get_memory(m2.id).unwrap().is_none());

    // Compacted source memories cannot be resurrected.
    assert!(store
        .add_memory(&NewMemory::new("note", "Old note 1", 2).with_project("proj-a"))
        .is_err());
}
