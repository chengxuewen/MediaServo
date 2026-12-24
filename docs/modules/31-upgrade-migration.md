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

The deployed host package contains `bin/` (host CLI + child binaries + `oxmgr`),
`etc/`, `env.sh`, `host-version.txt`, `lib/`, `licenses/`, `recordings/`, `run/`.
It has **no `scripts/` directory and no in-product upgrade/online-upgrade command**.
The supported model is a **manual side-by-side directory upgrade**: copy/extract the
new package into a new independent version directory, configure it, stop the old
instance, start the new one, and keep the old directory untouched as the rollback
point. There is no `current` symlink and no overwriting of the old directory.

Binary name follows the configured brand (`msrtc-host` for the `msrtc` brand;
`mediaservo-host` for the default brand). `<old-dir>/bin/<brand>-host` and
`<new-dir>/bin/<brand>-host` below mean the host CLI inside each version directory.

### 1. Prepare the new version directory

```sh
# Manual operation: copy/extract the new package tar into a NEW directory
mkdir -p /opt/<brand>-host-<new-version>
tar -xzf <brand>-host-<new-version>-linux-arm64.tar.gz -C /opt/<brand>-host-<new-version> --strip-components=1
# Configure the new instance (edit room/local_port/server_url/psk/streams as needed)
vi /opt/<brand>-host-<new-version>/etc/host.yaml
```

Identity has two modes:

- **Reuse old identity (same `device_id`)** — usually no new enroll approval needed:
  ```sh
  cp /opt/<brand>-host-<old-version>/identity.json /opt/<brand>-host-<new-version>/identity.json
  # also copy etc/link tokens if you intentionally keep the same keys (or re-run token issue --all)
  ```
- **New identity** — initialize a fresh identity on first init/deploy; this produces a
  new `device_id` that **must finish enroll approval on the server before switching**,
  otherwise the agent will stay in `enroll pending` / be rejected.
- **Live re-deploy on the same prefix** — `deploy host --prefix <existing-prefix>` preserves an
  existing `identity.json` (and therefore the server-approved `device_id`). PIT-283 still removes
  `identity.json` only from a fresh staging/package tree; a site prefix never ships the build
  machine's identity. Verify with `sha256sum <prefix>/identity.json` before/after or
  `doctor <prefix> --compare <old-dir>`.

### 2. Read-only precheck (does not modify old or new dir)

```sh
/opt/<brand>-host-<new-version>/bin/<brand>-host \
  doctor /opt/<brand>-host-<new-version> --compare /opt/<brand>-host-<old-version>
# Machine-readable (single JSON object, secrets redacted, device_id masked):
/opt/<brand>-host-<new-version>/bin/<brand>-host \
  doctor /opt/<brand>-host-<new-version> --compare /opt/<brand>-host-<old-version> --json
```

Checks: `bin/oxmgr`/binary availability, `host.yaml` parse, production oxfile render,
link token ACL freshness, source/stream count diff, `room`/`local_port`/FrameBus
namespace/`identity` conflicts with other live or autostart-registered instances,
old/new systemd unit ownership, identity mode (`reuse` / `new` / `different` /
`missing`), and whether enroll approval is required. Exit codes: `0` all checks ok,
`1` any check/conflict failure, `2` usage error. `--fix` is the only write mode
(stopped-only stale token renewal) and cannot be combined with
`--compare`/`--wait-ready`/`--json` (exit 2).

### 3. Stop old / switch with transactional takeover

```sh
# Read the confirmation prompt (interactive) or pass --take-over explicitly (non-interactive):
/opt/<brand>-host-<new-version>/bin/<brand>-host \
  start /opt/<brand>-host-<new-version> --take-over --wait-ready 300
```

Behavior:

- Read-only preflight runs first. Any conflict with another instance (room,
  `local_port`, FrameBus namespace or identity) is refused with occupant
  dir/PID/unit details; nothing is stopped or changed.
- Non-interactive runs require `--take-over`; interactive runs prompt `y/N`.
  Unknown occupants (port held by an unidentifiable process) are refused — inspect
  and stop manually; takeover never kills arbitrary processes.
- `--take-over` records old dir/unit/autostart state, stops only the provably
  matching old instance (prefers the old dir's own `<old>/bin/<brand>-host stop`,
  falls back to oxmgr stop/delete with the old instance's daemon env), disables
  the old dir's systemd user unit (ownership checked via `OXMGR_HOME`/
  `OXMGR_DATA_DIR` pin and legacy naming), waits for old processes + local port
  release (timeout aborts before starting new), then starts the new dir.
- The old directory/config/identity are never edited or deleted (only runtime
  stop state changes).
