//! Production [`WardenFs`] over the diag dir + guarded text logs.
//!
//! Moved from `host-diag` (R4-5, ruling 3=A): trait and production impl live
//! together so the server profile (Phase S) can reuse the same implementation.

use std::path::{Path, PathBuf};

use crate::artifacts::{is_owned_regular_file, is_sealed_bundle};
use crate::free_bytes_of;
use crate::paths::{evidence_dir_path, path_is_within};
use crate::warden::{WardenFs, is_locked, lock_path};

/// Path of the nth rotated generation `<path>.<n>` (janitor `.1`, warden scan).
pub fn rotated_path(p: &Path, n: u32) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(format!(".{n}"));
    PathBuf::from(s)
}

/// Production WardenFs over the diag dir.
pub struct FsWarden {
    pub diag_dir: PathBuf,
    /// Text-log paths to guard (production: the `[apps.logs]` files).
    pub text_paths: Vec<PathBuf>,
}

impl FsWarden {
    /// W5: is `path` inside a root this warden owns — the diag dir, or a
    /// guarded text-log path or one of its rotated generations? A listing bug
    /// must not become "deleted a system file".
    fn owns(&self, path: &Path) -> bool {
        // S7: compliance evidence dir is a forbidden whitelist root (canonical).
        if path_is_within(path, &evidence_dir_path()) {
            return false;
        }
        if path.starts_with(&self.diag_dir) {
            return true;
        }
        self.text_paths.iter().any(|tp| {
            if path == tp.as_path() {
                return true;
            }
            // T-3 (ruling 2026-12-11): a rotated generation is "same directory +
            // <log name>.<digits>" (W5's prefix comparison). The old 1..=6 cap
            // silently refused generation 7+, so the ladder deleted unlocked mcap
            // while the cheapest evidence survived.
            let (Some(dir), Some(tp_dir), Some(name), Some(tp_name)) =
                (path.parent(), tp.parent(), path.file_name(), tp.file_name())
            else {
                return false;
            };
            if dir != tp_dir {
                return false;
            }
            let (name, tp_name) = (name.to_string_lossy(), tp_name.to_string_lossy());
            name.strip_prefix(tp_name.as_ref()).and_then(|rest| rest.strip_prefix('.')).is_some_and(
                |digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()),
            )
        })
    }
}

