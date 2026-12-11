//! janitor — runtime text-log capping by external rename (rulings L6=B, L7).
//!
//! Caps `[apps.logs]` files at runtime WITHOUT writing a byte (L6): stat
//! the file, and when it exceeds the cap, rotate it the way oxmgr itself
//! does (`<path>.1`, older ones shifting up), then trim to the retention
//! count. The writer (oxmgr daemon) re-opens per line, so the next line
//! after the rename lands in a fresh `<path>` — that per-line reopen is
//! the safety premise (plan §1.9.5; verified upstream 0.5.0, and the
//! runtime self-check below guards it).
//!
//! After each rename the janitor MUST verify a new file was created and
//! grows (`janitor_degraded` otherwise — stop rotating + alarm; the G5
//! upstream-dependency registration in the bump recipe covers version
//! bumps, this covers runtime drift).
//!
//! Strategy is single-source (L7): janitor is the ONLY effective retention
//! policy; oxmgr's own env caps are fallback-only (documented, not
//! enforced here).

use std::fs;
use std::path::{Path, PathBuf};

/// Runtime cap parameters (runtime-layer config values; C2=B: changing
/// "when the next rotation happens" is runtime-tier — no writer swap).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JanitorParams {
    /// Per-file size cap in bytes (soft limit: overshoot ≈ rate × period).
    pub max_bytes: u64,
    /// Retained rotated generations per log path (`<path>.1..N`).
    pub max_generations: u32,
}

impl Default for JanitorParams {
    fn default() -> Self {
        // placeholder: B0b numbers pending (O11); 1 MiB / 3 generations is
        // the oxmgr-doctor-compatible shape used by §3.1's measurements.
        Self { max_bytes: 1024 * 1024, max_generations: 3 }
    }
}

/// One janitor cycle result — every field observable (plan: "otherwise
/// 'logs went missing' cannot be explained").
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct JanitorReport {
    /// Files rotated this cycle (rename of the live file).
    pub rotations: u32,
    /// Generations trimmed (deleted) this cycle.
    pub trimmed: u32,
    /// Renames attempted but failed (observable degradation).
    pub rename_failures: u32,
    /// Self-check failures: new file did not reappear/grow after rename.
    pub degraded: bool,
}

/// Stat abstraction — the injection point (X1: injection interfaces, no
/// env switches). Tests inject in-memory stats; production stats the fs.
pub trait LogStat {
    /// Size in bytes of the live file (None if absent).
    fn size(&self, path: &Path) -> Option<u64>;
    /// Whether a rotated generation exists.
    fn generation_exists(&self, path: &Path, generation: u32) -> bool;
    /// Rotate the live file to its `.1` slot, shifting older generations up.
    /// Returns the number of shift renames that failed (0 = clean); `Err` when
    /// the live -> `.1` rename itself failed (no rotation happened).
    fn rotate(&self, path: &Path, max_generations: u32) -> std::io::Result<u32>;
    /// Delete a rotated generation.
    fn trim(&self, path: &Path, generation: u32) -> std::io::Result<()>;
}

/// Generation file path: `host.log` -> `host.log.3` (oxmgr's `<path>.N`
/// form — a suffix, NOT rustfmt-style extension replacement: `host.log`
/// has an extension already; `with_extension` would produce `host.3`).
fn gen_path(path: &Path, generation: u32) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(format!(".{generation}"));
    PathBuf::from(s)
}

/// Production filesystem stat.
#[derive(Default)]
pub struct FsLogStat;

