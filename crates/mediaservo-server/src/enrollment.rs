//! Device enrollment tokens (M2; F8/F17, AU-D11).
//!
//! Token format: `<prefix>.<secret>` where prefix is 8 base64url chars and secret is
//! 32 CSPRNG bytes base64url. Only SHA-256(prefix:secret) is stored. Consumption is
//! checked and applied atomically under the registry write lock; a failed/timeout/
//! concurrent-losing enrollment never burns a token.

use mediaservo_common::error::CoreError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{RwLock, RwLockReadGuard};
use subtle::ConstantTimeEq;

pub const DEFAULT_TTL_SECS: u64 = 24 * 3600;
pub const PREBOUND_TTL_SECS: u64 = 7 * 24 * 3600;
pub const MIN_TTL_SECS: u64 = 3600;
pub const MAX_TTL_SECS: u64 = 7 * 24 * 3600;
pub const MAX_BATCH: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnrollmentError {
    Invalid(String),
    Duplicate,
    NotFound,
    TokenInvalid,
    TokenUsed,
    TokenExpired,
    TokenRevoked,
    BoundDeviceMismatch,
}

impl EnrollmentError {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "invalid enrollment token request",
            Self::Duplicate => "enrollment token prefix collision",
            Self::NotFound => "enrollment token not found",
            Self::TokenInvalid => "enrollment token invalid",
            Self::TokenUsed => "enrollment token already used",
            Self::TokenExpired => "enrollment token expired",
            Self::TokenRevoked => "enrollment token revoked",
            Self::BoundDeviceMismatch => "enrollment token bound to another device",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RecordFile {
    prefix: String,
    secret_hash: String,
    created_at: u64,
    expires_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bound_device_id: Option<String>,
    status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    used_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    used_by_device_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrollmentView {
    pub prefix: String,
    pub created_at: u64,
    pub expires_at: u64,
    pub bound_device_id: Option<String>,
    pub status: String,
    pub used_at: Option<u64>,
    pub used_by_device_id: Option<String>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IssuedToken {
    pub prefix: String,
    /// One-time plaintext token; never stored or logged.
    pub token: String,
    pub expires_at: u64,
    pub bound_device_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct EnrollmentFile {
    #[serde(default = "default_schema_version")]
    schema_version: u8,
    #[serde(default)]
    tokens: HashMap<String, RecordFile>,
}

impl Default for EnrollmentFile {
    fn default() -> Self {
        Self { schema_version: 1, tokens: HashMap::new() }
    }
}

fn default_schema_version() -> u8 {
    1
}

pub struct EnrollmentRegistry {
    inner: RwLock<EnrollmentFile>,
}

impl std::fmt::Debug for EnrollmentRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnrollmentRegistry").field("tokens", &self.len()).finish()
    }
}

impl EnrollmentRegistry {
    pub fn empty() -> Self {
        Self { inner: RwLock::new(EnrollmentFile::default()) }
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, CoreError> {
        let text = std::fs::read_to_string(path.as_ref())
            .map_err(|e| CoreError::ConfigParse(format!("enrollment file: {e}")))?;
        Self::from_yaml(&text)
            .map_err(|e| CoreError::ConfigParse(format!("enrollment file: {e}")))
    }

    pub fn from_yaml(text: &str) -> Result<Self, String> {
        let file: EnrollmentFile =
            serde_yaml::from_str(text).map_err(|e| format!("enrollment YAML: {e}"))?;
        if file.schema_version != 1 {
            return Err(format!("unsupported schema_version {} (want 1)", file.schema_version));
        }
        let mut reg = Self::empty();
        reg.inner = RwLock::new(file);
        Ok(reg)
    }

    fn lock_read(&self) -> RwLockReadGuard<'_, EnrollmentFile> {
        self.inner.read().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_write(&self) -> std::sync::RwLockWriteGuard<'_, EnrollmentFile> {
        self.inner.write().unwrap_or_else(|e| e.into_inner())
    }

    pub fn len(&self) -> usize {
        self.lock_read().tokens.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn to_yaml(&self) -> Result<String, CoreError> {
        let file = self.lock_read();
        serde_yaml::to_string(&*file)
            .map_err(|e| CoreError::ConfigParse(format!("enrollment serialize: {e}")))
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), CoreError> {
        let path = path.as_ref();
        let yaml = self.to_yaml()?;
        crate::secure_fs::secure_write(path, yaml.as_bytes()).map_err(|e| {
            CoreError::ConfigParse(format!("enrollment file {}: write failed: {e}", path.display()))
        })
    }

    fn validate_bound_device(device_id: Option<&str>) -> Result<(), EnrollmentError> {
        if let Some(id) = device_id
            && (id.is_empty()
                || id.len() > 64
                || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        {
            return Err(EnrollmentError::Invalid(
                "bound_device_id: 1-64 chars [A-Za-z0-9-_]".into(),
            ));
        }
        Ok(())
    }

    pub fn issue(
        &self,
        count: usize,
        ttl_secs: u64,
        bound_device_id: Option<&str>,
        label: Option<&str>,
    ) -> Result<Vec<IssuedToken>, EnrollmentError> {
        if !(1..=MAX_BATCH).contains(&count) {
            return Err(EnrollmentError::Invalid(format!("count must be 1-{MAX_BATCH}")));
        }
        if !(MIN_TTL_SECS..=MAX_TTL_SECS).contains(&ttl_secs) {
            return Err(EnrollmentError::Invalid("ttl must be 3600-604800 seconds".into()));
        }
        Self::validate_bound_device(bound_device_id)?;
        if let Some(l) = label
            && (l.len() > 100 || l.chars().any(char::is_control))
        {
            return Err(EnrollmentError::Invalid("label must be <=100 chars, no control chars".into()));
        }
        let now = crate::session::now_secs();
        let mut out = Vec::with_capacity(count);
        let mut file = self.lock_write();
        while out.len() < count {
            let prefix = crate::session::random_b64(6);
            if file.tokens.contains_key(&prefix) {
                continue;
            }
            let secret = crate::session::random_b64(32);
            let token = format!("{prefix}.{secret}");
            let hash = hash_token(&prefix, &secret);
            let rec = RecordFile {
                prefix: prefix.clone(),
                secret_hash: hash,
                created_at: now,
                expires_at: now + ttl_secs,
                bound_device_id: bound_device_id.map(str::to_string),
                status: "unused".into(),
                used_at: None,
                used_by_device_id: None,
                label: label.map(str::to_string),
            };
            file.tokens.insert(prefix.clone(), rec);
            out.push(IssuedToken {
                prefix,
                token,
                expires_at: now + ttl_secs,
                bound_device_id: bound_device_id.map(str::to_string),
            });
        }
        Ok(out)
    }

    fn parse_token(token: &str) -> Result<(&str, &str), EnrollmentError> {
        let (prefix, secret) = token.split_once('.').ok_or(EnrollmentError::TokenInvalid)?;
        if prefix.is_empty()
            || prefix.len() > 32
            || secret.is_empty()
            || secret.len() > 128
            || !prefix.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || !secret.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(EnrollmentError::TokenInvalid);
        }
        Ok((prefix, secret))
    }

    fn check_record(
        rec: &RecordFile,
        secret: &str,
        device_id: &str,
        now: u64,
    ) -> Result<(), EnrollmentError> {
        let want = hash_token(&rec.prefix, secret);
        if !bool::from(rec.secret_hash.as_bytes().ct_eq(want.as_bytes())) {
            return Err(EnrollmentError::TokenInvalid);
        }
        match rec.status.as_str() {
            "unused" => {}
            "used" => return Err(EnrollmentError::TokenUsed),
            "revoked" => return Err(EnrollmentError::TokenRevoked),
            "expired" => return Err(EnrollmentError::TokenExpired),
            _ => return Err(EnrollmentError::TokenInvalid),
        }
        if rec.expires_at <= now {
            return Err(EnrollmentError::TokenExpired);
        }
        if let Some(bound) = &rec.bound_device_id
            && bound != device_id
        {
            return Err(EnrollmentError::BoundDeviceMismatch);
        }
        Ok(())
    }

    /// Read-only precheck (does not consume/burn the token).
    pub fn precheck(&self, token: &str, device_id: &str) -> Result<(), EnrollmentError> {
        let (prefix, secret) = Self::parse_token(token)?;
        let now = crate::session::now_secs();
        let file = self.lock_read();
        let rec = file.tokens.get(prefix).ok_or(EnrollmentError::TokenInvalid)?;
        Self::check_record(rec, secret, device_id, now)
    }

    /// Recheck + atomic consume under the write lock; the caller adds the device under
    /// the same lock (the signaling path calls this immediately before enroll commit).
    pub fn consume(&self, token: &str, device_id: &str) -> Result<(), EnrollmentError> {
        match self.consume_with(token, device_id, || Ok::<(), ()>(())) {
            Ok(()) => Ok(()),
            Err(Ok(e)) => Err(e),
            Err(Err(())) => Ok(()),
        }
    }

    /// Recheck under the token write lock, run the commit closure, and only mark the
    /// token used when the closure succeeds (atomic enrollment, no partial burn).
    pub fn consume_with<F, E>(
        &self,
        token: &str,
        device_id: &str,
        commit: F,
    ) -> Result<(), Result<EnrollmentError, E>>
    where
        F: FnOnce() -> Result<(), E>,
    {
        let (prefix, secret) = match Self::parse_token(token) {
            Ok(v) => v,
            Err(e) => return Err(Ok(e)),
        };
        let now = crate::session::now_secs();
        let mut file = self.lock_write();
        let rec = match file.tokens.get(prefix).ok_or(EnrollmentError::TokenInvalid) {
            Ok(r) => r,
            Err(e) => return Err(Ok(e)),
        };
        if let Err(e) = Self::check_record(rec, secret, device_id, now) {
            return Err(Ok(e));
        }
        if let Err(e) = commit() {
            return Err(Err(e));
        }
        let rec = file.tokens.get_mut(prefix).expect("checked above");
        rec.status = "used".into();
        rec.used_at = Some(now);
        rec.used_by_device_id = Some(device_id.to_string());
        Ok(())
    }

    pub fn revoke(&self, prefix: &str) -> Result<(), EnrollmentError> {
        let mut file = self.lock_write();
        let rec = file.tokens.get_mut(prefix).ok_or(EnrollmentError::NotFound)?;
        if rec.status == "used" {
            return Err(EnrollmentError::TokenUsed);
        }
        rec.status = "revoked".into();
        Ok(())
    }

    /// Device revocation makes all unused pre-bound tokens for that device unusable.
    pub fn revoke_for_device(&self, device_id: &str) -> usize {
        let mut file = self.lock_write();
        let mut n = 0;
        for rec in file.tokens.values_mut() {
            if rec.bound_device_id.as_deref() == Some(device_id)
                && rec.status == "unused"
            {
                rec.status = "revoked".into();
                n += 1;
            }
        }
        n
    }

    pub fn expire(&self) -> usize {
        let now = crate::session::now_secs();
        let mut file = self.lock_write();
        let mut n = 0;
        for rec in file.tokens.values_mut() {
            if rec.status == "unused" && rec.expires_at <= now {
                rec.status = "expired".into();
                n += 1;
            }
        }
        n
    }

    pub fn list(&self) -> Vec<EnrollmentView> {
        let now = crate::session::now_secs();
        let file = self.lock_read();
        let mut out: Vec<EnrollmentView> = file
            .tokens
            .values()
            .map(|r| EnrollmentView {
                prefix: r.prefix.clone(),
                created_at: r.created_at,
                expires_at: r.expires_at,
                bound_device_id: r.bound_device_id.clone(),
                status: if r.status == "unused" && r.expires_at <= now {
                    "expired".into()
                } else {
                    r.status.clone()
                },
                used_at: r.used_at,
                used_by_device_id: r.used_by_device_id.clone(),
                label: r.label.clone(),
            })
            .collect();
        out.sort_by(|a, b| a.prefix.cmp(&b.prefix));
        out
    }

    /// CSV for one-time issued tokens (formula injection escaped; quotes doubled).
    pub fn issued_csv(issued: &[IssuedToken]) -> String {
        let mut out = String::from("prefix,token,expires_at,bound_device_id\n");
        for t in issued {
            out.push_str(&format!(
                "{},{},{},{}\n",
                csv_escape(&t.prefix),
                csv_escape(&t.token),
                t.expires_at,
                csv_escape(t.bound_device_id.as_deref().unwrap_or(""))
            ));
        }
        out
    }
}

fn hash_token(prefix: &str, secret: &str) -> String {
    let mut h = Sha256::new();
    h.update(prefix.as_bytes());
    h.update(b":");
    h.update(secret.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn csv_escape(s: &str) -> String {
    let mut v = s.replace('\r', "").replace('\n', "");
    if v.starts_with(['=', '+', '-', '@', '\t']) {
        v = format!("'{v}");
    }
    format!("\"{}\"", v.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_bounds_consume_once_and_failed_attempt_does_not_burn() {
        let reg = EnrollmentRegistry::empty();
        assert!(reg.issue(0, DEFAULT_TTL_SECS, None, None).is_err());
        assert!(reg.issue(51, DEFAULT_TTL_SECS, None, None).is_err());
        assert!(reg.issue(1, 100, None, None).is_err());
        let issued = reg.issue(2, 3600, Some("ms-dev1"), None).unwrap();
        let t = &issued[0].token;
        assert!(reg.precheck(t, "ms-dev2").is_err(), "wrong bound device rejected");
        assert!(reg.precheck(t, "ms-dev1").is_ok(), "precheck does not burn");
        assert!(reg.precheck(t, "ms-dev1").is_ok());
        reg.consume(t, "ms-dev1").unwrap();
        assert_eq!(reg.consume(t, "ms-dev1"), Err(EnrollmentError::TokenUsed));
        let list = reg.list();
        assert_eq!(list.iter().find(|v| v.prefix == issued[0].prefix).unwrap().status, "used");
        assert_eq!(list.iter().find(|v| v.prefix == issued[1].prefix).unwrap().status, "unused");
    }

    #[test]
    fn revoke_device_invalidates_unused_prebound_tokens() {
        let reg = EnrollmentRegistry::empty();
        let issued = reg.issue(1, 3600, Some("ms-dev1"), None).unwrap();
        assert_eq!(reg.revoke_for_device("ms-dev1"), 1);
        assert!(matches!(
            reg.precheck(&issued[0].token, "ms-dev1"),
            Err(EnrollmentError::TokenRevoked)
        ));
    }

    #[test]
    fn save_roundtrip_and_schema_reject() {
        let reg = EnrollmentRegistry::empty();
        let issued = reg.issue(1, DEFAULT_TTL_SECS, None, Some("label")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("enrollment.yaml");
        reg.save(&path).unwrap();
        let loaded = EnrollmentRegistry::load(&path).unwrap();
        loaded.precheck(&issued[0].token, "ms-any").unwrap();
        assert!(EnrollmentRegistry::from_yaml("schema_version: 9\ntokens: {}\n").is_err());
    }

    #[test]
    fn csv_escapes_injection() {
        let line = csv_escape("=cmd()");
        assert!(line.starts_with("\"'="));
        assert_eq!(csv_escape("a\"b"), "\"a\"\"b\"");
    }
}