impl WardenFs for FsWarden {
    fn free_bytes(&self) -> u64 {
        free_bytes_of(&self.diag_dir)
    }
    fn text_old_files(&self) -> Vec<(PathBuf, u64)> {
        let mut out = Vec::new();
        for p in &self.text_paths {
            // N2: scan upward to the first gap (with a safety cap) instead of a
            // hardcoded 1..=6, so generations beyond 6 are not invisible to the
            // floor ladder's step ①.
            let mut g = 1u32;
            while g <= 64 {
                let gen_file = rotated_path(p, g);
                match std::fs::metadata(&gen_file) {
                    Ok(m) => out.push((gen_file, m.len())),
                    Err(_) => break, // generations are contiguous — a gap ends the scan
                }
                g += 1;
            }
        }
        out
    }
    fn text_current_files(&self) -> Vec<(PathBuf, u64)> {
        self.text_paths
            .iter()
            .filter_map(|p| std::fs::metadata(p).ok().map(|m| (p.clone(), m.len())))
            .collect()
    }
    fn mcap_slices(&self) -> Vec<(PathBuf, u64, bool)> {
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.diag_dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if path_is_within(&p, &evidence_dir_path()) {
                    continue;
                }
                if p.extension().and_then(|e| e.to_str()) == Some("mcap")
                    && !p.file_name().unwrap_or_default().to_string_lossy().ends_with(".tmp")
                    && is_owned_regular_file(&p)
                {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    let locked = is_locked(&p) && is_owned_regular_file(&lock_path(&p));
                    out.push((p, size, locked));
                }
            }
        }
        out.sort_by_key(|(p, _, _)| {
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
        });
        out
    }
    fn delete(&self, path: &Path) -> std::io::Result<()> {
        // W5: refuse to delete anything outside the roots we own.
        if !self.owns(path) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("refusing to delete outside owned roots: {}", path.display()),
            ));
        }
        std::fs::remove_file(path)
    }
    fn clear_text_current(&self, path: &Path) -> std::io::Result<()> {
        // N1: this step must CLEAR (free space under floor pressure), not cap.
        // janitor_cycle is cap-oriented (`size <= max_bytes` returns early), so
        // a small file freed nothing. Truncate instead: frees immediately and
        // does not depend on the writer's per-line reopen.
        let f = std::fs::OpenOptions::new().write(true).open(path)?;
        f.set_len(0)?;
        Ok(())
    }

    fn bundle_dirs(&self) -> Vec<(PathBuf, u64)> {
        let mut out = Vec::new();
        let Ok(rd) = std::fs::read_dir(&self.diag_dir) else { return out };
        for e in rd.flatten() {
            let p = e.path();
            if !is_sealed_bundle(&p) || path_is_within(&p, &evidence_dir_path()) {
                continue;
            }
            let size = unique_dir_bytes(&p);
            out.push((p, size));
        }
        out.sort_by_key(|(p, _)| {
            std::fs::symlink_metadata(p)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
        });
        out
    }

    fn delete_bundle(&self, path: &Path) -> std::io::Result<()> {
        if !path.starts_with(&self.diag_dir) || !is_sealed_bundle(path) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("refusing to delete unowned bundle {}", path.display()),
            ));
        }
        std::fs::remove_dir_all(path)
    }

    fn quota_used_bytes(&self) -> Option<u64> {
        // Unified all-artifact accounting: every regular file under out_dir
        // (slices/temp files/bundle members/other artifacts), deduped by
        // (dev, ino) so hardlinked locked slices are charged once.
        Some(unique_tree_bytes(&self.diag_dir))
    }
}

fn unique_dir_bytes(dir: &Path) -> u64 {
    unique_tree_bytes(dir)
}

