# diag 通道字段登记（B1 产出）

> diag-blackbox 计划 §1.5 的字段清单落点：**本文件是通道字段的单一真源**，
> PLAN.md 不重复（避免双份 schema 漂移）。B1（2026-12-10）交付 system/gpu；
> O47（2026-12-15）补齐 process/media/rtp 与 mcap Metadata/Attachment 字段；
> event/log 已接线，字段登记随后补。
> 代码锚点：`crates/mediaservo-diag/src/channels.rs`（通道名）、`sampler.rs`（字段）。

## 通道清单（§1.5）

| channel | 内容 | 级别 | 编码 | 字段登记 |
|---|---|---|---|---|
| `/diag/system` | CPU/内存/磁盘容量/网络/温度 | 常驻 | JSON | ✅ 本文件 §1 |
| `/diag/process` | 各进程 CPU/RSS/线程/FD（+IO R1） | 常驻 | JSON | ✅ 本文件 §3（O47） |
| `/diag/gpu` | GPU 指标或 `unsupported` | 常驻 | JSON | ✅ 本文件 §2 |
| `/diag/media` | fps/bps/stalled/丢帧/编码器实现 | 常驻 | JSON | ✅ 本文件 §4（O47） |
| `/diag/rtp` | jitter/RTT/丢包/NACK/分辨率 | 常驻 | JSON | ✅ 本文件 §5（O47） |
| `/diag/event` | 触发事件（类型/严重度/证据字段） | 常驻 | JSON | B3 已接线（字段登记待补） |
| `/diag/log/<role>` | 分级日志，按进程/实例分主题 | 分级 | JSON | B2 已接线（payload 形态见计划 §1.9.3） |

日志分级（`channels::LogTier`，裁决 2=C）：`warn` 常驻 / `info` 环形受预算 / `debug` 显式开 + TTL。

## §1 `/diag/system`（`sampler::SystemSample`）

| 字段 | 类型 | 单位/语义 | 来源 |
|---|---|---|---|
| `ts_wall` | f64 | epoch 秒（双时间戳纪律：payload 墙钟，mcap `log_time` 另计） | `SystemTime` |
| `cpu_percent` | f32 | 全核均值 0–100（两次 refresh 差值） | `sysinfo` |
| `load1` | f64\|null | 1 分钟负载（不可得 → null） | `sysinfo::System::load_average` |
| `mem_used_bytes` / `mem_total_bytes` | u64 | 字节 | `sysinfo` |
| `swap_used_bytes` | u64 | 字节（无 swap → 0） | `sysinfo` |
| `disks[]` | `{mount: string, used_bytes: u64, total_bytes: u64}` | 每挂载点**容量**视图（IO 字节属 R2，B2-1 接 `DiskUsage` 时补） | `sysinfo::Disks` |
| `networks[]` | `{name: string, rx_bytes: u64, tx_bytes: u64}` | 网卡级累计计数（速率 = 两次采样差，R3 已裁移交） | `sysinfo::Networks` |
| `temp_c` | f32\|null | 摄氏度；取第一个 label 含 "cpu" 的组件（不可得 → null，**不得静默**） | `sysinfo::Components` |

## §2 `/diag/gpu`（`sampler::GpuSampleOut`）

| 字段 | 类型 | 语义 |
|---|---|---|
| `ts_wall` | f64 | epoch 秒（同上） |
| `source` | string | `"sysfs"`（探测成功）\| `"unsupported"`（平台无可用源）\| `"unsupported(root-gated)"`（源在但非 root 读不了，如 Jetson nvmap debugfs） |
| `load_percent` | u32\|null | 0–100，`/sys/devices/gpu.0/load` |
| `freq_hz` | u64\|null | 引擎请求频率，`freq_request` |

**能力谓词（硬规则）**：`source` 永远如实报探测结果——NVML 缺失报 `unsupported`、
root 门控报 `unsupported(root-gated)`，**不得静默、不得 panic**（B0b 实测注码于
`gpu.rs` 模块注释）。per-process GPU 显存（R4）在 Jetson 非 root 下即此降级。

## §3 `/diag/process`（`sampler::ProcessSnapshot`）

每个自采样周期（默认 1 Hz）一条 JSON：`{ts_wall, total_processes, top_n, our[], external_top[]}`。
范围（R5）：`our` = `exe()` 落在任一实例根目录下的进程（V3 路径判定，`exe()=None` 保守归 external）；
`external_top` = 外部进程按 CPU 降序、RSS 降序取 top-N（默认 5，O16：不按读不到的 IO 排序）。

单进程字段（`sampler::ProcessSample`）：

