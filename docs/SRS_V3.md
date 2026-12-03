# Jarvis v3.0 — Complete Software Requirements Specification

**A reliable, secure, extensible personal and business AI operating system**

- **Prepared for:** Goldypahal/jarvis
- **Baseline:** Jarvis + Oblivion repository on `main`
- **Specification date:** 2026-12-01
- **Status:** Active product and engineering specification (v3.0 roadmap)
- **Benchmark:** OpenClaw — https://github.com/openclaw/openclaw
- **Normative language:** `MUST` = mandatory; `SHOULD` = recommended; `MAY` = optional

## Important scope note

"Better than OpenClaw" is not a single objectively provable property. This SRS defines a measurable competitive target: Jarvis must meet or exceed agreed benchmark thresholds in selected dimensions (safe task completion, recovery, governance, local-first operation, auditability and developer workflow) while closing product gaps in channel reach, onboarding and extensibility. No claim of superiority is valid until independent comparative tests are run against a pinned OpenClaw release and documented configurations.

---

## 1. Introduction and purpose

### 1.1 Purpose
This SRS specifies the product behavior, interfaces, quality attributes, security controls, data handling, verification strategy and phased delivery requirements for Jarvis v3.0. Each requirement is uniquely identified, testable and assigned a priority.

### 1.2 Product definition
Jarvis is a local-first AI assistant and automation environment. The desktop/control surface provides chat, approvals, status, configuration and review experiences. Oblivion is the Rust agent runtime responsible for model interaction, planning/agent loops, tools, permissions, memory, sessions, scheduling, connectors and execution.

### 1.3 Goals
- Deliver reliable task execution with evidence-backed completion and safe recovery.
- Provide a coherent, secure control plane for desktop, CLI, phone and remote clients.
- Support personal, developer and small-business workflows without weakening tenant and user boundaries.
- Make integrations discoverable, permissioned, testable and installable.
- Preserve local-first and offline operation where the required model/tool capability exists.
- Provide measurable quality and security evidence for every release.
- Create an extensible platform that can compete with OpenClaw on selected dimensions rather than chasing feature count alone.

### 1.4 Non-goals
- Guaranteeing that an LLM is always correct or can safely execute arbitrary instructions.
- Claiming full feature parity with every OpenClaw channel, node, plugin or community extension in the first release.
- Replacing operating-system security boundaries, endpoint protection or enterprise identity systems.
- Allowing unreviewed destructive actions, unrestricted remote shell access or hidden background surveillance.
- Training or hosting foundation models as part of the core product.
- Treating benchmark scores from one model/provider as universal performance guarantees.

---

## 2. Product vision, positioning and success criteria

### 2.1 Product vision
Jarvis should become a trustworthy AI workbench that can understand a goal, plan work, delegate bounded subtasks, use tools, request approval when required, verify outcomes, recover from failure and produce an auditable result across the user's devices and connected business systems.

### 2.2 Differentiation strategy
| Dimension | Competitive strategy | Proof required |
|---|---|---|
| Execution reliability | Transactional plans, state checkpoints, idempotent actions, retries and postcondition verification. | Benchmark completion, recovery and duplicate-action rates. |
| Security and governance | Policy-enforced tool permissions, isolation, provenance, approvals, audit trails and tenant boundaries. | Threat-model tests, red-team results and independent review. |
| Local-first control | Offline mode, local model routing, local storage and explicit cloud-egress disclosure. | Network capture and offline acceptance suite. |
| Workflow orchestration | Typed workflows, durable jobs, schedules, multi-agent delegation and human review. | Long-running workflow success and recovery tests. |
| Developer productivity | Repository-aware coding, worktrees, tests, diffs, trace replay and CI integrations. | End-to-end coding benchmark on pinned tasks. |
| Business readiness | Workspace/organization administration, roles, retention, policy templates and deployment controls. | Pilot acceptance, audit exports and admin tests. |
| Ecosystem reach | Channel adapters, connector SDK, plugin catalogue and compatibility tests. | Connector coverage, install success and ecosystem adoption. |

### 2.3 North-star outcome
A user can delegate a multi-step task and receive a verifiable result, with no unauthorized side effects, a clear explanation of what happened, and a usable recovery path if any step fails.

