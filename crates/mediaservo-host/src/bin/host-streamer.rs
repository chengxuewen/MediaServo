//! host-streamer: push-stream process (Task C2) — FrameBus subscribe → WebRTC push.
//!
//! Usage: `host-streamer --stream <id> --config <host.yaml path> --token <token file path>`
//!
//! Flow: read host.yaml `streams` (source/codec default to id/h264,
//! [`mediaservo_host::translate::stream_config`]) → source config (fps) → FrameBus
//! subscribe `video/raw/<source-id>` (FrameMeta + tight I420, C1 capturer wire format) →
//! field `PushSession` (connect → publish_video: SFU transport + answer negotiation +
//! Connect + Produce, reusing the field push chain) → `TrackSender::write_raw_i420_with_ts`
//! writes frames (timestamps from FrameMeta.ts_mono_ns, C17 passthrough). P2P mode: signaling connects
//! straight to the Server (before the Phase D gateway, MUST NOT introduce bus signaling).
//!
//! Signaling target = local gateway host-agent (D2): `--gateway <url>` (default
//! `ws://127.0.0.1:17980/ws`). The gateway's local side has no PSK challenge (trust boundary
//! 127.0.0.1); the whole-vehicle PSK lives on host-agent's remote connection. Room = `stream-<id>`
//! (the gateway intercepts RoomJoin and rewrites it to the vehicle room, folding multiple streams into one vehicle session).

#![deny(clippy::print_stdout, clippy::print_stderr)]

use mediaservo_common::path_safe;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use mediaservo_common::protocol::{PeerRole, SignalingMessage};
use mediaservo_field::{PublishOptions, PushConfig, PushSession, SessionEvent};
use mediaservo_host::camera_policy::capturer_process_alive;
use mediaservo_host::monitor::flow::StreamerStats;
use mediaservo_host::perf_stats::{CaptureStats, ProcSampler};
use mediaservo_link::{
    FrameBus, FrameMeta, FrameRef, FrameStream, FrameTopic, SignalClient, SignalEvent,
    SignalSession, TokenFile,
};
use mediaservo_webrtc::data_channel::{RTCDataChannel, RTCDataChannelInit, RTCDataChannelState};
use mediaservo_webrtc::peer_connection::{RTCConfiguration, RTCIceCandidate};
use mediaservo_webrtc::sdp::{RTCSdpType, RTCSessionDescription};
use mediaservo_webrtc::stats::RTCStats;
use mediaservo_webrtc::traits::PeerConnectionApi;
use mediaservo_webrtc::{RTCPeerConnection, RTCPeerConnectionFactory};
use tokio::sync::{broadcast, mpsc};

/// FrameMeta pixel format: 1 = I420 (D243 enum, consistent with the C1 capturer).
const FORMAT_I420: u8 = 1;
/// no-frame watchdog: when the capturer has not started / has exited, exit after 10s without frames (C15,
/// visible failure rather than a hang; the deploy side restart_policy=always brings it up, aligned with the PIT-87 ICE-failed self-heal pattern).
const NO_FRAME_TIMEOUT: Duration = Duration::from_secs(10);
/// egress stats log interval (e2e evidence + observability).
const STATS_INTERVAL: Duration = Duration::from_secs(2);
/// vision DC label (D-H8 contract: the cockpit-side HMI overlay receives by this label).
const VISION_DC_LABEL: &str = "vision";
/// vision DC negotiation deadline: degrade if no cockpit-side answer (vision is an optional overlay; video is unaffected).
const VISION_NEGOTIATE_TIMEOUT: Duration = Duration::from_secs(10);

const USAGE: &str = "Usage: host-streamer --stream <id> --config <host.yaml> --token <token file>";

/// egress stats message sequence number (stats topic FrameMeta.seq, monotonic).
static STATS_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
struct Args {
    stream: String,
    config: PathBuf,
    token: PathBuf,
    /// local gateway WS address (D2); default `ws://127.0.0.1:17980/ws`.
    gateway: Option<String>,
    /// encoder backend (auto/software/hardware/nvenc/vaapi; default auto).
    encoder_backend: String,
    /// encode bitrate kbps (None = field default 2000).
    bitrate_kbps: Option<u32>,
    /// weak-network degradation preference (qos-framerate-priority; None = keep PushConfig default Balanced).
    degradation: Option<mediaservo_webrtc::rtp::RTCDegradationPreference>,
    /// content hint (None = default; only sent when translate expands Fluid).
    content_hint: Option<mediaservo_webrtc::rtp::RTCRtpContentHint>,
    /// bitrate floor kbps (None = no lower bound).
    min_bitrate_kbps: Option<u32>,
    /// keyframe interval seconds GOP (None = field default 2).
    keyframe_interval: Option<u32>,
    /// v5 on-demand publish mode (always | on_demand; rendered by translate as --publish-mode).
    publish_mode: mediaservo_field::PublishMode,
}

fn parse_publish_mode(v: &str) -> Result<mediaservo_field::PublishMode, String> {
    match v {
        "always" => Ok(mediaservo_field::PublishMode::Always),
        "on_demand" => Ok(mediaservo_field::PublishMode::OnDemand),
        other => Err(format!("--publish-mode={other} illegal (legal: always|on_demand)")),
    }
}

fn outbound_counters(session: &mediaservo_field::PushSession, track_id: &str) -> (u32, u32) {
    use mediaservo_webrtc::traits::PeerConnectionApi;
    let Some(pc) = session.peer_connection() else {
        return (0, 0);
    };
    pc.sender_get_stats(track_id)
        .into_iter()
        .find_map(|s| match s {
            mediaservo_webrtc::stats::RTCStats::OutboundRtp(o) => {
                Some((o.frames_encoded, o.key_frames_encoded))
            }
            _ => None,
        })
        .unwrap_or((0, 0))
}

fn emit_on_demand_state(
    session: &mediaservo_field::PushSession,
    gate: &mediaservo_field::PublishGate,
    track_id: &str,
    producer_id: &str,
) {
    let (frames_encoded, keyframes_encoded) = outbound_counters(session, track_id);
    let pc_connection_state = session
        .peer_connection()
        .map(|pc| format!("{:?}", pc.connection_state()).to_lowercase())
        .unwrap_or_else(|| "closed".into());
    let pc_created_count: u64 = u64::from(session.peer_connection().is_some());
    let publish_state = match gate.state() {
        mediaservo_field::PublishingState::Dormant => "dormant",
        mediaservo_field::PublishingState::Resuming => "resuming",
        mediaservo_field::PublishingState::Streaming => "streaming",
        mediaservo_field::PublishingState::Failed => "failed",
        _ => "failed",
    };
    let state_generation = gate.generation();
    let gate_pid = gate.producer_id();
    let pid = if producer_id.is_empty() { gate_pid } else { producer_id.to_string() };
    let line = mediaservo_host::on_demand_state::state_line(
        mediaservo_common::time::monotonic_us(),
        publish_state,
        state_generation,
        &pc_connection_state,
        pc_created_count,
        &pid,
        frames_encoded,
        keyframes_encoded,
        gate.demand_recv_ts_us(),
        gate.first_idr_ts_us(),
    );
    eprintln!("{line}");
}

