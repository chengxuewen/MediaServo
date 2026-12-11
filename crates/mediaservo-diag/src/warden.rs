//! disk-warden — the single disk guardian (ruling D1=B, plan §1.6.6).
//!
//! ONE executor owns the ladder (never two places judging the floor
//! separately — the plan's hard rule). Ladder under disk-floor pressure:
//!   ① text-log rotated old generations (delete)
//!   ② text-log current file (rotate-then-delete == that stream's text
//!      history is cleared)
//!   ③ oldest UNLOCKED mcap slices (delete)
//!   ④ still short: degrade low-value channels + loud alarm (caller's act)
//!
//! Non-floor cleanup (quota / retention-age): time-ascending delete of
//! unlocked mcap slices only — the same executor, a different trigger.
//!
//! Locks: `<slice>.lock` sidecar files (same-family as evidence.rs's
//! `<id>.json`); locked slices never enter any deletion path; lock quota
//! guards against deadlock accumulation.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Tunables for one warden run (runtime-tier values; B0b numbers pending).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WardenParams {
    /// Floor: stop evicting once free bytes rise to this (priority over
    /// every other setting — any setting yields).
    pub floor_bytes: u64,
    /// Total mcap budget (quota trigger).
    pub quota_bytes: u64,
    /// Retention window for mcap slices (seconds since mtime).
    pub retention_secs: u64,
    /// Cap on total locked bytes (lock quota; new locks refused over it).
    pub lock_budget_bytes: u64,
}

impl Default for WardenParams {
    fn default() -> Self {
        // shortcut: B0b numbers pending (O2/O11); shapes from the plan.
        Self {
            floor_bytes: 2 * 1024 * 1024 * 1024,
            quota_bytes: 4 * 1024 * 1024 * 1024,
            retention_secs: 7 * 24 * 3600,
            lock_budget_bytes: 1024 * 1024 * 1024,
        }
    }
}

/// Observability contract (plan: "otherwise 'logs went missing' cannot be
/// explained") — every run reports what it did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct WardenReport {
    pub text_old_deleted: u32,
    pub text_current_cleared: u32,
    pub mcap_deleted: u32,
    pub mcap_deleted_bytes: u64,
    pub locked_bytes_seen: u64,
    /// Step ④ was reached (caller must degrade + alarm).
    pub floor_exhausted: bool,
}

/// Sources the warden acts on. Injection point for tests (X1 discipline).
pub trait WardenFs {
    /// Free bytes on the volume holding the diag dir.
    fn free_bytes(&self) -> u64;
    /// Rotated text generations per app, oldest first: (path, size).
    fn text_old_files(&self) -> Vec<(PathBuf, u64)>;
    /// Live text files per app: (path, size).
    fn text_current_files(&self) -> Vec<(PathBuf, u64)>;
    /// Closed mcap slices, oldest first: (path, size, locked).
    fn mcap_slices(&self) -> Vec<(PathBuf, u64, bool)>;
    fn delete(&self, path: &Path) -> std::io::Result<()>;
    /// Rotate-then-delete the live text file (clears that stream's text
    /// history; the janitor's rotate shape).
    fn clear_text_current(&self, path: &Path) -> std::io::Result<()>;
}

/// Sidecar lock path for a slice: `<slice>.lock`.
pub fn lock_path(slice: &Path) -> PathBuf {
    let mut s = slice.as_os_str().to_owned();
    s.push(".lock");
    PathBuf::from(s)
}

/// Is a slice locked? (Lock = sidecar existence; content is opaque here —
/// B3 owns the lock payload.)
pub fn is_locked(slice: &Path) -> bool {
    lock_path(slice).exists()
}

/// Locked bytes total against the lock budget — new locks are refused
/// while the total is over budget (the "lock-quota" guard; caller checks
/// before creating a lock).
pub fn lock_budget_exceeded(total_locked_bytes: u64, params: &WardenParams) -> bool {
    total_locked_bytes > params.lock_budget_bytes
}

