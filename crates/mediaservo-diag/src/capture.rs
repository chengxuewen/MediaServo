//! Temporary encrypted credential capture (Phase S A3/A11/A12, ruling 14/15).
//!
//! Raw credentials are written ONLY to encrypted 0600 files under
//! `<tree>/var/diag-capture/`, protected by the HKDF-derived AES-256-GCM
//! capture subkey of the machine key. Files auto-seal atomically and are
//! removed after a 24h TTL; active temp files are skipped by periodic TTL
//! sweeps and cleaned on startup. Never touches mcap/FrameBus/logs.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rand_core::{OsRng, RngCore};
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};

use crate::capture_key::CaptureKey;

pub const MAX_CAPTURE_WINDOW_SECS: u64 = 300;
pub const DEFAULT_CAPTURE_WINDOW_SECS: u64 = 60;
pub const MAX_CAPTURE_FILE_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_CAPTURE_DIR_BYTES: u64 = 256 * 1024 * 1024;
pub const CAPTURE_TTL_SECS: u64 = 24 * 3600;
pub const CAPTURE_HEADER: &str = "MSCAP1";

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn aead_key(key: &CaptureKey) -> Result<LessSafeKey, String> {
    let sub = key.capture_subkey();
    let unbound = UnboundKey::new(&AES_256_GCM, &sub).map_err(|_| "aead key init".to_string())?;
    Ok(LessSafeKey::new(unbound))
}

/// Total bytes of regular files under the capture dir (dir may be absent).
pub fn capture_dir_bytes(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
}

/// Start a new active encrypted capture file (`<temp>` until `seal`).
pub struct CaptureWriter {
    file: std::fs::File,
    temp_path: PathBuf,
    key_id: String,
    key: LessSafeKey,
    counter: u64,
    bytes_written: u64,
    max_file_bytes: u64,
}

impl CaptureWriter {
    /// Create an active capture file. Checks total directory hard cap before
    /// starting and validates the machine key (caller already loaded it).
    pub fn create(dir: &Path, key: &CaptureKey, max_file_bytes: u64) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("capture dir: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
        if capture_dir_bytes(dir) >= MAX_CAPTURE_DIR_BYTES {
            return Err("capture directory hard cap exceeded".into());
        }
        let max_file_bytes = max_file_bytes.clamp(1, MAX_CAPTURE_FILE_BYTES);
        let key_aead = aead_key(key)?;
        let ts = now_secs();
        let temp_path = dir.join(format!(
            ".capture-tmp-{}-{}-{:06}",
            std::process::id(),
            ts,
            OsRng.next_u32() % 1_000_000
        ));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&temp_path).map_err(|e| format!("create capture temp: {e}"))?;
        let header = format!("{CAPTURE_HEADER}\nkey_id={}\n", key.key_id);
        file.write_all(header.as_bytes()).map_err(|e| format!("write header: {e}"))?;
        Ok(Self {
            file,
            temp_path,
            key_id: key.key_id.clone(),
            key: key_aead,
            counter: 0,
            bytes_written: header.len() as u64,
            max_file_bytes,
        })
    }

    pub fn bytes_written(&self) -> u64 {
        self.bytes_written
    }

    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    /// Append one encrypted record. Enforces single-file max cap.
    pub fn append(&mut self, record: &[u8]) -> Result<(), String> {
        let overhead = 12u64 + 4 + 16;
        let needed = needed_len(record.len())?;
        if self.bytes_written + needed + overhead > self.max_file_bytes {
            return Err(format!("capture file cap exceeded ({} bytes)", self.max_file_bytes));
        }
        let mut nonce_bytes = [0u8; 12];
        OsRng.try_fill_bytes(&mut nonce_bytes).map_err(|e| e.to_string())?;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut in_out = record.to_vec();
        self.key
            .seal_in_place_append_tag(nonce, Aad::empty(), &mut in_out)
            .map_err(|_| "capture encrypt failed".to_string())?;
        self.file.write_all(&nonce_bytes).map_err(|e| format!("write nonce: {e}"))?;
        self.file
            .write_all(&(record.len() as u32).to_be_bytes())
            .map_err(|e| format!("write len: {e}"))?;
        self.file.write_all(&in_out).map_err(|e| format!("write ciphertext: {e}"))?;
        self.bytes_written += needed;
        self.counter += 1;
        Ok(())
    }

    /// Atomically seal: fsync temp, rename to final `capture-*.enc`, fsync dir.
    pub fn seal(mut self) -> Result<PathBuf, String> {
        self.file.flush().map_err(|e| format!("flush: {e}"))?;
        self.file.sync_all().map_err(|e| format!("sync: {e}"))?;
        let dir = self.temp_path.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
        let ts = now_secs();
        let mut final_path =
            dir.join(format!("capture-{ts}-{}-{}.enc", std::process::id(), self.counter));
        let mut n = 1u32;
        while final_path.exists() {
            final_path =
                dir.join(format!("capture-{ts}-{}-{}-{n}.enc", std::process::id(), self.counter));
            n += 1;
        }
        std::fs::rename(&self.temp_path, &final_path).map_err(|e| format!("seal rename: {e}"))?;
        if let Ok(df) = std::fs::File::open(&dir) {
            let _ = df.sync_all();
        }
        Ok(final_path)
    }
}

fn needed_len(record_len: usize) -> Result<u64, String> {
    u32::try_from(record_len).map_err(|_| "capture record too large".to_string())?;
    Ok(12 + 4 + record_len as u64 + 16)
}