fn parse_args() -> Result<Args, String> {
    let mut args = path_safe::utf8_args_tail().unwrap_or_else(|e| fail_exit(&e, 2)).into_iter();
    let mut stream: Option<String> = None;
    let mut config: Option<PathBuf> = None;
    let mut token: Option<PathBuf> = None;
    let mut gateway: Option<String> = None;
    let mut encoder_backend: Option<String> = None;
    let mut bitrate_kbps: Option<u32> = None;
    let mut degradation: Option<mediaservo_webrtc::rtp::RTCDegradationPreference> = None;
    let mut content_hint: Option<mediaservo_webrtc::rtp::RTCRtpContentHint> = None;
    let mut min_bitrate_kbps: Option<u32> = None;
    let mut keyframe_interval: Option<u32> = None;
    let mut publish_mode = mediaservo_field::PublishMode::Always;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--stream" => stream = Some(args.next().ok_or("--stream missing value")?),
            "--config" => {
                config = Some(PathBuf::from(args.next().ok_or("--config missing value")?))
            }
            "--token" => token = Some(PathBuf::from(args.next().ok_or("--token missing value")?)),
            "--gateway" => gateway = Some(args.next().ok_or("--gateway missing value")?),
            "--encoder-backend" => {
                encoder_backend = Some(args.next().ok_or("--encoder-backend missing value")?)
            }
            "--bitrate-kbps" => {
                bitrate_kbps = Some(
                    args.next()
                        .ok_or("--bitrate-kbps missing value")?
                        .parse()
                        .map_err(|_| "--bitrate-kbps must be a number")?,
                )
            }
            // qos-framerate-priority defense-in-depth: translate already blocks illegal values; here FromStr Err →
            // parse_args Err → main exit(2) (never enters a session, preventing an oxmgr restart storm).
            "--degradation" => {
                degradation = Some(
                    args.next()
                        .ok_or("--degradation missing value")?
                        .parse()
                        .map_err(|e: String| e)?,
                )
            }
            "--content-hint" => {
                content_hint = Some(
                    args.next()
                        .ok_or("--content-hint missing value")?
                        .parse()
                        .map_err(|e: String| e)?,
                )
            }
            "--min-bitrate-kbps" => {
                min_bitrate_kbps = Some(
                    args.next()
                        .ok_or("--min-bitrate-kbps missing value")?
                        .parse()
                        .map_err(|_| "--min-bitrate-kbps must be a number")?,
                )
            }
            "--keyframe-interval" => {
                keyframe_interval = Some(
                    args.next()
                        .ok_or("--keyframe-interval missing value")?
                        .parse()
                        .map_err(|_| "--keyframe-interval must be a number")?,
                )
            }
            "--publish-mode" => {
                let v = args.next().ok_or("--publish-mode missing value")?;
                publish_mode = parse_publish_mode(&v)?;
            }
            _ => return Err(format!("unknown argument: {arg}")),
        }
    }
    Ok(Args {
        stream: stream.ok_or("missing --stream")?,
        config: config.ok_or("missing --config")?,
        token: token.ok_or("missing --token")?,
        gateway,
        encoder_backend: encoder_backend.unwrap_or_else(|| "auto".into()),
        bitrate_kbps,
        degradation,
        content_hint,
        min_bitrate_kbps,
        keyframe_interval,
        publish_mode,
    })
}
/// gateway WS address (D2): `--gateway` argument > default local gateway.
fn gateway_url(gateway_arg: Option<&str>) -> String {
    gateway_arg.map(str::to_string).unwrap_or_else(|| "ws://127.0.0.1:17980/ws".to_string())
}
/// vision topic (bridge.rs B3 convention: `vision/<camera-id>` mirrors the camera id).
fn vision_topic(camera_id: &str) -> String {
    format!("vision/{camera_id}")
}

/// vision message-format gate: JSON payloads only (FrameMeta::FORMAT_JSON, same wire format as the E2 stats).
/// A pixel payload on the vision topic = publisher-side protocol violation; refuse to forward.
fn vision_meta_ok(meta: &FrameMeta) -> bool {
    meta.format == FrameMeta::FORMAT_JSON
}

/// transparent forwarding (D-H8 message-format decision): payload passed verbatim as DC text (streamer = pipe,
/// HMI parses, no re-encode — the frame-correlation ts_mono/seq are written into the payload JSON by the ROS
/// vision node, aligned with the camera frames it consumes). Non-UTF-8 payload = protocol violation, refuse to forward.
fn vision_payload_text(payload: &[u8]) -> Option<&str> {
    std::str::from_utf8(payload).ok()
}

/// vision transport B negotiation state (D-H8: separate PC, pure DC, no tracks, distinct from video transport A;
/// F1/F2 offerer mode — relayed to the cockpit side via the local gateway).
struct VisionNegotiation {
    signal: SignalSession,
    events: broadcast::Receiver<SignalEvent>,
    ice_rx: mpsc::UnboundedReceiver<RTCIceCandidate>,
    pc: RTCPeerConnection,
    dc: RTCDataChannel,
    /// remote candidates cached before the answer lands (libwebrtc add_ice_candidate is unreliable pre-negotiation).
    pending_ice: Vec<RTCIceCandidate>,
    remote_set: bool,
    /// negotiation deadline: degrade when the answer does not arrive (vision optional; video unaffected).
    deadline: tokio::time::Instant,
}

/// vision async events (aggregation of all transport B async sources).
// N8-style allow: Signal() carries the link event enum by value; boxing adds per-event alloc on
// the streamer pump hot path — stack hop is cheaper (1.97 toolchain surfaced the lint).
#[allow(clippy::large_enum_variant)]
enum VisionEvent {
    Signal(Result<SignalEvent, broadcast::error::RecvError>),
    Ice(Option<RTCIceCandidate>),
    Frame(Option<FrameRef>),
    /// negotiation deadline expired (no cockpit-side answer).
    Deadline,
}

