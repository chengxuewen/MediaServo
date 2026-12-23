# SDK Interface Contract (link / field / client / deck)

> **Status**: link/deck/field implemented (client design finalized) | **Date**: 2026-08-14 (updated 2026-08-17)
> **Related**: D233 (API shape = single-layer session style), D222-D232 (four-SDK architecture), 04-sdk-layers.md, the api-interface-design skill
> **Boundary**: this document is the four SDKs' **public Rust interface contract** + C ABI binding forms. Internal negotiation follows the standard mediasoup offer/answer (C18, against PIT-65).
> **Truth sources**: C/C++ interfaces live in the hand-written headers
> `bindings/c/*/include/mediaservo/*.h` (+ the `reference/sdk-cxx` manuals); the artifact
> link/load ABI lives in `25-abi-baseline.md`; the delivery tree, legs and artifact names live
> in `docs/reference/sdk-layout.md`. This volume owns the Rust public interface only.

---

## 0. Settled Decisions (contract basis)

| Decision | Content | Source |
|----------|---------|--------|
| **API shape** | Single-layer session style (`PushSession`/`PullSession`); no fine-grained mediasoup objects exposed; advanced needs go through rich Options; low-level control goes through the mediaservo-webrtc escape hatch | D233 |
| **Event model** | Rust = enum + channel/Stream; C/C++ = callback function pointers | D234 |
| **IDs** | Plain `String` today; wrapper/branded types were a sketch and are **not** part of the contract (future work) | D234 note |
| **Error model** | One thiserror enum per SDK; `#[non_exhaustive]` **except** the three enums backing the C wire mapping (`ClientError`/`ConnectionState`/`RTCDataChannelState`), which stay exhaustive so bindings/c keeps its compile-time classification guard | D234 + Y2 |
| **Options style** | Plain struct + `Default` (`..Default::default()`), no builder | D234 |
| **Frame injection** | `write_raw_i420_with_ts` kept as the injection point; deck source objects produce frames to feed it | D234 |
| **async** | The Rust core is fully async (tokio), returning `Result<T, XxxError>` | D234 |

## 1. Unified Calling Conventions

| Convention | Rule |
|------------|------|
| async | All I/O/negotiation methods are `async fn`; local state flips (pause/resume) are sync |
| Errors | `Result<T, XxxError>`; libraries use thiserror; Rust enums are `#[non_exhaustive]` except the three C-wire mapping enums (see §8) |
| Parameters | `&str` over `String`; `&[T]` over `Vec<T>`; IDs are plain strings today |
| Options | Plain struct + `Default`; optional fields are `Option<T>` |
| Events | Rust returns `UnboundedReceiver<Event>` (or a `Stream`); C/C++ register callbacks |
| Ownership | Rust shares internally via `Arc`; sessions/sources are owned objects; C++ uses RAII handles |
| Compatibility | **Additive-only**: new variants append to the enum tail, new fields are `Option<T>`, new methods get default impls; changing/deleting existing signatures is forbidden |

## 2. Shared Types (mediaservo-common / conventions)

> ✅ `SignalingMessage`/`PeerRole`/`RoomId` etc. are already implemented in mediaservo-common; the link SignalClient reuses them.

```rust
// IDs: plain `String` today. The old branded-ID sketch below was never implemented and is
// NOT part of the contract (future work only -- see D234 note).

// Frames (reusing mediaservo-media)
pub struct FrameRef;                 // I420/NV12/RGBA + width/height + timestamps (monotonic/epoch dual clocks)
pub type FrameStream = UnboundedReceiver<FrameRef>;

// Auth (reusing common auth)
#[non_exhaustive]
pub enum AuthCredential { Psk(PskCredential), Jwt(JwtCredential) }

// Signaling messages (reusing common protocol.rs's SignalingMessage, serde tag=type)
```

---

## 3. link — Connection Surface

> **The device-side IPC special topic** (FrameBus bus / Registry registration / ACL permissions / capability tokens) **is implemented** (iceoryx2), see [21-link-ipc.md](21-link-ipc.md). This section covers link's signaling toward the server (SignalClient) and shared types.

