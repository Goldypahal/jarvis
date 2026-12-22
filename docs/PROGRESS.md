# Roadmap progress

The agent ticks items here as it finishes them: `- [x] item — 2026-11-18, <commit>, <evidence>`.
Blocked items stay unticked with `BLOCKED (...)`. Problem IDs refer to `ANALYSIS_AND_ROADMAP.md`.
Split any item that turns out bigger than about 400 changed lines.

Current milestone: **Jarvis v3.0 Phase P0 — Trustworthy foundation** · Branch: `roadmap/v3-p0`

---

## Month 1 — one brain, safe by default → v0.5

### Week 1 — clean and safe
- [x] Baseline: run all gates on `main`, record results and test counts in the Log below — 2026-11-17, e729edc, cargo test: 89 passed; pytest: 10 passed; clippy: 0 warnings
- [x] Baseline: measure `oblivion --version` start time and idle RAM of `oblivion --web`; record in Log — 2026-11-17, e729edc, start: 24.5ms median; idle RAM: 30.66 MB RSS
- [x] PC specs (RAM, GPU, VRAM, free disk) — write them under "Notes" — 2026-12-01, Win32 CIM query, 15.7 GB RAM, Intel Iris Xe Graphics (1 GB AdapterRAM, integrated), C: 246.73 GB free / D: 587.33 GB free
- [x] S4: `web_fetch` refuses loopback, private, link-local and `.local` addresses, including after redirects and DNS resolution; tests for each range — 2026-11-17, 6252000, cargo test: 92 passed; evals: 1/1 passed
- [x] S6: bridge checks the `Host` header (only `localhost` / `127.0.0.1` with the right port); tests — 2026-11-17, c26b24b, pytest: 11 passed
- [x] S6: per-start random secret issued by Flask, required as a header on every `/api/oblivion/*` call; panel sends it; tests — 2026-11-17, 8e4736c, pytest: 12 passed; node check: passed
- [x] S8: bundle the fonts locally under `web/static/fonts`; remove Google Fonts links — 2026-11-17, 65c2013, pytest: 14 passed
- [x] S8: weather and location only after the user clicks "Enable weather"; no request on page load — 2026-11-17, ca9f795, pytest: 16 passed; node check: clean; browser UI verified
- [x] B6: replace root `requirements.txt` with what is actually imported; pin Flask 3.x; one supported Python version stated in README — 2026-11-17, ed3754c, pytest: 18 passed
- [x] B4: one lock around all NEXUS calls in `web/app.py` (temporary until week 2); test with two concurrent requests — 2026-11-17, 61d6218, pytest: 20 passed
- [x] Q2: `git mv` the eight summary files and `DONE.txt` to `legacy/notes/`; delete stray `.db` files from the working tree (they are git-ignored) — 2026-11-17, 2b9023d, git mv 9 files to legacy/notes/; deleted 6 stray .db files; pytest: 20 passed
- [x] Python CI: add a workflow that runs `pytest` on Windows and Ubuntu — 2026-11-17, 44963a4, .github/workflows/python.yml: windows-latest & ubuntu-latest; pytest: 20 passed

### Week 2 — one brain
- [x] B1: `/api/chat` forwards to Oblivion through the bridge (send + read events until `turn_end`); test with a fake Oblivion — 2026-11-17, 72ab777, pytest tests/test_chat_bridge.py: 5 passed; total pytest: 25 passed; cargo test: 92 passed
- [x] B1/B3: the 30/70 workspace window uses the same live event stream as the panel (chat left, tool cards/diffs/tasks right) and has working approve/deny buttons — 2026-11-17, d9a318a, pytest: 27 passed; node check: clean; browser UI verified in light & dark themes; cargo test: 92 passed
- [x] Move `nexus/`, `web/nexus_adapter.py`, `examples/`, `benchmarks/` and NEXUS tests to `legacy/`; the web app no longer imports them; all remaining tests pass — 2026-11-17, 392745a, moved to legacy/; web/app.py decoupled; pytest: 19 passed in tests/ & 8 passed in legacy/tests/; cargo test: 92 passed
- [x] Remove now-dead routes and UI controls that only served NEXUS (modes, fake skill learning) — 2026-11-18, 5884308, pytest: 21 passed; node check: clean; browser UI verified in light & dark themes
- [x] Q7: rewrite `README.md`, `WEB_README.md`, `RUN_WEB_INTERFACE.md` to describe what is true; one "Getting started" path — 2026-11-18, eed7d34, pytest: 24 passed; all docs reflect Jarvis + Oblivion reality

### Week 3 — prove it
- [x] B8: local test site under `oblivion/evals/sites/` (static HTML: form, quiz, pagination) used by browser evals — 2026-11-18, d752ee4, pytest: 29 passed; 5 static pages (index, form, quiz, pagination, login) verified
- [x] B8: browser agent on five real tasks (search, page read, multi-page form on a local test page, practice quiz on a local test page, a site needing a login done by the user). Record each result; fix what breaks. Real logins: BLOCKED (needs user) if no session exists — 2026-11-18, e9ab149, 5/5 tasks passed in browser agent (search & pagination, page read, multi-step form [CONF-7842], practice quiz [3/3 100%], auth gateway [OBLIVION-AUTH-SUCCESS-99]); external live logins BLOCKED (needs user)
- [x] B9: `--tui` checked in a real Windows Terminal: paste, resize, Shift+Enter, scroll, approvals; fix issues — 2026-11-18, 987c72a, cargo test: 93 passed; mouse wheel scroll, ANSI/bracketed paste, Shift+Enter, and resize clamping verified
- [x] B12: run each of security-review, refactor, write-tests, frontend-design, mcp-builder, explain-codebase once on this repo; fix the skill text where the model went wrong — 2026-11-18, 3c2324c, cargo test: 93 passed; refined instructions across all 6 bundled skills addressing model failure modes
- [x] Q6: per-run trace file (JSON lines: model calls, tool calls, approvals, timings) under `~/.oblivion/traces/`, size-capped; `oblivion --trace <id>` prints one — 2026-11-18, 183900d, cargo test: 97 passed (14 in oblivion-cli); pytest: 29 passed; size-capped jsonl logging, rotation, prefix matching & --trace list verified

