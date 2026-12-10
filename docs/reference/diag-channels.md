# diag 通道字段登记（B1 产出）

> diag-blackbox 计划 §1.5 的字段清单落点：**本文件是通道字段的单一真源**，
> PLAN.md 不重复（避免双份 schema 漂移）。B1（2026-12-10）只交付了 system/gpu
> 两个通道的实际字段；其余通道的字段在对应批次落地时补登。
> 代码锚点：`crates/mediaservo-diag/src/channels.rs`（通道名）、`sampler.rs`（字段）。

## 通道清单（§1.5）

| channel | 内容 | 级别 | 编码 | 字段登记 |
|---|---|---|---|---|
| `/diag/system` | CPU/内存/磁盘容量/网络/温度 | 常驻 | JSON | ✅ 本文件 §1 |
| `/diag/process` | 各进程 CPU/RSS/线程/FD（+IO R1） | 常驻 | JSON | ⏳ B2-1 补 |
| `/diag/gpu` | GPU 指标或 `unsupported` | 常驻 | JSON | ✅ 本文件 §2 |
| `/diag/media` | fps/bps/stalled/丢帧/编码器实现 | 常驻 | JSON | ⏳ B2 接线时补 |
| `/diag/rtp` | jitter/RTT/丢包/NACK/分辨率 | 常驻 | JSON | ⏳ B2 接线时补 |
| `/diag/event` | 触发事件（类型/严重度/证据字段） | 常驻 | JSON | ⏳ B3 时补 |
| `/diag/log/<role>` | 分级日志，按进程/实例分主题 | 分级 | JSON | ⏳ B2-1 时补（payload 形态见计划 §1.9.3） |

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

## 变更纪律

- 通道名变更 → 改 `channels.rs` + 本文件 + 计划 §1.5（三处同步，通道名是 host/server 共用契约）；
- 字段变更 → 改 `sampler.rs` + 本文件；**只加不改**（已有 mcap 文件里的字段一旦落盘就是历史证据，改名等于伪造证据）。