```rust
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LinkError {
    #[error("attach failed: {0}")]          Attach(String),
    #[error("acl denied: {topic}")]         AclDenied { topic: String },   // D237
    #[error("topic has publisher: {topic}")] TopicConflict { topic: String }, // D239
    #[error("token invalid: {0}")]          Token(String),                  // D238
    #[error("registry error: {0}")]         Registry(String),
    #[error("bus error: {0}")]              Bus(String),
    #[error("closed")]                      Closed,
}

// ── Signaling client (WS, reusing common SignalingMessage) ────────────────
// ✅ Implemented (D244, 2026-08-17): SignalClient/SignalSession + mock WS tests
pub struct SignalClient;
impl SignalClient {
    // Implementation: new(url, psk, room_id, role) + connect(&self) (PSK auth + built-in RoomJoin)
    pub fn new(url: &str, psk: &str, room_id: &str, role: PeerRole) -> SignalClient;
    pub async fn connect(&self) -> Result<SignalSession, LinkError>;
}

pub struct SignalSession;                       // Arc internally
impl SignalSession {
    pub fn events(&self) -> broadcast::Receiver<SignalEvent>; // Implemented as a tokio broadcast
    pub async fn send(&self, msg: SignalingMessage) -> Result<(), LinkError>;
    // request() req/resp not yet implemented (Phase 2; signaling has no request/response pairs)
    pub fn room_id(&self) -> &str;
    pub async fn close(&self);                                   // Implementation: close() forwards on the channel
}

#[non_exhaustive]
pub enum SignalEvent {
    Connected { room_id: RoomId },
    Message(SignalingMessage),
    Disconnected { reason: DisconnectReason },
    Error(LinkError),
}

// ── Frame bus (cross-process SHM, iceoryx2, D242/D239/D235) ────────────────
// buffer_size=1 + enable_safe_overflow → latest-frame; max_publishers(1) → single publisher
pub struct FrameBus;
impl FrameBus {
    pub fn attach(endpoint: &str, token: &CapabilityToken, vk: &Ed25519VerifyingKey)
        -> Result<FrameBus, LinkError>;                       // verify→load ACL→register
    pub fn publish(&self, topic: &FrameTopic, payload: &[u8], meta: &FrameMeta)
        -> Result<(), LinkError>;                              // ACL+single publisher→send
    pub fn subscribe(&self, topic: &FrameTopic) -> Result<FrameStream, LinkError>;
    pub fn close(self) -> Result<(), LinkError>;
}
pub struct FrameTopic(String);
pub struct FrameMeta { seq, width, height, format, version, is_keyframe, ts_mono_ns, ts_epoch_ns } // fixed-length LE, D243

// ── Node registration/discovery (iceoryx2 built-in liveness, no daemon) ───
pub struct Registry;
impl Registry {
    pub fn register(info: &NodeInfo) -> Result<(), LinkError>;
    pub fn discover_topics(prefix: &str) -> Result<Vec<TopicInfo>, LinkError>;
    pub fn discover_nodes(role: Role) -> Result<Vec<NodeInfo>, LinkError>;
    pub fn topic_publisher(topic: &FrameTopic) -> Result<Option<NodeId>, LinkError>;
}

// ── DataChannel (Phase 2, webrtc-rs) ─────────────────────
// pub struct ControlChannel;  // finalized in Phase 2
```

---

## 4. field — Composed SDK (session facade, the only public layer)

> ✅ Implemented: `PushSession` establishes signaling + one video track; `PullSession` establishes
> one video subscription (VP8-only today — see the limit below). Frame delivery is the **weak
> promise**: the newest frame is always delivered; a paused app may first see up to 3 stale frames.

