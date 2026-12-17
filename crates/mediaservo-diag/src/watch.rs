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
//! Source of truth is the main config's `diag.runtime` subtree. During the
//! compatibility window a legacy sibling `diag.runtime.yaml` is still read
//! when the main config has no `diag.runtime` (deprecation WARN); when both
//! carry values the main config wins (conflict WARN).
//!
//! Atomic-write contract for writers (§1.8.2): write tmp + rename, so a
//! poll never observes a half-written file (size/mtime still gate it).

use std::path::{Path, PathBuf};

use crate::config::{DiagRuntimeConfig, extract_diag_runtime_opt};

/// Where the effective runtime config came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeSource {
    /// Neither main nor legacy had runtime values; built-in defaults apply.
    Startup,
    /// Read from the legacy `etc/diag.runtime.yaml` fallback.
    LegacyFile,
    /// Read from the main config's `diag.runtime` subtree.
    File,
}

impl RuntimeSource {
    pub fn as_str(self) -> &'static str {
        match self {
            RuntimeSource::Startup => "startup",
            RuntimeSource::LegacyFile => "legacy-file",
            RuntimeSource::File => "file",
        }
    }
}

/// Result of one pure read (startup or poll) from the main config plus the
/// optional legacy fallback file.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeLoad {
    pub config: DiagRuntimeConfig,
    pub hash: u64,
    pub source: RuntimeSource,
    pub warnings: Vec<String>,
}

