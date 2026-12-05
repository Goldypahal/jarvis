//! Central policy, risk classification, provenance/taint, egress, and bound approval engine
//! for Jarvis v3.0 (`FR-021`, `FR-022`, `FR-030`–`FR-036`, `FR-049`).

pub mod workspace;

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

static TOKEN_SEQ: AtomicU64 = AtomicU64::new(1);

/// Workspace role for authorization decisions (`FR-002`, `FR-035`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Admin,
    Operator,
    Developer,
    Viewer,
}

impl Role {
    /// Returns true if this role is permitted to perform the requested capability scope.
    pub fn permits_scope(self, scope: Scope) -> bool {
        match self {
            Role::Owner | Role::Admin => true,
            Role::Operator | Role::Developer => !matches!(scope, Scope::AdminPolicy),
            Role::Viewer => matches!(scope, Scope::ReadWorkspace),
        }
    }
}

/// Authenticated actor identity bound to a workspace (`FR-001`, `FR-003`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Principal {
    pub id: String,
    pub role: Role,
    pub workspace_id: String,
}

impl Principal {
    /// Constructs a new principal identity bound to `workspace_id`.
    pub fn new(id: impl Into<String>, role: Role, workspace_id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            role,
            workspace_id: workspace_id.into(),
        }
    }
}

/// Capability scopes enforced at execution boundaries (`FR-021`, `FR-062`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    ReadWorkspace,
    WriteWorkspace,
    ExecuteShell,
    NetworkEgress,
    ComputerUse,
    CredentialAccess,
    AdminPolicy,
    ConnectorManage,
}

/// Deterministic action risk classification (`FR-030`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Low,
    Medium,
    High,
    Critical,
}

/// Provenance labels for instructions and retrieved data (`FR-034`, `FR-040`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustLabel {
    OwnerInstruction,
    LocalWorkspace,
    ExternalWeb,
    ExternalDocument,
    McpOutput,
    SubagentOutput,
    InboundChannel,
}

impl TrustLabel {
    /// True when content originates outside direct owner/local control.
    pub fn is_untrusted(self) -> bool {
        !matches!(
            self,
            TrustLabel::OwnerInstruction | TrustLabel::LocalWorkspace
        )
    }
}

/// Tracks untrusted provenance/taint accumulated within a run or session (`FR-034`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustContext {
    pub tainted: bool,
    pub sources: Vec<(TrustLabel, String)>,
}

impl TrustContext {
    /// Records an observed provenance source and marks the context tainted if untrusted.
    pub fn record(&mut self, label: TrustLabel, source: impl Into<String>) {
        if label.is_untrusted() {
            self.tainted = true;
        }
        self.sources.push((label, source.into()));
    }

    /// True if any untrusted content has entered this context.
    pub fn is_tainted(&self) -> bool {
        self.tainted
    }
}

/// Network egress policy decision (`FR-049`, `NFR-016`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum EgressDecision {
    Allow,
    AllowLoopbackOnly,
    Deny { reason: String },
}

/// Evaluates whether network egress to `host` is permitted under strict-offline and allowlist rules.
pub fn evaluate_egress(
    strict_offline: bool,
    allowlist: &[String],
    host: &str,
    is_loopback: bool,
) -> EgressDecision {
    if strict_offline {
        if is_loopback {
            return EgressDecision::AllowLoopbackOnly;
        }
        return EgressDecision::Deny {
            reason: format!("strict offline mode blocks non-loopback network egress to {host}"),
        };
    }

    if allowlist.is_empty() || allowlist.iter().any(|pat| wildcard_match(pat, host)) {
        EgressDecision::Allow
    } else {
        EgressDecision::Deny {
            reason: format!("host {host} is not in the configured network allow list"),
        }
    }
}

/// Canonicalizes JSON values (sorting object keys) and hashes action + target + params (`FR-033`).
pub fn params_hash(action: &str, target: &str, params: &Value) -> String {
    let canonical = canonicalize_json(params);
    let payload = serde_json::json!({
        "action": action,
        "target": target,
        "params": canonical,
    });
    let serialized = serde_json::to_string(&payload).unwrap_or_default();
    let digest = Sha256::digest(serialized.as_bytes());
    format!("{digest:x}")
}

fn canonicalize_json(val: &Value) -> Value {
    match val {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, Value> =
                map.iter().map(|(k, v)| (k, canonicalize_json(v))).collect();
            let mut out = serde_json::Map::new();
            for (k, v) in sorted {
                out.insert(k.clone(), v);
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonicalize_json).collect()),
        other => other.clone(),
    }
}

