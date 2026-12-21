//! host-capturer: capture process (Task C1) — camera video → FrameBus publish (I420).
//!
//! Usage: `host-capturer --camera <id> --config <host.yaml path> --token <token file path> [--reconnect-ms <ms>]`
//!
//! Flow: read host.yaml video source config (mode/width/height/fps/input/reconnect_ms) → dispatch by mode:
//! generator → mediaservo-media `VideoFrameGenerator` produces frames (C17 monotonic clock guaranteed by
//! the generator); camera → `V4l2Backend` capture (blocking DQBUF is the pacing — no added sleep_until;
//! open/read failures retry with reconnect_ms backoff). Both paths publish topic `video/raw/<id>` uniformly
//! (payload = FrameMeta 36B + packed I420, matching the deck closed_loop wire format). desktop / subscriber
//! unimplemented — explicit error exit (no silent downgrade, C36).

#![deny(clippy::print_stdout, clippy::print_stderr)]

use mediaservo_common::path_safe;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use mediaservo_common::protocol::{CameraReason, CameraState, CameraStatus};
use mediaservo_host::camera_policy::{
    Backoff, DeviceLock, DeviceLockError, KeyframeSignal, StatusPublisher, classify_capture_error,
};
use mediaservo_host::perf_stats::{CaptureStats, ProcSampler};
use mediaservo_host::translate::SourceMode;
use mediaservo_link::{FrameBus, FrameMeta, FrameTopic, TokenFile};
use mediaservo_media::base::buffer::VideoBuffer;
use mediaservo_media::base::frame::BoxVideoFrame;
use mediaservo_media::error::MediaError;
use mediaservo_media::pipeline::generator::fonts::Anchor;
use mediaservo_media::pipeline::generator::{
    BitmapFont, ColorStrategy, PatternMode, SquaresConfig, TextBurner, TimestampFormat,
    TimestampOverlay, VideoFrameGenerator,
};
use mediaservo_media::pipeline::sink::{VideoSink, VideoSinkWants};
use mediaservo_media::pipeline::source::VideoSource;

#[cfg(all(feature = "capture-v4l2", target_os = "linux"))]
use mediaservo_media::pipeline::capture::v4l2::{CaptureFormat, RawCapturedFrame, V4l2Backend};
#[cfg(all(feature = "capture-v4l2", target_os = "linux"))]
use mediaservo_media::pipeline::capture::{CaptureBackend, CaptureError};

/// FrameMeta pixel format: 1 = I420 (D243 enum).
const FORMAT_I420: u8 = 1;

/// Permanent publish failure (e.g. token ACL denial): log once and let main exit non-zero.
static FATAL_PUBLISH: AtomicBool = AtomicBool::new(false);

async fn wait_fatal_publish() {
    loop {
        if FATAL_PUBLISH.load(Ordering::Acquire) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Default reconnect interval after capture failure (ms; applies when host.yaml `reconnect_ms` is unset).
const DEFAULT_RECONNECT_MS: u64 = 5000;
/// S2 ⑪ default open/negotiation timeout (ms).
const DEFAULT_OPEN_TIMEOUT_MS: u64 = 10_000;

const USAGE: &str = "Usage: host-capturer --camera <id> --config <host.yaml> --token <token file> [--reconnect-ms <ms>]";

struct Args {
    camera: String,
    config: PathBuf,
    token: PathBuf,
    /// Reconnect interval ms after capture failure (backoff on open failure / stream error; default 5000).
    #[allow(dead_code)]
    reconnect_ms: u64,
    /// Open/negotiation timeout ms (S2 ⑪; default 10000).
    open_timeout_ms: u64,
    /// S4 explicit capture pixel format (auto/yuyv/nv12/mjpg).
    format: String,
    /// S4 mmap buffer count (default 4).
    buffers: u32,
}

fn parse_args() -> Result<Args, String> {
    parse_args_from(path_safe::utf8_args_tail().unwrap_or_else(|e| fail_exit(&e, 2)).into_iter())
}

fn parse_args_from<I: Iterator<Item = String>>(mut args: I) -> Result<Args, String> {
    let mut camera: Option<String> = None;
    let mut config: Option<PathBuf> = None;
    let mut token: Option<PathBuf> = None;
    let mut reconnect_ms: Option<u64> = None;
    let mut open_timeout_ms: Option<u64> = None;
    let mut format: Option<String> = None;
    let mut buffers: Option<u32> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--camera" => camera = Some(args.next().ok_or("--camera missing value")?),
            "--config" => {
                config = Some(PathBuf::from(args.next().ok_or("--config missing value")?))
            }
            "--token" => token = Some(PathBuf::from(args.next().ok_or("--token missing value")?)),
            "--reconnect-ms" => {
                let v = args.next().ok_or("--reconnect-ms missing value")?;
                reconnect_ms =
                    Some(v.parse().map_err(|e| format!("--reconnect-ms parse failed: {e}"))?);
            }
            "--open-timeout-ms" => {
                let v = args.next().ok_or("--open-timeout-ms missing value")?;
                open_timeout_ms =
                    Some(v.parse().map_err(|e| format!("--open-timeout-ms parse failed: {e}"))?);
            }
            "--format" => {
                format = Some(args.next().ok_or("--format missing value")?);
            }
            "--buffers" => {
                let v = args.next().ok_or("--buffers missing value")?;
                buffers = Some(v.parse().map_err(|e| format!("--buffers parse failed: {e}"))?);
            }
            _ => return Err(format!("unknown arg: {arg}")),
        }
    }
    Ok(Args {
        camera: camera.ok_or("missing --camera")?,
        config: config.ok_or("missing --config")?,
        token: token.ok_or("missing --token")?,
        reconnect_ms: reconnect_ms.unwrap_or(DEFAULT_RECONNECT_MS),
        open_timeout_ms: open_timeout_ms.unwrap_or(DEFAULT_OPEN_TIMEOUT_MS),
        format: format.unwrap_or_else(|| "auto".to_string()),
        buffers: buffers.unwrap_or(4),
    })
}

