//! V4L2 camera backend (Linux) — open/negotiate → mmap stream → compact I420.
//!
//! Data flow (design camera-capture-v4l2):
//! ```text
//! V4l2Backend::open(path) → querycap → enum_formats → set_format → set_params(fps)
//!   → mmap::Stream::new → read_frame(): next() → (buf, meta)
//!     → ts = TimestampMapper::map(kernel_ts)   (Momus H1 anchor, never resampled)
//!     → libyuv YUY2ToI420 / NV12ToI420 (src stride = Format.stride)
//!     → compact I420 (dst stride == width) → CapturedFrame
//! ```
//! The mmap buffer is only valid until the next `next()` call, so the raw
//! frame is synchronously copied into the compact output here (C5 boundary).

use std::io;
use std::mem::MaybeUninit;
use std::time::{Duration, Instant};

use v4l::buffer::{Flags as BufferFlags, Type};
use v4l::capability::Flags as CapFlags;
use v4l::device::Device;
use v4l::format::{Format, FourCC};
use v4l::fraction::Fraction;
use v4l::framesize::{FrameSize, FrameSizeEnum};
use v4l::io::mmap;
use v4l::io::traits::CaptureStream;
use v4l::video::Capture;
use v4l::video::capture::Parameters as CaptureParameters;

use super::frame::{FrameMeta, FramePool};
use super::{CaptureBackend, CaptureError, CapturedFrame, TimestampMapper};
use crate::pipeline::framerate_controller::FramerateController;

/// Preferred capture pixel formats at ≤720p (legacy YUYV-first order).
pub const PREFERRED_FOURCC: [FourCC; 2] = [FourCC { repr: *b"YUYV" }, FourCC { repr: *b"NV12" }];

const YUYV: FourCC = FourCC { repr: *b"YUYV" };
const NV12: FourCC = FourCC { repr: *b"NV12" };
const MJPG: FourCC = FourCC { repr: *b"MJPG" };

/// S4 explicit `SourceConfig.format` selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptureFormat {
    #[default]
    Auto,
    Yuyv,
    Nv12,
    Mjpg,
}

impl CaptureFormat {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "yuyv" | "yuy2" => Some(Self::Yuyv),
            "nv12" => Some(Self::Nv12),
            "mjpg" | "jpeg" => Some(Self::Mjpg),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Yuyv => "yuyv",
            Self::Nv12 => "nv12",
            Self::Mjpg => "mjpg",
        }
    }
}

/// Candidate order: ≥1080p → NV12 → MJPG → YUYV (field T4); ≤720p keeps YUYV → NV12.
pub fn preferred_for(format: CaptureFormat, width: u32, height: u32) -> Vec<FourCC> {
    match format {
        CaptureFormat::Yuyv => vec![YUYV],
        CaptureFormat::Nv12 => vec![NV12],
        CaptureFormat::Mjpg => vec![MJPG],
        CaptureFormat::Auto => {
            if width >= 1920 || height >= 1080 {
                vec![NV12, MJPG, YUYV]
            } else {
                vec![YUYV, NV12]
            }
        }
    }
}

// ── Format negotiation (pure, unit-tested) ───────────────

/// Pick the first preferred FourCC the device supports and build the S_FMT
/// request. Returns an error listing the available formats when none match.
pub fn select_format(
    supported: &[FourCC],
    width: u32,
    height: u32,
    preferred: &[FourCC],
) -> Result<Format, String> {
    let fmt_str = |f: &FourCC| f.str().unwrap_or("????").to_string();
    let fourcc = preferred.iter().find(|f| supported.contains(f)).copied().ok_or_else(|| {
        let wanted = preferred.iter().map(fmt_str).collect::<Vec<_>>().join(", ");
        let available = supported.iter().map(fmt_str).collect::<Vec<_>>().join(", ");
        format!("preferred formats [{wanted}] not supported; device offers: [{available}]")
    })?;
    Ok(Format::new(width, height, fourcc))
}

/// Actual frames-per-second from negotiated capture parameters
/// (interval = num/denom seconds → fps = denom/num).
fn actual_fps(params: &CaptureParameters) -> u32 {
    let f = params.interval;
    f.denominator.checked_div(f.numerator).unwrap_or(0)
}

// TODO(camera-chain S2/S4): calibrate USB bandwidth budget on target hardware.
const USB_BUDGET_BYTES_PER_SEC: u64 = 350 * 1024 * 1024;

/// Check a requested (width, height) against VIDIOC_ENUM_FRAMESIZES results.
fn framesize_supported(sizes: &[FrameSize], width: u32, height: u32) -> bool {
    sizes.iter().any(|s| match &s.size {
        FrameSizeEnum::Discrete(d) => d.width == width && d.height == height,
        FrameSizeEnum::Stepwise(st) => {
            width >= st.min_width
                && width <= st.max_width
                && height >= st.min_height
                && height <= st.max_height
                && (st.step_width == 0 || (width - st.min_width).is_multiple_of(st.step_width))
                && (st.step_height == 0 || (height - st.min_height).is_multiple_of(st.step_height))
        }
    })
}

