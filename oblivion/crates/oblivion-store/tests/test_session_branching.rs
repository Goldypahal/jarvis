use std::path::PathBuf;

use oblivion_core::session::{Session, SessionStore};
use oblivion_providers::Message;
use oblivion_store::Store;

#[test]
fn branch_session_copies_prefix_and_leaves_source_independent() {
    let store = Store::in_memory().unwrap();
    let src = Session {
        id: "sess-main".into(),
        created: "2026-12-05T00:00:00Z".into(),
        workspace: PathBuf::from("D:/Jarvis"),
        messages: vec![
            Message::user("m0"),
            Message::user("m1"),
            Message::user("m2"),
        ],
        untrusted_content: false,
        untrusted_sources: Vec::new(),
    };
    store.save(&src).unwrap();

    let branched = store
        .branch_session("sess-main", "sess-branch", Some(1))
        .unwrap();
    assert_eq!(branched.id, "sess-branch");
    assert_eq!(branched.messages.len(), 2);
    assert_eq!(branched.messages[1].content.as_deref(), Some("m1"));

    // Source session remains untouched.
    let reloaded_src = store.load_session("sess-main").unwrap();
    assert_eq!(reloaded_src.messages.len(), 3);
}
