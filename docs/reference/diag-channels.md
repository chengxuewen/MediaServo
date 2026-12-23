# diag channel field registry (B1 output)

> Field-list home for the diag-blackbox plan §1.5: **this file is the single
> source of truth for channel fields**, PLAN.md does not duplicate it (avoiding
> a two-copy schema drift). B1 (2026-12-10) delivered system/gpu; O47
> (2026-12-15) added process/media/rtp and mcap Metadata/Attachment fields;
> event/log are wired, field registration follows.
> Code anchors: `crates/mediaservo-diag/src/channels.rs` (channel names),
> `sampler.rs` (fields).

## Channel list (§1.5)

| channel | content | tier | encoding | field registry |
|---|---|---|---|---|
| `/diag/system` | CPU/memory/disk capacity/network/temperature | resident | JSON | ✅ this file §1 |
| `/diag/process` | per-process CPU/RSS/threads/FD (+IO R1) | resident | JSON | ✅ this file §3 (O47) |
| `/diag/gpu` | GPU metrics or `unsupported` | resident | JSON | ✅ this file §2 |
| `/diag/media/stream` | stream push stage: fps/bps/stalled/frames dropped/encoder implementation | resident | JSON | ✅ this file §4 (O47) |
| `/diag/media/source` | source capture stage: source id + camera status (`state/reason/message`) | resident | JSON | ✅ this file §4b |
| `/diag/rtp` | jitter/RTT/packet loss/NACK/resolution | resident | JSON | ✅ this file §5 (O47) |
| `/diag/event` | trigger events (type/severity/evidence fields) | resident | JSON | B3 wired (field registry pending) |
| `/diag/log` | aggregated tiered logs (`foxglove.Log` schema, `name=role`, bus per-role topics) | tiered | JSON + `foxglove.Log` | ✅ this file §7 + plan §1.9.3 |

Log tiers (`channels::LogTier`, ruling 2=C): `warn` resident / `info` ring
budget-limited / `debug` explicitly enabled + TTL.

**Numeric display companions (2026-12-17 ruling)**: raw fields stay in base units
(`*_bytes`/`bps`/`freq_hz`/percent) and remain the source of truth for Plot/FoxQL/
scripts. Derived fields are **numeric only** (never strings), use fixed units per
domain with the unit in the field name: IEC 1024 (`*_gib`/`*_mib`), SI 1000
(`bps_mbps`, `freq_mhz`), one-decimal percent/fps (`*_1dp`), all rounded via
`mediaservo_diag::units`.

## §1 `/diag/system` (`sampler::SystemSample`)

| field | type | unit/semantics | source |
|---|---|---|---|
| `ts_wall` | f64 | epoch seconds (dual-timestamp rule: payload wall clock; mcap `log_time` is separate) | `SystemTime` |
| `cpu_percent` | f32 | all-core average 0–100 (delta of two refreshes) | `sysinfo` |
| `cpu_percent_1dp` | f32 | `cpu_percent` rounded to 1 decimal (display companion) | `units::round1` |
| `load1` | f64\|null | 1-minute load (unavailable → null) | `sysinfo::System::load_average` |
| `mem_used_bytes` / `mem_total_bytes` | u64 | bytes | `sysinfo` |
| `mem_used_gib` / `mem_total_gib` | f64 | IEC GiB (display companion) | `units::bytes_to_gib` |
| `swap_used_bytes` | u64 | bytes (no swap → 0) | `sysinfo` |
| `swap_used_gib` | f64 | IEC GiB (display companion) | `units::bytes_to_gib` |
| `disks[]` | `{mount: string, used_bytes: u64, used_gib: f64, total_bytes: u64, total_gib: f64}` | per-mount **capacity** view (IO bytes belong to R2, added when B2-1 wires `DiskUsage`) | `sysinfo::Disks` |
| `networks[]` | `{name: string, rx_bytes: u64, rx_mib: f64, tx_bytes: u64, tx_mib: f64}` | per-interface cumulative counters (rate = delta of two samples; R3 ruled handoff) | `sysinfo::Networks` |
| `temp_c` | f32\|null | degrees Celsius; first component whose label contains "cpu" (unavailable → null, **never silent**) | `sysinfo::Components` |

