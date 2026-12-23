//! Device registry -- server-side Ed25519 device identity verification (D-H11).
//!
//! M3/0.2.0: device identity is public-key only. The legacy shared-secret hash
//! form was removed and fails fast at load with
//! migration guidance (see `DeviceRegistry::from_yaml`).
//!
//! Hot reload (unified-device-admin): registry internals are `RwLock<Inner>`;
//! management operations take effect at runtime with no server restart.
//! Write-back strategy: disk is the single source of truth -- `save` serializes
//! first (short critical section), then writes atomically; on failure returns
//! Err with memory unchanged.

use base64::Engine as _;
use mediaservo_common::error::CoreError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, RwLock, RwLockReadGuard};
use subtle::ConstantTimeEq;

/// Device auth failure reason (error code unified as 4010, see the auth-point comment in signaling.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceAuthError {
    /// device_id is not in the registry or tombstoned.
    Unknown,
    /// signature/key mismatch (wire message is uniform with Unknown).
    BadSecret,
}

impl DeviceAuthError {
    /// Client-facing readable message (C15: error responses must be informative).
    /// Anti-enumeration (review #1): unknown device and wrong secret must return a **byte-identical** message --
    /// distinguishing them leaks registry membership. The internal distinction (Unknown/BadSecret) is kept in the audit log only.
    /// A single error code 4010 (the signaling.rs auth-point constant) + this single message.
    pub fn message(&self) -> &'static str {
        match self {
            DeviceAuthError::Unknown | DeviceAuthError::BadSecret => {
                "device authentication failed: invalid device credentials"
            }
        }
    }
}

/// Registry management operation errors (admin API; 400/404/409 mapping in admin.rs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceRegError {
    /// device_id already exists on register.
    Duplicate,
    /// device_id does not exist on revoke/reset.
    Unknown,
    /// enroll-admitted public_key is non-compliant (not a canonical base64(32B) Ed25519 vk).
    InvalidPublicKey(String),
    /// Revoked tombstone refuses re-enrollment until restored.
    Revoked,
    /// Invalid metadata (name/note/labels/inventory).
    InvalidMetadata(String),
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct RegistryFile {
    #[serde(default = "default_schema_version")]
    schema_version: u8,
    #[serde(default)]
    devices: HashMap<String, DeviceEntry>,
}

impl Default for RegistryFile {
    fn default() -> Self {
        Self { schema_version: 1, devices: HashMap::new() }
    }
}

fn default_schema_version() -> u8 {
    1
}

/// Read-only inventory reported by the device (display/filter only; never auth input).
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Inventory {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macs: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
struct DeviceMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    labels: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inventory: Option<Inventory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_seen_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_ip: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct DeviceEntry {
    /// Parse-only detector: legacy entries fail fast at load, never serialized.
    #[serde(default, rename = "secret_hash", skip_serializing)] // gate-no-psk-allow: D1.3 legacy migration error handling
    secret_hash: Option<String>, // gate-no-psk-allow: D1.3 legacy migration error handling
    /// Public-key form: "ed25519:<base64 32B vk>".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    public_key: Option<String>,
    /// Optional display name (legacy field; mirrored into metadata).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    labels: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inventory: Option<Inventory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_seen_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_ip: Option<String>,
}

/// Registry entry (public-key device identity).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// Public-key form: vk = base64(32B Ed25519 verifying key).
    PublicKey { vk: String, name: Option<String> },
}

/// Registry internal state (wrapped in RwLock; methods all dispatch internally).
#[derive(Debug)]
struct RegistryInner {
    devices: HashMap<String, Entry>, // device_id -> PublicKey{vk,name}
    meta: HashMap<String, DeviceMeta>,
}

impl RegistryInner {
    fn new(devices: HashMap<String, Entry>) -> Self {
        Self { devices, meta: HashMap::new() }
    }

    fn status_of(&self, device_id: &str) -> &str {
        self.meta.get(device_id).and_then(|m| m.status.as_deref()).unwrap_or("approved")
    }

}

/// Device registry (loaded at startup; read hot-reload at runtime, management ops via RwLock).
/// Note: no Default impl -- dummy_hash must be randomly generated at startup (Default would give an empty string,
/// a different length from a real hash -> the unknown-device comparison path would be timing-distinguishable from known devices, reopening the side channel).
/// Note: no longer derives Clone (std RwLock is not Clone) -- sharing always goes through Arc; usage sites confirmed clone-free.
#[derive(Debug)]
pub struct DeviceRegistry {
    inner: RwLock<RegistryInner>,
}

