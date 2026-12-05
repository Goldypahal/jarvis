//! Phone pairing and mobile client management.
//!
//! Provides pairing via QR code (SVG or ANSI terminal), cryptographically secure
//! session tokens, approval notifications, and voice interactions from mobile devices
//! on the local home network or private tunnel.

use chrono::{DateTime, Duration, Utc};
use qrcode::render::svg;
use qrcode::QrCode;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// Duration a pairing code remains valid before expiring (15 minutes).
const PAIRING_EXPIRY_MINUTES: i64 = 15;

/// Pending pairing session for an unpaired phone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingSession {
    pub code: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// Separate consent grants for mobile device sensors (`FR-074`).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceMediaGrants {
    pub mic: bool,
    pub cam: bool,
    pub screen: bool,
}

/// Individual media permission kind for mobile protocol v3 (`FR-074`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaGrantKind {
    Mic,
    Cam,
    Screen,
}

/// A paired phone device authorized to access approvals, chat, and voice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
    pub token: String,
    pub paired_at: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    #[serde(default)]
    pub grants: DeviceMediaGrants,
}

/// Summary of a paired device without exposing the private session token.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PairedDeviceSummary {
    pub id: String,
    pub name: String,
    pub paired_at: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    #[serde(default)]
    pub grants: DeviceMediaGrants,
}

/// High-level phone connection status for desktop and CLI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhoneStatus {
    pub paired_devices_count: usize,
    pub has_active_pairing: bool,
    pub active_pairing_code: Option<String>,
    pub active_pairing_url: Option<String>,
    pub local_ip: String,
    pub devices: Vec<PairedDeviceSummary>,
}

/// Manages active pairing codes, paired devices, and token validation.
pub struct PhoneManager {
    sessions: Mutex<HashMap<String, PairingSession>>,
    devices: Mutex<HashMap<String, PairedDevice>>,
    storage_path: Option<PathBuf>,
}

impl PhoneManager {
    /// Creates a new PhoneManager with an optional custom storage path.
    pub fn new(storage_path: Option<PathBuf>) -> Self {
        let mgr = Self {
            sessions: Mutex::new(HashMap::new()),
            devices: Mutex::new(HashMap::new()),
            storage_path,
        };
        mgr.load_devices();
        mgr
    }

    /// Default persistence file path under ~/.oblivion/paired_phones.json.
    pub fn default_storage_path() -> Option<PathBuf> {
        let home = if cfg!(windows) {
            std::env::var_os("USERPROFILE")
        } else {
            std::env::var_os("HOME")
        }?;
        Some(
            PathBuf::from(home)
                .join(".oblivion")
                .join("paired_phones.json"),
        )
    }