## §2 `/diag/gpu` (`sampler::GpuSampleOut`)

| field | type | semantics |
|---|---|---|
| `ts_wall` | f64 | epoch seconds (same as above) |
| `source` | string | `"sysfs"` (probe succeeded) \| `"unsupported"` (no source on this platform) \| `"unsupported(root-gated)"` (source exists but needs root, e.g. Jetson nvmap debugfs) |
| `load_percent` | u32\|null | 0–100, `/sys/devices/gpu.0/load` |
| `freq_hz` | u64\|null | engine requested frequency, `freq_request` |
| `freq_mhz` | f64\|null | SI MHz display companion (`units::hz_to_mhz`), null when `freq_hz` is null |

**Capability predicate (hard rule)**: `source` always reports the probe result
truthfully — missing NVML reports `unsupported`, root-gated reports
`unsupported(root-gated)`, **never silent, never panic** (B0b measurement note
in the `gpu.rs` module comment). Per-process GPU memory (R4) is exactly this
degradation on Jetson without root.

## §3 `/diag/process` (`sampler::ProcessSnapshot`)

One JSON record per self-sample cycle (default 1 Hz):
`{ts_wall, total_processes, top_n, our[], external_top[]}`.
Scope (R5): `our` = processes whose `exe()` lies under any instance root
directory (V3 path decision; `exe()=None` conservatively goes to external);
`external_top` = external processes sorted by CPU descending, then RSS
descending, top-N (default 5; O16: do not sort by unreadable IO).

Per-process fields (`sampler::ProcessSample`):

| field | type | semantics |
|---|---|---|
| `ts_wall` | f64 | epoch seconds |
| `scope` | string | `our` \| `external` |
| `pid` / `name` / `exe` | u32 / string / string\|null | process identity |
| `cpu_percent` | f32 | sysinfo `cpu_usage()` (raw scale, may exceed 100 on multi-core) |
| `cpu_percent_1dp` | f32 | `cpu_percent` rounded to 1 decimal (display companion) |
| `rss_bytes` / `virtual_bytes` | u64 | bytes |
| `rss_mib` / `virtual_mib` | f64 | IEC MiB display companions (`units::bytes_to_mib`) |
| `threads` | u32\|null | thread count (Linux `/proc/<pid>/task`; null when unavailable) |
| `fd_count` | u32\|null | open FD count (Linux `/proc/<pid>/fd` entries; null when unavailable) |
| `io_read_bytes_total` / `io_write_bytes_total` | u64\|null | cumulative storage-layer read/write bytes (Linux `/proc/<pid>/io` `read_bytes`/`write_bytes`, **excluding page cache**; V5 `io_semantics`) |
| `io_read_bytes_delta` / `io_write_bytes_delta` | u64\|null | delta from the previous sample cycle (first sample has no baseline → null) |
| `io_read_bytes_per_sec` / `io_write_bytes_per_sec` | f64\|null | delta / Δt seconds |
| `io_status` | string | `ok` \| `unsupported(permission)` \| `unsupported` |

**O16 permission degradation (ruling 51=A)**: when reading another process's
`/proc/<pid>/io` hits `PermissionDenied`, `io_status=unsupported(permission)`
and all six IO fields above are `null`, **never fake 0**; external top-N is
picked by CPU+memory instead. Own media processes are sampled as usual.
`/proc` reading is a documented exception to Linux probing (sysinfo cannot
distinguish permission denied from a real 0).

## §4 `/diag/media/stream` (`sampler::MediaSample`)

Source: the streamer publishes `telemetry/stream/<id>` (`StreamerStats`, 2s
period; the pre-existing topic after the phase-1 W-level rename); host-diag
subscribes through FrameBus and writes it. Topic hierarchy is split by stage:
`/diag/media/stream` (push/streamer) and `/diag/media/source` (capture/source);
entity ids stay in payload fields (`stream` / `source`), not in topic names.

