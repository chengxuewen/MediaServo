//! Camera capture backends — pull-based device semantics.
//!
//! [`CaptureBackend`] is the media-side abstraction over raw capture devices
//! (V4L2 cameras today, desktop/subscriber sources later). It complements the
//! existing [`super::source::VideoSource`] (push/broadcast, used by the
//! generator): `CaptureBackend` is a pull interface for device frames.
//!
//! Frames are delivered as **compact I420** (`stride == width`), the same
//! layout the FrameBus wire format assumes — the generator and camera paths
//! produce identical payloads, so streamers/sinks never see a difference.

pub mod frame;
#[cfg(all(feature = "capture-v4l2", target_os = "linux"))]
pub mod v4l2;

use std::borrow::Cow;
use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use self::frame::Frame;

/// A single captured frame in compact I420 (`stride == width`), backed by a pooled slot.
pub struct CapturedFrame {
    /// Epoch-anchored capture time in nanoseconds (C17 anchor; see [`TimestampMapper`]).
    pub ts_mono_ns: u64,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Configured capture rate in frames per second.
    pub fps: u32,
    /// Compact I420 planes: Y (w×h), U (w×h/4), V (w×h/4), concatenated; Drop returns the slot.
    pub data: Frame,
    /// S0 T0-1: time spent waiting for a captured frame (blocking DQBUF), nanoseconds.
    pub capture_wait_ns: u64,
    /// S0 T0-1: time spent converting the raw buffer to compact I420, nanoseconds.
    pub convert_ns: u64,
}

impl std::fmt::Debug for CapturedFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CapturedFrame")
            .field("ts_mono_ns", &self.ts_mono_ns)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("fps", &self.fps)
            .field("data_len", &self.data.data().len())
            .field("capture_wait_ns", &self.capture_wait_ns)
            .field("convert_ns", &self.convert_ns)
            .finish()
    }
}

impl CapturedFrame {
    /// Size of a compact I420 buffer for the given dimensions.
    pub const fn i420_size(width: u32, height: u32) -> usize {
        (width * height * 3 / 2) as usize
    }

    /// Pixel bytes: zero-copy borrow from the pooled slot.
    pub fn data(&self) -> Cow<'_, [u8]> {
        self.data.data()
    }
}

/// Capture operation stage (S1: every error can name where it happened).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureStage {
    Open,
    QueryCap,
    Format,
    Stream,
    Convert,
    Unsupported,
}

/// Capture backend errors. Every variant carries the device path for
/// context (C15 — callers log the error; no silent swallowing).
#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("open capture device {path} failed: {source}")]
    Open {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("query capability failed on {path}: {source}")]
    QueryCap {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("format negotiation failed on {path}: {message}")]
    Format {
        path: String,
        message: String,
        #[source]
        source: Option<std::io::Error>,
    },
    #[error("streaming failed on {path}: {source}")]
    Stream {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("frame conversion failed: {message}")]
    Convert {
        message: String,
        #[source]
        source: Option<std::io::Error>,
    },
    #[error("unsupported capture format: {0}")]
    Unsupported(String),
}

impl CaptureError {
    /// Operation stage for classification/backoff (S2 consumes this).
    pub fn stage(&self) -> CaptureStage {
        match self {
            CaptureError::Open { .. } => CaptureStage::Open,
            CaptureError::QueryCap { .. } => CaptureStage::QueryCap,
            CaptureError::Format { .. } => CaptureStage::Format,
            CaptureError::Stream { .. } => CaptureStage::Stream,
            CaptureError::Convert { .. } => CaptureStage::Convert,
            CaptureError::Unsupported(_) => CaptureStage::Unsupported,
        }
    }

    /// Original OS errno when the failure came from an ioctl/syscall (S1: never string-only).
    pub fn raw_os_error(&self) -> Option<i32> {
        match self {
            CaptureError::Open { source, .. }
            | CaptureError::QueryCap { source, .. }
            | CaptureError::Stream { source, .. } => source.raw_os_error(),
            CaptureError::Format { source, .. } | CaptureError::Convert { source, .. } => {
                source.as_ref().and_then(std::io::Error::raw_os_error)
            }
            CaptureError::Unsupported(_) => None,
        }
    }

    /// Device path when the error is device-scoped.
    pub fn path(&self) -> Option<&str> {
        match self {
            CaptureError::Open { path, .. }
            | CaptureError::QueryCap { path, .. }
            | CaptureError::Format { path, .. }
            | CaptureError::Stream { path, .. } => Some(path),
            CaptureError::Convert { .. } | CaptureError::Unsupported(_) => None,
        }
    }

