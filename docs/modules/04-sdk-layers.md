# SDK Layers & Architecture

> MediaServo's third-party integration SDK uses the **four-SDK master architecture**: link (connection) / field (composed sessions) / client (cockpit-side consumption orchestration) / deck (media data).
> Related decisions: D222-D234 (2026-08-14, superseding the D65-D69/D82 dual-facade model; D233 single-layer session-style API; D234 calling conventions); **D311 (2026-12-09, ruling B) supersedes D230 and cuts the field→deck dependency/re-export** — field = session SDK (webrtc + link)
> **Public API contract**: [20-sdk-api-contract.md](20-sdk-api-contract.md) (link/field/client/deck interface signatures + C ABI binding forms)

---

## Architecture Overview

```
mediaservo-link (connection surface, pure Rust)      mediaservo-deck (media data surface)
  ▲ rlib                                               ├─ rlib: standalone app use
  │                                                    └─ cdylib: deck-full.so (optional dlopen, OTA)
mediaservo-webrtc (abstraction layer, C12)
  ▲ backend-webrtc-sys / backend-webrtc-rs
  │
mediaservo-field (session SDK = webrtc + link, D311)
  ├─ Media: push/pull (backend-webrtc-sys)
  ├─ Comms: signal/frame_bus/auth (re-export link)
  └─ no deck dependency / no deck re-export (gate-no-deck enforces this)
      │
      ▼
mediaservo-client (cockpit-side consumption orchestration)
  current Cargo deps: common + link + webrtc (no field/deck dependency yet)
```

Dependency direction is strictly one-way and acyclic: `field → webrtc + link` (plus common/media/codec runtime deps; no deck); `deck` is independent; `client` currently depends on common + link + webrtc.

## 1. Responsibilities of the Four SDKs

| SDK | crate | Responsibility | C ABI Prefix |
|-----|-------|----------------|--------------|
| **link** | `mediaservo-link` | frame_bus (two-sided frame bus + Registry), signal (WS signaling client), auth integration (reuses common PSK/JWT), dc (Phase 2, webrtc backend) | `mediaservo_link_*` |
| **field** | `mediaservo-field` | **Session SDK (D311 ruling B)**: push/pull (webrtc via mediaservo-webrtc, C12) + re-export link (SignalClient/FrameBus/auth); capture/record/playback live in mediaservo-deck directly — no deck dependency or re-export | `mediaservo_field_*` |
| **client** | `mediaservo-client` | **Consumption orchestration**: VideoRenderer (GPU interop), multi-session orchestration, Input Forward/telemetry bindings; current Cargo deps are common + link + webrtc (deck playback integration is design-state, not a current Cargo dependency) | `mediaservo_client_*` (batch-1b final form, 28 symbols, see note below) |
| **deck** | `mediaservo-deck` | source (camera/mic/desktop, GStreamer), codec (FFmpeg static), record (mux to disk), playback (replay/fast-forward) | `mediaservo_deck_*` |

> **client C ABI batch-1b final-form note (S6)**: the prefix was fully renamed `ms_client_*` → `mediaservo_client_*` (⚠ breaking,
> zero aliases). 28 symbols = free functions 5 (login as flattened-parameter form + strerror static text) · sessions 12 (new
> state/on_state state observation, wait_video pure wait, consume multi-stream form, error/last_error handle error slots
> — `mediaservo_client_error_t{struct_size,code,wire_code,retryable}` machine-readable bits) · consumers 3
> (consumer id/stats/close, each with an independent pump, no cross-impact) · control 8 (on_ack accumulating form + token, off_ack
> deregistration, ready_state/buffered_amount backpressure observation, producer_ids needed-form upgrade). ⊘ old forms kept one
> cycle (behavior preserved byte for byte): global last_error / first-stream consume_video / session union video_stats; the login
> config struct form is retired (struct kept one cycle). The list's source of truth =
> `bindings/c/mediaservo-client-c/include/mediaservo/client.h`
> (the ABI audit gate check-abi-drift unifies all four faces on the `mediaservo_<sdk>_` prefix).

## 2. deck Dual Form & Feature Slices

| Form | Delivery | Usage |
|------|----------|-------|
| **rlib static** | `mediaservo-deck` (full) | Standalone app use (capture+record+playback closed loop, no WebRTC) |
| **cdylib plugin** | `deck-full.so` (built separately) | Optional dlopen (only if standalone OTA upgrade / swappable implementation needs arise) |

D311 ruling B **cut the field→deck dependency and re-export**: field is the session SDK (webrtc + link); consumers needing capture/record/playback depend on `mediaservo-deck` directly. FFmpeg's default features still exclude `build-lib-openssl`, keeping deck compatible with BoringSSL-based WebRTC when both are linked by an application; `gate-no-deck.sh` guards that the dependency edge does not return.

