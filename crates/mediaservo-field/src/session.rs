//! Field session facades: push (PushSession) / pull (PullSession).
//!
//! Contract §4: `PushSession` (capture → encode → push) / `PullSession` (subscribe → decode → frames out).
//! The push chain reuses the host SFU push sequence (CreateWebRtcTransport → answer negotiation →
//! Connect → Produce → WebRtcTrackSink frame injection) via the mediaservo-webrtc abstraction (C12).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mediaservo_common::protocol::{
    DtlsParameters, Fingerprint, IceCandidate, IceParameters, MediaKind, PeerRole,
    SignalingMessage, TransportDirection,
};
use mediaservo_link::{SignalClient, SignalEvent, SignalSession};
use mediaservo_media::pipeline::generator::{
    Anchor, BitmapFont, ColorStrategy, PatternMode, SquaresConfig, TextBurner, TimestampFormat,
    TimestampOverlay, VideoFrameGenerator,
};
use mediaservo_media::pipeline::sink::VideoSinkWants;
use mediaservo_media::pipeline::source::VideoSource;
use mediaservo_webrtc::rtp::{RTCRtpTransceiverDirection, RTCRtpTransceiverInit};
use mediaservo_webrtc::traits::PeerConnectionApi;
use mediaservo_webrtc::{
    RTCConfiguration, RTCIceServer, RTCIceTransportPolicy, RTCPeerConnection,
    RTCPeerConnectionFactory, RTCSdpType, RTCSessionDescription, TrackKind, TrackRef, TrackSender,
    WebRtcTrackSink,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::config::{PublishOptions, PullConfig, PushConfig};
use crate::error::FieldError;
use crate::sfu;

/// Session event stream (contract §4).
#[derive(Debug)]
#[non_exhaustive]
// N8-style allow: the payload variant dominates enum size; boxing = per-event allocation on the
// session pump hot path, not worth it (1.97 toolchain surfaced the lint, semantics unchanged).
#[allow(clippy::large_enum_variant)]
pub enum SessionEvent {
    /// Connected and joined the room.
    Connected,
    /// A signaling message was received (pass-through; upper layers use it for SFU/device discovery etc.).
    Message(SignalingMessage),
    /// Push session: the produce request was submitted (the server's `Produced` confirmation is not awaited here).
    TrackPublished { track: String },
    /// Pull session: subscribed successfully.
    TrackSubscribed { track: String },
    /// Connection lost.
    Disconnected { reason: String },
    /// Events were dropped by the SDK's internal event bus (overflow). The session is still alive;
    /// `dropped` = how many were lost. Callers decide whether to resync; the SDK never fakes a
    /// ``Closed` on overflow (pre-Y10 the bridge exited silently instead).
    Lagged { dropped: u64 },
    /// Error.
    Error(FieldError),
    /// Push session: publishing gate state changed (generation = demand generation).
    PublishingStateChanged { state: crate::gate::PublishingState, generation: u64 },
    /// Pull session: boundary frame metadata (first frame after subscribe/resume, or a backend-proven
    /// keyframe) with CLOCK_MONOTONIC microsecond timestamp. Per-frame timestamps live on `PullFrame.ts_us`.
    FrameMetadata { keyframe: bool, ts_us: i64 },
}

/// Session event receiver.
pub type SessionEvents = UnboundedReceiver<SessionEvent>;

/// Session event sender (internal).
pub(crate) type EventSender = UnboundedSender<SessionEvent>;

/// Push session (capture → encode → webrtc push).
pub struct PushSession {
    signal: SignalSession,
    /// Established PeerConnection (lazily initialized on the first track publish).
    pc: Option<RTCPeerConnection>,
    /// Published video sender (single video track in the current MVP).
    video_sender: Option<TrackSender>,
    /// Frame generator (PIT-81: must be owned and kept alive — Drop stops the thread; stop_video_frames stops explicitly).
    frame_generator: Option<VideoFrameGenerator>,
    events: EventSender,
    closed: Arc<AtomicBool>,
    /// Publish mode (declared before publish_video; immutable afterwards).
    publish_mode: mediaservo_common::protocol::PublishMode,
    /// Source-side publish gate (state machine + serialized frame submission).
    gate: crate::gate::PublishGate,
    /// Background PublishDemand pump task (aborted on close so SignalSession::close can finish).
    gate_pump: Option<tokio::task::JoinHandle<()>>,
}

/// Bridge the link event stream into the SDK's [`SessionEvent`] stream (shared by Push and Pull).
///
/// H6: a signaling `Error` with code != 0 escalates to `SessionEvent::Error` -- a plain Message
/// pass-through would be swallowed by the downstream wildcard arm (a 5001 upstream switch would
/// become invisible). `Connected` is dropped (connect already returned it); other signal events
/// are ignored via the non_exhaustive fallback.
fn spawn_event_bridge(
    mut signal_events: tokio::sync::broadcast::Receiver<SignalEvent>,
    events_tx: EventSender,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let ev = match signal_events.recv().await {
                Ok(ev) => ev,
                // B4/Y10: an overflow is not the end of the stream. Report the loss honestly and keep
                // bridging (the pre-B4 `while let Ok(ev)` exited here, so the event surface went
                // silent with no notice at all).
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    if events_tx.send(SessionEvent::Lagged { dropped: n }).is_err() {
                        break;
                    }
                    continue;
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            };
            let bridge = match ev {
                SignalEvent::Message(SignalingMessage::Error { code, message }) if code != 0 => {
                    SessionEvent::Error(FieldError::Link(mediaservo_link::LinkError::Signal(
                        format!("[{code}] {message}"),
                    )))
                }
                SignalEvent::Message(msg) => SessionEvent::Message(msg),
                SignalEvent::Disconnected { reason } => SessionEvent::Disconnected { reason },
                SignalEvent::Error(e) => {
                    SessionEvent::Error(FieldError::Link(mediaservo_link::LinkError::Signal(e)))
                }
                SignalEvent::Connected { .. } => continue,
                _ => continue,
            };
            if events_tx.send(bridge).is_err() {
                break;
            }
        }
    })
}
/// Build the signaling client: gateway mode uses LocalEnvelope; direct mode requires
/// exactly one of `jwt` / `identity_dir` (legacy psk removed in 0.2.0).
fn build_client(
    url: &str,
    room: &str,
    role: mediaservo_common::protocol::PeerRole,
    gateway_src: Option<&str>,
    jwt: Option<&str>,
    identity_dir: Option<&std::path::Path>,
) -> Result<SignalClient, FieldError> {
    if let Some(src) = gateway_src {
        return Ok(SignalClient::new_gateway(url, src, room, role));
    }
    if jwt.is_some() == identity_dir.is_some() {
        return Err(FieldError::InvalidState(
            "exactly one of jwt or identity_dir is required (legacy psk removed in 0.2.0)".into(),
        ));
    }
    let mut client = SignalClient::new(url, room, role);
    if let Some(token) = jwt {
        client = client.with_jwt(token.to_string());
    }
    if let Some(dir) = identity_dir {
        let ident = mediaservo_link::DeviceIdentity::load_from_instance_dir(dir)
            .map_err(FieldError::InvalidState)?
            .ok_or_else(|| FieldError::InvalidState(format!("identity.json missing in {}", dir.display())))?;
        client = client.with_device_identity(ident);
    }
    Ok(client)
}

