# Protocols & Communication Reference

> MediaServo uses a multi-protocol layered design covering internal communication, external access, and media transport.

---

## 1. Protocol Layers

| Layer | Protocol | Description |
|-------|----------|-------------|
| **Internal IPC** | FlatBuffers | Zero-copy communication between plugins |
| **Third-party platforms** | C FFI | Rust → C static linking |
| **Host platform** | napi-rs | Rust → Node.js native module |
| **Backend services** | REST + WebSocket | Control-plane API; platform auth OIDC (D298) |
| **Signaling** | WebSocket | SDP negotiation, ICE exchange |
| **Media transport** | RTP/RTCP, SRT, WebRTC | Data plane |
| **Client ⇄ backend** | REST + WebSocket | Auth, permission pull, config sync |

---

## 2. Protocol Selection Guide

| Protocol | Push ingest | Playback distribution | Low latency | NAT traversal | Mobile | Recommendation |
|----------|:-----------:|:---------------------:|:-----------:|:-------------:|:------:|:--------------:|
| **RTMP** | ✅ | ⚠️ | 1-5s | ❌ | ❌ | Must support (ecosystem compatibility) |
| **SRT** | ✅ | - | 0.5-2s | ⚠️ | ❌ | High (reliable push) |
| **WebRTC/WHIP** | ✅ | ✅ | <500ms | Needs TURN | ✅ | High (low-latency interaction) |
| **HLS/LL-HLS** | - | ✅ | 2-10s | ✅ | ✅ | Must (large-scale distribution) |
| **MPEG-DASH** | - | ✅ | 2-10s | ✅ | ✅ | Recommended |
| **HTTP-FLV** | - | ✅ | 1-3s | ✅ | ⚠️ | Optional (Chinese ecosystem) |
| **RTSP** | ✅ | ✅ | 0.5-2s | ❌ | ❌ | Recommended (IPC access) |
| **Media-over-QUIC** | ✅ | ✅ | <100ms | ✅ | - | Future direction |
| **MoQ (QUIC)** | ✅ | ✅ | <100ms | ✅ | - | Future direction |

---

## 3. WebRTC RTCDataChannel Protocol (teleoperation)

### 3.1 Channel Separation Strategy

| Channel Type | ordered | Reliability mode | Typical payload | Frequency |
|--------------|---------|------------------|-----------------|-----------|
| **Control command channel** | false | maxRetransmits: 0 | Steering/throttle/brake (uint16 × N) | 50-200Hz |
| **Telemetry channel** | false | maxRetransmits: 0 | Speed/GPS/IMU/status bits | 20-50Hz |
| **Reliable command channel** | true | reliable | System restart/mode switch/config push | On demand |
| **File/log channel** | true | reliable | Log upload/firmware update | On demand |
| **Heartbeat channel** | false | maxRetransmits: 0 | Timestamp + sequence number | 1-10Hz |

### 3.2 Binary Protocol Format

**Extended control packet** (recommended for teleoperation):
```
[timestamp: uint32 LE] [seq: uint16 LE] [cmd: uint8] [flags: uint8] [payload: N bytes]
Total overhead: 8-byte header

flags:
  bit 0: emergency (e-stop)
  bit 1: heartbeat
  bit 2: ack_requested
  bit 3-7: reserved
```

**Telemetry packet**:
```
[timestamp: uint32 LE] [seq: uint16 LE]
[steering_angle: int16] [throttle: int16] [brake: uint16]
[speed: uint16] [yaw_rate: int16] [lat_accel: int16]
[gps_lat: int32] [gps_lon: int32] [heading: uint16]
[status_flags: uint16] [battery: uint8] [signal_rssi: int8]
Total overhead: 37 bytes
```

### 3.3 Core Principles
- Ordered reliable channels share one SCTP stream — one channel blocking doesn't affect others
- Real-time control must be `ordered: false` — old commands arriving late are actively dangerous
- Heartbeat on its own channel — not mixed with other data, measuring true network RTT
- Single message ≤ 16KB (browser compatibility ceiling)

---

### MQTT 5.0 (evaluation trigger clause)

