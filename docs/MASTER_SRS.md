JARVIS MASTER SOFTWARE REQUIREMENTS SPECIFICATION
Unified Agent Platform + Five Independent AI Employee Products | Version 2.0 | 01 December 2026
Status: Proposed baseline for source audit, architecture approval and phased implementation. This document does not assert that any feature already exists.
Product principle: combine documented capability classes of Hermes Agent and OpenClaw, then extend them with Jarvis-specific value. Feature parity means equivalent tested behavior, not copying source code, branding, prompts or documentation.
Document control
Field
Value
Product
Jarvis autonomous AI assistant and agent platform
Reference baseline
Official Hermes Agent and OpenClaw documentation/repositories consulted 01-Dec-2026
Delivery model
Jarvis Core plus five separately deployable product distributions
Primary rule
Audit existing Jarvis source before implementation
Requirement lifecycle
Proposed → Designed → Implemented → Verified → Released
1. Executive summary
Jarvis is a model-agnostic, extensible, multimodal agent platform operating through web, desktop, CLI, messaging channels, IDE protocols and paired mobile devices. It supports persistent memory, skills, tools, browser/computer use, scheduled automation, multi-agent collaboration, model routing, plugins, multimodal I/O and enterprise governance.
Jarvis also produces five independent AI employee products: QA, Knowledge, Tender, Invoice and Lead Research. Each product must install, configure, secure, deploy, test, version and operate independently. Shared source templates and versioned upstream releases are allowed; mandatory central runtime dependencies are not.
2. Goals and non-goals
2.1 Goals
Deliver a traceable feature-parity implementation for the documented Hermes and OpenClaw capabilities.
Provide durable agent execution, observable tool calls, recoverable workflows and human approvals.
Support hosted and local models, provider routing, fallbacks, credential pools and usage budgets.
Provide portable skills, plugins, MCP, channel adapters and workflow extensions.
Offer Web UI, CLI/TUI, messaging gateway, API, IDE/ACP and staged desktop/mobile experiences.
Create five specialized products with independent repositories, databases, credentials, deployments and releases.
Make security, privacy, provenance, evaluation and truthful completion reporting core requirements.
2.2 Non-goals
Blindly copying upstream code, product branding, logos, prompts or documentation.
Claiming an integration exists merely because it appears in a feature list.
Enabling unrestricted host execution, unattended sensitive submissions or automatic financial approvals.
Guaranteeing every provider/channel regardless of credentials, regional access, terms or platform API availability.
Shipping every native desktop/mobile capability in the first milestone.
3. Product structure
Distribution
Purpose
Independence
Jarvis Core
General-purpose assistant/runtime
Standalone install, state, identity, sessions and config
Jarvis QA
AI Software QA Engineer
Independent repo, DB, secrets, deployment and tests
Jarvis Knowledge
Enterprise Knowledge Assistant
Independent repo, DB, file store, tenant boundary
Jarvis Tender
Tender/RFP Intelligence
Independent repo, DB, evidence ledger and deployment
Jarvis Invoice
Invoice Processing Employee
Independent repo, DB, approval/audit trail
Jarvis Lead Research
Lead Research Employee
Independent repo, DB, source provenance and deployment
Create five clones from an audited, tagged Jarvis baseline. Preserve the original. Upstream improvements may be propagated through documented releases/cherry-picks. A clone must continue operating if the original repository and the other four products are unavailable.
4. User classes
Personal user; developer; workspace administrator; agent operator; product specialist; security/compliance reviewer; platform/plugin maintainer.
5. Functional requirements
5.1 Agent runtime and sessions
JR-CORE-001: Stream responses and structured tool calls; persist run state and events.
JR-CORE-002: Explicit states: queued, planning, running, waiting_user, waiting_approval, completed, failed, cancelled, timed_out.
JR-CORE-003: Persist session, run, tool invocation, artifact, error, usage, timing and approval metadata.
JR-CORE-004: Resume sessions, support controlled branching, cancellation, timeout, retry and recovery.
JR-CORE-005: Support per-agent identity/personality/context files (e.g. SOUL.md, USER.md, AGENTS.md).
JR-CORE-006: Support bounded context references to files, folders, Git diffs and URLs.
JR-CORE-007: Ask for clarification or authorization when intent, data or permissions are insufficient.
JR-CORE-008: Verify postconditions before claiming completion; expose truthful progress and evidence.
5.2 Memory and learning loop
JR-MEM-001: Short-term context and curated durable memory for preferences, projects, environment and learned facts.
JR-MEM-002: Cross-session lexical/full-text recall, optional semantic search, summaries and source references.
JR-MEM-003: Pluggable memory providers with tenant/user/agent isolation and explicit sharing policy.
JR-MEM-004: User controls for inspect, correct, export, retention and deletion, including source-aware removal.
JR-MEM-005: Agent may propose reusable skills from experience; skill self-improvement must be versioned, diffable, tested and approval-gated.
JR-MEM-006: Retrieved memories and files are untrusted data; defend against prompt injection.
5.3 Skills, plugins and tools
On-demand skills with progressive disclosure, metadata, versioning, dependencies and portable packaging; support Agent Skills compatibility where practical.
Skill discover/install/update/disable/remove/inspect/learn; scan content for secret access, suspicious shell/network behavior and prompt injection.
Plugin SDK for tools, channels, providers, memory, context engines, hooks, UI extensions and workflow nodes.
Plugin lifecycle with permissions manifest, provenance, signatures/checksums, dependency pinning, compatibility checks, rollback and uninstall.
Typed tool registry with schemas, validation, toolsets, discovery/search, action-level policy, timeouts, structured output and audit trace.
Core tool categories: web search/fetch/extract; browser; terminal/process; files/edit/patch; memory/session search; messaging; agents/sessions; automation; nodes/computer; media; PDF/document; diagnostics.
MCP client for stdio and HTTP transports, server-specific tool filtering and credential isolation.
5.4 Execution, terminal and sandbox
Pluggable local, Docker/container, SSH/remote and optional serverless execution backends (e.g. Daytona, Modal, Vercel Sandbox only when validated).
Isolate filesystem, process, environment, network egress, CPU, memory, disk and execution time.
Profiles: read-only, workspace-write, allowlisted command, elevated; default deny for host execution.
Require approval for destructive/high-impact operations; record command, identity, policy decision and output.
Process lifecycle management; programmatic tool composition in constrained execution; checkpoints before risky edits and verified rollback.
Test sandbox escape, path traversal, environment/credential leakage, network exfiltration and orphan processes.
5.5 Browser and computer use
Browser automation through supported local Chromium/CDP and optional cloud browser providers.
Navigate, inspect DOM/accessibility, tabs, screenshots, click, type, select, upload/download under policy.
Isolated browser profiles; encrypted credential vault references; secrets never enter model context.
Computer use only on paired/authorized devices with explicit camera/screen/location permissions.
Domain policy, anti-SSRF, download controls, session isolation, action trace and evidence capture.
Require confirmation before sensitive form submission, purchase, external publication or irreversible action.
5.6 Gateway and messaging channels
One gateway abstraction for WebChat and supported messaging adapters, with streaming/chunking, reconnect, queueing and diagnostics.
Adapters for Telegram, Discord, Slack, WhatsApp, Signal, Microsoft Teams, Google Chat, Matrix, iMessage/BlueBubbles, IRC, SMS and email.
Optional adapters may include Feishu/Lark, Mattermost, Nextcloud Talk, Nostr, Twitch, LINE, QQ, Zalo, WeCom/Weixin and others only where lawful API access and credentials exist.
DM pairing, allowlists, group mention activation, channel/account identity mapping and per-channel tool policy.
Per-peer/per-channel/per-account session isolation; no shared private context by default in multi-user deployments.
Adapters are optional and independently disableable; unavailable channels must not take down core runtime.
5.7 Multi-agent and workflows
Named specialist bots with separate identity, model preferences, memory, skills, routines and conversations.
Subagent delegation with isolated context, restricted toolsets, explicit contracts, budgets, timeouts and result aggregation.
Configurable parallelism, backpressure, cancellation, parent-child task tree and agent-to-agent permissions.
Routing by channel, account, peer, workspace, task type and explicit binding; deny cross-agent transcript access by default across trust boundaries.
Workflow graphs/pipelines with typed inputs/outputs, branching, retries, checkpoints and human approval nodes.
Bounded swarm/collector patterns with concurrency and termination budgets; ACP-compatible editor integration.
5.8 Automation
Natural language and cron scheduling; timezone-aware recurrence; create/list/update/pause/resume/run-now/delete.
Heartbeat routines, quiet hours, cost caps and delivery to authorized channels.
Lifecycle hooks for policy, audit, metrics, alerts and tool interception.
Signed webhooks with replay protection, rate limits, schema validation, retries and dead-letter queue.
Prevent unbounded loops and overlapping jobs unless explicitly configured.
5.9 Models and resilience
Provider abstraction for major hosted APIs and local OpenAI-/Anthropic-compatible endpoints.
Routing by quality, latency, cost, modality, context length, region and data policy; provider/model allowlists and denylists.
Fallback chains for outages/rate limits/auth errors; no silent downgrade for sensitive tasks.
Credential pools with rotation/quota tracking; separate routing for vision, embeddings, speech and compression.
Prompt caching when provider supports it; usage/cost telemetry and hard budgets per user, workspace and product.
Local endpoints such as Ollama, llama.cpp, vLLM, SGLang and LM Studio only after compatibility tests.
5.10 Multimodal
Image input and vision analysis; audio input/transcription; voice notes; text-to-speech.
Interactive voice mode with turn detection/interruption where provider supports it; optional wake word with visible microphone state and consent.
Video input/analysis, image generation and video generation via optional adapters.
Validate media type/size, apply retention controls and disclose missing credentials or unsupported modalities.
5.11 User and developer surfaces
Web Control UI for chat, sessions, agents, tools, skills, plugins, schedules, approvals, logs, gateway health and usage.
CLI and TUI for onboarding, config validation, providers, channels, agents, sessions, skills, plugins, cron, diagnostics, backup and updates.
OpenAI-compatible HTTP API with documented authentication, streaming and compatibility limits.
ACP/IDE integration for chat, tool activity, diffs, terminal commands and approval prompts.
Staged Windows/macOS/Linux desktop apps and iOS/Android nodes with secure pairing and permissioned device commands.
Accessible responsive UI; no dead buttons or fake metrics.
5.12 Five specialized products
Product
Required workflows
Critical controls
QA
GitHub/repo analysis, test generation/execution, defect analysis, PR review, CI, coverage and QA reports
Real isolated test execution; evidence/logs; no fake pass claims; approval before write/merge
Knowledge
PDF/DOCX/XLSX/CSV/TXT ingestion, OCR, hybrid retrieval, reranking, RAG, citations, multiple KBs
Citation validation; permission-filtered retrieval; source-grounded answers; deletion propagation
Tender
RFP/tender parsing, eligibility/deadline/EMD extraction, clause references, compliance matrix, bid readiness
Evidence page/section, confidence, human review; no autonomous bid submission
Invoice
OCR, field/line extraction, arithmetic, duplicate detection, configurable tax checks, PO match and approvals
Field confidence; versioned rules; no autonomous payment/ledger posting
Lead Research
Compliant public-source discovery/enrichment, ICP scoring, deduplication, briefs and CRM export
Source provenance, privacy, confidence labels, lawful acquisition
6. Non-functional requirements
ID
Requirement
NFR-001
Reliability: durable runs and recoverable jobs; set SLOs after baseline load testing.
NFR-002
Performance: define p50/p95 by workload/provider/model/deployment; avoid arbitrary universal targets.
NFR-003
Scalability: queue-based workers, configurable concurrency and per-tenant quotas.
NFR-004
Security: least privilege, secure defaults, threat modeling, dependency scanning and regular review.
NFR-005
Privacy: data minimization, tenant isolation, configurable retention, export and deletion.
NFR-006
Observability: structured redacted logs, traces, metrics, run IDs and correlation IDs.
NFR-007
Portability: tested local/container/cloud setup and explicit OS support matrix.
NFR-008
Maintainability: typed interfaces, modular boundaries, migrations, API versioning and ADRs.
NFR-009
Accessibility: keyboard navigation and screen-reader support for core flows.
NFR-010
Cost control: per-run budgets, usage metering, model routing and hard caps.
NFR-011
Recovery: tested backup/restore, checkpoint integrity and disaster recovery runbooks.
NFR-012
Compatibility: versioned plugin/tool APIs and documented deprecation policy.
7. Security and trust
Threat-model prompt injection, malicious skills/plugins, compromised connectors, SSRF, shell injection, path traversal, credential theft, session leakage, cross-tenant access, supply-chain compromise and denial of service.
Separate gateway/deployment trust boundaries for mutually untrusted organizations; personas in one process are not hard isolation.
Default-deny host execution; tool policy, allowlist and approval must all permit sensitive operations.
Treat browser pages, uploads, skills, MCP results and tool outputs as untrusted data.
Use OS keychain/secret manager, scoped credentials, encryption, log redaction and secret scanning.
Use signed plugin packages, pinned dependencies, SBOM and vulnerability scanning.
Consent for microphone, camera, screen, location, email, messaging, external writes and financial actions.
Tamper-evident audit, kill switch, credential revocation, session termination and incident response.
8. Data and APIs
Core entities: User, Organization, Workspace, Agent, Session, Message, Run, Task, Tool, ToolInvocation, Approval, Provider, CredentialReference, Skill, Plugin, Channel, Schedule, Hook, Webhook, MemoryRecord, Artifact, AuditEvent and UsageRecord.
Product-specific entities remain in each product's own schema/database with independent migrations.
Every object carries authorization scope; secrets are references, never ordinary plaintext fields.
Versioned REST APIs, WebSocket/SSE streaming, typed tool/event schemas, MCP, ACP and signed webhooks.
Document retention/deletion for transcripts, memory, artifacts, browser data and uploaded files.
9. Testing and acceptance
Layer
Evidence required
Unit/integration
Policy, parsers, routing, schemas, DB, queues and business rules; real test DB
Contract
API, MCP, plugin, ACP, provider and channel adapter compatibility
Security
Prompt injection, SSRF, sandbox escape, secret leakage, authz and tenant isolation
AI evaluation
Golden datasets for task success, groundedness, citations, tool correctness, cost and latency
End-to-end
Channel/UI → runtime → tools → approval → artifact journeys
Recovery
Provider outage, worker crash, duplicate delivery, cancellation, rollback and restore
Product acceptance
Product-specific datasets and pass thresholds approved before implementation
IMPLEMENTED and VERIFIED are separate statuses. A feature is VERIFIED only when code exists, tests execute and pass, and evidence is retained. A build success or mock response is not verification.
10. Delivery phases
Phase
Scope
Exit gate
0
Audit Jarvis source, Git, architecture, tests, dependencies, security and incomplete work
Evidence-backed audit and decisions approved
1
Tag baseline; create five isolated clones; remove secrets; verify remotes/startup
Five independent repos and smoke tests
2
Runtime, tools, policy, memory, skills, providers, approvals and observability
Core acceptance suite passes
3
Gateway, channels, MCP, browser, automation and web/CLI surfaces
Adapter matrix verified
4
Voice/media, desktop/mobile nodes, IDE/ACP, batch and workflows
Platform acceptance tests pass
5–9
QA, Knowledge, Tender, Invoice and Lead Research products
Product benchmarks and acceptance pass
10
Security/load tests, deployment, backup, licensing, billing/support
Release readiness approval
11. Deliverables and traceability
Master audit, feature parity matrix, architecture diagrams, threat model, data-flow diagrams and ADRs.
Five independent repos with README, env sample, migrations, tests, deployment and product-specific SRS addendum.
API/database/plugin/channel/provider SDK documentation.
Test reports, benchmark results, SBOM, security assessment and release readiness.
Runbooks, backup/restore, monitoring, incident response, known limitations and rollback.
Traceability: requirement ID → source inspiration → design component → code path → test ID → evidence → release.
12. Risks and controls
Risk
Control
Scope explosion
P0/P1/P2/P3 priorities; ship core and one pilot before advanced surfaces.
Integration drift
Adapter interfaces, contract tests, credential checks and capability detection.
Security regressions
Default deny, sandbox, approvals, threat tests and security review.
Five clones diverge
Tagged upstream baseline, release/cherry-pick policy and per-clone regression.
Costs exceed value
Usage metering, hard budgets, provider routing and unit economics.
License/trademark issue
Review upstream licenses, notices, dependencies, attribution and branding before reuse.
13. Reference sources
Feature inventory reflects official documentation consulted on 01-Dec-2026. Availability can vary by release, operating system, credentials, plugin, subscription, region and third-party terms. Re-audit exact upstream versions before implementation.
Hermes feature overview: https://hermes-agent.nousresearch.com/docs/user-guide/features/overview
Hermes tools reference: https://hermes-agent.nousresearch.com/docs/reference/tools-reference
Hermes security: https://hermes-agent.nousresearch.com/docs/user-guide/security
Hermes provider fallback: https://hermes-agent.nousresearch.com/docs/user-guide/features/fallback-providers
Hermes skills: https://hermes-agent.nousresearch.com/docs/user-guide/features/skills
Hermes ACP: https://hermes-agent.nousresearch.com/docs/user-guide/features/acp
Hermes repository / MIT: https://github.com/NousResearch/hermes-agent
OpenClaw features: https://docs.openclaw.ai/concepts/features
OpenClaw tools: https://docs.openclaw.ai/tools/index.html
OpenClaw sessions: https://docs.openclaw.ai/session
OpenClaw multi-agent: https://docs.openclaw.ai/concepts/multi-agent/index.html
OpenClaw exec approvals: https://docs.openclaw.ai/tools/exec-approvals
OpenClaw security trust model: https://docs.openclaw.ai/gateway/security/trust-model
OpenClaw repository / MIT: https://github.com/openclaw/openclaw