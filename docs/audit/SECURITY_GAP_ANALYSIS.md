# Security Gap Analysis (`SECURITY_GAP_ANALYSIS.md`)

- **Baseline Commit**: `8744d38ae66e9080a0206114acdddb68cb801619`
- **Secret Scan Result**: 0 leaked production secrets in tracked `oblivion/` or `web/`. All 10 regex hits are test fixtures.

## Controls Verified (P0 Baseline)
1. **Default-Deny Policy & Bound Approval Tokens (`oblivion-policy`)**: Action, target, params hash, principal, run ID, and expiry are cryptographically/structurally bound and single-use (`policy_contracts`, `test_policy_enforcement`).
2. **Untrusted Input Taint Propagation**: Tainted sessions (`untrusted_content`) and untrusted subagent children cannot bypass approval via `allow` rules (`test_policy_enforcement`, `test_subagent_contracts`).
3. **SSRF & Network Allowlist (`oblivion-tools`)**: `web_fetch` and `web_search` enforce private/loopback IP blocking on initial requests and HTTP redirects (`test_network_allow_list`, `web::tests::live_redirect_to_blocked_target_is_rejected`).
4. **Windows Process Sandbox (`oblivion-tools/src/sandbox.rs`)**: Job Object tree termination on timeout and restricted tokens (`test_sandbox`).
5. **Tamper-Evident Audit & Redaction (`oblivion-store/src/audit.rs`, `oblivion-cli/src/trace.rs`)**: Append-only `audit_events` triggers + hash chaining; secret redaction before trace/audit persistence.
6. **Strict Offline Zero-Egress**: Enforced via `oblivion-policy` (`strict_offline_and_emergency_stop_block_execution`).

## Open Security Gaps (Prioritized)
| ID | Severity | Gap | Mitigation / Target Phase |
|---|---|---|---|
| SEC-01 | High | Single-user local model; no multi-tenant workspace RBAC or gateway trust boundary separation yet | Implement RBAC + tenant-scoped data access in `oblivion-policy` & `oblivion-store` (Master SRS Phase 2 / P3) |
| SEC-02 | High | No Docker/SSH isolated execution backends yet (host Windows Job Object only) | Add container/remote execution fabric in Phase 3 (`Execution Fabric`) |
| SEC-03 | High | Skill/Plugin static security scanner & cryptographic signature verification incomplete | Add AST/regex scanner for secret/shell/network access + Ed25519 manifest signing |
| SEC-04 | Medium | Browser automation lacks isolated credential vault references & full CDP session isolation | Add isolated browser profiles + vault references so secrets never enter model context |
| SEC-05 | Medium | No automated SBOM generation (`cargo-cyclonedx` / `pip-audit`) in CI | Add SBOM + `cargo audit` / `pip-audit` gate in CI |
| SEC-06 | Medium | Inbound channel pairing/allowlists not yet built (no messaging adapters shipped yet) | Enforce DM pairing & per-channel allowlists before enabling any messaging adapter |
