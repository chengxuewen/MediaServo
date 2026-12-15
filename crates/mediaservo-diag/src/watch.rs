//! Runtime config hot-reload by pure polling (adjudication 10=B).
//!
//! The C3 hard constraints, all landed in ONE code path:
//! - **polling IS the fallback** (no notify, no dual path): 1s stat
//!   probes (mtime+size) gate a full-content hash; K8s real-world refresh
//!   P50≈40s is the contrast our 1s beats 40×.
//! - **re-open every change**: each poll reads through a fresh File —
//!   never a cached fd (the K8s fd-inode lesson).
//! - **hash probe**: content hash of the accepted value is exposed so
//!   effectiveness is observable (`effective_hash`).
//! - **invalid keeps the old value** (OTel PR lesson): parse/validate
//!   failures WARN naming the field and keep serving the current config;
//!   the process never exits on config errors.
//!
//! Atomic-write contract for writers (§1.8.2): write tmp + rename, so a
//! poll never observes a half-written file (size/mtime still gate it).

use std::path::{Path, PathBuf};

use crate::config::DiagRuntimeConfig;

/// The hot-reload watch: keeps the current effective config, re-reads the
/// file each period, and reports changes/failures observably.
pub struct RuntimeWatch {
    path: PathBuf,
    effective: DiagRuntimeConfig,
    /// Content hash (FNV-1a of the raw bytes) of the accepted config —
    /// the effectiveness probe consumers expose via /metrics (B2-4).
    effective_hash: u64,
    /// Last observed (mtime, size) that produced the current hash.
    observed: (std::time::SystemTime, u64),
    /// Count of rejected reloads (invalid yaml / range) — observable.
    pub rejected_reloads: u32,
    /// Count of accepted reloads.
    pub accepted_reloads: u32,
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Loaded triple: (config, content hash, observed (mtime, size)).
type Loaded = (DiagRuntimeConfig, u64, (std::time::SystemTime, u64));

impl RuntimeWatch {
    /// First load: the file may be absent (defaults apply, no error —
    /// the runtime layer is optional); present-but-invalid is NOT tolerated
    /// on startup (fail fast: the operator just wrote it).
    pub fn load(path: &Path) -> Result<Self, String> {
        let (effective, hash, observed) = match Self::read_config(path) {
            Ok(Some(triple)) => triple,
            Ok(None) => (DiagRuntimeConfig::default(), 0, (std::time::SystemTime::UNIX_EPOCH, 0)),
            Err(e) => return Err(format!("runtime config invalid at startup: {e}")),
        };
        Ok(Self {
            path: path.to_path_buf(),
            effective,
            effective_hash: hash,
            observed,
            rejected_reloads: 0,
            accepted_reloads: 0,
        })
    }

    /// Defaults while still watching the REAL path (R4-3, ruling 1=B): used
    /// when startup load rejected an invalid file — keep recording with
    /// defaults and let a fixed file hot-reload later.
    pub fn defaults(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            effective: DiagRuntimeConfig::default(),
            effective_hash: 0,
            observed: (std::time::SystemTime::UNIX_EPOCH, 0),
            rejected_reloads: 0,
            accepted_reloads: 0,
        }
    }

    /// Read + parse + validate through a FRESH file handle (never cached).
    /// Ok(None) = file absent -> defaults.
    fn read_config(path: &Path) -> Result<Option<Loaded>, String> {
        let meta = match std::fs::metadata(path) {
            Ok(m) => m,
            Err(_) => return Ok(None),
        };
        let mtime = meta.modified().map_err(|e| e.to_string())?;
        let size = meta.len();
        let raw = std::fs::read(path).map_err(|e| e.to_string())?;
        let cfg: DiagRuntimeConfig = serde_yaml::from_slice(&raw).map_err(|e| e.to_string())?;
        cfg.validate()?;
        Ok(Some((cfg, fnv1a(&raw), (mtime, size))))
    }

    /// One poll tick. Cheap when unchanged (stat only); on (mtime, size)
    /// change, re-read + validate + swap or WARN-and-keep. A rejected file
    /// updates `observed` too (ruling 2=A), so an unchanged bad file is
    /// warned/counted once per content change, not once per poll tick.
    ///
    /// Returns true when the effective config changed.
    pub fn poll_once(&mut self) -> bool {
        let meta = match std::fs::metadata(&self.path) {
            Ok(m) => m,
            Err(_) => return false, // vanished: keep serving current
        };
        let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let size = meta.len();
        if (mtime, size) == self.observed {
            return false; // cheap path: nothing changed
        }
        match Self::read_config(&self.path) {
            Ok(Some((cfg, hash, observed))) => {
                if hash == self.effective_hash {
                    // same content, refreshed stats (e.g. touch)
                    self.observed = observed;
                    return false;
                }
                self.effective = cfg;
                self.effective_hash = hash;
                self.observed = observed;
                self.accepted_reloads += 1;
                true
            }
            Ok(None) => false, // deleted mid-poll: keep current
            Err(e) => {
                // OTel lesson: invalid keeps the OLD value, WARN names the
                // problem; the process never exits on config errors.
                tracing::warn!("diag.runtime reload rejected, keeping previous: {e}");
                self.observed = (mtime, size);
                self.rejected_reloads += 1;
                false
            }
        }
    }

