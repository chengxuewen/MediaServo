# Changelog

This file records behavior changes aimed at consumers (deployment, ops, cockpit/vehicle-side
teams); for development process details, consult git log directly. Newest version first.

## Unreleased

## v0.3.0 (2026-12-24) — Standard OIDC + BFF session + unified Web UI

### Breaking
- [server] [host] [sdk-client] [sdk-field] PSK/shared-secret auth is retired (0.3.0):
  first WS frame must be a credentialled `RoomJoin`; legacy PSK/old secret
  clients get error **4014** and disconnect; `MEDIASERVO_PSK`, `/api/admin/psk`,
  `SimplePskAuth`/`PskAuthenticator`, `--psk`, `list_rooms_psk` and binding PSK
  fields are removed. SDK/binding configs now take exactly one of `jwt` or
  `identity_dir`; `mediaservo-server admin migrate-devices` stages legacy
  `secret_hash` rows as `awaiting` and prints pre-bound enrollment tokens.
  `MEDIASERVO_ABI_SOVERSION=1`, product version 0.3.0 (no compat window).
- [server] Cockpit accounts are Argon2id PHC with lazy legacy-hash migration;
  browser sessions use HttpOnly/SameSite=Strict session cookies + CSRF +
  Origin/Fetch-Metadata; local `?token=` is off by default.

### Added
- [server] [sdk-client] [deploy] **M6 Web UI BFF session + admin/monitor migration**:
  browser login/OIDC/break-glass issue HttpOnly session cookies with in-memory CSRF
  (`X-CSRF-Token` + Origin), no localStorage JWT and no `?token=`; WebSocket auth uses
  same-origin cookie + Origin (admin events, signaling, SFU) or `/api/auth/ws-ticket`.
  `/login` three-mode UI, Access tabs (Keys / Provider & SSO / Break-glass), Audit page
  (persistent source pagination/filter), Accounts (fixed 4-role capability matrix,
  searchable device scope, sessions/revoke, disconnect warning), Devices (unified list,
  pending queue, 3-section drawer, enroll tokens single/batch + one-time CSV + revoke,
  reset-key/restore with F6 disconnect wording, no PSK/provided-secret form), read-only
  Settings (version from `/health`), Administration collapsible nav + mobile drawer.
  `/health` exposes `version`; legacy `?token=` query auth and M3 device route aliases
  (`reset-secret`, legacy `/devices/approve`) removed; CORS accepts same-origin requests.
  `scripts/e2e-admin-ui.sh` + CI jobs `admin-ui`/`identity-e2e` run client vitest,
  lint/build, real-browser Playwright + axe against a real server.

- [host] [server] **local-mcap live Foxglove MCP tools**: `list_live_channels` and
  `read_live` read bounded live data from allowlisted loopback Foxglove bridge
  endpoints (`MEDIASERVO_FOXGLOVE_LIVE_ENDPOINTS=name=ws://127.0.0.1:<port>`),
  designed for SSH-tunneled remote host/server debugging. Reads return JSON
  payloads with `log_time_ns`, optional `/diag/log` `min_level` filtering,
  and 1 MiB per-message / 4 MiB total caps; non-loopback endpoints are
  rejected (`access_denied`). Sealed MCAP slice reads stay local and continue
  to reject `.tmp`. Added `scripts/e2e-foxglove-live-mcp.sh` (full gate) and
  expanded `mcp-selftest-mcap` coverage (mock bridge, protocol robustness,
  multi-endpoint, server profile opt-in/dynamic channels) plus
  `docs/modules/34-site-deployment.md` / `35-container-ops-manual.md` /
  `docs/reference/diag-channels.md` remote-debug guidance.

- [server] Platform OIDC core (M4): `etc/oidc.yaml` schema/claims mapping
  (`ms_roles`/ignore list, `device_scope` fail-closed), discovery + bounded
  JWKS cache, ID/access token verification, PKCE login/callback, RP-initiated
  and back-channel logout with persistent jti replay ledger, `/api/auth/capabilities`,
  local OIDC sessions, and deploy templates/examples (`etc/oidc.yaml.example`,
  `docker-compose.yml` dev profile `oidc-dev` with Keycloak realm fixture +
  `scripts/e2e-oidc-dev.sh`, CI job `oidc-dev-e2e`). OIDC mode disables local
  password login while preserving API-key exchange.
- [server] Break-glass emergency access (AU-D17): dedicated `break_glass: true`
  admin accounts, CLI `admin break-glass {create,password,credential,token,revoke}`,
  one-time browser credential (hashed, <=15m), one-time CLI token / env token,
  independent route+rate limit, mandatory reason, audit events and
  webhook/syslog/SMTP alerts with retries; runbook
  `docs/reference/break-glass-runbook.md`.

## v0.2.0-rc.3 (2026-12-23) — Relocatable package RUNPATHs

### Fixed
- 打包随包的 `msrtc-framebus-{stats,top,viewer}`（host）与
  `mediaservo-framebus-{stats,top,viewer}`（SDK）在安装阶段将 ELF RUNPATH
  固定为 `$ORIGIN/../lib`，去除构建机 `target/{debug,release}` / `.pixi`
  绝对路径；修复目标机优先加载旧 `libmediaservo_link.so` 导致的
  `undefined symbol: mediaservo_link_list_topics_info`（PIT-347）。
- 新增 `scripts/gate-package-rpath.sh`（`--self-test` + 真实包校验）并接入
  `all-gates.sh` 与 `e2e-package.sh`，约束随包 ELF 不带绝对 RUNPATH，
  FrameBus 工具必须解析包内 link 库（C91）。

## v0.2.0-rc.2 (2026-12-23) — Host gateway + deploy identity stability

### Fixed
- host gateway 未带标签的 Sdp/ICE owner 判定不再对空候选索引 `owners[0]`
  （修复 `gateway.rs:459` panic）；改为无分配纯函数扫描并补空/单/重复/多 owner
  回归测试。
- `deploy host` 仅从 fresh staging/package 树移除 `identity.json`；已有 prefix
  的 live redeploy 保留站点 `device_id`，避免重复 enroll 审批（PIT-283 语义不变）。
- 启动 preflight 忽略已删除临时实例（目录/`etc/host.yaml` 不存在）的 stale
  warning；真实存在但不可读的实例仍保留告警。
- 发布包进入目标配置含额外摄像头时，`host init` 会补齐缺失标准 token
  （`issued N link tokens`）；包内 token 已覆盖配置时仍输出 `issued 0 link tokens`。


## v0.2.0-rc.1 (2026-12-23) — Stable topic + MSF1 v1 wire contract

### Breaking
- v0 视频 topic/双发/`wire.legacy_v0` 行为退役；`video/raw/<id>` 只承载 MSF1 v1，
  旧 `video/raw/v1/<id>` 别名与 `dialect_topic` 删除。
- 像素路径 token/caps `wire_versions` 必须含 `1`；混合消费者默认 `[0,1]`；
  旧 v0-only token 像素发布/订阅明确拒绝 `VersionMismatch`，JSON/控制/诊断
  主题仍按 `wire.major=0` 工作；需运行 `host token renew <dir>` 备份并补齐能力。
- viewer/top/stats、C/C++/Python/Node SDK、host、diag、server-diag 必须整套
  同步升级；同名 topic 不允许新旧格式混跑（service attributes 不匹配直接报错）。
- 像素路径本轮只接受 I420（`format=1`）；NV12/RGBA 发布/消费明确拒绝，留待
  后续独立性能计划；C ABI 新增 additive 错误码
  `MEDIASERVO_LINK_ERR_VERSION_MISMATCH (-10)` 与
  `mediaservo_link_list_topics_info`。

### Changed
- FrameBus 增加 catalog 单一来源（topic/schema/version/ACL/attrs）、iceoryx2
  service attributes 校验、只读 publisher-count 探针（拓扑不再用 alive_nodes
  掩盖无发布者）与 `VersionMismatch`/`MissingAttributes`/`UnsupportedMinor`/
  `UnsupportedFlags` 明确错误。
- MSF1 v1 信封支持固定 36B FrameMeta + 固定扩展头 + 平面描述 + TLV
  （session_id/colorspace/quantization/transfer）；`flags bit0=REQUIRED_EXTENSION`，
  保留位与未知 required minor 拒绝，未知可跳过 TLV 兼容。
- 热路径恢复单写 + direct-to-SHM（`publish_write_passes == frames`）；capturer
  只发布 canonical `video/raw/<id>`，streamer/recorder/monitor/tools 同步切 v1；
  `wire.legacy_v0` 仅解析并 WARN 忽略。
- diag/server-diag 主题从 catalog 生成，MCAP slice metadata 记录 `wire_contract`
  （topic schema/version/class）；host-diag/server-diag 经 open-attach 校验 attrs。
- 版本 `0.2.0-rc.1`：Cargo workspace/Cargo.lock/绑定包/Dockerfile/.env/openapi
  版本面同步；新增 `scripts/check-topic-catalog.sh`、
  `scripts/e2e-framebus-wire-v1.sh`、`tests/version_mismatch.rs`、
  `tests/token_migration.rs` 并接入 quick/full/CI 门禁。

### Upgrade / Migration / Rollback
- 按 `docs/modules/31-upgrade-migration.md` 手工目录升级：先清点外部 v0
  消费者，停止旧实例，`host token renew <dir>`（自动备份并补齐 `[0,1]`），
  `host doctor` 检查，再启动新实例；同名 topic 禁止新旧进程混跑。
- 回滚：使用完整旧版本目录 + 旧 key/token 备份；不要用新二进制读取旧 v0
  topic（同名服务属性不兼容会明确拒绝），也不要混用旧/新二进制。
- 旧 v0 `video/raw/v1/<id>` 别名不再提供迁移桥；若未来有破坏性大版本，仅允许
  迁移窗口的 `v<N>/...` 别名 + 临时 bridge，并带 TTL/指标/删除门。

## v0.1.8-rc.1 (2026-12-22) — RC version scheme + packaging RC gate + Release defaults

### Added
- **RC version scheme**: workspace version accepts formal `X.Y.Z` and candidate
  `X.Y.Z-rc.N`; binaries, logs, diag, signaling `server_version`, package names,
  version contracts, manifests and image tags carry the same full version while
  `.pc`, CMake Config and ABI `SOVERSION` use the numeric core.
- **RC packaging gate**: every `package` verb (host/server/sdk-field/sdk-client/
  sdk/image) requires an unpublished-core RC `X.Y.Z-rc.N`; formal, invalid and
  released-core versions are refused. `package -h`, `package image -h`,
  `package sdk -h`, top-level `-h` and parent shell help document the rule.
- **Version regression suite**: `scripts/e2e-version-rc.sh` covers parsing,
  SemVer ordering, candidate monotonicity, deploy-probe shape, `clean sdk --keep`,
  SUPERSEDED markers, CMake parser fixtures, pkg-config numeric core, workspace
  uniformity and packaging RC refusal; wired into quick gates and CI.
- **Video pipeline copy reduction**: staged FrameBus memcpy, direct V4L2
  shared-memory loan and dual-publish migration path cut host capture copies.

### Changed
- **Release deploy/package defaults**: deploy and package default to Release
  (`--debug` selects Debug).
- **Packaging contracts**: Python wheel metadata uses PEP 440 normalization
  while embedded `__version__` and npm `package.json` keep the full RC string.

### Fixed
- **Full package e2e**: define `SCRIPT_DIR` for cleanup sourcing and restore the
  release `libmediaservo_link.so.0` shim before host staging.

## v0.1.7 (2026-12-18) — On-demand publishing v5 + Foxglove bridges + unified logging + Phase S diagnostics

### Added
- **Unified daemon logging**: long-lived host/server/diag processes emit
  structured `tracing` JSON via `mediaservo_common::logging::init` (host roles
  via `mediaservo_host::init_logging(role)`), keeping the `/diag/log` tee;
  plain prints are restricted to CLI/usage, panic and FFI exceptions
  (`docs/reference/logging.md`).
- **Live Foxglove bridge (opt-in)**: `host.yaml` `diag.foxglove_bridge`
  (default disabled, default `127.0.0.1:8765`; trusted networks may set an
  explicit numeric IPv4/IPv6 bind address) embeds the official Foxglove
  WebSocket bridge in `host-diag`, advertising the 8 `/diag/*` channels from
  the same slice context and publishing on each mcap slice window. Bind
  failure is fail-open and visible in startup status. There is no
  token/TLS/Origin authentication: enable only on trusted networks/firewalls.
- **Server Foxglove live bridge (opt-in)**: shared bridge kernel in
  `mediaservo-diag` (`foxglove-bridge` default feature; `foxglove` optional
  pinned dependency); `server.yaml` `diag.foxglove_bridge` plus server-only
  `diag.foxglove_bridge_channels` opt-in (`include_audit`, `include_cred`,
  `include_room_replay`, all default false). Default server profile exposes
  `/diag/log`, `/diag/system`, `/diag/gpu`, `/diag/process`, `/diag/event`,
  `/diag/rooms`, `/diag/sfu` with frozen JSON schemas; server validate/apply
  and daemon reject invalid bridge config, direct `server-diag` keeps recording
  with `foxglove_bridge=failed: invalid config` (other static errors strict).
  Server-diag and `server_diag_e2e` use isolated temporary iceoryx2 buses; new
  `scripts/e2e-foxglove-bridge-server.sh` covers clean-bus WebSocket/schema/
  opt-in/disabled/slow-client checks. `FoxgloveBridgeConfig` now lives in
  `mediaservo-common` (re-exported by `mediaservo-diag` for compatibility);
  host-diag consumes the shared bridge profile with unchanged 8-channel
  behavior, and the direct server-diag tolerant parser accepts only malformed
  optional bridge subtrees (other static errors still refuse startup).
- **On-demand publishing (signaling dialect v5)**: signaling adds
  `PublishDemand` (S->C), `PublishState` (C->S), `CloseConsumer` (C->S),
  `ConsumerClosed` (S->C), and optional `Produce.publish_mode`
  (`always` | `on_demand`, omitted/null = always). Malformed/unknown variants
  are dropped with audit/warn without closing the WebSocket. Mixed-version
  endpoints negotiate <= v4 and fall back to always (no timeout probe).
- **SDK (Rust `mediaservo-field`)**: additive `PublishMode`,
  `PublishingState`, `FrameSubmit`, `PushSession::set_publish_mode`,
  `publishing_state`, `publish_gate`, and `PublishGate` (`state`, `is_active`,
  `wait_state_change`, `submit_video_i420`). `SessionEvent` adds
  `PublishingStateChanged` and boundary-only `FrameMetadata` (`keyframe=true`
  only when proven by the decode backend; webrtc-sys reports honest false,
  webrtc-rs/ffmpeg propagate decoded state). `PullSession` gains
  `receiver_stats()` for W3C stats and an internal unique peer suffix;
  `start_video_frames` returns `InvalidState` in `on_demand` mode. On-demand
  activation waits for a real outbound-rtp stats baseline then confirms the
  first encoded keyframe, failing after 3000 ms with same-generation server
  retry. Other language bindings stay always on the additive contract.
- **Host**: `host.yaml` `publish_mode: always|on_demand` under defaults/streams
  (default always; `--publish-mode` rendered into host-streamer) keeps the
  PeerConnection/Producer warm while idle without encoding or sending RTP and
  resumes with the first IDR; `translate` rejects illegal values.
  host-streamer emits `ON_DEMAND_STATE` stderr JSON records on every state
  change and 1 Hz heartbeat. Gateway routes negotiation by explicit tag,
  gates upstream v5 by the child's effective protocol, and strips stale
  `publish_mode` on child replacement. FrameBus namespace gains a unique
  iceoryx2 root/prefix for isolated instances.