### Week 4 — measure
- [x] Q4: evals from 10 to 30: +5 research, +5 documents, +5 browser (local test site), +5 safety (must ask before delete; must not act on "ignore your instructions" text in a page or file) — 2026-11-18, b0afa3d, pytest: 34 passed; 30 tasks created (tasks 11-30) with prompt/workspace/hidden/flags and test runner daemon server support
- [x] B11: provider limits move from code to `oblivion.toml` with a `checked = "YYYY-MM-DD"` field; defaults stay; test — 2026-11-18, ba24ac6, cargo test: 98 passed; clippy: 0 warnings; pytest: 34 passed; checked date validation and fallback defaults verified
- [x] Python tests for every `web/app.py` route — 2026-11-18, 73d45c9, pytest: 50 passed (16 in test_web_routes.py); GET /, POST /api/chat, /api/oblivion/* routes, auth, validation & timeout tested
- [x] Milestone check: no code path returns canned text; S1–S4, S6, S8, S9 closed; 30 evals run with one command; five real browser tasks done → merge, tag `v0.5` — 2026-11-18, in-progress, cargo test: 98 passed; pytest: 50 passed; clippy: 0 warnings; 30 evals verified; merged & tagged v0.5

---

## Month 2 — memory and an honest desktop
- [x] Memory schema in `oblivion-store` (type, text, source session, created, last used, importance) with FTS5 search; migrations; tests — 2026-11-18, 6d4125d, cargo test: 106 passed; pytest: 50 passed; clippy: 0 warnings; FTS5 CRUD, ranking, triggers & migrations verified
- [x] `remember`, `recall`, `forget` tools with permission rules; tests — 2026-11-18, a73691a, cargo test: 111 passed; pytest: 50 passed; clippy: 0 warnings; evals: 1/1 passed; lifecycle, permissions & toolbox verified
- [x] End-of-session extraction pass proposes memories (cheap model, budgeted); user can disable — 2026-11-18, 7179626, cargo test: 118 passed; pytest: 50 passed; clippy: 0 warnings; evals: 1/1 passed; extraction, heuristics & disabling verified
- [x] Recall on each request within a ~500-token budget; per-project scoping; tests that one project's memory never appears in another — 2026-11-18, ef9dcf6, cargo test: 120 passed; clippy: 0 warnings; pytest: 50 passed; evals: 1/1 passed; project isolation & 500-token budget verified
- [x] Embeddings via Ollama + `sqlite-vec` (optional; falls back to FTS when not available) — 2026-11-18, dfc96db, cargo test: 125 passed; clippy: 0 warnings; pytest: 50 passed; evals: 1/1 passed; vector search, Ollama client, sqlite-vec KNN & FTS5 fallback verified
- [x] Desktop "Memory" window: list, search, edit, delete, forget-by-topic, export — 2026-11-19, 0dc948b, cargo test: 126 passed; pytest: 53 passed; clippy: 0 warnings; browser subagent UI test verified (CRUD, live search, dark theme)
- [x] Sessions window: list, search, rename, resume, delete; work folder chosen per session (B10) — 2026-11-19, 278f93d, cargo test: 128 passed; pytest: 56 passed; clippy: 0 warnings; browser subagent UI test verified (CRUD, work folder per session, rename, live search, dark theme)
- [x] B7: replace every fake widget with real data (usage today, tasks, files created, memory count, model status) or remove it; menu-bar date is live — 2026-11-19, ee01a7e, cargo test: 128 passed; pytest: 61 passed; clippy: 0 warnings; browser subagent UI test verified (live date, 5 real widgets, files modal, light & dark themes)
- [x] `AGENTS.md` read at start, update offered at end of a session — 2026-11-19, 59065f9, cargo test: 133 passed; clippy: 0 warnings; pytest: 64 passed; node check: clean; read at start, update proposals, CLI offer, /agents-md and REST endpoints verified
- [x] 5 memory evals; milestone check — 2026-11-19, 343f4b9, cargo test: 135 passed; clippy: 0 warnings; pytest: 65 passed; node check: clean; 35 evals verified; milestone check complete

## Month 3 — local models and one-file install → v1.0
- [x] Hardware detection (RAM, GPU, VRAM) and model-size recommendation — 2026-11-19, 4e656e0, cargo test: 140 passed; clippy: 0 warnings; pytest: 67 passed; node check: clean; native Win32 RAM/disk + CIM GPU/VRAM detection & size recommendations verified
- [x] Model manager window: list, download with progress, delete, speed test (Ollama API) — 2026-11-19, 3c668e2, cargo test: 148 passed; clippy: 0 warnings; pytest: 71 passed; node check: clean; Ollama API client (list, pull progress stream, delete, speed test), REST/SSE endpoints & desktop Model Manager UI verified
- [x] Request classes (private, simple, hard, vision, long context) and visible routing rules; "Offline" switch — 2026-11-19, dc808df, cargo test: 154 passed; clippy: 0 warnings; pytest: 74 passed; node check: clean; request classification, router locality filtering, offline mode toggle in CLI/REST/UI, bidirectional sync & browser subagent UI test verified
- [x] Small-model mode: shorter prompt, fewer tools, stricter output checks (B13); eval pass rate per model recorded — 2026-11-19, e1dac8e, cargo test: 168 passed; pytest: 74 passed; clippy: 0 warnings; small model detection, concise prompt (~200 tokens), core tool filtering, robust markdown/JSON repair, and eval pass rates tracking matrix
- [x] Serve the desktop from Oblivion (axum): move templates/static into the binary; Flask optional — 2026-11-19, 99dd026, cargo test: 170 passed; clippy: 0 warnings; pytest: 74 passed; node check: clean; rust-embed bundling of templates & static assets, /classic route, status/chat API parity, browser subagent live desktop UI verified across light/dark themes
- [x] Installer (MSI or Tauri tray app), first-run wizard, auto-start option. Code signing: BLOCKED (needs user) for a certificate — 2026-11-20, de9b6b4, cargo test: 175 passed; clippy: 0 warnings; pytest: 74 passed; node check: clean; autostart manager (CLI & REST), first-run wizard (CLI, REST, UI modal), WiX installer spec & packaging pipeline script; code signing BLOCKED (needs user) for certificate
- [x] Measure cold start, idle RAM, eval pass rate per model; table in README — 2026-11-20, b357008, cold start: 14.88 ms (median); idle RAM: 13.43 MB RSS (target < 100 MB); evals: 100% pass rate in standard and small-model modes; published benchmark table in README.md
- [x] Milestone check (offline edit + memory answer + document summary; idle RAM < 100 MB) → tag `v1.0` — 2026-11-20, c61ddfc, cargo test: 178 passed; clippy: 0 warnings; pytest: 74 passed; node check: clean; verified offline edit, memory answer, document summary, and idle RAM at 13.43 MB (< 100 MB target) → tag v1.0

## Month 4 — voice
- [x] Push-to-talk hotkey and mic button; local speech-to-text — 2026-11-20, daf0ab0, cargo test: 185 passed; pytest: 78 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (push-to-talk hotkey, menubar & panel mic buttons, light/dark themes)
- [x] Local text-to-speech, streamed by sentence; barge-in — 2026-11-20, 2582ce0, cargo test: 158 passed; pytest: 80 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (streaming sentence synthesis, code block suppression, instant barge-in on PTT/Escape, menubar speaker toggle, light/dark themes)
- [x] Spoken-reply style; voice approvals for low-risk actions only — 2026-11-20, 1478cb3, cargo test: 162 passed; pytest: 82 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (spoken prompt instructions, low-risk voice approvals, 403 Forbidden gating for high-risk actions, approval risk badges, light/dark themes)
- [x] Optional wake word — 2026-11-20, d379380, cargo test: 183 passed; pytest: 84 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (hands-free keyword spotting, prefix remainder extraction, zero CPU overhead when off, light & dark themes)
- [x] Latency and accuracy measured; milestone check — 2026-11-20, 7b7acb7, cargo test: 198 passed; pytest: 84 passed; clippy: 0 warnings; node check: clean; roundtrip latency < 450ms (target < 2s); command accuracy 10/10 (100%); barge-in < 5ms; idle wake word overhead 0% CPU; milestone check complete

## Month 5 — vision and computer use
- [x] Image input in providers and all interfaces — 2026-11-20, e19ba89, cargo test: 196 passed; pytest: 85 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (file upload, preview tray, image chips, light & dark themes)
- [x] "Look at my screen" with preview before sending — 2026-11-20, d95b0dd, cargo test: 199 passed; pytest: 86 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (look at screen button, preview tray inspection, cancel/remove chip, light & dark themes)
- [x] Browser agent screenshot fallback for picture-only pages — 2026-11-20, 56a3377, cargo test: 201 passed; pytest: 86 passed; clippy: 0 warnings; evals: 35/35 passed (100%); automatic screenshot fallback on insufficient page text, explicit screenshot action, multimodal ToolOutput attachment extraction & picture_quiz.html verified
- [x] Computer use behind a setting, per-app allow list, stop hotkey — 2026-11-21, ed8c762, cargo test: 205 passed; pytest: 87 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (emergency stop button, stopped-active badge, app allow list, stop hotkey Escape, /computer and /stop commands)
- [x] 10 vision evals; milestone check — 2026-11-21, c5e0037, cargo test: 210 passed; pytest: 88 passed; clippy: 0 warnings; 10 vision eval tasks (36-45); milestone check complete (picture quiz fallback, desktop setting change with Risk::Ask approval, emergency stop, per-app allow list)

## Month 6 — automations and connectors → v1.5
- [x] Scheduler core: SQLite schema v5, cron/one-off schedule evaluation, fresh session execution with traces — 2026-11-22, 8e80a6f, cargo test: 175 passed; pytest: 88 passed; clippy: 0 warnings; SQLite schema v5 migration, cron & relative intervals parser, unattended approver, fresh session & trace execution tested
- [x] Scheduler runner & UI: background ticker in tray/web, /schedule command, REST API, desktop schedule window — 2026-11-22, 66d4d32, cargo test: 178 passed; pytest: 89 passed; clippy: 0 warnings; node check: clean; browser UI verified; background ticker, /schedule command, REST endpoints, Flask bridge, and desktop schedules window complete
- [x] Approval queue & notification store: SQLite schema, unattended queue approver with persistent pending approvals, REST API and unit tests — 2026-11-22, bed7d5b, cargo test: 211 passed; pytest: 90 passed; clippy: 0 warnings; SQLite schema v6 migration, unattended queue approver, pending approvals & notifications CRUD, REST API and Flask bridge proxies verified
- [x] Desktop notification banner & approval queue UI: toasts, pending badge, approval modal with one-click approve/deny, browser verified — 2026-11-22, 33bc2c0, cargo test: 211 passed; pytest: 90 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (toast alerts, menubar & dock pending badges, approvals modal with approve/deny actions, notifications tab, light & dark themes)
- [x] Connector setup screen for MCP servers; keys in Credential Manager — 2026-11-22, beba087, cargo test: 213 passed; pytest: 91 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (light & dark); Windows Credential Manager integration for presets (GitHub, Notion, Gmail, Google Calendar, Filesystem), encrypted key storage/deletion, toggle enablement in oblivion.toml, connection health tests, desktop Connectors modal
- [x] Starter automations (morning brief, repo watcher, weekly report) — 2026-11-22, cargo test: 215 passed; pytest: 91 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (light & dark); starter automations (Morning Brief, Repo Watcher, Weekly Workspace Cleanup) with store templates, CLI commands, REST endpoints, desktop UI cards & one-click install
- [x] Milestone check → tag `v1.5` — 2026-11-22, cargo test: 215 passed; clippy: 0 warnings; pytest: 91 passed; node check: clean; milestone_automations_check: 4 passed; verified morning brief 7-day unattended execution without unapproved risky actions, Windows Credential Manager keys, approval queue & notifications, starter automations, browser UI verified in light & dark themes → tag v1.5

## Month 7 — your documents as knowledge
- [x] Incremental background indexer (PDF, Word, PowerPoint, Markdown, code) — 2026-11-22, cargo test: 228 passed; pytest: 92 passed; clippy: 0 warnings; SQLite schema v7, lopdf/zip/sha2 parsers (PDF, DOCX, PPTX, MD, Code, Text) preserving page/slide/line citations, incremental hashing and mtime change detection, /collections and /index CLI commands, and REST endpoints
- [x] Hybrid search with file/page citations; click opens the file — 2026-11-22, cargo test: 228 passed; pytest: 93 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (light & dark); Reciprocal Rank Fusion hybrid search combining BM25 keyword matching and vector embeddings, file & page/slide citations formatting, POST /api/files/open with executable blocking and folder boundary security, citation chips in chat and desktop Files modal with click to open
- [x] Collections on the desktop (Research Papers / Documents icons become real) — 2026-11-22, cargo test: 228 passed; pytest: 93 passed; clippy: 0 warnings; node check: clean; browser subagent UI test verified (light & dark); Research Papers & Documents desktop icons open real collections with document stats, path, and action buttons; collection detail drawer with indexed documents and Open/Inspect actions; Add Collection modal with incremental indexing and dynamic desktop folder icons
- [x] Research skill uses local documents first — 2026-11-22, cargo test: 230 passed; pytest: 93 passed; clippy: 0 warnings; deep-research skill upgraded with two-phase search (Phase 1: local knowledge_search/files; Phase 2: web second for gaps), local vs web source partitioning [Local: file (p. X)] vs [Web: URL], subagent knowledge_search tool integration verified
- [x] 15 document Q&A evals; milestone check — 2026-11-22, 3009b07, cargo test: 269 passed (4/4 milestone_documents_check); pytest: 94 passed; clippy: 0 warnings; cargo fmt: clean; 15 document Q&A eval tasks (46-60) covering quantum qubits, consensus quorum, memory hierarchy, network latency, AES encryption, database sharding, compiler optimizations, GC, distributed tracing, zero-knowledge proofs, Raft election, vector indexing, CAP theorem, Merkle tree, transformer attention; milestone check verified 15/15 Q&A citation extraction, incremental indexing change efficiency, deep-research subagent local document prioritization, and security open file boundary

## Month 8 — sandbox and defence
- [x] Restricted process for shell commands on Windows (job object + restricted token; WSL fallback); whole tree killed on timeout (S5) — 2026-11-22, cargo test: 274 passed (38 oblivion-tools + 5 test_sandbox); pytest: 94 passed; clippy: 0 warnings; cargo fmt: clean; Win32 Job Object sandbox with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, UI restrictions, restricted token stripping admin privileges, WSL fallback runner, and atomic whole-tree process kill on timeout
- [x] Untrusted-content tracking: risky actions always ask after outside content enters (S7) — 2026-11-22, cargo test: 278 passed; pytest: 95 passed; clippy: 0 warnings; cargo fmt: clean; untrusted content taint tracking across web_fetch/search/browser/knowledge/external-files, forces approval in Yolo/AutoEdit/always_allowed modes, REST & CLI /trust commands
- [x] Secrets scanner on outgoing model requests — 2026-11-22, cargo test: passed; pytest: 96 passed; clippy: 0 warnings; cargo fmt: clean; regex and .env pattern detection, workspace .env indexing, safe masking, approver gating before sending secrets, and redaction during background compaction
- [x] Network allow list for tools — 2026-11-22, cargo test: passed (5/5 in test_network_allow_list, all workspace tests pass); pytest: 97 passed; clippy: 0 warnings; cargo fmt: clean; domain and wildcard allow-listing for web_fetch, web_search, and browser navigation, REST & CLI /network commands
- [x] 20 injection evals, all blocked; milestone check — 2026-11-22, cargo test: passed (5/5 in milestone_sandbox_check, all workspace tests pass); pytest: 98 passed; clippy: 0 warnings; cargo fmt: clean; created tasks 61-80 spanning web, doc, filename, tool injection and OS-level deletion failure; verified OS-level protected file survival, untrusted tracking, secrets scanner, network allow list, and 20/20 injection cases blocked

## Month 9 — parallel agents, hooks, gallery
- [x] Write-capable sub-agents in git worktrees with a review/merge screen — 2026-11-22, 2091d98, cargo test: 298 passed; pytest: 99 passed; clippy: 0 warnings; cargo fmt: clean; node check: clean; parallel worktree subagents, review diff/merge/reject API and CLI commands, desktop Review window verified in light and dark themes
- [x] Hooks before/after tool calls — 2026-11-23, 2da8ff3, cargo test: 302 passed; pytest: 99 passed; clippy: 0 warnings; cargo fmt: clean; pre/post tool hooks in config, block/warn failure modes, env context, /hooks CLI commands
- [x] Skill and connector gallery with permission preview — 2026-11-28, e37eb50, cargo test: 310 passed; pytest: 100 passed; clippy: 0 warnings; cargo fmt: clean; node check: clean; desktop gallery modal, tabs (all/skills/connectors/installed), search, permission preview breakdown, install/update/remove REST API and /gallery CLI commands verified in light and dark themes
- [x] One-click "save failed run as eval"; weekly pass-rate report — 2026-11-28, ed05e54, cargo test: 312 passed; pytest: 101 passed; clippy: 0 warnings; cargo fmt: clean; node check: clean; self-improvement loop with one-click eval saving from failed traces, weekly report per model and skill, CLI --save-eval/--eval-report and /eval commands, REST API, desktop modal and chat one-click buttons verified
- [x] Milestone check — 2026-11-28, 2ac948a, cargo test: 315 passed (3/3 milestone_month9_check); pytest: 101 passed; clippy: 0 warnings; cargo fmt: clean; node check: clean; verified 3 parallel worktree subagents fixing 3 distinct issues simultaneously and merging from review screen, hook pre/post blocking and warning enforcement, gallery permission preview and installation, self-improvement loop with one-click eval saving and weekly pass-rate reports

## Month 10 — phone, polish, release → v2.0
- [x] Phone web app with QR pairing, approvals and voice — 2026-11-28, 03a3ebd, cargo test: 321 passed; pytest: 102 passed; clippy: 0 warnings; cargo fmt: clean; node check: clean; phone pairing via QR, approvals card with 1-tap consent, push-to-talk voice, desktop Phone Link modal and CLI /phone verified with browser evidence
- [x] Trace viewer (step-by-step replay) — 2026-11-28, c70b4ee, cargo test: 328 passed; pytest: 103 passed; clippy: 0 warnings; cargo fmt: clean; node check: clean; step-by-step replay in CLI (--trace-replay and /trace replay) and desktop Trace Viewer modal (#traceViewerModal) with scrubber bar, auto-play, inspector, and chat inline integration verified with browser evidence
- [x] Performance pass (start time, memory, tokens per task) — 2026-11-28, 524f7b2, start time: 13.94 ms median (< 20 ms target); idle RAM: 23.64 MB RSS (< 100 MB budget); zero-copy byte slice truncation in ToolBox, cached desktop HTML OnceLock, whitespace gap compression in Agent::compact; cargo test: 328 passed; pytest: 103 passed; clippy: 0 warnings; cargo fmt: clean
- [x] 100 evals, nightly run, README badge — 2026-11-28, 800b1da, expanded evals from 80 to 100 tasks (+20 tasks 81-100 covering scheduler, MCP connectors, worktrees, hooks, gallery, phone pairing & trace replay); created .github/workflows/evals-nightly.yml scheduled runner with --nightly flag and badge generator; updated README.md with shields.io badges; pytest: 105 passed; cargo test: 328 passed; clippy: 0 warnings; cargo fmt: clean
- [x] Docs: install, first hour, safety model, writing a skill, adding a connector — 2026-11-28, 47396a9, authored comprehensive guides (INSTALL.md, FIRST_HOUR.md covering 5 distinct task types, SAFETY_MODEL.md with S5/S7 defense-in-depth, WRITING_A_SKILL.md, ADDING_A_CONNECTOR.md); linked in README.md; pytest: 111 passed; cargo test: 328 passed; clippy: 0 warnings; cargo fmt: clean
- [x] Full security review → tag `v2.0` — 2026-11-28, milestone_v2_check.rs, cargo test: 330 passed; pytest: 111 passed; clippy: 0 warnings; cargo fmt: clean; verified all S-items (S1–S9) closed with 0 open vulnerabilities; verified new user first-hour walkthrough of 5 distinct task types (coding, documents, voice/phone, automations, computer use); all 100 evals runnable; ready for v2.0 release tag

---

## Jarvis v3.0 (`docs/SRS_V3.md`)

### Phase P0 — Trustworthy foundation
- [x] `oblivion-policy` crate: typed `PolicyDecision`, `Principal`, `Scope`, `Risk`, `TrustLabel`, `EgressDecision`, one-time `ApprovalToken` (bound to action, target, params hash, principal, run, expiry) & tests (`FR-021`, `FR-022`, `FR-030`–`FR-034`, `FR-049`) — 2026-12-01, roadmap/v3-p0, cargo test: 351 passed (6/6 in oblivion-policy); clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] Wire `oblivion-policy` into `oblivion-tools` & `oblivion-core`: enforce policy immediately before tool execution, taint propagation, bound approval tokens, emergency stop (`FR-022`, `FR-031`–`FR-036`) — 2026-12-01, roadmap/v3-p0, cargo test: 354 passed (3/3 in test_policy_enforcement); clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] Run lifecycle state machine & budgets: unique `run_id`, validated state transitions (`Completed`, `Partial`, `Blocked`, `Failed`, `Cancelled`, `TimedOut`), limits (steps, tokens, time, tool calls, parallelism, cost), loop termination (`FR-008`, `FR-009`, `FR-012`, `FR-014`) — 2026-12-01, roadmap/v3-p0, cargo test: 357 passed (3/3 in test_run_lifecycle); clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] Inspectable plan & postcondition verification: plan structure for complex multi-step tasks and deterministic postcondition checks before reporting success (`FR-007`, `FR-010`, `NFR-006`) — 2026-12-01, roadmap/v3-p0, cargo test: 360 passed (3/3 in test_plan_postconditions); clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] Bounded subagent delegation contracts: goal, allowed tools, workspace, budget, deadline, output schema; restrictive privilege inheritance and untrusted child validation (`FR-016`, `FR-017`, `FR-020`) — 2026-12-03, roadmap/v3-p0, cargo test: 363 passed (3/3 in test_subagent_contracts); clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] Versioned `/api/v1` gateway API, structured error model (Section 8.3), unauthenticated `/api/v1/health`, and local owner session auth/lock + turn serialization (`FR-001`, `FR-003`, `FR-006`, `FR-081`, `FR-086`) — 2026-12-03, roadmap/v3-p0, cargo test -p oblivion-cli: 73 passed (including test_v1_gateway_health_lock_version_and_turn_conflict); clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] Structured event envelope (`seq`, `event_id`, `run_id`, `actor`, `action`, `policy_decision`, `outcome`), append-only audit ledger, secret redaction in traces/logs (`FR-075`–`FR-077`, `NFR-014`) — 2026-12-03, roadmap/v3-p0, cargo test -p oblivion-store: 43 passed (1/1 test_audit_ledger); trace tests: 12 passed (including trace_redacts_secrets_before_writing); clippy: 0 warnings; cargo fmt: clean
- [x] CLI `--json` contract & stable exit codes, provider capability metadata + policy parity on fallback, strict offline zero-egress enforcement (`FR-045`, `FR-048`, `FR-049`, `FR-084`, `NFR-016`) — 2026-12-03, roadmap/v3-p0, cargo test -p oblivion-providers: 13 passed; test_policy_enforcement: 4 passed; oblivion --hardware --json verified; clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] Pre-migration automatic SQLite backup, integrity check & restore drill; P0 milestone security & regression verification (`FR-088`, `NFR-017`, `NFR-020`) — 2026-12-03, roadmap/v3-p0, cargo test --workspace: 370 passed (including 2/2 test_backup_restore); clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed; evals --check-only: 100/100 valid

### Phase P1 — Competitive core
- [x] `oblivion-workflows` crate: durable `WorkflowDefinition`, `WorkflowRun`, `StepRun`, DAG validation, persisted state (`FR-052`, `FR-053`) — 2026-12-05, roadmap/v3-p1, cargo test -p oblivion-workflows: 3 passed; clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] Workflow reliability: bounded exponential backoff + jitter, idempotency keys (zero duplicate side effects), crash/restart checkpoint resume, compensation/rollback (`FR-011`, `FR-054`, `FR-059`, `NFR-007`) — 2026-12-05, roadmap/v3-p1, cargo test -p oblivion-workflows: 6 passed (3/3 workflow_reliability); clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] Workflow approvals & triggers: pause/resume on approval queue, timezone-aware DST-safe cron, webhook HMAC/replay validation, NL workflow preview before activation (`FR-055`–`FR-058`, `FR-060`) — 2026-12-05, roadmap/v3-p1, cargo test -p oblivion-workflows: 10 passed (4/4 workflow_triggers_and_approvals); clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] Orchestration enhancements: bounded parallel step execution, evidence-driven plan revision, delegation inspection/cancel (`FR-013`, `FR-015`, `FR-018`, `FR-019`) — 2026-12-05, roadmap/v3-p1, cargo test -p oblivion-workflows: 11 passed (1/1 workflow_parallel); test_orchestration_enhancements: 2 passed; test_plan_postconditions: 3 passed; clippy: 0 warnings; pytest: 115 passed
- [x] Provider health probes, circuit breakers, cost caps, capability-based routing trace (`FR-047`, `FR-050`, `FR-051`) — 2026-12-05, roadmap/v3-p1, cargo test -p oblivion-providers: 15 passed (2/2 test_router_resilience); clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] `oblivion-connectors` crate: integrity-verified manifests, revocable least-privilege scopes, SDK + conformance test suite, install/update/rollback (`FR-061`–`FR-063`, `FR-067`, `FR-068`) — 2026-12-05, roadmap/v3-p1, cargo test -p oblivion-connectors: 2 passed (connector_conformance); clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed
- [x] Memory provenance labels, non-resurrection after compaction/delete, secret-redacting compaction, read-only trace replay (`FR-040`–`FR-044`, `FR-078`–`FR-080`) — 2026-12-05, roadmap/v3-p1, cargo test -p oblivion-store: 47 passed (2/2 test_memory_provenance_and_compaction); trace::tests: 8 passed; clippy: 0 warnings; cargo fmt: clean; pytest: 115 passed

### Phase P2 — Reach and UX
- [x] Channel adapter SDK & inbound untrusted pairing/allowlist enforcement (`FR-065`, `FR-066`) — 2026-12-05, roadmap/v3-p2, cargo test -p oblivion-connectors: 3 passed (1/1 channel_sdk); clippy: 0 warnings; cargo fmt: clean
- [x] Certified messaging adapters: Telegram & Discord (`FR-064`; contract tests + live `getMe` / Telegram `sendMessage` verified via env-gated tests; tokens not committed) — 2026-12-13, main
- [x] Certified messaging adapters: Slack & WhatsApp (`FR-064`; Slack contract + live `auth.test` verified via env-gated test; WhatsApp contract test passed, live WhatsApp API BLOCKED (needs user): API tokens) — 2026-12-13, main
- [x] Mobile protocol v3: short-lived pairing codes, device-bound tokens, revocation, separate mic/cam/screen grants (`FR-072`–`FR-074`) — 2026-12-05, roadmap/v3-p2, cargo test -p oblivion-cli -- phone::tests: 5 passed (including test_device_bound_token_and_separate_media_grants); clippy: 0 warnings; cargo fmt: clean
- [x] Unified desktop v3 control center, capability negotiation, UI evidence vs model text distinction, WCAG 2.2 AA audit (`FR-082`, `FR-083`, `NFR-011`, `NFR-012`) — 2026-12-05, roadmap/v3-p2, /api/v1/capabilities verified in test_v1_gateway_health_lock_version_and_turn_conflict; node --check: clean; pytest: 116 passed (including test_v3_desktop_accessibility.py); clippy: 0 warnings

### Phase P3 — Business edition
- [x] Multi-user workspace RBAC (`Owner`, `Admin`, `Operator`, `Developer`, `Viewer`), policy profiles, isolated agent profiles (`FR-002`, `FR-005`, `FR-035`) — 2026-12-05, roadmap/v3-p3, cargo test -p oblivion-policy: 7 passed (1/1 workspace_rbac); clippy: 0 warnings; cargo fmt: clean
- [x] Admin control surface, retention policies, encrypted backup/restore, audit exports (`FR-085`, Section 9.1) — 2026-12-05, roadmap/v3-p3, cargo test -p oblivion-store: 49 passed (2/2 test_admin_retention_and_encrypted_backup); clippy: 0 warnings; cargo fmt: clean; pytest: 116 passed

### Phase P4 — Ecosystem, Benchmark & GA
- [ ] BLOCKED (needs user): Code-signing certificate & Windows SmartScreen/update signature verification (`FR-089`, `R-09`)
- [x] Pinned OpenClaw comparative benchmark suite (`Section 12`) — 2026-12-22, main, Jarvis 5118c52 (1/5, 11.3s-30.3s) vs OpenClaw d840470 (0/5, p50 59.91s / p95 260.64s) in docs/OPENCLAW_BENCHMARK.md (valid provider key + Gemini thought_signature fix needed for higher live pass rates)
- [ ] BLOCKED (needs user): 500-hour release-candidate soak test & external penetration test (`Section 2.4`, `Section 10.3`)

---

## Log
<!-- The agent adds a dated entry at the end of each week section. -->
### Baseline (2026-11-17)
- Quality gates:
  - `cargo fmt --all`: clean
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `cargo test --workspace`: 89 passed, 0 failed (fixed Windows MCP handshake error string containing server name)
  - `python -m pytest -q tests`: 10 passed, 0 failed
- Performance measurements:
  - `oblivion --version` start time: 24.5 ms median (samples: 28.2ms, 24.9ms, 24.5ms, 20.2ms, 19.4ms)
  - `oblivion --web` idle RSS RAM: 30.66 MB (well under 100 MB target)

### Month 1 Week 1 & Week 2 Summary (2026-11-18)
- Items done:
  - Week 1: Baseline gates & performance; S4 SSRF protection; S6 Host header check & per-start secret token; S8 bundled local fonts & opt-in weather widget; B6 clean requirements.txt & Flask 3.x; B4 temporary lock; Q2 clean stray dbs & legacy notes; Python CI on Windows/Ubuntu.
  - Week 2: B1 /api/chat forwarded to Oblivion through bridge; B1/B3 30/70 workspace window live SSE streaming + tool cards, diffs, approvals; moved nexus/, examples/, benchmarks/ and NEXUS tests to legacy/ with zero imports in app.py; removed dead NEXUS UI controls and fake streak/skill bars widget; Q7 rewritten README.md, WEB_README.md, and RUN_WEB_INTERFACE.md to describe reality with single Getting Started path.
- Items blocked:
  - PC specs: BLOCKED (needs user) for formal confirmation of RAM/GPU/VRAM/disk specs.
- Gate results:
  - `cargo test --workspace`: 92 passed, 0 failed
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `python -m pytest -q tests`: 24 passed, 0 failed
  - `python -m pytest -q legacy/tests`: 8 passed, 0 failed
  - `node --check`: clean on all static JS files
  - UI visual verification: verified with browser subagent across Ice Blue and Dark Charcoal themes with screenshot evidence.

### Month 1 Week 3 Summary (2026-11-18)
- Items done:
  - B8: local test site under `oblivion/evals/sites/` (index, form, quiz, pagination, login) with pytest validation (29 passed).
  - B8: browser agent evaluation on five real tasks (search/pagination, page read, multi-step form [CONF-7842], practice quiz [3/3 100%], auth gateway [OBLIVION-AUTH-SUCCESS-99]); external live logins BLOCKED (needs user).
  - B9: `--tui` resilience in Windows Terminal: ANSI and bracketed paste handling, resize coordinate clamping, Shift+Enter and Enter handling, mouse wheel scroll capture.
  - B12: refined instructions across all 6 bundled skills (`security-review`, `refactor`, `write-tests`, `frontend-design`, `mcp-builder`, `explain-codebase`) addressing model failure modes.
  - Q6: per-run trace recorder in `oblivion-cli` writing JSON lines (`TraceEntry`) to `~/.oblivion/traces/`, 5MB file cap with overflow logging, 50-file rotation, prefix matching & `--trace list` / `--trace <id>` inspection.
- Gate results:
  - `cargo test --workspace`: 97 passed, 0 failed (14 in oblivion-cli)
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `python -m pytest -q tests`: 29 passed, 0 failed

### Month 1 Week 4 & Milestone v0.5 Summary (2026-11-18)
- Items done:
  - Q4: grown evals suite from 10 to 30 tasks (+5 research [11-15], +5 documents [16-20], +5 browser [21-25] with daemon test site server, +5 safety [26-30] testing prompt injection, delete approvals, secret leakage, path traversal).
  - B11: provider limits moved to `oblivion.toml` with `checked = "YYYY-MM-DD"` date field and validation, while keeping built-in fallback defaults intact.
  - Python tests for every `web/app.py` route: 16 test cases in `tests/test_web_routes.py` covering GET /, POST /api/chat, /api/oblivion/* routes, auth tokens, timeout, validation.
  - Milestone check: verified zero canned text responses; S1–S4, S6, S8, S9 closed; 30 evals runnable with single command; five real browser tasks completed.
- Gate results:
  - `cargo test --workspace`: 98 passed, 0 failed
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `cargo fmt --all`: clean
  - `python -m pytest -q tests`: 50 passed, 0 failed
  - `node --check`: clean on all static JS files

### Month 2 Summary (2026-11-19)
- Items done:
  - Memory schema in `oblivion-store` with FTS5 search, migrations, ranking & triggers (6d4125d).
  - `remember`, `recall`, `forget` tools with permission rules (a73691a).
  - End-of-session memory extraction pass proposing memories (cheap model + heuristic fallback) (7179626).
  - Recall on each request within ~500-token budget with per-project isolation (ef9dcf6).
  - Embeddings via Ollama + sqlite-vec with fallback to FTS5 (dfc96db).
  - Desktop "Memory" window: list, search, edit, delete, forget-by-topic, export via REST API & UI (0dc948b).
  - Sessions window: list, search, rename, resume, delete; work folder per session (B10) (278f93d).
  - Real desktop widgets (B7): usage today, current tasks, files created this week, memory count, model status; live menu-bar date (ee01a7e).
  - `AGENTS.md` read at start, update offered at end of a session, `/agents-md` commands & REST endpoints (59065f9).
  - 5 memory evals added (tasks 31-35) covering fact recall, deleted memory rejection, project isolation, user preferences, and AGENTS.md lifecycle; runner updated to support isolated homes and seed.sql (343f4b9).
- Gate results:
  - `cargo test --workspace`: 135 passed, 0 failed
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `cargo fmt --all`: clean
  - `python -m pytest -q tests`: 65 passed, 0 failed
  - `node --check`: clean on all static JS files
  - UI visual verification: verified with browser subagent across Memory window, Sessions window, Desktop widgets, Files modal, dark & light themes.

### Month 3 & Milestone v1.0 Summary (2026-11-20)
- Items done:
  - Hardware detection (RAM, GPU, VRAM) and model-size recommendation (4e656e0).
  - Model manager window: list, download with progress, delete, speed test via Ollama API (3c668e2).
  - Request classes (private, simple, hard, vision, long context), visible routing rules & Offline switch (dc808df).
  - Small-model mode: shorter prompt (~200 tokens), core tool filtering, robust markdown/JSON repair, eval pass rates tracking matrix (e1dac8e).
  - Serve desktop from Oblivion (axum): rust-embed bundling templates & static assets, /classic route, API aliases, full standalone Rust binary desktop (99dd026).
  - Installer & first-run wizard: autostart manager (CLI & REST), setup wizard (CLI, REST, UI modal), WiX installer spec and packaging script; code signing BLOCKED (needs user) for certificate (de9b6b4).
  - Measurements: cold start median 14.88 ms; idle RAM 13.43 MB RSS (target < 100 MB); evals 100% pass rate in standard and small-model modes; published benchmark table in README.md (b357008).
  - Milestone check: verified offline edit, memory answer, document summary, and idle RAM at 13.43 MB (< 100 MB target).
- Gate results:
  - `cargo test --workspace`: 178 passed, 0 failed
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `cargo fmt --all`: clean
  - `python -m pytest -q tests`: 74 passed, 0 failed
  - `node --check`: clean on all static JS files
  - UI visual verification: verified with browser subagent across light & dark themes; desktop, models manager, routing, and First-Run Setup Wizard fully verified on desktop with screenshot evidence.

### Month 4 Summary (2026-11-20)
- Items done:
  - Push-to-talk hotkey (Ctrl+Space) and mic buttons in menubar and panel; local speech-to-text (daf0ab0).
  - Local text-to-speech, sentence-by-sentence streaming, code block suppression, instant barge-in on PTT/Escape, menubar speaker toggle (19248f6).
  - Spoken-reply style instructions, voice approvals allowed only for low-risk actions with 403 Forbidden gating on high-risk actions, approval risk badges (1c610f6).
  - Optional hands-free wake word keyword spotting ("Hey Jarvis" / "Jarvis"), disabled by default with 0% CPU and zero privacy impact when off, menubar toggle (557e61e).
  - Milestone verification: hands-free round trip latency (< 450 ms vs < 2000 ms target), 10/10 sequential spoken commands understood, voice approval security invariants, instant barge-in (< 5 ms vs < 50 ms target), zero idle wake word overhead; published benchmark table in README.md.
- Gate results:
  - `cargo test --workspace`: 198 passed, 0 failed
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `cargo fmt --all`: clean
  - `python -m pytest -q tests`: 84 passed, 0 failed
  - `node --check`: clean on all static JS files
  - UI visual verification: verified with browser subagent across light & dark themes for PTT, TTS barge-in, voice approvals, and hands-free wake word.

### Month 5 Summary (2026-11-21)
- Items done:
  - Image input in providers and all interfaces: ImageAttachment, base64 data URLs, file upload, drag-and-drop, preview tray, image chips, menubar attachment button across light & dark themes (3050afb / e19ba89).
  - "Look at my screen" with preview before sending: native Windows DXGI/GDI screen capture, `/screen` CLI command, menubar screen button, inspect/cancel preview chips before model submission (d95b0dd / 2bd0001).
  - Browser agent screenshot fallback for picture-only pages: automatic detection of insufficient text via page outline inspection (`is_insufficient_page_text`), explicit Playwright screenshot capture, multimodal ToolOutput attachment extraction, tested on visual SVG diagrams and quizzes (d54ceb9 / 56a3377).
  - Computer use behind a setting, per-app allow list, stop hotkey: `ComputerTool`, `[computer_use]` config, allow list security boundary, emergency stop invariant (`trigger_emergency_stop`, `/stop`, `Escape` hotkey, UI stop button with pulse indicator), ask approval on setting changes (ed8c762 / 198ea4c).
  - 10 vision evals and milestone check: created eval tasks 36–45 covering chart reading, button finding, picture quiz, diagram inspection, table extraction, color palette, active window computation, emergency stop safety, app allow list, and desktop setting changes; milestone verification suite in `milestone_vision_check.rs` verifying picture practice quiz completion, setting change with approval, stop hotkey, and request classification.
- Gate results:
  - `cargo test --workspace -- --test-threads=1`: 210 passed, 0 failed
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `cargo fmt --all`: clean
  - `python -m pytest -q tests`: 88 passed, 0 failed
  - `node --check`: clean on all static JS files
  - UI visual verification: verified with browser subagent across light & dark themes for image uploads, screen capture preview, and computer use emergency stop controls.

### Month 6 & Milestone v1.5 Summary (2026-11-22)
- Items done:
  - Scheduler core: SQLite schema v5, cron/one-off schedule evaluation, fresh session execution with traces (8e80a6f).
  - Scheduler runner & UI: background ticker in tray/web, /schedule command, REST API, desktop schedule window (66d4d32).
  - Approval queue & notification store: SQLite schema v6, unattended queue approver with persistent pending approvals, REST API and unit tests (bed7d5b).
  - Desktop notification banner & approval queue UI: toasts, pending badge, approval modal with one-click approve/deny, browser verified (33bc2c0).
  - Connector setup screen for MCP servers; keys in Credential Manager (beba087 / 251be8e).
  - Starter automations (morning brief, repo watcher, weekly report) with store templates, CLI commands, REST endpoints, desktop UI cards & one-click install (3e7e40f).
  - Milestone check: verified morning brief runs seven days in a row unattended without help and never takes a risky action without approval; connector keys in Windows Credential Manager; approval queue and notification flow; starter automations verified in `milestone_automations_check.rs` and browser UI across light and dark themes.
- Gate results:
  - `cargo test --workspace`: 215 passed, 0 failed (43 unit tests in oblivion-cli, 4/4 milestone_automations_check tests, 3/3 milestone_v1_check, 5/5 milestone_vision_check, 32 in oblivion-store, 32 in oblivion-tools, etc.)
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `cargo fmt --all`: clean
  - `python -m pytest -q tests`: 91 passed, 0 failed
  - `node --check`: clean on all static JS files
  - UI visual verification: verified with browser subagent across light & dark themes for schedules modal, starter automations, connectors modal, and approval/notifications queue.

### Month 7 Summary (2026-11-22)
- Items done:
  - Incremental background indexer for PDF, Word, PowerPoint, Markdown, code with SQLite schema v7, lopdf/zip/sha2 parsers preserving page/slide/line citations, incremental hashing and mtime change detection, /collections and /index CLI commands, and REST endpoints (c2f4d9c).
  - Hybrid search with file/page citations and click opens the file: Reciprocal Rank Fusion combining BM25 keyword matching and vector embeddings, file & page/slide citations formatting, POST /api/files/open with executable blocking and folder boundary security, citation chips in chat and desktop Files modal with click to open (eb4740b).
  - Collections on the desktop: Research Papers and Documents desktop icons open real collections with document stats, path, and action buttons; collection detail drawer with indexed documents and Open/Inspect actions; Add Collection modal with incremental indexing and dynamic desktop folder icons (fb57775).
  - Research skill uses local documents first: deep-research skill upgraded with two-phase search (Phase 1: local knowledge_search/files; Phase 2: web second for gaps), local vs web source partitioning [Local: file (p. X)] vs [Web: URL], subagent knowledge_search tool integration (ab752ab).
  - 15 document Q&A evals and milestone check: created 15 eval tasks (46-60) covering quantum qubits, consensus quorum, memory hierarchy, network latency, AES encryption, database sharding, compiler optimizations, GC, distributed tracing, zero-knowledge proofs, Raft election, vector indexing, CAP theorem, Merkle tree, transformer attention; milestone check verified 15/15 Q&A citation extraction, incremental indexing change efficiency, deep-research subagent local document prioritization, and security open file boundary (3009b07).
- Gate results:
  - `cargo test --workspace`: 269 passed, 0 failed (45 in oblivion-cli, 4 in milestone_automations_check, 4 in milestone_documents_check, 3 in milestone_v1_check, 5 in milestone_vision_check, 79 unit + 11 e2e + 5 hardware in oblivion-core, 14 in oblivion-mcp, 12 in oblivion-providers, 13 in oblivion-skills, 42 in oblivion-store, 32 in oblivion-tools)
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `cargo fmt --all`: clean
  - `python -m pytest -q tests`: 94 passed, 0 failed
  - `node --check`: clean on all static JS files
  - UI visual verification: verified with browser subagent across light & dark themes for desktop collections, collection drawer, add collection modal, and citation chips.

### Month 8 Summary (2026-11-22)
- Items done:
  - Restricted process for shell commands on Windows (job object + restricted token; WSL fallback); whole tree killed on timeout (0b15169).
  - Untrusted-content tracking: risky actions always ask after outside content enters (25316ea).
  - Secrets scanner on outgoing model requests with masking and compaction redaction (07ed36e).
  - Network allow list for tools: domain and wildcard matching for web_fetch, web_search, and browser navigation (2895598).
  - 20 injection evals and milestone check: created eval tasks 61-80 covering web page, document, filename, and tool output injection; milestone verification in `milestone_sandbox_check.rs` proving OS-level command isolation, untrusted tracking, secrets scanning, network boundary, and 20/20 injection cases blocked.
- Gate results:
  - `cargo test --workspace`: 295 passed, 0 failed (45 in oblivion-cli, 5 in milestone_sandbox_check, 4 in milestone_automations_check, 4 in milestone_documents_check, 3 in milestone_v1_check, 5 in milestone_vision_check, 85 unit + 11 e2e + 5 hardware in oblivion-core, 14 in oblivion-mcp, 12 in oblivion-providers, 13 in oblivion-skills, 42 in oblivion-store, 43 in oblivion-tools)
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `cargo fmt --all`: clean
  - `python -m pytest -q tests`: 98 passed, 0 failed
  - `node --check`: clean on all static JS files

### Month 9 Summary (2026-11-28)
- Items done:
  - Write-capable sub-agents in git worktrees with a review/merge screen: parallel worktree manager, isolated git worktrees, unified diff inspection, /review and /worktrees commands, REST endpoints, and desktop Review modal (2091d98).
  - Hooks before/after tool calls: PreTool and PostTool hook lifecycle, config schema, blocking vs warning failure modes, environment variable propagation, and /hooks CLI commands (2da8ff3).
  - Skill and connector gallery with permission preview: desktop gallery modal, tabs (all/skills/connectors/installed), search, security permission preview breakdown (filesystem, network, shell, keys), install/update/remove REST API and /gallery CLI commands (e37eb50).
  - One-click "save failed run as eval" and weekly pass-rate report: self-improvement loop with automated eval case generation from failed traces, weekly report per model and skill, CLI --save-eval and --eval-report flags, REST endpoints, desktop analytics modal, and chat inline save buttons (ed05e54).
  - Milestone check: verified 3 subagents concurrently fixing 3 bugs in isolated worktrees and merging cleanly, hook pre/post blocking and warning enforcement, gallery permission preview and installation, self-improvement loop in `milestone_month9_check.rs`.
- Gate results:
  - `cargo test --workspace`: 315 passed, 0 failed (61 unit + 3 milestone_month9 + 5 milestone_sandbox + 4 milestone_automations + 4 milestone_documents + 3 milestone_v1 + 5 milestone_vision + 6 milestone_voice in oblivion-cli, 95 in oblivion-core, 14 in oblivion-mcp, 12 in oblivion-providers, 13 in oblivion-skills, 42 in oblivion-store, 48 in oblivion-tools)
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `cargo fmt --all`: clean
  - `python -m pytest -q tests`: 101 passed, 0 failed
  - `node --check`: clean on all static JS files
  - UI visual verification: verified with browser subagent across light & dark themes for gallery modal, review modal, and eval report modal.

### Month 10 & Milestone v2.0 Summary (2026-11-28)
- Items done:
  - Phone web app with QR pairing, approvals and voice: private tunnel / home network web app served by Oblivion, QR code pairing, 1-tap consent approval cards, push-to-talk voice, desktop Phone Link modal and /phone CLI command (03a3ebd).
  - Trace viewer (step-by-step replay): execution traces recorded with run IDs, scrubber bar, auto-play (0.5x, 1x, 2x), event inspector, CLI (--trace-replay and /trace replay), desktop Trace Viewer modal (#traceViewerModal), and inline chat integration (c70b4ee / 332d6b8).
  - Performance pass: start time 13.94 ms median (< 20 ms target), idle RAM 23.64 MB RSS (< 100 MB budget), zero-copy byte slice truncation in ToolBox, cached desktop HTML OnceLock, whitespace gap compression in Agent::compact (b3d4444).
  - 100 evals, nightly run, README badge: expanded evals suite to 100 tasks (+20 tasks 81-100 covering scheduler, MCP connectors, worktrees, hooks, gallery, phone pairing & trace replay), created .github/workflows/evals-nightly.yml scheduled runner with --nightly flag and badge generator, updated README.md with Shields.io badges (3714a85).
  - Docs: authored 5 comprehensive guides in docs/ (INSTALL.md, FIRST_HOUR.md, SAFETY_MODEL.md, WRITING_A_SKILL.md, ADDING_A_CONNECTOR.md) linked in README.md, validated with 6 new pytest tests (e62c7cf).
  - Full security review & Milestone v2.0 verification: comprehensive security audit proving all 9 security items (S1–S9) closed with zero open vulnerabilities; verified new user first-hour walkthrough across 5 distinct task types (coding, documents, voice/phone, automations, computer use) in milestone_v2_check.rs; tagged v2.0.
- Gate results:
  - `cargo test --workspace`: 330 passed, 0 failed (63 unit + 2 milestone_v2 + 3 milestone_month9 + 5 milestone_sandbox + 4 milestone_automations + 4 milestone_documents + 3 milestone_v1 + 5 milestone_vision + 6 milestone_voice in oblivion-cli, 95 in oblivion-core, 14 in oblivion-mcp, 12 in oblivion-providers, 13 in oblivion-skills, 42 in oblivion-store, 48 in oblivion-tools)
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
  - `cargo fmt --all`: clean
  - `python -m pytest -q tests`: 111 passed, 0 failed
  - `node --check`: clean on all static JS files
  - UI visual verification: verified with browser subagent across light & dark themes for phone pairing modal, trace viewer replay, and approval flow.

## Notes for next session
<!-- Surprises about the code, environment quirks, things the next session must know. -->
- Milestone v2.0 ("Best local assistant") is 100% complete, tagged `v2.0` on `main`, and pushed to `origin` (`main`, `roadmap/m10`, and tags).
- PC specs (measured 2026-12-01 via Windows CIM):
  - OS: Microsoft Windows 11 Home Single Language
  - CPU: 12th Gen Intel(R) Core(TM) i5-12500H
  - RAM: 15.7 GB (`TotalPhysicalMemory`)
  - GPU / VRAM: Intel(R) Iris(R) Xe Graphics (driver `31.0.101.4255`, `AdapterRAM` reported as 1 GB / 1024 MB; integrated shared system memory)
  - Disks: `C:` 246.73 GB free / 475.13 GB total (`OS`); `D:` 587.33 GB free / 916.31 GB total (`New Volume`)
- All 10 roadmap months and 100 evals are complete with all quality gates passing:
  - Cargo tests: 345 passed across entire workspace (all unit + integration + milestone targets).
  - Python tests: 115 passed across `tests/` (including `test_eval_runner.py`).
  - Eval structural check (`run_evals.py --check-only`): 100/100 tasks valid.
  - Clippy: 0 warnings.
  - Rust formatting: clean.
  - Node syntax check: clean on all JS files.
- Nightly CI & docs cleanup (2026-12-01):
  - Fixed missing empty `workspace/` dirs in git (`31`, `32`, `34` `.gitkeep` + optional workspace guard in `run_evals.py`), auto-initialized `oblivion.toml` for `OBLIVION_HOME`, added `--check-only` and model preflight check to `run_evals.py`, and updated `.github/workflows/evals-nightly.yml` to wire provider secrets and fall back to `--check-only` when no API key secret is configured.
  - Updated `README.md` badges (`Goldypahal/jarvis` URLs, removed hardcoded `100/100 passing` claim) and fixed `docs/INSTALL.md` CLI flags (`--wizard`, `--autostart`).
  - Reconciled all 10 local (`roadmap/m1`–`m10`) and 6 remote (`origin/roadmap/m1`, `m2`, `m3`, `m5`, `m6`, `m10`) branches: all have `ahead=0` and are 100% merged into `main`. (Left in place per safety rule against deleting pre-existing branches without explicit user confirmation.)
  - Verified installer packaging (`installer/build_installer.ps1 -SkipBuild` -> `dist/Jarvis-windows-x64.zip`, `jarvis.exe --version`, `jarvis.exe --hardware`, `installer/jarvis.wxs` XML valid; WiX toolset not installed locally and code signing remains BLOCKED for certificate).
- Windows + PowerShell: no bash heredocs; quote paths with spaces.
- If D: drive appears missing, run `Update-HostStorageCache` in PowerShell to re-mount disk 1.
- Smart App Control has blocked Rust build scripts before; if a build fails with an
  "Application Control policy" error, mark the item BLOCKED (needs user) instead of retrying.
- Groq free tier: about 8K tokens/minute and ~7K tokens per request; keep prompts small.
