# Target Architecture (`TARGET_ARCHITECTURE.md`)

- **Target**: Modular monolith Jarvis Core (`oblivion` workspace) + five independently deployable product repositories cloned from an audited, tagged baseline.

## Core Subsystems (Jarvis Core)
1. **Agent Runtime (`oblivion-core`)**: Durable `RunLifecycle`, `ExecutionPlan` postconditions, `SOUL.md`/`USER.md`/`AGENTS.md` context assembly, bounded subagents.
2. **Policy & Governance (`oblivion-policy` + `oblivion-store::audit`)**: Default-deny action policy, RBAC/tenant isolation, tamper-evident hash-chained audit, secret vault references.
3. **Model Router (`oblivion-providers`)**: Capability-aware routing, credential pools, fallback chains without silent policy downgrade, strict offline zero-egress, usage budgets.
4. **Tool & Execution Fabric (`oblivion-tools`)**: Typed tool registry, local Windows Job/restricted token + Docker/SSH backends, checkpoints & rollback.
5. **Workflows & Automation (`oblivion-workflows`)**: Durable DAGs, idempotency keys, DST-safe cron, signed webhooks, dead-letter queue.
6. **Gateway & Surfaces (`oblivion-cli`)**: Unified `/api/v1` + OpenAI-compatible HTTP API + ACP/IDE protocol + Web Control UI + CLI/TUI + optional channel adapters.

## Five Independent Product Clones
Each cloned from a tagged Jarvis Core baseline (`v3.0-p0-audit`), with its own repository, SQLite/DB migrations, `.env.example`, test suite, and deployment:
1. `jarvis-qa` — Repo/PR analysis, real isolated test execution, defect/QA reports.
2. `jarvis-knowledge` — Multi-KB ingestion/OCR, hybrid retrieval, citation validation, permission filtering.
3. `jarvis-tender` — RFP parsing, eligibility/EMD/deadline extraction, compliance matrix, human review.
4. `jarvis-invoice` — OCR, line-item arithmetic, duplicate/tax/PO checks, human approval ledger (no autonomous payment).
5. `jarvis-lead-research` — Compliant public-source enrichment, ICP scoring, deduplication, provenance, CRM export.
