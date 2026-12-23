# Operations — Ops Design

> Status: current implementation notes + future design labels (updated 2026-12-16) | Consolidates: D99 + D-OPS-01~10 + D111 | Created per doc-audit CR4

## Logging Strategy (current implementation)

| Component | Format | Output | Level |
|-----------|--------|--------|-------|
| Host | JSON (tracing-subscriber) | stdout/stderr; oxmgr writes `run/logs/*.{out,err}.log` | info |
| Server | JSON (tracing-subscriber) | stdout/stderr; oxmgr writes `run/logs/*.{out,err}.log` | info |
| Remote | JSON (tracing-subscriber) | stdout | info |

- tracing span: one span per request/WS connection, trace_id threading through
- Logs are oxmgr-managed files (`run/logs/*.{out,err}.log`), **not** collected by the Docker logs driver. Retention is capped by the in-container server-diag janitor/config (bytes/generations/quota/TTL; see module 35).
- Future (not implemented): OpenTelemetry OTLP collector, Loki/Promtail, Docker-log aggregation.

## Metrics (current implementation)

The Server exposes `/health`, `/ready` (503 when the SFU worker is unhealthy), `/stats`, and `/metrics`; the Host exposes `/health`, `/ready`, and `/metrics`. The `/metrics` endpoint serves the `mediaservo_*` series defined in `crates/mediaservo-common/src/metrics.rs`:

| Metric | Type | Description |
|--------|------|-------------|
| `mediaservo_active_connections` | gauge | Active connections |
| `mediaservo_relayed_bytes` | counter | Relayed media bytes |
| `mediaservo_signaling_latency_us` | histogram | Signaling latency in microseconds |
| `mediaservo_error_count` | counter | Error count |
| `mediaservo_rooms_active` | gauge | Active room count |
| `mediaservo_component_status` | gauge | Component status (0=stopped, 1=running, 2=degraded) |

There are no `mediaservo_fps_current`, `mediaservo_cpu_pct`, or `mediaservo_mem_mb` series today; CPU/memory/fps are not exported by the server metrics surface. Whether `/metrics` is exposed beyond localhost must be controlled by the reverse proxy/firewall.

## Alerts (current status + proposed rules)

No Prometheus/Alertmanager deployment or alert configuration is shipped in `deploy/` or `docker/`; dashboards/alerts are not part of the current container stack. Proposed rules to build against the real series above:

| Proposed alert | Condition | Severity |
|----------------|-----------|----------|
| ComponentUnhealthy | `mediaservo_component_status == 0` | critical |
| NoActiveRooms | `mediaservo_rooms_active == 0` (1min) | warning |
| SignalingLatencyHigh | `mediaservo_signaling_latency_us` high (5min) | warning |
| ErrorRateHigh | `mediaservo_error_count` increasing | warning |

## Alert Notification

Not implemented in the current repository (no Slack webhook or SMTP configuration exists in `deploy/`/`docker/`). Future design may add Slack/email/PagerDuty channels; until then operators poll `/health`/`/ready` or their own monitoring.

## TLS

- Shipped container stack: Caddy terminates HTTPS in front of `mediaservo-server:9800` (see module 34).
- Built-in TLS: set `tls.cert_path`/`tls.key_path` in `server.yaml`; the Server binds `axum-server` + `rustls` directly (detailed in module 19).
- Certificate rotation/ACME is operator/proxy-managed; built-in automatic ACME is not implemented.

## Backup (current implementation)

There is no SQL database or `session_state.json` backup path. Persistent state is file/volume-based:

