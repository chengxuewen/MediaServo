# link IPC Design (bus / registry / permissions / tokens)

> **Status**: implemented (wire evolution 0.2.0-rc.1, 2026-12-23) | **Date**: 2026-08-14 (design), 2026-11-30 (implementation note), 2026-12-23 (stable topic + MSF1 v1)
> **Related decisions**: D235 (registry), D236 (ROS integration), D237 (permission carrier), D238 (token mechanism), D239 (derived topics)
> **Upstream**: 20-sdk-api-contract.md §3 (link), 04-sdk-layers.md, D222-D232 (four-SDK architecture)
> **Scope**: link's **device-side multiprocess IPC** — FrameBus, topic catalog, MSF1 v1 envelope, iceoryx2 service attributes, Registry, ACL, capability tokens. For link's signaling (SignalClient, WS toward the server) see 20-sdk-api-contract.md §3.

---

## 0. The Five Decisions at a Glance

| Decision | Conclusion |
|----------|------------|
| **D235 registry** | Decentralized SHM service registry + **attach-as-register**, no dedicated daemon; the data plane connects zero-copy directly over SHM |
| **D236 ROS integration** | Frame-path ROS nodes **connect directly to the FrameBus** (link SDK + capability tokens); bridging is the escape hatch for non-frame scenarios only |
| **D237 permission carrier** | **Static ACL** (role presets + per-node overrides); enforced at attach + on every operation |
| **D238 token mechanism** | **Capability tokens** (ACL + wire capabilities signed into the JWT, device private key signs / public key verifies) |
| **D239 derived topics** | **Free creation + ACL backstop**; the registry only records, never approves; single publisher per topic |

## 1. Overall Architecture