MQTT 5.0 is **not** a default dual-track promise. It is evaluated only when an offline-command-delivery or large-scale-presence scenario appears, with the precondition gate of externalized session state (the "connection = session" model cannot be mixed with a broker bus model). Phase 1 signaling uses WebSocket exclusively. Verdict = F13/D289 (revising D74).

---

## 4. WebRTC Backends

MediaServo has three WebRTC backends, switched via Cargo feature gates (str0m is planned, not yet a feature):

| Backend | Feature Gate | Use | Phase |
|---------|--------------|-----|-------|
| **webrtc-sys** (libwebrtc FFI) | `backend-webrtc-sys` | Primary backend, full WebRTC support | Phase 1+ |
| **webrtc-rs** | `backend-webrtc-rs` | Pure-Rust W3C WebRTC, video pipeline aligned | Phase 1+ |
| **stub** | no backend feature enabled | Compile-time fallback when neither backend feature is selected | Phase 0+ |
| **str0m** (planned) | not yet a Cargo feature | sans-I/O, lightweight pure Rust | Phase 2+ |

Decision basis: D137 (libwebrtc FFI selection), D139-D140 (multi-backend feature gates), D144-D151, D118 (mediasoup SFU plan).

### 4.1 webrtc-sys (primary backend)

webrtc-sys binds Google libwebrtc via FFI, providing the full RTCPeerConnection + RTP track API.
It is selected by the `backend-webrtc-sys` feature (the `mediaservo-webrtc` crate default is `[]`, which selects the stub backend unless a backend feature is enabled).
See `crates/mediaservo-webrtc/` and `vendored`/submodule webrtc-sys sources.

## 5. Room kinds & signaling dialect 4 (P2)

> Status: normative design (talkservo-port §4c); the kind-based gating lands with P2. See [26-room-model.md](26-room-model.md).

- **Dialect**: `SIGNALING_PROTOCOL_VERSION = 4`, `MIN_SUPPORTED = 1`, `PROTOCOL_MIN_FLOOR = 4` (`mediaservo-common/src/protocol.rs`). Native clients ignore unknown variants (landed in `mediaservo-link`).
- **Floor family** (11 additive variants): `floor_request / floor_release / floor_mode_set / floor_mute_set / floor_resync` (C→S) and `floor_granted / floor_taken / floor_denied / floor_queued / floor_idle / floor_state` (S→C). Identity fields are never client-supplied (server-derived); refusal = error 4032 (see [error-model.md](27-error-model.md)). `floor_state` snapshots are role-scoped (D12/D16): dispatch scopes (admin/dispatcher) include the pending `queue`; field scopes (operator/viewer) omit the key entirely.
- **Room kinds** ride as room metadata, not a wire enum; the floor family is delivered **per connection** (never the room broadcast) and only inside `talk` rooms. Non-`talk` rooms never carry or trigger floor state.


## On-demand publishing (signaling dialect v5)

- v5 adds `PublishDemand` (S->C), `PublishState` (C->S), `CloseConsumer` (C->S),
  `ConsumerClosed` (S->C), and the optional `publish_mode` field on `Produce`
  (`always` | `on_demand`, omitted = Always). Option fields use
  `skip_serializing_if = "Option::is_none"` and accept missing/null.
- `PublishState` carries a closed state set (`dormant`/`streaming`/`failed`) and
  a mandatory generation. Malformed, unknown-variant and unknown-state messages
  are dropped with audit/warn without closing the WebSocket.

## 6. Local FrameBus wire contract (0.2.0-rc.1)

Local multiprocess frames use the catalog + MSF1 v1 envelope (not WebRTC signaling): canonical
`video/raw/<id>` with 36B FrameMeta (`version=1`) + fixed 20B MSF1 header + plane descriptors + TLVs
and packed I420 payload. Service attributes (`wire.major=1`, `wire.schema=video.msf1.packed`,
`formats=i420`) gate open/publish/subscribe; JSON/control/diag topics remain `wire.major=0`.
`frame_v1` flags bit0 = REQUIRED_EXTENSION; unknown optional TLVs/minors are skippable, reserved flags
and required unknown minors are rejected. See `docs/modules/21-link-ipc.md` and
`docs/modules/31-upgrade-migration.md` for the full TLV/attrs/migration contract.
