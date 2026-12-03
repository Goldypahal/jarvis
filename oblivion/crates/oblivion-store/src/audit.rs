//! Append-only, hash-chained, secret-redacted audit ledger (`FR-075`–`FR-077`, `NFR-014`).

use anyhow::Result;
use chrono::Utc;
use oblivion_core::SecretsScanner;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::Store;

/// Input payload for recording an immutable audit event.
#[derive(Debug, Clone)]
pub struct NewAuditEvent {
    pub run_id: String,
    pub actor: String,
    pub action: String,
    pub policy_decision: String,
    pub outcome: String,
    pub details: String,
}

/// Persisted append-only audit event record with SHA-256 chain verification (`FR-075`, `FR-076`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEventRecord {
    pub seq: i64,
    pub event_id: String,
    pub timestamp: String,
    pub run_id: String,
    pub actor: String,
    pub action: String,
    pub policy_decision: String,
    pub outcome: String,
    pub details_redacted: String,
    pub prev_hash: String,
    pub event_hash: String,
}

fn compute_record_hash(rec: &AuditEventRecord) -> String {
    let payload = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}",
        rec.event_id,
        rec.timestamp,
        rec.run_id,
        rec.actor,
        rec.action,
        rec.policy_decision,
        rec.outcome,
        rec.details_redacted,
        rec.prev_hash
    );
    let digest = Sha256::digest(payload.as_bytes());
    format!("{digest:x}")
}

impl Store {
    /// Appends a secret-redacted, hash-chained audit event into `audit_events` (`FR-076`, `FR-077`).
    pub fn append_audit_event(&self, ev: NewAuditEvent) -> Result<AuditEventRecord> {
        let scanner = SecretsScanner::new();
        let details_redacted = scanner.redact_text(&ev.details);
        let timestamp = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        let (last_seq, prev_hash): (i64, String) = conn
            .query_row(
                "SELECT seq, event_hash FROM audit_events ORDER BY seq DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .unwrap_or((0, "GENESIS".to_string()));

        let next_seq = last_seq + 1;
        let event_id = format!("aud-{next_seq:08x}-{}", Utc::now().timestamp_micros());
        let mut record = AuditEventRecord {
            seq: next_seq,
            event_id,
            timestamp,
            run_id: ev.run_id,
            actor: ev.actor,
            action: ev.action,
            policy_decision: ev.policy_decision,
            outcome: ev.outcome,
            details_redacted,
            prev_hash,
            event_hash: String::new(),
        };
        record.event_hash = compute_record_hash(&record);

        conn.execute(
            "INSERT INTO audit_events (event_id, timestamp, run_id, actor, action, policy_decision, outcome, details_redacted, prev_hash, event_hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                record.event_id,
                record.timestamp,
                record.run_id,
                record.actor,
                record.action,
                record.policy_decision,
                record.outcome,
                record.details_redacted,
                record.prev_hash,
                record.event_hash
            ],
        )?;
        record.seq = conn.last_insert_rowid();
        Ok(record)
    }

    /// Lists audit events, optionally filtered by `run_id`, in chronological sequence order.
    pub fn list_audit_events(
        &self,
        run_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<AuditEventRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut records = Vec::new();
        let sql = if run_id.is_some() {
            "SELECT seq, event_id, timestamp, run_id, actor, action, policy_decision, outcome, details_redacted, prev_hash, event_hash
             FROM audit_events WHERE run_id = ?1 ORDER BY seq ASC LIMIT ?2"
        } else {
            "SELECT seq, event_id, timestamp, run_id, actor, action, policy_decision, outcome, details_redacted, prev_hash, event_hash
             FROM audit_events ORDER BY seq ASC LIMIT ?1"
        };
        let mut stmt = conn.prepare(sql)?;
        let mut rows = if let Some(rid) = run_id {
            stmt.query(params![rid, limit as i64])?
        } else {
            stmt.query(params![limit as i64])?
        };
        while let Some(r) = rows.next()? {
            records.push(AuditEventRecord {
                seq: r.get(0)?,
                event_id: r.get(1)?,
                timestamp: r.get(2)?,
                run_id: r.get(3)?,
                actor: r.get(4)?,
                action: r.get(5)?,
                policy_decision: r.get(6)?,
                outcome: r.get(7)?,
                details_redacted: r.get(8)?,
                prev_hash: r.get(9)?,
                event_hash: r.get(10)?,
            });
        }
        Ok(records)
    }

    /// Verifies the SHA-256 hash chain across all persisted `audit_events` (`FR-076`).
    pub fn verify_audit_chain(&self) -> Result<bool> {
        let events = self.list_audit_events(None, 100_000)?;
        let mut expected_prev = "GENESIS".to_string();
        for ev in events {
            if ev.prev_hash != expected_prev {
                return Ok(false);
            }
            let expected_hash = compute_record_hash(&ev);
            if ev.event_hash != expected_hash {
                return Ok(false);
            }
            expected_prev = ev.event_hash;
        }
        Ok(true)
    }
}