/// Capture backend selection (pure function, unit-testable). camera → V4l2 (input is the device path);
/// generator → as-is (not behind the trait — push model incompatible with pull semantics);
/// desktop/subscriber → unsupported (C15 error exit).
#[derive(Debug, Clone, PartialEq, Eq)]
enum BackendKind {
    V4l2 { path: String, width: u32, height: u32, fps: u32 },
    Generator,
    Unsupported(&'static str),
}

fn select_backend(
    mode: SourceMode,
    input: Option<&str>,
    width: u32,
    height: u32,
    fps: u32,
) -> BackendKind {
    match mode {
        SourceMode::Generator => BackendKind::Generator,
        SourceMode::Camera => match input {
            Some(path) if !path.trim().is_empty() => {
                BackendKind::V4l2 { path: path.to_string(), width, height, fps }
            }
            _ => BackendKind::Unsupported(
                "camera requires an input device path (e.g. /dev/video0 or a stable /dev/v4l/by-id/ path)",
            ),
        },
        SourceMode::Desktop => {
            BackendKind::Unsupported("desktop capture not implemented (screen capture to follow)")
        }
        SourceMode::Subscriber => BackendKind::Unsupported(
            "subscriber consumption not implemented (external source subscription to follow)",
        ),
    }
}

/// FrameBus publish sink: generator thread → publish (payload = FrameMeta + packed I420).
/// The generator ignores Err returned by the sink; publish failures are logged here (C15, no silent frame drop).
struct FrameBusSink {
    bus: Arc<FrameBus>,
    /// Base (v0) topic: `video/raw/<id>`.
    topic: FrameTopic,
    /// Publish v0 alongside the v1 dialect topic (`wire.legacy_v0`).
    legacy_v0: bool,
    seq: AtomicU64,
    /// S0 T0 stage timings (capture cadence / pack-convert / publish).
    stats: Arc<CaptureStats>,
    last_frame_at: std::sync::Mutex<Option<Instant>>,
    keyframe_signal: Arc<KeyframeSignal>,
    first_frame: std::sync::atomic::AtomicBool,
}

fn build_v1_header(
    base_topic: &FrameTopic,
    seq: u64,
    width: u32,
    height: u32,
    payload_len: usize,
    keyframe: bool,
    ts_mono_ns: u64,
) -> Option<(FrameTopic, FrameMeta, [u8; mediaservo_link::frame_v1::PACKED_I420_EXT_LEN])> {
    let Some(v1_topic_name) = mediaservo_link::frame_v1::dialect_topic(base_topic.as_str(), 1)
    else {
        tracing::error!(topic = %base_topic.as_str(), "v1 topic dialect unavailable (no '/')");
        return None;
    };
    let mut ext = [0u8; mediaservo_link::frame_v1::PACKED_I420_EXT_LEN];
    if mediaservo_link::frame_v1::write_packed_i420_ext(width, height, payload_len, &mut ext)
        .is_none()
    {
        tracing::error!(
            width,
            height,
            len = payload_len,
            "v1 extension unavailable (bad I420 shape)"
        );
        return None;
    }
    let meta = FrameMeta {
        seq,
        width,
        height,
        format: FORMAT_I420,
        version: 1,
        is_keyframe: keyframe,
        ts_mono_ns,
        ts_epoch_ns: 0,
    };
    Some((FrameTopic::new(v1_topic_name), meta, ext))
}

/// Report a publish failure; returns true when the link error is fatal (token ACL/permanent open error).
fn report_publish_error(
    version: &str,
    topic: &FrameTopic,
    seq: u64,
    e: &mediaservo_link::LinkError,
) -> bool {
    if mediaservo_host::link_tokens::is_fatal_link_open_error(e) {
        if !FATAL_PUBLISH.swap(true, Ordering::AcqRel) {
            tracing::error!(
                topic = %topic.as_str(),
                seq,
                error = %e,
                "publish {version} failed permanently — fix token ACL with `msrtc-host token renew <dir>`"
            );
        }
        return true;
    }
    tracing::error!(topic = %topic.as_str(), seq, "publish {version} failed: {e}");
    false
}

/// Publish one packed I420 frame: v0 (`video/raw/<id>`) and v1 (`video/raw/v1/<id>`, MSF1 extension).
/// Window multi-publish (PLAN §1.9.5, ruling 6): both dialect topics carry the same seq/timestamps;
/// the v1 copy costs one extra SHM copy per frame.
#[allow(clippy::too_many_arguments)] // capture pump parameter group (8 args after D274); bundling = separate refactor
fn publish_i420(
    bus: &FrameBus,
    base_topic: &FrameTopic,
    legacy_v0: bool,
    seq: &AtomicU64,
    keyframe: bool,
    width: u32,
    height: u32,
    ts_mono_ns: u64,
    segments: &[&[u8]],
) -> u64 {
    let mut passes = 0u64;
    let seq = seq.fetch_add(1, Ordering::Relaxed);
    let payload_len = segments.iter().map(|s| s.len()).sum::<usize>();
    if legacy_v0 {
        let meta = FrameMeta {
            seq,
            width,
            height,
            format: FORMAT_I420,
            version: 0,
            is_keyframe: keyframe,
            ts_mono_ns,
            ts_epoch_ns: 0,
        };
        match bus.publish_segments(base_topic, segments, &meta) {
            Ok(()) => passes += 1,
            Err(e) => {
                if report_publish_error("v0", base_topic, seq, &e) {
                    return passes;
                }
            }
        }
    }
    let Some((v1_topic, meta, ext)) =
        build_v1_header(base_topic, seq, width, height, payload_len, keyframe, ts_mono_ns)
    else {
        return passes;
    };
    // S3 v1 scatter write: meta + MSF1 extension + payload segments, no join allocation.
    let empty: &[u8] = &[];
    let mut v1_segments = [empty; 4];
    if segments.len() > 3 {
        tracing::error!(
            segments = segments.len(),
            "I420 publish supports at most 3 payload segments"
        );
        return passes;
    }
    v1_segments[0] = &ext;
    v1_segments[1..=segments.len()].copy_from_slice(segments);
    match bus.publish_segments(&v1_topic, &v1_segments[..segments.len() + 1], &meta) {
        Ok(()) => passes += 1,
        Err(e) => {
            if report_publish_error("v1", &v1_topic, seq, &e) {
                return passes;
            }
        }
    }
    passes
}

impl VideoSink<BoxVideoFrame> for FrameBusSink {
    fn on_frame(&self, frame: &BoxVideoFrame) -> Result<VideoSinkWants, MediaError> {
        if FATAL_PUBLISH.load(Ordering::Acquire) {
            return Ok(VideoSinkWants::default());
        }
        let now = Instant::now();
        let capture_wait_ns = {
            let mut last = self.last_frame_at.lock().unwrap_or_else(|e| e.into_inner());
            last.replace(now).map(|prev| now.duration_since(prev).as_nanos() as u64).unwrap_or(0)
        };
        let buf = frame
            .buffer
            .as_i420()
            .ok_or_else(|| MediaError::Internal("frame buffer not I420".into()))?;
        debug_assert_eq!(
            buf.stride_y,
            buf.width(),
            "generator buffer must use packed layout (payload wire-format assumption)"
        );
        let convert_start = Instant::now();
        let segments: [&[u8]; 3] =
            [buf.data_y.as_slice(), buf.data_u.as_slice(), buf.data_v.as_slice()];
        let convert_ns = convert_start.elapsed().as_nanos() as u64;
        let keyframe = self.first_frame.swap(false, std::sync::atomic::Ordering::AcqRel)
            || self.keyframe_signal.take_request();
        let publish_start = Instant::now();
        let passes = publish_i420(
            &self.bus,
            &self.topic,
            self.legacy_v0,
            &self.seq,
            keyframe,
            buf.width(),
            buf.height(),
            (frame.timestamp_us.max(0) as u64) * 1000,
            &segments,
        );
        let publish_ns = publish_start.elapsed().as_nanos() as u64;
        self.stats.record_frame(capture_wait_ns, convert_ns, publish_ns);
        self.stats.record_write_passes(passes);
        Ok(VideoSinkWants::default())
    }
}

/// V4L2 frame loop (blocking DQBUF is the pacing — no added sleep_until; generator keeps the C17 absolute timeline).
/// read failures: Convert errors drop the frame without exiting (transient errors must not kill the process);
/// others (Stream/Open/Format/Unsupported) → reconnect backoff (open() is idempotent, timestamp anchoring is
/// not re-sampled — ts stays continuous across reconnects, Momus H1).
fn publish_camera_status(status_pub: &StatusPublisher, status: CameraStatus) {
    if FATAL_PUBLISH.load(Ordering::Acquire) {
        return;
    }
    if let Err(e) = status_pub.publish_if_changed(&status) {
        if e.contains("acl denied") || e.contains("topic already has a publisher") {
            if !FATAL_PUBLISH.swap(true, Ordering::AcqRel) {
                tracing::error!(
                    error = %e,
                    "camera status publish failed permanently — fix token ACL with `msrtc-host token renew <dir>`"
                );
            }
            return;
        }
        tracing::warn!("camera status publish failed: {e}");
    }
}

#[cfg(all(feature = "capture-v4l2", target_os = "linux"))]
fn reopen_with_backoff(
    backend: &mut V4l2Backend,
    backoff: &mut Backoff,
    stats: &CaptureStats,
    status_pub: &StatusPublisher,
) {
    loop {
        match backend.open() {
            Ok(()) => return,
            Err(e) => {
                stats.record_reconnect();
                let c = classify_capture_error(&e);
                tracing::warn!(
                    path = %backend.path(),
                    error = %e,
                    state = ?c.state,
                    reason = ?c.reason,
                    "capture open failed — retrying in backoff"
                );
                publish_camera_status(
                    status_pub,
                    CameraStatus::new(c.state, Some(c.reason), c.message),
                );
                std::thread::sleep(backoff.next_delay());
            }
        }
    }
}

#[cfg(all(feature = "capture-v4l2", target_os = "linux"))]
fn publish_direct_frame(
    raw: &RawCapturedFrame<'_>,
    bus: &FrameBus,
    base_topic: &FrameTopic,
    seq: u64,
    keyframe: bool,
    stats: &CaptureStats,
) -> Result<(u64, u64, u64), CaptureError> {
    let width = raw.width();
    let height = raw.height();
    let payload_len = (width as usize) * (height as usize) * 3 / 2;
    let Some((v1_topic, meta, ext)) =
        build_v1_header(base_topic, seq, width, height, payload_len, keyframe, raw.ts_mono_ns())
    else {
        return Ok((raw.capture_wait_ns(), 0, 0));
    };
    let mut convert_err: Option<String> = None;
    let mut convert_ns = 0u64;
    let op_start = Instant::now();
    // SAFETY: the converter writes every payload byte on Ok; on Err the closure
    // returns Err and FrameBus drops the loan without publishing/sending.
    let publish_result = unsafe {
        bus.publish_with_payload_uninit(&v1_topic, &[&ext], payload_len, &meta, |dst| {
            let convert_start = Instant::now();
            match raw.convert_to_compact_i420_into_uninit(dst) {
                Ok(()) => {
                    convert_ns = convert_start.elapsed().as_nanos() as u64;
                    Ok(())
                }
                Err(e) => {
                    let msg = e.to_string();
                    convert_err = Some(msg.clone());
                    Err(msg)
                }
            }
        })
    };
    if let Some(message) = convert_err {
        return Err(CaptureError::Convert { message, source: None });
    }
    if publish_result.is_ok() {
        stats.record_write_passes(1);
    }
    if let Err(e) = publish_result {
        report_publish_error("v1", &v1_topic, seq, &e);
    }
    let publish_ns = op_start.elapsed().as_nanos().saturating_sub(convert_ns as u128) as u64;
    Ok((raw.capture_wait_ns(), convert_ns, publish_ns))
}

#[cfg(all(feature = "capture-v4l2", target_os = "linux"))]
#[allow(clippy::too_many_arguments)]
fn run_v4l2_capture(
    mut backend: V4l2Backend,
    bus: Arc<FrameBus>,
    topic: FrameTopic,
    legacy_v0: bool,
    _reconnect_ms: u64,
    stats: Arc<CaptureStats>,
    status_pub: Arc<StatusPublisher>,
    keyframe_signal: Arc<KeyframeSignal>,
    open_tx: tokio::sync::oneshot::Sender<()>,
) {
    let mut backoff = Backoff::new();
    let device_path = backend.path().to_string();
    let _device_lock = loop {
        match DeviceLock::acquire(&device_path) {
            Ok(lock) => break lock,
            Err(DeviceLockError::Busy { holder_pid }) => {
                stats.record_reconnect();
                let message = match holder_pid {
                    Some(pid) => format!("device busy: held by pid {pid}"),
                    None => "device busy: held by another process".to_string(),
                };
                tracing::warn!(path = %device_path, %message, "device lock busy — retrying in backoff");
                publish_camera_status(
                    &status_pub,
                    CameraStatus::new(CameraState::Failed, Some(CameraReason::Busy), message),
                );
                std::thread::sleep(backoff.next_delay());
            }
            Err(DeviceLockError::Io(e)) => {
                stats.record_reconnect();
                tracing::warn!(path = %device_path, error = %e, "device lock/stat failed — retrying in backoff");
                publish_camera_status(
                    &status_pub,
                    CameraStatus::new(CameraState::Failed, Some(CameraReason::NotFound), e),
                );
                std::thread::sleep(backoff.next_delay());
            }
        }
    };
    reopen_with_backoff(&mut backend, &mut backoff, &stats, &status_pub);
    let _ = open_tx.send(());
    publish_camera_status(
        &status_pub,
        CameraStatus::new(CameraState::Running, None, "capture device open"),
    );
    let seq = AtomicU64::new(0);
    let mut healthy_since = Instant::now();
    let mut first_after_reconnect = true;
    loop {
        if FATAL_PUBLISH.load(Ordering::Acquire) {
            return;
        }
        let direct = !legacy_v0 && backend.supports_direct_i420();
        let frame_result: Result<(u64, u64, u64), CaptureError> = if direct {
            backend.read_frame_with(|raw| {
                if healthy_since.elapsed() >= Duration::from_secs(10) {
                    backoff.reset();
                }
                let keyframe = first_after_reconnect || keyframe_signal.take_request();
                first_after_reconnect = false;
                let seq_val = seq.fetch_add(1, Ordering::Relaxed);
                publish_direct_frame(raw, &bus, &topic, seq_val, keyframe, &stats)
            })
        } else {
            backend.read_frame().map(|frame| {
                if healthy_since.elapsed() >= Duration::from_secs(10) {
                    backoff.reset();
                }
                let keyframe = first_after_reconnect || keyframe_signal.take_request();
                first_after_reconnect = false;
                let publish_start = Instant::now();
                let data = frame.data();
                let segments: [&[u8]; 1] = [&data];
                let passes = publish_i420(
                    &bus,
                    &topic,
                    legacy_v0,
                    &seq,
                    keyframe,
                    frame.width,
                    frame.height,
                    frame.ts_mono_ns,
                    &segments,
                );
                let publish_ns = publish_start.elapsed().as_nanos() as u64;
                stats.record_write_passes(passes);
                (frame.capture_wait_ns, frame.convert_ns, publish_ns)
            })
        };
        match frame_result {
            Ok((capture_wait_ns, convert_ns, publish_ns)) => {
                if FATAL_PUBLISH.load(Ordering::Acquire) {
                    return;
                }
                stats.record_frame(capture_wait_ns, convert_ns, publish_ns);
                publish_camera_status(
                    &status_pub,
                    CameraStatus::new(CameraState::Running, None, "capture frames flowing"),
                );
            }
            Err(e) => {
                if matches!(e, CaptureError::Convert { .. }) {
                    stats.record_drop();
                    tracing::warn!(
                        path = %backend.path(),
                        error = %e,
                        "frame convert failed — frame dropped (transient error must not kill the process)"
                    );
                } else {
                    stats.record_reconnect();
                    healthy_since = Instant::now();
                    first_after_reconnect = true;
                    let c = classify_capture_error(&e);
                    tracing::warn!(
                        path = %backend.path(),
                        error = %e,
                        state = ?c.state,
                        reason = ?c.reason,
                        "capture error — reconnecting with backoff"
                    );
                    publish_camera_status(
                        &status_pub,
                        CameraStatus::new(c.state, Some(c.reason), c.message),
                    );
                    std::thread::sleep(backoff.next_delay());
                    reopen_with_backoff(&mut backend, &mut backoff, &stats, &status_pub);
                    publish_camera_status(
                        &status_pub,
                        CameraStatus::new(
                            CameraState::Degraded,
                            Some(CameraReason::Io),
                            "reconnected; waiting for frames",
                        ),
                    );
                }
            }
        }
    }
}

/// S2 ④: on config/token/startup error stay alive (blocked), print once, and wait for
/// SIGTERM or a config/token change (then re-exec ourselves with the same args).
async fn await_config_fix_or_shutdown(config: &PathBuf, token: &PathBuf) -> ExitCode {
    fn stamp(p: &PathBuf) -> Option<std::time::SystemTime> {
        std::fs::metadata(p).ok().and_then(|m| m.modified().ok())
    }
    let initial = (stamp(config), stamp(token));
    loop {
        tokio::select! {
            _ = wait_for_shutdown() => return ExitCode::from(0),
            _ = tokio::time::sleep(Duration::from_millis(500)) => {
                if (stamp(config), stamp(token)) != initial {
                    #[cfg(unix)]
                    {
                        use std::os::unix::process::CommandExt;
                        let exe = match std::env::current_exe() {
                            Ok(e) => e,
                            Err(e) => {
                                tracing::error!("capturer: current_exe failed on config retry: {e}");
                                return ExitCode::from(1);
                            }
                        };
                        let err = std::process::Command::new(exe)
                            .args(std::env::args_os().skip(1))
                            .exec();
                        tracing::error!("capturer: re-exec after config fix failed: {err}");
                        return ExitCode::from(1);
                    }
                    #[cfg(not(unix))]
                    {
                        return ExitCode::from(1);
                    }
                }
            }
        }
    }
}

/// Wait for SIGINT/SIGTERM → graceful stop (shared by generator/v4l2).
async fn wait_for_shutdown() -> ExitCode {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut sigterm = match signal(SignalKind::terminate()) {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("capturer: register SIGTERM handler failed: {e}");
                return ExitCode::from(1);
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = sigterm.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await.expect("ctrl_c handler");
    }
    ExitCode::from(0)
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => fail_exit(&format!("{e}\n{USAGE}"), 2),
    };
    // Ruling 21=B: the publish role carries the instance id so it matches
    // `translate::log_roles` / §1.9.2 (`diag/log/capturer-<id>`). Args are
    // parsed first — arg errors print to stderr without a tee, which is
    // startup noise the text log already keeps.
    let role = mediaservo_host::translate::instance_name("capturer", &args.camera);
    let tee = mediaservo_host::init_logging(&role);
    mediaservo_host::attach_log_bus(tee.as_ref(), Some(args.token.as_path()), &role);
    // Ruling 19=A: publish tee counters to <diag.out_dir>/tee-capturer-<id>.stats.
    mediaservo_host::start_tee_stats_writer(tee.as_ref(), Some(args.config.as_path()));

