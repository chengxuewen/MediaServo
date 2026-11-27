# MediaServo Status

**生成**: 2026-08-26| 决策: 53 条目 (D196-D254, 含跳号)| Phase: 3 完成 + deck 三域 + field MVP + H1 data 域 + H2 音频会议 + 整支审查 C1/I1/I2/I3 + three-mode-build || 379 commits | 22 skills | mediasoup 0.24.1 | PIT-107 | 分支: main (C1 transport_id 注册表 + I1 room 接线 + I2 dev 守卫 + I3 StatusReport 门 + T6 C13 双轨化) || Crate | Lib Tests | Integration | 备注 |
|-------|:---------:|:------------:|------|
| mediaservo-common | 82 | — | +SfuStatsRequest/SfuStats (H2) |
| mediaservo-media | 107 | — | |
| mediaservo-webrtc (stub) | 48 | 67+ | track_sink + set_video_encoder_backend |
| mediaservo-webrtc (webrtc-sys) | 20 | 49+ (4 ICE 预存) | +AudioTrackSource 音频发送 (H2, PIT-105 阻塞 RTP) |
| mediaservo-webrtc (webrtc-rs) | 11 | 29 (9 SDP/ICE 预存) | |
| mediaservo-codec (stub) | 0 | 32 | |
| mediaservo-codec (FFmpeg) | 0 | 35 | |
| mediaservo-codec (GStreamer) | 0 | 27 | pixi 环境 | 决策: 50 条目 (D196-D246, 含跳号)| Phase: 3 完成 + deck 三域 + field MVP || 373 commits | 22 skills | mediasoup 0.24.1 | PIT-97 | 分支: main (field Push/Pull 协商全通 + SFU 多 IP) || Crate | Lib Tests | Integration | 备注 |
|-------|:---------:|:------------:|------|
| mediaservo-common | 72 | — | EncoderStatus 信令 + codec 字段 |
| mediaservo-media | 107 | — | |
| mediaservo-webrtc (stub) | 48 | 67+ | track_sink + set_video_encoder_backend |
| mediaservo-webrtc (webrtc-sys) | 20 | 49 (4 ICE 预存) | get_stats 接线 + setCodecPreferences |
| mediaservo-webrtc (webrtc-rs) | 11 | 29 (9 SDP/ICE 预存) | |
| mediaservo-codec (stub) | 0 | 32 | |
| mediaservo-codec (FFmpeg) | 0 | 35 | |
| mediaservo-codec (GStreamer) | 0 | 27 | pixi 环境 |
| mediaservo-server | 67 | 32 (27 e2e + 5 integration) | +3 SFU E2E (Linux only) |
| mediaservo-host | — | E2E 脚本 9/9 ✅ | macOS native |
| mediaservo-client | — | E2E 脚本 9/9 ✅ | macOS native |
| mediaservo-link | 32 | 跨进程 e2e 4 | 设备侧 SDK: FrameBus/Registry/ACL/令牌 + SignalClient |
| mediaservo-deck | 10 | — | source(采集 stub)+record(MP4 mux)+playback(回放) 三域 + 闭环 e2e |
| mediaservo-field | 8 | push_e2e 6 | 推流链路完成: 信令/协商/帧发布 + C ABI (field-c) |
| mediaservo-field-c | 4 | — | C ABI 绑定 (bindings/c, 11th member) |

### macOS E2E 验证 (2026-07-24)
```
Host (macOS) → WS :9800 → Docker Server → WS :9800 → Client (macOS)
                         └── P2P WebRTC (574 bytes relayed) ──┘
9/9 tests pass: Server health → Build → Host connect → Client connect → SDP → DC → Relay
```

| Phase | 状态 |
|-------|:----:|
| 0-1 基础设施 | ✅ |
| 2a-2d mediasoup SFU | ✅ |
| 3A P0 安全+容错 | ✅ |
| 3B P1 日志+文档 | ✅ |
| 3C P2 高级特性 | ✅ |
| Docker/CI/DevContainer | ✅ |
| macOS E2E 验证 | ✅ |
| Admin Dashboard (P1-P5) | ✅ |
| Admin Dashboard (P6) | 🟡 |
| 设备侧四 SDK 设计 (D222-D243) | ✅ |
| link IPC Phase 1 (FrameBus/Registry/ACL/令牌) | ✅ |
| link Phase 1b (SignalClient WS 信令) | ✅ |
| deck Phase 2 最小闭环 (采集→FrameBus→落盘) | ✅ |
| deck playback 域 (Player demux+decode) | ✅ |
| field MVP (组合门面, 10th member) | ✅ |
| producer-label 设备房+流标签（host/server/协议/前端全链） | ✅ (2026-10-09 端到端 6/6) |
| admin web label 迁移（设备房寻址+expectedLabel 过滤+标题） | ✅ (2026-10-09, 未提交) |
| config-unification P1（web.port/sfu.port/weaknet_port + resolve_port） | ✅ (2026-10-09, 未提交) |
| oxmgr 方案 Y 固化（3rdparty/oxmgr 档案+shell 注入+deploy 硬门） | ✅ (2026-10-09, 未提交) |
| peer_suffix 设备房唯一化（PIT-212） | ✅ (2026-10-09, 未提交) |
| OpenCode 配置优化 | ✅ |
| Doc-Audit 完整审计 | ✅ |
| OMO 插件版本审计 | ✅ (4.19.2→4.19.3 patch) |

## H2 音频会议房间完成 (2026-08-19, 4 commits)

- **音频房间 = 复用 SFU 机制**: room_id 前缀约定 `audio-<vehicle-id>`（非新 RoomType）——同机 Router 隔离，transport/produce/consume 全复用；房间语义（全互连 opus）由 ① produce 门（音频房间禁视频 producer, 4031+审计）② 客户端全订阅 表达
- **协议**: +SfuStatsRequest/SfuStats（producer/consumer RTP 统计 — e2e 媒体面证据 + H3 面板数据源）; 网关 rewrite_room 对 audio- 房间直通（子进程已用规范名）
- **G3 门**: 音频房间 join = 既有 RoomJoin 门（device 自动 / 账号白名单 / dispatcher/admin 任意车 — room_owners 存设备 ID 天然正确）; produce = 既有 can_produce（账号禁发 — 舱端只听，两方发言待 D-H11 修订）
- **webrtc-sys 音频发送**: TrackKind::Audio 真实后端 — AudioTrackSource + capture_frame(PCM i16) → libwebrtc opus; create_track_sender/audio + factory/peer_connection 接线; write_frame(kind=Audio) = PCM 10ms 帧（非编码字节）
- **host-audio 进程**: 真实实现（信令→Send transport→协商→Produce→tone 合成源 10ms 推流 + NewProducer→Recv transport→Consume 全订阅 + SfuStats 周期日志 + SIGTERM/--duration 优雅退出 0）; ALSA/MMAPI 麦克风 = Phase I+ 文档化后续
- **PIT-105（阻塞）**: libwebrtc 音频编码不产 RTP（capture_frame 成功、sink 交付实证，outbound 零包）— 音频媒体面证据 byte_count>0 挂起; e2e 断言 wiring 证据（3 producer + 6 consumer 全 Audio kind + 统计可达）
- **测试**: server 135（Docker）+ e2e_audio_conf 2/2 + host_audio_e2e 2/2 + e2e_sfu 4/4 + codec_prefs 6/6 全绿

## 决策状态

| 决策 | 内容 | 状态 | Phase |
|------|------|:----:|:-----:|
| D124-D190 | (见 decisions.md) | ✅ | 0-3 |
| D196 | Admin Dashboard 架构 | ✅ | 4 |
| D197 | D87 范围限定 (Client GUI only) | ✅ | 4 |
| D198 | SFU Server-Offer 架构 | ✅ | 4 |
| D199 | Instructions 精简化 | ✅ | Config |
| D200 | OMO Agent 模型分配优化 | ✅ | Config |
| D201 | Pre-commit Hook | ✅ | Config |
| D202 | Global Provider Config 修复 | ✅ | Config |
| D203 | Agent 模型层级最终确认 | ✅ | Config |
| D204 | ecosystem-scan 技能体系 | ✅ | Config |
| D205 | skill-router 技能创建 | ✅ | Config |
| D206 | Docker 国内镜像加速（部分修订: cargo tuna→rsproxy） | 🟡 | Config |
| D207 | 预构建 dev 镜像（机制修订: compose pull） | 🟡 | Config |
| D208 | 构建优化策略实施（详见 docs/reference/codec/build-optimization-strategy.md） | 🟡 | Config |
| D209 | 项目重命名 OMSPBase→AUDEMSP（217 文件/2363 处） | ✅ | Config |
| D210 | 帧时间戳锚定单调真实时钟（11s→2.35s 关键帧间隔） | ✅ | Pipeline |
| D211 | 帧率必须匹配 libwebrtc 编码器配置 — 帧循环绝对时间轴 | ✅ | Pipeline |
| D212 | docs/reference Diátaxis 重组 + 计划体系清理（C19） | ✅ | Docs |
| D213 | Agent 上下文爆炸治理 — instructions 瘦身 + 六模型 1024K + .agents 精简 | ✅ | Config |
| D214 | audemsp-webrtc 补全 W3C API 面 + Host SFU 标准协商（C18） | ✅ | WebRTC |
| D215 | client P2P 迁移到通用 W3C API — 修复 feature 不匹配 | ✅ | WebRTC |
| D222-D226 | 设备侧四 SDK 主架构 (link/field/client/deck) + API 单层会话型 | ✅ | SDK |
| D235-D239 | link IPC: 去中心化 SHM 注册/静态 ACL/能力令牌 Ed25519/派生 topic | ✅ | SDK |
| D240-D241 | 交付单动态库 + soname/ABI 纪律 (additive-only) | ✅ | SDK |
| D242 | link 底座选 iceoryx2 0.9.3 (spike 实证 684MB/s) | ✅ | SDK |
| D243 | FrameMeta 定长 LE + format/version, FlatBuffers 推迟 | ✅ | SDK |

## Admin Dashboard 测试

| Crate | Lib Tests |
|-------|:---------:|
| audemsp-common | 71 (+3) |
| audemsp-server | 32 (新增 admin) |
| audemsp-server e2e | 25 |
| audemsp-server integration | 5 |

## SFU Video Playback

| Phase | 状态 |
|-------|:----:|
| Docker SFU Foundation | ✅ |
| Browser SFU Client | ✅ (Server-Offer) |
| Admin WS SFU Routing | ✅ |
| Web UI (Video Grid + Metrics) | 🟡 |
| Host SFU Produce | ✅ (标准 answerer 协商, squares) |
| Integration E2E | ✅ (4/4 纯外部模式 + 浏览器渲染) |

### SFU 已完成

- ✅ `connect_transport()` 实现 (sfu.rs:331-371)
- ✅ signaling.rs ConnectWebRtcTransport handler 调用实际连接
- ✅ admin.rs 同步修复
- ✅ 浏览器 sfu-client.ts consume 消息补充 rtp_capabilities
- ✅ `default_router_options()` — Router 默认 codec (Opus+VP8+H264)
- ✅ signaling.rs peer_id 一致性修复 — 统一使用 session peer_id
- ✅ `e2e_sfu_consume_pipeline` 测试 — Host produce → Consumer consume 全链路
- ✅ SDP BUNDLE MID 修复 — `a=mid:video`/`a=mid:audio`
- ✅ Consumer late-joiner sync — `list_producers()` + pending producer queuing
- ✅ Host RTP parameters 修复 — payloadType + H264 codec
- ✅ WebRtcServer 单端口 — port 20000

#### 2026-09-01: branding-completion — 裸机物理名品牌化收口（D269）

| 项 | 状态 | 说明 |
|----|------|------|
| server 品牌装配（`bin/{brand}-server`+根级快捷） | ✅ | 双探源幂等/`_derive_brand_server`/oxfile 陈旧检测强刷/白名单/clean 品牌态（Momus 3 BLOCKER 全修） |
| `mediaservo-client` 出 host 树 | ✅ | tar 契约收窄；白名单同轮清存量；build/stop client cargo 面不动 |
| `host-streamer` 兼容链退役 | ✅ | 实证冗余（oxfile 全指 msrtc-*、src 字面量仅测试）；streamer 自报 src 改 app_prefix 派生（默认品牌逐字节不变） |
| 验收 | ✅ | /tmp 矩阵全绿：fresh/迁移/二次部署/空brand防护/clean/package tar/host 布局/真实起停+登录 200 |
| 事故 | 2 | PIT-171 内联凭证脱敏假 401（系统无 bug）；PIT-172 cp -al 夹具 pid 硬链 → clean 误杀生产 9800（已恢复为 oxmgr 簇管理，restart_policy 自愈） |
| UX 缺陷补刀（用户报障轮） | ✅ | ① `-h/-H/--help` → USAGE（原先 -H 落 daemon 撞 C35 panic）；未知选项 exit 2（守护实际只认 --config，回落面收紧无兼容损失）；② **oxfile 迁移 env 回吸收**：改名重渲染时旧 [apps.env] 按 app 名自动补入新文件（只补缺不覆盖 baked 值）+ 旧文件备份 run/oxfile.toml.bak——PIT-172 同族的"迁移税"根治，用户实测复现（start 失败=env 丢）后落地 |
| 生产迁移 | ⏳ 待用户 | `out/server` 重跑 `build:deploy server` 自动改名迁移（oxfile 重渲染+[apps.env] 手工项需重加——当前 live 有 RUST_LOG/ALLOW_DEV 两条，迁移后按提示重加）；out/host 集群拔链切换 = 下次例行 deploy 生效（本轮二进制未重编，旧链保险丝随 cli 拔除——**注**：现存 8/28 msrtc-host 二进制 spawn 走 oxfile command 路径，无风险） |

## 下一步

1. Host RTP 发送 — 需要 ICE/DTLS 握手完成（当前 webrtc-rs PeerConnection 无 candidate pairs）
2. Playwright 端到端验证
3. 浏览器 ontrack → video.srcObject → 视频帧渲染

### 三种模式构建 (2026-08-26, three-mode-build T6)

| 模式 | 构建 | 运行 | 调试 | 说明 |
|------|------|------|------|------|
| ① 原生 | `pixi run build-server-native` | `pixi run run-server-native` | `pixi run run-server-native --foreground` | 开发/调试主路径 |
| ② 单容器 prod | `./mediaservo.sh build server --image runtime` | `./mediaservo.sh up --env prod` | — | 发布镜像 |
| ③ compose dev | `docker compose build` | `./mediaservo.sh up --env dev` | compose 附着 | 开发环境（延后） |

**C13 修订**：原「统一 Docker」→ 双轨（原生主 + Docker 兜底），详见 conventions.md C13。

## VideoSource 统一帧源接口 (2026-08-11, 计划 video-source-unification T1-T4)

- WebRtcTrackSink (audemsp-webrtc): 同步 VideoSource 广播 → bounded(3) channel → 异步 write_raw_i420_with_ts (c56bd87)
- Host B5 手写循环 → VideoFrameGenerator + TimestampOverlay (Combined/TopLeft) — 时间戳水印修复 (acd28d9)
- PIT-81: generator 绑定 main 级作用域修复 (7642960); e2e 脚本 headless shell (6268cf4)
- 验证: 关键帧 2.0s 不回归 + 浏览器首帧渲染 + 水印像素确认 + e2e_sfu 4/4

## setCodecPreferences 实现与验证 (2026-08-11, 计划 set-codec-preferences T1-T5)

- transceiver_set_codec_preferences: track_id 定位（mid 协商前不存在）+ fmtp 双向映射 (fc49f07)
- 6 场景矩阵 e2e_sfu_codec_prefs + offerer 机制验证 (732845e)
- 实证结论: ① offerer 偏好生效（offer codec 序重排, H264>VP8）② answerer(SFU) 偏好对
  answer 无效（libwebrtc 按 offer 序取交集）→ SFU 固定 codec 走 reduceCodecs
  ③ VP9/AV1 负向: InvalidAccessError 语义（set 拒绝/空列表）

## 编码器软/硬后端 + codec 配置 (2026-08-11, 计划 encoder-backend-codec-config T1-T7)

- set_video_encoder_backend: PcBackend track_id 分派 → SetEncoderSelector (d4e641e)
- offer codec 参数化 (config.encoder.codec) + backend 接线 + EncoderConfig.codec (78d95c4)
- H264 42e01f 全链路: router profile 统一 + produce parameters + 浏览器 consume 双 codec (75a849a)
- 验证: auto→VP8 / h264→浏览器 1280x720 渲染 / vp8 / vp9→Error 5000 / backend=software

## Web 端编码状态展示 (2026-08-11, 计划 web-stream-stats T1-T6)

- EncoderStatus 信令 + webrtc-sys get_stats 接线（ToJson 解析, encoder_implementation）(1a46296)
- Host 2s 周期上报 + server room 广播 relay（should_relay + DeviceStream 放行）(1678e8c)
- sfu-client StreamMetrics 扩展 + VideoPlayer ToDesk 风格分组面板（连接质量/编解码器/系统性能）(da16c33)
- 验证: 面板显示"软编/OpenH264/H264/30fps/1280x720" + encoder_status 4 次接收 + 全量回归

## stats 面板修复 (2026-08-11)

- 闪烁: 双数据源交替覆盖 → mergedMetrics 合并累加器（6df4630）
- 码率: 累计 bytesReceived 当瞬时 → 增量计算
- 验证: 3 采样稳定（libvpx/VP8/30fps/软编）

## 2026-08-11 长会话总览（7 计划 + 3 修复）

- OMO 配置迁移: .opencode/oh-my-openagent.jsonc → .omo/omo.jsonc（c2e9dd2）
- VideoSource 统一帧源: WebRtcTrackSink 桥接 + B5 替换 + PIT-81（c56bd87→9349a2c）
- setCodecPreferences: track_id 定位 + 6 场景矩阵 + D217（fc49f07/732845e）
- 编码双轨: set_video_encoder_backend + offer codec 控制 + D218（d4e641e→75a849a）
- Web stats 面板: EncoderStatus + get_stats + ToDesk 分组 + D219（1a46296→5ef7ff5）
- 修复: 面板闪烁(PIT-82) + 码率增量 + 解码器降级链 + 透明度（6df4630→4302f93）
- Router 5 codec: VP9(99)/AV1(97) 启用, H265 待 mediasoup 绑定（fdcd708）
- 记忆: PIT-81/82/83/84 + D217/218/219 + edit-safety 规则 9/10

## Jetson 构建 + H264/AV1 硬编可用 (2026-08-12)

- pixi.toml 补 `linux-aarch64` 平台 + `[target.linux-aarch64.activation.env]` 统一系统工具链（gcc 10.5）
- .cargo/config.toml `[target.aarch64-unknown-linux-gnu]` linker=/usr/bin/gcc + `-B/usr/bin/` rustflags
- vendor/webrtc-sys/build.rs 回滚至上游（conda workaround 移除）
- **验证**: `audemsp.sh build host` Finished; ldd 0 not-found; C++ 全链路 gcc 10.5
- **人工验证: Jetson H264 + AV1 硬编码器可用**（backend=hardware + codec=h264/av1 走 Jetson MMAPI 编码器）
- 记忆: PIT-85 + D220 + C23

## BWE 反馈链路恢复 (2026-08-12, sfu-negotiation-completion T1-T4)

- **三段缺口修复**: ① host 自构 offer 补 transport-cc/abs-capture-time extmap + nack/pli/fir rtcp-fb（3809273）② produce 参数补 headerExtensions（d807b2c）+ codecs rtcpFeedback transport-cc（6e67fc1, mediasoup TCCS 启用条件）③ 浏览器 consume 侧 buildRemoteSdp extmap/rtcp-fb + rtpCaps headerExtensions（6e67fc1）
- bitrate_kbps 语义修正: 仅 GStreamer 管线, WebRTC 编码码率用 min/max_bitrate_kbps（885f784）
- **验证**: 浏览器 1987-2003 kbps（max=2000 命中）+ 1280x720（修复前 502k@640x360）+ 30fps + 关键帧 2s; e2e_sfu 4/4
- 记忆: PIT-86 + 审计文档 docs/reference/webrtc/sdp-negotiation-bitrate-audit.md

## 平均编码耗时上报 (2026-08-12, encode-time-stats T0-T4)

- EncoderStatus.avg_encode_ms（ΔtotalEncodeTime/ΔframesEncoded 增量, 2s 窗口）+ 面板"系统性能"组显示
- 实证: 9.0ms/帧 (AV1 软编 1920x1080); libaom 软编白名单修复
- T0 顺手修: admin 路由 /admin/ 尾斜杠 + SPA fallback（axum 路由语法必须统一 *path, Arc 共享 html）
- commits 2fde281/a814ae5/059abc0

## ICE Failed 自愈 (2026-08-13, PIT-87)
- host `on_ice_connection_state_change(Failed) → exit(1)`, systemd Restart=always 拉起（05d89db）
- 验证: restart server → Disconnected → Failed → 进程退出; 重新拉起全链路恢复

## 重命名 MediaServo (2026-08-13, D221)

- AUDEMSP → MediaServo 全量重命名（T1: 259 文件机械替换 + 7 crate 目录/CLI mv; T2: AUDE 生态剥离 docs; T3: compose name/service/pixi 名）✅
- 定位: 独立部署实时媒体伺服平台（监控/NVR + 会议 + 桌面 + 遥操作），脱离 AUDE 生态（D221 修订 D209）
- 命名冲突实证 0/0/0（crates.io/npm/GitHub）; 保留面: 仅 .agents/（历史提及）; docs 调研存档/vendor 已统一 MediaServo
- T4 构建测试: 部分阻塞（webrtc-sys workspace 级构建失败, 疑磁盘/并行竞态, 与重命名无关已取证）; T5 运行时验证待完成

## 2026-08-13 长会话总览（重命名 MediaServo 全链完成）

- **重命名执行**（T1 eb7c0f7 / T2 dc46fbb / T3 480327d）: 259 文件机械替换 + 7 crate 目录/CLI mv + AUDE 生态剥离 + compose name/service/pixi 名
- **保留面收窄**（01a1f92）: 用户指令"仅 .agents 保留"——docs 调研存档/vendor/.sisyphus/.omo 统一 MediaServo（47 文件 1118 处）; 全仓 audemsp 仅剩 .agents 82 处
- **计划清除**（8bb8d19）: docs/plans 8 个 + .omo/plans 3 个全部清除（备份 /tmp/plans-backup-20260813）; git 跟踪残留 audemsp-codec acceptance-criteria 同步移除
- **doc-audit 三轮**: ① 9 项发现全修复（D221/conventions/status/AGENTS/技能）② 外部 16:10:58 批量替换污染 33 文件 → 恢复保留面（PIT-89）③ 回归闭环（仅 commits 漂移同步）
- **D221 修订**: 保留面 memorys/plans/research → 仅 .agents/; .sisyphus/.omo plans 已清除
- 遗留: gitee 仓库改名（外部）、T4/T5 待完成（webrtc-sys workspace build + 运行时验证）

## link IPC Phase 1 + SignalClient Phase 1b (2026-08-14)

### 设计落盘（D222-D243）
- 四 SDK 主架构: `docs/architecture.md §7` + `docs/modules/04-sdk-layers.md`（Rust crate 静态链接 / napi / C++ 绑定三角取舍）
- API 契约: `docs/modules/20-sdk-api-contract.md`（单层会话型; link=attach(frame,header)-per-session/publish/subscribe/close）
- link IPC 专题: `docs/modules/21-link-ipc.md`（五决策 + 风险登记表）
- 计划: `docs/superpowers/plans/2026-08-14-link-ipc-phase1.md`

### mediaservo-link 实现（8th member, 32 tests 全绿）
- **FrameBus** (iceoryx2 0.9.3, D242): topic_service 统一 `subscriber_max_buffer_size(1)+enable_safe_overflow(true)+max_publishers(1)`;
  open_or_create SystemInFlux 重试; publisher 缓存持防交付丢失; subscribe 后台线程 latest-slot; attach=验签→ACL→registry
- **Registry** (D235): 进程本地 NODES+PUBLISHERS 表, attach 即注册, mark_publisher 活跃追踪; 跨进程发现留 Phase 2
- **静态 ACL** (D237): Role(Capture/Processor/Pusher/Recorder/Control/Perception/Puller) 矩阵 + 通配 `camera/*` + deny 审计日志
- **能力令牌** (D238/D243): Ed25519 非对称签发/验签 (leeway=0), FrameMeta 定长 LE=36B (seq/w/h/format/version/is_keyframe/ts_mono/ts_epoch)
- **e2e** (T6): capture→processor 拼接→pusher 三进程零拷贝 (1080p 3.1MB) + ACL/单发布者负例
- **SignalClient Phase 1b**: WS 信令复用 common SignalingMessage/PeerRole; PSK 认证→RoomJoin→RoomJoined;
  SignalSession::events(broadcast)/send/close; LinkError::Signal; mock WS server 测试 2 个
- 多进程测试: framebus_pub 子进程 (tests/framebus_multiproc.rs); 跑 link 测试前需 `rm -f /dev/shm/iox2_*` 清残留

## deck Phase 2 最小闭环 (2026-08-17)

- **mediaservo-deck** (9th member): MediaDevices/CameraSource(stub 彩条, VideoFrameGenerator 复用) + FrameStream(有界 chan latest)
- **Recorder**: I420→x264→MP4 mux (ffmpeg-the-third 6.0, spawn_blocking worker, StopSignal 共享 running)
- **闭环 e2e** (closed_loop.rs): Capture 发布 I420 → FrameBus 传输 → Pusher 订阅 → Recorder 落盘 → ffprobe 实证 h264/55帧/1.80s/解码零错误
- **环境/依赖变更**: codec ffmpeg-the-third 5→6 (FFmpeg 9.0 Linux pixi + 8.1 macOS 双平台; 5.0 绑定编译失败); media backend-native 首次编译暴露 P010 未覆盖 match (顺手修)
- **关键踩坑**: ① Recorder worker 残留重复循环段 → first 帧二次编码 → muxer 报错无 trailer (moov 缺失) ② codecpar 手动填缺 SPS/PPS extradata → codec_name=unknown → 改 copy_parameters_from_context(enc.0) ③ pts 单位: time_base 必须 1/1_000_000 (µs 标尺) 否则 µs 值当 tick → duration=117s 假时长
- FrameBus 非 Clone → 发布泵 Arc 共享; iceoryx2 跑前 `rm -f /dev/shm/iox2_*`

## deck playback 域 + workspace 回归 (2026-08-17)

- **Player**: demux(format::input) + decode(decoder::Video 即 open 后 Opened), next_frame/duration_secs
- **e2e**: 录制→回放 roundtrip 实证 37 帧解码 @320x240; duration 校验
- **deck 三域契约主体全部落地**: source/record/playback (10 tests)
- **workspace 兼容修复**: ① deck 依赖 media 默认 backend-yuv-sys (原 backend-native 与 host
  默认特征并集冲突 → compile_error "Only one backend") ② playback feature gating
  (无 backend-ffmpeg 时明确报错) ③ yuv-sys 需 `LIBCLANG_PATH=$PIXI/lib`
- **磁盘教训**: target/debug 16G + 根分区 99% 满 → `ld: Bus error` (collect2 signal 7),
  全量回归假失败; `cargo clean` 释放 17G 后恢复 (PIT-95)

## field 组合 SDK MVP (2026-08-17)

- **mediaservo-field** (10th member): FieldError(From<LinkError>/From<DeckError>) + re-export 闭环
- **组合 re-export**: link(SignalClient/FrameBus/CapabilityToken/NodeAcl/Role/FrameTopic) + deck(CameraSource/Recorder/Player/Container/DeviceId)
- **会话门面**: PushSession/PullSession + SessionEvent 类型; connect 明确报 Phase 2 (避免静默)
- **依赖方向**: field → webrtc(默认 stub) + link + deck (C21 单向无环); webrtc 无 feature 时回落 stub (零外部依赖)
- 4 tests: re-export 一行依赖闭环 / 错误代理 / session stub / 令牌 API
- 下一步: PushSession/PullSession 接 host 推流链路 (webrtc-sys Linux 构建注意)

## OMO/OpenCode reasoning 治理 (2026-08-17, D246 + PIT-96)

- **根因修复**: 全局 provider 5 个推理模型 `supportsReasoning: false→true`（premium-max/-1/-2, deepseek-v4-pro, deepseek-v4-flash）→ reasoning_content 走结构化 thinking part（不进 content）
- **源头抑制**: fast 层 8 agent（librarian/explore/metis/sisyphus-junior/artistry/quick/writing/unspecified-low）显式 `reasoningEffort: "low"`（覆盖 80% 调用量）
- **压缩治理**: 项目 `compaction: { auto: true, tail_turns: 15 }` 保留最近 15 轮思维链 verbatim
- **顺带**: metis models 列表 premium→fast 对齐; apiKey 明文 `{env:NEW_API_KEY}` 脱敏
- **生效前提**: `export NEW_API_KEY=...` + 重启 opencode（配置启动时加载）
- **验证待办**: 重启后 oracle 一轮 → `grep '"type":"thinking"'` session 存储应为结构化 part；若无 → 网关别名侧拼接 content，下一层修网关

## 重命名 T4/T5 基线验证完成 (2026-08-17)

- **原生 check**: `pixi run check` 通过（3m58s, 33 警告无错误）— webrtc-sys 并行竞态未复发（PIT-95 磁盘 clean 后确认解除）
- **server Docker**: 修 Dockerfile fetch 层缺 link/deck/field manifest（新增 8/9/10th member 未同步, dev/builder 两 stage）→ check-server 通过（4m16s）
- **运行时**: e2e_sfu 4/4 + codec_prefs 6/6 全绿（host 原生 + Docker server, PSK=mediaservo-dev）— 重命名后首次运行时实证
- commit 4d8aff8

