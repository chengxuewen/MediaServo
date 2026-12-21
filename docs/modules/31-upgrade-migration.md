# Upgrade & Migration

> Status: current file-based state + design-state migration strategy (updated 2026-12-16) | Related decisions: D118 (version compatibility), D-OPS-10 (Host upgrade), D303 (version train) | Created per doc-audit H8

## Version Compatibility Matrix (D118)

```
Host/Server: MAJOR.minor.patch
  - Different MAJOR = incompatible, must upgrade in sync
  - minor/patch can roll independently

Remote (Client): MAJOR.minor.patch
  - Backward-compatible with the previous MAJOR (i.e. a v2 Remote can connect to a v1 Server)
  - Recommended to upgrade once the current MAJOR matches the Server
```

## Crate Version Strategy (doc-audit L7)

> The 12-crate workspace (23 Cargo workspace members including bindings, examples and tools) is consumed by Rust static-link consumers and node napi-binding consumers, requiring a crate-level compatibility matrix independent of the binary matrix.

### Tiered API Surface

| Layer | crates | Change semantics |
|-------|--------|------------------|
| Contract layer | mediaservo-common (protocol/auth/config) | **Any wire-format change = breaking for all consumers** |
| Capability layer | mediaservo-media / mediaservo-webrtc / mediaservo-codec / mediaservo-diag / mediaservo-weaknet | Feature-gated capabilities (see the three-backend matrix) |
| Session/SDK layer | mediaservo-link / mediaservo-deck / mediaservo-field / mediaservo-client | SDK facades; field = link + webrtc (deck dependency cut by D311) |
| Application layer | mediaservo-host / mediaservo-server | Follows the D118 binary matrix |

### Rules

1. **Unified workspace version (D303)**: all 12 crates use `version.workspace = true`; the single numeric source is root `Cargo.toml` `[workspace.package] version`. Breaking changes are allowed during 0.1.x (minor increments); strict semver applies after 1.0. The delivery train treats workspace version as one train (D303), not per-crate sprawl.
2. **mediaservo-webrtc three-backend feature matrix** (C12): stub/webrtc-rs/webrtc-sys are feature-level compatibility; str0m is planned for Phase 2+ (not yet a Cargo feature); a new backend = minor, a backend behavior change = major.
3. **MSRV**: pinned in rust-toolchain.toml; `cargo-semver-checks` is a planned CI gate (detects public API breaking changes on PRs).
4. **Consumer pinning**: third-party platforms pin `=x.y.z` or a commit reference; host platforms (node napi) follow the mediaservo-node binding crate version aligned to the workspace release.
5. **Change notification**: breaking changes recorded in decisions.md + `CHANGELOG.md` (workspace version tracked by the CI fmt jobs; D280).

## Config Migration

`host.conf` and `server.yaml` are **YAML** deserialized into typed config structs (`HostConfig` / `ServerConfig`). The shared config struct currently defines `version` with default `1`; no explicit v1→v2 migration chain exists yet — missing/new fields rely on serde defaults.

- Preserve a copy of `host.conf` / `server.yaml` before upgrading; review the release notes for field changes.
- A future explicit config migration chain (pure `migrate(version, value)` steps) is permitted but not implemented; do not assume version-based automatic rewrites today.
- Server state files (`accounts.yaml`, `devices.yaml`) live in the data volume and are read with serde defaults / explicit validation; see the Backup and Container sections below.

## Binary Upgrade (Host, D-OPS-10)

systemd service control (host binary name follows the configured brand):

```
1. systemctl stop <host-unit>
2. Replace the host binary (use build:deploy for installed trees)
3. systemctl start <host-unit>
```

The Host reads `host.conf` as YAML with serde defaults; there is no automatic schema migration chain today. Remotes receive update packages through the deployment/packaging flow.

### Host link token ACL migration (topic namespace upgrades)