impl DeviceRegistry {
    pub fn empty() -> Self {
        Self { inner: RwLock::new(RegistryInner::new(HashMap::new())) }
    }

    /// Load from a YAML file; a missing file is treated as an empty registry (PSK path unaffected).
    pub fn load(path: impl AsRef<Path>) -> Result<Self, CoreError> {
        let content = std::fs::read_to_string(path.as_ref()).map_err(|e| {
            CoreError::ConfigParse(format!("devices file {}: {e}", path.as_ref().display()))
        })?;
        Self::from_yaml(&content).map_err(|e| {
            CoreError::ConfigParse(format!("devices file {}: {e}", path.as_ref().display()))
        })
    }

    /// Parse from YAML text (shared by tests and load).
    pub fn from_yaml(content: &str) -> Result<Self, String> {
        let file: RegistryFile =
            serde_yaml::from_str(content).map_err(|e| format!("YAML parse error: {e}"))?;
        if file.schema_version != 1 {
            return Err(format!("unsupported schema_version {} (want 1)", file.schema_version));
        }
        let mut devices = HashMap::new();
        let mut meta = HashMap::new();
        for (id, entry) in file.devices {
            let status = entry.status.clone().unwrap_or_else(|| "approved".into());
            if !matches!(status.as_str(), "approved" | "awaiting" | "revoked") {
                return Err(format!("device {id}: invalid status {status:?}"));
            }
            if let Some(name) = &entry.name {
                validate_name(name).map_err(|e| format!("device {id}: {e}"))?;
            }
            if let Some(note) = &entry.note {
                validate_note(note).map_err(|e| format!("device {id}: {e}"))?;
            }
            validate_labels(&entry.labels).map_err(|e| format!("device {id}: {e}"))?;
            if let Some(inv) = &entry.inventory {
                validate_inventory(inv).map_err(|e| format!("device {id}: {e}"))?;
            }
            if entry.secret_hash.is_some() { // gate-no-psk-allow: D1.3 legacy migration error handling
                return Err(format!(
                    "device {id}: legacy secret_hash entries are retired in 0.2.0; migrate to public-key device identity (see admin migrate-devices / re-enroll with a pre-bound enrollment token)" // gate-no-psk-allow: D1.3 migration error message
                ));
            }
            let parsed = if let Some(pk) = entry.public_key.clone() {
                let vk = pk
                    .strip_prefix("ed25519:")
                    .ok_or_else(|| format!("device {id}: unsupported public_key scheme (want ed25519:)"))?;
                decode_vk(vk).map_err(|e| format!("device {id}: malformed public_key ({e})"))?;
                Some(Entry::PublicKey { vk: vk.to_string(), name: entry.name.clone() })
            } else if matches!(status.as_str(), "awaiting" | "revoked") {
                None
            } else {
                return Err(format!("device {id}: entry must carry public_key"));
            };
            if let Some(e) = parsed {
                devices.insert(id.clone(), e);
            }
            let name_source = entry.name_source.or_else(|| entry.name.as_ref().map(|_| "manual".into()));
            meta.insert(
                id,
                DeviceMeta {
                    name: entry.name,
                    note: entry.note,
                    labels: entry.labels,
                    name_source,
                    note_source: entry.note_source,
                    status: Some(status),
                    inventory: entry.inventory,
                    first_seen_ms: entry.first_seen_ms,
                    last_ip: entry.last_ip,
                },
            );
        }
        let mut inner = RegistryInner::new(devices);
        inner.meta = meta;
        Ok(Self { inner: RwLock::new(inner) })
    }