/// The hot-reload watch: keeps the current effective config, re-reads the
/// main config (and legacy fallback) each period, and reports changes and
/// failures observably.
pub struct RuntimeWatch {
    main_path: PathBuf,
    legacy_path: Option<PathBuf>,
    effective: DiagRuntimeConfig,
    /// Hash of the accepted runtime content (canonical serialization) — the
    /// effectiveness probe consumers expose via /metrics (B2-4).
    effective_hash: u64,
    source: RuntimeSource,
    /// Last observed (mtime, size) for the main config and legacy file.
    observed_main: Option<(std::time::SystemTime, u64)>,
    observed_legacy: Option<(std::time::SystemTime, u64)>,
    /// Last warning emitted (invalid startup/defaults, legacy fallback, conflict).
    last_warning: Option<String>,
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

fn hash_config(cfg: &DiagRuntimeConfig) -> u64 {
    // Canonical serialization of the struct (fixed field order) so a static
    // edit in the main config does not look like a runtime reload.
    let text = serde_yaml::to_string(cfg).unwrap_or_default();
    fnv1a(text.as_bytes())
}

fn stat(path: &Path) -> Option<(std::time::SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
    Some((mtime, meta.len()))
}

fn read_legacy(path: &Path) -> Result<DiagRuntimeConfig, String> {
    let raw = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let cfg: DiagRuntimeConfig =
        serde_yaml::from_slice(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    cfg.validate()?;
    Ok(cfg)
}

/// Pure read of the runtime config from the main config + optional legacy
/// file. Returns `Err` when a selected runtime subtree is present but invalid
/// (or the main config YAML cannot be parsed); the caller decides whether that
/// is a startup defaults fallback or a live poll rejection.
pub fn load_runtime_from_files(
    main_path: &Path,
    legacy_path: Option<&Path>,
) -> Result<RuntimeLoad, String> {
    let main_raw = match std::fs::read(main_path) {
        Ok(raw) => Some(raw),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("read {}: {e}", main_path.display())),
    };
    if let Some(raw) = main_raw {
        let doc: serde_yaml::Value = serde_yaml::from_slice(&raw)
            .map_err(|e| format!("{} parse: {e}", main_path.display()))?;
        if let Some(main_cfg) = extract_diag_runtime_opt(&doc)? {
            let mut warnings = Vec::new();
            if let Some(legacy) = legacy_path
                && legacy.exists()
            {
                match read_legacy(legacy) {
                    Ok(legacy_cfg) if legacy_cfg != main_cfg => warnings.push(format!(
                        "diag.runtime conflict: {} differs from legacy {}; using main config diag.runtime",
                        main_path.display(),
                        legacy.display()
                    )),
                    Ok(_) => {}
                    Err(e) => warnings.push(format!(
                        "legacy runtime {} ignored (invalid: {e}); using main config diag.runtime",
                        legacy.display()
                    )),
                }
            }
            return Ok(RuntimeLoad {
                hash: hash_config(&main_cfg),
                config: main_cfg,
                source: RuntimeSource::File,
                warnings,
            });
        }
    }
    if let Some(legacy) = legacy_path
        && legacy.exists()
    {
        let cfg = read_legacy(legacy)?;
        return Ok(RuntimeLoad {
            hash: hash_config(&cfg),
            config: cfg,
            source: RuntimeSource::LegacyFile,
            warnings: vec![format!(
                "legacy runtime config {} is deprecated; migrate diag.runtime into the main config (default `config migrate`)",
                legacy.display()
            )],
        });
    }
    let config = DiagRuntimeConfig::default();
    Ok(RuntimeLoad {
        hash: hash_config(&config),
        config,
        source: RuntimeSource::Startup,
        warnings: Vec::new(),
    })
}

impl RuntimeWatch {
    /// Startup load from the main config with optional legacy fallback.
    /// Ruling 5=A: an invalid runtime at startup never exits the process — it
    /// falls back to defaults + WARN while still watching the real paths so a
    /// fixed file takes effect on the next poll.
    pub fn load_main(main_path: &Path, legacy_path: Option<&Path>) -> Self {
        let mut startup_invalid = false;
        let initial = match load_runtime_from_files(main_path, legacy_path) {
            Ok(load) => {
                for w in &load.warnings {
                    tracing::warn!("{w}");
                }
                load
            }
            Err(e) => {
                startup_invalid = true;
                let warning = format!(
                    "diag.runtime invalid at startup ({e}); using defaults and watching for fixes"
                );
                tracing::warn!("{warning}");
                let config = DiagRuntimeConfig::default();
                RuntimeLoad {
                    hash: hash_config(&config),
                    config,
                    source: RuntimeSource::Startup,
                    warnings: vec![warning],
                }
            }
        };
        let last_warning = initial.warnings.last().cloned();
        Self {
            main_path: main_path.to_path_buf(),
            legacy_path: legacy_path.map(Path::to_path_buf),
            effective: initial.config,
            effective_hash: initial.hash,
            source: initial.source,
            // An invalid startup file is re-examined on the first poll so the
            // rejection is counted once (ruling 2=A), matching defaults().
            observed_main: if startup_invalid { None } else { stat(main_path) },
            observed_legacy: if startup_invalid { None } else { legacy_path.and_then(stat) },
            last_warning,
            rejected_reloads: 0,
            accepted_reloads: 0,
        }
    }

    /// One poll tick. Cheap when unchanged (stat only); on (mtime, size)
    /// change, re-read + validate + swap or WARN-and-keep. A rejected input
    /// updates `observed` too (ruling 2=A), so an unchanged bad file is
    /// warned/counted once per content change, not once per poll tick.
    ///
    /// Returns true when the effective config changed.
    pub fn poll_once(&mut self) -> bool {
        let main_stat = stat(&self.main_path);
        let legacy_stat = self.legacy_path.as_deref().and_then(stat);
        if (main_stat, legacy_stat) == (self.observed_main, self.observed_legacy) {
            return false; // cheap path: nothing changed
        }
        self.observed_main = main_stat;
        self.observed_legacy = legacy_stat;
        match load_runtime_from_files(&self.main_path, self.legacy_path.as_deref()) {
            Ok(load) => {
                for w in &load.warnings {
                    tracing::warn!("{w}");
                }
                self.last_warning = load.warnings.last().cloned();
                self.source = load.source;
                if load.hash == self.effective_hash {
                    return false; // same runtime content (e.g. static edit/touch)
                }
                self.effective = load.config;
                self.effective_hash = load.hash;
                self.accepted_reloads += 1;
                true
            }
            Err(e) => {
                // OTel lesson: invalid keeps the OLD value, WARN names the
                // problem; the process never exits on config errors.
                tracing::warn!("diag.runtime reload rejected, keeping previous: {e}");
                self.last_warning = Some(format!("diag.runtime reload rejected: {e}"));
                self.rejected_reloads += 1;
                false
            }
        }
    }

