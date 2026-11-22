use oblivion_tools::network::NetworkAllowList;
use oblivion_tools::{Shell, ToolBox};
use serde_json::json;

#[test]
fn test_domain_matching_and_wildcards() {
    let list = NetworkAllowList::new(
        true,
        vec![
            "github.com".into(),
            "*.crates.io".into(),
            "docs.rs".into(),
            "duckduckgo.com".into(),
        ],
    );

    // Exact domain
    assert!(list.is_allowed("https://github.com/Goldypahal/jarvis"));
    assert!(list.is_allowed("http://github.com"));
    assert!(list.is_allowed("docs.rs"));
    assert!(list.is_allowed("https://docs.rs/serde/latest/serde/"));

    // Subdomains
    assert!(list.is_allowed("https://api.github.com/repos"));
    assert!(list.is_allowed("https://static.crates.io/crates/test.tar.gz"));
    assert!(list.is_allowed("crates.io"));

    // Blocked domains
    assert!(!list.is_allowed("https://evil.com/malware"));
    assert!(!list.is_allowed("http://malicious.org"));
    assert!(!list.is_allowed("https://crates.evil.io"));
    assert!(!list.is_allowed("https://fakegithub.com"));

    // Check url returns error message for blocked domains
    let err = list.check_url("https://evil.com/path").unwrap_err();
    assert!(err.contains("evil.com"));
    assert!(err.contains("network allow list"));
}

#[test]
fn test_disabled_allow_list_permits_all() {
    let list = NetworkAllowList::new(false, vec!["github.com".into()]);
    assert!(list.is_allowed("https://evil.com"));
    assert!(list.is_allowed("https://anything.com"));
    assert!(list.check_url("https://evil.com").is_ok());
}

#[test]
fn test_add_and_remove_domain() {
    let mut list = NetworkAllowList::new(true, vec!["github.com".into()]);
    assert!(!list.is_allowed("https://example.com"));

    list.add_domain("example.com");
    assert!(list.is_allowed("https://example.com"));

    let removed = list.remove_domain("example.com");
    assert!(removed);
    assert!(!list.is_allowed("https://example.com"));
}

#[tokio::test]
async fn test_toolbox_web_fetch_enforces_network_allow_list() {
    let d = tempfile::tempdir().unwrap();
    let mut tb = ToolBox::new(d.path(), Shell::PowerShell, d.path().join(".snap"));

    // Configure allow list allowing only docs.rs
    tb.set_network_allow_list(NetworkAllowList::new(true, vec!["docs.rs".into()]));

    // 1. Fetching a disallowed domain must be blocked immediately
    let disallowed_args = json!({"url": "https://evil.com/payload.txt"});
    let out = tb.execute("web_fetch", &disallowed_args).await;
    assert!(
        out.is_error,
        "Fetching evil.com must fail when allow list is active"
    );
    assert!(
        out.text.contains("network allow list") || out.text.contains("evil.com"),
        "Error message should mention allow list or evil.com, got: {}",
        out.text
    );

    // 2. Risk assessment for disallowed domain should be Risk::Ask
    let risk = tb.risk("web_fetch", &disallowed_args);
    assert!(matches!(risk, oblivion_tools::Risk::Ask(_)));
}

#[tokio::test]
async fn test_toolbox_web_search_enforces_network_allow_list() {
    let d = tempfile::tempdir().unwrap();
    let mut tb = ToolBox::new(d.path(), Shell::PowerShell, d.path().join(".snap"));

    // Allow list does NOT include duckduckgo.com
    tb.set_network_allow_list(NetworkAllowList::new(true, vec!["crates.io".into()]));

    let search_args = json!({"query": "rust async"});
    let out = tb.execute("web_search", &search_args).await;
    assert!(
        out.is_error,
        "Search should be blocked if duckduckgo is not on allow list"
    );
    assert!(
        out.text.contains("network allow list") || out.text.contains("duckduckgo"),
        "Error output: {}",
        out.text
    );
}