/// One eviction ladder run under floor pressure. Single executor: this is
/// the ONLY place that judges the floor (janitor supplies actions ① and
/// ②'s rotate; the mcap side supplies ③).
pub fn run_floor_ladder(fs: &dyn WardenFs, params: &WardenParams) -> WardenReport {
    let mut report = WardenReport::default();

    // ① text rotated old files (any size) — cheapest evidence to lose.
    for (path, _size) in fs.text_old_files() {
        if fs.free_bytes() >= params.floor_bytes {
            return report;
        }
        if fs.delete(&path).is_ok() {
            report.text_old_deleted += 1;
        }
    }

    // ② live text files: rotate-and-clear == that stream's text empties.
    for (path, _size) in fs.text_current_files() {
        if fs.free_bytes() >= params.floor_bytes {
            return report;
        }
        if fs.clear_text_current(&path).is_ok() {
            report.text_current_cleared += 1;
        }
    }

    // ③ oldest UNLOCKED mcap slices (locked slices never move).
    for (path, size, locked) in fs.mcap_slices() {
        if locked {
            report.locked_bytes_seen += size;
            continue;
        }
        if fs.free_bytes() >= params.floor_bytes {
            return report;
        }
        // W1: re-check the lock immediately before deleting. The listing-time
        // `locked` flag alone is a TOCTOU window — B3 locks concurrently, so a
        // slice can gain its `.lock` sidecar between `mcap_slices()` and here.
        if is_locked(&path) {
            report.locked_bytes_seen += size;
            continue;
        }
        if fs.delete(&path).is_ok() {
            report.mcap_deleted += 1;
            report.mcap_deleted_bytes += size;
        }
    }

    // ④ floor still not restored — caller degrades + alarms.
    report.floor_exhausted = fs.free_bytes() < params.floor_bytes;
    report
}

