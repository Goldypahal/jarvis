# Adding an MCP Connector to Oblivion

Oblivion integrates external tools and APIs through the **Model Context Protocol (MCP)**, an open standard that allows language models to discover and execute tools exposed by local or remote servers over standard I/O (stdio).

This guide explains how to configure preset connectors, store credentials securely in the Windows Credential Manager, and define custom MCP servers.

---

## 1. Built-in Connector Presets

Oblivion ships with zero-configuration presets for popular productivity, communication, and development platforms:

| Connector | Preset Identifier | Tools Exposed | Required Key / Token |
|---|---|---|---|
| **GitHub** | `github` | Issues, PRs, file contents, git refs, commits | Personal Access Token (`ghp_...`) |
| **Notion** | `notion` | Search pages, read blocks, create database items | Integration Secret (`secret_...`) |
| **Gmail** | `gmail` | List messages, draft replies, search email threads | OAuth token or Google App Password |
| **Google Calendar** | `calendar` | Check availability, schedule meetings, list events | OAuth token or API key |
| **Local Filesystem**| `filesystem` | Sandboxed folder browsing and file inspection | Target root directory path |

---

## 2. Secure Credential Storage: Windows Credential Manager

Oblivion never stores plaintext API keys, passwords, or secrets in config files on disk. Instead, keys are stored directly in the **Windows Credential Manager** (or OS keyring):

### Setting Keys via the CLI
```bash
# Store GitHub Personal Access Token
oblivion keys set github "ghp_your_secure_personal_access_token_here"

# Store Notion API secret
oblivion keys set notion "secret_your_notion_integration_token"
```

### Inspecting Stored Credentials
```bash
oblivion keys list
```
This lists configured targets with masked status without displaying raw secrets.

### Deleting Keys
```bash
oblivion keys delete github
```

### Setting Keys via the Desktop UI
1. Open the **Connectors** modal from the desktop menubar or dock.
2. Click **Configure** on any preset card (e.g. GitHub).
3. Paste your token into the password field. The desktop encrypts and saves the credential into the Windows Credential Manager.

---

## 3. Configuring Connectors in `oblivion.toml`

Connectors and MCP servers are enabled and configured in your `oblivion.toml` file (located in the workspace root or `~/.oblivion/oblivion.toml`):

### Example Configuration
```toml
# Preset connector enablement
[connectors.github]
enabled = true
# Credential resolved securely from Windows Credential Manager

[connectors.notion]
enabled = true

# Custom MCP Server Definition
[mcp_servers.database_explorer]
command = "npx"
args = ["-y", "@modelcontextprotocol/server-postgres", "postgresql://user:pass@localhost:5432/mydb"]
env = { DEBUG = "true" }
```

---

## 4. Testing Connector Health & Verification

Verify your connector configuration before starting work:

### Test Connection via CLI
```bash
oblivion connectors test github
```
Output:
```
[OK] github: Connected to MCP server (stdio)
[OK] Discovered 12 tools: github_get_issue, github_create_pr, github_list_commits, ...
[OK] Health check passed in 48ms
```

### Testing in a Chat Session
Once connected, tools exposed by the MCP server appear automatically in Oblivion's toolbox. Ask the agent:
```
"Check my recent GitHub issues on the Jarvis repository and summarize any open bugs."
```
Oblivion invokes the `github_get_issue` tool, formats the results, and displays the response in the workspace.
