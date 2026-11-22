//! Secrets scanner on outgoing model requests.
//!
//! Scans messages before they leave the machine for cloud or local models,
//! detecting API keys, private keys, cloud tokens, database credentials,
//! and secrets loaded from `.env` files or environment variables.

use oblivion_providers::Message;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// One detected secret in an outgoing message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretFinding {
    /// What kind of secret was detected (e.g. "OpenAI API Key", ".env Secret (DB_PASS)").
    pub kind: String,
    /// Safe masked representation (never contains the raw secret).
    pub snippet: String,
    /// Location of the secret (e.g. "message 2 (role: user)").
    pub location: String,
}

/// Helper to safely mask a secret value without leaking it.
pub fn mask_secret(secret: &str) -> String {
    let s = secret.trim();
    let len = s.len();
    if len <= 6 {
        "***".to_string()
    } else if len <= 12 {
        format!("{}...{}", &s[..2], &s[len - 2..])
    } else {
        format!("{}...{}", &s[..4], &s[len - 3..])
    }
}

#[derive(Clone)]
struct PatternRule {
    kind: &'static str,
    regex: Regex,
}

/// Outgoing request secrets scanner.
#[derive(Clone)]
pub struct SecretsScanner {
    patterns: Vec<PatternRule>,
    known_secrets: HashMap<String, String>,
}

impl Default for SecretsScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretsScanner {
    pub fn new() -> Self {
        let patterns = vec![
            PatternRule {
                kind: "OpenAI API Key",
                regex: Regex::new(r"\b(?:sk-[A-Za-z0-9_-]{20,}|sk-proj-[A-Za-z0-9_-]{20,})\b").unwrap(),
            },
            PatternRule {
                kind: "Anthropic API Key",
                regex: Regex::new(r"\b(?:sk-ant-[A-Za-z0-9_-]{20,})\b").unwrap(),
            },
            PatternRule {
                kind: "GitHub Token",
                regex: Regex::new(r"\b(?:gh[pousr]_[A-Za-z0-9_]{36,}|github_pat_[A-Za-z0-9_]{82})\b").unwrap(),
            },
            PatternRule {
                kind: "Google / Gemini API Key",
                regex: Regex::new(r"\bAIzaSy[A-Za-z0-9_-]{30,40}\b").unwrap(),
            },
            PatternRule {
                kind: "AWS Access Key",
                regex: Regex::new(r"\bAKIA[0-9A-Z]{16}\b").unwrap(),
            },
            PatternRule {
                kind: "AWS Secret Access Key",
                regex: Regex::new(r"(?i)\baws_secret_access_key\s*[:=]\s*['\x22]?([A-Za-z0-9/+=]{40})['\x22]?\b").unwrap(),
            },
            PatternRule {
                kind: "Slack Token",
                regex: Regex::new(r"\bxox[baprs]-[0-9]{10,13}-[0-9]{10,13}[a-zA-Z0-9-]*\b").unwrap(),
            },
            PatternRule {
                kind: "Stripe Secret Key",
                regex: Regex::new(r"\b[rs]k_live_[0-9a-zA-Z]{24,}\b").unwrap(),
            },
            PatternRule {
                kind: "RSA / EC / OpenSSH Private Key",
                regex: Regex::new(r"-----BEGIN (?:RSA |EC |OPENSSH |DSA )?PRIVATE KEY-----").unwrap(),
            },
            PatternRule {
                kind: "Database Connection Password",
                regex: Regex::new(r"(?:postgres|postgresql|mysql|mongodb(?:\+srv)?|redis)://[^:\s]+:([^@\s]{3,})@").unwrap(),
            },
            PatternRule {
                kind: ".env Secret Assignment",
                regex: Regex::new(r"(?im)^\s*(?:export\s+)?([A-Z0-9_]*(?:SECRET|KEY|PASSWORD|TOKEN|AUTH|CREDENTIAL|PASS|PRIVATE)[A-Z0-9_]*)\s*=\s*(['\x22]?.+?['\x22]?)\s*$").unwrap(),
            },
        ];

        Self {
            patterns,
            known_secrets: HashMap::new(),
        }
    }

    /// Register a known secret value with an associated label.
    pub fn register_secret(&mut self, secret: impl Into<String>, label: impl Into<String>) {
        let sec = secret.into().trim().to_string();
        if sec.len() >= 5 && !is_trivial_value(&sec) {
            self.known_secrets.insert(sec, label.into());
        }
    }

    /// Read workspace `.env` files and register any declared secrets.
    pub fn load_workspace_env(&mut self, workspace: &Path) {
        let env_candidates = [".env", ".env.local", ".env.production", ".env.development"];
        for candidate in env_candidates {
            let p = workspace.join(candidate);
            if p.is_file() {
                if let Ok(content) = std::fs::read_to_string(&p) {
                    self.parse_env_file_content(&content, candidate);
                }
            }
        }
    }

