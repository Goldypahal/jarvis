# Writing a Skill for Oblivion

Skills in Oblivion are modular packages of domain-specific instructions, scripts, and tool integrations that extend the agent's capabilities. A skill teaches the agent how to perform specialized workflows (e.g., security reviews, database refactoring, architectural diagrams, or testing).

---

## 1. Skill Directory Structure

Every skill lives in its own directory under `skills/` (either in your repository, workspace, or `~/.oblivion/skills/`):

```
my-custom-skill/
├── SKILL.md            # Required: instructions and YAML frontmatter
├── scripts/            # Optional: helper executable scripts
│   └── analyze.py
├── references/         # Optional: reference docs or templates
│   └── checklist.md
└── manifest.json       # Optional: package metadata for gallery distribution
```

---

## 2. The `SKILL.md` Format

The `SKILL.md` file defines the skill's identity, permission requirements, and markdown instructions provided to the agent.

### Example: API Security Auditor
```markdown
---
name: api-security-auditor
description: Audits REST and GraphQL endpoints for authentication flaws and OWASP API Top 10 vulnerabilities.
version: 1.0.0
permissions:
  filesystem:
    read: true
    write: false
  network:
    domains:
      - "api.mycompany.internal"
      - "*.security-bench.com"
  shell: false
tools:
  - grep
  - glob
  - read_file
---

# API Security Auditor Instructions

You are acting as an expert API security penetration tester. When the user asks you to audit endpoints:

1. **Discovery**: Use `grep` and `glob` to locate route definition files (e.g., `routes/`, `controllers/`, `api/`).
2. **Authentication Audit**:
   - Check that every non-public route enforces JWT or session authentication middleware.
   - Verify that token expiration and signature checks are not bypassed.
3. **Data Exposure**:
   - Inspect serializers or DTOs to ensure internal model fields (passwords, salts, SSNs) are never serialized into responses.
4. **Report Output**:
   - Format findings according to severity: `CRITICAL`, `HIGH`, `MEDIUM`, `LOW`, and `INFO`.
   - Provide concrete code remediations for each finding.
```

---

## 3. Permissions Model for Skills

Oblivion's Skill Gallery inspects and previews permission requests before allowing installation:

- **`filesystem`**:
  - `read`: Can inspect repository code and workspace documents.
  - `write`: Can create or modify project files. If `false`, the agent is restricted to read-only tools.
- **`network`**:
  - `domains`: Explicit domain allow list. Outgoing network fetch or API calls to unlisted domains are blocked at the network perimeter.
- **`shell`**:
  - Set to `true` only if the skill requires running compilers, test runners, or CLI tools. Skills with `shell: true` carry a `high` risk rating in the Gallery.

---

## 4. Lifecycle Hooks (Pre-Tool & Post-Tool)

Skills can participate in Oblivion's hook lifecycle. Hooks allow scripts to run before or after any tool execution:

### Configuring Hooks in `oblivion.toml`
```toml
[hooks.pre_tool]
command = ["python", "scripts/check_lint.py"]
mode = "block"  # "block" halts execution if hook exits non-zero; "warn" prints warning only

[hooks.post_tool]
command = ["python", "scripts/log_audit.py"]
mode = "warn"
```

### Hook Environment Context
Oblivion passes context to hook processes via environment variables:
- `OBLIVION_TOOL_NAME`: Name of the tool being executed (e.g. `edit_file`, `shell_exec`).
- `OBLIVION_TOOL_ARGS`: JSON-encoded string of arguments passed to the tool.
- `OBLIVION_SESSION_ID`: Active session identifier.
- `OBLIVION_TOOL_OUTPUT` (Post-Tool only): Output returned by the tool.

---

## 5. Installing and Testing Your Skill

### Local Testing via CLI
Test your skill immediately by invoking Oblivion with the skill active:
```bash
oblivion --skill my-custom-skill "Audit endpoints in src/api/"
```

### Inspecting Skills via Desktop Gallery
1. Open the **Gallery** window in the desktop dock or run `oblivion gallery list`.
2. Select your custom skill.
3. The **Permission Preview Card** breaks down requested filesystem, network, and shell privileges.
4. Click **Install / Enable** to make the skill available across all sessions.