```
┌───────────────────── Control plane (registry/discovery/permissions) ─────────────────────┐
│  Registry: decentralized SHM service registry, attach-as-register, no daemon             │
│  Catalog: canonical topic names / schemas / wire versions / service attributes           │
│  Permission: static ACL + capability tokens + service attrs/version checks per operation │
└──────────────────────────────────────────────────────────────────────────────────────────┘
                               │ constrains/records
┌───────────────────── Data plane (frame transport) ──────────────────────────────────────┐
│  FrameBus: SHM zero-copy direct — publisher writes the SHM loan once; subscribers borrow  │
│  directly; no broker, no dual publish, no version alias                                   │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

- **Data plane**: one SHM write pass per frame per producer (`publish_write_passes == frames`). Direct-to-SHM publish writes the 36B FrameMeta + MSF1 extension + payload segments into the loan without an intermediate join copy.
- **Control plane**: registry/discovery/permissions sit outside the data path; **decentralized, no central daemon**.
- **No permissions in SHM**: the SDK layer enforces ACL + capability token + service attributes; direct iceoryx2 processes can bypass it (same-host trust boundary documented).

## 2. Node Roles

| Role | Typical process | publish allowed | subscribe allowed |
|------|-----------------|-----------------|-------------------|
| `capture` | Image-production node | `video/raw/*`, `telemetry/video/*`, `diag/log/*` | — |
| `perception` | ROS perception node | `perception/*`, `vision/*` | `video/raw/*` |
| `processor` | ROS stitch node | `video/proc/*` | `video/raw/*` |
| `pusher` | Push node | `telemetry/*`, `diag/log/*` | `video/*`, `vision/*`, `telemetry/video/*` |
| `recorder` | Recording node | `telemetry/*`, `diag/log/*` | `video/*`, `vision/*` |
| `control` | Control node | `control/cmd`, `control/ack`, `diag/log/*` | `control/*`, `status/*` |
| `puller` | Cockpit pull | — (via field, remote) | — (outside the local bus) |
| `monitor` | Host agent / diagnostics | `diag/log/*` | `video/*`, `telemetry/*`, `diag/log/*` |
| `logger` | Non-data-plane process | `diag/log/*` | — |
| `server` | Server diagnostics | `telemetry/server/*`, `diag/log/server` | — |

Server diag uses `attach_open_scoped(OpenPreset::ServerDiag, ...)` (only `telemetry/server/*` + `diag/log/*`). All roles' `diag/log/*` cross-role spoofing remains a documented limitation; server namespace publishing is denied by a role rule even for old wildcard tokens.

## 3. Topic Catalog (single source of truth)

`crates/mediaservo-link/src/catalog.rs` is the only place that knows canonical names, schemas, wire versions and service attributes. Business code builds names with helpers (`catalog::video_raw(id)`, `vision(id)`, `telemetry_video(id)`, `telemetry_stream(id)`, `diag_log(role)`, `telemetry_server(leaf)`).

| Topic | Producer | Consumer | Class / wire | Schema |
|---|---|---|---|---|
| `video/raw/<source>` | host-capturer | streamer/recorder/agent/tools/observer | pixel, `major=1`, `minor=1`, I420 only | `video.msf1.packed` |
| `video/proc/<stream>` | processor/stitch (reserved) | same policy | pixel, `major=1`, `minor=1`, I420 only | `video.msf1.packed` |
| `vision/<source>` | ROS vision node | streamer / recorder ACL | JSON, `major=0` | `json.vision.v1` |
| `telemetry/video/<source>` | host-capturer | streamer, agent, diag | JSON, `major=0` | `json.telemetry.video.v1` |
| `telemetry/stream/<stream>` | host-streamer | agent, diag | JSON, `major=0` | `json.telemetry.stream.v1` |
| `control/cmd`, `control/ack`, `control/telemetry` | controller / bus consumers | control plane | JSON/bytes, `major=0` | `json.control.v1` |
| `diag/log/<role>` | all processes | host-diag / server-diag | JSON lines, `major=0` | `json.diag.log.v1` |
| `telemetry/server/*`, `diag/log/server` | server / server-diag | server-diag | JSON, `major=0` | `json.telemetry.server.v1` / `json.diag.log.v1` |
| `diag/room/<room>` | server-diag replay | server-diag bridge | JSON, `major=0` | `json.diag.room.v1` |
| `status/*` | status publishers | control plane | JSON, `major=0` | `json.status.v1` |

- **No version segment in topic names**: canonical `video/raw/<id>` carries MSF1 v1; `video/raw/v1/<id>`, `raw_v1`, `dialect_topic` and `stream/*` bridge sections are retired. A future breaking major uses a temporary migration-window alias `v<N>/video/raw/<id>` plus a bridge with TTL/metrics/removal gate only.
- Hierarchical naming + wildcards (`video/raw/*`, `video/*`); the middle segment is a pipeline stage (`raw`/`proc`), not a source kind.

## 4. MSF1 v1 Envelope

```text
[0..36)   FrameMeta (36B frozen common header; version=1 for pixel MSF1)
[36..56)  MSF1 fixed extension: magic "MSF1", ext_len, flags, payload_len,
          plane_count, wire_minor, reserved(0)
[56..)    PlaneDesc[plane_count] (16B: offset/stride/width/height), TLV[]
payload   at 36 + ext_len (this round: I420 format=1 only)
```

- **Header is frozen across majors**: `seq`, `width`, `height`, `format`, `version`, `is_keyframe`, reserved, `ts_mono_ns`, `ts_epoch_ns` = 36 bytes. `ts_mono_ns` is capture time; `ts_epoch_ns` is publish wall time.
- **Formats**: `1=I420` is the only accepted pixel format; `2=NV12` and `3=RGBA` are reserved enum values and explicitly rejected on publish/consume in this round (future MSF1/TLV performance plan). `4=JSON` is for non-pixel topics.
- **Canonical I420**: plane count 3, tight strides (`Y=w*h`, `U/V=(w/2)*(h/2)`), odd or zero dimensions rejected at config load and frame validation.
- **TLV tags**: `1=session_id(u64)`, `2=colorspace(u8)`, `3=quantization(u8)`, `4=transfer(u8)`, `0x10=rotation(u16)`, `0x11=flip(u8)`, `>=0x8000` experimental/ignorable. Unknown tags are skipped by length; malformed lengths/padding are fatal for the frame.
- **`wire_minor` / flags**: `CURRENT_WIRE_MINOR=1`; writers emit 1 and `flags=0`. `flags bit0 = REQUIRED_EXTENSION`, bits 1..31 reserved (must be 0; non-zero → `UnsupportedFlags`). Readers accept minor 0..=1 (0 = historical/test fixture, still canonical I420); minor > 1 is accepted only when `REQUIRED_EXTENSION=0` and unknown TLVs are skippable, otherwise `UnsupportedMinor`. Reserved flag bits are always rejected.

## 5. Service Attributes & Version/Capability Contract

Every FrameBus service open/create goes through the catalog and `open_or_create_with_attributes` (iceoryx2 0.9.3):

```text
wire.major  = "1"                  # pixel; JSON/control/diag = "0"
wire.minor  = "1"                  # pixel MSF1 minor; non-pixel = "0"
wire.schema = "video.msf1.packed"
layout_hash = "<FNV-1a schema/class/formats hash>"
formats     = "i420"               # pixel; non-pixel = "json"
topic.class = "video.raw"          # catalog class
```

- Attributes are static at service creation; existing services are verified on open. Missing attributes → `MissingAttributes`; conflicting attributes/schema/version → `VersionMismatch` (never silent open or 0-fps wait). Subscriber-first creation writes the same catalog attributes.
- **Pixel gate**: `video/raw/*` and `video/proc/*` require token/caps `wire_versions` to contain `1`. Old v0-only tokens/caps are rejected on pixel publish/subscribe with `VersionMismatch`; `host token renew <dir>` backs up and upgrades capabilities to `[0,1]` preserving ACL.
- **Mixed consumers**: host-agent/streamer/recorder/controller/audio/emergency/open observers default to `[0,1]`; `caps.json` generated value is `[0,1]`, missing field on old files defaults to safe `[0]` (JSON readable, pixels rejected until updated).
- **JSON/control/diag topics** (`vision/*`, `telemetry/*`, `control/*`, `diag/log/*`, `status/*`, `telemetry/server/*`) stay `wire.major=0` and are not behind the pixel version gate; they still require catalog attributes/schema match (`open-attach` paths included).
- **Error surface**: `LinkError::VersionMismatch{topic, required, available, schema}`, `MissingAttributes{topic, missing}`, `UnsupportedMinor`, `UnsupportedFlags`. C ABI adds `MEDIASERVO_LINK_ERR_VERSION_MISMATCH (-10)` mapping all version/attribute errors; C++/Python expose the same code.

## 6. Discovery & Publisher Probe

- `FrameBus::list_topics()` enumerates iceoryx2 services and returns `DiscoveredTopic { topic, schema, wire_major, wire_minor, attributes, alive_nodes }`. `alive_nodes` counts connected nodes only; it cannot distinguish publishers from subscribers.
- Read-only `FrameBus::probe_publishers(topic)` / `probe_topic_live(topic)` opens the service without creating it and returns `TopicLive::Publishers(n)` / `Absent` / `Incompatible` / `Unavailable` (probe failed transiently, e.g. `SystemInFlux`; no claim is made). Subscribers alone report `Publishers(0)`.
- `TopologyMonitor` uses the probe bus (agent token) for `PublisherMissing`; without a probe bus/token, or when a topic probe returns `Incompatible`/`Unavailable`, it reports `ProbeUnavailable` and degrades instead of false `PublisherMissing`.
- C ABI adds additive `mediaservo_link_list_topics_info` with schema/version/attributes; old `mediaservo_link_list_topics` callback remains for source compatibility.

## 7. FrameBus API (Rust)

```rust
pub struct FrameBus;
impl FrameBus {
    pub fn attach(endpoint: &str, token: &CapabilityToken, vk: &Ed25519VerifyingKey) -> Result<Self, LinkError>;
    pub fn attach_local(caps_path: &str) -> Result<Self, LinkError>;
    pub fn attach_open_scoped(preset: OpenPreset, topics: impl IntoIterator<Item = impl Into<String>>) -> Result<Self, LinkError>;
    pub fn publish(&self, topic: &FrameTopic, payload: &[u8], meta: &FrameMeta) -> Result<(), LinkError>;
    pub fn publish_segments(&self, topic: &FrameTopic, segments: &[&[u8]], meta: &FrameMeta) -> Result<(), LinkError>;
    pub unsafe fn publish_with_payload_uninit(... ) -> Result<(), LinkError>;
    pub fn subscribe(&self, topic: &FrameTopic) -> Result<FrameStream, LinkError>;
    pub fn probe_publishers(&self, topic: &FrameTopic) -> TopicLive;
    pub fn list_topics() -> Result<Vec<DiscoveredTopic>, LinkError>;
    pub fn wire_versions(&self) -> &[u8];
    pub fn wire_major(&self) -> u8;
    pub fn close(self) -> Result<(), LinkError>;
}
```

- Latest-frame overwrite; unbounded queues are forbidden. `FrameRef::payload_i420()` accepts MSF1 v1 only and rejects legacy v0 pixel frames explicitly; `FrameExtV1::parse` validates magic/lengths/planes/TLVs/flags/minor.
- Single publisher per topic (D239); `PublisherMissing` detection is probe-based, not `alive_nodes`-based.

## 8. Registry & ACL

- Registration is automatic in attach (`{id, role, caps, publishes, subscribes}` in SHM); discovery/liveness via iceoryx2 built-in node state + registry data. No daemon.
- Static ACL role presets + per-node overrides; `can_publish`/`can_subscribe` check every operation and audit-log denials. Server/video-state namespace negative rules remain role-based.
- Permissions throughout: verify signature at attach → check ACL → check token/caps wire capability + service attributes → reject with explicit error.

## 9. Capability Tokens

- JWT signed with Ed25519 device key; claims carry `node_id`, `role`, `acl`, `exp`, `wire_versions`. Missing `wire_versions` = `[0]` (old token). Default issuance/renewal writes `[0,1]` for mixed consumers; pixel paths require `1`.
- Token files are self-describing (`MSTK` with embedded verifying key). `host token issue/renew/doctor` manage issuance, backup+rewrite, stale-token detection and upgrade hints.
- PSK does not participate in token signing (server auth is separate).

## 10. Processing Node Pattern

```
video/raw/front ─┐
video/raw/rear  ─┼─► [ros-stitcher] ─► video/proc/stitched ─► pusher / recorder
video/raw/cabin ─┘
```

A node may subscribe and publish (pixel publish requires token capability `[1]` plus ACL). Derived topics are free-created with ACL backstop and single-publisher enforcement.

## 11. ROS Integration

- Frame-path ROS nodes attach directly with the link SDK (C++ header-only / C ABI / Python ctypes) and role tokens.
- `host init` writes `ros_bridge.yaml` with canonical `raw: [video/raw/<id>]` and `vision: [vision/<id>]` only; legacy `raw_v1` and `stream` sections are gone.
- Non-frame ROS subsystems may use a bridge process as an escape hatch.

## 12. Migration & Rollback

1. Inventory external v0 consumers before switching; same-name topics cannot mix old/new formats (service attributes make mixing fail explicitly).
2. Stop old instance, run `host token renew <dir>` (backup created, ACL preserved, `[0,1]` capability), run `host doctor`, then start the new instance.
3. Rollback uses the complete old directory + old token/key backup; never run a new binary against old v0 topics and never mix old/new binaries on one bus.
4. Future breaking majors only use a temporary `v<N>/...` alias + translation bridge with TTL/metrics/removal gate; no permanent dual publish.

## 13. Shipped Surface & Gates

- C ABI: `mediaservo_link_bus_attach_file/local/auth/open`, `publish`, `subscribe`, `recv`, `stream_on_frame`, `bus_wire_major`, `list_topics`, `list_topics_info`, `last_error`, `version`; new error code `MEDIASERVO_LINK_ERR_VERSION_MISMATCH (-10)`. C++ wrappers expose `wire_major()`, detailed `TopicInfo`, `list_topics()`.
- Gates: `scripts/check-frame-meta-layout.sh` (36B + MSF1 constants), `scripts/check-topic-catalog.sh` (no hardcoded topics/legacy aliases + self-test), `cargo test -p mediaservo-link --test version_mismatch`, `scripts/e2e-framebus-wire-v1.sh --isolated [--negative]`.
- Evidence and plan: `docs/plans/framebus-wire-evolution/PLAN.md`.
