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
    pub bundles_deleted: u32,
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
    /// Sealed bundle dirs oldest-first: (path, size). Default empty for
    /// injected test backends without bundles.
    fn bundle_dirs(&self) -> Vec<(PathBuf, u64)> {
        Vec::new()
    }
    fn delete_bundle(&self, path: &Path) -> std::io::Result<()> {
        fs::remove_dir_all(path)
    }
    /// Unified all-artifact quota usage (hardlink inode-deduped); None falls
    /// back to slice-byte accounting for injected test backends.
    fn quota_used_bytes(&self) -> Option<u64> {
        None
    }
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

/// W2: the floor has absolute priority, so an unreachable floor makes every
/// ladder run delete all text and all unlocked mcap. Refuse a floor that
/// cannot be reached: it must leave at least half the volume free-able
/// (`floor_bytes <= total_bytes / 2`). `total_bytes == 0` means the volume
/// size is unresolvable, so the check is skipped (same honesty semantics as
/// `free_bytes_of`).
pub fn check_floor_reachable(floor_bytes: u64, total_bytes: u64) -> Result<(), String> {
    if total_bytes == 0 {
        return Ok(());
    }
    let ceiling = total_bytes / 2;
    if floor_bytes > ceiling {
        return Err(format!(
            "floor_bytes {floor_bytes} exceeds half the volume ({ceiling} of {total_bytes}); \
             an unreachable floor makes the ladder delete all text and all unlocked mcap on every run"
        ));
    }
    Ok(())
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
    let mut slice_total: u64 = 0;
    for (_, size, _locked) in &slices {
        slice_total += *size;
    }
    let mut total = fs.quota_used_bytes().unwrap_or(slice_total);
    for (_, size, locked) in &slices {
        if *locked {
            report.locked_bytes_seen += *size;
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
                total = fs.quota_used_bytes().unwrap_or_else(|| total.saturating_sub(*size));
                deleted.insert(path.clone());
            }
        }
        // Still over quota after unlocked slices: oldest sealed bundles are
        // derived artifacts and go next (source locked slices stay).
        if total > params.quota_bytes {
            for (path, size) in fs.bundle_dirs() {
                if total <= params.quota_bytes {
                    break;
                }
                if fs.delete_bundle(&path).is_ok() {
                    report.bundles_deleted += 1;
                    total = fs.quota_used_bytes().unwrap_or_else(|| total.saturating_sub(size));
                }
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

    /// Faithful in-memory WardenFs (W3/W4): `delete`/`clear_text_current`
    /// actually free space, so the ladder's stop-early and cheapest-first
    /// properties are testable. Interior mutability because the trait takes
    /// `&self` (test-local, single thread).
    struct MemFs {
        state: std::cell::RefCell<MemState>,
    }

    struct MemState {
        free: u64,
        text_old: Vec<(PathBuf, u64)>,
        text_current: Vec<(PathBuf, u64)>,
        mcap: Vec<(PathBuf, u64, bool)>,
    }

    impl MemFs {
        fn new(
            free: u64,
            text_old: Vec<(PathBuf, u64)>,
            text_current: Vec<(PathBuf, u64)>,
            mcap: Vec<(PathBuf, u64, bool)>,
        ) -> Self {
            Self { state: std::cell::RefCell::new(MemState { free, text_old, text_current, mcap }) }
        }
    }

    impl WardenFs for MemFs {
        fn free_bytes(&self) -> u64 {
            self.state.borrow().free
        }
        fn text_old_files(&self) -> Vec<(PathBuf, u64)> {
            self.state.borrow().text_old.clone()
        }
        fn text_current_files(&self) -> Vec<(PathBuf, u64)> {
            self.state.borrow().text_current.clone()
        }
        fn mcap_slices(&self) -> Vec<(PathBuf, u64, bool)> {
            self.state.borrow().mcap.clone()
        }
        fn delete(&self, path: &Path) -> std::io::Result<()> {
            let mut st = self.state.borrow_mut();
            if let Some(pos) = st.mcap.iter().position(|(p, _, _)| p == path) {
                let (_, size, _) = st.mcap.remove(pos);
                st.free = st.free.saturating_add(size);
                return Ok(());
            }
            if let Some(pos) = st.text_old.iter().position(|(p, _)| p == path) {
                let (_, size) = st.text_old.remove(pos);
                st.free = st.free.saturating_add(size);
                return Ok(());
            }
            Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no such file"))
        }
        fn clear_text_current(&self, path: &Path) -> std::io::Result<()> {
            let mut st = self.state.borrow_mut();
            if let Some(pos) = st.text_current.iter().position(|(p, _)| p == path) {
                let (_, size) = st.text_current.remove(pos);
                st.free = st.free.saturating_add(size);
            }
            Ok(())
        }
    }

    /// W3: deleting the one text-old file restores the floor, so the ladder must
    /// stop after step ① -- current text and mcap stay untouched (no over-delete).
    #[test]
    fn ladder_stops_when_text_old_restores_the_floor() {
        let fs = MemFs::new(
            0,
            vec![(PathBuf::from("/l/app.out.log.1"), 100)],
            vec![(PathBuf::from("/l/app.out.log"), 100)],
            vec![(PathBuf::from("/d/s0.mcap"), 1000, false)],
        );
        let params = WardenParams { floor_bytes: 1, ..Default::default() };
        let report = run_floor_ladder(&fs, &params);
        assert_eq!(report.text_old_deleted, 1, "cheapest evidence goes first");
        assert_eq!(report.text_current_cleared, 0, "current text untouched once floor restored");
        assert_eq!(report.mcap_deleted, 0, "mcap untouched once floor restored");
        assert!(!report.floor_exhausted, "floor was restored");
    }

    /// W4: when the floor needs more than step ① can give, the order is
    /// text-old -> current text -> mcap (mcap is the last resort).
    #[test]
    fn ladder_order_is_text_old_then_current_then_mcap() {
        let fs = MemFs::new(
            0,
            vec![(PathBuf::from("/l/app.out.log.1"), 100)],
            vec![(PathBuf::from("/l/app.out.log"), 100)],
            vec![(PathBuf::from("/d/s0.mcap"), 1000, false)],
        );
        // floor 150: text-old alone (100) is not enough -> step ② runs; after
        // ② free=200 >= 150 so mcap is never touched.
        let params = WardenParams { floor_bytes: 150, ..Default::default() };
        let report = run_floor_ladder(&fs, &params);
        assert_eq!(report.text_old_deleted, 1);
        assert_eq!(report.text_current_cleared, 1, "step ② only after ① is exhausted");
        assert_eq!(report.mcap_deleted, 0, "mcap is the last resort");
        assert!(!report.floor_exhausted);
    }

    #[test]
    fn ladder_skips_locked_slices() {
        let fs = MemFs::new(
            0,
            vec![],
            vec![],
            vec![
                (PathBuf::from("/d/s-old.mcap"), 100, true), // locked
                (PathBuf::from("/d/s-new.mcap"), 200, false),
            ],
        );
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
        let fs = MemFs::new(
            500,
            vec![(PathBuf::from("/l/app.out.log.1"), 100)],
            vec![],
            vec![(PathBuf::from("/d/s0.mcap"), 100, false)],
        );
        let params = WardenParams { floor_bytes: 50, ..Default::default() };
        let report = run_floor_ladder(&fs, &params);
        assert_eq!(report.text_old_deleted, 0);
        assert!(!report.floor_exhausted);
    }

    #[test]
    fn retention_pass_deletes_over_quota_unlocked_only() {
        let fs = MemFs::new(
            u64::MAX,
            vec![],
            vec![],
            vec![
                (PathBuf::from("/d/a.mcap"), 600, false),
                (PathBuf::from("/d/b.mcap"), 500, false),
                (PathBuf::from("/d/lock.mcap"), 300, true),
            ],
        );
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
        let p = lock_path(Path::new("/d/20200101-120000-000002.mcap"));
        assert_eq!(p, PathBuf::from("/d/20200101-120000-000002.mcap.lock"));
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

    /// W2: an unreachable floor must be refused, not silently accepted -- it
    /// would make every ladder run delete all text and all unlocked mcap.
    #[test]
    fn floor_reachability_guard() {
        // total 100 -> floor must be <= 50.
        assert!(check_floor_reachable(50, 100).is_ok());
        assert!(check_floor_reachable(51, 100).is_err(), "floor over half the volume is refused");
        // floor bigger than the whole disk is the catastrophic case.
        assert!(check_floor_reachable(2 * 1024 * 1024 * 1024, 1024 * 1024 * 1024).is_err());
        // unresolvable volume size -> skip the check (free_bytes_of honesty).
        assert!(check_floor_reachable(u64::MAX, 0).is_ok());
    }
}
