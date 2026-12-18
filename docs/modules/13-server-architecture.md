# 13. Server Architecture

> Status: implemented surface + design-state notes (updated 2026-12-16)
> Related decisions: D86-D91, D98-D101, D118, D197, D298 + main doc reference: [architecture doc](../architecture.md) §2, §10
> Canonical status vocabulary: implemented / design-state / planned.

## 13.1 Overview

mediaservo-server is the Phase 1 MVP's central relay node, handling three responsibilities: signaling relay, media forwarding, and operational monitoring. The Server never decodes or re-encodes video frames — pure RTP packet forwarding with latency overhead capped at 30ms.

```
Host (macOS/Linux/Windows)
  │ WebRTC push (RTP/SRTP)
  │ Signaling (WS /ws, JSON SDP/ICE)
  ▼
mediaservo-server
  ┌──────────────────────────────────────┐
  │  Signaling Relay (axum WS)           │
  │  /ws endpoint, JSON SDP/ICE relay    │
  │  room management, PSK auth           │
  ├──────────────────────────────────────┤
  │  Relay Engine                        │
  │  Host PC ↔ Remote PC track bridging  │
  │  pure forwarding, no transcoding —   │
  │  no decode, no re-encode             │
  ├──────────────────────────────────────┤
  │  Monitoring                          │
  │  /health /ready /metrics             │
  │  session stats, rate limiting        │
  ├──────────────────────────────────────┤
  │  Web UI (React 18 + @mediaservo/ui)  │
  │  Ops panel: device list, session     │
  │  monitoring                          │
  ├──────────────────────────────────────┤
  │  Auth (HS256 JWT + role RBAC)        │
  │  accounts.yaml users, PSK pre-shared │
  │  key, device pubkey enrollment       │
  └──────────────────────────────────────┘
  │ WebRTC forward (RTP/SRTP)
  │ Signaling (WS /ws, JSON SDP/ICE)
  ▼
Remote (macOS/Linux/Windows)
  decode + render + RTCDataChannel control
```

## 13.2 Core Components

| Component | Responsibility | Decisions |
|-----------|----------------|-----------|
| Signaling Relay | WebSocket /ws; relays SDP/ICE between Host and Remote, never modifying content | D52, D118 |
| Relay Engine | WebRTC track bridging: Host push ingest → Remote pull forward | D86, D118 |
| Room Manager | Single-room create/join/leave, room state management (DashMap) | D86 design |
| Auth | PSK auth (hot-rotatable admin API) + HS256 JWT issuance + roles (viewer/operator/admin/dispatcher) + device pubkey enrollment | D88, D100, D298 |
| Monitoring | /health + /ready (503 when worker unhealthy) + /stats + /metrics + session stats | D86, D99 |
| Web UI | React 18 + internal `@mediaservo/ui` + lucide-react + CSS Modules, ops management panel (D197; D87 only applies to client GUI) | D197 |

**Relay Engine core principle** (Phase 1): the Server never decodes or re-encodes video frames. The relay engine does track bridging at the RTP level, forwarding RTP packets directly between two RTCPeerConnections. Latency overhead ≤30ms.

### 13.2.1 mediasoup SFU Integration (Phase 3 implemented)

The mediasoup SFU replaces the Phase 1 same-process RTCPeerConnection bridge, improving media forwarding efficiency for multi-participant scenarios (see [module 33](33-sfu-mediasoup-integration.md)).

**Architecture**:

```
mediaservo-server (Rust)
  ├── Signaling Relay (axum + SignalHandler)
  │     SDP adapter → mediasoup parameter conversion
  │
  ├── Mediasoup Manager (mediasoup-rust FFI)
  │     ├── Worker management (1 worker per server process)
  │     │     └── crash recovery: worker restarted within 5s of SIGKILL
  │     ├── Router (1 per room)
  │     │     └── codec negotiation: H.264/VP9, simulcast branches
  │     ├── WebRtcTransport (per participant)
  │     │     └── ICE/DTLS management, inherits the Router's certificate
  │     ├── PlainTransport (per non-WebRTC stream)
  │     │     └── RTMP/SRT push ingest
  │     ├── Producer (created by Host)
  │     │     └── RTP tracks: video (H.264/VP9) + audio (Opus)
  │     └── Consumer (created by Remote)
  │           └── Subscribes to a specified Producer in the Router
  │
  └── Monitoring (`/health`, `/ready`, `/stats`, `/metrics`; no bundled Prometheus/Grafana stack)
```

**Key entity flow**:

```
Host push:
  Host → Signaling → SDP adapter → mediasoup::Transport::createProducer()
  → Router registers Producer{track_id, kind, rtp_parameters}

Remote pull:
  Remote → Signaling → SDP adapter → mediasoup::Transport::createConsumer(producer_id)
  → Router::pipeTransport() forwards RTP → Consumer outputs to Remote
```

**Crash recovery**: the mediasoup Worker is supervised by the Manager and auto-restarts within 5s of a crash. On restart:
1. Rebuild the Worker → rebuild the Router → notify all participants to renegotiate SDP
2. Participants re-createOffer/answer → rebuild Producer/Consumer
3. The signaling layer stays transparent — participants only perceive a brief ICE restart

## 13.3 Technology Stack

