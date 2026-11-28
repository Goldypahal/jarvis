//! Skill and Connector Gallery with Permission Preview (Month 9).
//!
//! Provides desktop and CLI browsing, permission inspection, installation,
//! updating, and removal for skills and Model Context Protocol (MCP) connectors.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};
use oblivion_core::config::Config;
use oblivion_skills::{parse_skill_md, FILES};
use serde::{Deserialize, Serialize};

use crate::connectors::{self, PRESETS};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PermissionPreview {
    pub category: String, // "Execution" | "Filesystem" | "Network" | "Credentials" | "Scripts" | "Capabilities"
    pub name: String,     // Short descriptive title
    pub description: String, // Plain-language explanation of what it can do
    pub level: String,    // "safe" | "moderate" | "risky"
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GalleryItem {
    pub id: String,                          // "skill:<name>" or "connector:<name>"
    pub item_type: String,                   // "skill" | "connector"
    pub name: String,                        // unique identifier
    pub display_name: String,                // human-readable label
    pub description: String,                 // one-line summary
    pub category: String,                    // functional grouping
    pub version: String,                     // version number
    pub author: String,                      // author or team
    pub license: Option<String>,             // license identifier
    pub status: String,                      // "installed" | "available" | "updatable"
    pub permissions: Vec<PermissionPreview>, // permissions preview list
    pub tools_required: Vec<String>,         // tools invoked or provided
    pub network_access: bool,                // whether network traffic is permitted
    pub filesystem_access: bool,             // whether local files are accessed/modified
    pub credentials_required: bool,          // whether API keys or secrets are stored
    pub tags: Vec<String>,                   // highlight tags
}

/// Extra catalog skills shipped beyond default bundled set.
pub const CATALOG_SKILLS: &[(&str, &str, &str)] = &[
    (
        "sql-expert",
        "SQL Query & Schema Expert",
        "---\nname: sql-expert\ndescription: Safely inspect, query, explain and optimize SQL database queries and schemas without modifying production data.\nlicense: MIT\n---\n# SQL Expert\nInspect schemas with read-only SELECT queries. Run EXPLAIN query plans to identify missing indexes. Never run destructive DROP, TRUNCATE, or unapproved ALTER operations.",
    ),
    (
        "docker-manager",
        "Docker & Container Manager",
        "---\nname: docker-manager\ndescription: Manage and debug containerized development environments, docker-compose services, volume mounts and container logs.\nlicense: MIT\n---\n# Docker Manager\nInspect running containers via shell commands, parse docker logs for crashes, and generate clean docker-compose configurations for multi-service apps.",
    ),
    (
        "api-tester",
        "API Test Suite Generator",
        "---\nname: api-tester\ndescription: Test, benchmark and validate REST and GraphQL HTTP API endpoints with automated request suites and assertions.\nlicense: MIT\n---\n# API Tester\nConstruct HTTP requests to web endpoints, validate JSON response schemas, assert status codes, and profile request latency.",
    ),
];

/// Categorize skill by name.
fn categorize_skill(name: &str) -> &'static str {
    match name {
        "security-review" | "refactor" | "write-tests" | "fix-tests" | "code-review"
        | "explain-codebase" => "Code Quality",
        "browser" | "git-workflow" | "init-project" | "plan" | "skill-creator" | "mcp-builder" => {
            "Automation"
        }
        "docx" | "pdf" | "pptx" | "xlsx" | "data-analysis" | "deep-research" | "debug" => {
            "Data & Documents"
        }
        "sql-expert" | "docker-manager" | "api-tester" => "Developer Tools",
        _ => "General",
    }
}

