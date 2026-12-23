# AUDEMSP 约定与约束

<!-- BEGIN:memory-index (generated; row count must equal the section count) -->
| ID | Section |
|---|---|
| C1 | 架构决策对比格式 |
| C2 | 三层抽象模型 |
| C3 | 术语"三层"消歧 |
| C4 | crate 命名: host/client 对称 |
| C5 | GStreamer → WebRTC 数据流边界 |
| C6 | mediaservo-webrtc 命名规范 |
| C7 | OpenCode Instructions 内容策略 |
| C8 | 质量门禁 Agent 模型分配 |
| C9 | 经验教训自动沉淀 |
| C10 | OMO 插件版本监控（已停止适用） |
| C11 | 调试前必须查阅官方资料 |
| C12 | 仅通过 mediaservo-webrtc 使用 WebRTC |
| C13 | Server 构建双轨化（原生主 + Docker 兜底）(2026-08-26 修订) |
| C14 | 子代理产物必须验证（编排者铁律） |
| C15 | 错误响应分支必须打日志 — 禁止静默失败 |
| C16 | 客户端 SFU 请求必须处理响应 |
| C17 | 帧时间戳与帧率约束 — WebRTC 编码链路硬性要求 |
| C18 | 官方用法优先 — 禁止自定义推测/最小用法 |
| C19 | docs/reference 组织 — Diátaxis 活参考/调研存档分离 |
| C20 | 禁止硬编码路径规避 — 第三方硬编码须用户同意后正规修复 (2026-08-07) |
| C21 | mediasoup 仅限 mediaservo-server 使用 — 禁止反向依赖 (2026-08-07) |
| C22 | Host 禁止在 Docker 中运行 — 含测试 (2026-08-10) |
| C23 | Jetson(linux-aarch64) 构建统一用系统工具链 — 弃 conda 交叉编译器 (2026-08-12) |
| C24 | admin dist 编译期嵌入 — 改 TS 源码后必须 rebuild 才生效 (2026-08-13) |
| C25 | iceoryx2 测试残留清理 — 跑 link/涉及 FrameBus 的测试前必须清运行时目录 (2026-08-14, 修订 2026-08-19) |
| C26 | reasoning 分层 — thinking 不摊进 content，按模型级裁剪 (2026-08-17) |
| C27 | OMO 配置字段必须对照官方 schema — z.$strip 静默丢弃未知 key (2026-08-18) |
| C28 | napi-rs 绑定 API 要点 — napi 3.12 实证 (2026-08-18) |
| C29 | 音频会议房间约定 — audio-<vehicle-id> 前缀 + 复用 SFU 机制 (2026-08-19, H2) |
| C30 | libwebrtc 内嵌 FFmpeg 符号抢先满足 — host 二进制内 FFmpeg 调用必须进程内验证 (2026-08-20) |
| C31 | 任务执行分级 — 父会话直做 vs 派发 subagent（2026-08-20） |
| C32 | host 实例隔离三原则 — OXMGR_DATA_DIR/端口/房间（2026-08-20） |
| C33 | 应用层品牌化（Brand）边界 — bindings/wire 固化 vs host/client/server 可定制（2026-08-21） |
| C34 | WebRTC 黑帧排查链 — announced → 订阅 → 房间 → producer (2026-08-25) |
| C35 | 全 SFU 架构 — 禁止 P2P 直连路径（2026-08-25） |
| C43 | crate 版本单一源——workspace.package 统一（2026-09-10, 用户裁决方案 A） |
| C44 | 设备准入公钥指纹语义（2026-09-11, D283；修订 C33/C35 设备凭证面） |
| C45 | C45 镜像（2026-09-14，全文见主仓 conventions.md C45 与主仓 .agents/rules/common/docs-convention.md）: docs 树规范——计划=交付记录单源 P |
| C46 | C46 镜像（2026-09-18，全文见主仓 conventions.md 同名条）: CI 门的真实执行形 = 本仓 scripts/all-gates.sh |
| C47 | 架构聚合前必须审计"靠分散隐式保证"的假设 (2026-10-09, PIT-212 教训结构化) |
| C48 | TPHMI sanitizer 构建走 CMake 原生开关 |
| C49 | English-only artifacts — 中文仅限 AI 对话 (2026-10-14, 用户裁决) |
| C50 | Cross-end signaling & media-negotiation compatibility governance — four-plane model (2026-10-14, user-ratified |
| C51 | commit message shape — subject <=50 chars, one fact per body line (2026-10-19 user ruling; mirror of main-repo |
| C52 | 跨仓记忆归属与引用 (2026-10-30, mirror of parent C56-C59) |
| C53 | 跨仓 callsite 挂共享面先读函数头注记；共享面对枚举参数入口校验（2026-11-05, bindings 出生病） |
| C54 | 单文件原型 UI 控件纪律——单一 --ctl-h 尺寸 token + 统一 data-tip 悬浮提示 + icon-only 必 aria-label（2026-11-16, v1.33 出生病） |
| C55 | 原型列表行统一卡片行语言（2026-11-16, v1.38 出生病） |
| C56 | 导航/全局图标一律 monochrome SVG sprite、语义唯一（2026-11-16, v1.45 出生病） |
| C57 | 镜像品牌解析链——禁止新增 `:-msrtc` 硬编码回退(2026-11-19) |
| C58 | docker/ = 每镜像目录；builder tag v1 三点契约；产物一根一规(2026-11-19) |
| C59 | 子仓品牌中立——禁客户品牌 msrtc 字段，门 gate-brand-neutrality 强制(2026-11-19) |
| C60 | dev 开关纪律——告警对称/命名带前缀/生产 compose 禁 ALLOW_DEV(2026-11-19) |
| C61 | 交付三面同步纪律——源码/镜像/产物集缺一即 stale(2026-11-19) |
| C62 | 原型改动验证分层触发——定向 case 单跑，全量+NEG 只在收口/提交前 (2026-11-26，用户裁) |
| C63 | 改名/换默认值改动＝grep 归零＋计数一致＋合计=分项（三件套） (2026-11-26) |
| C64 | MCP 活体预览＝复制到 `.cache/tmp/ba/live.html` 并带 `?v=N` 破缓存 (2026-11-26) |
| C65 | `_MS_STRIP_ENV` bridge 只去污染，不决定系统工具优先级 (2026-12-03) |
| C66 | `.gitignore` 与索引互斥（tracked XOR ignored），门 `check_generated_tracked.py` (2026-12-03) |
| C67 | 合成对齐/锚点测试数据须非线性（抖动） (2026-12-03) |
| C68 | 取真实默认值读 Default impl，别拿特例测试当默认 (2026-12-03) |
| C69 | 浏览器原始帧/跨机墙钟测量类 lab 须覆盖真实部署条件（secure context + 跨机），不能只 localhost 同机 (2026-12-03) |
| C70 | 判浏览器/平台 API 可用性须验行为非 typeof（门控可能在功能层不在构造函数层） (2026-12-03) |
| C71 | 验部署实际产物 grep bundle 标记 + mtime vs 提交时间，别信版本标签（web/native 产物不同步） (2026-12-03) |
| C72 | 兄弟 CLI 动词同一概念须一套词汇；生产/消费单位拆分勿泄漏到用户面参数 (2026-12-05) |
| C73 | 提交信息英文面 + 正文行 ≤68 字符（commit-lint 72 硬限） (2026-12-08) |
| C74 | 契约/手册禁写死计数、版本、签名——以手写头/workspace/代码为真源 (2026-12-08) |
| C75 | ffmpeg 连坐排查纪律——先 readelf 分层再切依赖边；守卫必须真跑双向证伪 (2026-12-09) |
| C76 | 删 Cargo feature 定义会让 cfg!(feature=...) 触发 unexpected_cfgs——保留空定义 `X = []` (2026-12-09) |
| C77 | 发布包流程——`package` 不构建、`deploy/package` 都要 `--release`、改 SDK 文档必须重 deploy (2026-12-14) |
| C78 | 计划状态汇报先对账 git——`git log -- <计划的 crate>` 与计划头并排；提交>0 而计划写零代码 = 计划是错源 (2026-12-15) |
| C79 | 多会话并行默认一任务一 worktree；热点单写者；子仓先合后更新父指针 (2026-12-16) |
| C80 | 零分配/零拷贝结论必须由生产路径计数器 + 稳态复用测试支撑，池类单测不等于接入 (2026-12-16) |
| C81 | server 诊断产物统一放 run/diag 与 run/diag-capture (2026-12-17) |
| C82 | 进程名册计数断言必须由 expected_process_names/显式名单派生，不写死固定数量 (2026-12-17) |
| C83 | 恢复/解析器资源上限必须单条、条数、聚合字节三层同时有界 (2026-12-17) |
| C84 | 诊断临时文件生命周期统一 owned 普通文件范围：恢复/隔离/残留检查/派生临时清理共用 is_owned_regular_file (2026-12-17) |
| C85 | MCP server 依赖/钉版/登记/probe/宿主面单源：独立 pixi env + registry 完整条目 + mcp_cli 在 env 内跑 probe + 同步两仓 + selftest 按 targets.json 断言 (2026-12-17) |
| C86 | 诊断指标 topic 按域/阶段稳定分层（/diag/media/stream 推流、/diag/media/source 出图/源），实体 id 留 payload；deck 后续沿用 (2026-12-17) |
| C87 | diag 可读数值用纯数值派生字段（单位进字段名：_gib/_mib/bps_mbps/freq_mhz/_1dp），raw 基础单位不变，禁止字符串 (2026-12-17) |
| C88 | 守护进程运行时日志统一走 tracing/common init；parse→init→config 顺序；裸打印仅 CLI/usage/panic/FFI 例外并用 crate 级 clippy deny (2026-12-18) |
| C89 | Foxglove live bridge 默认关闭、仅数字回环 IPv4/IPv6、同 Context 8 通道、跟随 mcap slice window、bind 失败 fail-open (2026-12-18) |
| C90 | Foxglove 受信网络直连：默认关闭/默认 loopback，允许显式数字 IPv4/IPv6（含 LAN IP）；无 token/TLS 仅受信网络/防火墙内开启 (2026-12-18) |
| C91 | 随包预编译 ELF 只能携带包内相对 RUNPATH（$ORIGIN/../lib），禁止构建机绝对路径进入发布包 (2026-12-23) |
<!-- END:memory-index -->

## C1: 架构决策对比格式

**约束**：任何涉及方案选择的架构讨论，必须逐项列出：
- **优缺点**：每个方案的优点和缺点
- **来源/参考**：借鉴的现有系统/开源项目/行业实践
- **影响**：选择该方案对后续开发的影响
- **推荐**：明确推荐及理由

禁止仅列举选项让用户选择而没有上述分析。

**来源**：用户显式要求（2026-07-19 架构讨论）

---

## C2: 三层抽象模型

AUDEMSP 采用三层抽象模型：

| 层级 | 概念 | 职责 |
|------|------|------|
| Layer 1 — 管线层 | Plugin | 媒体管线元素（capture/encode/decode/render） |
| Layer 2 — 服务层 | Component | 有独立生命周期的服务级单元（signaling/relay/admin） |
| Layer 3 — 部署层 | Process | OS 进程，承载 Component 运行 |

- Plugin 和 Component 是不同层次的概念，不应合并为一个 trait
- Component 内部可以持有 Plugin 实例（通过 PipelineEngine）
- Component 通过 ComponentBus 通信，Plugin 通过 MediaPort 通信

**来源**：ROS2（Node vs ComposableNode）、Janus（Plugin vs Transport）、OBS（Module vs Source）

## C3: 术语"三层"消歧

**约束**：AUDEMSP 使用"三层"描述两个不同维度的分层模型，阅读/引用时必须区分：
- **D1 三层部署拓扑架构**：部署维度——控制面（Server） / 数据面（Host+Remote） / SDK 层（napi-binding）
- **D126 三层逻辑抽象模型**：代码维度——Plugin（管线层） / Component（服务层） / Process（部署层）

D1 和 D126 是互补关系，不是替代关系。

**来源**：Doc Audit 审计 #3（2026-07-19）

---

## C4: crate 命名: host/client 对称

**约束**：远程控制场景的 crate 命名遵循 host/client 对称模式：
- **host** = 被控侧 → 推流端 → field/vehicle 侧 → `mediaservo-host`
- **client** = 主控侧 → 拉流端 → cockpit/operator 侧 → `mediaservo-client`

命名对应关系：
| AUDEMSP | Parsec | RustDesk | Moonlight/Sunshine |
|----------|--------|----------|-------------------|
| `mediaservo-host` | `ParsecHost` | Controlled host (server.rs) | Sunshine (Host) |
| `mediaservo-client` | `ParsecClient` | Controller (client.rs) | Moonlight (Client) |

**来源**：远程桌面/远程操控工业惯例分析 (2026-07-19), D154

---

## C5: GStreamer → WebRTC 数据流边界

**约束**: mediaservo-host 中 GStreamer 和 WebRTC 的接口**仅允许 `&[u8]` 字节传递**：

```
GStreamer pipeline (C, glib)
  capture → encode → appsink
                       ↓
              H.264 byte buffer (&[u8])
                       ↓
mediaservo-webrtc (Rust wrapper)
  TrackLocal::write_frame(&[u8])
                       ↓
webrtc-sys (C++, libwebrtc)
  RTP packetizer → ICE → network
```

禁止模式：
- GStreamer buffer 直接传递给 libwebrtc（内存管理边界不兼容）
- 共享内存池（glib allocator ≠ C++ new）
- 跨 FFI 边界传递原始指针

**理由**: GStreamer 和 libwebrtc 使用不同的内存分配器 (glib malloc vs C++ new)。`&[u8]` 接口强制 copy，确保 Rust 所有权语义下的内存安全。

**来源**: D155, OBS Studio 实践

---

## C6: mediaservo-webrtc 命名规范

**约束**：mediaservo-webrtc crate 遵循以下命名规范：
- **类型名**: 对外 pub 类型全大写 RTC 前缀 (RTCPeerConnection, RTCDataChannel...)，内部类型不加前缀
- **方法名**: 全部 snake_case (create_offer, add_track, on_track)，禁止 camelCase W3C 包装
- **目录名**: backend/ (uniform singular)
- **枚举变体**: PascalCase
- **常量**: SCREAMING_SNAKE_CASE

其他 crate (core, media, server, mediaservo-*) 使用 bare names，无前缀。

**来源**: D166, D167, D168 (2026-07-22)



## C7: OpenCode Instructions 内容策略

**约束**：instructions 数组只放每轮必需加载的文件。参考性文档保留在磁盘，按需读取。

**纳入 instructions 的文件类型**：
- 项目记忆（status, conventions, pitfalls）
- 编码规则（security, coding-style, testing 等）
- 项目语言专属规则（Rust）
- 编辑安全约束（edit-safety, constraints）

**不纳入 instructions 的文件类型**：
- 工具自身参考文档（agent-guide, model-tiers）
- 非项目语言规则（TS/CPP/Go/Web 等对 Rust 项目无关）
- 多语言重复翻译（zh/ 是 common/ 的中文副本，不重复加载）
- 大型归档决策（decisions.md 按需读取，仅在精简后考虑加入）

**原则**：instructions 总量控制在 ~8,500 tokens（< 30K 目标）。每新增一个文件，评估是否可移除一个。

**来源**：D199 (2026-07-28)

---

## C8: 质量门禁 Agent 模型分配

**约束**：Agent 模型分配必须符合层级映射表，高杠杆任务用最强模型。

| Agent | 层级 | 原因 |
|-------|------|------|
| oracle | premium-max | 最复杂架构决策 |
| prometheus | premium-max | 高杠杆计划生成，错误代价最大 |
| momus（计划批评家） | premium | 对抗性审查需要深度推理，temp 0.3 |

执行型 agent（explore/librarian/metis/sisyphus-junior）使用 fast 层。

**来源**：D200 (2026-07-28), D203 (2026-07-29), AUDEBase 配置实践

---

## C9: 经验教训自动沉淀

**约束**：开发过程中发现的问题、教训、经验必须在当轮会话中自动更新到相应记忆文档。

**触发条件**：识别到以下情况时，主动更新：

| 情况 | → 更新文件 | 示例 |
|------|-----------|------|
| 发现 bug / 踩坑 | `pitfalls.md` | 症状 → 根因 → 解法 |
| 用户纠正 AI 行为 | `conventions.md` | 新约束 / 新规范 |
| 架构/配置决策 | `decisions.md` | 决策编号 → 原因 → 影响 |
| 项目状态变化 | `status.md` | Phase 完成、测试数变化 |
| 编码模式/反模式 | `rules/common/coding-style.md` | 禁止模式 / 推荐模式 |
| 安全相关教训 | `rules/common/security.md` | 新增安全规则 |
| 编辑工具使用教训 | `rules/common/edit-safety.md` | 新增编辑约束 |

**格式要求**：
- `pitfalls.md`：症状 + 根因 + 解法，三要素缺一不可
- `conventions.md`：C{n} 编号，「约束」/「原则」开头，注明来源
- `decisions.md`：D{n} 编号，决策 + 日期 + 原因 + 影响
- `status.md`：更新生成日期、commit 数、Phase 状态

**原则**：不等用户要求。识别到可沉淀的经验即主动更新。宁可多记，不可遗漏。

**来源**：用户显式要求（2026-07-28）

---

## C10: OMO 插件版本监控（已停止适用）

**[2026-11-27 停止适用]** 本约定所述监控流程不再执行：oh-my-openagent 已于
2026-11-27 从 `plugins` 数组移除（opencode-v2-migration 裁决 8）。依据为实测——
该插件在 OpenCode 2 下的 `setup()` 只打印一行日志，agents/tools/hooks 全部不注册
（上游 PR #10439 自认 "Out of scope"）。OMO 已转型为独立运行时（senpi 底座）。

原文保留以供追溯：
**约束**：每次 OMO 插件版本升级前，应检查 changelog 和与当前配置的兼容性。
**检查步骤**：① `npm view oh-my-opencode version` 对比本地版本 ② 检查 breaking
changes ③ 检查 oh-my-openagent.jsonc schema 变更 ④ 重启后验证加载。
**当时状态**：v4.19.2（npm 最新 4.19.3）· **来源**：ecosystem-scan 审计（2026-07-29）

---

## C11: 调试前必须查阅官方资料

**约束**：遇到问题、故障、不确定的技术细节时，优先调研官方仓库源码、官方文档、社区资料（GitHub issues/discussions、Stack Overflow），禁止凭直觉盲目尝试。

**优先级**：
1. **官方文档** — mediasoup.org, webrtc-rs docs, Rust std docs
2. **官方仓库源码** — GitHub 集成测试（最权威的 API 用法示例）
3. **官方示例** — mediasoup-demo, 官方 examples 目录
4. **社区资料** — GitHub issues/discussions（同问题+解法）
5. **最后**：凭经验推断（标记为假设，需验证）

**触发条件**：
- 遇到编译错误/运行时错误/行为异常
- 不确定 API 的参数格式、字段类型、序列化方式
- 库版本升级后行为变化
- ICE/DTLS/RTP 等协议层问题
- mediasoup Worker、mediasoup-client、webrtc-rs 等第三方库问题

**禁止模式**：
- 连续 2 次尝试同一修复 → 说明方向错误，必须停下来查资料
- 凭记忆构造 API 参数格式 → 必须对照官方测试或文档
- SDP 字符串手动拼接 → 必须先查 RFC 格式或官方生成示例
- 假设 serde 字段映射 → 必须查 `#[serde(rename_all)]` 注解

**反例（本次教训）**：Host→SFU 方案中 `connect_transport` 消息从未发送、`add_track` 时序错误、Router H264 参数缺失，均因未先对照 mediasoup-demo 的完整信令流程。

**来源**：用户显式要求（2026-07-31 团队评审后）

---

## C12: 仅通过 mediaservo-webrtc 使用 WebRTC

**约束**：所有 client 端 crate（host/client）禁止直接依赖 webrtc-rs（`webrtc = "0.12"`），必须通过 `mediaservo-webrtc` 抽象层使用 WebRTC 能力。P2P 和 SFU 路径统一经此抽象层。Server 端 SFU 路径不依赖 mediaservo-webrtc（WebRTC 来自 mediasoup），webrtc feature 为 P2P relay 保留。

**后端策略**：
- 默认/当前后端 = `backend-webrtc-sys`（libwebrtc C++ via webrtc-sys FFI），不依赖 mediaservo-codec
- `backend-webrtc-rs` 为备选后端（Phase 2+），需额外依赖 mediaservo-codec

**Reason**：
- `mediaservo-webrtc` 已封装 W3C API（RTCPeerConnection + TrackSender + DataChannel）
- 三后端抽象（stub/webrtc-rs/webrtc-sys）由 mediaservo-webrtc 统一控制
- 直接依赖绕过抽象层破坏后端切换能力和可测试性

**禁止**：
```toml
# 任何 client crate 的 Cargo.toml — 禁止
webrtc = "0.12"
```

**允许**：
```toml
# Cargo.toml — 正确
mediaservo-webrtc = { path = "../mediaservo-webrtc", features = ["backend-webrtc-sys"] }
```

**来源**：用户显式要求（2026-07-31 Host SFU 评审后）

---

## C13: Server 构建双轨化（原生主 + Docker 兜底）(2026-08-26 修订)

**约束**：mediaservo-server 构建采用双轨策略——**原生编译为主路径**（开发/调试），Docker 为发布镜像与 CI 兜底。原「统一 Docker 编译」约束已放宽。

**调试主线（2026-08-28 修订）**：开发调试的**运行/取证/黑屏排查**默认连**本机 native server**（`run server` 默认 native；日志：发布壳实例 `out/server/logs/server-native.log`、裸 CLI `data/logs/server-native.log`）；Docker 容器仅用于发布镜像与 compose 路径验证。调试取证禁止默认假设 server 在容器内（`docker logs`）——先 `ss -tlnp | grep 9800` 确认监听者身份再取日志。

**构建矩阵**：
| 场景 | 命令 | 说明 |
|------|------|------|
| 开发/调试（主路径） | `pixi run build-server-native` | 原生编译，meson wrap 首次需联网 |
| 原生 check | `pixi run check-server-native` | exit 0 = 原生编译通过 |
| 原生 test | `pixi run test-server-native` | 原生测试 |
| 发布/CI 兜底 | `scripts/docker-cargo.sh build -p mediaservo-server --features sfu-mediasoup` | Docker 编译，环境一致 |
| CI check 兜底 | `scripts/docker-cargo.sh check -p mediaservo-server --features sfu-mediasoup` | Docker check |
| 原生 check（排除 server） | `cargo check --workspace --exclude mediaservo-server` | 非 server crate 原生检查 |

**检查命令**：
- `pixi run build-server-native` 应 Finished
- `pixi run check-server-native` exit 0

**原因**：
- 主流生态惯例：mediasoup 官方 Rust 绑定 = 原生 runner 进程内 meson（同架构）
- livekit/Deno/Bun/Zed 均原生构建优先，Docker 仅发布
- 本机实证（T5 模式①✓）：target/server-native 有产物
- 裸机多 IP 公告 = run server --native（PIT-143 完整路径，sfu.rs 全具体 IP）
- meson wrap 首次需联网（wrapdb.mesonbuild.com），离线前提是首次构建成功后缓存命中

**Docker 兜底保留理由**：
- CI 环境依赖一致性（Ubuntu 22.04 基线）
- macOS/Windows 开发者 Docker 统一
- 发布镜像构建（`--image runtime`）

**修订历史**：
- 2026-07-31 原版：server 统一 Docker 编译（C13 初版）
- 2026-08-26 修订：双轨化，原生主 + Docker 兜底（three-mode-build T6）

**来源**：用户显式批准（2026-08-26 three-mode-build T6）+ mediasoup/livekit/Deno/Bun/Zed 调研 + T5 实证

**2026-09-01 品牌化修订（branding-completion, D269）**: 裸机 server 交付物理名 = `{brand}-server`（deploy 装配时改名 + 根级快捷 symlink `{prefix}/{brand}-server`）；`build server` staging 仍落 cargo 名（品牌化归 deploy）；`deploy server` 支持双探源幂等（免重 build 重部署）+ 陈旧 oxfile command 自动重渲染；`mediaservo-client` 不再随 host 树；`clean server` 品牌态双名回收。命令矩阵中 `<X>/bin/mediaservo-server` 实例命令一律替换为 `<X>/<brand>-server`（或 bin/ 下同左）。

**2026-08-31 分离修订（frontend-process-split）**: 矩阵追加 `build web`（静态产物→out/server/web）
与 `run/stop/restart/status web`（过渡态 caddy）；`build server` 默认=不嵌入变体（default features 翻转），
模式②嵌入经 `--image runtime` 显式化。`run/start/stop/restart server` 将在 Phase 6 后退役→转发
msrtc-server（T21 落地时同步修订本节并更新命令矩阵）。


---

## C14: 子代理产物必须验证（编排者铁律）

**约束**：子代理返回的完成声明不可信。编排者必须验证实际产物后才标记任务完成（PIT-34）。

**验证清单**：
- 声称创建的文件 → `cat`/`ls` 确认存在 + 内容完整
- 声称修改的配置 → `grep` 关键字段
- 声称可运行的命令 → 实际执行
- 声称通过的测试 → 重新运行

**失败处理**：验证失败 → `task(task_id="ses_...", prompt="fix: <具体问题>")` resume 修复，不自行编辑。

**验证**：`ls <声称的文件> && grep <关键字段> <修改的文件>`。

**来源**：PIT-34 (2026-07-31 docker-compose.dev.yml 声称创建实际缺失)

## C15: 错误响应分支必须打日志 — 禁止静默失败

**约束**：任何返回 Error 响应/Err 的代码路径**必须**同时有 `tracing::error!`/`tracing::warn!` 日志。错误信息只进响应不进日志 = 调用方忽略响应时全链路静默（PIT-54：produce Err 分支不打日志 + Host 不读响应 → 失败表现为"挂起"，浪费数小时排查）。

**检查**：`grep -n "SignalingMessage::Error" crates/mediaservo-server/src/signaling.rs` — 每个构造点上方应有日志行。

**来源**：PIT-54 (2026-08-04 produce UnsupportedCodec 静默)

## C16: 客户端 SFU 请求必须处理响应

**约束**：Host/Client 发送 SFU 请求（produce/consume/connect）后**必须等待并处理响应**（至少打日志）。禁止 fire-and-forget——错误响应被忽略 = 服务端失败在客户端静默（PIT-54：Host 发完 produce 直接跑帧循环，Producer 创建失败完全不可见）。

**检查**：Host `main.rs` SFU 请求后应有响应 match（Produced/Error），Error 必须 log。

**来源**：PIT-54 (2026-08-04)

## C17: 帧时间戳与帧率约束 — WebRTC 编码链路硬性要求

**约束**: ① 喂给 libwebrtc 的 VideoFrame 时间戳必须**锚定单调真实时钟**（`ts_base_us(SystemTime 锚点) + Instant::elapsed()`）——假时钟（固定步进）与 livekit TimestampAligner 时间域不一致 → 编码器停摆（PIT-63）；裸 SystemTime::now() 非单调（NTP 跳变）→ ts 倒退。② **实际帧率必须匹配 libwebrtc 编码器配置**（SDP 协商 fps）——内容 draw 耗时（如 SquaresPattern 7-17ms）拖慢"固定 sleep"循环 → 帧率偏差 → rate control 异常（PIT-64）。**帧循环用绝对时间轴**（`sleep_until(next); next += 33ms;`——OpenCTK RepeatingTask 同机制），不追赶（next < now 时重置）。

**检查**: Host main.rs B5 帧循环应为 sleep_until 绝对时间轴；write_raw_i420 内部时间戳为锚定单调。

**来源**: PIT-63/64 (2026-08-05 视频帧管线加固计划)

---

## C18: 官方用法优先 — 禁止自定义推测/最小用法

**约束**：使用依赖库/项目/工具（crate、框架、FFI、协议）时，**必须优先遵循官方文档、官方仓库源码、官方示例和社区推荐用法**。禁止自创推测用法和"最小可用"接口——官方/社区示例和推荐用法已经过实践验证，能避免重复踩坑。

**适用范围**：
- **webrtc crate**（mediaservo-webrtc）：仅暴露完整的 W3C WebRTC API（RTCPeerConnection.addTrack/addTransceiver/createOffer/setLocalDescription/setRemoteDescription/onicecandidate...），禁止为"省事"裁剪成最小接口或自选语义接口
- **host/client 及 SDK**：遵循 mediasoup 官方客户端架构和示例（libmediasoupclient C++ / mediasoup-client JS / mediasoup-demo），produce/consume 用标准 offer/answer 协商，rtpParameters 从协商结果推导，禁止手工构造 SDP + 手工 JSON rtp_parameters
- **其他依赖**：mediasoup-rs、GStreamer、FFmpeg、Docker 等同样适用

**反面教材（PIT-65 教训）**：Host SFU produce 手工构造 remote SDP（`a=recvonly`）+ 手工 `build_produce_rtp_parameters` JSON + 从 answer 手工提取 ssrc，绕过标准 `addTransceiver(sendonly) → createOffer → setRemoteDescription(answer)` 协商。后果：① `x-google-max-keyframe-interval` 加在 remote fmtp 但 libwebrtc 从 local answer 读参数 → 失效（稳态 GOP 仍 ~99s）；② ssrc/PT 硬编码 vs 协商值可能不一致；③ 方向反转绕协商 → 关键帧/PLI 反馈链路异常。

**检查**：`grep -nE "build_remote_sdp|build_produce_rtp_parameters|create_answer.*set_local|a=recvonly" crates/mediaservo-host/src/` — 这些手工协商痕迹应被标准 offer/answer 取代。

**来源**：用户显式要求（2026-08-05 PIT-65 重构评审后）

---

## C19: docs/reference 组织 — Diátaxis 活参考/调研存档分离

**约束**：`docs/reference/` 按 **Diátaxis 框架** 组织，区分"活参考"与"调研存档"两种用途，不按模糊主题堆砌。

**结构**：
```
docs/reference/
├── README.md          # 索引（唯一导航，新增文档必须登记）
├── webrtc/            # 活参考：镜像 webrtc 模块（mediasoup-refs/mediasoup-client/w3c-alignment/keyframe-analysis）
├── codec/             # 活参考：镜像 codec 模块（ffmpeg/build-optimization 策略）
├── janus-gateway.md   # 活参考（根目录平铺）
└── research/          # 调研存档（历史竞品调研，不参与活跃工作）
    ├── remote-desktop/ streaming/ video-conference/ teleoperation/
```

**原则**：
- **活参考（Reference）**：按产品模块镜像目录（`webrtc/` `codec/`），克制、权威、查用；根目录平铺仅放无法归模块的活参考
- **调研存档（Explanation）**：一次性竞品/技术选型调研（parsec/zoom/mediasoup*/openvidu*/srs 等）归 `research/<领域>/`，写完后不被代码引用，仅作历史参考
- **新增活参考** → 归对应模块目录并在 README 登记；**新增调研** → 归 `research/<领域>/` 并在 README 登记
- 禁止：把调研存档混入活参考目录；为模糊主题建嵌套子目录（参考按产品结构而非主题）

**检查**：`ls docs/reference/` — 顶层应为 `README.md` + 模块活参考（webrtc/codec）+ `research/`；`docs/reference/research/` 下才是竞品调研。

**来源**：Diátaxis 框架（2026-08-06 用户确认架构），替代此前按领域子目录的平铺方案

## C20: 禁止硬编码路径规避 — 第三方硬编码须用户同意后正规修复 (2026-08-07)

**约束**: ① **禁止创建符号链接/伪造目录让第三方硬编码路径"生效"**——用硬编码绕硬编码是错误规避（PIT-70：为规避 mediasoup-sys tasks.py 硬编码的旧 pixi 路径，创建 `/home/maxsense/Documents/OMSPBase/.../ninja` 符号链接，被用户当场否决）。② 第三方依赖（cargo registry 源码、npm 包、meson wrap 等）中的硬编码路径，**不得通过修改 registry 缓存或伪造路径规避**——registry 修改会被 hash 校验检测，伪造路径是隐蔽副作用。③ 正确路径：**优先用官方支持的环境变量/配置覆盖**（如 tasks.py 是否支持 NINJA env）；若无官方机制，**必须向用户说明并取得同意**后才能做本地 patch（cargo `[patch]`/vendored）或接受环境限制。

**适用范围**: 构建工具硬编码路径（meson/ninja/pip）、CI 硬编码、Docker 路径映射。

**检查**: `grep -rn "/home/maxsense\|OMSPBase" .pixi/ scripts/ Dockerfile* docker-compose*.yml 2>/dev/null` — 应无伪造目录/符号链接规避；发现第三方硬编码 → 列方案问用户，不擅自规避。

**来源**: PIT-70 (2026-08-07 mediasoup 构建 ninja 路径规避被否决)

## C21: mediasoup 仅限 mediaservo-server 使用 — 禁止反向依赖 (2026-08-07)

**约束**: ① **mediasoup（mediasoup-sys）只允许出现在 mediaservo-server 的依赖树**——host/client/SDK 及其测试**禁止依赖 mediaservo-server 或任何含 mediasoup 的 crate**（含 dev-dependencies / 测试专用 feature）。② 跨 crate 的 SFU 集成测试必须通过 **WS 信令协议**交互（Host 模拟端连外部 server），不得 import server 内部类型（SfuManager/SignalingServer）。③ 违背 C12 的历史遗留：`mediaservo-host/tests/e2e_sfu.rs` 曾依赖 mediaservo-server（进程内 spawn SfuManager）——导致 webrtc-sys（libwebrtc 内嵌 OpenSSL）与 mediasoup-sys（静态 openssl-3.0.8）**X509 符号冲突，链接必挂**，且测试从未在 Linux 编译通过（C14）。

**原因**: ① 依赖方向单向（C12: server 用 mediasoup，host/client 用 mediaservo-webrtc，两者不交叉）；② 双 OpenSSL 静态链接符号冲突（X509_PUBKEY_it duplicate symbol）——架构性，无法绕过；③ 测试便利不得凌驾架构边界（PIT-71 教训：进程内模式设计从诞生起未真正跑通）。

**检查**: `cargo tree -p mediaservo-host -i mediasoup-sys` 应为空（host 依赖树无 mediasoup）；`grep -rn "mediaservo-server" crates/mediaservo-host/Cargo.toml crates/mediaservo-client/Cargo.toml` 应无引用。

**来源**: 用户架构强调 (2026-08-07) + PIT-71 e2e_sfu.rs 链接冲突根因。

## C22: Host 禁止在 Docker 中运行 — 含测试 (2026-08-10)

**约束**: ① **mediaservo-host（二进制、测试、E2E 流程）不允许在 Docker 容器内运行**——宿主原生编译/运行（macOS 或 Linux 宿主直接 `cargo build/run/test`）。② e2e_sfu 等 Host 侧测试在**宿主原生**执行，仅 server（mediasoup）在 Docker 容器内。③ Host 连 Docker server 时用宿主可达 IP（`MEDIASERVO_SFU_ANNOUNCED_IP=宿主IP`），不得用容器内 IP（172.18.x）作为 announced address——容器内 host 经宿主 IP 有 hairpin NAT 问题（P1 实证：容器→宿主 IP:20000 的 STUN 不通）。

**原因**: 用户显式要求（2026-08-10）——host 是边缘侧部署形态（车端/设备），开发/测试环境必须与部署一致；容器内跑 host 引入 NAT/网络抽象，掩盖真实网络行为（ICE/STUN/延迟），且 P1 已实证容器内 host 连宿主 IP 的 UDP 路径不通。

**检查**: `grep -rn "docker exec.*mediaservo-host\|docker.*cargo.*mediaservo-host\|mediaservo-host" scripts/*.sh .github/workflows/ci.yml` — host 相关命令应宿主原生；`MEDIASERVO_SFU_ANNOUNCED_IP` 应为宿主可达 IP（非 172.18.x）。

**来源**: 用户显式要求 (2026-08-10)


## C23: Jetson(linux-aarch64) 构建统一用系统工具链 — 弃 conda 交叉编译器 (2026-08-12)

**约束**: 在 linux-aarch64（Jetson）平台，host/client 构建**统一用 JetPack 系统工具链**（gcc 10.5 + 系统 binutils），
**禁止用 pixi conda 交叉编译器链 webrtc-sys/tegra 系统库**。实现与门控：pixi.toml `[target.linux-aarch64.activation.env]`
（CC/CXX/LINKER=/usr/bin/gcc + CFLAGS/CXXFLAGS/LDFLAGS 清空）+ .cargo/config.toml
`[target.aarch64-unknown-linux-gnu]`（linker=/usr/bin/gcc + `-B/usr/bin/` rustflags）。

**原因**: conda 交叉工具链（GCC14/glibc 新）无法干净链接 JetPack 系统库（glibc 2.35 冲突 + tegra 传递依赖
libEGL/libv4lconvert 仅系统目录）；`cargo:rustc-link-arg` 不从 rlib 传播；系统 gcc 原生找到全部系统库
= 上游 livekit 官方 Jetson 流程（PIT-85/D220）。

**检查**: `pixi run bash -c 'echo $CC'` 应输出 `/usr/bin/gcc`；`mediaservo.sh build host` 应 Finished；
`ldd target/debug/mediaservo-host | grep -c "not found"` = 0。**禁止**：`source .pixi/envs/default/activate` 验证环境
（pixi 0.66 静默不生效 → CONDA_PREFIX 空 → 误用系统工具链造成假成功）；把 conda gcc 的 CC/CXX 覆盖回
conda 交叉编译器（会 PIT-85 复发）。

**来源**: PIT-85 / D220 (2026-08-12)
## C24: admin dist 编译期嵌入 — 改 TS 源码后必须 rebuild 才生效 (2026-08-13)

**约束**: Admin Dashboard 前端（`www/apps/admin/src/`）修改后，**9800 生产入口（server 托管）不会自动生效**——`crates/mediaservo-server/build.rs` 在编译期 `include_bytes!` 嵌入 `www/apps/admin/dist/`（rust-embed 模式）。开发验证必须走 5173（vite dev, 热更新）；9800 入口需：`cd www/apps/admin && npm run build` + `./mediaservo.sh restart server`（build.rs rerun-if-changed 触发重新嵌入）。

**检查**: 修改 sfu-client.ts/VideoPlayer.tsx 后，9800 页面 JS bundle 是否含新字段（`curl http://127.0.0.1:9800/admin` → HTML 引用的 `index-*.js` 与 `dist/assets/` 最新产物一致）。

**来源**: PIT-87 诊断轮实证（2026-08-13: 编码耗时功能在 9800 不生效 = dist 旧构建）

### C24 修订（2026-08-31, frontend-process-split）: 适用范围收窄至模式②
- native 主路径已分离：default 构建（`admin-dashboard` 移出 default 后）**不再于 9800 托管前端**；
  浏览器入口=Caddy（过渡 `run web`，Phase 6 起归 msrtc-server/oxmgr 簇，默认 :8080）。
- 改 TS → `mediaservo build web`（→ out/server/web）+ 浏览器刷新即生效，**无需 Rust 重编译**。
- "必须 rebuild"仅存于模式②单容器（Dockerfile 显式 `--features sfu-mediasoup,admin-dashboard` 编译期嵌入）。
  上方检查法（curl :9800/admin 比对 bundle）降级为模式②专属；分离形态验证走 Caddy 入口。


## C25: iceoryx2 测试残留清理 — 跑 link/涉及 FrameBus 的测试前必须清运行时目录 (2026-08-14, 修订 2026-08-19)

**约束**: 运行 mediaservo-link / host-capturer 等涉及 FrameBus 的测试/示例前**必须**执行
`rm -rf /tmp/iceoryx2 /dev/shm/iox2_*`（iceoryx2 0.9.3 Linux 运行时根 = `/tmp/iceoryx2`（nodes/services），
`/dev/shm/iox2_*` 仅 node global_mgmt——**只清 /dev/shm 不够**）。上次运行残留的 service 状态
会导致 subscribe/open 持久 SystemInFlux（重试也无效，C1 实证 2026-08-19：固定 topic `camera/cam0`
跨 run 二次打开必失败，全量清后恢复）。测试内部已用唯一 topic（含 `std::process::id()`）隔离并发，
但**跨 run 残留**（固定 topic / 被 SIGTERM 的发布端）仍需外部清理；生产级清理机制归 C2 计划。

**检查**: `ls /tmp/iceoryx2 /dev/shm/iox2_* 2>/dev/null | wc -l` 应为 0（跑测试前）；
涉及 FrameBus 的测试失败先全量清残留再重跑。

**来源**: PIT 2026-08-14 Phase 1 测试轮 + C1 实证（2026-08-19: /tmp/iceoryx2 残留 service → SystemInFlux）。

## C26: reasoning 分层 — thinking 不摊进 content，按模型级裁剪 (2026-08-17)

**约束**: ① **cf. D246**: 推理模型（supportsReasoning=true 的模型）的 `reasoning_content` 必须走结构化 thinking part 存储/展示，**禁止被适配器拼进 content 文本**——快模型不得消费推理模型的思维链；② fast 层 agent（librarian/explore/metis/sisyphus-junior/artistry/quick/writing/unspecified-low）必须显式 `reasoningEffort: "low"`，premium-max 层才有权 high；③ `supportsReasoning` 标注必须与模型实际能力一致（gateway 别名映射修改时同步检查）；④ 会话压缩必须保留 tail_turns（最近轮次思维链 verbatim），压缩摘要不得把 thinking 揉进 content。

**检查**: `grep -c '"type":"thinking"' storage/session/*.json` — 应为结构化 part（非 content 内 `<thinking>` 文本）；`grep 'supportsReasoning' ~/.config/opencode/opencode.jsonc` — 推理模型应为 true；`grep -c '"reasoningEffort": "low"' .omo/omo.jsonc` — 应为 8。

**来源**: D246 (2026-08-17)，OMO 多 agent 多模型上下文治理（延续 D213）

## C27: OMO 配置字段必须对照官方 schema — z.$strip 静默丢弃未知 key (2026-08-18)

**约束**: ① OMO agents/categories 模型配置字段必须是 `model`（单数主模型）+ `fallback_models`（复数回退链）；**禁止 `models` 复数**（仅 categories schema 存在且语义是回退别名，agents 用了即被静默丢弃）；② 插件 schema 是 `z.$strip`（非 passthrough）——未知 key 静默丢弃，**配置不生效无任何报错**，迁移/手工改动后必须 grep 验证关键字段；③ 配置类调查（"为什么不生效"）直接读插件源码（`node_modules/oh-my-opencode/dist/config/schema/*` + validate.ts）并与迁移备份 diff，命令批量并行，禁止串行小命令猜测路径（用户 2026-08-18 明确批评浪费 token）。

**检查**: `grep -c '"models"' .omo/omo.jsonc` 应为 0；`grep -c '"model"' .omo/omo.jsonc` 应为 19；`grep -c '"fallback_models"' .omo/omo.jsonc` 应为 19；配置迁移后先 `diff` 新旧再重启。

**来源**: PIT-97 (2026-08-18)，延续 D246/C26 的 OMO 配置治理

## C28: napi-rs 绑定 API 要点 — napi 3.12 实证 (2026-08-18)

**约束**: ① 回调参数用 `Function<T, ()>`（FromNapiValue ✓），TSFN 构建 = `cb.build_threadsafe_function::<T>().build()`（Builder 的 Args 须 == T；T 自动转 JS 参数，元组 → **JS 数组**如 `[meta, data]`）；② 同步 napi 方法**无 tokio 上下文**——`tokio::spawn` 必 panic，需全局共享 runtime（OnceLock multi_thread，field-c 同款）；③ 事件/帧回调经 ThreadsafeFunction（线程安全，JS 主线程执行）；④ 方法名自动 camelCase（publish_video → publishVideo）；⑤ 结构体字段 u64 用 i64（napi FromNapiValue 无 u64）；⑥ async 方法参数需 'static（Function 生命周期）。

**检查**: `grep -rn "build_threadsafe_function" bindings/node/rust/mediaservo-node/src/` — 应为 `build()` 形态（非 build_callback 闭包）；`grep -rn "tokio::spawn" bindings/node/rust/mediaservo-node/src/` — 应仅 event_runtime().spawn。

**来源**: Node 绑定实现实证（2026-08-18，D249）

## C29: 音频会议房间约定 — audio-<vehicle-id> 前缀 + 复用 SFU 机制 (2026-08-19, H2)

**约束**: ① 音频会议房间 = room_id 前缀约定 `audio-<vehicle-id>`（**不新增 RoomType**）——SFU room 由字符串隔离，transport/produce/consume 机制全复用；房间语义（全互连 opus，每参与者 publish 1 路 + subscribe 其他所有）由服务端 produce 门 + 客户端全订阅表达。② **音频房间 produce 门**: room_id 以 `audio-` 开头 → 只允许 `kind=Audio` producer（视频 producer 4031 + audit，signaling.rs Produce 分支）。③ **网关 rewrite_room 对 `audio-` 房间直通**（子进程已用规范名；重写会并入视频房间破坏每车独立音频房语义）。④ 权限 = 既有 RoomJoin 门（`room_owners` 存设备 ID = 车辆 ID，账号 allowlist/dispatcher/admin 任意车天然正确）+ 既有 can_produce（账号禁发 — 舱端只消费；两方发言需 D-H11 修订）。⑤ 音频 track 语义: `TrackSender::write_frame(kind=Audio)` = **PCM i16 10ms 帧**（非编码字节）→ AudioTrackSource.capture_frame → libwebrtc 内部 opus（webrtc-sys 后端；track id 必须为 "audio" — sender_get_parameters 按 libwebrtc 内部 label 匹配）。

**检查**: `grep -n "is_audio_room" crates/mediaservo-server/src/sfu.rs`（前缀判定单测）; `grep -n "audio rooms allow audio producers only" crates/mediaservo-server/src/signaling.rs`; `grep -n "audio-" crates/mediaservo-host/src/gateway.rs`（rewrite 直通）。

**来源**: H2 实现实证 (2026-08-19), PIT-105 阻塞说明见 pitfalls.md

**修订 (2026-11-10, talkservo-port §4c / docs/modules/26-room-model.md)**: ① 「不新增 RoomType」核心**保留**——房间 kind 是元数据上的**数据字段**（`RoomMeta`/`room_kind()`，随 talkservo P2 落地），不是枚举也不是新命名空间；② `audio-` **前缀判定进入弃用**：解析回退为 `kind=meet, video=false`（每房一次 WARN + 发现接口 `deprecated` 标记），produce 门/网关直通/TrackSender 语义不变；③ 检查锚点由 `is_audio_room` 过渡到 `room_kind()`（P2）。

## C30: libwebrtc 内嵌 FFmpeg 符号抢先满足 — host 二进制内 FFmpeg 调用必须进程内验证 (2026-08-20)

**约束**: ① host 树任何二进制若同时链接 mediaservo-webrtc（backend-webrtc-sys →
livekit libwebrtc.a）与 mediaservo-deck/codec 的 ffmpeg-the-third（动态
libavformat），**禁止假定 FFmpeg 调用走动态库**——libwebrtc.a 内嵌 demuxer-only
静态 FFmpeg（av_guess_format 等符号），最终链接时抢先满足 ffmpeg-the-third 的
UNDEF（PIT-107 实证），muxer 类调用（如 mp4 落盘）必失败。② 涉及 FFmpeg 的
新代码路径验证必须**在目标进程内**做（gdb 断 av_guess_format 看符号落点 / 
`ld --trace-symbol=` 看定义来源），禁止用"独立探针/另一二进制能跑"推断。③
修复方向：webrtc-sys build.rs 对 libwebrtc.a 的 av* 符号做 objcopy 前缀化或
控制链接顺序（静态库晚于动态 -l）。

**检查**: `gdb -batch -ex 'break av_guess_format' -ex run --args <host-bin> ...` →
符号地址在 PIE 主二进制（0x5555...）= 静态副本抢先；`nm <libwebrtc.a> | grep
ff_.*_muxer` 应为 0（demuxer-only 实证）。

**来源**: PIT-107 (2026-08-20 整支审查回归轮, recorder_e2e 2/4 既有失败根因)

## C31: 任务执行分级 — 父会话直做 vs 派发 subagent（2026-08-20）

**约束**: 按任务规模选择执行路径，避免"一律派发"（派发隐含成本 = 整个父会话上下文传递给子代理——PIT 实证 277K tokens，慢且易超限失败）：

| 任务规模 | 执行方式 |
|---|---|
| 小改动（单文件、明确、<30 分钟）| **父会话直接工具执行**（edit/write + 快速验证）——省派发开销 |
| 中任务（2-3 文件、带测试）| 直接做 + 测试验证（cargo test 局部）|
| 大任务（跨 crate、架构性、需独立推理）| 派发 deep/ultrabrain（load_skills 带齐）|
| 审查/对抗性检查 | 派发（fresh eyes——父会话自审会自我确认）|

**派发纪律**: ① prompt 精简——给 brief 文件路径 + ≤10 行关键上下文，不贴长文/不贴历史；② 简单任务用 quick（fast 层），勿 unspecified-high/deep 大材小用；③ 独立任务 run_in_background=true 并行；④ 上下文 >~200K 或派发报 token 超限 → 先 /handoff 开新会话再派发（父上下文小则派发也快）。

**检查**: `grep -c "C31" .agents/memorys/conventions.md` = 1；派发前自问：这任务需要独立上下文/审查吗？不需要 → 直接做。

**来源**: 2026-08-20 长会话实证（90 commits 后上下文 277K、派发反复失败/超慢；小任务直做秒级完成）

## C32: host 实例隔离三原则 — OXMGR_DATA_DIR/端口/房间（2026-08-20）

**约束**: host 多实例共存必须三隔离（PIT-113 多 daemon 分裂教训）：
① **oxmgr 双 env 实例化**: `OXMGR_HOME=<dir>/run/oxmgr`（数据/日志/state）+ `OXMGR_DAEMON_ADDR=127.0.0.1:<18000+dir哈希%400>`（**daemon 互斥 = TCP 端口——只隔离数据目录不够，全局 daemon 占默认端口会阻断实例 daemon 启动（DaemonAlreadyRunning）→ apply 复用全局**）；② **[signaling] local_port**（host-agent 网关端口，默认 17980——同端口启动被检测拒绝）；③ **[signaling] room**（server 房间——同房间多 Host 语义混乱）。

**竞争防护**: start 前端口探测（被占 → 交互 y 接管[停旧启新]/退出；非交互自动退出）；开机自启**全局唯一**（startup on 检测其他实例 unit → 交互接管——相机等共享资源防竞争）；install auto-stop 三连停（**systemd unit 枚举逐个停**——systemctl 不支持 glob + `oxmgr.service`（service install 装的全局 unit）是隐藏复活源 → daemon → 进程族）。

**检查**: `grep -rn "OXMGR_HOME\|OXMGR_DAEMON_ADDR" crates/mediaservo-host/src/` — 应见三处注入（oxmgr_env/oxmgr_apply/startup unit）；`host startup on` 二次实例应被拒。

**来源**: 2026-08-20 多实例部署实操（PIT-111/112/113/115 系列）

## C33: 应用层品牌化（Brand）边界 — bindings/wire 固化 vs host/client/server 可定制（2026-08-21）

**约束**: MediaServo 作为基石被第三方依赖时可白标：① **SDK bindings 固化**（C ABI 符号 `mediaservo_*`（D247）、include/mediaservo/、cxx/py/node、soname/ABI（D240））——品牌改造 `git diff bindings/` 必须为空（固化门）；② **wire 协议固化**（信令 SignalingMessage/SFU/RTP/FrameMeta）——server 同时服务多品牌 host；③ **应用层可定制**: host/client/server 的用户可见面走 `mediaservo_common::brand`（env `MEDIASERVO_BRAND` > 编译期 > 默认）——默认品牌**legacy 串硬映射**（app 前缀 `host-`、unit `oxmgr-host-`、设备 `ms-`、namespace `mediaservo-host`——与 `product` 不同源，勿按 `<product>-` 直推）；④ install/package `--brand`（快捷名 + `bin/<brand>-<app>` 符号链接 + init env 注入）；⑤ 设备前缀仅新 key（存量不迁移，G2 需重注）。

**检查**: `MEDIASERVO_BRAND=cp ./target/debug/mediaservo-host version` → 应输出 `cp 0.1.0`；`git diff --stat bindings/` → 应为空；`grep -n '{ns}' crates/mediaservo-host/src/translate.rs` → 应为 0（PIT-118 禁）。**禁止**: 品牌化进 bindings/wire/crate 名；模板字符串用 replace 自指（PIT-118）。

**来源**: D252 (2026-08-21)，Momus 计划审核后实施
> Revised by: C44 (device admission credential surface).

## C34: WebRTC 黑帧排查链 — announced → 订阅 → 房间 → producer (2026-08-25)

**约束**: 视频黑帧（track 收到但无帧/ICE 不连）按固定链排查，每层有证据命令，禁止跳层乱试：

| 层 | 检查点 | 证据命令 | PIT |
|----|--------|---------|-----|
| ① announced IP | SDP candidate 是否可达（0.0.0.0/172.x=不可达） | 浏览器 offer SDP / `docker logs server \| grep announced` | PIT-128/58/44 |
| ② 推流端订阅 | streamer 是否拿到帧（acl denied=token role 错） | `grep "订阅\|acl denied\|OpenH264" <host>/run/logs/msrtc-streamer-*.err.log` | PIT-126 |
| ③ 房间一致性 | streamer room == 消费端 Play room | `grep "streamer ready" ...out.log`（room=xxx）+ server `found N producers in room X` | PIT-127 |
| ④ producer 存在 | 房间 producer 数 > 0 | `docker logs server --since 1m \| grep "found.*producers in room"` | — |
| ⑤ ICE 状态 | Connected/Completed | host: `grep "ICE connection state" ...out.log`；浏览器 console | — |

**检查**: 黑帧先跑 ①（30s）→②（30s）→③（30s）——90 秒内分层定位，禁止先猜编码/先改前端。

## C35: 全 SFU 架构 — 禁止 P2P 直连路径（2026-08-25）

**约束**: ① **媒体与控制全部走 SFU**（mediasoup）——P2P 直连（host↔client WebRTC）因 NAT 不可达问题废弃（用户决策 2026-08-25）；② RoomType 仅 DeviceStream（无 P2P 房间——Host 推流 / Remote|Consumer 消费，多舱端共存）；③ 网关无 p2p_owner 协商归属——Sdp/RTCIceCandidate 下行**按房间路由**（rewrite 后 room 一致的 conn 全量；无匹配丢弃+日志）；④ 控制 DC（底盘/云台）SFU 化 = 经 SFU data 域（H1 DataProducer/DataChannel label）——**Phase B 待办**（host-controller 改 SFU data consumer + 舱端 SCTP over mediasoup）。

**检查**: `grep -rn "p2p_owner\|RoomType::P2P" crates/` 应为 0；`grep -n "Sdp.*按房间\|全 SFU" crates/mediaservo-host/src/gateway.rs` 存在。

**来源**: 用户显式要求（2026-08-25 P2P 不可达 → 全 SFU）；替代 D 系列 P2P DC 决策（decisions.md 修正）。
> Revised by: C44 (device admission credential surface).

## C43: crate 版本单一源——workspace.package 统一（2026-09-10, 用户裁决方案 A）

> **F12 改判·已落地（2026-09-14 裁 / 2026-09-17 V1a 落码）**：版本源演进为
> **交付面四目标独立 + 内部继承**——host→mediaservo-host · server→mediaservo-server ·
> sdk-field→mediaservo-field · sdk-client→mediaservo-client 四 crate 本地化 version；
> 内部 crate 保持 `version.workspace = true`。CI 字面量门豁免交付四名；bindings parity
> 对齐对象 = field（sdk-field 交付域）；C43⑧ 脏守卫检测面 = 根 + 交付四共五文件。
> V1b 残：package 四包名/manifest/更名 alias。下方①与 bump 清单历史原文保留。
- **约束**: ① 全部 crate 的 `[package] version` 必须 `version.workspace = true`，唯一数字源 = 根 `Cargo.toml` `[workspace.package] version`；禁 crate 自带 `version = "x.y.z"` 字面量（CI fmt job 有门禁，grep 命中即红）。② 打包链天然吃单源：`_workspace_version()` → package tar 名 `{brand}-{target}-{ver}` + version.txt(D-H13) + soname major——bump 只改根 1 行。③ bindings 独立面（pyproject.toml / package.json）不吃 cargo 继承，bump 时手抄对齐（wheel dist-info 一致性有既防注，勿脚本强制）——bump 清单 = 根 Cargo.toml + 这两处 + 双仓 tag。④ 版本号即发布锚：每次 `package` 发版在双仓打 `v<ver>` tag（现状 tag=0 的补账）。⑤ 文档/记忆引用项目版本必须等于 workspace 实值，禁裸写漂浮号（v0.1.8.2 无物理源事故）。
- **理由**: 半统一姿态（5 继承/7 自带）数值凑巧相同 = 假一致，bump 日必脱节；crate 互依全纯 path 不锁版本，统一零破坏面。
- **检查**: `git grep -c '^version = "' -- 'crates/*/Cargo.toml'` 应无匹配；`cargo metadata --no-deps | jq '[.packages[].version] | unique'` 单一值。
- **⑥（V4/F11-X 改判 2026-09-17，承接 D280）**：package 内嵌 `CHANGES.md` = 仓根 CHANGELOG.md **按 [scope] 标记机械切片**进包（host←{host,protocol,deploy}·server←{server,protocol,deploy}·sdk←{sdk-client,sdk-field,protocol}；无标记历史条目全带=宁全勿缺；Unreleased 新条目 CI 强制词表内标记）。原 D280 直拷全文形（维护式人读日志，最新版节在最上；机械 git log 分类器已退役——升级比对要看全历史，不裁剪=零解析面）。**腐烂防线 = CI 门禁**：workspace 版本未出现在 CHANGELOG.md → fmt job 红（bump 必同笔补节）。历史注记：初版为 `_write_changes_file` 上 tag..HEAD 的 breaking/feat/fix 分节，其余前缀丢弃；无 tag 降级最近 30 条；git 不可用/分类全空=不写文件+WARN，**无假文件**）。消费方"这版改了啥"零人肉同步。若未来加 CI package job：checkout 必须 `fetch-depth: 0`（浅克隆判丢范围）。
- **⑦（D280 后降格）**：`Release-Note:` trailer 纪律保留为**bump 时 AI 起草 CHANGELOG 节的素材来源**（agent 提交 feat/fix 顺手写一行消费方视角）；不再进打包展示链（分类器退役）。打包时调 LLM 现写被否决：发布文档必须可复现可审计，幻觉/网络/key 不进门。
- **⑧**：package 守卫——工作区 Cargo.toml 相对 HEAD 脏且 git 可用 → WARN"版本无 git 锚"（漂浮号事故同族防线）；不阻断（调试包允许脏树）。发版正序 = bump 提交 → tag v<ver> → package。

## C44: 设备准入公钥指纹语义（2026-09-11, D283；修订 C33/C35 设备凭证面）

- **约束**: ① 新设备准入一律 pubkey 形：identity.json = `{device_id}`，私钥复用 `etc/link/signing.pem`（一钥两用）；「web 注册→抄 secret→写 host」分发流对新设备退役（C33 secret 语义仅存存量 secret 形过渡期，一个周期后删除）。② 准入两档：`ALLOW_DEV_ENROLL=1`=静默收录（专网档）；默认=pending 队列 + admin 批准（C33 角色门；pending 内存不落盘，设备退避重报=自然刷新，无 TTL——重启清空为契约行为）。③ 签名字节合同 `nonce(32B) ‖ device_id ‖ room_id`，verify_strict，拒绝面统一 4010 防枚举（devices.rs review #1 纪律延续），challenge 5s 超时=断连。④ 吊销=删表行（存量会话不生效、下次连接回落 pending/拒——C33③ 语义保留）。⑤ 部署断言新码生效必须打真实运行体（PIT-191：`/proc/<pid>/exe` + 二进制串扫描），装配入口用 `build:deploy server`（品牌改名形）。
- **检查**: `grep -n "public_key" crates/mediaservo-server/src/devices.rs` 在位；新 init 的实例 `python3 -c "import json;print(open('identity.json').read())"` 无 secret 字段；`curl :9800/api/admin/devices/pending` 结构 `{pending,count}`。

## C45 镜像（2026-09-14，全文见主仓 conventions.md C45 与主仓 .agents/rules/common/docs-convention.md）: docs 树规范——计划=交付记录单源 PLAN.md、状态生命周期永不删除、交付归档 _archive/、索引同笔登记、agent 草稿禁入 docs。本仓 docs/ 同规生效（modules/reference/sdd 分区；历史叙述豁免）。

## C46 镜像（2026-09-18，全文见主仓 conventions.md 同名条）: CI 门的真实执行形 = 本仓 scripts/all-gates.sh
- 本仓即门的宿主（quick/--full 两级 + gate-*.py 碎片与 ci.yml 单源）。约束要点：汇报门禁必须带 all-gates 本地实跑回显；ci.yml 为镜像日预留形（remote 无 Actions 执行者）；N8（clippy ~130）清完前 all-gates 除 clippy 门外全绿即过。
- **检查**: `pixi run all-gates` 存在且可跑；任何「门已过」汇报附结果行。

## C47: 架构聚合前必须审计"靠分散隐式保证"的假设 (2026-10-09, PIT-212 教训结构化)
「约束」: 把多实体聚合到单一命名空间（多房→单设备房、多文件→单文件、多实例→单进程）的变更，实施前必须列出并逐条裁决"原来靠分散隐式保证"的假设——聚合会让它们变显性炸弹。已知的此类假设：peer_id 唯一性（派生房时代同名 peer 异房不冲突）、端口占用（派生房形态天然分房无共享面）、配置漂移半径（单文件聚合后一处漂移全局可见）。
- 检查: 架构聚合 PR 的 proposal.md 必须含「隐式假设审计」小节，逐条标注（保留/迁移/新防御）。
- 先例: producer-label 设备房迁移漏掉 peer_id 唯一性 → 6 路 streamer 互顶、generator3/5 黑屏（PIT-212）。


## C48: TPHMI sanitizer 构建走 CMake 原生开关
- 用法：`cmake -DTP_SANITIZER=<off|asan|lsan|ubsan|ausan|...>`；build_san.sh 仅薄 launcher（build/run/restore 转调 + 目录定位），flags 单一真源 = cmake/TPSanitizer.cmake。
- 约束：san 模式切必须全量重编（插桩在目标码里）——launcher 已自动删陈旧 QML 插件产物；QML 插件 POST_BUILD qmlplugindump 在 san 模式必须跳过（QEXT_SKIP_QMLPLUGINDUMP=ON 自动）；libasan preload 必须与链接版本同源（TPSanitizer 从链接目录派生）。
- 报告：`<构建目录>/san_reports/<name>.<PID>`（正常退出落盘，kill -9 丢失）；lsan.supp 已沉淀第三方良性——报告只剩 TPHMI 自有代码泄漏。
- 检查：`grep '^TP_SANITIZER:' <构建目录>/CMakeCache.txt` 核对生效模式；Qt 窗口查找用 xwininfo root 树（勿用 xdotool --pid，Qt 不设 _NET_WM_PID）。
## C49: English-only artifacts — 中文仅限 AI 对话 (2026-10-14, 用户裁决)
- **约束**: 所有产出物一律英文——markdown 文档、代码注释、技能(skill)、规则(rules)、提交信息、计划(PLAN)、CHANGELOG、日志文案、用户可见字符串。**唯一例外**: AI 交互对话——默认英文；当用户以中文输入时，对话中使用中文回复。产出物语言不跟随对话语言。
- **理由**: 交付物面向国际消费者/上游同步（upstream-friendly）；对话语言是用户偏好，与制品语言正交。混合语言制品在 grep/检索/上游 PR 时成本最高。
- **检查**: 新增 md/注释抽查 `grep -rP '[\x{4e00}-\x{9fff}]' <新文件>` 应为 0（历史文件豁免，不回改）；提交信息 `git log --format=%s -20 | grep -P '[\x{4e00}-\x{9fff}]'` 对新提交应为 0。
  ⚠ Locale trap (PIT-226): grep -P Unicode classes silently match nothing when LANG/LC_ALL unset (C locale) — always run/fix through `LC_ALL=C.UTF-8` (guard script pins it per doc25 T10; until then, any PASS from a pixi-wrapped guard run is UNPROVEN).
- **边界**: `.agents/memorys/*.md`（status/decisions/pitfalls 会话台账）= 中文既成体系，豁免（历史叙述不改写，C45 同款）；新增条目仍鼓励英文但保持台账连续性优先。
- **Functional-CJK exemption**: skill trigger keywords that must match Chinese user input verbatim (and analogous functional data, e.g. CJK parsing tables in book-to-skill utils.py) stay ONLY on lines carrying the pragma `c49:trigger` (markdown: ` <!-- c49:trigger -->`; yaml/python/comment lines: ` # c49:trigger`). Enforced by `scripts/check-english-only.sh` — CJK without pragma = gate failure. The pragma is the audit surface: every retained CJK line is explicit and reviewable.
- **Migration**: historical files are being backfilled in scope by the english-only-migration round (2026-10-14, user ruled docs/plans/CHANGELOG included; `.agents/memorys/*` stays exempt). Until a file is converted it may retain legacy CJK; new writes into it must be English.

## C50: Cross-end signaling & media-negotiation compatibility governance — four-plane model (2026-10-14, user-ratified)

Constraint:
0. Four planes, one mechanism each; no cross-application: P1 signaling WS = integer dialect
   negotiation (S0 shape: negotiate=min(claim,max); claim<MIN -> explicit 4101). P2 media
   negotiation = capabilities content negotiation (C18: no version numbers, no hand-built
   SDP). P3 IPC/SHM = FrameMeta WIRE_VERSION hard gate + same-machine whole-tree pairing
   (no rolling compat; D-H13). P4 SDK ABI = soname major + manifest tuple. Every gate reads
   only negotiated>=N; pkg_version>=x comparisons are forbidden (I5).
1. P1 change classes. Three hard rules define the safe (additive) class: deleted field
   names never resurrect; renaming = semantic class; new fields must be optional and their
   absence must reproduce byte-identical behavior in old readers. additive (satisfies all
   three) = no bump, MIN_SUPPORTED untouched, order-free. semantic / removal / new-required
   = bump SIGNALING_PROTOCOL_VERSION + new behavior gated at negotiated>=N + reject-low
   carries an explicit code; silent degradation forbidden. Bump quadruple = Rust constant +
   L1 golden vectors + e2e-compat P1 probe expectations + TS claim sync (TS claim is 4
   hardcoded sites until G4; manual cross-check; note the relay endpoint gateway.rs:154
   re-synthesizes RoomJoined.protocol with its own clamp - manual sync burden is 5 sites).
2. Compat window: server is permanently backward compatible by default (MIN_SUPPORTED=1 =
   wire-shape acceptance floor; it does NOT force authless deployments — PSK/JWT
   requirements are config-gated and orthogonal to dialect). Retiring a legacy wire shape =
   removal-class bump: user special ruling + delivery crate semver major + CHANGELOG
   warning section + upgrade-order statement — except removals riding the rule-4 security
   lane (minor + warning per rule 4). Removals adjudicated before this constraint
   (C44/D-E3 legacy secret form one-cycle removal) proceed under their existing rulings;
   permanent-compat default does not rescind them.
3. Upgrade order: tightening-class changes ship server-first (clamp keeps old clients
   alive); breaking-class = server first, devices after, rejection always carries an
   explicit code (half-open/silent = incident); additive = order-free. Server-side upgrade
   on oxmgr clusters = stop -> build:deploy -> start with post-deploy exe verification
   (C49; restart_policy=always resurrects killed procs; cp-while-running = ETXTBSY;
   stale-bin = PIT-191; re-check manual [apps.env] lines after re-render = PIT-160).
   "Server-first" means ALL server instances before ANY field device. Expect ~25-30s
   auto-reconnect transient; recovery criterion = server log "SFU: Produce received".
4. Announcement lanes. Lane = one release event (workspace version bump + git tag; all
   delivery packages sliced from one event share the lane). Normal breaking
   (tightening/removal) announces one release event ahead: warning entry in the repo
   CHANGELOG ships with release N ("release N+1 rejects shape X"); enforcing code ships in
   N+1 or later - a published package's CHANGES.md is frozen at slice time (F11-X),
   announcements cannot be retrofitted. Equivalent alternative (S6/D240 house form): ship
   new form in release N with old form kept behavior-identical (legacy bridge), retired in
   N+1. Collapsing announcement and enforcement into one release without the bridge form
   requires user ruling. Security lane (change closes an exploitable auth/authz/integrity
   hole - e.g. auth fail-closed, estop verification): immediate effect allowed with user
   ruling + exploit rationale recorded in the same commit (D-number or trailer);
   tightening only - never loosening, never bundling unrelated breaking changes; exempted =
   announcement timing + delivery-crate semver major (ships minor + Breaking warning
   entry); the rule-1 bump quadruple, rule-3 explicit codes and rule-5 CHANGELOG entry
   still apply same-commit. Accumulating warning entries in Unreleased = release-cut
   trigger (C43 bump checklist hook).
5. Notification + audit surfaces: wire changes carry a CHANGELOG [protocol] entry (order +
   compat-matrix line; G3 gate enforces pairing against the scanned commit range, entry
   landing inside the Unreleased section). The review surface of a wire change is the
   L1 golden-vector JSON diff - enforcement is the existing dual-language replay tests
   (wire shape changed while vectors static = tests red); new message kinds/variants must
   enter the vector set same commit (review discipline). manifest.json / version.txt carry
   the signaling tuple {signaling_protocol_version, signaling_min_supported,
   frame_meta_wire_version, token_schema_version} (G1; soname shelved with P4 declaration
   surface; D-H14 closure). Error message TEXT is non-contractual - wire codes are the
   contract (clients classify by code only).
6. Live interop-down SOP: read both tuples -> attribute by plane:
   - 4101 explicit reject = P1. "Missing field" = P1 ONLY AFTER excluding: absence-by-design
     (Option + skip_serializing_if), relay/routing interception (gateway rewrite_room -
     H1/encoder_status precedents), stale TS client (pre-G4).
   - codec rejected / rtpParameters mismatch / produce-5000 unsupported codec = P2.
   - SystemInFlux / frame rejection = P3 (zombie SHM nodes give the identical symptom -
     same remedy; version pairing only if it persists after clean runtime clear +
     whole-tree redeploy).
   - link/symbol / soname = P4.
   - 4003/4010/4012/4013 = auth plane, NOT compat (only 4101 is P1).
   - Signaling green + ICE connected + no media / black frames = NOT a compat plane - run
     the C38 five-layer chain (announced IP -> subscription -> room -> producer -> ICE
     state; C38 is an archived convention, summarized inline here) before touching any tuple.
   -> treat (P1: negotiated cross-check + escape switch + order correction; P2: caps
   cross-check; P3: stop -> clear runtime -> whole-tree redeploy; P4: manifest pairing) ->
   close out (compat matrix + vectors + CHANGELOG + PIT entry).
7. Escape: breaking P1 semantics should be switch-reversible - the switch lives in
   server.yaml (artifact-as-truth-source, survives oxfile re-render, doctor-visible), NOT
   bare env (env loss on re-render silently re-arms breaking changes = PIT-160 class).
   Any change classified security-lane under rule 4 automatically gets NO escape switch
   (shared family definition, single source). ALLOW_DEV_* deployment-posture gates are
   dev/private-network stances, not compat escapes. Safety paths (auth fail-closed, estop
   verification) never get escape switches.

Design forbidden zones (adjudicated NOT to adopt; reopen only at the stated condition):
- Parallel version endpoints (/v1+/v2 dual stack, Docker/Matrix form). Rejected twice
  (F13-D 2026-09-14; mainstream scan 2026-10-14). Reopen if the REST /v1 surface ruling
  lands and a real API-version split is demanded.
- Per-feature flag matrix (Kafka KIP-588 form). Three-endpoint product; dialect integer +
  negotiated>=N gates cover the current surface. Reopen when feature surface exceeds ~10
  AND field operations actually demand per-feature toggles.
- Versioning the media-negotiation plane. SDP/capabilities content negotiation IS the
  compat mechanism; a version number there = double arbitration, conflicts C18. Reopen
  only on media engine replacement.

Checks:
- pixi run bash -c 'bash scripts/gate-wire-changelog.sh'   (code-projection diff <-> [protocol] pairing)
- node scripts/e2e-compat-probe.mjs against a live server  (four dialect probes)
- manifest.json protocol section four-field complete       (live package cross-check)

## C51: commit message shape — subject <=50 chars, one fact per body line (2026-10-19 user ruling; mirror of main-repo C55, with this repo's 200-char-subject history as the negative exhibit)
- **Constraint**: `<type>(<scope>): <subject>` with subject **<=50 chars**, imperative mood, no trailing period, and NEVER chaining details into the subject with em-dashes/semicolons (the subject answers "what changed", one line, one thing). Blank line, then a `-` bulleted body: **one fact per line, wrapped <=72**, covering motivation + contrast with previous behavior + verification (git's own SubmittingPatches requirement). Footers carry ⚠ BREAKING / Release-Note. No local git hooks (same ruling as the main repo: hooksPath conflicts with Gerrit commit-msg) -- this is a D-level norm enforced by the self-check below; trivial typo/format-only commits may ship subject-only.
- **Sources**: Pro Git 5.2 "Commit Guidelines" (~50-char summary, blank line, detailed body, imperative); Conventional Commits v1.0.0 (type/scope/description + body + footer); Tim Pope template (72-col wrap, bullet gaps).
- **Self-check (before every commit)**:
  ```bash
  git log -1 --format='%s' | awk 'length>50 {print "LONG SUBJECT:", length; exit 1}'
  git log -1 --format='%b' | grep -q '^- ' || echo "NOTE: no bulleted body (trivial exempt)"
  ```
- **Sweep (unpushed segment)**: `git log --format='%s' @{u}..HEAD | awk 'length>50 {print "LONG:", $0}'`

## C52: 跨仓记忆归属与引用 (2026-10-30, mirror of parent C56-C59)

- 子仓只记产品/架构/构建/运维/弱网事实；父仓只记壳事实（3rdparty 固定/品牌/发布/CI/入口/跨仓政策）；同一事实只归一边。
- 父仓引用子仓写 `child:D297` / `child:PIT-184` / `child:C51`，不得复述正文；引用必须可解析。
- 父仓 `child-refs.md` 列子仓账本路径 + D/PIT/C 高水位；gitlink 改子仓记忆时同笔更新。
- 动 durable paths 的提交写 `Memory: parent|child|both|none(<reason>)`。

## C53: 跨仓 callsite 挂共享面先读函数头注记；共享面对枚举参数入口校验（2026-11-05, bindings 出生病）
- 消费仓（父仓/父预设）把新 TREE/形态塞进子仓共享函数前，必先读函数旁的设计注记（R6 NOTE 类）——msrtc-deploy-bindings 注册当天就违背了 "bindings does NOT ride 共享 AppTree 编排" 的注记，一点就炸且无人发现（出生病：注册 ≠ 可用，不点不知）。
- 共享函数自身必须对枚举参数（TREE/STAGING 等）做入口校验，未知值 FATAL 并指向正确形态——让违背当场炸而不是生成静默坏序列。
- Verify: `grep -n 'R6 NOTE' cmake/MediaServoDeployTargets.cmake`（注记在）；新 TREE/形态注册后必实测点一次（[100%] + 落地物非空才算注册完成）。

## C54: 单文件原型 UI 控件纪律——单一 --ctl-h 尺寸 token + 统一 data-tip 悬浮提示 + icon-only 必 aria-label（2026-11-16, v1.33 出生病）
- design-system skill 只管 `www/packages/ui/tokens.css`（@mediaservo/ui），**不覆盖** `docs/ui/prototypes` 单文件原型；原型须自有纪律：所有交互控件高度=`--ctl-h`（粗指针≥44），禁止散写 26/28/34px。
- 按钮悬浮提示统一走 `data-tip`（#guardTip neutral/warn 两态）；init `sweepTips` 把静态 title 转 data-tip 并移除 native title（避免双提示/慢提示）；动态提示写 `dataset.tip`；icon-only 必 `aria-label`。
- Verify: 每次原型 UI 改动跑计算尺寸断言（控件 height==--ctl-h）+ tooltip 断言（pointerover→#guardTip.show）+ node --check/DOM/lint。
- **spacing token 存在性**（v1.50 出生病）：引用 var(--spN) 前确认 :root 已定义该档（曾缺 --sp10 致 padding/gap 整条失效归 0）；UI 改动断言加"关键行 computed padding/gap 非 0"。
- **尺寸审计覆盖面+不得自创尺度**（v1.52 出生病）：控件尺寸审计须覆盖 height+border-radius+padding（族），不能只查 height；用户明确要求"统一"时不得自创"主操作档/两档尺度"等偏离（v1.51 曾擅设 PTT=40 被否）；主次用颜色/字重区分而非尺寸。
- **填充/视觉重量族**（v1.53 出生病）：同几何控件若 resting/on/disabled 的 background 填充族不同（实心 vs 描边 vs 淡色），浅色下仍显"大小不一"；统一须含 fill 族（resting 同底、on 才 tint、disabled 同盒淡字）；审计加 bg/state 维度，且双主题复测。
- **统一靠共享钉死类，不靠逐族补丁**（v1.55 出生病）：需"完全同尺寸"的一组控件若分属多条 cascade（chip-btn/btn-sm/…），逐族修是 whack-a-mole；应加一个共享专用类（固定 px **width+height 双轴**+min/max+border-box+padding+radius，置 cascade 末）钉死整组（只钉高会留宽度随文字分叉，v1.56）；隔离放大截图逐像素验收**宽+高**，不凭整页小图。

## C55: 原型列表行统一卡片行语言（2026-11-16, v1.38 出生病）
- 所有可选列表行（rail stream-item / picker pick-ch / pick-row / al-row / rec-row / board-row）统一**卡片行**：1px bd 边框 + r6 + sp8 padding + sp2 间距 + hover(bd2/hover) + 选中(accent-tint/accent 边框)；resting 必须有容器信号（禁透明边框+无底"白纸平铺"）。
- 底色按容器对比：surface 面板上用 sunken，page(sunken) 上用 surface。picker 设备组头 pick-dev 用区别横带（非卡片行）。
- Verify: 列表行 resting computed border/background 非透明；picker 左右未选中行同底色。

## C56: 导航/全局图标一律 monochrome SVG sprite、语义唯一（2026-11-16, v1.45 出生病）
- 禁 Unicode 几何 glyph/emoji 作图标（跨平台变形/⚙变emoji/⚿缺字/不吃 currentColor/光学不齐）；一律 SVG sprite（stroke、currentColor、统一盒尺寸 place-items center）。
- 一项一图标、语义唯一（禁重复 glyph 表不同功能）；语义对照：overview=gauge/monitor=屏阵/recordings=库播放/intercom=mic/meeting=users/remote=desktop/tower=headset/devices=camera/rooms=door/sessions=plug/streams=waveform/config=sliders/keys=key/audit=list-check/settings=gear/signaling=exchange。
- Verify: nav/工具栏图标断言（全 SVG、href 唯一、无文本 glyph）。


## C57: 镜像品牌解析链——禁止新增 `:-msrtc` 硬编码回退(2026-11-19)

**约束**: 镜像动词（build image / package image / dev up 的 DEV_NAME/DEV_IMAGE）品牌一律经 `_ms_image_brand()`：env `MEDIASERVO_BRAND`（父壳注入，`./msrtc.sh <verb>` 即品牌入口）> `out/server/bin` 派生（首个 `*-server`，deploy 面 hunt 内联）> 上游 `mediaservo`（独立子仓缺省）。独立仓出 `mediaservo-*`，品牌工作区出 `<brand>-*`。唯一豁免：`data` 动词 + docker-compose.yml `name:` 的 project 名对（msrtc 工作区产物集内部一致，成对存在）。

**验证**: 镜像动词函数域零出现——`sed -n '/_ms_build_image()/,/^}/p;/_ms_package_image()/,/^}/p;/DEV_IMAGE=/p' mediaservo.sh | grep -c 'MEDIASERVO_BRAND:-msrtc'` == 0（合法残留仅 data 面 `_ms_data_brand` 1 处 + docker-compose.yml 多处插值[msrtc 产物集豁免对]）。新增镜像动词 PR 必查此项。

## C58: docker/ = 每镜像目录；builder tag v1 三点契约；产物一根一规(2026-11-19)

**约束**: ① 新镜像 = `docker/<name>/{Dockerfile,entrypoint.sh}`（目录名=镜像名=契约词，K8s/Debian 形态；未来分布式角色 ingress/media-node 即 `docker/<role>/`，PLAN §6d 预留位）；② builder tag `v1` = 三点契约（docker/server/Dockerfile 的 `FROM ${BUILDER_IMAGE}` / `build image dev` / `dev up` 默认），仅工具链语义变更（编译器/cmake pin/node/镜像源姿态）手动 bump v1→v2 且三点同笔，**绝不随产品版本**；`build image --tag` 仅 prod 面，dev 面显式拒绝；③ 产物一根一规 `<治理根>/out/<face>`（治理根=MSRTC_OUT_ROOT 或仓根）；package 缺省 `<out-root>/packages`，`dist/` 已退役。

**验证**: `ls docker/` 每子目录恰含 Dockerfile+entrypoint.sh；`grep -c 'ROOT/dist' mediaservo.sh`==0；`grep -n 'builder:v1' mediaservo.sh Dockerfile 两侧` 点数=契约点。裁决与选项分析存 PLAN §5b（C-form/branding/single-root 三条）。

## C59: 子仓品牌中立——禁客户品牌 msrtc 字段，门 gate-brand-neutrality 强制(2026-11-19)

**约束**: MediaServo 子仓是品牌中立的上游产品，不得携带客户品牌 `msrtc` 作为品牌字段；品牌由父工作区注入（`MEDIASERVO_BRAND` env / build-args），中立产品默认 = `mediaservo`。门 `scripts/gate-brand-neutrality.sh`（并入 all-gates）禁 msrtc，豁免功能/历史域：品牌识别（host/server 的 KNOWN_BRANDS/SERVER_NAMES，须认出 msrtc 部署，PIT-155/D252）、品牌回归测试、父壳集成脚本、历史叙述（CHANGELOG/archive/research）、agent 资产、msrtc 交付手册 34/35（容器内 OS 用户固定 mediaservo）。渲染分流：compose/.env（mediaservo 源）`s/mediaservo/<brand>/g`；手册（msrtc 源）`s/msrtc/<brand>/g`；均保 title-case MediaServo 与 OS 用户。

**验证**: `bash scripts/gate-brand-neutrality.sh` == ✓。裁决存 PLAN container-build-rework「Brand-neutrality ruling」（五项均 A）。


## C60: dev 开关纪律——告警对称/命名带前缀/生产 compose 禁 ALLOW_DEV(2026-11-19)

**约束**: ① dev 放行开关（allow_dev_credentials）放行占位账号时必须发 WARN 并列账号名（guard_dev_credentials，禁静默）；② 开关 env 一律 `MEDIASERVO_` 前缀（canonical），无前缀旧名仅作弃用窗别名+deprecation WARN（窗末移除，挂账 O1）；③ 生产 docker-compose.yml 禁设任何 ALLOW_DEV* 开关、禁引用 accounts.yaml/devices.yaml（gate-prod-compose-safety 门，仅查代码行豁免注释）；启动守卫=主网、镜像剥离=二层、门=三层。

**验证**: `bash scripts/gate-prod-compose-safety.sh` == ✓；`cargo test -p mediaservo-server --lib accounts`（guard 三态+WARN）与 `-p mediaservo-common --lib config`（resolver 五态）绿。


## C61: 交付三面同步纪律——源码/镜像/产物集缺一即 stale(2026-11-19)

**约束**: 任何面向交付的产品代码改动（Rust/入口/配置默认），**源码修复 ≠ 交付完成**：必须 ① `build image prod`（重烤含新二进制与烤入手册）② `package image`（双品牌产物集按需重打包）③ 验证镜像内二进制串（`grep -a`）与烤入/随包手册含新内容。否则现场拿到的是旧 tar——修复到不了现场（本轮实测：代码提交后 3 小时镜像仍旧，用户问"手册同步了吗"才暴露）。

**验证**: 镜像 `CreatedSince` 晚于相关提交；`grep -ac <新串> /opt/<brand>/bin/<brand>-server` ≥1；烤入与随包手册 grep 命中新行。

## C62: 原型改动验证分层触发——定向 case 单跑，全量+NEG 只在收口/提交前 (2026-11-26，用户裁)

**约束**: 原型（portal-unified）改动不再"每改必跑全量"：① 纯 CSS/视觉 → 受影响 1–3 case `H9ONLY=<name>`；② 改渲染/JS → 相关 3–5 case；③ 新增/改断言 → 该 case + `--negative` 单跑；④ **每轮收口或提交前**跑一次全量+NEG；⑤ 提交前 `results.json` mtime 必须晚于最后一次源码改动（否则重跑）。禁"没跑就口头全绿"。

**验证**: `H9ONLY=<case> HARNESS_PORT=8201 timeout 120 node scripts/ui-harness.mjs`（单 case 5–7s）；收口时 `timeout 700 ... ui-harness.mjs` 与 `--negative` 各一次；CHANGELOG 记实际跑法（例："4 targeted cases + 1 NEG ≈25s"）。

## C63: 改名/换默认值改动＝grep 归零＋计数一致＋合计=分项（三件套） (2026-11-26)

**约束**: 计划/代码里出现"权威包改名、默认值更换、范围 N→M"类决策时，同笔必须：① 旧词 `grep -n` 清单归零（历史注记除外）；② 派生计数全部对齐（组合数/截图数/case 总数/表格行数）；③ 工作量等区间数字"合计 = 分项加总"（脚本核，禁手感）。

**验证**: 见 PIT-261/262 的 grep 与求和命令；复审时先跑这三条再读正文。

## C64: MCP 活体预览＝复制到 `.cache/tmp/ba/live.html` 并带 `?v=N` 破缓存 (2026-11-26)

**约束**: 改完原型要目检时：`cp docs/ui/prototypes/portal-unified.html .cache/tmp/ba/live.html` → `http://127.0.0.1:8158/live.html?v=<递增>`；只 reload 不带 `?v=` 会拿到内存缓存旧页（表现为"改了没变"）。

**验证**: 页面标题显示当前版本戳（`MediaServo Portal — Unified Prototype vX.Y`）与文件头一致；MCP `browser_evaluate` 读到的 computed 与源码取值一致。

**[2026-11-27 修订]** 上述 8,500 tokens 目标已不成立：实测 instructions 曾达
53,921 tokens（目标 6.3 倍）。根因不是阈值算错，而是 `.agents/memorys/` 下两个
编年史文件（status 77KB + conventions 71KB）占了 68%——它们属"参考"而非"每轮约束"，
本就不该全量注入。处置：两者移出 instructions、改挂 `references`（按需读取），
instructions 降至 16,952 tokens。修订后的判据是**按性质分**而非按总额卡：
rules/** = 每轮必需的约束（进 instructions）；memorys/** = 编年史（进 references）。

## C65: `_MS_STRIP_ENV` bridge 只去污染，不决定系统工具优先级 (2026-12-03)
- **约束**: `_ms_bridge_env()` 的产物 PATH **不得**把某个固定目录强插到最前（原实现
  `PATH=/usr/bin:$sp` 即违规）。bridge 的职责是把 conda/pixi 污染挡在 cmake 子进程外
  （`_MS_STRIP_ENV` 的 `-u CC/CXX/...` 变量 + `_ms_scrubbed_path` 剔除 `.pixi/envs` 条目），
  **保持宿主原有的目录顺序**即可。
- **为什么**: 强插 `/usr/bin` 会把发行版包置于 FHS 系统级安装（`/usr/local/bin`）之前——
  与惯例相反。Ubuntu 20.04 的 `/usr/bin/cmake` 是 3.16.3，而 `cmake/gui-deps/build.cmake`
  要 ≥3.24、根 `CMakeLists.txt` 要 ≥3.25；宿主 `/usr/local/bin/cmake` 3.31 完全够用，
  却被这个前缀挡住，导致 gui-deps/examples 全面失败。
- **检查**: `grep -n 'echo "PATH=' mediaservo.sh` —— 不得出现 `PATH=<固定目录>:` 形式的强插；
  验证命令：`env PATH="$(_ms_scrubbed_path)" bash -c 'command -v cmake'` 应解析到宿主期望的那个
  （在装了新版 `/usr/local/bin/cmake` 的机器上即为它）。
- **先例**: 2026-12-03 `build:deploy bindings` 在 Ubuntu 20.04 上死在
  `CMake 3.24 or higher is required. You are running version 3.16.3`，且连带
  `_ms_ensure_tools` 失败、`set -e` 杀掉整个 bindings 构建。去掉前缀后
  `build:deploy bindings` rc=0，FrameBus 工具与 SDL3 一并构建成功。

## C66: `.gitignore` 与索引必须互斥——被忽略的路径不得被跟踪 (2026-12-03)
- **约束**: 每个生成物路径要么被 `.gitignore` 覆盖、要么在索引里，二者取一；禁止“已跟踪却也被忽略”（下一次 `git rm --cached` 会静默丢文件），也禁止“既没跟踪也没忽略”（每次 sync 后一堆 `??`）。
- **检查**: `python3 scripts/agents/check_generated_tracked.py`（路径从 `hosts` 推导，断言 tracked XOR ignored）；父仓 `./msrtc.sh ci` 第 1 步会调用它。
- **来源**: 2026-12-03 两个实例（子仓 `.opencode/opencode.json` 被忽略却已入库；父/子仓 `generated` 清单与事实相反），记于 D306。

## C67: 合成对齐/锚点测试数据须非线性（抖动） (2026-12-03)
- **约束**: 测"帧序对齐/锚点恢复"类算法，合成输入**必须带抖动**（变帧间隔）；完全线性（等差 rtp）会使 `var(ts−a·rtp[i+k])` 对任意 k 相等 → 对齐不可辨，测试假过/假失败。
- **检查**: 测试里 rtp 用变步长生成（如 `step = 3000 + ((i*13)%7-3)*200`）；断言恢复的 k 等于真实偏移。
- **来源**: trailer-latency 锚点单测首版用等差 rtp，4 测试失败（k 退化）；改非线性后 8 测试全过。

## C68: 取真实默认值读 Default impl，别拿特例测试当默认 (2026-12-03)
- **约束**: 依赖某类型的默认参数（字形尺寸/缩放等）时，读 `impl Default`/`new()` 的实际值，**不要**拿某个用 `with_scale(...)`/特例构造的测试断言当默认。
- **检查**: `grep -n "impl Default" <file>` 核对；本次 `BitmapFont::new()` 默认 scale=1→6×10，误用测试的 12×30 导致读回全失败。
- **来源**: S2-Native 字形读回 decode=0，根因是默认字形尺寸假设错（6×10 非 12×30）。

## C69: 浏览器原始帧/跨机墙钟测量类 lab 须覆盖真实部署条件（secure context + 跨机），不能只 localhost 同机 (2026-12-03)
- **约束**: 凡依赖浏览器"原始媒体帧"API（insertable streams / `MediaStreamTrackProcessor` / `RTCRtpScriptTransform`）或跨机墙钟差的测量功能，lab 验证须覆盖**真实部署条件**：① origin 的 secure context（HTTPS 或 LAN IP HTTP，**不能只 localhost**——回环豁免会掩盖 insecure 失效）② 跨机时钟（浏览器与发端不同机，同机会掩盖 clock skew）。localhost 同机一次掩盖两个部署坑。
- **检查**: A/B 对照**只换 origin**（LAN IP vs localhost）读 `window.isSecureContext` + 功能输出；跨机场景查 NTP/PTP 同步。本次 monitor LAT：LAN IP 全 `—`、localhost 40–48ms（PIT-278）。
- **来源**: web-stat-latency S8，部署 monitor LAT 全 `—` 根因 insecure context，lab localhost 同机双重掩盖。

## C70: 判浏览器/平台 API 可用性须验行为非 typeof（门控可能在功能层不在构造函数层） (2026-12-03)
- **约束**: 判定某浏览器/平台 API 是否可用，**验行为，别只看 `typeof`**。secure-context 等门控可能落在**功能层**（帧投递 / transport 构造）而非构造函数层——insecure context 下 `typeof RTCRtpScriptTransform === 'function'` 仍成立，但 `encodedInsertableStreams` 不投递帧。从 typeof 推断功能会误判根因。
- **检查**: 单变量 A/B（PIT-50）**只换待测条件**（如 origin secure/insecure）读功能输出。本次 monitor LAT：LAN IP（typeof=function 但 `isSecureContext=false`）全 `—`、localhost 40–48ms。
- **来源**: web-stat-latency S8 排查，先误判"insecure→构造函数 undefined→guard return"，Playwright 实证构造函数仍在、门控在功能层（PIT-278）。

## C71: 验部署实际产物 grep bundle 标记 + mtime vs 提交时间，别信版本标签（web/native 产物不同步） (2026-12-03)
- **约束**: 验证部署**实际运行**的产物，须 `grep` bundle 内容标记 + 比对 mtime 与提交时间，**别信版本标签**。本仓 web dist 与 native 产物（`out/packages`/`out/bindings`）分别重建，版本标签滞后/不同步（`out/packages` 标 0.1.3 但 web monitor dist 已含 S5 包尾代码）。
- **检查**: `grep -rl "<feature-marker>" out/server/web/**/assets/*.js` + `ls -la` mtime vs `git log -1 --format=%ci <commit>`。本次 monitor dist mtime 17:47 晚于 S5 提交 17:29 且含 `msr_latency_off`/`trailerFrames` → 排除"旧 bundle"假设。
- **来源**: web-stat-latency S8，LAT 全 `—` 排查先疑旧 bundle，grep 部署 dist 实证含 S5 → 转向 secure-context 真因。

## C72: 兄弟 CLI 动词同一概念须一套词汇；生产/消费单位拆分勿泄漏到用户面参数 (2026-12-05)
- **约束**: 同一概念在兄弟 CLI 动词（build/deploy/package）间须用**一套用户面词汇**。内部"生产单位"（build leg：一次构建产出什么）与"消费单位"（package lang：给哪种语言用户）的区分是实现细节，**不得拆成两套 `--only` 取值**让用户记——尤其当两值产出**完全相同产物**时（假区分，零区分度纯税记忆）。本仓 SDK：build/deploy 用 leg（native/python/node/web），package 原用 lang（c/cxx/python/node/web），而 c/cxx 产出同一 native tarball → 用户 `package sdk native` 报 "unexpected argument"。裁决 B（D309）统一为 leg，c/cxx 降一周期弃用别名。
- **检查**: 新增/改动 CLI 参数面时，比对兄弟动词同名 flag 的取值列表是否一致；单源数组（如 `scripts/sdk/legs.sh`，R18）供 dispatch/help/校验同读。`bash mediaservo.sh help sdk` 三动词 `--only` 词汇应同源。
- **来源**: 用户投诉 build/deploy/package 参数割裂"使用体验太差"；D309 统一裁决（复用既有 sdk_leg_for_lang 映射，弃用别名仿 bindings→sdk-field F12 先例）。

## C73: 提交信息英文面 + 正文行 ≤68 字符（commit-lint 72 硬限） (2026-12-08)
- **约束**: 本仓提交面为英文；commit-lint 对**正文每行**有 72 字符硬限（超出即红）。撰写时按 ≤68 留余量（UTF-8/计数差一即被拒，实测 73/74/75/77 三次被拒）。
- **检查**: 提交前 `git log -1 --format=%B | awk '{print length($0)}' | sort -rn | head -1` ≤ 72。
- **来源**: sdk-contract-alignment 交付轮，三条指针/台账提交因正文 73-77 字符被 commit-lint 拒绝后重写。

## C74: 契约/手册禁写死计数、版本、签名——以手写头/workspace/代码为真源 (2026-12-08)
- **约束**: 契约卷与 SDK 手册**不得**写死符号计数、版本号、soname 或签名副本；真源分别是：C 接口=手写头 `bindings/c/*/include/mediaservo/*.h`，版本=根 `Cargo.toml`（`version.workspace = true`），产物链接 ABI=25 号卷。
- **检查**: `grep -nE '\b(28|34)\b' docs/reference/sdk-cxx/client.md` 应为 0；`grep -nE '0\.1\.[0-9]' docs/reference/sdk-cxx/field.md` 应为 0；写"以 … 实测为准"并指出头文件路径。
- **来源**: sdk-contract-alignment T4.6/T4.1——28→34 计数漂移、0.1.1 版本漂移、§7 手抄签名与头文件不符三例。

## C75: ffmpeg 连坐排查纪律——先 readelf 分层，再切依赖边；守卫必须真跑证伪 (2026-12-09)
- **约束**: ①「bin 不该带某动态库」问题一律 `readelf -d` 看 NEEDED 起手（对照 `nm -u` 符号面）——UNED=0 但 NEEDED>0 即 native-lib 广播形态（PIT-303）；②守卫/闸选形态前必须**真跑**一轮：本会话 compile_fail doctest 三轮文本评审全过，真跑即露（链接失败被 rustdoc 记作「编译失败」→ 恒绿假守卫）；③闸必须**双向证伪**（故意改错一个断言看红）才算数。
- **检查**: `bash scripts/gate-ffmpeg-isolation.sh` 全绿 + `bash scripts/gate-no-deck.sh` 全绿（all-gates quick 挂载）；改守卫后必须各跑一次「改错→红→还原→绿」循环。
- **来源**: deploy-ffmpeg-chain 计划轮——compile_fail 假守卫（G1 执行时推翻）+ 三闸双向证伪实践；复审漏抓根因 = 评审只读文本不执行。

## C76: 删 Cargo feature 定义会让 cfg!(feature=...) 触发 unexpected_cfgs——保留空定义 (2026-12-09)
- **约束**: 若代码用 `cfg!(feature = "X")` 探测某 feature，即使该 feature 不再转发任何依赖，也要保留空定义 `X = []`，不要整行删除——删除后 `cfg!(feature="X")` 触发 rustc `unexpected_cfgs` 警告（该 feature 不存在）。空定义下 cfg! 恒 false 但合法。
- **检查**: `cargo build -p <crate> 2>&1 | grep unexpected_cfgs` 应为 0；保留 `X = []` 时探测编译无警告。
- **来源**: deploy-ffmpeg-chain deck 禁用轮 D1——host `backend-ffmpeg` 改空定义 `[]`（不再转发 deck）保住 host-recorder.rs 启动探测合法；恢复 deck 时改回 `["mediaservo-deck/backend-ffmpeg"]`。

## C77: 发布包流程——`package` 不构建、`deploy/package` 都要 `--release`、改 SDK 文档必须重 deploy (2026-12-14)
- **约束**: 三件事是一个整体，缺一步包就是旧的。① `package <target>` **只打包 `out/<tree>/` 里的现有产物**（日志 0 次 cargo），要让新代码/新版本号进包必须先 `deploy <tree> --release --prefix out/<tree>`；② `deploy host` 默认 Debug，与历史发布包同级必须带 `--release`（Release 包无 `debug_info` 段）；**`package` 自己也要带 `--release`**——不带时 `_ms_cpack_stage_app` 传 `CMAKE_BUILD_TYPE=Debug`，AppTree 去 `target/debug` 抓二进制（那里若残留 conda gcc14 产物就是 3.4.30，门禁会拒包，形态是「包名对、来源错」）；`deploy host --release` 还需要 `target/release/libmediaservo_link.so`（FrameBus 工具运行时库，由 `bindings/c/mediaservo-link-c` 产出，goods leg 不编它，需单独 `cargo build -p mediaservo-link-c --release`）；③ SDK 包里的 `docs/` 是用户看到文档的**唯一渠道**——源码 `docs/reference/sdk-cxx/*.md` 改了之后不 `deploy sdk`，用户拿到的还是旧文档（0.1.5 SDK 包的 `link.md` 就是改名前的版本）。
- **检查**: 打包后解包验证 `bin/msrtc-host version` 报的版本 = `Cargo.toml` 版本；`readelf -S <bin> | grep -c debug_info` = 0（Release）；`grep -c video/raw <pkg>/docs/sdk-cxx/link.md` > 0（文档已同步）；`echo $?` 在 `package` 后为 0。
- **来源**: host-abi-glibcxx-ceiling 重打包轮（2026-12-14）：bump 到 0.1.6 后直接 `package host`，包名 0.1.6 但 `version` 报 0.1.5——因为 `out/host/bin` 是 12-09 的产物；同轮 x86_64 重打时**漏了 `package --release`**，staging 抓到 `target/debug` 的 conda gcc14 产物（3.4.30），被 ABI 门禁拒包（门禁证明它是活的），带 `--release` 后通过；SDK 的 link.md 源码已随 12-14 改名提交更新，0.1.5 包里仍是旧版。
- **禁止**: 改版本号后直接 `package`；用 Debug deploy 产物出发布包；改 SDK 文档后不出新 SDK 包就宣布"文档已更新"。

## C78: 计划状态汇报先对账 git，再读计划 (2026-12-15, PIT-313 教训结构化)
「约束」: 任何"计划进度 / 实现状态"类汇报（plan-brief、状态分析、复审开头），在读 `PLAN.md` 之前先跑一条对账命令，把结果与计划头并排给出：
- 对账：`git log --oneline --since=<计划开轮日> -- <计划点名的 crate/目录> | wc -l`
- 判定：提交 >0 且计划写"零改动 / 未开工" → 计划是错源，汇报首行标 `STALE:`，以 git 为准；提交 =0 → 计划可信。
- 落账纪律：每轮实现收口**当场**回写 §0 状态看板与 Phase 表（C45 的"交付记录单源"要求的是记录**真实**，不只是存在）。
- **检查**: brief / 状态汇报里必须能找到对账行（提交数 + 与计划头的对照）；`grep -c "代码零改动" PLAN.md` 与 `git log` 并排出现。

## C79: 多会话并行默认一任务一 worktree；热点单写者；子仓先合后更新父指针 (2026-12-16)

- **约束**: 多会话并行默认一任务/批次 = 一 worktree + 一分支 + 一会话；主工作区（父 `chengxuewen/dev` + 子仓 `main`）只做唯一集成线，一次合一个分支并在合并后重跑门；`.opencode/opencode.json`、两仓 `.agents/memorys/*`、`docs/plans/README.md` 只由集成/收尾会话写，worker 只写分支内 plan/evidence；共享主 `3rdparty/MediaServo/target/`（`CARGO_TARGET_DIR`）或只在集成车道重构建；Docker/SFU/weaknet/浏览器单运行时车道；子仓任务分支串行合入子仓 `main` 后再把父仓指针指向合并后提交，禁止把旧 worktree 的 gitlink 直接合回覆盖（N39）。
- **检查**: `grep -n "Multi-session parallel work" .agents/skills/branch-isolation-and-closeout/SKILL.md`；`grep -n '"worktree"' ../.opencode/opencode.json`（父仓根配置）；合并后 `git -C 3rdparty/MediaServo merge-base --is-ancestor <task-commit> HEAD`；记忆变更后跑 `scripts/agents/check_memory_index.py` + `scripts/agents/check_numbering.py` + `agents sync/check`。
- **来源**: 2026-12-16 用户裁决 A（D313）；既有事故 PIT-246（并行会话 git 礼仪）、PIT-248（裸提交卷入他会话 staged）、PIT-98（仓级操作冲掉子代理）、PIT-318（Git 2.25.1 子模块 worktree 两坑）。

## C80: 零分配/零拷贝结论必须由生产路径计数器 + 稳态复用测试支撑 (2026-12-16)
- **约束**: 声称“每帧分配归零/零拷贝”时，不能只靠存在一个 pool 类或池单测；转换/发布生产路径必须实际使用池槽/借用路径，并有分配计数（池空分配次数）与稳态循环断言（warm-up 后计数不增长、槽位指针复用）；写次数用计数器夹具记录，不凭估算。
- **检查**: `cargo test -p mediaservo-media conversion_into_pool_reuses_slot_with_zero_new_allocs`；`cargo test -p mediaservo-link --test framebus publish_write_passes_match_frame_shape`；代码核对 `crates/mediaservo-media/src/pipeline/capture/v4l2.rs` 的 `read_frame` 调 `frame_pool.acquire` + `convert_to_compact_i420_into`，生产路径无输出 `Vec` 分配。
- **来源**: camera-chain CC38（2026-12-16）：`FramePool` 已有单测却未接入 V4L2 转换，路径仍每帧 `vec!` 分配；接入后加 `alloc_count` 与 write-pass 夹具。

## C81: server 诊断产物统一放 run/diag 与 run/diag-capture (2026-12-17)
- **约束**: server diag 切片/bundle 默认 `out_dir` 为 `run/diag`；加密抓包目录为 `run/diag-capture`（唯一实现 `mediaservo-diag::paths::capture_dir`）；`init` 创建两目录 0700；容器 compose 挂 `diag:.../run/diag` 与 `diag-capture:.../run/diag-capture` 两个卷（共 5 卷）；旧 `var/diag`/`var/diag-capture` 不再使用。
- **检查**: `grep -rn "var/diag" crates config scripts docs docker docker-compose.yml` 应为空；`grep -n "out_dir" crates/mediaservo-server/src/lifecycle/templates.rs` 为 `run/diag`；`cargo test -p mediaservo-server --bin mediaservo-server init_generates`；`docker-compose.yml` 含 `diag-capture:` 卷。
- **来源**: 2026-12-17 diag 路径迁移（用户裁决 C：全量迁移）；docs/modules/34-site-deployment.md、35-container-ops-manual.md 已同步。

## C82: 进程名册计数断言必须由 expected_process_names/显式名单派生，不写死固定数量 (2026-12-17)
- **约束**: 集成测试断言 oxmgr 进程数量时，不写死历史数字（如 `6`）；必须从 `translate::expected_process_names(cfg)` 或显式含 `host-diag` 的名单派生/对比，roster 默认变化（host-diag 默认启用）时同步更新。
- **检查**: `grep -rnE 'procs\\.len\\(\\), [0-9]+|expected [0-9]+ processes' crates/mediaservo-host/tests/`；`cargo test -p mediaservo-host --test config_push_e2e --test crash_recovery` 的进程数断言与 `translate::expected_process_names(CFG_V0)` 一致（含 host-diag 为 7）。
- **来源**: 2026-12-17 host-config-unification 收口：`config_push_e2e.rs:435` 与 `crash_recovery.rs:242` 仍写死 6（5 fixed + capturer），实际因 host-diag 默认启用为 7；本轮只把期望修正为 7 并注明组成，后续改 roster 应直接派生名单。

## C83: 恢复/解析器资源上限必须单条、条数、聚合字节三层同时有界 (2026-12-17)
- **约束**: 读取损坏/外来 `.tmp`、metadata/attachment 等流式容器时，不能只设单 record 长度上限与条数上限；必须同时限制聚合字节数（本仓 `RECOVERY_MAX_METADATA_BYTES` / `RECOVERY_MAX_ATTACHMENT_BYTES` 各 16MiB），超限标记 lossy 并停止收集，禁止继续累加到无界内存。
- **检查**: `grep -n 'RECOVERY_MAX_.*_BYTES\|RECOVERY_MAX_METADATA_RECORDS' crates/mediaservo-diag/src/recovery.rs`；`cargo test -p mediaservo-diag --lib recovery::tests::metadata_aggregate_bytes_cap_stops_scan_with_lossy`。
- **来源**: 2026-12-17 代码评审 R2（256 条×16MiB 理论可累积约 4GiB）；同轮 R3/R4 统一文件范围（见 C84）。

## C84: 诊断临时文件生命周期统一 owned 普通文件范围：恢复/隔离/残留检查/派生临时清理共用 is_owned_regular_file (2026-12-17)
- **约束**: 启动恢复、quarantine 搬运、stop 残留计数、恢复派生 `.mcap.recovering.tmp` 清理全部只接受当前 euid 拥有、非 symlink 的普通文件；symlink/foreign 既不被删除也不参与 stop 失败判定；残留 `*.mcap.recovering.tmp` 在启动恢复前清理（源 `.mcap.tmp` 保留重试）。
- **检查**: `grep -n 'is_owned_regular_file' crates/mediaservo-diag/src/recovery.rs`（stale_slice_temp_count 与 recover_stale_slice_temps 均引用）；`cargo test -p mediaservo-diag --lib recovery::tests::stale_count_uses_owned_regular_scope recovery::tests::stale_recovering_temp_cleaned_but_symlink_untouched`。
- **来源**: 2026-12-17 代码评审 R3/R4；避免 symlink 导致 host stop 永久非零与恢复半成品堆积。

## C85: MCP server 依赖/钉版/登记/probe/宿主面单源：独立 pixi env + registry 完整条目 + mcp_cli 在 env 内跑 probe + 同步两仓 + selftest 按 targets.json 断言 (2026-12-17)
- **约束**: 新增 MCP server 必须走独立 `[feature.<name>]` env（`[feature.<name>.pypi-dependencies]` 钉死版本、`[environments]` 显式列出、`[feature.<name>.tasks]` 声明 task；不得依赖宿主系统 python）；`scripts/agents/mcp-servers.json` 条目必须含 `kind`/`pixi_env`/`task`/钉版 `version`/`probe`；`mcp_cli.py` 只按 `probe` 在声明 pixi_env 的 PATH 内执行版本探测，不再写死 `serena`；`index/sync` 只对显式 `serena_index: true` 的条目跑 LSP 索引；`.agents/mcp.json` 为源，同步必须覆盖两仓所有 targets.json 声明的 `mcp` surface；`mcp_selftest_mcap` 必须按 `.agents/targets.json` 枚举全部 `mcp` surface 自动断言。
- **检查**: `grep -n 'feature.mcap.pypi-dependencies\|mcp == 2.3.0\|mcap == 1.7.0\|lz4 == 4.4.5\|zstandard == 0.26.0' pixi.toml`；`python3 scripts/agents/gate_mcp.py`；`python3 scripts/agents/mcp_cli.py status` 显示 `local-mcap` 版本而非 `missing`；`python3 scripts/agents/cli.py sync` + `./msrtc.sh agents sync` 后 `pixi run -e mcap mcp-selftest-mcap` 含宿主面断言通过。
- **来源**: 2026-12-17 diag-mcap-mcp M3/R1/O-10；mcp_cli 曾写死 `serena_bin`，新 pixi server 登记后 `status/index/sync` 全部误报或失败。

## C86: 诊断指标 topic 按域/阶段稳定分层：/diag/media/stream 推流、/diag/media/source 出图/源；实体 id 留 payload；deck 后续沿用 (2026-12-17)
- **约束**: 非日志指标不按进程/stream/source id/pid 拆 topic；`/diag/media/stream` 写 streamer `MediaSample`（`telemetry/stream/<id>`），`/diag/media/source` 写 source 状态（`telemetry/video/<source>` CameraStatus + `source`/`ts_wall`）；Foxglove 出图用 Plot FoxQL filter（如 `/diag/media/stream{stream=="cam0"}.fps`）或同 topic 内 label/value 动态序列；后续 deck 指标 topic 同样按域/阶段拆分子 topic（不按源/实体 id 拆）。
- **检查**: `grep -n 'MEDIA_STREAM\|MEDIA_SOURCE\|source_sample_payload' crates/mediaservo-diag/src/channels.rs crates/mediaservo-diag/src/sampler.rs`；`cargo test -p mediaservo-diag --lib source_video_status_maps_to_media_source_payload`；重启 host 后新日志片 channels 含 `/diag/media/stream`、`/diag/media/source` 且无旧 `/diag/media`。
- **来源**: 2026-12-17 用户裁决（media 专项 + deck 后续同规则）；Foxglove Plot docs + Prometheus/OTel 主流 label 模型。

## C87: diag 可读数值用纯数值派生字段（单位进字段名），raw 基础单位不变，禁止字符串 (2026-12-17)
- **约束**: raw 字段（`*_bytes`/`bps`/`freq_hz`/percent）保持基础单位与数值语义不变；可读数值只允许新增**数值**派生字段，单位写进字段名：IEC 1024 `_gib`/`_mib`、SI 1000 `bps_mbps`/`freq_mhz`、一位小数 `cpu_percent_1dp`/`fps_1dp`；禁止 `*_human`/字符串字段（会破坏 Foxglove Plot/FoxQL/本地分析）；换算/取整统一走 `mediaservo-diag::units`，后续 deck 同规则。
- **检查**: `grep -n 'bytes_to_gib\|bytes_to_mib\|bps_to_mbps\|hz_to_mhz' crates/mediaservo-diag/src/units.rs`；`cargo test -p mediaservo-diag --lib units::tests sampler::tests`；实测 `/diag/system` 含 `mem_used_gib`/`cpu_percent_1dp`（number），`/diag/media/stream` 含 `bps_mbps`/`bytes_sent_mib`/`fps_1dp`（number）。
- **来源**: 2026-12-17 用户裁决 A（纯数值版）+ Foxglove Raw Messages/Plot、Grafana Unit、Prometheus base-unit 对照。

## C88: 守护进程运行时日志统一走 tracing/common init；parse→init→config 顺序；裸打印仅 CLI/usage/panic/FFI 例外并用 crate 级 clippy deny (2026-12-18)
- **约束**: 活跃 daemon bin 的运行时日志一律 `tracing::info!/warn!/error!`（R4 级别语义），由 `mediaservo_common::logging::init` 初始化（host 角色经 `mediaservo_host::init_logging(role)`）；`host-diag`/`server_diag` 固定入口顺序 `parse_args → logging::init → load_struct_config/recovery/runtime`；`println!/eprintln!` 只允许在 CLI parse/usage/help/fail_exit、panic hook、FFI/第三方原始输出和明确登记的 CLI/weaknet 面（`docs/reference/logging.md`）。活跃 daemon bin crate 根加 `#![deny(clippy::print_stdout, clippy::print_stderr)]`，例外函数用窄 `#[allow]`；纯文本 `kind=text, level=0` 仅作兜底。
- **检查**: `bash scripts/check-daemon-logging.selftest.sh`（红绿双向）；`cargo test -p mediaservo-host --test logging_contract`；`grep -rn 'println!\|eprintln!'` 审计 touched bins（只应命中 allow 函数）；`python3 scripts/agents/check_docs_links.py` 确认 `docs/reference/logging.md` 已登记。
- **来源**: 2026-12-18 unified-logging 实施（Phase 1–4）；用户采纳 R1–R8 方向裁决 + 2026-12-18 专家团/复审裁决。

## C89: Foxglove live bridge 默认关闭、仅数字回环 IPv4/IPv6、同 Context 8 通道、跟随 mcap slice window、bind 失败 fail-open (2026-12-18)
- **约束**: `diag.foxglove_bridge` 静态配置默认 `enabled: false`；`bind_host` 只接受数字 IPv4/IPv6 回环地址（`127.0.0.1`/`::1`），拒绝 `localhost`/hostname/非回环；`host validate/apply` 硬拒绝非法配置，直接启动 `host-diag` 保留录制并标 `foxglove_bridge=failed: invalid config`，bind/start 失败 fail-open 且 ERROR 可见。bridge 持一个 `Arc<Context>` 供 `ctx.websocket_server()` 与 8 个 `RawChannel` 共用；`/diag/log` 用官方 `foxglove.Log`，其余 7 个 topic 用显式 `mediaservo.diag.*` JSON Schema（`additionalProperties:true`）；v1 发布节奏跟随 mcap slice window，窗口间隙不保证发布（O-9 另议）。
- **检查**: `cargo test -p mediaservo-host --bin host-diag`（含 8 通道 advertise/schema/时间戳/慢客户端 backlog 单测）；`cargo test -p mediaservo-host --test foxglove_config --test foxglove_bridge_security`；`bash scripts/e2e-foxglove-bridge.sh`（clean-bus）；`grep -n 'foxglove_bridge=' host-diag 启动日志确认 disabled/ws:// 状态。
- **来源**: 2026-12-18 unified-logging Phase 5 + 2026-12-18 评审裁决（Context A、回环 B、失败双路径 B、slice window A、T5.0 spike A）。


## C90: Foxglove 受信网络直连：默认关闭/默认 loopback，允许显式数字 IPv4/IPv6（含 LAN IP）；无 token/TLS 仅受信网络/防火墙内开启 (2026-12-18)
- **约束**: `diag.foxglove_bridge` 仍默认 `enabled=false` 且默认 `bind_host=127.0.0.1`；为支持其他主机 Foxglove Studio 直连，允许显式配置任意数字 IPv4/IPv6（如 `10.144.0.15`、`0.0.0.0`、`::`），仍拒绝 hostname（`localhost`/域名）和非法 port；v1 无 token/鉴权/TLS，文档与模板必须注明只在受信网络/防火墙内开启（不受信网络走 SSH 隧道）；`host validate/apply` 与直接 `host-diag` 对非法配置保持硬拒绝/保留录制并标 `failed: invalid config`，类型错误也需标 failed 而非 disabled。
- **检查**: `cargo test -p mediaservo-diag --lib config`（含 `foxglove_bridge_defaults_disabled_and_validates_numeric_bind`）；`cargo test -p mediaservo-host --bin host-diag --test foxglove_config`（`10.144.0.15` 接受、hostname/port0 拒绝、类型错误检测）；`bash scripts/e2e-foxglove-bridge.sh`；`grep -n 'foxglove_bridge=' host-diag 日志确认 `ws://10.144.0.15:8765` 或 `disabled/failed`。
- **来源**: 2026-12-18 用户更新裁决 §2.5 U1（受信网络直连，无 token/鉴权；覆盖旧 loopback-only 限制）。

## C91: 随包预编译 ELF 只能携带包内相对 RUNPATH（$ORIGIN/../lib），禁止构建机绝对路径进入发布包 (2026-12-23)
- **约束**: host/SDK 包内所有 ELF 的 RPATH/RUNPATH 不得包含绝对路径、`target/debug|release`、`.pixi` 或构建机 home；三个随包 FrameBus 工具（`*-framebus-stats|top|viewer`）必须固定为 `$ORIGIN/../lib`，并由包内 `lib/libmediaservo_link.so.0` 解析成功。构建树内工具仍保留构建 RPATH 供开发运行，规范化只发生在 install/package 阶段（`cmake/install-fix-framebus-rpath.cmake`）。
- **检查**: `bash scripts/gate-package-rpath.sh --self-test`；打包后 `bash scripts/gate-package-rpath.sh out/packages/msrtc-{host,sdk,sdk-native}-<ver>-linux-arm64.tar.gz`；full gate `bash scripts/e2e-package.sh` 内含同一检查；`readelf -d <tool> | grep RUNPATH` 只应显示 `[$ORIGIN/../lib]`。
- **来源**: 2026-12-23 msrtv55 解压 rc.2 报错分析（PIT-347）；`scripts/gate-package-rpath.sh` + `e2e-package.sh` 回归门禁。
