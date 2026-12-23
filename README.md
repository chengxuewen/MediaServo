# MediaServo

MediaServo — Real-Time Media Servo Platform (MediaServo Platform). A standalone video/media service platform centered on servo-driven "precision, low latency, responsiveness", covering surveillance camera ingest and recording/playback (NVR), video conferencing, remote desktop, teleoperation, live streaming push/pull, and more. Can be deployed standalone or embedded into third-party platforms as a Docker module.

## Feature Scope

- **Remote desktop**: screen capture, GPU encoding (H.264/H.265), input injection, <100ms latency
- **Video conferencing**: multiparty audio/video calls, SFU/MCU, screen sharing
- **Streaming push/pull**: RTMP/HLS/SRT ingest and distribution, live transcoding
- **Surveillance ingest**: ONVIF/GB28181 camera discovery and stream management
- **WebRTC teleoperation**: low-latency video + DataChannel control (vehicles/robots)
- **Vehicle streaming**: vehicle cameras push to cloud / in-cabin pull

## Architecture

```
┌──────────────────────────────────────────────┐
│           MediaServo Backend Services        │
│   User mgmt · Access control · License · Signaling │
└──────────────────┬───────────────────────────┘
                   │ REST / WebSocket
    ┌──────────────┼──────────────┐
    ▼              ▼              ▼
┌──────────┐ ┌──────────┐ ┌──────────────┐
│  Client  │ │   Host   │ │ Embedded/Module │
│ (GUI)    │ │(headless)│ │ Platform module │
│ Operator │ │ Remote   │ │              │
└──────────┘ └──────────┘ └──────────────┘
```

- **Client**: full-featured desktop GUI application (Tauri v2); can control others and be controlled
- **Host**: headless daemon, suited for edge devices/servers/vehicles; purely produces media streams
- **Microkernel + plugins**: mediaservo-common as the microkernel; domain features loaded as plugins
- **Auth dual mode**: standalone deployment uses file-based `accounts.yaml` + HS256 JWT; as a third-party platform module, delegates to an external OIDC provider (D298 supersedes the D57 gRPC/LDAP design; platform mode is design-state)

See [`docs/architecture.md`](docs/architecture.md).

## Tech Stack

- **Native layer**: Rust (edition 2024), WebRTC backends webrtc-sys (libwebrtc primary) / webrtc-rs / stub; str0m is planned for Phase 2+
- **Bindings layer**: napi-rs (Node.js), C/C++ FFI (statically linked into the host app)
- **Signaling**: WebSocket (Phase 1); MQTT 5.0 is an evaluation trigger clause only (D289/F13 revising D74), not a default dual-track
- **Transport**: RTP/RTCP, SRT, WebRTC DataChannel
- **Internal protocol**: FlatBuffers (zero-copy, multi-language)

## Development Status

12-crate workspace (23 workspace members including bindings/examples/tools), WebRTC backends webrtc-sys / webrtc-rs / stub (str0m planned), codec three backends (stub+FFmpeg+GStreamer), Docker/CI/DevContainer in place. Per-module status and design-state notes are indexed in [`docs/modules/README.md`](docs/modules/README.md).

## Build & Development

Unified CLI entry point (available after bootstrap):

