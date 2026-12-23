# Client & Host

> MediaServo offers two client forms: Client (full-featured desktop GUI) and Host (headless remote end).

---

## Comparison Overview

| Dimension | MediaServo Client | MediaServo Host |
|-----------|-------------------|-----------------|
| **Environment** | Desktop OS | Server / edge / vehicle / headless |
| **GUI** | Tauri v2 | Embedded Web (localhost config page) |
| **SDK** | Full (produce + consume) | Produce only (capture, encode, push) |
| **Role** | Can control others, can be controlled | Produces media streams only |
| **Install** | Desktop installer | Single binary `mediaservo-host` |
| **Size** | Large (includes GUI framework) | Small (no GUI dependencies) |

**Why two apps**: the Host must run on platforms without a desktop environment (headless Linux servers, in-vehicle embedded devices).

---

## 1. Client — Full-Featured Desktop GUI Application

### Scenario
Operator desktop; can remotely control others and be remotely controlled.

### Architecture
```
┌─────────────────────────┐
│  Tauri v2 GUI           │
│  ┌───────────────────┐  │
│  │ React frontend    │  │
│  │ Permission-driven │  │
│  │ UI Module         │  │
│  └───────────────────┘  │
│  ┌───────────────────┐  │
│  │ mediaservo-common │  │
│  │ Full SDK          │  │
│  └───────────────────┘  │
└─────────────────────────┘
```

### Permission-Driven UI

At startup the client pulls the permission configuration from the backend and dynamically loads UI modules:

```typescript
const permissions = await backend.getPermissions(userId);

const modules: Module[] = [];
if (permissions.streaming)    modules.push(StreamingModule);
if (permissions.remote)       modules.push(RemoteDesktopModule);
if (permissions.conference)   modules.push(ConferenceModule);
if (permissions.surveillance) modules.push(SurveillanceModule);

// Modules without permission are never loaded
```

### Scenario Coverage
- Remote desktop (control others / be controlled)
- Video conferencing (join/host)
- Streaming push/pull (watch/manage)
- Surveillance (view/playback)
- Teleoperation (drive vehicles/robots)

---

## 2. Host — Headless Remote End

### Scenario
Vehicles, server rooms, edge devices, cameras — produces media streams only, no GUI needed.

### Architecture

Host monolith — GStreamer pipeline + WebRTC transport running in one process (D155):

```
┌──────────────────────────────────────────┐
│  mediaservo-host  (single binary)        │
│                                          │
│  ┌────────────────────────────────────┐  │
│  │  GStreamer (C, glib dynamic .so)   │  │
│  │  capture → encode → appsink        │  │
│  │             │                      │  │
│  │    H.264 byte buffer (&[u8])       │  │
│  │             ↓                      │  │
│  ├────────────────────────────────────┤  │
│  │  mediaservo-webrtc (Rust wrapper)  │  │
│  │  TrackLocal::write_frame(&[u8])    │  │
│  │             ↓                      │  │
│  ├────────────────────────────────────┤  │
│  │  webrtc-sys (C++, libwebrtc .a)    │  │
│  │  RTP packetizer → ICE → network    │  │
│  └────────────────────────────────────┘  │
│                                          │
│  ┌────────────────────────────────────┐  │
│  │  axum HTTP/WS (signaling+metrics+  │  │
│  │  config)                           │  │
│  │  Signaling + Metrics + Session     │  │
│  └────────────────────────────────────┘  │
└──────────────────────────────────────────┘
```

Key design: GStreamer and libwebrtc are coupled through the pure-byte `&[u8]` interface, each using its own memory allocator (glib malloc vs C++ new); no shared memory, no symbol conflicts. GStreamer is an optional feature; embedded platforms simply exclude it.

### Characteristics
- Single binary `mediaservo-host` (~25 MB; libwebrtc is static, **GStreamer stays a runtime system library**)
- GStreamer pipeline + WebRTC transport in one process (D155, same pattern as OBS/Sunshine)
- Interface coupling: appsink → `&[u8]` byte buffer → TrackLocal::write_frame (memory isolation)
- No GUI dependencies; suitable for embedded devices
- Embedded Web config page (localhost)
- Contains only the production SDK (capture, encode, push)

## 3. Cross-machine clock constraint (e2e latency)

The native playback latency `e2e_latency_ms` is computed as **receiver local wall clock
minus the sender's capture NTP stamp** (`crates/mediaservo-webrtc/src/backend/webrtc_sys.rs`,
decoded-frame callback). There is **no in-band clock-offset correction**.

- **Deploy requirement (ruling 23 interim):** publisher and receiver hosts **must be
  NTP/PTP-aligned**. Without sync, the clock skew is added directly to the reported
  latency. Same-host lab runs are unaffected.
- **Current guard:** a *negative* sample (receiver clock behind the capture stamp) is
  flagged invalid (`e2e_valid = false` → UI shows `—`, never 0). A *positive* skew
  (receiver clock fast) is **not** guarded — it inflates the value silently. Host clock
  sync is therefore an operational prerequisite, not optional.
- **Tail item (23B):** RTCP-SR-based offset estimation (W3C webrtc-stats#537) is planned
  but gated on a probe proving the SR carries the capturer's clock through the SFU; until
  then, NTP/PTP discipline is the only cross-machine guarantee.
- The web receiver LAT (unified trailer) maps the sender wall-clock stamp into the
  receiver `performance` domain; cross-machine web viewing inherits the same sync requirement.

## Host publishing modes

- `always`: continuous encode/push. `on_demand`: idle without watchers without
  encoding/sending media, keeping the PeerConnection/Producer warm; media resumes
  on consumer demand with an IDR keyframe. host-streamer exposes state via
  `ON_DEMAND_STATE` stderr lines.

## Host link token ACL lifecycle (upgrade / troubleshooting)

- Capability tokens in `etc/link/*.token` embed the FrameBus topic ACL. After a
  topic-namespace or ACL matrix change, old tokens must be re-signed:
  `mediaservo-host token renew <dir>` (backs up `*.token` + `signing.pem` to
  `etc/link.bak-<UTC>` with directory 0700 / files 0600, preserves remaining
  TTL for still-valid tokens, and rolls back all originals on a mid-write
  failure).
- Self-checks: `mediaservo-host link check <dir>` and `mediaservo-host doctor <dir>` fail
  when a token referenced by the current host roster (`etc/host.yaml` rendered
  oxfile) is stale or invalid; unreferenced tokens only print WARN. `doctor
  --fix <dir>` repairs roster tokens only when the host is stopped (stop ->
  doctor --fix -> start); it refuses while the instance is running or the
  running state cannot be confirmed. `token renew` prints a restart reminder
  because running processes read tokens at startup.
- Symptom of stale tokens: `host-streamer` logs `subscribe video/raw/<id> failed
  ... allowed: camera/...` or `version mismatch ... required wire.major=1 ...
  refresh a stale token with msrtc-host token renew <dir>`, server
  `/api/admin/sfu/stats` shows 0 video producers, Monitor “Select streams” is
  empty and Web UI cannot play; capturers may show `publish v1 failed: ...` /
  `ACL deny publish` log floods and high CPU. Old tokens carry legacy grants
  (`camera/*`) or `wire_versions:[0]`; `token renew` backs up and upgrades them
  to `[0,1]` while preserving ACL/TTL. Modern streamer/capturer processes exit
  non-zero with a single `token renew` hint instead of retrying endlessly.