impl PushSession {
    /// Connect signaling and join the room; media (transport/produce) is established on the first `publish_video`.
    pub async fn connect(cfg: PushConfig) -> Result<(Self, SessionEvents), FieldError> {
        let client = build_client(&cfg.url, &cfg.room, cfg.role.clone(), cfg.gateway_src.as_deref(), cfg.jwt.as_deref(), cfg.identity_dir.as_deref())?;
        let signal = client.connect().await.map_err(FieldError::Link)?;
        tracing::info!(room = %cfg.room, "PushSession connected to room");

        let (events_tx, events_rx) = tokio::sync::mpsc::unbounded_channel();
        spawn_event_bridge(signal.events(), events_tx.clone());
        let gate = crate::gate::PublishGate::new(
            mediaservo_common::protocol::PublishMode::Always,
            events_tx.clone(),
        );

        let session = Self {
            signal,
            pc: None,
            video_sender: None,
            frame_generator: None,
            events: events_tx,
            closed: Arc::new(AtomicBool::new(false)),
            publish_mode: mediaservo_common::protocol::PublishMode::Always,
            gate,
            gate_pump: None,
        };
        Ok((session, events_rx))
    }

    /// Select the publish mode; must be called before `publish_video` (afterwards returns InvalidState).
    pub fn set_publish_mode(
        &mut self,
        mode: mediaservo_common::protocol::PublishMode,
    ) -> Result<(), FieldError> {
        if self.closed.load(Ordering::Relaxed) {
            return Err(FieldError::Closed);
        }
        // Deterministic old-endpoint fallback: negotiated < v5 has no on-demand dialect.
        let effective = if self.signal.negotiated_protocol()
            < mediaservo_common::protocol::PROTOCOL_MIN_ON_DEMAND
            && mode == mediaservo_common::protocol::PublishMode::OnDemand
        {
            tracing::warn!(
                negotiated = self.signal.negotiated_protocol(),
                "on-demand not negotiated (<5); falling back to always publish mode"
            );
            mediaservo_common::protocol::PublishMode::Always
        } else {
            mode
        };
        self.gate.set_mode(effective)?;
        self.publish_mode = effective;
        Ok(())
    }

    /// Current publish mode.
    pub fn publish_mode(&self) -> mediaservo_common::protocol::PublishMode {
        self.publish_mode
    }

    /// Current gate publishing state.
    pub fn publishing_state(&self) -> crate::gate::PublishingState {
        self.gate.state()
    }

    /// Cloneable publish gate handle for frame submission and state observation.
    pub fn publish_gate(&self) -> crate::gate::PublishGate {
        self.gate.clone()
    }