| field | type | semantics |
|---|---|---|
| `ts_wall` | f64 | epoch seconds |
| `stream` | string | stream id |
| `fps` | f64 | encoder/send frame rate (RTC outbound `frames_per_second`) |
| `fps_1dp` | f64 | `fps` rounded to 1 decimal (display companion) |
| `bps` | f64 | video bitrate bits/s (`bytes_sent` cumulative delta / Δt; 0 on first sample) |
| `bps_mbps` | f64 | SI Mbps display companion (`units::bps_to_mbps`) |
| `stalled` | bool | true when this stream's telemetry has been silent for >6s (3×2s period); host-diag emits a stalled sample every 2s |
| `frames_dropped` | u64\|null | dropped frames (not exposed by sender outbound stats → null; receiver follows later) |
| `encoder_implementation` | string\|null | actual encoder implementation (`get_stats`) |
| `codec` / `frame_width` / `frame_height` | string / u32 / u32 | negotiated codec and resolution |
| `bytes_sent` / `frames_encoded` | u64 / u32 | cumulative raw counters (kept alongside bps/fps) |
| `bytes_sent_mib` | f64 | IEC MiB display companion (`units::bytes_to_mib`) |

## §4b `/diag/media/source` (`sampler::source_sample_payload`)

Source: capturer publishes `telemetry/video/<source_id>` (`CameraStatus` JSON,
on state/reason/message change); host-diag subscribes through FrameBus and
writes the payload with `source` and `ts_wall` injected.

| field | type | semantics |
|---|---|---|
| `source` | string | source id (from `telemetry/video/<source_id>`) |
| `ts_wall` | f64 | epoch seconds when host-diag drained the status |
| `state` | string | `CameraState` (`starting/running/degraded/blocked/stopped/failed`) |
| `reason` | string\|null | `CameraReason` when failed/degraded |
| `message` | string\|null | human-readable status message |
| `raw` | string | fallback only when the bus payload was not valid JSON |

## §5 `/diag/rtp` (`sampler::RtpSample`)

Source: streamer `RTC get_stats` (outbound-rtp + selected candidate-pair RTT)
published with `telemetry/stream/<id>`; host-diag writes the same frame to
`/diag/rtp`.

| field | type | semantics |
|---|---|---|
| `ts_wall` | f64 | epoch seconds |
| `stream` | string | stream id |
| `ssrc` | u32\|null | outbound RTP SSRC |
| `rtt_ms` | f64\|null | selected candidate-pair round-trip time (`connection_stats`) |
| `jitter` | f64\|null | receiver jitter (not exposed by sender → null, never fabricated) |
| `packets_sent` | u64\|null | cumulative sent RTP packets |
| `packets_lost` | u64\|null | packet loss (not exposed by sender → null; receiver follows later) |
| `nack_count` | u64\|null | NACK count (not exposed by sender → null; receiver follows later) |
| `frame_width` / `frame_height` / `fps` | u32 / u32 / f64 | resolution and frame rate |

## §6 mcap Metadata / Attachment (O47 step ①)

Host-diag now writes one MCAP per slice window: self-sampled `/diag/system`, `/diag/gpu`, `/diag/process`, `/diag/event` share the same file with `/diag/log`, `/diag/media/stream`, `/diag/media/source`, `/diag/rtp` (legacy pre-merge `-log-` slices remain readable/history). Every slice records:

- Metadata `name = "diag.host"`: `io_semantics` (Linux=`block_layer_excl_page_cache`, Windows=`all_io`, others=`unsupported`), `version` (host-diag crate version), `topology` (source/stream id JSON), `runtime` (current effective `diag.runtime` config JSON, from the main config or legacy fallback), `config_sha256` (SHA-256 of the redacted snapshot).
- Attachment `name = "host.yaml.snapshot"`, `media_type = application/yaml`: a **redacted snapshot** of `host.yaml` — all non-sensitive fields are kept verbatim, sensitive keys (`psk`/`password`/`secret`/`token`/`api_key`, etc.) are replaced with `redacted:sha256:<first 8 bytes hex>` (A3 records only derived values; raw credentials never enter mcap).

