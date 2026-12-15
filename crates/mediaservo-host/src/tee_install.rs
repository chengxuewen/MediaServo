//! init_logging's tee takeover (B2-4, ruling-8: THE one touch of the shared
//! log entry).
//!
//! Per-process topology (L1=B+tee+iceoryx2):
//! ```text
//!   business code ──writes──► fd1/fd2 ──dup2──► per-stream pipe WRITE end
//!   divert thread ──reads──► pipe READ end ──► non-blocking write-back to
//!        the dup'ed original fd (oxmgr's pipe — byte-identical view)
//!                                     └──► publish diag/log/<role> (bus)
//! ```
//! Two streams (stdout/stderr), two pipes, two divert threads — the
//! write-back targets stay separate. Publishing: ONE topic per process
//! (`diag/log/<role>`), ONE shared bus; the stream identity rides the
//! payload (`stream: "out" | "err"`), per §1.9.3's field list.
//!
//! Timing: `init_logging` installs the tee at process start. Five roster
//! singletons call it before argument parsing; capturer/streamer parse
//! their args first because the log role carries the instance id
//! (`capturer-<id>` / `streamer-<id>`), which is only known after parsing
//! `--camera` / `--stream`. In both shapes the tee starts write-back-only:
//! the bus token path is unknown at install time, and the process attaches
//! the bus AFTER parsing `--token` ([`TeeHandle::attach_bus`], second stage).
//!
//! Invariants (L5=B, test-pinned in mediaservo-diag): never blocks the
//! business path (non-blocking write-back, drop+count); never panics out.
//! Non-unix: no takeover (cfg-gated; no platform-only calls in shared
//! paths — Windows takeover is a future platform face).

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};

use mediaservo_diag::tee::TeeStats;

/// The process's tee handle: stats observability + late bus attach.
pub struct TeeHandle {
    stats: Arc<TeeStats>,
    /// The publish switch both streams consult (unset until attach).
    publish: Arc<OnceLock<PublishSlot>>,
    role: String,
}

struct PublishSlot {
    sink: mediaservo_diag::bus_sink::FrameBusSink,
}

impl TeeHandle {
    /// Attach the publishing bus (after `--token` is parsed). Both streams
    /// start publishing to `diag/log/<role>` from the next line; lines
    /// before the attach were write-back only (startup noise — acceptable
    /// and documented). Idempotent: a second call is a no-op.
    pub fn attach_bus(&self, token_path: &Path) -> Result<(), String> {
        // F1: OnceLock::set is the idempotency guard (a second attach is a
        // no-op) and readers never take a lock — no poison, no contention, and
        // no lock held across the bus publish.
        if self.publish.get().is_some() {
            return Ok(());
        }
        let bytes = std::fs::read(token_path).map_err(|e| e.to_string())?;
        let (verifying_key, token) =
            mediaservo_link::TokenFile::decode(&bytes).map_err(|e| e.to_string())?;
        let bus = mediaservo_link::FrameBus::attach("", &token, &verifying_key)
            .map_err(|e| e.to_string())?;
        let slot = PublishSlot {
            // The bus is shared by both streams' publish path — one
            // FrameBusSink (one topic, one seq counter for the process).
            sink: mediaservo_diag::bus_sink::FrameBusSink::new(Arc::new(bus), &self.role),
        };
        // A concurrent second attach loses the race; both outcomes are fine.
        let _ = self.publish.set(slot);
        Ok(())
    }

    /// Stats handle (4c wires this into /metrics + host status).
    pub fn stats(&self) -> &TeeStats {
        &self.stats
    }

    /// Shared counters for the periodic stats writer (ruling 19=A).
    fn stats_arc(&self) -> Arc<TeeStats> {
        Arc::clone(&self.stats)
    }
}