    /// Standard lock-poison recovery: unpoisoned read lock; on poison take the consistent value left by the writer.
    fn lock_read(&self) -> RwLockReadGuard<'_, RegistryInner> {
        self.inner.read().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_write(&self) -> std::sync::RwLockWriteGuard<'_, RegistryInner> {
        self.inner.write().unwrap_or_else(|e| e.into_inner())
    }

    pub fn len(&self) -> usize {
        self.lock_read().devices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lock_read().devices.is_empty()
    }

    /// All device_ids in the registry (for the admin list).
    pub fn device_ids(&self) -> Vec<String> {
        self.lock_read().devices.keys().cloned().collect()
    }

    /// Serialize to YAML file content (inverse of from_yaml format, stable round-trip).
    fn to_yaml(&self) -> Result<String, CoreError> {
        let inner = self.lock_read();
        let mut ids: Vec<String> = inner.devices.keys().cloned().collect();
        for id in inner.meta.keys() {
            if !inner.devices.contains_key(id) {
                ids.push(id.clone());
            }
        }
        ids.sort();
        ids.dedup();
        let mut map = HashMap::new();
        for id in ids {
            let entry = inner.devices.get(&id);
            let meta = inner.meta.get(&id).cloned().unwrap_or_default();
            let public_key = match entry {
                Some(Entry::PublicKey { vk, .. }) => Some(format!("ed25519:{vk}")),
                None => None,
            };
            map.insert(
                id,
                DeviceEntry {
                    secret_hash: None, // gate-no-psk-allow: D1.3 legacy migration error handling
                    public_key,
                    name: meta.name,
                    note: meta.note,
                    labels: meta.labels,
                    name_source: meta.name_source,
                    note_source: meta.note_source,
                    status: meta.status.or_else(|| Some("approved".into())),
                    inventory: meta.inventory,
                    first_seen_ms: meta.first_seen_ms,
                    last_ip: meta.last_ip,
                },
            );
        }
        let file = RegistryFile { schema_version: 1, devices: map };
        serde_yaml::to_string(&file)
            .map_err(|e| CoreError::ConfigParse(format!("devices serialize: {e}")))
    }

    /// Atomic write-back of devices.yaml (0600, symlink refusal; memory unchanged on failure).
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), CoreError> {
        let path = path.as_ref();
        let yaml = self.to_yaml()?;
        crate::secure_fs::secure_write(path, yaml.as_bytes()).map_err(|e| {
            CoreError::ConfigParse(format!("devices file {}: write failed: {e}", path.display()))
        })
    }

    /// Revoke a device: set revoked tombstone (keeps key metadata for restore; all auth rejects).
    pub fn revoke(&self, device_id: &str) -> Result<(), DeviceRegError> {
        let mut inner = self.lock_write();
        if !inner.devices.contains_key(device_id) && !inner.meta.contains_key(device_id) {
            return Err(DeviceRegError::Unknown);
        }
        let meta = inner.meta.entry(device_id.to_string()).or_default();
        meta.status = Some("revoked".into());
        Ok(())
    }

    /// Restore a revoked device (clears tombstone; key remains as before).
    pub fn restore(&self, device_id: &str) -> Result<(), DeviceRegError> {
        let mut inner = self.lock_write();
        let Some(meta) = inner.meta.get_mut(device_id) else {
            return Err(DeviceRegError::Unknown);
        };
        if meta.status.as_deref() != Some("revoked") {
            return Err(DeviceRegError::InvalidMetadata("device is not revoked".into()));
        }
        meta.status = Some("approved".into());
        Ok(())
    }

    /// Reset device key: clear public key, mark awaiting, same device_id; old key invalid immediately.
    pub fn reset_key(&self, device_id: &str) -> Result<(), DeviceRegError> {
        let mut inner = self.lock_write();
        let exists = inner.devices.contains_key(device_id) || inner.meta.contains_key(device_id);
        if !exists {
            return Err(DeviceRegError::Unknown);
        }
        inner.devices.remove(device_id);
        let meta = inner.meta.entry(device_id.to_string()).or_default();
        if meta.status.as_deref() == Some("revoked") {
            return Err(DeviceRegError::Revoked);
        }
        meta.status = Some("awaiting".into());
        Ok(())
    }

    /// List all devices (unified management view; no secret hashes).
    pub fn list_views(&self) -> Vec<DeviceView> {
        let inner = self.lock_read();
        let mut ids: Vec<String> = inner.devices.keys().cloned().collect();
        for id in inner.meta.keys() {
            if !inner.devices.contains_key(id) {
                ids.push(id.clone());
            }
        }
        ids.sort();
        ids.dedup();
        ids.into_iter()
            .map(|id| {
                let meta = inner.meta.get(&id).cloned().unwrap_or_default();
                let public_key = match inner.devices.get(&id) {
                    Some(Entry::PublicKey { vk, .. }) => Some(format!("ed25519:{vk}")),
                    _ => None,
                };
                DeviceView {
                    device_id: id,
                    public_key,
                    status: meta.status.unwrap_or_else(|| "approved".into()),
                    name: meta.name,
                    note: meta.note,
                    labels: meta.labels,
                    name_source: meta.name_source,
                    note_source: meta.note_source,
                    inventory: meta.inventory,
                    first_seen_ms: meta.first_seen_ms,
                    last_ip: meta.last_ip,
                }
            })
            .collect()
    }

    pub fn meta_of(&self, device_id: &str) -> Option<DeviceMeta> {
        self.lock_read().meta.get(device_id).cloned()
    }

    pub fn status_of(&self, device_id: &str) -> String {
        self.lock_read().status_of(device_id).to_string()
    }

    /// Update editable metadata (name/note/labels/inventory); labels replace atomically.
    pub fn update_metadata(
        &self,
        device_id: &str,
        name: Option<Option<&str>>,
        note: Option<Option<&str>>,
        labels: Option<&BTreeMap<String, String>>,
        inventory: Option<Option<&Inventory>>,
    ) -> Result<(), DeviceRegError> {
        if let Some(Some(n)) = name {
            validate_name(n).map_err(DeviceRegError::InvalidMetadata)?;
        }
        if let Some(Some(n)) = note {
            validate_note(n).map_err(DeviceRegError::InvalidMetadata)?;
        }
        if let Some(l) = labels {
            validate_labels(l).map_err(DeviceRegError::InvalidMetadata)?;
        }
        if let Some(Some(inv)) = inventory {
            validate_inventory(inv).map_err(DeviceRegError::InvalidMetadata)?;
        }
        let mut inner = self.lock_write();
        if !inner.devices.contains_key(device_id) && !inner.meta.contains_key(device_id) {
            return Err(DeviceRegError::Unknown);
        }
        let meta = inner.meta.entry(device_id.to_string()).or_default();
        if let Some(n) = name {
            meta.name = n.map(str::to_string);
            meta.name_source = n.map(|_| "manual".to_string());
        }
        if let Some(n) = note {
            meta.note = n.map(str::to_string);
            meta.note_source = n.map(|_| "manual".to_string());
        }
        if let Some(l) = labels {
            meta.labels = l.clone();
        }
        if let Some(inv) = inventory {
            meta.inventory = inv.cloned();
        }
        let updated_name = meta.name.clone();
        if let Some(Entry::PublicKey { name: entry_name, .. }) = inner.devices.get_mut(device_id) {
            *entry_name = updated_name;
        }
        Ok(())
    }

    /// Record self-reported metadata without overwriting manual values (priority manual > device > hostname).
    pub fn apply_reported(
        &self,
        device_id: &str,
        name: Option<&str>,
        note: Option<&str>,
        inventory: Option<&Inventory>,
        ip: Option<&str>,
    ) -> Result<(), DeviceRegError> {
        if let Some(n) = name {
            validate_name(n).map_err(DeviceRegError::InvalidMetadata)?;
        }
        if let Some(n) = note {
            validate_note(n).map_err(DeviceRegError::InvalidMetadata)?;
        }
        if let Some(inv) = inventory {
            validate_inventory(inv).map_err(DeviceRegError::InvalidMetadata)?;
        }
        let mut inner = self.lock_write();
        let meta = inner.meta.entry(device_id.to_string()).or_default();
        if meta.first_seen_ms.is_none() {
            meta.first_seen_ms = Some(now_ms());
        }
        if let Some(ip) = ip {
            meta.last_ip = Some(ip.to_string());
        }
        if let Some(n) = name
            && matches!(meta.name_source.as_deref(), None | Some("device") | Some("hostname"))
        {
            meta.name = Some(n.to_string());
            meta.name_source = Some("device".into());
        }
        if let Some(n) = note
            && matches!(meta.note_source.as_deref(), None | Some("device"))
        {
            meta.note = Some(n.to_string());
            meta.note_source = Some("device".into());
        }
        if let Some(inv) = inventory {
            meta.inventory = Some(inv.clone());
        }
        let updated_name = meta.name.clone();
        if let Some(Entry::PublicKey { name: entry_name, .. }) = inner.devices.get_mut(device_id) {
            *entry_name = updated_name;
        }
        Ok(())
    }

    // -- device-enroll: public-key admission surface (design S5.1) ---------------------------------

    /// Entry lookup (signaling state-machine form dispatch / admin assertions).
    pub fn entry_of(&self, device_id: &str) -> Option<Entry> {
        self.lock_read().devices.get(device_id).cloned()
    }

    /// Device auth v2 verification (domain separator + length-prefixed server_audience).
    pub fn verify_pubkey_v2(
        &self,
        device_id: &str,
        nonce_b64: &str,
        room_id: &str,
        server_audience: &str,
        sig_b64: &str,
    ) -> Result<(), DeviceAuthError> {
        if matches!(self.status_of(device_id).as_str(), "revoked" | "awaiting") {
            return Err(DeviceAuthError::Unknown);
        }
        let vk = match self.entry_of(device_id) {
            Some(Entry::PublicKey { vk, .. }) => vk,
            None => return Err(DeviceAuthError::Unknown),
        };
        verify_signature_v2(&vk, nonce_b64, device_id, room_id, server_audience, sig_b64)
    }

    /// Admit after verify passes (enroll_auto = shared entry for manual admin approve and auto mode): enters an
    /// entry in the registry public-key form (name optional). Persisting is done by the caller's save (same Arc = C33 hot-effect chain).
    /// vk comes from the wire -> boundary validation (canonical base64 32B key).
    pub fn enroll_auto(
        &self,
        device_id: &str,
        vk_b64: &str,
        name: Option<&str>,
    ) -> Result<(), DeviceRegError> {
        decode_vk(vk_b64).map_err(|e| {
            DeviceRegError::InvalidPublicKey(format!("public_key not canonical: {e}"))
        })?;
        if let Some(n) = name {
            validate_name(n).map_err(DeviceRegError::InvalidMetadata)?;
        }
        let mut inner = self.lock_write();
        if inner.status_of(device_id) == "revoked" {
            return Err(DeviceRegError::Revoked);
        }
        let awaiting = inner.status_of(device_id) == "awaiting";
        if inner.devices.contains_key(device_id) && !awaiting {
            return Err(DeviceRegError::Duplicate);
        }
        let meta_name = inner.meta.get(device_id).and_then(|m| m.name.clone());
        let final_name = name.map(str::to_string).or(meta_name);
        inner.devices.insert(
            device_id.to_string(),
            Entry::PublicKey { vk: vk_b64.to_string(), name: final_name.clone() },
        );
        let meta = inner.meta.entry(device_id.to_string()).or_default();
        meta.status = Some("approved".into());
        if final_name.is_some() && meta.name.is_none() {
            meta.name = final_name;
            meta.name_source = Some("manual".into());
        }
        Ok(())
    }
}