## 3. Consumption Matrix

| Consumer | Dependency | Capabilities |
|----------|------------|--------------|
| Vehicle push integrator | `field` (+ `deck` if capture needed) | Push + signaling + frame bus; capture comes from deck directly (no deck re-export through field) |
| ROS nodes / frame subscription / pure control | `link` | Frame subscription, signaling, DC (zero media dependency) |
| Capture + record (local surveillance) | `deck` | Direct capture and record, no WebRTC |
| Push + record (same process) | `field` + `deck` (two direct deps) | Sessions (field) + codec/record-playback (deck); no field→deck edge |
| Cockpit app / tablet | `client` | Pull + render + control; deck playback integration is design-state |

## 4. Process Topology

- **Vehicle side, Phase 2 form** (rigid multiprocess, host supervisor orchestrates; the MVP is the single-process chain below): capture-worker (deck source → FrameBus) / push-worker (field subscribe → webrtc-sys push) / recorder-worker (Phase 2: link+deck encode-record) / control-worker (link only: signaling+DC+emergency). Process boundary = permission boundary = crash surface; control survives independently of media processes.
- **Cockpit side** (single process by default + FrameBus cross-process on demand): interactive terminal single process, multi-session; after pull+decode it publishes via FrameBus, third-party apps subscribe link-only.

## 5. FrameBus (link, two-sided)