| 字段 | 类型 | 语义 |
|---|---|---|
| `ts_wall` | f64 | epoch 秒 |
| `scope` | string | `our` \| `external` |
| `pid` / `name` / `exe` | u32 / string / string\|null | 进程标识 |
| `cpu_percent` | f32 | sysinfo `cpu_usage()`（原始口径，可能 >100 多核） |
| `rss_bytes` / `virtual_bytes` | u64 | 字节 |
| `threads` | u32\|null | 线程数（Linux `/proc/<pid>/task`；不可得 null） |
| `fd_count` | u32\|null | 打开 FD 数（Linux `/proc/<pid>/fd` 条目数；不可得 null） |
| `io_read_bytes_total` / `io_write_bytes_total` | u64\|null | 累计存储层读写字节（Linux `/proc/<pid>/io` `read_bytes`/`write_bytes`，**不含页缓存**；V5 `io_semantics`） |
| `io_read_bytes_delta` / `io_write_bytes_delta` | u64\|null | 与上一采样周期的差值（首次采样无基线 → null） |
| `io_read_bytes_per_sec` / `io_write_bytes_per_sec` | f64\|null | 差值 / Δt 秒 |
| `io_status` | string | `ok` \| `unsupported(permission)` \| `unsupported` |

**O16 权限降级（裁决 51=A）**：读他人 `/proc/<pid>/io` 遇 `PermissionDenied` 时 `io_status=unsupported(permission)` 且上面六个 IO 字段全部 `null`，**绝不填假 0**；外部 top-N 改按 CPU+内存挑选。自己的媒体进程照常采样。`/proc` 读取是 Linux 探测的文档例外（sysinfo 无法区分无权限与真实 0）。

## §4 `/diag/media`（`sampler::MediaSample`）

来源：streamer 发布的 `telemetry/stream/<id>`（`StreamerStats`，2s 周期；第 1 段 W 级改名后的既有主题）经 FrameBus 由 host-diag 订阅写入。

| 字段 | 类型 | 语义 |
|---|---|---|
| `ts_wall` | f64 | epoch 秒 |
| `stream` | string | stream id |
| `fps` | f64 | 编码/发送帧率（RTC outbound `frames_per_second`） |
| `bps` | f64 | 视频码率 bits/s（`bytes_sent` 累计差值 / Δt；首次 0） |
| `stalled` | bool | 该流 telemetry 静默超过 6s（3×2s 周期）时为 true；host-diag 每 2s 发一条 stalled 样本 |
| `frames_dropped` | u64\|null | 丢帧数（发送端 outbound stats 不暴露 → null；接收端后续补） |
| `encoder_implementation` | string\|null | 实际编码器实现（`get_stats`） |
| `codec` / `frame_width` / `frame_height` | string / u32 / u32 | 协商 codec 与分辨率 |
| `bytes_sent` / `frames_encoded` | u64 / u32 | 累计原始计数（与 bps/fps 并存） |

## §5 `/diag/rtp`（`sampler::RtpSample`）

来源：streamer `RTC get_stats`（outbound-rtp + selected candidate-pair RTT）随 `telemetry/stream/<id>` 发布，host-diag 同帧写 `/diag/rtp`。

| 字段 | 类型 | 语义 |
|---|---|---|
| `ts_wall` | f64 | epoch 秒 |
| `stream` | string | stream id |
| `ssrc` | u32\|null | outbound RTP SSRC |
| `rtt_ms` | f64\|null | 选中候选对往返时延（`connection_stats`） |
| `jitter` | f64\|null | 接收端 jitter（发送端不暴露 → null，不伪造） |
| `packets_sent` | u64\|null | 已发 RTP 包累计 |
| `packets_lost` | u64\|null | 丢包（发送端不暴露 → null；接收端后续补） |
| `nack_count` | u64\|null | NACK 计数（发送端不暴露 → null；接收端后续补） |
| `frame_width` / `frame_height` / `fps` | u32 / u32 / f64 | 分辨率与帧率 |

## §6 mcap Metadata / Attachment（O47 step ①）

每个自采样片与日志/辅助片都写入：
- Metadata `name = "diag.host"`：`io_semantics`（Linux=`block_layer_excl_page_cache`，Windows=`all_io`，其他=`unsupported`）、`version`（host-diag crate 版本）、`topology`（source/stream id JSON）、`runtime`（当前 `diag.runtime.yaml` 配置 JSON）、`config_sha256`（脱敏快照的 SHA-256）。
- Attachment `name = "host.yaml.snapshot"`、`media_type = application/yaml`：`host.yaml` 的**脱敏快照**——所有非敏感字段原样保留，敏感键（`psk`/`password`/`secret`/`token`/`api_key` 等）替换为 `redacted:sha256:<前 8 字节 hex>`（A3 只记派生值；凭据原文不进 mcap）。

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

## 变更纪律

- 通道名变更 → 改 `channels.rs` + 本文件 + 计划 §1.5（三处同步，通道名是 host/server 共用契约）；
- 字段变更 → 改 `sampler.rs` + 本文件；**只加不改**（已有 mcap 文件里的字段一旦落盘就是历史证据，改名等于伪造证据）。