    /// Publish one video: SFU transport setup + answer negotiation + produce + encoder config.
    /// MVP supports a single video track; returns the track id (identical to mediaservo-webrtc `add_track`'s track id).
    pub async fn publish_video(
        &mut self,
        cfg: &PushConfig,
        opts: &PublishOptions,
    ) -> Result<String, FieldError> {
        if self.closed.load(Ordering::Relaxed) {
            return Err(FieldError::Closed);
        }
        if self.pc.is_some() {
            return Err(FieldError::InvalidState(
                "MVP PushSession supports a single video — an active track already exists".into(),
            ));
        }
        // Deterministic old-endpoint fallback: negotiated < v5 means no on-demand dialect support.
        if self.signal.negotiated_protocol() < mediaservo_common::protocol::PROTOCOL_MIN_ON_DEMAND
            && self.publish_mode == mediaservo_common::protocol::PublishMode::OnDemand
        {
            tracing::warn!(
                negotiated = self.signal.negotiated_protocol(),
                "on-demand not negotiated (<5); falling back to always publish mode"
            );
            self.publish_mode = mediaservo_common::protocol::PublishMode::Always;
            let _ = self.gate.set_mode(self.publish_mode);
        }
        let gate_events = self.signal.events();

        // 1. Subscribe to signaling events first (before sending CreateWebRtcTransport — avoids the server
        // responding faster than subscribe and losing WebRtcTransportCreated; broadcast has no history replay)
        let mut transport_events = self.signal.events();

        // 2. CreateWebRtcTransport (Send)
        let create_transport = SignalingMessage::CreateWebRtcTransport {
            room_id: cfg.room.clone(),
            peer_id: peer_id(&cfg.role, cfg),
            direction: TransportDirection::Send,
        };
        self.signal.send(create_transport).await.map_err(FieldError::Link)?;

        // 3. Wait for WebRtcTransportCreated (other messages ignored/pass through)
        let (transport_id, ice_parameters, dtls_parameters, ice_candidates) =
            self.await_transport_created(&mut transport_events).await?;

        // 4. Establish the RTCPeerConnection (mediaservo-webrtc abstraction, C12)
        let rtc_config = RTCConfiguration {
            ice_servers: Vec::<RTCIceServer>::new(), // SFU: mediasoup ICE-Lite, no STUN needed
            ice_transport_type: RTCIceTransportPolicy::All,
        };
        let factory = RTCPeerConnectionFactory::new();
        let pc = factory
            .create_peer_connection(rtc_config)
            .await
            .map_err(|e| FieldError::WebRtc(format!("create peer connection: {e}")))?;

        // 5. Standard answerer negotiation: remote SDP → add_track → create_answer (P3 v2, C18)
        let sfu::CodecSpec { payload_type, name, clock_rate, fmtp } = sfu::codec_spec(&opts.codec);
        let remote_sdp = sfu::build_remote_sdp(
            &ice_parameters,
            &dtls_parameters,
            ice_candidates.as_ref(),
            payload_type,
            name,
            clock_rate,
            fmtp,
            sfu::RemoteDirection::ServerRecvonly,
        )
        .map_err(FieldError::WebRtc)?;
        let remote_desc = RTCSessionDescription::new(RTCSdpType::Offer, remote_sdp);
        pc.set_remote_description(&remote_desc)
            .await
            .map_err(|e| FieldError::WebRtc(format!("set remote description: {e}")))?;

        let track_id = pc
            .add_track("video", TrackKind::Video)
            .map_err(|e| FieldError::WebRtc(format!("add_track: {e}")))?;
        let track_ref = pc
            .get_track(&track_id)
            .ok_or_else(|| FieldError::WebRtc("track not found after add_track".into()))?;
        let sender = match track_ref {
            TrackRef::Sender(s) => s,
            _ => return Err(FieldError::WebRtc("expected sender track".into())),
        };

        // Encoder backend (soft/hardware) preference — set before negotiation (matches host: RTCRtpSender via get_senders)
        if let Some(backend) =
            mediaservo_webrtc::rtp::RTCVideoEncoderBackend::from_config(&opts.encoder_backend)
            && backend != mediaservo_webrtc::rtp::RTCVideoEncoderBackend::Auto
        {
            match pc.get_senders().iter().find(|s| s.track_id == track_id) {
                Some(rtp_sender) => {
                    if let Err(e) = rtp_sender.set_video_encoder_backend(backend) {
                        tracing::warn!("set_video_encoder_backend({backend:?}): {e}");
                    }
                }
                None => tracing::warn!("sender not found for backend config: {track_id}"),
            }
        }

        let answer = pc
            .create_answer(&mediaservo_webrtc::RTCAnswerOptions)
            .await
            .map_err(|e| FieldError::WebRtc(format!("create answer: {e}")))?;
        tracing::debug!("PushSession answer SDP:\n{}", answer.sdp);
        pc.set_local_description(&answer)
            .await
            .map_err(|e| FieldError::WebRtc(format!("set local description: {e}")))?;

        // Encoder bitrate range (after negotiation, before produce)
        let max_bps = u64::from(cfg.bitrate_kbps) * 1000;
        let min_bps = cfg.min_bitrate_kbps.map(|k| u64::from(k) * 1000);
        match pc.get_senders().iter().find(|s| s.track_id == track_id) {
            Some(rtp_sender) => {
                if let Err(e) = rtp_sender.set_encoding_bitrate(min_bps, Some(max_bps)) {
                    tracing::warn!("set_encoding_bitrate: {e}");
                }
                // Encoder fps cap (multi-stream P1: host.yaml fps → libwebrtc
                // max_framerate via SetParameters) — frame timestamps anchored per C17, independent of fps
                if let Err(e) = rtp_sender.set_encoding_framerate(Some(f64::from(cfg.framerate))) {
                    tracing::warn!("set_encoding_framerate: {e}");
                }
                // qos-framerate-priority (AD-6): default values do not call the setters — the balanced tier keeps the live
                // SetParameters call sequence untouched; only non-defaults are sent, Err warns and falls back (C15).
                if cfg.degradation != mediaservo_webrtc::rtp::RTCDegradationPreference::Balanced
                    && let Err(e) = rtp_sender.set_degradation_preference(cfg.degradation)
                {
                    tracing::warn!("set_degradation_preference({:?}): {e}", cfg.degradation);
                }
                if cfg.content_hint != mediaservo_webrtc::rtp::RTCRtpContentHint::None
                    && let Err(e) = rtp_sender.set_content_hint(cfg.content_hint)
                {
                    tracing::warn!("set_content_hint({:?}): {e}", cfg.content_hint);
                }
            }
            None => tracing::warn!("sender not found for bitrate config: {track_id}"),
        }

        // 6. ConnectWebRtcTransport (DTLS fingerprint via API, not parsed from SDP)
        let fp_hex = pc
            .local_dtls_fingerprint()
            .ok_or_else(|| FieldError::WebRtc("no DTLS fingerprint".into()))?;
        let connect = SignalingMessage::ConnectWebRtcTransport {
            room_id: cfg.room.clone(),
            peer_id: peer_id(&cfg.role, cfg),
            transport_id: transport_id.clone(),
            dtls_parameters: DtlsParameters {
                fingerprints: vec![Fingerprint { algorithm: "sha-256".to_string(), value: fp_hex }],
                role: "client".to_string(),
            },
        };
        self.signal.send(connect).await.map_err(FieldError::Link)?;

        // 7. Produce (rtp_parameters derived from the negotiation result, official P3 v2 path)
        let rtp_params = pc
            .get_sending_rtp_parameters("video")
            .map_err(|e| FieldError::WebRtc(format!("get_sending_rtp_parameters: {e}")))?;
        let produce = SignalingMessage::Produce {
            room_id: cfg.room.clone(),
            peer_id: peer_id(&cfg.role, cfg),
            transport_direction: TransportDirection::Send,
            kind: MediaKind::Video,
            rtp_parameters: sfu::build_produce_rtp_parameters_from_rtp(&rtp_params),
            // C1: bind by name to the send transport created by this session (when host child processes share a peer_id,
            // do not depend on the "most recently created" single slot — guards against boot-storm cross-talk)
            transport_id: Some(transport_id.clone()),
            // producer-label T3: publish label pass-through (None = legacy form)
            label: opts.label.clone(),
            publish_mode: match self.publish_mode {
                mediaservo_common::protocol::PublishMode::OnDemand => {
                    Some(mediaservo_common::protocol::PublishMode::OnDemand)
                }
                mediaservo_common::protocol::PublishMode::Always => None,
                _ => None,
            },
        };
        self.signal.send(produce).await.map_err(FieldError::Link)?;

        self.gate.attach(
            cfg.room.clone(),
            pc.clone(),
            sender.clone(),
            track_id.clone(),
            self.signal.sender(),
        );
        if self.publish_mode == mediaservo_common::protocol::PublishMode::OnDemand {
            self.gate_pump = Some(self.gate.spawn_pump(gate_events));
        }
        self.pc = Some(pc);
        self.video_sender = Some(sender);
        let _ = self.events.send(SessionEvent::TrackPublished { track: track_id.clone() });
        tracing::info!(track = %track_id, "PushSession video published (codec={})", opts.codec);
        Ok(track_id)
    }