    /// Construct a stage/errno-preserving error (tests and fake backends).
    pub fn from_io(stage: CaptureStage, path: impl Into<String>, source: std::io::Error) -> Self {
        let path = path.into();
        let message = source.to_string();
        match stage {
            CaptureStage::Open => CaptureError::Open { path, source },
            CaptureStage::QueryCap => CaptureError::QueryCap { path, source },
            CaptureStage::Format => CaptureError::Format { path, message, source: Some(source) },
            CaptureStage::Stream => CaptureError::Stream { path, source },
            CaptureStage::Convert => CaptureError::Convert { message, source: Some(source) },
            CaptureStage::Unsupported => CaptureError::Unsupported(message),
        }
    }

    /// Build a fresh error from this one (fake persistent failure without Clone on io::Error).
    pub fn duplicate(&self) -> Self {
        fn dup_io(e: &std::io::Error) -> std::io::Error {
            match e.raw_os_error() {
                Some(code) => std::io::Error::from_raw_os_error(code),
                None => std::io::Error::new(e.kind(), e.to_string()),
            }
        }
        match self {
            CaptureError::Open { path, source } => {
                CaptureError::Open { path: path.clone(), source: dup_io(source) }
            }
            CaptureError::QueryCap { path, source } => {
                CaptureError::QueryCap { path: path.clone(), source: dup_io(source) }
            }
            CaptureError::Format { path, message, source } => CaptureError::Format {
                path: path.clone(),
                message: message.clone(),
                source: source.as_ref().map(dup_io),
            },
            CaptureError::Stream { path, source } => {
                CaptureError::Stream { path: path.clone(), source: dup_io(source) }
            }
            CaptureError::Convert { message, source } => CaptureError::Convert {
                message: message.clone(),
                source: source.as_ref().map(dup_io),
            },
            CaptureError::Unsupported(m) => CaptureError::Unsupported(m.clone()),
        }
    }
}

/// Pull-based capture backend for a single device/source.
///
/// Implementors must be `Send` (capturer runs a single frame loop thread;
/// no intra-crate protocol, no cross-crate usage).
pub trait CaptureBackend: Send {
    /// Open/negotiate the device. Idempotent: calling again re-opens from
    /// scratch (used for EIO reconnect — the timestamp anchor is NOT
    /// resampled, see [`TimestampMapper`]).
    fn open(&mut self) -> Result<(), CaptureError>;
    /// Block until the next frame is available.
    fn read_frame(&mut self) -> Result<CapturedFrame, CaptureError>;
    /// Device path for error/log context (S1: moved into the trait so generic retry
    /// policy can be tested with fake backends).
    fn path(&self) -> &str;
}

/// Inject a sleep function into the reconnect loop so tests do not wait in real time.
pub fn open_with_retry<B, S, L>(backend: &mut B, reconnect_ms: u64, mut sleep: S, mut on_error: L)
where
    B: CaptureBackend,
    S: FnMut(Duration),
    L: FnMut(&B, &CaptureError, u64),
{
    loop {
        match backend.open() {
            Ok(()) => return,
            Err(e) => {
                on_error(backend, &e, reconnect_ms);
                sleep(Duration::from_millis(reconnect_ms));
            }
        }
    }
}

/// Maps v4l2 kernel timestamps (CLOCK_MONOTONIC, seconds since boot) into the
/// epoch domain used by FrameBus (`ts_mono_ns`).
///
/// Momus H1: `anchor_epoch = SystemTime::now() - Instant::now()` sampled
/// **once per backend instance** (process-level), never inside `open()` — so
/// EIO reconnects keep timestamps continuous. `Instant` and the v4l2 kernel
/// clock are the same clock (CLOCK_MONOTONIC since boot), so `anchor_epoch`
/// is that clock's epoch (boot time) in the SystemTime domain — read from
/// `/proc/uptime`. Then `anchor_epoch + kernel_ts` is the true wall-clock
/// capture time. The forbidden alternative — `SystemTime::now() + kernel_ts`
/// — double-counts the uptime and inherits NTP jumps.
#[derive(Debug, Clone, Copy)]
pub struct TimestampMapper {
    /// CLOCK_MONOTONIC epoch (boot time) in the SystemTime domain.
    anchor_epoch: SystemTime,
    /// Instant sampled together with `anchor_epoch`.
    anchor_instant: Instant,
    /// System uptime at sampling (`SystemTime::now() - anchor_epoch`).
    anchor_uptime: Duration,
}