    // video source config (mode/width/height/fps/input/reconnect_ms; defaults generator/1280x720/30)
    let cfg_text = match std::fs::read_to_string(&args.config) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("capturer: read config {} failed: {e}", args.config.display());
            return await_config_fix_or_shutdown(&args.config, &args.token).await;
        }
    };
    let cam = match mediaservo_host::translate::camera_config(&cfg_text, &args.camera) {
        Ok(Some(c)) => c,
        Ok(None) => {
            tracing::error!("capturer: no video source {} in config", args.camera);
            return await_config_fix_or_shutdown(&args.config, &args.token).await;
        }
        Err(e) => {
            tracing::error!("capturer: {e}");
            return await_config_fix_or_shutdown(&args.config, &args.token).await;
        }
    };
    // dispatch by mode (pure function): camera → V4l2Backend; generator → as-is; desktop/subscriber → blocked
    let backend_kind =
        select_backend(cam.mode, cam.input.as_deref(), cam.width, cam.height, cam.fps);
    if let BackendKind::Unsupported(reason) = &backend_kind {
        tracing::error!(
            "capturer: video source {} mode={} unsupported: {reason}",
            cam.id,
            cam.mode.as_str()
        );
        return await_config_fix_or_shutdown(&args.config, &args.token).await;
    }

    // token → FrameBus attach (S2 ④: startup errors stay alive in blocked state)
    let token_bytes = match std::fs::read(&args.token) {
        Ok(b) => b,
        Err(e) => {
            tracing::error!("capturer: read token {} failed: {e}", args.token.display());
            return await_config_fix_or_shutdown(&args.config, &args.token).await;
        }
    };
    let (verifying_key, token) = match TokenFile::decode(&token_bytes) {
        Ok(kv) => kv,
        Err(e) => {
            tracing::error!("capturer: token {} invalid: {e}", args.token.display());
            return await_config_fix_or_shutdown(&args.config, &args.token).await;
        }
    };
    let bus = Arc::new(match FrameBus::attach("", &token, &verifying_key) {
        Ok(b) => b,
        Err(e) => {
            tracing::error!("capturer: FrameBus attach failed: {e}");
            return await_config_fix_or_shutdown(&args.config, &args.token).await;
        }
    });
    let status_pub = Arc::new(StatusPublisher::new(bus.clone(), &cam.id));
    let keyframe_signal = Arc::new(KeyframeSignal::new());
    let topic = FrameTopic::new(format!("video/raw/{}", cam.id));
    // window multi-publish (PLAN §1.9.5): v0 + v1 by default, `wire.legacy_v0: false` = v1 only
    let legacy_v0 = match mediaservo_host::translate::wire_config(&cfg_text) {
        Ok(w) => w.legacy_v0,
        Err(e) => {
            tracing::error!("capturer: {e}");
            return await_config_fix_or_shutdown(&args.config, &args.token).await;
        }
    };
    // ponytail: reopening a fixed topic across processes relies on residue cleanup (C25 covers tests only; production mechanism belongs to the C2 plan).

    let backend_ctx = backend_context(&cam.backend);
    tracing::info!(source = %cam.id, "{backend_ctx}");
    // S0 T0-4 / CC24 / CC29: one-line periodic capture stats with wire + diag context.
    let diag_enabled = mediaservo_host::translate::diag_enabled(&cfg_text).unwrap_or(true);
    let host_diag_in_roster = mediaservo_host::translate::expected_process_names(&cfg_text)
        .map(|names| names.iter().any(|n| n.ends_with("-diag") || n == "diag"))
        .unwrap_or(false);
    let diag_config_version = args
        .config
        .parent()
        .and_then(|p| p.parent())
        .map(mediaservo_host::translate::recover_config_version)
        .unwrap_or(0);
    let msf1 = mediaservo_link::frame_v1::ext_for_packed_i420(
        cam.width,
        cam.height,
        cam.width as usize * cam.height as usize * 3 / 2,
    )
    .is_some();
    let stats_extra = format!(
        "source={} {backend_ctx} wire=legacy_v0:{},WIRE_VERSION:{},msf1:{} diag_enabled={} diag_config_version={} host_diag_in_roster={}",
        cam.mode.as_str(),
        legacy_v0,
        FrameMeta::WIRE_VERSION,
        msf1,
        diag_enabled,
        diag_config_version,
        host_diag_in_roster
    );
    let stats = Arc::new(CaptureStats::default());
    let reporter = {
        let stats = stats.clone();
        let extra = stats_extra.clone();
        tokio::spawn(async move {
            let mut sampler = ProcSampler::new();
            let mut ticker = tokio::time::interval(Duration::from_secs(5));
            ticker.tick().await; // consume immediate first tick
            loop {
                ticker.tick().await;
                tracing::info!(
                    "{}",
                    stats.format_capture_stats(Duration::from_secs(5), &mut sampler, &extra)
                );
                stats.reset_window();
            }
        })
    };

    match backend_kind {
        BackendKind::Generator => {
            // produce frames + publish (generator owned in main scope, PIT-81)
            let generator = VideoFrameGenerator::new();
            generator.add_or_update_sink(
                Box::new(FrameBusSink {
                    bus: bus.clone(),
                    topic: topic.clone(),
                    legacy_v0,
                    seq: AtomicU64::new(0),
                    stats: stats.clone(),
                    last_frame_at: std::sync::Mutex::new(None),
                    keyframe_signal: keyframe_signal.clone(),
                    first_frame: std::sync::atomic::AtomicBool::new(true),
                }),
                VideoSinkWants::default(),
            );
            generator.start(
                cam.fps,
                PatternMode::Squares(SquaresConfig {
                    count: 16,
                    min_size: 32,
                    max_size: 96,
                    motion_speed: 3,
                    color_strategy: ColorStrategy::RandomPerSquare,
                }),
                Some(TimestampOverlay::new(
                    TextBurner::new(BitmapFont::new(), false, Anchor::TopLeft),
                    TimestampFormat::Combined,
                )),
                cam.width,
                cam.height,
            );
            publish_camera_status(
                &status_pub,
                CameraStatus::new(CameraState::Running, None, "generator frames flowing"),
            );
            tracing::info!(
                "capturer ready: topic={} {}x{}@{} source=generator {backend_ctx}",
                topic.as_str(),
                cam.width,
                cam.height,
                cam.fps
            );
            let exit = tokio::select! {
                exit = wait_for_shutdown() => exit,
                _ = wait_fatal_publish() => {
                    tracing::error!(topic = %topic.as_str(), "capturer: stopping after fatal publish error");
                    ExitCode::from(1)
                }
            };
            reporter.abort();
            generator.stop();
            tracing::info!(topic = %topic.as_str(), "capturer stopped");
            exit
        }
        BackendKind::V4l2 { path, width, height, fps } => {
            tracing::info!(
                "capturer ready: topic={} {}x{}@{} source=camera path={} {backend_ctx}",
                topic.as_str(),
                width,
                height,
                fps,
                path
            );
            #[cfg(all(feature = "capture-v4l2", target_os = "linux"))]
            {
                let reconnect_ms = args.reconnect_ms;
                let Some(format) = CaptureFormat::parse(&args.format) else {
                    tracing::error!(
                        "capturer: invalid --format={} (legal: auto|yuyv|nv12|mjpg)",
                        args.format
                    );
                    reporter.abort();
                    return ExitCode::from(2);
                };
                let backend = V4l2Backend::new(&path, width, height, fps)
                    .with_format(format)
                    .with_buffers(args.buffers);
                // The frame loop runs on a plain thread (blocking DQBUF); signal arrives → main returns → process exit reaps it.
                // Not spawn_blocking: dropping the tokio runtime waits for blocking tasks → never exits.
                let capture_stats = stats.clone();
                let capture_bus = bus.clone();
                let capture_status = status_pub.clone();
                let capture_keyframe = keyframe_signal.clone();
                let capture_topic = topic.clone();
                let (open_tx, open_rx) = tokio::sync::oneshot::channel();
                std::thread::spawn(move || {
                    run_v4l2_capture(
                        backend,
                        capture_bus,
                        capture_topic,
                        legacy_v0,
                        reconnect_ms,
                        capture_stats,
                        capture_status,
                        capture_keyframe,
                        open_tx,
                    )
                });
                let open_timeout = Duration::from_millis(args.open_timeout_ms);
                let exit = tokio::select! {
                    _ = wait_for_shutdown() => ExitCode::from(0),
                    _ = wait_fatal_publish() => {
                        tracing::error!(topic = %topic.as_str(), "capturer: stopping after fatal publish error");
                        ExitCode::from(1)
                    }
                    opened = open_rx => {
                        if opened.is_ok() {
                            tokio::select! {
                                exit = wait_for_shutdown() => exit,
                                _ = wait_fatal_publish() => {
                                    tracing::error!(topic = %topic.as_str(), "capturer: stopping after fatal publish error");
                                    ExitCode::from(1)
                                }
                            }
                        } else {
                            tracing::error!("capturer: open worker exited before negotiating (FATAL)");
                            ExitCode::from(1)
                        }
                    }
                    _ = tokio::time::sleep(open_timeout) => {
                        tracing::error!(
                            "capturer: open/negotiation timeout after {}ms (FATAL) — threshold is configurable via open_timeout_ms / --open-timeout-ms",
                            args.open_timeout_ms
                        );
                        ExitCode::from(1)
                    }
                };
                reporter.abort();
                exit
            }
            #[cfg(not(all(feature = "capture-v4l2", target_os = "linux")))]
            {
                // Non-Linux / feature off: camera mode unavailable (avoids unused-variable warnings).
                let _ = (path.as_str(), width, height, fps);
                tracing::error!(
                    "capturer: video source {} mode=camera requires Linux + capture-v4l2 feature (current platform unsupported)",
                    cam.id
                );
                ExitCode::from(1)
            }
        }
        BackendKind::Unsupported(_) => unreachable!("handled before dispatch"),
    }
}