    /// Consume signaling until `WebRtcTransportCreated` (delegates to the free function).
    async fn await_transport_created(
        &self,
        events: &mut tokio::sync::broadcast::Receiver<SignalEvent>,
    ) -> Result<(String, IceParameters, DtlsParameters, Option<Vec<IceCandidate>>), FieldError>
    {
        await_transport_created_msg(events).await
    }

    /// Read-only signaling session handle (periodic control message reporting like EncoderStatus -- room broadcast is relayed by the server; failure handling belongs to the caller C15/C16).
    pub fn signal(&self) -> &SignalSession {
        &self.signal
    }

    /// Get the underlying PeerConnection (escape hatch; None means nothing published yet).
    pub fn peer_connection(&self) -> Option<&RTCPeerConnection> {
        self.pc.as_ref()
    }

    /// Get the TrackSender of the published video track (for external frame sources to inject frames directly, e.g. a FrameBus
    /// subscription; None before publish_video). C2 host-streamer consumption: writing frames goes through
    /// `write_raw_i420_with_ts` (timestamp from frame metadata, C17).
    pub fn video_sender(&self) -> Option<TrackSender> {
        self.video_sender.clone()
    }

    /// Start video frame generation (Squares color bars + timestamp watermark) → WebRtcTrackSink → TrackSender.
    /// Mirrors the host B5 chain (C17: anchored monotonic timestamps + absolute-timeline frame loop built into the generator).
    /// Requires `publish_video` first; repeated calls return InvalidState.
    pub fn start_video_frames(&mut self, cfg: &PushConfig) -> Result<(), FieldError> {
        if self.closed.load(Ordering::Relaxed) {
            return Err(FieldError::Closed);
        }
        if self.publish_mode == mediaservo_common::protocol::PublishMode::OnDemand {
            return Err(FieldError::InvalidState(
                "start_video_frames is not supported in OnDemand mode; submit frames via PublishGate::submit_video_i420 or use Always"
                    .into(),
            ));
        }
        if self.frame_generator.is_some() {
            return Err(FieldError::InvalidState("frames already running".into()));
        }
        let sender = self.video_sender.clone().ok_or_else(|| {
            FieldError::InvalidState("publish_video first (no video track)".into())
        })?;

        let fps = cfg.framerate.max(1);
        let (width, height) = (cfg.width, cfg.height);

        // Timestamp watermark (matches host: TopLeft + DateTime+FrameCount)
        let burner = TextBurner::new(BitmapFont::new(), false, Anchor::TopLeft);
        let overlay = TimestampOverlay::new(burner, TimestampFormat::Combined);
        let squares = SquaresConfig {
            count: 40,
            min_size: 20,
            max_size: 300,
            motion_speed: 10,
            color_strategy: ColorStrategy::default(),
        };

        let generator = VideoFrameGenerator::new();
        let sink = WebRtcTrackSink::new(sender)
            .map_err(|e| FieldError::WebRtc(format!("WebRtcTrackSink: {e}")))?;
        generator.add_or_update_sink(Box::new(sink), VideoSinkWants::default());
        generator.start(fps, PatternMode::Squares(squares), Some(overlay), width, height);

        // PIT-81: the generator must be owned and kept alive (Drop stops the thread)
        self.frame_generator = Some(generator);
        tracing::info!("PushSession frames started {width}x{height}@{fps}fps");
        Ok(())
    }