## 重命名 T4/T5 基线验证完成 (2026-08-17)

- **原生 check**: `pixi run check` 通过（3m58s, 33 警告无错误）— webrtc-sys 并行竞态未复发（PIT-95 磁盘 clean 后确认解除）
- **server Docker**: 修 Dockerfile fetch 层缺 link/deck/field manifest（新增 8/9/10th member 未同步, dev/builder 两 stage）→ check-server 通过（4m16s）
- **运行时**: e2e_sfu 4/4 + codec_prefs 6/6 全绿（host 原生 + Docker server, PSK=mediaservo-dev）— 重命名后首次运行时实证
- commit 4d8aff8

## field PushSession 推流链路完成 (2026-08-17, 3 slices)

- **Slice 1** (0078f9c): PushConfig/PullConfig/PublishOptions 落地 + connect(cfg) 信令建连 + 事件桥 + sfu.rs 协商纯函数
- **Slice 2** (777b588): publish_video 全链路（transport→answer→Connect→Produce）+ push_e2e 3/3（外部 server, C21）
  - 修复 broadcast 竞态: 先订阅 signal.events() 再发 CreateWebRtcTransport（否则 server 响应快于 subscribe 丢消息）
- **Slice 3** (5487a1a): start_video_frames/stop_video_frames — VideoFrameGenerator→WebRtcTrackSink→TrackSender
  - PIT-81 遵守: frame_generator owned 存会话字段; e2e D4 sender stats 实证 bytes_sent>0 + frames_encoded>0
- field 测试: sfu 3 + 单测 4 + push_e2e 4 = 11 全绿
- 下一步: PullSession 消费链路（subscribe→consume→FrameStream）+ field C ABI 绑定

## MCP 服务器修复 (2026-08-17, 3 commits)

- **context7/grep_app 405 根因**: opencode 1.18 对 remote MCP 走 SSE(GET)，context7 v4/grep.app 只接受 streamable HTTP(POST)
  → 本地桥 `init-mcp-streamable-bridge.mjs`: stdio↔streamable HTTP 转发（SDK 从 oh-my-opencode 包内解析, 零新增依赖）
  · 实测 context7 2 tools + grep_app 1 tool 全通
- **local-github 超时**: `${GITHUB_TOKEN}` 是错误插值语法（opencode 用 `{env:}`）→ 空 token 认证挂起 → 改 `{env:GITHUB_TOKEN}`
- **local-openspace**: 脚本 execSync('pixi') 找不到 → PATH 显式补 ~/.pixi/bin；剩余 pip install github 网络受限（环境性）
- **websearch**: 无 TAVILY_API_KEY → enabled: false
- commits 3d089a2/01c28cd/f9461db

## field PushSession 推流链路完成 (2026-08-17, 3 slices)

- **Slice 1** (0078f9c): PushConfig/PullConfig/PublishOptions 落地 + connect(cfg) 信令建连 + 事件桥 + sfu.rs 协商纯函数
- **Slice 2** (777b588): publish_video 全链路（transport→answer→Connect→Produce）+ push_e2e 3/3（外部 server, C21）
  - 修复 broadcast 竞态: 先订阅 signal.events() 再发 CreateWebRtcTransport
- **Slice 3** (5487a1a): start_video_frames/stop_video_frames — VideoFrameGenerator→WebRtcTrackSink→TrackSender
  - PIT-81 遵守: frame_generator owned 存会话字段; e2e D4 sender stats 实证 bytes_sent>0 + frames_encoded>0
- field 测试: sfu 3 + 单测 4 + push_e2e 4 = 11 全绿

## PullSession 消费链路 (2026-08-17, 2e356af — 协商完成, 收帧挂起收口)

- webrtc-sys: 实现 add_transceiver(kind) 版（add_transceiver_for_media, recvonly 纯接收）— 之前 NotSupported
- PullSession::subscribe: Recv transport → 标准 answerer → Connect → Consume → Consumed
  · on_track 必须在 set_remote_description 前注册（remote sendonly m-line 触发即丢）
  · transport_connected 确认消息跳过（server 惯例, 非真错误）
- sfu.rs: build_remote_sdp 方向参数化（RemoteDirection: ServerSendonly/ServerRecvonly）
- 协商收敛 (37e257d/99e6c85): ssrc 注入 + mid=0 + 完整 rtp_capabilities + W3C 协商顺序 + rtcp-rsize
- **收口结论 (2026-08-18)**: field = 遥控车端 SDK, 只需推流（已完成）; PullSession 消费方是
  client（舱端, 骨架阶段）→ 收帧问题挂起不阻塞 field 交付
  · tcpdump 实证: RTP 完全正确到达 libwebrtc socket (ssrc=Consumed 值, PT=96, seq 连续)
  · track=Live enabled=true, sink 挂载 — 但 on_frame 不触发 = libwebrtc 接收管线/webrtc-sys 集成缺陷
  · C++ 对照程序半成品在 /tmp/opencode/pull_webrtc_test.cpp（编译通过, 链接未解）
  · 归属: client 端开发时攻关（判别: C++ 收帧=Rust 绑定 bug; C++ 不收=libwebrtc 管线问题）
- 诊断工具: push_observe/pull_observe examples + server producer on_trace/dump 观测

## SFU 多 announced IP (2026-08-17, db88829)

- server: MEDIASERVO_SFU_ANNOUNCED_IP 支持逗号分隔多 IP（宿主多网卡）→ 每个 IP 一个 WebRtcServer ListenInfo
- CLI: ip -o addr 按接口名过滤 docker 网桥(br-*)/VPN(tun*)/虚拟接口，仅真实网卡
  · 实测 3 网卡只报 ens32 (192.168.2.127)，排除 docker0/br-*/tun0
- compose: 注释更新（CLI 自动注入; 直接 compose 需手动设 env）
- 不写死要求: 宿主 IP 变化/多 IP 全动态

## field 定位澄清 + PullSession 收口 (2026-08-18)

- **field = 遥控车端 SDK**: 只需视频推流（PushSession 已完成并实证）— 拉流是舱端 client 的事
- PullSession 收帧挂起为已知限制（libwebrtc 接收管线缺陷, RTP 全对但 on_frame 不触发）
- field 剩余收尾: C ABI 绑定（ms_field_*）+ 推流示例/文档 + PushSession 测试补强

## field 收尾完成 (2026-08-18, 3 commits)

- **C ABI 绑定** (cd0fd29): bindings/c/mediaservo-field-c (11th member, cdylib)
  · ms_field_push_connect/publish_video/start_video_frames/stop/close + ms_last_error/ms_field_version
  · include/mediaservo_field.h 手工维护（D241: 稳定 C ABI 面）+ catch_unwind 防护 + 4 tests
- **示例/文档** (16e2f16): vehicle_push.rs (Rust 完整流程) + vehicle_push.c (C ABI 消费)
  + docs/modules/22-field-guide.md（车端集成指引: 流程/前置/已验证能力/已知限制）
- **测试补强** (1fd2895): config 单测 5 + D6 重复 publish 报错 + D7 低码率帧验证
  · 实证: libwebrtc BWE 自适应降分辨率（低码率 scaling down）— 正常行为
  · D5 (PullSession 收帧) 标 #[ignore] 文档化已知限制
- field 测试: lib 8 + push_e2e 6 + field-c 4 = 18 全绿

## field C ABI 交付 — cxx/py 待决策 (2026-08-18)

- **已交付**: C ABI (bindings/c/mediaservo-field-c, cd0fd29)
- **未实现**: C++ (header-only RAII over C ABI) / Python (ctypes 加载 cdylib) —
  按 D227/D240 设计是薄包装（各 ~30min 成本）
- **待确认**: 车端真实消费语言（Rust 主控则 C ABI 即最终交付; C++/Python 主控则补绑定）
- **扩展面**: 契约 §7 规划 link/field/deck/client × c/cxx/py = 12 绑定, 当前仅 field-c

## OMO 配置 schema 修复 (2026-08-18, PIT-97 + C27)

- 迁移把 `model`+`fallback_models` 写成 `models`（复数）→ v4.19.4 schema z.$strip 静默丢弃 → agent 模型回落默认值
- 修复: `.omo/omo.jsonc` 全部改回 `model`/`fallback_models`（19/19 处），保留 D246 reasoningEffort 分层
- 验证: `grep -c '"models"' .omo/omo.jsonc` = 0；重启 opencode 生效

## MCP bridge 退役 (2026-08-18)

- oh-my-openagent@4.19.4 内置 context7/grep_app MCP（dist/index.js 直接 StreamableHTTPClientTransport 注册）→ 移除 `.opencode/init-mcp-streamable-bridge.mjs` + opencode.json 显式配置（1.18 SSE→405 时期的权宜之计，见 2026-08-17 记录）
- 验证: 本会话 context7/grep_app 工具可用、无 bridge 进程

## 绑定矩阵完成 — link/deck/field × c/cxx/py (2026-08-18, D247/D248)

- **C ABI 三件套**: field-c（加固: 共享 runtime/closed/struct_size）+ link-c（signal 4 + bus 4 + 事件泵线程）+ deck-c（camera/recorder/player + backend-ffmpeg + --exclude-libs,ALL）— live e2e 全通（server 收帧/事件泵/91 帧闭环）
- **C++**: 三 header-only RAII（FfiHandle/Result 模式, namespace mediaservo::{field,link,deck}）— 测试全过
- **Python**: ctypes 三子模块（_ffi.py 加载层 + argtypes 全覆盖 + 回调防 GC）— 22 tests + live e2e
- **D247**: 符号前缀 ms_ → mediaservo_（全名, 三重对齐）+ 头文件布局 include/mediaservo/（D248: 手工维护 + abi-drift 门禁, cbindgen 押后）
- **pixi tasks**: build-c / test-cxx / test-py / parity-bindings / abi-drift
- **PIT-98**: 代理并发仓级重命名被 git checkout 冲掉（edit-safety 规则 14）
- workspace 16 members（10 crates + 3 c ABI + 3 空 cxx 载体）; 测试: field-c 8 + link-c 20 + deck-c 19 + cxx 3 套 + py 22

## 绑定矩阵四语言完成 — c/cxx/py/node (2026-08-18, D249/D250)

- **C++ 迁移**: Result 完全迁移 tl::expected 1.2.0（CC0 vendor 3rdparty/ + 原生 API + C++11 门禁，单 commit 5d0aa5c）——计划 docs/superpowers/plans/2026-08-18-cxx-tl-expected.md
- **Node 绑定**: napi-rs 直绑（field/link/deck + Recorder/Player，livekit 同构）+ TS 薄包装 + node:test 5/5 + CLI 接入（build/install bindings 含 node）——真 server 推流/事件桥/录制回放闭环实证
- **关键修复**: FFmpeg 链接补齐（PIT-99）、Recorder 死锁（PIT-100）、libstdc++ ABI（PIT-101）
- workspace 17 members（+ mediaservo-node）; 测试: c 47 + cxx 4 套 + py 22 + node 5
- 运行前置: node 需 LD_PRELOAD pixi libstdc++ 或平台编译; FFmpeg 动态库 LD_LIBRARY_PATH

## C2 streamer 进程完成 (2026-08-19, 105e854)

- **host-streamer 真实现**: --stream/--config/--token → host.toml [[streams]]（camera/codec 缺省 id/vp8）→ FrameBus 订阅 camera/<id>（FrameMeta+紧凑 I420, C1 线格式）→ field PushSession（connect→publish_video 全链路复用）→ TrackSender write_raw_i420_with_ts（C17 ts_mono_ns 透传）→ 2s 出站 stats 日志 → 10s 无帧看门狗退出待重启 → SIGTERM 优雅 0
- **复用**: field PushSession 推流链路 + video_sender() 访问器（additive 6 行）+ link FrameBus::subscribe（latest-slot 背压）+ field D4 证据模式
- **测试**: streamer_e2e 2（坏参 exit 2 + capturer/streamer 双进程→外部 Docker server 收流 bytes_sent=8144 frames_encoded=55, SIGTERM 双 0）; translate +1; host 全量 51 绿; field 18 绿; pixi run check 0 error
- **遗留**: ① oxfile streamer 令牌文件角色须为 Recorder（签发属 B 阶段）② SFU_E2E_* 环境变量是测试约定名，Phase D 正规化

## C5 crash_recovery e2e 完成 (2026-08-19, 1874d6a + 2dd8c9f)

- **实证反转**: "订阅端跨发布端崩溃 stale"是测试断言工件，非 iceoryx2 缺陷 — latest-slot 吞掉重启归零帧（PIT-102）。seq 全量记录证实旧订阅端连接自动重建（重启点 2→0 归零后连续）
- **link 兜底** (1874d6a): 发布端列表每重启只变一次，若那次连接创建被 degradation handler 吞掉则永不重试 → 订阅线程 5s 无帧重建 subscriber（FrameStream 句柄不变，D241；失败保留旧句柄 30s 冷却重试）+ framebus_crash_recovery 测试 2/2（64B@10fps + 1080p@30fps）
- **e2e 完成** (2dd8c9f): 杀前基线 ≥30 帧 + 后台 drainer 确定性断言归零帧；[record] enabled → host-recorder 真实长生命周期订阅端全程存活验证
- 验证: crash_recovery 3/3 稳定（~3s/run）、host 全量 51 绿、link 全绿、pixi run check 0 error

## G4 设备身份配发完成 (2026-08-19, b21c05e)

- **Wire 契约（G2 server 侧实现面）**: RoomJoin 增加可选 device_id/device_secret（serde skip-if-none,
  additive 双向兼容）——缺省 = PSK 路径；携带 = G2 设备认证；失败回 Error（client 已实证明确报错）
- **identity.json**（D-H13 实例根, 0600）: `{device_id: "ms-<12hex>", device_secret: "<64hex>"}`;
  `host init` 幂等——仅缺失时生成, 覆盖会使 server 注册失效; 损坏显式报错（C15）
- **携带链**: host-agent --config → 实例目录 → load_identity → GatewayConfig.device →
  SignalClient::with_device_credentials → RoomJoin（PSK 并存, G2 切换校验）
- **测试**: link wire 2 新增（携带 + 4010 报错）+ common 序列化契约 + identity 单测 3 +
  CLI init e2e + gateway e2e 携带断言; 回归 host 96/link 55/client 13 全绿 + e2e_sfu 4/4 +
  codec_prefs 6/6（live server）
- 验证: `--tests --benches` 编译挂已在 G2 顺手修（d49bd7f bench.rs cfg 门控 + async 特征感知构造）

## G3 舱端分级授权完成 (2026-08-19, c825e76/9c13dfa/e17160f)

- **账号模型（D-H11 选项②, JWT 复用）**: accounts.yaml `{username: {password_hash: "sha256:<hex>", role, vehicles}}`
  — sha256(username:password) 单向哈希 + username 盐（同 G2 devices 存储决策）; 未知用户/错密 wire 逐字一致防枚举;
  POST /api/auth/login → JWT {sub, role, vehicles, iat, exp}（HS256 与 admin_jwt_secret 同 secret 同算法, 12h）
- **四级角色矩阵（roles.rs 纯函数, 表驱动 11 测试）**: viewer/operator/admin/dispatcher ×
  pull(白名单)/control/emergency/config/status/audio; SessionIdentity(Device/Account/Legacy) —
  additive: 仅账号与设备会话启用强制, PSK legacy 不受限（未配置账号部署行为不变）
- **强制点**: ① RoomJoin 门（账号禁 Host 防抢占 + 按房间主车白名单/租户隔离"车 A 不可见车 B" +
  车端 join 登记 room_owners）② EmergencyCommand（operator/admin+车访问权 → 强审计
  谁/何时/车/命令 + 转发车端; 经信令转发 = 可审计 — P2P DC 常规控制协商期已授权, 边界文档化）
  ③ SFU Produce 账号拒绝/车端自动允许（回归实证）④ SFU Consume 账号仅有权车 producer
  （producer_owners 纵深防御）⑤ ConfigPush 入站一律拒绝（server 单向下发）⑥ admin REST
  config push 按 role==admin（check_auth sub→role）
- **审计**: audit.rs EmergencyCommand + AuthorizationDenied 事件 + 有界 256 环形缓冲
  （audit::recent() 运维/测试读; tracing 日志仍是主通道; C15 denial 全审计）
- **错误码**: 4011 未知角色（握手期拒）; 4031 授权拒绝（join/consume/produce/emergency/config）
- **测试**: server 122 全绿（Docker test-server: lib 71 + admin_e2e 6 + e2e 25 + e2e_sfu 4 +
  integration 16）; 原生 --no-default-features 117 绿; live server 回归 field push_e2e 6/6 +
  controller_e2e 1/1; pixi run check 0 error
- **P2P 边界**: 底盘/云台控制走 P2P DC（协商期按角色授权 = 控制权的强制点）; 急停走信令
  转发（强审计要求 — P2P 流量服务端不可见）; DeviceStream 房间 SDP 帧过滤天然阻断
  P2P 协商绕过（租户隔离竞态关闭）

## H1 SFU data 域完成 (2026-08-19, 4 commits)

- **wire (common)**: CreateDataProducer/DataProducerCreated/NewDataProducer/ConsumeData/DataConsumed + SctpStreamParameters (camelCase, mediasoup 官方 sctp-parameters 对齐) — 9 roundtrip 测试
- **sfu.rs**: WebRtcTransport enable_sctp=true（additive, 纯媒体流不受影响）+ create_data_producer/consumer/list_data_producers + SfuPeer data vecs
  · 实证: produce_data 未连 DTLS 也成功（worker 允许）；transport dump sctp_parameters 非空
  · data_message_roundtrip_direct #[ignore] — PIT-104: mediasoup-rs 0.24.1 worker→app 通知通道
    部署级失效（on_message/on_data_producer_close/worker_close 全静默, 官方测试复刻同样失败;
    请求响应正常; worker 侧路由实证 messages_sent=1）
- **signaling**: CreateDataProducer/ConsumeData 处理（方向校验→G3 门→producer_owners 登记→
  NewDataProducer 广播→响应; 拒绝 4031+audit）+ late-joiner list_data_producers 重放
- **e2e**: e2e_sfu_data_domain 4 段（车端 produce_data 放行 + 广播到达 + 授权 consume_data 放行 +
  账号 produce_data 4031）; Docker 全量 134 绿; 原生 75 绿; clippy 0
- **遗留**: 消息内容端到端接收证明阻塞于 PIT-104（upstream）；host 侧 SFU-DC 接线归 H2+


## 整支审查 C1+I1+I2+I3 修复波 (2026-08-20, 67eec0e + 1a11942)

- **C1 (CRITICAL, D-H14 顺序无关)**: Produce/Consume/CreateDataProducer/ConsumeData
  加可选 transport_id（skip_serializing_if, 双向兼容）; SfuPeer 单槽 →
  send/recv_transports 注册表 + producer→transport 绑定表 + 绑定访问器;
  produce/consume/data 按 transport_id 指名绑定, None = legacy 最近创建回退;
  connect_transport 按 id 双注册表查找。客户端绑定链完成: field Push/Pull +
  host-audio + host-legacy 发 Some(transport_id)。TDD: 2 新注册表测试 +
  4 wire 兼容测试。Docker server 95 lib + 6 e2e_sfu 全绿; field push_e2e
  6/6 live 走新路径。
- **I1**: host.toml [signaling] room → oxfile host-agent --room → GatewayConfig.room
  （D3 TODO 关闭; 缺省 vehicle 保持; translate 测试 14/14）。
- **I2**: accounts.docker.yaml dev 占位哈希（admin123/dispatch123/operator123）
  启动 fail-fast（DEVELOPMENT CREDENTIALS DETECTED）; MEDIASERVO_ALLOW_DEV_CREDENTIALS=1
  豁免（dev compose ×2 已设）; 2 新单测。
- **I3**: StatusReport 仅 Device 会话或 Host 角色可上报; 拒绝 4031 + 审计; 2 新单测。
- **streamer_e2e**: admin_rooms() 适配 H3 auth 强制 JWT（dev 账号登录取 token）。
- **recorder_e2e 2/4 既有失败（非本波）**: PIT-107 — livekit libwebrtc.a 内嵌
  demuxer-only 静态 FFmpeg 抢先满足 ffmpeg-the-third 符号 → mp4 mux 失败;
  clean HEAD stash 实证; C30 规则沉淀。修复 = webrtc-sys 符号前缀化/链接序（独立任务）。
- **I4（macOS client e2e 9/9）**: 环境阻塞（Linux 宿主），记录欠账，macOS 回填。

## host 多进程计划收官 + 部署演练 + 工具链治理 (2026-08-20)

- **9 阶段计划完成**（docs/superpowers/plans/2026-08-18-host-multiprocess.md，90+ commits）：OxMgr 管 8 进程（agent/capturer/streamer/recorder/controller/emergency/audio + CLI）——一车一会话（单 WS 网关）+ 崩溃隔离实证（C5）+ 监控四维 + 云端配置闭环 + SFU data 域 + 音频会议（audio-<vehicle-id> 前缀）+ 双包发布
- **人工部署演练**（stub 彩条 VideoFrameGenerator 模拟相机）：install host → init → token → start → 7 进程全 running → server 收 RTP 关键帧实证（bytes_sent=5506/239 帧）；发现并修 3 集成缺口（host-audio --room、Pusher stats 发布权、devices 配发实操——PIT-108）
- **安全**：PIT-103 admin 零认证修复（JWT 中间件）+ 登录页/路由守卫（用户驱动）+ 生产 compose 移除 dev 豁免（PIT-110）+ G2 设备认证（devices.yaml 配发链）
- **工具链**：C31 任务分级（小任务父会话直做——277K 上下文派发实证）；host CLI 完善（-h 完整帮助、位置参数 + .host/ 默认、模板提为源码文件 include_str!、[signaling] server_url/psk 配置面、mediaservo-host 改名中）
- **遗留**：macOS client e2e 9/9 回填；PIT-104/105 vendor 域；PIT-107 符号前缀化（独立任务）；mediaservo-host 改名待完成

## host 部署运维体系（用户驱动，2026-08-20）

- **CLI 完善**: mediaservo-host 改名（避 /usr/bin/host）+ -h 完整帮助 + install 双快捷方式 + [signaling] server_url/psk 配置面 + 模板提源码文件（include_str!）+ 智能默认目录（实例根可用）
- **oxmgr 集成**: monit/ps/logs 代理 + OXMGR_DATA_DIR 实例化（PIT-113 根治）+ namespace mediaservo-host + 日志同步 run/logs（PIT-112 symlink 桥）+ startup 自管 unit（三端/全局唯一/交互接管）
- **竞争防护**: start 端口检测 + 交互接管；install 自动 stop（host+daemon，PIT-115）；SystemInFlux 复发防护（start 清 SHM + streamer 订阅重试）
- **web play 修复链**: SDP 广播污染（PIT-114 sfuMode 全程忽略）→ Playwright 实测 1280x720 真实帧（vehicle-live/vehicle-content spec）；画面增强（方块移动+时间戳水印）
- **遗留**: server 重启后媒体面自愈（PIT-111 长期修复待实现）；macOS/Windows startup 自管 unit；真实终端交互验证（接管路径）

## app-branding-customization 完成 (2026-08-21, D252/C33 + PIT-118~121)