## §7 Server profile channels (Phase S)

| channel | content | fields |
|---|---|---|
| `/diag/system` `/diag/gpu` `/diag/process` | server-diag self-sampled resources | same §1/§2/§3 fields |
| `/diag/rooms` | server-process 1 Hz cheap room/peer counters | `ts_ms,total_rooms,total_peers,rooms[{id,room_type,device_id,stream_id,host,remote,peers,consumer_count,consumers[]}]` |
| `/diag/sfu` | 0.1 Hz full `list_stream_stats` traversal | `ts_ms,streams[]` (rows as returned by `SfuManager::list_stream_stats`; empty when sfu-mediasoup disabled) |
| `/diag/audit` | audit events via bounded bypass queue (seq gap visible via FrameMeta seq) | `kind` tagged `AuditEvent` fields |
| `/diag/cred` | derived credential metadata ONLY (no raw secrets) | `kind,fingerprint,length,algorithm,kid,jti,sub,exp,aud,iss,role,key_role,key_fingerprint,key_index,principal,result,failure_reason` |
| `/diag/event` | trigger records (source/result/locked counts/package) | `TriggerRecord` JSON |
| `/diag/log` | aggregated tee log channel (`server`, `web`, `weaknet-serve` subscribed; schema `foxglove.Log`) | `timestamp{sec,nsec},level,message,name,file,line,kind,raw_line,role,stream,pid,instance_dir,ts_mono_ns,topic` (`name=role`; plain text `kind=text,level=0`) |
| `/diag/room/<room_id>` | per-room 60s memory-ring replay on escalation | room snapshot payloads, oldest-first |

Log payloads: normal daemon runtime logs are tracing JSON events with real levels (`INFO=2`, `WARN=3`, `ERROR=4`, `DEBUG/TRACE=1`) mapped into `foxglove.Log` with `name=role`. Plain text (`kind="text", level=0/UNKNOWN`) is only the fallback for CLI usage/argument output, panic hooks, and C++/FFI or third-party raw output; see `docs/reference/logging.md` for the raw-print allowlist and initialization contract.

Server mcap Metadata: `diag.host` map (`io_semantics`, `version`, `topology={"profile":"server"}`, `runtime`, `config_sha256`); Attachment `server.yaml.snapshot` is an explicit allowlist projection (listen/limits/sfu/web/turn non-secret/diag; no psk/jwt/admin_jwt/turn.secret/registry file paths/keys). Bundle contents: locked slices (hardlinked, copy fallback), `config.snapshot.yaml`, `manifest.json`, `system.txt`, `checksums.sha256` (all members), `.complete` marker, atomic rename seal.

## §8 `.tmp` lifecycle, crash recovery and periodic fsync (diag-slice-crash-resilience)

- **Open state**: the current slice is written as `<final>.mcap.tmp`; `SliceWriter::create`
  creates `.tmp` and then fsyncs the parent directory `fsync(dir)` (failure returns
  `SliceError` and leaves no half-open writer). Normal `close()` remains
  `finish -> fsync(file) -> rename(.mcap) -> fsync(dir)`.
- **Periodic fsync**: `diag.runtime.fsync_interval_secs` defaults to **1 second**, `0`
  disables it, legal range `0..=3600`; hot reload takes effect on the next slice window.
  Host self-sampling, host log drain and the server assembly loop call
  `SliceWriter::sync_data()` (`fdatasync`) when the period expires. A running-process crash
  can recover from flushed chunks (at most ~1s of user-space buffering is lost); a system
  crash/power loss with `fsync_interval_secs > 0` loses roughly the last fsync period plus
  dirty pages; `0` makes no durability guarantee.