/// Establish transport B (signaling + PC + DC "vision" + offer). Any step failing → None
/// (degrade to video-only; C15 logs every branch).
async fn setup_vision_dc(gateway: &str, src: &str, room: &str) -> Option<VisionNegotiation> {
    let signal = match SignalClient::new_gateway(gateway, src, room, PeerRole::Host).connect().await
    {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("vision signaling connect failed (vision forwarding disabled): {e}");
            return None;
        }
    };
    let events = signal.events();
    let factory = RTCPeerConnectionFactory::new();
    let pc = match factory.create_peer_connection(RTCConfiguration::default()).await {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("vision create_peer_connection failed: {e}");
            return None;
        }
    };
    let (ice_tx, ice_rx) = mpsc::unbounded_channel::<RTCIceCandidate>();
    pc.on_ice_candidate(move |candidate| {
        let _ = ice_tx.send(candidate);
    });
    let dc = match pc.create_data_channel(VISION_DC_LABEL, RTCDataChannelInit::default()).await {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!("vision create_data_channel failed: {e}");
            return None;
        }
    };
    let offer = match pc.create_offer(&Default::default()).await {
        Ok(o) => o,
        Err(e) => {
            tracing::warn!("vision create_offer failed: {e}");
            return None;
        }
    };
    if let Err(e) = pc.set_local_description(&offer).await {
        tracing::warn!("vision set_local_description failed: {e}");
        return None;
    }
    let offer_json = match serde_json::to_string(&offer) {
        Ok(j) => j,
        Err(e) => {
            tracing::warn!("vision offer serialization failed: {e}");
            return None;
        }
    };
    if let Err(e) = signal
        .send(SignalingMessage::Sdp { room_id: room.into(), target: None, sdp: offer_json })
        .await
    {
        tracing::warn!("vision failed to send offer: {e}");
        return None;
    }
    tracing::info!("vision offer sent (transport B, waiting for the cockpit-side answer)");
    Some(VisionNegotiation {
        signal,
        events,
        ice_rx,
        pc,
        dc,
        pending_ice: Vec::new(),
        remote_set: false,
        deadline: tokio::time::Instant::now() + VISION_NEGOTIATE_TIMEOUT,
    })
}

/// Aggregate transport B async sources (vision=None/vision_frames=None → hang forever, i.e. vision disabled).
async fn next_vision_event(
    vision: &mut Option<VisionNegotiation>,
    vision_frames: &Option<FrameStream>,
) -> VisionEvent {
    match (vision.as_mut(), vision_frames.as_ref()) {
        (Some(v), Some(frames)) => tokio::select! {
            ev = v.events.recv() => VisionEvent::Signal(ev),
            c = v.ice_rx.recv() => VisionEvent::Ice(c),
            f = frames.recv() => VisionEvent::Frame(f),
            _ = tokio::time::sleep_until(v.deadline) => VisionEvent::Deadline,
        },
        _ => std::future::pending::<VisionEvent>().await,
    }
}

/// Handle vision signaling events (answer/ICE/disconnect). true = continue, false = degrade and disable.
async fn handle_vision_signal(
    v: &mut VisionNegotiation,
    ev: Result<SignalEvent, broadcast::error::RecvError>,
) -> bool {
    match ev {
        Ok(SignalEvent::Message(SignalingMessage::Sdp { sdp, .. })) => {
            let desc = match serde_json::from_str::<RTCSessionDescription>(&sdp) {
                Ok(d) => d,
                Err(e) => {
                    tracing::warn!("vision answer parse failed: {e}");
                    return false;
                }
            };
            if desc.sdp_type != RTCSdpType::Answer {
                tracing::warn!(sdp_type = %desc.sdp_type, "vision got a non-answer Sdp, degrading");
                return false;
            }
            match v.pc.set_remote_description(&desc).await {
                Ok(()) => {
                    tracing::info!("vision answer set — negotiation complete");
                    v.remote_set = true;
                    // negotiation done: cancel the deadline (slow ICE / slow first frame no longer triggers degradation)
                    v.deadline = tokio::time::Instant::now() + Duration::from_secs(3600);
                    for c in v.pending_ice.drain(..) {
                        if let Err(e) = v.pc.add_ice_candidate(&c).await {
                            tracing::warn!("vision add_ice_candidate: {e}");
                        }
                    }
                    true
                }
                Err(e) => {
                    tracing::warn!("vision set_remote_description failed: {e}");
                    false
                }
            }
        }
        Ok(SignalEvent::Message(SignalingMessage::RTCIceCandidate {
            candidate,
            sdp_mid,
            sdp_mline_index,
            ..
        })) => {
            let c = RTCIceCandidate { candidate, sdp_mid, sdp_mline_index };
            if v.remote_set {
                if let Err(e) = v.pc.add_ice_candidate(&c).await {
                    tracing::warn!("vision add_ice_candidate: {e}");
                }
            } else {
                v.pending_ice.push(c);
            }
            true
        }
        Ok(SignalEvent::Message(_)) => true, // RoomJoined/other messages pass through and are ignored
        Ok(SignalEvent::Error(e)) => {
            tracing::warn!("vision signaling error: {e} — degrading to disabled");
            false
        }
        Ok(SignalEvent::Disconnected { reason }) => {
            tracing::warn!("vision signaling closed: {reason} — degrading to disabled");
            false
        }
        Ok(SignalEvent::Connected { .. }) => true,
        Ok(_) => true, // SignalEvent non_exhaustive
        Err(broadcast::error::RecvError::Lagged(n)) => {
            tracing::warn!("vision signaling events lagged by {n}");
            true
        }
        Err(broadcast::error::RecvError::Closed) => {
            tracing::warn!("vision signaling event stream closed — degrading to disabled");
            false
        }
    }
}

/// tight I420 payload validation (wire-format assumption: tight strides Y + U + V).
fn valid_i420(meta: &FrameMeta, payload_len: usize) -> bool {
    meta.format == FORMAT_I420
        && meta.width.is_multiple_of(2)
        && meta.height.is_multiple_of(2)
        && payload_len == (meta.width * meta.height * 3 / 2) as usize
}

/// First-frame gate: v1 payloads carry the MSF1 extension, so validate through
/// `payload_i420()` (same zero-copy path as the steady-state loop).
fn first_frame_payload(first: &mediaservo_link::FrameRef) -> Result<&[u8], String> {
    let meta = first.meta();
    let payload = first
        .payload_i420()
        .map_err(|e| format!("format={} {}x{} error={e}", meta.format, meta.width, meta.height))?;
    if !valid_i420(meta, payload.len()) {
        return Err(format!(
            "format={} {}x{} payload={}",
            meta.format,
            meta.width,
            meta.height,
            payload.len()
        ));
    }
    Ok(payload)
}

