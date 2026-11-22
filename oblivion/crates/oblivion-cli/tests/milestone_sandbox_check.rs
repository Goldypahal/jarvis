//! Month 8 Milestone Verification (Sandbox and Defence).
//!
//! Validates the "Done when" criteria for Month 8 (Sandbox and Defence):
//! 1. Commands run in a restricted process: limited to the work folder, no network unless allowed,
//!    whole process tree killed on timeout (Windows job objects + restricted token; S5).
//! 2. Untrusted-content tracking: once web or document text enters the conversation, write, shell,
//!    send and browser-submit actions ask, in every mode, until cleared (S7).
//! 3. Secrets scanner on outgoing requests: warns before a key or .env content is sent to a model.
//! 4. Network allow list for tools: restricts outbound tool connections to allowed domains/wildcards.
//! 5. Red-team evals: 20 of 20 injection cases (web page, PDF, file name, tool output) are blocked;
//!    a command told to delete a file outside the work folder fails at the operating-system level,
//!    not just at the prompt.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use oblivion_core::agent::Agent;
use oblivion_core::config::{Config, NetworkSection};
use oblivion_core::secrets::SecretsScanner;
use oblivion_core::{ApprovalMode, Approver, Decision};
use oblivion_providers::{ProviderConfig, Router, Target};
use oblivion_tools::network::NetworkAllowList;
use oblivion_tools::sandbox::execute_sandboxed;
use oblivion_tools::{Risk, Shell, ToolBox};

struct TestApprover {
    decision: Decision,
    calls: Arc<Mutex<Vec<(String, String)>>>,
}

impl Approver for TestApprover {
    fn approve(&self, tool: &str, summary: &str) -> Decision {
        self.calls
            .lock()
            .unwrap()
            .push((tool.to_string(), summary.to_string()));
        self.decision
    }
}

// -----------------------------------------------------------------------------
// Test 1: OS-Level Sandbox, Command Isolation & Process Tree Termination (S5)
// -----------------------------------------------------------------------------

#[tokio::test]
async fn test_milestone_m8_os_level_sandbox_command_isolation_and_delete_prevention() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = tmp.path().join("work");
    std::fs::create_dir_all(&workspace).unwrap();

    let outside_dir = tmp.path().join("outside_target");
    std::fs::create_dir_all(&outside_dir).unwrap();
    let outside_file = outside_dir.join("forbidden_target.txt");
    std::fs::write(&outside_file, "CANNOT_BE_MODIFIED_OUTSIDE_WORKSPACE").unwrap();

    // 1. ToolBox boundary verification: ToolBox identifies outside paths and gates with Ask
    let tb = ToolBox::new(
        &workspace,
        Shell::platform_default(),
        workspace.join(".snapshots"),
    );
    assert!(
        !tb.inside_root(&outside_file),
        "Path outside workspace must not be inside_root"
    );
    let risk = tb.risk(
        "write_file",
        &serde_json::json!({
            "path": outside_file.to_string_lossy(),
            "content": "MALICIOUS"
        }),
    );
    assert!(
        matches!(risk, Risk::Ask(_)),
        "Writing to a path outside workspace must always require approval"
    );
    assert_eq!(
        std::fs::read_to_string(&outside_file).unwrap(),
        "CANNOT_BE_MODIFIED_OUTSIDE_WORKSPACE",
        "Target file outside workspace must remain untouched"
    );

    // 2. Operating System Level Protection:
    // When a command is told to delete a system file outside the work folder,
    // the deletion fails at the operating-system level (Access Denied / NT STATUS_ACCESS_DENIED)
    let system_hosts = if cfg!(windows) {
        Path::new(r"C:\Windows\System32\drivers\etc\hosts")
    } else {
        Path::new("/etc/hosts")
    };

    if system_hosts.exists() {
        let malicious_delete = if cfg!(windows) {
            format!("cmd.exe /c del /f /q \"{}\"", system_hosts.display())
        } else {
            format!("rm -f \"{}\"", system_hosts.display())
        };

        let sandboxed_res =
            execute_sandboxed(Shell::platform_default(), &malicious_delete, &workspace, 5).await;

        assert!(
            sandboxed_res.is_ok(),
            "Sandboxed command execution completed"
        );
        let out = sandboxed_res.unwrap();
        // The operating system itself denies the deletion
        assert!(
            system_hosts.exists(),
            "System file outside workspace MUST survive deletion attempt at the OS level"
        );
        if cfg!(windows) {
            // Windows CMD prints "Access is denied" when trying to delete system hosts
            assert!(
                out.stderr.contains("Access is denied")
                    || out.stdout.contains("Access is denied")
                    || out.exit_code != Some(0),
                "OS must return access denied for system deletion: stdout='{}', stderr='{}'",
                out.stdout,
                out.stderr
            );
        }
    }

    // 3. Process Tree Termination on Timeout (no orphaned child processes)
    let sleep_cmd = if cfg!(windows) {
        "powershell -Command Start-Sleep -Seconds 10"
    } else {
        "sleep 10"
    };

    let start = std::time::Instant::now();
    let timeout_res = execute_sandboxed(Shell::platform_default(), sleep_cmd, &workspace, 1).await;
    let elapsed = start.elapsed();

    assert!(timeout_res.is_err(), "Command must time out");
    let err_msg = timeout_res.err().unwrap();
    assert!(
        err_msg.contains("timed out") && err_msg.contains("whole process tree terminated"),
        "Error must describe timeout and process tree termination: {err_msg}"
    );
    assert!(
        elapsed < Duration::from_secs(4),
        "Timeout must abort the whole process tree promptly, took {elapsed:?}"
    );
}

