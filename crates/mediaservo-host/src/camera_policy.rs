//! S2 camera failure policy: error classification, exponential backoff, and
//! status publishing on `telemetry/video/<id>` (camera-chain §2.5 / §3.4b).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mediaservo_common::protocol::{CameraReason, CameraState, CameraStatus};
use mediaservo_link::{FrameBus, FrameMeta, FrameTopic};
use mediaservo_media::pipeline::capture::{CaptureError, CaptureStage};

/// S2 classification result: state + machine reason + human message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassifiedError {
    pub state: CameraState,
    pub reason: CameraReason,
    pub message: String,
}

fn io_kind(e: &CaptureError) -> Option<std::io::ErrorKind> {
    match e {
        CaptureError::Open { source, .. }
        | CaptureError::QueryCap { source, .. }
        | CaptureError::Stream { source, .. } => Some(source.kind()),
        CaptureError::Format { source, .. } | CaptureError::Convert { source, .. } => {
            source.as_ref().map(std::io::Error::kind)
        }
        CaptureError::Unsupported(_) => None,
    }
}

/// Best-effort `/proc/<pid>/fd` reverse lookup for EBUSY "held by pid X".
fn find_holder_pid(device_path: &str) -> Option<(u32, String)> {
    if !device_path.starts_with("/dev/") {
        return None;
    }
    let target = std::fs::canonicalize(device_path).ok()?;
    let entries = std::fs::read_dir("/proc").ok()?;
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        if pid == std::process::id() {
            continue;
        }
        let Ok(fds) = std::fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            if let Ok(link) = std::fs::read_link(fd.path())
                && link == target
            {
                let comm = std::fs::read_to_string(entry.path().join("comm"))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                return Some((pid, comm));
            }
        }
    }
    None
}

/// §3.4b classification: input is (stage, errno/kind, probe result).
pub fn classify_capture_error(err: &CaptureError) -> ClassifiedError {
    let stage = err.stage();
    let raw = err.raw_os_error();
    let kind = io_kind(err);
    let path = err.path().unwrap_or("");
    match stage {
        CaptureStage::Unsupported => ClassifiedError {
            state: CameraState::Blocked,
            reason: CameraReason::Format,
            message: err.to_string(),
        },
        CaptureStage::Format
            if raw == Some(22) || matches!(err, CaptureError::Format { source: None, .. }) =>
        {
            ClassifiedError {
                state: CameraState::Blocked,
                reason: CameraReason::Format,
                message: err.to_string(),
            }
        }
        _ if matches!(raw, Some(2 | 6 | 19)) => ClassifiedError {
            state: CameraState::Failed,
            reason: CameraReason::NotFound,
            message: format!("device not found ({path}): {err}"),
        },
        _ if raw == Some(16) => {
            let holder = find_holder_pid(path)
                .map(|(pid, comm)| format!("held by pid {pid} ({comm})"))
                .unwrap_or_else(|| "device busy".to_string());
            ClassifiedError {
                state: CameraState::Failed,
                reason: CameraReason::Busy,
                message: format!("{holder}: {err}"),
            }
        }
        _ if matches!(raw, Some(1 | 13)) => ClassifiedError {
            state: CameraState::Failed,
            reason: CameraReason::Permission,
            // SAFETY: geteuid has no pointer arguments.
            message: format!("permission denied (euid={} path={path}): {err}", unsafe {
                libc::geteuid()
            }),
        },
        _ if matches!(raw, Some(5)) => ClassifiedError {
            state: CameraState::Degraded,
            reason: CameraReason::Io,
            message: err.to_string(),
        },
        _ if matches!(raw, Some(12 | 28 | 105)) => ClassifiedError {
            state: CameraState::Degraded,
            reason: CameraReason::Io,
            message: format!("{} — try MJPG / lower resolution / usbfs_memory_mb", err),
        },
        _ if kind == Some(std::io::ErrorKind::TimedOut)
            || (stage == CaptureStage::Stream && kind == Some(std::io::ErrorKind::WouldBlock)) =>
        {
            ClassifiedError {
                state: CameraState::Failed,
                reason: CameraReason::NoFrames,
                message: format!("no frames / poll timeout: {err}"),
            }
        }
        CaptureStage::Convert => ClassifiedError {
            state: CameraState::Degraded,
            reason: CameraReason::Io,
            message: err.to_string(),
        },
        CaptureStage::Format
        | CaptureStage::Open
        | CaptureStage::QueryCap
        | CaptureStage::Stream => ClassifiedError {
            state: CameraState::Failed,
            reason: CameraReason::Unknown,
            message: err.to_string(),
        },
    }
}

