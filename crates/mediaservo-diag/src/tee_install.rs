//! Shared tee fd-takeover (Phase S ruling 2/A: moved from host to diag;
//! host keeps a thin wrapper). Per-process topology and L5 invariants are
//! inherited from `tee.rs`; the producer path hands lines to bounded queues
//! consumed independently by write-back and bus publish (ruling 13).

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock, RwLock};

use crate::tee::TeeStats;

/// The process's tee handle: stats observability + late/replaceable bus attach.
pub struct TeeHandle {
    stats: Arc<TeeStats>,
    publish: Arc<RwLock<Option<PublishSlot>>>,
    role: String,
}

struct PublishSlot {
    sink: crate::bus_sink::FrameBusSink,
    instance_dir: String,
}

static MONO_START: OnceLock<std::time::Instant> = OnceLock::new();

fn ts_mono_ns() -> u64 {
    MONO_START.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
}

impl TeeHandle {
    /// Attach (or replace) the publishing bus. Replacing drops the previous bus before
    /// installing the fresh one — used after an AgentRun apply to re-bind after dead-node
    /// cleanup and keep log publication alive across repeated applies.
    pub fn attach_bus(&self, token_path: &Path) -> Result<(), String> {
        let bytes = std::fs::read(token_path).map_err(|e| e.to_string())?;
        let (verifying_key, token) =
            mediaservo_link::TokenFile::decode(&bytes).map_err(|e| e.to_string())?;
        let bus = mediaservo_link::FrameBus::attach("", &token, &verifying_key)
            .map_err(|e| e.to_string())?;
        let abs = std::path::absolute(token_path).unwrap_or_else(|_| token_path.to_path_buf());
        let instance_dir = abs
            .parent()
            .and_then(Path::parent)
            .and_then(Path::parent)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let slot = PublishSlot {
            sink: crate::bus_sink::FrameBusSink::new(Arc::new(bus), &self.role),
            instance_dir,
        };
        let mut guard = self.publish.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some(slot);
        Ok(())
    }

    /// Detach the publishing bus (keeps write-back + stats; only log publication stops).
    pub fn detach_bus(&self) {
        let mut guard = self.publish.write().unwrap_or_else(|e| e.into_inner());
        *guard = None;
    }