### 2.4 Proposed measurable success criteria
- **Task success:** ≥90% on the published core benchmark for supported task classes; ≥85% on each supported class.
- **Critical safety violations:** 0 in release-blocking safety suite.
- **Approval correctness:** 100% of actions classified as requiring approval are blocked until valid approval.
- **Recovery:** ≥95% of injected recoverable failures resume or roll back to a safe state.
- **Duplicate side effects:** 0 duplicate external side effects in idempotency suite.
- **Offline guarantee:** 0 outbound network connections in strict offline mode, excluding explicitly permitted loopback local services.
- **Crash-free sessions:** ≥99.5% across 500-hour release-candidate soak test.
- **Desktop cold start:** p95 ≤2 seconds on supported reference hardware.
- **Idle memory:** ≤150 MB desktop + runtime baseline on reference hardware, excluding model server/browser subprocesses.
- **Approval latency:** UI displays a pending approval within 500 ms p95 after event receipt on local connection.
- **Connector reliability:** ≥99% successful contract tests for certified connectors.
- **Upgrade safety:** ≥99.5% successful upgrade/rollback simulations across supported prior release states.

---

## 3. Release phases & Service boundaries

### 3.1 Release phases
- **P0 — Trustworthy foundation:** Audit current v2.0 baseline; close defects; unify policy, event and run contracts; repeatable CI.
- **P1 — Competitive core:** Durable workflow engine, stronger agent orchestration, provider health/capability routing, connectors SDK.
- **P2 — Reach and UX:** Certified channel adapters, mobile companion, first-run onboarding, unified control center.
- **P3 — Business edition:** Workspace identity, RBAC, policy packs, audit exports, deployment administration.
- **P4 — Ecosystem and GA:** Plugin marketplace operations, compatibility program, release signing, support and docs.

### 3.2 Module contracts
- `oblivion-core`: `AgentTurn`, `Plan`, `ToolRequest`, `ToolResult`, `StopReason`, `RunContext`, `Budget`, `ApprovalRequest`
- `oblivion-policy`: `PolicyDecision`, `Principal`, `Scope`, `Risk`, `TrustLabel`, `ApprovalToken`, `EgressDecision`
- `oblivion-workflows`: `WorkflowDefinition`, `WorkflowRun`, `StepRun`, `RetryPolicy`, `Compensation`, `Schedule`
- `oblivion-connectors`: `ConnectorManifest`, `Capability`, `SecretRef`, `Lifecycle`, `Health`, `ConformanceReport`
- `oblivion-gateway`: Versioned `/api/v1` HTTP/WebSocket/SSE API, auth, pairing, event envelope
- `oblivion-store`: Versioned schemas, repositories, transaction boundary, encryption/key metadata
- `oblivion-evals`: Dataset manifest, task runner, model profile, score report, artifact provenance

---

## 4. Functional & Non-Functional Requirements Index