/// Decrypt a sealed capture file (tests/ops verification); key id mismatch rejected.
pub fn decrypt_capture(path: &Path, key: &CaptureKey) -> Result<Vec<Vec<u8>>, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("stat: {e}"))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("capture file is not a regular file".into());
    }
    let mut raw = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    let header_end = find_header_end(&raw).ok_or("capture: bad header")?;
    let header = std::str::from_utf8(&raw[..header_end]).map_err(|_| "capture: bad header utf8")?;
    if !header.starts_with(&format!("{CAPTURE_HEADER}\n")) {
        return Err("capture: bad magic".into());
    }
    let key_id =
        header.lines().find_map(|l| l.strip_prefix("key_id=")).ok_or("capture: missing key_id")?;
    if key_id != key.key_id {
        return Err(format!("capture: key_id mismatch (file={key_id}, key={})", key.key_id));
    }
    let key_aead = aead_key(key)?;
    let mut pos = header_end;
    let mut out = Vec::new();
    while pos < raw.len() {
        if raw.len() - pos < 12 + 4 {
            return Err("capture: truncated record header".into());
        }
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes.copy_from_slice(&raw[pos..pos + 12]);
        pos += 12;
        let len = u32::from_be_bytes([raw[pos], raw[pos + 1], raw[pos + 2], raw[pos + 3]]) as usize;
        pos += 4;
        let ct_len = len.checked_add(16).ok_or("capture: len overflow")?;
        if raw.len() - pos < ct_len {
            return Err("capture: truncated ciphertext".into());
        }
        let mut buf = raw[pos..pos + ct_len].to_vec();
        pos += ct_len;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let plain = key_aead
            .open_in_place(nonce, Aad::empty(), &mut buf)
            .map_err(|_| "capture: decrypt failed".to_string())?;
        out.push(plain.to_vec());
    }
    Ok(out)
}

fn find_header_end(raw: &[u8]) -> Option<usize> {
    // Header is two newline-terminated lines.
    let first = raw.iter().position(|&b| b == b'\n')?;
    let rest = &raw[first + 1..];
    let second = rest.iter().position(|&b| b == b'\n')?;
    Some(first + 1 + second + 1)
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CaptureSweep {
    pub sealed_removed: u32,
    pub temp_removed: u32,
}

/// TTL cleanup: remove sealed `capture-*.enc` files older than 24h; on
/// startup also remove leftover `.capture-tmp-*` files (no active writer);
/// periodic sweeps skip active temp names.
pub fn sweep_capture_dir(dir: &Path, now_secs: u64, startup: bool) -> CaptureSweep {
    let mut report = CaptureSweep::default();
    let Ok(rd) = std::fs::read_dir(dir) else { return report };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
        if !meta.is_file() || meta.file_type().is_symlink() {
            continue;
        }
        if name.starts_with(".capture-tmp-") {
            if startup && std::fs::remove_file(&p).is_ok() {
                report.temp_removed += 1;
            }
            continue; // periodic TTL skips active temp files
        }
        if name.starts_with("capture-") && name.ends_with(".enc") {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(now_secs);
            if now_secs.saturating_sub(mtime) >= CAPTURE_TTL_SECS
                && std::fs::remove_file(&p).is_ok()
            {
                report.sealed_removed += 1;
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, CaptureKey, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let key = CaptureKey::generate().unwrap();
        let dir = d.path().join("capture");
        (d, key, dir)
    }

    #[test]
    fn encrypt_decrypt_roundtrip_and_key_id_mismatch() {
        let (_d, key, dir) = setup();
        let mut w = CaptureWriter::create(&dir, &key, 1024 * 1024).unwrap();
        w.append(b"secret-one").unwrap();
        w.append(b"secret-two").unwrap();
        let path = w.seal().unwrap();
        assert_eq!(path.extension().and_then(|x| x.to_str()), Some("enc"));
        let plain = decrypt_capture(&path, &key).unwrap();
        assert_eq!(plain, vec![b"secret-one".to_vec(), b"secret-two".to_vec()]);
        // wrong key id rejected
        let other = CaptureKey::generate().unwrap();
        assert!(decrypt_capture(&path, &other).is_err());
        // sealed file is not plaintext on disk
        let raw = std::fs::read(&path).unwrap();
        assert!(!raw.windows(10).any(|w| w == b"secret-one"));
    }

    #[test]
    fn file_cap_rejects_oversize_record() {
        let (_d, key, dir) = setup();
        let mut w = CaptureWriter::create(&dir, &key, 256).unwrap();
        assert!(w.append(&vec![b'x'; 500]).is_err());
    }

    #[test]
    fn ttl_sweep_removes_old_sealed_skips_active_and_startup_cleans_temp() {
        let (_d, key, dir) = setup();
        std::fs::create_dir_all(&dir).unwrap();
        let mut w = CaptureWriter::create(&dir, &key, 1024).unwrap();
        w.append(b"x").unwrap();
        let sealed = w.seal().unwrap();
        std::process::Command::new("touch")
            .arg("-d")
            .arg("@1730000000")
            .arg(&sealed)
            .status()
            .unwrap();
        let temp = dir.join(".capture-tmp-active");
        std::fs::write(&temp, b"active").unwrap();
        let now = 1_730_000_000 + CAPTURE_TTL_SECS + 1;
        // periodic: removes old sealed, skips active temp
        let r = sweep_capture_dir(&dir, now, false);
        assert_eq!(r.sealed_removed, 1);
        assert_eq!(r.temp_removed, 0);
        assert!(!sealed.exists());
        assert!(temp.exists());
        // startup: stale temp removed
        let r2 = sweep_capture_dir(&dir, now, true);
        assert_eq!(r2.temp_removed, 1);
        assert!(!temp.exists());
    }
}