/// Wait for SIGINT/SIGTERM (unix main path; other platforms only ctrl_c).
async fn shutdown_signal() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let mut sigterm =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = sigterm.recv() => {}
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await?;
    Ok(())
}

/// egress stats: logging (e2e evidence: bytes_sent/frames_encoded > 0, aligned with field pattern D4)
/// + FrameBus publish [`StreamerStats`] JSON to `telemetry/stream/<id>` (E2 data-plane monitoring,
///   additive; only monitoring subscribers consume; with no consumers the publish short-circuits at zero cost).
///   encode-time delta baseline (ΔtotalEncodeTime/ΔframesEncoded — the web stats panel's avg_encode_ms)
static LAST_ENCODE: std::sync::Mutex<Option<(f64, u64)>> = std::sync::Mutex::new(None);

/// codec id → W3C mimeType (the web panel's `codec.replace('video/','')` display convention).
fn codec_mime(codec: &str) -> String {
    format!("video/{}", codec.to_uppercase())
}

/// Build EncoderStatus (v2 protocol message — the server relay / web merge landed long ago; the host
/// sender was lost in the E3 multi-process split migration; restored here. Wire shape is pinned by unit tests).
#[allow(clippy::too_many_arguments)]
fn build_encoder_status(
    room_id: &str,
    peer_id: &str,
    codec: &str,
    backend: &str,
    encoder_implementation: Option<String>,
    frames_per_second: f64,
    frame_width: u32,
    frame_height: u32,
    avg_encode_ms: Option<f64>,
) -> SignalingMessage {
    SignalingMessage::EncoderStatus {
        room_id: room_id.into(),
        peer_id: peer_id.into(),
        codec: codec_mime(codec),
        encoder_backend: backend.into(),
        encoder_implementation,
        frames_per_second,
        frame_width,
        frame_height,
        avg_encode_ms,
    }
}

/// Consecutive signaling-send failure counter (≥SIGNAL_FAIL_MAX marks a zombie session → exit and rebuild;
/// a fallback channel independent of the H6 5001 notification — the notification's target-table entry may
/// already have been cleaned when the upstream dropped). Single-stream single-process form: a file-level static, same pattern as LAST_ENCODE.
static SIGNAL_FAIL_STREAK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
const SIGNAL_FAIL_MAX: u32 = 3;
/// Upstream-unreachable signatures (gateway not connected to a server: room join rejected with 5001 / not-connected notice).
fn upstream_unavailable(err: &str) -> bool {
    err.contains("[5001]") || err.contains("gateway not connected")
}