- **Automatic rollback (default transaction semantics)**: if new start fails or
  `--wait-ready` observes process missing / `remote_connected=false` / frames not
  growing / restart / SIGSEGV / liveness recovery / timeout after the old instance
  was stopped, the command automatically stops the new instance, unregisters the
  new unit if registered, restores the old instance using its own commands,
  restores the old unit/autostart, and runs a bounded old health check. If
  rollback itself fails, both states and manual recovery commands are printed and
  exit code is non-zero. Old 0.1.2 has no new flags: rollback invokes its plain
  `<old>/bin/<brand>-host start <old-dir>` and restores captured unit information.
- Server room release after stopping old is handled by the agent's 4031/5001
  retry and backend liveness grace. Default is to wait/poll and print manual
  guidance. If an operator explicitly chooses force-release, use the existing
  admin endpoint only with a token from environment/stdin (never on the command
  line/logs/evidence), and verify the target room matches the old instance's
  room/device_id first:
  ```sh
  read -r -s -p "admin token: " ADMIN_TOKEN; echo
  # verify old room/device_id first; the endpoint drops the room floor holder
  curl -sS -X POST "http://127.0.0.1:9800/api/admin/floor/<verified-old-room>/force-release" \
    -H "Authorization: Bearer ${ADMIN_TOKEN}"
  unset ADMIN_TOKEN
  ```
  (Only when the operator explicitly decided to force-release; normal upgrades
  do not call this API.)

### 4. Register new autostart and final 300s acceptance

```sh
/opt/<brand>-host-<new-version>/bin/<brand>-host startup on /opt/<brand>-host-<new-version>
/opt/<brand>-host-<new-version>/bin/<brand>-host \
  doctor /opt/<brand>-host-<new-version> --wait-ready 300 --json
```

`startup on` is pure registration (writes/enables the unit; never starts or stops
processes). `doctor --wait-ready` is strictly read-only and must pass a
**continuous 300s healthy window** for final acceptance:

- all expected roster processes `running` (9/expected in the standard template),
- agent log latest `signaling snapshot` has `remote_connected=true` and is fresh,
- every configured stream's `publish status` / streamer stats `frames_encoded` is
  growing,
- no `restart_count` increase during the window, no `SIGSEGV`/`signal: 11`, no
  `liveness recovery` log lines.

`--wait-ready <sec>` semantics: readiness must be reached within `<sec>`;
health must then stay continuous for `<sec>`. `sec >= 300` marks
`acceptance=true`; `sec < 300` is **smoke only** (`acceptance=false, smoke=true`)
and must be labelled non-acceptance in records (never recorded as final
acceptance).

### 5. Rollback

```sh
# Stop new and unregister new autostart only (default stop never touches units)
/opt/<brand>-host-<new-version>/bin/<brand>-host stop /opt/<brand>-host-<new-version> --disable-autostart
# Restore old using its own binary (old 0.1.2 has no --wait-ready/--compare flags;
# do not pass new flags to it — use its status/logs and observe old agent + local port)
/opt/<brand>-host-<old-version>/bin/<brand>-host start /opt/<brand>-host-<old-version>
/opt/<brand>-host-<old-version>/bin/<brand>-host startup on /opt/<brand>-host-<old-version>
# Verify old health: if the old version supports wait-ready use it, otherwise use its own
# status command + logs (old 0.1.2 has no --wait-ready; its own commands/state are authoritative)
/opt/<brand>-host-<old-version>/bin/<brand>-host status /opt/<brand>-host-<old-version>
```

For same-version (>=0.1.8) directories the new binary's read-only
`doctor <old-dir> --wait-ready 300 --json` may be used for the old health
verification; for legacy 0.1.2 use its own supported commands and logs.

The old directory/config/identity remain intact. Keep logs from both versions as
evidence.

### 6. Troubleshooting

