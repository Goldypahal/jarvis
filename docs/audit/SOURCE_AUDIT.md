# Jarvis Phase 0 Source Audit (`SOURCE_AUDIT.md`)

- **Audit Date**: 2026-12-03
- **Repository Root**: `D:\Jarvis`
- **Branch**: `main`
- **Commit SHA**: `8744d38ae66e9080a0206114acdddb68cb801619` (merge of `roadmap/v3-p0`, Jarvis v3.0 Phase P0 complete)
- **Remote**: `origin` -> `https://github.com/Goldypahal/jarvis.git`
- **Other Branches**: `roadmap/m1`..`roadmap/m10`, `roadmap/v3-p0` (local & origin)
- **Working Tree**: Clean except `docs/MASTER_SRS.md` and `docs/audit/*` created during this audit.

## 1. Languages, Frameworks & Crates
- **Rust Workspace (`oblivion/`)**: 8 crates (`oblivion-cli`, `oblivion-core`, `oblivion-mcp`, `oblivion-policy`, `oblivion-providers`, `oblivion-skills`, `oblivion-store`, `oblivion-tools`), 503 locked Cargo packages in `oblivion/Cargo.lock`.
- **Web Desktop (`web/`)**: Python Flask (`>=3.0.0,<4.0.0`) in `web/app.py`, `web/oblivion_bridge.py`, `web/templates/index.html`, `web/static/js/oblivion.js`, `web/static/css/oblivion.css`.
- **Legacy (`legacy/nexus/`)**: Archived Python prototype; excluded from production features per `docs/DECISIONS.md`.
- **Embedded Web UI**: `oblivion/crates/oblivion-cli/web/index.html` served via Axum (`oblivion --web`).

## 2. Entrypoints, APIs & Storage
- **CLI / TUI / Daemon**: `oblivion/crates/oblivion-cli/src/main.rs` (supports `--web`, `--json`, `--hardware`, `--models`, `--usage`, `--sessions`, `--schedule`, `--eval`, `--trace`, `--phone`, `--screen`, `--gallery`, `--hooks`).
- **Gateway HTTP/SSE API**: `oblivion/crates/oblivion-cli/src/web.rs` — `/api/v1/*` namespace, unauthenticated `/api/v1/health`, `/api/v1/auth/lock` & `/api/v1/auth/unlock`, `/api/v1/send` (with conflict serialization), `/api/sessions`, `/api/memory`, `/api/collections`, `/api/approvals`, `/api/connectors`, `/api/evals`, `/api/phone`, `/api/traces`, `/api/voice`.
- **Database (`oblivion-store`)**: SQLite (`~/.oblivion/oblivion.db`) with WAL mode, `sqlite-vec`, FTS5 (`memories_fts`), schema version `CURRENT_VERSION = 8` (`migrations.rs`: `sessions`, `usage`, `memories`, `scheduled_tasks`, `pending_approvals`, `notifications`, `document_collections`, `indexed_documents`, `audit_events` append-only with triggers). Pre-migration `VACUUM INTO` automatic backup + `PRAGMA integrity_check` + `Store::restore_from`.

## 3. Code Hygiene & Secret Scan
- **TODO / FIXME / Stub Scan**: `git grep -n -E "TODO|FIXME|placeholder|NotImplemented" oblivion/crates/ web/` -> 0 production TODO/FIXME/fake stubs (only HTML `<input placeholder=...>` attributes, PPTX slide placeholder parsing, and test strings).
- **Secret Scan**: `git grep -n -E "sk-[A-Za-z0-9]{20,}|ghp_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{35}" oblivion/ web/` -> 0 real secrets; all 10 matches are synthetic test strings in `trace.rs`, `milestone_sandbox_check.rs`, `test_secrets_scanner.rs`, and `test_audit_ledger.rs`.
- **Known Stale / Ignored Artifacts**: `oblivion/t1.log`, `nexus_web_memory.db`, `.pytest_cache/` (gitignored).