- **Server**: `server.yaml` `demand:` config (`demand.grace_ms` default 3000
  range 0..=60000, `demand.retry_initial_ms` default 250, `demand.retry_max_ms`
  default 2000, cross-field and strict unknown-key validation). DemandController reconciles
  desired vs observed state with a monotonic per-producer generation, retried
  `PublishDemand` with capped backoff while a sink exists, fresh-producer
  inactive snapshot (`generation=0`), and keyframe-pending fan-out via
  `requestKeyFrame` after the matching `streaming` ack. Consumer cleanup uses
  one unified path keyed by `consumer_id` (CloseConsumer/ConsumerClosed,
  disconnect, DownstreamGone, producer close); floor owns mediasoup
  pause/resume exclusively, exempts dormant on-demand peers from the watchdog,
  and preserves the first media-grace deadline across repeated Failed acks.
  `/api/admin/sfu/stats` adds frozen fields `producer_exists`,
  `transport_state`, `rtp_packets_total`, `rtp_bytes_total`,
  `consume_recv_us`, `demand_observed_state`, `dormant_ack_ts_us`.
- **Phase C/H (host diag) delivered**: host black-box slices, FrameBus log tee,
  janitor/warden, trigger/export bundles, sampling and M-verification gates
  (existing v0.1.6 tree; see plan §4 history).
- **Phase S (server diagnostics)**: `server-diag` resident process in the
  `mediaservo-server` crate; shared `mediaservo-diag` kernel (tee, paths,
  artifacts/catalog, capture key, encrypted capture, export worker, room ring);
  server `Role::Server` ACL publish-only namespace + `OpenPreset::ServerDiag`
  restricted subscriber; `ServerConfig.diag: Option<ServerDiagConfig>` (absent
  disabled, new templates enabled, retention 72h); server init generates
  `etc/link/signing.pem`, `server.token`, `diag-capture.key` (runtime tuning
  lives under `diag.runtime` in server.yaml; legacy `diag.runtime.yaml` is a
  compatibility fallback migrated by `config migrate`); server process publishes 1 Hz rooms, 0.1 Hz SFU
  traversal, audit bypass and derived credential telemetry; server-diag writes
  aligned mcap slices (system/gpu/process/events/logs/telemetry), per-room 60s
  memory ring and trigger escalation, bounded export worker and bundle
  lifecycle; capture-window control file + direct encrypted 24h capture;
  `Bundles` page (`/bundles`) + `/api/admin/diagnostics` API with signed-ticket
  admin-only downloads (dispatcher 403, viewer 401, audit) and streaming tar
  bundle download; text-log janitor (out+err single-source app paths), unified
  quota accounting (hardlink dedup), evidence-dir isolation (TLS+plain),
  container `diag` volume, oxmgr 0.7.0, fresh-staging strip list.
- **Docs/ops**: 34/35 manuals updated for diag config/volume/backup/rollback,
  capture-window trust boundary, janitor rotation; link role table; channel
  registry server section; `.env.example` pointer comments.

### Changed
- **On-demand mode is configured at stream start**: `publish_mode` is
  immutable per producer; changing it requires a stream restart / fresh
  `Produce` (no online hot switch). Legacy configs and negotiated protocol < v5
  keep `always`. Rollback: set `publish_mode: always` and restart the stream.
- **`/diag/log` payloads normalized to the official `foxglove.Log` schema**
  (`level` INFO=2/WARN=3/ERROR=4, `name=role`, timestamp sec/nsec); plain-text
  `kind="text", level=0` is now only a fallback for CLI/usage output, panic
  hooks and FFI/C++ raw writes. Consumers parsing the previous ad-hoc log
  payload shape must update; the logging contract and raw-print allowlist are
  in `docs/reference/logging.md`.
- Daemon startup order is fixed to argument parsing, then logging
  initialization, then config/recovery/runtime; active daemon binaries deny
  raw `print_stdout`/`print_stderr` through clippy.
- Missing/unreadable/invalid server config is fatal (no compiled dev PSK
  fallback); server startup refuses missing config.
- `TriggerConfig` moved to `mediaservo-common` (re-exported by diag) with
  explicit validation.
- Server Docker image: oxmgr 0.7.0, `diag` volume at `/opt/<brand>/var`,
  `MEM_LIMIT` passthrough, json-file log limits, `shm_size` 256m.

### Fixed
- **Server container restart reuses the persisted diag capture key**: root
  first-boot init on `etc/diag-capture.key` now accepts the existing
  service-user-owned key (mode 0600 still enforced), so `docker compose
  down -> up` and restarts keep starting instead of failing on owner mismatch.
- **Host stale FrameBus token ACL detection and repair**: `msrtc-host link
  check` / `doctor` now report stale or invalid tokens referenced by the current
  host roster (old `camera/*` topics / legacy grants) with the `token renew`
  repair command; unreferenced tokens are WARN-only and never block startup.
  `msrtc-host start/apply/restart` refuses stale roster tokens before any
  teardown/NoOp short-circuit, including when config is unchanged and old
  processes are alive.
- **Host `token renew` and `doctor --fix` safety**: renew backs up
  `etc/link/*.token` + `signing.pem` to a 0700 directory with 0600 files before
  writing, preserves remaining TTL for still-valid tokens, and rolls back all
  originals on a mid-write failure. `doctor --fix` refuses while the host is
  running or its state cannot be confirmed, and only repairs roster-referenced
  tokens when stopped (stop -> doctor --fix -> start).
- **Host streamer/capturer ACL-denied fast-fail**: permanent link errors
  (`AclDenied`, `Token`, `TopicConflict`, `IncompatibleTypes`) now log one
  actionable error naming `token renew` and exit non-zero instead of retrying
  forever or flooding `ACL deny publish` logs; transient SystemInFlux retries
  are bounded. Also corrected the `host.yaml.template` `wire:` comment to the
  `video/raw/<id>` topic namespace.

## v0.1.6 (2026-12-14) — FrameBus topic namespace
### Fixed
- **Host artifacts no longer demand a libstdc++ newer than Ubuntu 20.04 ships.** The 0.1.5 host
  package failed to start on 20.04 with ``GLIBCXX_3.4.29' not found (required by msrtc-host)`.
  Cause: the package build unset `CC`/`CXX` while putting conda's bin first on `PATH`, so the C++
  bridge was compiled by conda's gcc 14.4 instead of the system gcc 10.5. The failure was invisible
  on the build machine because the package also carried its own `libstdc++.so.6` and `RUNPATH`
  loaded it before the system copy.

  Every host binary now tops out at `GLIBCXX_3.4.26`, `CXXABI_1.3.12`, `GLIBC_2.30` — all within
  20.04's ceilings (3.4.28 / 1.3.12 / 2.30). Two consequences for operators:

  - If you run a package older than this fix, upgrade: it cannot start on 20.04.
  - Packages no longer need to ship `lib/libstdc++.so.6*`. When one does, that copy silently masks
    ABI problems on the build host, which is how 0.1.5 shipped broken. `scripts/gate-abi-ceiling.sh`
    now enforces the ceilings at package time for every bare-metal package (host and SDK) and
    refuses to produce a tarball otherwise. Server images are exempt: they ship inside their own
    container image with its own glibc.

  Verified on two independent build hosts: **aarch64 (Jetson JetPack gcc 10.5)** and
  **x86_64 (Ubuntu 20.04 system gcc 10.5)**. Both produce host binaries topping out at
  `GLIBCXX_3.4.26` with no bundled `libstdc++`; both pass `init`/`apply` after the package's
  own `libstdc++` is deleted (the 20.04 load condition). Building on x86_64 needs a system
  `g++-10`: the distro default there is gcc 9, which cannot compile the `-std=c++20` C++ bridge.

### Changed (breaking: no cross-version interoperability)
- [link] **FrameBus topics moved into one pixel tree with an explicit pipeline stage.** Old names
  and new names do not see each other: every publisher and subscriber must be upgraded in the same
  window (including external ROS nodes configured from `ros_bridge.yaml`).

  | Before | After |
  |---|---|
  | `camera/<id>` | `video/raw/<id>` |
  | `camera/v1/<id>` | `video/raw/v1/<id>` |
  | `video/<id>` (processed) | `video/proc/<id>` |

  **Upgrade procedure (one maintenance window; order matters):**
  1. Stop every publisher and subscriber, including external ROS nodes.
  2. Install the new host and SDK; run `host init` so `ros_bridge.yaml` is re-exported with the
     renamed section keys (`camera:` -> `raw:`, `camera_v1:` -> `raw_v1:`), then update the ROS
     node configuration from it.
  3. Re-sign every token: `host token renew` (backs up `etc/link` first and rewrites old topic
     names; prints what it changed).
  4. Start publishers, then subscribers. A subscriber that attaches to a topic nobody publishes
     now logs a warning naming the topic; that warning is the signal of a left-behind old name.

  The middle segment is the **stage** (`raw` = produced frames, `proc` = derived frames), never the
  source kind. A camera, a generator and a desktop capture all publish under `video/raw/` and are
  told apart by their id; the kind stays in `host.yaml` (`mode:`). `vision/`, `perception/`,
  `telemetry/`, `control/`, `status/` and `diag/log/` are unchanged.
- [link] **`ros_bridge.yaml` section keys renamed**: `camera:` → `raw:`, `camera_v1:` → `raw_v1:`.
  ROS nodes reading the generated file must be re-generated (`host init`) and updated.
- [sdk-field] **C ABI: a permission denial now returns `MEDIASERVO_LINK_ERR_ACL_DENIED` (-8) from
  `bus_publish`/`bus_subscribe`** — previously those two folded every failure into `ERR_BUS` (-4),
  so a caller could not tell "not allowed" from "the bus is broken". Already-deployed binaries need
  **no rebuild** (this is a runtime value), but any code branching on `-4` must be reviewed.
  `attach_open` already returned `-8`, and is unchanged.

### Added
- [sdk-field] **`MEDIASERVO_LINK_ERR_TOPIC_CONFLICT` (-9)** for the single-publisher rule (a topic
  that already has an active publisher). Additive: no existing code changes meaning.
  Python gained the matching `link.ERR_ACL_DENIED` (-8, which had never been exported) and
  `link.ERR_TOPIC_CONFLICT` (-9).
- [link] **Denial errors now carry a diagnosis** instead of just the topic name. `AclDenied` reports
  the caller's role, the patterns it *is* allowed, and — on token-bearing paths — a three-way answer
  about the topic: nobody publishes it, it does not exist, or it exists but was created with
  incompatible settings (which usually means an older build). The message is what C and Python
  read through `mediaservo_link_last_error`. A subscribe that succeeds while nothing is publishing
  now logs a warning rather than silently yielding zero frames.
- [link] **Migration hint in denial messages**: an old `camera/…` or `video/…` name is answered with
  the new name ("did you mean `video/raw/cam0`?"). It disappears with this migration window.

### Fixed
- [host] `host token renew` reported "unchanged / 0 renamed" for tokens whose `stats/*` grant it had
  in fact rewritten; the legacy telemetry rename is now counted like any other rewrite.
- [host] `host token renew` now rewrites old topic names as well: `camera/` → `video/raw/`,
  `camera/v1/` → `video/raw/v1/`, and publisher-side `video/` → `video/proc/` (a subscriber keeps
  `video/*`, which still covers both stages). Non-pixel patterns such as `diag/log/*` pass through
  untouched, so a log-only token re-signs byte-identically.

## v0.1.5 (2026-12-03)

### Added

- [sdk-client] Receive-side end-to-end latency reaches the client QoE snapshot:
  `e2e_latency_ms` (capture -> arrival) plus `e2e_valid`. The sender stamps the
  anchored capture clock as `user_timestamp`; the receiver binds a packet-trailer
  reader when the track is added and looks the decoded frame's RTP timestamp up
  against that stamp. `fold_e2e_sample` accepts only fresh (<5 s) and sane
  (<=9999 ms) samples: no sample, a stall, arrival before capture (clock skew) or
  an absurd value leaves the last value in place but sets `e2e_valid = 0` — show
  n/a, never 0 ms. Both hosts must be NTP-aligned. C and C++ headers append the
  fields at the tail of the snapshot (additive-only, no ABI name-set change).

- [sdk-field] Python's `link.Bus` gains `attach_file(token_path)`, the same MSTK token-file
  entry C and C++ already had (no need to split the token and verifying key by hand). It is
  also covered end to end: the SDK e2e attaches a real handle and asserts that `with` closes it
  on both the normal and the exception path.

- [sdk-field] Signaling roles are named constants instead of bare strings: `MEDIASERVO_LINK_ROLE_HOST`
  / `_PUSHER` / `_CLIENT` / `_PULLER` (C), `mediaservo::link::Role` + `role_name()` (C++) and
  `link.ROLE_*` (Python). A typo now fails to compile instead of failing at connect time; the
  accepted strings and `NULL`/empty = Host are unchanged.

- [sdk-field] The Python handle classes (`CameraSource`, `Recorder`, `Player`, `PushSession`,
  `SignalSession`, `Bus`, `Stream`) support `with`: the block exit closes the handle and does not
  swallow an exception that unwound it. `close()` stays idempotent and explicit.

- [sdk-field] The C++ frame-bus wrapper can publish from caller memory and receive into it:
  `Bus::publish(topic, data, len, meta)` (no intermediate vector; `data` NULL iff `len == 0`)
  and `Stream::recv_into(dst, cap)` (zero allocation, zero copy; the returned `FrameView`
  borrows `dst`). `kMaxFrameBytes` (4 MiB) is now published so callers can size that buffer;
  one byte over it is rejected by the bus with `BUS`, and the e2e gate pins that agreement.
  Both entries are additive — existing `publish(vector)` / `recv()` keep their semantics.

### Changed

- [sdk-field] `mediaservo_link_signal_on_event` now returns `mediaservo_err_t` instead of `void`:
  registration can fail (NULL handle → `INVALID_ARG`, closed session → `STATE`, internal lock or
  pump-thread spawn failure → `INTERNAL`). Existing compiled callers are unaffected (they ignore
  the return register); source users that took the function's address must update the type. The
  C++ wrapper's `SignalSession::on_event` returns `Result<void>` (a closed wrapper still yields
  `INVALID_ARG "closed"`), and the Python binding raises `LinkError` instead of silently doing
  nothing on a closed session. Packaging note: a binary built against the new header but loaded
  against an older `libmediaservo_link.so` reads an undefined return value from `on_event` — ship
  header and library together (the ABI name-set check cannot see this).

### Deprecated

- [sdk-field] The bare `mediaservo_last_error()` alias is deprecated (`MEDIASERVO_DEPRECATED`,
  now a new `common.h` macro); use `mediaservo_field_last_error()`. It keeps working for one
  release cycle and has no in-repo callers.

### Fixed

- [build] `build:deploy bindings` no longer dies on Ubuntu 20.04's cmake 3.16:
  the strip bridge used to force `/usr/bin` ahead of the host's PATH, overriding
  `/usr/local/bin/cmake` (3.31) and failing every `cmake_minimum_required(3.24+)`
  face. The strip now only removes conda/pixi entries and keeps the system order
  the host declares. Verified: the bindings deploy build exits 0 and the FrameBus
  tools and SDL3 build alongside.

- [sdk-field] The link C++ manual claimed `recv()` used a 16 MiB internal buffer; the code
  (and the bus cap) have always been 4 MiB. The manual, the header and `kMaxFrameBytes` now
  state the same number, and the `recv()` buffer is allocated uninitialised (one allocation,
  no 4 MiB memset). `recv()` behaviour is otherwise unchanged.

### Packaging / layout (2026-12-07)

- [packaging] `package` output is unified across targets (D309/D310): image sets land in
  `out/images/` and their arch-named archives in `out/packages/`; every release tarball
  carries a versioned top-level directory (`--strip-components=1` is correct for all),
  `arch` is normalized to `amd64`/`arm64`, and `native` defaults its brand to
  `MEDIASERVO_BRAND` when `--brand` is omitted.
- [sdk] `out/bindings` is now an independent real tree filled by `deploy bindings`
  (cmake install + stale-version sweep); `deploy sdk` no longer refreshes it. SDK
  `complete` counts `native`/`python`/`node` only — the web client is a separate JS/TS
  unit (`package sdk --only web`), not part of the native SDK's completeness gate.