/// Format human-readable display title from snake-case/kebab-case name.
fn human_title(name: &str) -> String {
    name.split(['-', '_'])
        .map(|word| {
            let mut c = word.chars();
            match c.next() {
                None => String::new(),
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Analyze skill frontmatter, body, and bundled scripts to generate permission preview.
pub fn extract_skill_permissions(
    name: &str,
    description: &str,
    body: &str,
    scripts: &[&str],
) -> (Vec<PermissionPreview>, Vec<String>, bool, bool) {
    let mut perms = Vec::new();
    let mut tools = Vec::new();
    let text = format!("{description} {body}").to_lowercase();

    // 1. Shell Command Execution (Risky)
    let needs_shell = text.contains("shell tool")
        || text.contains("run them with the shell")
        || text.contains("cargo ")
        || text.contains("pytest")
        || text.contains("git ")
        || text.contains("docker ")
        || name == "git-workflow"
        || name == "write-tests"
        || name == "fix-tests"
        || name == "refactor"
        || name == "docker-manager";

    if needs_shell {
        tools.push("run_command".into());
        perms.push(PermissionPreview {
            category: "Execution".into(),
            name: "Shell Command Execution".into(),
            description: "Can run shell commands, compilers, and test suites in your workspace."
                .into(),
            level: "risky".into(),
        });
    }

    // 2. File Writing / Modification (Moderate)
    let writes_files = text.contains("write ")
        || text.contains("create files")
        || text.contains("edit")
        || text.contains("refactor")
        || text.contains("modify")
        || name == "refactor"
        || name == "init-project"
        || name == "skill-creator"
        || name == "mcp-builder";

    if writes_files {
        tools.push("write_file".into());
        tools.push("edit_file".into());
        perms.push(PermissionPreview {
            category: "Filesystem".into(),
            name: "Modify Workspace Files".into(),
            description: "Can create, overwrite, or edit source code and documents with approvals."
                .into(),
            level: "moderate".into(),
        });
    }

    // 3. File Reading (Safe)
    tools.push("read_file".into());
    perms.push(PermissionPreview {
        category: "Filesystem".into(),
        name: "Read Workspace Files".into(),
        description: "Can inspect code, documents, and directory structure in the project.".into(),
        level: "safe".into(),
    });

    // 4. Network & Browser Access (Moderate)
    let has_network = text.contains("browser")
        || text.contains("website")
        || text.contains("web_search")
        || text.contains("web_fetch")
        || text.contains("http")
        || name == "browser"
        || name == "deep-research"
        || name == "api-tester";

    if has_network {
        tools.push("web_search".into());
        tools.push("web_fetch".into());
        if name == "browser" {
            tools.push("browser".into());
        }
        perms.push(PermissionPreview {
            category: "Network".into(),
            name: "Outbound Network & Browser Access".into(),
            description: "Can browse websites, submit forms, and query online documentation."
                .into(),
            level: "moderate".into(),
        });
    }

    // 5. Bundled Scripts (Moderate)
    if !scripts.is_empty() || text.contains("scripts/") || text.contains(".py") {
        perms.push(PermissionPreview {
            category: "Scripts".into(),
            name: "Bundled Helper Scripts".into(),
            description: format!(
                "Executes {} bundled Python or helper script(s) locally.",
                scripts.len().max(1)
            ),
            level: "moderate".into(),
        });
    }

    // 6. Knowledge & Indexed Collections (Safe)
    if text.contains("knowledge_search")
        || text.contains("document")
        || text.contains("collection")
        || name == "deep-research"
    {
        tools.push("knowledge_search".into());
        perms.push(PermissionPreview {
            category: "Knowledge".into(),
            name: "Indexed Document Search".into(),
            description: "Can search and cite indexed PDFs, Office files, and local papers.".into(),
            level: "safe".into(),
        });
    }

    tools.sort();
    tools.dedup();

    (perms, tools, has_network, writes_files || true)
}

/// Analyze connector properties to generate permission preview.
pub fn extract_connector_permissions(
    name: &str,
    transport_type: &str,
    url: Option<&str>,
    needs_key: bool,
    token_env: Option<&str>,
) -> (Vec<PermissionPreview>, Vec<String>, bool) {
    let mut perms = Vec::new();
    let mut tools = Vec::new();
    let has_network = url.is_some() || transport_type == "http";

    if let Some(target_url) = url {
        perms.push(PermissionPreview {
            category: "Network".into(),
            name: "Remote MCP Server Endpoint".into(),
            description: format!("Communicates over HTTP/SSE with endpoint {target_url}."),
            level: "moderate".into(),
        });
    } else if transport_type == "stdio" {
        perms.push(PermissionPreview {
            category: "Execution".into(),
            name: "Local Subprocess Execution".into(),
            description: "Launches local CLI tool via standard input/output streams.".into(),
            level: "moderate".into(),
        });
    }

    if needs_key {
        let env_label = token_env.unwrap_or("API Key");
        perms.push(PermissionPreview {
            category: "Credentials".into(),
            name: "Credential Manager Storage".into(),
            description: format!(
                "Encrypted API token ({env_label}) stored in Windows Credential Manager."
            ),
            level: "moderate".into(),
        });
    }

    match name {
        "github" => {
            tools.extend_from_slice(&[
                "search_code".into(),
                "read_issue".into(),
                "create_pr".into(),
                "get_repo_contents".into(),
            ]);
            perms.push(PermissionPreview {
                category: "Capabilities".into(),
                name: "GitHub Repository Management".into(),
                description: "Can search repositories, inspect pull requests, and query issues."
                    .into(),
                level: "moderate".into(),
            });
        }
        "notion" => {
            tools.extend_from_slice(&[
                "read_page".into(),
                "search_databases".into(),
                "append_block".into(),
            ]);
            perms.push(PermissionPreview {
                category: "Capabilities".into(),
                name: "Notion Workspace Access".into(),
                description:
                    "Can search workspace documents, read page contents, and append blocks.".into(),
                level: "safe".into(),
            });
        }
        "gmail" => {
            tools.extend_from_slice(&[
                "search_emails".into(),
                "read_thread".into(),
                "create_draft".into(),
            ]);
            perms.push(PermissionPreview {
                category: "Capabilities".into(),
                name: "Email Query & Draft Creation".into(),
                description: "Can query message threads, summarize incoming mail, and prepare drafts.".into(),
                level: "moderate".into(),
            });
        }
        "calendar" => {
            tools.extend_from_slice(&[
                "list_events".into(),
                "create_event".into(),
                "check_availability".into(),
            ]);
            perms.push(PermissionPreview {
                category: "Capabilities".into(),
                name: "Calendar Agenda Access".into(),
                description: "Can query upcoming appointments and check schedule availability."
                    .into(),
                level: "moderate".into(),
            });
        }
        "files" => {
            tools.extend_from_slice(&[
                "read_file".into(),
                "list_directory".into(),
                "write_file".into(),
            ]);
            perms.push(PermissionPreview {
                category: "Capabilities".into(),
                name: "Filesystem Operations".into(),
                description:
                    "Accesses files and folders restricted to permitted workspace directories."
                        .into(),
                level: "safe".into(),
            });
        }
        _ => {
            tools.push("mcp_custom_tool".into());
            perms.push(PermissionPreview {
                category: "Capabilities".into(),
                name: "Dynamic MCP Tools".into(),
                description: "Exposes Model Context Protocol capabilities dynamically.".into(),
                level: "moderate".into(),
            });
        }
    }

    tools.sort();
    tools.dedup();

    (perms, tools, has_network)
}

/// Collect all gallery items (skills and connectors) with installed status and permissions.
pub fn list_gallery_items(oblivion_home: &Path, config: &Config) -> Vec<GalleryItem> {
    let mut items = Vec::new();
    let user_skills_dir = oblivion_home.join("skills");

    // 1. Bundled Skills
    let mut skill_files: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (rel, _) in FILES {
        let parts: Vec<&str> = rel.split(['/', '\\']).collect();
        if !parts.is_empty() {
            let skill_name = parts[0];
            skill_files.entry(skill_name).or_default().push(rel);
        }
    }

    for (skill_name, files) in skill_files {
        let skill_md_rel = format!("{skill_name}/SKILL.md");
        let content = FILES
            .iter()
            .find(|(rel, _)| *rel == skill_md_rel)
            .map(|(_, c)| *c)
            .unwrap_or_default();

        let (name, desc, license, body) = match parse_skill_md(content, skill_name) {
            Ok((n, d, l, b)) => (n, d, l, b),
            Err(_) => (
                skill_name.to_string(),
                "Bundled expert skill".to_string(),
                Some("MIT".to_string()),
                String::new(),
            ),
        };

        let scripts: Vec<&str> = files
            .iter()
            .filter(|f| f.ends_with(".py") || f.ends_with(".sh"))
            .copied()
            .collect();

        let (perms, tools, has_net, has_fs) =
            extract_skill_permissions(&name, &desc, &body, &scripts);

        let user_skill_path = user_skills_dir.join(&name);
        let status = if user_skill_path.exists() {
            "installed".to_string()
        } else {
            "available".to_string()
        };

        let mut tags = Vec::new();
        if perms.iter().any(|p| p.level == "risky") {
            tags.push("Risky".to_string());
        } else if perms.iter().all(|p| p.level == "safe") {
            tags.push("Safe".to_string());
        } else {
            tags.push("Moderate".to_string());
        }
        if has_net {
            tags.push("Network".to_string());
        } else {
            tags.push("Local Only".to_string());
        }
        if !scripts.is_empty() {
            tags.push("Scripts".to_string());
        }

        items.push(GalleryItem {
            id: format!("skill:{name}"),
            item_type: "skill".to_string(),
            name: name.clone(),
            display_name: human_title(&name),
            description: desc,
            category: categorize_skill(&name).to_string(),
            version: "1.0.0".to_string(),
            author: "Oblivion Core".to_string(),
            license,
            status,
            permissions: perms,
            tools_required: tools,
            network_access: has_net,
            filesystem_access: has_fs,
            credentials_required: false,
            tags,
        });
    }

    // 2. Extra Catalog Skills
    for (cat_name, display_title, markdown) in CATALOG_SKILLS {
        if items.iter().any(|i| i.name == *cat_name) {
            continue;
        }

        let (name, desc, license, body) = match parse_skill_md(markdown, cat_name) {
            Ok((n, d, l, b)) => (n, d, l, b),
            Err(_) => (
                cat_name.to_string(),
                "Community skill".to_string(),
                Some("MIT".to_string()),
                String::new(),
            ),
        };

        let (perms, tools, has_net, has_fs) = extract_skill_permissions(&name, &desc, &body, &[]);

        let user_skill_path = user_skills_dir.join(&name);
        let status = if user_skill_path.exists() {
            "installed".to_string()
        } else {
            "available".to_string()
        };

        let tags = vec![
            if perms.iter().any(|p| p.level == "risky") {
                "Risky".into()
            } else {
                "Safe".into()
            },
            if has_net {
                "Network".into()
            } else {
                "Local Only".into()
            },
            "Catalog".into(),
        ];

        items.push(GalleryItem {
            id: format!("skill:{name}"),
            item_type: "skill".to_string(),
            name: name.clone(),
            display_name: display_title.to_string(),
            description: desc,
            category: categorize_skill(&name).to_string(),
            version: "1.0.0".to_string(),
            author: "Community".to_string(),
            license,
            status,
            permissions: perms,
            tools_required: tools,
            network_access: has_net,
            filesystem_access: has_fs,
            credentials_required: false,
            tags,
        });
    }

    // 3. Connectors
    let configured_connectors = connectors::list_connectors(config);
    for preset in PRESETS {
        let conf = configured_connectors.iter().find(|c| c.name == preset.name);
        let enabled = conf.map(|c| c.enabled).unwrap_or(false);
        let _has_key = conf.map(|c| c.has_key).unwrap_or(false);

        let (perms, tools, has_net) = extract_connector_permissions(
            preset.name,
            preset.transport_type,
            preset.default_url,
            preset.needs_key,
            preset.token_env,
        );

        let status = if enabled {
            "installed".to_string()
        } else {
            "available".to_string()
        };

        let mut tags = vec![
            if enabled {
                "Enabled".into()
            } else {
                "Available".into()
            },
            if preset.needs_key {
                "API Key".into()
            } else {
                "No Auth".into()
            },
        ];
        if has_net {
            tags.push("Network".into());
        } else {
            tags.push("Local Stdio".into());
        }

        items.push(GalleryItem {
            id: format!("connector:{}", preset.name),
            item_type: "connector".to_string(),
            name: preset.name.to_string(),
            display_name: preset.display_name.to_string(),
            description: preset.description.to_string(),
            category: "Integration".to_string(),
            version: "1.0.0".to_string(),
            author: "MCP Standard".to_string(),
            license: Some("MIT".to_string()),
            status,
            permissions: perms,
            tools_required: tools,
            network_access: has_net,
            filesystem_access: preset.name == "files",
            credentials_required: preset.needs_key,
            tags,
        });
    }

    // Sort: Installed first, then by name
    items.sort_by(|a, b| {
        let a_inst = a.status == "installed";
        let b_inst = b.status == "installed";
        b_inst
            .cmp(&a_inst)
            .then_with(|| a.display_name.cmp(&b.display_name))
    });

    items
}

/// Retrieve permissions preview for a specific item id or name.
pub fn get_item_permissions(
    id_or_name: &str,
    oblivion_home: &Path,
    config: &Config,
) -> Result<Vec<PermissionPreview>> {
    let raw_name = id_or_name
        .trim()
        .strip_prefix("skill:")
        .or_else(|| id_or_name.strip_prefix("connector:"))
        .unwrap_or(id_or_name.trim());

    let items = list_gallery_items(oblivion_home, config);
    if let Some(item) = items
        .iter()
        .find(|i| i.id == id_or_name || i.name == raw_name)
    {
        Ok(item.permissions.clone())
    } else {
        bail!("Item '{id_or_name}' not found in gallery catalog");
    }
}

/// Install a skill into ~/.oblivion/skills/<name> or enable a connector in config.
pub fn install_item(
    id_or_name: &str,
    oblivion_home: &Path,
    config_path: &Path,
) -> Result<GalleryItem> {
    let raw_name = id_or_name
        .trim()
        .strip_prefix("skill:")
        .or_else(|| id_or_name.strip_prefix("connector:"))
        .unwrap_or(id_or_name.trim());

    let is_skill = id_or_name.starts_with("skill:") || PRESETS.iter().all(|p| p.name != raw_name);

    if is_skill {
        let dest = oblivion_home.join("skills").join(raw_name);
        fs::create_dir_all(&dest)
            .with_context(|| format!("Failed to create skill directory {}", dest.display()))?;

        // 1. Check bundled skills
        let skill_prefix = format!("{raw_name}/");
        let mut wrote_any = false;
        for (rel, content) in FILES {
            if rel.starts_with(&skill_prefix) {
                let rel_sub = &rel[skill_prefix.len()..];
                let target_file = dest.join(rel_sub);
                if let Some(parent) = target_file.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&target_file, content)?;
                wrote_any = true;
            }
        }

        // 2. Check catalog skills
        if !wrote_any {
            for (cat_name, _, markdown) in CATALOG_SKILLS {
                if *cat_name == raw_name {
                    let target_file = dest.join("SKILL.md");
                    fs::write(&target_file, markdown)?;
                    wrote_any = true;
                    break;
                }
            }
        }

        if !wrote_any {
            bail!("Skill '{raw_name}' not found in bundled skills or catalog");
        }

        let config = Config::load(config_path).unwrap_or_default();
        let items = list_gallery_items(oblivion_home, &config);
        items
            .into_iter()
            .find(|i| i.name == raw_name)
            .ok_or_else(|| anyhow::anyhow!("Installed skill not found in listing"))
    } else {
        // Connector
        connectors::toggle_connector(config_path, raw_name, true)?;
        let config = Config::load(config_path).unwrap_or_default();
        let items = list_gallery_items(oblivion_home, &config);
        items
            .into_iter()
            .find(|i| i.name == raw_name)
            .ok_or_else(|| anyhow::anyhow!("Updated connector not found in listing"))
    }
}

/// Update an installed skill by refreshing its files or verify connector settings.
pub fn update_item(
    id_or_name: &str,
    oblivion_home: &Path,
    config_path: &Path,
) -> Result<GalleryItem> {
    // Re-install overwrites files cleanly
    install_item(id_or_name, oblivion_home, config_path)
}

/// Remove/uninstall a skill from ~/.oblivion/skills/<name> or disable a connector.
pub fn remove_item(
    id_or_name: &str,
    oblivion_home: &Path,
    config_path: &Path,
) -> Result<GalleryItem> {
    let raw_name = id_or_name
        .trim()
        .strip_prefix("skill:")
        .or_else(|| id_or_name.strip_prefix("connector:"))
        .unwrap_or(id_or_name.trim());

    let is_skill = id_or_name.starts_with("skill:") || PRESETS.iter().all(|p| p.name != raw_name);

    if is_skill {
        let dest = oblivion_home.join("skills").join(raw_name);
        if dest.exists() {
            fs::remove_dir_all(&dest)
                .with_context(|| format!("Failed to remove skill directory {}", dest.display()))?;
        }

        let config = Config::load(config_path).unwrap_or_default();
        let items = list_gallery_items(oblivion_home, &config);
        items
            .into_iter()
            .find(|i| i.name == raw_name)
            .ok_or_else(|| anyhow::anyhow!("Item not found after removal"))
    } else {
        connectors::toggle_connector(config_path, raw_name, false)?;
        let config = Config::load(config_path).unwrap_or_default();
        let items = list_gallery_items(oblivion_home, &config);
        items
            .into_iter()
            .find(|i| i.name == raw_name)
            .ok_or_else(|| anyhow::anyhow!("Item not found after disabling"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_list_gallery_items_contains_skills_and_connectors() {
        let tmp = tempdir().unwrap();
        let home = tmp.path().join(".oblivion");
        fs::create_dir_all(&home).unwrap();
        let config = Config::default();

        let items = list_gallery_items(&home, &config);
        assert!(!items.is_empty());

        let has_skills = items.iter().any(|i| i.item_type == "skill");
        let has_connectors = items.iter().any(|i| i.item_type == "connector");
        assert!(has_skills, "Gallery must list skills");
        assert!(has_connectors, "Gallery must list connectors");

        let refactor = items.iter().find(|i| i.name == "refactor").unwrap();
        assert_eq!(refactor.item_type, "skill");
        assert_eq!(refactor.category, "Code Quality");
        assert!(refactor
            .permissions
            .iter()
            .any(|p| p.level == "risky" || p.level == "moderate"));

        let github = items.iter().find(|i| i.name == "github").unwrap();
        assert_eq!(github.item_type, "connector");
        assert!(github.network_access);
        assert!(github.credentials_required);
    }

    #[test]
    fn test_permission_preview_safe_skill() {
        let (perms, tools, has_net, _) = extract_skill_permissions(
            "explain-codebase",
            "Read-only explanation of code",
            "Explain structure and flow without running commands or altering files.",
            &[],
        );
        assert!(!has_net);
        assert!(tools.contains(&"read_file".to_string()));
        assert!(!tools.contains(&"run_command".to_string()));
        assert!(perms.iter().all(|p| p.level != "risky"));
    }

    #[test]
    fn test_permission_preview_risky_skill() {
        let (perms, tools, _, _) = extract_skill_permissions(
            "refactor",
            "Refactor code safely",
            "Run cargo clippy and pytest with the shell tool after each edit.",
            &[],
        );
        assert!(tools.contains(&"run_command".to_string()));
        assert!(perms.iter().any(|p| p.level == "risky"));
    }

    #[test]
    fn test_permission_preview_connector() {
        let (perms, tools, has_net) = extract_connector_permissions(
            "github",
            "http",
            Some("https://api.githubcopilot.com/mcp/"),
            true,
            Some("GITHUB_TOKEN"),
        );
        assert!(has_net);
        assert!(tools.contains(&"search_code".to_string()));
        assert!(perms.iter().any(|p| p.category == "Credentials"));
        assert!(perms.iter().any(|p| p.category == "Network"));
    }

    #[test]
    fn test_skill_install_update_remove_lifecycle() {
        let tmp = tempdir().unwrap();
        let home = tmp.path().join(".oblivion");
        fs::create_dir_all(&home).unwrap();
        let config_path = home.join("oblivion.toml");
        fs::write(&config_path, "").unwrap();

        // 1. Initial status: available
        let config = Config::default();
        let items = list_gallery_items(&home, &config);
        let sec = items.iter().find(|i| i.name == "security-review").unwrap();
        assert_eq!(sec.status, "available");

        // 2. Install
        let installed = install_item("skill:security-review", &home, &config_path).unwrap();
        assert_eq!(installed.status, "installed");
        let installed_file = home.join("skills").join("security-review").join("SKILL.md");
        assert!(installed_file.exists());

        // 3. Update
        let updated = update_item("skill:security-review", &home, &config_path).unwrap();
        assert_eq!(updated.status, "installed");
        assert!(installed_file.exists());

        // 4. Remove
        let removed = remove_item("skill:security-review", &home, &config_path).unwrap();
        assert_eq!(removed.status, "available");
        assert!(!installed_file.exists());
    }

    #[test]
    fn test_connector_install_and_remove() {
        let tmp = tempdir().unwrap();
        let home = tmp.path().join(".oblivion");
        fs::create_dir_all(&home).unwrap();
        let config_path = home.join("oblivion.toml");
        fs::write(&config_path, "").unwrap();

        // 1. Install (enable)
        let installed = install_item("connector:github", &home, &config_path).unwrap();
        assert_eq!(installed.status, "installed");

        let config = Config::load(&config_path).unwrap();
        assert!(config
            .mcp_servers
            .iter()
            .find(|s| s.name == "github")
            .map(|s| s.enabled)
            .unwrap_or(false));

        // 2. Remove (disable)
        let removed = remove_item("connector:github", &home, &config_path).unwrap();
        assert_eq!(removed.status, "available");

        let config = Config::load(&config_path).unwrap();
        assert!(!config
            .mcp_servers
            .iter()
            .find(|s| s.name == "github")
            .map(|s| s.enabled)
            .unwrap_or(true));
    }
}