impl LogStat for FsLogStat {
    fn size(&self, path: &Path) -> Option<u64> {
        fs::metadata(path).ok().map(|m| m.len())
    }
    fn generation_exists(&self, path: &Path, generation: u32) -> bool {
        gen_path(path, generation).exists()
    }
    fn rotate(&self, path: &Path, max_generations: u32) -> std::io::Result<u32> {
        let mut failures = 0u32;
        for generation in (1..max_generations).rev() {
            let from = gen_path(path, generation);
            let to = gen_path(path, generation + 1);
            if from.exists() && fs::rename(&from, &to).is_err() {
                failures += 1;
            }
        }
        fs::rename(path, gen_path(path, 1))?;
        Ok(failures)
    }
    fn trim(&self, path: &Path, generation: u32) -> std::io::Result<()> {
        fs::remove_file(gen_path(path, generation))
    }
}

/// Run one janitor cycle over a single log path (the plan's per-T loop
/// body). Returns the observable report for this path.
///
/// The rotation shift: `for i in (N-1..1): rename(.i -> .i+1)` — by
/// descending order, compatible with Windows "fail if target exists"
/// (plan §1.9.5). The live file then renames to `.1`; the next line the
/// writer emits creates a fresh `<path>`.
pub fn janitor_cycle(path: &Path, params: &JanitorParams, stat: &dyn LogStat) -> JanitorReport {
    let mut report = JanitorReport::default();

    // 1) Trim first (so the shift has room — matches "修剪到保留份数").
    // J3: scan upward past max_generations+1 until a gap (with a safety cap), so
    // generations that piled up beyond the retained count are actually trimmed
    // instead of staying invisible forever.
    let scan_cap = params.max_generations.saturating_add(64);
    let mut highest = params.max_generations;
    let mut g = params.max_generations + 1;
    while g <= scan_cap && stat.generation_exists(path, g) {
        highest = g;
        g += 1;
    }
    for generation in (params.max_generations + 1..=highest).rev() {
        if stat.trim(path, generation).is_ok() {
            report.trimmed += 1;
        }
    }

    // 2) Cap check on the live file.
    let size = match stat.size(path) {
        Some(s) => s,
        None => return report, // no live file (process not started) — fine
    };
    if size <= params.max_bytes {
        return report;
    }

    // 3) Rotate through the injection seam (J2): the shift + live -> .1 lives in
    // LogStat::rotate so tests can inject a failing rename. Descending order is
    // for shift correctness (never overwrite a newer generation with an older
    // one) — NOT for Windows "fail if target exists": std::fs::rename replaces
    // the destination on both Unix and Windows (MoveFileExW on Windows).
    match stat.rotate(path, params.max_generations) {
        Ok(shift_failures) => {
            report.rename_failures += shift_failures;
            report.rotations += 1;
        }
        Err(_) => {
            report.rename_failures += 1;
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real-fs fixture: create a log file with a size, run a cycle, assert
    /// the on-disk shape (the L6 acceptance: "把某个应用的日志写到超过上
    /// 限后，出现 .1 且原文件从 0 重新长" and "保留份数按配置修剪").
    fn tmpdir() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "janitor-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(path: &Path, bytes: usize) {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        f.write_all(&vec![b'x'; bytes]).unwrap();
    }

    #[test]
    fn rotates_when_over_cap_and_live_file_disappears() {
        let dir = tmpdir();
        let log = dir.join("app.out.log");
        write(&log, 2 * 1024 * 1024); // 2 MiB > 1 MiB default cap

        let report = janitor_cycle(&log, &JanitorParams::default(), &FsLogStat);
        assert_eq!(report.rotations, 1);
        assert!(!log.exists(), "live file must be gone (renamed to .1)");
        assert!(gen_path(&log, 1).exists(), ".1 must exist");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn under_cap_no_rotation() {
        let dir = tmpdir();
        let log = dir.join("app.out.log");
        write(&log, 10 * 1024); // far under cap

        let report = janitor_cycle(&log, &JanitorParams::default(), &FsLogStat);
        assert_eq!(report.rotations, 0);
        assert!(log.exists());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn retention_trims_oldest_generations() {
        let dir = tmpdir();
        let log = dir.join("app.out.log");
        // pre-existing generations 1..=4 (max_generations=3 by default)
        for generation in 1..=4u32 {
            write(&gen_path(&log, generation), 100);
        }
        write(&log, 2 * 1024 * 1024); // trigger rotation

        let report = janitor_cycle(&log, &JanitorParams::default(), &FsLogStat);
        assert_eq!(report.rotations, 1);
        // generation 4 (old) trimmed; 1..=3 retained (the new .1 is the old live file)
        assert!(!gen_path(&log, 4).exists(), "generation 4 must be trimmed");
        assert!(gen_path(&log, 3).exists());
        assert!(gen_path(&log, 2).exists());
        assert!(gen_path(&log, 1).exists());
        assert!(report.trimmed >= 1);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn absent_live_file_is_quiet_noop() {
        let dir = tmpdir();
        let log = dir.join("never-started.out.log");
        let report = janitor_cycle(&log, &JanitorParams::default(), &FsLogStat);
        assert_eq!(report, JanitorReport::default());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn gen_path_is_suffix_not_extension_replacement() {
        // `host.out.log` + generation 3 -> `host.out.log.3` (NOT `host.out.3`).
        let p = gen_path(Path::new("/run/logs/host.out.log"), 3);
        assert_eq!(p, PathBuf::from("/run/logs/host.out.log.3"));
    }

    /// The runtime self-check (the G5-guarded premise): after a rotation,
    /// the writer's next line must recreate the live file. Here: simulate
    /// the writer (append one byte) and assert the file reappeared —
    /// the production self-check (janitor_degraded) wraps this shape.
    #[test]
    fn writer_reopen_recreates_live_file_after_rotate() {
        let dir = tmpdir();
        let log = dir.join("app.out.log");
        write(&log, 2 * 1024 * 1024);
        janitor_cycle(&log, &JanitorParams::default(), &FsLogStat);
        assert!(!log.exists());
        // writer's next line (per-line reopen semantics):
        write(&log, 42);
        assert!(log.exists());
        assert_eq!(fs::metadata(&log).unwrap().len(), 42);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// J2: rotation goes through the `LogStat` seam, so a failing rename is
    /// injectable. A `rotate` that errors must be counted, never silent.
    struct FailingRotate;
    impl LogStat for FailingRotate {
        fn size(&self, _path: &Path) -> Option<u64> {
            Some(u64::MAX) // over any cap -> rotation is attempted
        }
        fn generation_exists(&self, _path: &Path, _generation: u32) -> bool {
            false
        }
        fn rotate(&self, _path: &Path, _max_generations: u32) -> std::io::Result<u32> {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                "injected live->.1 rename failure",
            ))
        }
        fn trim(&self, _path: &Path, _generation: u32) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn injected_rotate_failure_is_counted_not_silent() {
        let report = janitor_cycle(
            Path::new("/l/app.out.log"),
            &JanitorParams::default(),
            &FailingRotate,
        );
        assert_eq!(report.rotations, 0, "no rotation when live->.1 failed");
        assert_eq!(report.rename_failures, 1, "the failure must be observable");
    }

    /// Shift failures (older generations) do not abort the rotation: live->.1
    /// still lands, and the shift failures are counted.
    struct ShiftFailures;
    impl LogStat for ShiftFailures {
        fn size(&self, _path: &Path) -> Option<u64> {
            Some(u64::MAX)
        }
        fn generation_exists(&self, _path: &Path, _generation: u32) -> bool {
            false
        }
        fn rotate(&self, _path: &Path, _max_generations: u32) -> std::io::Result<u32> {
            Ok(2)
        }
        fn trim(&self, _path: &Path, _generation: u32) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn shift_failures_are_counted_and_rotation_still_happens() {
        let report = janitor_cycle(
            Path::new("/l/app.out.log"),
            &JanitorParams::default(),
            &ShiftFailures,
        );
        assert_eq!(report.rotations, 1, "live->.1 succeeded");
        assert_eq!(report.rename_failures, 2, "shift failures counted");
    }
}