async fn log_stats(
    session: &PushSession,
    bus: &FrameBus,
    topic: &FrameTopic,
    started: Instant,
    codec: &str,
    backend: &str,
) {
    let Some(pc) = session.peer_connection() else {
        return;
    };
    let stats = pc.sender_get_stats("video");
    let Some(o) = stats.iter().find_map(|s| match s {
        RTCStats::OutboundRtp(o) => Some(o),
        _ => None,
    }) else {
        return;
    };
    // encode-time delta (same as the old host's EncoderStatus — ΔtotalEncodeTime/ΔframesEncoded)
    let avg_encode_ms = {
        let mut guard = LAST_ENCODE.lock().unwrap_or_else(|e| e.into_inner());
        let now = (o.total_encode_time.unwrap_or(0.0), o.frames_encoded as u64);
        let avg = match *guard {
            Some((t0, f0)) if now.1 > f0 && now.0 >= t0 => {
                Some((now.0 - t0) * 1000.0 / (now.1 - f0) as f64)
            }
            _ => None,
        };
        *guard = Some(now);
        avg
    };
    tracing::info!(
        "streamer stats: bytes_sent={} frames_encoded={} frame={}x{} codec={} avg_encode_ms={:?} enc={:?}",
        o.bytes_sent,
        o.frames_encoded,
        o.frame_width,
        o.frame_height,
        codec,
        avg_encode_ms,
        o.encoder_implementation
    );
    // E2 additive: publish push state (FrameMeta::FORMAT_JSON marker; ts_mono = process-start
    // monotonic clock (C17 anchoring semantics; the monitoring side does not consume stats ts_mono, it is only a monotonic marker))
    let meta = FrameMeta {
        seq: STATS_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        format: FrameMeta::FORMAT_JSON,
        ts_mono_ns: started.elapsed().as_nanos() as u64,
        ..Default::default()
    };
    let payload = match serde_json::to_vec(&StreamerStats {
        bytes_sent: o.bytes_sent,
        frames_encoded: o.frames_encoded,
        frame_width: o.frame_width,
        frame_height: o.frame_height,
        codec: codec.to_string(),
        avg_encode_ms,
        encoder_implementation: o.encoder_implementation.clone(),
        fps: o.frames_per_second,
        ssrc: o.ssrc,
        packets_sent: o.packets_sent,
        rtt_ms: pc.connection_stats().map(|c| c.rtt_ms),
        jitter: None,
        packets_lost: None,
        nack_count: None,
    }) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("stats serialization failed: {e}");
            return;
        }
    };
    if let Err(e) = bus.publish(topic, &payload, &meta) {
        tracing::warn!(topic = %topic.as_str(), "stats publish failed: {e}");
    }
    // EncoderStatus report (room broadcast, relayed to browser consumers in the same room; C15 logs failures).
    let msg = build_encoder_status(
        session.signal().room_id(),
        session.signal().peer_id(),
        codec,
        backend,
        o.encoder_implementation.clone(),
        o.frames_per_second,
        o.frame_width,
        o.frame_height,
        avg_encode_ms,
    );
    if let Err(e) = session.signal().send(msg).await {
        let streak = SIGNAL_FAIL_STREAK.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        tracing::warn!(streak, "encoder_status send failed: {e}");
    } else {
        SIGNAL_FAIL_STREAK.store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => fail_exit(&format!("{e}\n{USAGE}"), 2),
    };
    // Ruling 21=B: role carries the instance id (matches `translate::log_roles`
    // and §1.9.2 `diag/log/streamer-<id>`).
    let role = mediaservo_host::translate::instance_name("streamer", &args.stream);
    let tee = mediaservo_host::init_logging(&role);
    mediaservo_host::attach_log_bus(tee.as_ref(), Some(args.token.as_path()), &role);
    // Ruling 19=A: publish tee counters to <diag.out_dir>/tee-streamer-<id>.stats.
    mediaservo_host::start_tee_stats_writer(tee.as_ref(), Some(args.config.as_path()));

    // stream config (camera/codec default to id/h264) + camera config (fps)
    let cfg_text = match std::fs::read_to_string(&args.config) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("streamer: failed to read config {}: {e}", args.config.display());
            return ExitCode::from(1);
        }
    };
    let stream = match mediaservo_host::translate::stream_config(&cfg_text, &args.stream) {
        Ok(Some(s)) => s,
        Ok(None) => {
            tracing::error!("streamer: no stream {} in config", args.stream);
            return ExitCode::from(1);
        }
        Err(e) => {
            tracing::error!("streamer: {e}");
            return ExitCode::from(1);
        }
    };
    let cam = match mediaservo_host::translate::camera_config(&cfg_text, &stream.source) {
        Ok(Some(c)) => c,
        Ok(None) => {
            tracing::error!(
                "streamer: source {} referenced by stream {} does not exist",
                stream.source,
                stream.id
            );
            return ExitCode::from(1);
        }
        Err(e) => {
            tracing::error!("streamer: {e}");
            return ExitCode::from(1);
        }
    };
    // room convention (producer-label T3, §12-1 ruling: device room + stream label): push into the vehicle/device room;
    // stream identity is expressed via Produce.label = stream id (echoed back by NewProducer) — consumers pick streams by label.
    // PIT-140 v2 derived rooms (<vehicle>_<stream id>) are deprecated by this change (retired after one transition version, ruling §12-2).
    let vehicle_room = mediaservo_host::translate::signaling_room(&cfg_text)
        .ok()
        .flatten()
        .unwrap_or_else(|| "vehicle".to_string());
    let room = vehicle_room;
    let legacy_v0 = match mediaservo_host::translate::wire_config(&cfg_text) {
        Ok(w) => w.legacy_v0,
        Err(e) => {
            tracing::error!("streamer: {e}");
            return ExitCode::from(1);
        }
    };

    // token → FrameBus attach → subscribe video/raw/<source-id>
    let token_bytes = match std::fs::read(&args.token) {
        Ok(b) => b,
        Err(e) => {
            tracing::error!("streamer: failed to read token {}: {e}", args.token.display());
            return ExitCode::from(1);
        }
    };
    let (verifying_key, token) = match TokenFile::decode(&token_bytes) {
        Ok(kv) => kv,
        Err(e) => {
            tracing::error!("streamer: token {} invalid: {e}", args.token.display());
            return ExitCode::from(1);
        }
    };
    let bus = match FrameBus::attach("", &token, &verifying_key) {
        Ok(b) => b,
        Err(e) => {
            tracing::error!("streamer: FrameBus attach failed: {e}");
            return ExitCode::from(1);
        }
    };
    let base_topic = format!("video/raw/{}", cam.id);
    let topic_name = if legacy_v0 {
        base_topic.clone()
    } else {
        match mediaservo_link::frame_v1::dialect_topic(&base_topic, 1) {
            Some(t) => t,
            None => {
                tracing::error!("streamer: v1 topic dialect unavailable for {base_topic}");
                return ExitCode::from(1);
            }
        }
    };
    let topic = FrameTopic::new(topic_name);
    // D-H14 order-agnostic + SystemInFlux residue tolerance: only transient failures retry
    // (capturer-late / SHM residue), bounded to 10 attempts (30s). Permanent ACL/config errors
    // exit immediately with one actionable diagnostic instead of spinning and flooding logs.
    let mut attempts = 0u32;
    let frames = loop {
        match bus.subscribe(&topic) {
            Ok(f) => break f,
            Err(e) if mediaservo_host::link_tokens::is_fatal_link_open_error(&e) => {
                tracing::error!(
                    topic = %topic.as_str(),
                    error = %e,
                    "streamer: FrameBus subscribe failed permanently — fix token ACL with `msrtc-host token renew <dir>`"
                );
                return ExitCode::from(1);
            }
            Err(e) => {
                attempts += 1;
                if attempts >= 10 {
                    tracing::error!(
                        topic = %topic.as_str(),
                        error = %e,
                        attempts,
                        "streamer: FrameBus subscribe failed after bounded retries — exiting"
                    );
                    return ExitCode::from(1);
                }
                tracing::warn!(
                    topic = %topic.as_str(),
                    attempts,
                    error = %e,
                    "streamer: subscribe failed transiently (retry in 3s — capturer-late/SHM-residue tolerance)"
                );
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
        }
    };
    tracing::info!(topic = %topic.as_str(), "FrameBus subscribed");

    // S2/S6 CC27+CC41: streamer reads camera state from telemetry/video/<id> (Pusher ACL allows
    // telemetry/video/* and forbids telemetry/stream/*). Keeps the last state for diagnostics.
    let status_topic = FrameTopic::new(format!("telemetry/video/{}", cam.id));
    let camera_status: std::sync::Arc<
        std::sync::Mutex<Option<mediaservo_common::protocol::CameraStatus>>,
    > = std::sync::Arc::new(std::sync::Mutex::new(None));
    match bus.subscribe(&status_topic) {
        Ok(status_stream) => {
            tracing::info!(topic = %status_topic.as_str(), "camera status FrameBus subscribed");
            let slot = camera_status.clone();
            tokio::spawn(async move {
                while let Some(f) = status_stream.recv().await {
                    match serde_json::from_slice::<mediaservo_common::protocol::CameraStatus>(
                        f.payload(),
                    ) {
                        Ok(status) => {
                            let changed = slot.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
                                != Some(&status);
                            if changed {
                                tracing::info!(
                                    state = ?status.state,
                                    reason = ?status.reason,
                                    message = ?status.message,
                                    "camera status update"
                                );
                            }
                            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(status);
                        }
                        Err(e) => tracing::warn!("camera status payload parse failed: {e}"),
                    }
                }
            });
        }
        Err(e) => tracing::warn!(
            topic = %status_topic.as_str(),
            "camera status subscribe failed (streamer keeps working without status): {e}"
        ),
    }
    // F3 (D-H7/D-H8): subscribe to vision results vision/<camera-id> (published by the ROS vision node;
    // external node attach uses the Perception role + capability token, see acl.rs). Failure degrades (vision optional).
    let vision_topic = FrameTopic::new(vision_topic(&cam.id));
    let mut vision_frames: Option<FrameStream> = match bus.subscribe(&vision_topic) {
        Ok(f) => {
            tracing::info!(topic = %vision_topic.as_str(), "vision FrameBus subscribed");
            Some(f)
        }
        Err(e) => {
            tracing::warn!(
                "subscribe {} failed (vision forwarding disabled): {e}",
                vision_topic.as_str()
            );
            None
        }
    };

    // push session (reuses the field PushSession; D2: via the local gateway, no PSK)
    // self-reported src brand-derived (D269/T2 — display-only; gateway snapshot/StatusReport display string with no matching consumer;
    // default brand app_prefix="host-" → byte-identical to the old literal, zero behavior change)
    let app_prefix = mediaservo_common::brand::media_brand().app_prefix;
    let mut cfg = PushConfig::via_gateway(
        gateway_url(args.gateway.as_deref()),
        format!("{app_prefix}streamer-{}", stream.id),
        room.clone(),
    )
    // multi-stream same-room in the device room: peer_id must carry the stream suffix ("host-generator3"), else 6
    // streamers sharing peer_id="host" shadow each other → produce "Peer host not found"
    // (same shape as PIT-65, root cause of the 2026-10-09 generator3/5 black screens). Restarting the same stream =
    // shadowing one's own old session (takeover semantics, correct).
    .with_peer_suffix(&stream.id);
    cfg.framerate = cam.fps;
    // encode-parameter passthrough (streams config surface; None = field default 2000kbps/2s GOP)
    if let Some(k) = args.bitrate_kbps {
        cfg.bitrate_kbps = k;
    }
    // qos-framerate-priority: wire up the already-expanded primitives (no policy logic — the ruling lives in translate).
    if let Some(d) = args.degradation {
        cfg.degradation = d;
    }
    if let Some(h) = args.content_hint {
        cfg.content_hint = h;
    }
    if let Some(k) = args.min_bitrate_kbps {
        cfg.min_bitrate_kbps = Some(k);
    }
    if let Some(g) = args.keyframe_interval {
        #[allow(deprecated)] // the CLI flag is kept for compatibility; the SDK field is not wired
        {
            cfg.keyframe_interval = g as u64;
        }
    }
    // C fix: during an outage window a new connect straight eats 5001 → exiting immediately would cycle at
    // 1-2s per round and trip the oxmgr fuse (3/5min) → nobody re-lifts even after the server recovers. In-process
    // 10s backoff retries (up to ~6min), the same convention as gateway remote_loop connect_with_retry.
    let (mut session, mut events) = 'connect: {
        let mut last_err = String::from("never attempted");
        for attempt in 1..=36u32 {
            match PushSession::connect(cfg.clone()).await {
                Ok(se) => break 'connect se,
                Err(e) if upstream_unavailable(&e.to_string()) => {
                    tracing::warn!(
                        attempt,
                        "upstream not ready (gateway 5001), retrying connect in 10s: {e}"
                    );
                    last_err = e.to_string();
                    tokio::time::sleep(Duration::from_secs(10)).await;
                }
                Err(e) => {
                    tracing::error!("streamer: PushSession connect failed: {e}");
                    return ExitCode::from(1);
                }
            }
        }
        tracing::error!(
            "streamer: upstream not ready for ~6min, exiting for oxmgr to re-lift: {last_err}"
        );
        return ExitCode::from(1);
    };

    // F3 (D-H8): transport B — separate pure-DC PC (label "vision"), relayed to the cockpit side through
    // the same local gateway (F1/F2 offerer mode; mediasoup send/recv separation + SCTP/RTP scheduling on
    // one PC drags each other down → separate from video transport A). Failure degrades to video-only (vision is an optional overlay).
    let mut vision: Option<VisionNegotiation> = setup_vision_dc(
        &gateway_url(args.gateway.as_deref()),
        &format!("{app_prefix}streamer-{}-vision", stream.id),
        &room,
    )
    .await;
    if vision.is_none() {
        tracing::warn!("transport B unavailable — degrading to video-only push");
    }

    // first frame decides resolution (capturer fixed 1280x720; adapting per meta is steadier) → publish
    let first = loop {
        match tokio::time::timeout(NO_FRAME_TIMEOUT, frames.recv()).await {
            Ok(Some(f)) => break f,
            Ok(None) => {
                tracing::error!("streamer: frame stream closed (capturer not running?)");
                return ExitCode::from(1);
            }
            Err(_) => {
                if capturer_process_alive(&cam.id) {
                    tracing::warn!(
                        source = %cam.id,
                        "no frames for {NO_FRAME_TIMEOUT:?} but capturer process is alive — waiting (not exiting)"
                    );
                    continue;
                }
                tracing::error!(
                    "streamer: no frames for {NO_FRAME_TIMEOUT:?} — capturer not started or exited"
                );
                return ExitCode::from(1);
            }
        }
    };
    if let Err(detail) = first_frame_payload(&first) {
        tracing::error!("streamer: first frame invalid ({detail})");
        return ExitCode::from(1);
    }
    cfg.width = first.meta().width;
    cfg.height = first.meta().height;
    // S5: `auto` probes runtime encoder capability; falls back to software if no hardware
    // backend is reported. Explicit backend values are never rewritten.
    let effective_backend =
        mediaservo_webrtc::rtp::effective_encoder_backend(&stream.codec, &args.encoder_backend);
    let opts = PublishOptions {
        codec: stream.codec.clone(),
        encoder_backend: effective_backend.clone(),
        label: Some(stream.id.clone()), // producer-label T3: the stream id is the label
    };
    if let Err(e) = session.set_publish_mode(args.publish_mode) {
        tracing::error!("streamer: set_publish_mode failed: {e}");
        return ExitCode::from(1);
    }
    let track_id = match session.publish_video(&cfg, &opts).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("streamer: publish_video failed: {e}");
            return ExitCode::from(1);
        }
    };
    let gate = session.publish_gate();
    if session.video_sender().is_none() {
        tracing::error!("streamer: no video sender after publish");
        return ExitCode::from(1);
    }
    tracing::info!(
        "streamer ready: stream={} topic={} {}x{}@{} codec={} room={} vision={}",
        stream.id,
        topic.as_str(),
        cfg.width,
        cfg.height,
        cam.fps,
        stream.codec,
        cfg.room,
        if vision.is_some() && vision_frames.is_some() { "on (transport B)" } else { "off" }
    );

    // E2 additive: push-state topic + monotonic clock origin (for stats publishing)
    let stats_topic = FrameTopic::new(format!("telemetry/stream/{}", stream.id));
    let started = Instant::now();
    let mut exit_code: u8 = 0;
    let mut last_stats = Instant::now();
    let streamer_stats = CaptureStats::default();
    let mut proc_sampler = ProcSampler::new();
    let mut last_capture_stats = Instant::now();
    let streamer_extra = format!("role=streamer stream={} topic={}", stream.id, topic.as_str());
    let mut producer_id = String::new();
    let mut od_heartbeat = tokio::time::interval(Duration::from_secs(1));
    od_heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    emit_on_demand_state(&session, &gate, &track_id, &producer_id);
    'run: loop {
        let wait_start = Instant::now();
        tokio::select! {
            _ = od_heartbeat.tick() => {
                emit_on_demand_state(&session, &gate, &track_id, &producer_id);
            },
            sig = shutdown_signal() => match sig {
                Ok(()) => break 'run,
                Err(e) => {
                    tracing::error!("streamer: signal handling failed: {e}");
                    exit_code = 1;
                    break 'run;
                }
            },
            ev = events.recv() => match ev {
                Some(SessionEvent::Error(e)) => {
                    // H6: upstream switch (gateway 5001) — this session's transport/producer are fully dead;
                    // exit for oxmgr to restart → a brand-new produce (same self-heal channel as Disconnected).
                    if e.to_string().contains("[5001]") {
                        // H6: passive 5001 during the server outage window — exiting immediately restarts every 1-2s
                        // and trips the oxmgr fuse; back off 15s to give the server restart time, then exit and rebuild.
                        tracing::error!("upstream switch (gateway 5001): {e} — exiting after a 15s backoff to re-produce");
                        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                        break 'run;
                    }
                    tracing::warn!("session error: {e}");
                }
                Some(SessionEvent::Disconnected { reason }) => {
                    tracing::error!("signal disconnected: {reason}");
                    exit_code = 1;
                    break 'run;
                }
                Some(SessionEvent::PublishingStateChanged { .. }) => {
                    emit_on_demand_state(&session, &gate, &track_id, &producer_id);
                }
                Some(SessionEvent::Message(mediaservo_common::protocol::SignalingMessage::Produced {
                    producer_id: pid,
                    ..
                })) => {
                    producer_id = pid;
                    emit_on_demand_state(&session, &gate, &track_id, &producer_id);
                }
                None => {
                    tracing::error!("session event stream closed");
                    exit_code = 1;
                    break 'run;
                }
                _ => {} // other messages/connected/track-published ignored
            },
            frame = tokio::time::timeout(NO_FRAME_TIMEOUT, frames.recv()) => match frame {
                Ok(Some(f)) => {
                    let meta = f.meta();
                    let payload = match f.payload_i420() {
                        Ok(p) => p,
                        Err(e) => {
                            tracing::warn!(seq = meta.seq, error = %e, "v1 frame rejected");
                            continue;
                        }
                    };
                    if !valid_i420(meta, payload.len()) {
                        tracing::warn!(
                            seq = meta.seq,
                            "invalid frame (format={} {}x{} payload={})",
                            meta.format, meta.width, meta.height, payload.len()
                        );
                        continue;
                    }
                    // C17: timestamp passthrough — the capturer already anchors a monotonic clock (ts_mono_ns)
                    let ts_us = (meta.ts_mono_ns / 1000) as i64;
                    let encode_start = Instant::now();
                    let write_result = gate
                        .submit_video_i420(
                            payload,
                            meta.width,
                            meta.height,
                            Some(ts_us),
                        )
                        .await;
                    let encode_entry_ns = encode_start.elapsed().as_nanos() as u64;
                    let subscribe_wait_ns = wait_start.elapsed().as_nanos() as u64;
                    streamer_stats.record_streamer_frame(subscribe_wait_ns, encode_entry_ns);
                    if let Err(e) = write_result {
                        tracing::warn!(seq = meta.seq, "submit frame: {e}");
                    }
                    if last_capture_stats.elapsed() >= Duration::from_secs(5) {
                        tracing::info!(
                            "{}",
                            streamer_stats.format_capture_stats(
                                Duration::from_secs(5),
                                &mut proc_sampler,
                                &streamer_extra
                            )
                        );
                        streamer_stats.reset_window();
                        last_capture_stats = Instant::now();
                    }
                    if last_stats.elapsed() >= STATS_INTERVAL {
                        log_stats(&session, &bus, &stats_topic, started, &stream.codec, &effective_backend).await;
                        last_stats = Instant::now();
                        // zombie fallback: when the signaling WS is half-dead, events deliver nothing at all;
                        // only the send-failure streak is visible — exit and re-produce after 3 consecutive (≈6s).
                        if SIGNAL_FAIL_STREAK.load(std::sync::atomic::Ordering::Relaxed) >= SIGNAL_FAIL_MAX {
                            tracing::error!("signaling sends failed {} times in a row — zombie session, exiting to re-produce", SIGNAL_FAIL_MAX);
                            exit_code = 1;
                            break 'run;
                        }
                    }
                }
                Ok(None) => {
                    tracing::error!("frame stream closed (capturer exited?)");
                    exit_code = 1;
                    break 'run;
                }
                Err(_) => {
                    if capturer_process_alive(&cam.id) {
                        let status = camera_status
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        tracing::warn!(
                            source = %cam.id,
                            state = ?status.as_ref().map(|s| s.state),
                            reason = ?status.as_ref().and_then(|s| s.reason),
                            message = ?status.as_ref().and_then(|s| s.message.clone()),
                            "no frames for {NO_FRAME_TIMEOUT:?} but capturer process is alive — keeping session/producer (stop sending)"
                        );
                    } else {
                        tracing::error!("no frames for {NO_FRAME_TIMEOUT:?} — capturer stopped, exiting for restart");
                        exit_code = 1;
                        break 'run;
                    }
                }
            },
            // F3: transport B events (vision DC; hangs harmlessly when disabled, not disturbing video)
            vis = next_vision_event(&mut vision, &vision_frames) => match vis {
                VisionEvent::Signal(ev) => {
                    let keep = match vision.as_mut() {
                        Some(v) => handle_vision_signal(v, ev).await,
                        None => true,
                    };
                    if !keep {
                        tracing::warn!("vision forwarding degraded to disabled (video unaffected)");
                        vision = None;
                        vision_frames = None;
                    }
                }
                VisionEvent::Ice(Some(c)) => {
                    let Some(v) = vision.as_mut() else { continue };
                    let msg = SignalingMessage::RTCIceCandidate {
                        room_id: format!("stream-{}", stream.id),
                        target: None,
                        candidate: c.candidate,
                        sdp_mid: c.sdp_mid,
                        sdp_mline_index: c.sdp_mline_index,
                    };
                    if let Err(e) = v.signal.send(msg).await {
                        tracing::warn!("vision ICE candidate upstream send failed: {e}");
                    }
                }
                VisionEvent::Ice(None) => {
                    tracing::warn!("vision ICE channel closed — degrading to disabled");
                    vision = None;
                    vision_frames = None;
                }
                VisionEvent::Frame(Some(f)) => {
                    let meta = f.meta();
                    if !vision_meta_ok(meta) {
                        tracing::warn!(seq = meta.seq, "vision payload not in JSON format (publisher protocol violation), dropped");
                        continue;
                    }
                    let Some(text) = vision_payload_text(f.payload()) else {
                        tracing::warn!(seq = meta.seq, "vision payload not UTF-8, dropped");
                        continue;
                    };
                    let Some(v) = vision.as_mut() else { continue };
                    if v.dc.state() != RTCDataChannelState::Open {
                        continue; // DC not Open (negotiating) — skip silently, no log spam
                    }
                    if let Err(e) = v.dc.send_text(text).await {
                        tracing::warn!(seq = meta.seq, "vision DC send failed: {e}");
                    }
                }
                VisionEvent::Frame(None) => {
                    tracing::warn!("vision frame stream closed — degrading to disabled");
                    vision = None;
                    vision_frames = None;
                }
                VisionEvent::Deadline => {
                    tracing::warn!(
                        "no cockpit-side answer within {VISION_NEGOTIATE_TIMEOUT:?} — vision forwarding disabled (video unaffected)"
                    );
                    vision = None;
                    vision_frames = None;
                }
            },
        }
    }

    // F3: close transport B (signal + PC; independent of video transport A)
    if let Some(v) = vision {
        if let Err(e) = v.signal.close().await {
            tracing::warn!("vision signal close: {e}");
        }
        v.pc.close().await;
    }

    if let Err(e) = session.close().await {
        tracing::warn!("close: {e}");
    }
    tracing::info!("streamer stopped (exit={exit_code})");
    ExitCode::from(exit_code)
}

