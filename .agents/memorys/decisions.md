# MediaServo 架构决策记录

> **说明**: 本文件包含活跃决策（D196+）。历史决策（D1-D190）已归档后于 2026-09-03 按裁决移出工作区；恢复命令 `git cat-file -p 16ce9bb1664d`（blob 永久留存于 git 对象库）。
> 决策格式: `## D{N}: 标题` — 决策 + 日期 + 原因 + 影响
<!-- BEGIN:memory-index (generated; row count must equal the section count) -->
| ID | Section |
|---|---|
| D196 | Admin Dashboard Architecture |
| D197 | D87 Scope Limitation — Client GUI Only |
| D198 | SFU Video Playback — Server-Offer Architecture |
| D199 | OpenCode Instructions 精简化 |
| D200 | OMO Agent 模型分配优化 |
| D201 | Pre-commit Hook — Rust 质量门禁 |
| D202 | Global Provider Config — lite 上下文修复 + Reasoning 启用 |
| D203 | Agent 模型层级最终确认 |
| D204 | ecosystem-scan 技能体系 |
| D205 | skill-router 技能创建 |
| D206 | Docker 构建国内镜像加速 (A 方案) |
| D207 | 预构建 dev 镜像推送 ghcr.io (B 方案) |
| D208 | 构建优化策略实施 (2026-08-03) |
| D209 | 项目重命名 OMSPBase → AUDEMSP (2026-08-03) |
| D210 | 帧时间戳锚定单调真实时钟 (2026-08-05) |
| D211 | 帧率必须匹配 libwebrtc 编码器配置 — 帧循环绝对时间轴 (2026-08-05) |
| D212 | docs/reference Diátaxis 重组 + 计划体系清理 (2026-08-06) |
| D213 | Agent 上下文爆炸治理 — instructions 瘦身 + 模型容量 + .agents 精简 (2026-08-06) |
| D214 | audemsp-webrtc 补全 W3C API 面 + Host SFU 标准协商 (2026-08-06) |
| D215 | client P2P 迁移到通用 W3C API — 修复 feature 不匹配 (2026-08-06) |
| D216 | SFU E2E 统一 Docker + C21 架构回归 (2026-08-07) |
| D217 | setCodecPreferences 实现与 answerer 无效性实证 (2026-08-11) |
| D218 | 编码器软/硬后端 + codec 双轨配置 (2026-08-11) |
| D219 | Web 端视频流编码状态展示（ToDesk 式诊断） (2026-08-11) |
| D220 | Jetson(linux-aarch64) 构建统一用 JetPack 系统工具链 (2026-08-12) |
| D221 | AUDEMSP → MediaServo 独立平台重命名 (2026-08-13) |
| D222 | 四 SDK 主架构 — link/field/client/deck (2026-08-13) |
| D223 | field 采集归属 — 纯会话面 + deck[source] 静态依赖 (2026-08-13) |
| D224 | deck 双形态 — rlib 独立 + cdylib 插件 (2026-08-13) |
| D225 | 本地录制双编码架构（Phase 2 落地）(2026-08-13) |
| D226 | 控制面通道 — server relay 优先, DC 为 Phase 2 增强 (2026-08-13) |
| D227 | 绑定体系 — c/cxx crate + py 双后端两步走 (2026-08-13) |
| D228 | 项目目录布局 — crates/ + bindings/ 分区 (2026-08-13) |
| D229 | deck 与 codec 的关系 — 依赖不合并 (2026-08-13) |
| D230 | field 组合 SDK 定位（修订 D223「纯会话面」表述）(2026-08-13) |
| D231 | field→deck 静态直连默认, dlopen 后移（修订 D224）(2026-08-13) |
| D232 | client 消费端定位（修订 D222 client 定义）(2026-08-13) |
| D233 | SDK API 形态 — 单层会话型（选项 B）(2026-08-14) |
| D234 | SDK API 调用约定（事件/ID/错误/选项/帧）(2026-08-14) |
| D235 | link IPC 注册中心 — 去中心化 SHM + attach 即注册（B+C 融合）(2026-08-14) |
| D236 | link IPC ROS 集成 — 帧路径 ROS 节点直连 FrameBus（选项 1）(2026-08-14) |
| D237 | link IPC 权限载体 — 静态 ACL（role 预置 + 节点覆盖）(2026-08-14) |
| D238 | link IPC 令牌机制 — 能力令牌（ACL 签进 JWT）(2026-08-14) |
| D239 | link IPC 派生 topic 治理 — 自由创建 + ACL 兜底 (2026-08-14) |
| D240 | SDK 库交付形态 — 单动态库（.so/cdylib）为主 (2026-08-14) |
| D241 | SDK .so 版本与 C ABI 稳定策略 (2026-08-14) |
| D242 | link IPC 传输底座 — iceoryx2 + FrameBus 薄层 (2026-08-14) |
| D243 | link 帧元数据 — 定长 LE + format/version，FlatBuffers 推迟 (2026-08-14) |
| D244 | SignalClient 连接面 — connect(url, psk, room_id, role) + broadcast events (2026-08-14) |
| D245 | deck Recorder — FFmpeg 直依赖 + copy_parameters_from_context + µs time_base (2026-08-17) |
| D246 | reasoning_content 处理 — supportsReasoning 标注 + 分层推理控制 (2026-08-17) |
| D247 | C ABI 符号前缀 — ms_ 改为 mediaservo_ 全名 (2026-08-18) |
| D248 | C 头文件策略 — 手工维护 + nm 漂移门禁，cbindgen 押后 (2026-08-18) |
| D249 | Node 绑定路线 — napi-rs 直绑 Rust（livekit 同构），非 FFI (2026-08-18) |
| D250 | C++ 绑定完全迁移 tl::expected — C++11 硬约束裁决 (2026-08-18) |
| D251 | G3 舱端分级授权 — 账号 JWT 复用 + 急停经信令强审计 (2026-08-19) |
| D252 | 应用层品牌化机制（Brand）+ 固化边界（2026-08-21） |
| D253 | oxmgr 同目录发现接线 — 安装即用，免 export PATH (2026-08-21) |
| D254 | Server 构建双轨化（原生主 + Docker 兜底）(2026-08-26) |
| D255 | C13 双轨化——原生主路径 + Docker 发布/CI 兜底 (2026-08-26) |
| D256 | 默认 native 命令模式（不带模式=原生）(2026-08-27) |
| D257 | install→deploy 重构（无状态 build vs 有状态 deploy 分离）(2026-08-27) |
| D258 | server 默认配置路径改为 bin/../etc/server.yaml（相对二进形）(2026-08-27) |
| D259 | accounts/devices.docker.yaml 重命名去掉 docker 后缀 (2026-08-27) |
| D260 | streams 编码参数配置面补齐 — encoder_backend/bitrate_kbps/keyframe_interval (2026-08-27) |
| D261 | host 接管品牌兼容 + 定位失败中止 (2026-08-27) |
| D262 | frontend-process-split — 前端进程分离 + feature 翻转 + oxmgr 同构管理 (2026-08-31) |
| D263 | （占位）原条目从未写入、无代码引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H1） |
| D264 | （占位）原条目从未写入、无代码引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H1） |
| D265 | （占位）原条目从未写入、无代码引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H1） |
| D266 | 部署永不触发构建——部署是纯产物装配阶段，缺产物即前置失败并显式报错；装配走 BLOCKER-1 双源有序查找（target/ 新构建优先于已迁移树品牌产物）；host 实例归 oxmgr 接管，CLI host 包装命 |
| D267 | （占位）原条目从未写入、无代码引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H1） |
| D268 | （占位）frontend-split-deploy.md:3 将其列为 D262/D266 相关决策，但原条目从未写入、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H1） |
| D269 | 品牌化统一收口——裸机物理二进制名 = 品牌名（2026-09-01，branding-completion） |
| D270 | Web 端 SDK 化三阶段路线（Phase 2 正式化，2026-09-01） |
| D271 | package tar 版本顶层目录契约 (2026-09-02) |
| D272 | producer 生命周期流粒度清理 = 网关 DownstreamGone 事件（2026-09-03, F1） |
| D273 | web play 三态契约 + 无限韧性（2026-09-03, W1-W5） |
| D274 | 弱网 QoS = stream_mode 三档 preset + min 地板双轴模型 (2026-09-04) |
| D275 | 房间生命周期两判据化（PIT-183 根修，router-destroy-guard）(2026-09-04) |
| D276 | sfu/stats 观测面契约——列表模式 + ICE tuple 活性谓词（weaknet-harness T1/T2）(2026-09-07) |
| D277 | weaknet-agent 形态决议——双端面单二进制 / 零 bash / 腿定义表 / 安全栈 / watchdog 协议（2026-09-08） |
| D278 | weaknet server 集成形态——装配/并管/入口三合一（2026-09-09, weaknet-server-integration） |
| D279 | CHANGES.md 自动生成随发布包——方案 B（2026-09-10） |
| D280 | CHANGELOG.md 维护式人读日志（用户裁决，改判 D279 机械提取） |
| D281 | （占位）原条目从未写入——status.md:830 曾引用本号；编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| D282 | host 流配置三层合并 + smooth fps 联动地板 + h264 默认根治（2026-09-10, host-stream-defaults） |
| D283 | 设备公钥指纹准入——secret 分发退役（2026-09-11, device-enroll） |
| D284 | 执行序重排——cxx SDK+遥控链前置（2026-09-14, client-dual-form F10） |
| D285 | CHANGELOG 目标标记 + 发布机械切片（2026-09-14, F11, D280 增量非替代） |
| D286 | SDK 交付成对——sdk-field / sdk-client（2026-09-14, F12） |
| D287 | C4 修订——host/client 对称模型扩展至 SDK 语义（2026-09-11, F7 连带） |
| D288 | e-stop 签名 R-B HMAC 中间态（2026-09-15 执行账, S4/a4+T3.5；D289 顺延） |
| D289 | （占位）原条目顺延未写（本文件 859 行有解释）——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| D291 | 免账号客户端凭证 = API-key 换短 JWT + 设备公钥链分层（accountless-client-auth，2026-09-28） |
| D292 | wire-compat-governance — four-plane compatibility governance (2026-10-14, user-ratified; codified as C50) |
| D293 | SDK artifact ABI compatibility baseline (doc 25; 2026-10-15, rulings #1-#11 user-ratified) |
| D294 | ABI recipe + decode-sink contract shipped in-tree (2026-10-15, consumer-side session; commits 721f47c..9c6745a |
| D295 | signaling room 缺省链改判——init 固化主机名（2026-10-19，用户裁 C 方案） |
| D296 | startup 动词族纯登记语义（2026-10-19，用户逐项亲裁 R1-R3；Momus [OKAY]） |
| D290 | Book 站点 —— English-only + VE 一致的 Python 构建 + H6 (2026-10-30, U1=C / U2=A / U3=B / U4=A) |
| D297 | VE 对标差距 —— 8 项逐条裁决 (2026-10-30, 用户逐项 A/B) |
| D298 | 平台态 auth 契约改判——废 D57 gRPC，立 provider-agnostic OIDC 契约（2026-11-23，用户逐项亲裁 1–6） |
| D299 | 多风格范围定为 8 包（参考 7 + 自研 mediaservo），默认/权威=mediaservo（2026-11-26，用户逐项亲裁 D58/D77/K1–K3） |
| D300 | 设备页 Fleet lens 退役，改 kind/status/health 筛选条（2026-11-26，D80=A） |
| D301 | 原型验证策略改为分层触发（定向单跑 + 收口全量）（2026-11-26，用户裁） |
| D302 | C49 双语面政策——门只管该管的面 (2026-11-27, user-adjudicated one by one, adjudication-walkthrough) |
| D303 | 版本统一列车 + 契约平面独立 + 产物身份派生 (2026-12-02, Q1–Q8 + 面板 P1–P11) |
| D304 | SDK 错误通道线程局部 + 回调注册返回错误码 (2026-12-02, 用户逐项裁定 1–6) |
| D305 | 模型分层退役，agent 统一到网关现存 id (2026-12-03) |
| D306 | 生成物一律不入库；生成器负责产出、门负责口径 (2026-12-03) |
| D307 | 审计后续四项裁决（编译门调用方式、book 边界、脚本可执行位、状态归档） (2026-12-03) |
| D308 | 播放延迟权威源 = LKTS 包尾；abs-capture-time/rVFC 经 SFU 不可信 (2026-12-03) |
| D309 | SDK CLI --only 词汇统一为 leg；c/cxx 降一周期弃用别名 (2026-12-05, 用户裁决 B) |
| D310 | package 产出机制统一裁决（七项：image 分家+带 arch 包、sdk 看齐 cmake、brand env 优先、bindings 独立真实树退窗口、不版本化） (2026-12-05 裁决；2026-12-07 修订 A) |
| D311 | ffmpeg 边收窄到 host-recorder 单 bin；field 断 deck（D230 supersede） (2026-12-09, 用户逐项裁决 19 项) |
| D312 | FrameBus topic 命名空间统一为 `video/<阶段>/<id>`；错误面就地加厚 + C 码修正 (2026-12-10~14, 用户逐项裁决 14 项) |
| D313 | 多会话/多分支并行开发治理——一任务一 worktree + 单集成车道 (2026-12-16, 用户裁决 A) |
| D314 | repo-audit Full #6 六项裁决落地口径 (2026-12-16, user-adjudicated one by one) |
| D315 | `--no-web` 保留 diag 运行 + 启动失败检测按 expected 集合 (2026-12-17, user-adjudicated one by one) |
<!-- END:memory-index -->

## D196: Admin Dashboard Architecture

**Decision**: React+TypeScript admin SPA embedded in server binary (rust-embed + build.rs). Phase 1 targets Remote Control scenario (DeviceStream). Room model refactored to per-stream rooms with N consumers. Zustand for frontend state. Admin JWT separate from signaling JWT.
**Date**: 2026-07-24
**Reason**: 
- Operators need visual monitoring of media streams (91 commits, zero visibility)
- Remote Control is the immediate use case (vehicles pushing camera streams)
- Per-stream room model simplifies relay routing
- Unified AdminEvent enum serves both audit logging and WS push
- build.rs auto-resolves dist/ path for rust-embed
**Supersedes**: D136/D142 (consolidated MVP admin plan — larger scope, different architecture)

## D197: D87 Scope Limitation — Client GUI Only

**Decision**: D87 (React + Ant Design for Server management panel) applies only to audemsp-client GUI. AUDEMSP Server admin dashboard uses CSS Modules for zero-dependency lightweight panel.
**Date**: 2026-07-24
**Reason**:
- D87's rationale (share components with AUDEBase Admin UI) is irrelevant for embedded server admin
- Admin dashboard is a monitoring tool, not a user-facing application
- CSS Modules = zero runtime, smaller bundle, no framework lock-in
- Ponytail principle: don't add Ant Design for a few cards and a table
**Limits**: D87 remains in effect for audemsp-client (Tauri desktop app) and any AUDEBase-shared UI
## D198: SFU Video Playback — Server-Offer Architecture

**决策**: 浏览器视频播放使用 mediasoup 的 Server-Offer 模式（SFU 创建 transport offer，客户端创建 answer）。Host 通过 SFU Produce 推流（非 P2P WebRTC）。
**日期**: 2026-07-27
**修订**: 2026-07-29（transport connect 已实现）
**状态**: ✅ 实现完成
- `connect_transport()` 已实现 (sfu.rs:331-371)
- signaling.rs + admin.rs handler 已调用实际连接
- 浏览器 sfu-client.ts consume 消息补充 rtp_capabilities


## D199: OpenCode Instructions 精简化

**决策**: 将 instructions 数组从 23 个文件精简为 19 个（D199 后续新增 docker/platform/lesson-memory），移除中英文重复（zh/）、无关语言规则（TS/CPP）、参考文档（agent-guide/model-tiers）。
**日期**: 2026-07-28
**修订**: 2026-07-29（数量从 17→19，新增 docker.md/platform.md/lesson-memory.md）
**原因**:
**日期**: 2026-07-28
**原因**:
- zh/ 10 个文件是 common/ 的完整中文翻译，约占 1,950 tokens — 纯冗余
- TypeScript/CPP coding-style 对 Rust 项目无关 — 约 1,200+800 tokens 浪费
- agent-guide.md 和 agent-model-tiers.md 是工具参考文档，非每轮必需 — 约 1,900 tokens
- constraints.md 和 edit-safety.md 已存在但未加载 — 比 agent-guide 更重要
- Rust 专属规则（coding-style + hooks）未在 instructions 中
- 3 个小的 memorys 文件（status/conventions/pitfalls）加入 instructions
**效果**: ~11,700 → ~8,500 tokens（节省 27%，且加载了更相关的规则）

## D200: OMO Agent 模型分配优化

**决策**: metis 保持 fast；momus 从 fast 升级到 premium；prometheus 从 premium 升级到 premium-max；explore 温度从 0.0 调整到 0.1。
**日期**: 2026-07-28
**修订**: 2026-07-29（参考 AUDEMSP+AUDEBase 联合评估）
**原因**:
- metis（度量/数据分析）本质是 pattern matching，复杂度低，调用频率高 → fast 足够
- momus（计划批评家）是质量门禁，对抗性审查需要深度推理 → premium
- prometheus（计划生成）是最高杠杆 agent，计划错误 = 下游全部返工 → premium-max
- 温度：metis 0.1，momus 0.3（创造性批评），explore 0.1
- oracle 保持 premium-max（最复杂架构决策）
**新增**: teams.dev 预定义（implementer + test-writer + reviewer），staleTimeoutMs 300000→600000

## D201: Pre-commit Hook — Rust 质量门禁

**决策**: 创建 `.git/hooks/pre-commit`，对暂存 `.rs` 文件运行 `cargo fmt --check` + `cargo clippy -- -D warnings`。
**日期**: 2026-07-28
**原因**:
- 规则会被遗忘，hook 不会。pre-commit 是最后一道防线
- `grep` 无匹配时用 `{ grep ... || true; }` 包装，避免 `set -euo pipefail` 下误中断
- 仅 .rs 文件暂存时触发，不阻塞非 Rust 提交

## D202: Global Provider Config — lite 上下文修复 + Reasoning 启用

**决策**:
1. lite 模型的 context limit 从 40,960 修正为 131,072
2. deepseek-v4-pro 和 deepseek-v4-flash 的 supportsReasoning 设为 true
**日期**: 2026-07-28
**原因**:
- lite 路由到 Qwen3-32B，实际支持 128K+ context，40,960 是配置错误（参考 lite-1 Qwen3-8B 也有 131K）
- DeepSeek V4 系列支持 reasoning API，设为 true 使 opencode 可使用 reasoning 特性
- Fallback 上下文窗口经别名映射验证全部正确：premium-max-1(256K)=Kimi K2.6, premium-2(205K)=GLM-5.1, fast-1(131K)=Qwen3.6 Flash 等
- apiKey 硬编码未修改（用户选择保持现状为内网环境）

**Phase**: Config

## D203: Agent 模型层级最终确认

**决策**: prometheus 从 premium 升级到 premium-max；metis 保持 fast（非 premium）。
**日期**: 2026-07-29
**原因**:
- prometheus（计划生成）是最高杠杆 agent — 计划错误 = 下游全部返工
- metis（度量分析）本质是 pattern matching，复杂度低，调用频率高 → fast 足够
- 参考 AUDEMSP+AUDEBase 联合评估：oracle + prometheus 为 premium-max 双高杠杆
**影响**: oh-my-openagent.jsonc 已更新，agent-model-tiers.md 已同步

**Phase**: System

## D204: ecosystem-scan 技能体系

**决策**: 创建 ecosystem-scan 技能（双层 Quick/Full + 社区对比 + 安全门禁），同时创建 doc-audit AUDEMSP 适配版。
**日期**: 2026-07-29
**原因**:
- .agents/ 体系需要定期审计和外部对标
- 社区先例：autoskills、agent-skill-discovery、skill-update-team、agent-self-audit
- doc-audit 从 AUDESYS 直搬未适配，需改写
**影响**: 21 个技能，ecosystem-scan + doc-audit + 9 个从社区移植的技能

**Phase**: System

## D205: skill-router 技能创建

**决策**: 创建 skill-router 技能，用于意图模糊时自动分析并推荐最佳技能组合。
**日期**: 2026-07-29
**原因**:
- 21 个技能导致用户不知道何时用哪个
- context-engineering 路由表处理关键词匹配，skill-router 处理模糊意图
- 与 context-engineering 互补：规则文件处理明确场景，技能处理模糊意图
**影响**: 22 个技能，AGENTS.md 目录表已更新

## D206: Docker 构建国内镜像加速 (A 方案)

**决策**: Dockerfile 使用国内镜像源加速构建（apt 清华源 + rustup 清华镜像 + cargo sparse 清华镜像）。
**日期**: 2026-07-31
**原因**:
- 国内网络下 Ubuntu apt/rustup/crates.io 直连慢或不可达（PIT-31/PIT-33 教训）
- mediasoup-sys flatbuffers wrapdb 不可达 → 统一走 Docker 构建（C13）
- 镜像加速只解决网络瓶颈（2-5min），mediasoup C++ 编译（15-30min）为硬瓶颈
**影响**: Dockerfile base 阶段 3 处加速点。后续 B 方案（预构建 dev 镜像）将进一步缩短到 <5min。
> **修订 (D208)**: cargo 镜像由清华 tuna 改为 rsproxy（tuna 只镜像 index，.crate 二进制 404 实测）；apt/rustup 清华源保留。

## D207: 预构建 dev 镜像推送 ghcr.io (B 方案)

**决策**: 构建一次含全部编译依赖的 dev 镜像，推送 `ghcr.io/{org}/audemsp-server-dev:latest`，后续 Dockerfile FROM 直接拉取。
**日期**: 2026-07-31
**原因**:
- mediasoup C++ Worker 编译 15-30min 无法在每次构建时重复（OpenVidu pre-built binary 模式）
- 层缓存（P0.1）只对 Cargo.toml 不变时生效，首次构建仍慢
- 预构建镜像一劳永逸：apt/rustup/crates 全部跳过
> **修订 (D208)**: 机制改为 compose `image:` + `pull_policy: always`（本地零构建）；命名统一 `audemsp-server-dev` / `audemsp-server-builder`；预烘焙按需启动（团队扩张时实施）。
**影响**: 待用户确认 ghcr org 名称后实施。Dockerfile base 阶段改为 FROM 预构建镜像。

## D208: 构建优化策略实施 (2026-08-03)

**决策**: 采纳 docs/reference/codec/build-optimization-strategy.md 方案 B（dev+builder 双镜像预烘焙 + 国内镜像修复 + lto 优化），分三阶段执行（本周修复 / 本月结构 / 下月按需）。
**日期**: 2026-08-03
**原因**:
- 首次 Docker 构建 15-30 min（mediasoup C++ 45% + Rust deps 35%），dev 镜像无预编译依赖 + gha cache 本地不可达
- 团队模式 4 分析师 + 4 审核员交叉验证：审计发现全部属实，方案经 H1-H4/M1-M6 修正
- 实测发现：pixi 无国内镜像（最慢层）、rsproxy sparse URL 失效、tuna 不镜像 cargo 二进制、ghproxy 停运
**修订**:
- **D206 部分修订**：apt/rustup 清华镜像保留；cargo 镜像 tuna → rsproxy（tuna 只镜像 index，.crate 二进制 404）
- **D207 机制修订**：FROM 预构建 base → compose `image:` + `pull_policy: always`（本地零构建，命名卷 copy-on-first-use 灌入烘焙产物）；镜像命名统一 `audemsp-server-dev` / `audemsp-server-builder`
**关键约束**（审核修正，实施时强制执行）:
- 卷 copy-on-first-use 仅空卷生效 → 落地必须显式 `docker volume rm audemsp_cargo-cache`
- 预烘焙镜像 amd64 only，Apple Silicon 走仿真，dev service 显式声明 platform
- GHCR 清理 workflow（sha tag 保留 N=10）+ path-filter（仅依赖变更时推 dev 镜像）
- ghcr 可达性未实测前不实施预烘焙（PIT-14/31 背景下可能 30min+）
- 生产 runtime 缺口是 admin dist 产物（非 feature）→ Docker 构建需 `pnpm build:admin` 先于 cargo build（PIT-23）
**影响**: 本地首次构建 15-28 min → 2-5 min（预计）；日常增量每轮省 30-60s。实施细节见 docs/reference/codec/build-optimization-strategy.md。

---

## D209: 项目重命名 OMSPBase → AUDEMSP (2026-08-03)

**决策**: 项目对外名称与全部标识符统一由 OMSPBase 更名为 AUDEMSP（AUDE 生态多媒体系统）。范围：crates/ 7 个目录与包名（audemsp-*）、Rust 代码标识符（281 处 import 路径）、环境变量（OMSPBASE_PSK→AUDEMSP_PSK）、Docker 镜像/服务/卷名、www npm 包名、docs（73 文件）+ .agents 记忆/规则/技能（20 文件）+ README/AGENTS.md + 脚本/CI（含 /opt/omspbase→/opt/audemsp 及 oomspbase 笔误修正）。
**日期**: 2026-08-03
**原因**: 项目归属 AUDESYS/AUDEBase 生态，统一 AUDEMSP 命名消除「OMSPBase 是独立项目」歧义，与生态命名体系一致。团队 4 分析师交叉验证（217 文件/2363 处）。
**例外（保留原名）**: decisions-archived.md 历史档案（174 处实测旧名引用；该文件已于 2026-09-03 移出工作区，git blob 16ce9bb1664d 可恢复）、git 历史/commit 消息、.omo/.sisyphus 归档快照、node_modules 生成物。
**影响**: ① 改名后 Docker 镜像层缓存全部失效（路径变化），首次构建回滚全量编译（一次性成本）；② 旧 env（OMSPBASE_PSK）与 localStorage 键失效——项目未发布，接受破坏；③ git mv 保留历史，单 commit 可 revert 回滚；④ 后续所有文档/命令使用 audemsp-* 命名。


## D210: 帧时间戳锚定单调真实时钟 (2026-08-05)

**决策**: write_raw_i420 的 VideoFrame 时间戳用 `ts_base_us(SystemTime 锚点) + Instant::elapsed()`（锚定单调），废弃假时钟（+33333us 固定步进）与裸 SystemTime::now()。

**原因**: 假时钟与 livekit TimestampAligner（delta-preserving，映射到 wall-clock 时间域）不一致 → 编码器帧率估计异常 → 停摆（PIT-63，T2.5 假设验证门证实）；裸 SystemTime 非单调（NTP 跳变 → ts 倒退）。

**影响**: 帧时间戳真实化是相机接入（V4L2 buffer timestamp）的前提；`write_raw_i420_with_ts` 参数化留口（T4）。

## D211: 帧率必须匹配 libwebrtc 编码器配置 — 帧循环绝对时间轴 (2026-08-05)

**决策**: Host 帧循环用绝对时间轴（`sleep_until(next); next += 33ms;`），禁止"固定 sleep + 耗时操作"模式；帧率目标 = libwebrtc 编码器配置（30fps）。

**原因**: SquaresPattern::draw 耗时 7-17ms 拖慢固定 sleep 循环 → 实际 ~20fps ≠ 配置 30fps → 编码器 rate control 异常（PIT-64）。OpenCTK RepeatingTask 同机制（审核评估的 tokio sleep_until 等价落地）。

**影响**: 任何视频源（生成器/相机）接入必须保证帧率匹配；C17 约束固化；E2E 连跑不稳定（PIT-65）为剩余问题。

## D212: docs/reference Diátaxis 重组 + 计划体系清理 (2026-08-06)

**决策**: ① `docs/reference/` 按 **Diátaxis 框架**重组——活参考（Reference，按产品模块镜像 webrtc/ codec/ + 根目录平铺）与调研存档（Explanation，`research/<领域>/`）分离，README 作唯一索引（C19 约束固化）。② codec 验收标准从 `docs/sdd/` 迁入 `docs/plans/audemsp-codec/`（pre-implementation 产物归计划区）。③ 计划体系收敛为单一权威源 `docs/plans/`——移除已全部完成的 `video-framepipeline-hardening`（.sisyphus+.omo 双副本）、去重 `.omo/plans/phase3-production` 副本、清理空 `.omo/plans/` 目录。

**原因**: ① 原 34 篇平铺 + 领域子目录重叠，混入 28 篇一次性竞品调研 → 活参考被污染（Diátaxis"按用途分离"原则，参考对齐 VitePress/Docusaurus 主流）；② acceptance 是 Phase 2 规划产物，Phase 1 sdd/ 目录放它格格不入（未编号+内容形态+Draft 状态不符）；③ 已完成计划/重复副本是死重，`e2e-acceptance-matrix.md` 断链暴露内容已内部化。

**影响**: 文档按用途可预测；计划唯一权威源，无重复无死链；历史调研保留在 `research/` 不碍事。保留：`phase3-production`（Phase 编号约定被 5 篇文档引用）、`host-sfu-w3c-alignment`（活跃待办，C18 待实施）。

**验证**: `ls docs/reference/` 顶层 = README + webrtc/ + codec/ + janus-gateway.md + research/；`find docs/plans/` 剩 3 个计划；无 `e2e-acceptance-matrix` 断链残留。

## D213: Agent 上下文爆炸治理 — instructions 瘦身 + 模型容量 + .agents 精简 (2026-08-06)

**决策**: 针对「当前项目配置容易上下文爆炸满」，实施三层治理：
1. **instructions 瘦身**：`.opencode/opencode.json` 的 `instructions[]` 移除 `pitfalls.md`（59KB 历史调试日志，占原 19 文件 130KB 的 46%）→ 改为按需读取（`read`/`grep` 查询），保留 18 文件（~70KB）。
2. **模型容量**：全局 `~/.config/opencode/opencode.jsonc` 将 premium-max-1（256K）与 premium-2（205K）的 `limit.context` 提升至 1024K，使 premium-max/-1/-2、premium/-1/-2 六模型全部 1024K（原 premium-2 fallback 是当前会话实际模型，205K 减去 40-50K 静态基线即紧张）。
3. **.agents 精简**：删 `rules/zh/`（11 文件，common 的中文翻译副本，C7 已声明不重复加载）；瘦身 `skills/book-to-skill/`（删 docs/.github/tests/tools/CHANGELOG 等，956KB→192KB，保留运行必需的 SKILL.md+scripts+book_to_skill 包）。**非项目语言规则保留**（用户明确改口，不删 cpp/csharp/dart/golang/.../swift）。

**原因**: ① 静态基线 ~60-100K tokens 主要来自 instructions 全量注入（pitfalls 59KB 是最大单一文件）+ 重复 codegraph MCP（oh-my-opencode 自动注册 `codegraph` + 项目 `local-codegraph` 双实例）+ 插件注入块；② premium-2 205K 上下文偏小，静态基线占比过高；③ zh/ 与 common/ 内容重复违背 C7；book-to-skill 混入完整 Python 库属异常膨胀。

**影响**: ① 每轮静态上下文估算 -59KB（pitfalls）+ 去重 codegraph，估算节省 ~40-50K tokens/turn；② pitfalls 不再常驻，调试时需主动 `read .agents/memorys/pitfalls.md` 查历史坑；③ 配置类变更需重启 opencode 生效；④ `limit.context` 是客户端声明，实际取决于 New API 网关后端是否真有 1024K 窗口。

**验证**: `python3 -c "import json; json.load(open('.opencode/opencode.json'))"` 通过；`node` 字符串感知注释剥离后 JSON.parse 通过（opencode.jsonc / oh-my-openagent.jsonc / ~/.config/opencode/opencode.jsonc 均有效）；六模型 `limit.context` 均 1024000；`.agents/` 从 1.7MB → 984KB。

## D214: audemsp-webrtc 补全 W3C API 面 + Host SFU 标准协商 (2026-08-06)

**决策**: ① 补全 audemsp-webrtc 的所有 W3C API 接口——新增 `RTCRtpTransceiver`/`RTCRtpTransceiverInit`/`RTCRtpTransceiverDirection`/`RTCRtpCapabilities`/`RTCRtpCodecCapability`/`RTCRtpHeaderExtensionCapability` 类型，`RTCRtpParameters` 补 `mid`、`RTCRtpEncodingParameters` 补 `codec`/`dtx`；PcBackend trait 扩展 19 个同步方法（get_transceivers/add_transceiver(+track 版)/sender-receiver get_parameters/capabilities/restart_ice/config/descriptions/transceiver 对象方法）；PeerConnectionApi + RTCPeerConnection 包装层同步扩展；RTCRtpSender 加 backend 句柄实现 get_parameters 等 W3C 对象方法。② Host SFU produce 走标准协商（add_transceiver_with_track → create_offer → set_local → get_sending_rtp_parameters → produce），删除 sfu_media.rs 的 build_remote_sdp/negotiated_ssrc_from_sdp/build_produce_rtp_parameters（C18 检查 src/ 无残留）。

**原因**: ① 用户要求尽量补全 W3C API（团队审核 + MDN spec 对标确认）；webrtc-sys 0.3.x FFI 已暴露 ~95% 接口无需新 C++；仅 RTCDTMFSender/identity 等缺 FFI 标注未来实现。② PIT-65 黑屏根因是 Host 绕过标准协商手工构造 SDP——对齐官方 mediasoup-client/Handler.cpp 标准流程。

**影响**: ① Host produce rtp_parameters 从 transceiver.sender.get_parameters() 推导（含 ssrc/PT），非手工硬编码；② 三后端（webrtc-sys/webrtc-rs/stub）对称实现，stub 状态化；③ 无法实现的 API（DTMF/identity/浏览器专属）在 docs/reference/webrtc/webrtc-w3c-alignment.md §5 标注未来实现；④ webrtc-sys 下 w3c_api_tests 有 4 个预存失败（ice/sdp 测试假设 stub 宽松状态机，非本次改动）；⑤ client crate 预存 feature 不匹配（用 webrtc-rs 方法却配 webrtc-sys feature），待 P4 回归处理。

**验证**: `cargo test -p audemsp-webrtc` (stub 46 passed) + `cargo test -p audemsp-webrtc --features backend-webrtc-sys` (除 4 预存失败全过) + `cargo check -p audemsp-host` 通过 + C18 检查 `grep build_remote_sdp src/` 无残留。

## D215: client P2P 迁移到通用 W3C API — 修复 feature 不匹配 (2026-08-06)

**决策**: ① audemsp-webrtc 加通用 `RTCPeerConnection::on_data_channel`（三后端，替代 webrtc-rs cfg 专属版），webrtc-sys observer 的 on_data_channel 接线到 callbacks。② client `webrtc_transport.rs` 迁移：`on_data_channel` 用通用版（`Fn(RTCDataChannel)` 异步 spawn spool），删 `from_webrtc`；`on_ice_candidate_native` → 通用 `on_ice_candidate`；`handle_ice` 用本地 serde struct 解析 camelCase ICE JSON（替代 webrtc-rs `RTCIceCandidateInit` 类型）。

**原因**: client Cargo.toml 配 `backend-webrtc-sys`（C12 webrtc-sys 为主），但 `webrtc_transport.rs` 仍用 webrtc-rs 专属方法（`on_data_channel`/`from_webrtc`/`on_ice_candidate_native`，均 `#[cfg(backend-webrtc-rs)]`）→ 编译失败。历史遗留：client 代码是 webrtc-rs 时代写的，未随 C12 迁移，且 audemsp-webrtc 之前只对 webrtc-rs 暴露这些方法。

**影响**: client 现可编译（5 crate 全通过）；通用 on_data_channel 补全了 W3C 接口面；webrtc-rs cfg 专属 on_data_channel 删除（被通用版取代）。client P2P 收帧走 webrtc-sys DataChannel（future: spool 需 webrtc-sys 实现，当前 stub）。

**验证**: `cargo check -p audemsp-client` 通过（之前 E0433/E0599 失败）+ `cargo check -p audemsp-host -p audemsp-client -p audemsp-webrtc -p audemsp-common -p audemsp-media` 全通过。

## D216: SFU E2E 统一 Docker + C21 架构回归 (2026-08-07)

**决策**: ① e2e_sfu.rs 改为**纯外部模式**——Host 模拟端通过 WS 信令协议连 Docker server（SFU_E2E_WS_URL），不 import server 类型（C21）。② Host SFU produce 走**标准 answerer 协商**：用 server transport 参数构造 remote SDP（build_remote_sdp）→ set_remote_description → add_track → create_answer → set_local，对齐 libmediasoupclient Handler.cpp。③ local answer 注入 `x-google-max-keyframe-interval=2000`（PIT-65 正解：libwebrtc 从 local answer 读 GOP 配置，remote 注入无效）。④ 浏览器 sfu-client.ts codec 对齐 VP8 96（router 默认）。

**原因**: ① PIT-71 webrtc-sys×mediasoup-sys 双 OpenSSL 链接冲突（架构性）+ C21 用户架构强调。② main.rs 原 offerer 流程（create_offer）从不 set_remote_description → ICE 无远端信息 → 30s 超时；add_transceiver_with_track 空 staged 队列 + 空 send_encodings → answer inactive。③ 稳态 GOP ~99s > 浏览器 90s 等待 → 黑屏（PIT-65 遗留）。④ 浏览器 capabilities 只有 H264（PIT-55 时代 router 配置）与当前 VP8 producer 不匹配 → No compatible media codecs。

**影响**: 全链路验证通过——Host produce → mediasoup → 浏览器 consume → 视频渲染（640×480, 153 帧, jitter 0.001）；关键帧间隔 99s→0.3s；e2e_sfu 4/4 通过（首次 Linux 真跑）。

**验证**: `docker exec audemsp-server-1 sh -c 'cd /workspace && SFU_E2E_WS_URL="ws://127.0.0.1:9800/ws" SFU_E2E_PSK="audemsp-dev" cargo test -p audemsp-host --test e2e_sfu'` 4/4 + `node scripts/e2e-sfu-consume.cjs $TOKEN` videoWidth>0。

## D217: setCodecPreferences 实现与 answerer 无效性实证 (2026-08-11)

**决策**: 实现 RTCRtpTransceiver.setCodecPreferences W3C API（track_id 定位 transceiver），
并实证 6 场景协商矩阵（H.264/VP8/VP9/AV1）。

**实证结论**:
1. **offerer 模式偏好生效** — create_offer 的 codec 序按偏好重排（H264 全在 VP8 前）
2. **answerer 模式（SFU server-offer）偏好对 answer 无效** — libwebrtc 按 offer 序取交集；
   SFU 固定 codec 必须走 **reduceCodecs**（mediasoup 官方模式: produce rtpParameters 裁剪）
3. **VP9/AV1 负向** — 偏好不在 getCapabilities 支持列表 → set 失败（InvalidAccessError 语义）
4. **mid 参数化不可行** — 协商前 transceiver 无 mid（offerer 核心场景）→ track_id 定位
   （与 request_key_frame 同模式）

**影响**: ① API 以 track_id 定位 ② SFU 固定 codec 需求（车端 H264）实现为 reduceCodecs
等价物（build_produce_rtp_parameters_from_rtp 后裁剪, ~5 行）③ setCodecPreferences 的
实际用途限定 offerer/P2P 场景。

**参考**: W3C WebRTC REC、libmediasoupclient Handler.cpp（reduceCodecs 模式）、
e2e_sfu_codec_prefs.rs / offerer_prefs_test.rs 实证

## D218: 编码器软/硬后端 + codec 双轨配置 (2026-08-11)

**决策**: 方案 C 双轨 — ① codec 固定: SFU answerer 用 **offer codec 控制**（build_remote_sdp
参数化, config.encoder.codec 驱动）② 硬编码器: **set_video_encoder_backend**（PcBackend track_id
分派 → SetEncoderSelector）。

**关键实证**:
1. **produce 参数裁剪不可行**（Oracle 审核）: 不影响 libwebrtc 实际编码（按协商交集 offer 序）→ 正解是
   **控制自造远程 offer 的 codec 列表**（D198 server-offer 架构下完全可控）
2. **H264 profile 统一 42e01f**: router 原 4d0032（constrained baseline）浏览器解码不渲染 →
   统一 42e01f（OpenH264 能力 + 浏览器通用）; offer fmtp = router profile → 协商结果保留 offer profile
3. **produce 必须带 codec parameters**（PIT-54 实证）: VP8 空参数侥幸匹配; H264 缺
   profile-level-id/packetization-mode → Unsupported codec (Error 5000)
4. **浏览器 consume 必须请求匹配 codec**: sfu-client.ts offer 硬编码 VP8 → producer H264 时无视频;
   改为 VP8+H264 双请求
5. SetEncoderSelector 语义: 偏好非强制（不可用自动 fallback + warning）

**影响**: host.conf encoder.codec/backend 全链路可控; 车端 H.264 硬编路径就绪（codec=h264 + backend=hardware 组合）;
P2P offerer 路径 setCodecPreferences 留后续接线。

**验证**: 5 场景矩阵（auto/h264+浏览器渲染/vp8/vp9 负向/backend=software）+ 全量回归

## D219: Web 端视频流编码状态展示（ToDesk 式诊断） (2026-08-11)

**决策**: VideoPlayer 内嵌 ToDesk 风格 stats 面板 — Host 编码状态经 **room 广播 relay**
（非 admin WS）→ 浏览器现有 /ws 直接收到; Host get_stats FFI 接线（纯 Rust）提供实际编码器。

**关键实证**:
1. **转发路径**: admin WS 推送通道（event_tx）signaling.rs 无访问权, 且浏览器播放只连 /ws →
   EncoderStatus 走 should_relay 白名单 + DeviceStream 过滤放行（NewProducer 同模式, 零新通道）
2. **get_stats**: webrtc-sys FFI 已就绪（ToJson 含全部字段含 encoderImplementation）→
   纯 Rust 解析, 零 C++ 改动; RTCOutboundRtpStreamStats 加 encoder_implementation
3. **实际编码器优于请求值**: backend=hardware（无 GPU）→ 实际 fallback OpenH264 软编 →
   面板显示"软编"+OpenH264（请求值会误报"硬编"）
4. **浏览器侧 inbound-rtp 数据**: headless shell 环境 getStats 为空（环境限制, 真实浏览器有数据）

**影响**: host.conf codec/backend 全链路可见; 车端硬编状态可诊断; P3（CPU/GPU 系统性能）留后续。

## D220: Jetson(linux-aarch64) 构建统一用 JetPack 系统工具链 (2026-08-12)

**决策**: 在 linux-aarch64 平台，host/client 构建**统一改用 JetPack 系统工具链**（gcc 10.5 + 系统 binutils），
弃用 pixi conda 交叉编译器（GCC 14.4）。实现：pixi.toml `[target.linux-aarch64.activation.env]` 覆盖
CC/CXX/CARGO_TARGET_..._LINKER 为 /usr/bin/gcc + 清空 CFLAGS/CXXFLAGS/LDFLAGS；.cargo/config.toml
`[target.aarch64-unknown-linux-gnu]` linker=/usr/bin/gcc + `-B/usr/bin/` rustflags（裸 cargo 兜底 +
强制系统 binutils，防 pixi PATH 首位 conda bin/ld 劫持 collect2）。

**原因**: ① conda 交叉工具链与 JetPack 系统库**根本性不兼容**——可执行链接（-pie）传递依赖搜索
不用 -L（只用 -rpath-link/-rpath），`cargo:rustc-link-arg` 不从 rlib 传播，把系统 multiarch 目录加入
搜索会拉入系统 glibc 2.35 与 conda glibc 冲突、并遮蔽 libstdc++（GCC14→GCC10）；② 上游 livekit 官方
Jetson 流程即系统工具链（C18 官方用法优先）；③ 系统 gcc 原生找到 libv4l2/tegra/系统 glib——零 hack。

**影响**: ① Jetson 上 host/client 构建全绿（`audemsp.sh build host`），ldd 0 not-found，
C++ 全链路 gcc 10.5；② **Jetson H264/AV1 硬编码器可用**（人工验证：backend=hardware + codec=h264/av1
实际走 Jetson MMAPI 编码器）；macOS/x86_64 CI 零影响（全部 linux-aarch64 门控）；
③ 后续若启 GStreamer codec 后端需单独评估 conda gstreamer 与系统工具链混用。

## D221: AUDEMSP → MediaServo 独立平台重命名 (2026-08-13)

**决策**: 全量重命名 AUDEMSP → MediaServo。品牌名 **MediaServo**（PascalCase, 文档/UI/正式名 "MediaServo Platform, 实时媒体伺服平台"）+ 技术前缀 `mediaservo-`（7 crate + 二进制 + CLI + env）+ **脱离 AUDE 生态**为独立部署的视频/媒体服务平台（监控/NVR + 会议 + 桌面 + 遥操作 + 推流）。命名冲突实证: crates.io/npm/GitHub **0/0/0**（6 轮全维度检查）。**修订 D209** 的生态归属结论（原"统一命名、生态一致"被本次"独立平台"取代）。

**原因**: ① 品牌化——不再是"AUDE 生态多媒体系统"，独立定位媒体伺服平台（Servo=精确低延迟驱动，契合项目帧时间戳/帧率/BWE 控制基因）；② 与 AUDE 解耦（后续不依附 AUDESYS/AUDEBase 生态）；③ 冲突检测零背书。

**范围**: T1 机械替换 259 文件/1436 行（env MEDIASERVO_* + 品牌 MediaServo + 小写 mediaservo + audemedia→mediaservo）+ 7 crate 目录/二进制/CLI 文件 git mv；T2 AUDE 生态剥离（README/AGENTS/docs 11 文件 80 处 → 中性平台表述）；T3 基础设施名（compose `name: mediaservo`、service 文件、pixi 名、audemsp_cli.py）；doc-audit 修复 H1-H3/M1-M3（decisions/status/conventions/AGENTS 同步）。

**影响**: ① Cargo.lock 随 T1 同步（7/7 mediaservo, 0 audemsp）；② Docker 层缓存全失效一次性重编译；③ env 改名 `AUDEMSP_*`→`MEDIASERVO_*`（scripts 侧零残留）；④ 保留面: **仅 `.agents/`**（decisions/pitfalls/status/conventions 历史提及保留, 史实不可篡改）; `.sisyphus/.omo plans`（含 mediaservo-rename 对照记录）已随 2026-08-13 政策更新/清除（用户指令: 仅 .agents 保留, 弃用计划已清除）；⑤ 后续约定/检查命令统一 `mediaservo-*`（conventions C4-C22 同步）。

## D222: 四 SDK 主架构 — link/field/client/deck (2026-08-13)

**决策**: 设备侧第三方集成 SDK 定为**四个交付形态**：`mediaservo-link`（连接面: frame_bus/signal/auth/dc）、`mediaservo-field`（媒体会话面: push/pull）、`mediaservo-client`（舱端组合: 依赖 field + 渲染抽象/会话编排/控制绑定）、`mediaservo-deck`（媒体数据面: source/codec/record/playback）。命名: field=现场端（D67/D68 回归）、link=连接、deck=录放一体机（广播术语，record/play/trick 为原生语义）、client=主控侧（C4）。

**原因**: ① 消费剖面四类（link-only 轻量 / deck-only 录放 / field 推拉流 / client 舱端全量），每类最小依赖；② 依赖正交——轻量消费者（ROS 节点/订阅帧/纯控制）不背 libwebrtc 媒体栈；③ 全单向无环依赖图：field→link(+deck[source])，client→field，deck 独立；④ 推翻 D65-D69/D82 的"field/client 双 facade 拆分"（IPC-only 轻量面与依赖不对称论据在 2026-08 架构下已失效——共享代码收敛在 common/webrtc/media，角色合并单 field 即可）。

**影响**: 后续第三方 SDK 交付以四 crate 为准；host/client 二进制成为四 SDK 的消费方与吃狗粮验证；04-sdk-layers.md 同步重构；行业对标 LiveKit（单核心+薄绑定）、libmediasoupclient（单库 Device）、Janus/OBS（dlopen 插件）。

## D223: field 采集归属 — 纯会话面 + deck[source] 静态依赖 (2026-08-13)

**决策**: **field 不提供采集能力**（修正初版 spec 的"field 内建 GStreamer capture"倾向）；采集统一由 deck 的 source 域提供（GStreamer 动态，D64 v4l2src 实现）。field 编译期静态依赖 `deck[source]`（仅 GStreamer 采集切片，无 FFmpeg 符号），并 re-export deck 的 `MediaDevices`/`VideoSource` API（对标 getUserMedia 体验）；field 依赖 link（signal/frame_bus）+ mediaservo-webrtc（backend-webrtc-sys，C12: WebRTC 必经抽象层）。

**原因**: ① 采集消费者多样（推流/录制/感知）→ 单一实现源避免分裂（deck 双形态下 source 切片可被静态联，full 切片走插件）；② GStreamer 动态插件 + Rust 默认不导出符号 → 与 libwebrtc(BoringSSL) 零静态冲突；③ field 纯会话面 = 最小面 + 与 LiveKit 对齐（核心 SDK 不做设备采集，VideoSource=帧注入源，LiveKit Python 音频采集用 sounddevice 同构）。

**影响**: field 一行依赖即完整推流体验（传递 deck[source]）；采集唯一入口是 deck；桌面捕获（webrtc-sys desktop_capturer 已有）进 deck 后端矩阵备选。

## D224: deck 双形态 — rlib 独立 + cdylib 插件 (2026-08-13)

**决策**: `mediaservo-deck` `crate-type=["rlib","cdylib"]`；feature 切片：`source`（GStreamer 采集，可被 field 静态联）/ `ffmpeg·record·playback`（FFmpeg 静态，仅出现在①deck rlib 独立应用②deck-full.so 内）。**field/client 与 deck 同进程 = cdylib 插件形态**（D13 PluginManager 载体；接口 `deck_plugin_init/encode/record/playback` + version 握手；RTLD_LOCAL + 主进程不导出符号）；deck 也可被应用单独使用（rlib full）。deck-full.so 由 CI 独立构建交付。

**原因**: ① FFmpeg 静态 OpenSSL × libwebrtc BoringSSL 静态链接冲突（**PIT-71 延续**：X509_PUBKEY_it duplicate symbol 链接必挂，C21 同因）→ 插件 ELF 符号空间隔离是结构性消解；② dlopen 插件=单进程组合便利但**丢崩溃隔离**（插件 C 崩溃拉崩宿主）→ 默认多进程、组合模式插件，二选一给消费者；③ Janus/OBS dlopen 插件先例。**关联 D13**（核心插件编译期 feature + 扩展插件运行时 dlopen）——deck 即"扩展插件"定位。

**影响**: 链接冲突矩阵进 CI（field 独立/deck 独立/field+deck[source] 静态/field+deck-full 插件，每格 build+smoke）；deck 的 FFmpeg 后端禁开 openssl/network feature（本地处理无需 HTTPS）。

## D225: 本地录制双编码架构（Phase 2 落地）(2026-08-13)

**决策**: 本地录制与推流编码**各自独立（主/子码流）**；帧总线双 topic（`video_raw` I420 MVP / `video_enc` H264 Phase2+）；recorder-worker = link + deck（订阅帧→编码→mux 落盘），轻量独立于 field。**MVP 不实现录制**（YAGNI，先跑通推流链路）。

**原因**: ① 推流随 BWE 动态降码率/分辨率，共享单编码会**污染录制质量**（弱网抖动拖累存储流）；② 双码流是监控行业标准（NVR 主码流存储、子码流网络）；③ webrtc-sys 无外部编码帧输入接口（无 VideoCaptureModule/注入桥）→ 推流保持 I420 输入零改动；④ Jetson MMAPI 多并发编码器可承载（C23 已验证硬编可用）。

**影响**: 录制能力推迟 Phase 2；帧总线元数据需 is_keyframe 标志 + monotonic/epoch 双时钟戳（MP4 keyframe 对齐）。

## D226: 控制面通道 — server relay 优先, DC 为 Phase 2 增强 (2026-08-13)

**决策**: 控制/紧急/遥测消息 **Phase 1 走 server 房间 relay**（WS，`should_relay` 已实现验证）；DataChannel 为 Phase 2 低延迟增强（**webrtc-rs** 后端——backend 已存在且与 SFU e2e 4/4 通过；libdatachannel = 第四后端 + C++ 崩溃面，排除）。紧急通道独立 control-worker（link only），**不依赖媒体进程存活**。

**原因**: ① 崩溃隔离动机（车端 #1）要求控制面不能绑媒体连接生死；② 07-protocols 四通道（control/telemetry/emergency/heartbeat）语义不变，仅承载面切换 relay→(可选 DC)；③ control-worker 只依赖 link（纯 Rust 轻量）。

**影响**: MVP 无 DC 开发；libdatachannel 的定位=第三方 C++ 客户端的自选直连工具（同 FFmpeg/GStreamer 之于 broadcaster），不进 SDK 依赖树。

## D227: 绑定体系 — c/cxx crate + py 双后端两步走 (2026-08-13)

**决策**: 绑定命名族（D68 `-c` 惯例延续）：C=`-c`、C++=`-cxx`（ICEoryx2 同构先例 iceoryx2-c/iceoryx2-cxx）、Python=`-py`、未来安卓=`-jni`。**绑定位次**: `-c`（cbindgen 生成 + C 测试 + cargo-c 分发, 必要）/ `-cxx`（header-only RAII .hpp over C ABI + C++ 测试, 独立 crate, 分发可并入 -c 包）/ `-py` **两步走**: ① py = 纯 Python（ctypes 加载 cdylib, 普通场景, LiveKit 模式, 非 Rust crate）② pyo3 = 瓶颈触发的加速后端（iceoryx2 模式, maturin wheel）。py 双后端共享同一 Python API 层 + 自动探测回退 + 同一套行为测试双跑。

**原因**: ① 覆盖两类消费者——普通场景全价快（ctypes 零编译）与性能路径（pyo3 numpy 零拷贝/GIL 控制）; ② 维护主体=Rust 团队, pyo3 写 Rust 优于手写 ctypes; ③ 瓶颈驱动不预埋（触发条件量化: 帧路径调用 >帧预算10% / GIL 拖累>20% / numpy 转换>5%）; ④ 修正 D79 的"pyo3 原生唯一路线"为两步走; ⑤ 跨语言对照测试（c/cxx/py/pyo3 同一操作序列断言一致）防 API 漂移。

**影响**: 绑定 crate 体系 = c + cxx 两核; py 独立构建/包（同 repo, bindings/python/, 非 cargo member）; 未来 jni 复用 C ABI; pyo3 阶段 python 绑定才可能成为 workspace member（iceoryx2 同）。

## D228: 项目目录布局 — crates/ + bindings/ 分区 (2026-08-13)

**决策**: 根 workspace members 跨目录: `crates/*`（现有 7 + 新 SDK 核心 link/field/deck + client 升级 lib+bin 双 target）+ `bindings/c/*` + `bindings/cxx/*`; `bindings/python/` 非 cargo member（纯 Python, poetry 独立构建）。绑定目录只随 SDK 落地创建（当前文档预留, YAGNI）。

**原因**: ① 单 repo 不分裂（D221 延续）——LiveKit 多 repo 带来版本同步成本, 不采用; ② cargo 能编的进 workspace 原子 CI（C/C++ 绑定是 Rust crate）; ③ python 构建系统异构（maturin/poetry）不阻塞 cargo 矩阵; ④ 与 ICEoryx2（全 member）与 LiveKit（python 独立 repo）的折中: c/cxx 全 member + python 独立。

**影响**: 现有 7 crate 路径零破坏; mediaservo-client 已列为 lib+bin 双 target（SDK lib + GUI bin）; CI 增加绑定测试矩阵（C/C++ 编译器）与 python 构建分离。

## D229: deck 与 codec 的关系 — 依赖不合并 (2026-08-13)

**决策**: **deck 依赖 codec（facade）, codec 引擎保持独立 crate**——不替换/不合并。deck = codec 之上的媒体处理层（source 采集 + codec 编排 + record/playback 文件语义）。

**原因**: ① **分层不能反转**——mediaservo-codec 唯一现有生产消费者是 mediaservo-webrtc 的 backend-webrtc-rs（解码）；deck 吞并则底层抽象反向依赖顶层 SDK（架构性错误）; ② FFmpeg 分库先例（libavcodec 引擎 / libavformat+libavdevice 封装——deck 的 record/playback 恰为后组角色）; ③ codec 94 道测试资产（stub 32/FFmpeg 35/GStreamer 27）不迁移; ④ 未来消费者（field GStreamer 采集、webrtc-rs 后端、独立转码）都指向引擎独立。

**影响**: 依赖链 deck → codec + media + common 确认; 后移条款: deck 落地后若 facade 包 codec 产生两层 API 摩擦 → 优先 codec API 重构, crate 合并仅在 codec 失去全部非 deck 消费者时重评。

## D230: field 组合 SDK 定位（修订 D223「纯会话面」表述）(2026-08-13)

> **SUPERSEDED 2026-12-09（D311，用户裁决 B）**: deck re-export 面**已切断**——field = 信令+推拉会话 SDK（webrtc+link）。「一行依赖闭环」能力面收缩；采集/录制/回放由消费者直接依赖 mediaservo-deck。断时外部消费者实测为零。忠实守卫：`scripts/gate-no-deck.sh`（all-gates quick）。

**决策**: field = **组合 SDK**：媒体（push/pull via mediaservo-webrtc, C12）+ 通信（re-export link 的 SignalClient/FrameBus/Registry/ControlSession/auth）+ 采集（re-export deck 的 MediaDevices/CameraSource/AudioSource/ScreenSource/VideoSource）。**一行依赖 field 即得 采集+信令+推流+总线 全链路闭环**。「纯」指实现归源（field 无自采/自编解码实现，单一事实源在 deck），非能力缺失。

**原因**: ① 某些场景仅使用 field（相机采集+推流+信令）要求单依赖闭环（D69 facade 精神最终形态）; ② link/deck 仍是切片供轻量消费者（ROS/订阅/录放），field 是超集; ③ **re-export 白名单纪律**防 API 膨胀——只透会话级类型（SignalClient/FrameBus/MediaDevices/VideoSource/PushSession/PullSession 等），不透内部原语。

**影响**: field 依赖（全静态）: webrtc + link + deck; 字段真实现全部来自 webrtc/link/deck 三源; 白名单变更过审。

## D231: field→deck 静态直连默认, dlopen 后移（修订 D224）(2026-08-13)

**决策**: field 对 deck 采用**静态 rlib 依赖为默认**（source 必需, full 可选）; dlopen 插件模式（原 D224 的默认机制）降级为 **OTA 独立升级/实现可替换需求出现时的可选演进**（D13 接口预留, MVP 不实现）。

**原因**: ① PIT-71 冲突根源 = BoringSSL × 静态 OpenSSL 同类库共存; ② **实证**: ffmpeg-the-third 5.0.0 默认 features 不含 `build-lib-openssl` 且本项目未开启 → deck 的 FFmpeg 无 OpenSSL 符号 → 与 libwebrtc(BoringSSL) **零交集** → dlopen 的首要动机（静态符号隔离）在默认配置下消失; ③ 静态直连零插件机制复杂度（traits/发现路径/版本握手全免）; ④ 崩溃隔离靠多进程拓扑（同进程 dlopen 本就无隔离收益）。

**影响**: 链接矩阵新增 **field+deck-full 静态**组合（新默认）; 纪律锁定: FFmpeg 禁 `build-lib-openssl`/`build-zlib` + zlib 系统动态 + x264/openh264/opus 交集逐项验证进 CI; deck-full.so 分发与 D105 tarball 关系 Phase2 定稿; 同步修订 spec §6/§7 与 04-sdk-layers。

## D232: client 消费端定位（修订 D222 client 定义）(2026-08-13)

**决策**: client ≠ 第二个会话 SDK; = **消费端编排 SDK**。独有能力 = VideoRenderer（GPU interop, D47）/ 多路会话编排（多屏, D66）/ Input Forward·遥测绑定（D18/D66）/ deck playback 集成（舱端回放）。依赖 field（含传递链）; 传输面复用 field 的 PullSession, 不重复实现。

**原因**: ① 会话层能力 field 已齐（含 PullSession）——client 若无消费编排则无存在价值; ② 行业对照: 海康 PlayCtrl（消费端独立渲染回放库）有独立先例; LiveKit 渲染在平台层（Flutter/SwiftUI 零成本）而车机原生 GPU interop 是高成本, client 封装对第三方有真价值; ③ 后移条款防僵化。

**影响**: MVP client 独有面 = VideoRenderer trait + 单路 PullSession 编排; **后移条款**: v2 独有内容 <~500 行有效代码 → VideoRenderer 转 field 的 render feature 并归档 client。

## D233: SDK API 形态 — 单层会话型（选项 B）(2026-08-14)

**决策**: field/client SDK 对外 API 采用**单层会话型**（`PushSession`/`PullSession`），**不暴露** mediasoup 细粒度对象（Device/Transport/Producer/Consumer）作为公开 API。高级需求用**富 Options** 承接（codec/simulcast/bitrate/encoder_backend）；真·底层控制走 **mediaservo-webrtc 直接依赖**（逃生舱，field 不 re-expose）。未来若出现 Options 表达不了的细粒度需求 → **加法式新增**（向后兼容，不返工）。

**原因**: ① YAGNI/ponytail——细粒度对象需求当前为推测性（车端推流/舱端拉流/遥操作全是会话级），为推测需求建双层=过度设计；② **C18 范围解读**——C18 约束的是**内部协商机制**（标准 offer/answer、禁手搓 SDP/rtp_parameters，反 PIT-65），**不强制公开 mediasoup 对象形态**；单层会话型内部照做标准协商即合规；③ **逃生舱已有**——mediaservo-webrtc 是独立公开 crate，真需底层控制直接依赖它，field 无需 re-expose → 双层冗余；④ 富 Options 承接高级需求（LiveKit TrackPublishOptions 先例：codec/simulcast/encoding 全在 options）；⑤ 面最小 → Hyrum 暴露最小 → 最易守向后兼容；最贴"一行依赖完整闭环"组合 SDK 定位。

**否决**: 双层 A（为推测需求付双倍维护成本、两套 API 致用户困惑、Hyrum 双层暴露）；单层 mediasoup C（简单场景被迫走 Device.Load→CreateTransport→Produce 全流程、违背一行闭环、与"信令内建"决策打架）。

**影响**: field/client 公开 API 只含会话层；API 子细节（事件模型/品牌化 ID/帧 API）见后续 API 契约设计。

## D234: SDK API 调用约定（事件/ID/错误/选项/帧）(2026-08-14)

**决策**: 四 SDK 公开 API 统一调用约定：① Rust 全 async（tokio）返回 `Result<T, XxxError>`；② 事件模型 Rust 用 enum+channel/Stream、C/C++ 用回调函数指针；③ ID 品牌化（RoomId/PeerId/TrackId/SessionId/StreamId/NodeId/DeviceId）；④ 错误每 SDK 一个 thiserror enum + `#[non_exhaustive]`（LinkError/FieldError/DeckError/ClientError）；⑤ 选项纯 struct + Default（不用 builder）；⑥ 帧注入保留 `write_raw_i420_with_ts` 为注入点、deck source 对象产帧喂入。

**原因**: ① 事件 enum+Stream 比 trait-listener 可组合（LiveKit Dispatcher 先例）；② 品牌化 ID 防串参（api-interface-design 技能）；③ thiserror 库错误约定 + RTCError 先例；④ 纯 struct 选项 = LiveKit 实证 + 我们 config 惯例，builder 属过度设计；⑤ `write_raw_i420_with_ts` 已用且对齐 LiveKit captureFrame。

**影响**: 完整接口契约见 `docs/modules/20-sdk-api-contract.md`；向后兼容只加法（`#[non_exhaustive]`、新 variant 追加末尾、新字段 `Option<T>`）。

## D235: link IPC 注册中心 — 去中心化 SHM + attach 即注册（B+C 融合）(2026-08-14)

**决策**: link IPC 注册中心采用**去中心化 SHM service registry + attach 即注册，无专用 registry daemon**（B+C 融合）。数据面 SHM 零拷贝直连（发布写 SHM、订阅直读，不经 broker）；注册/发现/活性为控制面——节点 attach 时自描述注册（topic 声明 + role + capabilities），heartbeat/lease 活性，掉线自动摘除；权限经签名令牌在 attach 本地校验（不依赖中央裁决）。

**原因**: ① 零拷贝帧硬需求锁定 SHM 数据面 → 排除 broker 型（A 数据路径前提不成立）；② 车端 7x24 可靠性 → 避免 registry daemon 单点故障；③ <10 节点规模，A 的强一致集中视图优势用不上、代价（SPOF+常驻进程）全吃；④ 权限可无中央强制（签名令牌 + attach 本地校验），化解去中心化最大劣势；⑤ iceoryx2 若采用则发现机制现成（C11）。

**否决**: A 专用 registry daemon（SPOF + 常驻进程，规模用不上其优势）。

**影响**: 数据面 SHM 零拷贝；注册去中心化；演进条款——未来节点规模/一致性需求上升可引入轻量 registry，现在不预埋。ROS 集成/权限细节见后续决策。

## D236: link IPC ROS 集成 — 帧路径 ROS 节点直连 FrameBus（选项 1）(2026-08-14)

**决策**: 需要低延迟帧的 ROS 节点（感知/拼接）**直接加入 FrameBus**（link link-SDK，`attach(endpoint, credential)` + role 令牌），不经桥接；不需要低延迟帧的 ROS 子系统可用桥接（保持纯 ROS）作逃生舱。ROS 节点从设备配置/环境变量/约定 SHM 路径取 bus endpoint。

**原因**: ① 感知订阅相机帧、拼接订阅多路再发布——全是低延迟多路帧操作，SHM 零拷贝直连是唯一不牺牲性能的路径；② 桥接引入帧拷贝 + 延迟 + 额外组件，恰好伤在拼接/感知痛点；③ 拼接节点需同时"订阅多路 + 发布派生 topic"，直连零拷贝读多路 + 直接发布 `video/stitched`；④ 权限无缝：ROS 节点持 role 令牌、attach 本地校验 ACL，与 D235 去中心化权限自洽；⑤ 少一个组件（ponytail）。

**否决**: 桥接为主（选项 2）——帧拷贝 + 延迟 + 潜在单点，伤在痛点。

**影响**: ROS 节点双协议栈（ROS-DDS 对 ROS 内部 + FrameBus 对 MediaServo）；py 节点走 ctypes/pyo3（D227 两步走），C++ 走 cxx；桥接仅作非帧场景逃生舱。

## D237: link IPC 权限载体 — 静态 ACL（role 预置 + 节点覆盖）(2026-08-14)

**决策**: link IPC 权限采用**静态 ACL**：每个 role 一套预置 ACL（`publish_allow`/`subscribe_allow` topic 通配模式），允许按节点覆盖；`attach` 时校验凭证 + 载入 ACL，**每次 publish/subscribe 逐次查 ACL**，越权拒绝 + 审计日志。最小权限 + 隔离（感知节点不能 publish `control/cmd`）。

**原因**: ① 与 D235 去中心化自洽——动态授权需中央授予方，与无 daemon 冲突；② 车端节点集合固定，不需运行时动态授权；③ 静态可审计（读配置即见全部权限）+ 可版本管理；④ attach 后离线自足，契合边缘设备；⑤ ponytail 不过度设计。

**否决**: 动态授权（需中央权威，动摇 D235 去中心化）。

**影响**: 权限变更走"改配置→重签→重启节点"（低频可接受）；ACL 配置纳入设备配置统一管理；演进——未来需运行时吊销可加轻量 revoke list，MVP 不预埋。令牌机制（ACL 携带形态 + 签发）见后续决策。

## D238: link IPC 令牌机制 — 能力令牌（ACL 签进 JWT）(2026-08-14)

**决策**: link IPC 采用**能力令牌（capability token）**：ACL（`publish_allow`/`subscribe_allow`）签进 JWT，**设备私钥签发、公钥校验**；ACL 源配置（role 预置 + 节点覆盖）作签发与审计源，令牌是签名快照。**复用 link JWT，不建独立节点证书 PKI**。PSK 不参与令牌签名（PSK 对称、用于对 server 认证，属另一关注点）；节点能力令牌用非对称 JWT（Ed25519/ES256），claims 含 `node_id/role/acl`。

**原因**: ① 去中心化自洽——令牌自描述、本地验签，无中央、无配置分发依赖（D235）；② ROS 直连友好——ROS 节点一个签名令牌即接入（D236）；③ 复用 JWT 基建不新增 PKI（ponytail）；④ 非对称契合边缘——私钥集中设备权威、公钥广布各校验点；⑤ 可审计——ACL 源配置一处编写，令牌为签名快照。

**否决**: 身份令牌+配置查询（bus 校验需配置分发，去中心化下不便）；独立节点证书 PKI（对固定节点集合过度设计）。

**影响**: ACL 变更走"源配置→离线重签令牌→节点重启"；签发方=设备权威组件（provisioning/host supervisor）部署时离线签发。

## D239: link IPC 派生 topic 治理 — 自由创建 + ACL 兜底 (2026-08-14)

**决策**: processor 节点创建派生 topic 采用**自由创建 + ACL 兜底**：publish 时查能力令牌（ACL），落在 `publish_allow` 模式内即放行、越权拒绝 + 审计；SHM registry 仅**自描述登记**（供发现），不做批准；约定**单 topic 单发布者**（同名 topic 已有发布者则后到者拒绝）；派生 topic 层级命名规范。

**原因**: ① 与 D235 去中心化自洽——无中央批准方，ACL 即闸门；② 不与 D237/D238 重复治理——ACL 已管"能否 publish"，再套批准冗余（ponytail）；③ processor 灵活产出派生流（拼接/感知），正是处理节点模式价值；④ registry 登记供发现、ACL 管权限，职责单一。

**否决**: registry 显式批准（需批准方，动摇 D235 去中心化）。

**影响**: 治理靠 ACL 模式 + 命名规范，无审批环节；topic 泛滥由 ACL 边界约束；演进——未来需更强治理可在 ACL 源配置加 topic 白名单/配额（仍静态、无中央运行时批准），MVP 不预埋。

## D240: SDK 库交付形态 — 单动态库（.so/cdylib）为主 (2026-08-14)

**决策**: 四 SDK 对外 C/C++ 绑定交付采用**单动态库（.so/cdylib）为主**，不预建静态库 .a。静态 .a 待确有"单一自包含二进制"的嵌入式集成需求出现时再加（additive：crate-type 加 `staticlib` + 补测试，不返工）。交付物：`link.so` / `field.so`（打包 link+deck）/ `client.so` / `deck.so`（+ `deck-full.so` OTA 插件）。Rust 内部消费者走 rlib，不受此决策影响。

**原因**: ① 多进程车端拓扑（capture/push/control/recorder + ROS 节点）→ 动态共享内存（libwebrtc 不必每进程一份，车端 RAM 受限）；② 与 deck-full.so dlopen OTA 插件体系一致（D224/D231）；③ ponytail/YAGNI——单一形态最省构建/测试/维护，双格式为推测需求付双倍成本；④ LiveKit 先例（cdylib）；⑤ 易更新/OTA 对车端运维友好。

**否决**: 双格式 .a+.so（双倍构建/测试/ABI 面，多数场景只用其一）；单静态（多进程内存重复、更新要重链、与 dlopen 插件方向相悖）。

**影响**: `crate-type = ["cdylib"]`（外部）+ rlib（内部）；C++ 绑定 header-only RAII over .so；Python ctypes 加载 .so（D227）；车端镜像统一带 SDK .so（LD 路径固定）；需定 .so 版本/ABI 策略（soname + C ABI 稳定性，D109 opaque handle 奠基）；演进——嵌入式自包含需求出现加 staticlib，不预埋。修订早期双格式（.a+.so）取向。

## D241: SDK .so 版本与 C ABI 稳定策略 (2026-08-14)

**决策**:
- **soname**: `libmediaservo_<sdk>.so.<MAJOR>`（如 `libmediaservo_field.so.1`）；实体文件 `libmediaservo_field.so.<MAJOR>.<MINOR>.<PATCH>`；开发 symlink `libmediaservo_field.so`
- **MAJOR = C ABI 版本**：破坏性 ABI 变更才 bump MAJOR；MINOR/PATCH = additive/fix（不改 ABI）
- **C ABI 稳定承诺**（within MAJOR）：① 只加法——新增函数可以，既有函数签名/语义不变；② opaque handle 隐藏内部布局 → 结构体演进不破 ABI；③ C ABI 只用 C 兼容类型（无 C++/Rust 类型泄漏）；④ 需演进的结构用 version/size 字段或新增 `_v2` 函数
- **SDK semver 与 soname 对齐**：.so soname 取 SDK MAJOR
- **兼容规则**：同 MAJOR 二进制兼容（可直接换 .so 免重链）；跨 MAJOR 需重链
- **cbindgen 纪律**：只导出稳定 C ABI；Rust 内部 API 可 semver 演进，C ABI 面 within MAJOR 稳定

**原因**: ① 单动态库（D240）需明确版本/ABI 规则才能安全升级/多进程共享；② opaque handle + int 错误码（D109）天然支持 ABI 稳定；③ additive-only 与既有向后兼容纪律一致；④ Unix soname 惯例，集成方熟悉。

**影响**: 车端镜像按 soname 装载；SDK 升级 MINOR/PATCH 可直接换 .so；破坏性变更走 MAJOR + 迁移指南；cbindgen 导出面受控。

## D242: link IPC 传输底座 — iceoryx2 + FrameBus 薄层 (2026-08-14)

**决策**: link IPC 的 SHM 传输底座采用 **iceoryx2**（crates.io 0.9.3，锁版本），**FrameBus 作为其上的薄层**（latest-frame 覆盖语义、topic 命名 `camera/*`、FlatBuffers 帧元数据、ACL 强制点、能力令牌 attach）。自研仅作回退备选（非单行道）。

**Spike 实证**（/tmp/opencode/shm-spike，1080p I420=3,110,400B，两进程零拷贝，纯丢弃）：
- 零拷贝成立：iceoryx2 `loan_slice_uninit`+`write_from_slice`+`send`，订阅方 `&*sample` 读 SHM 视图
- 稳态延迟 @~100fps：iceoryx2 avg 0.98ms（min 0.32/max 2.4）；自研 avg 0.36ms（min 0.25/max 1.7）
- 吞吐：iceoryx2 burst 684 MB/s / 220fps；pacing ~300 MB/s @100fps —— 对 30fps 遥操作（33ms 帧预算）绰绰有余
- 性能非决定因素（两者都达标），选型看功能/维护

**原因**: ① iceoryx2 白给最难最易错的部分——零拷贝 SHM 管理、无锁队列、**服务发现/注册/活性**（正是 D235 的 Registry）、多订阅者 fan-out；② 契合 C11/C18"成熟方案优先"与 D235（去中心化发现）；③ C/C++/Python 绑定现成，利于 ROS/多语言节点；④ 权限本就要自建（与底座无关），FrameBus 薄层承载 ACL/令牌。

**风险与缓解**: pre-1.0 API 可能变 → 锁 0.9.3 + FrameBus 薄层隔离；引入 ~40 传递 crate → cargo-deny 审计；latest-frame 需适配（iceoryx2 默认队列/buffer → buffer_size=1 或薄层取最新）；不合适则回退自研（spike 已跑通）。

**影响**: Phase 1 link IPC 落到 iceoryx2 底座；FrameBus/Registry/ACL/能力令牌为其上薄层；iceoryx2 纳入依赖审计。

## D243: link 帧元数据 — 定长 LE + format/version，FlatBuffers 推迟 (2026-08-14)

**决策**: link IPC 的 `FrameMeta` 采用**定长 LE 编码**（seq/width/height/**format**/version/is_keyframe/ts_mono_ns/ts_epoch_ns），**FlatBuffers 推迟**（跨语言需求真正出现再上，靠 version 字段兼容演进）。

**原因**: ① YAGNI/ponytail——MVP 仅 Rust 内消费，定长 LE 最简单、零依赖、零解析开销；② 补齐审核发现的 **format（像素格式）+ version（元数据版本）** 字段（原 plan/spec 缺失，订阅方无法解释 payload、无演进位）；③ FlatBuffers 的价值在跨语言（ROS C++/py 消费，D236），届时再引入不迟；④ 此为对 D242"FlatBuffers 帧元数据"字面的**有意偏离**，按 C9 记录为决策。

**影响**: FrameMeta 定长 LE 含 format+version；跨语言 ROS 消费者按定长布局解析；未来上 FlatBuffers 时靠 version 字段平滑迁移。20-sdk-api-contract §3 与 21-link-ipc §4 同步（FrameStream 已改 latest-slot）。

## D244: SignalClient 连接面 — connect(url, psk, room_id, role) + broadcast events (2026-08-14)

**决策**: link Phase 1b 的 WS 信令客户端采用 **connect(url, psk, room_id, role) → SignalSession** 形态；
`SignalSession::{events()/send()/room_id()/close()}`，事件走 `tokio::sync::broadcast`（`SignalEvent` 派生 Clone）；
复用 common crate 的 `SignalingMessage`/`PeerRole`（与 host/client 同协议），新增 `LinkError::Signal` 变体。

**原因**: ① 单层会话型 API（D224）在连接面上的具体化——把 WS 生命周期封装为 session，用户只拿 receiver + send；②
复用 SignalingMessage 避免第三套协议（host/client/server 已用），Phase 2 信号中继可直接对接；③ broadcast 天然支持多消费者，
future（断线重连/多路订阅）无需改 API；④ connect 内完成 PSK→Error{code:0}→RoomJoin→RoomJoined 握手，失败返回明确的 LinkError。

**影响**: SignalClient 是 field/deck/client SDK 的信令基座；PSK 凭据从配置/环境注入（不硬编码）；mock WS server 测试模式
（tests/signal.rs）可复用到其他 SDK 的信令测试。

## D245: deck Recorder — FFmpeg 直依赖 + copy_parameters_from_context + µs time_base (2026-08-17)

**决策**: deck 的 Recorder 直接依赖 `ffmpeg-the-third 6.0`（与 codec 同版本，单 ffmpeg-sys 防双符号冲突），
不经过 codec 的 Encoder facade；流参数用 `copy_parameters_from_context(enc.0)`（含 SPS/PPS extradata，
手动填 codecpar 会 codec_name=unknown）；time_base 用 1/1_000_000（µs 标尺）匹配输入帧 pts 单位。

**原因**: ① ffmpeg-the-third 6.0 支持 5.1-9.0（Linux pixi=9.0, macOS=8.1 双平台），5.0 绑定编译失败——
统一升级 codec+deck 单版本，避免双 ffmpeg-sys 符号冲突（PIT-71 教训延伸）；② ctx 被 `encoder()` consume，
官方 muxing.c 的 avcodec_parameters_from_context 不可复用 → 从 open 后的上下文手动复制；③ pts 是 µs（源帧
ts_mono_ns/1000），若 time_base=1/fps 会把 µs 当 tick → duration=117s 假时长（实证 PIT 记录）。

**影响**: deck 后续 record/playback 同构（demux/解码也走 ffmpeg-the-third）；codec crate 的 encoder/decoder
facade 仍是纯编解码（不吞 mux，D229）；后续如果 playback 落地复用同版本单 FFmpeg。

## D246: reasoning_content 处理 — supportsReasoning 标注 + 分层推理控制 (2026-08-17)

**决策**: ① 全局 OpenCode provider 配置中 5 个推理模型（premium-max/-1/-2, deepseek-v4-pro, deepseek-v4-flash）`supportsReasoning: false→true`——适配器据此后将 `reasoning_content` 解析为结构化 thinking part，而非摊进 content 文本；② fast 层 8 个 agent（librarian/explore/metis/sisyphus-junior/artistry/quick/writing/unspecified-low）显式 `reasoningEffort: "low"`；③ 项目配置 `compaction: { auto: true, tail_turns: 15 }` 保留最近 15 轮原文；④ metis models 列表 premium→fast 对齐；⑤ apiKey 改 `{env:NEW_API_KEY}` 脱敏。

**原因**: 推理模型双通道输出（reasoning_content 思考 + content 答案）与对话历史只认 content 的矛盾（转换机制）；OMO 多 agent 混合模型（6 模型 1024K）放大上下文爆炸 + 格式串扰 + 错误锚定；`supportsReasoning: false` 与 OMO 层 `reasoningEffort: "high"` 配置直接矛盾（根因）；fast 层无 reasoningEffort 导致网关默认全量 thinking 输出。

**影响**: 分层策略 "展示全量、存储分离、注入限量、按模型裁剪、续写特例"；后续若 session 存储仍无 thinking part（网关侧拼接 content），下一层修网关别名配置。配置生效需重启 opencode（启动时加载）。

## D247: C ABI 符号前缀 — ms_ 改为 mediaservo_ 全名 (2026-08-18)

**决策**: 绑定矩阵三 SDK（link/deck/field）的 C ABI 符号/类型/宏前缀统一为 **mediaservo_**（如 `mediaservo_field_push_connect`、`mediaservo_err_t`、`MEDIASERVO_FIELD_ERR_*`），废弃计划中的 ms_ 前缀（D109/D241 起草形态）。

**原因**: ① 唯一性——ms_ 与微软 MS_ 宏/毫秒/大量小库冲突，dlopen 场景（D240 deck-full.so OTA 插件）下同名符号可被 LD 抢先解析（正确性/安全问题）；② 品牌自描述 + 审计友好（`nm -D | grep mediaservo_` 一键区分归属）；③ 与 libmediaservo_*.so / MEDIASERVO_* 头文件 guard / mediaservo-* crate 全链一致；④ 行业惯例全部是品牌唯一前缀（gst_/av_/iox2_/livekit_）；⑤ 执行窗口：cxx/py 层未建、link-c/deck-c 未发布——pre-1.0 唯一低成本的改名时刻。

**影响**: C++ 命名空间用全名 `mediaservo::{link,deck,field}`（命名空间无运行期成本）；Python 类名对应；0.1.x ABI 破坏性变更（未发布 MAJOR，记录在案）；契约 §7 示例/22-field-guide 已同步。**执行纪律：仓级重命名必须在所有子代理完成后再做**（PIT-98：deck-c 代理将重命名误判为污染并 git checkout 还原全仓）。

## D248: C 头文件策略 — 手工维护 + nm 漂移门禁，cbindgen 押后 (2026-08-18)

**决策**: 绑定矩阵三 SDK 的 C 头文件（bindings/c/mediaservo-<sdk>-c/include/mediaservo/<sdk>.h + 共享 common.h）**手工维护**，配 `scripts/check-abi-drift.sh`（nm/readelf 导出符号 ↔ header 声明集合对照，pixi task `abi-drift`）作为 CI 门禁。cbindgen 不引入（押后至头文件纯化为纯签名投影时再评估）。

**原因**: ① 头文件是"契约型"而非纯签名投影——含审核 R2 生命周期/线程契约注释、`#pragma pack(1)`（cbindgen packed 支持有限）、`sizeof` 初始化宏、跨 crate 共享 common.h（cbindgen 单 crate 生成需复杂 include 处理）；② 函数面小（三 SDK ~30 函数），手工维护成本低；③ 主流对照：iceoryx2 用 cbindgen（其头是纯签名投影）而 livekit C++ API 层/Arrow C Data Interface 均手工（契约型）；④ L2 漂移门禁比 cbindgen 更直接——头文件含 C 专属内容，生成+手工合并维护成本更高。修订 D227"-c（cbindgen 生成）"字面取向。

**影响**: 头文件必须随 ABI 变更 review（git diff = ABI 变更记录）；新导出函数必须同步头文件（drift 门禁强制）；cbindgen 迁移路径保留（iceoryx2 模板在 .refinfo）。

## D249: Node 绑定路线 — napi-rs 直绑 Rust（livekit 同构），非 FFI (2026-08-18)

**决策**: Node.js 绑定采用 **napi-rs 直绑 Rust SDK**（`bindings/node/rust/mediaservo-node`，napi 3 cdylib → .node），TS 薄包装层 `lib/index.mjs`。否决 koffi/ffi-napi（FFI 加载 .so）首步。

**原因**: ① livekit 实证（.refinfo/livekit-rust/livekit-ffi-node-bindings + node-sdks/livekit-rtc）：Node 生态用 napi-rs 编译 .node + 独立 TS 包装层（ffi_client/async_queue 模式），非 FFI 动态加载；② **Node 单线程事件循环使同步阻塞 C ABI 首步不可行**（connect/publish 阻塞 = 冻结进程；ctypes 在 Python 可行因多线程）；③ 与 README 技术栈承诺（napi-rs）一致；④ 绕 C ABI 分层代价被 livekit 先例接受（napi 绑 Rust ffi 层）。

**影响**: node 走 Rust async API 面（与 pyo3 二步同位置）；C ABI 面不变（C/cxx/嵌入式契约）；napi 平台二进制按目标系统编译（conda libstdc++ 6.0.35 vs 系统 6.0.30 → LD_PRELOAD 或平台编译）。

## D250: C++ 绑定完全迁移 tl::expected — C++11 硬约束裁决 (2026-08-18)

**决策**: C++ header-only 绑定（bindings/cxx）的 Result 完全迁移为 `tl::expected<T, Error>` alias（原生 API：has_value()/value()/error()/value_or()，无 operator bool，误用抛 bad_expected_access），vendor 1.2.0（CC0）至 `mediaservo/3rdparty/tl/expected.hpp`。执行计划: docs/superpowers/plans/2026-08-18-cxx-tl-expected.md（单 commit 5d0aa5c）。

**原因**: ① **C++11 起步可用为硬约束**（用户；车端嵌入式旧工具链）——手写 std::variant Result 是 C++17（-std=c++11 编译 38 错误实证），tl::expected C++11 全绿（0 错误实证）；② C++11 手写替代（aligned_storage/union）= 重造轮子（C18）；③ 零真实消费者 → source-breaking 可接受（D241 只锁 C ABI）；④ 完全迁移优于兼容层（"半迁移比不迁移糟"——integration 视角）；⑤ 未来 Jetson 编译器升级 → 一行 swap std::expected。

**影响**: 契约变更（误用异常 logic_error → bad_expected_access，catch(std::exception) 兼容）；error() on success 为标准 UB（旧手写防御抛被标准替代）；契约测试 test_result_common.cpp 为 std::expected swap 回归锚；三头+测试全站 -std=c++11 门禁。

## D251: G3 舱端分级授权 — 账号 JWT 复用 + 急停经信令强审计 (2026-08-19)

**决策**: ① 舱端操作员账号 = accounts.yaml 注册表 + POST /api/auth/login 签发 JWT
`{sub, role, vehicles, iat, exp}`，**复用 admin_jwt_secret/HS256/既有 JwtAuth 中间件**
（D-H11 选项② 最小实现）——不引入第二套签名体系；② **急停命令经信令转发**（新增
EmergencyCommand 变体）而非 P2P DC——强审计要求"谁/何时/哪个车/什么命令"全量留痕，
P2P 流量服务端不可见；底盘/云台常规控制仍走 P2P DC（协商期按角色授权 = 强制点）；
> **修正（2026-08-25, 用户决策）**: P2P 直连 NAT 不可达 → **全 SFU**——媒体+控制全部经 mediasoup；
> 控制 DC 走 SFU data 域（H1, Phase B 待办）；RoomType 仅 DeviceStream；网关 Sdp 按房间路由（无 p2p_owner）。
③ 授权矩阵为纯函数层（roles.rs）+ SessionIdentity 三态（Device/Account/Legacy），
仅账号与设备会话启用强制（PSK legacy 部署行为不变，additive）。

**原因**: ① 已有 admin JWT 体系（bootstrap token + 中间件 + /ws 子协议认证）零改造复用；
账号与 admin 同 secret 同算法 = 运维面最小；② 急停是唯一必须强审计的命令，信令转发
同时解决"多舱端并发急停可见性"与"DC 未建立时急停可用性"；③ 矩阵纯函数层使全组合
测试无 mediasoup 依赖（原生可跑），WS/SFU 强制点为薄接线。

**影响**: 错误码 4011（未知角色）/4031（授权拒绝）; audit 事件 EmergencyCommand +
AuthorizationDenied（有界 256 环形缓冲 recent() 可查）; 车端 host-agent 需处理
EmergencyCommand 转发（H 阶段 host-emergency）; 状态/告警的 operator 消费端点归 H
（当前 status_registry 仅 admin API 读）。

## D252: 应用层品牌化机制（Brand）+ 固化边界（2026-08-21）
- **决策**: 引入 `mediaservo-common::brand`（env `MEDIASERVO_BRAND` > 编译期 option_env > 默认 "mediaservo"）；host/client/server 全部用户可见串（app 名/namespace/unit/device 前缀/帮助/面板标题）走 Brand；deploy/package `--brand` 参数化（build 组装物理改名——D3/T1 落地）。默认品牌映射 **legacy 串硬映射**（host-*/oxmgr-host-/ms-/mediaservo-host）——零行为变化
- **边界**: 🔒 固化 = bindings/*（C ABI 符号 mediaservo_* D247 + cxx/py/node + soname D240）+ wire 协议（信令/SFU/FrameMeta）+ crate 名；🎨 可定制 = host/client/server 应用层
- **原因**: 基石定位（第三平台静态链接/独立部署嵌入）——白标免 fork；"数据面固化/应用层可定制"显式化
- **影响**: Brand 三语义分离（product=CLI 名/display=产品展示/id=路径）；identity 设备前缀品牌化仅新 key（G2 配发需重注）；crate 名/bindings 不动——独立发布仍走 fork+D209
- **参考**: 计划 docs/superpowers/plans/2026-08-21-app-branding-customization.md；Momus 审核（HIGH-1 默认映射表/HIGH-2 23→24/HIGH-3 admin dist 编译期机制）

## D253: oxmgr 同目录发现接线 — 安装即用，免 export PATH (2026-08-21)

- **决策**: oxmgr 查找顺序统一为「host 二进制同目录（current_exe().parent()/oxmgr，D-H13 打包于 bin/）优先 → PATH 回落」——接线到所有调用点：host.rs cmd_oxmgr/run_oxmgr_in(None)/doctor + translate.rs oxmgr_apply/delete/list。deploy 打包 oxmgr 进 bin/ 使安装目录**零配置即用**（无需 export PATH）
- **原因**: ① oxmgr_path()/oxmgr_cmd() helper 早已存在（current_exe() 模式）但 6 个调用点仍 `Command::new("oxmgr")` 纯 PATH——同目录能力"存在未接线"（触达性 bug，非设计缺失）；② 发布壳消费方（MSRTC --pure-brand 等）期望「安装即用」，PATH 是交互文档约定，不应是运行前提；③ multi-instance 下同目录绑定实例自己的 oxmgr（C32 隔离增强）
- **影响**: host start/apply/monit/ps/doctor 全部零 PATH 可用；exe 同目录无 oxmgr 时回落 PATH（向后兼容）；D-H13 打包语义兑现

## D254: Server 构建双轨化（原生主 + Docker 兜底）(2026-08-26)

- **决策**: mediaservo-server 构建从「统一 Docker」放宽为「双轨」——原生编译为主路径（开发/调试），Docker 为发布镜像与 CI 兜底。pixi 任务：`build-server-native`/`check-server-native`/`test-server-native`（原生）；`docker-cargo.sh`（Docker 兜底）。
- **原因**: ① 主流生态惯例：mediasoup 官方 Rust 绑定 = 原生 runner 进程内 meson（同架构）；livekit/Deno/Bun/Zed 均原生构建优先，Docker 仅发布；② 本机实证（T5 模式①✓）：target/server-native 有产物；③ 裸机多 IP 公告 = run server --native（PIT-143 完整路径，sfu.rs 全具体 IP）；④ Docker 兜底保留：CI 环境依赖一致性、macOS/Windows 开发者统一、发布镜像构建。
- **参考**: mediasoup-rs（原生 meson wrap runner）、livekit-server（原生构建）、Deno/Bun（原生编译优先）、Zed（原生 Rust 构建）
- **影响**: ① 开发者可用原生编译快速迭代（秒级 check vs 分钟级 Docker）；② 多 IP 公告在 run 阶段生效（sfu.rs bind 全具体 IP）；③ CI 保持 Docker 兜底（依赖一致性）；④ meson wrap 首次需联网（离线前提是首次构建成功后缓存命中）
- **来源**: 用户显式批准（2026-08-26 three-mode-build T6）+ mediasoup/livekit/Deno/Bun/Zed 调研 + T5 实证
> Duplicate-topic note: D255 records the same 2026-08-26 native + Docker dual-track policy; keep both for history, cite either.

## D255: C13 双轨化——原生主路径 + Docker 发布/CI 兜底 (2026-08-26)
- **决策**: C13 "server 统一 Docker 编译"放宽为"原生 + Docker 双轨"——`build/check/test server --native`（pixi 工具链）为主路径；Docker 保留发布镜像（`--image runtime`）与 CI 兜底（`docker-cargo.sh`）
- **理由**: 主流生态惯例（mediasoup 官方 Rust 绑定即原生 runner 进程内 meson；livekit/Deno/Bun/Zed 原生优先）+ 本机已实证（target 有 mediasoup-sys 产物；wrap .wrap 文件指向外部 URL 首次需联网，非 vendored）
- **影响**: 裸机多 IP 公告可用（多 ListenInfo 仅裸机生效）；dev 同机 host hairpin 可解；Docker 构建路径保持作为发布/CI 兜底
- **来源**: Librarian 调研（media-server 生态 + Rust 混合项目）；Momus 团队审核吸收 6 项 HIGH
> Duplicate-topic note: D254 records the same 2026-08-26 policy; keep both for history, cite either.

## D256: 默认 native 命令模式（不带模式=原生）(2026-08-27)
- **决策**: 用户裁决 B——"不带 mode 默认 native"；进程族命令（run/start/stop/status/logs/clean/restart）默认 native，容器/镜像全显式（--mode compose/--env/--image）
- **理由**: 避免默认 Docker 的隐藏依赖；与"原生主路径"（D255）一致；主流 Rust/media-server 项目原生构建优先
- **影响**: start/status/logs 翻转（原默认容器）；run 删除 --native 死参数；clean server 双清（native 产物+容器）；build server 默认 native
- **来源**: 用户决策 + 三模式构建团队评审

## D257: install→deploy 重构（无状态 build vs 有状态 deploy 分离）(2026-08-27)
- **决策**: `install` 命令退役（隐藏改名提示 exit 2，不 alias），职责分裂：
  - 无状态组装（拷贝布局）→ 并入 `build host`（`_stage_to_out` 物理改名→ out/ 交付布局）
  - 有状态部署（identity/oxmgr/systemd/env.sh）→ 新 `deploy host --prefix`（必填，防污染 out/）
  - `package host` 走 staging deploy 组装（host tar 恢复 D-H13 契约）
- **理由**: 主流 build/install 分离惯例（cargo/npm/pip/make）；CI artifact 化（只 build→out/）；install 名在构建系统误导（语义属 Ops 阶段）
- **影响**: `_derive_brand()` 唯一品牌来源；`install` 残留调用点 7 处迁移；e2e-install-host.sh→e2e-deploy-host.sh；docs/architecture.md 3 处；D252 品牌化描述更新
- **来源**: 用户讨论 + 4 角色团队审核（arch/cli/deploy-ops/docs）+ Momus HIGH 裁决 b（host 包内容契约）

## D258: server 默认配置路径改为 bin/../etc/server.yaml（相对二进形）(2026-08-27)
- **决策**: main.rs 默认配置从 `/opt/mediaservo/etc/server.yaml`（容器绝对路径）改为 `bin/../etc/server.yaml`（相对二进形）；`build server` 组装时生成 `out/server/etc/server.yaml`（accounts/devices 相对路径）
- **理由**: 直接跑二进制不需 --config；tar.gz 解压结构自然（bin/+etc/同级）；与 host 的 out/host/bin 对称
- **影响**: 容器 Dockerfile target entrypoint 改 `/usr/local/etc/`；run server 优先 out/server/bin/；accounts/devices.docker.yaml 去 docker 后缀（dev 占位模板历史包袱）
- **来源**: 用户决策（"默认改为上级目录下的 etc/server.yaml"）+ 现场实证

## D259: accounts/devices.docker.yaml 重命名去掉 docker 后缀 (2026-08-27)
- **决策**: `config/accounts.docker.yaml` → `config/accounts.yaml`，`config/devices.docker.yaml` → `config/devices.yaml`
- **理由**: 名字"docker"是历史遗留——文件本质是 dev 占位账号/设备模板，裸机 run 也用——名字误导；容器卷内已是 accounts.yaml
- **影响**: cli.py 4 处引用 + Rust 源码注释 + config/accounts.production.yaml 注释 + server.docker.yaml 模板引用
- **来源**: 用户识别（"为什么有 docker 字段"）+ 重命名后验证 admin 200

## D260: streams 编码参数配置面补齐 — encoder_backend/bitrate_kbps/keyframe_interval (2026-08-27)

**决策**: host.yaml `streams[]` 增加 3 个可选编码参数：`encoder_backend`（auto/software/hardware/nvenc/vaapi，缺省 auto）、`bitrate_kbps`（缺省 2000）、`keyframe_interval`（GOP 秒，缺省 2）。透传链：StreamConfig → streamer CLI（--encoder-backend/--bitrate-kbps/--keyframe-interval）→ field PublishOptions/PushConfig（能力已存在：SetEncoderSelector + max_bps/keyframe）。host.yaml.template streams 段补全字段注释（codec 可选值 vp8/h264/vp9/av1 + 各 backend 平台语义 + 示例块）。

**理由**: 能力链路（field 层）早已实现但 host 配置面断点（streamer 硬编码 encoder_backend="auto"）——使用者无法配置软编/硬编/码率/GOP。

**影响**: StreamConfig +3 字段（serde Option）；host-streamer +3 CLI 参数；oxfile 命令透传（有值才追加）；27 translate 单测全绿。

**警示（PIT-156）**: Jetson 上 backend=hardware/auto 会匹配 MMAPI AV1 编码器——codec 与 backend 组合必须验证实际编码（streamer stats codec 字段）。

## D261: host 接管品牌兼容 + 定位失败中止 (2026-08-27)

**决策**: ① `find_other_instance_dir` 品牌兼容（exe basename `-agent` 后缀匹配，PIT-155）；② 接管时 old_dir 定位失败 → 中止启动（提示手动停旧实例）——防新旧实例资源竞争（相机 EBUSY/iceoryx2 死节点/SHM 断链 → web 黑屏）。

**理由**: 品牌化部署（msrtc-agent）下原 "host-agent" 硬编码导致接管路径永远失效——y 接管不杀旧进程，新 start 清 SHM + apply 与存活进程混战。

**影响**: +3 单测（官方名/品牌名/非 agent 拒绝）；接管失败路径从"静默混战"变"明确中止"。

## D262: frontend-process-split — 前端进程分离 + feature 翻转 + oxmgr 同构管理 (2026-08-31)

**决策**：① Admin SPA 移出 server 进程：`admin-dashboard` 出 default features（默认构建=纯后端 API），
产物经 `build web`→`out/server/web` 合并树，由 Caddy（deploy/caddy/Caddyfile.native/split）托管静态 +
`@api` 反代；根 Caddyfile 保持全透传=模式② ingress/回滚资产。② D-2=B：host-agent `/ws` 直连 9800
不变，Caddy 仅收敛浏览器面（二期迁 A 前置=protocol_version+url 配发）。③ server 裸机/开发进程管理
**采纳 oxmgr**（Rust 单二进制，与 host 同引擎：C32 数据目录隔离/D-H13 锁定打包/startup 三端）；
systemd 仅作开机锚点；compose 轨道无 oxmgr。④ `msrtc-server` 单二进制双角色（Phase 6 落地）：
子命令管理面 + `run`=现 main（无参回落，既有直启链零破坏）。⑤ dev 闭环：`dev web`(vite 透传) +
`start --no-web`（caddy 缺失自动降级）。⑥ `/ready` 接入 worker_alive（liveness≠readiness，PIT-167 范围）。

**理由**：管理台为一等公民服务（视频会议/远程桌面路线）；C24 重编译绑架不可持续；分离钩子已在
（cfg feature/动态 location.host/compose proxy 现成）改动面最小；oxmgr 初版"Node 包"否决系误判
（PIT-169 同源文本）实证 Rust 后反转——同引擎复用 host 全部运维资产。

**影响**：C24 收窄至模式②；`run/start/stop/restart server` 将在 Phase 6 后退役→转发（C39 同待遇）；
PIT-163~169 本轮入档；Dockerfile/entrypoint setpriv 修复模式②可构建性。

**参考**：docs/plans/frontend-process-split/（主仓，含 Momus 审核修复轮）。

## D263: （占位）原条目从未写入、无代码引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H1）
## D264: （占位）原条目从未写入、无代码引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H1）
## D265: （占位）原条目从未写入、无代码引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H1）
## D266: 部署永不触发构建——部署是纯产物装配阶段，缺产物即前置失败并显式报错；装配走 BLOCKER-1 双源有序查找（target/ 新构建优先于已迁移树品牌产物）；host 实例归 oxmgr 接管，CLI host 包装命令移除（2026-08-31，前端进程分离簇；2026-11-13 依据 cmake/MediaServoAppTree.cmake:149,405、mediaservo.sh:748、scripts/e2e-test.sh:23、README.md:66-69 引用上下文补录，audit r42 H1）
## D267: （占位）原条目从未写入、无代码引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H1）
## D268: （占位）frontend-split-deploy.md:3 将其列为 D262/D266 相关决策，但原条目从未写入、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H1）
## D269: 品牌化统一收口——裸机物理二进制名 = 品牌名（2026-09-01，branding-completion）
- **背景**: D3 实施期引申"server/client 不品牌化"与三层口径矛盾（msrtc.sh L94 承诺品牌覆盖 server、主仓 README《品牌化边界》明文 msrtc-host/msrtc-server/msrtc-client、D262/commands.md 行文全用 msrtc-server）。
- **决策**: ① server 裸机物理名品牌化 `bin/{brand}-server` + 根级快捷 `{prefix}/{brand}-server` symlink（host 同构）；② `mediaservo-client` 移出 host 树（舱端工具不属车端部署树，`package host` tar 契约收窄；`stop client`/`build host` cargo 面不动）；③ `host-streamer` 兼容链退役（实证 install-host 时代防御冗余：oxfile command 全指 bin/msrtc-*，gateway src 字面量仅存测试；streamer 自报 src 改 app_prefix 运行时派生，默认品牌逐字节不变）；④ `build server` staging 仍落 cargo 名——品牌化归 deploy（D266 职责分层）。
- **三 BLOCKER 修复（Momus 审核）**: deploy 入口早守卫双探源（upstream→{brand}，免重 build 幂等）；`_derive_brand_server` 专用派生（env→目标树→源树三级回退 + 空 brand 防御断言）；oxfile 陈旧 command 检测（server 条目基名 ≠ 当前 bin → 删除令 init 以 current_exe 重渲染 + 手工 [apps.env] 重置警告）。
- **unit/namespace 澄清**: `server_namespace()={bin_prefix}server` 早已随 env 品牌隔离（磁盘实证 namespace=msrtc-server），非本变更新增；brand.rs 未动（SDK/绑定面契约不变）。
- **影响**: T14 手册/帮助面/指引文案二进制名品牌参数化；clean 品牌态双名+根链回收；生产 out/server 迁移 = 下次 `build:deploy server` 自动完成（改名触发 oxfile 重渲染）。

## D270: Web 端 SDK 化三阶段路线（Phase 2 正式化，2026-09-01）

**前提裁决（用户）**：产品线半年内有"在自己 Web 页里嵌实时监控画面"的真实场景 → Web SDK 从"投机"升格为正式 Phase 2 路线。

**路线（顺序即依赖）**：
- **a. 内包化**（play-layout-stats 落地后顺手，~0.5d）：`www/apps/admin/src/sfu/sfu-client.ts` → `www/packages/mediaservo-sfu`（pnpm workspace/turbo 现成），导出面 = 现 `SfuConsumerClient + onTrack/onStatus/onMetrics + StreamMetrics` 原样；VideoPlayer/Audio/Vehicles 三消费方仅改 import。
- **b. 谈判层债清缴（SDK 封版前置，独立立项）**：采纳 `mediasoup-client`（Device.load + rtpMapping，正统方案）替代浏览器手拼 SDP（PIT-173）→ server 侧需新增 RPC 式信令消息面（getRouterRtpCapabilities 等）= **WS 协议契约变更**，走 api-interface-design 向后兼容纪律，量级 2-4 天。最小修备选（若暂不动协议）：SDP 组装全参数化注入，浏览器零硬编码。
  - **协议面清单（2026-09-01 三场景分析补）**：`getRouterRtpCapabilities` + transport RPC（create/connect/ice candidates）+ **dc 协商消息**（SCTP 参数/stream id/label）+ **simulcast encodings 注入** + `setPreferredLayers`/priority + **speaker 事件广播**。
  - **验收面 = 三场景用例**（2026-09-01 裁决入册）：遥控=浏览器 DataChannel 命令往返（含 unreliable 模式）· 会议=simulcast 上行 + 消费端选层/降带宽 + 活跃说话人 UI · 远程桌面=浏览器 `getDisplayMedia` produce 转发 + native host 输入注入链路（被控端恒为 native，浏览器=操控位）。
  - **边界备忘**：TURN 穿透（coturn 部署项，非 SDK 职责）· MCU 混流归 deck · 录制归 deck · 公网时延为 WebRTC 物理属性。
- **c. 组件包**（b 后）：VideoPlayer/mini stats 卡/断联遮罩抽 `www/packages/components`，形态参考 LiveKit components-react 的 ConnectionProvider/TrackBundle 分层。
- **d. 发布**：私有 registry + docs + semver——触发条件 = 产品线接入排期确认。

**参考系裁决**：SDK 层对标 = `mediasoup-client`（我们 server 即 mediasoup，同生态官方用法，C18）；组件层 = `livekit/components-js` **只借形态不搬码**（LiveKit 私有信令协议锁进，不可复用）；`livekit/client-sdk-js` 仅借 Room 事件模型/ConnectionState 枚举/reconnect 退避形态（现 sfu-client 重连为 maxRetries=5 无退避，b 轮顺手对齐 C15 重试纪律）。
**否决项**：现在对外发布（移动靶期定契约）；把 PIT-173 手拼 SDP 直接封装发布（反模式焊进契约）。

**检查**：`grep -n "packages/mediaservo-sfu" www/pnpm-workspace.yaml`（a 完成后存在）；`grep -n "m=video 7 UDP" www/apps/admin/src/sfu/sfu-client.ts`（b 完成后应为 0 或迁移至包内参数化生成）。

## D271: package tar 版本顶层目录契约 (2026-09-02)
- **背景**: D-H13 原 host/sdk tar 内容按“前缀目录内容”设计，`tar -xzf` 裸解包会撒出 `bin/`、`etc/`、`identity.json`、`signing.pem` 和令牌；MSRTC 发布侧需要包名和目录名一致，并允许输出到主项目 `out/packages`。
- **决策**: `mediaservo_cli.py package` 支持 `--dist` 指定 tar/staging 输出目录；未传时仍默认子模块 `dist/`。所有 package 目标（host/server/bindings）统一以 `{brand}-{target}-{ver}/` 作为 tar 顶层目录；需要直接落前缀目录时用 `--strip-components=1`。
- **影响**: `e2e-package.sh`、Windows 验证清单和包内版本说明必须同步改为顶层目录契约；MSRTC 发布壳默认传 `--dist out/packages`，直接子模块调用保持原默认路径兼容。

## D272: producer 生命周期流粒度清理 = 网关 DownstreamGone 事件（2026-09-03, F1）

**决策**: 单 streamer 消亡（退出/crash/熔断）由网关在 local WS close 时向 server 上报 `DownstreamGone{peer_id, room_id}`（键=produce 消息自报实键，网关 upstream() 拦截捕获），server 按 (room, peer) 精确移除并广播 ProducerClosed；整车会话不断开。agent 断开反查保留为兜底（S3 场景）。三处清理路径统一走 `announce_producers_closed`（广播+owners 同步+StreamDestroy），`t4_gone_seen` 计数区分「T4 已清（正常）」与「注册链断（WARN）」。
**原因**: 子进程 RoomLeave 被网关设计性拦截（整车会话不因单进程离开而断）→ server 对单流消亡零感知 → 死 producer 永驻 + 浏览器假 LIVE（T1 实盘闭环）。事件驱动是 LiveKit/Janus/mediasoup-demo 共识；mediasoup worker→app 通知通道本部署静默（sfu.rs 自认），不能依赖。
**影响**: ① additive 协议（旧 server 解析失败丢弃=与无前行为一致）；② 上报键教训——信封 src ≠ 消息体 peer（PIT-178）；③ F1 只保证事件权威送达，浏览器「源离线」态与新鲜度兜底归 F2/F3 另轮；④ 消费端 restartStream 竞态窗口（closed 后仍能消费旧 producer 片刻）属 F3 面。

## D273: web play 三态契约 + 无限韧性（2026-09-03, W1-W5）

**决策**: 浏览器播放状态机收敛为互斥表达——`连接中…`（一切重试进行时：reconnect 无限指数退避 1→30s+full jitter + 轮次引擎 30s×3）/ `LIVE`（只绑媒体新鲜度，零增长 3 tick 即降级）/ `源离线`（链路健康但无新媒体；new_producer/producer_closed 唤醒重开预算，进等待前补发 room_join 拿 late-join 回放堵竞态洞）/ `连接失败`（红牌唯一合法源 = auth/授权/协议拒族错误码（S0.5 修订：以 sfu-client.ts `classifySfuError` 终局表为单一真源——现涵盖 4000-4003/4010/4011/4012[F8 拒控]/4101[协议拒低]，新增终局码只改表不改文）与用户主动动作）。非 auth 失败在任何预算下不得红牌。
**原因**: 压测实证 server 崩溃-复活（oxmgr 退避可达分钟级）后永久红牌 = reconnect 5×31s 预算 + error 无终态逃逸 + 一次性 watchdog 三层死锁。同轮弯路：connectAndDrive 探测 socket「双保险」实测引入新失败模式（删）——**先做最小直修再考虑保险，保险面自身是失败面**。
**影响**: ①server 新增错误码必须同步 classifySfuError 分类表 + roundtrip 单测（表驱动契约）；②watchdog/轮次引擎下沉 sfu-client，组件层零定时器——D270-a 抽包时三态契约随 API 文档外化；③旧 socket 摘 handlers 是消重连振荡的唯一正解（reconnecting 闩防并发）。

## D274: 弱网 QoS = stream_mode 三档 preset + min 地板双轴模型 (2026-09-04)
- **背景**: host 推流弱网帧率 30→<5 崩塌（实盘）。根因=DegradationPreference 从未设置吃默认 Balanced + min_bitrate 硬编码 None + ContentHint 无通路（取证链见主仓 docs/plans/qos-framerate-priority/proposal.md）。
- **决策**: 用户面双轴——`streams[].stream_mode: smooth|balanced|quality`（策略轴，ToDesk/RustDesk 同型产品概念）+ `min_bitrate_kbps`（地板轴）。捆绑：smooth=MaintainFramerate+Fluid hint+min400（max 不动）；quality=MaintainResolution+bitrate3000；balanced=全缺省=**现网逐字节零扰动**（缺省不调 setter，AD-6）。优先级 显式>preset，合并裁决唯一落 translate（AD-2：只有它区分"显式 vs 未写"；非法值 deploy 期拦截防 streamer crash-loop）。
- **AD-1 冗余轴删除**: 用户面不设 `degradation` 键——与三 preset 双射；"完全不降级"诊断需求出现时加 `stream_mode: fixed` 枚举值（纯加法）。wrapper 层枚举保持 4 变体完整（C18 原语不裁剪）。
- **实现**: mediaservo-webrtc `sender_set_degradation_preference`（**RtpParameters 级**非 per-enc，PIT-76 保真往返，零 vendor C++）/`sender_set_content_hint`（media_to_video）→ field PushConfig 三内部字段 → host translate/streamer。
- **否决**: 应用层 stats 轮询控制器（webrtc-sys 无 BWE 回调，重复造 libwebrtc 环）、simulcast/SVC（单目标 produce 架构级 YAGNI）、牺牲顺序表配置（三段仅末段可配，半数排列非法=假灵活）。
- **数值锚定**: RustDesk base×ratio（1080p 2073×{1.5,0.67,0.5}=codec.rs:893-925）→ quality 3000/min 400 落其体制；Moonlight/Parsec 码率先降=引擎第一级不可配之佐证。
- **实证 (2026-09-04)**: 100k 紧天花板三组判别——A balanced 320x180+fps29 抖动 / B smooth **480x264@30 全程钉满** / C quality **720 死保@17-21 掉帧**；撤激励回升 720p；test3 码率顶至 bundle 3.0M 上限；H1(5s)/H6(20s)/e2e_sfu 4/4 回归全绿。netem 变体因 ubuntu:22.04 无 iproute2 未跑成（PIT-184），真机复杂内容（相机）下 A/B 帧率差将进一步拉开（合成内容 QP 不饱和逼不出 balanced 降帧分支）——Jetson 实机复测挂后续。

## D275: 房间生命周期两判据化（PIT-183 根修，router-destroy-guard）(2026-09-04)
- **决策**: WS 视图（RoomManager）与转发面（SFU Router）生命周期解耦——销毁决策全部收敛为 sfu.rs 顶层两纯函数：`should_teardown(room_removed, has_producers)`（leave 路径连坐拆除守卫）与 `should_deferred_cleanup(room_gone, has_producers)`（announce_producers_closed 尾部补毁 registry/owners）。新 API `SfuManager::room_has_producers`（stub 恒 false=行为等价）。
- **理由**: 多流拓扑下 stream 房间 WS 成员只有消费者（producer 宿主挂 gateway 会话房间），"last WS peer left"不再蕴含"无人推流"；连坐毁 Router 制造 producer 黑洞（PIT-183）。真销毁时刻=producer 全灭，由 SFU 内建 peers-empty 自毁链 + announce 统一漏斗（F1/D272 遗产）收口，无第四路径（Momus 实证 admin DELETE/优雅停机均安全）。
- **取舍**: B 案（producer peer 计入房间成员=动 gateway 房间语义）否决；C 案（host 侧 RTCP 超时自愈）留作 worker 崩溃类静默死的全场景兜底另案。owner 延迟保留顺带修复"消费者清零→设备重 produce 失主"的潜在门缺陷（:537 produce 门依赖 room_owners）。

## D276: sfu/stats 观测面契约——列表模式 + ICE tuple 活性谓词（weaknet-harness T1/T2）(2026-09-07)
- **决策**: `/api/admin/sfu/stats` 无 query = 列表模式（`?room=` 过滤），条目携 transport 级观测
  （local_port/remote_ip/remote_port/fractionLost f64/BWE）；「表内即活」谓词 = **ice_selected_tuple 存在**
  （closed() 与 stats 可达均实证不可信——UDP transport 服务端永不判死）；per-ID 模式出入参不动，
  400 语义收缩为双 id 歧义；WebRtcServer 固定单口下 **remote_port 是流级唯一可辨键**。
- **理由**: 弱网定向（--stream）与泄漏观测都需要按流 transport 视角；原端点按 mediasoup 随机 id 单查、
  无流名索引，日志反查不可脚本化。explore 幻觉两轮（rtc_*_port 配置键/端口段模型）由 Momus 二审钉正：
  配置面零新增键、端口走运行时观测（C20 以更严格形式满足）。
- **参考**: foxglove netem 工具链（活性探针降形为 leaf 计数）/ mediasoup 3.15 twcc 语义 / PIT-185。
- **后果**: consumer 断连泄漏行在老化窗（~90s）内仍可能入表——remote_port 判空兜底；根因修见 PIT-185 另案。

## D277: weaknet-agent 形态决议——双端面单二进制 / 零 bash / 腿定义表 / 安全栈 / watchdog 协议（2026-09-08）
- **决策**: 弱网模拟收敛为 `crates/mediaservo-weaknet` 单二进制两张脸——**server 面**（CLI + serve 控制面
  [axum, REST 全 query 化, SSE 2s 状态帧=spec/scope/expires_at/job/tc/streams(kbps=stats byte_count 差分,
  首点 null≠stale)/ev 有新才带] + rust-embed 三栏面板[零构建链,uPlot 1.6.32 vendored]）与**车端面**
  （up/down/watch 别名 + weaknet.yaml iface/ports 枚举 + aarch64 scp 单文件，部署名 msrtc-weaknet）。
  bash 工具面（weaknet.sh/probe.sh）T10 起 git rm，职能全量接管——双向兼容工程整体取消（单写者语义）。
  **dir 腿定义表**为第二真值源（Media=本地口单 match/Stream·Device=有序对单 filter 双 match AND；
  缺省 both=折半基准，单腿=全额；物理 dir=in 走 ifb 镜像）；**§ifb 合同**（link-up 步必含、teardown
  计划入 state 含通道、探测先读后探防拆活会话、ifb0 leaf 计数非零=真穿过铁证）；**serve 安全栈**
  （Host 白名单恒开+bind 门槛+SSE query-token 唯一豁免+token≥128bit+scenario basename）；
  **watchdog 协议**（__watchdog 自 re-exec+process_group(0)+pid/starttime 双证+ENOENT 幂等+sidecar
  三层兜底）；**scenario job 独占双层**（state.job 旗标+每步瞬持锁，防 step 全量重放静默覆盖，
  陈旧=属主 starttime 判亡自清）；aborted 剧本 judge 判据作废（aborted_in_timeline helper）。
- **理由**: 双端面=平台需求（server 按流/设备含上行、车端 radio 真值+F1 转正）；零 bash 消灭语义漂移
  风险源与最重成本块（互操作矩阵）；评审链（team-mode 四方 44→22 簇 + Momus R3 3B→[OKAY]）实证所有
  钉死项均为假绿/黑洞/自锁类的抗体。capability 灰显诚实降级贯穿（dir_lo/ifb_ingress 探测如实上报）。
- **取舍**: reqwest 除名（feature 合并拉 openssl-sys=破零新增+交叉雷）→ 40 行 std 明文小客户端；
  ratatui 搁置（同前提）；「比 bash 更严」的 created_root 门控回滚为 bash parity（PIT-187 教训入册：
  移植语义先证原宽松为何存在）；进程级 SIGTERM 自杀测试不设（signal_hook 全进程广播=libtest 并发
  unsound）。契约源=主仓 docs/plans/weaknet-agent/（rev-2.2+）。

## D278: weaknet server 集成形态——装配/并管/入口三合一（2026-09-09, weaknet-server-integration）
- **决策**：mediaservo-weaknet 并入 server 交付树三形态收口——①build 最前装配（mediasoup 连坐免疫）+deploy 双探源品牌拷贝（keeper 双名，brand 空无残名）；②oxmgr 簇第三兄弟 unit `weaknet-serve`（条件渲染钉 Rust render_oxfile——bin 在场才写；恒 loopback 恒无 --lan；statedir 单点 run/weaknet；SIGTERM 五步序②2s 预算超时弃 clear 交幸存 watchdog）；③Caddy handle_path /weaknet/* + header_up Host {upstream_hostport}（rebinding 防御职责转移 token 门——Host 门 curl 可绕本非实质防线）+ admin 侧栏 RequireAdmin 外链卡（探活 401/200-html/502|reject 三态，永不回传 token）。
  - **①′ 修订（同日用户二审）**：defaults.sources 收窄为**平台/调参键**（backend/width/height/fps/reconnect_ms）；mode/input 属**源身份**必须逐条目——公共化会令新源忘配身份时静默错形态（全局 generator 下新相机漏写 mode → 彩条顶替真实画面）。backend 经用户裁决**保留**（整机同后端是合法公共语义），注释钉预留位（mipi 接线时条目+公共层一并生效）。deny 负例测试焊死原则防回流。
- **边界**：面板 token 与 admin JWT 互不打通（RequireAdmin=UX 非安全边界）；撤网正确性不依赖优雅退出；车端面/模式②/根 Caddyfile 不动；package 含 weaknet（server=台架裁决）。
- **教训钉**：Caddy 2.9.1 无 `uri replace_prefix`（实测指令真伪要跑）；同机 localhost 验收会掩盖 Host 门 403（LAN-IP 双形纪律）；"自动化绿≠人可用"（gate 无输入框=人肉断头）；门禁 grep 自身可造假绿（cd 语境）。
- **评审链**：四席对抗（~40 簇）+ Momus [OKAY]（3 MAJOR/10 MINOR）→ rev-2.4；证据 docs/plans/weaknet-server-integration/（主仓）。

## D279: CHANGES.md 自动生成随发布包——方案 B（2026-09-10）
- **决策**：package staging 装配调 `_write_changes_file()`（host/server/sdk 单点接线），git log subject 机械分节 breaking/feat/fix；**chore/docs/refactor/test/ci 全丢弃**（裁决：消费方只看行为变化，全量去 git——不养第二份噪音文档）；空节省略、三节全空不写文件；任何降级 WARN 不阻断打包（宁缺勿断）。
- **否决 A**：手写 CHANGELOG.md 腐烂率高（tag=0 + v0.1.8.2 漂浮号实证"人肉记得"链已漏，C43 同类漂移面禁再养）。
- **配套**：e2e-package host/sdk 清单断言 +README 包内容注记；D-H13 version.txt 管机器配对、CHANGES 管人读面，不重叠。
> Superseded by: D280 (maintained CHANGELOG.md replaces mechanical extraction).

## D280: CHANGELOG.md 维护式人读日志（用户裁决，改判 D279 机械提取）
- **决策**：仓根 `CHANGELOG.md`（最新版节最前，中文消费视角）为发布日志唯一内容源；package 直拷为包内 CHANGES.md（全文不裁剪）；bump 提交必同笔补版本节（**AI 起草、人过目**），CI fmt job 门禁「workspace 版本 ∈ CHANGELOG」焊死腐烂点；git log 机械分类器退役（_git_out 留守堡守卫）。
- **改判链**：D279 方案 B（机械分节+Release-Note 素材位）落地当日，用户裁决「changes 是给用户看的——开发者看 git log」→ 维护式。否决时担忧的人肉腐烂死穴由 CI 版本联动门禁消解；打包时调 LLM 仍否决（发布文档须确定性）。
- **锚定收益**：v0.1.1 起 bump→tag→package 正序有物理提交可打 tag（此前 0.1.1 为工作区漂浮态——C43⑧ 守卫实弹抓获后闭环）。

## D281: （占位）原条目从未写入——status.md:830 曾引用本号；编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## D282: host 流配置三层合并 + smooth fps 联动地板 + h264 默认根治（2026-09-10, host-stream-defaults）
- **决策**：① `defaults:{streams,sources}` 公共层，合并链 **逐条 > defaults > 内置**，两单点解析器（camera_configs/stream_configs）落地，下游无感；deny_unknown_fields 只加 defaults 子结构（顶层存量兼容键不焊）。② smooth 码率地板 = `(fps*100/30).max(50)`kbps（每帧字节恒定；15→50/30→100/60→200 无洞），host 裁决点计算（field bundle smooth min 400→None 职责移交）；地板链 显式>fps 联动>bundle。③ 缺省 codec vp8→**h264** + 真值表 `h264×backend∈{None,auto}→显式 software`（PIT-156 根治：h264 硬件路径本链路从未可用，auto 语义修正为"选已验证路径"；显式后端原样透传）。
- **升级警示（breaking）**：未写 codec 的存量流升版后 vp8→h264+钉 software——CHANGELOG 节随下次 bump 成文（素材=本单 Release-Note trailer）；out 轨实例 yaml 注释不含 defaults 用法（PIT-160 族手动 sync）。
- **实证**：T4 等价钉 A(逐条)≡B(上收) oxfile 逐字节等 + 特化 quality 精准落参；T5 200k 墙下 164kbps@30.4fps 钉住、720→540 让位、对照零连坐、保险丝到点自清（evidence/weaknet-100kbps-floor.md）。

## D283: 设备公钥指纹准入——secret 分发退役（2026-09-11, device-enroll）

- 模型：指纹 = signing.pem 派生 Ed25519 公钥（一钥两用，用户裁决 D-E1）；server 下发 nonce（一连接一用、5s 作废），host 签 `nonce‖device_id‖room_id` 应答，`verify_strict` 放行，统一防枚举 4010。私钥永不出机器。
- 两档准入：`ALLOW_DEV_ENROLL=1`（专网/开发）陌生设备验签即静默收录零人工；默认（生产）验签过 → pending（内存表不落盘 D-E5，验签败不入=防占位 DoS）→ web /devices 一键批准；批准后下次连接照常验签（D-E8：批准=政策门，possession proof 不豁免）。
- 过渡（D-E3）：secret wire 分支与 devices.yaml `secret_hash` 形共存一个发布周期；secret 形入册设备以 pubkey 形来连 → 拒 + 迁移指引日志（web 删除重录）。新版 host 不再发 secret。identity.json 新形状 `{device_id}`（旧文件可读）。
- 否决案底：纯硬件指纹白名单——嗅探=永久冒名且**不可轮换**（Apple UDID 废弃先例）；且各平台 serial 采集器比"读现成 PEM 派生公钥"更贵。serial 不采（hostname+device_id 够区分，D-E4）。
- 先例：WireGuard peer 公钥清单 / SSH authorized_keys / Tailscale 审批队列 / AWS IoT 证书注册。
- 证据：主仓 `docs/plans/device-enroll/`（三件套+evidence/V-matrix.md 4/4 PASS）；Momus 一轮 [OKAY]。

## D284: 执行序重排——cxx SDK+遥控链前置（2026-09-14, client-dual-form F10）
- **决策**: S 批（S0 协议协商→S1 host-controller SFU-DC→S2 client v2→S3 cxx 家族→S4 全链收口）前置；Electron/GUI 半区（原 P2′/P3′）后移。
- **理由**: 用户转向——舱端/车端 ROS C++ 消费者与遥控链路是当期交付主干，GUI 依赖 SDK 面完备后再动才不会双轮重复。
- **影响**: S0 的 protocol 协商是 S1/S3 共同前置；P2′/P3′/V 保持顶层长期态。
- **参考**: docs/plans/client-dual-form/PLAN.md §2 F10 / §11。

## D285: CHANGELOG 目标标记 + 发布机械切片（2026-09-14, F11, D280 增量非替代）
- **决策**: 仓根 CHANGELOG.md 单真源不变（D280）；**每个条目追加 scope 标记**，词表 {host,server,sdk-field,sdk-client,web,protocol,ipc,deploy,package}；发布打包期按 targets.toml 的 scope→target 映射**机械切片**出包内 CHANGES.md（无标记条目 loud 警告并全量入包，不静默丢）；git-cliff 仅本地草稿位，打包链零 LLM（确定性纪律保留）。
- **理由**: 「changes 给用户看」与 per-target 发布诉求并存——单源不破、切片可复算。
- **影响**: CI fmt job 加词表合法+覆盖强制（V 批落码）；S5 起首批入标记（本批 Unreleased 回填）。
- **参考**: F11 裁决 + D280（维护式改判判例）。

## D286: SDK 交付成对——sdk-field / sdk-client（2026-09-14, F12）
- **决策**: 交付面=两份用户包成对：**sdk-field**（设备/生产者半区←mediaservo-field：组件化 {link 轻组件禁 ffmpeg 依赖面, media 全家桶, py, node}+manifest+组件独立可用冒烟）与 **sdk-client**（消费半区←mediaservo-client，S3 cxx=其首成员）。行业词 vehicle/cockpit 命名被裁（边缘/监控/机器人消费者同样装包）；`bindings` 目标更名 sdk-field（一周期 alias）。**进包≠公开面**：codec/webrtc/media 内部层可在包内非导出 target。C43 版本源改判（交付 crate 独立版本）连带在册。
- **理由**: F6 牌位镜像（mediaservo-client=SDK 正名），半区切分经 targets 映射表——新增半区=加数据不加代码。
- **影响**: V 批 targets.toml/manifest/发现机制（CMake config/pkg-config/wheel/npm）全按此形派生。
- **参考**: F12/F6 裁决、09-14 X/Y 冲突终裁记录（status）。

## D287: C4 修订——host/client 对称模型扩展至 SDK 语义（2026-09-11, F7 连带）
- **决策**: C4 的 host(被控/推流)↔client(主控/拉流) 对称在 SDK 域展开：**client = 消费端/参会者 SDK**（拉流为主 + 会议对称角色 + 遥控能力位），非"主机客户端"歧义义；AudioSession 归 client v2（F7）即此语义的落地件。host 侧对称保持推流/被控/设备身份（D283 入册主体）。
- **理由**: client 牌位横跨二进制（拉流端）与 SDK（舱端消费）两域，不修订则"client=桌面 GUI 全功能应用"旧注记与 sdk-client 交付面持续互相误导。
- **影响**: README 架构图 Client 行注记、sdk-client 命名（D286）、host-audio P3′ 迁入 client 的边界判定。
- **参考**: C4 原文（conventions）、F7 裁决。

## D288: e-stop 签名 R-B HMAC 中间态（2026-09-15 执行账, S4/a4+T3.5；D289 顺延）
- **决策**: e-stop 族命令强制 **HMAC-SHA256(sig)**——预共享密钥 `MEDIASERVO_CONTROL_HMAC_KEY` 车舱同值（CommandPolicy env 驱动；未配 key=迁移放行+WARN，配后无签/错签拒执+错误回执）；ControlAudit WS 审计副本 best-effort（主落点=车端 actuation act-then-audit）。**D289 位本预留给 F13 写回，但 F13/D273 修订已于 S0.5 笔实际完成——F13 不重复入册，D289 顺延为 e-stop 威胁模型裁决案（P3′ T3.5 Ed25519/PKI 案）**，杜绝幽灵号脱节。
- **理由**: 舱端设备公钥注册面不存在（D283 入册主体=车端），Ed25519 验签无锚；HMAC 防本地注入/伪造（FrameBus/IPC 面），无不可否认性——威胁模型升级留 P3′。
- **影响**: sig 为 additive 线形（旧端忽略=其 estop 被新端拒=版本墙非破坏）；L1 双语言 canonical 钉；跨会话 stale ack 观察项挂 S4′。
- **参考**: S4 evidence/s4-estop-audit.md、席3 安全评审（09-14 团队轮）。

## D289: （占位）原条目顺延未写（本文件 859 行有解释）——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## D291: 免账号客户端凭证 = API-key 换短 JWT + 设备公钥链分层（accountless-client-auth，2026-09-28）
- **决策**: 舱端/三方集成用 `POST /api/auth/exchange {key_id, secret}` 换 `{sub:"apikey:<id>", role, vehicles, exp≤TTL}` HS256 JWT（admin_jwt_secret 现签，`/ws` 与 REST 门零改动）；边缘设备用 D283 Ed25519 公钥链（client `identity_dir` 接线）。客户端自签（签钥下放=可伪造全权）与不透明 key 直传 WS 两案否决。
- **理由**: 测绘实证 server 授权只看 SessionIdentity 枚举——JWT 验签不依赖账号存在，换签发源即可（改动面最小）；LiveKit apikey/apiSecret 业界同型。吊销粒度=删 key 挡新发 + 已发 JWT 至 TTL（不建 revocation 表，YAGNI）。
- **配套（完成判据）**: T0 fail-closed——坏/过期 JWT 直接 4013 断连（旧形回落 PSK 且 PSK 对=Legacy 矩阵全旁路，免账号会在此变免鉴权）；三面终态族同步（Rust error 族/TS 分类/D273 文档）。/api/rooms 授权同源读 claims（本批活体抓出的副作用修复）。
- **参考**: LiveKit AccessToken · Agora RTCToken · mediasoup-demo（auth 归应用层）；计划=主仓 docs/plans/accountless-client-auth/。

## D292: wire-compat-governance — four-plane compatibility governance (2026-10-14, user-ratified; codified as C50)
- **Decision**: cross-end (host/server/web/SDK) compatibility is arbitrated per plane —
  P1 signaling WS = integer dialect negotiation (min-clamp, reject-low explicit 4101);
  P2 media negotiation = capabilities content negotiation (no version numbers, no
  hand-built SDP, C18); P3 IPC/SHM = FrameMeta WIRE_VERSION hard gate + same-machine
  whole-tree pairing (no rolling compat); P4 SDK ABI = soname major + manifest tuple.
  Gates read negotiated>=N only, never pkg_version (I5). Three hard additive rules
  define the safe class; MIN_SUPPORTED=1 permanent (legacy-shape removal = user special
  ruling + semver major + ⚠ section; removals already adjudicated, e.g. C44/D-E3,
  survive the default); announcement lanes keyed on release EVENTS with the
  behavior-identical same-release bridge form legal (S6/D240 precedent); security
  direct lane = user ruling + same-commit exploit rationale + exempt from announcement
  timing and semver major; golden-vector JSON diff = review surface, dual-language
  replay tests = the enforcer (no separate machine arm); design forbidden zones =
  parallel version endpoints / per-feature flag matrix / media-plane versioning, each
  with a stated reopen condition.
- **Alternatives rejected**: pure changelog notification (zero runtime defense);
  pure version negotiation without declaration/announcement surface (ops blindness —
  the same-day i18n wording switch silently broke operational greps as live evidence);
  Kafka KIP-588 feature-level matrix (scale mismatch, three-endpoint product);
  Docker/Matrix dual endpoints (rejected twice, F13-D 09-14 + mainstream scan 10-14).
- **References**: C50 (conventions, full text); main repo
  docs/plans/_archive/wire-compat-governance/PLAN.md (R1-R12 ledger, 4-seat team
  review record); gates = scripts/gate-wire-changelog.sh + scripts/e2e-compat*.

## D293: SDK artifact ABI compatibility baseline (doc 25; 2026-10-15, rulings #1-#11 user-ratified)
- **Decision**: C++ runtime never crosses the C ABI boundary as a dynamic conda dependency —
  bindings .so statically embed libstdc++/libgcc (`-static-libstdc++ -static-libgcc
  -Wl,--exclude-libs,ALL`, house precedent node build.rs/deck-c build.rs) + per-object-file
  version-script whitelist (global: mediaservo_*; T2 is T1's HARD prerequisite — 329 shared
  cxxbridge1$ exports between client/field = ODR risk, not hygiene); export closure keeps
  libc-level DT_NEEDED only; glibc ceiling governed by build environment (conda sysroot 2.28
  today — pin it; focal release container = declared ceiling), not by toolchain age
  ("floor = artifact property, measured by scan, never by downgrading compilers"); per-family
  support matrix: x86 bare-metal focal+ / Jetson JetPack5 system-toolchain (C23, status quo)
  / server container-self-contained / Python wheel = FFmpeg+bundled precedent (C44).
- **Second-round deltas (rulings #9-#11, 2026-10-15 walkthrough A/A/A)**: doc25 converts to
  English (C51 first enforcement case); FFmpeg closure for deck/field rides INSIDE the package
  with `$ORIGIN` runpath rewrite at staging (wheel precedent moved to the .so surface —
  implements §7's "deployment package carries it" finally); gate extends: scope += link.so,
  bullet-4 = recursive NEEDED closure + RPATH whitelist (absolute build-machine paths = red),
  version strings derived never hardcoded; english-guard gets LC_ALL pin + all-gates hard duty.
- **Forbidden**: static-linking glibc (NSS iron rule); host-provides-FFmpeg posture (violates
  no-host-modification goal §2); interim $ORIGIN runtime bundle before T8 fleet probe (masks
  gate evidence; trigger = T8). Design ledger + tasks T1-T15 = docs/modules/25-abi-baseline.md
  (§8/§11); supersession of earlier attribution (local libwebrtcsys-cxx.a carries the refs,
  upstream libwebrtc.a = 0) already corrected there.

## D294: ABI recipe + decode-sink contract shipped in-tree (2026-10-15, consumer-side session; commits 721f47c..9c6745a)
- Implemented per doc25 §5/§8: **T2** (per-.so `mediaservo_*.map` export whitelists — field's bare `mediaservo_last_error` stays visible), **T1** (statically vendored libstdc++ via compiler-probed `<CC> -print-file-name=libstdc++.a` absolute path — see PIT-227; the node/deck-c "static" precedents never actually worked), **T9** (node build.rs cfg-gate + probe recipe; README win-64 retracted per ruling #6), **P1 decode-sink contract** (vendored binding exposes stride/geometry on PlanarYuv8Buffer; sink copies stride-aware rows at RENDER dims, bulk path only when the buffer is compact — fixes the 960x540 full-frame chroma corruption; proven by SMPTE-bars loopback: garbled pre-fix, clean bars post-fix).
- Gate state at ship: all four `.so` UND GLIBCXX/CXXABI == 0, dynamic NEEDED libstdc++ gone, glibc ceiling 2.28 unchanged. Execution digest + open tickets live in `docs/handoff-2026-1015-abi-exec.md`.
- NOT done (stays in the T1-T15 ledger): T3, T5 wiring, T10 (guard fix + wire after T15), T12, T13, T14, T15. Known adjacent defect: `p2p_codec_e2e` is fake-green (received==0 still passes) — separate ticket, do not trust it as a codec regression gate until fixed.

## D295: signaling room 缺省链改判——init 固化主机名（2026-10-19，用户裁 C 方案）
- **决策**: `[signaling].room` 缺省语义从固定字面量 `"vehicle"` 改为三级链：**手动配置 > init 固化的系统主机名 > 运行时 hostname 兜底 > "vehicle"（最终兜底）**。`host init` 将清洗后的主机名（`/proc/sys/kernel/hostname`，`[a-z0-9-_]`，零新依赖）写为**active** `room` 值（可见、可改、改主机名不漂移已装实例）；`signaling_room()` 运行时兜底链同序；`host-audio` 的 `audio-<room>` 派生不变。
- **理由**: fleet 场景固定缺省 = 所有车同房间（隔离失效，生产事故面）；运行时读主机名（B 案被否）引入不可见输入，违背同轮确立的"缺省值必须可见"原则；C 案（固化）文件自解释 + 零配置隔离 + 存量实例零影响。
- **钉测**: sanitizer（hostname 字符合法性）+ manual>hostname 优先级两枚新钉；两枚旧钉（unset 不发射/vehicle）按新合同改判（unset 发射派生值）。
- **兼容**: 已显式配置 room 的实例（含本车）零影响；未配置的旧实例运行时行为从 vehicle 变 hostname——CHANGELOG ⚠ 已带（fleet 升级注意）。

## D296: startup 动词族纯登记语义（2026-10-19，用户逐项亲裁 R1-R3；Momus [OKAY]）
- **决策**: `startup` 家族（on/off/status）只读写开机自启登记簿，一律不碰运行时进程。on=渲染 unit+enable+linger+指引（点火归 `start`）；off=disable（无 `--now`）+删 unit 文件（停车归 `stop`），linger 任何单实例动词不得反向关闭（用户级共享资产）；冲突臂 tty→`PromptUnenrollPeer`（只摘对方**登记**，其进程原封）、non-tty→`RegisterWithWarning`（大声警告后照装，Abort 臂退役）。开机语义不变：k19 钩子在 unit 内照常整队。
- **理由**: 现场"startup on 一直阻塞"定谳=k19 同步 enable --now 等冷启整队（~2min 零反馈=体感挂死）；混装动词失败面叠加（登记故障与点火故障无法定界），用户裁"不要混杂"。systemd 官方 `enable` 本就不启动——纯登记是回归默认语义。
- **superseded**: S3 装后探针状态机（含当日 k21 OkWake 过渡形）双侧删除；startup-hardening 的"on 装后 apply 唤醒"设计（开机唤醒职责唯一化到 k19 钩子）。
- **实环**: 抛弃树四连（on 748ms 零点火 / 真交叠 warn+register / off 后进程原封 / stop 收自家）+生产 out-host 纯登记恢复；验证 fixture 教训=systemd 裸环境跑的必须是部署件（target/debug 裸拷缺 conda 库解析，钩子假阴）。
- **开放项**: 登记闸端口盲区（host.yaml 注释掉的默认 17980 对 `instance_ports` 不可见 → 两台同缺省口机器可"合法并存"，开机才打架）——先存 S1 缺陷，本环境抓现行，修刀另轮。

## D290: Book 站点 —— English-only + VE 一致的 Python 构建 + H6 (2026-10-30, U1=C / U2=A / U3=B / U4=A)

> 注记（2026-11-19 audit Full#2）：本条在文中位置晚于 D296/D297——属补录追加，编号即记录时序，允许物理位置滞后（登记规则见文件头）。

- **决策**: mdBook 站点采用 VE 同构：`book/toc.toml` + `tomllib` + `scripts/book/*.py`（H6：6 文件 / 1200 行）；输出 `build/book`；不引入 gettext / `mdbook-i18n-helpers` / `po/`；未登记文档按 Appendix append-all（>60 章 WARN）；mermaid vendor + 懒加载；all-gates 只做 SUMMARY 结构检查（不建书）。
- **原因**: English-only（C49）；与 VE 构建行为 1:1 降低迁移成本；U3=B 避免 all-gates 变慢。
- **影响**: H6 档进入 SR6 口径 H1-H6；`book-build` / `book-check` 为手动任务；`book/` 仅子模块持有。
- **验证**: `pixi run book-build` 绿；`book-check` 对缺章 / CJK 变红；无 `po/`；输出 gitignored。

## D297: VE 对标差距 —— 8 项逐条裁决 (2026-10-30, 用户逐项 A/B)

- **范围**: 父/子记忆归属、技能导入、MCP、宿主、CI、文档门、入口瘦身。
- **裁决**:
  1. 父仓记忆重写 + 归档（active ≤60 KiB；legacy 进 `*-archived.md`）。
  2. 双账本：子仓产品事实 / 父仓壳事实；父仓 `child-refs.md` 索引 + C56-C59。
  3. 导入 9 个 VE 真缺口技能（不导 8 个重叠项；ast-grep 暂缓）。
  4. MCP：加 serena 2.1.0 + `setup/sync/index` + status 只读；pins 升 codegraph 1.6.0 / playwright 0.0.82。
  5. 宿主 Qoder 优先；codebuddy/trae 继续 S2=B。
  6. CI：PR 保持四门；all-gates 夜间/手动。
  7. 文档门：英文 + 相对链接 + 过度承诺；25-abi 用文档级白名单。
  8. 入口：只下沉 agents/ci/mcp/verify/doctor/clean；缓存/品牌/deploy 留父仓。
- **未决**: 25-abi 翻译 vs 白名单最终口径；ast-grep 依赖；codebuddy/trae 触发条件。
- **验证**: 每项独立提交 + 门；不混做。

## D298: 平台态 auth 契约改判——废 D57 gRPC，立 provider-agnostic OIDC 契约（2026-11-23，用户逐项亲裁 1–6）

- **Decision**: 平台态认证授权契约从 D57 私有 gRPC（ValidateToken/CheckPermission）改判为**标准 OIDC 提供者契约**：hosted redirect + PKCE + 后端 exchange（承父仓 Q13=E′）；必选基线 = 短 TTL + 本地 JWKS 验签，可选增强 = back-channel logout（不支持自动退化，绝不全灭）；claims→4角色+Device scope 走**可配置翻译字典**（未知值/缺字段 fail-closed 全通道 REST+WS）；PDP 可外委、PEP 恒核心（承 Q14）。部署编排模板归本仓 docker/（全 env 化，IdP 镜像客户自备），宿主壳只管 pin。dev 参考 OP（Keycloak）替身轨先行验证契约机制，AccessBase 专属特性缺证保持 gated。
- **Date**: 2026-11-23
- **Supersedes**: D57（gRPC Auth Contract；记录本体已随 D1–D190 归档波移出，遗存仅 docs/modules/05-auth-permissions.md §6，本笔同段改写）。
- **Reason**:
  - D57 零实现（crates grep AuthProvider/ValidateToken = 0 命中），作废成本≈0；私有协议 = 每接一家平台写一份适配器，标准 OIDC = 生态适配我们（用户明示：未来不止 AccessBase，还有其他鉴权平台）。
  - AccessBase 无 gRPC 面且源码不在盘上、API 文档未取、无 LICENSE 文件——契约不能绑死单一缺证 provider。
  - 12h 不可吊销 JWT（admin.rs:278）违反平台态不变量④；混合吊销拿到即时吊销上限 + 宕机不全灭下限。
- **Impact**: docs/modules/05-auth-permissions.md §1/§2/§6 与 02-deployment-modes.md §4 同笔改写（gRPC→OIDC）；父仓新轮 docs/plans/oidc-provider-contract/PLAN.md 承载裁决台账与契约细节（裁决 1=A/2=A/3=B/4=C/5=B/6=A）；PROGRAM S5 文档门语义收窄为只锁 AccessBase 专属行。实现开工门仍闭，须用户明示；B-sec 五件套为并行前置。
- **验证**: 本笔为文档/记忆变更，零代码；契约机制实现期以 dev 参考 OP e2e 验证（source-driven 核对 OIDC/Keycloak 官方文档）。

## D299: 多风格范围定为 8 包（参考 7 + 自研 mediaservo），默认/权威=mediaservo（2026-11-26，用户逐项亲裁 D58/D77/K1–K3）

- **Decision**: 多风格原型与产品都做 **8 包 × 明暗 2 = 16 组合**：参考库 7（ant/fluent/material/carbon/cupertino/geist/broadsheet）+ **自研 `mediaservo`**（电蓝 #4361EE、系统栈、半径 2/4/6/8、ctl-h 30）；**默认包与设计权威包均为 `mediaservo`**，`broadsheet` 降为参考包（WorkOS 风墨绿）；会话面冻结（字体/字号/ctl-h/动效/video 15 键/**圆角**）；入口分层 `UI_STYLE_ENTRY=none|admin|all`（默认 admin）+ 用户覆盖优先；执行计划 `docs/plans/design-multi-style/PLAN-v3-7-packs.md` v4.7。
- **Date**: 2026-11-26
- **Supersedes**: design-multi-style v2 的 B3c 停放/B4 取消（D59 重开）；D57 半径死值→角色序；D52 820 硬值→跨状态恒等+一次预算。
- **Reason**: 客户按厂商语言挑皮（IBM→carbon、MS→fluent、Apple→cupertino、Google→material、AntD→ant），主流设备台（Intune/Jamf）证明"列表+筛选"而非"同页 lens"；自研与 broadsheet 气质接近，必须用独立命名与"来源=自有"投影说明避免血统造假。
- **Impact**: 计划 v4.7（27–35 人日）；产品面 8 个 `packs/*.css`；`data-style`(原型) ≡ `data-pack`(产品) 双名桥接入契约。
- **验证**: 计划文档 §3 八行/§13 索引 D58–D79；后续以 P0–P3 门（覆盖率/规则/对比 256 条）验收。

## D300: 设备页 Fleet lens 退役，改 kind/status/health 筛选条（2026-11-26，D80=A）

- **Decision**: 删除 `#fleetLens`/`#fleetStrip`/`renderFleetStrip`/`devLens`；Devices 页顶部改**筛选条**（kind 分段带 facet 计数 + Status 下拉带计数 + 结果数 + Clear + 方向键），车辆四项健康（Signal lost/Agent unreachable/Stalled topics/Down processes）作 Vehicle 视图下的**可点 chips**（钻取筛选）；Overview 的 Fleet 卡保留为唯一健康摘要；旧 head seg（All/Pending）并入 Status。
- **Date**: 2026-11-26
- **Supersedes**: 设备页"Fleet lens"（同页第二套视角）。
- **Reason**: 主流（Intune 单一列表+筛选+平台视图；Jamf Smart Groups）无同页 health lens；Fleet 的筛选职能被 kind 覆盖，其 4 项健康指标无法用 status 表达 → 保留为 chips+Overview 摘要；消除 `fleetCounts` 两处重复。
- **Impact**: 原型 v1.130；harness `fleet` case → `devices-filter`；`--r10` 残留（.card/.tbl-wrap/.stat）记入一致性余额。
- **验证**: `devices-filter` PASS + NEG-OK；device-drawer/config/role 回归 PASS；MCP 条高 30/计数/清空复原；截图 n32-devices。

## D301: 原型验证策略改为分层触发（定向单跑 + 收口全量）（2026-11-26，用户裁）

- **Decision**: 不再每次改动自动跑 70 case 全量；按 C62 分层：定向 case（5–7s/个）→ 收口全量+NEG（4–10 分钟）→ 提交前校验 `results.json` 时间戳。禁未跑即声称全绿。
- **Date**: 2026-11-26
- **Reason**: 实测单 case 5–7s、每 case 固定等待 ≥0.9s、全量 3–5 分钟、NEG 翻倍；全手动会重演 v1.106 假绿。
- **Impact**: CHANGELOG 需记实际跑法；PLAN 验证行改为"定向 N case + NEG"。
- **验证**: 见 C62 命令；提交前 `stat -c %Y results.json` 晚于源码 mtime。


## D302: C49 双语面政策——门只管该管的面 (2026-11-27, user-adjudicated one by one, adjudication-walkthrough)

- **Context**: Full#3 实测 C49 红从 5 涨到 14；多数新增是产品面向中文用户的界面文案与研究档案词汇（不是工程错误），门扫全仓把真红假红混在一起。
- **Decision (B)**: 明确允许中文的面 = 原型/UI 面（`docs/ui/`）、研究档案（`docs/reference/research/`）、语言政策文档与引用型台账（精确路径）；行级 `c1:allow-zh` 标记与既有 `c49:trigger` 一样被识别。仍强制英文 = 代码注释（crates/www）、scripts、rules、skills、agents/teams、配置。改后红 14 → 9（余下 9 处为工程注释，归其作者收口）。
- **Why not A**: 14 条假红永久挂门上，以后真红被淹没——门失去信息量。
- **Why not C**: 把产品中文界面文案改成英文是错误方向，且要动并行会话在途文件（越界）。
- **Gate discipline (bottom line #2)**: 未削弱门——复用既有 allowlist 机制，不改扫描规则只按裁决登记面；扩展 `--self-test` 覆盖五态（plain 红 / c49 pragma / c1 pragma / 精确 allow / 目录前缀 allow），并做破坏性负证：删掉 c1 识别 → self-test 转红 → 恢复转绿。
- **验证**: `bash scripts/check-english-only.sh --self-test` 绿；故意违规（强制面临时中文文件）14→15 报红、删除回 14；改后 `--summary` = 9/913。

## D303: 版本统一列车（unified train）+ 契约平面独立 + 产物身份派生 (2026-12-02, 用户逐项裁定 Q1–Q8 + 四席面板 P1–P11)

- **Context**: 0.1.4 交付集出现"包名 0.1.4 / 包内 `TAG=0.1.3`"，镜像 OCI label 自述 0.1.3。根因不是一次手滑，而是仓内同时存在两个版本真源：工作区版本（`Cargo.toml:28`，CMake/changelog/打包目录用）与四个交付 crate 的字面量（`crates/mediaservo-{host,server,field,client}/Cargo.toml:3`，镜像 tag 用），两者相等纯属手工同步；另有 label / `.env` 模板 / e2e 默认值三处手抄，均无门。
- **Decision (设计 1)**: 版本分四平面，只有 ③ 统一、其余独立——① 信令方言 = `protocol.rs` 的整数（4，min 1），单调递增、永不与 semver 绑定；② ABI = soname MAJOR + CMake `ConfigVersion`；③ 包版本 = **唯一权威源 `Cargo.toml:28`**，四个交付 crate 改 `version.workspace = true`；④ 产物身份全部派生：镜像 tag 取自 ③，OCI label 由 `--build-arg MEDIASERVO_VERSION` 注入（Dockerfile 默认值仅兜底，由门校验），包内 `MANIFEST` 记 tag + tar sha256 + 镜像 Id + 子模块 sha/dirty + 父层 `parent_sha`/`parent_dirty`/`builder_image_id` + build_time。
- **Supersedes**: F12/N1"交付面独立版本源"（四个 crate 的独立字面量 + `parity` 门"真源 = `mediaservo-field`"的规则，见 `parity.rs` 模块文档与 `ci.yml` parity 注释）。`parity` 门保留，真值改为工作区版本；bindings 三处副本仍由它钉住。
- **Unchanged**: ① 方言整数与特性地板；② soname MAJOR；workspace 继承本身（内部 crate 早已继承）。兼容性判断继续由 ① 与 ② 承载，不由 semver 承载。
- **Consequences**: 只改一个交付面也要 bump 全仓版本（`host` 未改则 bindings 版本同样跟随；因全仓无 `cargo publish`、无外部消费者按 crate 版本选依赖，无实际影响）；"本次只发 server"靠 CHANGELOG 段落声明，而不是靠版本号差异表达。每次 bump 仍需手改两处**有门覆盖**的字面量（`.env.example` 的 `TAG` 模板、Dockerfile 的 ARG 兜底），漏改即门红，但门不能免除这次编辑。
- **Gate discipline (bottom line #2)**: 新增 `mediaservo-gates release-pins`，五条断言（crate 无字面量 / 模板 `TAG` / Dockerfile 默认值 / e2e 无硬编码 / bindings 副本）挂三处：`all-gates.sh`、`ci.yml`、`package image`（在 `docker save` 之前，失败不产出 tar）。先红探针：模板改旧、crate 改回字面量，各自必须指名失败。
- **执行锚**: `docs/plans/release-pin-drift/PLAN.md`（批次 D303 → B1 统一源 → B2 产物派生 → B3 门 → B4 发布身份 → B5 交付侧自证）。

## D304: SDK 错误通道线程局部化 + 回调注册返回错误码 (2026-12-02, 用户逐项裁定 1–6)

- **Context**: 四个 C 绑定 crate 的 `last_error` 是进程级 `static Mutex<Option<String>>`（link `lib.rs:73` / deck `:52` / field `:48` / client `errors.rs:27`）；头文件自称 thread-safe 只挡数据竞争，两个线程同时失败会互相覆盖。`mediaservo_link_signal_on_event` 声明为 `void`（`link.h:88`），实现却有 4 条静默失败路径（null / closed / cb 锁 / pump 锁），首次注册还要起线程——注册失败调用方无从得知。
- **Decision**: ① 错误槽改 `thread_local!`（签名不变；异步线程不得写 `last_error`，规则入计划）；② `mediaservo_link_signal_on_event` 返回 `mediaservo_err_t`：NULL → `INVALID_ARG`、已关闭 → `STATE`（与同 crate 的 `signal_send` 一致）、锁或起线程失败 → `INTERNAL`；C++ 包装 `Result<void>`，Python 抛 `LinkError`。`void` → `int` 对已编译调用方二进制兼容，只影响取函数地址的源码用户。
- **Unchanged**: 句柄级错误槽（client 的 `session_last_error` / `session_error`，K3）继续承担"单线程多对象"的精确归因；`field` 的 `stop_video_frames` 仍是 `void`（文档定义为幂等 no-op）。
- **Consequences**: 注册失败时 C 侧可能已保存回调（泵未起），C++ 包装刻意不回滚该对象以避免悬垂指针，统一在 `close()` 释放；`mediaservo_link_signal_on_event` 的泵线程改用 `Builder::spawn`（失败返回 `INTERNAL`，不再 panic 后被 `catch_unwind` 吞掉）。
- **执行锚**: `docs/plans/sdk-dx-hardening/PLAN.md` S1 / S2。

## D305: 模型分层退役，agent 统一到网关现存 id (2026-12-03)

- **Context**: 网关只剩 `flash / plus / max` 三项，agent frontmatter 仍写着 `deepseek-v4-pro / fast / fast-2 / vision-2`；`.opencode/agent-model-tiers.md` 描述的五层映射（premium-max / premium / fast / vision / lite）已无对应模型。
- **Decision**: 统一映射 `deepseek-v4-pro → new-api/max`、`fast` 与 `fast-2 → new-api/flash`、`vision-2 → new-api/plus`（`flash` 只收文本，ui-ux 读截图必须用带 image 的 plus/max）；两仓 `opencode.json` 的默认 `model` 改为 `max`；分层文档删除，模型以 agent frontmatter + `opencode.json` 为唯一依据。
- **Consequences**: 新角色不再按“层”命名模型，换模型就是改 frontmatter 一行、再 `agents sync` 投影到三宿主；`max`/`flash` 的实际额度与限流未测，若不可用只需改回 `plus`。

## D306: 生成物一律不入库；生成器负责产出、门负责口径 (2026-12-03, 用户逐项裁定)

- **Context**: 宿主投影（`.codebuddy/`、`.qoder/`、`.omo/`、`.opencode/agents/`、`.mcp.json`）曾被当作仓库内容入库；其中大量是符号链接，在 native Windows 上会检出成文本文件，等于交付一份坏掉的角色/技能面。pre-commit 用 `generated_tracked` 清单自动暂存生成物，掩盖了漂移。
- **Decision**: ① 上述路径全部不跟踪，`.gitignore` 固定忽略，`bootstrap` 由 `agents sync` 生成；`.opencode/opencode.json` 与 `AGENTS.md`/`SKILL.md`/`CONSTRAINTS.md` 例外（合并式手写配置 / 人读文档）。② 生成器建链接加 `target_is_directory`，无符号链接权限时降级为副本（copy2 / copytree），`check` 按 (relpath,size,mtime) 比对副本。③ `sync` 内部跑到不动点：AGENTS.md 目录树按写前状态渲染，宿主目录增删会留下过期树。④ `generated` 清单删除，改由 `check_generated_tracked.py` 从 `hosts` 推导，断言每条投影 tracked XOR ignored。
- **Consequences**: 未跑 bootstrap 的检出不是可用工作区（该约束写进 bootstrap 与 `.gitignore` 注释）；pre-commit 只 sync 不暂存；Windows 上是副本形态，源改动后需重新 sync；`:opencode/opencode.json` 的合并语义（手写键 + 生成段）成为长期约束。

## D307: 审计后续四项裁决（编译门调用方式、book 边界、脚本可执行位、状态归档）(2026-12-03, 用户逐项裁定)

- **Context**: Full #5 审计留下一个“编译门本机未证”的洞和三条低危项；根因排查发现“meson buildtype 冲突”其实是环境变量与上游 build.rs 的参数冲突。
- **Decision**: ① 编译门走 `pixi run cargo ...`（裸 cargo 缺 `LIBCLANG_PATH`）；workspace 仍红，唯一阻塞是 `MESON_ARGS=-Dbuildtype=release`（conda 激活脚本注入）与 `mediasoup-sys 0.14.1` 的 `--buildtype debug` 冲突，修法另行裁决。② book 域 6 的边界接受：toc 源解析已守，构建后 SUMMARY 结构不在静态门内。③ 三个 `.sh` 恢复可执行位，`report_2d.sh` 由 repo-audit 2D 小节引用（7 行全 PASS），库文件 `e2e-trap-lib.sh` 保持不可执行并在头部注明。④ `status.md` 的 112 行旧记录逐字移入 `status-archived.md`（95646 → 47115 B）。
- **Consequences**: 本机审计应使用 `pixi run` 而非裸 `cargo`；`MESON_ARGS` 未处理前 `cargo check --workspace` 持续失败（唯一阻塞）；状态台账回到阈值安全区。

## D308: 播放延迟权威源 = LKTS 包尾；扩展/rVFC 经 SFU 不可信 (2026-12-03, 用户逐项裁定)

- **Context**: web-stat-latency 计划要统一"采集→解码交付"延迟口径。探针证实：原生接收侧 `CaptureTime()`/`header().absolute_capture_time`/`SenderCaptureTimeOffset()` 协商成功仍 450 帧全 none（libwebrtc 接收路径不填充）；Web rVFC `captureTime` 真实 SFU 链路 0/231（其值是 RTCP-SR 估算）；扩展 `captureTime` 经 SFU 被 Chrome SR 换算弄偏 ~−2470ms（发端给扩展与包尾写同一 ts_us）。包尾（LKTS，上游 LiveKit 产品机制）两端可达、值原始 sane。
- **Decision**: ① LAT 权威源 = **LKTS 包尾**（原生与 Web 同源），Web 用 insertable streams 剥包尾建 rtp→采集戳字典 + MSTP 解码交付，**rtp 锚点**配对（裁决 24B，修订 18 读扩展为读包尾）。② LAT 终点 = 解码交付（裁决 21），上屏渲染耗时用户自测。③ 保留包尾（22A），标准扩展迁移记 22C（需 vendor 补丁）；跨机时钟 interim NTP/PTP（23），SR 估算挂尾带前置探针。④ V6 弱网改"上车日志离线分析"（不用 root），延迟日志默认开（原生 stderr / Web console，opt-out）。
- **Consequences**: 包尾长期保留（与上游对齐，非私有 hack）；第三方脏负载为已知限制（mediasoup 不剥）；扩展/rVFC 仅作次路径/对照且须标注；异常阈值 300ms 占位待真实弱网校准；发布门④待上车采集。证据 docs/plans/web-stat-latency/evidence/s1{a,b}/s2/s3/s5。

## D309: SDK CLI --only 词汇统一为 leg；c/cxx 降为一周期弃用别名 (2026-12-05, 用户裁决 B)

- **Context**: build/deploy 的 `--only` 用 leg（native/python/node/web/native-all），package 用 lang（c/cxx/python/node/web），两套词汇割裂——用户 `package sdk native` 报 "unexpected argument"。且 `--only c` 与 `--only cxx` 产出**完全相同**的 native tarball（同名同内容），c/cxx 的区分在产物层是假的，只存在于参数表。
- **Decision**: 三动词统一 leg 词汇（`SDK_PACKAGE_LEGS="native python node web"`，与 build/deploy 同）；c/cxx 降为**一周期弃用别名**（WARN + 经既有 `sdk_leg_for_lang` 映射 native，仿 bindings→sdk-field F12 先例）；位置参数报错引导 `--only`；修 `native-all` 注释（native 别名，非"三腿合一"）；`package -h` usage 补漏掉的 sdk target。help/校验/dispatch 仍单源读数组（R18 不破）。
- **Consequences**: 一套词汇贯穿 build/deploy/package；c/cxx 老用户一周期过渡后移除别名（移除时删 `SDK_PACKAGE_LEG_ALIASES` + WARN + `sdk_leg_for_lang` 的 c/cxx 分支）。e2e-sdk-legs 15 断言全过（6 新 package 契约）；`package sdk --only native` 实跑产出 msrtc-sdk-native-0.1.5 tarball（C .h + C++ .hpp + 4 .so + examples/c+cxx）验证。**另发现未裁决矛盾**：`_ms_sdk_finalize` required 含 web leg，但 web build/deploy 均 "not yet migrated (S2)" → 完整 deploy 也必 complete=false，全量 package 只能 --allow-dirty；此项不在本裁决，挂账另议。

## D310: package 产出机制统一裁决（七项）(2026-12-05 逐项裁决；2026-12-07 修订 bindings 独立 A)

- **Context**: 全面审计 `package` 六 target 产出机制发现不统一——三套压缩机制（CMake CPack TGZ / shell tar czf / docker save+手动 tar）、arch 三拼写（cmake=amd64、sdk shell=x86_64、wheel=linux_x86_64）、wrapper 目录有无不一、image 目录集混进 out/packages、brand 漂移、out/bindings 混版 .so（0.1.4 真实+0.1.5 symlink）。P1 Blocking：`package -h` 解包 `--strip-components=1` 对平铺 sdk 包毁布局，与 examples/sdk/README:29 矛盾。用户逐项裁决；bindings 处置经 12-07 深入讨论定为独立真实树（A）。
- **Decision**:
  - **1=B**：清交付目录残留的填好 .env（含 admin 密码），靠既有"副本演练"约定（DEPLOY-MANUAL），不造安全裹包助手（裁决2 CLI 产压缩包带 .env 守卫已兜底）。
  - **2=B+**：MANIFEST 补镜像 os/arch（`docker image inspect .Os/.Architecture`，非主机 uname）；目录/内层 tar 名保持 tag-only（superseded 安全）；CLI 新增产带 arch 的 .tar.gz（`brand-server-image-tag-os-arch.tar.gz`，排除 .env），不再靠人手动 tar。
  - **3=A**：image 目录集 → `out/images/`，image 压缩包 → `out/packages/`（packages 回归纯压缩包出口）；父壳分流注入、`_ms_mark_superseded` 改扫 out/images、迁移旧目录、更新 help+DEPLOY-MANUAL。
  - **4=A**：sdk 看齐 cmake 家族约定——arch 归一 amd64/arm64、加 versioned wrapper、node tgz 补 platform、修解包文档使 `--strip-components=1` 对全部包正确；wheel 的 linux_x86_64 是 pip 外部约定，保留为例外。
  - **5=A**：native package brand 缺省补 env 优先（`--brand > MEDIASERVO_BRAND > mediaservo`），与 image `_ms_image_brand` 同源，消除独立跑+env 分叉。
  - **6=修订A**：混版根治＝**bindings 独立真实树**，`deploy bindings` 复用既有 `STALE_GLOB "libmediaservo_*.so.[0-9]*"` keep-manifest 清扫（MediaServoBindings.cmake:162-168，装新前删旧版本 corpse）→ **零新代码不混**；旧 native tar 留 S6 覆盖；image 旧集按 D303/Q4 是离线 rollback 副本，永不删。
  - **7=A**：bindings/host/server **不加版本目录**——平铺＝外部稳定路径链接契约（`-I/-L out/bindings` 路径无版本 + soname `.so.0`，升级 minor 不断链不重编）+ 部署树同名覆盖不混版本；**bindings 独立真实树、退 refresh_window 窗口**，与 sdk 解耦（各自从共享 cmake preset `build/presets/bindings` 装配）。
- **关键发现（2026-12-07）**: ① 混版真根因＝`refresh_window`（deploy sdk）shell symlink **绕过** cmake STALE_GLOB 清扫 → 旧 deploy bindings 真实 corpse(.so.0.1.4) + 新窗口 symlink(.so.0.1.5) 并存；非"平铺/install-over"必然（deploy bindings 本有清扫）。② sdk 不依赖 out/bindings（独立从 cmake preset 构建）；依赖单向 bindings(窗口)→sdk。③ 版本目录会断外部硬编码 `-L out/bindings/<ver>` 路径与服务指向 → 平铺稳定路径是外部契约必需，非缺陷。
- **Consequences**: 命名/布局/解包/brand 统一；image 工作集归位 out/images；bindings 独立解耦、复用既有清扫根治混版。**A 代价**：bindings/sdk 各一份真实 lib（磁盘重复 ~700MB）；失窗口自动同步 → 须 deploy bindings + deploy sdk 都跑防漂移。**接受项**：P3 压缩机制仍三套（命名/布局统一即可，不强行单机制）；P7 plat/arch 源三套（cmake CMAKE_SYSTEM_* / sdk uname / image docker inspect）各对各自产物合理，待补约定文档注明。**协调**：退窗口属 sdk-delivery R22 设计变更（其轨迹本为窗口过渡→bindings 退役；A 改为独立真实→退役），需与该计划协调，本会话不抢改其文档。**仍挂账**：web finalize 矛盾（PIT-279，required 含未迁移 web leg → 全量 package 恒 complete=false）未裁；S6 0.1.5 重建 + V6 上车弱网采集待办；双仓推送待办。
- **实施状态（2026-12-07）**: 裁决1/2/3/4/5 已实施并验证——① 清交付目录 .env；② image 工作集 `out/images/<brand>-server-image-<tag>/` + 归档 `out/packages/<...>-<os>-<arch>.tar.gz`（MANIFEST 加 os/arch，.env 排除），父壳分流 `--dist out/images --packages out/packages`，`_ms_mark_superseded` 改扫 out/images，旧 0.1.3/0.1.4 目录迁移；③ sdk 归档 amd64/arm64 归一 + versioned wrapper（`--strip-components=1` 正确）+ node tgz 补 platform；④ native brand env 优先（`--brand > MEDIASERVO_BRAND > mediaservo`）。验证：sdk-native → `msrtc-sdk-native-0.1.5-linux-amd64.tar.gz` wrapper；image 端到端 → images/ 工作集 + packages arch 归档 + MANIFEST os=linux/arch=amd64 + 无 .env；`e2e-sdk-legs` 15/15；`gate-entry-contract` ✓。**裁决6/7（bindings 独立真实树/退窗口）未实施**，待 sdk-delivery 协调。
- **PIT-279 裁定（2026-12-07 用户逐项裁决 A）**: `complete` 按**产物类别**划，不按语言出口——web 是纯 JS/TS 前端交付单元（`www/packages/*`，走 WS/REST，不链接 native 核心），移出 SDK 必需腿：`required` 收为 **native/python/node**（链接核心三类），web 保留 `--only web` 独立出包、不计入原生 SDK 完整度。依据：`mediaservo.sh:957` required、`docs/reference/sdk-layout.md` Manifest/Legs、社区主流（gRPC/gRPC-Web、TF/TF.js、OpenCV/opencv.js 将纯 JS/Web 面单列发版）。**PIT-279 解除**。
- **实施状态补充（2026-12-07）**: 裁决6/7 已实施——`_ms_sdk_refresh_window`（窗口）及 `deploy sdk` 三处调用**移除**；`out/bindings` 改为**独立真实树**，由 `deploy bindings` 的 cmake install（含 `STALE_GLOB "libmediaservo_*.so.[0-9]*"` 清扫）填充，与 `deploy sdk` 解耦；`package sdk-field`/`sdk-client` 加 **drift 守卫**（bindings lib 版本 ≠ 工作区版本时告警）。迁移：旧窗口（真实 .so.0.1.4 + symlink .so.0.1.5）清空后经 `build:deploy bindings` 重建为纯 0.1.5 真实树（不再混版）。**外部消费者（examples/docs/scripts 的 `-I/-L out/bindings`）路径不变**。

## D311: ffmpeg 边收窄到 host-recorder 单 bin；field 断 deck（D230 supersede）(2026-12-09, 用户逐项裁决 19 项)
- **Context**: deploy host 失败开挖出一条因果链：ffmpeg-sys 的 `cargo:rustc-link-lib` 录入依赖方 rlib 元数据，最终链接时 rustc **无条件**把整包 native libs 追加进 ld——即使该 bin 的 av 符号引用为 0（实测 host-agent UND=0 但 NEEDED=5）。`required-features` 挡不住 native-lib 广播；只有切依赖边有效。计划 `deploy-ffmpeg-chain` 三轮评审（9+7+4 findings）+ 19 项用户亲裁。
- **Decision**:
  - **field 断 deck（裁决 B）**：D230 的 deck re-export 面切断，field = 信令+推拉会话 SDK（webrtc+link）；采集/录制/回放归 mediaservo-deck 直接依赖。断时外部消费者实测为零（八消费点全取 Push/Pull 面）。
  - **host ffmpeg 收窄（全刀）**：deck 裸依赖 + `backend-ffmpeg` feature 转发 + host-recorder `required-features`——合法构建命令仅两条：裸包 / `--bin host-recorder --features backend-ffmpeg`；**禁** workspace 级 `--features`（实测整包连坐复发）。
  - **双构建面 + 三级断言**：goods 面段二建 recorder + 闸 1（产物 fail-fast，profile 分叉）；闸 2 部署腿断言（brand 分叉命名）；闸 3 e2e 实跑（非 127 判据）。
  - **闸 4 全矩阵（G2）**：`gate-ffmpeg-isolation.sh`——host 7 bin=0/recorder=6/deck.so=7（deck-c 开 backend-ffmpeg 的完整 av 集，含 avutil——首轮基线 4 系陈旧部分闭包产物，T2 复验轮更正）/其余 .so=0；12 产物缺任一整体 SKIP（仿 mediasoup 先例）；quick+full 双档同挂。
  - **站点自足（R2-B）**：build.rs rpath `$ORIGIN/../lib`（广播全包无害注明）+ deploy 腿 ldd **闭包**拷贝（禁手写清单——5 个的手写猜测实测漏 40+ 传递依赖）。
- **关键实测**: recorder NEEDED=6（非 5——PLAN 原记漏 libavformat，闭包问题的同源）；`--help` rc=2 非 0（无该子命令，判据改「非 127」）；G1 的 compile_fail doctest 在本机恒绿（rustdoc 把链接失败记作编译失败）→ 换 `gate-no-deck.sh`（cargo tree + git grep 双判据）。
- **Consequences**: 7 bin 链接线零 av；部署树跨机自足（`env -i` 裸跑过 loader 层）；回潮四闸拦截（连坐/依赖回潮/注册表漂移/静默缺件）。G4 闸（example registry cargo↔磁盘比对）同刀挂 quick。
- **Amended (2026-12-09 deck-disable round D1, user paused)**: the host ffmpeg narrowing implementation above is paused in the deck-disable round — `host-recorder` no longer requires `backend-ffmpeg`, `backend-ffmpeg` is an empty feature, and `gate-ffmpeg-isolation.sh` requires `host-recorder` NEEDED=0 (baseline was 6). Current legal build command: the plain workspace package (recorder ships without ffmpeg). The deck-disable semantics remain an open user ruling (`status.md:394`); do not restore the D311 recorder=6 state without a new ruling.

## D312: FrameBus topic 命名空间统一为 `video/<阶段>/<id>`；错误面就地加厚 + C 码修正 (2026-12-10~14, 用户逐项裁决 14 项)
- **Context**: `camera/` 树实际装的是**所有原始帧源**（已签发 token 里就有 `camera/generator`；桌面/合成在即），名不副实。用户同时报 `attach`/`subscribe` 被拒只回 `acl denied: <topic>`——不带允许列表/角色/话题存活，把"未授权"与"打错字/旧名"混成一档，迁移期会大量误诊。计划 `docs/plans/framebus-topic-namespace/`，五轮评审（零冲突）。
- **Decision（命名）**:
  - **1=C 阶段制**：`video/raw/<源id>`（原始）、`video/proc/<流id>`（加工）。中间段是**流水线阶段**（封闭二元），不是源类型——相机/生成器/桌面同住 `video/raw/`，靠 id 区分，类型留 `host.yaml` 的 `mode:`。用户原提案 `video/cam|gen|desk`（开放枚举）被否：每加一种源就要重签全部 token。
  - **2=A `vision/` 独立**：载荷是检测 JSON 不是帧（`objects[{class,confidence,bbox}]`，格式闸强制 FORMAT_JSON，走无视频 m-line 的纯 DC）；`video/` 树保纯像素。
  - **3=A dialect 尾段前插入**：`video/raw/cam0` → `video/raw/v1/cam0`；两段名行为逐字节不变，`video/raw/*` 单通配符罩双方言。
- **Decision（迁移机制）**:
  - **4=A** `host token renew` 扩为 side-aware 改写表（publish 侧 `video/*`→`video/proc/*`，subscribe 侧保持 `video/*`；先长后短；**非像素模式透传**——`Logger` token 必须逐字节不变）+ renew 前备份 `etc/link` + 外部消费者部署门。零互通，单提交原子翻转。
  - **12=A** 新增 `MEDIASERVO_LINK_ERR_TOPIC_CONFLICT(-9)`（additive）；**11=A** publish/subscribe 的 `AclDenied`→`-8`（行为变更，走 CHANGELOG breaking）。
- **Decision（错误面）**:
  - **9=A** 不新增 `explain()` 类 API（错误是值不是端点）：`AclDenied` 加 `role`/`allowed`/`live`。
  - **10=A/13=A** `live` 用 `open()`+`dynamic_config().number_of_publishers()` **三档**：发布者数 / 不存在 / 存在但配置不兼容（`PublishSubscribeOpenError` 五档不折叠）。弃用 `list_topics()`（其 `alive_nodes` 分不清发布/订阅）。探测复用总线 builder 配置、不建服务。
  - **14=A** `attach_open` 拒绝时 node 未建 → 只给 `role`+`allowed`+建议名，**不探测**（拒绝路径不建资源）；它拒的是名字族不匹配，与存在性无关。
- **关键实测**: ① 旧 `renew` 改了 `stats/*` 却报 "unchanged/0 renamed"（chg 未计入）——本次修；② C++ `is_source_topic()` 硬编码 `camera/` 前缀，导致 stats/top 找不到话题——本次修；③ `Role` 缺 `Display`，补上（与 token 拼写一致）。
- **Consequences**: link 95/0、host 零回归（vs 干净树基线；36 个既存环境失败不计）、C 绑定 33/0、Python link 12/0、`e2e-framebus-tools` 通过。**未做**：外部 ROS 节点须同窗升级（发布门）；`perception/*` 与 `vision/*` 双根、`stream/<id>` 无人发布、幻影服务（`open_or_create`）留作后续轮。

## D313: 多会话/多分支并行开发治理——一任务一 worktree + 单集成车道 (2026-12-16, 用户裁决 A)

- **Context**: 多会话共享主工作区已发生过 `index.lock` 冲突与子仓指针被并发越过（PIT-246），以及裸提交/amend 卷入他会话 staged 文件（PIT-248）；社区主流（Claude Code / VS Code / OpenCode / Codex / Copilot / Conductor）都以“每任务独立 worktree/workspace + 独立分支 + 单合并入口”为主线。本仓特有约束：父仓 + MediaServo 子模块、生成层不入库、本机 Git 2.25.1 无 `worktree add --recurse-submodules` 且含子模块 worktree 普通 remove 被拒、主 `target/` 约 48G、webrtc 缓存绑 `target` 路径。
- **Decision**: 用户选 A（最小增量治理，不新增技能/平台/门禁）：① 一任务/批次 = 一 worktree + 一分支 + 一会话；主工作区（父仓 `chengxuewen/dev` + 子仓 `main`）只做唯一集成线，一次只合一个分支并在合并后的树上重跑门；活跃 worktree 2–4 个；② 共享热点（`.opencode/opencode.json`、两仓 `.agents/memorys/*`、`docs/plans/README.md`）单写者归集成/收尾，worker 只写分支内 plan/evidence；③ 共享主 `3rdparty/MediaServo/target/`（`CARGO_TARGET_DIR`）或只在集成车道重构建，Docker/SFU/weaknet/浏览器只保留一个运行时车道；④ 子仓任务分支串行合入子仓 `main`，再把父仓指针指向合并后提交（同父提交，N39/3.6）；⑤ worktree 落 `../ms_rtc-worktrees`（`.opencode/opencode.json` 的 `worktree.directory`）；新 worktree 先 `./msrtc.sh init` + `bootstrap.sh`/`agents sync`，子仓建 `wt/<name>` 分支；⑥ 记忆索引/编号与 `agents sync/check` 由收尾会话跑。
- **落点**: `branch-isolation-and-closeout/SKILL.md`（1b/1c、Multi-session、3.6/3.7、Gate boundary）、`parallel-subagent-delivery/SKILL.md`（跨会话路由、Forbidden 8、Relations）、`rules/common/development-workflow.md`（Multi-session parallel development）、`rules/common/lesson-memory.md`（单写者）、父仓 `.opencode/opencode.json`（`worktree.directory`）。
- **验证**: `agents check` ✓、`skill_lint` ✓、`rules_lint` ✓、`MEMORY-INDEX` ✓、`NUMBERING` ✓、JSON parse ✓、`git diff --check` ✓。未做/未验：native Windows worktree 流程、OpenCode 原生 worktree 是否自动初始化子模块（skill 用 `test -f` 兜底）、实际冲突合并演练。

## D314: repo-audit Full #6 六项裁决落地口径 (2026-12-16, user-adjudicated one by one)

- **Context**: `2026-12-16 repo-audit Full #6` 列出 6 组需要裁决的治理收口项：NO-PARENT 回归、PIT-290..295 缺口、父仓 commit-lint 历史红、英文/品牌门、3 个 orphan 脚本、memory 的 2D 归属。用户按 Adjudication 1..6 逐项裁决，全部选 A。
- **Decision**:
  - **Adjudication 1 = A**: NO-PARENT 回归整改——子仓 skill/rule 写仓库根通用版；父仓特例（`../ms_rtc-worktrees`、`./msrtc.sh init` 等）移入父仓 `.agents/shell/entry.md`；不扩 `parent-literal-allow.txt`。
  - **Adjudication 2 = A**: PIT-290..295——追加 6 个占位条目（引用 `d2bf8e9^` 历史摘要）并在 `VOID_PIT` 登记；不重造正文。
  - **Adjudication 3 = A**: 父仓 `scripts/commit-anchor` 推进到当前 HEAD，历史 743 提交 grandfather、未来严格；同时无争议重拍 `msrtc-help.golden`。
  - **Adjudication 4 = A**: 英文门 16 文件 / 品牌门 7 文件按 C49 与品牌政策逐文件修复；功能性测试数据、中文触发词、`msrtc-*` 清理识别才用 pragma/窄 allowlist。
  - **Adjudication 5 = A**: 3 个 orphan 脚本按用途收编——能自动化的接门，确需手动的写文档/说明，确认被替代的删除。
  - **Adjudication 6 = A**: memory 升为 2D 第九资产——`repo-audit` 2D 表加 memory 行、标题/描述 eight→nine、`report_2d.sh` 加 memory 门复用行。
- **Status**: 2026-12-16 六项已实施并验证（NO-PARENT ✓、docs-numbers ✓、parent ci ✓、english/brand ✓、scripts_lint orphans 0、memory 9-asset ✓）；已提交：child `c837fce` + `0b189fa` + `a2e1c6c`，parent `4bac7a0`（工作区干净）。

## D315: `--no-web` 保留 diag 运行 + 启动失败检测按 expected 集合 (2026-12-17, user-adjudicated one by one)

- **Context**: 代码评审在未提交改动里发现两个阻塞：`--no-web` 白名单未含 diag 导致 diag 被停；新启动失败检测扫全量 oxmgr rows 把故意 stopped 的 web 判成 FAILED。按裁决 1/1 给三选项（A 保持 diag 运行 / B 与 web 一起停 / C 新增 --no-diag），用户选 A；其余评审建议（提示语、logs diag、测试、注释）一并采纳。
- **Decision**: `--no-web` 语义 = 只移除 web，weaknet/diag 保持运行（`no_web_only_list` 派生自 `expected_apps`）；启动失败检测只校验 expected 进程并检查缺失；`logs` 支持 `diag`；失败提示给正确命令。diag 存储路径迁移到 `run/diag` + `run/diag-capture`（C81/PIT-322）。
- **验证**: `cargo test -p mediaservo-server --bin mediaservo-server lifecycle::` 110 passed；`cargo clippy -p mediaservo-server --bin mediaservo-server -- -D warnings` clean；release 重建替换 `out/server/bin/msrtc-server`；live `./msrtc-server status` exit 0；`./msrtc-server logs diag` 命中日志；compose YAML 解析 + `gate-prod-compose-safety.sh` ✓；未做镜像重建与 live `--no-web` e2e（同机共享 iceoryx2 总线冲突，见 PIT-192）。
- **Status**: 2026-12-17 已实施；代码改动未提交/未推送（子模块工作区）。
