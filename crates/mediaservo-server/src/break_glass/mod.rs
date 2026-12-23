//! Break-glass emergency access (M4 / AU-D17 / F5).
//!
//! Dedicated local `break_glass: true` admin accounts only; ordinary local admins
//! never use this path. Two carriers:
//!
//! - pre-provisioned one-time browser credential (hashed at rest, single use, TTL <= 15m);
//! - short-lived one-time CLI token (TYP_ADMIN_ONCE JWT) or env token with explicit expiry.
//!
//! Every successful use requires a reason, writes audit and sends out-of-band alerts
//! (webhook / syslog / SMTP) with retries + failure recording.

pub mod alert;

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::Engine;
use fs2::FileExt;
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use alert::{AlertConfig, AlertPayload};

pub const BG_SCHEMA_VERSION: u32 = 1;
pub const BG_DEFAULT_TTL_SECS: u64 = 900;
pub const BG_MAX_TTL_SECS: u64 = 86_400;
pub const BG_CREDENTIAL_MAX_TTL_SECS: u64 = 900;
pub const BG_SESSION_TTL_SECS: u64 = 900;

const MAX_STORED_CREDENTIALS: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OneTimeCredential {
    username: String,
    hash_hex: String,
    exp: u64,
    used: bool,
    issued_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BreakGlassFile {
    schema_version: u32,
    #[serde(default)]
    credentials: Vec<OneTimeCredential>,
}

impl Default for BreakGlassFile {
    fn default() -> Self {
        Self { schema_version: BG_SCHEMA_VERSION, credentials: Vec::new() }
    }
}

struct FileLock {
    file: std::fs::File,
}

impl FileLock {
    fn acquire(state_path: &Path) -> Result<Self, String> {
        if let Some(parent) = state_path.parent() {
            crate::secure_fs::ensure_private_dir(parent).map_err(|e| e.to_string())?;
        }
        let lock_path = state_path.with_extension("json.lock");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock_path)
            .map_err(|e| format!("break-glass lock {}: {e}", lock_path.display()))?;
        file.lock_exclusive().map_err(|e| format!("break-glass lock: {e}"))?;
        Ok(Self { file })
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn ct_eq_hex(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.as_bytes().ct_eq(b.as_bytes()).into()
}

fn read_state(path: &Path) -> Result<BreakGlassFile, String> {
    match std::fs::read_to_string(path) {
        Ok(raw) => {
            let file: BreakGlassFile = serde_json::from_str(&raw)
                .map_err(|e| format!("break-glass state {}: {e}", path.display()))?;
            if file.schema_version != BG_SCHEMA_VERSION {
                return Err(format!(
                    "break-glass state {}: unsupported schema_version {}",
                    path.display(),
                    file.schema_version
                ));
            }
            Ok(file)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BreakGlassFile::default()),
        Err(e) => Err(format!("break-glass state {}: {e}", path.display())),
    }
}

fn write_state(path: &Path, state: &BreakGlassFile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(state).map_err(|e| format!("break-glass serialize: {e}"))?;
    crate::secure_fs::secure_write(path, &bytes).map_err(|e| format!("break-glass state {}: {e}", path.display()))
}

#[derive(Debug)]
pub struct BreakGlassRuntime {
    state_path: Option<PathBuf>,
    state: Mutex<BreakGlassFile>,
    alerts: AlertConfig,
    env_token_hash: Option<String>,
    env_token_exp: u64,
    capture_alerts: bool,
    captured: Mutex<Vec<AlertPayload>>,
}

impl BreakGlassRuntime {
    /// Load persistent one-time credential state + alert/env config. Startup fails closed on
    /// malformed state or a half-configured env token.
    pub fn load(state_path: Option<PathBuf>) -> Result<Self, String> {
        let state = match &state_path {
            Some(p) => read_state(p)?,
            None => BreakGlassFile::default(),
        };
        let token = std::env::var("MEDIASERVO_BREAK_GLASS_TOKEN").ok().filter(|s| !s.trim().is_empty());
        let expires = std::env::var("MEDIASERVO_BREAK_GLASS_TOKEN_EXPIRES_AT")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let (env_token_hash, env_token_exp) = match (token, expires) {
            (Some(t), Some(e)) => {
                if t.len() < 32 {
                    return Err("MEDIASERVO_BREAK_GLASS_TOKEN must be >= 32 chars".into());
                }
                let exp = e
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| "MEDIASERVO_BREAK_GLASS_TOKEN_EXPIRES_AT must be unix seconds".to_string())?;
                (Some(sha256_hex(t.as_bytes())), exp)
            }
            (Some(_), None) => {
                return Err(
                    "MEDIASERVO_BREAK_GLASS_TOKEN requires MEDIASERVO_BREAK_GLASS_TOKEN_EXPIRES_AT (unix secs)"
                        .into(),
                );
            }
            (None, _) => (None, 0),
        };
        Ok(Self {
            state_path,
            state: Mutex::new(state),
            alerts: AlertConfig::from_env(),
            env_token_hash,
            env_token_exp,
            capture_alerts: false,
            captured: Mutex::new(Vec::new()),
        })
    }

    /// In-memory runtime for tests (no env reads, alerts captured instead of sent).
    pub fn for_test() -> Self {
        Self {
            state_path: None,
            state: Mutex::new(BreakGlassFile::default()),
            alerts: AlertConfig::default(),
            env_token_hash: None,
            env_token_exp: 0,
            capture_alerts: true,
            captured: Mutex::new(Vec::new()),
        }
    }

    /// Test helper: install an env-token-equivalent carrier.
    pub fn with_test_env_token(self, token: &str, exp: u64) -> Self {
        Self {
            env_token_hash: Some(sha256_hex(token.as_bytes())),
            env_token_exp: exp,
            ..self
        }
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, BreakGlassFile> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn mutate<R>(&self, f: impl FnOnce(&mut BreakGlassFile) -> R) -> Result<R, String> {
        let mut state = self.lock_state();
        let Some(path) = &self.state_path else {
            return Ok(f(&mut state));
        };
        let _lock = FileLock::acquire(path)?;
        *state = read_state(path)?;
        let out = f(&mut state);
        if state.credentials.len() > MAX_STORED_CREDENTIALS {
            state.credentials.sort_by_key(|c| c.issued_at);
            let drop_n = state.credentials.len() - MAX_STORED_CREDENTIALS;
            state.credentials.drain(0..drop_n);
        }
        write_state(path, &state)?;
        Ok(out)
    }

    /// Issue a fresh one-time browser credential for a break-glass account, invalidating any
    /// earlier unused credential for the same account (rotation on every issue/use).
    pub fn issue_credential(&self, username: &str, ttl_secs: u64, now: u64) -> Result<String, String> {
        if ttl_secs == 0 || ttl_secs > BG_CREDENTIAL_MAX_TTL_SECS {
            return Err(format!("credential ttl must be 1..={BG_CREDENTIAL_MAX_TTL_SECS} seconds"));
        }
        let mut raw = [0u8; 32];
        OsRng.fill_bytes(&mut raw);
        let token = format!("bgc_{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw));
        let hash_hex = sha256_hex(token.as_bytes());
        self.mutate(|file| {
            for c in file.credentials.iter_mut() {
                if c.username == username && !c.used {
                    c.used = true;
                }
            }
            file.credentials.push(OneTimeCredential {
                username: username.to_string(),
                hash_hex,
                exp: now.saturating_add(ttl_secs),
                used: false,
                issued_at: now,
            });
        })?;
        Ok(token)
    }

    /// Revoke all unused credentials for an account.
    pub fn revoke(&self, username: &str) -> Result<usize, String> {
        self.mutate(|file| {
            let mut n = 0;
            for c in file.credentials.iter_mut() {
                if c.username == username && !c.used {
                    c.used = true;
                    n += 1;
                }
            }
            n
        })
    }

    /// Consume a one-time browser credential. Returns true only on an unused, unexpired match;
    /// the winning match is marked used immediately (single use).
    pub fn consume_credential(&self, username: &str, token: &str, now: u64) -> bool {
        if token.is_empty() {
            return false;
        }
        let hash = sha256_hex(token.as_bytes());
        self.mutate(|file| {
            for c in file.credentials.iter_mut() {
                if c.username == username
                    && !c.used
                    && c.exp > now
                    && ct_eq_hex(&c.hash_hex, &hash)
                {
                    c.used = true;
                    return true;
                }
            }
            false
        })
        .unwrap_or(false)
    }

    /// Validate the optional static env short token (requires explicit expiry at load).
    pub fn env_token_valid(&self, token: &str, now: u64) -> bool {
        let Some(hash) = self.env_token_hash.as_deref() else {
            return false;
        };
        if self.env_token_exp <= now || token.is_empty() {
            return false;
        }
        ct_eq_hex(hash, &sha256_hex(token.as_bytes()))
    }

    /// Capture (test mode) or spawn (production) out-of-band alert dispatch.
    pub fn record_or_spawn_alert(self: &Arc<Self>, payload: AlertPayload) {
        if self.capture_alerts {
            self.captured.lock().unwrap_or_else(|e| e.into_inner()).push(payload);
            return;
        }
        let me = Arc::clone(self);
        tokio::spawn(async move {
            for (sink, res) in alert::dispatch(&me.alerts, &payload, 100).await {
                if let Err(e) = res {
                    tracing::error!(break_glass.alert.sink = %sink, error = %e, "break-glass alert failed");
                    crate::audit::log_event(crate::audit::AuditEvent::BreakGlassAlertFailed {
                        sink,
                        detail: e,
                    });
                }
            }
        });
    }

    pub fn captured_alerts(&self) -> Vec<AlertPayload> {
        self.captured.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

pub fn alert_payload(username: &str, carrier: &str, reason: &str, peer: &str, at: u64) -> AlertPayload {
    AlertPayload {
        event: "break_glass_login".into(),
        username: username.to_string(),
        carrier: carrier.to_string(),
        reason: reason.to_string(),
        peer: peer.to_string(),
        at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_is_one_time_expiring_and_rotates() {
        let rt = BreakGlassRuntime::for_test();
        let t1 = rt.issue_credential("bg", 60, 1000).unwrap();
        // unknown user / wrong token rejected
        assert!(!rt.consume_credential("other", &t1, 1001));
        assert!(!rt.consume_credential("bg", "wrong", 1001));
        // reissue invalidates the previous unused credential
        let t2 = rt.issue_credential("bg", 60, 1002).unwrap();
        assert!(!rt.consume_credential("bg", &t1, 1003));
        assert!(rt.consume_credential("bg", &t2, 1003));
        // replay of consumed credential rejected
        assert!(!rt.consume_credential("bg", &t2, 1004));
        // expired credential rejected
        let t3 = rt.issue_credential("bg", 10, 2000).unwrap();
        assert!(!rt.consume_credential("bg", &t3, 2011));
        // ttl bounds
        assert!(rt.issue_credential("bg", 0, 1000).is_err());
        assert!(rt.issue_credential("bg", BG_CREDENTIAL_MAX_TTL_SECS + 1, 1000).is_err());
        // revoke
        let t4 = rt.issue_credential("bg", 60, 3000).unwrap();
        assert_eq!(rt.revoke("bg").unwrap(), 1);
        assert!(!rt.consume_credential("bg", &t4, 3001));
    }

    #[test]
    fn env_token_requires_expiry_and_matches_exactly() {
        let rt = BreakGlassRuntime::for_test().with_test_env_token("env-token-0123456789abcdef", 500);
        assert!(rt.env_token_valid("env-token-0123456789abcdef", 499));
        assert!(!rt.env_token_valid("env-token-0123456789abcdef", 500));
        assert!(!rt.env_token_valid("wrong", 499));
    }

    #[test]
    fn state_file_round_trip_and_corrupt_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("run").join("break_glass.json");
        let rt = BreakGlassRuntime::load(Some(path.clone())).unwrap();
        let tok = rt.issue_credential("bg", 60, 100).unwrap();
        // a fresh runtime (server restart) still sees the persisted credential
        let rt2 = BreakGlassRuntime::load(Some(path.clone())).unwrap();
        assert!(rt2.consume_credential("bg", &tok, 101));
        let rt3 = BreakGlassRuntime::load(Some(path.clone())).unwrap();
        assert!(!rt3.consume_credential("bg", &tok, 102));
        // corrupt state fails closed at startup
        std::fs::write(&path, "{not json").unwrap();
        assert!(BreakGlassRuntime::load(Some(path)).is_err());
    }
}