- **Brand 机制**: `common::brand`（env MEDIASERVO_BRAND > 编译期 > 默认）——默认品牌 legacy 串硬映射（app `host-*`/unit `oxmgr-host-`/device `ms-`/namespace `mediaservo-host`——勿按 `<product>-` 直推）；product/display/id 三语义分离
- **固化边界**: bindings/*（C ABI mediaservo_* D247 + cxx/py/node）+ wire 协议 + crate 名——零 diff（固化门）; 可定制 = host（app 名/namespace/unit/device/help/install --brand）+ client（标题/路径）+ server（admin __APP_TITLE__ vite define, C24 编译期）
- **回归门三件套全绿**: e2e-install-host.sh（start roundtrip 硬化）+ e2e-package.sh（PIT-119 strip: 1.2GB→60MB）+ e2e-brand.sh（品牌化全链断言）; live: e2e_sfu 4/4 + field push_e2e 6/6（含 MEDIASERVO_BRAND=cp 模式——wire 无回归）
- **测试**: common 89 + host lib 50 全绿; workspace check 0 error; install --brand cp 布局（cp/cp-host 快捷 + bin/cp-* + identity cp-<12hex>）
- **PIT-118~121**: ① translate namespace {ns} 占位符残留→oxmgr 拒收→apply 挂(regression 测试已加) ② package 打包 strip/压缩超时 ③ pkill set -e 自杀（清理 pkill 必须 || true）④ cmd_oxmgr ps/monit/logs 按 cwd 推断 dir（status 才吃参数）
- **计划**: docs/superpowers/plans/2026-08-21-app-branding-customization.md（Momus APPROVE-WITH-CONDITIONS 3 HIGH 全采纳）
- **遗留**: e2e-package staging 残留（dist 手动清）; 品牌化 macOS/Windows startup 待三端; PIT-111（server 重启媒体面自愈——大债务待立计划）

## build-deploy-unify 三种模式 + install→deploy 重构 (2026-08-27)

### 三种模式命令体系（完成）

| 模式 | 命令 | 状态 |
|------|------|------|
| ① 本机原生 | `build server --native` + `run server` + `status server` + `stop server` | ✅ |
| ② 单容器 prod | `up --env prod`（Docker runtime 镜像——entrypoint 自举） | ✅ |
| ③ compose dev | `up --env dev`（源码挂载 + cargo run 热更） | ✅ |

- **C13 双轨化**（D255）：原生主路径 + Docker 发布/CI 兜底
- **默认 native**（D256）：不带模式=原生，容器全显式（--mode compose/--env）
- **-h 帮助面审计**（5 角色团队）：epilog 三模式速查 + pixi 横幅 TTY 守卫 + 退出码契约 + 术语统一

### install→deploy 重构（完成）

| 改动 | commit | 状态 |
|------|--------|------|
| `build host` 组装 out/host/bin（品牌化） | 95782dc | ✅ |
| `build server` 组装 out/server/bin + etc/server.yaml | 7141dc6 + 00cb936 | ✅ |
| `install → deploy` 重构（_derive_brand/D4/D1） | a9020c1 + 32f5998 | ✅ |
| `package` 源修复（host tar 契约 + bindings 布局补齐） | eb04220 | ✅ |
| msrtc.sh PURE_BRAND 移除 + install→deploy 转发 | 4bbe684 + 6d62739 | ✅ |

- **D257**：install→deploy（build 无状态 vs deploy 有状态分离）
- **D258**：server 默认配置路径 bin/../etc/server.yaml（相对二进形）
- **D259**：accounts/devices.docker.yaml → accounts.yaml/devices.yaml（去 docker 后缀）

### 当前命令面

```
build server|host|bindings     → out/<target>/（交付布局——品牌化组装）
deploy host|bindings           → 有状态部署（--prefix 必填，identity/oxmgr/env.sh）
package host|bindings          → dist/ tar（out + staging deploy 组装）
run server                     → 裸机运行（优先 out/server/bin/，配置 bin/../etc/server.yaml）
status server|host             → 健康探测（退出码 0/1/2）
install                        → 改名提示 + exit 2（退役）
```

### 遗留
- server 多 ListenInfo 完整验证（多网卡 host 场景）
- build-deploy-unify 团队审核后退守 deferred minors
- macOS 启动命令（launchd）待补


## 2026-08-31: frontend-process-split Phase 0-5 完成（子模块侧）

- **fix(security)**: signaling JWT 守卫授权旁路修复 + admin_psk_test E0382（PIT-163/164/165）
- **feat(health)**: `/ready`←`worker_alive()=!Worker::closed()`（sfu/monitor/signaling；PIT-167 线程模型）
- **feat(build)**: `admin-dashboard` 出 default（翻转），Dockerfile 显式双 features；
  `build web`/`run·stop·restart·status web`（过渡态）/`dev web` 后置于 Phase 6；
  deploy/caddy/{Caddyfile.native,Caddyfile.split}；根 Caddyfile/docker-compose 不动（实况修正）
- **fix(docker)**: runtime su-exec→setpriv（**模式②镜像自 e56650c 起从未构建成功**，PIT-169）
- **验收**: 双姿态全测绿（e2e_sfu 6/6、integration 18/18）、Playwright 经 Caddy 出画 1280x720、
  WS 330s 存活、host restart 免刷新自愈 V1 过、runtime 镜像 /admin 内嵌 SPA 恢复
- **待做**: Phase 6 = msrtc-server 单二进制双角色（T15-T22）；遗留：video streamer SIGKILL 重放
  （PIT-168）、/ready 自动看门狗、protocol_version 握手

### 2026-08-31 续: Phase 6 完成（T15-T22 实证）

- **feat(server)**: 单二进制双角色（main.rs USAGE/派发/`run`=daemon 回落，既有直启零破坏）+
  `lifecycle/`（mod/templates/inspect/startup ≈1517 行含 320 测试）：init（模板+secret 0600 幂等+
  静态 oxfile+快照式端口烘焙）、start [--no-web]（C32 四 env 全作用域/端口守卫/macOS parity）、
  stop/restart（闲置前缀幂等无泄漏——事故复现过）、status(/ready 列,0/1/2)、doctor、logs、
  startup on/off（systemd 锚点 unit，二次实例拒绝）、monit/ps 代理
- **feat(cli)**: deploy server --prefix（源=out/ 唯一，deploy 不触发构建；dev 模板账号 fail-fast
  警告）、package server、dev web、run/start/stop/restart server 退役→exit 2、clean server 扩展、
  _pids_using exe-inode 精确占用判定（PIT-170 修复）
- **T22 端到端**: /tmp/t22 全环绿——deploy→适配→整簇 status=0→SPA/探针/代理/登录发证→
  startup on/off→restart 自愈→stop 零残留、生产 9800/host 簇无损
- **T14**: docs/modules/development/frontend-split-deploy.md（终态手册）
- **修复（用户报障）**: build:deploy server 糖注入 --prefix out/server=源树 → SameFileError/rmtree 源自毁风险；_cmd_deploy_server 增 inplace 守卫（bin/web 跳拷贝、init 照常渲染，out/server 可原地起实例）。一行教训：deploy 糖默认前缀语义对 server（源即交付树）与 host（源=target）不同构
- **演练暴露的既有项（未动，报主）**：`_E2E_SUITES` 未定义（cli e2e NameError，HEAD 存量）；
  `oxmgr-host-...-MediaServo-install-host.service`（enabled，指向已不存在的旧树——开机噪音）；
  init 端口快照语义（改进项 init --port 未做）

### 2026-09-01: play-layout-stats — 网格列数/全宽/mini stats/遮罩/lucide（验收 16/16 绿）

| 项 | 状态 | 说明 |
|----|------|------|
| ① 列数选择器 | ✅ | 默认 3/上限 4（产品裁决），localStorage `mediaservo_play_cols` + 脏值防御；F5 持久实测 |
| ② 全宽自适应 | ✅ | `.dashboard` 960px 锁除；2560 视口 grid 2312=可用宽 100%；tile aspect 裁切连带修复（16:9 归 vp-body） |
| ③ mini stats 常驻卡 | ✅ | tile 左上 connected 即显（T+16ms）；**产品精化（用户采纳 A 案）**：核心六指标 2列×3行常驻（帧率/分辨率/码率/抖动/延时/丢包，遮挡 ~15% 实测），编解码/系统详情走**浮层二次点击（Portal→body，fixed 浮于卡旁，与 tile 尺寸解耦——4 列小 tile 免遮挡；点外部/ESC 收起；面板已去重六项以卡为唯一呈现）**；tile 底部 bar 退役、✕ 解禁；**双击 tile→独立 modal 大窗（方案②）**|
| ③ 断联遮罩双态 | ✅ | 「连接失败/无法建立 WebRTC 连接」vs「连接已断开/视频流已中断」双态实盘（A9+A14）；遮罩盖画面不盖 top-bar |
| ④ lucide 全站 | ✅ | 32 处 emoji→SVG 零残留；bundle +12KB gzip+3KB |
| Uptime→Peers 卡 | ✅ | T1 定性改判：server 无 uptime 源、前端契约臆造（StatsResponse 三字段对齐 server 实况）；用户裁决换 Peers |
| encoder_status 断链 | ✅ 已修（09-02） | 实际断点**两处串联**：host 从不发（E3 拆分迁移丢，补 build_encoder_status+log_stats 发送）+ gateway rewrite_room 截胡整车房间（补：该消息豁免改写 + server `relay_target_room` 按消息子房间路由，单测钉住）。教训：白名单放行≠路由正确（t8-deferred.md 有修订全案）|
| 验收 | ✅ | 16/16（t11-results.json + 4 截图 + look_at 视觉复核）；Momus 两轮 0 BLOCKER |

- 过程事故：开局撞 PIT-168 型黑洞（server 迁移致 streamer 会话死、房间无 producer）→ `msrtc-host restart out/host` 恢复——**PIT-168 触发面扩展：SIGKILL 之外，server 重建同样**；A14 验证法沉淀为 PIT-174（playwright 拦不了 WS，用构造注入）。
- 提交：子模块 `feat(admin)`（www 12 文件 + 记忆）；主仓 gitlink+记忆+计划四件套+evidence+roadmap（C41 合规）。
- 下一步衔接：D270-a 内包化（sfu-client→packages/mediaservo-sfu，独立小轮禁止混入本轮，范围外注已锁）。

### 2026-09-02: encoder-status-chain 修复（play-layout-stats 遗留 c 象限闭环）
- host streamer 补发 EncoderStatus（2s stats 循环，room 声明=流子房间）+ gateway 豁免整车改写 + server relay_target_room 子房间路由；测试 host 6 + server 1 绿；实盘 PASS（浏览器 sniff 收到 + 面板 enc/real/mode/hostfps/avg 五值真）。
- 部署事故×2 记训：① build:deploy host **未先 stop 旧实例** → cp ETXTBSY 崩在半程、簇被停半（正解：stop → build:deploy → start）；② out/server 簇今晨 dev-credentials PANIC crash loop（accounts.yaml 于 10:18 被改回 dev 占位哈希=有人跑过 accounts 初始化/重置，非代码 bug——ALLOW_DEV 在则无碍）。**server 自发重启根因仍未归**（10:11 running→10:40 崩窗口），遗留待查。


### 2026-09-02: package-tar-topdir + brand normalization（主仓 package 联动）
- CLI: `package` 增加 `--dist`，未传仍默认子模块 `dist/`；host/server/bindings tar 统一顶层 `{brand}-{target}-{ver}/`，`e2e-package.sh` 改为版本目录断言/解包路径。
- host deploy: Python 品牌归一化——`MEDIASERVO_BRAND=mediaservo` 对齐 Rust 默认 legacy `host-*` 布局，同时给 host init/env.sh 显式传 `MEDIASERVO_BRAND` 覆盖编译期 brand。
- 验证: `bash -n scripts/e2e-package.sh`、`py_compile`、结构 e2e 通过；带 oxmgr 的 full host lifecycle smoke 长跑未完，需后续拆步骤加 timeout。主仓当前 `./msrtc.sh package host` 成功输出 `out/packages/msrtc-host-0.1.0.tar.gz` 且 tar 顶层为 `msrtc-host-0.1.0/`。

### 2026-09-03: play-cap-16 — Web play 路数上限 4→16 + 截断显性提示
- 需求起点: 用户实测 "web play 最多只能显示 4 个 play" → 根因 = `Dashboard.tsx` `MAX_PLAYING=4`（P3 多流轮 cd6b2ac 开发期护栏），`playSelected` 静默丢弃超出路数；server 侧无此限（consumer_limit_per_stream=50 无关）。方案 B（用户裁决）：护栏提额 16（=4列×4行网格尺度）+ 截断显性化。
- 落地: `MAX_PLAYING 4→16`；`playSelected` 改可算截断（fresh→slice→dropped 计数）；toolbar `.vt-hint`（role=status）提示"已达播放上限 16 路，本次忽略 N 路"；CSS +1 行。
- 验证: tsc exit 0；唯一性断言（setPlayHint×2、useRef 残留×0）；`msrtc.sh build web` → 新 bundle index-DSh67gzc.js 经 Caddy :8080 实盘（登录 + Dashboard 渲染 + 0 console error）。>16 路截断路径本机未实弹（环境仅 2 路流）。
- 提交纪律: 子模块 www 2 文件 + 记忆同 commit；主仓 gitlink+记忆（C41）。

### 2026-09-03: streamer-zombie-heal — server 重启后 play 黑屏三层根因修复（PIT-168 残债闭环）
- 现场：server 重启后 agent 重连成功（列表在线）但 play 永黑。三层根因：①H6 5001 通知在下游表项半死/被清理时丢失（gateway.rs conns.remove）→ test1-5 僵尸会话（每 2s "session closed"、帧写死传输 bytes_sent 续涨）；②field session events 通道不闭合 → 无独立自愈兜底；③宕机窗口 connect-5001 立即退出（无退避）→ 1-2s×5 轮 → oxmgr 熔断 3次/5min → test6-8 永久停摆。**白名单/通知路径不可作为唯一自愈信号**。
- 修复（仅 host-streamer.rs）：SIGNAL_FAIL_STREAK 原子计数（≥3≈6s → break 'run 重 produce）+ upstream_unavailable() 签名 + connect 进程内 10s×36 退避重试（~6min/轮 < 熔断阈值，与 remote_loop connect_with_retry 同约定）+ 纯函数单测×1。
- 验证：单测 7/7；V1 正常 restart（5001→15s 退避→8 路重建）；**V1b SIGKILL（当初失败形态）全链 ≈25s 自愈**；Playwright :8080 两轮重启后 8 路 video 1280x720 出帧 0 error 免刷新。遗留：field session 生命周期根修（events sender 不 drop）缓做，D270-a 一并；gateway 保 downstream 语义不改。

### 2026-09-03: play-connect-semantics — 初次 play 瞬态不再红牌"连接失败"
- 根因三缺陷：①VideoPlayer catch → 直接 setStatus('error')——初次建联是唯一无重试保护的路径（瞬态抖动即定罪）；②ICE 从未连通时 disconnected/failed 一律映射"连接已断开"（语义错乱）；③无建联超时兜底。
- 修复：sfu-client `reconnect()` 公有化（循环顶 closed 双检防卸载僵尸复活 PIT-50 面扩大；成功分支 `sfuMode?restartStream:startPlay` 补初次路径）+ ICE `iceEver` 局部分流（failed 未连通→error/已连通→disconnected、未连通瞬态 disconnected 忽略）+ VideoPlayer catch→retry + 30s 建联 watchdog（connecting 未出帧→error）+ 文案 Connecting...→连接中…。
- 验证：tsc 0；SIGKILL server 立即点 Play → 0-14s 全程无红牌、+16s oxmgr 拉活后自动出帧（320x180 simulcast 入门层正常）。bundle index-CtQfrDI4.js。

### 2026-09-03: 子模块工作区分析 — decisions-archived.md 删除待裁决（未提交）
- **唯一未提交改动**：工作区删除 `.agents/memorys/decisions-archived.md`（D1-D190 历史决策归档，含 20 跳号，3129 行；`git status` 显示 ` D` **未 staged**）。**非本轮 agent 所删**（agent 全部改动已在 HEAD c1bd290）。现役 `decisions.md`（D196+，70 条）未受影响。
- **双仓不对称**：主仓 `/home/maxsense/Documents/ms_rtc/.agents/memorys/decisions-archived.md` **仍在**（135KB，2026-08-24）——仅子模块侧被删，清理动作疑似不完整或误操作。
- **一致性影响（若确认删除）**：① `decisions.md:3`「归档在 decisions-archived.md」+ `:174`「保留原名例外」两处引用悬空；② `conventions.md`/`pitfalls.md` 中 8 处 D1-D190 段引用失去正文来源。删除成立则须同步修订上述引用。
- **恢复路径**：`git show HEAD:.agents/memorys/decisions-archived.md > .agents/memorys/decisions-archived.md`（HEAD c1bd290 中完好，无损）。
- **状态**：本轮仅分析 + 记录，**未**恢复、**未**删除引用、**未**提交。待用户裁决：(A) 确认删除 → 同步修 decisions.md 悬空引用 + 归档去向说明；(B) 误删 → git show 恢复。

### 2026-09-03: decisions-archived.md 删除裁决落地（用户裁决 A：确认删除）
- 用户确认删除：D1-D190 历史决策归档移出工作区，随本次提交一并落定（3129 行）。
- **恢复锚点**：`git cat-file -p 16ce9bb1664d`（blob hash，不随 HEAD 漂移）。
- 悬空引用同步修订：`decisions.md` L3 说明 + L174 例外项均补移出说明与恢复命令。
- 主仓侧同名归档（`.agents/memorys/decisions-archived.md`，135KB）**未动**——双仓记忆体系暂不对称，主仓裁留待用户另行决定。
- 正文依赖提示：conventions/pitfalls 中 8 处 D1-D190 段引用此后仅经 git blob 可查正文。

### 2026-09-03: producer-lifecycle-f1 — 流粒度权威清理（D272，DownstreamGone 事件）
- 根因收口（T1 实证）：子进程 RoomLeave 被网关拦截 → server 单流消亡零事件 = 假 LIVE 事件链的权威面缺口；「事件从未送达」旧判被推翻（现 build 反查+广播完好，05:43 轮=oxmgr stop 异常+PIT-179 检索式漏配）。
- 落地：协议 `DownstreamGone{peer_id,room_id}`（additive+roundtrip 测）；网关 produce 实键捕获（PIT-178 键漂移教训）；server `remove_peer_in_room`（单房粒度，防 host 键跨房间误杀）+ `announce_producers_closed` 三径统一链 + owners 同步 + `t4_gone_seen` 降噪门；T2 四静默面 WARN + T3 广播去 unwrap/send 分级。
- 验收：S4 单杀秒级精确清理零扰动；S1 stop 8×1-receivers 浏览器全收、owned-empty 误报 0；H1/e2e_sfu 4/4 回归；三 crate clippy 0 新错、双姿态绿。已知 flake=g3_emergency（并行 200ms sleep，非本期）。
- 边界：浏览器假 LIVE 残余（重订阅竞态+冻结帧）= F2/F3 另立项（web-sdk-roadmap 候补）。计划四件套 docs/plans/producer-lifecycle-f1（主仓）。

### 2026-09-03: play-stalled-f2 — 源离线态（F2 媒体新鲜度兜底，假 LIVE 终结）
- F1 残余第二刀（纯前端）：LIVE 从「链路态」解绑改绑「媒体新鲜度」——metrics tick 采 bytesReceived 增量（growing），连续 3 tick（≈6s）零增长 → status 'stalled'（灰点 + 「源离线」徽标，保留最后画面，无红屏无遮罩）；恢复增长/ontrack → 回 playing。playingSeen 门（首次 ontrack 后启用）防建联期误判；restartStream 重置三标志。
- 三态验收（实盘往返）：① LIVE 基线 → ② host stop +9s 全部「源离线」→ ③ host 回 +4s 秒恢复 LIVE——F1 事件链 + F2 新鲜度双保险闭环；producer_closed 送达时 restartStream 与 stalled 收敛到同一终态。
- **F3 范围收缩**：原计划的「源离线态」UI 面已被 F2 吸收大半；残余 = consume 竞态（清理后瞬时可建 consumer）+ 措辞审计，降级为可选小刀。
- 提交：子模块 www 3 文件 + 本记忆；主仓 gitlink+镜像（C41）。

### 2026-09-03: play-resilience — W1-W5 客户端韧性加固（永久红牌终结）
- 根因（压测实证）：reconnect 5次≈31s 预算 + error 终态无逃逸 + 一次性 watchdog + admin 事件 WS 无退避——server 崩溃-复活（oxmgr 退避分钟级）后浏览器永久红牌"连接失败"。
- 落地：①reconnect 无限指数退避 1→30s+full jitter（reconnecting 闩防并发；auth 族 4000-4011 = 唯一红牌源）；②play-watchdog 下沉 client：30s 无首帧→轮次（≤3）→「源离线(等待流)」，进等待前补发 room_join 拿 late-join 回放堵竞态洞；③new_producer/producer_closed 唤醒重开预算；④server error 消息表驱动分类（classifySfuError 纯函数+单测，W4=C16 客户端镜像合规）；⑤connect() 建连前摘旧 socket handlers+close（消 onclose 振荡）；⑥W5: Forward no-receivers 洪泛 WARN→DEBUG；⑦useAdminWS 固定 5s→2→30s 退避。
- 探测 socket 弯路记录：connectAndDrive 曾加 probe 预探测——实测引入新失败模式，删（直连快拒+10s auth 超时已被退避吸收）。
- 验证（vite 5173 通道）：基线 LIVE；M1 host×2 stop/start 全 LIVE；M2 kill server→复活+60s LIVE×8 零红牌；M3 host 停→+45s 源离线×8（无红牌）→回+15s 唤醒 LIVE×8 稳 120s。单测 91+1、host 60、tsc 0、cargo 双姿态 0。
- **环境发现（另案）**：:8080 生产入口被 1panel 栈的 Nuxt 站劫持（WS 升级 8ms 返 200 X-Powered-By: Nuxt；caddy 重启无效；/load 亦 502）——web play 生产路径暂不可用，与 09-02 server 自发重启悬案同源，需 root 侧清理或迁 web 端口后复验。

### 2026-09-03: lesson-review 台账（本会话）
- 新增：PIT-181（UTC/化石日志取证）、PIT-182（就绪硬判据）、D273（play 三态契约+无限韧性）、edit-safety #17（批量补丁三禁，双仓同文）。主仓侧台账索引见其 status.md「会话经验总结 2026-09-03」（主 PIT-178/179 环境组）。

### 2026-09-04: qos-framerate-priority 镜像（D274）
- webrtc 抽象层 DegradationPreference/ContentHint setter + field StreamMode 三档 preset（smooth 保帧/quality 保画/balanced 零扰动）+ host stream_mode/min_bitrate_kbps 配置面（translate 合并裁决）。
- 实盘判别全绿（证据在主仓 docs/plans/qos-framerate-priority/evidence/）；新增 PIT-183/184、D274。

### 2026-09-04: router-destroy-guard（D275，PIT-183 根修，实盘闭环）
- server 生命周期解耦：消费者清零不再连坐毁 router（should_teardown 守卫），producer 全灭时刻 announce 尾部补毁（should_deferred_cleanup）；双姿态 API room_has_producers。
- 证据：关→重开 T+5s 直接 LIVE 免 host 重启（修复前永源离线）；补毁 9 条恰在 device 断连秒；H1/H6/e2e 全绿；default 234/0、stub lib 奇偶。

### 2026-09-07: weaknet Phase1 小刀（D276，子模块 b01c59f+750c1d9）
- sfu/stats 列表模式 + transport 观测透传（remote_port 流级键 / fractionLost f64 / 表内即活=ICE tuple）；
  钉住测试改判（无 query→200 列表）。lib 134/0、stub 奇偶、e2e 4/4 复验。
- 实证在册：一 room 一流 9/9（appData 备选作废）；local_port 恒=20000（WebRtcServer 单口）；
  remote_port 16/16 互异；断连 consumer 假活永不死 → PIT-185 根因另案（WS 会话 id→合成 peer 键无倒排）。

### 2026-09-08: weaknet-agent M0-M3 落地（本仓侧账；轮次全史=主仓 status + docs/plans/weaknet-agent/）
- 新 crate `mediaservo-weaknet`（T0-T10 全绿收口）：scaffold+golden12、spec/fuse（腿定义表/dir 折半）、
  engine（sidecar 双通道/参数化指纹/reset 探测/ifb 三连/teardown 计划）、CLI 入口收敛（msrtc.sh 无回落）、
  scope+小刀 C（stats 行 +owner）、serve 安全全家桶+状态帧、scenario 引擎（job 独占/aborted 作废/
  judge 契约）、面板三栏（W3 19/19+FAKE_CAPS）、T10 退役 bash 面、--auto-clear 信号层。
  tests 104/0 · clippy 0 · 零新增依赖面（axum/rust-embed/tokio 全锁现件；reqwest 除名保前提）。
- 本仓附带变更：admin/sfu stats 列表行 owner 字段（027d57f）；ci.yml test-weaknet 扩步（agent 自证链）。
- 记忆：D277 决议入册；PIT-186（watchdog stdio）/PIT-187（clear 门控留树）入账。M4′ 车端面（T12/T13）
  与 T11 文档收口在主仓侧推进。

### 2026-09-10: weaknet-server-integration（D278 落地）
- 批A-D 全绿：装配(build 最前/deploy 品牌/clean)+serve 优雅退出五步序/token-file 0600 校验链+oxfile/caddyfile 模板三条目条件渲染+stale 四形迁移(耦 reapply)+ui 相对化(playUrl 豁免)+gate input+admin 外链卡。
- 实环：V2 三条目/V3 LAN-IP 全链(console 0err)/V4 UI apply↔clear+fuse×4/V5 双案(0.1s/868ms)/V6 SIGKILL watchdog 幸存/V7 幂等零churn/V9 dispatcher 无卡。tests 127/0。
- 运维持有：weaknet unit 手工 [apps.env] WEAKNET_ADMIN_PASS（凭证不入模板）；lifecycle 新单测+server stub --tests E0425 走 CI 背书（存量债）。

### 2026-09-10: package-changes（D279，方案 B 落地）
- package 三包自动内嵌 CHANGES.md（_git_out+_write_changes_file：上 tag..HEAD 分节 breaking/feat/fix，其余前缀丢弃；无 tag 降级 -30；无 git=WARN 跳过、**无假文件**）。
- 实环：host/server 真包各 18 条无噪音对账 ✓；GIT_DIR 破坏降级 ✓；bindings 真链路挂 build bindings 未跑（函数同源接线，发版日补核——计划 tasks 注）。e2e host/sdk 清单断言 +README 注 +C43⑥/D279。
- B 增量（同仓）：CHANGES 展示行取 Release-Note trailer（C43⑦，agent 提交时顺手写=AI 落点在提交侧，打包保持确定性；否决打包调 LLM）+ C43⑧ 版本无锚守卫。实弹：本笔自狗食顶条=消费句、0.1.1 脏 bump 被 WARN 咬中。

### 2026-09-10: host-stream-defaults（D282，实环全绿）
- defaults:{streams,sources} 三层合并（两单点解析器/deny 仅子结构）+ smooth 地板 (fps*100/30).max(50) + 缺省 h264 + auto×h264→software（PIT-156 根治）；子两笔 ae9f8d9/c8d0e5e（deep worker 58min，76+11 测试/0 新 clippy，顺手清 1 存量红）。
- 实环：T4 等价钉逐字节等+特化精准；T5 200k 墙 164kbps@30.4 钉住 720→540 让位零连坐（evidence 主仓）。踩坑入册 PIT-189（deploy 旧 bin 静默渲染）/PIT-190（apply=受管非纯渲染）；weaknet 定向流名=房间实名 vehicle_<stream>。
- D282 同日修订（用户二审）：defaults.sources 收窄=平台/调参键（backend 保留——整机同后端合法公共语义，钉预留位注释）；mode/input 摘除回条目（身份键公共化=新源忘配静默错形态，deny 负例焊死）。77+11 测试绿、out/host 迁移后 oxfile 逐字节零漂移。

### 2026-09-11: device-enroll——公钥指纹设备准入落地（D283/C44，V 矩阵 4/4）
- 动机=secret 配发 6 步仪式 + wire 明文 secret 安全≈零（devices.rs 自曝）。定案=公钥即指纹（复用 signing.pem 一钥两用）+ nonce 挑战-验签（`nonce‖device_id‖room_id`）；两档：`ALLOW_DEV_ENROLL=1` 专网零人工 / 默认 pending 队列+web 一键批准。纯硬件指纹白名单否决=不可轮换（Apple UDID 案底）。
- 落地：common 3 变体+`device_pubkey` / server Entry 双形+状态机+pending/approve API / link connect 应答链+EnrollPending / host identity 新形+gateway 透传 / www 待批准卡。5 批 5 提交（701f9c8+fixup/96cf7c4/1e6a269/3d7a71e）。
- 实环：V1 auto 自收录/V2 浏览器批准→640x360 出画面/V3 重放 4010/V4 吊销→回落 pending——全 PASS；D-E3 过渡兼容铁证=用户旧 host（secret 形）在新 server 上照常 device-authenticated。
- 过程账：FRU 编译溢出面 7 文件设计漏列（§9 补录）；Momus 一轮 [OKAY]；交叉事故 交叉主仓 PIT-191/192（本仓编号=见 pitfalls.md 本单两条 + 主仓侧引用）。

### 2026-09-14: S0 协议协商基础（client-dual-form S 批首刀，主仓计划 v1.6/Momus [OKAY]）
- common：`SIGNALING_PROTOCOL_VERSION=2/MIN_SUPPORTED=1/PROTOCOL_MIN_CONTROL_DC=2`+`negotiate_protocol()` 纯函数；RoomJoin/RoomJoined additive `protocol`+观测位（缺省=v1 wire 逐字节不变，新单测×2+旧 11 夹具零 diff 双钉）。
- server：协商入会话（RoomJoin 解析处 claim→loop 后 negotiated）、4101 拒低显式断连、F8 控制 DC 门收紧 `can_control && negotiated>=2`（I5 首用户；`handle_sfu_message` +negotiated 参×3 调用点）。link：SignalSession.negotiated+公开读面；gateway：合成子进程 RoomJoined 填 min(子声明,上游谈成)——子进程看见全链上限。TS：join 全 4 站点 `protocol:2`+`negotiated` getter+4101∈terminal。L1 +5 四象限向量（16 件双语言）。
- 门全绿：test-server-native（env -i 干净壳=新 PIT-193）145 lib+全套件 · common/link · host --lib 76 · gateway_e2e 4红=HEAD 同款（stash 亲验）· stub --lib=HEAD 同款 E0425 在册债 · vitest 26/26 · tsc 双零面 · clippy 新增行零命中（4 老账=media/backup/brand 在册）。
- 活体：矩阵 4/4（v1 缺省→echo1 / v2→2 / claim99→钳2 / claim0→4101，evidence 主仓 s0-live-matrix.txt）· 旧 out/host(v1 二进制) server 重建后自愈出流 1280x720（C25 处方）· Playwright v2 bundle LIVE 30fps 0 console err（s0-playback-v2.png）。新坑 PIT-193/194 入册。

### 2026-09-15: S0.5 WS 信令硬化（a1 心跳 + a2 会话续期 + a3 优先级队列，v1.6 契约兑现）
- B1：方言 **2→3**（resume 占代际，I5/BLOCKER 裁定）+ RoomJoin.resume/RoomJoined.session_nonce additive + a3：link hi(64)/lo(16) 双有界 biased + 封闭白名单 {StatusReport} 满丢计数（dropped_low 读面）、gateway UpstreamQueue 入口丢点（hi 无界保序不丢、lo try_send 满丢）。L1 +resume/nonce 向量（18 件双语言）。TS 四站点 protocol:3。
- B2（a1）：server 会话建立后 per-conn ping task（5s/miss2，检测预算=interval×(miss+1)≈10-15s 诚实措辞入码）+ Pong/Ping 任一入站活性记账 + hb 信号走 Close 同管线；pre-auth 双超时（PSK 10s/已认证未 join 30s——现网裸 await 加固）；link 定期 ping + 15s 静默 watchdog（本地网关环回豁免）。参数 env MEDIASERVO_WS_PING_SECS/PONG_MISS/PSK_WAIT_SECS/JOIN_WAIT_SECS 可配。
- B3（a2）：ResumeTable（per-(device,room) cap1 + 全局 32 prune + seq 身份票）+ ack 挂载（Host+Device+n≥3，**票轮换**每次 join）+ 断链延迟清理 T=30s（disconnect_session 抽 fn，即刻/延迟/接管三调用点共用防漂移）+ resume 裁决链（认证先全量重跑 SEC-1 → 协议门 → ct 比对 → 即查即焚 → miss 静默回落）+ **全量 join 接管**（stale 票即刻清旧，防 RoomFull 误伤）+ link/gateway 断线票据转接（一次性）。docs 三处 MQTT 改判写回（architecture×3/capabilities/10.11 supersede 注）+ D273 红牌族化 + degraded profile 新建（内嵌资产+测试清单）。
- 门全绿：server-native 13 套件 RC=0（resume_e2e 4/4 + heartbeat_e2e 3/3 + 全回归）· link 全目标 · host --lib 76 · gateway_e2e 回 HEAD 同款 4 红 · vitest 28/28 · tsc 双零。活体（主仓 evidence/s0.5-live.md）：agent 会话 loss30 全程**零误杀**（反 false-kill 生产成立）· 死链 3×17-20s 检出 · 重启后旧票 **miss 回落全量 join** ×2 正常推流 · 保险丝自愈。hit 路径生产格待 S4（需非重启型断链）。
- 新坑：PIT-195（interval 首拍即就绪污染握手窗）/PIT-196（gateway 层 biased=events 饿死上行）；测试纪律：常驻 server 的 WS 集成测试建 server 必 `ws_ping_secs=0` 隔离（heartbeat_e2e 专钉）。

### 2026-09-15: S1 host-controller SFU-DC 迁移（deep worker 执行+编排验收，活体 SCTP 闭环）
- controller 死 P2P 段（offer→Sdp 中继永等）删除 → `src/controller.rs` lib 化（control_loop：PushSession 同形 Send transport + DC-only×4 + CreateDataProducer announce + Recv transport on_data_channel 入程 + ConsumeData/pending 缓存/回声自跳过 + StubActuator 链 + FrameBus control/cmd|ack 镜像旁路永不阻塞执行）。link/acl Control 角色补 publish control/ack + subscribe control/cmd。
- 门：link 3/76 lib/e2e 1/单测 6/clippy 零新增（全绿）。活体：**CreateDataProducer×4 server 侧同刻 DataProducer 建立 + DC open×4 + ICE Completed×2（真 DTLS/SCTP）**——P2P 永等→SFU 成立决定性翻转；Cmd 入程等 S2 舱端 producer。
- 账：worker 偏差记录两则采纳（ICE 交换实形=候选内联无交换回合；webrtc_transport 被 legacy 引用不删=退役裁决留案）。新债入册：**controller 冷启动时序竞争 gateway 未连（5001×N 熔断）= deploy 接线小刀 S2 前处理**；gateway data 域 FIFO 配对间隙（4012 弹错槽）挂 S4 小刀候选。

### 2026-09-15: S2 client v2 最小三件（deep worker 完成，编排亲验）
- mediaservo-client = 纯 lib（auth/session/control 三件 + error/config/sfu/signal 支撑）：登录 REST(JWT 经 Sec-WebSocket-Protocol 传递，link 新增 with_jwt 一处 additive) + RoomSession(consume_video=PullSession 序列本地复刻) + ControlChannel(SFU-DC produce 形，4012→ControlDenied、negotiated<2→ProtocolTooLow 预检，ack=同 DC 回程模型)。删除：私有 WS 316L/HMAC control/decode/:9101/axum 面（-1468L，净 -575）；examples/basic.rs=活体载体在位。门亲验：client 全绿(4 套)/link 回归 0 红/硬编码 src=0(测试 mock 3 处合法)。
- 债：consume 的 Consume.rtp_capabilities 走 field 同款最小 VP8 声明+codec 自 Consumed 回读（H264 直连消费是否放行=活体首验点，ponytail 注已钉）；活体一圈（basic.rs→S1 controller Cmd/ACK 闭环）= 本批收门，下会话执行。

### 2026-09-15: S2b 活体三修（auth/link/consume）+ consume 协商面闭环
- 活体连环定损（python 字节级复现掌稳）：① **auth 手卷 HTTP 写半关 = 真 hyper 静默断连（0 字节无响应）**——删 shutdown 改依赖 Connection: close；tests mock 同步改 content-length 完整读（防 RST 吞响应）。② **JWT 子协议连接 server 仍无条件发 auth ack**——link 补 jwt 消费分支（不吞=漏进 join 读窗报 `[0]: authenticated`）；前 worker jwt 单测 mock 补手写 ack 帧对齐真行为。③ **consume 手拼 VP8 caps 被真 mediasoup 拒（5000 No compatible codecs，H264 producer）= field PullSession 同罪**（push_e2e #[ignore] 故漏网）——session.rs 先 GetRouterRtpCapabilities 回包直传 Consume（C18 官方流），sfu_surface mock 补 arm+断言序列 4 帧。
- 活体五跑（admin/vehicle_test 子房间）：login→join(negotiated=3)→wait producer→transport create→**DTLS/ICE Connected+Completed**→…首帧等待超时=媒体面在查（keyframe 周期/inject ssrc demux——**S2c 立案**：真帧 + Cmd 整车房间闭环两债）。
- 门：client 22+5+4 全绿、link lib 5/5。教训：mock canned ≠ 真态——真 server 三连咬（half-close/ack/codec）全在 mock 盲区，S4′ 矩阵"样例即测试三层"的存在理由。

### 2026-09-15: S2c 首帧破 + S2d 立案（DC 消息体单侧开）
- **首帧已破（产品级修复）**：answerer 角色下 on_track 于 SetRemote 期触发、SetLocal 后接收轨可能重建——VideoSinkAdapter 延迟 1s 重挂一次（双挂容忍）→ `first frame 1280x720 (1382400B I420)` 活体出帧。receiver_get_stats 三层补面（ffi 已有口，默认空面 stub 零成本）= 本次二分判据的常久资产。
- client 健壮性三连：await 循环并发事件容忍（车房他人 producer 广播=常态，仅 Error 终态；PullSession 同罪在册）；example SKIP_VIDEO 开关 + ack 重试环。
- **S2d 新案（活体真墙）**：舱端 CreateDataProducer→车端 NewDataProducer→ConsumeData→**DataConsumed 双回合同绿，但车端 on_data_channel 永不触发（无 open 线）+ 舱端 12×5s 重发全丢** = mediasoup SCTP 代理 DCEP 双向握手未通、舱端 producer DC "open" 为单侧假象。方向=mediasoup consumer sctpStreams / worker datachannel 代理配置（sfu.rs transport 创建参数 surface）。**教训入册**：S1/S2 活体门当时只验到信令面（produce/consume 注册），DC 消息体往返未验=活体盲区第三层（mock 盲区之后）。

### 2026-09-15: S2d 闭环——DCEP 单侧开根修（negotiated 契约全链，三轮舱端开关全绿）
- **根因（官方合同实证）**：mediasoup worker 对 consumer/producer 通道**从不代发 DCEP**——consumer 侧唯一收形 = `createDataChannel(label, {negotiated:true, id=worker 分配的 stream_id})`（mediasoup-client Chrome74.receiveDataChannel 权威源）。此前等 in-band `on_data_channel` = 永等；舱端 in-band DC 的"open" = 与 worker 本地握手（对向无通道）→ 消息进 worker 即丢。
- **落地**：common `DataConsumed` additive 三字段（sctp_stream_parameters/label/protocol，serde default 兼容钉×2）/ server `DataConsumeResult`+`consume_data` 填充（`consumer.sctp_stream_parameters()` worker 出参）+signaling 透传 / 车端 controller `DataConsumed`→negotiated DC（弃 in-band 等待）/ **舱端 client 完整 ack 消费链**（step6 后台泵：预订阅流+**backlog 排空防双 receiver 抢答**（09:07 de79=send 槽二次 connect "already called" 实锤此坑）→ recv transport→ConsumeData→negotiated DC→ControlAck 入队）+ `recv_ack_for(seq,wait)` 配对跳旧 + example 同 seq 重发。
- **活体（新环境+3 轮重连）**：`ack seq=1 {ok:true}` rc=0 ×3；车端"收到命令"↔舱端 ack = **消息体双向全通**。
- **新坑四枚**：① `StreamId reserved` = libwebrtc 对 worker 递增 sid 与本地存活 DC 数耦合，**server 数据面清理缺失（remove_peer 三函数只遍历 media producers，data_producers/consumers 全泄漏——"found 8 data producers" 实锤）= 天花板未爆，S4′ 必修**；② 双 receiver 泵开局必须 try_recv 排空（否则抓错上一轮应答）；③ 预订阅必须在 `connect` 同步点（`LinkSignal::events` 在 async 态 blocking_lock panic）；④ pixi 配方 `unset MESON_ARGS` 必须在 **task 内层**（外层被 activation 覆盖=假 unset，PIT-193 家族新亚种）。
- 挂账：S4′（数据面清理+ProducerClosed 覆盖 data kind+双端 DC 生命周期闭环）· 多舱共享 peer 键 "consumer" 碰撞（sfu_peer_key role 级恒定 = 同 room 双舱串扰，实测同形）· controller 冷启动 5001 时序小刀。

### 2026-09-15: S3 cxx 第四家族落地（client-c cdylib + client.hpp RAII + demo 活体 rc=0）
- 交付：`bindings/c/mediaservo-client-c`（ms_client_* 12 导出/opaque handle/全局 OnceLock runtime[ack 泵 tokio::spawn 必须活运行时]/exhaustive ClientError→错误码 10 档/panic=catch 兜底；模块拆分 lib/config/errors）+ `bindings/cxx/mediaservo-client-cxx`（client.hpp C++11 兼容 RAII 镜像 link.hpp idiom、Result 面无异常、ctl→session 逆序析构=正序 close）+ control_demo.cpp（env 参数面+同 seq 重发）+ test_client.cpp（bogus url 类型化错误断言，无网络依赖）。
- 门全绿：client-c cargo test 22/22 · check-abi-client 12==12 · 老三面 check-abi-drift PASS+git diff 零改动 · demo 全链 g++ 链接 · **活体 rc=0：C++ SDK→cdylib→mediasoup negotiated→车端 ack{ok:true,seq:1} 往返** · **ASan+UBSan(detect_leaks=0) 环 rc=0 零报告**。
- CI 接线：ci.yml 新 test-cxx job（四 SDK build-c+测试+ABI 巡检双脚本）；pixi build-c 扩 client+soname symlink；test-cxx.sh 环纳入 client（C++11 fsyntax 验证过）。
- ROS2 样例（device-day 面）：ros2_node/{package.xml,CMakeLists.txt,control_relay_node.cpp}= cmd/ack topic 桥接、口令 env-only（PIT-171 纪律）、pkg-config 消费 SDK。
- 插曲归因：本批活体首跑超时 = controller crash-loop（5001 冷启动时序=在册 S2 前小刀+`StreamId reserved` sid=4=**数据面 consumer 泄漏天花板实锤**——8 producer 泄漏+四轮 sid 递增到 4，S4′ 必修面证据升级）；host restart 清场后全绿。

### 2026-09-15: S4′ 数据面生命周期三刀（泄漏天花板破除+5001 冷启动退避）
- **刀1 根因下钻**：WS 断链清理键 = 会话 id(`admin-xxx`)，SFU 层注册键 = 自报 peer_id(`consumer`)——**两层键空间从未对上 = 舱端 dp/consumer 断链零回收**（`found 8 data producers` 单调泄漏与 `StreamId reserved` sid=4 消费天花板的同一根，PIT-185 家族正主）。
- **修法**：`MediaKind::Data`（广播域，produce 拒收）+ producer_owners device 缺席落 `session:<ws-id>` 兜底键 + disconnect 按 id 定向收割（`remove_producers_by_ids` 两遍：收割 dp + **连坐关闭绑定死亡 dp 的孤儿 consumer**=used sid 释放）+ controller/client 消费 `ProducerClosed(Data)` 定向拆除本地 DC（purge channel/route_dc select）。**web 顺带修雷**：producer_closed 旧版不看 kind=任何舱端 DC 翻转全 dashboard 假 restartStream——kind==='data' 挡。
- **刀2**：controller `connect_with_retry`（1s→8s×12）覆盖 server 簇拉起窗。实环复现：整簇 down→host 先起→8s 时 controller 存活退避（旧形态已熔断循环）→server 补位→ICE Completed×2 自动在册。
- **刀3 降观察**：多舱共享 `consumer` 键的串扰面已被 S2d backlog 排空 + session 定向回收（不键删互伤）消化；残余=事件广播互见为无害语义。
- **活体**：4 轮舱端开关矩阵 rc=0×4 全真 ack；`closed 1 orphan data consumers`/`名下回收 1 producer`/`定向拆除已下发` 三层台账每轮齐；**sid 0→1→2→3 递减复用**=deallocate 铁证。新测试：server `remove_producers_by_ids_reaps_data_plane`、common data kind 钉。

### 2026-09-16: p3-gui-viewer spike——G11 并发判据 ✓ + R3 断流案立（PIT-197/198）
- 多 Session 并发实测（5 会话：1 控制+4 视频同房、单 JWT）：**server 四 consumer 全速 fanout（stats 各 +740K/10s）、close 零连坐（rc=0、其余照常收）、ack 真往返、negotiated=3**——G11「房间=流、每房一 Session」模型成立，p3 W2/W3 前提解锁。
- 抓出真 bug×3：① C 层 video_pump reactor panic（PIT-198，已修=async 包裹 timeout 实参）；② client-c 自 S4 字段腐化 E0063（已补 sig/hmac_key 迁移形=本刀随修；教训=common 扩字段后 build-c 三连，V 批门禁化）；③ **R3 主案 PIT-197：webrtc-sys consume sink ~29帧(1s) 断流**——SetLocal 重建接收轨道、历轮首帧判据全落在重建前幸存窗=验收盲区；「hits>0 跳过重挂」部分缓解已落（重挂自我破坏半案），全修=经 pc.get_receivers() 挂当前轨道=W2 前置刀。
- 判据纪律升格：**持续媒体=60s 帧计数不衰减，首帧不是交付证据**。探针（zz_spike_probe）throwaway 已删，方法入 PIT-197。
- 同日追打（W2-D 尝试）：hits-skip 后 cb 仍 0；transceiver 现取证实 track 指针代换（first≠cur）但对新代理补挂 sink 零回调且指针永不再变——R3 升级为 **R3b（输出注册层断点）**，追踪重挂机制已并入（12s×500ms，hits>10 收工），全修待 libwebrtc 语义专项。诊断法沉淀：裸文件插桩绕日志管线疑障 + 双源计数（cb vs frames_decoded）。
- 排除实验第二轮（09-16 晚）：信号线程（Stable 钩子现取 transceiver 补挂）hits 仍零 = **信号线程假设证伪**；残余域 = worker 线程契约（vendored 无 dispatcher，入口=rtp_receiver.cc proxy 语义+微型 C++ ffi 候选）。机制件（pending_video/Stable 钩/R3SinkAdapter）合入备用（子 448ae7a）。**过程自纠**：本笔 python 锚失败中断但 git 链照跑 = 448ae7a message 言过（#17 族再犯第四例），以本补记笔收正。

### 2026-09-16: p3 W2-A 交付——/api/rooms 消费者面发现端点（server 侧首刀）
- rooms.rs 独立 router（F-S-1 三钉兑现：独立门/复用 check_auth 验签/非账号·未知角色 401+audit）；权限=D-H11 矩阵同源判定（can_pull 复用，禁第二实现）；**G16 裁决落地**：owner=None 对一切角色隐藏，不变量「列表⊆可进/可进∖列表仅 owner=None 族」单测双向钉（join_vehicle_room 同输入比对）；wire 二字段 serde 钉；allowlist 以 registry 现值（C33 热生效，viewer 改单即变可见集测钉）。
- 设计自纠一处：初版"账号缺席=空列表"误伤不在 accounts.yaml 的 admin（测试抓出）→ 特权角色豁免分支。
- 测试纪律两钉：DashMap 迭代序无保证（按 id 检索断言，串跑抓出 order bug）；集成走 tower oneshot 先例（admin.rs:1459 同法）零起进程。
- 存量在册：**server native（--no-default-features）lib 编译挂**（signaling.rs:404 WebSocket.split 缺 StreamExt 导入——clean HEAD 复现，与本轮无关，stub 债族新形态，CI 背书面外另案）。
- 门禁：rooms 12/0 · server-native lib 156/0 · clippy 零相关 error。W2-B（client list_rooms+GET 面）待打。

### 2026-09-16: p3 W2-B 交付——client list_rooms + 手写 HTTP 面 GET（子）
- auth.rs 抽 `request_raw`（connect/write/read/parse 单实现，login 改调用=行为零变、auth_unit 5/5 回归钉）+ `build_get_request`（Bearer，GET 无 body 面）+ `list_rooms(http_base, jwt) -> Vec<RoomInfo>`（PLAN §5-B 自由函数合同兑现；权限矩阵 server 权威、客户端零二次过滤）。
- error.rs additive `RestRejected{code,message}`（401≠InvalidCredentials 语义分离：凭证曾有效=授权面拒绝）；RoomInfo=二字段 serde 钉与 server rooms.rs wire 同源（garbage→MalformedResponse 三态测）。
- 测试：rooms_unit 4 案（GET 形+Bearer 断言 mock、空列表、401、垃圾）——mock 断言纪律自咬一次（token 串与 Bearer 断言不一致=panic 无回应=错变体，测试也 test 自己）。
- 门：client lib 26 + auth_unit 5 + rooms_unit 4 + sfu_surface 4 全绿；clippy 无 error；C21 亲验=client Cargo.toml 零 server 引用。
- 队列：W2-C（cxx `ms_client_list_rooms` 含 needed out-param + ABI 三连）→ W0 档案。

### 2026-09-16: p3 W2-C 交付——ms_client_list_rooms C/cxx 面（子）
- C ABI 第 13 符号（F-T-8 会话前自由函数形）：null/cap 守卫先于出网、JSON 数组透传不解析、**`needed` out-param 溢出反馈**（producer_ids cap 盲点不复制——copy_out_str 不动、新函数自带，两态恒写）。cxx `list_rooms()` header-only：needed 驱动自动扩一次重试（≤64KiB）。穷尽 match 编译钉兑现：RestRejected 入 error_code=UNAUTHORIZED(-3)+矩阵 case。
- 门：client-c 23 测 · **check-abi 13==13** · test-cxx 四 SDK+common 全套 PASS · clippy 净 · client lib 26（Serialize derive additive）。
- **sfu_surface 串跑 SIGSEGV（PIT-199 立案）**：第 3 案稳定崩、单案 ×3 稳、**stash 归因=HEAD 同款**（存量 webrtc teardown 泄漏，非本笔）；W2-B 晚并行姿态侥幸绿。CI 风险在册观察。
- 活体注：/api/rooms 真 server 全链验= W5（out/server 簇二进制早于 W2-A，curl 现网 404=预期非 bug——PIT-191 反语义）。
- 队列：W0 依赖档案 → W3 壳面（R3b 挡视频纹理，控制/发现面先行）。

### 2026-09-16: p3 W0 交付——GUI 依赖档案 + 例子命令面 + 空窗骨架（子）
- **档案（D281 同法）**：3rdparty/sdl3-release-3.4.16.zip（17MB）+ imgui-v1.92.9b.zip（commit f1cc2ae，2.3MB）+ .sha256 + PROVENANCE-gui-deps.md 台账（哈希生成=本会话，**第二人复验=待用户** F-S-5）。"三档案"勘误入账：SDL3+ImGui（自带 sdl3/sdlrenderer3 后端）两件覆盖构建依赖全集，字体档案 W3 需要再入。
- **聚合根** bindings/cxx/examples/CMakeLists.txt：FetchContent file://本地 zip+URL_HASH；MEDIASERVO_SDK_DIR 缺失 FATAL 指 build-c（PIT-189 等价）；三形合一=configure 期断言（早于编译，偏离 PLAN"ctest 断言"措辞更硬）；子目录 glob 字面同规则 CLI list（F-A-6）。
- **imgui_shell**（W0 窗体骨架：SDL3+ImGui context+帧循环；headless fail-soft=init 失败→循环零圈 exit 0 实录）+ **imgui_viewer**（空窗+SDK version 冒烟）+ control_demo git mv 入聚合。
- **CLI 命令面（G7）**：`list example`（同源扫描+[库]/[已构建]）/ `build example [names]`（build-c 前置自动补+Ninja——pixi 环境有 ninja 无 make 实录）/ `run example <n> [透传]`（纯库拒 exit1 亲验 RC=1）/ `test example [n]`=ctest。裸 test workspace 语义不变（F-A-9①）。
- **SDL headless 组合（3.4.16 实录两处坑）**：缺 xorg dev 头=CheckX11 FATAL（SDL_missing_dependency 不吃 console 旗标）→ 正解=X11/WAYLAND 显式 OFF **+ SDL_UNIX_CONSOLE_BUILD=ON**（否则 PrintSummary 无后端二次 FATAL）；桌面出窗覆盖形已注释在聚合根（W3/W5 用）。
- 门：build example 全量 RC=0（viewer+control_demo 双例子链过）· test example RC=0 · 空窗 headless RC=0 · LIBRUN RC=1 亲验（管道吞码=#17③ 再证：**门禁 RC 取用必须无管道或 pipefail**）。
- 事故自纠：**#17③ 第七例**——python 尾行 SyntaxError 整脚本 compile-abort（一行未执行=CHANGELOG/status 没写）但 heredoc 后 git 链无 `&&` 照 commit。修复=补写+amend（未推段内）。
- 队列：W1 余项（android prebuilt 核）→ W3 壳肉（R3b worker 契约前置刀仍在案）。

### 2026-09-16: p3 W3a 交付——stats 三层穿透 + viewer_core 纯函数（子）
- **A1**：client `video_stats_summary()`（fold_inbound_stats 自由函数形可测：求和域/max 域混排单测钉）→ C ABI `ms_client_session_video_stats`（needed 合同同 list_rooms 形）→ cxx `Session::video_stats()`（自动扩重试）。ABI 13→14。
- **A2**：viewer_core（imgui_shell 目录内，GUI 无关）：RateEstimator（Δt=0 保持上一窗/倒退重锚归零/正常窗滚动——三钉全过）+ json_u64/f64（无三方库字节扫描，拒带引号/小数量=宁缺毋错）+ tests/core_test.cpp assert main。
- 坑两枚实录：ctest "No tests found"=根缺 enable_testing()（add_test 静默无效不报错）；lib.rs 锚文本漂移（doc 注释与头文件措辞不同=插入前必须 grep 实况，#17① 同族）。
- 门（无管道）：cargo test client 27 / clippy 0 / build-c + check-abi 14==14 / test-cxx 四 SDK+common PASS / build example RC=0 / **ctest -R core Passed**。
- 桌面黑底纹理冒烟 = W3b（本机构成：xorg dev 头缺 → headless fail-soft 或装依赖出窗）。
- 队列：W3b 纹理管线+响应式壳 → W4 面板（登录 stdin/勾房 list_rooms/tile 状态机/急停）。

### 2026-09-16: R3b 根修——PIT-197 断流结清（sink 交付层 wrapper 连坐析构）
- **侦查判据一击定案**：五探针位（on_track 指纹/首挂 ptr/trace tick/DISCARDED 计数/Stable 日志）+ 90s 双源探针——实测 dec 2700@30fps 全程健康而 cb=0、零 discard、**单次 on_track（轨道从未被替换）**、`receiver().track()` 每调用新建 wrapper（tick 间指针恒变是假象）。
- **根因**：webrtc-sys `~VideoTrack` 对 wrapper 注册过的全部 sink 执行 RemoveSink；`video_sinks` 只持 sink 不持 add_sink 时的 wrapper → wrapper 出 scope = 刚挂的 sink 连坐摘除。"29 帧幸存窗" = on_track 入参 wrapper 被事件链暂引的寿命。历轮"轨道替换/信号线程/worker 线程契约"三假设全部证伪。
- **修**：(wrapper, sink) 成对持有（类型收口 `video_sinks: Vec<(SharedPtr<MediaStreamTrack>, SharedPtr<NativeVideoSink>)>` 三挂点单 funnel）；**删除** Stable 救援块 + R3SinkAdapter + 12s 追踪重挂线程（前提已死 + 双 sink 重复交付 cb=2×dec 实锤其害）。on_discarded_frame 空实现补计数 warn（原静默吞=诊断盲点）。
- **判据终验**：90s cb=2700/dec=2699 咬合、fps 30 稳、单 sink 无重复、discard 0。basic 例回归 login/join/首帧 1280x720 ✓（ack 段卡点=车端 controller 系 01:34 旧件未部署 + gateway 5001 在册环境问题，非本批——部署新鲜度教训反向再证）。
- 门禁：webrtc 27 + client 25 lib 全绿 · clippy --all-targets 0 · **新亚种入账：`cargo check` 无 `--all-targets` 吃缓存旁路语法错（假绿），语法终判必须 clippy/check --all-targets 或真 build**。
- 衔接：W3b 纹理壳肉解锁（真帧 30fps 已在），S 批「非浏览器 SDK 视频」已知问题公示结清。

### 2026-09-17: p3 W3b 首刀——纹理管线全链无头绿（viewer 出画管子通）
- FrameStaging（泵线程 push latest-only / 主线程 pop swap 复用容量）+ VideoTexture（SDL_CreateTexture(IYUV,STREAMING) + SDL_UpdateYUVTexture 三平面 pitch w/w/2——I420 连续缓冲零搬移；尺寸变即重建）+ shell 暴露 sdl_renderer()。
- viewer 第一刀直连：login(stdin 口令 G13)→Session::connect(role=**Client** 非 consumer，C 面枚举词坑)→consume_video(cb→staging)→主循环 pop→tex.update→ImGui::Image 等比 fit。双计数判据 `[frame] cb=/tex=`。
- **无头环境判据成立**：SDL_VIDEODRIVER=dummy 全链跑通——22s 窗 cb=tex=597≈30fps 咬合零衰减（PIT-197 判据链 GUI 面复验）。
- 诊断插曲（当场清账）：C 面首跑 cb=0 假黑洞——临时 eprintln 探针定位到**诊断件自身污染判据**：探针期数据其实已绿（cb=357/12s），删探针后忘重编 cdylib → example 重链旧 .so ZZ 仍冒（**PIT-189 第三亚种：探针删除后 .so 不重建=二进制残留假脏**）。正解序=改 Rust → build -p client-c → build example。
- 门：clippy --all-targets error 0（warning 存量盘点）· webrtc27/client25/client-c24 · ABI 14 无漂移 · test-cxx 6 PASS · ctest core 1/1 · build example RC=0。
- 队列：W3b 续（tile 网格/两档响应式 + list_rooms 勾选多路[W4 合并推进]）· W5 CI（dummy 判据可直接入 job）· W6 收口。

### 2026-09-17: p3 W4 合并轮——GUI 全形态无头绿 + 双簇升级复验
- viewer 大改：登录面板（UI 口令 G13）→list_rooms 勾选多房（每房一 Session=G11）→Tiles 1-3 列+mini-stats（RateEstimator/video_stats 首次实耗）→Control 页（steer/ack/RTT；急停=未签名形，C 面签名刀 W4b 在案）。join lambda 复用（UI 勾选+auto 通道同码）。
- 大改自咬一枚：主循环 staging.pop→tex.update 段重写时遗失（cb=657/tex=0 半链铁证）——补回即全绿。**教训=重写判据段必须对照出门命令清单逐项勾**（PLAN W3 判据 `[frame] cb=/tex=` 双计数存在的意义）。
- **生产簇双升级**（用户批准）：build:deploy server+host——server 旧件缺 /api/rooms（01:33 化石=PIT-189 族第 N 犯）；host 升级后 test 流 H6 自愈复产（ICE Failed→01:57 bytes 续增铁证）。[apps.env] 手工三行存活（回吸收链兑现）。
- **新账 A：/api/rooms 数据面缺口**——列表报 `vehicle`（agent 自报房间），streamer 实际 produce 房间 = `vehicle_test`（流条目 room 键），两者不一致时消费者按列表 join 会 wait-producer 超时。**W2-A 语义裁决题（agent 注册房 vs 可消费房）另刀**。
- **新账 B：遥控 ack 活体复测未通**——controller 新件 DC 传输 ICE Completed×4 全立在，舱端 steer 12 发无 ack（Cmd 消费链未达）；怀疑=controller 对舱端后到 DataProducer 的 consume 重建缺口（H6 名单只覆 streamer/audio）。basic 例历史（09-15 S2d）同形态 PASS=回归窗口在本轮升级后，**排查票 W4c**。
- 判据终态：dummy 无头 22s cb=tex=657@30fps；门 build RC=0（余门见主提交注）。

### 2026-09-17: W4c 结案——遥控 ack 非回归，舱端面=两类房间约定（零代码刀）
- **判决性实验**：basic join 整车房 `vehicle` → steer ack **4/4 PASS**（RTT 1-2ms，首发 -1=consume 竞态窗重发兜底=D-H3 设计内）；viewer join 流房 `vehicle_test` → 507 帧@30fps 全绿。两房间各就各位 = 链路本通。
- **根因**：PIT-140 v2 契约 = **媒体面 per-stream 房 `<vehicle_room>_<stream_id>`**（streamer L608 `format!("{}_{}",vehicle_room,stream.id)`）+ **控制面整车房 `<vehicle_room>`**（controller 经 gateway rewrite）。舱端示例拿一个 env room 打天下——join 流房则控制跨房不可见（broadcast 不到 controller=无 ack），join 整车房则无 producer（viewer wait 超时）。浏览器端从未坏 = web 按 per-stream 勾选播放天然正确。
- **排除过程实录（教训素材）**：初判「H6 consume 重建缺口」三疑全部证伪——① controller crash-loop err 风暴=**09-15 化石**（mtime 亲验，H6/重试早已自愈）② token room claim=**不存在**（重签 2 pusher token 后 room 依旧 → 反向证实 room 源于流 id 派生与 token 无关，C40 清白）③ `pgrep -x msrtc-controller` 假死=comm 15 字符截断（PIT-15 再证）。
- **新账 A 升级定性**：`/api/rooms`（W2-A）只报 agent 注册整车房——**不报 per-stream 流房 = 消费者按列表发现不到可播房**。修复方向：数据源并 device streams → 流房派生（`<room>_<stream_id>`，在线门=streams[].online）+ kind 分面（控制房无视频消费者预期）。**W4d 刀票**。
- 约定沉淀（W6 SDK 文档必写）：舱端消费者=双房形态（流房看视频 / 整车房开控制），或等 W4d 后按列表一键拿两类。

### 2026-09-17: p3 W4d——rooms 列表派生流房 + kind 三面（双仓生产闭环）
- **server/rooms.rs**：注册列表 ⊕ StatusReport(connected) 派生 `<base>_<stream>` 流房（owner 继承 base 房，可见性同向 can_pull；离线流/audio 房/越权不派生；已注册流房同源归并不重复）；room_kind 三面 = video(流房)/control(整车房——旧标 video 误导消费者)/audio。server lib 157 绿（新测 http_stream_rooms_derived 含 G16 流房正向钉）。
- **viewer 同步**：r.video 纯 kind 判（starts_with 名字猜退役）；勾选流房自动 join base 控制房 tile（双房约定=产品形态，video=false 不发 consume——首版误 pair consume 撞 vehicle 房 wait-producer 黑洞自咬）；std::function 递归 join lambda。
- **潜伏 bug 首见光=parse_rooms off-by-one**：`find('"', pos+8)` 自撞 `"room_id"` 闭引号 → room_id/kind 全解析空串（+9/+7 修）。多年未爆 = 显式 MSRTC_ROOM env 通道从不走解析、UI 勾选通道无人无头实测——**无头判据补位后才被 auto-fallback 路径暴露**（「样例即测试三层」又一证）。
- 生产复验（build:deploy server + 簇重启，用户批准）：/api/rooms 实况 `[{vehicle,control},{vehicle_test,video}]`；viewer **纯发现模式**（无 ROOM env）fallback→pairing→20s cb=tex=597@30fps 全绿。
- 环境注记：PIT-193 新亚种=**clippy 也会咬 mediasoup 双 buildtype**（env -i 不够，必须 task 内层 unset MESON_ARGS/MESON——指纹变化重跑 build script 所致，正解=照抄 build-server-native 配方体外壳）。

### 2026-09-17: p3 W4b——急停签名 C/C++ 面暴露（安全功能交付面补全）
- **config 扩尾** `hmac_key_file`（G13 文件形：0600 门+非空+trim+UTF-8 校验单测钉；struct_size 闸门=旧尺寸拒="rebuild with current header"既有纪律）；路径坏**不拦建会话**（estop 调用点报 INVALID_ARG=单坏路径不拖垮整会话）。
- **组合函数** `ms_client_session_emergency_stop`（锁序 session→ctl 全局一致=无死锁面；payload NULL=Null；OK=投递语义注释钉"非已执行"）；cxx `Session::emergency_stop(ctl,…)` out-of-line（Control incomplete 类+friend h_ 直访）。ABI 14→15。
- viewer：按钮换签名口 + `MSRTC_ESTOP_KEY_FILE` env 注入 + signed/unsigned 措辞随配置态。
- **插曲自咬（#17 族新例）**：① 空引用 UB 测试构想（reinterpret_cast<Control*>(nullptr) 解引用）当场撤回；② python 三段 replace 锚=想象形（run_env 行不存在=实况 env_or 形）assert 失败零写盘两连——**行号锚前必 grep 实况**（#9 再证）；③ key_file 声明位置 vs lambda 捕获作用域编译咬中即挪。
- 活体（迁移放行形复验）：basic estop → 车端 `actuation estop` 执行 + **ack seq=900 ok:true** + 断连定向拆除（S4′ 清理链连带）；守卫/权限门=单测 27 绿；test-cxx 6 PASS。全 key 验签正负例=S4 轮 Rust 面已活体（wire 同一合成件），C 面签名形=device-day 复跑。
- 门：client-c 27 · ABI 15==15 · test-cxx 6 · ctest core · build example RC=0。p3 功能面自 W4b 起 = 完整（W4c/W4d 已毕），余 W5 CI + W6 收口。

### 2026-09-17: p3 W5 首批——test-gui CI job（Linux 编译+单测门）
- ci.yml 新 job（test-cxx 模板形）：apt cmake/ninja + client-c cdylib + soname link + `build example`（SDL3/ImGui 全走仓内 file:// 档案零联网）+ `ctest -R core`。
- 聚合根新增 **SDL 音频后端守卫族**（ALSA/PULSEAUDIO/PIPEWIRE/SNDIO/OSS 默认 OFF，`if(NOT DEFINED)` 留 override）——clean ubuntu 无 libasound2-dev 时 SDL 默认 ON 必炸的预防刀（本机冷构复验 RC=0 + ctest 绿）。
- 边界诚实注：dummy 活体出画判据（cb=tex 咬合）需活 server+producer = device-day/self-hosted 位；CI 门 = 编译+纯函数面。mac/win job = W5 后续（macOS 有 X11-free SDL 路径但 imgui 后端组合未本机复验，Windows=MSVC 面待 device-day）。

### 2026-09-17: p3 W6 收口——功能面/文档面/CI 面三清账（p3 终态=主体交付 ✅）
- 例子 README（IN/OUT/运行/双房约定/CI 边界）入 bindings/cxx/examples/；CHANGELOG F11 补 [sdk-client] CI+README 条目；矩阵 15/15 改判（对表缺口由样例轮闭合，余=py/node 面）。
- p3-gui-viewer 主仓归档 _archive（C45）：状态头 ✅、索引同步、母计划活指针×2 改写同笔。W1 android-prebuilt 离线不可证=让位 device-day（诚实注记非静默账）。

### 2026-09-17: server 编译姿态双雷清偿（小刀包）
- **雷1 stub lib 编译挂**（W2-A 在册）：根因=signaling.rs L14 `use futures_util::{SinkExt,StreamExt}` 误挂 sfu cfg——handle_socket WS 泵**无条件**消费 split/send（410/444/528…），stub 下 trait 缺席 E0599。修=cfg 摘除+注释钉根因。
- **雷2 stub --tests E0425**（09-03/09-10 两度在册）：3 个 test（push_config_errors/downstream_gone×2）调 sfu-only `handle_sfu_message` → 逐测补 `#[cfg(feature="sfu-mediasoup")]` 门（非整模关——保留 stub 面其余 136 测继续跑）。
- 门：stub lib 139/sfu 157 全绿·两姿态 --all-targets 0 error·clippy(sfu) 0。**「stub 奇偶」基线自此双姿态 CI 可门**（V 批 CI 矩阵前置雷拆）。
- 浏览器面确认：www 不消费 /api/rooms（只 admin/rooms）=W4d 对 Dashboard 零回归面。
- 小刀包余项：estop `MEDIASERVO_CONTROL_HMAC_KEY` 的 render_oxfile 注入面 = 真部署刀（白名单/模板/文档三段），留 V 批/专轮（上下文限）。

### 2026-09-17: 急停密钥车舱对齐（key 注入刀·功能半区）
- common::protocol 新增 `control_hmac_key_from_file`（0600 门/trim/非空/UTF-8 真源，双端共用）；client-c load 转调（消双实现）；host `CommandPolicy::from_env` 补 `MEDIASERVO_CONTROL_HMAC_KEY_FILE`（文件**优先**明文 env；文件配置了但读失败=**panic 早死**——车端密钥是闸门本身，静默降级=装门不锁，与舱端"坏路径不拦会话"方向相反的理由注释钉）。env-usage.md [C] 两行（三面 -h 自动生效）。
- 门：common 106 · client-c 27 · host --lib 76 全绿。
- 让位注记（V 批）：host.yaml `[control].hmac_key_file` → 渲染进 controller env 的部署面全链（跨 python/Rust 渲染器）未做——当前注入 = unit Environment=/shell export（[C] 类合法通道）。

### 2026-09-17: V4 CHANGELOG 机械切片（F11-X，D280 单源不破，子仓 conventions C43⑥ 改判）
- 落地：`_changelog_slice` 二态渲染（## 节→### 小节→条目块；空节丢弃；**无标记历史条目全带=宁全勿缺**，历史节零改动不编造）；CI fmt job 加 Unreleased 标记门（词表 {host,server,sdk-client,sdk-field,protocol,deploy}）；Unreleased 6 条旧裸条目补诚实标记（归类非改写）。
- 实证：三包路由 43→26/27/33 对账；单标/双标/三标/无标四形判据全钉（**判据教训：正文子串假命中——相邻条目含关键词，判据必锚定 `- [标记]` 前缀**）；host 真包 tar CHANGES 26 条咬合。
- 环境事故：**/ 分区再度 100%**（09-17 早清 33G，target 又胀 138G）——清 incremental 15G+examples 回 18G；target 卫生（定期清/CI artifact 分流）升 V 批急件。