- Frame metadata FlatBuffers (width/height/format/timestamps/**is_keyframe** + monotonic/epoch **dual clocks**) + raw pixel memory
- Semantics: latest-frame overwrite (immune to backlog/startup order); multiple subscribers consume independently
- Three scenarios share it: vehicle capture chain / cockpit decode distribution / ROS perception subscription

## 6. Conflict Discipline (continuing PIT-71, updated 2026-08-13)

1. FFmpeg static symbol isolation: deck's FFmpeg must not enable `build-lib-openssl`/`build-zlib` (verified: openssl absent by default → zero overlap with BoringSSL); field no longer depends on or re-exports deck (D311 ruling B; `gate-no-deck.sh`)
2. zlib/third-party: FFmpeg uses the system dynamic zlib; x264/openh264/opus intersections with the libwebrtc dependency set verified item by item
3. Capture goes GStreamer dynamic (D64 v4l2src) + Rust doesn't export symbols by default → zero overlap with BoringSSL
4. Plugin loading RTLD_LOCAL (GLOBAL forbidden); the main process exports no symbols (no -rdynamic); version handshake (dlopen/OTA mode only)
5. Link-conflict matrix in CI: field standalone / deck standalone / field + deck as separate direct dependencies (application links both) / field + webrtc; there is no field+deck-full static edge after D311

## 7. Application-Layer Consumers

| Application | Dependencies | Notes |
|-------------|--------------|-------|
| `mediaservo-host` | field + link (+optional deck plugin/workers) | Vehicle device supervisor (orchestrates workers), dogfooding the four SDKs |
| `mediaservo-client` | client SDK (lib + bin dual target) | Cockpit GUI (Tauri v2), the SDK's first consumer |
| `mediaservo-server` | common/webrtc (P2P relay) | Signaling + relay + SFU (C21: no coupling with the SDK) |

## 8. Binding System & Directory Layout

**Binding naming family** (D227): C=`-c`, C++=`-cxx`, Python=`-py` (dual backend: plain ctypes + pyo3 bottleneck), future Android=`-jni`. Bindings are created as each SDK lands (YAGNI).

```
crates/      → core+SDK+apps (link/field/deck/client SDK cores + the other 8 crates)
bindings/c/  → mediaservo-{link,field,deck,client}-c    (workspace member)
bindings/cxx/→ mediaservo-{link,field,deck,client}-cxx  (workspace member)
bindings/node/→ mediaservo-node                          (workspace member, napi-rs)
bindings/python/ → mediaservo_{link,field,deck,client}/ (not a cargo member, pure py)
```

For the link-conflict discipline and cross-language comparison tests (c/cxx/py/pyo3 asserting the same operation sequence), see spec §7, §11. For dependency-era semantics (build time vs runtime), see spec §15.

**CMake consumption faces (bindings-faces round)**: each domain ships one merged dual-language link face — real name `mediaservo-<sdk>-sdk`, ALIAS `mediaservo::<sdk>` which is THE consumer name in both tree and install states (the install Config contract; two-state-same-name discipline). The face carries the four BUILD_INTERFACE include roots (c/include + c/<domain> + cxx/include + cxx/<domain>), links the lane artifact handle (path + build order, single-sourced), and rpaths the artifact dir. No C++ standard attribute rides the face (the C++11 floor is a documented compatibility promise verified by `test-cxx`, ruling 8-B); the island-only conda libstdc++ workaround stays island-side (ruling 6-A). In-tree `find_package(mediaservo [COMPONENTS …])` resolves through the pinned `cmake/mediaservoConfig.cmake` fake; examples consume `mediaservo::client` directly (ruling 7-B — the old hand-rolled `mediaservo_client_sdk` shell is retired; the island mount additionally FATALs when the bindings gate is off). Two viewer-only faces, `mediaservo-c-sources` / `mediaservo-cxx-sources`, list the public headers (c: 5, cxx: 6 incl. the vendored `tl/expected.hpp`, ruling 5-A) in the IDE via `polyorch_header_face` with its disk↔table audit.

## 9. Future Extensions (Phase 3+)

- Video conference / live streaming / surveillance sub-scenario SDKs: scenario APIs layered over the field session surface (ConferenceSession etc.)
- Android JNI: unified C ABI (the mediaservo_* family) feeding thin Java/Kotlin wrappers (livekit JNI_OnLoad pattern)
- Python/C++ bindings: thin wrapper packages for link/field/deck/client each (release layer split as needed)

## 10. Key Technology Choices (argued)

| Item | Conclusion | Basis |
|------|------------|-------|
| DataChannel (Phase 2) | webrtc-rs (backend already exists, SFU e2e 4/4) | libdatachannel = fourth backend + C++ crash surface, excluded |
| Control channel | MVP goes server relay WS (implemented); DC is the Phase 2 low-latency enhancement | 07-protocols four-channel semantics unchanged |
| Capture implementation | GStreamer (D64 proven on all platforms, incl. Jetson CSI/RTSP) | webrtc-sys has no camera-capture bridge |
| Desktop capture | deck source backend: FFmpeg/GStreamer first; webrtc-sys desktop_capturer optional | The latter already exists (added by LiveKit) |
| Local recording (Phase 2) | Dual encoding (main/sub streams, industry NVR standard): recorder fixed high quality + push BWE-adaptive | A shared encode would let BWE pollute recording quality |
| FFmpeg backend | No openssl/network features (local processing needs no HTTPS) → zero symbol overlap with BoringSSL | PIT-71 conflict root resolved (D231) |

## 11. Evolution Roadmap

| Phase | Scope |
|-------|-------|
| **MVP** | link + field + deck[source] (push chain: capture→FrameBus→webrtc-sys→SFU); host single-process composed chain proven |
| **Phase 2** | deck lands (source/codec/record/playback) as an independent crate; recorder-worker (dual encode); link matrix in CI; field remains session-only per D311 |
| **Phase 3** | client SDK consumer delivery (rendering/multi-session); cockpit FrameBus publishing; binding system lands (c/cxx + node; Python wrapper); Android JNI |

## 12. Dependency-Era Semantics (build time vs runtime)

| Dependency | Build time | Runtime |
|------------|-----------|---------|
| link (rlib) | Statically merged into the field binary | Self-contained (zero extra .so, pure Rust) |
| deck (rlib) | Linked only when the application depends on mediaservo-deck directly (no field→deck edge) | Rust code self-contained; **GStreamer system libraries are a runtime environment dependency** (not a crate) |
| webrtc (.a + BoringSSL) | Statically merged | Self-contained |
| deck-full.so (optional plugin/OTA) | Not linked | Loaded at runtime in OTA mode only |

**Deployment form**: field is a session SDK (link + webrtc); applications that also need capture/record/playback link mediaservo-deck directly. Where deck is linked, **GStreamer system libraries are a runtime environment dependency**; the field+libwebrtc path itself has no GStreamer dependency.

## 13. deck vs codec (not a replacement, D229)

deck depends on codec (facade); the codec engine stays independent — no merger. If deck absorbed codec, the lower abstraction would depend back on the upper SDK (layer inversion). Precedent: FFmpeg's own split libraries (libavcodec engine / libavformat+libavdevice wrappers — deck's record/playback exactly plays the latter pair's role). deck = the media-processing layer above codec, absorbing the layer's semantics but not its implementation.

## Wire evolution note (0.2.0-rc.1)

The link layer owns the canonical topic catalog, MSF1 v1 envelope, iceoryx2 service attributes and
version/capability errors (`VersionMismatch`, `MissingAttributes`, `UnsupportedMinor`,
`UnsupportedFlags`); consumers (Sdk C/C++/Python/Node, host, diag, examples/tools) must use catalog
helpers and treat pixel `video/raw/<id>` as MSF1 v1 I420 only. JSON/telemetry/control/diag topics stay
`wire.major=0`. See `docs/modules/21-link-ipc.md` for the contract and `31-upgrade-migration.md` for
token renewal/rollback.