    fn parse_env_file_content(&mut self, content: &str, filename: &str) {
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let trimmed = trimmed.strip_prefix("export ").unwrap_or(trimmed).trim();
            if let Some((key, val)) = trimmed.split_once('=') {
                let key = key.trim();
                let val = val.trim().trim_matches(['\'', '"']);
                if is_sensitive_key(key) && !is_trivial_value(val) {
                    self.register_secret(val, format!("{key} ({filename})"));
                }
            }
        }
    }

    /// Index secrets present in process environment variables.
    pub fn index_env_vars(&mut self) {
        for (k, v) in std::env::vars() {
            if is_sensitive_key(&k) && !is_trivial_value(&v) {
                self.register_secret(v, format!("{k} (env)"));
            }
        }
    }

    /// Scan text content for secrets, attributing any findings to `location`.
    pub fn scan_text(&self, text: &str, location: &str) -> Vec<SecretFinding> {
        let mut findings = Vec::new();

        // 1. Check known registered secrets first (e.g. from .env or env vars)
        for (secret, label) in &self.known_secrets {
            if text.contains(secret) {
                findings.push(SecretFinding {
                    kind: format!(".env Secret: {label}"),
                    snippet: mask_secret(secret),
                    location: location.to_string(),
                });
            }
        }

        // 2. Check regex patterns
        for rule in &self.patterns {
            for m in rule.regex.find_iter(text) {
                let matched_text = m.as_str();
                findings.push(SecretFinding {
                    kind: rule.kind.to_string(),
                    snippet: mask_secret(matched_text),
                    location: location.to_string(),
                });
            }
        }

        // Deduplicate findings by kind and snippet
        findings.sort_by(|a, b| (&a.kind, &a.snippet).cmp(&(&b.kind, &b.snippet)));
        findings.dedup_by(|a, b| a.kind == b.kind && a.snippet == b.snippet);

        findings
    }

    /// Scan an entire message sequence (as prepared for the model).
    pub fn scan_messages(&self, messages: &[Message]) -> Vec<SecretFinding> {
        let mut all_findings = Vec::new();
        for (i, msg) in messages.iter().enumerate() {
            let role_name = match msg.role {
                oblivion_providers::Role::System => "system",
                oblivion_providers::Role::User => "user",
                oblivion_providers::Role::Assistant => "assistant",
                oblivion_providers::Role::Tool => "tool result",
            };
            let location = format!("message {} (role: {})", i + 1, role_name);

            if let Some(content) = &msg.content {
                all_findings.extend(self.scan_text(content, &location));
            }
            for tc in &msg.tool_calls {
                all_findings.extend(self.scan_text(
                    &tc.function.arguments,
                    &format!("{location} [tool: {}]", tc.function.name),
                ));
            }
        }

        // Deduplicate across messages
        all_findings.sort_by(|a, b| (&a.kind, &a.snippet).cmp(&(&b.kind, &b.snippet)));
        all_findings.dedup_by(|a, b| a.kind == b.kind && a.snippet == b.snippet);
        all_findings
    }

    /// Redact detected secrets from text.
    pub fn redact_text(&self, text: &str) -> String {
        let mut result = text.to_string();

        // 1. Redact known secrets
        for (secret, label) in &self.known_secrets {
            if result.contains(secret) {
                result = result.replace(secret, &format!("[REDACTED:{label}]"));
            }
        }

        // 2. Redact pattern matches
        for rule in &self.patterns {
            result = rule
                .regex
                .replace_all(&result, format!("[REDACTED:{}]", rule.kind))
                .to_string();
        }

        result
    }

    /// Redact detected secrets from a message slice.
    pub fn redact_messages(&self, messages: &[Message]) -> Vec<Message> {
        let mut redacted = Vec::with_capacity(messages.len());
        for msg in messages {
            let mut m = msg.clone();
            if let Some(c) = &m.content {
                m.content = Some(self.redact_text(c));
            }
            for tc in &mut m.tool_calls {
                tc.function.arguments = self.redact_text(&tc.function.arguments);
            }
            redacted.push(m);
        }
        redacted
    }
}

fn is_sensitive_key(key: &str) -> bool {
    let k = key.to_ascii_uppercase();
    k.contains("KEY")
        || k.contains("SECRET")
        || k.contains("PASS")
        || k.contains("TOKEN")
        || k.contains("AUTH")
        || k.contains("CRED")
        || k.contains("PRIVATE")
        || k.contains("PWD")
        || k.contains("SIGNING")
        || k.contains("WEBHOOK")
        || k.contains("ACCESS")
}

fn is_trivial_value(val: &str) -> bool {
    let v = val.trim();
    if v.len() < 5 {
        return true;
    }
    let lower = v.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "true"
            | "false"
            | "none"
            | "null"
            | "undefined"
            | "development"
            | "production"
            | "test"
            | "localhost"
            | "127.0.0.1"
            | "sample"
            | "example"
            | "your_api_key_here"
            | "your_key_here"
            | "changeme"
            | "password"
    )
}
