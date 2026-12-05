# Jarvis Threat Model (`THREAT_MODEL.md`)

- **Baseline**: Jarvis Core v3.0 (`oblivion` workspace)
- **Scope**: Agent runtime, tools/sandbox, skills/connectors, memory, gateway/APIs, and 5 independent product clones.

| Threat | Attack Vector | Mitigation & Control | Verification |
|---|---|---|---|
| Prompt injection via web/docs/memory | Untrusted web pages, uploads, or memories instruct agent to run tools | `TrustLabel::Untrusted` tainting in `oblivion-policy`; tainted sessions cannot bypass approval via `allow` rules | `test_policy_enforcement`, `test_subagent_contracts` |
| Malicious skills / plugins | Skill instructions/scripts attempt secret reads (`~/.ssh`, `.env`), exfiltration (`curl`), or prompt injection | Static `scan_skill_content` in `oblivion-skills::scanner`; SHA-256 manifest integrity & `ScopeGrant` in `oblivion-connectors` | `oblivion-skills::scanner::tests`, `connector_conformance` |
| SSRF & data exfiltration | Tool fetches loopback/private IPs or follows redirects to internal metadata services | `oblivion-tools::web` IP/CIDR validation on initial request + redirects; `strict_offline` zero-egress in `oblivion-policy` | `test_network_allow_list`, `live_redirect_to_blocked_target_is_rejected` |
| Shell / process escape | Unbounded child processes or secret env leakage | Windows Job Object tree termination + restricted token in `oblivion-tools::sandbox` | `test_sandbox`, `milestone_sandbox_check` |
| Cross-tenant / unauthorized access | User or agent accesses another workspace's profiles/data | `WorkspaceManager` RBAC (`Owner`/`Admin`/`Operator`/`Developer`/`Viewer`) & `IsolatedAgentProfile` boundaries | `workspace_rbac` |
| Secret leakage in logs/traces | API keys or tokens written to `.jsonl` traces, audit ledger, or compacted memory | `SecretsScanner::redact_text` before trace write, `audit_events` insert, and `compact_memories` | `trace_redacts_secrets_before_writing`, `test_audit_ledger`, `test_memory_provenance_and_compaction` |