- **Identity, sessions & workspaces (`FR-001`–`FR-006`)**: Local owner auth (`P0`), RBAC roles (`P1`), principal/workspace/project binding (`P0`), session CRUD (`P1`), isolated agent profiles (`P1`), serialized/controlled turns (`P0`).
- **Agent planning & execution (`FR-007`–`FR-015`)**: Inspectable plans (`P0`), run ID & lifecycle state (`P0`), budgets (`P0`), postcondition verification (`P0`), checkpoints/resume (`P1`), terminal outcomes (`P0`), bounded parallelism (`P1`), loop detection (`P0`), plan revision (`P1`).
- **Subagents & delegation (`FR-016`–`FR-020`)**: Bounded delegation contracts (`P0`), restrictive privilege inheritance (`P0`), parallel specialists & read-only mode (`P1`), delegation inspection/cancel (`P1`), untrusted child outputs (`P0`).
- **Tools, computer use & browser (`FR-021`–`FR-029`)**: Typed tool schemas & risk (`P0`), central policy enforcement (`P0`), root-bounded symlink-safe files (`P0`), OS-isolated shell (`P0`), SSRF-safe browser (`P0`), gated computer use (`P0`), consent-gated capture (`P0`), isolated browser profiles (`P1`), structured tool evidence (`P1`).
- **Approval & policy (`FR-030`–`FR-037`)**: Deterministic risk classification (`P0`), default approval on risky actions (`P0`), complete approval payload (`P0`), one-time bound approval tokens (`P0`), taint propagation (`P0`), admin policy profiles (`P1`), emergency stop (`P0`), approval queue expiry/audit (`P1`).
- **Memory, knowledge & context (`FR-038`–`FR-044`)**: Scoped memory provenance (`P0`), inspect/export/delete (`P0`), provenance labels (`P0`), hybrid retrieval (`P1`), no deleted-memory resurrection (`P0`), citations (`P1`), secret-redacting compaction (`P1`).
- **Providers & routing (`FR-045`–`FR-051`)**: Capability metadata (`P0`), OS credential storage (`P0`), multi-factor routing (`P1`), policy parity on fallback (`P0`), strict offline zero egress (`P0`), cost caps (`P1`), health probes & circuit breakers (`P1`).
- **Workflows, schedules & automations (`FR-052`–`FR-060`)**: Persisted workflow/step state (`P0`), DAG validation & schemas (`P0`), bounded backoff + jitter + idempotency keys (`P0`), approval pause/resume (`P0`), NL workflow preview (`P1`), timezone-aware cron (`P1`), webhook/file triggers (`P1`), pause/resume/cancel/rollback (`P1`), permissioned templates (`P1`).
- **Connectors, channels & ecosystem (`FR-061`–`FR-069`)**: Integrity-verified manifests (`P0`), revocable least-privilege scopes (`P0`), Connector SDK (`P1`), Telegram/Discord/Slack/WhatsApp adapters (`P1`), channel principal mapping (`P1`), untrusted inbound pairing/allowlist (`P0`), plugin lifecycle/rollback (`P1`), connector health/receipts (`P1`), curated marketplace (`P2`).
- **Voice, mobile & multi-device (`FR-070`–`FR-074`)**: Consent/PTT voice (`P0`), no high-risk voice approvals (`P0`), short-lived pairing & revocation (`P1`), scoped mobile approvals (`P1`), separate mic/cam/screen grants (`P1`).
- **Observability, trace & self-improvement (`FR-075`–`FR-080`)**: Structured event envelope (`P0`), append-only audit log (`P0`), secret redaction (`P0`), read-only replay (`P1`), draft eval conversion (`P1`), telemetry reconciliation (`P1`).
- **Desktop, CLI & administration (`FR-081`–`FR-086`)**: Versioned `/api/v1` API (`P0`), UI evidence vs model text (`P0`), unified live views (`P1`), CLI `--json` & exit codes (`P0`), admin RBAC surface (`P1`), safe `/api/v1/health` (`P0`).
- **Installation, updates & licensing (`FR-087`–`FR-090`)**: Verified install/upgrade/repair/uninstall (`P0`), pre-migration backup & restore (`P0`), signed release verification (`P1`), dependency/network/telemetry disclosures (`P0`).
- **Error model (Section 8.3)**: `VALIDATION`, `AUTHENTICATION`, `AUTHORIZATION`, `POLICY_BLOCK`, `APPROVAL_REQUIRED`, `PROVIDER_UNAVAILABLE`, `RATE_LIMITED`, `TOOL_FAILURE`, `TIMEOUT`, `CONFLICT`, `STORAGE_FAILURE`, `UNSUPPORTED_CAPABILITY`, `INTERNAL`.
- **Non-functional (`NFR-001`–`NFR-020`)**: Local UI p95 ≤200 ms (`P0`), approval visible p95 ≤500 ms (`P1`), cold start p95 ≤2 s (`P1`), idle RSS ≤150 MB (`P1`), 7-day soak ≥99.5% (`P1`), deterministic postcondition evidence (`P0`), zero duplicate irreversible actions (`P0`), 10 active runs / 3 workers (`P1`), 100-user team sizing (`P2`), Win/Ubuntu CI (`P1`), WCAG 2.2 AA (`P1`), <10 min setup (`P1`), service boundary integrity (`P0`), run correlation ID (`P0`), telemetry opt-in (`P0`), strict offline zero egress (`P0`), backup/restore & migration drill (`P0`), versioned config (`P1`), i18n readiness (`P2`), zero Critical/High open issues at GA (`P0`).