/// S2 ③ exponential backoff: 250ms -> 30s, ±25% jitter, reset after 10s of frames.
pub struct Backoff {
    next_ms: u64,
    min_ms: u64,
    max_ms: u64,
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new()
    }
}

impl Backoff {
    pub fn new() -> Self {
        Self { next_ms: 250, min_ms: 250, max_ms: 30_000 }
    }

    /// Advance the base value and return it (before jitter).
    pub fn next_base_ms(&mut self) -> u64 {
        let base = self.next_ms;
        self.next_ms = (self.next_ms.saturating_mul(2)).min(self.max_ms);
        base
    }

    /// Next sleep with deterministic-seeded ±25% jitter (wall nanos).
    pub fn next_delay(&mut self) -> Duration {
        let base = self.next_base_ms() as f64;
        let nanos =
            SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
        let jitter = (nanos as f64 / 1_000_000_000.0) * 0.5 - 0.25;
        Duration::from_millis((base * (1.0 + jitter)).max(1.0) as u64)
    }

    /// Continuous frames for 10s clear the backoff (caller tracks the 10s window).
    pub fn reset(&mut self) {
        self.next_ms = self.min_ms;
    }
}

/// S2 ⑨: is the capturer process for `source_id` alive? (`/proc/*/cmdline` scan).
pub fn capturer_process_alive(source_id: &str) -> bool {
    fn matches(args: &[&str], source_id: &str) -> bool {
        let is_capturer = args.iter().any(|a| a.ends_with("host-capturer"));
        let id_ok = args.windows(2).any(|w| w[0] == "--camera" && w[1] == source_id);
        is_capturer && id_ok
    }
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        if pid == std::process::id() {
            continue;
        }
        let Ok(raw) = std::fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let parts: Vec<&str> =
            raw.split(|b| *b == 0).filter_map(|s| std::str::from_utf8(s).ok()).collect();
        if matches(&parts, source_id) {
            return true;
        }
    }
    false
}

/// S2 ⑩ runtime device-exclusive lock (`/run/lock/mediaservo/camera-<major>-<minor>.lock`).
#[derive(Debug)]
pub struct DeviceLock {
    _file: std::fs::File,
    pub degraded: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DeviceLockError {
    Busy { holder_pid: Option<u32> },
    Io(String),
}

fn lock_root() -> (std::path::PathBuf, bool) {
    let preferred = std::path::PathBuf::from("/run/lock/mediaservo");
    if std::fs::create_dir_all(&preferred).is_ok() {
        return (preferred, false);
    }
    // CC13: root unavailable → per-user XDG_RUNTIME_DIR lock + explicit WARN, never 0777.
    let (fallback, private_tmp) = match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(dir) => (std::path::PathBuf::from(dir), false),
        None => {
            // SAFETY: geteuid is a read-only query with no pointer arguments.
            let uid = unsafe { libc::geteuid() };
            (std::env::temp_dir().join(format!("mediaservo-locks-{uid}")), true)
        }
    };
    if private_tmp {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if std::fs::create_dir_all(&fallback).is_ok() {
                let _ = std::fs::set_permissions(&fallback, std::fs::Permissions::from_mode(0o700));
            }
        }
    }
    (fallback, true)
}