```
1. systemctl stop <host-unit>   # or: mediaservo-host stop <dir>
2. mediaservo-host link check <dir>  # or mediaservo-host doctor <dir>; stale roster tokens are FAIL with the repair command
3. mediaservo-host doctor --fix <dir>  # stopped-only: backs up etc/link (0700/0600), renews roster tokens, preserves TTL, rolls back on failure
   # equivalently for a full-directory migration: mediaservo-host token renew <dir>
4. systemctl start <host-unit>  # or: mediaservo-host start <dir>; restart is required because processes read tokens at startup
5. mediaservo-host link check <dir>  # expect OK: link tokens fresh
```

- `start` / `apply` / `restart` refuse stale roster tokens even when `host.yaml`
  is unchanged and old processes are still alive; running processes keep their
  old token until restarted. `token renew` prints `restart required` for that
  reason. Unreferenced tokens in `etc/link` (old streams/external nodes) are
  reported WARN only and never block host startup; `doctor --fix` does not touch
  them.
- Symptom if skipped: streamer `subscribe video/raw/<id> failed ... allowed:
  camera/...`, capturer `publish ... acl denied` log flood/high CPU, server
  `/api/admin/sfu/stats` 0 video producers, Monitor stream picker empty / Web UI
  cannot play.

## Container Image Upgrade (Server, Docker)

> Related: C13 (Server container), D208 (build optimization), PIT-39 (smoke gate) | Created per doc-audit M6

The Server ships as an offline tree-packaged image archive assembled by the parent packaging flow (see module 34):

```
out/packages/<brand>-server-image-<tag>-<os>-<arch>.tar.gz
  + docker-compose.yml, .env.example, verify-deploy.sh, DEPLOY-MANUAL.md, OPS-MANUAL.md
```

Current `.github/workflows/docker.yml` only validates the compose contract and builds the toolchain image as a PR sanity check; registry publishing (ghcr push/smoke) is deferred and not part of the current workflow.

### Upgrade Steps

```
1. Back up the four data volumes (see module 35 §6)
2. docker load -i <new-image>.tar
3. Pin the new TAG in .env
4. docker compose up -d
5. Run verify-deploy.sh and check /health + /ready
```

The production compose runs one container (`mediaservo-server` + caddy + oxmgr PID1); there is no separate proxy service to rebuild. Compose does not auto-rollback an unhealthy container — manual intervention required.

### Rollback

```
1. docker load -i <old-image>.tar         # keep the previous archive on site
2. Pin the old TAG in .env
3. docker compose up -d
```

Data volumes are untouched by image rollback. For restoring the volume contents themselves, follow module 35 §7.1 (snapshot rollback; changes after the snapshot are lost).

### Config & Data Migration

- Config/state lives in the four named volumes (data, recordings, logs, diag; exact names in module 35) — the entrypoint bootstraps secrets/templates on first boot and never overwrites existing files (PIT-160); image upgrades never touch the volumes.
- Server state is file-based (`accounts.yaml` / `devices.yaml` / `server.yaml` in the data volume) — there is no server-side SQL database in the container; back up the volumes before upgrading.
- Version compatibility: follow the §Version Compatibility Matrix (D118) — different MAJORs must upgrade Host/Remote in sync.

### Differences vs Host Upgrade

| Dimension | Host (D-OPS-10) | Server (container package) |
|-----------|-----------------|----------------------------|
| Distribution | Host tarball + SHA256 verification | Offline server image tar.gz + compose contract |
| Execution | systemctl stop/start | docker load + pin TAG + compose up -d |
| Verification | GET /health → 200 | verify-deploy.sh + compose healthcheck + /health |
| Rollback | Restore the old binary | Re-load the old image tar + pin old TAG |
| Auto rollback | Planned Phase 2 (health check failing for 60s) | Not implemented; manual rollback |

## Database Migration (Server)

There is no SQL database and no `sqlx`/`migrations/` directory in the current Server. State is file-based:

- `accounts.yaml`, `devices.yaml`, `server.yaml` in the data volume (YAML, loaded with serde defaults/validation).
- Configuration write-back migrations happen in code where applicable (for example PSK hot rotation writes `server.yaml` first, then memory); `lifecycle/` initializes `oxfile.toml`/`Caddyfile` templates on deploy.
- Before upgrade, back up the four named volumes (data, recordings, logs, diag) per module 35 §6; restore follows module 35 §7.1.