/// sha256(id + ":" + secret), hex encoded, `sha256:` prefix (device_id / key_id acts as the salt).
/// Shared by the API-key registry hashing path (G2 storage decision, see the module header).
pub fn hash_secret(device_id: &str, secret: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(device_id.as_bytes());
    hasher.update(b":");
    hasher.update(secret.as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256:{hex}")
}


/// base64 -> 32B Ed25519 vk decode validation (wire input boundary; design S3: base64 standard, no newlines).
fn decode_vk(vk_b64: &str) -> Result<[u8; 32], &'static str> {
    let raw =
        base64::engine::general_purpose::STANDARD.decode(vk_b64).map_err(|_| "not valid base64")?;
    let arr: [u8; 32] = raw.as_slice().try_into().map_err(|_| "decoded length != 32 bytes")?;
    ed25519_dalek::VerifyingKey::from_bytes(&arr).map_err(|_| "invalid ed25519 public key")?;
    Ok(arr)
}

/// Unified device list view (admin API; never exposes secret hashes).
#[derive(Debug, Clone, Serialize)]
pub struct DeviceView {
    pub device_id: String,
    pub public_key: Option<String>,
    pub status: String,
    pub name: Option<String>,
    pub note: Option<String>,
    pub labels: BTreeMap<String, String>,
    pub name_source: Option<String>,
    pub note_source: Option<String>,
    pub inventory: Option<Inventory>,
    pub first_seen_ms: Option<u64>,
    pub last_ip: Option<String>,
}