| Symptom | Cause | Action |
|---|---|---|
| `room join failed [4031]: device ... cannot join room owned by another vehicle` | Old instance/device still owns the vehicle room | Wait for old stop/room release, ensure old process is stopped and old unit disabled; only then consider the explicit admin force-release step above |
| `device enroll pending: <id>` | New identity not approved on server | Stop new (or let it retry), complete admin enroll approval, then restart; do not switch with an unapproved identity |
| `start: preflight found conflicting instance(s)` | Same room/local_port/FrameBus namespace/identity as another live or registered instance | Stop old instance first or use `--take-over` (interactive/flag) only for a matching old dir; isolate intentionally with distinct room/local_port/identity |
| `start: refusing takeover: conflict owner could not be proven...` | Unknown process owns the port | Inspect PID/command, stop/inspect manually; never force-kill unknown occupants |
| `start --take-over` fails after stopping old | New start/health failed; auto-rollback restores old if possible | Check printed rollback status; if rollback failed run the printed manual commands; keep old dir untouched |
| `systemctl --user` unavailable / no systemd user bus | Degraded environment | `startup on/off/status` reports an explicit degraded error and non-zero exit; `stop --disable-autostart` warns and keeps the stop exit code; use unit files/manual supervision accordingly |
| `doctor --compare` reports `identity missing` | New dir has no `identity.json` (PSK fallback); compare precheck intentionally fails | Copy the approved old identity (reuse mode), or initialize a new identity and finish enroll approval; only proceed without identity when the operator explicitly accepts PSK fallback (record the decision) |
| `oxmgr unavailable` / topology `actual_procs=0` | Monitor resolved old `~/.local/bin/oxmgr` | Ensure the package `bin/oxmgr` exists beside the host binary or put `oxmgr` on PATH |
| 0.1.2 unit name mismatch / no `identity.json` | Legacy fields missing | Doctor/preflight falls back to defaults (room hostname/vehicle, local_port 17980) and reports warnings; old dir is never modified |

The Host reads `host.yaml` as YAML with serde defaults; there is no automatic
schema migration chain today. Remotes receive update packages through the
deployment/packaging flow.

### Host link token ACL migration (topic namespace upgrades)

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
| Rollback | Keep old version dir; stop new + start old (or `start --take-over` auto-rollback on failure) | Re-load the old image tar + pin old TAG |
| Auto rollback | `start --take-over` restores old + old unit on new start/health failure | Not implemented; manual rollback |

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

---

## FrameBus wire evolution 0.2.0-rc.1 (v0 → stable topic + MSF1 v1)

Canonical `video/raw/<id>` now carries **MSF1 v1 only**; the old `video/raw/v1/<id>` alias, `raw_v1`
bridge section, dual publish and `wire.legacy_v0` behavior are retired. Same-name topics cannot mix
old/new wire formats: iceoryx2 service attributes (`wire.major=1`, `wire.schema=video.msf1.packed`,
`formats=i420`, `topic.class=video.raw`, `layout_hash`) are verified on open and mismatches fail with
`VersionMismatch` / `MissingAttributes` (C ABI `MEDIASERVO_LINK_ERR_VERSION_MISMATCH = -10`) instead of
silent 0-fps.

### Operator procedure

1. **Inventory external v0 consumers** (ROS nodes, old SDK packages, old tools/tests). Migrate them or
   keep them on an isolated old bus; do not mix old/new binaries on the same FrameBus namespace.
2. **Stop the old instance** (`host stop <dir>`; confirm stopped before changing tokens/files).
3. **Renew tokens**: `msrtc-host token renew <dir>` creates a `etc/link.bak-<stamp>/` backup, rewrites
   legacy topic patterns (`camera/*` → `video/raw/*`, drops `video/raw/v1/*`/`camera/v1/*`), and upgrades
   v0-only/missing `wire_versions` to `[0,1]` while preserving ACL/remaining TTL. `host doctor <dir>`
   and `host link check <dir>` flag stale tokens; pixel publish/subscribe requires capability `1`.
4. **Inspect config**: `wire.legacy_v0` is parsed only to emit a WARN and is ignored; odd/zero source
   dimensions are rejected at config load (`video/raw/<id>` MSF1 I420 requires positive even dims).
5. **Start new instance**; verify `host doctor <dir>`, services show `wire.major=1` / `video.msf1.packed`
   and `video/raw/<id>` is the only raw topic. JSON/telemetry/control/diag topics remain `wire.major=0`
   and are not blocked by the pixel capability gate.

### Rollback

- Keep the complete previous version directory + original `etc/link` backup (tokens/keys). Stop the new
  instance, restore the old directory/token set, start the old binary set together. Never run new
  binaries against old v0 pixel topics or mix old/new binaries on one bus; the service attribute check
  rejects that intentionally.
- `wire.legacy_v0` no longer enables a compatibility window; if a future breaking major is needed, use
  a time-boxed `v<N>/video/raw/<id>` alias + translation bridge with TTL/metrics/removal gate only.

### Evidence & gates

- `scripts/e2e-framebus-wire-v1.sh --isolated` (canonical chain) and `--isolated --negative`
  (legacy v0 token/publisher rejection + token migration); `check-topic-catalog.sh`,
  `check-frame-meta-layout.sh`, `tests/version_mismatch.rs`, `tests/token_migration.rs` are wired into
  quick/full/CI gates (see `docs/plans/framebus-wire-evolution/PLAN.md`).