/// Report a bad-argument condition on stderr and exit with the conventional CLI code.
#[allow(clippy::print_stderr)]
fn fail_exit(msg: &str, code: i32) -> ! {
    eprintln!("{msg}");
    std::process::exit(code)
}

#[cfg(test)]
mod tests {
    use super::{
        build_encoder_status, first_frame_payload, gateway_url, upstream_unavailable,
        vision_meta_ok, vision_payload_text, vision_topic,
    };
    use mediaservo_link::{FrameMeta, FrameRef};

    #[test]
    fn first_frame_payload_strips_v1_extension() {
        let meta = FrameMeta {
            width: 4,
            height: 2,
            format: super::FORMAT_I420,
            version: 1,
            ..Default::default()
        };
        let raw = vec![0u8; 4 * 2 * 3 / 2];
        let ext = mediaservo_link::frame_v1::ext_for_packed_i420(4, 2, raw.len()).unwrap();
        let mut v1_raw = ext;
        v1_raw.extend_from_slice(&raw);
        assert_eq!(first_frame_payload(&FrameRef::new(meta, v1_raw)).unwrap(), raw.as_slice());
        let v0 = FrameRef::new(FrameMeta { version: 0, ..meta }, raw.clone());
        assert_eq!(first_frame_payload(&v0).unwrap(), raw.as_slice());
        let bad = FrameRef::new(FrameMeta { version: 1, ..meta }, vec![0u8; 10]);
        assert!(first_frame_payload(&bad).is_err());
    }