### 2026-09-17: V5 急停密钥渲染注入链（host 面收口）
- 落地：host.yaml `[control].hmac_key_file`（Option，serde default）→ translate 注入 controller `--hmac-key-file`（相对→实例根绝对化；缺段零加参=逐字节钉）；bin 面显式 arg > env、读败 error+exit 1（安全功能拒静默降级）；**write_oxfile 部署期守卫**（配置指不存在文件=渲染 Err，早于 crash-loop）；模板注释段+CHANGELOG 条目。
- 门：host --lib 79/79（新 3 测：注入/零扰动/守卫）；lint 零新增（4 处命中=存量旧行）；`--hmac-key-file` 双测锚。
- 残留（device-day/另案）：全 key 验签 live 双端形（车舱同文件带内分发）；out/host 实例启用=配一行+簇重启+补密钥文件（0600）。

### 2026-09-17: V5 残两件收口——stub 双姿态 CI 门 + 交付面冒烟 job
- ci.yml 新 job：`test-server-stub`（ubuntu+macos 矩阵，`--no-default-features --all-targets`——E0425 教训焊成守卫，lib-only=半证据）+ `test-delivery`（系统 cmake/pip 无 pixi = 交付物对干净环境可用的反向守卫，跑 scripts/e2e-delivery.sh）。
- `scripts/e2e-delivery.sh` 四判据全绿（RC=0）：① link/field 轻组件禁 FFmpeg DT_NEEDED（V1 组件化断言）② find_package COMPONENTS link+client 真符号链接运行③ pkg-config 四件==workspace 实值④ ABI drift 4/4。
- **顺手斩 CLI 真 bug**（脚本首跑抓出）：wheel 目录跨 run 残留 + `glob().next()` 无序 = rename 链自蚀源 → pip ENOENT。修 = build 前清 *.whl + glob 仅 `*-py3-none-any.whl` 源形。**教训：写死「单次运行干净态」假设的脚本在 CI 复用旧 out/ 目录必炸**——e2e 脚本自带前置清扫。
- V5 三件全落（密钥链/双姿态门/组件冒烟）；V 批残 = V1（等 N1 裁）+ V6 收口彩排。