| Component | Choice | Rationale |
|-----------|--------|-----------|
| HTTP/WS framework | axum 0.7 | WS in-process; JWT middleware shared |
| Database | None — file-based YAML state (`accounts.yaml`, `devices.yaml`, `server.yaml`) | No SQL database or migration framework in the current server |
| Config | serde_yaml + env-var override | Sensitive values (JWT_SECRET) injected via env |
| Logging | tracing + tracing-subscriber (JSON stdout); oxmgr `run/logs/*.{out,err}.log` | Retention handled by the server-diag janitor (see module 35) |
| Metrics | `mediaservo_*` counters/gauges via GET /metrics | Prometheus text format; no bundled Grafana stack |
| SFU metrics | mediaservo metrics + mediasoup observer | SFU Worker/Router/Transport/Producer/Consumer metrics |
| Middleware | tower-http (trace; CORS via reverse proxy; rate-limit on login/exchange only) | Production-grade HTTP middleware |
| Auth | jsonwebtoken HS256 + `accounts.yaml` (SHA-256 hash currently; security debt) | Self-contained tokens, no external auth service; OIDC platform mode is design-state (D298) |
| Web UI | React 18 + internal `@mediaservo/ui` + lucide-react + CSS Modules | See D197 and `www/apps/admin/package.json` |

## 13.4 Rooms & Relay

The Server uses a simple room model. A room contains one Host (pusher) and one or more Remotes (pullers).

```
Room {
  id: String (UUID v4),
  host: Option<RTCPeerConnection>,
  remotes: Vec<RTCPeerConnection>,
  created_at: Instant,
  status: Waiting | Relaying | Closed,
}
```

Host joins → Waiting. A Remote joins → Relaying. The Remote leaves → Waiting. All participants leave → Closed.

## 13.5 Authentication

Two layers of auth:

1. **PSK (Pre-Shared Key)**: validated at WebSocket connect; all clients (Host/Remote) share one PSK. Persisted in `server.yaml` (seeded from deployment config/env); an admin-only `GET/POST /api/admin/psk` endpoint performs a hot rotation and writes back `server.yaml` (8-128 characters, no whitespace).

2. **JWT**: `accounts.yaml` stores accounts (SHA-256 hash currently — security debt); HS256 JWTs with roles `viewer`/`operator`/`admin`/`dispatcher`. Routes are `/api/auth/login` (12h hardcoded TTL) and `/api/auth/exchange` (API-key exchange, `api_token_ttl_secs`); there is no refresh/revoke endpoint — revoking an API key blocks future exchanges while issued JWTs expire naturally. `jwt_secret` and `admin_jwt_secret` must match for account auth to take effect. Platform mode is OIDC design-state (D298).

## 13.6 Observability

| Endpoint | Purpose | Notes |
|----------|---------|-------|
| GET /health | Liveness probe | Lightweight, returns 200 OK only |
| GET /ready | Readiness probe | Returns 503 when the SFU worker is unhealthy |
| GET /stats | Runtime stats summary | Connection/relay/session snapshot |
| GET /metrics | Prometheus endpoint | `mediaservo_*` series from `crates/mediaservo-common/src/metrics.rs` |

Logs are written as JSON to stdout/stderr and captured by oxmgr into `run/logs/*.{out,err}.log` (not docker logs); the server-diag janitor applies retention caps. tower-http TraceLayer injects a traceId into every request. Host also exposes `/health`, `/ready` and `/metrics`.

## 13.7 State Machine

```
INIT → WAITING (awaiting Host+Remote join) → RELAYING (forwarding) → WAITING (Remote left)
  │                                                                      │
  └── shutdown ──────────────────────────────────────────────────────────┘
```

## 13.8 Deployment

Current shipped topology: one deploy-tree container running `mediaservo-server` + caddy + oxmgr (see module 34 `docker-compose.yml`); there are no Prometheus/Grafana services in the compose file.

```
docker-compose.yml:
  mediaservo-server   # deploy tree: server + caddy + oxmgr PID1
```

`server.yaml` configures ports, PSK, JWT secrets and TLS; sensitive values are injected via env vars at deployment. Persistent state lives in four named volumes (data, recordings, logs, diag; exact names in module 35).

## 13.9 Phase Evolution

| Phase | Architecture | Notes |
|-------|--------------|-------|
| Phase 1 | Single binary (axum + relay in one process) | Signaling, forwarding, monitoring unified, ~800 lines |
| Phase 2 | mediasoup SFU integration | Multi-participant SFU relay, worker management, crash recovery <5s, SDP adapter |
| Phase 2+ | Multi-node scaling | The relay scales horizontally independently; signaling splits into its own service |

## 13.10 Cross References

- Signaling protocol and message formats: [signaling architecture](10-signaling-architecture.md)
- Overall three-layer architecture: [architecture doc](../architecture.md) §2
- Deployment forms: [deployment modes](02-deployment-modes.md)
- Host-side capture and push: [client & host](03-client-host.md)

## 13.11 Floor Control Module (2026-11-09)

`crates/mediaservo-server/src/floor/` landed with the talkservo-port plan: a connection registry (per-connection floor delivery keyed by `conn_id`), a per-room single-writer reducer wrapper around the pure `FloorState`, and per-room policy (default OFF). Kind-gated dispatch, authz, timers, and media reconcile land with the P2 slice — see [26-room-model.md](26-room-model.md).

## On-demand server wiring

- Floor owns mediasoup `producer.pause`/`producer.resume` exclusively; on-demand
  demand never writes producer pause/resume. The floor watchdog exempts dormant
  on-demand peers from `media_missing` and re-arms on activation; repeated Failed
  acks keep the first media-grace deadline instead of extending it.
- A connection-level owner registry maps `producer_id`/`consumer_id` to the owner
  connection (mode, negotiated protocol). `consumer_id` is the primary key for
  consumer cleanup (CloseConsumer/ConsumerClosed, disconnect, DownstreamGone,
  producer close) via one unified remove path; floor pause-fail producer close
  also runs the unified hub cleanup, and WS disconnect unregisters the hub
  connection in every build (including stub/no-SFU).

On-demand (`on_demand`) server wiring uses the connection owner registry above.