    /// Stop frame generation (idempotent; repeated calls have no effect).
    pub fn stop_video_frames(&mut self) {
        if let Some(g) = self.frame_generator.take() {
            g.stop();
            tracing::info!("PushSession frames stopped");
        }
    }

    /// Close the session: abort the gate pump, drop its sender handle, close signaling.
    pub async fn close(mut self) -> Result<(), FieldError> {
        self.closed.store(true, Ordering::Relaxed);
        if let Some(handle) = self.gate_pump.take() {
            handle.abort();
            let _ = handle.await;
        }
        self.gate.shutdown();
        self.signal.close().await.map_err(FieldError::Link)
    }
}

impl std::fmt::Debug for PushSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PushSession")
            .field("signal", &self.signal)
            .field("pc", &self.pc)
            .field("video_sender", &self.video_sender)
            .field("frames_running", &self.frame_generator.is_some())
            .field("closed", &self.closed)
            .finish()
    }
}

/// Pull session (subscribe → decode → frames out).
pub struct PullSession {
    signal: SignalSession,
    /// Established PeerConnection (lazily initialized at subscribe).
    pc: Option<RTCPeerConnection>,
    events: EventSender,
    closed: Arc<AtomicBool>,
    /// Unique internal peer identity `{role_base}-{pid}-{session_seq}` (not a public PullConfig field).
    peer_id: String,
    /// Consumer id returned by Consumed (used for v5 CloseConsumer).
    consumer_id: Option<String>,
    /// Remote receiver track id (captured in on_track) for W3C inbound stats queries.
    receiver_track_id: Arc<std::sync::Mutex<Option<String>>>,
}

/// Decoded frame output by the pull session (I420 planar: Y + U + V).
#[derive(Debug)]
pub struct PullFrame {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// I420 pixel data, tight stride (same layout as `mediaservo-client`'s VideoFrame).
    pub data: Vec<u8>,
    /// Monotonic-clock microsecond timestamp (C17 semantics).
    pub ts_us: i64,
}

impl PullSession {
    /// Connect signaling and join the room (consume/decode chain).
    pub async fn connect(cfg: PullConfig) -> Result<(Self, SessionEvents), FieldError> {
        let client = build_client(&cfg.url, &cfg.room, cfg.role.clone(), None, cfg.jwt.as_deref(), cfg.identity_dir.as_deref())?;
        let signal = client.connect().await.map_err(FieldError::Link)?;
        tracing::info!(room = %cfg.room, "PullSession connected to room");

        let (events_tx, events_rx) = tokio::sync::mpsc::unbounded_channel();
        spawn_event_bridge(signal.events(), events_tx.clone());
        let peer_id = format!(
            "{}-{}-{}",
            role_base(&cfg.role),
            std::process::id(),
            PULL_SESSION_SEQ.fetch_add(1, Ordering::Relaxed)
        );

        let session = Self {
            signal,
            pc: None,
            events: events_tx,
            closed: Arc::new(AtomicBool::new(false)),
            peer_id,
            consumer_id: None,
            receiver_track_id: Arc::new(std::sync::Mutex::new(None)),
        };
        Ok((session, events_rx))
    }

    /// Internal unique peer id for this pull session (`{role_base}-{pid}-{session_seq}`).
    pub fn peer_id(&self) -> &str {
        &self.peer_id
    }

    /// Server consumer id after a successful subscribe.
    pub fn consumer_id(&self) -> Option<&str> {
        self.consumer_id.as_deref()
    }