```bash
./mediaservo.sh -h            # All subcommands (Windows: mediaservo.bat)

# Verb × target matrix (target: server | host | client | all)
./mediaservo.sh build         # Build all (host/client native + server Docker)
./mediaservo.sh build host    # Host side only (alias: build-host)
./mediaservo.sh build server  # Server only (alias: build-server)
./mediaservo.sh up --env dev  # Start dev server container (idempotent, auto-injects ANNOUNCED_IP); prod: up --env prod
./mediaservo.sh up --announced-ip 10.144.0.3  # Explicit container announced address (overrides auto-detect; multiple values comma-separated —
                                  # containers only honor a single announced address, first IP wins; multiple addresses require bare-metal run)
./mediaservo.sh build server --native  # Bare-metal compile server (pixi toolchain, needs network for meson wraps; multi-IP announce takes effect at run stage)
# (B7 retired the run/test example verbs — dev-example lanes: cxx `build example` + run the artifact in target/examples/bin/, rs `cargo run -p examples --example <name>`, py `python3 examples/py/<name>.py`; server/host instance commands: <prefix>/bin/<brand>-server start|stop|restart <prefix>; probes: status server | logs server)
# host run CLI wrapper removed (D266) — deployed instance: systemctl --user start oxmgr-<brand>-host.service / <prefix>/bin/mediaservo-host start <prefix>;
# dev: target/debug/mediaservo-host init . && token issue --all . && start . (clear iceoryx2 residue first)
./mediaservo.sh stop server   # Unknown verb since B7 (E3 hint + exit 2) — instance: <prefix>/bin/<brand>-server stop <dir>; containers: mediaservo down
./mediaservo.sh stop host     # Unknown verb since B7 (D266 removed the wrapper; E3 hint + exit 2) — manual: systemctl --user stop oxmgr-<brand>-host.service / <prefix>/bin/mediaservo-host stop <prefix>
./mediaservo.sh logs server    # Server logs (default bare-metal target/server-native.log; --env dev/--mode compose container logs; --native explicit)
./mediaservo.sh down --env dev && ./mediaservo.sh up --env dev   # Restart dev server (clear old then start; config changes take effect)
./mediaservo.sh logs host     # Host logs (/tmp/mediaservo-host.log)
./mediaservo.sh e2e sfu       # e2e_sfu regression (suites: sfu push ui host package brand bindings client smoke; prereq per suite)
./mediaservo.sh status server  # Health probe (default bare-metal native — pid+port+announced; --mode compose/--env dev container health; exit 0/1/2)
./mediaservo.sh status host    # Push processes + gateway 17980 + instance logs (C38 layer 2); environment diagnostics see doctor
./mediaservo.sh config validate   # Config validation (bash arm; serde_yaml via mediaservo-gates)
./mediaservo.sh clean         # Clean build artifacts (keeps cargo-cache volume); clean --all clears everything
./mediaservo.sh deploy host  # Assemble+deploy to prefix (--prefix required; brand via MEDIASERVO_BRAND; vehicle /opt/mediaservo-host); deploy bindings same
./mediaservo.sh package host|bindings  # dist/ dual-package release (D-H13): mediaservo-host-<ver>.tar.gz + mediaservo-sdk-<ver>.tar.gz (each tar has a versioned top-level dir + CHANGES.md = verbatim copy of repo-root CHANGELOG.md, human-readable update log for consumers)
```

> client target is registered (build works); up/down/restart/logs client pending skeleton completion.

First use: `source bootstrap.sh` (Linux/macOS) or `bootstrap.bat` (Windows).

IDE (VS Code + CMake Tools): just configure — a first-configure failure auto-writes `.vscode/settings.json` with the pixi cmake path (PolyOrch bootstrap, D48); the committed presets (`cmake --preset default|bindings|host|server|all`) drive the assembly tree; examples are the F25 `-DMEDIASERVO_BUILD_EXAMPLES=ON` route (plain shell or `mediaservo.sh build example`).
Windows: planned, not yet supported (win-64 is not declared in pixi.toml platforms; bootstrapping per `docs/modules/25-abi-baseline.md` §10.4 ticket O4 once a customer list materializes).

## License

## FrameBus wire contract (0.2.0-rc.1)

Canonical `video/raw/<id>` carries MSF1 v1 only (36B FrameMeta + MSF1 extension/TLV, I420-only),
with catalog single-source topic names, iceoryx2 service attributes, token/caps wire-version gates,
read-only publisher probing, and single-write direct-to-SHM publish. Legacy `video/raw/v1/<id>`,
`dialect_topic` and dual publish are retired; old v0-only tokens need `host token renew <dir>` and
JSON/telemetry/control/diag topics remain `wire.major=0`. See `docs/modules/21-link-ipc.md` and
`docs/modules/31-upgrade-migration.md`.

Apache 2.0