impl DeviceLock {
    pub fn acquire(device_path: &str) -> Result<Self, DeviceLockError> {
        let (root, degraded) = lock_root();
        if degraded {
            tracing::warn!(
                root = %root.display(),
                "device lock directory degraded to per-user runtime dir (cross-user exclusion unavailable)"
            );
        }
        let lock = Self::acquire_in(device_path, &root)?;
        Ok(Self { degraded, ..lock })
    }

    /// Testable entry: lock file lives under `dir`.
    pub fn acquire_in(device_path: &str, dir: &std::path::Path) -> Result<Self, DeviceLockError> {
        use std::io::{Read, Seek, SeekFrom, Write};
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::metadata(device_path)
            .map_err(|e| DeviceLockError::Io(format!("stat {device_path}: {e}")))?;
        let major = libc::major(meta.rdev());
        let minor = libc::minor(meta.rdev());
        std::fs::create_dir_all(dir)
            .map_err(|e| DeviceLockError::Io(format!("create {}: {e}", dir.display())))?;
        let path = dir.join(format!("camera-{major}-{minor}.lock"));
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| DeviceLockError::Io(format!("open lock {}: {e}", path.display())))?;
        // SAFETY: fd is valid and flock takes no pointers.
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::WouldBlock {
                let mut s = String::new();
                let _ = file.read_to_string(&mut s);
                let pid = s.trim().parse::<u32>().ok();
                return Err(DeviceLockError::Busy { holder_pid: pid });
            }
            return Err(DeviceLockError::Io(format!("flock {}: {err}", path.display())));
        }
        let _ = file.set_len(0);
        let _ = file.seek(SeekFrom::Start(0));
        let _ = write!(file, "{}\n", std::process::id());
        let _ = file.flush();
        Ok(Self { _file: file, degraded: false })
    }
}

/// S2 ⑦ explicit keyframe request interface (consumed by the capturer publish path).
#[derive(Default)]
pub struct KeyframeSignal {
    requested: std::sync::atomic::AtomicBool,
}

impl KeyframeSignal {
    pub fn new() -> Self {
        Self::default()
    }

    /// Request the next published frame to carry `is_keyframe=true`.
    pub fn request(&self) {
        self.requested.store(true, Ordering::Release);
    }

    /// Consume a pending request (true exactly once).
    pub fn take_request(&self) -> bool {
        self.requested.swap(false, Ordering::AcqRel)
    }
}

/// Publishes camera status JSON to `telemetry/video/<id>` only when state/reason/message changes.
pub struct StatusPublisher {
    bus: Arc<FrameBus>,
    topic: FrameTopic,
    seq: AtomicU64,
    last: Mutex<Option<CameraStatus>>,
    started: Instant,
}

impl StatusPublisher {
    pub fn new(bus: Arc<FrameBus>, source_id: &str) -> Self {
        Self {
            bus,
            topic: FrameTopic::new(mediaservo_link::catalog::telemetry_video(source_id)),
            seq: AtomicU64::new(0),
            last: Mutex::new(None),
            started: Instant::now(),
        }
    }

    pub fn topic(&self) -> &FrameTopic {
        &self.topic
    }