- Four named Docker volumes: data, recordings, logs and diag (exact brand-prefixed names and mapping in module 35).
- Backup: tar the volume data (or run the image's volume backup flow); restore follows module 35 §7.1 (roles/PSK/JWT roll back to the snapshot; later changes are lost).
- Also back up deployment secrets/config (`server.yaml`, signing keys/identity) per module 35.

## Capacity Planning

| Deployment size | Rooms | Peers | CPU | RAM | Disk |
|-----------------|-------|-------|-----|-----|------|
| Small (memory measured) | 10 | 20 | 2 cores (estimate) | 512 MiB `mem_limit` (measured peak 56.81 MiB) | 20 GiB preflight minimum (module 35) |
| Medium (estimated, unmeasured) | 50 | 100 | 4 cores | 4 GB | 50 GB |
| Large (estimated, unmeasured) | 200 | 500 | 8 cores | 8 GB | 200 GB |

> Small-tier memory is measured; CPU and Medium/Large rows are unmeasured estimates. Re-run the load harness before quoting larger tiers. Preflight in module 35 requires a data volume of at least 20 GiB.

## Resource Budget

Phase 1 resource estimates (to be refined with profiling data):

| Component | CPU | RAM | Disk | Network uplink |
|-----------|-----|-----|------|----------------|
| Host (720p H.264) | ~2 cores | ~500MB | ~50MB | 2-5 Mbps |
| Host (1080p H.265) | ~3 cores | ~800MB | ~50MB | 1-3 Mbps |
| Remote decode | ~1 core | ~300MB | ~20MB | — |
| Server (signaling) | ~0.5 core | ~200MB | ~100MB | — |
| GPU encoder (NVENC) | — | ~200MB VRAM | — | — |

> Note: the above are Phase 1 estimates, to be refined with profiling data.

## Network Planning

Port allocation:

| Service | Port | Notes |
|---------|------|-------|
| Server API/WS | 9800 TCP | HTTP/WS; shipped stack publishes 443 via Caddy |
| Host signaling WS | configurable | WebSocket signaling / local host config page |
| SFU media | 20000 UDP | mediasoup WebRtcServer single port |
| Legacy PlainTransport | 40000-40100 UDP | rollback/legacy path only |

> TURN/STUN and a wide 49152-65535 ephemeral range are not part of the current shipped SFU topology; open only `20000/udp` for media forwarding (plus legacy 40000-40100 if needed for rollback).

Bandwidth reference:
- 720p@30 H.264: ~2-4 Mbps
- 1080p@30 H.265: ~1.5-3 Mbps
- Signaling channel: <50 Kbps
- RTCDataChannel control: <10 Kbps

## System Resource Limits

systemd unit template example:

```ini
[Service]
MemoryMax=1G
CPUQuota=200%
TasksMax=512
```

### Docker Resource Limits (compose)

> Related: D208 build optimization, container-build-rework B3.4/R13/R18 | Created per doc-audit M6

**B3.4 tree-packaged prod image** (`docker-compose.yml`): the single container
runs the whole deploy tree (mediaservo-server + caddy + oxmgr PID1) — caddy is no
longer a separate proxy service (R12 retired). Resource policy per R13=C:

| Item | value | rationale |
|------|-------|-----------|
| `mem_limit` | `${MEM_LIMIT:-512m}` (R18 measured) | host protection; Small-tier peak ×1.3 round-up 512MB |
| CPU | **unset** | RTP bursts free (R13); no cpus/NanoCpus quota |

`mem_limit` is the container-level field (works under plain `docker compose up`,
unlike `deploy.resources` which only applies in Swarm). The R8 smoke asserts
`HostConfig.Memory > 0` AND `HostConfig.NanoCpus == 0` (R9).

**R18 load-test method (user-ruled A) — EXECUTED 2026-11-18**: Small tier
(10 rooms/20 peers, 720p H.264 ~2Mbps), steady 10min + burst 2min, cgroup
`memory.peak` / `docker stats` 5s sampling; `mem_limit` = measured peak ×1.3
round-up to 512MB. Pass = no OOM + /health green. Harness:
`scripts/r18-load-harness/` (mediasoup-client + playwright headless chromium,
fake 720p y4m video; each room = 1 host producer + N remote consumers; the
server runs host-networking for reliable WebRTC ICE). The pre-existing
`e2e-sfu-consume.cjs` / `e2e-bitrate-probe.cjs` are single-stream functional
E2E, not load generators — the harness fills that gap.

**R18 measured result (`mediaservo-server:0.1.3`, 8-core host)**:

| Phase | Peers | Out (aggregate) | In (aggregate) | Notes |
|-------|-------|-----------------|----------------|-------|
| idle | 0 | — | — | steady 24.67 MiB, boot cgroup peak 28.35 MiB |
| steady 10min | 10 prod + 10 cons | 16.42 Mbps | 16.27 Mbps | 720p, all transports connected |
| burst 2min | 10 prod + 20 cons | 14.75 Mbps | 28.69 Mbps | forwarding doubled (30 peers) |

- `docker stats` peak **52.74 MiB**; cgroup `memory.peak` **56.81 MiB** (authoritative).
- `mem_limit` = ⌈56.81 × 1.3 / 512⌉ × 512 = **512 MiB** (the 512MB round-up floor;
  ~9× headroom over the measured peak). No OOM; /health green throughout.
- **Achieved bitrate caveat**: per-peer ~1.5–1.6 Mbps avg (target 2 Mbps) — the
  8-core host CPU-contends 10 software H.264 encoders + 10–20 decoders, so
  libwebrtc adapts bitrate down. The memory footprint is dominated by the
  per-peer transport/producer/consumer object graph (bitrate-independent), so
  the 512 MiB ceiling holds at full 2 Mbps; re-measure on the production host
  for larger tiers (medium 50 rooms/100 peers, large) per §Capacity Planning.

**dev environment intentionally unlimited**: the ssh-resident dev container
(`dev up`, builder image) sets no limits — it bears `cargo build` (mediasoup-sys
meson/ninja C++ compilation, PIT-11/33); limits would OOM-kill the build. (The
legacy build-based `docker-compose.dev.yml` retired with the embedded line.)

**How to adjust**: set `MEM_LIMIT` in `.env` (default 512m = Small-tier measured),
`docker compose --env-file .env up -d` to recreate, `docker compose config` to
validate. Scale per §Capacity Planning tiers; re-run `scripts/r18-load-harness/`
with larger ROOMS/PER_ROOM to measure medium/large peaks.

## Log Aggregation

### Format

```json
{"timestamp":"2026-07-29T12:00:00Z","level":"info","msg":"transport connected","peer_id":"test-consumer","room_id":"room-1","transport_id":"t-abc"}
```
- Structured JSON, fields: timestamp/level/msg + business fields
- Uses the `tracing-subscriber` JSON formatter (integrated in Phase 2)

### Export (current implementation)

Logs are captured by oxmgr into `run/logs/*.{out,err}.log` inside the deployment tree/container; they are not exported through the Docker logs driver and there is no OpenTelemetry/Loki pipeline in the current stack. Access/audit records use the server's structured JSON log lines and application audit events.

### Retention Policy (current implementation)

Retention is enforced by the in-container server-diag janitor and its configuration (byte caps, generation count, quota/TTL); see module 35 for the volume layout and janitor settings. The historical 30/90/180/7-day table is not configured in the current stack.

### Key Log Points

| Event | Level | Fields |
|-------|-------|--------|
| transport.connect() | info | peer_id, room_id, transport_id |
| transport.connect() failure | error | error_code, reason |
| producer/consumer creation | info | kind, producer_id/consumer_id |
| Worker crash | critical | worker_id, uptime |
| Auth failure | warn | client_addr, reason |

## Phase Dependencies

- Core observability endpoints (`/metrics`, `/health`, `/ready`, `/stats`) are implemented; tracing span integration exists in logging.
- Admin Dashboard: ops panel (Dashboard, Rooms) — see module 16.
- mediasoup SFU quality metrics (loss rate, jitter, RTT) — proposed additions, not yet exported.

## On-demand observability and troubleshooting

- Server endpoint `/api/admin/sfu/stats?producer_id=<id>` exposes frozen fields:
  `producer_exists`, `transport_state`, `rtp_packets_total`, `rtp_bytes_total`,
  `consume_recv_us`, `demand_observed_state`, `dormant_ack_ts_us`.
  `transport_state` is `connected` (producer exists in the SFU) or `unknown`;
  `demand_observed_state` is `dormant`, `activating`, `streaming`, or `draining`
  (`always`-mode producers report `streaming`; the gate state machine only
  applies to `on_demand` producers).
- host-streamer writes single-line stderr records prefixed `ON_DEMAND_STATE `
  with JSON fields (`publish_state`, `state_generation`, `pc_created_count`,
  `demand_recv_ts_us`, `first_idr_ts_us`, ...) on every state change and at 1s
  heartbeat. Active RTP growth is a positive control before trusting idle zero.