    /// Load paired devices from persistent storage.
    fn load_devices(&self) {
        let path = match &self.storage_path {
            Some(p) => p.clone(),
            None => match Self::default_storage_path() {
                Some(p) => p,
                None => return,
            },
        };

        if !path.exists() {
            return;
        }

        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(loaded) = serde_json::from_str::<Vec<PairedDevice>>(&content) {
                let mut map = self.devices.lock().unwrap();
                for dev in loaded {
                    map.insert(dev.id.clone(), dev);
                }
            }
        }
    }

    /// Save paired devices to persistent storage.
    fn save_devices(&self) {
        let path = match &self.storage_path {
            Some(p) => p.clone(),
            None => match Self::default_storage_path() {
                Some(p) => p,
                None => return,
            },
        };

        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let map = self.devices.lock().unwrap();
        let list: Vec<PairedDevice> = map.values().cloned().collect();
        if let Ok(json) = serde_json::to_string_pretty(&list) {
            let _ = fs::write(path, json);
        }
    }

    /// Discovers the local LAN IP address (e.g. 192.168.x.x or 10.x.x.x)
    /// without sending actual network packets.
    pub fn local_ip() -> String {
        if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
            if socket.connect("8.8.8.8:80").is_ok() {
                if let Ok(addr) = socket.local_addr() {
                    let ip = addr.ip().to_string();
                    if ip != "0.0.0.0" {
                        return ip;
                    }
                }
            }
        }
        "127.0.0.1".to_string()
    }

    /// Creates a new pairing session with an active pairing code, full pairing URL,
    /// SVG QR code for web UI, and ANSI text QR code for terminal output.
    pub fn create_pairing(
        &self,
        base_url: &str,
    ) -> Result<(PairingSession, String, String, String), anyhow::Error> {
        self.cleanup_expired();

        let code = generate_pairing_code();
        let now = Utc::now();
        let expires_at = now + Duration::minutes(PAIRING_EXPIRY_MINUTES);

        let session = PairingSession {
            code: code.clone(),
            created_at: now,
            expires_at,
        };

        // Construct pairing URL
        let clean_base = base_url.trim_end_matches('/');
        let pairing_url = format!("{clean_base}/phone?code={code}");

        // Generate SVG and Terminal QR code
        let (svg_qr, terminal_qr) = generate_qr(&pairing_url)?;

        let mut map = self.sessions.lock().unwrap();
        map.insert(code, session.clone());

        Ok((session, pairing_url, svg_qr, terminal_qr))
    }

    /// Validates a pairing code and pairs a new device, issuing a secure session token.
    pub fn pair_device(&self, code: &str, device_name: &str) -> Result<PairedDevice, String> {
        self.cleanup_expired();

        let clean_code = code.trim().to_uppercase();
        let session = {
            let mut map = self.sessions.lock().unwrap();
            map.remove(&clean_code)
                .ok_or_else(|| "Invalid or expired pairing code.".to_string())?
        };

        if Utc::now() > session.expires_at {
            return Err("Pairing code has expired.".to_string());
        }

        let now = Utc::now();
        let dev_id = format!("phone-{}", generate_random_hex(6));
        let token = generate_random_hex(32);
        let name = if device_name.trim().is_empty() {
            "Mobile Device".to_string()
        } else {
            device_name.trim().to_string()
        };

        let device = PairedDevice {
            id: dev_id.clone(),
            name,
            token,
            paired_at: now,
            last_seen: now,
            grants: DeviceMediaGrants::default(),
        };

        {
            let mut devs = self.devices.lock().unwrap();
            devs.insert(dev_id, device.clone());
        }

        self.save_devices();
        Ok(device)
    }

    /// Validates an incoming phone session token. Updates `last_seen` on match.
    pub fn validate_token(&self, token: &str) -> bool {
        if token.trim().is_empty() {
            return false;
        }

        let mut devs = self.devices.lock().unwrap();
        for dev in devs.values_mut() {
            if constant_time_eq_slices(dev.token.as_bytes(), token.as_bytes()) {
                dev.last_seen = Utc::now();
                return true;
            }
        }
        false
    }

    /// Validates an incoming phone session token bound to a specific `device_id` (`FR-073`).
    pub fn validate_token_for_device(&self, device_id: &str, token: &str) -> bool {
        if token.trim().is_empty() {
            return false;
        }
        let mut devs = self.devices.lock().unwrap();
        if let Some(dev) = devs.get_mut(device_id) {
            if constant_time_eq_slices(dev.token.as_bytes(), token.as_bytes()) {
                dev.last_seen = Utc::now();
                return true;
            }
        }
        false
    }

    /// Updates separate mic/cam/screen grants for a paired device (`FR-074`).
    pub fn set_media_grants(&self, device_id: &str, grants: DeviceMediaGrants) -> bool {
        let updated = {
            let mut devs = self.devices.lock().unwrap();
            if let Some(dev) = devs.get_mut(device_id) {
                dev.grants = grants;
                true
            } else {
                false
            }
        };
        if updated {
            self.save_devices();
        }
        updated
    }

    /// Checks whether `device_id` holds an explicit consent grant for `kind` (`FR-074`).
    pub fn has_media_grant(&self, device_id: &str, kind: MediaGrantKind) -> bool {
        let devs = self.devices.lock().unwrap();
        let Some(dev) = devs.get(device_id) else {
            return false;
        };
        match kind {
            MediaGrantKind::Mic => dev.grants.mic,
            MediaGrantKind::Cam => dev.grants.cam,
            MediaGrantKind::Screen => dev.grants.screen,
        }
    }

    /// Unpairs and revokes access for a specific device ID.
    pub fn unpair_device(&self, device_id: &str) -> bool {
        let removed = {
            let mut devs = self.devices.lock().unwrap();
            devs.remove(device_id).is_some()
        };
        if removed {
            self.save_devices();
        }
        removed
    }

    /// Lists all currently paired devices without exposing secrets.
    pub fn list_devices(&self) -> Vec<PairedDeviceSummary> {
        let devs = self.devices.lock().unwrap();
        let mut list: Vec<PairedDeviceSummary> = devs
            .values()
            .map(|d| PairedDeviceSummary {
                id: d.id.clone(),
                name: d.name.clone(),
                paired_at: d.paired_at,
                last_seen: d.last_seen,
                grants: d.grants,
            })
            .collect();
        list.sort_by_key(|d| std::cmp::Reverse(d.last_seen));
        list
    }

    /// Summarizes pairing and connection status.
    pub fn status(&self, base_url: &str) -> PhoneStatus {
        self.cleanup_expired();
        let devices = self.list_devices();
        let map = self.sessions.lock().unwrap();
        let active_sess = map.values().next().cloned();

        let clean_base = base_url.trim_end_matches('/');
        let (active_code, active_url) = if let Some(ref s) = active_sess {
            (
                Some(s.code.clone()),
                Some(format!("{clean_base}/phone?code={}", s.code)),
            )
        } else {
            (None, None)
        };

        PhoneStatus {
            paired_devices_count: devices.len(),
            has_active_pairing: active_sess.is_some(),
            active_pairing_code: active_code,
            active_pairing_url: active_url,
            local_ip: Self::local_ip(),
            devices,
        }
    }

    /// Removes expired pairing sessions.
    fn cleanup_expired(&self) {
        let now = Utc::now();
        let mut map = self.sessions.lock().unwrap();
        map.retain(|_, s| s.expires_at > now);
    }
}