    /// Subscribe to one producer video stream: Recv transport → standard answerer negotiation →
    /// Connect → Consume → Consumed → on_track frame reception.
    ///
    /// Returns the decoded frame stream receiver (`recv()` for I420 frames; latest semantics guaranteed by channel capacity).
    pub async fn subscribe(
        &mut self,
        cfg: &PullConfig,
        producer_id: &str,
    ) -> Result<tokio::sync::mpsc::Receiver<PullFrame>, FieldError> {
        if self.closed.load(Ordering::Relaxed) {
            return Err(FieldError::Closed);
        }
        if self.pc.is_some() {
            return Err(FieldError::InvalidState(
                "MVP PullSession supports a single subscription — an active subscription already exists".into(),
            ));
        }

        // 1. Subscribe to signaling events first (guard against broadcast races, same as PushSession)
        let mut transport_events = self.signal.events();

        // 2. CreateWebRtcTransport (Recv)
        self.signal
            .send(SignalingMessage::CreateWebRtcTransport {
                room_id: cfg.room.clone(),
                peer_id: self.peer_id.clone(),
                direction: TransportDirection::Recv,
            })
            .await
            .map_err(FieldError::Link)?;

        tracing::info!("PullSession CreateWebRtcTransport(Recv) sent, waiting transport");
        // 3. Wait for WebRtcTransportCreated (free function shared by Push/Pull)
        let (transport_id, ice_parameters, dtls_parameters, ice_candidates) =
            await_transport_created_msg(&mut transport_events).await?;
        tracing::info!("PullSession transport created: {transport_id}");

        // 4. Establish the RTCPeerConnection (mediaservo-webrtc abstraction, C12)
        let rtc_config = RTCConfiguration {
            ice_servers: Vec::<RTCIceServer>::new(),
            ice_transport_type: RTCIceTransportPolicy::All,
        };
        let factory = RTCPeerConnectionFactory::new();
        let pc = factory
            .create_peer_connection(rtc_config)
            .await
            .map_err(|e| FieldError::WebRtc(format!("create peer connection: {e}")))?;

        // Diagnostics: ICE/PC connection state
        {
            let pc_dbg = pc.clone();
            pc.on_ice_connection_state_change(move |s| {
                tracing::info!("PullSession ICE state: {:?}", s);
            });
            let _ = pc_dbg;
            let pc_dbg2 = pc.clone();
            pc.on_peer_connection_state_change(move |s| {
                tracing::info!("PullSession PC state: {:?}", s);
            });
            let _ = pc_dbg2;
        }

        // Frame reception: on_track must be registered before set_remote_description!
        // (remote sendonly m-line → libwebrtc fires on_track during setRemoteDescription;
        //   late registration loses the first track)
        let (frame_tx, frame_rx) = tokio::sync::mpsc::channel::<PullFrame>(3);
        // B1: one overwrite cell + relay per pull session (the same weak promise as the client:
        // the newest frame is always delivered; a paused app may first see up to 3 stale frames).
        let frame_cell: std::sync::Arc<std::sync::Mutex<Option<PullFrame>>> =
            std::sync::Arc::new(std::sync::Mutex::new(None));
        // chesterton: this relay loop is deliberately duplicated from the client crate. field may
        // not depend on client (client forbids the reverse dependency, so no shared helper can live
        // on either side); keep the two copies in sync instead of extracting one.
        let frame_notify = std::sync::Arc::new(tokio::sync::Notify::new());
        let events_for_sink = self.events.clone();
        {
            let cell = std::sync::Arc::clone(&frame_cell);
            let notify = std::sync::Arc::clone(&frame_notify);
            let tx = frame_tx.clone();
            tokio::spawn(async move {
                // `tx.closed()` is a wakeable future; an `is_closed()` bool would never wake us.
                loop {
                    tokio::select! {
                        biased;
                        _ = tx.closed() => break,
                        _ = notify.notified() => {}
                    }
                    let frame = cell.lock().unwrap_or_else(|e| e.into_inner()).take();
                    if let Some(f) = frame
                        && tx.send(f).await.is_err()
                    {
                        break;
                    }
                }
            });
        }
        let receiver_track_id_for_cb = Arc::clone(&self.receiver_track_id);
        pc.on_track(move |receiver| {
            tracing::info!(
                "PullSession on_track: kind={:?} id={}",
                receiver.kind,
                receiver.track_id
            );
            *receiver_track_id_for_cb.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(receiver.track_id.clone());
            if let TrackRef::Receiver(r) = receiver.track {
                tracing::info!("PullSession attaching FrameSink to receiver {}", r.id);
                r.set_frame_sink(Box::new(PullFrameSink {
                    cell: std::sync::Arc::clone(&frame_cell),
                    notify: std::sync::Arc::clone(&frame_notify),
                    events: events_for_sink.clone(),
                    first_frame_sent: AtomicBool::new(false),
                }));
            }
        });

        // 5. Consume first (take the consumer's ssrc — it must be injected into the remote SDP, otherwise libwebrtc
        // demux does not recognize the ssrc and drops RTP). Consumed may return right after transport creation.
        self.signal
            .send(SignalingMessage::Consume {
                room_id: cfg.room.clone(),
                peer_id: self.peer_id.clone(),
                producer_id: producer_id.to_string(),
                rtp_capabilities: serde_json::json!({
                    // Keep the minimal codec verified by e2e_sfu D2 (adding fields triggers a mediasoup
                    // RtpCodecCapability deserialization failure: missing field kind)
                    "codecs": [{"mimeType": "video/VP8", "clockRate": 90000, "kind": "video"}],
                    // headerExtensions aligned with the producer-negotiated extmap (mid/transport-cc/abs-capture-time)
                    "headerExtensions": [
                        {"uri": "urn:ietf:params:rtp-hdrext:sdes:mid", "preferredId": 1, "kind": "video", "preferredEncrypt": false, "direction": "sendrecv"},
                        {"uri": "http://www.ietf.org/id/draft-holmer-rmcat-transport-wide-cc-extensions-01", "preferredId": 3, "kind": "video", "preferredEncrypt": false, "direction": "sendrecv"},
                        {"uri": "http://www.webrtc.org/experiments/rtp-hdrext/abs-capture-time", "preferredId": 5, "kind": "video", "preferredEncrypt": false, "direction": "sendrecv"},
                    ],
                }),
                // C1: bind by name to the recv transport created by this session (when multiple connections share a peer_id,
                // do not depend on the "most recently created" single slot — guards against a consumer attaching to the wrong transport and a black screen)
                transport_id: Some(transport_id.clone()),
            })
            .await
            .map_err(FieldError::Link)?;
        let (consumer_id, consumer_rtp) = self.await_consumed(&mut transport_events).await?;
        self.consumer_id = Some(consumer_id);

        // 6. Build the remote SDP containing the consumer ssrc (a=ssrc declares the received stream)
        let codec = sfu::codec_spec("vp8");
        let remote_sdp = sfu::build_remote_sdp(
            &ice_parameters,
            &dtls_parameters,
            ice_candidates.as_ref(),
            codec.payload_type,
            codec.name,
            codec.clock_rate,
            codec.fmtp,
            sfu::RemoteDirection::ServerSendonly,
        )
        .map_err(FieldError::WebRtc)?;
        // Inject a=ssrc (the consumer's encodings[0].ssrc)
        let remote_sdp = sfu::inject_remote_ssrc(&remote_sdp, &consumer_rtp);
        tracing::debug!("PullSession remote SDP (after ssrc inject):\n{remote_sdp}");
        // W3C-recommended order: add_transceiver first (pre-build the recv transceiver) → set_remote_description
        // (the remote sendonly m-line matches the existing transceiver — otherwise libwebrtc auto-creates
        //   a second transceiver and the receiver ends up with incomplete params, codecs=0)
        pc.add_transceiver(
            TrackKind::Video,
            RTCRtpTransceiverInit {
                direction: RTCRtpTransceiverDirection::Recvonly,
                ..Default::default()
            },
        )
        .map_err(|e| FieldError::WebRtc(format!("add_transceiver: {e}")))?;

        let remote_desc = RTCSessionDescription::new(RTCSdpType::Offer, remote_sdp);
        pc.set_remote_description(&remote_desc)
            .await
            .map_err(|e| FieldError::WebRtc(format!("set remote description: {e}")))?;

        let answer = pc
            .create_answer(&mediaservo_webrtc::RTCAnswerOptions)
            .await
            .map_err(|e| FieldError::WebRtc(format!("create answer: {e}")))?;
        tracing::debug!("PullSession answer SDP:\n{}", answer.sdp);
        pc.set_local_description(&answer)
            .await
            .map_err(|e| FieldError::WebRtc(format!("set local description: {e}")))?;

        // 6. ConnectWebRtcTransport（DTLS fingerprint）
        let fp_hex = pc
            .local_dtls_fingerprint()
            .ok_or_else(|| FieldError::WebRtc("no DTLS fingerprint".into()))?;
        self.signal
            .send(SignalingMessage::ConnectWebRtcTransport {
                room_id: cfg.room.clone(),
                peer_id: self.peer_id.clone(),
                transport_id: transport_id.clone(),
                dtls_parameters: DtlsParameters {
                    fingerprints: vec![Fingerprint {
                        algorithm: "sha-256".to_string(),
                        value: fp_hex,
                    }],
                    role: "client".to_string(),
                },
            })
            .await
            .map_err(FieldError::Link)?;

        let pc_state = pc.connection_state();
        let ice_state = pc.ice_connection_state();
        self.pc = Some(pc);
        let _ = self.events.send(SessionEvent::TrackSubscribed { track: producer_id.to_string() });
        tracing::info!(
            "PullSession subscribed to producer {producer_id} (pc={pc_state:?} ice={ice_state:?})"
        );
        Ok(frame_rx)
    }

