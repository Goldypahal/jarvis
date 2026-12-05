use oblivion_connectors::{
    compute_sha256_hex, run_conformance_suite, ConnectorError, ConnectorManifest,
    ConnectorRegistry, ConnectorScope, ConnectorSdk, ScopeGrant,
};
use serde_json::{json, Value};
use tempfile::tempdir;

struct EchoConnector {
    manifest: ConnectorManifest,
}

impl ConnectorSdk for EchoConnector {
    fn manifest(&self) -> &ConnectorManifest {
        &self.manifest
    }

    fn health_check(&self) -> Result<(), ConnectorError> {
        Ok(())
    }

    fn invoke(
        &self,
        action: &str,
        params: Value,
        grant: &ScopeGrant,
    ) -> Result<Value, ConnectorError> {
        let req = ConnectorScope::NetworkDomain("api.example.com".into());
        if !grant.authorize(&req) {
            return Err(ConnectorError::ScopeDenied(format!("{req:?}")));
        }
        Ok(json!({ "action": action, "params": params }))
    }
}

#[test]
fn manifest_integrity_and_sdk_conformance_pass_and_reject_tampering() {
    let bytes = b"connector-binary-v1";
    let sha = compute_sha256_hex(bytes);
    let manifest = ConnectorManifest {
        id: "echo-conn".into(),
        version: "1.0.0".into(),
        name: "Echo Connector".into(),
        description: "Test connector".into(),
        entrypoint: "echo_main".into(),
        sha256_hex: sha,
        requested_scopes: vec![ConnectorScope::NetworkDomain("api.example.com".into())],
    };

    let conn = EchoConnector {
        manifest: manifest.clone(),
    };
    run_conformance_suite(
        &conn,
        bytes,
        "ping",
        &ConnectorScope::NetworkDomain("api.example.com".into()),
    )
    .unwrap();

    // Tampered artifact bytes must fail integrity verification.
    let err = manifest.verify_integrity(b"tampered-bytes").unwrap_err();
    assert!(matches!(err, ConnectorError::IntegrityMismatch { .. }));
}

#[test]
fn registry_install_update_scope_revocation_and_rollback() {
    let dir = tempdir().unwrap();
    let mut reg = ConnectorRegistry::open(dir.path()).unwrap();

    let v1_bytes = b"v1-artifact";
    let m1 = ConnectorManifest {
        id: "crm-sync".into(),
        version: "1.0.0".into(),
        name: "CRM Sync".into(),
        description: "Syncs CRM".into(),
        entrypoint: "crm_sync".into(),
        sha256_hex: compute_sha256_hex(v1_bytes),
        requested_scopes: vec![
            ConnectorScope::NetworkDomain("crm.example.com".into()),
            ConnectorScope::ReadFiles,
        ],
    };

    reg.install(m1, v1_bytes, vec![ConnectorScope::ReadFiles])
        .unwrap();
    let active = reg.get("crm-sync").unwrap();
    assert_eq!(active.manifest.version, "1.0.0");
    assert!(active.grant.authorize(&ConnectorScope::ReadFiles));
    assert!(!active
        .grant
        .authorize(&ConnectorScope::NetworkDomain("crm.example.com".into())));

    // Revoke ReadFiles scope.
    reg.revoke_scope("crm-sync", &ConnectorScope::ReadFiles)
        .unwrap();
    assert!(!reg
        .get("crm-sync")
        .unwrap()
        .grant
        .authorize(&ConnectorScope::ReadFiles));

    // Update to v2.0.0, then rollback to v1.0.0.
    let v2_bytes = b"v2-artifact";
    let m2 = ConnectorManifest {
        id: "crm-sync".into(),
        version: "2.0.0".into(),
        name: "CRM Sync".into(),
        description: "Syncs CRM v2".into(),
        entrypoint: "crm_sync_v2".into(),
        sha256_hex: compute_sha256_hex(v2_bytes),
        requested_scopes: vec![ConnectorScope::ReadFiles],
    };
    reg.update(m2, v2_bytes, vec![ConnectorScope::ReadFiles])
        .unwrap();
    assert_eq!(reg.get("crm-sync").unwrap().manifest.version, "2.0.0");

    reg.rollback("crm-sync").unwrap();
    assert_eq!(reg.get("crm-sync").unwrap().manifest.version, "1.0.0");
}
