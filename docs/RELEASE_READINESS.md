# Release Readiness Report (`RELEASE_READINESS.md`)

- **Repository**: `D:\Jarvis` (`main`)
- **Audited Baseline Tag**: `v3.0-p0-audit`
- **Core Phases Completed**: Phase P0 (`8744d38`), Phase P1 (`99c43fc`), Phase P2 (`f35fd3e`), Phase P3 (`cad7e5c`), plus `oblivion-skills::scanner` and OpenAI-compatible `/v1/models` & `/v1/chat/completions`.

## Five Independent Product Repositories
Each product is independently cloned, built, tested, and pushed to its own private GitHub repository under `Goldypahal`:
1. `jarvis-qa` (`D:\Jarvis-products\jarvis-qa`, `Goldypahal/jarvis-qa`)
2. `jarvis-knowledge` (`D:\Jarvis-products\jarvis-knowledge`, `Goldypahal/jarvis-knowledge`)
3. `jarvis-tender` (`D:\Jarvis-products\jarvis-tender`, `Goldypahal/jarvis-tender`)
4. `jarvis-invoice` (`D:\Jarvis-products\jarvis-invoice`, `Goldypahal/jarvis-invoice`)
5. `jarvis-lead-research` (`D:\Jarvis-products\jarvis-lead-research`, `Goldypahal/jarvis-lead-research`)

## Known Limitations & User-Blocked Gates
- **Live Channel Bot Tests**: Telegram, Discord, Slack, and WhatsApp have verified wire-format contract tests; live API integration requires user-supplied bot/workspace tokens.
- **Phase P4 External Gates**:
  - Windows Authenticode code-signing certificate & SmartScreen verification (needs user signing certificate).
  - Pinned OpenClaw comparative benchmark run (needs external OpenClaw runner).
  - 500-hour release-candidate soak test & external penetration test.
- **OpenAI-Compatible Streaming**: `POST /v1/chat/completions` dispatches turns onto the runtime queue (`202 Accepted`); live SSE streaming is served on `GET /api/v1/events`.

## Rollback Instructions
1. Core database rollback: `Store::restore_from(backup_path, db_path)` or `Store::restore_encrypted_backup(enc_path, db_path, passphrase)`.
2. Git rollback: `git revert <commit>` on `main` or check out tag `v3.0-p0-audit`.
3. Connector rollback: `ConnectorRegistry::rollback(connector_id)` restores the previous verified artifact & scope grant.