/// Metadata describing an action submitted to the policy engine (`FR-021`, `FR-032`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionDescriptor {
    pub action: String,
    pub target: String,
    pub params: Value,
    pub risk: Risk,
    pub required_scope: Scope,
    pub reversible: bool,
    pub data_to_send: Option<String>,
}

/// Complete, auditable approval prompt payload (`FR-032`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalRequest {
    pub request_id: String,
    pub run_id: String,
    pub principal_id: String,
    pub action: String,
    pub target: String,
    pub params_hash: String,
    pub risk: Risk,
    pub reversible: bool,
    pub data_to_send: Option<String>,
    pub expires_at: DateTime<Utc>,
}

/// One-time approval token bound to exact action, parameters, principal, run, and expiry (`FR-033`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalToken {
    pub token_id: String,
    pub request_id: String,
    pub run_id: String,
    pub principal_id: String,
    pub action: String,
    pub target: String,
    pub params_hash: String,
    pub expires_at: DateTime<Utc>,
}

/// In-memory store enforcing single-use consumption of issued `ApprovalToken`s (`FR-033`, `FR-037`).
#[derive(Debug, Default)]
pub struct ApprovalTokenStore {
    issued: HashSet<String>,
    consumed: HashSet<String>,
}

/// Error returned when an `ApprovalToken` cannot be validly consumed.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum TokenError {
    #[error("approval token was not issued by this store")]
    UnknownToken,
    #[error("approval token has already been used (replay rejected)")]
    AlreadyConsumed,
    #[error("approval token expired")]
    Expired,
    #[error("approval token bound to different run or principal")]
    BindingMismatch,
    #[error("approval token parameters do not match requested action")]
    ParameterSubstitution,
}

impl ApprovalTokenStore {
    /// Issues a one-time `ApprovalToken` bound to `req` and valid for `ttl` after `now`.
    pub fn issue(
        &mut self,
        req: &ApprovalRequest,
        ttl: Duration,
        now: DateTime<Utc>,
    ) -> ApprovalToken {
        let seq = TOKEN_SEQ.fetch_add(1, Ordering::Relaxed);
        let token_id = format!("apv-{seq:08x}");
        self.issued.insert(token_id.clone());
        ApprovalToken {
            token_id,
            request_id: req.request_id.clone(),
            run_id: req.run_id.clone(),
            principal_id: req.principal_id.clone(),
            action: req.action.clone(),
            target: req.target.clone(),
            params_hash: req.params_hash.clone(),
            expires_at: now + ttl,
        }
    }

    /// Verifies all binding invariants and atomically marks `token` consumed on success.
    pub fn consume(
        &mut self,
        token: &ApprovalToken,
        run_id: &str,
        principal_id: &str,
        act: &ActionDescriptor,
        now: DateTime<Utc>,
    ) -> Result<(), TokenError> {
        if !self.issued.contains(&token.token_id) {
            return Err(TokenError::UnknownToken);
        }
        if self.consumed.contains(&token.token_id) {
            return Err(TokenError::AlreadyConsumed);
        }
        if now > token.expires_at {
            return Err(TokenError::Expired);
        }
        if token.run_id != run_id || token.principal_id != principal_id {
            return Err(TokenError::BindingMismatch);
        }
        let actual_hash = params_hash(&act.action, &act.target, &act.params);
        if token.action != act.action
            || token.target != act.target
            || token.params_hash != actual_hash
        {
            return Err(TokenError::ParameterSubstitution);
        }
        self.consumed.insert(token.token_id.clone());
        Ok(())
    }
}

/// Authoritative decision returned by `PolicyEngine::evaluate` (`FR-022`, `FR-031`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum PolicyDecision {
    Allow {
        reason: String,
    },
    RequireApproval {
        request: ApprovalRequest,
        reason: String,
    },
    Deny {
        code: String,
        reason: String,
    },
}

/// Central policy decision point evaluated immediately before tool side effects (`FR-022`, `FR-035`).
#[derive(Debug, Clone)]
pub struct PolicyEngine {
    pub strict_offline: bool,
    pub trust: TrustContext,
    pub allow_rules: Vec<String>,
    pub deny_rules: Vec<String>,
    pub network_allowlist: Vec<String>,
}

impl PolicyEngine {
    /// Creates a policy engine with deny-by-default for risky/side-effecting actions.
    pub fn new(strict_offline: bool) -> Self {
        Self {
            strict_offline,
            trust: TrustContext::default(),
            allow_rules: Vec::new(),
            deny_rules: Vec::new(),
            network_allowlist: Vec::new(),
        }
    }