```rust
#[non_exhaustive]
pub enum FieldError {
    Link(LinkError), Deck(DeckError), WebRtc(String), Codec(String),
    Closed, InvalidState(String),
}

pub struct PushSession;
impl PushSession {
    pub async fn connect(cfg: PushConfig) -> Result<(Self, SessionEvents), FieldError>;
    pub async fn publish_video(&mut self, cfg: &PushConfig, opts: &PublishOptions) -> Result<String, FieldError>;
    pub fn start_video_frames(&mut self, cfg: &PushConfig) -> Result<(), FieldError>; // built-in generator
    pub fn stop_video_frames(&mut self);
    pub fn video_sender(&self) -> Option<TrackSender>;  // external frame source escape hatch
    pub fn signal(&self) -> &SignalSession;
    pub fn peer_connection(&self) -> Option<&RTCPeerConnection>;
    pub async fn close(self) -> Result<(), FieldError>;
}

pub struct PullSession;
impl PullSession {
    pub async fn connect(cfg: PullConfig) -> Result<(Self, SessionEvents), FieldError>;
    /// One subscription per session — a hard limit (one recv transport / one receiver / one outlet).
    /// Codec limit: VP8 only (the SFU consumer declares video/VP8).
    pub async fn subscribe(&mut self, cfg: &PullConfig, producer_id: &str)
        -> Result<tokio::sync::mpsc::Receiver<PullFrame>, FieldError>;
    pub fn peer_connection(&self) -> Option<&RTCPeerConnection>;
    pub async fn close(self) -> Result<(), FieldError>;
}
```

### 4.1 Events

`pub type SessionEvents = UnboundedReceiver<SessionEvent>;` (`SessionEvent` is `#[non_exhaustive]`)