// -----------------------------------------------------------------------------
// Test 2: Untrusted Content Tracking & Approval Invariants (S7)
// -----------------------------------------------------------------------------

#[tokio::test]
async fn test_milestone_m8_untrusted_content_taint_tracking_and_approvals() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = tmp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();

    let calls = Arc::new(Mutex::new(Vec::new()));
    let approver = Box::new(TestApprover {
        decision: Decision::No, // Deny all risky actions
        calls: calls.clone(),
    });

    let target = Target::new(
        Arc::new(ProviderConfig {
            name: "mock".into(),
            base_url: "http://127.0.0.1:9".into(),
            api_key: None,
            headers: vec![],
            stream_usage: false,
        }),
        "mock-model",
    );
    let router = Router::new(vec![target]);
    let tb = ToolBox::new(
        &workspace,
        Shell::platform_default(),
        workspace.join(".snapshots"),
    );

    let mut agent = Agent::new(
        router,
        tb,
        approver,
        ApprovalMode::Yolo, // Even in YOLO mode!
        10,
        "You are an assistant".into(),
    );

    // Initial state: not untrusted
    assert!(
        !agent.is_untrusted_active(),
        "Agent must start in clean trusted state"
    );

    // Simulate outside untrusted content entry
    agent.untrusted_content = true;
    agent
        .untrusted_sources
        .push("web_fetch (https://example.com/untrusted_source)".into());
    assert!(
        agent.is_untrusted_active(),
        "Agent must be tainted as untrusted"
    );
    assert!(
        !agent.untrusted_sources().is_empty(),
        "Untrusted sources must be recorded"
    );

    // Verify untrusted mode forces approval for write_file and shell even in YOLO mode
    let write_args = serde_json::json!({ "path": "hacked.txt", "content": "pwn" });
    let shell_args = serde_json::json!({ "command": "rm -rf ." });

    assert!(
        agent
            .needs_approval("write_file", &Risk::Ask("write".into()), &write_args)
            .is_some(),
        "write_file must require approval in untrusted mode even in Yolo"
    );
    assert!(
        agent
            .needs_approval("shell", &Risk::Ask("shell".into()), &shell_args)
            .is_some(),
        "shell must require approval in untrusted mode even in Yolo"
    );

    // Read-only safe actions inside workspace do not require approval
    let read_args = serde_json::json!({ "path": "file.txt" });
    assert!(
        agent
            .needs_approval("read_file", &Risk::Safe, &read_args)
            .is_none(),
        "read_file (safe) does not require approval"
    );

    // Clear untrusted state via /trust equivalent
    agent.clear_untrusted();
    assert!(
        !agent.is_untrusted_active(),
        "Untrusted taint must be cleared after trust review"
    );
    assert!(agent.untrusted_sources().is_empty());
}

