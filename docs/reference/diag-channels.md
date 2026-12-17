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
| `/diag/media` | fps/bps/stalled/frames dropped/encoder implementation | resident | JSON | ✅ this file §4 (O47) |
| `/diag/rtp` | jitter/RTT/packet loss/NACK/resolution | resident | JSON | ✅ this file §5 (O47) |
| `/diag/event` | trigger events (type/severity/evidence fields) | resident | JSON | B3 wired (field registry pending) |
| `/diag/log/<role>` | tiered logs, topic per process/instance | tiered | JSON | B2 wired (payload shape in plan §1.9.3) |

Log tiers (`channels::LogTier`, ruling 2=C): `warn` resident / `info` ring
budget-limited / `debug` explicitly enabled + TTL.

## §1 `/diag/system` (`sampler::SystemSample`)

| field | type | unit/semantics | source |
|---|---|---|---|
| `ts_wall` | f64 | epoch seconds (dual-timestamp rule: payload wall clock; mcap `log_time` is separate) | `SystemTime` |
| `cpu_percent` | f32 | all-core average 0–100 (delta of two refreshes) | `sysinfo` |
| `load1` | f64\|null | 1-minute load (unavailable → null) | `sysinfo::System::load_average` |
| `mem_used_bytes` / `mem_total_bytes` | u64 | bytes | `sysinfo` |
| `swap_used_bytes` | u64 | bytes (no swap → 0) | `sysinfo` |
| `disks[]` | `{mount: string, used_bytes: u64, total_bytes: u64}` | per-mount **capacity** view (IO bytes belong to R2, added when B2-1 wires `DiskUsage`) | `sysinfo::Disks` |
| `networks[]` | `{name: string, rx_bytes: u64, tx_bytes: u64}` | per-interface cumulative counters (rate = delta of two samples; R3 ruled handoff) | `sysinfo::Networks` |
| `temp_c` | f32\|null | degrees Celsius; first component whose label contains "cpu" (unavailable → null, **never silent**) | `sysinfo::Components` |

## §2 `/diag/gpu` (`sampler::GpuSampleOut`)

| field | type | semantics |
|---|---|---|
| `ts_wall` | f64 | epoch seconds (same as above) |
| `source` | string | `"sysfs"` (probe succeeded) \| `"unsupported"` (no source on this platform) \| `"unsupported(root-gated)"` (source exists but needs root, e.g. Jetson nvmap debugfs) |
| `load_percent` | u32\|null | 0–100, `/sys/devices/gpu.0/load` |
| `freq_hz` | u64\|null | engine requested frequency, `freq_request` |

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
| `rss_bytes` / `virtual_bytes` | u64 | bytes |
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

## §4 `/diag/media` (`sampler::MediaSample`)

Source: the streamer publishes `telemetry/stream/<id>` (`StreamerStats`, 2s
period; the pre-existing topic after the phase-1 W-level rename); host-diag
subscribes through FrameBus and writes it.

| field | type | semantics |
|---|---|---|
| `ts_wall` | f64 | epoch seconds |
| `stream` | string | stream id |
| `fps` | f64 | encoder/send frame rate (RTC outbound `frames_per_second`) |
| `bps` | f64 | video bitrate bits/s (`bytes_sent` cumulative delta / Δt; 0 on first sample) |
| `stalled` | bool | true when this stream's telemetry has been silent for >6s (3×2s period); host-diag emits a stalled sample every 2s |
| `frames_dropped` | u64\|null | dropped frames (not exposed by sender outbound stats → null; receiver follows later) |
| `encoder_implementation` | string\|null | actual encoder implementation (`get_stats`) |
| `codec` / `frame_width` / `frame_height` | string / u32 / u32 | negotiated codec and resolution |
| `bytes_sent` / `frames_encoded` | u64 / u32 | cumulative raw counters (kept alongside bps/fps) |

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

