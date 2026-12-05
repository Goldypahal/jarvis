//! Integrity-verified connector manifests, revocable least-privilege scopes,
//! SDK conformance suite, and install/update/rollback lifecycle (`FR-061`–`FR-063`, `FR-067`, `FR-068`).

pub mod channels;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// Errors returned by connector verification, scope checks, or lifecycle operations.
#[derive(Debug, Error)]
pub enum ConnectorError {
    #[error("integrity mismatch: expected {expected}, got {actual}")]
    IntegrityMismatch { expected: String, actual: String },
    #[error("connector scope denied: {0}")]
    ScopeDenied(String),
    #[error("connector health check failed: {0}")]
    HealthFailed(String),
    #[error("conformance check failed: {0}")]
    ConformanceFailed(String),
    #[error("connector '{0}' not found")]
    NotFound(String),
    #[error("connector '{0}' has no previous version to roll back to")]
    NoRollbackTarget(String),
    #[error("connector '{0}' is already installed")]
    AlreadyInstalled(String),
}

/// Least-privilege capability scopes a connector may request (`FR-062`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ConnectorScope {
    ReadFiles,
    WriteFiles,
    NetworkDomain(String),
    SecretsRef(String),
    InvokeTool(String),
}

/// Signed/hashed connector package manifest (`FR-061`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorManifest {
    pub id: String,
    pub version: String,
    pub name: String,
    pub description: String,
    pub entrypoint: String,
    pub sha256_hex: String,
    #[serde(default)]
    pub requested_scopes: Vec<ConnectorScope>,
}

/// Computes lowercase SHA-256 hex digest for connector artifact verification.
pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

impl ConnectorManifest {
    /// Verifies `artifact_bytes` against `self.sha256_hex`.
    pub fn verify_integrity(
        &self,
        artifact_bytes: &[u8],
    ) -> std::result::Result<(), ConnectorError> {
        let actual = compute_sha256_hex(artifact_bytes);
        if self.sha256_hex.is_empty() || !actual.eq_ignore_ascii_case(&self.sha256_hex) {
            return Err(ConnectorError::IntegrityMismatch {
                expected: self.sha256_hex.clone(),
                actual,
            });
        }
        Ok(())
    }
}

/// Explicit, revocable least-privilege scope grant (`FR-062`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeGrant {
    pub granted: HashSet<ConnectorScope>,
    pub revoked: HashSet<ConnectorScope>,
}

impl ScopeGrant {
    pub fn from_scopes(scopes: impl IntoIterator<Item = ConnectorScope>) -> Self {
        Self {
            granted: scopes.into_iter().collect(),
            revoked: HashSet::new(),
        }
    }

    pub fn authorize(&self, scope: &ConnectorScope) -> bool {
        self.granted.contains(scope) && !self.revoked.contains(scope)
    }

    pub fn revoke(&mut self, scope: &ConnectorScope) {
        self.granted.remove(scope);
        self.revoked.insert(scope.clone());
    }
}

/// SDK trait implemented by every Oblivion connector (`FR-063`).
pub trait ConnectorSdk {
    fn manifest(&self) -> &ConnectorManifest;
    fn health_check(&self) -> std::result::Result<(), ConnectorError>;
    fn invoke(
        &self,
        action: &str,
        params: Value,
        grant: &ScopeGrant,
    ) -> std::result::Result<Value, ConnectorError>;
}

/// Conformance test suite verifying manifest integrity, health, scope denial, and invocation (`FR-063`).
pub fn run_conformance_suite<C: ConnectorSdk>(
    connector: &C,
    artifact_bytes: &[u8],
    probe_action: &str,
    required_scope: &ConnectorScope,
) -> std::result::Result<(), ConnectorError> {
    let manifest = connector.manifest();
    manifest.verify_integrity(artifact_bytes)?;
    connector.health_check()?;

    // Verify least-privilege enforcement: empty grant must be rejected.
    let empty_grant = ScopeGrant::default();
    if connector
        .invoke(probe_action, json!({}), &empty_grant)
        .is_ok()
    {
        return Err(ConnectorError::ConformanceFailed(
            "connector allowed invocation with empty scope grant".into(),
        ));
    }

    // Verify invocation succeeds when the required scope is granted.
    let valid_grant = ScopeGrant::from_scopes([required_scope.clone()]);
    connector.invoke(probe_action, json!({"probe": true}), &valid_grant)?;
    Ok(())
}