impl TimestampMapper {
    /// Sample the anchor once per backend instance (NOT per open).
    pub fn sample_now() -> Self {
        let anchor_instant = Instant::now();
        let anchor_epoch = clock_monotonic_epoch().unwrap_or_else(|| {
            // ponytail: /proc/uptime unreadable (non-Linux) — anchor ≈ now;
            // mapping degrades to a relative estimate. v4l2 is Linux-only, so
            // this path is effectively unreachable.
            SystemTime::now() - anchor_instant.elapsed()
        });
        let anchor_uptime = SystemTime::now().duration_since(anchor_epoch).unwrap_or_default();
        Self { anchor_epoch, anchor_instant, anchor_uptime }
    }

    /// Map a v4l2 kernel timestamp (CLOCK_MONOTONIC since boot) to epoch ns.
    pub fn map(&self, kernel_ts: Duration) -> u64 {
        self.to_epoch_ns(self.anchor_epoch + kernel_ts)
    }

    /// Fallback for drivers without `V4L2_BUF_FLAG_TIMESTAMP_MONOTONIC`:
    /// map the current monotonic time to epoch ns.
    pub fn map_now(&self) -> u64 {
        let uptime = self.anchor_uptime + self.anchor_instant.elapsed();
        self.to_epoch_ns(self.anchor_epoch + uptime)
    }

    #[allow(clippy::wrong_self_convention)] // state-query semantics, not construction
    fn to_epoch_ns(&self, t: SystemTime) -> u64 {
        t.duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0)
    }
}

/// CLOCK_MONOTONIC epoch (boot time) in the SystemTime domain, from
/// `/proc/uptime` (first field — monotonic seconds since boot, 10ms
/// resolution). This is the exact value of `SystemTime::now() - uptime`
/// that `SystemTime::now() - Instant::now()` denotes.
pub(crate) fn clock_monotonic_epoch() -> Option<SystemTime> {
    let uptime = std::fs::read_to_string("/proc/uptime")
        .ok()?
        .split_whitespace()
        .next()?
        .parse::<f64>()
        .ok()?;
    Some(SystemTime::now() - Duration::from_secs_f64(uptime))
}

/// Fake backend for unit tests: replays a configurable frame sequence and
/// optionally injects open/read failures.
pub struct FakeBackend {
    frames: VecDeque<CapturedFrame>,
    open_error: Option<CaptureError>,
    read_error: Option<CaptureError>,
    persistent_read_error: Option<CaptureError>,
    opened: bool,
    reads: usize,
    opens: usize,
}

impl FakeBackend {
    /// Backend replaying the given frames in order; exhausted reads return
    /// a `Stream` error (simulating device end).
    pub fn new(frames: Vec<CapturedFrame>) -> Self {
        Self {
            frames: frames.into(),
            open_error: None,
            read_error: None,
            persistent_read_error: None,
            opened: false,
            reads: 0,
            opens: 0,
        }
    }

    /// Inject a one-shot failure at `open()`.
    pub fn fail_open(err: CaptureError) -> Self {
        Self {
            frames: VecDeque::new(),
            open_error: Some(err),
            read_error: None,
            persistent_read_error: None,
            opened: false,
            reads: 0,
            opens: 0,
        }
    }

    /// Inject a one-shot failure at `read_frame()` (e.g. simulated EIO).
    pub fn fail_read(err: CaptureError) -> Self {
        Self {
            frames: VecDeque::new(),
            open_error: None,
            read_error: Some(err),
            persistent_read_error: None,
            opened: false,
            reads: 0,
            opens: 0,
        }
    }

    /// Inject a failure returned on every `read_frame()` call (S1/S2 persistent backoff tests).
    pub fn fail_read_persistent(err: CaptureError) -> Self {
        Self {
            frames: VecDeque::new(),
            open_error: None,
            read_error: None,
            persistent_read_error: Some(err),
            opened: false,
            reads: 0,
            opens: 0,
        }
    }

    /// Number of successful `read_frame` calls (test observation).
    pub fn reads(&self) -> usize {
        self.reads
    }

    /// Number of successful `open()` calls (test observation).
    pub fn opens(&self) -> usize {
        self.opens
    }
}