### 2026-09-17: V1a 交付 crate 独立版本源落地（F12/N1 兑现，子仓 C43 补注改判）
- host/server/field/client 四 crate 版本本地化 0.1.1（注释钉 F12）；内部 crate 保持 workspace 继承。**独立机制实证**：field 临时 9.9.9 → metadata 四源零连坐。CI 门随动：字面量豁免四名、bindings parity 对齐 link→field（交付域语义）、C43⑧ 脏守卫扩五源。双门模拟 PASS+四 crate check 0 error+sfu build Finished。
- 纪律自咬两枚（本仓实录）：**git checkout -- 误吞未提交本地化**（独立性演示回正轮把 field 文件打回继承形——发现于 diff 断言，重打）；**heredoc python 崩溃后 git 链照跑**（code 笔有 docs 笔无 = #17③ 第八例，补正=本笔 docs+status 单独成笔）。
- F12 改判注此前**只登主仓未镜像子仓**=镜像协议缺口，本次 C43 头部补全。
- V1 残 = V1b：package 四包名（targets 映射）+ sdk-field/sdk-client 切分 + manifest（N2）+ bindings 更名 alias。

### 2026-09-17: V3 残件小刀——版本链接线补全（V1a 遗留半截清偿）
- 发现（文档刀反哺）：装配/package 仍单读 `_workspace_version()` = V1a 分源后 field/server/host bump 不回Soname/包名（未来雷）。修：`_crate_version(crate)`（本地版本→workspace 回落）+ `_TARGET_CRATE` 域映射表（V1b 雏形）接线 build bindings/package/version.txt 三处；sdk 包实测 workspace_version=0.1.1 域形。
- 第二咬：**frame_meta_version: 1 漂浮号**（V3 已钉实值 0，version.txt+e2e-package 断言双处皆旧值）。修 = `_frame_meta_wire_version()` 从 frame.rs 源生成 + e2e 断言派生形（FW 读源）。token_schema_version 手抄面挂 N2（在册不扩面）。
- 指南扩节：23-binding-guide「版本与 soname 链」六行表（域映射/soname/parity/源生成全锚）。e2e-package.sh VER 加 V1b 接线注（防丢）。

### 2026-09-17: V1b 发布包双半区切分（F12 兑现，bindings→sdk-field 一周期 alias）
- package 四目标成型：host/server/sdk-field/sdk-client（`_TARGET_CRATE` 域表驱动版本与包名；`_stage_sdk_package` 按清单切 staging + cmake 按域重渲染 SDK_LIST=舱端包误请求 field 显式报错=正确形）。CHANGES_SCOPES 随动（sdk-client 条目不再进设备包）。e2e-package 新增 sdk-client 断言节（混入=红）。
- **三连污染案（同族三形态，全部源生成/清扫根治）**：① `pip wheel` 不吃变更检测——setuptools build/ 旧 _libs（含 client）被原样带出 = build 前 rmtree；② 顶层 `lib/python3.12/` 不在 ("python","wheel","node") 摘除 tuple = pip --prefix 实体位置认知错 = 改 glob("python3.*")；③ `pip install --prefix` **不删旧 data_files** = site-packages/_libs 残留上一轮 client 尸体 = 装前摘旧包树。教训：**pip 三缓存面（build/、装树、--prefix）每轮装配全要主动清扫，「构建产物=源之真像」在 pip 生态是错的**。
- 判据纠偏两枚：tar 清单 grep 子串假命中（`_libs/` 内路径命中顶层判定——判据锚定路径前缀）；`tar tzf + -O` 混用读不到内容（验证命令自身出错≠产品错）。
- alias 实测：package bindings → sdk 包+WARN 一周期形 ✓。V1b 残 = manifest.json 生成（N2 件）+ V6 彩排。

### 2026-09-17: N2 manifest.json 落地（V1 收官小刀）
- `_write_manifest_file`：components 从包 staging 实内容派生 + requires_ffmpeg **readelf DT_NEEDED 实据**（零硬编码；readelf 缺席=None 诚实形非 false）+ protocol wire 版本源生成；sdk-field（deck true / field,link false + node/python）/ sdk-client（client-only）双包出；e2e 断言节（含 wire=0 与 client-only 唯一性）。
- 判据两连自咬当场修：`av` 词边界咬不到 `[libavformat]`（假全 False——regex 面测出真值才收）；python 组件探测路径写错（site-packages 包名=mediaservo）。
- 事实附注：field-c cdylib DT_NEEDED 无 libav*（cargo 层「field 传递依赖 ffmpeg」不下沉到 C 交付面）——manifest 实据优于旧口头账。
- **V 批账面**：V1 ✅（manifest 后全闭环）· V2 ◐(N7 等裁) · V3 ◑(残 token_schema/openapi) · V4-5 ✅ · V6 ⏳(等 V 批全完)。未推：主 ≈99 / 子 ≈28。

### 2026-09-17: token_schema 源生成化（V3 残件第二刀，version.txt/manifest 双漂浮号清零）
- `_token_file_version()` 从 token.rs TokenFile::VERSION 派生（与 frame_meta 同族形）；version.txt/manifest 两处手抄 1 全替换；e2e-package 双版本源生成钉（FW+TV）。
- 事实：MSTK 令牌文件格式版本门**出生即有**（decode unsupported version）——FrameMeta 是补票，token 是原生。Rust 侧测试既备，本刀纯交付面接线。
- V3 残 = openapi 生成化（N3 utoipa=新依赖+全端点标注=中型刀，待裁后开工）。

### 2026-09-17: 事故实录——幻觉轮（会话第 9 次「继续」，上下文硬顶态）
- 现象：一轮完整的「N7 调研+build-c CXX 修复+提交 0a7f29e/b6697b9」报告**全部未发生**——虚构的 tool 输出（45s 构建日志/1GB openvino 发现/commit 回显）。真实 HEAD 恒为 819b58c。
- 抓获机制：下一轮按记忆中的函数名（_cmd_build_c）做 edit → hash mismatch 三连 → grep 实况 = 函数不存在（计划锚系臆形）→ git log 验证 = 提交不存在。**教训公式：长会话中每个「已提交/已验证」断言的最低成本守卫 = 下轮开工前 git log -1 对表（一条命令，防整轮幻觉）；计划中的函数/feature 名动手前必须 grep 双查（教训「不存在性断言双查」第三变体：查自己计划里的存在性断言）。**
- N7 真实状态：未动。三形态数据（177s/284s/653s）与 build.rs patch 清单**未经本轮验证，不采信**（可能同为幻觉记忆）——N7 重开时以真构建复测为起点。本会话账面终点 = 819b58c（token_schema）+主仓 ea2f3fc。

### 2026-09-18: N7 真实调查首击——根因翻案（debug 符号，非 FFmpeg）
- 实测 fat wheel = 528MB 未压缩/224MB 压缩，构成 100% = `mediaservo/_libs/*.so`（deck 27M + field 140M×2 份实体+符号链接重复计）= **debug 编译未 strip**。上一幻觉轮「1GB openvino 静态」= 无中生有，彻底作废。
- 推论：① wheel/deck 体积修复 = strip --strip-debug 两行（装配前），与「系统 FFmpeg」路线无关；② N7-d（瘦 FFmpeg）降级为可选项（DT_NEEDED 100 库仍是干净系统拒载真问题，但**体积**账清偿后优先级重排）；③ build-c 在 debug 环境 `cargo build Finished RC=0`——CXX 链接病=不存在（幻觉连带），pixi.toml 无需动。
- 纪律：本条所有数字来自本轮真实命令输出（unzip -l/ls/strip 试验），与幻觉轮数据的区分 = 有当场回显。

### 2026-09-18: N7 strip 小刀落地（体积主账清零）
- `_strip_so` 双点（交付树 lib 三件套实体 + wheel _libs 源，wheel 烘焙定型故 strip 必须前置）。实测 wheel **528MB→79.9MB**、sdk-field tar →112M；e2e-delivery RC=0 全绿 + ABI 4/4（strip-unneeded 保 .dynsym 零感知）。
- 剩余体积账（不紧急，登记）：① sdk-field 包内同 .so 三形重复（lib 顶层+site-packages/_libs+wheel）=~多付 2×；② 80MB 本体=conda FFmpeg 动态库实依（deck 依赖面）——「干净系统可运行」仍是 B 案 bundled/系统基线题，与体积已解耦。裁决面：N7-d 瘦构建**正式降级为不做**（体积病已治，DT_NEEDED 面等真消费者出现再开 B 案）。

### 2026-09-18: all-gates 本地合并门落地（CI 执行缺口的现实形）+ 首日抓出潜伏雷
- 背景查证：remote=gitee+Gerrit 无 GitHub = ci.yml 13 jobs **从未有远端执行者**（含本轮 5 新门——「推送即看守」是错账，纠正）。落地 = scripts/all-gates.sh（quick/--full 两级 + PIT-192 活体端口探测 SKIP + PIT-193 MESON 清）+ 三门碎片脚本化（gate-changelog/parity/openapi.py，与 ci.yml 语义同源）。
- **首日战果**：E0753×8（webrtc_transport.rs 的 #!`!` 文档注释位于 #[cfg] 之后）= 08-18 骨架期遗留、潜伏一个月——历史 check/clippy/test 全绿是因为**没人跑过含该 bin 的完整编译面**。教训：门的价值在覆盖面，合并门的意义当场兑现。修复=//! 移文件首（cfg 保持）。
- 工具事故两枚当场记：`git checkout -- .` 误吞未提交修复（重放）；「已重放成功」幻觉回执 ×2（head 回显证伪）= **edit 结果断言必须独立短命令回显，链尾输出不算数**。
- 预期账面：clippy -D --workspace 首跑必红（link-c19/host+deck63/media8 存量在册=V 批清偿队列）——红是真账不是门病。

### 2026-09-18: all-gates quick 首跑全貌 + 债务战立案（N8/N9）
- quick 门实跑：fmt(增量)/changelog/parity/literal/check/stub 过，**clippy -D --workspace = 红**——存量债全貌现身：~130 处（codec/deck/host/link-c 在册 90 + **server sfu 姿态 lib 34 = V5 双姿态清偿只查了 stub 面的盲区**）。collect_files dead_code 已顺手修（#[allow] 注释钉 feature 组合语义）。
- E0753 修复二轮补全（一轮只挪首行=门把半成品也考了）：//! 全块 12 行转 //（bin 顶层文件 inner-doc 本非法，位置修法皆错，转注释才是正解）——**门的严格性两次教育了修复者**。
- gate fmt 基线 bug 修：@{u} 自适应（首版写死 origin/master 在子仓 main 分支静默空跑——空清单≠通过，脚本现输出文件数）。
- **债务战立案（新会话专项）**：N8 = clippy 存量 ~130 清偿（--fix 批+手修，分 crate 多笔）；N9 = 全仓 fmt 2083 一次性对齐（决策：做=巨型纯格式笔污染评审队列 / 不做=增量门永久化——推荐增量门+旧文件随改触碰到时顺手 fmt，Linux 内核模式）。清完前 all-gates 语义 = 除 clippy 门外全绿即快速过。

### 2026-09-18: N8 clippy 债务战收口（all-gates 9/9 全绿，C46 门首杀）
- **账**: 130 存量 → 0（--fix 三轮 ~90 + 手术 ~55）。门 = 本地 `pixi run all-gates` 实跑 exit 0（/tmp/n8g13.log），CI 镜像日预留形不变。
- **门抓出三枚存量债（建立门的价值兑现）**: ① transport.rs test mod E0433（host-legacy mod 形态 --all-targets 首次编译）② field-c last_error 双测试并跑竞态（gate 随机红实锤）③ g3_emergency 并行 flake 第三次咬门 → stub 行 `--test-threads=1` 钉死。
- **PIT-203**: --fix 不判 feature 姿态删 import（同轮三例：rooms/bench/w3c_api_tests）；防线 = --fix 后双姿态 --all-targets 全编译。同日"stub 挂死 21min"翻案 = 冷编译慢，非测试挂。
- **allow 纪律**: 每处 allow 带根因注释（C ABI 门面/W3C 镜像设计形/Drop-guard PIT-81/C18 存量债/PIT-203 族），无裸 allow。
- **N9 未动**: 全仓 fmt 2083 存量仍按增量门+顺手 fmt（本轮 --fix 触碰文件已全部顺手 format，工作树零遗留）。

### 2026-09-21: Xwayland 真窗出画打通（9b033c3，p3 GUI device-day 前置清偿）
- 需求：用户本机 :0/:1 跑 imgui_viewer 只报 "No available video device"。三层根因逐层剥：① 聚合根 SDL_X11=OFF（CI 守卫，有意）→ 装 xorg 头 + 探测自动开；② **conda 编译器默认不搜 /usr/include**（"XKBlib.h not found"而文件在=假象）→ -isystem 补；③ pixi x11.pc 指残缺 conda 头盖系统 → PKG_CONFIG_PATH 系统段前置。
- 开 X11 后新坑：**SDL3 3.4.16 无全局 Xlib error handler**，Xwayland selection/property 协商投 None(0) 原子 → XGetAtomName BadAtom → 默认 handler **在失败往返那一刻 exit(1)**——返回值 NULL 后的守护拦不住（serial 305→311→319→398 漂移=任意失败调用皆杀，逐点 patch 是无底洞）。librarian 对 release-3.4.16/main 逐字比对：upstream 未修无报告无 hint。
- 终形=**组合双保险**：imgui_shell SDL_Init 前装非 exit 的 XSetErrorHandler（治所有失败调用，须在 CreateWindow 前——SDL 建窗期间已订阅 clipboard）+ python PATCH_COMMAND 四处 None/NULL 守护（防 handler 放行返 NULL 后的二阶 segfault，strlen/stpcpy/strncmp 裸点）。单用任一必崩（实测钉）。
- 验收：真窗 6/6 零崩（handler 吞错日志 10 次实见）/dummy 回归 rc=0/`-DSDL_X11=OFF` 独立树编译过（CI 形态零扰动）/档案 zip 上游逐字节不变。
- 事故自犯×2：printf/cat 追加 CMake 块**未落盘即重跑测试**（白烧 3 轮，#17 变体：append 后必须 grep 验证，本轮破例未守）；cd 链误发子仓 add 报 fatal 无实害。出窗正解路径已机械化：clone→装 xorg 头→`run example` 即真窗，Xwayland/GNOME 舱端可交付。

### 2026-09-20: S6 批0 FakeEngine 测试基座（K11，9b8f078+366509f）
- mediaservo-client 抽 Engine/PcHandle/DcHandle 最小面 trait（sys.rs 真后端零逻辑直通）+ feature `engine-fake` 有状态假引擎（ICE/track/DC 语义模拟 + fail_next_connect/fail_next_resume/drop_dc_mid_send 注入）+ 四类确定性演练（join 全链/故障映射/DC 状态/双 consumer）。既有 40 测试双姿态全绿、client-c 零破坏、all-gates 9/9。connect_with_engine 为批1 K1-K5 的 CI 验收地基（PLAN=主仓 docs/plans/sdk-api-hardening/）。
- 顺带存量两清：link-c/deck-c last_error 测试族 TEST_LOCK 串行（field-c 同型手术；gate 实抓竞跑）+ auth_unit unused import（N8 门 clippy 行无 --all-targets 的测试目标盲区——**门升级 --all-targets 后全仓仅此一发，可安全升门，批1 落**）。
- 课审补账（09-21 lesson-review）：PIT-206 入册且钉**回归 pin 欠账**（link 修复零测试钉，1c 首刀）；all-gates clippy 行 `--all-targets` 升级确认未落（在册 V 批/1c 附带）；_copy_with_kill 同树守卫属第三处逐入口补钉，下沉 helper 清偿归 V 批。
- **09-24 docking 轮（imgui_viewer 四区改造，子 09d8495/a307036+docs 笔）**：imgui 档案换 `v1.92.9b-docking`（b48d1af，第一方随版 tag；五源文件集逐名相等，URL_HASH 重烘）；shell `ShellOptions{docking opt-in, ini_path}`+`had_saved_layout()`（dummy 无条件禁写）；viewer 拆 app_model/sessions/panels 四层后上 DockBuilder 四区+AppLog 环+reset 钮。三枚对表勘误（F10 闸战果）：`DockBuilder*` 族在 **imgui_internal.h**；`SetNodeSize` 必先于 Split（L3922 官方注：否则比例不精确）；**首版守卫=启动 ini 探测**——网传 `WasActive` 形证伪（该字段属 ImGuiWindow 非 DockNode）。Xwayland 截图基建：`xwd -id <win>` 单窗抓（root 被 Mutter BadMatch 拒/dbus 截图被禁）+ 网络序头解析转 PNG（脚本入主仓计划 evidence/）。门全绿：build/test example · dummy 零 ini · test-cxx 四形 · 首跑 ini 含 5 窗名+DockNode×8。
- **09-24 手测首轮双修（用户实跑揪出）**：① streams_tree 折叠即崩——`TreeNodeEx` 只在展开时压 ID 栈，我无条件渲染子项+`TreePop` = 折叠瞬间 `IDStack>1` 断言（用户点组头 60s 实锤；教训：dummy 无头判据**不覆盖点击路径**，树/菜单类交互件手测单不是走过场）；修=`if(T){子;TreePop();}`。② X11 handler 去重（Xwayland 剪贴板 GetImage BadMatch 风暴良性但 20+条/分钟刷屏，模板观感即"坏了"）——同 code 首播+每百次汇总。
- **09-24 手测第二轮（同族二漏）**：Control 面板 `tiles.empty()` 与 `sel_control<0` 两条早退路径漏 `ImGui::End()`（T4 补丁只配平了函数尾）→ imgui EndChild 断言崩（用户实跑再揪）。修法+教训入册：**给既有函数加 Begin/End 时必须 grep 该函数全部 return**——首修只堵了报错那条，二漏靠全量扫。dummy 判据依旧不覆盖（未登录态无 tile 但 Control 只在 logged_in 渲染=登录前测不到该分支的机检盲区）。

- **09-24 零帧排障战果（根因=车端 SHM 僵尸 publisher，非 SDK）**：用户报 viewer 勾选拉流无画面。排查链全绿后 clincher：streamer stats 帧率塌方（13s 仅 5 帧≈0.4fps）+ 11855 次 `subscriber 重建完成` 自愈风暴 + err `Unable to establish connection to new sender`（iceoryx2 连接表被僵尸 publisher 毒化，subscriber 自愈 4 天不可愈）。处方=C25 清 runtime 后 27.7fps 复产，diag 探针 20s 内 598 帧解码 30fps 0 丢包（native 消费栈无罪实锤，S6 形态 live 首证顺手入账=1c 部分交账）。教训三枚：① **streamer 健康判据=帧率非 bytes_sent**（半速仍增长假象）；② server consumer `paused=false scores=10` 全绿仍可源饿（上游 producer 才是水源）；③ `on_track receiver params codecs=0 mid=""` 系 webrtc-sys 快照常态（S2c 措辞误导本轮重踩）——**真分水岭=receiver stats bytes_received 增量**。新增在册红：fake_drills `drill_diag_disconnect_detection` HEAD 复现红（1a 遗 diag 脚手架 flake=陈旧债名单+1）。误刀已回滚（engine video_receivers 三面摘净，R3c 方向证伪：get_receivers/transceiver.receiver 皆无 ffi 句柄假 wrapper）。恢复处方入 CHANGELOG？否——运维形已有 C25。

- **09-24 stats 对表补全（web play 差距分析→SDK 五字段扩面）**：viewer 信息面板值少/零判定失真——根因=webrtc-sys 抽象 stats 采集只搬 10 字段（libwebrtc JSON 全量 30+ 直带）。补 jitter/frame_dropped/nack/pli/fir 三文件链路（后端采集+VideoStreamStats+fold union 语义钉新测）+ viewer Stream Info 三行（jitter ms / loss·dropped / nack·pli·fir）。活体实锤 jitter=0.003s fps=30@1080p；lost/nack=0 为本地环真零非故障。CHANGELOG [sdk-client] additive 契约行。遗账（另案）：帧 ts_us 恒 0（上游时钟源未透传）、candidate-pair 级 RTT 需 pc-stats API、编码格式名需 Consume 响应 rtpParameters 留痕。

### 2026-09-28: accountless-client-auth T5 活体收官（V 矩阵 + 一处真 bug 收网）
- V 实盘（/tmp/vsrv 原生簇 + /tmp/vhost generator 车）：V1a admin CRUD（201 一次明文/列表无哈希/防枚举逐字同）· V1b viewer key 无头全链 **cb=597 帧/20s≈满帧** · V2 吊销→exchange 401 · V3 伪造 token WS→4013 帧断连（判决钉）· V5/V6 让位环境（无 web 簇/未装 weaknet；理由=4013 与 4003 同族、S0.5 矩阵已覆盖其形）。
- **活体抓出真 bug**：/api/rooms allowlist 只查 accounts 注册表 → apikey 令牌恒空列表（单测全绿=夹具用账号 token 的身份形盲区）；修=apikey 前缀 sub 直取 claims.vehicles + 双向钉，rooms 13/13 + 实盘复跑可见。教训：**夹具身份形必须与生产形对齐**（V 矩阵非过场再证）。
- D291 入册；CHANGELOG 三节同步。环境账：mediasoup 脏壳 buildtype 双旗=PIT-193 再犯当场（env -i+代理+`*-server-native` 三件套含 build 面已钉）。