fn validate_name(name: &str) -> Result<(), String> {
    let n = name.chars().count();
    if !(1..=32).contains(&n) || name.chars().any(char::is_control) {
        return Err("name must be 1-32 chars without control characters".into());
    }
    Ok(())
}

fn validate_note(note: &str) -> Result<(), String> {
    if note.chars().count() > 500 || note.chars().any(char::is_control) {
        return Err("note must be 0-500 chars without control characters".into());
    }
    Ok(())
}

fn validate_labels(labels: &BTreeMap<String, String>) -> Result<(), String> {
    if labels.len() > 16 {
        return Err("labels: at most 16 entries".into());
    }
    let mut total = 0usize;
    for (k, v) in labels {
        if k.is_empty()
            || k.len() > 32
            || !k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_' || c == '-')
        {
            return Err("labels: keys must be 1-32 chars [a-z0-9._-]".into());
        }
        if v.len() > 64 || v.chars().any(char::is_control) {
            return Err("labels: values <=64 chars without control chars".into());
        }
        total += k.len() + v.len();
    }
    if total > 1024 {
        return Err("labels: total size must be <=1024 bytes".into());
    }
    Ok(())
}

fn validate_inventory(inv: &Inventory) -> Result<(), String> {
    for (label, s) in [("serial", &inv.serial), ("model", &inv.model), ("os", &inv.os)] {
        if let Some(v) = s
            && (v.len() > 128 || v.chars().any(char::is_control))
        {
            return Err(format!("inventory.{label}: <=128 chars without control chars"));
        }
    }
    if inv.macs.len() > 16 || inv.macs.iter().any(|m| m.is_empty() || m.len() > 32 || m.chars().any(char::is_control)) {
        return Err("inventory.macs: at most 16 entries, each <=32 chars".into());
    }
    Ok(())
}