/// One atomic snapshot: `tee-<role>.stats` via tmp + rename (ruling 19=A).
fn write_tee_stats_snapshot(out_dir: &Path, role: &str, stats: &TeeStats) {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let json = serde_json::json!({
        "role": role,
        "lines": stats.lines.load(std::sync::atomic::Ordering::Relaxed),
        "dropped_bytes": stats.dropped_bytes.load(std::sync::atomic::Ordering::Relaxed),
        "heartbeat": stats.heartbeat.load(std::sync::atomic::Ordering::Relaxed),
        "ts_ms": now_ms,
    })
    .to_string();
    let tmp = out_dir.join(format!("tee-{role}.stats.tmp"));
    let final_path = out_dir.join(format!("tee-{role}.stats"));
    if std::fs::write(&tmp, &json).is_ok() {
        let _ = std::fs::rename(&tmp, &final_path);
    }
}

/// Start the periodic tee-stats writer (ruling 19=A): every second write
/// `<diag.out_dir>/tee-<role>.stats` atomically (tmp + rename) so `host status`
/// — another process — can report dropped bytes without touching memory.
pub fn start_tee_stats_writer(tee: Option<&TeeHandle>, config: Option<&Path>) {
    let (Some(tee), Some(config)) = (tee, config) else { return };
    let Some(out_dir) = crate::translate::diag_out_dir_from_config(config) else { return };
    let stats = tee.stats_arc();
    let role = tee.role.clone();
    std::thread::Builder::new()
        .name(format!("tee-stats-{role}"))
        .spawn(move || {
            let _ = std::fs::create_dir_all(&out_dir);
            loop {
                write_tee_stats_snapshot(&out_dir, &role, &stats);
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        })
        .ok();
}

/// A stream's publish path: consults the shared slot; no bus -> write-back
/// only. The stream tag rides the payload.
struct StreamSink {
    role: String,
    stream: &'static str,
    publish: Arc<OnceLock<PublishSlot>>,
}

impl mediaservo_diag::tee::LineSink for StreamSink {
    fn accept(&mut self, line: &[u8]) {
        // F1: lock-free read — no mutex held across the bus publish, so a slow
        // publish can never stall the other stream's write-back (L5=B: the
        // business path must never block).
        if let Some(PublishSlot { sink }) = self.publish.get() {
            // Payload: L3 mixed form + the stream field (§1.9.3).
            let payload = serde_json::json!({
                "role": self.role,
                "stream": self.stream,
                "line": String::from_utf8_lossy(line).trim_end(),
            })
            .to_string();
            // The sink publish takes the wrapped payload as the "line".
            sink.accept_pub(payload.as_bytes());
        }
        // No bus: nothing (write-back already happened in divert_loop).
    }
}

/// Stream-tagged sink factory (the two divert threads each get one).
fn stream_sink(
    role: &str,
    stream: &'static str,
    publish: Arc<OnceLock<PublishSlot>>,
) -> Box<dyn mediaservo_diag::tee::LineSink> {
    Box::new(StreamSink { role: role.to_string(), stream, publish })
}

/// Install the tee (fd1/fd2 takeover, two pipes, two divert threads, both
/// write-back immediately; publish dark until [`TeeHandle::attach_bus`]).
/// `None` = takeover unavailable (non-unix / pipe failure): process logs
/// normally with no tee.
#[cfg(unix)]
#[must_use]
pub fn install_tee(role: &str) -> Option<TeeHandle> {
    use std::os::fd::AsRawFd;
    use std::os::fd::FromRawFd;

    use mediaservo_diag::tee::divert_loop;

    // B1: check dup's return before from_raw_fd — from_raw_fd(-1) would
    // violate the unsafe contract (the fd must be valid and owned).
    let fd1 = unsafe { libc::dup(1) };
    let fd2 = unsafe { libc::dup(2) };
    if fd1 < 0 || fd2 < 0 {
        if fd1 >= 0 {
            unsafe { libc::close(fd1) };
        }
        if fd2 >= 0 {
            unsafe { libc::close(fd2) };
        }
        return None;
    }
    // SAFETY: both fds are valid (checked above) and owned by the File.
    let stdout_orig = unsafe { std::fs::File::from_raw_fd(fd1) };
    let stderr_orig = unsafe { std::fs::File::from_raw_fd(fd2) };

    let stats = Arc::new(TeeStats::default());
    let shutdown = Arc::new(AtomicBool::new(false));
    let publish = Arc::new(OnceLock::new());

    // F2: prepare BOTH pipes and spawn BOTH divert threads BEFORE swapping any
    // fd, so a failure here leaves the process's stdout/stderr untouched — no
    // half-installed tee, and never "fd swapped but no reader" (the old order
    // dup2'd first, so a failed spawn left writes going into an unread pipe).
    let (out_read, out_write) = std::io::pipe().ok()?;
    let (err_read, err_write) = std::io::pipe().ok()?;
    let out_sink = stream_sink(role, "out", publish.clone());
    let err_sink = stream_sink(role, "err", publish.clone());
    let out_stats = stats.clone();
    let err_stats = stats.clone();
    let out_shutdown = shutdown.clone();
    let err_shutdown = shutdown.clone();
    std::thread::Builder::new()
        .name("tee-stdout".into())
        .spawn(move || divert_loop(out_read, stdout_orig, out_sink, out_stats, out_shutdown))
        .ok()?;
    std::thread::Builder::new()
        .name("tee-stderr".into())
        .spawn(move || divert_loop(err_read, stderr_orig, err_sink, err_stats, err_shutdown))
        .ok()?;

    // Now swap the fds — both readers are already running. A dup2 failure here
    // is the rare residual: the readers stay alive until the write ends drop.
    unsafe {
        if libc::dup2(out_write.as_raw_fd(), 1) < 0 {
            return None;
        }
        if libc::dup2(err_write.as_raw_fd(), 2) < 0 {
            return None;
        }
    }
    // S2: dup2 made fd1/fd2 copies; the original write ends are redundant now.
    // Dropping them closes those fds — fd1/fd2 keep the pipes open.
    drop(out_write);
    drop(err_write);

    Some(TeeHandle { stats, publish, role: role.to_string() })
}

#[cfg(not(unix))]
#[must_use]
pub fn install_tee(_role: &str) -> Option<TeeHandle> {
    None // non-unix: no takeover (module docs)
}

// S4: this test reads /proc/self/fd, which does not exist on macOS — cfg(unix)
// would compile it there and fail at runtime (both reads are None, so
// assert_ne! fails). Linux-only.
/// Attach the tee's log bus (ruling S-3=A, 2026-12-11): the one shape the
/// seven business processes used to copy. Any failure only warns — the bus
/// is a sidecar and never blocks startup (L5: never block, never panic).
pub fn attach_log_bus(tee: Option<&TeeHandle>, token: Option<&Path>, role: &str) {
    let Some(token) = token else {
        tracing::warn!(
            role,
            "--token not provided; tee stays write-back only (logs will not reach diag)"
        );
        return;
    };
    let Some(handle) = tee else {
        tracing::warn!(
            role,
            "tee not installed (non-unix or pipe failure); logs stay write-back only"
        );
        return;
    };
    if let Err(e) = handle.attach_bus(token) {
        tracing::warn!(
            role,
            path = %token.display(),
            "tee bus attach failed: {e} -- logs stay write-back only"
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    /// Evidence: fd1 swaps onto a pipe; a println round-trips through the tee
    /// (F3: wait for the diverted-line counter instead of a fixed sleep —
    /// §1.10 gate 2 forbids sleep-based assertions); handle returned.
    #[test]
    fn takeover_swaps_fd_topology() {
        let before1 = std::fs::read_link("/proc/self/fd/1").ok();
        let handle = install_tee("evidence-test");
        assert!(handle.is_some(), "unix takeover must install");
        let after1 = std::fs::read_link("/proc/self/fd/1").ok();
        assert_ne!(before1, after1, "fd1 must have been swapped onto the pipe");
        let h = handle.as_ref().unwrap();
        let before_lines = h.stats().lines.load(Ordering::Relaxed);
        // F3: write to fd1 DIRECTLY. `println!` is captured by the test harness
        // under `cargo test` and never reaches fd1, so the tee would never see
        // it (that is why the old sleep-based test proved nothing).
        std::io::stdout().write_all(b"takeover_evidence_line\n").unwrap();
        std::io::stdout().flush().unwrap();
        // F3: wait for the divert thread to actually process the line, with a
        // bounded deadline and a clear failure message (no fixed sleep).
        let deadline = Instant::now() + Duration::from_secs(5);
        while h.stats().lines.load(Ordering::Relaxed) == before_lines {
            assert!(
                Instant::now() < deadline,
                "not processed in 5s: lines={} heartbeat={} dropped={}",
                h.stats().lines.load(Ordering::Relaxed),
                h.stats().heartbeat.load(Ordering::Relaxed),
                h.stats().dropped_bytes.load(Ordering::Relaxed)
            );
            std::thread::yield_now();
        }
        let fd1 = std::fs::read_link("/proc/self/fd/1").unwrap();
        assert!(fd1.to_string_lossy().contains("pipe"), "fd1 -> {fd1:?}");
        // attach with a nonexistent token: graceful error, publish stays dark
        assert!(h.attach_bus(std::path::Path::new("/nonexistent.token")).is_err());
        // stats observable on the handle
        let _ = h.stats();
    }

    /// Ruling 19=A: `diag.out_dir` comes from the process's own `--config`
    /// (host.yaml), relative paths resolve against the instance root — not cwd.
    #[test]
    fn diag_out_dir_resolves_from_config_never_cwd() {
        let tmp = tempfile::tempdir().unwrap();
        let inst = tmp.path();
        std::fs::create_dir_all(inst.join("etc")).unwrap();
        let cfg = inst.join("etc").join("host.yaml");
        let resolve = crate::translate::diag_out_dir_from_config;

        std::fs::write(&cfg, "diag:\n  out_dir: custom/diag\n").unwrap();
        assert_eq!(resolve(&cfg), Some(inst.join("custom/diag")));

        // section absent -> documented default
        std::fs::write(&cfg, "streams: []\n").unwrap();
        assert_eq!(resolve(&cfg), Some(inst.join("run/diag")));

        // absolute stays absolute
        std::fs::write(&cfg, "diag:\n  out_dir: /var/lib/diag\n").unwrap();
        assert_eq!(resolve(&cfg), Some(std::path::PathBuf::from("/var/lib/diag")));

        // non-etc layout: config's own directory is the instance root (ruling 45=A)
        let flat = inst.join("flat");
        std::fs::create_dir_all(&flat).unwrap();
        let flat_cfg = flat.join("host.yaml");
        std::fs::write(&flat_cfg, "diag:\n  out_dir: custom/diag\n").unwrap();
        assert_eq!(resolve(&flat_cfg), Some(flat.join("custom/diag")));

        // unreadable config -> None (callers write nothing, never panic)
        assert_eq!(resolve(&inst.join("missing.yaml")), None);
    }

    /// The snapshot file carries exactly the counters `host status` reads.
    #[test]
    fn stats_snapshot_writes_counters_atomically() {
        let tmp = tempfile::tempdir().unwrap();
        let stats = TeeStats::default();
        stats.dropped_bytes.store(42, Ordering::Relaxed);
        stats.lines.store(7, Ordering::Relaxed);
        write_tee_stats_snapshot(tmp.path(), "agent", &stats);

        let raw = std::fs::read_to_string(tmp.path().join("tee-agent.stats")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["role"], "agent");
        assert_eq!(v["dropped_bytes"], 42);
        assert_eq!(v["lines"], 7);
        assert!(!tmp.path().join("tee-agent.stats.tmp").exists(), "tmp must be renamed away");
    }
}