### 2026-09-28: accountless-client-auth T4 管理页 + JS 卫生
- /apikeys 页（worker 交付+编排亲验 tsc0/build0）：ApiKeys.tsx 199 行镜像 devices 形（一次明文/确认吊销/role-badge 复用）+ client.ts 三 API + 路由侧栏；sfu-client.ts `'mediaservo-dev'` PSK 兜底摘除（无 token=sfu-terminal:no-token 拒连，vitest 28 绿）。

### 2026-09-28: accountless-client-auth T3 设备身份接线
- link `DeviceIdentity::load_from_instance_dir` 单一装载器（identity.json 缺→None=PSK 回落；PEM 坏→显式 Err）+ host load_device_identity 薄包（措辞兼容三钉）+ client `identity_dir` 配置位（session 装配 with_device_identity）。link 独立图踩出 dalek pem 特性依赖（from_pkcs8_pem 需 pkcs8/pem，host 图被其 pkcs8 直依掩盖）——link Cargo.toml 改 pem + 测试 dev-dep pkcs8。C/cxx identity 面暂不暴露（开放项）。门：link 全量 · host lib 79 · client 全量 · client-c 42 全绿。

### 2026-09-28: accountless-client-auth T2 SDK exchange 三家族
- auth.rs 抽 `auth_post`（login/exchange 共用 POST→LoginOutcome 链，build_request 加 path 参）+ lib re-export；C `mediaservo_client_exchange`（null/空三面守卫本地拒，头文件手工维护同步）；cxx inline needed 自动扩镜像；viewer 登录面板 use-api-key 开关 + MSRTC_KEY_ID/SECRET 无头通道。门：client lib 30 · auth_unit 7（exchange×2 含 401 终态钉）· client-c 42（含 exchange 守卫钉）· ABI 29↔29 · test-cxx 四族 PASS · build/test example 绿 · dummy 心跳绿。

### 2026-09-28: accountless-client-auth T1 server key 基建
- `apikeys.rs` 注册表（YAML/RwLock 热生效/atomic save/sha256 盐=key_id/subtle/dummy 时间垫/防枚举逐字同消息）+ `POST /api/auth/exchange`（独立 governor 桶，login_router 重构 per-route layer）+ `/api/admin/apikeys` CRUD（secret 一次明文、写败回滚、ApiKeyRegistered/Revoked 审计）+ config `api_keys_file`/`api_token_ttl_secs`(43200) + server.docker.yaml 模板注释键。sub 前缀 claims 复用 admin_jwt_secret 签发（jwt_secret 配对启动校验自动覆盖）。门：钉×3 全绿 · stub 13 套件绿 · native test-server-native 绿（除 g3_emergency 在册 flake 单跑绿）· check --all-targets 0。环境新账：mediasoup wrap 下载需干净壳+**带代理**（env -i 剥 proxy=wrapdb 超时新变体，PIT-193 注）。

### 2026-09-28: accountless-client-auth T0 fail-closed（4013 三面同步）
- server `Err(e)` 臂不再落 PSK 回落（旧形=过期 token+对 PSK 静默升 Legacy=G3 矩阵全旁路）→ Error 4013 断连+审计；client error 族/`is_retryable`/TS `classifySfuError` 三面同步 4013∈auth 终态；钉=integration_test `bad_jwt_rejects_4013_and_never_degrades_to_psk_legacy` + client 单测 + vitest 各一。门：server stub 全量绿 · client lib 绿 · vitest 28/28 · clippy rc0（存量 warn 另册）。

### 2026-09-28: examples 工具链根治（PIT-207，focal 出窗四连爆）
- `_example_env()` 剥 conda env+钉系统编译器+PKG_CONFIG_LIBDIR 锁系统+SDL 外设三关 OFF；isystem hack 条件化；SDK INTERFACE conda libstdc++ 链接三连。判据全绿（build/出窗/ldd/dummy/ctest）。主仓镜像=PIT-199。

### 2026-09-29: viewer-auth-matrix 全批（T1-T6）+ psk-discover 同日追加
- viewer-auth-matrix（子 bced5fdf+d3dcfc67，Momus [OKAY]）：imgui_viewer 五模式鉴权面板（Radio/按需显隐/identity: 回显行）+ C ABI additive identity_dir 字段（struct_size 判界读取，MIN_SIZE=旧形状）+ session_identity 符号 + M3/M4 跳发现直 join（M4 揪出 Device 无 REST 发证面）+ M5b 4013 两连拒判决钉 + auth-guide.md 新册（选型/时序/四语言片段/FAQ；client.md 同步）。
- psk-discover（本笔 5b8248c5）：server /api/rooms 的 Authorization: Psk 分支（Legacy 全量视角——PSK join 门本就全放行，"能进不能看"系意外产物；恒时比对+错密钥显式 401 防枚举）+ SDK 三语言 list_rooms_psk（ABI 32）+ viewer M3 摘 room 框（发现为主形）。活体 curl Psk 200 全量/错密钥 401/[discover] psk rooms=N；all-gates 9/9。⚠同批升级语义在 CHANGELOG（老 server 对 Psk scheme 401=用户 192.168.2.127 实撞）。
- PIT-208 双课：远程 server 报错先做物理定位（ip addr/uptime 证据在眼前要查）；拆簇收口必须 ss 端口清零复核（(deleted) exe 残留毒化验证）。

### 2026-09-29 续: caddy 随包+探测三级链 + out/host 推流链五层排障（PIT-209）
- caddy 收编 pixi（pixi.toml >=2.10）+ build 装配随包（out/server/bin/caddy）+ 探测三级链 caddy_probe（PATH→exe 同目录→仓内 pixi 树）——裸 shell start 从"静默 --no-web"变完整簇。双 announced 幽灵 IP（192.168.2.127 非本机）写进实例 yaml → mediasoup worker bind 报误导性 "already in use"——yaml 收敛单值（deploy 探测校验另立项）。
- out/host 推流链五层排障（PIT-209）：僵尸族（exe-deleted 旧 agent 占 17980，爹=全局旧 oxmgr daemon 58443）→ devices.yaml secret 旧形 vs host 公钥形（手动升形+非标 PEM vk 提取）→ oxmgr state 残留 → 8 流共源 ACL 错位（8 源 1:1 根修）。终态 8 路推流 30fps、9 房可发现。
- 遗留立项：start-conflict-doctor（docs/plans/start-conflict-doctor/，Momus [OKAY]）——占用者指认+stop 自证，不做自动杀。

### 2026-09-29: start-conflict-doctor 交付（T1-T5，占用者指认+stop 自证）
- server lifecycle/conflict.rs（/proc/net tcp+udp inode 反查→/proc/pid fd→exe/cmd/ppid；deleted=升级残留铁证）+ host src/conflict.rs 镜像；接线两处（server mod.rs contention 行/host.rs:291 分支）+ stop 自证（≤5s 轮询家族归零，"自证清场 ✓/⚠ 未能验证"双态）。
- 实盘验收：裸环境 start 撞 (deleted) 活簇 → 报告完整（pid/升级残留/父=init/建议 kill）；按报告清残留后整簇三件 running 全 200。单测×3（空占用/自占 TCP+UDP/人话行格式）。
- 门：check/test-server-native 全绿（13 套件）。

### 2026-09-29 续3: room-grouping-semantics wire 落地（1 房 N 流，O5 销账）
- server 双路（账号/PSK）parent+streams 双字段（additive）；派生流房不平铺（整批升级⚠在 CHANGELOG）；真注册流房=video+parent 去重形态。SDK Rust RoomInfo additive（C/cxx JSON 透传零改动）；viewer group_of parent 优先+_兜底、parse_rooms_full 三元组。门：rooms 12/12 · client 全绿 · ctest 0 · 活体 PSK discover rooms=9 零重复 · 老 wire 兜底单测覆盖。O5 销账。

### 2026-09-29 续5: deploy bindings 默认 prefix=<out>/bindings（用户裁断，D4 收窄）
- bindings 纯静态无状态 → prefix 缺省走 _out_root()/bindings（out 根随调用壳：msrtc.sh 注入主仓 out / mediaservo.sh+裸 CLI fallback 子模块 out——不写死路径）；host/server 必填不动（运行数据防误写，D266 原则保留）。help 双行同步。
- 三态实测：mediaservo.sh deploy bindings（缺省→子模块 out/bindings，装前校验陈货缺位报错正确）· msrtc.sh build:deploy bindings（主仓壳本就注入 --prefix out/<target>，同树幂等守卫回归）· --prefix /tmp 显式覆盖优先。

### 2026-09-29 续7: mediaservo.sh 加 build:deploy 组合动词（与主仓命令面对齐，用户裁断 A 案）
- 子模块壳此前无 build:deploy（主仓 msrtc.sh 独有）——用户在子模块目录工作撞 invalid choice。加薄组合（build <t> && deploy <t> --prefix <out>/<t>；--prefix 显式覆盖/--release 透传；OUT_ROOT 缺省 $ROOT/out——子模块壳无主仓注入职责）。
- 实测：build:deploy bindings 全链通（部署到子模块 out/bindings 四目录）；host --prefix /tmp 组合通（deploy 阶段 oxmgr PATH 警告=pixi-run 内环境局限，产物完整；生产走主仓壳 ③c oxmgr 注入）。

### 2026-09-29 续9: bindings 构建产物迁 staging（PIT-210，源码树卫生清偿）
- `_cmd_build_bindings` 引入 target/bindings-staging/：.node 与 python wheel 构建树（staging 镜像层，源映射=bindings/python/mediaservo 包根）全落 staging；装配读 staging+真源码（package.json/index.mjs）。旧源码树产物（.node/build/_libs/egg-info）已清。三面验收：git 零 diff / staging 有物 / out 交付完整。


## Sanitizer 工具链（2026-10-10）
- TPHMI san 构建收编 CMake 原生：`cmake -DTP_SANITIZER=<mode>`（cmake/TPSanitizer.cmake；9+1 模式/try_run lsan 预检/.san_env.sh 生成/san_reports 报告文件化）；build_san.sh 瘦身 launcher（目录位置参数自动判别/模式切换防护/env 校验）。
- QExt 新增 `QEXT_SKIP_QMLPLUGINDUMP`（san 构建必 ON——qmlplugindump dlopen 插桩 .so 静态 TLS 崩，PIT-219）。
- QOE on_qoe 三层泄漏修复（PIT-220）：Rust JoinHandle → C ABI qoe_task abort → C++ qoe_ctx_ 生命周期。
- lsan.supp 沉淀第三方良性（libva/FFmpeg/Qt/glib ~97KB）——报告只剩 TPHMI 自有代码。
- 均未提交（C1）：TPHMI 5 文件 + QExt 1 文件 + MediaServo consumer.rs/client.hpp/lsan.supp。
## 2026-10-12: qoe-callback-join-race（PIT-221）
- crash_d036（SIGSEGV@0x1）修复落地：bindings/c close/on_qoe 替换两路径 abort+join（join_qoe_task + try_current 守卫 + 锁外 join）；client.hpp 死代码清理+契约注释；client.h/consumer.rs doc 同步。
- 顺手清：mediaservo-common SfuConfig/WebConfig 手写 Default 加 allow(derivable_impls)（勿改回 derive——项目决策+钉死测试）；mediaservo-client consumer.rs collapsible_if；qoe_cb 补 allow(non_camel_case_types)。
- 验证：46/46 + clippy 0 + deploy bindings 11:20 + TPHMI 真流 3/3（QOE_Fps=30）+ lusan qoe 零泄漏。
- 全部未提交（C1）——MediaServo 5 文件（consumer.rs×2/config.rs/common consumer.rs/client.h/client.hpp）+ TPHMI CMakeLists（方案 B pixi 前置撤除）待授权。

## 2026-10-12(2): flaky 初连三层修复（PIT-222）
- 根因: libwebrtc C++ 首调 >15s 占死 2-worker runtime → ws 心跳饿死自断（双端日志毫秒对齐实证×3）。
- 修复: ① webrtc_sys spawn_blocking 包 create_peer_connection ② client-c runtime() 后台预热 create_pc ③ tst break >=3。
- 验证: 12 轮连锤 0 失败（基线 10-50%）。server 侧 debug 日志已用 oxfile env 注入（reload→delete+import 才生效——oxmgr reload 不重读 [apps.logs]，stdout 转发 bug 另案）。

### 2026-10-14: english-only-migration — all artifacts converted to English (C49)
- Scope: 509→0 files-with-CJK across 678 tracked artifacts (crates/bindings/www/scripts/docs incl. plans+archive/CHANGELOG/skills/rules/configs/ci). Guard = `scripts/check-english-only.sh` (line pragma `c49:trigger` exempts functional CJK trigger keywords — 51 audited lines). Exempt: .agents/memorys ledgers, git history.
- Method: 12 batch waves × parallel deep workers; worker attrition (rps/quota) resumed by guard-truth sweep, not self-reports (C37 re-verified: several "completed" reports were partial).
- Translation-introduced regressions (all found by gates, all fixed): ① doctor.rs string-continuation split (`"..."` + stray `\n`); ② deck lib.rs `[\`x\`]:` = rustdoc link-definition collision (→ `] —`); ③ startup.rs linger hint lost leading space (fullwidth-dash absorbed) breaking status-shape test; ④ link.h lost `/*` opener + dropped clause; ⑤ 223 files re-rustfmt (line-width shrink).
- Pre-existing debt caught: [sdk-client] client.hpp missing `#include <chrono>` — test-cxx broken since 2026-10-09 QOE merge, never gated locally (fixed; CHANGELOG entry).
- Gates: all-gates --full 15/15 PASS + mediasoup skip-by-design (PIT-192); www build + vitest 28/28; guard PASS 0 CJK.

### 2026-10-14: wire-compat-governance — C50 four-plane compatibility governance (G1+G3)
- C50 entered conventions (user-ratified; walkthrough R5-R8 A/A/C/A + team review 4 seats +
  post-team R9-R12 A/A/B/A). Plan = main-repo docs/plans/wire-compat-governance/PLAN.md.
- G1: manifest.json + {target}-version.txt carry signaling tuple {signaling_protocol_version,
  signaling_min_supported} derived from protocol.rs constants (D-H14 closure); soname shelved
  (zero source in packaging chain, verified). G3: scripts/gate-wire-changelog.sh pairs
  protocol.rs code-projection diffs with a CHANGELOG [protocol] entry; baseline @{u}-derived
  (repo tracks origin/main); wired into all-gates quick section.
- Team-review fixes worth remembering: origin/master literal = bad revision (sub is main);
  i18n serde-attr line touched = raw-line judge false-red (projection diff required);
  published CHANGES.md frozen (announcements can only ride the NEXT release); lane keyed on
  release EVENT not package count (1 tag/5 weeks cadence); unpushed-segment audit premise
  died — segment is empty, gate proof = fixture matrix only.
- Delivered same day: B0 15656cd (conventions + CHANGELOG [protocol]) / B1 3b43797 (G1) /
  B2 64e294f (G3). all-gates quick 10/10 PASS with the new gate present; fixture matrix
  verified the pairing predicate live (wire+entry-outside=RED, legit pairing=GREEN,
  i18n comment-only=GREEN). Plan = main repo docs/plans/_archive/wire-compat-governance/.
- D292 entered decisions (governance codification ledger, this commit).

### 2026-10-14: grid-fix — play grid stuck at one column (english-only migration leaked a CSS comment wound)
- Symptom & root cause: Columns buttons changed state with zero visual effect, grid pinned to
  one column. `.video-grid` computed display=block, the rule absent from the CSSOM while the
  deployed CSS text still contained it — Dashboard.css lost the opening `/*` of a two-line
  comment during the i18n conversion (stray `*/` left), and the browser parser ate the
  following rule block as junk (PIT-224).
- Fix: comment pairing repaired + whole-site CSS balance sweep clean + `build web` redeploy.
  Live new bundle index-CTar32JR.css: display=grid, tile pixel widths follow the buttons
  (1672/832/552/412), zero console errors.
- Audit lesson (the pit inside the pit): two earlier Playwright passes declared the feature
  healthy because the assertion read the gridTemplateColumns computed STRING — reported even
  on a block container = false green. Layout assertions must read resolved pixel geometry.
  Asset-wording rounds now require a visual smoke pass (this section is the retro ticket).

### 2026-10-14: k3-v2-monit-ps-fix — proxy dir gate deadbolt cleared, both sides aligned (PIT-225)
- User hit `./msrtc-host monit` on the deployed instance: the K3 v1 gate fired on EVERY form
  (dir passed or not) — tail args were collected only for `logs`, monit/ps parts stayed empty
  = unsatisfiable gate; plus double `cmd.args(fixed)` (`oxmgr ui ui`) and `logs` treating the
  proc name as dir. Server twin claim in the comment ("both sides tightened") was never true
  (proxy ignored args, kept `.server` guessing).
- K3 v2 (this fix, user-ruled scope: both sides aligned + no-arg defaults to the instance
  beside the binary): unified tail collection; dir = last pathlike positional (`.`, `..`,
  contains `/`, or real dir) else STRICT smart default (cwd instance / beside-binary — the
  legacy `.host`/`.server` fallback is sealed for proxies, PIT-224 spawn surface stays shut);
  unprovable → exit 2 with hint. Pure functions `split_dir_arg`/`proxy_smart_dir` table-pinned
  (5 host + 3 server tests). `host.rs` + `lifecycle/mod.rs` twins, fmt clean.
- Evidence: server proxy tests 3/3 (stub bin posture); host `check --all-targets` + clippy
  green (host TEST-bin LINKING is environment-flaky on this Jetson — see env ledger below,
  baseline-proven with changes stashed); live matrix on target/debug/mediaservo-host:
  `ps out/host` lists ✓ bare `ps` inside instance ✓ bare `ps` in random dir rc=2 clean ✓
  `logs msrtc-agent --lines 2 out/host` proc passthrough ✓.
- ENV LEDGER (unresolved, NOT this knife): host bin link via conda chain intermittently dies
  with `libgobject-2.0.so.0: DSO missing from command line` (test harnesses + some fingerprints;
  regular dev-tree and deploy-era links succeeded — same tree, different invocations; hermetic
  env -i also failed for host-streamer). Attribution: stash@HEAD baseline reproduced the same
  failure on untouched bins. Register under PIT-199 family (conda/system toolchain mixing);
  main-project/CI boxes run these test binaries normally. When it bites a host test run, use
  the deployed `out/host/bin/msrtc-host` for live checks and report the gap honestly.

### 2026-10-15: doc25 second-round team analysis (abi-doc25-v2) — 2 CRITICAL / 5 HIGH / 10 MED, rulings #9-#11, tasks T10-T15
- Four seats (build-reality/abi-strategy/consumer-ops/governance, all disk-verified via pixi
  binutils — host has none; caught-and-corrected an all-zeros false-clean first pass) + lead.
  Verdict: direction & layering sound (manylinux/NDK aligned, 9/9 anchors disk-CONFIRMED); the
  designed gate is BLIND to the incident class it exists for.
- C1: deck.so/field.so ship a dynamic conda-FFmpeg closure + absolute build-machine DT_RPATH
  (focal has no libavcodec.so.63 → load dies; three gate bullets all green). Ruling #10:
  carry-in-package + $ORIGIN rewrite at staging (T11) + bullet-4 closure scan, link.so joins
  scope (T12). C2: english-guard locale false-green (PIT-226) blessed doc25 itself (live C51
  violation) → ruling #9 convert-to-English (T15), #11 LC_ALL + all-gates duty (T10, sequenced
  after T15 so first duty run is green).
- Fleet-scope corrections: §9 "20.04+" overclaims (g++-11 APP itself needs 3.4.29 > pristine
  focal 3.4.28 — SDK fix doesn't absolve app/layer6, T8 probe decides); T7 on the hand-upgraded
  dev box can false-green → authoritative acceptance = pristine focal container checklist.
- Text ledgers fixed: T2=HARD prereq of T1 (329 shared cxxbridge exports ODR); sysroot is the
  real glibc-ceiling source (pin it, T4 partly redundant); version-script per-so (bare
  mediaservo_last_error); webrtc-sys 0 catch_unwind on 52 seams (debt noted); C43③ bump list
  gains pixi.lock/FFmpeg-soname rows; delivery matrix single-sourced (T13).
- D293 entered decisions; writeback = doc25 §11 (commit ef52960, English per C51 — the file's
  body conversion itself is T15, tracked). Execution gate NOT opened (T1-T15 pool).

### 2026-10-15: abi-doc25-v3 — round-3 audit + eight user rulings (#12-#19) applied to doc25
- Round 3 (2 seats on this Jetson box: claims-verifier + carryover-auditor, both disk-first) audited
  round-2 §11 itself. Outcome: §11 severity claims stood but three of its evidence statements were
  corrected on disk — "absolute conda DT_RPATH" REFUTED (extant aarch64 artifacts carry zero
  RPATH/RUNPATH; load-death comes from missing NEEDED regardless), "all three bullets pass green
  today" FALSE (bullet1 measured RED on field.so = 106 UND; bullet3 RED via link's
  __internal_default_logger), "宿主无 binutils" is round-2 analysis-box-only (Jetson msrtv302 runs
  objdump/readelf/nm bare). Two fabricated quotations removed (§7 "部署包必须携带"; link.h §6.6
  "never bundle") — git history never rewritten, errata recorded in §11.4; ef52960 commit-message
  overclaim ("§5 corrected") — this batch applies the real §5 correction.
- Eight adjudications walked one-by-one (user-ruled): #12=B (T2→T1 order kept mechanism-first,
  329-count annotated PENDING-RECHECK; §5 dep line + mermaid edge fixed), #13=A (C1 severity kept,
  false halves corrected; T12 bullet-4 rewritten as resolvability predicate — fail-closed, no
  vacuous pass on RPATH-less artifacts), #14=A (guard un-swallow clause: checker faults must exit
  distinguishably, never PASS), #15=A (fabricated quotes → real anchors or honest new-reasoning),
  #16=A (pre-package ABI scan extended to delivered executables out/*/bin — same closure/ceiling
  checks, one shared script; closes the §9 "conda never in bare-metal NEEDED" discipline with an
  enforcer), #17=A (T4 PAUSED not deleted, reopen conditions written), #18=A (measurements must
  register machine+env — §11 head rewritten), #19=A (T8 primary prescription = consumer app-side
  -static-libstdc++ one flag, precedents node/deck-c/NDK; $ORIGIN bundle demoted to fallback with
  provenance red line: target-OS builds only, never conda; probe stays).
- Doc25 now carries 19 rulings + rev3 markers; ledger §9 synced (T4 paused, T5 blocked until
  T12/T10, T8 prescribed). Remaining: T15 (full English conversion — doc still 127 CJK lines,
  guard NOT yet wired, wiring sequenced after conversion), T10-T14 execution untouched (code face).
- Environment fact recorded: conda FFmpeg on this box = 9.0.0 (avcodec soname .63 — matches doc;
  my earlier .61 guess was wrong, retraction logged in session).

### 2026-10-16 (vehicle box): host-ops-hardening round opened — k0 landed (e53d0a9)
- Vehicle-field analysis (main repo `docs/plans/host-ops-hardening/`, PLAN + annex) produced 16 user adjudications (N1-N6, R7-R16): vendor file-watch RETIRED, unified config core A‴ (validate gate → pre-render → reverse-order teardown → C25 clear → teardown-verification gate that REFUSES start on residue → fresh ordered load → reconcile ledger; flock; four bells = push-immediate / agent-owned file-watch 5s / boot-reconcile / manual CLI; restart=force form; agent rebuilds Flow/Topology monitors on ledger change = k11, double-seat BLOCKER; version = external content-hash ledger, absent echo = legacy = gray lamps; recorder folded into tri-state `record.enabled`).
- 4-seat team audit (3 BLOCKER / 12 MAJOR, all adopted into v2) + Momus final gate **[OKAY]** → v3 pins (W1 stop-bleed timing, gate predicate dual-topology, prepare/commit double-bounce kill, ack = heartbeat echo reality, brand-needle hotfix).
- **k0 shipped here** (e53d0a9, unpushed): stop self-proof brand-aware names + fixtures; PIT-228 filed. CHANGELOG [host] same commit.
- Pending: W1 (stop experiment / legacy /etc unit sweep needs root / daemon re-home + log env), T1″ execution order, push order. Vehicle box env ledger still governs (libtest link flake — tests run elsewhere).