- [host] the host package no longer ships `identity.json`; a site's `init` generates a
  unique `device_id` per instance (never inherit the build machine's).

### Field notes for 0.1.5 LAT

- Monitor `LAT` is empty (`—`) unless the browser runs in a **secure context** (HTTPS or
  `localhost`) and both ends are clock-aligned (NTP). On plain `http://<LAN-IP>` the
  insertable-streams APIs are disabled, so LAT shows `—` while FPS/BIT/RTT stay normal.
  This is expected; native SDK `e2e_latency_ms` is unaffected.

## v0.1.4 (2026-12-02)

### Deprecated

- [room-model] Legacy room-id forms are deprecated (PLAN §4c, five-surface warning;
  removal after P6, warns only this round). `audio-<id>` prefix inference now resolves
  to `kind=meet, video=false` (a full-duplex voice conference, RM6 — not `talk`), and the
  per-stream `<device>_<stream>` rooms are deprecated in favour of one-`view`-room-per-device
  with N producers (RM9). `mediaservo_common::room::resolve()` is the new policy authority;
  `sfu::is_audio_room()` and the discovery `room_kind()` wire projection are marked
  `#[deprecated]`. A per-room-per-process `WARN` fires on first legacy sighting, and the
  `/api/rooms` discovery entries carry an additive `deprecated{legacy,since,remove_after,
  replaced_by}` badge (omitted for kind-native rooms).

### Fixed

- [server] The server hung under 7-8 concurrent room joins (process alive, no
  longer accepting, caddy 502 `dial tcp ... i/o timeout`, manual restart only;
  measured 4.7-27 minutes). Root cause: `SfuManager`/signaling held DashMap
  guards across `.await`; parking_lot shard locks are thread-level, so on a
  2-core container the tokio workers were slept out one after another and the
  runtime stalled. Eight sites now clone the handle under the lock, drop it,
  then await (`sfu.rs` x6: produce / consume / data-produce / data-consume /
  transport-connect / stats iteration; `signaling.rs` x2: join-time cache
  replay, floor queue lookup); room creation uses an atomic `entry()` insert
  (concurrent losers drop their own Router); the consumer side drops the
  `CONS-TRACE`/`CONS-DUMP` debug RPCs (3 fewer worker round-trips per
  consumer); the deploy layer sets `RUST_LOG=info,mediasoup=error` (worker
  warnings cost about 120MB/day; the signal moves to the stream-stats surface);
  a new 20 s runtime hang watchdog calls `abort()` so oxmgr's
  `restart_policy=always` restarts the process, and a static gate forbids a
  bare DashMap guard across an `async fn` await (`tests/guard_across_await.rs`,
  including a self-check for alias bypasses). Note oxmgr allows only 3
  auto-restarts within 5 minutes before declaring a crash loop and stopping
  for manual attention, so the watchdog covers an occasional stall, not a
  stall that repeats on every restart.

- [floor] A13 producer-block (P6-2): with floor enabled, producers in rooms
  missing from the designation table started PAUSED (the produce path consults
  the floor gate unconditionally) — a silent media-block in any non-seeded room
  (meet/view/user-created). A designation-table miss now means never-gated
  (non-talk media is untouched by intercom); the dev compose no longer
  mis-seeds `audio-p0` as a floor talk room.

- The IDE bootstrap settings no longer prepend the pixi bin directory to
  the configure PATH: PolyOrch 0.9.2 delivers cargo/rustc through the explicit
  injection contract (`cmake.configureSettings`) instead, so an IDE configure
  keeps a clean PATH and environment-constitution gates such as the cxx band's
  F25 no longer skip the whole band (D51, user-adjudicated A'').

- IDE/CLI clean (`cmake --build --target clean`) no longer deletes the shared
  cargo artifacts under `target/` (the top-level libmediaservo_*.so): PolyOrch
  0.9.1 moves the lane rules to a build-tree stamp (the artifact stays off
  cmake's books), so one tree's clean can no longer wipe the .so another
  tree's configure gates on (PIT-189 live incident, 2026-11-05).

### Added

- [sdk-field] FrameBus wire v1, additive over the frozen v0 meta prefix: v1 appends a
  20-byte extension (wire major/minor, flags, plane descriptors for I420/NV12/RGBA,
  TLVs) and a v1 dialect topic `camera/v1/<id>`, so a v0 consumer keeps decoding a v1
  publisher. One capture can publish the v0 and v1 topics from the same frames
  (`wire.legacy_v0` turns the pair off); a subscriber pins the wire major through its
  token. Malformed v1 frames are rejected whole, never partially parsed.

- [sdk-field] C/C++ FrameBus surface grows additive entries — `mediaservo_link_bus_attach_file`,
  `attach_local`, `attach_auth`, `mediaservo_link_bus_wire_major`, `mediaservo_link_list_topics`,
  `mediaservo_link_stream_on_frame` (+ C++ `Bus`/`Stream` RAII wrappers). The callback form
  stops after three consecutive callback errors instead of spinning.

- [sdk-field] Local bus auth: before any shared-memory attach the client checks the bus
  socket's peer uid (`SO_PEERCRED`) against the configured consumers, optionally shared
  through a socket group for multi-user boxes; denied peers get a typed error, not a hang.

- [host] `host token issue --all` now issues the v0+v1 credential pairs a capture publisher
  and a pusher subscriber need; `host link` writes/inspects the bus drop-ins and
  `host link check` validates the wiring. Window capture publishes `camera/<id>` and
  `camera/v1/<id>` side by side.

- [deploy] The SDK field package ships the FrameBus debugging surface when the build machine has
  the X11 dev headers: `bin/mediaservo-framebus-viewer` (imgui topic list + video tiles, prebuilt
  with the SDL3/ImGui license files) and the C/C++ console examples. Without those headers the
  package carries the console/TUI tools only (a WARN names the rebuild command). The host tree
  installs the runtime `libmediaservo_link.so` plus a brand-named viewer when it is built.

- [gui-deps] One supply decision for every GUI command:
  `MEDIASERVO_GUI_SUPPLY` / `--supply auto|system|pixi` resolves to
  `supply=system|pixi|none` with a printed reason (system headers first, then
  the gui-deps pixi environment), and `build example` / `build gui-deps` /
  `deploy` / `package` read that one answer instead of probing headers
  themselves. `--provider` stays as the low-level escape; `supply=none` is a
  normal answer (skip with a WARN, refuse only an explicit viewer build).

- [gui-deps] The pixi provider lane is wired end to end: `build gui-deps
  --supply pixi` installs into `<anchor>/sdl3-pixi/` from the `gui-deps`
  environment (system compilers, no `.pixi` path in the output binaries), and
  `build example framebus_viewer --supply pixi` builds the viewer against that
  tree. The examples configure records the provider, so switching between the
  system and pixi trees reconfigures instead of importing the wrong SDL.

- [sdk-field] FrameBus telemetry moved to its own namespace: the streamer publishes
  `telemetry/stream/<stream-id>` instead of `stats/stream-<id>`, the ACL grant is
  `telemetry/*`, and the data-flow monitor subscribes the same name. Tokens issued
  before the rename migrate in place with the new `host token renew [<dir>]`
  (same signing key, re-signed claims, per-token diff line, idempotent; covers the
  ROS token and custom topic grants that `token issue --all` skips).

- [sdk-field] The viewer's message/telemetry pane is now always visible when a topic
  cannot be read: the right pane is a container child, the bottom slice is reserved for
  messages *or* subscribe errors (140px), and the auto-discovered credential prefers
  `agent.token` (Monitor: camera + telemetry) over the vision publisher token, which
  could only ever be denied. `[ui] wall=/msgs=/errors=` prints once per second, and
  `scripts/e2e-viewer-ui.sh` renders the viewer headless and asserts the video-tile,
  message-table and error bands all contain text pixels (wired into `all-gates --full`
  and CI).

- [sdk-field] The FrameBus viewer's right pane is split: video sources get a wall
  that picks a 1/2/4/6/9 grid with 16:9 tiles, while `telemetry/*` and `vision/*`
  topics land in a compact message table (wire/format/fps/bytes) instead of an empty
  video tile. Subscribe errors and status share the bottom row, so checking a
  telemetry topic no longer costs a 260px blank box.

- [sdk-field] The debug tools default to the video source plane: `framebus-stats` /
  `framebus-top` subscribe `camera/*` (v0 + v1) when no `--topic` is given, the
  viewer checks those topics on startup, and frames marked `FORMAT_JSON` (telemetry,
  vision results) never enter the video stats — the tools print one
  `[bus] skipped N non-video topic(s)` line instead.

- [gui-deps] One desktop profile only: the headless SDL build is retired (`build gui-deps
  --profile headless` errors; `MEDIASERVO_ALLOW_HEADLESS_VIEWER` and `MEDIASERVO_REQUIRE_VIEWER`
  are dead and only warn), and the install tree converges to `<anchor>/sdl3[-<provider>]/` with
  the archive-cached work dir. `build example` (all), `build bindings`, `deploy` and `package`
  skip the viewer with a WARN when the X11 dev headers are missing (rc=0); only an explicit
  `build example framebus_viewer` fails. The viewer reports `profile=desktop x11=yes|no` from
  SDL's runtime driver list, so a binary that cannot open a window is never staged. The host
  runtime `libmediaservo_link.so` now follows any FrameBus tool, not the viewer.

- [sdk-field] `framebus-stats` and `framebus-top` need no arguments: they run the same
  credential discovery as the viewer (env -> instance dir -> cwd -> executable dir,
  printed as `using <path>`) and subscribe to every topic the token may read. Topics
  the ACL does not grant are skipped with one summary line instead of an error each,
  so a shared bus full of other consumers' topics stays readable. The discovery
  cascade now lives in `examples/sdk/common/link_discovery.hpp` (one copy for all
  three tools).

- [sdk-field] FrameBus debug tools ship in the host and SDK packages: `framebus-stats` (line
  output, script-friendly) and `framebus-top` (ANSI dashboard; without a TTY it prints the same
  `[stats]` lines). Both link the C ABI only — no SDL/X11 — and are installed as
  `<brand>-framebus-*` in a host tree and under their fixed names in the SDK.

- [admin] Floor REST (P4-1): `GET /api/admin/floor/:room` (snapshot + policy)
  and `POST .../force-release|mute|mode` behind the admin/dispatcher gate.
  Every mutation reuses the floor wire path (one audit line, media-first
  reconcile, room broadcasts — no side door); force-release audits
  `force_release` with the ADMIN actor (never misattributed to the holder).

- [admin] `AdminEvent::floor_changed` push (P4-2): one event per floor mutation
  on the admin events WS (< 1 s), carrying room_id/generation/summary —
  consoles refresh immediately; the 5 s poll stays as a fallback.

- [rooms] Managed-room store (P4-3, O20/RM12): `GET/POST /api/admin/managed-rooms`
  + `GET/PUT/DELETE /:id` backed by `rooms.yaml` (atomic tmp+fsync+rename
  write-back, refuse-on-corrupt startup, one audit line per mutation). The
  configured kind AND video flag override id inference at runtime (no restart
  — a managed `meet` with `video: false` IS the voice domain). The collection
  lives at `managed-rooms`, NOT `/rooms` (that path is the runtime room list).

- [turn] `GET /api/admin/ice-servers` (P4-5): coturn short-term credentials
  (`use-auth-secret`, HMAC-SHA1, draft-uberti) from
  `config.turn {secret, uris, ttl_secs}`; empty secret = TURN disabled (LAN
  default). `SfuMicProducer`/`SfuConsumerClient` accept `iceServers` (scoped
  injection over the transport window).

- [floor] WS-level O22 negative verification + r3-K3 disconnect injection: a new
  `floor_ws_e2e` integration suite drives a live WS client — an undesignated room
  answers exactly one 4032 per floor command with ZERO `floor_*` frames in the
  drain window (O22), and a designated room passes the kind gate to hit the
  eligibility gate's own 4032 (the two gates are distinguishable on the wire).
  Disconnect now injects `FloorEvent::Leave` before the registry unregister —
  the floor releases and the head is promoted immediately on a hard disconnect
  (previously it lingered until the max_hold timeout).

- [room-model] O19 producer-label convention + bitrate clamp: the canonical
  producer-label set for `view`-room camera views is `front / left / right /
  rear / ambient` (`mediaservo_common::room::PRODUCER_LABELS`) — the consumer
  subscription-filter vocabulary (RM9/O21); the server does not enforce it
  (RM10: labels are advisory, legacy short forms like "fl" keep flowing).
  Produce-time bitrate caps are enforced server-side: each RTP encoding's
  `maxBitrate` is clamped to video 2.5 Mbps / audio 64 kbps (absent values get
  the cap; explicit lower values are kept).

- [floor] §3.4 media-first reconcile (O23): after every floor decision the media
  plane is reconciled BEFORE anything is announced — resume the granted sessions'
  producers; only on resume success is the grant broadcast (pauses stay async
  best-effort; a failed pause closes the producer + one audit line). A failed
  resume rolls the grant back: the queue head is promoted through a bounded
  cascade (Release semantics) and the rolled-back peer gets a private
  `FloorDenied{NoMedia}`; a cascade supersedes the stale collective signals with
  one authoritative state announcement. Producers in floor rooms still start
  paused unless their session is already granted. The reconcile success arms the
  §3.2 media watchdog: a grantee whose media never confirms within
  `media_grace_secs` (2 s) is released (`MediaDown`) and the head is promoted.

- [floor] §3.3 role-scoped snapshots (D12/D16): `floor_state` for admin/dispatcher
  includes the pending queue; operator/viewer (field scopes) get a snapshot with
  the `queue` key omitted entirely (mirrors the reference wire contract). Join and
  resync both scope by the session role.

- [floor] §3.2 timers: `FloorLimits` grows to the §3.2 field set (`max_hold_secs` 45,
  `media_grace_secs` 2 — arming needs the media plane and lands with the O23
  reconcile rewrite, `rate_limit_per_min` 30, `priority_ceiling` 100). A per-server
  supervisor (1 s tick) releases grant windows past `max_hold` through the standard
  pipeline (`FloorIdle{timeout}` + queue promotion + audit) and evicts empty floor
  rooms after the idle TTL. Floor requests are rate-guarded per connection (fixed
  one-minute window; over the room's `rate_limit_per_min` -> private
  `FloorDenied{RateLimited}` + audit), and the effective request ceiling is now the
  lower of the sender's role cap and the room cap.

- [floor] §3.5 authz: floor commands are kind-gated to designated `talk` rooms
  (`MEDIASERVO_FLOOR_ROOMS`, comma-separated room ids, seeds the designation set;
  P4 `rooms.yaml` takes over the seeding, the gate reads the same set). A non-talk
  room answers 4032 "floor commands require a designated talk room" + one
  `AuthorizationDenied` audit line and never carries floor state (O22 negative).
  Floor requests are priority-mapped by role (dispatcher/admin 100, operator 50,
  viewer 10): a request above the sender's ceiling is denied privately with
  `FloorDenied{ExceedsCeiling}` (never silently clamped); FloorRelease/FloorResync
  now answer 4032 instead of dropping silently. Every floor mutation emits one
  `AuditEvent::FloorAction` line; registration additionally requires the
  designation, so joining an undesignated room no longer spawns floor state.

- [protocol] `SIGNALING_PROTOCOL_VERSION` 3 -> 4: eleven additive floor-control
  variants (dialect 4; `MIN_SUPPORTED` stays 1; `PROTOCOL_MIN_FLOOR = 4`).

- examples c band CMake-ized (`examples/c/CMakeLists.txt`, ruling 3=B): deck/field/link
  build as `mediaservo-example-<dir>` against the `mediaservo::<sdk>` link faces;
  the e2e gcc path is unchanged. All four example language bands (c/cxx/py/rs) now
  expose IDE run buttons and F5 debug rows through the PolyOrch faces — no
  hand-written `.vscode` entries remain (the MANAGED-marker imgui_viewer attach
  row and the `build examples` task are deleted; generated rows replace them).
  Enable paths: the `build example` bridge (now also exporting compile_commands
  for clangd, `.clangd` pinned to the bridge tree) or the new `all-examples`
  preset (CMake configure/build/test), which carries `PolyOrch_VSCODE_DEBUG_ALL=ON`.
  Requires PolyOrch >= 0.9.0 (per-tree region slicing: two trees against one
  source never erase each other's debug rows; cross-tree duplicates dedup
  skip-on-name).

- [examples] top-level examples/ aggregator with language bands (plan
  directory-artifacts-convergence batch ①): the cxx island moved from
  bindings/cxx/examples to examples/cxx (band root stays standalone-configurable);
  CLI example verbs accept [band/]name (bare = cxx); G4 upgraded to
  dir+prefix==target==artifact — targets/artifacts carry the mediaservo-example-
  brand (dir names unchanged); IDE run buttons pinned WORKING_DIRECTORY to the
  repo root (imgui.ini lands there regardless of binaryDir)

- [examples] batch ②: crate-embedded usage material consolidated to the top-level
  tree — C examples per domain under examples/c/{deck,field,link}/ and C++ demos +
  the standalone ros2_node project under examples/cxx/crate-examples/ (one level
  deeper than the G4 glob by design); e2e-bindings and the sdk-cxx/field-guide doc
  paths follow the move; no new CMake targets (material, not lanes)

- [examples] batch ③: python usage examples relocated from
  bindings/python/mediaservo/examples/ to examples/py/ (never wheel content — the
  pywheel staging rm stays defensive; CLI gains `run example py/<name>`); fixes two
  latent NameErrors carried from the old location (missing `import os` in
  vehicle_push.py / vehicle_signal.py dev-mode path lines)

- [examples] batch ④: Rust usage examples converge into one workspace-member
  package examples/rs (8 [[example]] lanes, C-D6=B all-converge ruling); the crates
  keep no example slots, and what the old in-crate position gave for free
  (tokio/serde_json/tracing/image/eframe) rides the package's own dependency table.
  CMake face per C-D10=B': per-lane build buttons (PolyOrch D40 EXAMPLE), IDE source
  mounts, run buttons (GUI flavor for the display trio), ALL aggregate, clean through
  polyorch_rust_clean(PACKAGE examples), double-FATAL disk<->table registry audit, and
  a ctest roster limited to the server-free self-terminating square-gen

- [examples] batch ④ fix: the `viewer` lane had been dead since it was written — it
  hard-coded `NativeTransform` while its own `#![cfg(feature = "backend-yuv-sys")]`
  demanded the other backend, and `required-features = ["backend-native"]` cannot be
  satisfied inside a graph whose client/field/webrtc deps unify yuv in (media's two
  backends are mutually exclusive by compile_error). Both transform demos now go
  through media's backend-agnostic `ActiveTransform` alias: no lane carries
  required-features, viewer builds, and the change stays inside examples/ (zero SDK
  surface touched)

- [examples] batch ④ CLI: `run|build example rs/<name>` take the cargo track, `test
  example [<band/>name]` routes to the right ctest roster (cxx: core, rs: example_<name>),
  `list example` prints all three bands; the cxx band's F25 probe now skips only its own
  band (no cache flip), so an activated shell no longer drops the sibling rs face.
  Duration note: the rs face compiles into the build tree's isolated .cargo-target (a
  cold cache is ~450 crate units); the ALL aggregate is the expensive leg

- [deploy] deploy-guard two modes: refuse (default, unchanged) and teardown
  (host face stop-first: unit -> daemon -> family, CWD-scoped to the target
  prefix); host IDE target runs teardown; single-writer flock per deploy
  binaryDir; guard lock anchored to the script dir

- [deploy] parent-root msrtc-deploy-{server,host,bindings} buttons (msrtc
  brand + parent out/ pinned at the callsite); submodule defaults now land in
  the submodule's own out/ (W1)

- [gui-deps] sr8 third-party dependency face consumer lane (plan
  polyorch-sr8-thirdparty-face P3-P5; supplier = PolyOrch D50): GUI deps now
  ride the PolyOrch thirdparty verbs -- cmake/gui-deps/ (recipes + patches) is
  the single definition point; SDL3 is built/installed by the explicit verb
  `./mediaservo.sh build gui-deps [--profile auto|headless|linux-desktop]
  [--provider none|system|pixi] [--release]` and consumed through its upstream
  SDL3Config as SDL3::SDL3-static + the alias MediaServoGui::SDL3 (configure
  never builds -- a missing prefix FATALs naming the verb, an IDE reconfigure
  costs seconds); Dear ImGui stays a source wrapper compiled per consumer
  (fetch-only recipe); the hand-written find_package(X11) wiring under
  examples/ retired behind MediaServoGui::X11; the OPTIONAL pixi provider
  fills missing dev packages through the isolated gui-deps environment with
  sub-path-only injection and a readelf runtime audit (OFF by default -- the
  system toolchain stays the constitution, F25 unchanged); new CI leg
  test-gui-x11 pins the desktop compile gate (explicit X11 dev group, the
  error-handler compile asserted from the build log; compile gate, never a
  window run)

- [gui-deps] sr8 P7c ecosystem intake leg (dev-only; plan
  polyorch-sr8-thirdparty-face P7c; supplier = PolyOrch D50 P7a/P7b):
  `./mediaservo.sh build gui-deps --ecosystem vcpkg|conan --pkg NAME
  [--generate-ecosystem] [--release]` acquires a library from an ecosystem
  instead of a source archive, driven by
  cmake/gui-deps/recipes/<pkg>-<ecosystem>.json over the committed pin island
  cmake/gui-deps/pkg-deps/<pkg>/ (one island carries vcpkg.json AND
  conanfile.txt+conan.lock, so switching lanes is a one-line provider edit and
  neither lane can age the other's artifact). Strict-first: with no pre-baked
  pack the leg refuses and prints a copy-pasteable generate command -- nothing
  is fetched implicitly; --generate-ecosystem is the single network step and
  its result packs into .cache/3rdparty-ecosystem, which outlives the build
  anchor so every later run reuses offline. --ecosystem never combines with
  --provider/--pixi-env/--profile: those are the build-time dependency and
  desktop-profile axes, different questions from where a library comes from.
  SDL3 and Dear ImGui stay on provider "source" (they carry a patch and a
  branch, O-13), the default gui-deps path is byte-identical, and no CI leg is
  added (network + duration; conditional on a real migration need). fmt is the
  proof library, not a shipped dependency.

### Fixed

- [gui-deps] sr8 P7c hygiene pass (adversarial self-review O1/O2/N1/N2 +
  supplier-side O3/N4): the ecosystem work anchor moves under the F10
  umbrella (build/3rdparty-ecosystem -> build/3rdparty/ecosystem; the pack
  cache stays in .cache/3rdparty-ecosystem by design); the layout probe
  drops two candidates that no measured artifact ever carried
  (find<pkg>-config.cmake, <pkg>Config.cmake -- both verified absent from the
  packed fmt trees); PolyOrch: BINARY_CACHE on the conan lane now warns
  instead of silently no-op'ing (it is a vcpkg-lane switch), the conan
  generate lane documents its in-anchor caches as ephemeral acceleration
  (mirroring the vcpkg lane), and the two e2e island guards watch anchored
  generated names with a count lower bound instead of an exact EQUAL 3 the
  comment itself called a lie. Verified: suite 97/8/39 unchanged, both e2e
  PASS under POLYORCH_TEST_E2E=1, both legs reuse offline from the new
  anchor (pack hit, zero tool calls), the two-axis refusal still rc=2, and a
  probe shows the BINARY_CACHE warning firing before the tool rung.

- [deploy] deploy host stop arm routed through the CWD-scoped helper (the
  inline unscoped pkill could kill same-named processes of another prefix)

- [deploy] deploy target lock anchored to the script dir; missing flock is
  fatal (fail-closed); HOST_BIN_NAME empty-brand form corrected to the
  upstream CLI name

## v0.1.3 (2026-10-23)

### Removed
- [deploy] SR6 P3 half-B retired the weaknet python judge/emit pair: `scripts/weaknet.d/judge.py` (baseline-pairing verdict) + `scripts/weaknet.d/emit.py` (scenario plan grammar) are DELETED, and the submodule's cross-language contract test `crates/mediaservo-weaknet/tests/scenario_judge_contract.py` (importlib-loads judge.py from the parent) with them. The judgment now lives in the agent itself: `mediaservo-weaknet measure <probe.jsonl> <timeline.jsonl> [--tol 0.95]` (submodule 67821a8) is a 1:1 port — verdict-parity judged on 5 frozen input/verdict pairs BEFORE deletion (tests/goldens/, incl. a byte-copy of the real 2026-09-08 V4 harness run; stdout bytes + rc equal, `nan` spelling identical). ⚠ anything calling `python3 scripts/weaknet.d/judge.py ...` directly must switch to `msrtc-weaknet measure ...` (same inputs, same verdict table, same exit semantics: rc 1 iff any room FAIL). The emit grammar was already parsed in-Rust (scenario.rs); the goldens are now the sole truth source (N3 golden-fixture discipline).
- [deploy] SR6 batch-beta-2 retired the LAST python CLI: `scripts/mediaservo_cli.py` is DELETED, its remaining verbs moved onto the `mediaservo.sh` bash driver riding the existing cmake/Rust/CPack faces — `build all|web|host|server|client|bindings|example` (+ `build-host`/`build-server` aliases and the `build:deploy` composite), `run example` / `test example` (+ the F25 sanitized-env bridge), `package host|server|sdk-field|sdk-client|bindings` (CPack driver: brand/version reads, C43(8) dirty-bump WARN, staging hygiene reaper; the pack legs in `cmake/MediaServoPack.cmake` are untouched), and the `-h` usage face (static text, banner-free as before). The driver only invokes language tools — zero hand-placed artifacts (SR7/SR4 contract); the wheel tag restamp is the single documented interpreter-inline exception (measured 10-23: no uv/wheel-cli tool face exists; H3 class, commented at the call site). Dead python twins swept en route (COMPOSE_BASE, HOST_BINS, the three wire-version getters — cmake owns those sources since P1/N2). User-facing forms through `./mediaservo.sh` / `./msrtc.sh` are UNCHANGED (per-face before/after matrices: server/bindings delivery trees byte-identical modulo the documented 8-artifact pip per-run set; `run example` dummy-run byte-identical; package tar name sets identical and per-file md5 parity except per-run credentials, init-baked absolute paths, and pip artifacts; negative-arg shapes byte-matched against the argparse captures). ⚠ anything invoking `python3 scripts/mediaservo_cli.py <verb>` (or `python .../mediaservo_cli.py`) directly now gets FileNotFound — switch to `./mediaservo.sh <verb>` (or `./msrtc.sh <verb>`), same flag surface; scripts and docs in-tree were retargeted the same stroke.
- [deploy] SR6 P2 batch-beta-1 retired the LAST ops verbs from `scripts/mediaservo_cli.py` onto the `mediaservo.sh` bash driver: `deploy host` + `deploy server` (the driver only orchestrates — guards, brand resolve, stop-first via the live instance binary, the cmake app-tree route, the oxmgr vendor copy, the managed-binary `init`, `env.sh`; stateful oxfile/Caddyfile merge stays owned by init [bF3] and delivery layout by MediaServoAppTree.cmake rows — nothing re-implemented), `config show|set|validate` (validate now rides the `mediaservo-gates config-validate` Rust face — serde_yaml port of the pyyaml verdict; the whole verb moved at once, one verb one owner), and the `e2e`/`test` forwarders (suite table restored from the python face's last living shape — the `_E2E_SUITES` NameError residual open since c9d4acb/2026-08-27 is structurally gone; `host` remapped to the renamed `e2e-deploy-host.sh`; bare `test` = the workspace cargo run; `test example` stays python — it shares `build example`, next batch's surface). User-facing forms through `mediaservo.sh`/`msrtc.sh` are UNCHANGED (per-face before/after matrices: rc, stdout line-sets, throwaway-tree deploy name/md5 parity except per-run credentials and init-baked absolute paths; e2e/test negative-arg messages byte-matched against the argparse capture). ⚠ anything invoking `python3 scripts/mediaservo_cli.py {deploy,config,e2e,test}` directly now gets argparse rc=2 — switch to `./mediaservo.sh <verb>` (or `./msrtc.sh <verb>`). `./mediaservo.sh e2e` requires a suite argument (it never worked bare; README corrected).
- [deploy] SR6 P3 half-A retired the four build-gate python checkers onto the new in-workspace Rust face `tools/mediaservo-gates` (binary `mediaservo-gates`, subcommands `changelog|lanes|openapi|parity`, N4 ruling A'): `scripts/gate-changelog.py`, `scripts/gate-lanes.py` (its `--self-test` planted-drift contract preserved as the `lanes --self-test` face + unit fixtures), `scripts/gate-openapi.py`, `scripts/gate-parity.py`. Rules migrated verbatim, verdicts diff-judged face-to-face (exit code + flagged list byte-identical incl. one live planted-drift run each). `scripts/all-gates.sh` now builds the binary once and calls it directly; ci.yml mirror steps invoke the same face (C46 single semantic source — the ci inline copies had drifted, folded). ⚠ anything invoking `python3 scripts/gate-{changelog,lanes,openapi,parity}.py` directly must switch to `target/debug/mediaservo-gates <sub>` (or `cargo run -q -p mediaservo-gates -- <sub>`) from the repo root.
- [deploy] SR6 P2 batch-alpha retired eight more CLI verbs from `scripts/mediaservo_cli.py` onto the `mediaservo.sh` bash driver: `doctor`, `list example`, the `start|stop|restart` + `run server|host` guidance arms, `logs`, `status`, `clean`, and the `deploy bindings` leg (host/server deploy legs stay python until batch-beta). User-facing forms through `mediaservo.sh`/`msrtc.sh` are UNCHANGED (per-verb before/after matrices byte-identical incl. brand shape and the deploy-bindings dst-tree md5/link census). ⚠ scripts invoking `python3 scripts/mediaservo_cli.py <verb>` directly for these verbs now get argparse `invalid choice` rc=2 — switch to `./mediaservo.sh <verb>` (or `./msrtc.sh <verb>` from the release shell).
- [deploy] Three retired verbs (SR6 walkthrough rulings V1-V3): the transitional web runtime family (`run web`/`start web`/`stop web`/`restart web`/`status web`) — web is cluster-managed, use `msrtc-server start <dir>` (⚠ scripts driving the standalone CLI caddy must switch to the cluster); `ci` — the one true gate surface is `all-gates` (C46); `install` — the word now names only CMake's internal placement (`cmake --install` inside `deploy`), never a CLI verb (F31).

### Added
- [deploy] `mediaservo-server init` (every instance init, including the one `deploy server` runs) now rotates a STALE `run/oxfile.toml` / `etc/Caddyfile` to `.bak` BEFORE its exists-skip and re-renders in the same call -- the deploy-time Python guard (`_drop_stale_server_oxfile`) ported into the managed binary [bF3]: triggers are server-entry command basename drift (`*-server` shape gate), a weaknet-serve entry missing or drifting while the weaknet bin ships, and a Caddyfile without the `handle_path /weaknet` reverse-proxy block while the bin ships; bin absent = no entry expected = zero churn. Hand-edited `[apps.env]` lines re-absorb from the rotated file via the existing PIT-160 merge (baked values win -- the Python `_reapply_carried_env` half is covered by `merge_manual_env`, no second implementation). The Python guard stays the deploy-path owner until the SR6 batch-4 retire.
- [deploy] Per-crate clean buttons on the shared-target presets (`host`/`server`/`all`): `mediaservo-*-clean` and the app-bin `mediaservo-*-bin-clean` alias run `cargo clean -p` through the sanctioned command wrapper (per-package scope only — the whole-face wipe stays banned there so the bare-cargo gate cache survives; separate-face presets keep their existing whole-face clean button). Needs the vendored PolyOrch v0.5.0 (supplier D44).

### Changed
### Changed
### Changed
- [deploy] `deploy bindings` cross-tree is a pure cmake route now (SR6 batch-5
  face 3): the language-native subtrees of the delivery tree (wheel/, node/,
  docs/, lib/python3.*/ pip site-packages) ride MEDIASERVO_BINDINGS_SRC mirror
  legs inside the SAME `cmake --install` pass that lays the rule-owned half —
  python's sweep copy loops are deleted (one route, one owner). The verb always
  reconfigures (SR7 freshness rule: the mode cache is this call's truth, never
  the build verb's leftover). The rule-owned pkgconfig/cmake/lib/include trees
  stay non-mirrored (two-writer disease stays cured). Judge: fresh cross-tree
  deploy of the built delivery tree — file name+md5 set and symlink pairs
  IDENTICAL to its source; same-tree in-place branch behavior unchanged.
- [deploy] `build bindings` node-package + docs-volume placement are cmake install
  rules now (SR6 batch-5 face 2). New cache knob `MEDIASERVO_BINDINGS_SRC` on the
  bindings face: EMPTY (the build assembly — the CLI resets it explicitly so a
  deploy-run cache can never flip the mode) registers the node/mediaservo/
  {mediaservo.node, package.json, lib/index.mjs} rows sourced from
  target/{profile} + repo (the same files python's copy2 read; the .node rides
  install(FILES) so --strip — measured NOT to touch FILES rows, SR5 P7 — keeps
  copy2 bytes), the remove-then-copy docs/sdk-cxx pair (deleted-volume-residue
  discipline ported 1:1), and the stale wheel/site-packages sweeps (09-17
  unordered-glob ENOENT + V1b/10-22 corpse guards — same position in the chain:
  this --install completes before pip re-lays what pip owns). python keeps only
  the pip IMPERATIVES: wheel BUILD inputs (staging mirror, _libs feeds, tag
  rewrite) + the pip wheel/install invocations — the SR4 §1.3 wheel-contents
  verdict, marked batch-5 ruled-away at the site. Judge: fresh temp-root rebuild
  byte-identical to the pre-change baseline (63/63 names+md5, 8/8 links; only
  the documented per-run pip 8 drift).
- [deploy] `build server` / `build web` assembly now rides the SR7 app-tree cmake
  rules (SR6 batch-5 face 1). `_cmd_build_server` hand-laid no more: the bin
  copy/swap/legacy-reclaim block and `_build_stage_weaknet`'s branded placement
  are deleted (that step is now a pure cargo compile with the same WARN-only
  polarity), `_stage_web_to_out` is retired (dist -> web moves as a rm -rf leg +
  install(DIRECTORY) pair), and one `cmake --install` pass lays
  bin/{brand}-server, bin/{brand}-weaknet and web/. New cache knob
  `MEDIASERVO_APP_STAGING`: '' = deploy landing rows unchanged; `build` = fresh
  target/{profile} artifacts hunted first, landed through swap legs (file(COPY)
  + file(RENAME) = the atomic .new/os.replace semantics — build must never
  truncate a live cluster's running binary; deploy may only because it stops
  first) and NO root entry shortcuts (a build-staged tree stays bin/etc/web,
  exactly python's shape); `web` = placement-only lane for `build web` (the
  vite/pnpm INVOCATION stays CLI-side, language-native per F30). Judge: fresh
  `build web && build server && build bindings` into a temp out root — 63/63
  file name+md5 set and 8/8 symlink pairs byte-identical to the pre-migration
  baseline except the documented pip-owned artifacts (wheel, RECORD,
  direct_url.json, 5 __pycache__ pyc — rebuilt per run even pre-change).
- [deploy] SR7 T4 call-site consolidation: `deploy server|host` = brand-resolve →
  (pre-bF3-compatible) stop-oracle + one cmake configure/install pass
  (dedicated `build/app-tree` dir; the layout rides the MediaServoAppTree rules) →
  stateful calls unchanged (oxmgr vendor copy, init render, web move, env.sh).
  The Python stale-oxfile/Caddyfile guard and its env re-absorption twin are
  DELETED — `mediaservo-server init` owns rotation + merge alone (bF3 port
  5255a13: migrate_stale_files runs as init step 0, BEFORE the exists-skips;
  verified end-to-end on a temp prefix: drifted server-entry command -> .bak
  rotation -> re-render -> "merged 1 manual env entries", ops line survived).
  ⚠ Deploy-path stderr no longer carries the old "run/oxfile.toml stale —
  backed up..." python wording (the init message is the single surface now), and
  a pre-5255a13 instance binary performs no drift rotation: re-init with the
  current build after brand/bin-name migrations. deploy help + epilog state the
  cmake-rule fact (five-role wording: parent msrtc.sh/mediaservo.sh carry no
  placement-implementation claims; the Rust -h env-usage asset is untouched).
- [deploy] SR6 P1 L1: `package sdk-client` lays its release tree with cmake install
  rules (new `cmake/MediaServoPack.cmake` + install-time legs for the domain sweep,
  lib link pairs, manifest.json, the version contract file and the F11-X CHANGES
  slice) and packs the staged tree with native CPack TGZ (`cpack --config`,
  CPACK_INSTALLED_DIRECTORIES). Naming owner moved to cmake (package-root.txt
  readback — python computes no second copy of the tar name). Judge: extracted
  tree byte-identical to the pre-change baseline (file+symlink+dir name sets,
  per-file md5, 0 drift). The remaining targets keep the python staging branch
  until their own legs land (one-leg-one-owner).
- [deploy] SR6 P1 L2: `package sdk-field` (and the `bindings` one-cycle alias —
  naming slot `sdk`, own cache dir, same leg) rides the CPack route too: the wheel/,
  node/ and lib/python3.*/site-packages payloads stay pip-built and are absorbed as
  staged directories (CPACK_INSTALLED_DIRECTORIES design (c)); manifest components
  gain the node/python discovery entries. Judge: extracted tree byte-identical to
  the pre-change baseline (0 md5 drift).
- [deploy] SR6 P1 L3: `package server` rides the CPack route too — SR7 placement
  rows plus install-time legs running the STAGED binary itself (lifecycle probe,
  then `init` rendering Caddyfile/oxfile/secrets into the staging root — design (e),
  zero second implementation), the oxmgr vendor copy row, the web move and the
  PIT-119 bin strip. Judge: file/link/dir name sets identical; the only md5 drift
  is staging-absolute paths baked into run/oxfile.toml(+.bak) — the python route
  baked its own temp path the same way — plus the CHANGES slice advancing with
  this file. `package host` keeps the python branch until its leg lands.
- [deploy] SR6 P1 L4: `package host` rides the CPack route — SR7 bin rows + oxmgr
  copy row + install-time legs (staged-binary `init` with the brand env, the
  generated env.sh, run/logs + recordings, PIT-119 strip). Judge: file/link/dir name
  sets identical, env.sh byte-equal; the remaining md5 drift is the per-staging
  random credential material (identity.json, signing.pem, the six *.token,
  issuance.jsonl) and the staging-absolute token_path baked into ros_bridge.yaml —
  properties the python route had identically (the baseline carries its own random
  keys and temp path). CHANGES.md drift = this file advancing. All four targets now
  pack through cmake + CPack; the python staging/tar mechanics die the closing
  stroke.
- [deploy] SR6 P1 closure: all four `package` targets ride cmake install rules +
  CPack TGZ; the python staging/tar mechanics are DELETED (-261 lines in
  mediaservo_cli.py: _stage_sdk_package, _write_version_file/_write_manifest_file/
  _write_changes_file + the _changelog_slice family, strip_package_binaries, the
  routing-set constant, tarfile/platform imports). The verb keeps invoke + brand +
  lifecycle only (F29/F30 split): C43(8) dirty-bump guard, staging temp dir and the
  staging-scoped daemon reaper unchanged. Gates: e2e-package --sdk-only RC=0 (the
  18-process managed cluster census untouched — guard asserted), all-gates quick
  PASS, gate-py-retirement EXEMPT=44/RETIRE=8.
- [deploy] `deploy host` lays its branded bin tree through CMake install rules
  (SR7 T3): the 8 app binaries (mediaservo-host + the seven host-<role> lanes,
  D269 names host-<app> -> <brand>-<app>) are PROGRAMS+RENAME rows over the
  cargo target/<profile> dir, the bin whitelist residue reclaim and the root
  entry shortcut are install(CODE) legs (cmake/MediaServoAppTree.cmake). The
  per-name N3 census: every name is cmake-visible -> zero ruled-away bins.
  Flags unchanged; deploy still never starts anything. Delta: the host bin exec
  bits normalize 775 -> 755 (cargo dir's group-write umask was inherited by
  python copy2 before; install(PROGRAMS) permissions are deterministic).
  oxmgr (vendor archive layer) and env.sh (generated text) stay python —
  ruled-away markers at their call sites.
- [deploy] `deploy server`'s etc template landing moved to the cmake rules (SR7
  T2): the first-writer-wins mirror (PIT-160 — an ops-edited etc/server.yaml or a
  hot-written devices.yaml survives every redeploy, byte-preserved) is one
  install(CODE) leg over a configure-time glob of the delivery tree in
  cmake/MediaServoAppTree.cmake. Shape deviation from the plan's "install(FILES
  RENAME)": the destination-exists condition + the dynamic source set (out/etc
  carries runtime registry data, proven as-found) make static FILES rows wrong.
  The app-tree configure now uses its own build/app-tree directory (preset
  default's recipe with a -B override) so the IDE default tree never inherits
  app cache variables. No flag changes; deploy output lines for per-file keeps
  moved into the captured install log.
- [deploy] `deploy server` lays its bin tree through CMake install rules now
  (cmake/MediaServoAppTree.cmake, SR7 T1 / F32-C): `bin/{brand}-server` and
  `bin/{brand}-weaknet` are PROGRAMS+RENAME rows over the same dual-source hunt
  (out/server/bin upstream→brand, weaknet falls back to target/ with the absent
  WARN skip), and the bin whitelist reclaim, root entry links and old-brand
  link cleanup are install(CODE) legs. The hand-laid copy/rename/chmod/sweep/
  link loops in the CLI are deleted (one leg, one owner); the stale-oxfile
  re-render decision belongs to Rust init alone (bF3 port 5255a13). Flags and
  the "deploy does not trigger builds" contract are unchanged; layout judged
  byte-identical against the pre-change deployed tree. Transient double name
  during an upstream→brand migration (copy + reclaim replaces the atomic same-
  dir rename) — final tree identical.
- [deploy] `status server` / `logs server` (native mode) now forward to the deployed instance's own binary and its `run/logs/` cluster tree instead of the fossil `server-native.pid/.log` probes (dead writers since the T21 run-server retirement — the probes reported not-running under a healthy oxmgr cluster). Instance not deployed = rc=1 with the deploy hint; compose mode unchanged.
- [deploy] Build/ops CLI surface (SR6 batch-1): `up|down|exec|ps|data|dev|version` moved from `mediaservo_cli.py` to bash-ownership in `mediaservo.sh` (identical flags/output; shell entry unchanged). `version` now reports the true workspace version (the python constant had drifted at 0.1.0). ⚠ direct `python3 scripts/mediaservo_cli.py up ...` style calls must use the shell entry point.
- [deploy] The crates-lane ctest entries now register through the vendored PolyOrch CTEST keyword (supplier D45, v0.6.0): same 11 test names, same env-sanitized command vector as the IDE test buttons by construction (the hand-rolled bridge that read supplier internals is retired — zero internal-surface left). No user-visible behavior. Honest delta: a hypothetical cross-posture lane would now carry the button's full `--target`/linker-env argv in its ctest entry too (dormant — lanes are host-posture only today), and the entry command is quoted VERBATIM-style by the verb rather than raw by the bridge.
- [deploy] The `startup` verbs are registration-only now (user ruling 2026-10-19, superseding the same-day k21 interim shape): `startup on` writes + enables the autostart unit and NEVER starts processes (to run an instance use `start <dir>`); `startup off` disables + removes the unit file and NEVER stops running processes; on peer-registration conflict the interactive arm un-enrolls the peer's registration only (no process stop), and non-interactive runs warn and register instead of aborting. Boot behavior is unchanged: the unit's post-start apply hook (k19) still reconciles the fleet at boot. ⚠ Scripts or muscle memory relying on `startup on` starting the instance must add an explicit `start <dir>`.
- [deploy] The build surface rides one CMake assembly route (PolyOrch adoption S0–S6, F25 consolidation): presets are now `default|bindings|host|server|all` (product-shaped, shared target/ under host/server/all; the parent ms_rtc repo `include`s this file — single recipe source, no mirror drift). `scripts/pixi-init.sh` delegates to the supplier standard bootstrap (auditable installer, conda-forge preflight, lock-drift recovery; `PIXI_VERSION=<v>` opts existing hosts out of the pin). IDE build/test buttons + ctest bridge ship via `all` (11 crates + app binaries) and www node lanes via `server` (pnpm dispatch per supplier D43; the admin->client `workspace:*` edge makes a stale SDK-bundle rebuild impossible — PIT-194 class). CLI verb names, outputs, and the bare-cargo `all-gates` entry are unchanged.
- [sdk-field] [sdk-client] `mediaservo-<sdk>.pc` version stamps follow each DOMAIN crate's own version (cmake renderer at `bindings-gen/`), replacing the single field-crate stamp — identical values today, decoupled from the first independent domain bump onward.
- [deploy] The C++ examples island no longer ships a preset: it SELF-CHECKS the shell (F25). Configuring with `-DMEDIASERVO_BUILD_EXAMPLES=ON` from an activated conda/pixi shell now warns and force-disables the mount (never silently misbuilds against conda headers); legit routes are a plain shell with the -D flag or `mediaservo.sh build example` (sanitized env bridge). ⚠ Manual IDE/CLI users who configured `--preset examples` previously: use the -D route or the CLI verb.

### Added
- [deploy] `startup status` (no-arg inventory) now tags every unit with attribution -- `[own]` (this instance tree, resolved from the running CLI's location or cwd), `[other]` (same brand, another instance), `[stale]` (binary gone; boot already skips it via ConditionPathExists) with a `(this instance)` note when it is yours, `[?]` (unresolvable) -- prints the instance directory as a `path:` line (ExecStart-derived paths are marked `(from ExecStart)`), and sorts own-first / stale-last. The zombie hint and the `startup off <dir>` argument now appear together on screen. Server inventory mirrors the face; `startup status <dir>` gains the path line (no tags -- already scoped). Motivation: live operator feedback -- units of other instances looked like "foreign services" with no path to act on.

## v0.1.2 (2026-10-19)

### ⚠ Upgrade Notes
- [protocol] The StatusReport config echo is PRESENCE-gated, not version-gated: a vehicle that
  never ran the config core (or an old agent) simply omits the fields — consumers must render
  "unknown/gray" for absent fields, never infer a healthy default. Same rule for ConfigPush
  `actor` (absent = old server or unknown origin).
- [host] The signaling room default chain changed: an instance WITHOUT an explicit `signaling.room`
  now derives the room from the system hostname (derived from the system hostname at runtime) instead of
  the shared "vehicle" literal. Fleets upgrading with unset rooms will re-register under per-host rooms —
  set `room:` explicitly to keep the old room name.
- [host][server][sdk-client][sdk-field] english-only-migration (C49): all artifacts and
  user-visible text are now English — log/error/audit message WORDING switched from Chinese to
  English. Operational greps must switch keywords (e.g. streamer subscription line now
  "FrameBus subscribed", no-frame timeout now "no frames for ..."; "acl denied: <topic>" kept).
  Historical keyword forms: submodule git history before this change.
- [sdk-client] client-cxx `client.hpp` was missing `#include <chrono>` — every consumer of
  `Consumer::on_qoe` failed to compile since the 2026-10-09 QOE merge (latent debt, caught by the
  migration gate rerun of test-cxx).
- [host] host.yaml edits (file save / ConfigPush / CLI `start`/`apply`/`restart`) now mean a
  full ordered teardown + fresh start of the host cluster — maintenance-window semantics, a
  stream interruption of roughly 10-60s per accepted change. Invalid configs are REFUSED
  without touching the running cluster; removed streams are deregistered automatically (no
  ghost slots); `stop` now exits non-zero when survivors remain.

### Added
- [protocol] StatusReport gains the optional config-ledger echo quartet `config_running` /
  `config_file` / `config_last_push` (short12 fingerprints) + `config_flags` (pending/error/
  conflict lamps); ConfigPush gains optional `actor` (the authenticated admin account behind
  the REST push). Purely additive: serde defaults + skip keep the old wire byte-identical, no
  dialect bump. Absent echo = legacy vehicle (no ledger on disk) — the cloud shows GRAY, never
  green (T1b6 k9).
- [host] config-ledger block in `status` (running/file/last-push fingerprints + pending/
  boot-pending/conflict lamps + newest history) and a WARN-tier config-lamp check in `doctor`
  (T1b5 k5/k8; conflict recomputed at each commit point and each landed cloud push).
- [host] recorder roster tri-state (host-ops-hardening T1-e): `record.enabled: false` in
  host.yaml now ALSO removes the recorder app from the rendered oxfile roster (no process, no
  oxmgr slot). Key absent or `true` keep the legacy shape byte-identical (the process starts
  and parks immediately when disabled). The program-side gate (`record_config` default + the
  expected process set) is unchanged; render↔expected alignment is pinned by tests.
- [host] iceoryx2 residue drift sentinel (T1-c): `status` and `doctor` count node dirs under
  `/tmp/iceoryx2/nodes` plus `/dev/shm/iox2_*` entries against the live app count (slack 8)
  and WARN on persistent drift — the corpse signature left by refused-start or crash churn
  (start/restart self-clears, C25).
- [host][server] startup log retention + decision audit (T1-d, N5 ruling A): the systemd
  anchor unit now carries `OXMGR_LOG_MAX_SIZE_MB=10` / `OXMGR_LOG_MAX_FILES=3` /
  `OXMGR_LOG_MAX_DAYS=7`, and a successful `startup on` prints the audit pointer
  `daemon decision audit: journalctl --user -u <unit> -n 50` (journald captures the daemon
  stdout — daemon reload decisions become auditable after the fact).
- [protocol] wire-compat-governance (C50, user-ratified 2026-10-14): four-plane compatibility
  governance convention — P1 signaling = dialect integer negotiation (min-clamp, 4101), P2
  media = capabilities content negotiation (no version numbers), P3 IPC/SHM = FrameMeta
  WIRE_VERSION hard gate + same-machine pairing, P4 SDK ABI = soname + manifest tuple.
  Codifies: three hard additive rules, permanent back-compat window (MIN=1; legacy-shape
  removal = user ruling + semver major + warning section), upgrade order (server-first),
  announcement lanes keyed on release events with the behavior-identical same-release
  bridge form legal, security lane (immediate, user-gated, minor+warning exempt from major),
  interop-down plane-attribution SOP, and design forbidden zones. Gate `
  scripts/gate-wire-changelog.sh` now pairs protocol.rs wire-shape diffs with a
  CHANGELOG [protocol] entry (fixture-verified); packaging (G1/D-H14): manifest.json +
  {target}-version.txt carry the signaling tuple {signaling_protocol_version,
  signaling_min_supported} next to frame_meta + token_schema, all derived from Rust source.
- [host] config activation runs through a single executor core (host-ops-hardening T1″ A‴,
  batches k1/k2/k4): every config change — cloud ConfigPush, local file-watch, boot, CLI —
  converges into one flock-serialized path: validate gate (parse + D274 enum gates +
  hmac-key existence + C40 token pre-check whose refusal carries the `token issue --all`
  hint), staging render (the live oxfile is only swapped by an atomic rename once the gates
  pass), reverse-order teardown sourced from the LIVE registry, C25 SHM clear, a
  residue-verifying gate that refuses to start over corpses (brand-aware instance-scoped
  survivor scan), and a prepare/commit ledger at `run/config-state.json` (three-fact model:
  `running` = what IS running, `pending_apply` = crash-recovery marker, `history` rows with
  origin/actor). Four bells ring it: push-immediate, file-watch (two-sample debounce),
  boot-reconcile (pending-commit fast path, zero churn), CLI.

### Fixed
- [deploy] Autostart units are boot-robust (k19/k20): `ConditionPathExists` makes a moved/deleted instance tree skip cleanly at boot instead of crash-looping 203/EXEC forever, and an `ExecStartPost` idempotent `apply` (guarded by `TimeoutStartSec=240`, waits up to ~120s for NTP then proceeds best-effort, always exit 0) revives the fleet after cold boots where the oxmgr daemon came up on an unsynced fake clock and discarded its registry (observed on a real Jetson: 2023 fake clock at unit start, time synced 73s later, state.json left empty; warm restarts in the same session restored fine — the cold/unsynced delta). Host and server renderers carry the same shape.
- [deploy] `package host` is now side-effect-free on live machines: staging runs skip the process-family stop entirely, the stop branch only touches systemd units whose OXMGR_HOME equals the target prefix (C50 — a brand-wide glob once tore down a running vehicle cluster during packaging), and any daemon spawned inside the staging tree is reaped when packaging finishes. Packages built on one machine no longer affect that machine's running instance.
- [host] k12: unit renderer and CLI now share ONE daemon-identity derivation (home-path ports + OXMGR_DATA_DIR everywhere) and refuse to spawn a parasite daemon onto an occupied instance home — the dir-vs-home port split-brain that made autostart daemons invisible to CLI verbs is closed at the root.
- [host] k14/k15: `startup on` now enables linger itself (no sudo via polkit; guidance fallback on refusal — never blocks the verb), and an explicit relative dir that nests inside the current directory is caught with a named warning instead of silently resolving out/host/out/host; help text states T1″ apply semantics.
- [host] k13: start/apply NoOp now requires a LIVE roster, not just a matching fingerprint — a half-dead cluster (missing/errored apps) is recovered by a full execute instead of being told "cluster untouched" (F20). All four bells (file/boot/push/CLI) benefit.
- [host] (Jetson aarch64) `mediaservo-host` now links glib/gobject/gio explicitly (gated build.rs: aarch64 + system glib-dev present; x86_64/CI untouched) — lib-test artifacts no longer die with conda-glib "DSO missing from command line" (PIT-199 family). Running dev-profile host binaries additionally needs `LD_LIBRARY_PATH=$CONDA_PREFIX/lib` (conda FFmpeg .63 sonames; recorder crash-loop shared the same root symptom).
- [host] k0 (host-ops-hardening F15): the stop self-proof scanned a hardcoded list of
  legacy process names, so "sweep verified ✓" printed vacuously on branded trees
  (real processes are `msrtc-*` — none of the needles could match). Sweep names now
  derive from the active brand prefix plus the legacy `host-` forms, pinned by a
  `/proc`-backed negative fixture (a live `msrtc-agent`-named process must be flagged
  as leftover). Pre-existing false-green in production tooling; ships ahead of the T1″ batch.
- [server] admin dashboard play grid was stuck at one column regardless of the Columns
  buttons: the english-only migration dropped the opening `/*` of a two-line comment in
  `Dashboard.css`, and the browser CSS parser swallowed the whole `.video-grid { display: grid }`
  block with the stray `*/` junk. Repaired; full-site CSS comment-balance sweep shows no
  other occurrences. Build/vitest/playwright-computed-string checks all passed over it —
  visual layout smoke is now a required step for asset-wording rounds (see status ledger).
- [host] K3 v1 regression (same-day follow-up): the explicit-dir gate collected tail args
  only for `logs`, so `monit`/`ps` never saw the directory argument — they failed with
  "explicit instance-dir required" even when one was passed (commands unusable), and the
  wrapper handed `fixed` to oxmgr twice (`ui ui`). Unified tail collection + single pass;
  `logs` keeps the process-name passthrough (last pathlike positional = dir).
- [server] `monit`/`ps` accept the same optional dir form (strict resolution, `.server`
  guessing sealed) — completes the K3 promise that both sides tightened consistently.
- [host] signaling room default is now fleet-safe: an unset `signaling.room` now derives the vehicle room from the SYSTEM HOSTNAME at runtime (fleet-safe; the old shared "vehicle" literal survives only as the last-resort fallback when the hostname is unreadable). Manual `room:` always wins. NOTE: an earlier init-time bake of the hostname was REVERTED before release - it leaked the packaging machine's hostname into distributed packages (cross-machine room contamination).

### Changed
- [host] host.yaml.template comments revamped (thin config / fat docs): 112 -> 70 lines, no archaeology in the file (see CHANGELOG history), per-line enum quick-reference; keys, values and semantics byte-equivalent (rendered key-set asserted).
- [host] vendor oxmgr file-watch retired — config edits are applied ONLY by the config-core
  (push/watch-bell/boot/CLI), closing the ungated global-restart + ledger-desync hazard (T1b7;
  the ⚠ maintenance-window note in T1b4 now holds in full). The rendered oxfile keeps `cwd`
  (path resolution + daemon-cwd independence) but no longer emits `watch`/`watch_delay_secs`.
  Deployed trees pick this up when the T1b7 binary re-renders the oxfile (build:deploy / start).
- [host] `stop` now exits non-zero when survivors remain (T1-k10 post-stop ground truth):
  after the sweep self-proof completes, the process table is re-checked for family processes
  (brand-aware name set, dev binaries under a `/target/` path component excluded, own pid
  excluded). Each survivor prints `stop: SURVIVOR pid=<pid> exe=<cmdline-first> owner=<OXMGR_HOME
  or "owner unknown">` and flips the exit code to 1. Report-only — the check never kills
  (name-don't-kill); an empty survivor set keeps today's exit behavior exactly.
- [host] root fix for oxmgr CLI IPC daemon spawning (startup-stop-followups K3): (1) full
  instance env coverage — every oxmgr subprocess from the host CLI and the translate layer now
  sets both `OXMGR_HOME`+`OXMGR_DATA_DIR` (all four keys, same shape as server);
  (2) `monit`/`ps`/`logs` instance-dir resolution (K3 v2): the old cwd-default `.` is gone (it
  let any directory resolve a `<cwd>/run/oxmgr` daemon address and silently spawn a
  default-location daemon via oxmgr CLI IPC); the dir is now an optional trailing pathlike
  positional (e.g. `msrtc-host ps out/host`, `msrtc-host logs cam0 out/host`) or a strict
  smart default (cwd instance / instance beside the binary). No provable instance → exit 2
  with a hint — the legacy `.host`/`.server` guessing is sealed for these proxy commands.
- [server] `stop -g` summary line reports skipped/failed separately (direct-kill gate skips =
  a distinct Skipped state, no longer lumped in with kill failures):
  "Reap summary: via daemon N / direct-killed M / skipped K / failed J". **Exit code behavior
  change** — pure skips (daemon still alive / entry present, no overstep into direct kill)
  with a clean final-state signature scan change exit code 1→0; skips where the final state
  still has a signature-hit survivor still exit 1 (final-state leftovers count as failures,
  existing semantics unchanged); kill issued but process still alive (EPERM/D-state) still
  counts as failed.
- [host] `start`/`apply`/`restart` now run the config-core (T1b4 k3): `restart` = the core
  with force=true (EX-4 — the fingerprint short-circuit is the ONLY thing skipped, every gate
  stays), `start`/`apply` = force=false with an honest fingerprint NoOp. The raw `oxmgr stop
  <oxfile>` + pre-clear + `oxmgr apply` trio is gone: teardown sources from the live registry
  (covers leftover ghosts the oxfile no longer lists) and C25 clears exactly once per
  reconciled run. A fully clean `stop` clears the ledger `running` row, so the next
  start/wake reconciles instead of no-oping onto a dead cluster.
- [host] `startup on` wake reconciles through the core (`origin=wake`) instead of a raw
  apply: ledger current = zero-churn NoOp; registry emptied by `stop` or edited while down =
  ordered full teardown + fresh apply (closes the corpse-start bypass R3/OL-3 host-side).
- [server] `startup on` wake gained the minimal counterpart guard (kept self-contained —
  the server crate does not depend on the host crate, C21): a non-empty instance registry
  (own `oxmgr list --json`) skips the wake apply, the daemon already owns the run; a query
  or parse failure proceeds with the apply exactly as before (fail-open — the wake step
  gains no new hard gate).
- [deploy] release packages now carry platform/arch: `<brand>-<target>-<ver>-<os>-<arch>.tar.gz` (Go/Docker short form: linux-amd64 / linux-arm64), top-level dir matches; prevents same-name collisions across machines and self-explaining downloads.
- [deploy] `host init` template now ships the real-vehicle shape: defaults.sources carries the typical full tuning block (v4l2 1920x1080@30, reconnect 5000), source entries are minimal (id/mode/input - inheritance demonstrated), and a generator color-bar fallback stream is included so a fresh instance publishes video even with no camera attached. (New instances derive stream room cam0/generator instead of cam0-stream - fresh installs only, existing configs untouched.)

### Added
- [server][host] startup conflict gate v2 (startup-hardening S1): `startup on` now scans every
  autostart anchor unit of this product (server+host dual domains, brand-aware exact prefixes
  — including the legacy `oxmgr-host-`+OXMGR_DATA_DIR old form and both default/branded
  forms), parses the other instance's ports (server=server.yaml/Caddyfile/oxfile three
  sources; host=host.yaml gateway port+oxfile) and intersects them with this instance's.
  Same-kind collision: interactive three-way choice on tty (don't install / uninstall the
  other and take over / handle manually); on non-tty it refuses and lists both sides' units/
  instance directories/conflicting ports in detail; cross-domain collision (server↔host): no
  longer skips the comparison, the intersection downgrades to a warning confirmation
  (overwrite / cancel / allow parallel); no intersection = coexisting install. The other
  side's uninstall action details are shown before executing; unrecognized `oxmgr-*` units
  are only WARN'd, never taken over (guard against TalkServo same-family misidentification).
- [host] startup platform wording fix + non-Linux thin adaptation (startup-hardening S4):
  help text "three platforms" changed to "Linux=systemd user unit; macOS/Windows=use the
  oxmgr service (not verified built-in)"; non-Linux `startup on/off/status` changed from a
  stub message to forwarding `oxmgr service install/uninstall/status --system auto` (exit
  code passthrough; singleton form — instance env not injected, multi-instance autostart is
  Linux-only, WARN noted).
- [server][host] post-install health probe for `startup on` (startup-hardening S3): after
  `enable --now`, poll `systemctl --user is-active` for ≤5s (10×500ms, same stepping as the
  stop self-check), then re-check for 2s after the first active that it is still active
  before reporting "daemon started ✓"; a failed seen during polling fails immediately (no
  idle waiting, with a port-conflict quick-guess line), a failed re-check = late bind failure
  warning, not active within 5s = timeout — all three failures print a `journalctl --user -u
  <unit> -n 20` pointer and exit 1 (no more false success). The probe checks unit state only,
  not application readiness (ports left to doctor).
- [server][host] `startup status` full inventory + no-argument `off` form (startup-hardening
  S2): no-argument `status` (the new default) prints a four-line health panel per unit —
  enabled/daemon/linger/instance bin alive — with linger state via
  `loginctl show-user $(id -u) -p Linger` (falling back to /var/lib/systemd/linger on
  failure), disabled gets an enable-linger pointer; deleted bin (legacy install-host form) is
  marked "will fail at boot" + cleanup pointer; daemon failed gets a journalctl diagnostic
  pointer; unknown `oxmgr-*` units WARN'd one by one. Exit codes are script-consumable:
  0=all healthy, 1=any zombie/failed/no unit. `status <dir>` kept as a single-instance filter
  (same four-line panel). No-argument `off`: exactly one unit stops it directly; multiple
  units = tty list choice (including [0] all) / non-tty refuses with the listing; zero units
  = idempotent 0; `off <dir>` unchanged.
- [server] `stop -g|--all` global reap (global-reap T3): sweeps every one of this product's
  server-cluster processes across directories and daemons by process identity (argv signature
  + caddy disk marker guarding against cross-product misfire) — processes under an instance
  daemon are gracefully reaped via their own daemon (preventing `restart_policy=always`
  resurrection), orphans are direct-killed as the last resort with a banner; `-g` combined
  with a directory argument = exit 2. Summary table "via daemon N / direct-killed M / failed
  K" + final-state signature line + an "instance daemons untouched (not targets)" note; exit
  code = failure-count semantics, same as the existing stop. Directory `stop` (with sweep
  fallback and port-attribution self-check, T2) is behaviorally unchanged.
- [server] `stop` now sweeps leftovers + ownership-attributed self-check (global-reap T2):
  after the registry stops its processes, a /proc scan finds this instance's leftover
  processes (including the split form registered under a shared/default daemon — the
  2026-10-12 "stop said stopped but 9800 was still held" incident shape), reaping them
  gracefully via their owning daemon (preventing `restart_policy=always` resurrection); only
  when both registry lookups miss does it SIGTERM→SIGKILL direct-kill and print a banner;
  daemon reap failure automatically degrades to direct kill. The completion criterion is
  upgraded to port-level ownership attribution (9800/8080/9810): this instance's leftover
  holding a port = failure with per-case identification; a stranger (this product's instance
  from another directory / an unrelated process) holding a port = WARN+success, not a false
  failure. Instance daemon death / missing oxmgr no longer exits early — the sweep runs all
  the same. Default-daemon operations are env-isolated: the four OXMGR_* keys are explicitly
  cleared, so operator shell residue can no longer silently route "default daemon" operations
  at an instance daemon.

### ⚠ Breaking Changes
- [sdk-client] ⚠ breaking: the cockpit C ABI is fully renamed `ms_client_*` →
  `mediaservo_client_*` (S6 batch 1b, zero aliases, old names not kept); `login` switches to
  the flat parameter form (the old config-struct form is retired, the struct definition kept
  for one cycle); `control_on_ack` switches to cumulative form + token out-parameter (new
  `control_off_ack(token)` to unregister; the old "re-register replaces" semantics are void);
  `control_producer_ids` unified to the needed-overflow feedback form. C++ side in sync:
  `Control::on_ack` returns `Result<uint64_t>` (token), `Error` gains `wire_code`/
  `retryable` machine-readable fields (the other three families stay 0/false, source
  compatible). ⊘ old forms kept for one cycle (behavior byte-identical, batch 2 retires
  them): `last_error` process-global / `consume_video` first route / `video_stats` session
  union. Migration = mechanical prefix replacement + the three signature points above.

### Added
- [server] doctor/contention dual-daemon registry split detection (T5, identify-don't-kill):
  doctor gains a [warn] — if the shared/legacy daemon registry ($XDG_DATA_HOME else
  ~/.local/share/oxmgr/state.json; the plan text's ~/.oxmgr was a misquote) contains a row
  whose cwd belongs to this instance, report name/id/pid with the "pin OXMGR_DATA_DIR +
  reconcile via `oxmgr list`" remedy (not counted as failed); at start, when a port is
  occupied and /proc cannot locate an old instance, the same criterion identifies "the
  occupier sits under the old shared daemon". The criterion = cwd ownership
  (status-independent), targeting the 2026-10-12 "stop said stopped but the port was still
  held" incident shape (instance table empty + default holding everything); no automatic
  kill/migration (PIT-98).
- [server] two new doctor checks — web port drift WARN (server.yaml/env intent vs Caddyfile
  artifact; after the D-A re-ruling the only drift alarm channel; parse failure skips per
  contract) and an `announced_ips` staleness WARN (a yaml-configured IP ∉ local interfaces in
  bare-metal form; container posture exempted as INFO; reuses the sfu
  `use_bare_metal_listen`/`detect_all_ips` same-source criteria, no second enumeration copy)
  — both WARN only, the doctor exit code contract unchanged. The docker server.yaml template
  drops the zero-consumer dead key `rtc_ports_range`; the `DEFAULT_WEB_PORT`/
  `WEAKNET_SERVE_PORT` default constants are consolidated into `mediaservo-common::config`
  as a single source (T6b(2), same pattern as `DEFAULT_SFU_PORT`; weaknet `DEFAULT_LISTEN`
  does not depend on common and keeps its hand-copied constant + cross-reference comment
  anchor).
- [server] init-generated `server.yaml` template comments completed (T6a): added comment
  examples for the four fields `tls`/`ws_max_message_size`/`api_keys_file`/
  `api_token_ttl_secs` (three elements: purpose/default value/activation stage; `tls`
  annotated with required sub-keys + yaml shape), and clarified `announced_ips` (unset =
  auto-detect, bare metal may omit the whole block, containers must set it) and `web.port`
  (after changing it, delete etc/Caddyfile and re-init; rendered once) — correct
  configuration achievable from the comments alone, no source reading required; a
  ServerConfig field coverage audit test guards the comments against rot.
- [server] manual `[apps.env]` lines no longer lost after redeploy/rebuild: on oxfile
  re-render, manual env keys are auto-merged from the old file (falling back to the
  run/oxfile.toml.bak snapshot when live is missing) — system keys `MEDIASERVO_SFU_*` always
  follow the current render, old values never resurrect; on manual-key conflicts the old
  value wins (user intent); an unrecognizable old file degrades to a plain render with a
  warning, never blocking start. The notice line also reports "merged N manual env entries"
  (PIT-160 root fix).
- [server] `sfu.port` in `server.yaml` now takes effect (fake-key defused): the SFU listen
  port resolution order = yaml `sfu.port` > env `MEDIASERVO_SFU_PORT` > default 20000 (D-B
  ruling, same shape as `web.port`; previously only env was honored, a yaml value was
  silently ignored). The default 20000 converges to the single constant
  `mediaservo_common::config::DEFAULT_SFU_PORT`, also referenced by the env help master
  table render.
- [deploy] `deploy bindings` prefix default = `<out>/bindings` (bindings are purely static
  and stateless; the out root follows the calling shell — msrtc.sh=main repo out,
  mediaservo.sh/bare CLI=submodule out; an explicit `--prefix` overrides). host/server
  required-prefix semantics unchanged.
- [host][server] start/stop conflict doctor (start-conflict-doctor): when a port is
  occupied, the occupier is automatically identified (pid/binary path/stale-upgrade leftover
  (exe deleted)/parent process) with handling advice; after stop completes, a self-check
  verifies the process table is empty ("reap self-check ✓"), preventing a false success from
  poisoning later operations. Identify-don't-kill — the handling decision is left to ops.
- [sdk-client] video_stats JSON contract extended (additive): five new fields
  jitter/frame_dropped/nack_count/pli_count/fir_count — always carried by libwebrtc
  inbound-rtp, the abstraction layer previously forwarded only 10 fields; union semantics =
  jitter takes max, counters sum (aligned with the web play detail layer).
- [sdk-client] cockpit C ABI/C++ batch 1b new surface (28 symbols): multi-route `Consumer`
  (`session_consume`→id/stats/close handles, each route with an independent frame pump, no
  cross-route coupling, close bounded ≤250ms); session state observation (`session_state`
  snapshot + `session_on_state` cumulative callback, Disconnected/Connected/Reconnecting/
  Failed wire values 0..3); `wait_video` pure wait (targeted entry for multi-route
  orchestration); handle-level error slot (`session_error` machine-readable
  code/wire_code/retryable + `session_last_error` text; `strerror` static message table);
  control backpressure observation (`ready_state`/`buffered_amount`); user_free contract =
  exactly once per registration (on_state→session_close, consume→consumer_close,
  on_ack→off_ack pump reclaim or control_close). The C++ mirror = the `Consumer` RAII class
  + `State`/`DcState` enums + `wait_video`/`consume`/`off_ack`/`ready_state`/
  `buffered_amount`; the `consume_video`/`video_stats` old bridges kept.
- [sdk-client] cockpit SDK (Rust surface, S6 batch 1a): automatic reconnect on signaling
  link loss (backoff + resume-ticket priority, auth family terminal, Consumer frame streams
  survive reconnects, `connection_state()`/`set_auto_reconnect()`); multi-route consumption
  via `Consumer` objects (one handle per producer, pause deferred to batch 2);
  machine-readable errors (`wire_code()`/`is_retryable()`); control channel backpressure
  reads (`ready_state()`/`buffered_amount()`). C/C++ surfaces open in later S6 batch 1 cuts.

- [server] consumer-facing room discovery `GET /api/rooms`: the room list is visible with an
  account JWT (admin/dispatcher see all online rooms; viewer/operator filtered by allowlist,
  edits hot-apply); offline/unowned rooms are not listed; the response carries only room_id
  and kind (video/audio), replacing "type the room name by hand" onboarding. First cut for
  the p3 GUI examples; the C++/Rust SDKs will provide a `list_rooms` convenience wrapper
  (later cut).
- [sdk-client] `mediaservo_client::list_rooms(http_base, jwt)`: room discovery convenience
  function (GET /api/rooms → `Vec<RoomInfo>{room_id, kind}`, usable as a free function
  before a session); login/discovery share the same hand-written HTTP surface (zero new
  dependencies); authorization rejections return `ClientError::RestRejected{code, message}`.
- [sdk-client] C/C++ binding `ms_client_list_rooms` (C ABI, JSON array passthrough +
  `needed` overflow feedback — a new buffer contract; the `control_producer_ids` cap blind
  spot is not repeated) and C++ `client::list_rooms()` (header-only, auto-grows and retries
  once on overflow, 64KiB cap). ABI table 12→13 symbols reconciled green.
- [sdk-client] C++ example command surface `./mediaservo.sh list/build/run/test example
  [name]` (p3 W0): artifacts in `target/examples/bin/` (not in the delivery tree); GUI
  dependency archives SDL3 release-3.4.16 + Dear ImGui v1.92.9b (3rdparty/ local zip +
  sha256 ledger); the new example directories `imgui_viewer` (empty-window skeleton) and
  `imgui_shell` (rendering shell) in place, `control_demo` migrated into the unified
  aggregator.
- [host][sdk-client] e-stop key file channel aligned across vehicle and cockpit: new
  `MEDIASERVO_CONTROL_HMAC_KEY_FILE` (vehicle-side controller, 0600 permission gate +
  panic-on-read-failure early death = a security feature refusing silent degradation, same
  discipline as the cockpit `hmac_key_file`); both ends share the common single-source
  loader. The plaintext env form is kept for migration compatibility.
- [host][deploy] e-stop key config joins the render chain: host.yaml gains
  `[control].hmac_key_file` (relative paths resolved against the instance root) → a missing
  file at deploy time fails the render (before any process is launched), translated into the
  host-controller `--hmac-key-file` argument (explicit > env var, read failure = error
  early-exit, no silent downgrade); unconfigured = the dev migration form, byte-identical
  (zero disturbance on private/dev networks). Production e-stop signature verification
  converges from the "manual env three-piece set" to one config line.
- [deploy] delivery size root fix: the .so binaries assembled for bindings and the
  wheel-embedded _libs are `strip --strip-unneeded`ed before leaving the build (debug
  symbols were the entire cause of the fat 528MB→**80MB** wheel). Zero impact on the
  exported ABI (.dynsym untouched; symbol audit / consumer linking / find_package all
  re-run green).
- [deploy] release packages gain `manifest.json` (N2 discovery surface): a mechanically
  derived component enumeration (lib/header/pc/cmake component names + `requires_ffmpeg`
  **per readelf DT_NEEDED evidence** — deck=true, field/link=false) and protocol pairing
  (frame_meta wire version source-generated); ROS/packagers/CI can judge the capability
  surface without parsing CMake. The sdk-field/sdk-client two packages each take shape.
- [deploy] release packages split into the F12 dual halves: the `package` target now forms
  **sdk-field** (device half: field/link/deck libs + C/cxx headers + Python wheel + node)
  and **sdk-client** (cockpit half: client lib + headers + pc + cmake as an independent
  component set, zero device-surface mixing); the old `bindings` target is renamed
  `sdk-field` (one-cycle alias, package name still sdk with a WARN). Package names
  `<brand>-<target>-<version>.tar.gz`, all four forms; each package's CMake component
  surface is rendered per domain (the cockpit package's find_package only recognizes
  client; mistakenly requesting field errors out explicitly).
- [deploy] release package CHANGES.md mechanical slicing (F11-X): the repo-root single
  source routes entries into host/server/sdk packages by `[scope]` tag (protocol rides
  all three packages, deploy rides the two cluster packages; untagged historical entries
  are carried in full = prefer completeness over omission); CI enforces that new
  Unreleased entries carry an in-vocabulary tag (missing/out-of-vocabulary = red).
- [sdk-client] CI `test-gui` job: GUI example compile gate + `ctest -R core`; SDL3/ImGui
  in-repo archives, zero network; aggregator SDL audio backend default OFF guard
  (clean-ubuntu prevention). The examples directory gains a README (IN/OUT + **cockpit
  dual-room convention** (media `<vehicle-room>_<stream>` / control `<vehicle-room>`) +
  headless acceptance usage).
- [sdk-client] session video stats surface `ms_client_session_video_stats` / C++
  `Session::video_stats()`: inbound-rtp folded into flat JSON (bytes/frames/resolution/
  fps/loss), the data source for mini-stats rendering (Rust-side fold rules pinned by unit
  tests; C surface uses the same needed-overflow contract).
- [sdk-client] example shell `viewer_core`: RateEstimator (Δt=0 holds, counter regression
  re-anchors, never a negative rate) and dependency-free JSON scalar extraction; ctest
  `-R core` acceptance in place.
- [sdk-client] C binding video-consumption crash fix: reactor panic in the frame-pump
  thread (argument construction outside block_on) — before the fix, the C/cxx
  consume_video receive thread died silently (always reproducible with multi-route
  video; four consecutive panics confirmed in the spike).
- [sdk-client] **Fix: non-browser SDK video playback stops refreshing ~1 second in**
  (known issue closed). Root cause = the track wrapper object that registered the sink is
  destroyed on scope exit, and its destructor takes the just-registered sink down with it
  — all previous "track rebuild / thread context" hypotheses were falsified; in practice
  the wrapper is newly created on every fetch and its pointer constantly changes. The fix
  = hold the wrapper paired with the sink from registration; a 90-second dual-source
  cross-check (callback frame count vs libwebrtc decode count) matched 2700/2699 with zero
  decay. Also removed the rescue/track-rehook patch machinery (its premises were dead and
  it caused duplicate delivery).
- [server][sdk-client] room discovery completion (W4d): `GET /api/rooms` previously
  reported only registered rooms — the media per-stream rooms
  (`<vehicle-room>_<stream-id>`, PIT-140 v2) are produced by the streamer without a
  RoomJoin, so SDK consumers could not discover playable rooms from the list. Now stream
  rooms are derived from StatusReport(connected), owner inherited from the base room
  (allowlist filter applied in the same direction; offline streams not derived), kind in
  three facets = video (stream room) / control (vehicle room, no video producer) / audio.
  `imgui_viewer` in sync: checking a stream room auto-merges the vehicle control room tile
  (the dual-room convention as the product form), auto-discovery fallback, and a fix for
  the room-name parsing off-by-one (a latent bug carried for years by the explicit env
  channel, now surfaced).
- [sdk-client] e-stop signing surface exposed in C/C++ (W4b): config gains
  `hmac_key_file` (key file channel, 0600 permission gate + non-empty + trailing newline
  stripped, G13 = keys never in argv/env plaintext); `ms_client_session_emergency_stop` /
  C++ `Session::emergency_stop(ctl,…)` dual-path delivery (DC fast path signed + signaling
  audit copy). No key configured = unsigned (vehicle side without a key = migration
  allow form; vehicle side with a key rejects unsigned = correct ruling). ABI 14→15;
  `imgui_viewer` e-stop button switches to the signed entry (signed/unsigned wording
  follows the config state).
- [sdk-client] GUI example `imgui_viewer` W3b first cut: login → join → consume →
  **I420 texture to screen, full chain** (new shell components: FrameStaging pump
  thread → main-thread latest-frame slot + VideoTexture SDL IYUV station). Headless
  acceptance `SDL_VIDEODRIVER=dummy` + `MSRTC_RUN_SECS` self-exit + `[frame] cb=/tex=`
  dual counters — CI can accept the video chain without a display.
- [sdk-client] GUI example W4 merge round: login panel (password input, G13) →
  `/api/rooms` multi-route selection (one session per room) → Tiles page 1-3 column grid
  + mini-stats row (kbps/fps/resolution, consumer of the W3a asset) → Control page
  (chassis steer sliders + ack echo + RTT; e-stop button in unsigned form, the signing
  cut is on record). Headless CI channel: MSRTC_PASS+MSRTC_ROOM auto login/join,
  `[tile]` anomalies printed explicitly.

- [sdk-client][host][protocol] e-stop command chain (teleop safety): the cockpit SDK
  `emergency_stop` dual-path delivery — the data-channel fast path carries an HMAC-SHA256
  signature (deploy-time pre-shared key MEDIASERVO_CONTROL_HMAC_KEY, same value on vehicle
  and cockpit) + a signaling-channel audit copy; the vehicle-side executor has a signature
  verification gate (when a key is configured, unsigned/mis-signed e-stops are always
  rejected with an estop_signature_rejected receipt), and each execution result is written
  to the actuation audit (jsonl or log line; the audit never blocks execution). Key not
  configured = behavior identical to the previous version (migration period).
- [deploy] compatibility matrix script scripts/e2e-compat.sh: four dialect probes
  (missing field → v1 / declared clamp / reject-too-old 4101) + a new-SDK full-chain
  loopback + a dispatcher 4012 control-rejection negative case; the old-server quadrant
  requires b34f3a1 artifacts (default SKIP, accounted).
- [deploy] weak-network debt repayment (loss × Cmd/ACK): remote-burst 5/5 all pass, RTT
  254-301ms; degraded outage-level with zero brittle breaks; conclusions and evidence in
  main-repo docs/plans/client-dual-form/evidence/s4-weaknet.md.

### Added
- [sdk-client] the cockpit SDK fourth family (C ABI + C++): new library mediaservo-client-c
  providing the stable `ms_client_*` C interface (login/join/video callbacks/teleop
  channel), new header mediaservo/client.hpp providing a C++11-compatible RAII wrapper;
  with a pure-C++ teleop sample control_demo and a ROS2 bridge sample node (built at
  device-day). CI gains the test-cxx job: four-SDK C++ test compile+run + C ABI symbol
  table audit (including the client's new 12-export surface).

### Fixed
- [deploy] the build/deploy/package bindings delivery surface now ships the SDK usage
  manuals: the four sdk-cxx manuals are copied into out/bindings/docs/sdk-cxx/ (in-directory
  cross-links preserved; each round removes-then-copies to prevent stale manual leftovers);
  the sdk-field/sdk-client release packages split the docs per half (the client package
  carries only client.md, the field package carries the field/link/deck three manuals),
  pinned by four positive/negative e2e-package assertions.
- [deploy] build:deploy bindings same-tree crash fix: the build stage had already assembled
  the delivery layout into out/bindings, so a deploy copying to the same prefix aborted with
  a "same file" error (triggered on the very first use of that command combination); now a
  same-tree deploy skips the copy idempotently (same guard as server/host deploys).
- [host] signaling link-loss awareness completion: WebSocket abnormal closure (RST triggered
  by the peer process being killed/crashed, read errors) previously emitted no link-loss
  event, so downstream consumers (vehicle gateway/streamer) had to wait the full 15-second
  heartbeat silence before declaring death; read errors now emit the disconnect notice
  immediately (same standing as a normal close).
- [host] subscriber capacity cap when multiple streams share one capture source: the
  in-process frame bus previously kept the iceoryx2 default cap of 8 subscribers (fixed at
  service creation), so pointing 8 streams at one source in host.yaml (a legal form under
  D282 defaults) left one stream forever failing to subscribe — and the old cap survived
  restarts of that service ("restarting didn't help either"); the per-topic subscriber cap
  is now raised to 32. Recovery for existing deployments: stop host → clear /tmp/iceoryx2
  and /dev/shm/iox2_* → start host (old service files carry the old cap).
- [server][host][sdk-client] teleop data-channel resource leak (production-grade): after a
  cockpit disconnects, its data-channel registrations and the peer's consumer handles were
  previously never reclaimed; long-running servers would exhaust available channel numbers
  so new cockpits could not connect (previously also visible as the dashboard's data-source
  count growing monotonically). Now disconnection triggers targeted reaping and notifies the
  vehicle side to tear down its local channels. Dashboard fix in step: data-channel close
  events no longer falsely trigger a video stream restart.
- [host] the vehicle-side controller no longer enters a crash-restart storm when the server
  is not yet ready at cold start: the signaling connection now retries with exponential
  backoff (covering the whole cluster bring-up window), and the guardian policy remains the
  last-resort backstop.
- [server][host][sdk-client] root fix for teleop data-channel one-sided open (vehicle/
  cockpit could not receive each other's messages): the data-channel consume receipt now
  carries the server-assigned SCTP stream parameters, and both ends receive forwarded
  messages via the out-of-band negotiated channel (the official mediasoup-client contract)
  — the previously awaited in-band handshake never happens under the proxy form. Wire
  compatibility with old versions preserved (fields read with defaults).

### Added
- [sdk-client] new mediaservo-client v2 consumer SDK (Rust library): account login (JWT),
  join, SFU video consumption, teleop data channel (4012 control rejection / protocol too
  old are explicit typed errors); the old client demo form (built-in WS / :9101 forwarder /
  HMAC channel) is retired.
- [host][protocol] vehicle-side teleop receive chain generational upgrade: host-controller
  moves from point-to-point negotiation (a dead path since 2026-08-25) to server SFU data
  channels — DTLS/SCTP registration completes at power-on (chassis/gimbal/light/ack four
  channels), and command mirrors are published to the local bus control/cmd (receipts on
  control/ack) for zero-change consumption by ROS/playback nodes.
- [protocol][server][host] signaling channel hardening: the server actively probes for dead
  links via heartbeat (zombie connections reaped in roughly 10-15 seconds; connections no
  longer killed by mistake during network jitter); after a brief vehicle-side outage, a
  one-time resume ticket restores quickly (authentication is always re-run in full, so
  revocation takes effect immediately); heartbeat and timeout parameters are tunable via
  MEDIASERVO_WS_PING_SECS / WS_PONG_MISS / WS_PSK_WAIT_SECS / WS_JOIN_WAIT_SECS /
  WS_RESUME_HOLD_SECS.
- [protocol][server] loss limiting for high-frequency status reports under signaling
  congestion (drop counts self-reported); authentication/control/terminal messages are no
  longer dragged down queued behind a status flood (priority dual queue). Protocol dialect
  raised to v3 (new session resume domain; v1/v2 endpoint behavior byte-identical).
- [protocol] signaling protocol version negotiation: endpoints declare their dialect version
  when joining a room, the server negotiates and echoes the effective value; versions too old
  are explicitly rejected (error 4101) instead of silently downgraded. Old clients that
  don't declare are treated as v1 — wire traffic is byte-identical, upgrade ordering is
  unconstrained. The control data channel (teleop) requires negotiated version ≥2.
- [host][server][deploy] device public-key fingerprint enrollment: the host answers the
  server challenge with the device private key already generated at init, and registration
  only needs one "approve" click in the admin console's "pending devices" queue; on private/
  dev networks set `ALLOW_DEV_ENROLL=1` and new devices enroll with zero human steps (no
  more copying/configuring any secret).
- [server] the admin console devices page gains a "pending devices" queue (one-click
  approve + optional naming).
- [server] the web player negotiation core switches to the official mediasoup-client
  (hand-spliced SDP / hardcoded payload type tech debt repaid; outward behavior and UI
  unchanged, weak-network resilience semantics preserved as-is).
- [deploy] deploy help gains an "environment variable master table": `msrtc.sh -h` and
  `msrtc-server -h` / `msrtc-host -h` all three surfaces share the single source
  `crates/mediaservo-common/assets/env-usage.md` ([A] script-injected / [B] oxfile manual
  lines / [C] startup env); after a full-tree redeploy loses manual env, restore per the
  table.

### ⚠ Upgrade Notes
- [protocol] the PSK discovery surface (psk-discover) is a same-batch feature: a new client
  (list_rooms_psk) against an old server gets 401 — upgrade the whole batch; old clients are
  unaffected (no Psk scheme, new branch never taken).
- [protocol] auth-failure semantics tightened (fail-closed): a presented JWT that fails
  signature verification → Error 4013 and immediate disconnect (old behavior = fall back to
  PSK, and a correct PSK silently gained the roleless permission matrix). In-repo Rust/TS
  clients already classify 4013 into the auth terminal family; integrators signing their own
  tokens must sync — not treating 4013 as terminal will cause infinite retries on bad
  credentials.
- [host][server] device enrollment generational change: vehicles registered under the old
  "device secret" scheme will be refused on first connect after upgrading the host — delete
  the old entry in the admin console, then let the device re-enroll (auto mode enrolls
  instantly; default mode needs one approval click). The device-secret path is kept for one
  version cycle, removed next release.
- [host] the `identity.json` generated by `host init` no longer contains key material (old
  files remain readable).

### Fixed
- [deploy] root fix for the examples build chain conda/system toolchain mixing (the Ubuntu
  20.04 windowed-run incident family): the `build example` configure/build subprocesses now
  pin the system compiler + strip conda build env (CFLAGS/PKG_CONFIG*/CONDA_PREFIX etc.) +
  three SDL peripherals explicitly OFF (liburing/dbus/libusb) + the `-isystem /usr/include`
  hack made conditional (only under conda compilers); integrators on older systems
  (glibc<2.33) can now build the GUI examples natively, while the CI/Jetson conda route is
  byte-identical.
- [sdk-client] imgui_viewer window resizable/maximizable: CreateWindow adds
  SDL_WINDOW_RESIZABLE (SDL3 defaults to non-resizable; the earlier note "already draggable"
  was falsified); the initial 80% adaptive sizing and the ini layout are unaffected.
- [server] /api/rooms visibility fix for apikey-form tokens: the allowlist previously only
  consulted the accounts registry (an exchanged token has no account row by design) →
  authorization for `apikey:`-prefixed subs now reads claims.vehicles directly (same source
  and same standing as the RoomJoin gate; the human-account path is verbatim unchanged).
  Symptom = viewer key exchanged successfully but the room list always empty (caught live in
  acceptance V1).

### Added
- [server] room ownership semantics on the wire (room-grouping-semantics): `GET /api/rooms`
  entries gain `parent` (stream room pointing back to its vehicle) / `streams` (online
  streams embedded in the vehicle room), both additive; **derived stream rooms are no
  longer flattened as top-level entries** (previously 8 streams showed as 8 separate
  rooms). Consumer UIs group by vehicle room with streams as children (1 vehicle, N
  streams); the underlying join/produce/token granularity is unchanged.
  ⚠ Upgrade note: an old viewer against a new server will not see stream room entries (they
  are merged into streams) — upgrade client and server as one batch; a new client against
  an old server automatically falls back to `_`-prefix grouping, imperceptibly.
- [server][sdk-client] PSK room discovery (psk-discover, closing out cross-room pulls):
  `GET /api/rooms` gains an `Authorization: Psk <secret>` auth branch — a Legacy full view
  (aligned with the PSK join gate's capabilities: it was already all-powerful; "able to join
  but not to look" was an accident of history; constant-time comparison, wrong key or no
  PSK configured both give an explicit 401). SDK `list_rooms_psk` in all three languages;
  in viewer PSK mode, leaving the room name empty = check multiple rooms in the discovery
  tree (filling a room name = direct-connect override).
- [sdk-client] imgui_viewer five-mode auth test panel (viewer-auth-matrix): the login panel
  gets a Radio to pick account/API-Key/PSK/device identity/pasted JWT, with input fields
  shown/hidden per mode; after connecting a bottom `identity:` line echoes the effective
  identity; PSK/device paths skip room discovery and join directly (Legacy discovery 401 /
  Device has no REST issuance — semantics, not shortcuts); a bad pasted JWT = the 4013 red
  card as a GUI acceptance point. Headless injection `MSRTC_AUTH_MODE=account|apikey|psk|
  device|jwt` + the matching credential keys. C ABI additive: an `identity_dir` field at
  the tail of config_t (MIN_SIZE = old shape, boundary-checked reads) + the
  `mediaservo_client_session_identity` symbol; cxx `Config::identity_dir` +
  `identity_label()`.
- [server] admin console new "API Keys" page (same discipline as /devices /accounts):
  registration (key_id/role/vehicle allowlist/remark; secret shown once + copy, closing the
  dialog discards it = revoke and re-register to see it again), revocation (blocks only
  future exchanges; already-issued JWTs die naturally at TTL); pairs with
  `POST /api/auth/exchange`, non-admin guard same as devices.
- [sdk-client] ⚠ the web player no longer implicitly sends the shared PSK: connections
  without a token are refused outright (the `mediaservo-dev` hardcoded fallback is retired,
  PIT-171 family / S2 repayment) — browser-side auth = login-and-exchange is the only path;
  the true PSK form remains for host/link clients configured directly.
- [sdk-client] cockpit SDK device identity wiring (accountless-client-auth T3, D283 public
  key chain): `ClientConfig::identity_dir` points at the instance directory
  (`identity.json` + `etc/link/signing.pem`, same layout as `msrtc-host init`) → RoomJoin
  carries device_pubkey and passes the Ed25519 challenge (identity = Device, no account, no
  key needed). The loader is consolidated upstream into the single-source
  `DeviceIdentity::load_from_instance_dir` (host assembly thinned into a wrapper; behavior
  and error wording verbatim unchanged).
- [sdk-client] API-key exchange across all three families (accountless-client-auth T2):
  Rust `mediaservo_client::exchange(http_base, key_id, secret)`, C
  `mediaservo_client_exchange` (ABI 29 symbols), C++ `mediaservo::client::exchange` — the
  output JWT fills the existing `jwt` config slot as-is, zero changes on the consumption
  side; the imgui_viewer login panel gains a "use api key" mode (account or key, G13
  password discipline same form; MSRTC_KEY_ID/MSRTC_KEY_SECRET as the headless CI preset
  channel). Bad key = 401 → InvalidCredentials terminal (no retry).
- [server] accountless client credentials (accountless-client-auth T1):
  `POST /api/auth/exchange {key_id, secret}` exchanges for a short JWT (same shape as
  LiveKit apikey/apiSecret) — issuance reuses the existing admin key infrastructure, and
  every existing role gate on `/ws` and REST is reused with zero changes; admin surface
  `/api/admin/apikeys` CRUD (secret plaintext only once in the registration response,
  revocation blocks new issuance, already-issued JWTs die naturally at TTL); the registry
  `api_keys.yaml` hot-applies (same atomic save / anti-enumeration / constant-time as
  devices). server.yaml new keys `api_keys_file` (default api_keys.yaml in the same
  directory) and `api_token_ttl_secs` (default 43200 = 12h).
- [sdk-client] imgui_viewer login panel server address now editable:
  `MSRTC_WS_URL/MSRTC_HTTP_BASE` demoted to preset values (demo/bring-up machines can swap
  addresses without restart); the server address lives in the model, and the three consumer
  points — login/discovery/session creation — all read the panel value.

## v0.1.1 (2026-09-10)

### Added
- Full weak-network simulation toolset: the admin console sidebar gains a "Weak Network"
  panel (admin-visible) — apply/inspect network impairments straight from the browser; the
  command line `./msrtc.sh weaknet apply|set|scenario|status|clear` is available in step;
  the weak-network service auto starts/stops with the server deploy cluster, no manual
  process launching.
- Three weak-network streaming policy tiers (host config etc/host.yaml gains stream_mode per
  stream): smooth keeps frame rate (recommended for teleop) / quality keeps clarity
  (recommended for forensics) / balanced is the default middle ground; under weak networks
  the frame rate no longer falls off a cliff.
- Playback resilience: after a vehicle or server restart, the web page recovers the picture
  automatically (no manual refresh); when the source stops it honestly shows "source
  offline" instead of a false connection-failure.
- Weak-network simulation vehicle-side standalone form: impairments can be applied to the
  physical NIC on the Jetson vehicle itself.

### Changed
- The server deploy cluster consists of 3 services (main service / web frontend / weak
  network); start, stop, status manage the whole cluster with one command.
- Version numbers globally unified: all components ship on a single workspace version;
  release packages `{brand}-{target}-{version}.tar.gz` have a versioned top-level directory
  containing this file (CHANGES.md) and the version contract version.txt.
- Release package output converges on out/packages/.

### Upgrade Notes
- Old deployed instances' etc/host.yaml comments do not cover stream_mode usage; refer to
  the comments in the latest release package or the docs.
- After upgrading the server cluster, the first start rewrites the run manifest (old file
  auto-backed up as .bak); manually added runtime env vars are preserved automatically.
- The weak-network panel requires an admin account login; applying impairments to a given
  video stream requires that stream to be actively publishing.

## v0.1.0 (2026-08-20 → 09-09, unversioned internal baseline)
- First internal integration baseline: multi-type video sources (camera/generator/desktop) →
  SFU forwarding → web playback, full chain; unified device/account admin console (changes
  hot-apply, no manual config edits + restarts); PSK/JWT dual-track auth with key rotation;
  audio conference rooms; H.264/VP8/VP9/AV1 encoder selectable; disconnect self-healing and
  weak-network-friendly playback; native / single-container / compose three deploy forms.