    pub fn with_allow_rules(mut self, rules: Vec<String>) -> Self {
        self.allow_rules = rules;
        self
    }

    pub fn with_deny_rules(mut self, rules: Vec<String>) -> Self {
        self.deny_rules = rules;
        self
    }

    pub fn with_trust(mut self, trust: TrustContext) -> Self {
        self.trust = trust;
        self
    }

    pub fn with_network_allowlist(mut self, hosts: Vec<String>) -> Self {
        self.network_allowlist = hosts;
        self
    }

    /// Evaluates `act` for `principal` inside `run_id`, consuming `token` if required and valid.
    pub fn evaluate(
        &mut self,
        principal: &Principal,
        run_id: &str,
        act: &ActionDescriptor,
        token: Option<&ApprovalToken>,
        store: &mut ApprovalTokenStore,
        now: DateTime<Utc>,
    ) -> PolicyDecision {
        let rule_subject = format!("{}:{}", act.action, act.target);

        // 1. Deny rules always override allow rules.
        if let Some(rule) = self
            .deny_rules
            .iter()
            .find(|r| wildcard_match(r, &rule_subject))
        {
            return PolicyDecision::Deny {
                code: "POLICY_BLOCK".into(),
                reason: format!("blocked by deny rule '{rule}'"),
            };
        }

        // 2. Role authorization check.
        if !principal.role.permits_scope(act.required_scope) {
            return PolicyDecision::Deny {
                code: "AUTHORIZATION".into(),
                reason: format!(
                    "role {:?} is not permitted scope {:?}",
                    principal.role, act.required_scope
                ),
            };
        }

        // 3. Strict offline / network egress check.
        if act.required_scope == Scope::NetworkEgress {
            let is_loopback = is_loopback_host(&act.target);
            if let EgressDecision::Deny { reason } = evaluate_egress(
                self.strict_offline,
                &self.network_allowlist,
                &act.target,
                is_loopback,
            ) {
                return PolicyDecision::Deny {
                    code: "POLICY_BLOCK".into(),
                    reason,
                };
            }
        }

        // 4. Determine whether explicit approval is required.
        let explicitly_allowed = self
            .allow_rules
            .iter()
            .any(|r| wildcard_match(r, &rule_subject));
        let needs_approval = match act.risk {
            Risk::Low => false,
            Risk::Medium => self.trust.is_tainted() || !explicitly_allowed,
            Risk::High | Risk::Critical => true,
        };

        if !needs_approval {
            return PolicyDecision::Allow {
                reason: if explicitly_allowed {
                    "matched allow rule without untrusted taint".into()
                } else {
                    "low-risk read-only operation".into()
                },
            };
        }

        // 5. Consume bound one-time approval token if supplied.
        if let Some(tok) = token {
            return match store.consume(tok, run_id, &principal.id, act, now) {
                Ok(()) => PolicyDecision::Allow {
                    reason: format!("approved via bound token {}", tok.token_id),
                },
                Err(err) => PolicyDecision::Deny {
                    code: "AUTHORIZATION".into(),
                    reason: err.to_string(),
                },
            };
        }

        let seq = TOKEN_SEQ.fetch_add(1, Ordering::Relaxed);
        PolicyDecision::RequireApproval {
            request: ApprovalRequest {
                request_id: format!("req-{seq:08x}"),
                run_id: run_id.to_string(),
                principal_id: principal.id.clone(),
                action: act.action.clone(),
                target: act.target.clone(),
                params_hash: params_hash(&act.action, &act.target, &act.params),
                risk: act.risk,
                reversible: act.reversible,
                data_to_send: act.data_to_send.clone(),
                expires_at: now + Duration::minutes(10),
            },
            reason: if self.trust.is_tainted() {
                "untrusted external content requires explicit confirmation".into()
            } else {
                format!("{:?}-risk action requires explicit approval", act.risk)
            },
        }
    }
}

fn is_loopback_host(target: &str) -> bool {
    let host = target
        .strip_prefix("http://")
        .or_else(|| target.strip_prefix("https://"))
        .unwrap_or(target)
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let mut rest = text;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if i == 0 {
            let Some(after) = rest.strip_prefix(part) else {
                return false;
            };
            rest = after;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            let Some(pos) = rest.find(part) else {
                return false;
            };
            rest = &rest[pos + part.len()..];
        }
    }
    true
}