- **Startup recovery**: `host-diag` / `server-diag` automatically invoke the shared recovery
  entry before writing a new slice, handling only `*.mcap.tmp` files at the top level of
  `out_dir` that are owned by the current user and are not symlinks:
  - read messages with the official Rust `mcap` streaming reader (`prevalidate_chunk_crcs` +
    record length limit) and verify chunk CRCs;
  - collect complete Metadata/Attachment via bounded scanning; files <=64 MiB use the
    in-memory reader path, larger files use the bounded streaming reader path;
  - on success rebuild as `<stem>.mcap` (if the target exists use
    `<stem>.recovered.<n>.mcap`, never overwrite history) and delete the original `.tmp`;
    truncated/missing-DataEnd recovery reports `lossy=true`;
  - empty files, header-only files, files with no recoverable content or parse failures are
    not deleted; they move to `<out_dir>/quarantine/` (directory 0700, original bytes and
    filename preserved); the startup log prints
    `recovered / quarantined / failed / quarantined_bytes`; the first version does not
    auto-clean quarantine.
  - **Single-instance prerequisite**: recovery runs only in the startup window; two diag
    processes sharing one `out_dir` are unsupported.
- **Ordered shutdown**: `host stop` / `server stop` stop non-diag processes first and diag
  absolutely last; `host-diag` / `server-diag` stop opening new slices on SIGTERM/SIGINT,
  drain arrived frames for a bounded 250ms, then close the current slice and exit. oxfile
  renders `stop_timeout_secs = 5` for diag; if `*.mcap.tmp` remains in `out_dir` after a
  graceful stop, stop reports ERROR and exits non-zero (forced-kill/crash residue is caught
  by the next startup recovery).

## §9 Foxglove live WebSocket bridge (Phase 5, default off)

`host-diag` and `server-diag` can expose a live Foxglove WebSocket endpoint for
interactive analysis in Foxglove Studio. The shared bridge kernel lives in
`mediaservo-diag` (`foxglove-bridge` default feature). It is disabled by
default; with the switch off no bridge context is constructed and no port is
bound. Enable it in the static `diag:` section of `host.yaml` (struct tier:
restart/`apply` required):

```yaml
diag:
  enabled: true               # host-diag must run (bridge is hosted in-process)
  foxglove_bridge:
    enabled: true             # default false
    bind_host: "127.0.0.1"    # default 127.0.0.1; numeric IPv4/IPv6 (LAN IP allowed on trusted network)
    port: 8765                # default 8765; range 1..=65535
```

- **Security boundary**: `bind_host` must be a numeric IPv4/IPv6 IP literal;
  hostnames such as `localhost` are rejected by validation. The default is
  loopback-only (`127.0.0.1`/`::1`); an explicit non-loopback numeric address
  (for example `10.144.0.15` or `0.0.0.0`) is accepted for direct access on a
  **trusted network**: the bridge is disabled by default and must be enabled
  intentionally, and Foxglove's WebSocket protocol has no built-in
  authentication or TLS, so only enable non-loopback binds behind a trusted
  LAN/firewall. For untrusted networks use loopback plus an SSH tunnel
  (`ssh -L 8765:127.0.0.1:8765 user@host`). TLS/token authentication remains
  out of scope for v1. `host validate` / `host apply` refuse hostnames,
  invalid ports, and malformed static bridge config before any teardown. No
  credentials are logged.
- **Failure policy**: invalid static bridge config on a directly started
  `host-diag` keeps the fallback recording loop alive and logs a field-level
  `ERROR` with startup status `foxglove_bridge=failed: invalid config`.
  Bind/start failures are fail-open (`ERROR`, status `foxglove_bridge=failed:
  ...`, recording continues). When disabled the startup summary shows
  `foxglove_bridge=disabled`; when enabled it shows
  `foxglove_bridge=ws://<socket-addr>` (IPv6 endpoints render bracketed, e.g.
  `ws://[::1]:8765`).