fn unique_tree_bytes(root: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::collections::HashSet;
        use std::os::unix::fs::MetadataExt;
        let mut seen: HashSet<(u64, u64)> = HashSet::new();
        let mut stack = vec![root.to_path_buf()];
        let mut total = 0u64;
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
                if meta.file_type().is_symlink() {
                    continue;
                }
                if meta.is_dir() {
                    stack.push(p);
                } else if meta.is_file() && seen.insert((meta.dev(), meta.ino())) {
                    total = total.saturating_add(meta.len());
                }
            }
        }
        total
    }
    #[cfg(not(unix))]
    {
        let mut total = 0u64;
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
                if meta.is_dir() {
                    stack.push(p);
                } else if meta.is_file() {
                    total = total.saturating_add(meta.len());
                }
            }
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::warden::{WardenParams, run_retention_pass};

    fn warden(diag: &str, texts: &[&str]) -> FsWarden {
        FsWarden {
            diag_dir: PathBuf::from(diag),
            text_paths: texts.iter().map(PathBuf::from).collect(),
        }
    }

    #[test]
    fn owns_the_diag_dir_and_any_rotation_beyond_six() {
        let w = warden("/d", &["/l/host-agent.out.log"]);
        assert!(w.owns(Path::new("/d/20200101-120000-000001.mcap")), "diag dir is owned");
        assert!(w.owns(Path::new("/l/host-agent.out.log")), "the live file is owned");
        assert!(w.owns(Path::new("/l/host-agent.out.log.1")), "generation 1");
        // T-3 regression: the old 1..=6 cap refused these, so the ladder
        // deleted unlocked mcap while the cheapest evidence survived.
        assert!(w.owns(Path::new("/l/host-agent.out.log.7")), "generation 7 must be owned");
        assert!(w.owns(Path::new("/l/host-agent.out.log.42")), "any digit count");
    }

    #[test]
    fn refuses_paths_that_only_look_like_rotations() {
        let w = warden("/d", &["/l/host-agent.out.log"]);
        // reverse assertions: ownership is a name shape, not a loose prefix
        assert!(!w.owns(Path::new("/l/host-agent.out.log.bak")), ".bak is not a generation");
        assert!(!w.owns(Path::new("/l/host-agent.out.log.1.tmp")), "suffix after digits");
        assert!(!w.owns(Path::new("/l/host-agent.out.logs.1")), "name must match exactly");
        assert!(!w.owns(Path::new("/l/host-agent.out.log.")), "empty generation");
        assert!(!w.owns(Path::new("/l/host-agent.out.log.x1")), "non-digit generation");
        assert!(!w.owns(Path::new("/other/host-agent.out.log.1")), "different directory");
        assert!(!w.owns(Path::new("/etc/passwd")), "unrelated file");
    }

    #[test]
    fn rotated_path_appends_generation_suffix() {
        assert_eq!(rotated_path(Path::new("/l/a.log"), 1), PathBuf::from("/l/a.log.1"));
        assert_eq!(rotated_path(Path::new("/l/a.log"), 42), PathBuf::from("/l/a.log.42"));
    }
    #[test]
    fn quota_accounting_dedups_hardlinked_bundle_and_deletes_bundle_after_slices() {
        let tmp = tempfile::tempdir().unwrap();
        let diag = tmp.path().join("diag");
        std::fs::create_dir_all(&diag).unwrap();
        // one unlocked slice (1000B) and one locked slice (500B) hardlinked into a sealed bundle
        let u = diag.join("20200101-000000-000001.mcap");
        let l = diag.join("20200101-000000-000002.mcap");
        std::fs::write(&u, vec![0u8; 1000]).unwrap();
        std::fs::write(&l, vec![0u8; 500]).unwrap();
        std::fs::write(lock_path(&l), b"locked_at=1").unwrap();
        let bundle = diag.join("bundle-1");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::hard_link(&l, bundle.join("20200101-000000-000002.mcap")).unwrap();
        std::fs::write(bundle.join(crate::artifacts::BUNDLE_COMPLETE_MARKER), b"ok").unwrap();
        let w = FsWarden { diag_dir: diag.clone(), text_paths: vec![] };
        // unique bytes = 1000 + 500 (+ bundle marker 2) = 1502, not 2000+
        let used = w.quota_used_bytes().unwrap();
        assert!((1500..1600).contains(&used), "used={used}");
        // quota lower than total: unlocked slice goes first; locked survives
        let params = WardenParams {
            quota_bytes: 600,
            retention_secs: u64::MAX,
            lock_budget_bytes: u64::MAX,
            floor_bytes: 0,
        };
        let rep = run_retention_pass(&w, &params);
        assert_eq!(rep.mcap_deleted, 1);
        assert!(l.exists(), "locked slice must survive");
        assert!(!u.exists());
    }

    #[test]
    fn evidence_dir_is_never_owned_or_deleted() {
        let tmp = tempfile::tempdir().unwrap();
        let ev = tmp.path().join("ev");
        std::fs::create_dir_all(&ev).unwrap();
        let f = ev.join("x.mcap");
        std::fs::write(&f, b"secret-evidence").unwrap();
        let w = FsWarden { diag_dir: tmp.path().to_path_buf(), text_paths: vec![] };
        // Temporarily route evidence dir to this temp path via env (same process test).
        // SAFETY: test-local env mutation under a single test; restore after.
        let old = std::env::var_os("MEDIASERVO_EVIDENCE_DIR");
        unsafe { std::env::set_var("MEDIASERVO_EVIDENCE_DIR", &ev) };
        assert!(!w.owns(&f));
        assert!(w.delete(&f).is_err());
        assert!(f.exists());
        match old {
            Some(v) => unsafe { std::env::set_var("MEDIASERVO_EVIDENCE_DIR", v) },
            None => unsafe { std::env::remove_var("MEDIASERVO_EVIDENCE_DIR") },
        }
    }
}
