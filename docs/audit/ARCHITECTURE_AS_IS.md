# Architecture As-Is (`ARCHITECTURE_AS_IS.md`)

- **Baseline**: Commit `8744d38ae66e9080a0206114acdddb68cb801619` (`main`)
- **Pattern**: Modular Rust monolith (`oblivion` workspace) + optional Flask desktop wrapper (`web/`).

## Crate & Component Topology
```
[Flask Desktop (web/app.py)] --proxies /api/oblivion/*--> [oblivion --web (Axum, oblivion-cli/src/web.rs)]
[CLI / TUI (oblivion-cli)] -----------------------------> [oblivion-core (Agent, RunLifecycle, Plan, Subagents)]
                                                              |---> [oblivion-policy (Default-deny, ApprovalToken, Taint)]
                                                              |---> [oblivion-providers (Router, Capabilities, Quotas)]
                                                              |---> [oblivion-tools (FS, Shell/Job Sandbox, Web/SSRF)]
                                                              |---> [oblivion-store (SQLite v8, FTS5, sqlite-vec, Audit, Backup)]
                                                              |---> [oblivion-mcp (Stdio/HTTP MCP)]
                                                              |---> [oblivion-skills (Skill loader)]
```

## Key Observations
- **Single-user local runtime**: Data isolation is currently per-workspace/project, not multi-tenant RBAC.
- **Strong P0 safety core**: Policy enforcement, run lifecycle, plan postconditions, subagent tainting, append-only audit ledger, and pre-migration SQLite backup/restore are all implemented and verified.
- **Missing P1–P3 surfaces**: Durable DAG workflows (`oblivion-workflows`), Docker/SSH execution backends, messaging channel adapters, OpenAI-compatible API/ACP, and the 5 independent product repositories.