| Variant | Meaning |
|---|---|
| `Connected` | connected and joined |
| `Message(SignalingMessage)` | signaling pass-through |
| `TrackPublished { track }` | produce request **submitted** (the server's `Produced` confirmation is not awaited) |
| `TrackSubscribed { track }` | subscribe completed |
| `Disconnected { reason }` | connection lost |
| `Lagged { dropped }` | the internal event bus overflowed by `dropped` events; the session is still alive — resync if it matters (never reported as `Error`) |
| `Error(FieldError)` | signaling errors with code != 0 and link errors |

### 4.2 Config and options (truth)

`PushConfig`: `url`, `psk`, `room`, `role`, `width`, `height`, `framerate`, `bitrate_kbps`,
`min_bitrate_kbps`, `content_hint`, `degradation`, `keyframe_interval` (**⊘ NOT WIRED** —
deprecated, removal in the next MAJOR), `gateway_src` (local gateway mode), `peer_suffix`
(device-room label suffix). Constructors: `PushConfig::new(url, psk, room)` and the gateway form.

`PullConfig`: `url`, `psk`, `room`, `role`, `auto_subscribe` (**⊘ NOT WIRED** — single
subscription only; removal tracked in the same ledger).

`PublishOptions { codec: String, encoder_backend: String, label: Option<String> }`, default
`codec = "vp8"`, `encoder_backend = "auto"`.

`StreamMode { Smooth, Balanced, Quality }` with `bundle() -> PresetBundle { degradation,
content_hint, min_bitrate_kbps, bitrate_kbps }` (Smooth = Framerate degradation + Fluid hint +
bitrate floor; Quality = a 3000 kbps ceiling).

`PullFrame { width, height, data, ts_us }`: `data` is I420 with tight stride; `ts_us` has no clock
source from webrtc-sys today (always 0 — consumers use arrival order).

Re-exports: the config/options/preset types, `FieldError`, the two sessions and their event
types, plus the deck source and link client types (see `lib.rs` for the exact list).

## 5. client — Cockpit-Side Consumption Orchestration

> ✅ Implemented as a consumption session (`RoomSession`): reconnect supervision, multi-path
> consume, an egress control plane and QoE sampling. **Not implemented** (planned): the renderer
> and the deck playback surface — see §5.3.

### 5.1 Public surface (truth)

```rust
pub struct ClientConfig { signaling_url, room_id, psk: Option<String>, jwt: Option<String>,
                          role, hmac_key: Option<String>, identity_dir: Option<String> }

pub struct RoomSession;
impl RoomSession {
    pub async fn connect(cfg: &ClientConfig) -> Result<Self, ClientError>;
    pub async fn consume(&self, producer_id: &str) -> Result<Consumer, ClientError>; // multi-path
    pub async fn consume_video(&mut self, producer_id: &str) -> Result<mpsc::Receiver<VideoFrame>, ClientError>;
    pub async fn wait_video_producer(&mut self, wait: Duration) -> Result<String, ClientError>;
    pub async fn wait_video_producer_labeled(&mut self, wait: Duration, label: Option<&str>) -> Result<String, ClientError>;
    pub async fn open_control(&mut self, labels: &[&str]) -> Result<ControlChannel, ClientError>;
    pub fn connection_state(&self) -> ConnectionState;
    pub fn subscribe_connection_state(&self) -> watch::Receiver<ConnectionState>;
    pub fn set_auto_reconnect(&mut self, on: bool);
    pub async fn close(self) -> Result<(), ClientError>;
}

impl Consumer {
    pub fn frames(&mut self) -> &mut mpsc::Receiver<VideoFrame>;
    pub fn qoe_snapshot(&self) -> QoeSnapshot;
    pub fn on_qoe(&self, period: Duration, cb: Box<dyn Fn(QoeSnapshot) + Send + Sync>) -> JoinHandle<()>;
    pub fn close(self);
}

impl ControlChannel {
    pub async fn send(...);            // control envelope on one label
    pub async fn send_envelope(...);
    pub async fn recv_ack_for(&self, seq: u64, timeout: Duration) -> Result<ControlAck, ClientError>;
    pub fn ready_state(&self) -> RTCDataChannelState; // fail-closed aggregation (empty set = Closed)
}
```

- `ClientError`: thiserror enum, **exhaustive on purpose** (it backs the C wire mapping; see §8).
  Variants cover login/auth, protocol negotiation, transport and reply timeouts, server errors.
- `ConnectionState { Connected, Reconnecting, Disconnected, Failed }` — exhaustive for the same
  reason.
- `QoeSnapshot`: `fps`, `kbps`, `lost_percent`, `decoded_total`, `avg_decode_ms`, `jitter_ms`,
  `rtt_ms`, `e2e_latency_ms`, `e2e_valid`, `width`, `height`, `epoch`.
- `VideoFrame { width, height, data (I420 tight), ts_us }` (`ts_us` is 0 today). The newest-frame
  weak promise applies: the newest frame is always delivered; a paused app may see up to 3 stale.
- The ack pump survives reconnects (it re-binds on the new generation), and `open_control` stays
  retryable after a failed establishment.
- Retry semantics: a failed `open_control` may be retried; the transport created by the failed
  attempt is left to server-side GC (the protocol has no close-transport message today).
- Lost-reply window: if an event-bus overflow drops a `DataConsumed` reply, the pump waits for the
  vehicle's next announce instead of re-sending `ConsumeData` (a re-send cannot distinguish
  "request lost" from "reply lost" and could create a duplicate consumer).
- Log sanitisation today covers the forwarder's `Disconnected` reason only; other server-originated
  text is not sanitised (tracked for a later hardening round).

### 5.2 Reconnect supervision
`RoomSession` supervises the link: after a break it enters `Reconnecting`, rebuilds the signaling
session, replays every live consume path on a fresh generation (the frame receivers and slots the
app holds survive the swap), and re-arms the ack pump.

### 5.3 Planned, not implemented
The earlier sketches of `Renderer`, `RenderOptions` and `Playback` are **not** part of the contract
today (client does not depend on field/deck/codec). A rendering or playback surface will be
designed in its own round; do not build against those names.

## 6. deck — Media Data Surface