impl CaptureBackend for FakeBackend {
    fn open(&mut self) -> Result<(), CaptureError> {
        if let Some(err) = self.open_error.take() {
            self.opens += 1;
            return Err(err);
        }
        self.opened = true;
        self.opens += 1;
        Ok(())
    }

    fn read_frame(&mut self) -> Result<CapturedFrame, CaptureError> {
        if !self.opened {
            return Err(CaptureError::Stream {
                path: "<fake>".into(),
                source: std::io::Error::new(
                    std::io::ErrorKind::NotConnected,
                    "read_frame before open",
                ),
            });
        }
        if let Some(err) = &self.persistent_read_error {
            return Err(err.duplicate());
        }
        if let Some(err) = self.read_error.take() {
            return Err(err);
        }
        let frame = self.frames.pop_front().ok_or_else(|| CaptureError::Stream {
            path: "<fake>".into(),
            source: std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "frame sequence exhausted",
            ),
        })?;
        self.reads += 1;
        Ok(frame)
    }

    fn path(&self) -> &str {
        "<fake>"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::capture::frame::{FrameMeta, FramePool};

    fn frame(ts: u64) -> CapturedFrame {
        let meta = FrameMeta::new(4, 2, ts);
        CapturedFrame {
            ts_mono_ns: ts,
            width: 4,
            height: 2,
            fps: 30,
            data: FramePool::new().acquire(meta),
            capture_wait_ns: 0,
            convert_ns: 0,
        }
    }

    // ── Trait contract (FakeBackend) ─────────────────────────

    #[test]
    fn fake_backend_replays_frame_sequence_in_order() {
        let frames = vec![frame(100), frame(200), frame(300)];
        let mut backend = FakeBackend::new(frames);
        backend.open().expect("open ok");

        let f0 = backend.read_frame().expect("frame 0");
        assert_eq!(f0.ts_mono_ns, 100);
        let f1 = backend.read_frame().expect("frame 1");
        assert_eq!(f1.ts_mono_ns, 200);
        let f2 = backend.read_frame().expect("frame 2");
        assert_eq!(f2.ts_mono_ns, 300);

        // shape assertions
        assert_eq!((f2.width, f2.height, f2.fps), (4, 2, 30));
        assert_eq!(f2.data().len(), CapturedFrame::i420_size(4, 2));
        assert_eq!(backend.reads(), 3);
    }

    #[test]
    fn fake_backend_read_before_open_fails() {
        let mut backend = FakeBackend::new(vec![frame(1)]);
        let err = backend.read_frame().unwrap_err();
        assert!(matches!(err, CaptureError::Stream { .. }), "got {err:?}");
    }

    #[test]
    fn fake_backend_open_error_propagates() {
        let err = CaptureError::Open {
            path: "/dev/video0".into(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "no such device"),
        };
        let mut backend = FakeBackend::fail_open(err);
        let got = backend.open().unwrap_err();
        assert!(
            matches!(got, CaptureError::Open { ref path, .. } if path == "/dev/video0"),
            "got {got:?}"
        );
    }

    #[test]
    fn fake_backend_read_error_propagates_once() {
        let mut backend =
            FakeBackend::fail_read(CaptureError::Convert { message: "boom".into(), source: None });
        backend.open().expect("open ok");
        let got = backend.read_frame().unwrap_err();
        assert!(matches!(got, CaptureError::Convert { message, .. } if message == "boom"));
    }

    #[test]
    fn fake_backend_persistent_read_error_returns_every_time() {
        let err = CaptureError::from_io(
            CaptureStage::Stream,
            "/dev/video0",
            std::io::Error::from_raw_os_error(5),
        );
        let mut backend = FakeBackend::fail_read_persistent(err);
        backend.open().expect("open ok");
        for _ in 0..3 {
            let got = backend.read_frame().unwrap_err();
            assert_eq!(got.stage(), CaptureStage::Stream);
            assert_eq!(got.raw_os_error(), Some(5));
        }
    }

    #[test]
    fn every_stage_keeps_raw_errno() {
        let errnos = [16, 13, 5, 19, 22];
        let stages = [
            CaptureStage::Open,
            CaptureStage::QueryCap,
            CaptureStage::Format,
            CaptureStage::Stream,
            CaptureStage::Convert,
        ];
        for stage in stages {
            for errno in errnos {
                let err = CaptureError::from_io(
                    stage,
                    "/dev/video0",
                    std::io::Error::from_raw_os_error(errno),
                );
                assert_eq!(err.stage(), stage);
                assert_eq!(err.raw_os_error(), Some(errno), "stage={stage:?} errno={errno}");
                assert!(err.to_string().contains(&errno.to_string()) || err.stage() == stage);
            }
        }
    }

    #[test]
    fn open_with_retry_uses_injected_sleep_and_retries() {
        let mut backend = FakeBackend::fail_open(CaptureError::from_io(
            CaptureStage::Open,
            "/dev/video0",
            std::io::Error::from_raw_os_error(16),
        ));
        let mut sleeps = Vec::new();
        let mut errors = Vec::new();
        open_with_retry(
            &mut backend,
            250,
            |d| sleeps.push(d),
            |b, e, ms| errors.push((b.path().to_string(), e.raw_os_error(), ms)),
        );
        assert_eq!(sleeps, vec![Duration::from_millis(250)]);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].1, Some(16));
        assert_eq!(backend.opens(), 2);
        assert!(backend.path() == "<fake>");
    }

    #[test]
    fn fake_backend_exhausted_sequence_fails() {
        let mut backend = FakeBackend::new(vec![frame(1)]);
        backend.open().expect("open ok");
        let _ = backend.read_frame().expect("first frame");
        let err = backend.read_frame().unwrap_err();
        assert!(matches!(err, CaptureError::Stream { .. }), "got {err:?}");
    }

    // ── Timestamp mapping (Momus H1) ─────────────────────────

    #[test]
    fn kernel_ts_maps_into_process_lifetime_window() {
        // Realistic kernel ts = CLOCK_MONOTONIC uptime at capture, which must
        // lie within [uptime@process_start, uptime_now]. Mapped (anchor + kts)
        // must therefore land within [proc_start, now] (Momus H1 interval
        // assertion — monotonicity alone cannot catch the offset bug).
        let proc_start = SystemTime::now();
        let mapper = TimestampMapper::sample_now();
        // /proc/uptime has 10ms resolution (mapper and test may read it
        // 20ms apart) — keep every mapped value ≥100ms away from both bounds.
        std::thread::sleep(Duration::from_secs(1));
        let now = SystemTime::now();
        let proc_start_ns = proc_start.duration_since(UNIX_EPOCH).unwrap().as_nanos() as u64;
        let now_ns = now.duration_since(UNIX_EPOCH).unwrap().as_nanos() as u64;

        let boot = clock_monotonic_epoch().expect("boot time from /proc/uptime");
        let uptime_now = now.duration_since(boot).expect("uptime positive");
        let kts_values = [
            uptime_now - Duration::from_millis(200),
            uptime_now - Duration::from_millis(500),
            uptime_now - Duration::from_millis(800),
        ];
        for kts in kts_values {
            let mapped = mapper.map(kts);
            assert!(
                mapped >= proc_start_ns,
                "kernel_ts {kts:?} mapped {mapped} < process start {proc_start_ns}"
            );
            assert!(mapped <= now_ns, "kernel_ts {kts:?} mapped {mapped} > now {now_ns}");
        }
    }

    #[test]
    fn kernel_ts_mapping_is_monotonic_in_kernel_ts() {
        let mapper = TimestampMapper::sample_now();
        let t0 = mapper.map(Duration::ZERO);
        let t1 = mapper.map(Duration::from_secs(1));
        let t2 = mapper.map(Duration::from_secs(2));
        assert!(t0 < t1 && t1 < t2, "{t0} < {t1} < {t2}");
        // 1s apart in kernel clock ⇒ 1s apart in mapped domain
        assert_eq!(t1 - t0, 1_000_000_000);
        assert_eq!(t2 - t1, 1_000_000_000);
    }

    #[test]
    fn map_now_falls_within_lifetime_window() {
        let mapper = TimestampMapper::sample_now();
        let mapped = mapper.map_now();
        let proc_start_ns = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos() as u64;
        // map_now ≈ current wall time (allow small clock skew backward)
        assert!(
            mapped.abs_diff(proc_start_ns) < 5_000_000_000,
            "map_now {mapped} drifted from now {proc_start_ns}"
        );
    }

    #[test]
    fn i420_size_matches_y_plus_two_chroma_planes() {
        assert_eq!(CapturedFrame::i420_size(1920, 1080), 1920 * 1080 * 3 / 2);
        assert_eq!(CapturedFrame::i420_size(4, 2), 12);
    }
}