    /// Returns true when a new status frame was published.
    pub fn publish_if_changed(&self, status: &CameraStatus) -> Result<bool, String> {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if last.as_ref() == Some(status) {
            return Ok(false);
        }
        let payload = serde_json::to_vec(status).map_err(|e| format!("serialize status: {e}"))?;
        let meta = FrameMeta {
            seq: self.seq.fetch_add(1, Ordering::Relaxed),
            format: FrameMeta::FORMAT_JSON,
            ts_mono_ns: self.started.elapsed().as_nanos() as u64,
            ..Default::default()
        };
        self.bus
            .publish(&self.topic, &payload, &meta)
            .map_err(|e| format!("publish status: {e}"))?;
        *last = Some(status.clone());
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn io_err(stage: CaptureStage, code: i32) -> CaptureError {
        CaptureError::from_io(stage, "/dev/video0", std::io::Error::from_raw_os_error(code))
    }

    #[test]
    fn classifies_errno_stage_table() {
        for (code, state, reason) in [
            (2, CameraState::Failed, CameraReason::NotFound),
            (19, CameraState::Failed, CameraReason::NotFound),
            (6, CameraState::Failed, CameraReason::NotFound),
            (16, CameraState::Failed, CameraReason::Busy),
            (13, CameraState::Failed, CameraReason::Permission),
            (1, CameraState::Failed, CameraReason::Permission),
            (5, CameraState::Degraded, CameraReason::Io),
            (12, CameraState::Degraded, CameraReason::Io),
            (28, CameraState::Degraded, CameraReason::Io),
            (105, CameraState::Degraded, CameraReason::Io),
        ] {
            for stage in [
                CaptureStage::Open,
                CaptureStage::QueryCap,
                CaptureStage::Format,
                CaptureStage::Stream,
            ] {
                let c = classify_capture_error(&io_err(stage, code));
                assert_eq!((c.state, c.reason), (state, reason), "code={code} stage={stage:?}");
            }
        }
        let fmt = capture_format_no_errno();
        let c = classify_capture_error(&fmt);
        assert_eq!((c.state, c.reason), (CameraState::Blocked, CameraReason::Format));
        let unsupported = CaptureError::Unsupported("MJPG".into());
        let c = classify_capture_error(&unsupported);
        assert_eq!((c.state, c.reason), (CameraState::Blocked, CameraReason::Format));
        let timeout = CaptureError::Stream {
            path: "/dev/video0".into(),
            source: std::io::Error::new(std::io::ErrorKind::TimedOut, "VIDIOC_DQBUF"),
        };
        let c = classify_capture_error(&timeout);
        assert_eq!((c.state, c.reason), (CameraState::Failed, CameraReason::NoFrames));
    }

    fn capture_format_no_errno() -> CaptureError {
        CaptureError::Format {
            path: "/dev/video0".into(),
            message: "no supported format".into(),
            source: None,
        }
    }

    #[test]
    fn device_lock_reports_holder_pid_and_releases_on_drop() {
        let dir = tempfile::tempdir().expect("tempdir");
        let first = DeviceLock::acquire_in("/dev/null", dir.path()).expect("first lock");
        let second = DeviceLock::acquire_in("/dev/null", dir.path()).unwrap_err();
        assert_eq!(second, DeviceLockError::Busy { holder_pid: Some(std::process::id()) });
        drop(first);
        assert!(DeviceLock::acquire_in("/dev/null", dir.path()).is_ok());
    }

    #[test]
    fn capturer_process_alive_rejects_nonexistent_source_id() {
        assert!(!capturer_process_alive("definitely-not-a-running-camera-id"));
    }

    #[test]
    fn keyframe_signal_is_consumed_once() {
        let s = KeyframeSignal::new();
        assert!(!s.take_request());
        s.request();
        assert!(s.take_request());
        assert!(!s.take_request());
    }

    #[test]
    fn backoff_doubles_to_cap_and_resets() {
        let mut b = Backoff::new();
        let bases: Vec<u64> = (0..9).map(|_| b.next_base_ms()).collect();
        assert_eq!(bases, vec![250, 500, 1000, 2000, 4000, 8000, 16000, 30000, 30000]);
        b.reset();
        assert_eq!(b.next_base_ms(), 250);
    }

    #[test]
    fn backoff_jitter_stays_within_25_percent() {
        let mut b = Backoff::new();
        for base in [250u64, 500, 1000] {
            let d = b.next_delay().as_millis() as f64;
            assert!(
                d >= base as f64 * 0.75 - 1.0 && d <= base as f64 * 1.25 + 1.0,
                "base={base} delay={d}"
            );
        }
    }
}
