//! Network allow list for tools.
//!
//! Restricts outbound network connections from tools (`web_fetch`, `web_search`,
//! `browser`) to explicitly allowed domains and host patterns.

use serde::{Deserialize, Serialize};

/// Network allow list configuration and matcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkAllowList {
    /// When true, only requests to domains matching `allowed_domains` are permitted.
    pub enabled: bool,
    /// Allowed domain patterns (e.g. `github.com`, `*.github.com`, `docs.rs`).
    pub allowed_domains: Vec<String>,
}

impl Default for NetworkAllowList {
    fn default() -> Self {
        Self {
            enabled: false,
            allowed_domains: vec![
                "github.com".into(),
                "*.github.com".into(),
                "githubusercontent.com".into(),
                "*.githubusercontent.com".into(),
                "crates.io".into(),
                "*.crates.io".into(),
                "docs.rs".into(),
                "rust-lang.org".into(),
                "*.rust-lang.org".into(),
                "duckduckgo.com".into(),
                "*.duckduckgo.com".into(),
                "pypi.org".into(),
                "*.pypi.org".into(),
            ],
        }
    }
}

impl NetworkAllowList {
    /// Create a new network allow list.
    pub fn new(enabled: bool, allowed_domains: Vec<String>) -> Self {
        Self {
            enabled,
            allowed_domains,
        }
    }

    /// Create an open network allow list where enforcement is disabled.
    pub fn allow_all() -> Self {
        Self {
            enabled: false,
            allowed_domains: Vec::new(),
        }
    }

    /// Extract normalized hostname from a URL or host string.
    pub fn extract_host(host_or_url: &str) -> String {
        let trimmed = host_or_url.trim();
        if trimmed.contains("://") {
            if let Ok(parsed) = reqwest::Url::parse(trimmed) {
                if let Some(h) = parsed.host_str() {
                    return h
                        .trim_start_matches('[')
                        .trim_end_matches(']')
                        .to_ascii_lowercase();
                }
            }
        }
        let without_proto = trimmed
            .strip_prefix("http://")
            .or_else(|| trimmed.strip_prefix("https://"))
            .unwrap_or(trimmed);
        let host_part = without_proto.split('/').next().unwrap_or("");
        let host_only = host_part.split(':').next().unwrap_or("");
        host_only
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_ascii_lowercase()
    }

    /// Check if a host or URL is permitted by this allow list.
    pub fn is_allowed(&self, host_or_url: &str) -> bool {
        if !self.enabled {
            return true;
        }
        let host = Self::extract_host(host_or_url);
        if host.is_empty() {
            return false;
        }

        for pat in &self.allowed_domains {
            let pat = pat.trim().to_ascii_lowercase();
            if pat == "*" {
                return true;
            }
            if let Some(suffix) = pat.strip_prefix("*.") {
                if host == suffix || host.ends_with(&format!(".{suffix}")) {
                    return true;
                }
            } else if host == pat || host.ends_with(&format!(".{pat}")) {
                return true;
            }
        }

        false
    }

    /// Validate a host or URL against the allow list, returning Ok(host) or Err.
    pub fn check_url(&self, host_or_url: &str) -> Result<String, String> {
        let host = Self::extract_host(host_or_url);
        if self.is_allowed(host_or_url) {
            Ok(host)
        } else {
            Err(format!(
                "network access to '{host}' is blocked: domain is not on the network allow list"
            ))
        }
    }

    /// Add a domain or pattern to the allow list.
    pub fn add_domain(&mut self, domain: impl Into<String>) {
        let d = domain.into().trim().to_ascii_lowercase();
        if !d.is_empty()
            && !self
                .allowed_domains
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&d))
        {
            self.allowed_domains.push(d);
        }
    }

    /// Remove a domain from the allow list. Returns true if it was found and removed.
    pub fn remove_domain(&mut self, domain: &str) -> bool {
        let d = domain.trim().to_ascii_lowercase();
        let initial_len = self.allowed_domains.len();
        self.allowed_domains
            .retain(|existing| !existing.eq_ignore_ascii_case(&d));
        self.allowed_domains.len() < initial_len
    }
}