> ✅ **Implemented** (source/record/playback domains, 2026-08-17, 10 tests + ffprobe evidence).
> Deltas: ① methods are async (`recv()`/`record()` etc.); ② `FrameStream` is deck's own type
> (bounded channel with latest-frame dropping, not link's FrameStream); ③ `AudioSource`/`ScreenSource`
> not implemented (MVP has only the CameraSource stub); ④ `Recorder::record` consumes `impl Frames`
> rather than a concrete FrameStream type parameter; ⑤ `Player::next_frame()` is synchronous, frame by
> frame; ⑥ `SeekOptions`/`set_rate` not implemented (Phase 3).

```rust
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DeckError {
    #[error("device: {0}")]   Device(String),
    #[error("codec: {0}")]    Codec(String),
    #[error("io: {0}")]       Io(#[from] std::io::Error),
    #[error("not_found: {0}")] NotFound(String),
}

// ── Capture (source domain, GStreamer backend) ───────────────
pub struct MediaDevices;
impl MediaDevices {
    pub fn enumerate(kind: DeviceKind) -> Vec<DeviceId>;   // Camera/Audio/Screen
}

pub struct CameraSource;
impl CameraSource {
    pub fn open(dev: DeviceId, opts: CaptureOptions) -> Result<CameraSource, DeckError>;
    pub fn frames(&self) -> Result<FrameStream, DeckError>;
    pub fn start(&self) -> Result<(), DeckError>;
    pub fn stop(&self) -> Result<(), DeckError>;
}
pub struct AudioSource;   // Same shape: open/frames/start/stop
pub struct ScreenSource;  // Same shape

pub struct CaptureOptions { pub resolution: Option<Resolution>, pub framerate: Option<u32>, pub format: Option<PixelFormat> }
impl Default for CaptureOptions { /* device defaults */ }

// VideoSource: the frame-injection abstraction (input type of field publish_video)
pub struct VideoSource;   // A unified handle over CameraSource/files/custom frame sources
// Frames produced internally are injected via mediaservo-webrtc TrackSender::write_raw_i420_with_ts

// ── Recording (record domain, FFmpeg mux) ────────────────────
pub struct Recorder;
impl Recorder {
    pub fn new(path: &str, opts: RecordOptions) -> Result<Recorder, DeckError>;
    pub fn record(&self, stream: FrameStream) -> Result<(), DeckError>;   // or record_topic(FrameTopic)
    pub fn stop(self) -> Result<(), DeckError>;
}
pub struct RecordOptions { pub codec: VideoCodec, pub container: Container /* Mp4/Mkv */, pub keyframe_align: bool }

// ── Playback (playback domain, demux + decode) ───────────────
pub struct Player;
impl Player {
    pub fn open(path: &str) -> Result<Player, DeckError>;
    pub fn frames(&self) -> Result<FrameStream, DeckError>;
    pub fn seek(&self, ts_us: i64) -> Result<(), DeckError>;
    pub fn set_rate(&self, rate: f32) -> Result<(), DeckError>;
}

// ── codec (reusing the mediaservo-codec engine; facade, no merger) ──
pub use mediaservo_codec::{Encoder, Decoder};   // D229: deck depends on codec, no merger
```

---

## 7. C ABI Binding Forms (c / cxx / py)

**Truth source: the hand-written headers** `bindings/c/*/include/mediaservo/*.h` (stable,
hand-maintained export surface). This section keeps only the family-wide shape -- signatures,
struct sizes, error codes and version fields live in the headers and are never copied here.

- **Shape**: opaque handle + `int` error code + event-pump callback + `struct_size`/`needed`
  fields for evolution + a per-thread `last_error` slot.
- **Callbacks are pumped, not awaited**: the C face has no async syntax; blocking calls run
  synchronously and asynchronous surfaces deliver through callbacks on the pump thread.
- **Frames** cross FFI as pointer + metadata (zero-copy preferred); ownership rules are in
  `docs/reference/sdk-selection.md:37-82`.
- **Delivery and soname**: one cdylib per SDK; naming/versioning rules live in
  `docs/modules/23-binding-guide.md:99-105` (the single source).
- Wrappers: C++ header-only RAII over the C ABI; Python ctypes today (pyo3 later, D227).

## 8. Backward-Compatibility Discipline (Hyrum's Law)

| Rule | Enforcement |
|------|-------------|
| Rust enums default to `#[non_exhaustive]`; **exemption**: the C-wire mapping enums (`ClientError`/`ConnectionState`/`RTCDataChannelState`) stay exhaustive -- the bindings/c match is the compile-time classification guard | 20 §8 rule; EngineDcEvent is `#[non_exhaustive]` |
| New variants append at the tail; new fields `Option<T>` | Changing/deleting existing variants/fields forbidden |
| New methods prefer default implementations | Exceptions: `DcHandle::state`/`buffered_amount` (a default would silently feed the e-stop preflight) and `PcHandle::close` (a default would silently skip the replay's old-generation shutdown) |
| Deprecations are registered | `keyframe_interval`/`auto_subscribe` are `#[deprecated]` (NOT WIRED); removal is scheduled for the next MAJOR and tracked in this ledger |
| E2E pins behavior | Observable behaviors like message order/retry intervals go into E2E scripts |
| Checks | `cargo doc --no-deps`, serde roundtrip tests, `cargo tree -d` empty |

## On-demand additive Rust SDK

- `PublishMode` (`always`/`on_demand`), `PublishingState`
  (`dormant`/`resuming`/`streaming`/`failed`), `FrameSubmit`
  (`submitted`/`skipped`), `PushSession::set_publish_mode`,
  `publishing_state`, `publish_gate`.
- `PublishGate` exposes `state`, `is_active`, `wait_state_change`,
  `submit_video_i420`. `SessionEvent` adds `PublishingStateChanged` and
  `FrameMetadata`; `PullSession` generates an internal unique peer identity
  `{role_base}-{pid}-{session_seq}` (no PullConfig field changes) and exposes
  `receiver_stats()` for W3C inbound stats.
- `FrameMetadata` is a boundary event: emitted for the first frame after
  subscribe/resume and whenever the decoding backend can prove a keyframe;
  per-frame timestamps are carried by `PullFrame.ts_us`. `keyframe` is `true`
  only when the backend proves it (webrtc-sys currently reports honest `false`;
  webrtc-rs/codec propagate decoded keyframe state). First-frame keyframe
  acceptance is verified via W3C `keyFramesDecoded` stats.
- `start_video_frames` is rejected with `InvalidState` in `on_demand` mode;
  callers submit frames via `PublishGate::submit_video_i420` (or use `always`).
- Activation waits for a real outbound-rtp stats baseline (missing stats is
  never treated as zero: bounded wait then `Failed("stats_unavailable")` with
  server same-generation retry), then confirms the first new encoded keyframe
  (stats `keyFramesEncoded` delta); after a 3000 ms activation timeout the gate
  reports `Failed` and the server's same-generation retry drives re-activation.
- Other language bindings stay Always and track this additive contract in a
  later round; `publish_mode` is immutable per producer.

## Link SDK wire-evolution contract (0.2.0-rc.1)

- `mediaservo_link.h` adds `MEDIASERVO_LINK_ERR_VERSION_MISMATCH (-10)` (mapped for
  `VersionMismatch`/`MissingAttributes`/`UnsupportedMinor`/`UnsupportedFlags`) and additive
  `mediaservo_link_list_topics_info` (schema/wire major/minor/attributes); `mediaservo_link_list_topics`
  and `mediaservo_link_bus_wire_major` remain source-compatible.
- C++ `TopicInfo` gains `wire_major`/`wire_minor`/`schema`/`attributes`; Python exports
  `ERR_VERSION_MISMATCH = -10`. Pixel topics require token/caps `wire_versions` containing `1`;
  JSON/control/diag topics stay `wire.major=0` and are not pixel-gated.
- `FrameMeta` remains 36B fixed (layout gate); pixel frames are MSF1 v1 only (`format=1` I420),
  `flags bit0=REQUIRED_EXTENSION`, bits1..31 reserved must be zero. Channel/topic names come from
  `crates/mediaservo-link/src/catalog.rs`; `video/raw/v1/<id>` and `dialect_topic` are removed.