fn framesize_list(sizes: &[FrameSize]) -> String {
    sizes
        .iter()
        .map(|s| match &s.size {
            FrameSizeEnum::Discrete(d) => format!("{}x{}", d.width, d.height),
            FrameSizeEnum::Stepwise(st) => format!(
                "{}x{}..{}x{} step {}x{}",
                st.min_width,
                st.min_height,
                st.max_width,
                st.max_height,
                st.step_width,
                st.step_height
            ),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn drop_stream_guarded(stream: &mut Option<mmap::Stream<'static>>) {
    if let Some(s) = stream.take() {
        // v4l 0.14's Stream::Drop panics on STREAMOFF errors other than ENODEV
        // (a half-dead device would bypass error classification → restart storm).
        // Catch the unwind and treat it as device loss; the caller reopens with backoff.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || drop(s)));
        if result.is_err() {
            tracing::error!(
                "v4l Stream drop panicked (STREAMOFF non-ENODEV) — treated as device loss"
            );
        }
    }
}

// ── V4l2Backend ──────────────────────────────────────────

/// Pull-based V4L2 capture backend. Holds the open device and mmap stream;
/// `open()` is idempotent (EIO reconnect re-opens without resampling the
/// timestamp anchor — [`TimestampMapper`] lives on the instance).
pub struct V4l2Backend {
    path: String,
    width: u32,
    height: u32,
    fps: u32,
    ts_mapper: TimestampMapper,
    device: Option<Device>,
    stream: Option<mmap::Stream<'static>>,
    negotiated: Option<Format>,
    negotiated_fps: Option<u32>,
    framerate: FramerateController,
    requested_format: CaptureFormat,
    buffer_count: u32,
    /// CC38: conversion writes into pooled slots; Drop returns them to the pool.
    frame_pool: FramePool,
    /// Reused MJPG RGB decode scratch (allocated once per size, not per frame).
    convert_scratch: Vec<u8>,
}

/// Raw V4L2 mmap frame view passed to `read_frame_with` while the buffer is still valid.
/// The pixel slice is volatile (valid only during the callback); conversion must finish inside.
pub struct RawCapturedFrame<'a> {
    bytes: &'a [u8],
    fourcc: FourCC,
    width: u32,
    height: u32,
    stride: u32,
    ts_mono_ns: u64,
    capture_wait_ns: u64,
}
impl<'a> RawCapturedFrame<'a> {
    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn ts_mono_ns(&self) -> u64 {
        self.ts_mono_ns
    }
    pub fn capture_wait_ns(&self) -> u64 {
        self.capture_wait_ns
    }
    /// Convert directly into an uninitialized caller destination (e.g. a FrameBus SHM loan).
    /// Every destination byte is written on `Ok`; on `Err` the destination must be treated as
    /// partially written (the caller drops the loan without publishing).
    pub fn convert_to_compact_i420_into_uninit(
        &self,
        out: &mut [MaybeUninit<u8>],
    ) -> Result<(), CaptureError> {
        convert_to_compact_i420_into_uninit(
            self.bytes,
            self.fourcc,
            self.width,
            self.height,
            self.stride,
            out,
        )
    }
}
impl V4l2Backend {
    /// Create a backend for `path` (e.g. `/dev/video0`) requesting the given
    /// geometry. The timestamp anchor is sampled here — once per instance,
    /// never inside `open()` (Momus H1).
    pub fn new(path: impl Into<String>, width: u32, height: u32, fps: u32) -> Self {
        Self {
            path: path.into(),
            width,
            height,
            fps,
            ts_mapper: TimestampMapper::sample_now(),
            device: None,
            stream: None,
            negotiated: None,
            negotiated_fps: None,
            framerate: FramerateController::with_max_framerate(fps.max(1) as f64),
            requested_format: CaptureFormat::Auto,
            buffer_count: 4,
            frame_pool: FramePool::new(),
            convert_scratch: Vec::new(),
        }
    }

    pub fn with_format(mut self, format: CaptureFormat) -> Self {
        self.requested_format = format;
        self
    }

    pub fn with_buffers(mut self, buffers: u32) -> Self {
        self.buffer_count = buffers.clamp(1, 32);
        self
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    /// Open/negotiate the device. Idempotent — drops previous device/stream
    /// state, so an EIO reconnect is just `open()` again.
    fn open(&mut self) -> Result<(), CaptureError> {
        self.device = None;
        drop_stream_guarded(&mut self.stream);
        self.negotiated = None;
        self.negotiated_fps = None;

        let dev = Device::with_path(&self.path)
            .map_err(|e| CaptureError::Open { path: self.path.clone(), source: e })?;

        let caps = dev
            .query_caps()
            .map_err(|e| CaptureError::QueryCap { path: self.path.clone(), source: e })?;
        if !caps.capabilities.contains(CapFlags::VIDEO_CAPTURE) {
            return Err(CaptureError::Format {
                path: self.path.clone(),
                message: format!("device is not a video capture device (card: {})", caps.card),
                source: None,
            });
        }

        let supported: Vec<FourCC> = dev
            .enum_formats()
            .map_err(|e| CaptureError::Format {
                path: self.path.clone(),
                message: e.to_string(),
                source: Some(e),
            })?
            .into_iter()
            .map(|d| d.fourcc)
            .collect();
        let preferred = preferred_for(self.requested_format, self.width, self.height);
        let fmt =
            select_format(&supported, self.width, self.height, &preferred).map_err(|message| {
                CaptureError::Format { path: self.path.clone(), message, source: None }
            })?;
        match dev.enum_framesizes(fmt.fourcc) {
            Ok(sizes)
                if !sizes.is_empty() && !framesize_supported(&sizes, self.width, self.height) =>
            {
                return Err(CaptureError::Format {
                    path: self.path.clone(),
                    message: format!(
                        "requested {}x{} not supported by {}; device offers: {}",
                        self.width,
                        self.height,
                        fmt.fourcc.str().unwrap_or("????"),
                        framesize_list(&sizes)
                    ),
                    source: None,
                });
            }
            Ok(_) => {}
            Err(e) => tracing::warn!(
                path = %self.path,
                error = %e,
                "ENUM_FRAMESIZES unavailable — continuing with S_FMT negotiation"
            ),
        }

        // S_FMT — driver may adjust; the return value is authoritative.
        let actual = dev.set_format(&fmt).map_err(|e| CaptureError::Format {
            path: self.path.clone(),
            message: e.to_string(),
            source: Some(e),
        })?;

        // S_PARM — frame interval; the tegra-video driver does not support it (verified: VIDIOC_S_PARM
        // Inappropriate ioctl) → degrade to warn without blocking (fps is fixed by the sensor/ISP);
        // UVC drivers that support it set it normally. Warn on fps mismatch (C17; verified live with v4l2-ctl --get-parm).
        let params = match dev.set_params(&CaptureParameters::with_fps(self.fps)) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(
                    path = %self.path,
                    error = %e,
                    "S_PARM unsupported (tegra driver fixes fps) — degrading; fps follows the driver default"
                );
                // Degrade: interval 0/0 = driver default fps
                CaptureParameters::new(Fraction::new(0, 0))
            }
        };
        let raw_fps = actual_fps(&params);
        let fps = if raw_fps == 0 {
            // S2 ⑥ / field:T5: negotiation-layer fallback (tegra S_PARM unsupported gives 0/0).
            tracing::warn!(
                path = %self.path,
                configured = self.fps,
                "negotiated fps=0 — falling back to configured fps"
            );
            self.fps.max(1)
        } else {
            raw_fps
        };
        if fps != self.fps {
            tracing::warn!(
                path = %self.path,
                configured = self.fps,
                actual = fps,
                "fps mismatch after set_params — see T8 live check (v4l2-ctl --get-parm)"
            );
        }
        let bandwidth = actual.stride as u64 * actual.height as u64 * fps as u64;
        if bandwidth > USB_BUDGET_BYTES_PER_SEC {
            return Err(CaptureError::Format {
                path: self.path.clone(),
                message: format!(
                    "stride×height×fps = {bandwidth} bytes/s exceeds USB budget {USB_BUDGET_BYTES_PER_SEC} bytes/s (try MJPG or lower resolution/fps)"
                ),
                source: None,
            });
        }

        let mut stream = mmap::Stream::with_buffers(&dev, Type::VideoCapture, self.buffer_count)
            .map_err(|e| CaptureError::Stream { path: self.path.clone(), source: e })?;
        // S2 ⑤ / conflict #1: watchdog timeout = max(2s, 3×frame interval); expiry → reopen.
        let timeout_ms = (3000 / fps.max(1) as u64).max(2000);
        stream.set_timeout(Duration::from_millis(timeout_ms));

        tracing::info!(
            path = %self.path,
            fourcc = %actual.fourcc,
            width = actual.width,
            height = actual.height,
            stride = actual.stride,
            fps,
            "capture device negotiated"
        );
        self.device = Some(dev);
        self.stream = Some(stream);
        self.negotiated = Some(actual);
        self.negotiated_fps = Some(fps);
        Ok(())
    }

    /// Whether the negotiated format can convert straight into an uninitialized loan destination
    /// (YUYV/NV12 via libyuv; MJPG keeps the pooled fallback path).
    pub fn supports_direct_i420(&self) -> bool {
        self.negotiated.as_ref().is_some_and(|f| f.fourcc == YUYV || f.fourcc == NV12)
    }
    /// Read the next accepted frame and pass a borrowed raw view to `f` while the mmap
    /// buffer is valid. Used by the T5 direct-to-SHM path; callers must not retain `RawCapturedFrame`.
    pub fn read_frame_with<R>(
        &mut self,
        f: impl FnOnce(&RawCapturedFrame<'_>) -> Result<R, CaptureError>,
    ) -> Result<R, CaptureError> {
        let Self { path, stream, negotiated, ts_mapper, framerate, .. } = self;
        let not_open = || CaptureError::Stream {
            path: path.clone(),
            source: io::Error::new(io::ErrorKind::NotConnected, "device not open"),
        };
        let fmt = negotiated.as_ref().ok_or_else(not_open)?;
        let (fourcc, width, height, stride) = (fmt.fourcc, fmt.width, fmt.height, fmt.stride);
        let stream = stream.as_mut().ok_or_else(not_open)?;
        loop {
            let wait_start = Instant::now();
            let (bytes, meta) = stream
                .next()
                .map_err(|e| CaptureError::Stream { path: path.clone(), source: e })?;
            let capture_wait_ns = wait_start.elapsed().as_nanos() as u64;
            let kts_ns = Duration::from(meta.timestamp).as_nanos() as i64;
            if framerate.should_drop_frame(kts_ns) {
                continue;
            }
            let used = meta.bytesused.min(bytes.len() as u32) as usize;
            let ts = if meta.flags.contains(BufferFlags::TIMESTAMP_MONOTONIC) {
                ts_mapper.map(Duration::from(meta.timestamp))
            } else {
                tracing::debug!(
                    path = %path,
                    "buffer lacks TIMESTAMP_MONOTONIC flag — falling back to Instant::now()"
                );
                ts_mapper.map_now()
            };
            let raw = RawCapturedFrame {
                bytes: &bytes[..used],
                fourcc,
                width,
                height,
                stride,
                ts_mono_ns: ts,
                capture_wait_ns,
            };
            return f(&raw);
        }
    }
    /// Block until the next frame; converts to compact I420 synchronously.
    fn read_frame(&mut self) -> Result<CapturedFrame, CaptureError> {
        let not_open = || CaptureError::Stream {
            path: self.path.clone(),
            source: io::Error::new(io::ErrorKind::NotConnected, "device not open"),
        };
        let stream = self.stream.as_mut().ok_or_else(not_open)?;
        let fmt = self.negotiated.as_ref().ok_or_else(not_open)?;

        loop {
            let wait_start = Instant::now();
            let (bytes, meta) = stream
                .next()
                .map_err(|e| CaptureError::Stream { path: self.path.clone(), source: e })?;
            let capture_wait_ns = wait_start.elapsed().as_nanos() as u64;
            // S3: pre-conversion drop uses the kernel timestamp.
            let kts_ns = Duration::from(meta.timestamp).as_nanos() as i64;
            if self.framerate.should_drop_frame(kts_ns) {
                continue;
            }
            // Defensive: never read past the mmap buffer even if bytesused lies.
            let used = meta.bytesused.min(bytes.len() as u32) as usize;
            let convert_start = Instant::now();
            let mut frame = self.frame_pool.acquire(FrameMeta::new(fmt.width, fmt.height, 0));
            convert_to_compact_i420_into(
                &bytes[..used],
                fmt.fourcc,
                fmt.width,
                fmt.height,
                fmt.stride,
                frame.data_mut(),
                &mut self.convert_scratch,
            )?;
            let convert_ns = convert_start.elapsed().as_nanos() as u64;

            let ts = if meta.flags.contains(BufferFlags::TIMESTAMP_MONOTONIC) {
                self.ts_mapper.map(Duration::from(meta.timestamp))
            } else {
                tracing::debug!(
                    path = %self.path,
                    "buffer lacks TIMESTAMP_MONOTONIC flag — falling back to Instant::now()"
                );
                self.ts_mapper.map_now()
            };
            return Ok(CapturedFrame {
                ts_mono_ns: ts,
                width: fmt.width,
                height: fmt.height,
                fps: self.negotiated_fps.unwrap_or(self.fps),
                data: frame,
                capture_wait_ns,
                convert_ns,
            });
        }
    }
}

impl CaptureBackend for V4l2Backend {
    fn open(&mut self) -> Result<(), CaptureError> {
        self.open()
    }

    fn read_frame(&mut self) -> Result<CapturedFrame, CaptureError> {
        self.read_frame()
    }

    fn path(&self) -> &str {
        self.path()
    }
}

impl Drop for V4l2Backend {
    fn drop(&mut self) {
        self.device = None;
        drop_stream_guarded(&mut self.stream);
    }
}

// ── Frame conversion → compact I420 ──────────────────────

/// Convert a raw V4L buffer (YUYV or NV12, possibly padded stride) to compact
/// I420 (`stride == width`) — the FrameBus wire layout. Padding is dropped
/// via libyuv dst strides == width (one pass, no second copy).
/// MJPG and other FourCCs fail explicitly (C36 — no silent fallback).
#[cfg(test)]
fn convert_to_compact_i420(
    raw: &[u8],
    fourcc: FourCC,
    width: u32,
    height: u32,
    stride: u32,
) -> Result<Vec<u8>, CaptureError> {
    let (w, h) = (width as usize, height as usize);
    let mut out = vec![0u8; w * h * 3 / 2];
    let mut scratch = Vec::new();
    convert_to_compact_i420_into(raw, fourcc, width, height, stride, &mut out, &mut scratch)?;
    Ok(out)
}

/// CC38: write compact I420 straight into the caller's pooled slot (zero per-frame allocation).
fn convert_to_compact_i420_into(
    raw: &[u8],
    fourcc: FourCC,
    width: u32,
    height: u32,
    stride: u32,
    out: &mut [u8],
    scratch: &mut Vec<u8>,
) -> Result<(), CaptureError> {
    let (w, h) = (width as usize, height as usize);
    let stride = stride as usize;
    if fourcc == YUYV {
        yuyv_to_compact_i420_into(raw, w, h, stride, out)
    } else if fourcc == NV12 {
        nv12_to_compact_i420_into(raw, w, h, stride, out)
    } else if fourcc == MJPG {
        decode_mjpg_to_i420_into(raw, w, h, out, scratch)
    } else {
        Err(CaptureError::Unsupported(format!(
            "FourCC {} decode not implemented (currently YUYV/NV12/MJPG)",
            fourcc.str().unwrap_or("????")
        )))
    }
}

fn check_out_len(out: &[u8], needed: usize) -> Result<(), CaptureError> {
    if out.len() < needed {
        return Err(CaptureError::Convert {
            message: format!("I420 output slot too small: {} bytes < needed {needed}", out.len()),
            source: None,
        });
    }
    Ok(())
}

/// S4 MJPG decoder (zune-jpeg; pure Rust, CC7 candidate) → limited-range I420.
/// JPEG is full-range YCbCr/RGB; converting RGB→BT.601 studio-range I420 aligns
/// it with the limited-range I420 the rest of the chain expects. The RGB scratch
/// buffer is reused across frames (CC38: decode_into instead of per-frame Vec).
fn decode_mjpg_to_i420_into(
    raw: &[u8],
    w: usize,
    h: usize,
    out: &mut [u8],
    scratch: &mut Vec<u8>,
) -> Result<(), CaptureError> {
    if w == 0 || h == 0 || !w.is_multiple_of(2) || !h.is_multiple_of(2) {
        return Err(CaptureError::Convert {
            message: format!("MJPG requires even dimensions, got {w}x{h}"),
            source: None,
        });
    }
    let y_len = w * h;
    let cw = w / 2;
    let ch = h / 2;
    check_out_len(out, y_len + 2 * cw * ch)?;
    use zune_jpeg::JpegDecoder;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let mut decoder = JpegDecoder::new(zune_jpeg::zune_core::bytestream::ZCursor::new(raw));
    decoder.set_options(DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB));
    decoder.decode_headers().map_err(|e| CaptureError::Convert {
        message: format!("MJPG decode failed: {e:?}"),
        source: None,
    })?;
    let expected = w * h * 3;
    let decoded = decoder.output_buffer_size().unwrap_or(0);
    if decoded != expected {
        return Err(CaptureError::Convert {
            message: format!("MJPG decoded size {decoded} != expected {expected} ({w}x{h} RGB)"),
            source: None,
        });
    }
    if scratch.len() < expected {
        scratch.resize(expected, 0);
    }
    decoder.decode_into(&mut scratch[..expected]).map_err(|e| CaptureError::Convert {
        message: format!("MJPG decode failed: {e:?}"),
        source: None,
    })?;
    let rgb = &scratch[..expected];
    let (u_off, v_off) = (y_len, y_len + cw * ch);
    let px = |x: usize, y: usize| -> (i32, i32, i32) {
        let i = (y * w + x) * 3;
        (i32::from(rgb[i]), i32::from(rgb[i + 1]), i32::from(rgb[i + 2]))
    };
    let clamp = |v: i32| v.clamp(0, 255) as u8;
    for y in 0..h {
        for x in 0..w {
            let (r, g, b) = px(x, y);
            let yy = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
            out[y * w + x] = clamp(yy);
        }
    }
    for cy in 0..ch {
        for cx in 0..cw {
            let mut rs = 0;
            let mut gs = 0;
            let mut bs = 0;
            for dy in 0..2 {
                for dx in 0..2 {
                    let (r, g, b) = px(cx * 2 + dx, cy * 2 + dy);
                    rs += r;
                    gs += g;
                    bs += b;
                }
            }
            let (r, g, b) = (rs / 4, gs / 4, bs / 4);
            let u = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
            let v = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
            out[u_off + cy * cw + cx] = clamp(u);
            out[v_off + cy * cw + cx] = clamp(v);
        }
    }
    Ok(())
}

fn convert_to_compact_i420_into_uninit(
    raw: &[u8],
    fourcc: FourCC,
    width: u32,
    height: u32,
    stride: u32,
    out: &mut [MaybeUninit<u8>],
) -> Result<(), CaptureError> {
    let (w, h) = (width as usize, height as usize);
    let stride = stride as usize;
    if fourcc == YUYV {
        yuyv_to_compact_i420_uninit(raw, w, h, stride, out)
    } else if fourcc == NV12 {
        nv12_to_compact_i420_uninit(raw, w, h, stride, out)
    } else if fourcc == MJPG {
        Err(CaptureError::Unsupported(
            "MJPG direct uninitialized conversion is not supported (use pooled path)".into(),
        ))
    } else {
        Err(CaptureError::Unsupported(format!(
            "FourCC {} decode not implemented (currently YUYV/NV12/MJPG)",
            fourcc.str().unwrap_or("????")
        )))
    }
}
fn check_out_len_uninit(out_len: usize, needed: usize) -> Result<(), CaptureError> {
    if out_len != needed {
        return Err(CaptureError::Convert {
            message: format!("I420 output slot mismatch: {out_len} bytes != needed {needed}"),
            source: None,
        });
    }
    Ok(())
}
fn yuyv_to_compact_i420_raw(
    raw: &[u8],
    w: usize,
    h: usize,
    stride: usize,
    out: *mut u8,
) -> Result<(), CaptureError> {
    let needed = stride * h;
    if raw.len() < needed {
        return Err(CaptureError::Convert {
            message: format!(
                "YUYV buffer too small: {} bytes < needed {needed} ({}x{} stride {stride})",
                raw.len(),
                w,
                h
            ),
            source: None,
        });
    }
    let y_len = w * h;
    let c_len = w * h / 4;
    // SAFETY: raw covers stride×h (checked above); the caller checked out covers
    // compact I420 planes (y_len + 2×c_len); libyuv writes rows only within dst.
    let r = unsafe {
        yuv_sys::rs_YUY2ToI420(
            raw.as_ptr(),
            stride as i32,
            out,
            w as i32,
            out.add(y_len),
            (w / 2) as i32,
            out.add(y_len + c_len),
            (w / 2) as i32,
            w as i32,
            h as i32,
        )
    };
    if r != 0 {
        return Err(CaptureError::Convert {
            message: format!("YUY2ToI420 failed with code {r}"),
            source: None,
        });
    }
    Ok(())
}
fn yuyv_to_compact_i420_into(
    raw: &[u8],
    w: usize,
    h: usize,
    stride: usize,
    out: &mut [u8],
) -> Result<(), CaptureError> {
    let y_len = w * h;
    let c_len = w * h / 4;
    check_out_len(out, y_len + 2 * c_len)?;
    yuyv_to_compact_i420_raw(raw, w, h, stride, out.as_mut_ptr())
}
fn yuyv_to_compact_i420_uninit(
    raw: &[u8],
    w: usize,
    h: usize,
    stride: usize,
    out: &mut [MaybeUninit<u8>],
) -> Result<(), CaptureError> {
    let y_len = w * h;
    let c_len = w * h / 4;
    check_out_len_uninit(out.len(), y_len + 2 * c_len)?;
    yuyv_to_compact_i420_raw(raw, w, h, stride, out.as_mut_ptr().cast::<u8>())
}

fn nv12_to_compact_i420_raw(
    raw: &[u8],
    w: usize,
    h: usize,
    stride: usize,
    out: *mut u8,
) -> Result<(), CaptureError> {
    let y_len = stride * h;
    let uv_offset = y_len; // UV plane offset = stride×h (NOT width×h — padded)
    let needed = uv_offset + stride * (h / 2);
    if raw.len() < needed {
        return Err(CaptureError::Convert {
            message: format!(
                "NV12 buffer too small: {} bytes < needed {needed} ({}x{} stride {stride})",
                raw.len(),
                w,
                h
            ),
            source: None,
        });
    }
    let out_y = w * h;
    let out_c = w * h / 4;
    // SAFETY: raw covers stride×h + stride×(h/2) interleaved UV (checked above);
    // caller checked out covers compact I420 planes; libyuv writes rows only.
    let r = unsafe {
        yuv_sys::rs_NV12ToI420(
            raw.as_ptr(),
            stride as i32,
            raw.as_ptr().add(uv_offset),
            stride as i32,
            out,
            w as i32,
            out.add(out_y),
            (w / 2) as i32,
            out.add(out_y + out_c),
            (w / 2) as i32,
            w as i32,
            h as i32,
        )
    };
    if r != 0 {
        return Err(CaptureError::Convert {
            message: format!("NV12ToI420 failed with code {r}"),
            source: None,
        });
    }
    Ok(())
}
fn nv12_to_compact_i420_into(
    raw: &[u8],
    w: usize,
    h: usize,
    stride: usize,
    out: &mut [u8],
) -> Result<(), CaptureError> {
    let out_y = w * h;
    let out_c = w * h / 4;
    check_out_len(out, out_y + 2 * out_c)?;
    nv12_to_compact_i420_raw(raw, w, h, stride, out.as_mut_ptr())
}
fn nv12_to_compact_i420_uninit(
    raw: &[u8],
    w: usize,
    h: usize,
    stride: usize,
    out: &mut [MaybeUninit<u8>],
) -> Result<(), CaptureError> {
    let out_y = w * h;
    let out_c = w * h / 4;
    check_out_len_uninit(out.len(), out_y + 2 * out_c)?;
    nv12_to_compact_i420_raw(raw, w, h, stride, out.as_mut_ptr().cast::<u8>())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fourcc_list(codes: &[FourCC]) -> Vec<FourCC> {
        codes.to_vec()
    }
    const YUYV: FourCC = FourCC { repr: *b"YUYV" };
    const NV12: FourCC = FourCC { repr: *b"NV12" };
    const MJPG: FourCC = FourCC { repr: *b"MJPG" };

    // ── select_format (T3) ─────────────────────────────────

    #[test]
    fn negotiation_order_depends_on_resolution_and_explicit_format() {
        // ≤720p keeps legacy YUYV → NV12.
        let supported = fourcc_list(&[NV12, YUYV]);
        let fmt =
            select_format(&supported, 640, 480, &preferred_for(CaptureFormat::Auto, 640, 480))
                .expect("YUYV supported");
        assert_eq!(fmt.fourcc, YUYV);
        // ≥1080p: NV12 → MJPG → YUYV (field T4).
        let fmt =
            select_format(&supported, 1920, 1080, &preferred_for(CaptureFormat::Auto, 1920, 1080))
                .expect("NV12 first");
        assert_eq!(fmt.fourcc, NV12);
        let all = fourcc_list(&[YUYV, MJPG, NV12]);
        let fmt = select_format(&all, 1920, 1080, &preferred_for(CaptureFormat::Auto, 1920, 1080))
            .expect("NV12 first");
        assert_eq!(fmt.fourcc, NV12);
        let mjpg_only = fourcc_list(&[MJPG]);
        let fmt =
            select_format(&mjpg_only, 1920, 1080, &preferred_for(CaptureFormat::Auto, 1920, 1080))
                .expect("MJPG second");
        assert_eq!(fmt.fourcc, MJPG);
        // Explicit format restricts candidates to that one.
        let err =
            select_format(&supported, 1920, 1080, &preferred_for(CaptureFormat::Mjpg, 1920, 1080))
                .unwrap_err();
        assert!(err.contains("MJPG"), "{err}");
    }

    #[test]
    fn negotiation_reports_available_formats_on_failure() {
        let supported = fourcc_list(&[MJPG]);
        let err = select_format(&supported, 640, 480, &PREFERRED_FOURCC).unwrap_err();
        assert!(err.contains("YUYV"), "err lists preferred: {err}");
        assert!(err.contains("MJPG"), "err lists available: {err}");
    }

    #[test]
    fn negotiation_fails_on_empty_supported_list() {
        let err = select_format(&[], 640, 480, &PREFERRED_FOURCC).unwrap_err();
        assert!(err.contains("offers: []"), "err: {err}");
    }

    #[test]
    fn actual_fps_from_interval() {
        let params = CaptureParameters::with_fps(30);
        assert_eq!(actual_fps(&params), 30);
    }

    // ── YUYV conversion (T5) ───────────────────────────────

    #[test]
    fn yuyv_solid_color_block_converts_to_known_i420() {
        // 4x2, stride == width*2 (compact YUYV), constant chroma — output
        // unaffected by libyuv's 2-row chroma averaging.
        let mut raw = vec![0u8; 16];
        for (i, px) in raw.chunks_exact_mut(4).enumerate() {
            let _ = i;
            px.copy_from_slice(&[76, 84, 76, 255]); // Y U Y V per pixel pair
        }
        let out = convert_to_compact_i420(&raw, YUYV, 4, 2, 8).expect("converts");
        assert_eq!(out.len(), CapturedFrame::i420_size(4, 2)); // 12 bytes
        assert!(out[..8].iter().all(|&b| b == 76), "Y plane");
        assert!(out[8..10].iter().all(|&b| b == 84), "U plane");
        assert!(out[10..12].iter().all(|&b| b == 255), "V plane");
    }

    #[test]
    fn yuyv_stride_with_padding_produces_compact_i420() {
        // 6x2, stride 16 (12 used + 4 pad bytes/row). Byte layout per row:
        // [Y0 U0 Y1 V0 Y2 U1 Y3 V1 Y4 U2 Y5 V2 | P P P P] — chroma is shared
        // per pixel pair (U at pair*4+1, V at pair*4+3). Padding = 0xFF must
        // NOT leak into the output.
        let mut raw = vec![0xFFu8; 32];
        for row in 0..2 {
            for px in 0..6 {
                raw[row * 16 + px * 2] = (row * 6 + px) as u8; // Y
            }
            for pair in 0..3 {
                raw[row * 16 + pair * 4 + 1] = 84; // U
                raw[row * 16 + pair * 4 + 3] = 255; // V
            }
        }
        let out = convert_to_compact_i420(&raw, YUYV, 6, 2, 16).expect("converts");
        assert_eq!(out.len(), CapturedFrame::i420_size(6, 2)); // 18 bytes
        let expected_y: Vec<u8> = (0..12).collect();
        assert_eq!(&out[..12], expected_y.as_slice(), "Y plane rows, padding dropped");
        assert_eq!(&out[12..15], &[84, 84, 84], "U plane");
        assert_eq!(&out[15..18], &[255, 255, 255], "V plane");
    }

    #[test]
    fn yuyv_short_buffer_is_rejected() {
        let err = convert_to_compact_i420(&[0u8; 10], YUYV, 6, 2, 16).unwrap_err();
        assert!(matches!(err, CaptureError::Convert { .. }), "got {err:?}");
    }

    // ── NV12 conversion (T5) ───────────────────────────────

    #[test]
    fn nv12_solid_color_block_converts_to_known_i420() {
        // 4x2, stride 4 (compact): Y 8 bytes, then interleaved UV 4 bytes.
        let mut raw = vec![76u8; 12];
        for (i, px) in raw[8..].chunks_exact_mut(2).enumerate() {
            let _ = i;
            px.copy_from_slice(&[84, 255]);
        }
        let out = convert_to_compact_i420(&raw, NV12, 4, 2, 4).expect("converts");
        assert_eq!(out.len(), CapturedFrame::i420_size(4, 2));
        assert!(out[..8].iter().all(|&b| b == 76), "Y plane");
        assert!(out[8..10].iter().all(|&b| b == 84), "U plane");
        assert!(out[10..12].iter().all(|&b| b == 255), "V plane");
    }

    #[test]
    fn nv12_stride_with_padding_produces_compact_i420() {
        // 6x2, stride 16: Y rows 6+10 pad, UV plane at stride×h = 32.
        // UV plane offset must be stride×h (32), NOT width×h (12).
        let mut raw = vec![0xFFu8; 32 + 16];
        for row in 0..2 {
            for px in 0..6 {
                raw[row * 16 + px] = (row * 6 + px) as u8; // Y
            }
        }
        for px in 0..3 {
            raw[32 + px * 2] = 84; // U interleaved
            raw[32 + px * 2 + 1] = 255; // V
        }
        let out = convert_to_compact_i420(&raw, NV12, 6, 2, 16).expect("converts");
        assert_eq!(out.len(), CapturedFrame::i420_size(6, 2)); // 18 bytes
        let expected_y: Vec<u8> = (0..12).collect();
        assert_eq!(&out[..12], expected_y.as_slice(), "Y plane, padding dropped");
        assert_eq!(&out[12..15], &[84, 84, 84], "U plane");
        assert_eq!(&out[15..18], &[255, 255, 255], "V plane");
    }

    #[test]
    fn nv12_short_buffer_is_rejected() {
        // width 6, stride 16 → needs 32 + 16 = 48 bytes
        let err = convert_to_compact_i420(&[0u8; 32], NV12, 6, 2, 16).unwrap_err();
        assert!(matches!(err, CaptureError::Convert { .. }), "got {err:?}");
    }

    #[test]
    fn converted_i420_is_compact_stride_equals_width() {
        // Input rows are padded (stride 16 > width 6); output must still be compact
        // I420 (stride == width): total bytes == 6×2×3/2, independent of input stride.
        let yuyv = vec![0u8; 16 * 2];
        let out = convert_to_compact_i420(&yuyv, YUYV, 6, 2, 16).expect("converts");
        assert_eq!(out.len(), CapturedFrame::i420_size(6, 2));
        let nv12 = vec![0u8; 16 * 2 + 16];
        let out = convert_to_compact_i420(&nv12, NV12, 6, 2, 16).expect("converts");
        assert_eq!(out.len(), CapturedFrame::i420_size(6, 2));
    }

    #[test]
    fn conversion_into_pool_reuses_slot_with_zero_new_allocs() {
        let pool = FramePool::new();
        let raw = vec![0u8; 6 * 2];
        let mut scratch = Vec::new();
        let mut frame = pool.acquire(FrameMeta::new(6, 2, 0));
        convert_to_compact_i420_into(&raw, YUYV, 6, 2, 6, frame.data_mut(), &mut scratch)
            .expect("warm-up conversion");
        let first_ptr = frame.data().as_ptr();
        assert_eq!(pool.alloc_count(), 1, "one slot allocated for the size bucket");
        drop(frame);
        assert_eq!(pool.idle_count(), 1, "slot returned on drop");

        for _ in 0..8 {
            let mut f = pool.acquire(FrameMeta::new(6, 2, 0));
            assert_eq!(f.data().as_ptr(), first_ptr, "same pooled slot reused");
            convert_to_compact_i420_into(&raw, YUYV, 6, 2, 6, f.data_mut(), &mut scratch)
                .expect("conversion");
            drop(f);
        }
        assert_eq!(pool.alloc_count(), 1, "steady-state conversion allocated no new slot");
    }

    // ── Unsupported (C36) ─────────────────────────────────

    #[test]
    fn mjpg_decodes_to_limited_i420_and_bad_jpeg_is_convert_error() {
        // Encode a tiny 4x2 RGB JPEG with the dev-only image crate, then decode via MJPG path.
        let img = image::RgbImage::from_fn(4, 2, |x, y| {
            if (x + y) % 2 == 0 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 255, 0]) }
        });
        let mut jpeg = Vec::new();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90);
        enc.encode_image(&img).expect("encode test jpeg");
        let out = convert_to_compact_i420(&jpeg, MJPG, 4, 2, 4).expect("decode MJPG");
        assert_eq!(out.len(), CapturedFrame::i420_size(4, 2));
        assert!(out[..8].iter().any(|&v| v > 16), "Y plane has limited-range luma");

        let err = convert_to_compact_i420(b"not a jpeg", MJPG, 4, 2, 4).unwrap_err();
        assert!(matches!(err, CaptureError::Convert { .. }), "got {err:?}");
    }
    #[test]
    fn uninit_conversion_matches_safe_yuyv_and_nv12() {
        let raw_yuyv = vec![0x11u8; 16 * 2];
        let safe_y = convert_to_compact_i420(&raw_yuyv, YUYV, 4, 2, 8).expect("safe YUYV");
        let mut dst_y: Vec<std::mem::MaybeUninit<u8>> =
            vec![std::mem::MaybeUninit::uninit(); safe_y.len()];
        convert_to_compact_i420_into_uninit(&raw_yuyv, YUYV, 4, 2, 8, &mut dst_y)
            .expect("uninit YUYV");
        let got_y: Vec<u8> = dst_y.iter().map(|b| unsafe { b.assume_init() }).collect();
        assert_eq!(got_y, safe_y);

        let raw_nv12: Vec<u8> = (0..32u8).collect();
        let safe_n = convert_to_compact_i420(&raw_nv12, NV12, 4, 2, 8).expect("safe NV12");
        let mut dst_n: Vec<std::mem::MaybeUninit<u8>> =
            vec![std::mem::MaybeUninit::uninit(); safe_n.len()];
        convert_to_compact_i420_into_uninit(&raw_nv12, NV12, 4, 2, 8, &mut dst_n)
            .expect("uninit NV12");
        let got_n: Vec<u8> = dst_n.iter().map(|b| unsafe { b.assume_init() }).collect();
        assert_eq!(got_n, safe_n);

        let mut short: Vec<std::mem::MaybeUninit<u8>> = vec![std::mem::MaybeUninit::uninit(); 3];
        assert!(matches!(
            convert_to_compact_i420_into_uninit(&raw_yuyv, YUYV, 4, 2, 8, &mut short),
            Err(CaptureError::Convert { .. })
        ));
        assert!(matches!(
            convert_to_compact_i420_into_uninit(b"not a jpeg", MJPG, 4, 2, 4, &mut dst_y),
            Err(CaptureError::Unsupported(_))
        ));
    }
}