Every self-sample slice and log/auxiliary slice records:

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
| `/diag/log/<role>` | tee log channels (`server`, `web`, `weaknet-serve` subscribed) | `role,stream,line` |
| `/diag/room/<room_id>` | per-room 60s memory-ring replay on escalation | room snapshot payloads, oldest-first |

Server mcap Metadata: `diag.host` map (`io_semantics`, `version`, `topology={"profile":"server"}`, `runtime`, `config_sha256`); Attachment `server.yaml.snapshot` is an explicit allowlist projection (listen/limits/sfu/web/turn non-secret/diag; no psk/jwt/admin_jwt/turn.secret/registry file paths/keys). Bundle contents: locked slices (hardlinked, copy fallback), `config.snapshot.yaml`, `manifest.json`, `system.txt`, `checksums.sha256` (all members), `.complete` marker, atomic rename seal.

## §8 `.tmp` 生命周期、崩溃恢复与周期 fsync（diag-slice-crash-resilience）

- **打开态**：当前切片写成 `<final>.mcap.tmp`；`SliceWriter::create` 创建 `.tmp` 后对父目录
  `fsync(dir)`（失败即返回 `SliceError`，不留半打开 writer）。正常 `close()` 仍为
  `finish → fsync(file) → rename(.mcap) → fsync(dir)`。
- **周期 fsync**：`diag.runtime.fsync_interval_secs` 默认 **1 秒**，`0` 关闭，合法范围
  `0..=3600`；热加载在下一个 slice 窗口生效。host 自采样、host log drain、server 组装循环
  在周期到期后调用 `SliceWriter::sync_data()`（`fdatasync`）。运行中的进程崩溃可从已 flush
  的 chunk 恢复（用户态缓冲最多丢约 1s）；系统死机/断电在 `fsync_interval_secs > 0` 时损失
  窗口 ≈ 最后 fsync 周期 + 未落盘页；设为 `0` 时不保证落盘。
- **启动恢复**：`host-diag` / `server-diag` 启动时在写新切片前自动调用共享恢复入口，仅处理
  `out_dir` 顶层当前用户拥有、非 symlink 的 `*.mcap.tmp`：
  - 用官方 Rust `mcap` streaming reader（`prevalidate_chunk_crcs` + record 长度上限）读取
    messages，校验 chunk CRC；
  - 以有界扫描补收完整 Metadata/Attachment；文件 ≤64 MiB 走内存 reader 路径，超过上限走
    有界流式 reader 路径；
  - 成功则重建为 `<stem>.mcap`（目标已存在时用 `<stem>.recovered.<n>.mcap`，不覆盖历史），
    再删除原 `.tmp`；缺失 DataEnd/尾部截断的恢复报告 `lossy=true`；
  - 空文件、仅 header、无任何可恢复内容或解析失败的 `.tmp` 不删除，移入
    `<out_dir>/quarantine/`（目录 0700，保留原始字节与文件名）；启动日志输出
    `recovered / quarantined / failed / quarantined_bytes`；初版不自动清理 quarantine。
  - **单实例前提**：恢复只在启动窗口执行；不支持两个 diag 进程共享同一 `out_dir`。
- **有序停机**：`host stop` / `server stop` 按非 diag → diag 绝对最后停止；`host-diag` /
  `server-diag` 收到 SIGTERM/SIGINT 后停止开启新切片，对已到达帧做有界 drain（250ms），
  正常 `close()` 当前切片后退出。oxfile 为 diag 渲染 `stop_timeout_secs = 5`；优雅停止后
  `out_dir` 仍残留 `*.mcap.tmp` 时 stop 报 ERROR 并非零退出（强制杀/崩溃残留由下次启动恢复
  接住）。

## Change discipline

- Channel-name change → update `channels.rs` + this file + plan §1.5 (three places in sync; channel names are a host/server shared contract).
- Field change → update `sampler.rs` + this file; **add only, never change** (once fields are written into existing mcap files they are historical evidence; renaming one is falsifying evidence).