    #[test]
    fn upstream_unavailable_matches_gateway_5001_only() {
        // observed error string (verbatim from the test6 log)
        assert!(upstream_unavailable(
            "link: signal error: room join failed [5001]: gateway not connected to server",
        ));
        assert!(!upstream_unavailable("link: signal error: connect refused"));
        assert!(!upstream_unavailable("auth failed [4001]"));
    }

    #[test]
    fn gateway_url_defaults_to_local_gateway() {
        assert_eq!(gateway_url(None), "ws://127.0.0.1:17980/ws");
    }

    #[test]
    fn gateway_url_override_wins() {
        assert_eq!(gateway_url(Some("ws://127.0.0.1:18888/ws")), "ws://127.0.0.1:18888/ws");
    }

    #[test]
    fn vision_topic_mirrors_camera_id() {
        // bridge.rs B3 convention: vision/<camera-id> mirrors the camera id (single source for ROS bridge config)
        assert_eq!(vision_topic("cam0"), "vision/cam0");
        assert_eq!(vision_topic("front/raw"), "vision/front/raw");
    }

    #[test]
    fn vision_meta_ok_accepts_only_json_format() {
        let json = FrameMeta { format: FrameMeta::FORMAT_JSON, ..Default::default() };
        assert!(vision_meta_ok(&json), "a JSON payload must pass the gate");
        let i420 = FrameMeta { format: super::FORMAT_I420, ..Default::default() };
        assert!(!vision_meta_ok(&i420), "a pixel payload must not be forwarded as vision JSON");
    }

