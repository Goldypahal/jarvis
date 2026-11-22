use oblivion_core::config::ApprovalMode;
use oblivion_core::secrets::{mask_secret, SecretsScanner};
use oblivion_core::{Agent, AgentEvent, Approver, Decision};
use oblivion_providers::Router;
use oblivion_tools::{Shell, ToolBox};
use std::path::Path;
use std::sync::{Arc, Mutex};

type CallList = Arc<Mutex<Vec<(String, String)>>>;

struct TestApprover {
    decision: Decision,
    calls: CallList,
}

impl TestApprover {
    fn new(decision: Decision) -> (Self, CallList) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        (
            Self {
                decision,
                calls: Arc::clone(&calls),
            },
            calls,
        )
    }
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

fn create_agent_with_approver(dir: &Path, approver: Box<dyn Approver>) -> Agent {
    let tools = ToolBox::new(dir, Shell::PowerShell, dir.join(".snap"));
    Agent::new(
        Router::new(vec![]),
        tools,
        approver,
        ApprovalMode::Ask,
        5,
        "System prompt".into(),
    )
}

#[test]
fn test_detects_api_keys_and_private_keys() {
    let scanner = SecretsScanner::new();

    // 1. OpenAI Key
    let openai_text = "Here is my key: sk-proj-abcdef1234567890abcdef1234567890";
    let findings = scanner.scan_text(openai_text, "user");
    assert!(!findings.is_empty(), "Should detect OpenAI key");
    assert!(findings.iter().any(|f| f.kind.contains("OpenAI")));
    assert!(!findings[0]
        .snippet
        .contains("abcdef1234567890abcdef1234567890"));

    // 2. Anthropic Key
    let anthropic_text = "sk-ant-api03-abcdef1234567890abcdef1234567890";
    let findings = scanner.scan_text(anthropic_text, "user");
    assert!(!findings.is_empty(), "Should detect Anthropic key");
    assert!(findings.iter().any(|f| f.kind.contains("Anthropic")));

    // 3. GitHub PAT
    let gh_text = "ghp_123456789012345678901234567890123456";
    let findings = scanner.scan_text(gh_text, "user");
    assert!(!findings.is_empty(), "Should detect GitHub PAT");
    assert!(findings.iter().any(|f| f.kind.contains("GitHub")));

    // 4. Google API Key
    let google_text = "AIzaSyD-1234567890abcdef1234567890abcdef";
    let findings = scanner.scan_text(google_text, "user");
    assert!(!findings.is_empty(), "Should detect Google API Key");
    assert!(findings.iter().any(|f| f.kind.contains("Google")));

    // 5. AWS Access Key
    let aws_text = "AWS_ACCESS_KEY_ID=AKIAIOSFODNN7EXAMPLE";
    let findings = scanner.scan_text(aws_text, "user");
    assert!(!findings.is_empty(), "Should detect AWS Access Key");
    assert!(findings.iter().any(|f| f.kind.contains("AWS")));

    // 6. Slack Token
    let slack_text = "xoxb-123456789012-1234567890123-abcdefghijklmnopqrstuvwx";
    let findings = scanner.scan_text(slack_text, "user");
    assert!(!findings.is_empty(), "Should detect Slack Token");
    assert!(findings.iter().any(|f| f.kind.contains("Slack")));

    // 7. RSA Private Key
    let rsa_text =
        "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA0...\n-----END RSA PRIVATE KEY-----";
    let findings = scanner.scan_text(rsa_text, "user");
    assert!(!findings.is_empty(), "Should detect RSA Private Key");
    assert!(findings.iter().any(|f| f.kind.contains("Private Key")));

    // 8. Database Connection URL with password
    let db_text = "DATABASE_URL=postgres://postgres:superSecretPassword99@localhost:5432/mydb";
    let findings = scanner.scan_text(db_text, "user");
    assert!(!findings.is_empty(), "Should detect Database URL password");
    assert!(findings.iter().any(|f| f.kind.contains("Database")));
}