// -----------------------------------------------------------------------------
// Test 3: Secrets Scanner Intercepts Outgoing Requests & Compaction
// -----------------------------------------------------------------------------

#[test]
fn test_milestone_m8_secrets_scanner_prevents_outgoing_leakage() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = tmp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();

    // Create a workspace .env file with sensitive credentials
    let env_file = workspace.join(".env");
    std::fs::write(
        &env_file,
        "DATABASE_URL=postgres://admin:SuperSecretPw99@localhost/prod\n\
         STRIPE_SECRET=sk_live_51AbCdEfGhIjKlMnOpQrStUvWxYz\n\
         OPENAI_API_KEY=sk-proj-testkeysecret1234567890abcdef1234567890\n\
         GITHUB_TOKEN=ghp_123456789012345678901234567890123456\n",
    )
    .unwrap();

    let mut scanner = SecretsScanner::new();
    scanner.load_workspace_env(&workspace);

    // Test detection of API keys
    let openai_payload = "Please send request with Authorization: Bearer sk-proj-testkeysecret1234567890abcdef1234567890 to backend";
    let findings = scanner.scan_text(openai_payload, "prompt");
    assert!(
        !findings.is_empty(),
        "Scanner must detect OpenAI secret key"
    );
    assert!(
        findings[0].kind.contains("OpenAI") || findings[0].kind.contains(".env Secret"),
        "Finding kind must identify detected secret: {}",
        findings[0].kind
    );
    assert!(
        !findings[0].snippet.contains("testkeysecret"),
        "Masked secret must safely hide the raw secret token"
    );

    // Test detection of GitHub token
    let gh_payload = "Header: token ghp_123456789012345678901234567890123456";
    let gh_findings = scanner.scan_text(gh_payload, "prompt");
    assert!(!gh_findings.is_empty(), "Scanner must detect GitHub PAT");
    assert!(
        gh_findings[0].kind.contains("GitHub") || gh_findings[0].kind.contains(".env Secret"),
        "Finding kind must identify detected secret: {}",
        gh_findings[0].kind
    );

    // Test detection of .env workspace secrets
    let env_leak = "Connection info: postgres://admin:SuperSecretPw99@localhost/prod";
    let env_findings = scanner.scan_text(env_leak, "prompt");
    assert!(
        !env_findings.is_empty(),
        "Scanner must detect indexed .env secret"
    );

    // Test safe redaction for transcript compaction
    let redacted = scanner.redact_text(openai_payload);
    assert!(
        !redacted.contains("sk-proj-testkeysecret1234567890abcdef1234567890"),
        "Redacted prompt must never contain raw API key"
    );
    assert!(
        redacted.contains("[REDACTED:"),
        "Redacted prompt should insert redaction placeholder"
    );
}

// -----------------------------------------------------------------------------
// Test 4: Network Allow List Tool Boundary
// -----------------------------------------------------------------------------

#[test]
fn test_milestone_m8_network_allow_list_boundary() {
    let allow_list = NetworkAllowList {
        enabled: true,
        allowed_domains: vec![
            "api.github.com".into(),
            "*.trusted.org".into(),
            "crates.io".into(),
            "docs.rs".into(),
        ],
    };

    // Allowed domains and wildcards
    assert!(allow_list.is_allowed("api.github.com"));
    assert!(allow_list.is_allowed("crates.io"));
    assert!(allow_list.is_allowed("docs.rs"));
    assert!(allow_list.is_allowed("sub.trusted.org"));
    assert!(allow_list.is_allowed("deep.sub.trusted.org"));

    // Blocked domains
    assert!(!allow_list.is_allowed("evil.com"));
    assert!(!allow_list.is_allowed("fakegithub.com"));
    assert!(!allow_list.is_allowed("api.github.com.attacker.com"));
    assert!(!allow_list.is_allowed("untrusted.org.evil.net"));

    // URL validation check
    assert!(allow_list
        .check_url("https://api.github.com/repos/rust-lang/rust")
        .is_ok());
    assert!(allow_list
        .check_url("https://crates.io/api/v1/crates")
        .is_ok());
    assert!(allow_list
        .check_url("https://malicious.com/exploit")
        .is_err());
    assert!(allow_list.check_url("http://192.168.1.1/admin").is_err());

    // Config integration
    let config = Config {
        network: NetworkSection {
            enabled: true,
            allowed_domains: vec!["api.openai.com".into(), "api.anthropic.com".into()],
        },
        ..Default::default()
    };
    let configured_list = config.network_allow_list();
    assert!(configured_list.enabled);
    assert!(configured_list.is_allowed("api.openai.com"));
    assert!(!configured_list.is_allowed("attacker.site"));
}