    /// Consume signaling until the `Consumed` ack; returns (consumer_id, rtp_parameters incl. ssrc).
    async fn await_consumed(
        &self,
        events: &mut tokio::sync::broadcast::Receiver<SignalEvent>,
    ) -> Result<(String, serde_json::Value), FieldError> {
        loop {
            match events.recv().await {
                Ok(SignalEvent::Message(SignalingMessage::Consumed {
                    producer_id,
                    consumer_id,
                    rtp_parameters,
                    ..
                })) => {
                    tracing::info!(
                        "PullSession consumer {consumer_id} created for {producer_id} rtp={rtp_parameters}"
                    );
                    return Ok((consumer_id, rtp_parameters));
                }
                // transport_connected is the Connect ack (not a real error)
                Ok(SignalEvent::Message(SignalingMessage::Error { code: 0, message }))
                    if message == "transport_connected" => {}
                Ok(SignalEvent::Message(SignalingMessage::Error { code, message })) => {
                    return Err(FieldError::WebRtc(format!("SFU error [{code}]: {message}")));
                }
                Ok(SignalEvent::Disconnected { reason }) => {
                    return Err(FieldError::InvalidState(format!(
                        "signal disconnected during consume: {reason}"
                    )));
                }
                Ok(_) => {} // Other messages ignored (NewProducer/TransportCreated etc.)
                Err(_) => {
                    return Err(FieldError::InvalidState(
                        "signal event stream closed during consume".into(),
                    ));
                }
            }
        }
    }

    /// Get the underlying PeerConnection (escape hatch).
    pub fn peer_connection(&self) -> Option<&RTCPeerConnection> {
        self.pc.as_ref()
    }

    /// W3C inbound-rtp stats for this pull session's receiver (empty before subscription/stats).
    pub fn receiver_stats(&self) -> Vec<mediaservo_webrtc::stats::RTCStats> {
        let Some(pc) = self.pc.as_ref() else {
            return Vec::new();
        };
        let track_id = self.receiver_track_id.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match track_id {
            Some(id) => pc.receiver_get_stats(&id),
            None => Vec::new(),
        }
    }

    /// Close the session: v5 sends CloseConsumer before closing signaling (best effort).
    pub async fn close(self) -> Result<(), FieldError> {
        self.closed.store(true, Ordering::Relaxed);
        if self.signal.negotiated_protocol() >= mediaservo_common::protocol::PROTOCOL_MIN_ON_DEMAND
            && let Some(consumer_id) = self.consumer_id.clone()
        {
            let msg = SignalingMessage::CloseConsumer {
                room_id: self.signal.room_id().to_string(),
                consumer_id,
            };
            if let Err(e) = self.signal.send(msg).await {
                tracing::warn!("CloseConsumer send failed: {e}");
            } else {
                // Give the writer task a short window to flush CloseConsumer before closing the WS.
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        }
        self.signal.close().await.map_err(FieldError::Link)
    }
}

/// B1: the pull sink writes the newest frame into the overwrite cell (never awaits -- the sink
/// runs on a media thread) and wakes the session's relay task.
struct PullFrameSink {
    cell: std::sync::Arc<std::sync::Mutex<Option<PullFrame>>>,
    notify: std::sync::Arc<tokio::sync::Notify>,
    events: EventSender,
    first_frame_sent: AtomicBool,
}

impl mediaservo_webrtc::track::FrameSink for PullFrameSink {
    fn on_frame(&self, data: &[u8], width: u32, height: u32) {
        self.on_frame_meta(data, width, height, mediaservo_common::time::monotonic_us(), false);
    }

