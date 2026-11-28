# Safety & Security Model

Oblivion is designed from first principles with a defense-in-depth safety architecture. Because an autonomous agent can read files, write code, run shell commands, and interact with the web, safety cannot be left to prompt engineering alone.

This document describes the six layers of protection enforced by Oblivion's runtime.

---

## 1. Untrusted-Content Taint Tracking (S7)

When an agent reads content from external, unverified sources (such as web pages, web searches, external documents, or tool stderr), an attacker could embed malicious instructions (prompt injection or indirect prompt injection).

- **Taint Invariant**: Once outside content enters a session via `web_fetch`, `web_search`, browser navigation, or document indexing, the session is marked as **tainted**.
- **Forced Approvals**: Even if the user has configured the session in `AutoEdit` or `Yolo` mode, any subsequent risky action (file write, file edit, shell command execution, deletion) is strictly demoted to require explicit user approval.
- **Untrusted Inspection**: The CLI command `/trust` and REST endpoint `/api/trust` allow users to inspect the current session's trust state and origins.

---

## 2. OS-Level Command Sandboxing (S5)

Shell execution is one of the highest-risk capabilities of an autonomous agent. Oblivion isolates all command execution at the operating system level:

- **Windows Job Objects**: Every spawned command is assigned to a dedicated Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
- **Restricted Security Token**: Oblivion creates a restricted Win32 security token that strips administrative SIDs, removes dangerous privileges (e.g., `SeDebugPrivilege`), and applies restrictive deny-only SID policies.
- **Process Tree Termination**: If a command exceeds its configured timeout (default: 300 seconds), Oblivion terminates the entire Job Object, ensuring no orphan child processes or background daemons survive.
- **WSL Fallback**: On systems with WSL enabled, commands targeting Linux toolchains run inside an isolated WSL container.

---

## 3. Secrets Scanner on Outgoing Model Requests

To prevent accidental leakage of sensitive credentials to cloud LLM providers, Oblivion inspects every outgoing prompt payload:

- **Regex & Pattern Detection**: Outgoing requests are scanned against known patterns for API keys (AWS, GitHub, OpenAI, Anthropic, Google, Stripe, Slack, etc.).
- **Workspace `.env` Indexing**: Any `.env` or configuration file discovered in the active workspace is parsed, and all sensitive value tokens are added to the active redaction index.
- **Pre-Flight Masking**: Detected credentials are automatically replaced with safe masks (e.g., `[REDACTED_API_KEY]`) before transmission over the network.
- **Compaction Redaction**: During end-of-session memory extraction and context compaction, sensitive keys are scrubbed so they are never persisted to long-term memory.

---

## 4. Network Allow List for Tools

Oblivion restricts network access performed by built-in tools (`web_fetch`, `web_search`, browser agent navigation):

- **Domain Allow List**: Users can configure allowed domains in `oblivion.toml`:
  ```toml
  [network]
  enabled = true
  allow_list = ["github.com", "*.crates.io", "docs.rs", "api.weather.gov"]
  ```
- **Wildcard Matching**: Wildcards (e.g., `*.rust-lang.org`) permit subdomains while blocking untrusted origins.
- **SSRF Hardening**: Regardless of allow-list settings, `web_fetch` strictly rejects connections to:
  - Loopback (`127.0.0.0/8`, `::1`)
  - Private RFC1918 networks (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`)
  - Link-local and cloud metadata addresses (`169.254.0.0/16`)
  - Local domain names (`*.local`, `localhost`)
  - This validation is enforced both before DNS resolution and on every HTTP redirect hop.

---

## 5. Approvals Model & Permission Invariants

Every tool action in Oblivion is assigned a static risk level:
- **`Safe`**: Read-only operations (`read_file`, `list_dir`, `grep`, `glob`, `recall`). Permitted automatically.
- **`Ask`**: Modifying operations (`write_file`, `edit_file`, `shell_exec`, `web_fetch`). Requires user confirmation showing unified diffs.
- **`Forbidden`**: Catastrophic actions (raw disk operations, system-level registry wipes, administrative privilege escalations). Rejected outright by the toolbox runtime.

### Approval Modes
- **Ask (Default)**: Prompts user before every `Ask` action.
- **AutoEdit**: Automatically applies file edits but prompts for shell commands and network calls.
- **Yolo**: Permissive mode for trusted local scripting, subject to S7 taint tracking overrides.

### Voice Approval Invariants
- Voice approval ("Yes, execute that") is allowed **only** for low-risk actions.
- High-risk operations (e.g., recursive deletions or shell commands) require interactive physical confirmation in the UI; voice approvals return HTTP `403 Forbidden` with an explicit risk badge.

---

## 6. Loopback Isolation & Zero Telemetry

- **Strict Local Binding**: The desktop interface and REST API bind strictly to `127.0.0.1` and verify the `Host` header to prevent cross-origin DNS rebinding attacks.
- **Per-Process Secret Token**: Every launch generates a cryptographically random 256-bit token passed in request headers (`X-Oblivion-Token`), preventing unauthorized local processes from issuing commands.
- **No Third-Party Telemetry**: Oblivion bundles all fonts and assets locally. No analytics, tracking pixels, or telemetry beacons are ever sent.
- **Air-Gapped Offline Mode**: Flipping the "Offline" switch in the UI or passing `--offline` disables all remote provider endpoints, forcing 100% local model execution via Ollama.
