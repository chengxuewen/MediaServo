# MediaServo Module Documentation Index

> Updated: 2026-12-16 | Canonical status vocabulary: **implemented / design-state / planned**.
> Use the numeric order for the main product reference sequence; `development/` holds engineering workflows and `video-conference/` is a historical pre-D126 snapshot.

## Core product reference (00-35)

| Doc | Title | Notes |
|-----|-------|-------|
| [00-overview.md](00-overview.md) | Product Reference Documentation | Index, status vocabulary, overview |
| [01-product-capabilities.md](01-product-capabilities.md) | Product Capability Overview | Seven capability areas |
| [02-deployment-modes.md](02-deployment-modes.md) | Deployment Modes | Embed / Sidecar / Standalone / Platform module |
| [03-client-host.md](03-client-host.md) | Client & Host | Dual application model |
| [04-sdk-layers.md](04-sdk-layers.md) | SDK Layers & Architecture | link / field / client / deck (D311) |
| [05-auth-permissions.md](05-auth-permissions.md) | Auth & Permissions Reference | Local accounts + OIDC platform contract |
| [06-plugin-system.md](06-plugin-system.md) | Plugin System & Trait Design | Design-state |
| [07-protocols.md](07-protocols.md) | Protocols & Communication Reference | WS, WebRTC backends, MQTT trigger clause |
| [08-pipeline-model.md](08-pipeline-model.md) | Pipeline Model & Trait Design | Unified media extraction model |
| [09-transport-architecture.md](09-transport-architecture.md) | Transport Architecture & Trait Design | Transport abstractions |
| [10-signaling-architecture.md](10-signaling-architecture.md) | Signaling Architecture | Relay signaling and room protocol |
| [11-napi-binding.md](11-napi-binding.md) | NAPI Binding — Node.js API | Node binding design |
| [12-recording-playback.md](12-recording-playback.md) | Recording & Playback Architecture | Recording/playback design |
| [13-server-architecture.md](13-server-architecture.md) | Server Architecture | Implemented surface + design-state notes |
| [14-remote-architecture.md](14-remote-architecture.md) | Remote Application Architecture | Remote/cockpit app |
| [15-component-architecture.md](15-component-architecture.md) | Component Architecture | Design-state (D126-D134) |
| [16-admin-dashboard.md](16-admin-dashboard.md) | Admin Dashboard | React 18 + internal UI package |
| [17-webrtc-crate.md](17-webrtc-crate.md) | WebRTC Crate — mediaservo-webrtc | WebRTC abstraction |
| [18-codec-crate.md](18-codec-crate.md) | Codec Crate — mediaservo-codec | Stub / FFmpeg / GStreamer |
| [19-tls-cors-configuration.md](19-tls-cors-configuration.md) | TLS Reverse Proxy & CORS Configuration | Caddy or built-in rustls |
| [20-sdk-api-contract.md](20-sdk-api-contract.md) | SDK Interface Contract | link / field / client / deck |
| [21-link-ipc.md](21-link-ipc.md) | Link IPC Design | Bus / registry / permissions / tokens |
| [22-field-guide.md](22-field-guide.md) | Field SDK Usage Guide | Vehicle-side push |
| [23-binding-guide.md](23-binding-guide.md) | Binding Matrix Usage Guide | link/deck/field/client × C/C++/Python/Node |
| [24-app-branding.md](24-app-branding.md) | Application-Layer Branding Guide | Branding boundaries |
| [25-abi-baseline.md](25-abi-baseline.md) | SDK Artifact ABI Compatibility Baseline | ABI baseline and plan |
| [26-room-model.md](26-room-model.md) | Room Model | talk / meet / desk / view / ctrl |
| [27-error-model.md](27-error-model.md) | Error Model | Wire error codes + design layers |
| [28-security-architecture.md](28-security-architecture.md) | Security Architecture | Current auth/security notes + planned hardening |
| [29-operations.md](29-operations.md) | Operations — Ops Design | Current metrics/logs/backup/network |
| [30-testing-strategy.md](30-testing-strategy.md) | Testing Strategy | Test layers and gates |
| [31-upgrade-migration.md](31-upgrade-migration.md) | Upgrade & Migration | File-based state and upgrade paths |
| [32-ci-cd-pipeline.md](32-ci-cd-pipeline.md) | CI/CD Pipeline | Current workflows and jobs |
| [33-sfu-mediasoup-integration.md](33-sfu-mediasoup-integration.md) | SFU — mediasoup Integration | mediasoup 0.24.1 / sys 0.14.1 |
| [34-site-deployment.md](34-site-deployment.md) | Site Deployment Manual | Offline production image |
| [35-container-ops-manual.md](35-container-ops-manual.md) | Container Image Operations Manual | Day-2 container operations |

## Development workflows (`development/`)

| Doc | Title |
|-----|-------|
| [development/docker-workflow.md](development/docker-workflow.md) | Docker Development Workflow |
| [development/frontend-split-deploy.md](development/frontend-split-deploy.md) | Frontend-Split Deployment & Operations Manual |
| [development/macos-dev-workflow.md](development/macos-dev-workflow.md) | macOS Development Workflow |
| [development/sfu-verification.md](development/sfu-verification.md) | mediasoup SFU Verification Guide |
| [development/troubleshooting.md](development/troubleshooting.md) | Troubleshooting Guide |

## Historical snapshot (`video-conference/`)

The `video-conference/` set was written on 2026-07-16 before D126-D155 (pre-D126). It references
retired crate names (`mediaservo-conference`, `mediaservo-core`, `mediaservo-service`) and a gRPC
signaling design; treat it as a historical design snapshot only. Current contracts live in
[docs/architecture.md](../architecture.md), [07-protocols.md](07-protocols.md),
[10-signaling-architecture.md](10-signaling-architecture.md), and [33-sfu-mediasoup-integration.md](33-sfu-mediasoup-integration.md).

| Doc | Title |
|-----|-------|
| [video-conference/README.md](video-conference/README.md) | Video-Conference Module Reference (historical) |
| [video-conference/architecture.md](video-conference/architecture.md) | Video Conference Architecture (historical) |
| [video-conference/api.md](video-conference/api.md) | Conference SDK API Reference (historical) |
| [video-conference/signaling.md](video-conference/signaling.md) | Video Conference Signaling Protocol (historical) |
| [video-conference/data-model.md](video-conference/data-model.md) | Data Model (historical) |
| [video-conference/deployment.md](video-conference/deployment.md) | Video Conference Deployment Reference (historical) |
| [video-conference/sfu-config.md](video-conference/sfu-config.md) | SFU Configuration & Tuning (historical) |