/// CC40 log/stats form: raw config value stays visible, resolved backend is explicit.
fn backend_context(raw: &str) -> String {
    let resolved = mediaservo_host::translate::resolve_source_backend(raw).unwrap_or("unknown");
    format!("backend={raw} resolved={resolved}")
}

/// Report a bad-argument condition on stderr and exit with the conventional CLI code.
#[allow(clippy::print_stderr)]
fn fail_exit(msg: &str, code: i32) -> ! {
    eprintln!("{msg}");
    std::process::exit(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args<'a>(items: &'a [&'a str]) -> impl Iterator<Item = String> + 'a {
        items.iter().map(|s| s.to_string())
    }

    #[test]
    fn backend_context_keeps_explicit_and_resolves_auto() {
        assert_eq!(backend_context("auto"), "backend=auto resolved=v4l2");
        assert_eq!(backend_context("v4l2"), "backend=v4l2 resolved=v4l2");
    }

    #[test]
    fn select_backend_camera_with_input_is_v4l2() {
        let kind = select_backend(SourceMode::Camera, Some("/dev/v4l/by-id/cam0"), 1920, 1080, 30);
        assert_eq!(
            kind,
            BackendKind::V4l2 {
                path: "/dev/v4l/by-id/cam0".into(),
                width: 1920,
                height: 1080,
                fps: 30,
            }
        );
    }

    #[test]
    fn select_backend_camera_without_input_is_unsupported() {
        assert!(matches!(
            select_backend(SourceMode::Camera, None, 1920, 1080, 30),
            BackendKind::Unsupported(_)
        ));
        assert!(matches!(
            select_backend(SourceMode::Camera, Some("  "), 1920, 1080, 30),
            BackendKind::Unsupported(_)
        ));
    }

    #[test]
    fn select_backend_generator_is_generator() {
        assert_eq!(
            select_backend(SourceMode::Generator, None, 1280, 720, 30),
            BackendKind::Generator
        );
    }

    #[test]
    fn select_backend_desktop_subscriber_unsupported() {
        assert!(matches!(
            select_backend(SourceMode::Desktop, None, 0, 0, 30),
            BackendKind::Unsupported(_)
        ));
        assert!(matches!(
            select_backend(SourceMode::Subscriber, None, 0, 0, 30),
            BackendKind::Unsupported(_)
        ));
    }

    // ── CLI args (T7) ──────────────────────────────────────

    #[test]
    fn parse_args_defaults_reconnect_ms_to_5000() {
        let a =
            parse_args_from(args(&["--camera", "cam0", "--config", "c", "--token", "t"])).unwrap();
        assert_eq!(a.reconnect_ms, DEFAULT_RECONNECT_MS);
        assert_eq!(a.camera, "cam0");
    }

    #[test]
    fn parse_args_accepts_and_validates_reconnect_ms() {
        let a = parse_args_from(args(&[
            "--camera",
            "cam0",
            "--config",
            "c",
            "--token",
            "t",
            "--reconnect-ms",
            "3000",
        ]))
        .unwrap();
        assert_eq!(a.reconnect_ms, 3000);
        assert!(
            parse_args_from(args(&[
                "--camera",
                "cam0",
                "--config",
                "c",
                "--token",
                "t",
                "--reconnect-ms",
                "abc",
            ]))
            .is_err()
        );
        assert!(
            parse_args_from(args(&[
                "--camera",
                "cam0",
                "--config",
                "c",
                "--token",
                "t",
                "--reconnect-ms",
            ]))
            .is_err()
        );
    }
}