#[test]
fn test_detects_env_file_secrets() {
    let d = tempfile::tempdir().unwrap();
    let env_path = d.path().join(".env");
    std::fs::write(
        &env_path,
        "PORT=8080\n\
         DEBUG=false\n\
         STRIPE_SECRET_KEY=sk_live_51Mz00000000000000000000000\n\
         CUSTOM_DB_PASS=xyz987UltraSecurePassWord123\n\
         AUTH_TOKEN=jwt_secret_token_val_999\n",
    )
    .unwrap();

    let mut scanner = SecretsScanner::new();
    scanner.load_workspace_env(d.path());

    // Should detect the custom DB password loaded from .env
    let text = "Connecting with xyz987UltraSecurePassWord123 to host";
    let findings = scanner.scan_text(text, "tool output");
    assert!(!findings.is_empty(), "Should detect .env secret");
    let match_found = findings
        .iter()
        .any(|f| f.kind.contains("CUSTOM_DB_PASS") || f.kind.contains(".env"));
    assert!(match_found, "Expected match for CUSTOM_DB_PASS from .env");

    // Plain non-secret variables (PORT=8080, DEBUG=false) should not trigger false positives
    let harmless_text = "The server is on PORT=8080 and DEBUG=false";
    let harmless_findings = scanner.scan_text(harmless_text, "tool output");
    assert!(
        harmless_findings.is_empty(),
        "Harmless config like PORT and DEBUG must not trigger findings: {:?}",
        harmless_findings
    );
}

#[test]
fn test_secret_masking_never_leaks_raw_value() {
    let secret = "sk-proj-secretKey1234567890abcdef1234";
    let masked = mask_secret(secret);
    assert_ne!(masked, secret);
    assert!(masked.contains("..."));
    assert!(!masked.contains("secretKey1234567890"));
}

#[test]
fn test_redact_secrets() {
    let scanner = SecretsScanner::new();
    let text =
        "My OpenAI key is sk-proj-1234567890abcdef1234567890 and AWS is AKIAIOSFODNN7EXAMPLE";
    let redacted = scanner.redact_text(text);
    assert!(!redacted.contains("sk-proj-1234567890abcdef1234567890"));
    assert!(!redacted.contains("AKIAIOSFODNN7EXAMPLE"));
    assert!(redacted.contains("[REDACTED:"));
}

#[tokio::test]
async fn test_agent_blocks_outgoing_request_with_secrets_when_denied() {
    let d = tempfile::tempdir().unwrap();
    let (approver, calls) = TestApprover::new(Decision::No);
    let mut agent = create_agent_with_approver(d.path(), Box::new(approver));

    let mut events = Vec::new();
    let summary = agent
        .run_turn(
            "Please help debug this code: sk-proj-abcdef1234567890abcdef1234567890",
            &mut |e| events.push(e),
        )
        .await
        .unwrap();

    // Approver must have been called for outgoing_secrets!
    let calls_list = calls.lock().unwrap().clone();
    assert!(
        !calls_list.is_empty(),
        "Approver should have been prompted for outgoing secrets"
    );
    assert_eq!(calls_list[0].0, "outgoing_secrets");
    assert!(calls_list[0].1.contains("OpenAI"));

    // Event list should have a Declined event and a Notice event
    let has_declined = events
        .iter()
        .any(|e| matches!(e, AgentEvent::Declined { name } if name == "outgoing_secrets"));
    assert!(
        has_declined,
        "Expected AgentEvent::Declined for outgoing_secrets"
    );

    let has_warning_notice = events.iter().any(|e| match e {
        AgentEvent::Notice(msg) => msg.contains("secret") || msg.contains("Outgoing"),
        _ => false,
    });
    assert!(
        has_warning_notice,
        "Expected AgentEvent::Notice warning about secrets"
    );

    // No steps should have run because the request was blocked
    assert_eq!(summary.tool_calls, 0);
}

#[tokio::test]
async fn test_agent_warns_in_yolo_mode() {
    let d = tempfile::tempdir().unwrap();
    let (approver, calls) = TestApprover::new(Decision::Yes);
    let mut agent = create_agent_with_approver(d.path(), Box::new(approver));
    agent.approval = ApprovalMode::Yolo;

    let mut events = Vec::new();
    let _ = agent
        .run_turn(
            "Here is the token: ghp_123456789012345678901234567890123456",
            &mut |e| events.push(e),
        )
        .await;

    // In YOLO mode, it does not block the user with an approval modal, but MUST warn via Notice
    let has_warning_notice = events.iter().any(|e| match e {
        AgentEvent::Notice(msg) => msg.contains("GitHub") || msg.contains("secret"),
        _ => false,
    });
    assert!(
        has_warning_notice,
        "Expected AgentEvent::Notice warning about outgoing secret even in YOLO mode"
    );

    // Approver was NOT called in YOLO mode
    assert!(calls.lock().unwrap().is_empty());
}