## Feature Flags (current Cargo features)

Feature selection is compile-time via Cargo features, not a runtime flag service. Actual features in the workspace:

```toml
# crates/mediaservo-host/Cargo.toml
[features]
default = ["capture-v4l2"]
capture-v4l2 = ["mediaservo-media/capture-v4l2"]
backend-ffmpeg = []          # empty definition kept during the deck-disable round
gstreamer = ["dep:gstreamer", "dep:gstreamer-app", "dep:gstreamer-video"]
production = ["gstreamer"]
webrtc-p2p = ["dep:webrtc"]

# crates/mediaservo-webrtc/Cargo.toml
backend-webrtc-sys = ["dep:webrtc-sys", "dep:cxx"]
backend-webrtc-rs = ["dep:webrtc", "dep:mediaservo-codec"]

# crates/mediaservo-codec/Cargo.toml
backend-ffmpeg = ["dep:ffmpeg-the-third"]
backend-gstreamer = ["dep:gstreamer", "dep:gstreamer-app", "dep:gstreamer-video"]
```

There are no documented `h265` or `srttransport` Cargo features; the Phase switch policy (off by default for 2 releases → beta defaults on → stable default on and flag removed) remains a process guideline for future feature additions.

## Runtime State Migration

### Zero-Downtime Deployment

#### Blue-Green Deployment (single instance)

```
Current instance (blue)             New instance (green)
├── Health check: OK                ├── Startup complete
├── Active connections: 50 peers    ├── Health check: OK
│                                   ├── Begins accepting new connections
├── Receives SIGTERM                │
├── Stops accepting new connections ├── Active connections: 12 peers
├── Drain: waits for existing       │
│   connections to end              │
├── Active: 0 → process exits       │
└── blue instance removed           └── green takes over all traffic
```

#### Connection Draining

| Stage | Time | Action |
|-------|------|--------|
| SIGTERM received | 0s | Stop accepting new WS connections; health check returns 503 |
| Draining | 0-30s | Existing connections continue; Hosts renegotiate to the new instance |
| Timeout | 30s | Force-close all connections; process exits |
| Failure rollback | 60s | New instance health check fails → systemd rolls back to the old version |

#### SFU State Migration

| Component | Migration approach |
|-----------|--------------------|
| mediasoup Router | Recreated on the new instance (not migrated) |
| Active transports | Held during drain; Hosts reconnect to the new instance |
| Producers/consumers | Not migrated; Hosts re-produce, browsers re-consume |
| Session state | JSON file persisted; loaded by the new instance |

#### Rolling Update (multi-instance)

```
Instance 1: blue → green (drain 30s)
Instance 2: blue → green (starts after instance 1's green is ready)
Instance 3: blue → green (starts after instance 2's green is ready)
```

- Parallelism: at most 1 instance upgrades at a time (guarantees minimum capacity)
- Health check: a new instance must pass `/health` before the next one upgrades
- Rollback: any instance's health check failing → stop rolling, roll back the current instance

### Graceful Drain
- SIGTERM → stop accepting new connections → wait for existing connections to end naturally (max 30s) → force-close on timeout.

### WebRTC Connections
- Held alive during drain; peer liveness detected via ICE consent freshness.


### Auto Rollback (Phase 2)
- If the health check fails within 60s of the new binary starting → systemd rolls back to the old version.

> Implementation complete (Phase 3)

## Upgrading to signaling v5 (on-demand)

- Upgrading keeps default `always` behavior (missing publish_mode = always).
  Protocol dialect v5 activates on-demand only when negotiated >= 5; old host or
  old server endpoints negotiate <= 4, so new host falls back to always
  deterministically (no timeout capability probe).
- Rollback: stop new hosts/server, restore binaries; producers re-Produce under
  the old dialect. Changing `publish_mode` restarts the stream and re-produces
  (brief interruption; no online hot-switch).

On-demand (`on_demand`) mode keeps default always behavior when not configured.

Mixed-version fallback: negotiated<5 hosts always.