/// Constant-time byte slice comparison to prevent timing leaks.
fn constant_time_eq_slices(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Generates a cryptographically random hex string of given byte length.
fn generate_random_hex(byte_count: usize) -> String {
    let mut bytes = vec![0u8; byte_count];
    getrandom::fill(&mut bytes).expect("OS random generator failed");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Generates an 8-character uppercase alphanumeric pairing code.
fn generate_pairing_code() -> String {
    let mut bytes = [0u8; 4];
    getrandom::fill(&mut bytes).expect("OS random generator failed");
    let val = u32::from_be_bytes(bytes);
    format!("{:08X}", val)
}

/// Generates SVG and ASCII/ANSI QR codes for a given URL string.
pub fn generate_qr(url: &str) -> Result<(String, String), anyhow::Error> {
    let code = QrCode::new(url.as_bytes())?;

    // Render SVG
    let svg_code = code.render::<svg::Color>().min_dimensions(240, 240).build();

    // Render Unicode characters for terminal
    let term_code = code
        .render::<char>()
        .quiet_zone(true)
        .module_dimensions(2, 1)
        .build();

    Ok((svg_code, term_code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_phone_pairing_flow() {
        let dir = tempdir().unwrap();
        let store_path = dir.path().join("paired_phones.json");
        let mgr = PhoneManager::new(Some(store_path.clone()));

        // Initial status
        let initial_status = mgr.status("http://127.0.0.1:7878");
        assert_eq!(initial_status.paired_devices_count, 0);
        assert!(!initial_status.has_active_pairing);

        // 1. Create pairing session
        let (sess, url, svg, term) = mgr
            .create_pairing("http://192.168.1.100:7878")
            .expect("create pairing failed");
        assert_eq!(sess.code.len(), 8);
        assert!(url.contains(&sess.code));
        assert!(svg.contains("<svg"));
        assert!(!term.is_empty());

        let status_after_create = mgr.status("http://192.168.1.100:7878");
        assert!(status_after_create.has_active_pairing);
        assert_eq!(
            status_after_create.active_pairing_code,
            Some(sess.code.clone())
        );

        // 2. Pair device with valid code
        let paired = mgr
            .pair_device(&sess.code, "Test iPhone 16")
            .expect("pair_device failed");
        assert_eq!(paired.name, "Test iPhone 16");
        assert!(paired.id.starts_with("phone-"));
        assert_eq!(paired.token.len(), 64);

        // Pairing code is consumed (one-time use)
        assert!(mgr.pair_device(&sess.code, "Another Phone").is_err());

        // 3. Token validation
        assert!(mgr.validate_token(&paired.token));
        assert!(!mgr.validate_token("invalid-token-1234"));
        assert!(!mgr.validate_token(""));

        // 4. List devices
        let list = mgr.list_devices();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, paired.id);
        assert_eq!(list[0].name, "Test iPhone 16");

        // 5. Persistence across manager reload
        let mgr_reloaded = PhoneManager::new(Some(store_path));
        assert_eq!(mgr_reloaded.list_devices().len(), 1);
        assert!(mgr_reloaded.validate_token(&paired.token));

        // 6. Unpair device
        assert!(mgr_reloaded.unpair_device(&paired.id));
        assert_eq!(mgr_reloaded.list_devices().len(), 0);
        assert!(!mgr_reloaded.validate_token(&paired.token));
    }

    #[test]
    fn test_expired_pairing_code() {
        let dir = tempdir().unwrap();
        let mgr = PhoneManager::new(Some(dir.path().join("paired.json")));

        let code = "EXPIRED1".to_string();
        let expired_session = PairingSession {
            code: code.clone(),
            created_at: Utc::now() - Duration::hours(1),
            expires_at: Utc::now() - Duration::minutes(10),
        };
        mgr.sessions
            .lock()
            .unwrap()
            .insert(code.clone(), expired_session);

        let res = mgr.pair_device(&code, "Phone");
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("expired"));
    }

    #[test]
    fn test_qr_generation() {
        let (svg, term) = generate_qr("http://192.168.1.5:7878/phone?code=ABCDEF12").unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(!term.is_empty());
    }

    #[test]
    fn test_local_ip_discovery() {
        let ip = PhoneManager::local_ip();
        assert!(!ip.is_empty());
        assert!(ip.contains('.') || ip.contains(':'));
    }

    #[test]
    fn test_device_bound_token_and_separate_media_grants() {
        let dir = tempdir().unwrap();
        let mgr = PhoneManager::new(Some(dir.path().join("paired_v3.json")));

        let (s1, _, _, _) = mgr.create_pairing("http://127.0.0.1:7878").unwrap();
        let d1 = mgr.pair_device(&s1.code, "Phone A").unwrap();
        let (s2, _, _, _) = mgr.create_pairing("http://127.0.0.1:7878").unwrap();
        let d2 = mgr.pair_device(&s2.code, "Phone B").unwrap();

        // Tokens are strictly device-bound.
        assert!(mgr.validate_token_for_device(&d1.id, &d1.token));
        assert!(!mgr.validate_token_for_device(&d2.id, &d1.token));

        // Media grants default to false and are toggled independently.
        assert!(!mgr.has_media_grant(&d1.id, MediaGrantKind::Mic));
        assert!(!mgr.has_media_grant(&d1.id, MediaGrantKind::Cam));
        assert!(!mgr.has_media_grant(&d1.id, MediaGrantKind::Screen));

        assert!(mgr.set_media_grants(
            &d1.id,
            DeviceMediaGrants {
                mic: true,
                cam: false,
                screen: true,
            }
        ));
        assert!(mgr.has_media_grant(&d1.id, MediaGrantKind::Mic));
        assert!(!mgr.has_media_grant(&d1.id, MediaGrantKind::Cam));
        assert!(mgr.has_media_grant(&d1.id, MediaGrantKind::Screen));

        // Revocation invalidates token immediately.
        assert!(mgr.unpair_device(&d1.id));
        assert!(!mgr.validate_token_for_device(&d1.id, &d1.token));
    }
}