/// Device auth v2 payload: ms-device-auth-v2\0 ‖ nonce(32B) ‖ u16be(len(device_id)) ‖ device_id
/// ‖ u16be(len(room_id)) ‖ room_id ‖ u16be(len(server_audience)) ‖ server_audience.
pub fn device_auth_v2_payload(
    nonce: &[u8],
    device_id: &str,
    room_id: &str,
    server_audience: &str,
) -> Vec<u8> {
    let mut msg = Vec::with_capacity(64 + device_id.len() + room_id.len() + server_audience.len());
    msg.extend_from_slice(b"ms-device-auth-v2\0");
    msg.extend_from_slice(nonce);
    for part in [device_id, room_id, server_audience] {
        let len = part.len().min(u16::MAX as usize) as u16;
        msg.extend_from_slice(&len.to_be_bytes());
        msg.extend_from_slice(&part.as_bytes()[..len as usize]);
    }
    msg
}

pub fn verify_signature_v2(
    vk_b64: &str,
    nonce_b64: &str,
    device_id: &str,
    room_id: &str,
    server_audience: &str,
    sig_b64: &str,
) -> Result<(), DeviceAuthError> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let vk_arr = decode_vk(vk_b64).map_err(|_| DeviceAuthError::BadSecret)?;
    let vk = ed25519_dalek::VerifyingKey::from_bytes(&vk_arr).map_err(|_| DeviceAuthError::BadSecret)?;
    let nonce = b64.decode(nonce_b64).map_err(|_| DeviceAuthError::BadSecret)?;
    if nonce.len() != 32 {
        return Err(DeviceAuthError::BadSecret);
    }
    let sig_bytes = b64.decode(sig_b64).map_err(|_| DeviceAuthError::BadSecret)?;
    let sig_arr: [u8; 64] = sig_bytes.as_slice().try_into().map_err(|_| DeviceAuthError::BadSecret)?;
    let msg = device_auth_v2_payload(&nonce, device_id, room_id, server_audience);
    vk.verify_strict(&msg, &ed25519_dalek::Signature::from_bytes(&sig_arr))
        .map_err(|_| DeviceAuthError::BadSecret)
}

/// Pending entry (design S5.1; D-E5 memory-only, not persisted -- cleared on restart, devices re-report naturally on reconnect).
#[derive(Debug, Clone)]
pub struct PendingEntry {
    pub vk: String,
    /// First-seen time (unix ms).
    pub first_seen_ms: u64,
    /// Whether verification has passed (currently the only write point is after verify succeeds -> always true; the field keeps a pending semantic surface).
    pub verified: bool,
    pub name: Option<String>,
    pub note: Option<String>,
    pub inventory: Option<Inventory>,
    pub ip: Option<String>,
}

/// Manual-mode pending table: the wait queue while an unknown pubkey has passed verification but no admin approve yet.
/// Same device_id reporting a new vk -> overwrite + WARN (design S5.1).
#[derive(Debug, Default, Clone)]
pub struct PendingTable {
    inner: Arc<dashmap::DashMap<String, PendingEntry>>,
}