- **Connection**: open Foxglove Studio → Open connection → Foxglove WebSocket,
  URL `ws://127.0.0.1:8765` (or `ws://[::1]:8765`). The server negotiates
  `foxglove.sdk.v1`; host-diag advertises all eight host `/diag/*` channels,
  while server-diag advertises the server profile below.

### Server profile (`server.yaml`)

`server.yaml` uses the same `foxglove_bridge` block plus a server-only
sensitive/dynamic channel opt-in block (all three default false):

```yaml
diag:
  enabled: true
  foxglove_bridge:
    enabled: false           # default false
    bind_host: "127.0.0.1"   # numeric IPv4/IPv6 only
    port: 8765
  foxglove_bridge_channels:  # opt-in only; default all false
    include_audit: false
    include_cred: false
    include_room_replay: false
```

| Bridge topic | Schema name | Schema encoding | Message encoding | Exposure |
|---|---|---|---|---|
| `/diag/log` | `foxglove.Log` | `jsonschema` | `json` | default |
| `/diag/system` | `mediaservo.diag.System` | `jsonschema` | `json` | default |
| `/diag/gpu` | `mediaservo.diag.Gpu` | `jsonschema` | `json` | default |
| `/diag/process` | `mediaservo.diag.Process` | `jsonschema` | `json` | default |
| `/diag/event` | `mediaservo.diag.Event` | `jsonschema` | `json` | default |
| `/diag/rooms` | `mediaservo.diag.Rooms` | `jsonschema` | `json` | default |
| `/diag/sfu` | `mediaservo.diag.Sfu` | `jsonschema` | `json` | default |
| `/diag/audit` | `mediaservo.diag.Audit` | `jsonschema` | `json` | opt-in `include_audit` |
| `/diag/cred` | `mediaservo.diag.Cred` | `jsonschema` | `json` | opt-in `include_cred` |
| `/diag/room/<room_id>` | `mediaservo.diag.RoomReplay` | `jsonschema` | `json` | opt-in `include_room_replay` (created on replay) |

- **Server failure policy**: `server validate` / `server apply` and the server
  daemon reject malformed bridge config (fail-closed). A directly started
  `server-diag` treats only the optional bridge subtrees as fail-open: it logs
  a field-level `ERROR`, reports `foxglove_bridge=failed: invalid config`, and
  continues recording with the rest of `server.yaml` strictly validated. Other
  unknown static keys still refuse startup. Bind/start failures are fail-open
  (`foxglove_bridge=failed: ...`), and disabled shows `foxglove_bridge=disabled`.
- **Server verification**: `cargo test -p mediaservo-server
  --no-default-features --test foxglove_bridge -- --test-threads=1` covers
  default whitelist/schema payloads, opt-in audit/cred/dynamic room replay,
  disabled no-listener, slow-client recording; `server_diag_e2e` covers
  invalid-config fail-open and strict other-key
  refusal; `scripts/e2e-foxglove-bridge-server.sh` runs both clean-bus legs.

| Bridge topic | Schema name | Schema encoding | Message encoding |
|---|---|---|---|
| `/diag/log` | `foxglove.Log` | `jsonschema` | `json` |
| `/diag/system` | `mediaservo.diag.System` | `jsonschema` | `json` |
| `/diag/gpu` | `mediaservo.diag.Gpu` | `jsonschema` | `json` |
| `/diag/process` | `mediaservo.diag.Process` | `jsonschema` | `json` |
| `/diag/event` | `mediaservo.diag.Event` | `jsonschema` | `json` |
| `/diag/media/stream` | `mediaservo.diag.MediaStream` | `jsonschema` | `json` |
| `/diag/media/source` | `mediaservo.diag.MediaSource` | `jsonschema` | `json` |
| `/diag/rtp` | `mediaservo.diag.Rtp` | `jsonschema` | `json` |