    /// The effective config (the value to serve).
    pub fn effective(&self) -> &DiagRuntimeConfig {
        &self.effective
    }

    /// Effectiveness probe: hash of the accepted runtime config content.
    pub fn effective_hash(&self) -> u64 {
        self.effective_hash
    }

    /// Where the effective runtime config came from.
    pub fn source(&self) -> RuntimeSource {
        self.source
    }

    /// Last warning emitted by startup/poll (deterministic test seam; logs go
    /// through tracing as well).
    pub fn last_warning(&self) -> Option<&str> {
        self.last_warning.as_deref()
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
    fn absent_main_loads_defaults() {
        let dir = tmpdir();
        let main = dir.join("host.yaml");
        let mut w = RuntimeWatch::load_main(&main, Some(&dir.join("diag.runtime.yaml")));
        assert_eq!(w.effective(), &DiagRuntimeConfig::default());
        assert_eq!(w.source(), RuntimeSource::Startup);
        assert!(!w.poll_once());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn change_is_picked_up_next_cycle() {
        let dir = tmpdir();
        let main = dir.join("host.yaml");
        write_atomic(&main, "diag:\n  runtime:\n    log_level: info\n    sample_interval_secs: 1\n");
        let mut w = RuntimeWatch::load_main(&main, None);
        assert_eq!(w.effective().log_level, "info");
        assert_eq!(w.source(), RuntimeSource::File);

        settle_mtime();
        write_atomic(&main, "diag:\n  runtime:\n    log_level: debug\n    sample_interval_secs: 1\n");
        let changed = w.poll_once();
        assert!(changed, "second-level pickup works");
        assert_eq!(w.effective().log_level, "debug");
        assert_eq!(w.accepted_reloads, 1);
        assert_eq!(w.effective_hash(), hash_config(w.effective()));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn static_edit_does_not_trigger_runtime_reload() {
        let dir = tmpdir();
        let main = dir.join("host.yaml");
        write_atomic(
            &main,
            "diag:\n  quota_bytes: 4294967296\n  runtime:\n    log_level: info\n",
        );
        let mut w = RuntimeWatch::load_main(&main, None);
        let before = w.effective_hash();
        settle_mtime();
        write_atomic(
            &main,
            "diag:\n  quota_bytes: 5000000000\n  runtime:\n    log_level: info\n",
        );
        assert!(!w.poll_once(), "same runtime content is not a reload");
        assert_eq!(w.effective_hash(), before);
        assert_eq!(w.accepted_reloads, 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn live_invalid_runtime_keeps_previous() {
        let dir = tmpdir();
        let main = dir.join("host.yaml");
        write_atomic(&main, "diag:\n  runtime:\n    log_level: info\n");
        let mut w = RuntimeWatch::load_main(&main, None);

        settle_mtime();
        write_atomic(&main, "diag:\n  runtime:\n    sample_interval_secs: 0\n");
        assert!(!w.poll_once(), "rejected change must not swap");
        assert_eq!(w.effective().log_level, "info", "old value kept");
        assert_eq!(w.rejected_reloads, 1);
        let warning = w.last_warning().unwrap_or_default();
        assert!(
            warning.contains("sample_interval_secs"),
            "warning names the field: {warning}"
        );
        assert!(!w.poll_once(), "unchanged invalid file is not re-processed");
        assert_eq!(w.rejected_reloads, 1, "rejection is counted once per content change");

        settle_mtime();
        write_atomic(&main, "diag:\n  runtime:\n    unknown_key: 1\n");
        assert!(!w.poll_once());
        assert_eq!(w.rejected_reloads, 2);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn same_content_touch_is_not_a_reload() {
        let dir = tmpdir();
        let main = dir.join("host.yaml");
        write_atomic(&main, "diag:\n  runtime:\n    log_level: info\n");
        let mut w = RuntimeWatch::load_main(&main, None);

        settle_mtime();
        write_atomic(&main, "diag:\n  runtime:\n    log_level: info\n"); // same content, new mtime
        assert!(!w.poll_once(), "hash-identical content is not a reload");
        assert_eq!(w.accepted_reloads, 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn startup_invalid_runtime_defaults_and_warns() {
        let dir = tmpdir();
        let main = dir.join("host.yaml");
        write_atomic(&main, "diag:\n  runtime:\n    sample_interval_secs: 0\n");
        let w = RuntimeWatch::load_main(&main, None);
        assert_eq!(w.effective(), &DiagRuntimeConfig::default());
        assert_eq!(w.source(), RuntimeSource::Startup);
        let warning = w.last_warning().unwrap_or_default();
        assert!(warning.contains("invalid at startup"), "warn present: {warning}");
        assert!(warning.contains("sample_interval_secs"), "warn names field: {warning}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn startup_invalid_defaults_recovers_when_file_is_fixed() {
        let dir = tmpdir();
        let main = dir.join("host.yaml");
        write_atomic(&main, "diag:\n  runtime:\n    sample_interval_secs: 0\n"); // invalid at startup
        let mut w = RuntimeWatch::load_main(&main, None);
        assert_eq!(w.effective(), &DiagRuntimeConfig::default());
        assert!(!w.poll_once(), "invalid startup file must be rejected");
        assert_eq!(w.rejected_reloads, 1);

        settle_mtime();
        write_atomic(&main, "diag:\n  runtime:\n    log_level: debug\n");
        assert!(w.poll_once(), "fixed config must hot-reload");
        assert_eq!(w.effective().log_level, "debug");
        assert_eq!(w.accepted_reloads, 1);
        assert_eq!(w.rejected_reloads, 1, "fix must not add rejections");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn legacy_runtime_file_fallback_warns() {
        let dir = tmpdir();
        let main = dir.join("host.yaml");
        let legacy = dir.join("diag.runtime.yaml");
        write_atomic(&main, "version: 1\ndiag:\n  enabled: true\n");
        write_atomic(&legacy, "log_level: debug\nsample_interval_secs: 2\n");
        let mut w = RuntimeWatch::load_main(&main, Some(&legacy));
        assert_eq!(w.effective().log_level, "debug");
        assert_eq!(w.effective().sample_interval_secs, 2);
        assert_eq!(w.source(), RuntimeSource::LegacyFile);
        let warning = w.last_warning().unwrap_or_default();
        assert!(warning.contains("deprecated"), "deprecation warn: {warning}");
        assert!(!w.poll_once());

        // Fixing the legacy file still hot-reloads through the fallback.
        settle_mtime();
        write_atomic(&legacy, "log_level: warn\nsample_interval_secs: 2\n");
        assert!(w.poll_once());
        assert_eq!(w.effective().log_level, "warn");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn main_and_legacy_runtime_conflict_uses_main_and_warns() {
        let dir = tmpdir();
        let main = dir.join("host.yaml");
        let legacy = dir.join("diag.runtime.yaml");
        write_atomic(&main, "diag:\n  runtime:\n    log_level: debug\n");
        write_atomic(&legacy, "log_level: warn\n");
        let w = RuntimeWatch::load_main(&main, Some(&legacy));
        assert_eq!(w.effective().log_level, "debug", "main config wins");
        assert_eq!(w.source(), RuntimeSource::File);
        let warning = w.last_warning().unwrap_or_default();
        assert!(warning.contains("conflict"), "conflict warn: {warning}");
        assert!(warning.contains("diag.runtime.yaml"), "names legacy: {warning}");
        std::fs::remove_dir_all(&dir).ok();
    }
}