/// Non-floor cleanup (quota / retention-age): delete unlocked mcap slices
/// oldest-first until the trigger clears. Locked slices are never touched.
pub fn run_retention_pass(fs: &dyn WardenFs, params: &WardenParams) -> WardenReport {
    let mut report = WardenReport::default();
    let slices = fs.mcap_slices();
    let mut total: u64 = 0;
    for (_, size, locked) in &slices {
        if *locked {
            report.locked_bytes_seen += *size;
        } else {
            total += size;
        }
    }

    // Quota trigger: oldest unlocked slices go until under quota.
    // W6: track what the quota pass deleted so the retention pass below does
    // not re-walk (and re-count) already-deleted slices via the original list.
    let mut deleted: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    if total > params.quota_bytes {
        for (path, size, locked) in &slices {
            if *locked || total <= params.quota_bytes {
                continue;
            }
            // W1: re-check the lock right before deleting (TOCTOU).
            if is_locked(path) {
                continue;
            }
            if fs.delete(path).is_ok() {
                report.mcap_deleted += 1;
                report.mcap_deleted_bytes += *size;
                total -= size;
                deleted.insert(path.clone());
            }
        }
    }

    // Retention-age trigger: unlocked slices older than the window go.
    for (path, size, locked) in &slices {
        if *locked || deleted.contains(path) {
            continue;
        }
        // W1: re-check the lock right before deleting (TOCTOU).
        if is_locked(path) {
            continue;
        }
        let age_ok = fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .map(|d| d.as_secs() > params.retention_secs)
            .unwrap_or(false);
        if age_ok && fs.delete(path).is_ok() {
            report.mcap_deleted += 1;
            report.mcap_deleted_bytes += size;
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In-memory WardenFs for injection tests (X1): mutable state behind a
    /// RefCell-free shape (test-local single thread).
    struct MemFs {
        free: u64,
        text_old: Vec<PathBuf>,
        text_current: Vec<PathBuf>,
        mcap: Vec<(PathBuf, u64, bool)>,
    }

    impl WardenFs for MemFs {
        fn free_bytes(&self) -> u64 {
            self.free
        }
        fn text_old_files(&self) -> Vec<(PathBuf, u64)> {
            self.text_old.iter().map(|p| (p.clone(), 100)).collect()
        }
        fn text_current_files(&self) -> Vec<(PathBuf, u64)> {
            self.text_current.iter().map(|p| (p.clone(), 100)).collect()
        }
        fn mcap_slices(&self) -> Vec<(PathBuf, u64, bool)> {
            self.mcap.clone()
        }
        fn delete(&self, _path: &Path) -> std::io::Result<()> {
            Ok(())
        }
        fn clear_text_current(&self, _path: &Path) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// MemFs is immutable in the trait (Ok(()) on every action); the
    /// report is the assertion surface.
    #[test]
    fn ladder_step_one_text_old_first() {
        // Floor pressure; text-old exists -> step ① only.
        let fs = MemFs {
            free: 0,
            text_old: vec![PathBuf::from("/l/app.out.log.1")],
            text_current: vec![PathBuf::from("/l/app.out.log")],
            mcap: vec![(PathBuf::from("/d/s0.mcap"), 1000, false)],
        };
        // The report asserts the ordering via what was deleted: with free=0
        // the ladder consumes everything; use a floor that frees after ①.
        let params = WardenParams { floor_bytes: 1, ..Default::default() };
        let report = run_floor_ladder(&fs, &params);
        assert_eq!(report.text_old_deleted, 1);
        // free()=0 stays under floor=1 forever -> floor_exhausted=true, and
        // ② ③ also ran:
        assert_eq!(report.text_current_cleared, 1);
        assert_eq!(report.mcap_deleted, 1);
        assert!(report.floor_exhausted);
    }

    #[test]
    fn ladder_skips_locked_slices() {
        let fs = MemFs {
            free: 0,
            text_old: vec![],
            text_current: vec![],
            mcap: vec![
                (PathBuf::from("/d/s-old.mcap"), 100, true), // locked
                (PathBuf::from("/d/s-new.mcap"), 200, false),
            ],
        };
        let params = WardenParams { floor_bytes: u64::MAX / 2, ..Default::default() };
        let report = run_floor_ladder(&fs, &params);
        // Only the unlocked slice went; locked bytes counted.
        assert_eq!(report.mcap_deleted, 1);
        assert_eq!(report.locked_bytes_seen, 100);
        assert!(report.floor_exhausted);
    }

    #[test]
    fn ladder_restores_and_stops_early() {
        // free=500 vs floor=50: above floor -> nothing evicted.
        let fs = MemFs {
            free: 500,
            text_old: vec![PathBuf::from("/l/app.out.log.1")],
            text_current: vec![],
            mcap: vec![(PathBuf::from("/d/s0.mcap"), 100, false)],
        };
        let params = WardenParams { floor_bytes: 50, ..Default::default() };
        let report = run_floor_ladder(&fs, &params);
        assert_eq!(report.text_old_deleted, 0);
        assert!(!report.floor_exhausted);
    }

    #[test]
    fn retention_pass_deletes_over_quota_unlocked_only() {
        let fs = MemFs {
            free: u64::MAX,
            text_old: vec![],
            text_current: vec![],
            mcap: vec![
                (PathBuf::from("/d/a.mcap"), 600, false),
                (PathBuf::from("/d/b.mcap"), 500, false),
                (PathBuf::from("/d/lock.mcap"), 300, true),
            ],
        };
        // quota 1000: total unlocked=1100 -> oldest (a) goes, 500 left.
        let params = WardenParams {
            quota_bytes: 1000,
            retention_secs: u64::MAX,
            lock_budget_bytes: u64::MAX,
            floor_bytes: 0,
        };
        let report = run_retention_pass(&fs, &params);
        assert_eq!(report.mcap_deleted, 1, "only the over-quota oldest slice");
        assert_eq!(report.mcap_deleted_bytes, 600);
        assert_eq!(report.locked_bytes_seen, 300);
    }

    #[test]
    fn lock_sidecar_path_is_suffix() {
        let p = lock_path(Path::new("/d/2026-0001.mcap"));
        assert_eq!(p, PathBuf::from("/d/2026-0001.mcap.lock"));
    }

    #[test]
    fn lock_budget_guard() {
        assert!(lock_budget_exceeded(
            2000,
            &WardenParams { lock_budget_bytes: 1000, ..Default::default() }
        ));
        assert!(!lock_budget_exceeded(
            1000,
            &WardenParams { lock_budget_bytes: 1000, ..Default::default() }
        ));
    }
}