The `/diag/log` schema reuses the official `foxglove.Log` asset; the other
seven use explicit top-level `properties` + `additionalProperties: true`
schemas aligned with this file's field registry (§1–§5, §7). Messages carry
the same payload and `log_time` as the mcap slice written at the same point.

- **Publishing cadence (v1)**: the bridge mirrors the current mcap slice
  window. Messages are fanned out at the same point where host-diag writes
  them into the open slice; gaps between windows (slice close, warden
  retention, next-slice rebuild) are not bridged. Live messages therefore
  resume once the next slice window opens. Continuous gap-free ingest is
  tracked as O-9 in `docs/plans/unified-logging/PLAN.md`.
- **Recording priority**: clients are served from the SDK per-client bounded
  backlog (1024 messages; a slow/unreading client drops oldest messages and
  logs an outbox-full INFO once per throttle window). Publishing is
  non-blocking for the recorder; a healthy client continues to receive fresh
  messages while a slow client is connected.
- **Agent live read (`local-mcap` MCP)**: the same bridge can be read by the
  `local-mcap` MCP tools `list_live_channels(endpoint?)` and
  `read_live(topics, endpoint?, duration_ms=2000, limit=200, min_level?)`
  over an SSH-forwarded loopback endpoint configured by
  `MEDIASERVO_FOXGLOVE_LIVE_ENDPOINTS=name=ws://127.0.0.1:<port>[,...]`
  (only loopback URLs; default single endpoint if unnamed; restart MCP after
  env changes). Reads are bounded: `topics` required, `duration_ms<=10000`,
  `limit<=5000`, 1 MiB per message, 4 MiB total output; `/diag/log`
  `min_level` maps 1=debug/trace, 2=info, 3=warn, 4=error, 5=fatal and never
  filters level=0 plain text. Messages return `channel_id/topic/log_time_ns/
  payload` (no `publish_time_ns`; Foxglove messageData has one timestamp).
  Non-loopback/malformed endpoints are rejected without writes; remote sealed
  slices stay on the SSH file-copy path (`scp`/`sftp`, not `.tmp`).
- **Verification**: quick unit/config tests run via `cargo test -p
  mediaservo-diag --lib foxglove_bridge`, `cargo test -p mediaservo-host
  --bin host-diag`, and `--test foxglove_config`; full-lane `cargo test -p
  mediaservo-host --test foxglove_bridge_security` covers fail-open,
  invalid-config status, disabled no-listener, IPv6 loopback, and slow-client
  slice production; `scripts/e2e-foxglove-bridge.sh` runs the live WebSocket +
  Python `jsonschema` validation across all eight host channels using an
  isolated project-local iceoryx2 bus (`config/iceoryx2.toml` `root-path`/
  `prefix` under the script temp dir, so it never touches a live host
  instance's SHM services). Server profile is covered by
  `scripts/e2e-foxglove-bridge-server.sh`; `scripts/e2e-foxglove-live-mcp.sh`
  drives real host-diag + local-mcap live MCP tools (8 channels/schema/bounded
  read/limit/errors), and `mcp-selftest-mcap` covers the mock/edge/contract
  cases. Real Foxglove Studio acceptance is recorded separately (O-4).

## Change discipline

- Wire evolution 0.2.0-rc.1: FrameBus topic names come from `mediaservo_link::catalog`; JSON/diag
  topics stay `wire.major=0` with catalog service attributes (`wire.schema`, `topic.class`), and
  open-attach subscribes verify attrs (`VersionMismatch`/`MissingAttributes` on mismatch/Missing).
  MCAP slice metadata (`diag.host`/server metadata) includes a `wire_contract` JSON object listing
  each configured topic's `schema`/`wire_major`/`wire_minor`/`class`; Foxglove channel schema names
  and log-channel mapping are unchanged.
- Channel-name change → update `channels.rs` + this file + plan §1.5 (three places in sync; channel names are a host/server shared contract).
- Field change → update `sampler.rs` + this file; **add only, never change** (once fields are written into existing mcap files they are historical evidence; renaming one is falsifying evidence).