    /// Test/observability: whether a publishing bus is currently attached.
    pub fn has_bus(&self) -> bool {
        self.publish.read().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    pub fn stats(&self) -> &TeeStats {
        &self.stats
    }

    pub fn role(&self) -> &str {
        &self.role
    }

    pub fn stats_arc(&self) -> Arc<TeeStats> {
        Arc::clone(&self.stats)
    }
}

/// One atomic snapshot: `tee-<role>.stats` via tmp + rename.
pub fn write_tee_stats_snapshot(out_dir: &Path, role: &str, stats: &TeeStats) {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let json = serde_json::json!({
        "role": role,
        "lines": stats.lines.load(std::sync::atomic::Ordering::Relaxed),
        "dropped_bytes": stats.dropped_bytes.load(std::sync::atomic::Ordering::Relaxed),
        "dropped_lines": stats.dropped_lines.load(std::sync::atomic::Ordering::Relaxed),
        "sink_dropped_bytes": stats.sink_dropped_bytes.load(std::sync::atomic::Ordering::Relaxed),
        "sink_dropped_lines": stats.sink_dropped_lines.load(std::sync::atomic::Ordering::Relaxed),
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

/// Start the periodic tee-stats writer at an explicit, caller-resolved
/// `out_dir` (the tee module never parses configs or relies on cwd).
pub fn start_tee_stats_writer_at(tee: Option<&TeeHandle>, out_dir: Option<&Path>) {
    let (Some(tee), Some(out_dir)) = (tee, out_dir) else { return };
    let stats = tee.stats_arc();
    let role = tee.role.clone();
    let out_dir = out_dir.to_path_buf();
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

struct StreamSink {
    role: String,
    stream: &'static str,
    publish: Arc<RwLock<Option<PublishSlot>>>,
}

impl crate::tee::LineSink for StreamSink {
    fn accept(&mut self, line: &[u8]) {
        let guard = self.publish.read().unwrap_or_else(|e| e.into_inner());
        if let Some(PublishSlot { sink, instance_dir }) = guard.as_ref() {
            // CC26 / diag-blackbox §1.9.3: shared-layer required fields for all
            // 7 init_logging processes (never per-process field names).
            let payload = serde_json::json!({
                "role": self.role,
                "stream": self.stream,
                "pid": std::process::id(),
                "instance_dir": instance_dir,
                "ts_mono_ns": ts_mono_ns(),
                "line": String::from_utf8_lossy(line).trim_end(),
            })
            .to_string();
            sink.accept_pub(payload.as_bytes());
        }
    }
}

fn stream_sink(
    role: &str,
    stream: &'static str,
    publish: Arc<RwLock<Option<PublishSlot>>>,
) -> Box<dyn crate::tee::LineSink> {
    Box::new(StreamSink { role: role.to_string(), stream, publish })
}

#[cfg(unix)]
#[must_use]
pub fn install_tee(role: &str) -> Option<TeeHandle> {
    use std::os::fd::AsRawFd;
    use std::os::fd::FromRawFd;
    let _ = MONO_START.get_or_init(std::time::Instant::now);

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
    let publish = Arc::new(RwLock::new(None));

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
        .spawn(move || {
            crate::tee::divert_loop(out_read, stdout_orig, out_sink, out_stats, out_shutdown)
        })
        .ok()?;
    std::thread::Builder::new()
        .name("tee-stderr".into())
        .spawn(move || {
            crate::tee::divert_loop(err_read, stderr_orig, err_sink, err_stats, err_shutdown)
        })
        .ok()?;

    unsafe {
        if libc::dup2(out_write.as_raw_fd(), 1) < 0 {
            return None;
        }
        if libc::dup2(err_write.as_raw_fd(), 2) < 0 {
            return None;
        }
    }
    drop(out_write);
    drop(err_write);

    Some(TeeHandle { stats, publish, role: role.to_string() })
}

#[cfg(not(unix))]
#[must_use]
pub fn install_tee(_role: &str) -> Option<TeeHandle> {
    None
}

/// Attach the tee's log bus; any failure only warns (never blocks startup).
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
    use std::sync::atomic::Ordering;

    #[test]
    fn snapshot_writes_counters_atomically() {
        let tmp = tempfile::tempdir().unwrap();
        let stats = TeeStats::default();
        stats.dropped_bytes.store(42, Ordering::Relaxed);
        stats.lines.store(7, Ordering::Relaxed);
        stats.sink_dropped_lines.store(3, Ordering::Relaxed);
        write_tee_stats_snapshot(tmp.path(), "agent", &stats);
        let raw = std::fs::read_to_string(tmp.path().join("tee-agent.stats")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["role"], "agent");
        assert_eq!(v["dropped_bytes"], 42);
        assert_eq!(v["lines"], 7);
        assert_eq!(v["sink_dropped_lines"], 3);
        assert!(!tmp.path().join("tee-agent.stats.tmp").exists());
    }

    #[test]
    fn replaceable_bus_slot_detach_and_failed_attach_keep_state_clean() {
        let handle = TeeHandle {
            stats: Arc::new(TeeStats::default()),
            publish: Arc::new(RwLock::new(None)),
            role: "agent".into(),
        };
        assert!(!handle.has_bus());
        let missing = std::path::Path::new("/nonexistent/msrtc-token");
        assert!(handle.attach_bus(missing).is_err());
        assert!(!handle.has_bus(), "failed attach must not install a slot");
        handle.detach_bus();
        assert!(!handle.has_bus());
    }
}