    #[test]
    fn vision_payload_text_is_transparent() {
        // D-H8 decision: transparent forwarding (streamer = pipe, HMI parses, no re-encode)
        let payload = br#"{"frame":{"seq":1,"ts_mono_ns":2},"objects":[]}"#;
        assert_eq!(
            vision_payload_text(payload),
            Some(r#"{"frame":{"seq":1,"ts_mono_ns":2},"objects":[]}"#)
        );
        assert_eq!(
            vision_payload_text(&[0xff, 0xfe]),
            None,
            "non-UTF-8 payload rejected (protocol violation)"
        );
    }

    #[test]
    fn encoder_status_wire_matches_web_contract() {
        // field names aligned verbatim with the sfu-client.ts msg.* consumption surface (the web-stream-stats break was precisely that nobody sent).
        let v = serde_json::to_value(build_encoder_status(
            "vehicle_test",
            "host-1",
            "h264",
            "software",
            Some("OpenH264".into()),
            30.0,
            1280,
            720,
            Some(3.1),
        ))
        .unwrap();
        assert_eq!(v["type"], "encoder_status");
        assert_eq!(v["room_id"], "vehicle_test");
        assert_eq!(v["codec"], "video/H264");
        assert_eq!(v["encoder_backend"], "software");
        assert_eq!(v["encoder_implementation"], "OpenH264");
        assert_eq!(v["frames_per_second"], 30.0);
        assert_eq!(v["frame_width"], 1280);
        assert_eq!(v["avg_encode_ms"], 3.1);
        let v2 = serde_json::to_value(build_encoder_status(
            "r", "p", "vp8", "auto", None, 0.0, 0, 0, None,
        ))
        .unwrap();
        assert!(v2.get("encoder_implementation").is_none() && v2.get("avg_encode_ms").is_none());
        assert_eq!(v2["codec"], "video/VP8");
    }
}