impl PendingTable {
    /// Register/overwrite (verified is decided by the caller -- currently the only call site passes true after verify succeeds).
    pub fn insert(&self, device_id: &str, vk: &str, verified: bool) {
        self.insert_full(device_id, vk, verified, None, None, None, None);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_full(
        &self,
        device_id: &str,
        vk: &str,
        verified: bool,
        name: Option<&str>,
        note: Option<&str>,
        inventory: Option<&Inventory>,
        ip: Option<&str>,
    ) {
        let entry = PendingEntry {
            vk: vk.to_string(),
            first_seen_ms: now_ms(),
            verified,
            name: name.map(str::to_string),
            note: note.map(str::to_string),
            inventory: inventory.cloned(),
            ip: ip.map(str::to_string),
        };
        let prev = self.inner.insert(device_id.to_string(), entry);
        if let Some(prev) = prev
            && prev.vk != vk
        {
            tracing::warn!(
                "pending device {device_id} re-reported with a new key (overwrite): {} -> {}",
                prev.vk,
                vk
            );
        }
    }

    pub fn get(&self, device_id: &str) -> Option<PendingEntry> {
        self.inner.get(device_id).map(|e| e.clone())
    }

    pub fn remove(&self, device_id: &str) -> Option<PendingEntry> {
        self.inner.remove(device_id).map(|(_, v)| v)
    }

    /// All pending entries (admin list; stably sorted by device_id).
    pub fn list(&self) -> Vec<(String, PendingEntry)> {
        let mut out: Vec<(String, PendingEntry)> =
            self.inner.iter().map(|e| (e.key().clone(), e.value().clone())).collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.len() == 0
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VK_B64: &str = "A6EHv/POEL4dcN0Y50vAmWfk1jCbpQ1fHdyGZBJVMbg=";

    fn pub_yaml(id: &str) -> String {
        format!("devices:\n  {id}:\n    public_key: \"ed25519:{VK_B64}\"\n    name: \"unit-dev\"\n")
    }

    #[test]
    fn legacy_secret_hash_fails_fast_with_migration_guidance() { // gate-no-psk-allow: D1.3 fail-fast test
        let yaml = format!("devices:\n  ms-old:\n    secret_hash: \"sha256:{}\"\n", "a".repeat(64)); // gate-no-psk-allow: D1.3 fail-fast test
        let err = DeviceRegistry::from_yaml(&yaml).unwrap_err();
        assert!(err.contains("secret_hash") && err.contains("retired"), "{err}"); // gate-no-psk-allow: D1.3 fail-fast test
        assert!(err.contains("migrate") || err.contains("enrollment"), "{err}");
    }

    #[test]
    fn public_key_entry_roundtrips_without_secret_fields() {
        let reg = DeviceRegistry::from_yaml(&pub_yaml("ms-pub")).unwrap();
        assert_eq!(reg.len(), 1);
        let yaml = reg.to_yaml().unwrap();
        assert!(yaml.contains("public_key:") && yaml.contains("ed25519:"));
        assert!(!yaml.contains("secret_hash")); // gate-no-psk-allow: D1.3 fail-fast test
        let reloaded = DeviceRegistry::from_yaml(&yaml).unwrap();
        assert_eq!(
            reloaded.entry_of("ms-pub"),
            Some(Entry::PublicKey { vk: VK_B64.into(), name: Some("unit-dev".into()) })
        );
    }

    #[test]
    fn malformed_public_key_and_missing_credential_rejected() {
        let bad = "devices:\n  ms-x:\n    public_key: \"rsa:abc\"\n";
        assert!(DeviceRegistry::from_yaml(bad).unwrap_err().contains("ed25519"));
        let empty = "devices:\n  ms-x:\n    name: \"no-key\"\n";
        assert!(DeviceRegistry::from_yaml(empty).unwrap_err().contains("public_key"));
    }

    #[test]
    fn awaiting_and_revoked_without_key_are_valid_tombstones() {
        let yaml = "devices:\n  ms-aw:\n    status: awaiting\n  ms-rev:\n    status: revoked\n";
        let reg = DeviceRegistry::from_yaml(yaml).unwrap();
        assert_eq!(reg.status_of("ms-aw"), "awaiting");
        assert_eq!(reg.status_of("ms-rev"), "revoked");
        assert_eq!(reg.entry_of("ms-aw"), None);
    }

    #[test]
    fn metadata_validation_and_sources() {
        let reg = DeviceRegistry::empty();
        reg.enroll_auto("ms-d1", VK_B64, None).unwrap();
        reg.apply_reported("ms-d1", Some("reported"), Some("note"), None, Some("10.0.0.2")).unwrap();
        let v = &reg.list_views()[0];
        assert_eq!(v.name.as_deref(), Some("reported"));
        assert_eq!(v.name_source.as_deref(), Some("device"));
        reg.update_metadata("ms-d1", Some(Some("manual")), None, None, None).unwrap();
        reg.apply_reported("ms-d1", Some("reported-2"), None, None, None).unwrap();
        let v = &reg.list_views()[0];
        assert_eq!(v.name.as_deref(), Some("manual"), "manual wins over device report");
        assert_eq!(v.name_source.as_deref(), Some("manual"));
        assert!(reg.update_metadata("ms-d1", Some(Some("")), None, None, None).is_err());
        assert!(reg.update_metadata("ms-d1", Some(Some("bad\u{0007}")), None, None, None).is_err());
        let labels: BTreeMap<String, String> =
            [("zone".to_string(), "rack-a".to_string())].into_iter().collect();
        reg.update_metadata("ms-d1", None, Some(Some("front")), Some(&labels), None).unwrap();
        assert_eq!(reg.list_views()[0].labels.get("zone").map(String::as_str), Some("rack-a"));
    }

    #[test]
    fn revoke_restore_reset_key_state_machine() {
        let reg = DeviceRegistry::from_yaml(&pub_yaml("ms-d2")).unwrap();
        assert!(reg.enroll_auto("ms-d2", VK_B64, None) == Err(DeviceRegError::Duplicate));
        reg.revoke("ms-d2").unwrap();
        assert_eq!(reg.status_of("ms-d2"), "revoked");
        assert_eq!(reg.enroll_auto("ms-d2", VK_B64, None), Err(DeviceRegError::Revoked));
        assert_eq!(reg.reset_key("ms-d2"), Err(DeviceRegError::Revoked));
        reg.restore("ms-d2").unwrap();
        assert_eq!(reg.status_of("ms-d2"), "approved");
        reg.reset_key("ms-d2").unwrap();
        assert_eq!(reg.status_of("ms-d2"), "awaiting");
        assert_eq!(reg.entry_of("ms-d2"), None, "old key cleared immediately");
        reg.enroll_auto("ms-d2", VK_B64, Some("renamed")).unwrap();
        assert_eq!(reg.status_of("ms-d2"), "approved");
        assert_eq!(reg.entry_of("ms-d2").unwrap(), Entry::PublicKey { vk: VK_B64.into(), name: Some("renamed".into()) });
    }

    #[test]
    fn v2_signature_verify_ok_and_wrong_audience_rejected() {
        use ed25519_dalek::{Signer, SigningKey};
        let seed = [4u8; 32];
        let sk = SigningKey::from_bytes(&seed);
        let vk = base64::engine::general_purpose::STANDARD.encode(sk.verifying_key().to_bytes());
        let nonce = [7u8; 32];
        let msg = device_auth_v2_payload(&nonce, "ms-d3", "vehicle_cam0", "server-a");
        let sig = base64::engine::general_purpose::STANDARD.encode(sk.sign(&msg).to_bytes());
        let nonce_b64 = base64::engine::general_purpose::STANDARD.encode(nonce);
        let reg = DeviceRegistry::empty();
        reg.enroll_auto("ms-d3", &vk, None).unwrap();
        assert_eq!(reg.verify_pubkey_v2("ms-d3", &nonce_b64, "vehicle_cam0", "server-a", &sig), Ok(()));
        assert_eq!(
            reg.verify_pubkey_v2("ms-d3", &nonce_b64, "vehicle_cam0", "server-b", &sig),
            Err(DeviceAuthError::BadSecret),
            "cross-audience replay rejected"
        );
        assert_eq!(
            reg.verify_pubkey_v2("ms-d3", &nonce_b64, "vehicle_cam1", "server-a", &sig),
            Err(DeviceAuthError::BadSecret)
        );
        assert_eq!(
            reg.verify_pubkey_v2("ms-unknown", &nonce_b64, "vehicle_cam0", "server-a", &sig),
            Err(DeviceAuthError::Unknown)
        );
        reg.revoke("ms-d3").unwrap();
        assert_eq!(
            reg.verify_pubkey_v2("ms-d3", &nonce_b64, "vehicle_cam0", "server-a", &sig),
            Err(DeviceAuthError::Unknown)
        );
    }

    #[test]
    fn wire_error_messages_identical_and_informative() {
        assert_eq!(DeviceAuthError::Unknown.message(), DeviceAuthError::BadSecret.message());
        assert!(DeviceAuthError::Unknown.message().contains("device authentication failed"));
    }

    #[test]
    fn pending_table_insert_get_remove() {
        let t = PendingTable::default();
        t.insert_full("ms-p", VK_B64, true, Some("n"), Some("note"), None, Some("10.0.0.9"));
        let e = t.get("ms-p").unwrap();
        assert_eq!(e.vk, VK_B64);
        assert_eq!(e.ip.as_deref(), Some("10.0.0.9"));
        assert_eq!(t.list().len(), 1);
        assert!(t.remove("ms-p").is_some());
        assert!(t.get("ms-p").is_none());
    }
}