    fn on_frame_meta(&self, data: &[u8], width: u32, height: u32, ts_us: i64, keyframe: bool) {
        let first = !self.first_frame_sent.swap(true, Ordering::Relaxed);
        {
            let mut slot = self.cell.lock().unwrap_or_else(|e| e.into_inner());
            *slot = Some(PullFrame { width, height, data: data.to_vec(), ts_us });
        }
        if first || keyframe {
            let _ = self.events.send(SessionEvent::FrameMetadata { keyframe, ts_us });
        }
        self.notify.notify_one();
    }
}

/// Convenience conversion from deck/link errors into FieldError (for later slices)./// Consume signaling until `WebRtcTransportCreated` (shared by Push/Pull).
/// `events` must be subscribed before the request is sent (broadcast has no history replay; subscribe first to avoid loss).
async fn await_transport_created_msg(
    events: &mut tokio::sync::broadcast::Receiver<SignalEvent>,
) -> Result<(String, IceParameters, DtlsParameters, Option<Vec<IceCandidate>>), FieldError> {
    loop {
        match events.recv().await {
            Ok(SignalEvent::Message(SignalingMessage::WebRtcTransportCreated {
                transport_id,
                ice_parameters,
                dtls_parameters,
                ice_candidates,
                ..
            })) => {
                return Ok((transport_id, ice_parameters, dtls_parameters, ice_candidates));
            }
            // transport_connected is the ack of ConnectWebRtcTransport (not a real error, server convention)
            Ok(SignalEvent::Message(SignalingMessage::Error { code: _, message }))
                if message == "transport_connected" => {}
            Ok(SignalEvent::Message(SignalingMessage::Error { code, message })) => {
                return Err(FieldError::WebRtc(format!("SFU error [{code}]: {message}")));
            }
            Ok(SignalEvent::Disconnected { reason }) => {
                return Err(FieldError::InvalidState(format!(
                    "signal disconnected during transport create: {reason}"
                )));
            }
            Ok(SignalEvent::Connected { .. }) => {}
            Ok(_) => {} // Other messages ignored (NewProducer/RoomLeave etc., same class as PIT-59/65)
            Err(_) => {
                return Err(FieldError::InvalidState(
                    "signal event stream closed during transport create".into(),
                ));
            }
        }
    }
}

/// Process-wide monotonic sequence for PullSession unique peer identities.
static PULL_SESSION_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn role_base(role: &PeerRole) -> &'static str {
    match role {
        PeerRole::Host => "host",
        PeerRole::Remote => "remote",
        PeerRole::Consumer => "consumer",
    }
}

fn peer_id(role: &PeerRole, cfg: &PushConfig) -> String {
    let base = match role {
        PeerRole::Host => "host",
        PeerRole::Remote => "remote",
        PeerRole::Consumer => "consumer",
    };
    match &cfg.peer_suffix {
        Some(s) => format!("{base}-{s}"),
        None => base.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// G5/H6: the shared bridge escalates code!=0 signaling errors and passes code-0 acks through.
    #[tokio::test]
    async fn bridge_escalates_signal_errors_and_passes_messages() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (ev_tx, ev_rx) = tokio::sync::broadcast::channel(8);
        let handle = spawn_event_bridge(ev_rx, tx);

        ev_tx
            .send(SignalEvent::Message(SignalingMessage::Error {
                code: 5001,
                message: "room closed".into(),
            }))
            .expect("send 5001");
        match rx.recv().await.expect("event") {
            SessionEvent::Error(FieldError::Link(_)) => {}
            other => panic!("5001 must escalate to SessionEvent::Error, got {other:?}"),
        }

        ev_tx
            .send(SignalEvent::Message(SignalingMessage::Error {
                code: 0,
                message: "transport_connected".into(),
            }))
            .expect("send ack");
        match rx.recv().await.expect("event") {
            SessionEvent::Message(SignalingMessage::Error { code, .. }) => assert_eq!(code, 0),
            other => panic!("code-0 errors must pass through as Message, got {other:?}"),
        }

        drop(ev_tx);
        handle.await.expect("the bridge exits when the link stream closes");
    }

    /// B4/Y10: an overflow reports a `Lagged` event and the bridge keeps bridging afterwards.
    #[tokio::test]
    async fn bridge_reports_lagged_and_keeps_bridging() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        // Capacity 1 + two sends before the bridge polls => the receiver lags by one.
        let (ev_tx, ev_rx) = tokio::sync::broadcast::channel(1);
        ev_tx.send(SignalEvent::Disconnected { reason: "stale-a".into() }).expect("send a");
        ev_tx.send(SignalEvent::Disconnected { reason: "stale-b".into() }).expect("send b");
        let handle = spawn_event_bridge(ev_rx, tx);

        match rx.recv().await.expect("an event") {
            SessionEvent::Lagged { dropped } => assert!(dropped >= 1, "dropped={dropped}"),
            other => panic!("an overflow must surface as Lagged, got {other:?}"),
        }

        ev_tx
            .send(SignalEvent::Message(SignalingMessage::Error {
                code: 0,
                message: "transport_connected".into(),
            }))
            .expect("send c");
        // The ring still holds the one event that survived the overflow; drain until the fresh
        // message arrives -- the exact point is that the bridge is *still running* afterwards.
        let mut saw_message = false;
        for _ in 0..4 {
            match rx.recv().await.expect("an event") {
                SessionEvent::Message(SignalingMessage::Error { code, .. }) => {
                    assert_eq!(code, 0);
                    saw_message = true;
                    break;
                }
                _ => continue,
            }
        }
        assert!(saw_message, "the bridge must keep working after Lagged");

        drop(ev_tx);
        handle.await.expect("the bridge exits when the link stream closes");
    }
}