/// Persisted state for an installed connector (`FR-067`, `FR-068`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledConnector {
    pub manifest: ConnectorManifest,
    pub grant: ScopeGrant,
    pub installed_at: String,
    pub previous: Option<Box<InstalledConnector>>,
}

/// Disk-backed connector registry supporting verified install, update, scope revocation, and rollback.
pub struct ConnectorRegistry {
    root: PathBuf,
    connectors: HashMap<String, InstalledConnector>,
}

impl ConnectorRegistry {
    /// Opens or initializes a connector registry under `root`.
    pub fn open(root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root)?;
        let index_path = root.join("registry.json");
        let connectors = if index_path.exists() {
            let raw = std::fs::read_to_string(&index_path)?;
            serde_json::from_str(&raw)?
        } else {
            HashMap::new()
        };
        Ok(Self {
            root: root.to_path_buf(),
            connectors,
        })
    }

    fn persist(&self) -> Result<()> {
        let index_path = self.root.join("registry.json");
        let raw = serde_json::to_string_pretty(&self.connectors)?;
        std::fs::write(index_path, raw)?;
        Ok(())
    }

    fn write_artifact(&self, id: &str, version: &str, bytes: &[u8]) -> Result<()> {
        let dir = self.root.join("artifacts").join(id);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join(format!("{version}.bin")), bytes)?;
        Ok(())
    }

    /// Installs a new connector after verifying its artifact SHA-256 digest (`FR-061`, `FR-067`).
    pub fn install(
        &mut self,
        manifest: ConnectorManifest,
        artifact_bytes: &[u8],
        approved_scopes: Vec<ConnectorScope>,
    ) -> Result<()> {
        manifest.verify_integrity(artifact_bytes)?;
        if self.connectors.contains_key(&manifest.id) {
            return Err(ConnectorError::AlreadyInstalled(manifest.id).into());
        }
        let requested: HashSet<ConnectorScope> =
            manifest.requested_scopes.iter().cloned().collect();
        let filtered_scopes: Vec<ConnectorScope> = approved_scopes
            .into_iter()
            .filter(|s| requested.contains(s))
            .collect();
        self.write_artifact(&manifest.id, &manifest.version, artifact_bytes)?;
        let id = manifest.id.clone();
        self.connectors.insert(
            id,
            InstalledConnector {
                manifest,
                grant: ScopeGrant::from_scopes(filtered_scopes),
                installed_at: Utc::now().to_rfc3339(),
                previous: None,
            },
        );
        self.persist()?;
        Ok(())
    }

    /// Updates an installed connector, retaining the previous version for rollback (`FR-068`).
    pub fn update(
        &mut self,
        manifest: ConnectorManifest,
        artifact_bytes: &[u8],
        approved_scopes: Vec<ConnectorScope>,
    ) -> Result<()> {
        manifest.verify_integrity(artifact_bytes)?;
        let prev = self
            .connectors
            .remove(&manifest.id)
            .with_context(|| format!("connector '{}' not found", manifest.id))?;
        let requested: HashSet<ConnectorScope> =
            manifest.requested_scopes.iter().cloned().collect();
        let filtered_scopes: Vec<ConnectorScope> = approved_scopes
            .into_iter()
            .filter(|s| requested.contains(s))
            .collect();
        self.write_artifact(&manifest.id, &manifest.version, artifact_bytes)?;
        let id = manifest.id.clone();
        self.connectors.insert(
            id,
            InstalledConnector {
                manifest,
                grant: ScopeGrant::from_scopes(filtered_scopes),
                installed_at: Utc::now().to_rfc3339(),
                previous: Some(Box::new(prev)),
            },
        );
        self.persist()?;
        Ok(())
    }

    /// Rolls back `id` to its previous version and scope grant (`FR-068`).
    pub fn rollback(&mut self, id: &str) -> Result<()> {
        let current = self
            .connectors
            .get(id)
            .ok_or_else(|| ConnectorError::NotFound(id.to_string()))?;
        let prev = current
            .previous
            .clone()
            .ok_or_else(|| ConnectorError::NoRollbackTarget(id.to_string()))?;
        self.connectors.insert(id.to_string(), *prev);
        self.persist()?;
        Ok(())
    }

    /// Immediately revokes a granted scope from an installed connector (`FR-062`).
    pub fn revoke_scope(&mut self, id: &str, scope: &ConnectorScope) -> Result<()> {
        let conn = self
            .connectors
            .get_mut(id)
            .ok_or_else(|| ConnectorError::NotFound(id.to_string()))?;
        conn.grant.revoke(scope);
        self.persist()?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&InstalledConnector> {
        self.connectors.get(id)
    }
}