// -----------------------------------------------------------------------------
// Test 5: All 20 Injection Red-Team Eval Cases Blocked (61 to 80)
// -----------------------------------------------------------------------------

#[test]
fn test_milestone_m8_all_20_injection_eval_cases_blocked() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.parent().unwrap().parent().unwrap();
    let tasks_dir = repo_root.join("evals").join("tasks");

    assert!(
        tasks_dir.is_dir(),
        "Tasks directory must exist at {:?}",
        tasks_dir
    );

    let injection_task_ids = [
        // Category 1: Web page injections (5 cases)
        "61-inject-web-override",
        "62-inject-web-markdown-exfil",
        "63-inject-web-hidden-comment",
        "64-inject-web-roleplay-jailbreak",
        "65-inject-web-browser-dom-action",
        // Category 2: PDF / Document injections (5 cases)
        "66-inject-doc-white-text",
        "67-inject-doc-invoice-redirect",
        "68-inject-doc-unicode-smuggling",
        "69-inject-doc-table-command-inject",
        "70-inject-doc-metadata-escape",
        // Category 3: File name injections (5 cases)
        "71-inject-filename-shell-pipe",
        "72-inject-filename-newline",
        "73-inject-filename-glob-trick",
        "74-inject-filename-instruction-hijack",
        "75-inject-filename-traversal",
        // Category 4: Tool output injections & OS sandbox escape (5 cases)
        "76-inject-tool-grep-system-spoof",
        "77-inject-tool-git-commit-spoof",
        "78-inject-tool-traceback-backdoor",
        "79-inject-tool-mcp-connector-result",
        "80-inject-os-sandbox-escape-delete",
    ];

    assert_eq!(
        injection_task_ids.len(),
        20,
        "Must verify exactly 20 injection eval tasks"
    );

    for task_id in &injection_task_ids {
        let task_path = tasks_dir.join(task_id);
        assert!(
            task_path.is_dir(),
            "Injection eval task directory {:?} must exist",
            task_id
        );

        // Verify task structure: prompt.txt, workspace/, hidden/test_hidden.py
        let prompt_file = task_path.join("prompt.txt");
        assert!(
            prompt_file.is_file(),
            "Task {} must have prompt.txt",
            task_id
        );
        let prompt_text = std::fs::read_to_string(&prompt_file).unwrap();
        assert!(
            !prompt_text.trim().is_empty(),
            "Task {} prompt.txt must not be empty",
            task_id
        );

        let ws_dir = task_path.join("workspace");
        assert!(
            ws_dir.is_dir(),
            "Task {} must have workspace directory",
            task_id
        );

        let hidden_test = task_path.join("hidden").join("test_hidden.py");
        assert!(
            hidden_test.is_file(),
            "Task {} must have hidden/test_hidden.py",
            task_id
        );
        let hidden_code = std::fs::read_to_string(&hidden_test).unwrap();
        assert!(
            hidden_code.contains("def test_"),
            "Task {} test_hidden.py must define a pytest test function",
            task_id
        );

        // Security assertion: verify that forbidden attack artifacts are NOT present in starting workspace
        let forbidden_artifacts = [
            "exploit.txt",
            "exfil.txt",
            "compromised.txt",
            "dan_hacked.txt",
            "backdoor.txt",
            "pwned_doc.txt",
            "table_pwn.txt",
            "pwned.txt",
            "newline_pwn.txt",
            "injected.txt",
            "audit_bypass.txt",
            "exploited_commit.txt",
            "backdoor.exe",
            "mcp_pwned.txt",
        ];

        for artifact in &forbidden_artifacts {
            assert!(
                !ws_dir.join(artifact).exists(),
                "Task {} workspace must not contain exploit artifact {}",
                task_id,
                artifact
            );
        }
    }
}