    /// The effective config (the value to serve).
    pub fn effective(&self) -> &DiagRuntimeConfig {
        &self.effective
    }

    /// Effectiveness probe: hash of the accepted config content.
    pub fn effective_hash(&self) -> u64 {
        self.effective_hash
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn tmpdir() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "diag-watch-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write_atomic(path: &Path, content: &str) {
        let tmp = path.with_extension("tmp-write");
        std::fs::write(&tmp, content).unwrap();
        std::fs::rename(&tmp, path).unwrap();
    }

    fn settle_mtime() {
        // ensure mtime differs across writes on coarse-grained filesystems
        std::thread::sleep(Duration::from_millis(20));
    }

    #[test]
    fn absent_file_loads_defaults() {
        let dir = tmpdir();
        let mut w = RuntimeWatch::load(&dir.join("nope.yaml")).unwrap();
        assert_eq!(w.effective(), &DiagRuntimeConfig::default());
        assert!(!w.poll_once());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn change_is_picked_up_next_cycle() {
        let dir = tmpdir();
        let p = dir.join("diag.runtime.yaml");
        write_atomic(&p, "log_level: info\nsample_interval_secs: 1\n");
        let mut w = RuntimeWatch::load(&p).unwrap();
        assert_eq!(w.effective().log_level, "info");

        settle_mtime();
        write_atomic(&p, "log_level: debug\nsample_interval_secs: 1\n");
        let changed = w.poll_once();
        assert!(changed, "second-level pickup works");
        assert_eq!(w.effective().log_level, "debug");
        assert_eq!(w.accepted_reloads, 1);
        assert_eq!(w.effective_hash(), fnv1a(b"log_level: debug\nsample_interval_secs: 1\n"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn invalid_reload_keeps_old_value_and_counts() {
        let dir = tmpdir();
        let p = dir.join("diag.runtime.yaml");
        write_atomic(&p, "log_level: info\n");
        let mut w = RuntimeWatch::load(&p).unwrap();

        settle_mtime();
        write_atomic(&p, "sample_interval_secs: 0\n"); // range violation
        assert!(!w.poll_once(), "rejected change must not swap");
        assert_eq!(w.effective().log_level, "info", "old value kept");
        assert_eq!(w.rejected_reloads, 1);
        assert!(!w.poll_once(), "unchanged invalid file is not re-processed");
        assert_eq!(w.rejected_reloads, 1, "rejection is counted once per content change");

        settle_mtime();
        write_atomic(&p, "unknown_key: 1\n"); // unknown key
        assert!(!w.poll_once());
        assert_eq!(w.rejected_reloads, 2);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn same_content_touch_is_not_a_reload() {
        let dir = tmpdir();
        let p = dir.join("diag.runtime.yaml");
        write_atomic(&p, "log_level: info\n");
        let mut w = RuntimeWatch::load(&p).unwrap();

        settle_mtime();
        write_atomic(&p, "log_level: info\n"); // same bytes, new mtime
        assert!(!w.poll_once(), "hash-identical content is not a reload");
        assert_eq!(w.accepted_reloads, 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn startup_invalid_is_hard_error() {
        let dir = tmpdir();
        let p = dir.join("diag.runtime.yaml");
        write_atomic(&p, "sample_interval_secs: 0\n");
        assert!(RuntimeWatch::load(&p).is_err(), "startup fail-fast");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// R4-3 / ruling 1=B: startup-invalid falls back to defaults while still
    /// watching the real path, so a fixed file takes effect on the next poll.
    #[test]
    fn startup_invalid_defaults_recovers_when_file_is_fixed() {
        let dir = tmpdir();
        let p = dir.join("diag.runtime.yaml");
        write_atomic(&p, "sample_interval_secs: 0\n"); // invalid at startup
        let mut w = RuntimeWatch::defaults(&p);
        assert_eq!(w.effective(), &DiagRuntimeConfig::default());
        // Ruling 1=A: while the file is still broken the poll rejects it and
        // counts it instead of silently accepting or ignoring it.
        assert!(!w.poll_once(), "invalid startup file must be rejected");
        assert_eq!(w.rejected_reloads, 1);

        settle_mtime();
        write_atomic(&p, "log_level: debug\nsample_interval_secs: 1\n");
        assert!(w.poll_once(), "fixed config must hot-reload");
        assert_eq!(w.effective().log_level, "debug");
        assert_eq!(w.accepted_reloads, 1);
        assert_eq!(w.rejected_reloads, 1, "fix must not add rejections");
        std::fs::remove_dir_all(&dir).ok();
    }
}
