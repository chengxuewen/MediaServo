//! Machine capture key (Phase S A11 / ruling 15 / C1=B).
//!
//! One machine key at `etc/diag-capture.key` (0600, generated once by
//! `server init`, never overwritten), with a header key id. HKDF-SHA256
//! derives independent AES-GCM capture and HMAC ticket subkeys. Honest
//! boundary: same-uid 0600 is not system-level protection; it guards against
//! accidental exfiltration of the diagnostic artifacts.

use std::path::Path;

use hmac::{Hmac, Mac};
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

pub const KEY_HEADER: &str = "MSCK1";
pub const CAPTURE_SUBKEY_INFO: &[u8] = b"mediaservo-diag-capture-v1";
pub const TICKET_SUBKEY_INFO: &[u8] = b"mediaservo-diag-ticket-v1";

#[derive(Clone)]
pub struct CaptureKey {
    pub key_id: String,
    pub key: [u8; 32],
}

impl std::fmt::Debug for CaptureKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CaptureKey").field("key_id", &self.key_id).finish()
    }
}

impl CaptureKey {
    pub fn generate() -> Result<Self, String> {
        let mut key = [0u8; 32];
        OsRng.try_fill_bytes(&mut key).map_err(|e| format!("rng: {e}"))?;
        Ok(Self { key_id: key_id_for(&key), key })
    }

    pub fn encode(&self) -> String {
        let key_hex: String = self.key.iter().map(|b| format!("{b:02x}")).collect();
        format!("{KEY_HEADER}\nkey_id={}\nkey={key_hex}\n", self.key_id)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some(KEY_HEADER) {
            return Err("capture key: bad header".into());
        }
        let key_id = lines
            .find_map(|l| l.trim().strip_prefix("key_id="))
            .ok_or("capture key: missing key_id")?
            .to_string();
        let key_hex =
            lines.find_map(|l| l.trim().strip_prefix("key=")).ok_or("capture key: missing key")?;
        if key_hex.len() != 64 {
            return Err("capture key: key must be 32 bytes hex".into());
        }
        let mut key = [0u8; 32];
        for (i, chunk) in key_hex.as_bytes().chunks(2).enumerate() {
            let s = std::str::from_utf8(chunk).map_err(|_| "capture key: bad hex")?;
            key[i] = u8::from_str_radix(s, 16).map_err(|_| "capture key: bad hex")?;
        }
        if key_id_for(&key) != key_id {
            return Err("capture key: key_id does not match key material".into());
        }
        Ok(Self { key_id, key })
    }

    /// HKDF-SHA256 derive a 32-byte subkey (salt = empty per HKDF default).
    pub fn derive_subkey(&self, info: &[u8]) -> [u8; 32] {
        hkdf_sha256(&self.key, &[], info)
    }

    pub fn capture_subkey(&self) -> [u8; 32] {
        self.derive_subkey(CAPTURE_SUBKEY_INFO)
    }

    pub fn ticket_subkey(&self) -> [u8; 32] {
        self.derive_subkey(TICKET_SUBKEY_INFO)
    }

    /// Generate and create atomically at `path` if absent (single writer,
    /// 0600). Returns true when created, false when an existing file was kept.
    pub fn create_if_missing(path: &Path) -> Result<bool, String> {
        if path.exists() {
            // Container first-boot init runs as root while the persisted key is
            // owned by the service user; load() keeps the runtime same-uid rule.
            #[cfg(unix)]
            let allow_foreign_owner = {
                // SAFETY: geteuid has no preconditions.
                let euid = unsafe { libc::geteuid() };
                euid == 0
            };
            #[cfg(not(unix))]
            let allow_foreign_owner = false;
            Self::load_inner(path, !allow_foreign_owner)?;
            return Ok(false);
        }
        let key = Self::generate()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        match opts.open(path) {
            Ok(mut f) => {
                use std::io::Write;
                f.write_all(key.encode().as_bytes()).map_err(|e| format!("write key: {e}"))?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    f.set_permissions(std::fs::Permissions::from_mode(0o600))
                        .map_err(|e| format!("chmod key: {e}"))?;
                }
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                Self::load(path)?;
                Ok(false)
            }
            Err(e) => Err(format!("create {}: {e}", path.display())),
        }
    }

    /// Load + validate: regular non-symlink file, owner == current euid, 0600
    /// (no group/other bits), valid header/key_id.
    pub fn load(path: &Path) -> Result<Self, String> {
        Self::load_inner(path, true)
    }

    fn load_inner(path: &Path, enforce_owner: bool) -> Result<Self, String> {
        let meta = std::fs::symlink_metadata(path).map_err(|e| format!("stat: {e}"))?;
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            return Err("capture key is not a regular file".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            // SAFETY: geteuid has no preconditions.
            let euid = unsafe { libc::geteuid() };
            if enforce_owner && meta.uid() != euid {
                return Err("capture key owner mismatch".into());
            }
            if meta.permissions().mode() & 0o777 != 0o600 {
                return Err("capture key mode must be 0600".into());
            }
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("read: {e}"))?;
        Self::parse(&text)
    }
}

fn key_id_for(key: &[u8; 32]) -> String {
    let d = Sha256::digest(key);
    d[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn hkdf_sha256(ikm: &[u8; 32], salt: &[u8], info: &[u8]) -> [u8; 32] {
    let mut extract = HmacSha256::new_from_slice(if salt.is_empty() { &[0u8; 32] } else { salt })
        .expect("HMAC accepts any key size");
    extract.update(ikm);
    let prk = extract.finalize().into_bytes();
    let mut expand = HmacSha256::new_from_slice(&prk).expect("HMAC accepts any key size");
    expand.update(info);
    expand.update(&[0x01]);
    let out = expand.finalize().into_bytes();
    let mut key = [0u8; 32];
    key.copy_from_slice(&out[..32]);
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_subkey_separation() {
        let k = CaptureKey::generate().unwrap();
        let parsed = CaptureKey::parse(&k.encode()).unwrap();
        assert_eq!(parsed.key_id, k.key_id);
        assert_eq!(parsed.key, k.key);
        let cap = k.capture_subkey();
        let tic = k.ticket_subkey();
        assert_ne!(cap, tic);
        assert_eq!(cap, parsed.capture_subkey());
        // header key id mismatch rejected
        let bad = k.encode().replace("key_id=", "key_id=deadbeef");
        assert!(CaptureKey::parse(&bad).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn create_if_missing_is_idempotent_and_rejects_bad_mode() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("diag-capture.key");
        assert!(CaptureKey::create_if_missing(&p).unwrap());
        let first = std::fs::read_to_string(&p).unwrap();
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert!(!CaptureKey::create_if_missing(&p).unwrap());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), first);
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(CaptureKey::load(&p).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn root_init_reload_still_rejects_bad_mode_and_symlink() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("diag-capture.key");
        assert!(CaptureKey::create_if_missing(&p).unwrap());
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(CaptureKey::load_inner(&p, false).is_err());
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = d.path().join("link.key");
        symlink(&p, &link).unwrap();
        assert!(CaptureKey::load_inner(&link, false).is_err());
    }
}