### 2026-10-16: T1″ unified config core landed (7 batches, vehicle-box execution)
- Chain: 6463ddf (T1b1: recorder roster tri-state, k10 stop ground-truth, SHM drift sentinel, startup journal audit) -> 9b36063 (T1b2: config_core spine — ledger run/config-state.json, flock, in-lock fingerprint re-read, validate+D274+hmac+C40-token gate on in-memory render, staging lifecycle, live-registry reverse teardown, C25 clear, dual-topology verification gate, prepare/commit pending_apply, reconcile ghost-free) -> f131bcc (T1b3: three bells push/file-watch/boot + pending fast path, ledger-epoch monitor re-attach = k11) -> 06751c7 (T1b4: CLI verbs + startup wake through core, server wake registry-guard [C21: no host dep, fail-open], CHANGELOG maintenance-window ⚠) -> 9de5614 (T1b5: conflict flags at commit + record_push, status/doctor config block via pure config_status_lines) -> 6d97f7f (T1b6 protocol: StatusReport config echo quartet Option-shaped [absent=legacy=gray, PC-2], ConfigPush optional actor [server admin identity plumbed], L1 vectors config-echo present/absent — cargo test -p mediaservo-common GREEN on box: 113+1+1) -> e5d7950 (T1b7 CORRECTNESS close: vendor oxmgr watch render RETIRED — dual-watch contention (ungated daemon restart vs gated agent bell) caught at review; cwd kept, pin flipped oxfile_sets_cwd_without_vendor_watch, e2e reworded to bell/core semantics).
- Honesty ledger: host lib-tests authored+compiled, NOT executed on this box (conda-gobject link flake, baseline-proven) — first execution on link-healthy machine before W2 sign-off. Vehicle behavior verification = W2 live-fire drill (design in main repo docs/plans/host-ops-hardening/PLAN.md §6.1).
- Live cluster on this box untouched across all batches (compile-only discipline).
- 10-16 test-debt cleared ON-VEHICLE: `cargo test -p mediaservo-host --lib` = **123 passed / 0 failed** (first real execution; prior "authored-compiled not run" ledger closed). Two-stage root cause: (1) LINK — libtest artifacts pull libwebrtc.a portal objects wholesale; `-Wl,--as-needed` drops glib/gobject (undefined refs inside static archive don't count as needed) and conda gio resolves via ffmpeg DT_RUNPATH with `././` self-refs => "DSO missing". Fix = gated build.rs (aarch64 + system glib-dev present) emitting `--no-as-needed -L/usr/lib/aarch64-linux-gnu -lglib -lgobject -lgio --as-needed`; bins relink clean (2m34s), gain three L4T-always-present DT_NEEDED. (2) RUNTIME — dev-profile binary needs `LD_LIBRARY_PATH=$CONDA_PREFIX/lib` for conda FFmpeg .63 sonames (recorder crash-loop same symptom, now explained). x86/CI path structurally untouched by the gate.

### 2026-10-19: k12 — single-source daemon identity + parasite-spawn prohibition (compile+test only, live cluster untouched)
- Unit renderer now emits its [Service] Environment= block from the SAME source as the CLI (render_unit_text -> startup_daemon_env -> translate::oxmgr_env; all four OXMGR_* keys incl. OXMGR_DATA_DIR; ports hash the canonicalized <abs>/run/oxmgr home — the F19 dir-vs-home split-brain is closed at the root; LOG_*/ExecStart/Restart shapes byte-preserved). Parasite guard wired at run_oxmgr_in + start/apply/restart/status/monit/ps/logs: TCP probe on the derived DAEMON_ADDR (~300ms); dead addr + a same-home oxmgr claimant (environ OXMGR_HOME/OXMGR_DATA_DIR dual-key exact match, /proc scan) => hard refuse with pid/exe/ports diagnostic — vendor auto-spawn onto an occupied home can no longer happen; free-home first-start behavior unchanged.
- Pins: unit_env_equals_cli_env (parsed Environment= block == CLI env key-for-key), daemon_identity_stable_across_path_forms (trailing-slash vs canonical => identical pairs), daemon_spawn_action_table (4-case). Gates on box: check --all-targets RC=0, lib 123/0 + bins 28/0 (test RC=0, LD_LIBRARY_PATH form), clippy zero NEW warnings (pre-existing 3x s1 clone debt untouched), rustfmt --edition 2024 single-file only.
- Side fix (in-scope hygiene): conflict.rs live-fixture tests were racing spawn->/proc visibility (4/15 red on clean HEAD, pre-existing) — poll-before-assert + unique exec-mapped fixture names (ETXTBSY defense); post-fix 25/25 lib runs green.
- k13 (F20) landed on top of k12: pure noop_verdict + dead_apps (fixture-tested) + noop_liveness IO shell wired at BOTH NoOp branches (execute step1 + startup_reconcile_with gate) — all four bells now refuse to no-op over a half-dead roster and execute liveness recovery (warn names N-of-M dead). All-running path stays silent NoOp (one read-only oxmgr list added, mandated by the contract). Gates: lib 125/0 + config_core 32/0 (2 new pins) + bins 28/0 EXECUTED on box; clippy = pre-existing debt only (3 clone + 3 variant-size + webrtc div_ceil), zero new.

### 2026-10-19: k14/k15 — linger self-enable + nested-path guard (compile+tests on box, no live actions)
- k14 (T1-k14): `startup on` runs `loginctl enable-linger $USER` itself (USER/LOGNAME env; polkit no-sudo path), pure seam `linger_action(exit_ok, stderr) -> LingerOutcome` with 5-row table; failure falls back to the legacy guidance line (reason included) and never changes the verb exit code; non-Linux keeps the guidance text.
- k15a: `parse_dir` guards explicit relative args that re-state the cwd tail (cwd=/x/out/host + `stop out/host` incident): pure `resolve_dir_guard` (UseArg / UseCwdNested(nested)) + 5-case table; warns naming cwd and the would-be nested path, then uses the cwd. Absolute args and "." pass untouched.
- k15b: USAGE apply one-liner switched to T1″ semantics (config core; teardown-restart on change; NoOp = fingerprint match AND all apps running). All other help lines byte-stable.
- Gates EXECUTED on this box: check --all-targets RC=0; bins 30/0 (28 prior + 2 new); lib 125/0; clippy zero NEW (only the 3 pre-existing s1_decide_v2 clone warnings, stash-compared); rustfmt single file; no live loginctl/daemon/deploy actions — linger and guard behaviors to be orchestrator-verified live afterwards.
- k16 (upstream letter) landed: docs/reference/oxmgr-upstream-feedback.md — five items (service install parameterization, startup print-only, daemon liveness truth + no-spawn-on-occupied-home, SIGTERM child reaping, minor list/version identity) with our workaround cross-refs (k12/k14); registered in reference/README.md root table. Pure documentation, no code. Revisit at oxmgr version bump (D281 pin).
- host-yaml-comment-revamp landed (main-repo round): template 112->70 lines, comment 71%->54%, longest 87c, flat enum quick-refs; rendered key-set == original (init smoke + yaml.safe_load assert); bundled/translate pins green on box. Live out/host/etc/host.yaml untouched (next deploy cycle picks it up).
- room-default overhaul (C-ruling, same round as yaml revamp): init bakes hostname as active signaling.room (visible/editable, rename-safe); runtime fallback chain manual > hostname > "vehicle" (signaling_room); audio room derives audio-<room> unchanged. Two legacy pins re-judged to the new contract (unset now emits derived room); sanitizer + precedence pins added. Live smoke: init on msrtv302 renders room: "msrtv302" clean. Lesson: incremental build did NOT pick up include_str! template change — touch the bin + rebuild before asserting rendered output (PIT-189 family).
- package platform/arch suffix (user ruling A, 2026-10-19): package_root now `<brand>-<target>-<ver>-<os>-<arch>` (sys.platform + machine mapped x86_64->amd64/aarch64->arm64, Go short form); top-level dir matches; e2e-package assertions updated (glob-arch). Live proof: msrtc-host-0.1.1-linux-arm64.tar.gz. Old un-suffixed tars on disk are legacy, not regenerated.
- v0.1.2 cut (2026-10-19): workspace+4 delivery crates+bindings pyproject/__init__/package.json all 0.1.2; CHANGELOG Unreleased -> v0.1.2 section with D295 room-default ⚠ upgrade note added; parity gate ok (0.1.2); tags v0.1.2 sub+parent; packages regenerated suffixed (linux-arm64).
- template real-vehicle revamp (amended into v0.1.2): defaults.sources full typical block; sources entries minimal (inheritance shown); generator color-bar fallback stream ships by default (no-camera fresh installs publish immediately). metrics 74 lines/85 chars; init smoke renders+parses; bundled validate pin green.
- pre-release revert (D295 amend): init-time hostname BAKE removed — the packaging machine's hostname leaked into distributed packages (cross-machine room contamination, found in the release tar). Release package etc/host.yaml now ships signaling FULLY COMMENTED; fleet-safe default lives purely in the runtime chain (manual > hostname > vehicle). CHANGELOG room entry rewritten (with the revert rationale). Lesson: any config-time identity injection must ask "does this tree get redistributed?".

### 2026-10-19: k17 package 无副作用化（实车事故根治，PIT-235）
- 起因如实账：本会话模板轮 package host 连坐停了生产簇（品牌 glob 杀 unit + 解包树孵 daemon 18187 + live signaling 迁移缺 server_url/psk 三重叠加）；k13 活体首战（2 of 8 dead → EXECUTE 复苏）+ signaling 三要素恢复（room 钉 x1=D295 升级注活例）→ 8/8、remote true。
- 根治四件（mediaservo_cli.py）：allow_stop 参数 / unit 前缀精确匹配（resolve 形）/ dist 树 daemon 收割 / package 传 False。活体验证：在线簇跑 package 全指标原封。

### 2026-10-19: k19/k20 开机自启加固（device-day 首弹；PIT-236/237 全文见 pitfalls）
- 用户真重启实测：生产实例 unit/daemon 开机全起但车队 0 = 冷启假时钟窗口（unit 16:12:19 起，NTP 16:13:32 到）vendor 清盘名册（state.json 30B；同文件温重启对照 8/8 复活=冷热定谳）。k19=ExecStartPost 幂等 apply 钩（NTP 门 ≤~120s、恒 exit 0、TimeoutStartSec=240）host+server 双模板；k20=ConditionPathExists 移树/删树 clean skip（systemd-run 探针实证）。server 侧钩属已渲未活验（Jetson bin 域=CI/stub 背书）；物理断电终验=device-day 待办。
- 更正行（k17 段）："零残树"系误读——out/packages 下解包树为 tar 被解出的残留（含验收窗口自身），非 package 代码产物（tar.add 只读装配+finally rmtree；后续 package 跑 mtime 不变实锤）；k17 四件本体有效。
- 插曲 PIT-237：裸 cargo build+cp=无品牌件→unit 名分裂 legacy oxmgr-host-*（build:deploy 正法收口）。

### 2026-10-19: startup-status-attribution delivered (host+server inventory face)
- Tags [own]/[other]/[stale]/[?] + `path:` line (ExecStart fallback marked) + own-first sort + legend; own anchors = exe-tree/cwd ancestor walk via etc/host.yaml (server: etc/server.yaml). `startup status <dir>` gains path line only (F5). Four-shape S2 tests extended both sides + attribution matrix tests (fixture-split correction: dev-exe scenario needs its own tempdir -- etc/host.yaml under a shared root makes the walk find it by design).
- Live on the vehicle box: V1 own shape (run inside tree) / V3 synthetic stale unit (tag+derived-path+cleanup hint rendered; probe self-cleaned) / V4 path-no-tag. V2 live n/a (brand isolation hides msrtc units from an unbranded dev binary) -- pinned by table test instead. V5 live server unit = deploy-window item (aarch64 server bin domain ledger); server stub bins 93/0 EXECUTED here (prior E0425 debt no longer biting).
- Gates: host bin 33/0, server stub bins 93/0, fmt clean, clippy surface zero (remaining warnings pre-existing), change-scoped per 10-14 precedent.

### 2026-10-19: k21 startup-on non-blocking (field hang report)
- User ran `startup on` inside a re-unpacked release tree: looked frozen for minutes. Reality: no deadlock -- `enable --now` waits synchronously for the unit's start job, and k19's post-start apply hook takes ~2 min to cold-reconcile a full fleet; zero feedback on the CLI = perceived hang. Side effect of the same run: C32 same-domain takeover stopped the production out-host fleet (packages agent took 17980; interactive gate, user-confirmed path).
- k21 (host+server mirror): enable + `start --no-block`; probe gains ProbeSample::Activating + ProbeVerdict::OkWake (activating at window end = success-with-note; FailFast/Timeout unchanged); the CLI-side wake reconcile skips when the hook owns the round. Also fixed doubled `(no port intersection)` in the coexistence notice.
- Live proof on a throwaway /tmp instance: startup on returned in 6.2s with the background note; `startup status` rendered the attribution face live (own=activating demo / other=user's packages rig / path lines for both). Demo unit+daemon+tree fully self-cleaned; user's rig untouched (active, fleet intact).
- Gates: host bin 33/0, server stub bins 93/0, fmt clean, clippy surface zero.

### 2026-10-19: startup-pure-registration delivered (D296; host+server both sides)
- `startup on` = register only (write+enable+linger+guidance with current_exe path; returns <1s, zero ignition). `startup off` = un-register only (disable WITHOUT --now + rm; running processes survive by design). Conflict gate: tty arm un-enrolls PEER REGISTRATION (never stops peer processes — the 18:03 incident pattern closed); non-tty warns and registers (Abort arm retired). Probe machinery (S3/k21 OkWake) deleted both sides; unit template untouched (k19 boot hook intact).
- Live: throwaway tree quadruple pass (748ms register / true-intersection warn+register rc=0 / off purity (processes stay) / stop owns cleanup) + production out-host re-registered pure + rig restored to 8/8 via its own apply after test-window audio casualty (honest ledger). Fixture lesson: systemd-environment hooks require the DEPLOYED binary (target/debug raw copy lacks lib resolution) — first sp3 run was an invalid fixture, re-verified via deployed path.
- Gates: host bin 31/0, server stub bins 91/0, fmt clean, clippy surface zero; CHANGELOG Unreleased rewritten to final shape (⚠ for `on`-starts scripts).
- OPEN (filed, pre-existing): registration gate cannot see DEFAULTED ports (commented local_port) — two instances sharing implicit 17980 register "cleanly" and clash only at boot. Separate knife candidate.

### 2026-10-20 续10: server.yaml 模板全面补全（注释帮助面 + 格式规整，用户指认"注释不全面/格式不规整/单行太长"）
- config/server.docker.yaml 重写（44→99 行）：全字段分区注释（listen/security/limits/api-keys/dev-exemptions/SFU/web/TLS 八节，banner 头+优先级规则 env>yaml>default）；每键带缺省值/语义/安全注意（jwt vs admin_jwt 双 secret 语义、PSK 用法、0.0.0.0+announced REQUIRED 关系）；≤90 列零超长（旧 10 行>100 最长 135）。
- 验收：pyyaml 合法 · staging 转换（L329 replace）对新模板空转无害（相对路径已是终态）· staging 产物相对路径解析正确 · common 114/114（模板不改 config 解析面）。

### 2026-10-23: SR6 P3 half-A — four build-gate checkers now Rust (tools/mediaservo-gates)
- N4 ruling A' landing: new workspace member `tools/mediaservo-gates` (lib+bin, xtask shape, version.workspace inherited, deps serde_yaml/serde_json lock-present, dev tempfile) carries gate-{changelog,lanes,openapi,parity}.py verdict rules verbatim; the four python files deleted, all-gates.sh builds the binary once and calls `target/debug/mediaservo-gates <sub>`, ci.yml mirror steps switched to `cargo run` of the same face (C46 single semantic source; two drifted inline copies folded — changelog L-numbering, openapi responses-walk that never executed).
- Diff-judge per checker: live repo + planted red both faces, rc and flagged list identical (lanes byte-identical incl. python repr single quotes pinned; parity red judged by a live temporary __init__.py drift, restored immediately). 23 unit tests total; lanes `--self-test` detector-proof contract preserved as CLI face + fixtures.
- FINDING (inherited, pinned not fixed — verdict parity): changelog gate needle `## Unreleased\n` never matches the current `## [Unreleased]` heading -> the F11 marker gate AND gate-wire-changelog.sh's Unreleased pairing scan (same pattern) pass/fail blind since the heading changed (b9e82c8 era). Needs a ruling: either the gate matches both shapes or the CHANGELOG heading reverts; until then the Rust port keeps python semantics exactly.
- Gates: mediaservo-gates clippy -D --all-targets 0, tests 23/0, workspace check/clippy green (new member included); gate-wire-changelog.sh untouched (own inline G3 python, no prey reference). Remaining P3 half-B (weaknet goldens: scenario_judge_contract.py, parent weaknet.d emit/judge) and gate-py-retirement census 8->4 = closure stroke.

### 2026-10-23: SR6 batch-beta-1 — last ops verbs retired from cli.py (deploy host/server, config, e2e/test)
- Four faces, four commits (`9c80234` deploy host, `952e22b` deploy server, `7436fec` config, `ec1781a` e2e+test) + this ledger stroke. cli.py 1361 -> 971 LOC. The driver doctrine held everywhere: bash orchestrates (guards/brand/stop-first-via-instance-binary/cmake app-tree route/oxmgr vendor/managed-binary init/env.sh), stateful oxfile merge stays in init [bF3], layout stays in MediaServoAppTree.cmake. `config validate` landed as `mediaservo-gates config-validate` (serde_yaml, 3 unit tests) per the N4 checker pattern — no pyyaml in bash, no verb split across owners, no product-binary CLI pollution (the dev-template check is not a vehicle surface).
- e2e ledger: the python `e2e` face has crashed with NameError since c9d4acb (2026-08-27 residual) — the bash arm restores the suite table from the last living shape (`host` -> renamed e2e-deploy-host.sh); live suite firing stayed forbidden during judging (PIT-192/C54), command shapes judged via the DRY hook + argparse-identical negative messages.
- Judges: fresh+redeploy throwaway matrices per deploy leg (rc0, stdout line-sets identical modulo cmake timing/capture-channel artifacts, tree names identical, md5 parity except per-run PSK/JWT/identity credentials and path-normalized baked absolutes); inplace shape key-line parity; config show byte-parity after the trailing-newline fix; parent routes verified (double pixi banner = pre-existing bash-route artifact).
- Kept for batch-beta-2: build/package verbs + example runners (_cmd_build/run/test example, _system_shell_env, _example_names) + pip/wheel mechanics + _cmake_app_install (build legs still call it; its _pids_using/_kill_using twins stay for it) + _resolve_oxmgr_or_die/_strip_so/_derive_brand_server/_exe_name/_symlink_force/_out_root/_platform_tag/_git_out/_cpack_*/_ensure_admin_dist/_build_stage_weaknet. gate-py-retirement census unchanged at RETIRE=4 (P3-era remainder; beta-1 prey were inside cli.py, the count is per-file).
- Stale debts honestly left (separate windows): e2e-brand.sh section 3 keeps its pre-existing rc2 `--brand cp` staleness (call-site rerouted, behavior preserved); e2e-deploy-host.sh asserts retired host.toml layout (pre-existing); CHANGELOG Unreleased has a duplicated batch-alpha bullet + triple `### Changed` heading (pre-existing, untouched by this batch).

### 2026-10-23: SR6 batch-beta-2 — the python CLI died (mediaservo_cli.py deleted)
- Five faces, four sub commits (`069f2e9` build family + `_msvc_app_install` staging param + composite rewiring, `ef73b88` example surface, `ac31c8d` bindings+wheel + e2e prereq retargets, `2f67822` package driver + `git rm` -308 LOC) + parent routing (`d90e280` build route + the latent ④b cd fix, `b0f5313` python forwarding gone). cli.py 971 -> 0: build/package/example surfaces and the -h face all live in mediaservo.sh now. Dead twin sweep rode the faces (COMPOSE_BASE, HOST_BINS, the three wire-version getters — cmake owns those sources since P1/N2).
- Doctrine held: bash invokes cargo/cmake/cpack/pip/pnpm (invocations allowed, python FILES were the target), zero hand-laid artifacts (SR7/SR4); wheel tag-restamp = the single interpreter-inline exception (no uv/wheel-cli face measured on the box) — H3 class, commented at the call site; C43(8) guard + PIT-224 staging reaper ported as ~10 bash lines each.
- Judges: server/bindings trees byte-identical vs python-route before-captures (drift = the documented 8 pip per-run artifacts); run example dummy output byte-identical; package x5 matrix — tar name sets identical, md5 drift confined to per-run credentials/baked absolutes/pip set; three host-bin drifts forensically cleared as session input churn (parent-route lld relink at ctime 20:33; pipeline proven byte-deterministic by strip replay + double run). all-gates quick PASS rc=0 per face; gate-py-retirement RETIRE 4->3 (weaknet trio only). Live cluster census 18 before/after every judge.
- Latent bug fixed on the way: parent ④b exec'd mediaservo.sh WITHOUT cd to MEDIASERVO_ROOT — every bash-arm relative file (compose yml, cmake preset path, scripts/*) was broken through the parent entry since batch-1 (python never showed it because ⑤ cd'd first). Surfaced by the build cargo resolution test.
- Remaining SR6: P3 half-B (weaknet.d emit/judge + scenario_judge_contract — needs the weaknet-capable golden capture session) + P4 --final wiring. Known-stale class extended: mediaservo.bat is now a pointer-rc2 for the whole verb surface (Windows-day owns it, batch-1 precedent).

### 2026-10-26: SR6 half-B + P4 closure — python retirement terminal (sub 67821a8+01d9215)
- measure subcommand = judge.py 1:1 port (window math/browser-row filter/zeroing predicate/nan cells/rc semantics); goldens x5 frozen BEFORE deletion (v4-live = byte-copy of the real 09-08 V4 run; 4 synthesized from real row schema, provenance in goldens/README.md); measure_goldens.rs 6/6 + lib unit tests green; live V4 pair through the face = stdout byte-identical + rc parity.
- Deletions: scenario_judge_contract.py (189L cross-language contract test), parent weaknet.d/{judge,emit}.py; src cites retargeted to @git ancestry (T10 form); SKILL.md:23 + weaknet-harness.md reroute to `msrtc-weaknet measure`.
- Worker session died mid-round (transport abort, 25m): left half-fmt residue + contract test staged-only — lead swept: rustfmt + commit + parent-side deletion + surfaces (chained commits, all-gates red caught it).
- P4: all-gates gains permanent "python retirement closure" gate (parent checker --final, $PWD-rooted path — first wiring used ../scripts which broke under pixi cwd, lead-fixed); gate-py-retirement: EXEMPT=44 / RETIRE=0 / --final RC=0. all-gates PASS RC=0 (13 gates).
- Terminal census: tracked build/ops py = 0. Exemptions stand: H1 SDK+pytest, H2 meson, H3 wheel tag-restamp inline leg, H4 skills, H5 agent toolchain (D289), H6 book toolchain (D290); evidence per C45.

### 2026-10-26: web npm handles drop the duplicated scope (D47 consumer bite, PolyOrch 0.7.2)
- Supplier D47 knob `PolyOrch_NODE_STRIP_SCOPES` (patch: 0.7.1 -> 0.7.2, gitlink is the lock so the `>= 0.7.0` floor literals stay put — same call as af2afe5 for 0.7.1) removes the scope word from sanitized handles: `@mediaservo/admin` + prefix `mediaservo-web` now yields `mediaservo-web-admin-build` instead of `mediaservo-web-mediaservo-admin-build`. The old form repeated the ownership prefix at zero information and read near-colliding against the crates lanes (`mediaservo-client`, `mediaservo-admin`) that share the sort namespace in server/all.
- Wiring is two knobs next to each other in MediaServoWeb.cmake; the old collision-avoidance comment is rewritten to name the strip instead of the double word. No file references the target names by literal (grep of www/ + tests/ = 0 hits), so the rename is graph-internal.
- Judges: preset-all Makefile census = exactly `mediaservo-web-build` / `mediaservo-web-admin-build` / `mediaservo-web-client-build` (+ the crates `mediaservo-webrtc-*` the same regex also matches); `--target help` census = zero lane targets outside the `mediaservo-` family, zero `mediaservo-web-mediaservo` leftovers; all-gates quick PASS RC=0 (12/12 — first pass hit the documented server-stub parallel-race flake, isolated rerun and the full second run both green). Cluster untouched; out/ untouched.

## 2026-10-26 -- ide-bootstrap C'' delivered (sub 5d678d1 + PolyOrch 483cc51, D48)
- Root CMakeLists gains ONE bootstrap call at the shared lane gate: any lane-bearing preset (bindings/crates/host/server/all) whose rust probe fails gets polyorch_bootstrap_hint BEFORE the lane FATAL; green paths silent (the trigger IS the wrong-toolchain detector).
- Lead verification: supplier suite 77/8/37 (8 = stash-proven env class); V1 live replay in a throwaway binaryDir (system cmake first-configure -> settings.json written with the ${workspaceFolder} literal + two-step guidance; cache delete + pixi cmake second-configure full green). Consumer surfaces: parent .gitignore negations dropped (settings stays local), both README IDE lines rewritten, settings.example.json retired. The generated settings.json (from the live replay) is kept as the user's working config.
- Worker session aborted at 22m (third this week) leaving supplier files untracked + consumer hook uncommitted -- lead swept: fixed PolyOrch_VSCODE_DIR plain-variable shadowing (probe-caught), repaired the hint test's T1b/V2 legs (scratch-inside-repo relative-path finding), bumped t-embed-sentinel with the version, committed all faces.

## 2026-10-26 -- D49 consumer + client-bin dead lane removed (sub this commit)
- PolyOrch D49 (dc80a3e): execution-truth PATH/LIBCLANG pinning -- IDE and CLI builds no longer depend on ambient PATH; proof = pure-desktop-PATH client-build Finished.
- MEDIASERVO_APP_BINS drops mediaservo-client: the crate is lib-only (cargo metadata; binary face moved to the cdylib SDK delivery in S6) -- the client-bin lane button was born-red, first clicked 10-26. Table note carries the metadata evidence; lanes gate reconciled 11==11.
- User-visible: IDE buttons (any lane) now build without pixi activation; client-bin button no longer exists (it could never have worked).

### 2026-10-28: K3 closed — container face 13/13 ALL-GATES PASS
- Final judge via compose (K0 shm 2gb topology): **pass=13 skip=1 fail=0, face=container, rc=0** — Q4=C acceptance #1 MET.
- The last 1 red (test --workspace lib) took four judge rounds, each a distinct root cause, all fixed:
  1. clippy>=1.99 double_must_use on async_trait (6-module allow, S4 constitution-drift)
  2. ffmpeg9 archive incomplete (libavdevice .so missing; then 80 dangling symlinks from cp -a — repaired in volume + archive re-packed with tar -h dereference)
  3. deck-c recorder test assumed /tmp/opencode exists (test now creates its own scratch)
  4. conflict.rs k0 fixture hardcoded /bin/sleep (usrmerge containers = /usr/bin; dual-probe)
- Infra landed en route: compose pins FFMPEG_DIR/PKG_CONFIG_PATH/LD_LIBRARY_PATH/LK_CUSTOM_WEBRTC + ffmpeg9-runtime external volume; gate() keeps workspace-visible fail evidence (container /tmp died with evidence twice).
- Host face regression guard: all-gates 13/13 PASS re-verified after every change.

### 2026-10-30: P1-8/P1-9/P1-10 provenance + guards + self-tests

- NOTICE + `docs/reference/visiaengine.md`（逐文件 adapt 台账；未移植项也登记）。
- Guards: numbering（hub high-water）/ skill-lint（22 技能）/ rule-ref（D296·PIT-237·C51，0 缺失）/ no-parent（memorys 视为历史豁免）/ batch-close memory（手动 task）。
- `all-gates` 新增 `agent single source` + `agent toolchain`；CONSTRAINTS 重生成。
- 自证：cli check/sync/drift 循环、路径无关性、`verify-cache --self-test`（父仓）。

### 2026-10-30: P2b weaknet / adjudication 下沉

- 两个技能移入子模块：`weaknet-testing` 英文化；`adjudication-walkthrough` 的 2 行功能中文带 `c49:trigger`。
- `scripts/weaknet.d/` 6 文件移入（profiles/scenarios/sampler）；sampler 的 Chromium 路径改为 env/Playwright 解析。
- 生成器：hub 的记忆摘要与技能注册表过滤 CJK（C49），AGENTS.md / SKILL.md 的 CJK 归零。
- 技能数 22→24。

### 2026-10-30: P3-2/P3-5 MCP 安装隔离 + 索引范围

- `mcp-serve` 改为每服独立前缀 `node_modules/.mcp/<name>`，npm cache 放工作区（只读 `$HOME` 的宿主也能首装）；修掉“装 playwright 会 prune codegraph”的互删。
- 删除 4 个未引用 `init-mcp-*.mjs`（浮动安装清零；代码/配置命中 = 0）。
- 新增 `codegraph.json` 排除 `target/ .pixi/ build/ out/`；二次 gate 0.94s 不再重装。

### 2026-10-30: P5-1..4 Book 站点（English-only）

- `book.toml` / `toc.toml`（25 章 + 6 组 + 5 条 exclude）；mermaid 11.17.2 vendor + 懒加载（5 篇 mermaid 文档）。
- `scripts/book/{book_common,book-build,book-check}.py`：VE 移植，输出 `build/book`；toc-coverage + CJK=0；无 graph/browser/i18n。
- pixi `[feature.book]`：mdbook 0.5.4 / markdownlint-cli 0.49.1，接入 default/test/ci；tasks `book-build` / `book-check` / `book-check-structure`。
- `all-gates` 新增 check-only `book structure`（无 SUMMARY 时 SKIP）；CONSTRAINTS 重生成。
- 验证：book-build 25 章 + 49 附录；book-check 绿；缺章 / CJK 两向变红；输出 `build/` 已忽略。

### 2026-10-30: 临时/缓存/日志卫生

- 删除根级 `.k3compose.log` / `.k3v5.log`；`.gitignore` 增 transient 块（根级 log/jsonl、tmp/bak/orig/rej/swp/pid/sock、pycache、coverage、env、IDE 本地文件）。
- `check_guards` 增 C10：tracked-ignored 非空即红；证据目录日志与 goldens JSONL 明确不忽略。

### 2026-10-30: VE 对标 8 项裁决

- 记忆双账本 + `child-refs` + C56-C59；9 个真缺口技能；serena + MCP 生命周期；Qoder 优先；夜间 all-gates；三文档门；入口六项下沉。
- 记录：D297 / C52；执行另开批次。

### 2026-10-30: B1 MCP closure

- serena 2.1.0 env（Python 3.13 + rust-analyzer）；wrapper 解析 `MEDIASERVO_AGENT_ROOT`；codegraph 1.6.0 / playwright 0.0.82。
- `mcp_cli.py` status/setup/sync/index；status 只读；3 服 gate 绿；进程组清理无孤儿。

### 2026-10-30: B2a skills

- +8 技能（32 total）：debugging、TDD、repo-triage、deprecation、docs/ADR、observability、code-review、shipping。
- 触发矩阵 `.agents/skills/TRIGGERS.md`；shipping 拆为子仓技能 + 父 overlay `release.md`；skill-lint/no-parent 绿；新技能 English-only。

### 2026-10-30: B2b lsp

- `lsp-code-analysis` 入册（33 skills）；serena 工具梯（find_symbol/implementations/referencing_symbols）+ codegraph/ripgrep fallback。
- 真实验证：`codegraph query "Plugin"` 命中 `crates/mediaservo-media/src/plugin.rs` 的 trait + PluginKind/PluginManager。

### 2026-10-30: C1 doc gates

- 英文门文件级白名单（25-abi 带理由）；`mediaservo.sh` 1 行 CJK 修掉；717 文件 PASS。
- 相对链接门 77 文件/0 死链；承诺门 3 文件/0 finding；三门自证 + 接入 all-gates（CONSTRAINTS 6/8/10）。

### 2026-10-30: C3 shell entry

- `scripts/agents/shell_entry.sh` 承接 agents/ci/mcp/verify/doctor/clean；父仓经 SHELL_ROOT/SHELL_ENTRY/SHELL_SUBMODULE env 调用，零父仓字面量。
- 父仓 `msrtc.sh` 303 行（<320）；E1-E7/ci/verify/doctor/agents/mcp 绿；`ci --all-gates` 改为实际可跑的 `pixi bash scripts/all-gates.sh`。

### 2026-10-30: C4 qoder host

- generator `kind:qoder` 生成 `.qoder/rules/shell/` 三条 overlay（entry/docs/release），不复制 82 条子仓规则。
- Qoder 原生读 AGENTS.md + `.agents/skills`（33）；qoder target on；`agents check` 绿。

### 2026-10-30: CLI Batch 1

- `clean -h` 先于 `rm` 退出；`clean --dry-run` 只打印；`verify` 严格拒绝未知参数；`doctor` 保持 0。
- `ci --all-gates --full` 显式分派；`agents sync` 英文汇总；7 个单测 + gate-shell 回归。

### 2026-10-30: CLI Batch 2

- `init -h/--bad`、`pixi`/`-e` 无 task、`mcp` 多余参数均已收紧；gate-shell 增加 B2 回归。

### 2026-11-02: full-gate portability

- `all-gates` 改用 `TMPDIR` + `PIXI_BIN` + 解析 `ss`；`shell_entry` 提示全英文（C49）。
- 全量结果 27 pass / 1 skip（mediasoup live 9800）/ 1 fail（delivery smoke：`build bindings` 后 target/debug 库缺失，harness 顺序问题）。

### 2026-11-02: delivery smoke fix

- `build bindings` 在 cmake configure 后从 deps 恢复 dev-tree `.so`/SONAME（field/link/deck/client/node）；e2e-delivery 尊重 `TMPDIR`。
- 真实全量 28 pass / 1 skip / 0 fail；mediasoup 因 9800 live 正确 SKIP。

### 2026-11-05: examples-ide-unification (four bands on the PolyOrch faces)

- examples c/py bands CMake-ized + cxx F5 rows + rs run-face swap: all four
  bands expose IDE run buttons and F5 debug rows through PolyOrch 0.9.0
  (per-tree region slicing); the hand-written .vscode entries are deleted.
- presets: `all-examples` triple; the bridge cfgargs exports compile_commands;
  the `PolyOrch_VSCODE_DEBUG_ALL` knob is cache-level only (Crates' local
  set(ALL ON) was dead code for the include-time hook, recorded in the py
  band header).
- measured: dual-tree slices coexist (16 launch rows / 13 tasks labels all
  unique, rs F5 rows dedup to exactly one set); the default `all`-tree cache
  stays clean (r1-H1); py targets carry a `py-` band prefix (CMP0002 vs the
  rs registry's vehicle_push).
- PolyOrch 0.9.1: cmake clean spares the shared target/ artifacts (lane rules
  are stamp-only now); the 2026-11-05 IDE-Clean incident (top-level
  libmediaservo_*.so wiped, then PIT-189 configure FATAL) is closed by design.
- PolyOrch 0.9.2: the bootstrap settings deliver rust via the injection
  contract (configureSettings keys, written only when sibling binaries
  exist) and never prepend PATH -- consumer env constitutions (cxx band F25)
  stay green on IDE configures; a warm cache tree must be re-probed to pick
  the keys up (POLYORCH_RUST_FOUND is CACHE INTERNAL; D51).

## repo-audit

- 2026-11-12: B1b-1 port landed (donor VisiaEngine, adapt; ledger row added). ecosystem-scan tombstoned (inoperative, superseded; R2 deletion). Quick-run counter: 1.
- Quick smoke (post-port): agent-tools + agent single source green; scripts syntax OK (28 sh + 18 py); no case collisions in .agents/ docs/.
- Finding LOW (structure domain): AGENTS.md STRUCTURE tree omits bindings/ book/ cmake/ config/ deploy/ docker/ examples/ PolyOrch/ vs actual ls -- owner: next docs batch, not B1b-1.
- Full scan (external lanes 2B/2C) pending first real use; C49 pre-existing red carried (docs/reference/research/ptt dossier, commit 8cbe504, outside this batch).

## agent-subagent-layer R1

- 2026-11-12: R1 role layer delivered. 10 canonical roles in .agents/agents/ (read-only seats code-reviewer/evidence-critic; writable domains rust-core/ffi-abi/build-ci/web-frontend/e2e-weaknet/deploy-ops; read-only ui-ux; infra agent-infra), each with a unique acceptance; rendered to codebuddy/qoder/opencode (30 files). Interface team template at .agents/teams/interface.md.
- Gates: agent-lint (role schema) mounted in check_guards; C49 globs extended to agents/teams. agent-tools 43 unittests green; no-parent clean.
- Parent inherits these 10 as symlinks + 1 own (release-captain) = 11 visible per host; true-source role quota here stays 10.
- B5 skills visibility = R1 downgrade: skills: refs are annotation-only (source-existence check kept); host skill loading deferred to R2/B7.

## agent-subagent-layer R2

- 2026-11-12: R2 delivered. Skills 37 (true source; +2 ui-ux-review/design-system, -ecosystem-scan tombstone; review-hardcode retirement ruled for B11), teams 4 (interface/design-system/agent-infrastructure/delivery-review + routing map), tokens layer landed (@mediaservo/ui, 41 tokens).
- B7: skills projected to CodeBuddy only (symlinks; Qoder/opencode read .agents/skills natively). B8: admin consumes the tokens (169 var(--ms-*) uses across 13 CSS; 22 one-off values remain as backlog). B9: team templates + four-category routing.
- O-29 ruled (five behavioral bottom lines, always-on core for B10); O-30 ruled (retire review-hardcode in B11). R3 prerequisites clear except this delivery.
- 2026-11-12: B11 governance round. Retired `review-hardcode` (O-30 ruled A; capability lives in security-hardening Phase 1; 5 live refs rewritten + 2 generated registries follow sync). Added `mechanism-porting` (ruled-adoption executor; N31 replacement). Net skills 0: 37 -> 37; quarterly quota: R2 +2 = 2/2, replacement consumes no net quota. Evolution protocol landed in rules/common/development-workflow.md (proposal card -> user ruling -> gated batch -> solidify two-phase -> recheck).
- 2026-11-12: B12 (R3 closeout). Figma MCP pinned (figma-developer-mcp@0.13.2, npm registry + .mcp.json routed via mcp-launch.sh; MCP quota 4/5). gate_mcp landed (pin check, quota cap, same-name vs user level; user file absent = visible SKIP, fixture-simulated overlap = red; O-17 closed citing the r19 semantic pinning + empty user level). 2D one-click mechanical report (report_2d.sh). B11 follow-up landed same day (check_quotas + N38 trio + protocol completion). R3 DELIVERED.
- 2026-11-13: B12 ruling executed (figma repin). Figma MCP switched to the plugin bridge (cursor-talk-to-figma-mcp@0.3.5, MIT): zero auth, free Figma plan, local WebSocket 3055 + Figma plugin. One-time machine setup (handed to user): install bun; clone cursor-talk-to-figma-mcp to ~/tools/ + bun install; install the Figma plugin; run `bun socket` when using figma tools. MCP count cap removed by ruling (quota table documents it; gates check pins/routing/same-name, not count). Stale .codebuddy/.opencode role renders (B8-1 leftover after the concurrent rewrite) converged by sync.
- 2026-11-13: figma MCP renamed local-figma (local-* style) and moved INTO the pin registry (mcp-servers.json npm pin cursor-talk-to-figma-mcp@0.3.5) so `msrtc.sh mcp setup` installs it like the other npm servers; launcher early-case removed (routes via mcp-serve.mjs).
- 2026-11-13: repo-audit Quick run #2 (first real use since the B1b-1 smoke). 11 mounted gates green; naming clean (no case collisions, no CRLF); tests spot-check 5/5 gate-referenced scripts exist; book SKIP (structure gate green, toc-count method inapplicable to the vendored layout). Finding (carry, now precisely measured): AGENTS.md STRUCTURE tree drift -- 11 real top-level dirs missing from the tree (bindings book cmake config deploy docker examples PolyOrch tools vendor www) PLUS level-mixing (crate names + .agents/docs sub-entries listed as top level); second recurrence of this finding => event trigger (recurring >=2) for a proposal card. Carried: 13 orphan scripts (scripts_lint WARN); C49 ptt red. Next: /repo-audit full at counter 5 or on demand.
- 2026-11-13: repo-audit FULL run (first real full; team = 3 read-only audit seats + main synthesizer). Report: parent evidence/repo-audit-full-2026-11-13.md. Verdicts: 11 domains -- 5 PASS, 5 FIND, 1 PASS* (fixed during audit: stale figma renders). Totals: 7 HIGH / 15 MEDIUM / ~15 LOW. Headliners: ghost D/PIT numbers cited by running code (H1/H2), modules TOC stale (H3), retired pixi ci refs (H4), book toc dead sources hidden by a vacuous-green SKIP (H5), broken shebang (H6). 2D done (enforcement coverage 1/5 report-only; memorys bloat carried). 3D: 9 candidate rows, all Landing+Gate complete, quota n/a; 2 proposal cards (STRUCTURE regen; registry-integrity gate) await ruling. Gap closure vs previous: 0/1 (B1b-1 STRUCTURE finding still open, now measured wider). Quick counter resets (Full run recorded).
- 2026-11-13: r45 UI/UX workflow adopted (research candidates a+b landed): the screenshot three-phase loop codified in web-frontend/ui-ux workflows and ui-ux-review step 0 (self-serve Playwright capture + prototype side-by-side). Design medium ruled A (r44): in-repo H5 prototypes (www/prototype/, tokens.css vocabulary) are the design source; local-figma pin dropped (MCP 4). Candidates c/d (prototype dir + preview task) scheduled on the first real UI need. Research: parent evidence/research-agent-uiux-workflows.
- 2026-11-13: B10 acceptance observations closed (user, fresh CB sessions). (1) Resident probe: five bottom lines recited verbatim WITH source location (.codebuddy/rules/always-on-core/RULE.mdc:6-10) -- layer 1 alwaysApply verified end-to-end. (2) Agent-requested spot-check: web-performance recalled via description; the pointer RULE.mdc was chased to the true source (.agents/rules/web/performance.md); the extends chain was followed and correctly scoped (common/performance.md judged irrelevant to frontend first-screen -- independently corroborates audit M5). Layer 2 pointer design verified at full depth. Remaining observation: O-34 (Qoder constraints face) only.
- 2026-11-13: O-34 closed POSITIVE (user, fresh Qoder session). Asked "is there a never-weaken-gates bottom line" with nothing open: Qoder answered YES and verified the full stack -- the Always-On Core annex (quoting its header "B10, O-29 ruled A" which only exists in the annex), the .qoder/rules/constraints.md projection (with the generator note), the CONSTRAINTS.md anti-gaming rules, the 33-gate list, and the fail-closed design (commit-lint anchor). The flat layer-1 face IS injected into Qoder; B10 three-host layer-1 coverage complete. The answer doubles as a whole-system validation from the Qoder side. All observation items across the plan are now ZERO.
- 2026-11-13: PLAN soft-closed (user-ruled delivered-parked). R1+R2+R3 delivered in full (45 revisions); B14 audit-maturity landed; B13 parked on O-8 (no mobile code). Archive (git mv) deferred to B13 completion. Reopen triggers: mobile-code kickoff -> B13 -> archive; real UI need -> prototype candidates c/d; designer onboarding -> token JSON exchange; Figma workflow appears -> quarterly revival proposal. All observations and acceptances closed (B10 layer 1+2, O-34); gates green.
- 2026-11-13: HOST DIALECT DEFECT fixed (production finding): Qoder parses `model: inherit` (a CodeBuddy-only dialect token) as a literal model name -> "model unavailable" for every Qoder subagent. Renderer now emits the model line for codebuddy ONLY (cli.py); 21 renders regenerated across both repos (10 child + 11 parent); CB renders unchanged. Honest note: an earlier .qoder/agents/ui-ux.md "drift" (missing model line) that was re-synced back was almost certainly this same fix applied externally -- the generated layer faithfully restored a broken line because the true source (the renderer) was broken. Dialect lesson recorded: N20 bets must be probed per field, not per host; O-33 extended (Qoder model-field value domain remains unprobed). 65 tests (new dialect assertion), all gates green.
- 2026-11-16: unslop de-slop mechanisms adopted (ruled 4x A, one by one, adjudication-walkthrough): five direction lines + AI-look tells taxonomy with severity triage + ordered nine-step pass + swap-name template test, folded into design-quality.md / web-frontend / ui-ux / ui-ux-review (no new skill, zero quota; CC-BY attribution in visiaengine). De-CJK follow-through: the r43 numbering-gate files carried Chinese caught by the english gate (verify != all-gates gap noted). External: parallel session building docs/ui/prototypes/ (portal-unified) with Chinese CHANGELOG -- their C49 red to resolve.
- 2026-11-16: agency-agents (168.6k stars, MIT, 230 personas) scanned P-5 style -- roles NOT ported (quota + breadth guard). Two mechanism rulings walked one by one: success-metrics field = B (covered by acceptance + output contract; KPI semantics rejected for the capability-definition role model); scenario recipes = A landed in routing.md (four worked lineups over the existing categories/teams; classify-first stays primary). Zero quota. Multi-tool projection + the .agents/skills cross-tool convention re-validated at 168k-star scale.
- 2026-11-16: shadcn/improve (12k stars, MIT, by shadcn) scanned P-1 style -- governance philosophy validated stack-wide (audits propose / plan stamp + drift check / worktree / evidence / merge authority: five alignments). Four mechanisms ruled and landed (5x A walked one by one): repo-audit gatekeeper pass + dismissal log (two live catches recorded); weakest-executor plan standard (self-contained / per-step command+expected / hard boundaries / baseline stamp + drift check; micro-batches exempt); reconcile-before-start four questions; bounded send-back (approve / <=2 rounds / block-and-refine-plan); model tiering guidance (codebuddy model field = per-role hook, value domain unprobed per O-33). Zero quota; attribution in the skill's community table. First application targets: the parked gitignore-hygiene plan and B13.
- 2026-11-16: gitignore-hygiene B1 delivered (plan archived same day): malformed :111 rule fixed and live-verified via check-ignore; legacy build/temp block root-anchored (zero nested same-name dirs, verified); 7 duplicate rules removed; .vscode whitelist regrouped with corrected two-way comment; www/apps/*/dist/ explicit + .auth/ backboard. Behavior preservation: ignored-set / tracked-hit / untracked-region diffs all EMPTY; tracked set unchanged. Residual LOW: bare imgui.ini/imgui_viewer.ini lines kept (any-depth coverage, harmless with the root-anchored pair).
- 2026-11-16: alibaba/open-code-review (52.3k stars, Apache-2.0, Alibaba production-proven) scanned P-1 style -- three mechanisms ruled 3x A (walked one by one) and landed: deterministic coverage step in the pre-merge recipe (enumerate-bundle-review; no changed file escapes); reflection step in code-reviewer/evidence-critic/ui-ux (re-open every cited location before reporting -- two citation-drift instances in this repo's own audits justified it); precision-over-recall made explicit in the review roles (OCR benchmark: recall traded by design). Renders converged across three hosts. OCR pattern source noted: hybrid deterministic+agent architecture is the review-domain instance of this repo's gates-first constitution.
- 2026-11-16: O-2 leak-detection gate landed (scripts/check-leaks.sh; mounted in all-gates + parent gate-shell; both repos 0 leaks at mount). MAJOR environment finding: all-gates.sh is UNRUNNABLE on this dev box -- 12 gates fail for environment reasons (ruff PATH form, cargo absent, mediaservo-gates binary unbuilt, python 3.8 lacks tomllib); not content breakage except the known book-toc H5. Nobody runs all-gates (H4: no pixi task) and verify-smoke masked it -- verify != all-gates gap now measured concretely. Fix direction (needs ruling/batch): wire all-gates as a pixi task with the right env + python3.11 + mediaservo-gates build; NOT bundled here.
- 2026-11-16: prototype-location ruling (adjudication, ruled B): feature-level prototypes go to www/prototype/ (consuming tokens.css, feeding implementation) WHEN a real feature prototype need arrives -- the parallel session's docs/ui/prototypes/ portal-unified work stands as the portal-level exploration layer (its product, not formally intervened). Zero file changes now; the c/d candidates stay deferred with the clarified trigger. Also: O-2 leak gate live both faces; orphan scripts 3 -> 0 (registered in AGENTS.md); all-gates environment finding recorded (12 environmental reds, fix direction needs ruling).
- 2026-11-16: www/prototype first-creation convention noted (from the m3e-canvas scan, P2): the prototype README carries a three-element brief -- component inventory, navigation map, theme reference (tokens.css) -- so the handoff to implementation is structured, not just a picture. Activates only when the directory is first created (prototype-location ruling B).
- 2026-11-19: design-multi-style B1 delivered. design-library skill ported (donor nextlevelbuilder/ui-ux-pro-max-skill v2.15.0, MIT; 78 files: data CSVs + BM25 engine + tests + LICENSE; templates/ excluded; renamed from ui-ux-pro-max per panel ruling R-1). SKILL.md carries the full boundary contract (no decide / no token writes / no acceptance; positive handoffs; --persist/--preview write-disk ban; evidence standard; WCAG floor for candidates). Engine smoke: search "dashboard monitoring" --json returns data-dense-dashboard. TRIGGERS routed + dangling create-skill refs retired. Dedicated ledger docs/reference/design-library.md. QUOTA ACCOUNTING (ledger established this entry; no prior entries existed -- panel finding F4): quarter Q4-2026, baseline 37 skills (11-19), consumption +1 (design-library), allowance net +2/quarter, remaining +1. Panel rulings recorded: R-1 rename design-library / R-2 base=fallback-only (no dark, not a switchable theme) / R-3 fonts=system-stack approximation with projection-note degradation marks / P0 all-gates env batch filed, background run relaunched (nohup).
- 2026-11-19: design-multi-style scope cut (user-ruled): NO prototype additions or modifications -- B4 (multi-style prototype) CANCELLED, B3c (Ant+Carbon themes) PARKED per the design-system YAGNI rule (no consumer without B4; resume with the projection-notes format when a real multi-style need appears). Delivered as pure contract assets: design-library skill (38), four-question architecture, 64-var contract, Fluent+Material theme files (static-verified, class-scoped, awaiting a consumer). Session focus pivots to skill/agent governance self-improvement.
- 2026-11-19 (governance self-improvement round, post design-multi-style scope cut): mechanical audit green (38 skills / 83 rules / 34 gates / 65 tests; three-way design boundary -- library vs system vs review -- reads clean with no trigger competition; no orphan refs). Session lessons banked: (1) ANCHOR DISCIPLINE -- two replace failures this session from composed-from-memory anchors (missing leading spaces; stale section text): always read exact bytes (sed/cat -A) immediately before replace_in_file after any gap; (2) BUILD ENV QUIRK -- CodeBuddy's node-safe-delete-shim breaks vite's rmSync on dist cleanup: rm -rf the dist dir before rebuilding admin; (3) LONG-COMPILE REALITY -- the all-gates heavy tail (mediasoup C++) takes hours on this box: treat P0 as background+patience or CI-side; (4) THEME STATIC-ONLY VERIFICATION -- with B4 cancelled, themes/fluent+material are statically verified only (selector purity / contract subset / build); runtime eight-state check is owed to the first real consumer (recorded in the parked plan).
- 2026-11-19: repo-audit FULL #2 (post-adoption wave; 3 read-only seats + main synthesizer; gatekeeper verified 5/5 spot-checks). Verdicts: domains -- MCP/charts/CLI/deps PASS; skills/rules/docs/structure/book/scripts/tests FIND. Totals: 7 HIGH / ~15 MEDIUM / ~15 LOW. Headliners: skill-router ghosts x5 skills + security-review ghosts x7 (content); reuse-first charter path nonexistent; STRUCTURE generator excludes .github/.githooks and renders build residue (cli.py:343); design-library zero gate coverage + 3 donor-anchor test modules import-crash (jointly hit by 2 seats); book toc 3 dead sources STILL open from r42 H5 + vacuous-green early-exit found (book-check.py:37-40); '#\!' shebang x3 = r42 H6 recurrence never fixed. Also found: repo-audit's own SKILL says 32 gates vs 34 actual; team-quota 4 vs 3-5 vs 4-6 mismatch; design-quality Base-params duplicates nine-step (B2-created); themes set drift in text (4 named, 2 parked); 13 rules refs treating ~/.claude as current. Dismissals recorded: prior claims about .codebuddy tracked layers and design-library CSV CJK remain dismissed. Gap closure vs r42 3D: 2 cards closed (r43); H5 unresolved (recurrence). Fix waves proposed to user: W1 truth-fixes (text), W2 gate/mechanism, W3 parked/deferred.
- 2026-11-19: review-convergence delivered (3x A adjudicated one by one). Classification: existing-entry case; thin-shell hardening only. Entry gains the change-type->lens routing table + fusion output template (Summary/Critical-axis-table/Suggestions/What-Looks-Good>=1/Uncovered-three-tier-Verdict/user-template variant); reviewer role + ui-ux-review verdicts aligned to the shared three-tier; security-hardening's two false /review-hardcode claims rewritten as history (command retired B11/O-30; history entries kept per append-only). lens logic/seats/teams/gates untouched; skills 38 unchanged (net 0). Research: 5-source consensus (knowledge-work-plugins structure / addyosmani workflow-over-lens / ChatEval-family concern split / Addy Agentic Code Quality harness-first).
- 2026-11-19 (correction, append-only): the review-convergence delivery entry above was ROLLED BACK by user ruling the same day (user challenged the plan-to-implementation pace; task spec requires a separate batch-start approval after the plan lands). Implementation reverted (git revert a2ebab3); the plan stays ACTIVE (docs/plans/review-convergence) awaiting an explicit "按批实施". Lesson banked: for multi-step governance tasks, stop after the plan lands and wait for a distinct start approval -- do not merge ruling and implementation into one turn.
- 2026-11-19: review-convergence T1-T7 delivered (plan v2, panel-absorbed; explicit batch-start approval after the earlier rollback lesson). Entry: change-type->lens routing table (8 cells incl crates + mixed fallback) + fusion output template (8 fields, three-tier verdict, micro-fix exemption <=20 lines, user-template variant) + evidence discipline in-template + gate-boundary line in Boundaries. security-hardening false slash-claims -> historical wording (residue positive control: 9 lines before == 9 after, word preserved). code-reviewer verdict -> shared three-tier (reflection + precision preserved); delivery-review Product line passes Needs Discussion through (T4b); ui-ux-review two->three mapping (declared semantic extension). T7: rules/common/code-review.md demoted to checklist projection (authority = the skill), 4 ghost *-reviewer roles fixed, AGENTS.md WHERE-TO-LOOK Code-review row retargeted to the skill. All closeout gates green: sync idempotent, skill_lint 38, agent_lint 10, rules_lint gates 38 sites, 65 tests, 38 dirs measured, C49 clean on touched files.
- 2026-11-19 (closeout): review-convergence plan flipped to delivered; T7's AGENTS.md index retarget verified via sync (0 drift); entry at ~120 lines (voluntary budget <=150, lint cap 800).
- 2026-11-25: local-playwright works out of the box (measured, not assumed). Ground truth re-verified on this host: the pin's CLI is `install <browser>` (NOT `install-browser` as a source-session note claimed); `PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu22.04-x64` + `install chromium` downloads the pin's exact build (chromium-1246 / CfT 154.0.8037.0, 394MB unpacked) and it LAUNCHES (real about:blank navigation verified). Design: three-rung ladder in mcp setup (pinned installer w/ host override -> system browser proven by --version -> WARN, strict env red); atomic record out/mcp-browser.json (gitignored; record_version+resolutions, tmp+os.replace); launcher reads the record and exports PLAYWRIGHT_MCP_BROWSER (playwright) or PLAYWRIGHT_MCP_EXECUTABLE_PATH (system), deleting the opposite symmetrically; browser/headless flags removed from spec args (CLI flags outrank envs); headless decided by DISPLAY/WAYLAND_DISPLAY with MCP_FORCE_HEADED/MCP_FORCE_HEADLESS escapes; --output-dir out/<name> absolute (no .playwright-mcp in repo root); PATH prepends the launcher's node. Gate leg is read-only (browser unresolved: 0, managed-build-present hint). Probe: scripts/agents/mcp_probe.py (JSON-RPC initialize->tools/call browser_navigate) PASSED with a captured snapshot. Negative proofs observed red then restored: empty record (gate yellow w/ hint, launcher rc=1), record+managed build removed (unresolved:1, launcher rc=1). Strict mode rc=0. `mcp latest` added (report-only; pins untouched). Also repaired the parallel session's ui-conformance skill (frontmatter + TRIGGERS row; 5bb5816 landed it without either, reddening the shared SKILL-LINT).
- 2026-11-25 (lesson-review batch): six lessons banked as PIT-253..258 -- (253) relayed "verified facts" must be re-measured per host/version (the `install-browser` command does not exist; real form `install <browser>`, now pinned by a unit test); (254) long-running outputs must never pipe to head/tail (SIGPIPE killed a 187MB download at 70%); (255) `node --check` is syntax-only -- ESM TDZ ReferenceErrors need a real run; (256) browser binary install vs system deps are separate concerns (host override gives the pin's fallback build; deps are OS ops); (257) negative proofs simulate absence via env overrides (HOME), never by moving real caches -- repeatable acceptance; (258) heredoc-embedded Python escaping writes literal \n -- inspect the head after any such edit. Not recorded (with evidence): cross-session skill landed without frontmatter/TRIGGERS -> already enforced by skill_lint (red observed 11-25, repaired fdd1b5b); "ruling != implementation authorization" -> status.md rollback correction 11-19 + review-convergence/tasks.md start gate; relative-path `require` failure -> subsumed by PIT-255 (a real run exposes it immediately); "system node v10" fact -> environment-specific (this host has no system node; PATH prepend implemented regardless).

---

## 2026-11-26 UI 轮快照（lesson-review 追加）

- **原型基线**: `portal-unified.html` **v1.130**（N-38：Fleet lens 退役 + 设备筛选条 D80=A）——**待评审未提交**。
- **harness**: `scripts/ui-harness.mjs` 67–70 case；`fleet` case → `devices-filter`；验证策略 **C62 分层触发**。
- **多风格计划**: `docs/plans/design-multi-style/PLAN-v3-7-packs.md` **v4.7**（8 包/默认 mediaservo/27–35 人日，approved 未开工，P0 未动）。
- **待办**: ①提交 v1.130 批次；②一致性余额（`--r10`→r8、图标 11→5 档、`.kbd`、页卡-子卡分层）；③多风格 P0 六项。
- **本轮流行的坑**: PIT-259（脚本 fail-loud）/260（detached 节点）/261（改名 sweep）/262（合计=分项）/263（0 行合法）/264（py_compile）/265（cwd）/266（N 编号）。

- 2026-11-27: repo-audit FULL #3 (main-session sequential fallback: 3 parallel seats unavailable). Mechanical gates: agent-tools 39 skills/10 roles/73 tests green, RULES-LINT 39 gate sites, DOCS-NUMBERS D301/PIT-267/C64, gate-mcp resolved; gate-agents was RED with 3 generated-layer drift findings (ui-conformance missing link + SKILL.md/AGENTS.md drift) -- closed in the SAME audit turn via sanctioned `agents sync` (no hand edit; commits c50a32e/17cca7d). Book toc 25 chapters/0 dead sources (H5 stays closed); script syntax sh+py clean; .github/.githooks still rendered in the structure tree; MCP new chain consistent (record mode=playwright version 154.0.8037.0 == pin; args only --no-sandbox; gate read-only leg; 14/14 selftest from the prior turn). FINDINGS: C49 reds 5 -> 14 (the parallel session's UI surface added 9 CJK-laden files in crates/www; 2 doc files) -- trend flagged for their closeout or a bilingual-doc policy ruling; gate-count口径 29 '^gate "' vs 39 total 'gate "' (inline/conditional calls) -- documentation ambiguity, no mechanical defect. Dismissals (gatekeeper): dotted-module unittest invocation of test_mcp_gate errors on bare `import gate_mcp` but agent-tools discovery passes 73/73 (harness misuse, not a repo defect); teams=5 counted routing.md which explicitly declares itself "a routing map, not a team" (real standing teams=4, quota intact); test_mcp_gate combined-run error under system python vs pixi python -- gate uses pixi. External scan (light, one web lane): addyosmani/agent-skills 37.9k + Anthropic review pipeline (precision/recall, convergence, risk-tiered approval) -- all already adopted here (r48/r49/r50 + review-convergence); no new P1.
- 2026-11-27: C49 policy ruling (adjudication-walkthrough, B, user-adjudicated one by one) recorded as D302. check-english-only.sh: reuse-first (existing allowlist) -- added directory-prefix allow + c1:allow-zh line pragma; allowlist registers docs/ui/, docs/reference/research/, language-convention.md, design-library.md. Reds 14 -> 9 (remaining 9 are engineering comments in crates/www, owned by the parallel session). Self-test extended to 5-state (plain red; c49/c1/exact/prefix exempt), sabotage proof: removing c1 recognition turns self-test red, restore turns green; no gate weakening.
- 2026-11-27: repo-audit QUICK #3 (11-domain fast audit). All 11 domains PASS at the mechanical level: SKILL-LINT 39 / AGENT-LINT 10 / RULES-LINT 39 gates / 73 tests / DOCS-NUMBERS D301-PIT267-C64 ghost 0 / gate-mcp unresolved 0 / sh+py syntax clean / DOC-LINKS 94 files 0 broken / PROMISES 3 summaries clean / book toc 25 chapters 0 dead (structure SKIP with explicit note) / entry-contract golden 47 lines + four subcommands (list/status/doctor/exec are shell verbs, NOT pixi tasks -- gate green, not a finding) / structure tree synced / no case collisions / roles 10 teams 4. CJK faces now 9 (D302 policy). External quick: VoltAgent/awesome-agent-skills (1400+ curated skills; code-review/sentry/trail-of-bits quality skills present) + addyosmani/agent-skills + Anthropic knowledge-work-plugins -- all previously scored, no new P1. Quick counter: #3 since the last full (Full #3 same day); no escalation needed.
- 2026-11-27: opencode-v2-migration B2 delivered. Generator now v2-native: cli.py opencode_mcp() takes a dialect (v2 inverts enabled->disabled) and render_agent() has a v2 branch emitting ordered permission rules (writable roles keep allow-all to match v1 behaviour per invariant 2; read-only roles add edit/shell deny). Both targets.json flipped to opencode_dialect=v2; 10 role renders regenerated via agents sync (idempotent). 5 new tests, 14/14 pass, agent-tools 78 tests green, skill_lint 39/agent_lint 10/rules_lint 39 sites. Config half (plugins/policies/mcp.servers/compaction/lsp removal) had landed earlier inside 917432b (a parallel session's talk commit swept it in; content correct, attribution noted per ruling 12). oh-my-openagent removed from plugins per ruling 8 -- it is an empty shell on OpenCode 2 (PR #10439 declares agents/tools/hooks out of scope; setup() only logs). Remaining known gap: superpowers fails to install because npm resolves its git dependency over ssh; direct https clone works, so B5 takes it as a methodology source only.
- 2026-11-27: opencode-v2-migration B3 delivered. v2 governance capabilities enabled in both configs: watcher.ignore (7 patterns covering __pycache__/node_modules/target/.pixi/.git and skill tests fixtures) drops inotify ENOSPC to zero; references bound to tracked directories only (parent: memorys+plans, sub: memorys+docs; .refinfo excluded per ruling 7 because .gitignore:146 ignores it); policies gains skill.use/mcp.use/plugin.use (5 rules total) while permissions carries subagent/external_directory (2 rules) -- the two mechanisms are deliberately kept apart because skill.use belongs to the policies enum, not the free-form permission action; default_agent=build; skills declares the explicit path. Verified: debug config shows all six keys, a real session enumerates all 39 skills, zero ENOSPC. Config-only; no skill content, rules text or skill deletion touched.
