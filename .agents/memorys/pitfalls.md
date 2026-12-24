# AUDEMSP Pitfalls & Gotchas

<!-- duplicate-id-allow: PIT-140, PIT-189 -->
> Duplicate-ID aliases: PIT-140a (placeholder) / PIT-140b (semantic upgrade note), PIT-189a (process-signal test note) / PIT-189b (deploy stale-artifact note). Existing "PIT-189 家族" citations refer to the whole family; use suffixed labels in new citations.

<!-- BEGIN:memory-index (generated; row count must equal the section count) -->
| ID | Section |
|---|---|
| PIT-01 | macOS -ObjC linker flag (2026-07-20) |
| PIT-02 | webrtc-sys build hangs on macOS without explicit target (2026-07-20) |
| PIT-03 | cxx::SharedPtr borrow checker constraints (2026-07-20) |
| PIT-04 | webrtc-rs + webrtc-sys mutual exclusion must be compile_error! (2026-07-20) |
| PIT-05 | egui example compilation requires full dependency tree (2026-07-20) |
| PIT-06 | SFU 消息字段名必须 snake_case (2026-07-28) |
| PIT-07 | SFU ConnectWebRtcTransport 必须实际调用 mediasoup API (2026-07-28) |
| PIT-08 | SFU 消息必须包含 peer_id 字段 (2026-07-28) |
| PIT-09 | 不允许未经用户同意的架构回退 (2026-07-28) |
| PIT-10 | 全局配置中的硬编码 API Key 存在泄露风险 (2026-07-28) |
| PIT-11 | mediasoup-sys 0.13.0 与 meson >=0.64 buildtype 参数冲突 (2026-07-28) |
| PIT-12 | MESON 环境变量必须指定绝对路径 (2026-07-28) |
| PIT-13 | cargo clean -p 不清除构建脚本的 OUT_DIR (2026-07-28) |
| PIT-14 | GitHub 在国内网络下 HTTP/2 被干扰 + 直连超时 (2026-07-28) |
| PIT-15 | pixi 版本不应硬编码，Gitee 私人镜像不可靠 (2026-07-28) |
| PIT-16 | pixi tasks 不认 `bash scripts/...` 或 `./scripts/...` 语法 (2026-07-29) |
| PIT-17 | conda-forge `clang` 包不提供 `libclang.so` (2026-07-29) |
| PIT-18 | mediasoup tasks.py 覆盖 NINJA 环境变量 (2026-07-29) |
| PIT-19 | sandbox 网络限制 — GitHub/OpenSSL 不可达 (2026-07-29) |
| PIT-20 | 代理配置不应硬编码 (2026-07-29) |
| PIT-21 | 不应修改依赖库源码 (2026-07-29) |
| PIT-22 | pixi 不在 PATH 中，必须用绝对路径 (2026-07-29) |
| PIT-23 | Admin Dashboard 必须先构建再编译 server (2026-07-30) |
| PIT-24 | TypeScript 编辑后必须立即 typecheck (2026-07-30) |
| PIT-25 | mediasoup RouterOptions::default() 创建空 codec 列表 (2026-07-30) |
| PIT-26 | signaling.rs SFU 消息中 peer_id 不一致导致 "Peer not found" (2026-07-30) |
| PIT-27 | sfu-mediasoup feature 改变 test helper 函数签名 (2026-07-30) |
| PIT-28 | mediasoup RtpCodecParameters 是 untagged enum (2026-07-30) |
| PIT-29 | SDP BUNDLE MID 必须与 a=mid 匹配 (2026-07-30) |
| PIT-30 | Consumer 可能错过 NewProducer 广播（late-joiner）(2026-07-30) |
| 参见 | 参见 |
| PIT-31 | Docker Hub 不可达 — daemon 需独立代理配置 (2026-07-31) |
| PIT-32 | docker compose `image:` + `build:` 同存反模式 (2026-07-31) |
| PIT-33 | mediasoup-sys flatbuffers subproject 构建失败 (2026-07-31) |
| PIT-34 | 子代理完成声明不可信 — 必须验证产物 (2026-07-31) |
| PIT-35 | 参考文档子代理幻觉 — 事实核查必要 (2026-07-31) |
| PIT-36 | Docker builder dummy→COPY 层 mtime 坑 — cargo fingerprint 误判源码未变 (2026-08-03) |
| PIT-37 | cargo fetch 要求全部 workspace member 有 targets + [[example]] 文件 (2026-08-03) |
| PIT-38 | 容器内进程代理不继承 daemon 代理 — mediasoup wrapdb 超时 (2026-08-03) |
| PIT-39 | audemsp-server 从未被真实编译 — Docker dev 链路历史故障 (2026-08-03) |
| PIT-40 | team-mode 成员模型配额耗尽后回退 session 挂起 — 需 kill + 独立任务重试 (2026-08-03) |
| PIT-41 | 批量 edit 多个 replace 操作覆盖相邻结构 — 提交后必须立即跑配置验证 (2026-08-03) |
| PIT-42 | （占位）原条目从未写入、无代码引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H2） |
| PIT-45 | ~~webrtc-sys (livekit) Linux gathering 失效~~ — 已推翻 (2026-08-04) |
| PIT-44 | mediasoup WebRtcServer listen 0.0.0.0 必须设 announced_address (2026-08-04) |
| PIT-43 | webrtc-sys on_ice_candidate 回调空桩 (2026-08-04) |
| PIT-46 | SDP a=candidate 行必须在 m= 行之后（media section 内）— webrtc-sys "Linux gathering 失效"真根因 (2026-08-04) |
| PIT-47 | WebSocket 子协议认证 — RFC 6455 token 禁止空格，JWT 必须纯子协议 (2026-08-04) |
| PIT-48 | React StrictMode 双挂载 — close() 必须设标志防 onclose 重连 (2026-08-04) |
| PIT-49 | mediasoup Router codec preferred_payload_type 必须显式 — 自动分配与 produce 参数冲突 (2026-08-04) |
| PIT-50 | WebRTC 调试归因顺序 — 先验证协议层事实，勿过早归因库层 (2026-08-04) |
| PIT-51 | pixi.toml 重复 key 与缺失 feature 定义 — pixi install 从未成功过 (2026-08-04) |
| PIT-52 | trickle 候选双向转发——libwebrtc 候选回调在信令线程触发，不能 tokio::spawn；用 std::mpsc 通道交付、主任务泵 add_ice_candidate（2026-11-13 依据 cr |
| PIT-53 | P2P 双 full ICE 不连接 — webrtc-sys trickle 候选激活失败 (2026-08-04) |
| PIT-54 | produce 报 UnsupportedCodec 却表现"挂起" — Err 分支无日志 + Host 不处理响应 (2026-08-04) |
| PIT-55 | 浏览器手拼 SDP 全 codec 字段拼接是债务——已被 mediasoup-client 正统实现取代（PIT-173/PIT-56 债务簇成员；2026-11-13 依据 www/packages/client/s |
| PIT-56 | 浏览器 consume 链路 6 个问题 — rtp_capabilities/候选/DTLS/方向 (2026-08-04) |
| PIT-57 | VideoFrame 时间戳固定 0 — libwebrtc 编码输出极小帧 (2026-08-04) |
| PIT-58 | announced_address 容器内网 IP — 其他主机 ICE 不可达 Signal Lost (2026-08-04) |
| PIT-59 | server 重启后 RoomLeave 广播误杀新 Host (2026-08-04) |
| PIT-60 | 用户要求视频帧生成器动态多色矩形 — 非调试棋盘格 (2026-08-04) |
| PIT-61 | wall-clock ts 实验曾回滚 — SquaresPattern 变量污染 (2026-08-04) |
| PIT-62 | VideoFrameGenerator 架构与 libwebrtc 管线不兼容 — 多色矩形帧交付 (2026-08-04) |
| PIT-63 | 假时钟是编码器停摆根因 — 锚定单调 wall-clock 时间戳修复 (2026-08-05) |
| PIT-64 | SquaresPattern 渲染失败 — 帧率必须匹配 libwebrtc 编码器配置 (2026-08-05) |
| PIT-65 | Squares 流 E2E 不稳定 — 帧率匹配是必须条件, 剩余竞态待查 (2026-08-05) |
| PIT-66 | Consumer.connected_since 被 serde(skip) — 前端 undefined.slice 崩溃 (2026-08-05) |
| PIT-67 | 文档链接验证脚本路径解析错误 — 假性 MISSING 误报 (2026-08-06) |
| PIT-68 | git restore 批量恢复 staged 删除，部分目录工作区未实际写回 (2026-08-06) |
| PIT-69 | 根分区磁盘满 — 编译产物撑爆 100%，隐藏历史 target (2026-08-06) |
| PIT-70 | 符号链接规避第三方硬编码路径 — 被用户否决 (2026-08-07) |
| PIT-71 | e2e_sfu.rs 进程内模式链接必挂 — webrtc-sys × mediasoup-sys OpenSSL 冲突 (2026-08-07) |
| PIT-72 | 测试文件 build_remote_sdp 未同步 PIT-48 修复 — candidate 在会话级被忽略 (2026-08-07) |
| PIT-73 | 协商顺序错误 → answer a=inactive → codecs=0 → produce 被拒 (2026-08-07) |
| PIT-74 | 浏览器 E2E 黑屏 — 宿主残留 Firefox 僵尸进程劫持 ICE tuple (2026-08-07) |
| PIT-75 | SDP 字符串注入必须 split/join '\n' — lines()+join('\r\n') 产生 \r\r\n 破坏 SDP (2026-08-07) |
| PIT-76 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-77 | libwebrtc SetParameters 校验 codecs/transaction_id — 上层映射往返必炸 (2026-08-10) |
| PIT-78 | libwebrtc 大文件下载 TLS 中断 — 缓存复制 + 重试 (2026-08-10) |
| PIT-79 | CLI 启动 server 未注入 ANNOUNCED_IP — mediasoup 公告 0.0.0.0 拉流失败 (2026-08-10) |
| PIT-80 | clean 删 target 后容器启动重建 root target — 权限污染复发 (2026-08-10) |
| PIT-81 | 同步帧生成器绑定 if 分支作用域 — Drop 提前停线程 (2026-08-11) |
| PIT-82 | 双数据源交替 setState 覆盖 — stats 面板闪烁 (2026-08-11) |
| PIT-83 | mediasoup 动态 PT 池冲突 — 显式 PT 撞自动分配 (2026-08-11) |
| PIT-84 | python 批量替换脚本 assert 失败 → 全盘无写盘 (2026-08-11) |
| PIT-85 | Jetson(linux-aarch64) host/client 构建 — conda 工具链无法链接 JetPack 系统库，统一改系统工具链 (2026-08-12) |
| PIT-86 | BWE 反馈闭环三段缺口 — produce rtcpFeedback 缺 transport-cc 导致 mediasoup TCCS 不启用 (2026-08-12) |
| PIT-87 | host ICE Failed 无重连 — server 重启后 host 永久挂起 (2026-08-13) |
| PIT-88 | cargo fmt 无路径过滤 — 误格式化整个 workspace 112 文件 (2026-08-12) |
| PIT-89 | 外部无差别全局替换破坏保留面 (2026-08-13) |
| PIT-90 | 重命名后旧名进程/容器残留占端口，新脚本管不到 (2026-08-14) |
| PIT-91 | admin dist 在 build.rs 跑过后才构建 → 不嵌入，需 cargo clean；"optional" 是假象 (2026-08-14) |
| PIT-92 | Recorder worker 残留代码段 — 重复编码首帧导致无 trailer (2026-08-17) |
| PIT-93 | codecpar 手动填缺 extradata — codec_name=unknown (2026-08-17) |
| PIT-94 | FFmpeg time_base 单位不匹配 — duration 假时长 (2026-08-17) |
| PIT-95 | 磁盘满致 ld Bus error — workspace 回归假失败 (2026-08-17) |
| PIT-96 | supportsReasoning 标注错误 → reasoning_content 被摊进 content 文本 (2026-08-17) |
| PIT-97 | OMO 配置迁移把 `model`+`fallback_models` 写成 `models` — z.$strip 静默丢弃，模型回落默认值 (2026-08-18) |
| PIT-98 | 仓级重命名与运行中子代理冲突 — 被 git checkout 整体冲掉 (2026-08-18) |
| PIT-99 | ffmpeg-the-third 链接标志跨 crate 传播不完整 — .node 仅 libavdevice 致 Protocol not found (2026-08-18) |
| PIT-100 | deck Recorder::record 阻塞至 stop — 直接 await 致 JS 死锁 (2026-08-18) |
| PIT-101 | conda 工具链 libstdc++ 与系统 node ABI 不匹配 (2026-08-18) |
| PIT-102 | "订阅端跨发布端崩溃 stale" 是测试断言工件 — latest-slot 吞掉重启归零帧 (2026-08-19) |
| PIT-104 | mediasoup-rs 0.24.1 worker→app 通知通道整体失效 (2026-08-19, H1) |
| PIT-105 | webrtc-sys 音频发送链路不产 RTP — AudioTrackSource 收 PCM 但 outbound 零包 (2026-08-19, H2) |
| PIT-107 | host-recorder MP4 mux 失败 — libwebrtc 内嵌 demuxer-only 静态 FFmpeg 抢先满足 ffmpeg-the-third 符号 (2026-08-20) |
| PIT-108 | 人工部署演练发现三集成缺口 — host-audio --room / Pusher stats 发布权 / devices 配发实操 (2026-08-20) |
| PIT-103 | admin API 零认证 — check_auth 死代码（G2 顺带发现，2026-08-20） |
| PIT-106 | rtc_ice_candidate 消息名错配 — serde snake_case vs 客户端字面（2026-08-20） |
| PIT-109 | python 多块替换 assert 中途失败不写盘 — C10 规则 10 复发（2026-08-20） |
| PIT-110 | 生产 compose 含 dev 凭证豁免 — I2 守卫部署语义削弱（2026-08-20） |
| PIT-111 | server 重启后 host 媒体面不自动恢复 — B1 只覆盖信令（2026-08-20） |
| PIT-112 | OxMgr [apps.logs] 路径 override 未接线 — daemon 忽略（upstream 缺陷）（2026-08-20） |
| PIT-113 | 多 oxmgr daemon 分裂 — 全局数据目录共享 + 二进制路径不同（2026-08-20） |
| PIT-114 | P2P 房间 SDP 全房间广播污染 web consume 协商（2026-08-20） |
| PIT-115 | Text file busy 系列 — 运行中二进制被覆盖失败（2026-08-20） |
| PIT-116 | C2 迁移丢失 EncoderStatus 上报 + oxmgr IPC 自动拉起 daemon（2026-08-20） |
| PIT-117 | oxmgr daemon 互斥 = TCP 端口 + 全局 unit 隐藏复活源（2026-08-20） |
| PIT-118 | translate namespace 占位符残留 {ns} → oxmgr 拒收 → apply 挂 30s×重试（2026-08-21） |
| PIT-119 | package host 打包 1.2GB debug 二进制未 strip — tarfile w:gz 压缩超时/截断（2026-08-21） |
| PIT-120 | pkill 无匹配 → exit 1 → set -e 脚本自杀 — 看似"卡死"实为秒退（2026-08-21） |
| PIT-121 | cmd_oxmgr（ps/monit/logs）按 cwd 推断实例目录 — 不吃目录参数（2026-08-21） |
| PIT-122 | D252 品牌化遗漏 — streamer/expected_process_names 硬编码 host-*（2026-08-21） |
| PIT-123 | oxmgr 同目录查找存在未接线 — cmd_oxmgr 仍纯 PATH（2026-08-21） |
| PIT-124 | 任意目录执行 msrtc-host 生成 .host 于 cwd — parse_dir 按 cwd 定位 (2026-08-21) |
| PIT-125 | sync_host_logs 匹配 host-* 品牌遗漏 + OxMgr [apps.logs] 已接线 (2026-08-21) |
| PIT-126 | token 签发 sources/streams 同名 — Capture 占位致 Pusher 永签不出 → FrameBus acl denied (2026-08-25) |
| PIT-127 | streamer 硬编码房间 stream-<id> — 消费端按整车房间 Play 0 producers (2026-08-25) |
| PIT-128 | compose ${VAR:-} 空默认注入空 env — announced IP 失效 → ICE 0.0.0.0 黑屏 (2026-08-25) |
| PIT-129 | 默认构建二进制替换品牌实例 bin — oxfile 生成 host-* 名 spawn 失败 (2026-08-25) |
| PIT-130 | Room.device_id/stream_id 恒 None — list_devices 的"设备+流"聚合是 pseudo（2026-08-25） |
| PIT-131 | 网关 rewrite_room 吞 per-stream 房间 — 多流按流隔离失效（2026-08-25） |
| PIT-132 | Host 首进 per-stream 房间创建为 P2P — list_devices 归一见伪设备（2026-08-25） |
| PIT-133 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-134 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-135 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-136 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-137 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-138 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-139 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-140 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-141 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-142 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-143 | 多 announced 每 IP 一个 ListenInfo（listen 0.0.0.0 同端口）→ bind 冲突 panic（2026-08-25） |
| PIT-144 | conda gcc 激活脚本注入 MESON_ARGS 与 mediasoup-sys tasks.py 冲突 (2026-08-27) |
| PIT-145 | tasks.py NINJA env 覆盖指向不存在目录（meson_ninja skip）(2026-08-27) |
| PIT-146 | build server --native --release 静默出 debug 产物 (2026-08-27) |
| PIT-147 | build server 组装段被 `if not exists` 守卫跳过 (2026-08-27) |
| PIT-148 | MSRTC_OUT_ROOT 双 out 位置（主仓 out vs 子模块 out）(2026-08-27) |
| PIT-149 | 直接跑 server 二进制缺 dev 凭据豁免 (2026-08-27) |
| PIT-150 | stop server 只做 compose stop 不杀裸机进程 (2026-08-27) |
| PIT-151 | clean server --mode native 只删 pid 文件不杀进程 (2026-08-27) |
| PIT-152 | e2e sfu 走 ws://127.0.0.1 loopback 与 announced 无关 (2026-08-27) |
| PIT-153 | 原生 server 构建实为 Docker 实证 (2026-08-27) |
| PIT-154 | build server 未组装 out/server/bin/（与 host/bindings 不对称）(2026-08-27) |
| PIT-155 | find_other_instance_dir 品牌不感知 — 接管失效 → 双实例竞争 → web 黑屏 (2026-08-27) |
| PIT-156 | Jetson encoder_backend auto/hardware → MMAPI AV1 编码器 — 协商不匹配黑屏 (2026-08-27) |
| PIT-157 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-158 | first-writer-wins——re-stage 不覆盖运行时数据，devices.yaml 热写内容必须保留（2026-11-13 依据 cmake/MediaServoAppTree.cmake:11 引用上下 |
| PIT-159 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-160 | PSK 编辑过的 server.yaml 在每次 re-stage 后必须保留——PSK 不因重新装配而重置（2026-11-13 依据 cmake/MediaServoAppTree.cmake:11 引用上下文补录， |
| PIT-161 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-162 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-163 | psk 未配置时提交的 JWT 被整体跳过——账号退化 Legacy，produce/data 授权门旁路 (2026-08-31) |
| PIT-164 | admin_router `.layer(auth)` 吞隐式 404——无 secret 时未匹配路径全 503 (2026-08-31) |
| PIT-165 | integration_test 审计断言并行抖动（全局 audit ring 冲刷）(2026-08-31) |
| PIT-166 | pkill -x 截断名误杀同名兄弟实例 (2026-08-31) |
| PIT-167 | mediasoup 0.24 worker 是进程内线程（mediasoup-sys），非子进程 (2026-08-31) |
| PIT-168 | H6 自愈仅覆盖优雅重启——SIGKILL 后 video streamer 不重建 produce (2026-08-31) |
| PIT-169 | su-exec 在 Ubuntu 无包——e56650c 起 runtime 镜像从未构建成功 (2026-08-31) |
| PIT-170 | oxmgr CLI 对闲置前缀的 stop 回落默认地址——连坐其他 daemon（deploy 演练事故实录）(2026-08-31) |
| PIT-171 | 命令行内联凭证被脱敏为 *** 发送——50 分钟假"登录劣化" (2026-09-01) |
| PIT-172 | cp -al 夹具把生产 pid 文件硬链进测试树——clean 反孤儿 kill -9 杀了生产 9800 (2026-09-01) |
| PIT-173 | 浏览器端手拼 remote offer SDP——PIT-65 反模式的 web 镜像（2026-09-01 存量发现） |
| PIT-174 | Playwright 拦不住 WebSocket——route abort/continue 对 WS 握手无效或崩浏览器（2026-09-01） |
| PIT-175 | package tar flat layout 容易撒出包内容 (2026-09-02) |
| PIT-176 | MEDIASERVO_BRAND=mediaservo 在 Python 与 Rust 映射不一致 (2026-09-02) |
| PIT-177 | RoomJoin 4031 owner 冲突会伪装成 streamer 5001 推流失败 (2026-09-02) |
| PIT-178 | 网关上报键禁用信封 src——必须捕获消息体实键 (2026-09-03) |
| PIT-179 | ProducerClosed 取证检索式必须覆盖全部四种日志形态 (2026-09-03) |
| PIT-180 | curl 不是 WS 升级探测器 + 多服务共本机先查端口归属 (2026-09-03) |
| PIT-181 | 日志时间戳是 UTC——取证先换算，化石 err.log 误判当轮事故 (2026-09-03) |
| PIT-182 | oxmgr 非交互拒启静默——启停脚本必须就绪硬判据断言 (2026-09-03) |
| PIT-183 | 浏览器消费者全关 → RoomManager last-peer 连坐销毁 router（producer 存活黑洞）(2026-09-04) |
| PIT-184 | ubuntu:22.04 基底无 iproute2——netem 弱网模拟静默 no-op（2026-09-04） |
| PIT-185 | 浏览器异常断开的 consumer 滞留行——SfuPeer 清理链只覆盖 relay peer (2026-09-07) |
| PIT-186 | 常驻子进程 spawn 继承 stdio——管道调用方阻塞至 duration 终点 (2026-09-08) |
| PIT-187 | teardown「比 bash 更严」的 created_root 门控 = clear 留树 bug (2026-09-08) |
| PIT-188 | 同 netns 的 veth 双端 local 短路——ingress qdisc 永远看不见自发自收 (2026-09-08) |
| PIT-189 | 进程内 SIGTERM 自杀测试在 libtest 并发下 unsound——signal_hook 向全进程所有 listener 广播 (2026-09-08) |
| PIT-189 | deploy host 重渲染可能由 bin 替换前的旧件执行——oxfile 静默出旧参数 (2026-09-10) |
| PIT-190 | `host apply` = 受管动作（reconcile+拉起），不是纯渲染 (2026-09-10) |
| PIT-191 | build server 装配落 legacy 名——集群静默跑旧二进制 (2026-09-11) |
| PIT-192 | 夹具 msrtc-host start 的 C25 全局 SHM 清理连坐其他在跑实例 (2026-09-11) |
| PIT-193 | mediasoup 姿态构建=干净 shell 跑 pixi——父 shell 环境残留换指纹触发 tasks.py 重建失败 (2026-09-14, S0) |
| PIT-194 | `build web` 新鲜度只盯 apps/admin/src——workspace 包（packages/client）改动零感知 (2026-09-14, S0) |
| PIT-195 | tokio interval 首拍立即就绪——心跳/定时器新建立即发帧污染握手窗 (2026-09-15, S0.5) |
| PIT-196 | tokio select biased 放在多分支泵=低优分支饿死高吞吐分支——gateway 上行假死 (2026-09-15, S0.5) |
| PIT-197 | webrtc-sys consume sink 交付在 ~1s(29帧) 后断流——S2c 重挂挂在重建前旧轨道，历轮"首帧判据"全在幸存窗内 (2026-09-16, p3 spike) |
| PIT-198 | `rt.block_on(timeout(d, fut))` 外侧实参在无 context 线程构造 = reactor panic——C 层泵线程实锤 (2026-09-16, p3 spike) |
| PIT-199 | sfu_surface 串跑第三案 SIGSEGV（webrtc 跨用例 teardown 泄漏，存量）(2026-09-16) |
| PIT-200 | bin 顶层文件的 //! inner-doc 在任何位置都非法 (2026-09-18, all-gates 首日抓) |
| PIT-201 | pip 三缓存面——「构建产物=源之真像」在 pip 生态是错的 (2026-09-17/18) |
| PIT-202 | grep 判据自伤家族——过滤词/词边界/子串三式 (2026-09-17/18 四例) |
| PIT-203 | cargo clippy --fix 不判 feature 姿态删 import——多姿态 crate 被"修"炸（2026-09-18） |
| PIT-204 | Xlib 默认 error handler 在失败往返即 exit——NULL 守护救不了（2026-09-21） |
| PIT-205 | 测试批插串行锁只认"无参 {"形状，连 helper 一起插 = 非重入锁自死锁（2026-09-20） |
| PIT-206 | link WS 泵读错误支只发 Error 不发 Disconnected——RST 形断链下游永久失声（2026-09-21） |
| PIT-207 | conda/系统双工具链在 examples 构建链互踩四连爆（2026-09-28，focal） |
| PIT-208 | psk-discover 排障两课——远程机物理定位 + 拆簇残留毒化（2026-09-29） |
| PIT-209 | 8 流共源 ACL 错位 + 非标准 PKCS#8 PEM（2026-09-29，out/host 推流链排障） |
| PIT-140 | PIT-140 语义升级注记（2026-09-29，用户裁断）——"每流=一房"是底层实现非产品语义 |
| PIT-210 | bindings 构建产物就地写源码树（2026-09-29，观感+卫生债清偿） |
| PIT-211 | DashMap 同 shard 写锁内重入读锁 = 同任务自锁死 (2026-10-08) |
| PIT-212 | 设备房多流同 peer_id="host" 互相顶替 → produce "Peer host not found" (2026-10-09) |
| PIT-213 | announced=loopback 同机测试假阳性 — 远端浏览器黑屏而本机全绿 (2026-10-09) |
| PIT-214 | mediasoup worker 丢失无健康探测 — server park 但 /health 全绿 (2026-10-09) |
| PIT-215 | deploy 条件打包硬依赖 oxmgr = "PATH 有才打包"部署陷阱 (2026-10-09) |
| PIT-216 | on_qoe 在非 runtime 线程注册 panic——Handle::current() 调用点陷阱 (2026-10-10) |
| PIT-217 | ICE-lite 被动端 currentRoundTripTime 恒 0——RTT 口径陷阱 (2026-10-10) |
| PIT-218 | QOE_Decd 语义撞车——"Decd" 字面义与历史契约冲突 (2026-10-10) |
| PIT-219 | sanitizer 构建三连环——QML 插件 TLS 崩/模式切换陈旧产物/验证方法学 (2026-10-10) |
| PIT-220 | QOE on_qoe 回调三层泄漏——FFI 闭包生命周期收口 (2026-10-10) |
| PIT-221 | on_qoe 回调上下文 use-after-free——abort 不等于 join (2026-10-12) |
| PIT-222 | 拉流初次失败重试才成——C++ 全家桶首调饿死 ws 心跳 (2026-10-12) |
| PIT-223 | Raw-line text judges false-red on comment-stripping diffs (2026-10-14, G3 gate design) |
| PIT-224 | i18n round dropped a CSS comment opener — parser ate the whole grid rule (2026-10-14) |
| PIT-225 | K3 v1 explicit-dir gate deadbolt — monit/ps permanently unusable (2026-10-14) |
| PIT-226 | grep -P Unicode class silently matches NOTHING under non-UTF-8 locale (2026-10-15) |
| PIT-227 | conda-forge gcc's `-static-libstdc++` is a SILENT NO-OP for cdylib links (2026-10-15) |
| PIT-228 | stop self-proof brand-needle vacuity — legacy name list matches NOTHING on branded trees (2026-10-16) |
| PIT-229 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-230 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-231 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-232 | （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现） |
| PIT-233 | include_str! 模板变更不被增量编译拾取（PIT-189 家族新形态，2026-10-19 room 缺省轮） |
| PIT-234 | 字符串 replace 锚不含行尾注释 → 残尾甩到新行（2026-10-19 init bake 排版 bug） |
| PIT-235 | package 连坐停生产簇——品牌 glob 杀 unit + staging 生 daemon（2026-10-19 实车事故，k17 根治） |
| PIT-236 | 冷启假时钟窗口内 daemon 清盘名册——开机自启"活了但不出流"（2026-10-19 device-day 首撞） |
| PIT-237 | 裸 cargo build+手工 cp 交付 = 无品牌件——unit 名分裂 legacy `oxmgr-host-*`（2026-10-19，PIT-189 家族第 6 例） |
| PIT-238 | deploy 备货柄三连坑——展示壳/单 bin 柄/无桥 cargo（2026-11-05 C+ 轮实测） |
| PIT-239 | 专用树 cache 冻结崩溃现场的开关值——"不传"≠"清除"（PIT-189 家族，2026-11-05 bindings 轮） |
| PIT-240 | install_manifest 不含 install(CODE) 产物——swap leg/entry link 无痕（2026-11-05 deploy-server 取证轮） |
| PIT-241 | Dockerfile 全局 ARG 必须在首个 FROM 之前（FROM 插值盲区）(2026-11-19) |
| PIT-242 | compose `${VAR:?}` fail-fast 同样拦截 `docker compose config`(2026-11-19) |
| PIT-243 | 编辑工具"save failed: unknown"可能是幽灵写入——盲重试产重复(2026-11-19) |
| PIT-244 | 本地基像缺失时 FROM 退走 registry 镜像加速器 → 403 误导读(2026-11-19) |
| PIT-245 | COPY 入口脚本 ≠ 接线——builder entry 自 B2 起 COPY 未 ENTRYPOINT(2026-11-19) |
| PIT-246 | 并行会话 git 礼仪——锁等待勿删、指针包含性验证(2026-11-19) |
| PIT-247 | 管道尾命令吞退出码——cargo test \| tail 把失败报成 RC=0 (2026-11-19) |
| PIT-248 | 既有 Rust 模块插入两连坑——fn 进 struct 体内 / test helper 重名 (2026-11-19) |
| PIT-249 | slim 镜像内验证二进制字符串——`strings` 不在，空输出≠不存在 (2026-11-19) |
| PIT-250 | compose 交付集演练三坑——项目名/-p、缺 .env、/tmp 只读 (2026-11-19) |
| PIT-251 | 停原生实例遇 upgrade residue 时停“守护”而非“app” (2026-11-19) |
| PIT-252 | 双品牌交付面各有一套镜像——smoke 金丝雀在 mediaservo 面 (2026-11-19/20) |
| PIT-253 | 转述的"已验证事实"换机/换版本必须重测——命令名都会变 (2026-11-25) |
| PIT-254 | 长任务（下载/安装）输出不得 pipe 到 head/tail——SIGPIPE 会杀进程 (2026-11-25) |
| PIT-255 | `node --check` 只验语法——ESM 顶层调用早于 const 初始化（TDZ）是运行时错 (2026-11-25) |
| PIT-256 | 浏览器二进制安装与系统依赖安装是两件事——unsupported host 走 platform override，不追 deps (2026-11-25) |
| PIT-257 | 验收负证明用环境覆盖模拟缺失——不移动真实缓存，才可重复 (2026-11-25) |
| PIT-258 | 经 shell heredoc 内嵌 Python 改文件，转义会写进字面量——改完必看首行 (2026-11-25) |
| PIT-259 | 批量替换脚本必须 fail-loud——只 print miss 会把"部分失败"当成功 (2026-11-26) |
| PIT-260 | re-render 后旧 DOM 引用失效——断言跨渲染持节点会读到陈旧属性 (2026-11-26) |
| PIT-261 | 改名/换默认值类决策必须"反例词 grep 归零"，不是改正文就算完 (2026-11-26) |
| PIT-262 | 计划的"合计人日"必须等于分项加总——手写区间会自相矛盾 (2026-11-26) |
| PIT-263 | 筛选类断言不能用"非空"当通过条件——0 行是合法结果 (2026-11-26) |
| PIT-264 | 内嵌 JS 的补丁脚本先过 py_compile——引号/反引号会连环炸 (2026-11-26) |
| PIT-265 | 相对路径脚本必须绑定工作目录——从父仓根跑子仓脚本必 FileNotFoundError (2026-11-26) |
| PIT-266 | 开新轮次前先取 N-编号全局最大值——N-32 已被占用，误用即撞号 (2026-11-26) |
| PIT-267 | 端口被残留 harness 占用 / Firefox profile 锁 → ECONNREFUSED 或整跑挂起，先清场再跑 (2026-11-26) |
| PIT-268 | bridge 强制 PATH 前缀 → 系统旧工具胜出，新版被挡住 (2026-12-03) |
| PIT-269 | conda MESON_ARGS → mediasoup-sys 重复 buildtype；换 meson 版本后旧 build 目录也炸 (2026-12-03) |
| PIT-270 | 脚本化批量改动“假成功”——锚点不匹配/断言被吞，文件没变 (2026-12-03) |
| PIT-271 | 周期信号探针只采前 N 帧 → 假阴性（abs-capture-time ~1/s） (2026-12-03) |
| PIT-272 | 有界通道 + 读前 sleep 注入延迟 → 积压累积假 shift；用 due 延迟队列 (2026-12-03) |
| PIT-273 | 最近邻时间配对抵消注入证伪；用流属性 rtp 锚点配对 (2026-12-03) |
| PIT-274 | SFU simulcast 交付最低层；烧字/测试分辨率须 == 交付层 (2026-12-03) |
| PIT-275 | 探针/MSTP 生命周期误绑 metrics tick 重置 → reader 被取消 (2026-12-03) |
| PIT-276 | 共享预算 acquire/release 须按 owner 配平（多实例/reconnect 泄漏） (2026-12-03) |
| PIT-277 | “默认开” tracing 日志仍被 RUST_LOG 过滤；恒捕获用 stderr (2026-12-03) |
| PIT-278 | web insertable-streams LAT 在 insecure context（HTTP+LAN IP）静默失效；localhost 同机 lab 双重掩盖 (2026-12-03) |
| PIT-279 | 完整性门把未实现生产者列入必需 → 成功路径恒不可达（SDK finalize web leg） (2026-12-05) |
| PIT-280 | 追加记忆节漏登索引行 → MEMORY-INDEX 门红（rows≠sections），跨多轮累积 (2026-12-05) |
| PIT-281 | build:deploy --brand 被 deploy host/server 拒绝；品牌走 env MEDIASERVO_BRAND (2026-12-07) |
| PIT-282 | deploy sdk 的 complete 脏位取自 deploy 时 git 状态，先提交再 deploy (2026-12-07) |
| PIT-283 | host 发布包携带 build 机 identity.json → 站点 init 跳过、全站共用 device_id (2026-12-07) |
| PIT-284 | 别用 install-over 语义断言"不清旧"；先读 cmake STALE_GLOB/keep-manifest 清扫 (2026-12-07) |
| PIT-285 | 子仓 pre-commit 的 agents sync 重生成 AGENTS.md 但不自动暂存 → 提交记忆后生成层留脏 (2026-12-07) |
| PIT-286 | install(DIRECTORY) 依 mtime 跳过 → 目的地比源新则头文件树冻结（清单只写不读） (2026-12-08) |
| PIT-287 | 测试"测副本"而非生产实现 → 改坏生产代码测试仍绿（谓词副本 / id 生成器副本） (2026-12-08) |
| PIT-288 | 未实测就写进记忆的"根因"会误导后人；写记忆前必须能复现 (2026-12-08) |
| PIT-289 | 用 python/heredoc 做多行替换易整段吞错（删 typedef/丢声明/留孤儿注释）；改后必须立即编译 (2026-12-08) |
| PIT-290 | （占位）旧摘要：编辑器缓冲区把标识符改回 gen——先核磁盘再诊断 (2026-12-16 有意空缺，摘要见 d2bf8e9^) |
| PIT-291 | （占位）旧摘要：零回归须先 stash 对照基线——fake_drills 原有 2 红 (2026-12-16 有意空缺，摘要见 d2bf8e9^) |
| PIT-292 | （占位）旧摘要：tail/head 截断致仍红误判——以干净重跑与 git log 为准 (2026-12-16 有意空缺，摘要见 d2bf8e9^) |
| PIT-293 | （占位）旧摘要：裁决引用的 API 须先在代码证实——PcHandle::close 不存在 (2026-12-16 有意空缺，摘要见 d2bf8e9^) |
| PIT-294 | （占位）旧摘要：父仓 commit-anchor 前向锁——历史改写 fail-closed (2026-12-16 有意空缺，摘要见 d2bf8e9^) |
| PIT-295 | （占位）旧摘要：计数断言正则须容忍标题变体——`^## C45:` 漏无冒号 (2026-12-16 有意空缺，摘要见 d2bf8e9^) |
| PIT-296 | CUDA_HOME 被 PATH 式冒号追加污染 → webrtc-sys 探针静默丢掉 NVIDIA 硬编腿 (2026-12-09) |
| PIT-297 | dlopen 的依赖永不进 UND 符号——判"腿在不在"要看代码在场，不能用未定义符号计数否证 (2026-12-09) |
| PIT-298 | `cargo build -p mediaservo-field` 不产出 `libmediaservo_field.so`——那是 field-c 绑定的 cdylib (2026-12-09) |
| PIT-299 | cargo feature unification 跨 workspace 成员把 ffmpeg 拉回——`--bin` 不带 `-p` 就中招（PIT-303 的 feature 层同构） (2026-12-09) |
| PIT-300 | 手改 sync 管理的投影面必被下次 sync 覆盖——要改单一源（websearch 死条目复发） (2026-12-09) |
| PIT-301 | 跑二进制的探针要在它能启动的环境里跑——吞 stderr 把缺库误判成“外来二进制” (2026-12-09) |
| PIT-302 | 异步 API log-and-return-Ok 隐藏失败——deck Recorder::record() 缺后端仍返回成功 (2026-12-09) |
| PIT-303 | ffmpeg-sys 的 native-lib 沿依赖边广播——required-features 挡不住（原误编 PIT-290，2026-12-10 重编号解同号冲突） (2026-12-09) |
| PIT-304 | 改渲染就改了回读的前提——`ExecStart=` 加引号后 `strip_prefix("OXMGR_HOME=")` 当场失配 (2026-12-11) |
| PIT-305 | `oxmgr daemon` 常驻，`stop` 不杀它——日志句柄不放，临时树永远删不掉（假象是 `Directory not empty`） (2026-12-11) |
| PIT-306 | `systemctl start` 同步等 `ExecStartPost`——固定 sleep 判"启动失败"是假阴性；要 `--no-block` + 轮询 `Result` (2026-12-11) |
| PIT-307 | 打包路径主动 unset `CC/CXX` + PATH 钉 conda bin → C++ 桥接被 gcc 14 编，产物要 GLIBCXX_3.4.29；包内自带 libstdc++ 让它在构建机上"能跑" (2026-12-14) |
| PIT-308 | `install(CODE "...")` 块内：正则元字符、`\n`/`\t` 字面、括号紧邻转义引号、**连注释里的双引号**都会截断/炸掉生成脚本 (2026-12-14) |
| PIT-309 | `ldconfig` 在 `/usr/sbin`，sanitize 后的 PATH 不含它——裸调失败让"跳过系统库"过滤静默失效 (2026-12-14) |
| PIT-310 | `ldd` 闭包 + `LD_LIBRARY_PATH` 指向 pixi lib → 系统库也被解析进 env 并一起打包；过滤条件 = `ldconfig -p` 能解析 (2026-12-14) |
| PIT-311 | 门禁判据若依赖"将来可能做"的方案（静态嵌入），方案降级后判据永远红——常红门禁 = 训练所有人无视门禁 (2026-12-14) |
| PIT-312 | 检查用的编译器≠构建用的编译器——CMake configure 测 conda c++(14.4)，goods leg 用 /usr/bin/g++(10.5)，检查永远绿灯而构建照崩 (2026-12-14) |
| PIT-313 | 读计划先信状态头、不核对代码——"代码零改动"背后是 34 个已交付提交；brief 把真实进度报成"未开工" (2026-12-15) |
| PIT-314 | 裁决落账前未对照代码两端——"实例名展开"订阅一个总线上不存在的主题；发布端 role 是字面量 `capturer` (2026-12-15) |
| PIT-315 | 配置项"有定义/解析/校验/单测、零消费者"=静默失效——`slice_size_bytes`/`log_level`/`dropped`/`LOG_ROLES` 一次四个 (2026-12-15) |
| PIT-316 | e2e 脚本不进 CI 等于不存在；SKIP 分支让"进了 CI"变空壳——退出码 0 的三段跳过 (2026-12-15) |
| PIT-317 | 用户问"为什么这么久"——审计前没说清要花多久、为什么；长工具链必须先报预算与目的 (2026-12-15) |
| PIT-318 | Git 2.25.1 子模块 worktree 两坑——无 `--recurse-submodules`，普通 remove 拒删 (2026-12-16) |
| PIT-319 | 计划写死"硬门"但代码提前改 auto——FFI 能力探测成功不等于 B6-0 闭环；h264 auto 固定 software (2026-12-16) |
| PIT-320 | iceoryx2 service 静态配置冻结在创建时刻——改 buffer/borrowed 后 probe 与自己服务不兼容、旧残留报 Incompatible (2026-12-16) |
| PIT-321 | spawn 测试 panic 留下 host-capturer 子进程 + 机器高负载 → timing 帧数测试假失败 (2026-12-16) |
| PIT-322 | oxmgr --only 是白名单会停非白名单进程——apply 后健康检查必须按 expected 集合过滤 (2026-12-17) |
| PIT-323 | `/proc/<pid>/stat` 存活判断漏 Z/X 状态——子进程已被 SIGTERM 杀成 zombie 仍被等 5s 判"still alive" (2026-12-17) |
| PIT-324 | pidfd 必须每个 survivor 只 open 一次并复用 TERM→KILL；打开后还要复核身份 (2026-12-17) |
| PIT-325 | owner 状态探测只看 oxmgr 注册表会假 Idle——存活 family 进程必须同时算 Active (2026-12-17) |
| PIT-326 | 配置解析入口 grep 门只搜 turbofish 会漏 type-annotated `serde_yaml::from_str` 与 helper crate (2026-12-17) |
| PIT-327 | 剥离 `diag.runtime` 留下空 `diag: {}` → 首次 runtime-only 编辑改变静态指纹并触发 teardown (2026-12-17) |
| PIT-328 | brand env 不匹配让 residue list 报假 `(none)`——`MEDIASERVO_BRAND=msrtc` 才匹配真实 msrtc-capturer (2026-12-17) |
| PIT-329 | `residue clean` 无目标遇 Active/Unknown 曾返回拒绝 exit 1；裁决 C：无目标 exit 0 + WARN (2026-12-17) |
| PIT-330 | mcap::Writer 的 Drop 会自动 finish——模拟崩溃遗留 .tmp 的夹具直接 drop 会变成完整可读文件 (2026-12-17) |
| PIT-331 | oxmgr stop_timeout_secs 超时强杀仍返回 0——stop 契约必须靠耗时/残留判定 (2026-12-17) |
| PIT-332 | iceoryx2 服务清理窗口超过 5×5ms 固定重试——连续 server-diag 测试/快速重启报 SystemInFlux (2026-12-17) |
| PIT-333 | 测试二进制优先用 current_exe 同目录的旧 oxmgr，而不是 PATH 新版本 (2026-12-17) |
| PIT-334 | 临时在已有仓库目录里放测试配置后又 rm -rf 整个目录——误删 tracked 文件 (2026-12-17) |
| PIT-335 | MCP Python SDK 2.3.0 的 ToolError 会被包上一层前缀；精确错误 JSON 需直接返回 CallToolResult 并 override 未知工具 (2026-12-17) |
| PIT-336 | mcap Python 1.7 Writer.register_channel 无显式 id 参数——稀疏 channel id 需注入 pinned 私有字段并双向验证 (2026-12-17) |
| PIT-337 | mcap Python 流式校验必须显式调 breakup_chunk(validate_crc=True)；CRCValidationError 不是 McapError 且损坏 chunk 会级联噪声 (2026-12-17) |
| PIT-338 | MCP Python SDK 2.3.0 对非法 JSON 行静默丢弃、对 schema 失败返回 isError——协议错误需在接受层显式映射 (2026-12-17) |
| PIT-339 | 脚本化函数拆分把尾部调用同时留在两段——selftest 检查数 131 变 137；拆分后必须对照基线检查数 (2026-12-17) |
| PIT-340 | 读允许根并集若盲目包含写根 env，无效写根（如 /etc）会静默扩大读面 (2026-12-17) |
| PIT-341 | MCAP 消息字段有 uint 宽度上限；边界不校验会让越界值在 writer 打包时才报 struct.error 并误归 write_failed (2026-12-17) |
| PIT-342 | MCAP 无 schema JSON 通道 message_encoding 必须是 `json`；`application/json` 本地可读但 Foxglove 报错 (2026-12-17) |
| PIT-343 | Foxglove Log 面板只识别 `foxglove.Log`/ROS Log schema，不看 topic 名；无 schema 的 `/diag/log/*` 不显示 (2026-12-17) |
| PIT-344 | Foxglove Log 面板单 topic 无通配——per-role `/diag/log/<role>` 需 N 个面板；MCAP 应聚合到单 `/diag/log` 用 `name` 分 Namespace (2026-12-17) |
| PIT-345 | CC25 限制 telemetry/video/* 仅 Capture 角色可发布；共享 iceoryx2 环境会令 host-diag 订阅 attach 报 SystemInFlux (2026-12-18) |
| PIT-346 | 共享 iceoryx2 总线可用项目本地 config/iceoryx2.toml 隔离；官方 Foxglove Studio 2.9.0/网页版有账号登录墙 (2026-12-18) |
| PIT-347 | 随包预编译 FrameBus 工具携带构建机绝对 RUNPATH，目标机优先加载旧 libmediaservo_link.so 报 undefined symbol (2026-12-23) |
<!-- END:memory-index -->

## PIT-01: macOS -ObjC linker flag (2026-07-20)

**症状**: `cargo run --example webrtc_loopback_egui --features backend-webrtc-sys` 编译成功但运行崩溃:
```
NSInvalidArgumentException: -[__NSCFConstantString webrtc:: capitalizationStyle]: unrecognized selector sent to instance
```

**根因**: libwebrtc 内部使用 Objective-C categories (NSString+StdString)，macOS 链接器默认会 dead-strip 未被显式引用的 category 方法。`cxx` crate 的 ObjC++ bridge 同样依赖 category 方法。

**解法**: `.cargo/config.toml`:
```toml
[target.x86_64-apple-darwin]
rustflags = ["-C", "link-args=-ObjC -Wl,-no_compact_unwind"]

[target.aarch64-apple-darwin]
rustflags = ["-C", "link-args=-ObjC -Wl,-no_compact_unwind"]
```

`-ObjC` 强制链接器保留所有 ObjC categories，`-no_compact_unwind` 修复 libwebrtc 中 zero-size C++ exception frames 的兼容性问题。

**来源**: webrtc-kit 的 `.cargo/config.toml`。

## PIT-02: webrtc-sys build hangs on macOS without explicit target (2026-07-20)

**症状**: `cargo check --features backend-webrtc-sys` 在 webrtc-sys crate resolution 阶段挂起/超时。

**根因**: webrtc-sys build.rs 触发 libwebrtc 预编译二进制下载 (~200MB)，首次下载耗时较长。在某些网络环境下超时。

**解法**: 
1. 确保网络畅通，首次构建容忍 5-10 分钟
2. 考虑为 CI 添加 `--target` 显式指定
3. 使用 stub backend (`cargo check` 无 features) 快速迭代

## PIT-03: cxx::SharedPtr borrow checker constraints (2026-07-20)

**症状**: webrtc-sys 类型为 `cxx::SharedPtr<T>`，不能跨线程自由传递，需要 `impl_thread_safety!` 宏标记 Send+Sync。

**解法**: webrtc-sys 已通过 `impl_thread_safety!` 标记 PeerConnection/PeerConnectionFactory/DataChannel/SessionDescription 为 Send+Sync。callback-based API 的 ctx 使用 `Box<PeerContext(Box<dyn Any+Send>)>` 传递状态跨 FFI 边界。

## PIT-04: webrtc-rs + webrtc-sys mutual exclusion must be compile_error! (2026-07-20)

**症状**: 同时启用 `backend-webrtc-rs` 和 `backend-webrtc-sys` features 导致 type alias 冲突（两个 backend 都声明 `ActivePc`）。

**解法**: `backend/mod.rs` 中:
```rust
#[cfg(all(feature = "backend-webrtc-rs", feature = "backend-webrtc-sys"))]
compile_error!("Only one backend can be enabled at a time.");
```

## PIT-05: egui example compilation requires full dependency tree (2026-07-20)

**症状**: `backend-webrtc-sys` feature 下 egui 示例需要 eframe/egui 完整编译（40+ crates, ~10 分钟）。

**解法**: 接受首次编译时间。后续增量编译仅需 1-2 分钟。

## PIT-06: SFU 消息字段名必须 snake_case (2026-07-28)

**症状**: 浏览器 SFU client 发送 `CreateWebRtcTransport` 后 server 无响应或返回错误。

**根因**: Rust serde 默认使用 snake_case 序列化。浏览器发送 camelCase (`createWebRtcTransport`) 不匹配。

**解法**: 浏览器端所有 SFU 消息 type 使用 snake_case：`create_web_rtc_transport`, `connect_web_rtc_transport`, `produce`, `consume`。

## PIT-07: SFU ConnectWebRtcTransport 必须实际调用 mediasoup API (2026-07-28)

**症状**: 浏览器 SFU transport 创建成功，但 WebRTC 连接失败（"Signal Lost"），video readyState=0。

**根因**: `handle_sfu_message` 中 ConnectWebRtcTransport 只记录日志返回 "transport_connected"，未调用 mediasoup 的 `transport.connect(dtls_parameters)` API。DTLS/ICE 实际连接未完成。

**解法**: ConnectWebRtcTransport 处理中必须调用 `sfu.connect_transport(room_id, peer_id, transport_id, dtls_params)` 执行真正的 mediasoup transport 连接。

## PIT-08: SFU 消息必须包含 peer_id 字段 (2026-07-28)

**症状**: Server 收到 SFU 消息但无法路由到正确的 transport。

**根因**: 浏览器 sfu-client 发送消息时缺少 `peer_id` 字段，server 端用 peer_id 做 transport 查找。

**解法**: 所有 SFU 消息必须包含 `peer_id` 字段，格式为 `{room_id}-{role}`（如 `test-room-consumer`）。

## PIT-09: 不允许未经用户同意的架构回退 (2026-07-28)

**症状**: Agent 在 SFU 实现遇到困难时自行回退到 P2P 方案。

**根因**: 用户明确要求 SFU 架构，Agent 不应私自做架构决策。

**解法**: 已写入 `.agents/rules/common/edit-safety.md`：任何架构变更（包括回退）必须经用户明确同意。

## PIT-10: 全局配置中的硬编码 API Key 存在泄露风险 (2026-07-28)

**症状**: `~/.config/opencode/opencode.jsonc` 第 10 行 apiKey 为明文 `sk-...`。屏幕共享、配置文件分享、git 操作不当均可导致泄露。

**根因**: OpenCode 全局 config 中 provider 的 apiKey 字段直接填入了明文密钥。

**解法**: 使用 OpenCode 环境变量插值语法 `"apiKey": "{env:NEW_API_KEY}"`，密钥存入 `~/.bashrc` 或密钥管理器。
**注意**: 当前用户选择保持现状（内网环境），但如需外部部署/代码分享时必须迁移。

## PIT-11: mediasoup-sys 0.13.0 与 meson >=0.64 buildtype 参数冲突 (2026-07-28)

**症状**: `cargo check -p audemsp-server --features sfu-mediasoup` 失败：
`ERROR: Got argument buildtype as both -Dbuildtype and --buildtype. Pick one.`

**根因**: mediasoup-sys 0.13.0 的 `tasks.py` 在 meson setup 命令中同时传入 `--buildtype debug`（命令行参数），而 `meson.build` 的 `default_options` 也设置了 `buildtype=release`。meson >=0.64 拒绝重复的 buildtype 参数。

**解法**: 项目级 `scripts/cargo-sfu.sh` wrapper 脚本，在每次 cargo 调用前自动：
1. 设置 `MESON` 环境变量指向 pixi 环境的 meson（避免 tasks.py pip-install 自己的 meson）
2. `sed -i` 移除 tasks.py 中的 `--buildtype` 参数（幂等操作）
3. 清除 mediasoup-sys 的构建缓存

**验证**: `pixi run check` 或 `bash check.sh` 不应再报 buildtype 错误。

## PIT-12: MESON 环境变量必须指定绝对路径 (2026-07-28)

**症状**: 设置 `MESON=meson` 后，mediasoup-sys 仍使用自己 pip 装的 meson。

**根因**: `tasks.py` 第 118 行 `if os.path.isfile(MESON): return` 检查 meson 文件是否存在。相对路径 `meson` 在 os.path.isfile() 中可能解析失败（工作目录不在 PATH 可解析的范围）。

**解法**: 必须用绝对路径：`MESON="$(pixi run -- which meson)"` 或 `MESON=$CONDA_PREFIX/bin/meson`。

**验证**: gradle tasks.py 输出中 meson 路径应为 `.../.pixi/envs/default/bin/meson`，而非 `.../pip_meson_ninja/bin/meson`。

## PIT-13: cargo clean -p 不清除构建脚本的 OUT_DIR (2026-07-28)

**症状**: `cargo clean -p mediasoup-sys` 后重新编译，构建脚本 hash 不变，仍使用缓存输出。

**根因**: `cargo clean -p` 只清除包的 target 产物，不删除 `target/debug/build/<pkg>-*/`（构建脚本的 OUT_DIR）。构建脚本的 stdout/stderr 被 cargo 缓存，跳过重新执行。

**解法**: 修改 build.rs 或改变环境变量后，需手动清除构建脚本缓存：
`rm -rf target/debug/build/mediasoup-sys-*`

**验证**: 清除后重新编译，构建脚本 hash 应改变。

## PIT-14: GitHub 在国内网络下 HTTP/2 被干扰 + 直连超时 (2026-07-28)

**症状**: `curl` 下载 GitHub release 报 `HTTP/2 stream 0 was not closed cleanly: PROTOCOL_ERROR (err 1)` 和 `SSL connection timeout (err 28)`。

**根因**: GitHub 的 HTTP/2 协议在某些网络环境下被中间设备干扰；直连 GitHub 延迟高、不稳定。

**解法**:
1. `curl --http1.1` 强制 HTTP/1.1，绕过 HTTP/2 干扰
2. ~~GitHub 镜像回落：`mirror.ghproxy.com` 或 `ghproxy.net`~~ **已修订 (2026-08-03)**：`mirror.ghproxy.com` 已停运（原项目 2024 年终止，curl 实测连接失败 000），脚本回退需换 `gh-proxy.com` 或从 conda 镜像安装（pixi 在 conda-forge 有包）
3. 代理：`export HTTPS_PROXY=http://127.0.0.1:7890`

## PIT-15: pixi 版本不应硬编码，Gitee 私人镜像不可靠 (2026-07-28)

**症状**: `bootstrap.sh` 卡在 "Installing pixi 0.67.2..."，Gitee 镜像 `gitee.com/chengxuewen-github/pixi` 下载失败。

**根因**: 旧版 PIXI_VERSION=0.67.2 可能已从 GitHub releases 清理；私人 Gitee 镜像仓库可能失效或不存在。

**解法**:
1. 默认 `PIXI_VERSION=latest`，使用官方 `pixi.sh/install.sh`
2. 指定版本时用 `PIXI_VERSION=x.y.z` 环境变量覆盖
3. ~~不用私人镜像，用 `mirror.ghproxy.com`（公共服务）~~ **已修订 (2026-08-03)**：ghproxy.com 已停运（见 PIT-14），pixi 安装回退改为 `gh-proxy.com` 或 conda-forge 安装
4. 下载的 tarball 缓存到 `.pixi-cache/downloads/` 复用
**注意**: 当前用户选择保持现状（内网环境），但如需外部部署/代码分享时必须迁移。

## PIT-16: pixi tasks 不认 `bash scripts/...` 或 `./scripts/...` 语法 (2026-07-29)

**症状**: pixi.toml tasks 中 `check = "bash scripts/cargo-sfu.sh ..."` 报 `expected a version specifier`，`./scripts/cargo-sfu.sh` 报 `it seems you're trying to add a path dependency`。

**根因**: pixi 解析 task value 时，`bash` 被识别为包名（dependency），`./` 被识别为路径依赖（path key）。两者都不被识别为命令。

**解法**: 脚本不可用 `bash` 前缀或 `./` 前缀。使用 `sh -c 'scripts/...'` 语法或让脚本可执行后直接调用。

**验证**: `pixi run check` 无 `expected a version specifier` 错误。

## PIT-17: conda-forge `clang` 包不提供 `libclang.so` (2026-07-29)

**症状**: `bindgen` 报 `Unable to find libclang: couldn't find any valid shared libraries matching: ['libclang.so']`。

**根因**: conda-forge 的 `clang` 包只提供编译器和 `libclang-cpp.so`（C++ API），`libclang.so`（C API）需要单独安装 `libclang` 包。

**解法**: pixi.toml 添加 `libclang = ">=15,<20"` 依赖。如仍有问题，`ln -sf libclang.so.N .pixi/envs/default/lib/libclang.so`。

**验证**: `find .pixi/envs/default -name libclang.so -type f` 存在。

## PIT-18: mediasoup tasks.py 覆盖 NINJA 环境变量 (2026-07-29)

**症状**: 设了 `NINJA` 环境变量指向 pixi 的 ninja，但 meson 仍报 `Could not detect Ninja v1.8.2 or newer`。

**根因**: tasks.py 第 82 行 `os.environ["NINJA"] = f"{PIP_MESON_NINJA_DIR}/bin/ninja"` 硬覆盖 NINJA，指向 pip 安装的路径（不存在）。

**解法**: cargo-sfu.sh 中用 `sed` 替换 NINJA 赋值为 pixi 路径。

**验证**: meson 日志中 ninja 路径应为 `.pixi/envs/default/bin/ninja`。

## PIT-19: sandbox 网络限制 — GitHub/OpenSSL 不可达 (2026-07-29)

**症状**: `curl https://github.com` 超时，`curl https://openssl.org` 超时。mediasoup meson 构建需下载 openssl 源码。

**根因**: OpenCode 沙箱只允许 npm registry 端口，GitHub 和其他站点被阻断。

**解法**: 读取 `~/.bashrc` 中的代理设置 (`http_proxy/https_proxy`)，在 pixi-shell.sh 中自动加载。

**验证**: `curl -I https://github.com` 在 pixi 环境中返回 200。

## PIT-20: 代理配置不应硬编码 (2026-07-29)

**症状**: pixi.toml activation 中硬编码 `http_proxy = "http://192.168.100.47:7897"`。

**根因**: 代理地址在不同环境不同（公司/家庭/CI），硬编码会导致跨环境失败。

**解法**: pixi-shell.sh 运行时从 `~/.bashrc` 读取 `export http_proxy=` 行，`eval` 注入。

**验证**: 重启 shell 后 `echo $http_proxy` 应有值。

## PIT-21: 不应修改依赖库源码 (2026-07-29)

**症状**: 尝试用 `sed` 修改 `~/.cargo/registry/src/.../mediasoup-sys-*/tasks.py` 和 `meson.build`。

**根因**: 用户明确要求不要修改依赖库源码/配置。tasks.py 的 patch 属于可接受的构建 wrapper，但 meson.build 不可。

**解法**: 只通过构建 wrapper 脚本（cargo-sfu.sh）修补 tasks.py，不触碰 meson.build。

**验证**: 无 meson.build 修改痕迹。

## PIT-22: pixi 不在 PATH 中，必须用绝对路径 (2026-07-29)

**症状**: `pixi run check` 报 `pixi: 未找到命令`，但 `~/.pixi/bin/pixi` 存在。

**根因**: pixi 安装在 `~/.pixi/bin/` 但未加入 shell PATH。VS Code 终端、脚本、子进程默认不继承用户 shell 的 PATH 配置。

**解法**: 始终使用绝对路径 `~/.pixi/bin/pixi run ...`，或在脚本中 `export PATH="$HOME/.pixi/bin:$PATH"`。

**验证**: `~/.pixi/bin/pixi --version` 返回版本号。

## PIT-23: Admin Dashboard 必须先构建再编译 server (2026-07-30)

**症状**: `curl http://localhost:9800/admin` 返回 `<html><h1>SPA not built</h1></html>`，HTTP 200 但内容是 fallback。

**根因**: `static_files.rs` 使用 `env!("ADMIN_DIST_DIR")` 编译时确定路径。如果 server 先编译、dashboard 后构建，二进制中的路径指向不存在的目录。

**解法**: 必须先 `pnpm build:admin`，再 `cargo build -p audemsp-server --features sfu-mediasoup`。顺序不可颠倒。

**验证**: `curl -s http://localhost:9800/admin | grep 'AUDEMSP Admin'` 应返回完整 HTML。

## PIT-24: TypeScript 编辑后必须立即 typecheck (2026-07-30)

**症状**: `npx tsc --noEmit` 报大量语法错误（孤立行、重复代码、缺少括号）。

**根因**: 多次 `edit` 工具修改同一文件后，遗留了重复/孤立的代码行。每次 edit 只验证单次变更，未验证累积效果。

**解法**: 每次对 `.ts/.tsx` 文件执行 `edit` 后，立即运行 `npx tsc --noEmit` 验证。发现错误立即修复，不累积。

**验证**: `cd www/apps/admin && npx tsc --noEmit` 无输出（无错误）。

## PIT-25: mediasoup RouterOptions::default() 创建空 codec 列表 (2026-07-30)

**症状**: `produce()` 返回 "Unsupported codec [mime_type:Video(Vp8), payloadType:100]"。

**根因**: `RouterOptions::default()` 创建 `media_codecs: vec![]`。mediasoup 不提供默认 codec 列表——必须显式配置。

**解法**: 创建 `default_router_options()` 函数，包含 Opus + VP8 + H264 三个 codec。所有 Router 创建必须使用此函数而非 `RouterOptions::default()`。

**验证**: `cargo test -p audemsp-server --features sfu-mediasoup -- e2e_sfu_consume_pipeline` 通过。

## PIT-26: signaling.rs SFU 消息中 peer_id 不一致导致 "Peer not found" (2026-07-30)

**症状**: Produce 返回 "Peer not found in room"，但 CreateWebRtcTransport 刚成功创建了 peer。

**根因**: `CreateWebRtcTransport` 使用消息中的 `peer_id`（如 "host"），但 `Produce`/`ConnectWebRtcTransport` 使用 session 的 `relay_peer_id`（UUID）。两者不一致导致 SFU 找不到 peer。

**解法**: `handle_sfu_message` 中所有 SFU 操作统一使用 session 的 `peer_id`（函数参数），忽略消息中的 `peer_id` 字段。

**验证**: `cargo test -p audemsp-server --features sfu-mediasoup -- e2e_sfu_consume_pipeline` 通过。
---

---

## PIT-27: sfu-mediasoup feature 改变 test helper 函数签名 (2026-07-30)

**症状**: `cargo test --features sfu-mediasoup` 编译失败："this function takes 3 arguments but 2 arguments were supplied"。

**根因**: `SignalingServer::new` 在 `sfu-mediasoup` feature 下需要额外的 `Arc<SfuManager>` 参数。`AdminState` 需要 `sfu_manager` 字段。测试代码没有 cfg 条件编译。

**解法**: 使用 `#[cfg(feature = "sfu-mediasoup")]` 和 `#[cfg(not(feature = "sfu-mediasoup"))]` 两个版本的 test helper。async 版本调用 `SfuManager::new().await.unwrap()`。

**验证**: `cargo test -p audemsp-server --features sfu-mediasoup` 编译通过。

## PIT-28: mediasoup RtpCodecParameters 是 untagged enum (2026-07-30)

**症状**: `produce()` 返回 "Invalid RTP parameters: data did not match any variant of untagged enum RtpCodecParameters"。

**根因**: `RtpCodecParameters` 在 mediasoup-rs 中是 `#[serde(untagged)]` enum，有 `Audio` 和 `Video` 两个变体。每个变体需要特定字段：`mimeType`、`payloadType`、`clockRate`（Video 不需要 `channels`）。缺少任何字段或多余字段都会导致反序列化失败。

**解法**: 参考 mediasoup 官方测试（`rust/tests/integration/producer.rs`）构造正确的 JSON：
```json
{"mid": "0", "codecs": [{"mimeType": "video/VP8", "payloadType": 100, "clockRate": 90000}], "headerExtensions": [], "encodings": [{"ssrc": 12345}], "rtcp": {"reducedSize": true}}
```
注意：`payloadType` 必须匹配 Router 的 codec 列表中的值。

**验证**: `cargo test -p audemsp-server --features sfu-mediasoup -- e2e_sfu_consume_pipeline` 通过。

## PIT-29: SDP BUNDLE MID 必须与 a=mid 匹配 (2026-07-30)

**症状**: `setRemoteDescription` 失败："A BUNDLE group contains a MID='video' matching no m= section"。

**根因**: `a=group:BUNDLE video audio` 声明了 `video` 和 `audio` 作为 MID，但各媒体段使用 `a=mid:0` 和 `a=mid:1`，命名不匹配。

**解法**: `a=mid:` 值必须与 `a=group:BUNDLE` 中声明的 MID 一致。改为 `a=mid:video` 和 `a=mid:audio`。

**验证**: Playwright 测试中 `setRemoteDescription` 不再报错。

## PIT-30: Consumer 可能错过 NewProducer 广播（late-joiner）(2026-07-30)

**症状**: Consumer 连接后从未收到 `new_producer` 消息，不发 `consume`，无视频流。

**根因**: `NewProducer` 通过 broadcast channel 一次发送。Consumer 在 Host produce 之后才连接时，已经错过了广播。

**解法**: 1) Server 在 Consumer 进入 forward loop 时调用 `list_producers()` 查询已有 producer，主动发送 `NewProducer`。2) Browser 端需要排队 pending producer（`new_producer` 可能在 `web_rtc_transport_created` 之前到达，此时 `transportId` 未设置）。

**验证**: `cargo test -p audemsp-server --features sfu-mediasoup -- e2e_sfu` 通过。

## 参见

- [conventions.md](conventions.md) — 开发约定与约束
- [decisions.md](decisions.md) — 架构决策记录
- [status.md](status.md) — 项目状态与进度

## PIT-31: Docker Hub 不可达 — daemon 需独立代理配置 (2026-07-31)

**症状**: `docker run --rm hello-world` 报 `failed to resolve reference "docker.io/library/hello-world"` / `dial tcp 157.240.2.50:443: i/o timeout`。curl 测试镜像源返回 200 但 docker pull 仍失败。

**根因**: 国内网络 Docker Hub 被墙。用户 shell 的 `http_proxy` 环境变量**不影响 docker daemon**（daemon 是 systemd 服务，独立进程）。curl 走用户代理成功，daemon 直连超时。

**解法**: 双重配置：
1. 镜像加速器 `/etc/docker/daemon.json` (registry-mirrors)
2. daemon 代理 `/etc/systemd/system/docker.service.d/proxy.conf` (HTTP_PROXY/HTTPS_PROXY/NO_PROXY) → `systemctl daemon-reload && systemctl restart docker`

**验证**: `docker run --rm hello-world` 返回 "Hello from Docker!"。

## PIT-32: docker compose `image:` + `build:` 同存反模式 (2026-07-31)

**症状**: 配置 `image: ghcr.io/...` + `build: target: dev` 后，`docker compose up` 仍本地构建而非拉取预编译镜像。

**根因**: Compose 同时存在 `build:` 和 `image:` 时，**始终执行 build**，`image:` 只作为构建产物的 tag。预编译镜像永远不会被拉取。

**解法**: 分离 compose 文件：`docker-compose.yml`（生产，仅 `image:`） + `docker-compose.dev.yml`（开发，仅 `build:`）。OpenVidu 同此模式。

**验证**: `docker compose pull && docker compose up -d` 应直接拉取镜像（<30s 启动）。

## PIT-33: mediasoup-sys flatbuffers subproject 构建失败 (2026-07-31)

**症状**: `cargo check -p audemsp-server --features sfu-mediasoup` 报 `ERROR: Subproject flatbuffers is buildable: NO` / `Subproject exists but has no meson.build file`。手动解压 flatbuffers tar.gz 后仍无 meson.build。

**根因**: flatbuffers 的 meson.build 来自 wrapdb.mesonbuild.com 的 patch zip（`flatbuffers_24.3.25-1_patch.zip`），wrapdb 不可达时 patch 下载失败。flatbuffers 源码 tarball 本身只有 CMake，无 meson.build。

**解法**: 无法本地补救（patch 必须从 wrapdb 下载）。走 Docker 统一构建（C13）——镜像内预装依赖或使用层缓存。排查时 `find target -name "meson.build"` 确认缺失，不要反复重试原生构建。

**验证**: Docker 构建成功（`docker compose -f docker-compose.dev.yml build`）。

## PIT-34: 子代理完成声明不可信 — 必须验证产物 (2026-07-31)

**症状**: P1b 子代理声称 "docker-compose.dev.yml created"，实际文件**不存在**；生产 docker-compose.yml 还丢了 environment 字段。若直接信完成声明继续，CI 会失败。

**根因**: 子代理响应截断或声称提前（"Good. Now let me create..." 后即返回）。完成声明 ≠ 产物落盘。

**解法**: 编排者必须验证实际产物：`cat` 文件存在性 + `docker compose config` 校验 + grep 关键字段。验证失败 → resume session 修复。

**验证**: `ls docker-compose.dev.yml && grep environment docker-compose.yml`。

## PIT-35: 参考文档子代理幻觉 — 事实核查必要 (2026-07-31)

**症状**: OpenVidu 参考文档 openvidu-deployment.md 写入不存在的容器（Kurento/Coturn/Kibana/PostgreSQL）、错误描述 LiveKit 为"单独服务"、错误记录 ghcr.io。

**根因**: 子代理基于推测补全未知细节，未严格对照上游仓库实际文件。参考文档生成后未做事实核查。

**解法**: 生成参考文档后必须对照上游源码核查事实（容器清单、镜像注册表、端口、数据库）。发现错误 → 修正文档（本轮修正 4 处）。核查时以仓库实际 docker-compose.yaml 为准，不信二手描述。

**验证**: `grep -i "kurento\|coturn" openvidu-deployment.md` 应为空。

## PIT-36: Docker builder dummy→COPY 层 mtime 坑 — cargo fingerprint 误判源码未变 (2026-08-03)

**症状**: `docker build --target builder` 最终构建报 `cannot find protocol in audemsp_common` + `str::clone` 系列连锁错误，但源码明显正确（grep 确认 pub mod protocol 存在）。

**根因**: Dockerfile 模式「dummy src 编译依赖 → `rm -rf crates/*/src` → `COPY . .` 真实源码 → 最终构建」。**COPY 保留宿主文件 mtime**，宿主 .rs 文件 mtime 早于 dummy 构建时间 → cargo fingerprint 按 mtime 判断源码未变更 → 链接 dummy 阶段编译的**空 common rlib** → 连锁类型错误。

**解法**: COPY . . 之后、最终构建之前 touch 源码更新 mtime：
```dockerfile
COPY . .
RUN find crates -name '*.rs' -exec touch {} +
RUN cargo build --release --bin audemsp-server --features sfu-mediasoup
```

**验证**: 最终构建输出显示 `Compiling audemsp-common`（真实重编）而非跳过。

## PIT-37: cargo fetch 要求全部 workspace member 有 targets + [[example]] 文件 (2026-08-03)

**症状**: manifests-first 模式的 `cargo fetch` 报 `no targets specified in the manifest`（缺 src 的 member）或 `can't find square-gen-egui example`（声明了 [[example]] 的 crate 缺 examples/ 文件）。

**根因**: cargo fetch 解析 workspace 时**检查所有 member 的 manifest targets 完整性**（非仅构建目标）。`[[example]]` 显式声明（如 audemsp-media 的 square-gen-egui/viewer/square-gen）会校验文件存在性；自动发现的 examples/*.rs 不校验。

**解法**: dummy 阶段全建：所有 member `touch src/lib.rs`（bin crate 建 main.rs）+ 显式声明的 example 文件 `touch`。builder 与 dev 两处都需。

**验证**: `docker build --target builder` 通过 fetch 阶段。

## PIT-38: 容器内进程代理不继承 daemon 代理 — mediasoup wrapdb 超时 (2026-08-03)

**症状**: 容器内 mediasoup-sys meson 构建报 `WrapDB connection failed to https://wrapdb.mesonbuild.com/v2/openssl_3.0.8-3/get_patch ... timed out`；tasks.py pip 装 meson 报 pypi.org ReadTimeout。

**根因**: Docker daemon 代理（systemd proxy.conf，PIT-31）**只影响 daemon 拉镜像**，不传递给容器内进程。容器内 mediasoup-sys build script 的 python urllib/pip 直连 wrapdb.mesonbuild.com / pypi.org → 国内超时（PIT-33 根因复现）。

**解法**: 构建期代理经 build-arg 显式传入（PIT-20 不硬编码）：
```dockerfile
ARG HTTP_PROXY
ARG HTTPS_PROXY
ENV HTTP_PROXY=${HTTP_PROXY:-} HTTPS_PROXY=${HTTPS_PROXY:-}
```
compose build args 从宿主环境读：`HTTP_PROXY: ${http_proxy:-}`。pip 另加 `PIP_INDEX_URL=https://pypi.tuna.tsinghua.edu.cn/simple`（tasks.py 的 pip 调用生效，不改依赖源码）。

**⚠️ 修复必须双路径（2026-08-03 补充）**: build 阶段（Dockerfile ARG/ENV）**和** run 阶段（compose `environment:`）都要传代理——`docker compose run server cargo check` 容器内编译 mediasoup-sys 同样需要。只修 build 路径，docker-cargo.sh 第二步仍会 wrapdb 超时。

**验证**: meson 日志显示 wrapdb patch 下载成功；`Failed to build libmediasoup-worker` 消失；`scripts/docker-cargo.sh check -p audemsp-server --features sfu-mediasoup` EXIT 0。

**验证**: meson 日志显示 wrapdb patch 下载成功；`Failed to build libmediasoup-worker` 消失。

## PIT-39: audemsp-server 从未被真实编译 — Docker dev 链路历史故障 (2026-08-03)

**症状**: 冒烟构建暴露 main.rs:75 `if/else 类型不一致`（String vs &str）——任何真实编译都会报的错。

**根因**: Docker dev 链路**历史上从未成功运行过**，故障链：docker-cargo.sh 服务名 `dev` 不存在（必失败）→ C13 的 check-server 从未生效 → devcontainer 指向生产 compose（无工具链）→ builder dummy→COPY mtime 坑（PIT-36）→ CI 构建从未产出真实二进制。多个独立 bug 相互掩盖，导致 server 真实源码从未被编译验证。

**解法**: 逐一修复（D208 本周项 4/6 + PIT-36/37/38），冒烟构建作为最终验证。**教训**: 声称"构建通过"的 CI 需抽查产物真实性（C14）；服务名/路径类 bug 长期静默是因为失败路径从未被触发。

**验证**: `docker build --target builder` EXIT 0 + runtime 容器 health 200。

## PIT-40: team-mode 成员模型配额耗尽后回退 session 挂起 — 需 kill + 独立任务重试 (2026-08-03)

**症状**: doc-review-team 的 tech-reviewer 在首次会话因 `token-plan 1-week quota exhausted` 失败后自动重试到回退模型，但新 session 持续 1h12m **无任何产出**（其他 3 个成员 2-4 min 完成），发消息唤醒（2 次）无响应。

**根因**: 团队成员的模型配额耗尽（1 周额度）→ 重试机制创建回退 session，但该 session 挂起（idle + unread 消息不被处理）。团队消息队列无法唤醒死 session。

**解法**: 不再等待 → `team_shutdown_request` + `team_approve_shutdown` 终止死成员 → 用独立 `task(category=..., run_in_background=true)` 以干净上下文重试（本案例 4m41s 完成同等工作）。**团队成员不响应时不要无限等待，5 min 无产出即 kill 换独立任务**。

**验证**: 独立任务完成（bg_20e704a5 4m41s EXIT 正常）；审核报告交付。

## PIT-41: 批量 edit 多个 replace 操作覆盖相邻结构 — 提交后必须立即跑配置验证 (2026-08-03)

**症状**: 修改 docker-compose.yml 时，edits 数组第二个操作（删 volumes 段）误把 proxy 服务整体替换掉，`docker compose config` 报 `services.proxy must be a mapping`。若未验证直接提交会破坏生产部署。

**根因**: 批量 edits 数组内多个 replace 操作引用相邻区域时，边界行号/内容易错位（一个操作覆盖了另一个操作的保留区域）。edit 工具按原始快照应用，操作间不互相校验。

**解法**: 每次 edit 调用后**立即跑对应格式验证**：YAML → `docker compose config --quiet`；shell → `bash -n`；Rust → `cargo check`。发现破坏 → 重读文件恢复。本案例通过 config 验证发现并修复（proxy 服务完整恢复）。

**验证**: `docker compose -f docker-compose.yml config --quiet` EXIT 0 + `--services` 输出 server/proxy。

## PIT-42: （占位）原条目从未写入、无代码引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，audit r42 H2）
## PIT-45: ~~webrtc-sys (livekit) Linux gathering 失效~~ — 已推翻 (2026-08-04)

> **❌ 已修订 (2026-08-04)**：此结论**不成立**——真根因是应用层 SDP 构造 bug（candidate 行位置，见 PIT-46）。libwebrtc gathering 实际正常（strace 证明）。测试套件不验证真实连接的观察仍有效（PIT-50 方法论）。

**症状**: Host（backend-webrtc-sys）连接 mediasoup SFU 时 ICE/DTLS 30s 超时；tcpdump 显示 0 STUN 包；answer SDP 无 a=candidate 行；on_ice_gathering_change/on_ice_candidate/on_ice_connection_state_change 回调**零触发**（连 Gathering/Complete 都没有）。容器（bridge/host 网络）与**本机原生桌面**（真实网卡 192.168.2.127）一致失败。

**根因**: webrtc-sys 0.3.39/0.3.41（livekit/rust-sdks 的 libwebrtc 预编译包）在 Linux 上 **gathering 永不启动**（libwebrtc 从未调用 OnIceGatheringChange——C++ 转发与 observer 注册均正常，排除应用层）。上游测试套件**从未验证过真实 ICE 连接**：loopback/media_frame_e2e 测试只交换 SDP 不等待 connected、不断言对端收帧（CountingSink 无断言）——"测试全过"≠"ICE 可用"。LiveKit 服务器端用 Go pion（go.mod 实证），webrtc-sys 仅用于客户端 SDK（Linux 目标=桌面），容器/无头场景无任何成功先例；官方 C++ 客户端（libmediasoupclient）Linux CI 亦被禁用。

**解法**: ① 应用层无法修复（库层运行时问题），向 livekit/rust-sdks 报 issue（附证据链）；② 容器/无头环境验证改用 `backend-webrtc-rs`（纯 Rust ICE，pion 同类路线）；③ 车端 Ubuntu 桌面可再试 webrtc-sys 更新版或真实设备验证。

**验证**: 升级 webrtc-sys 0.3.41 后重跑仍超时（2026-08-04 实测）——版本升级无效。

## PIT-44: mediasoup WebRtcServer listen 0.0.0.0 必须设 announced_address (2026-08-04)

**症状**: SFU transport 候选公告 0.0.0.0:20000，对端 ICE 0 包（tcpdump）——Linux 内核把发往 0.0.0.0 的 UDP 路由到 **loopback**（`ip route get 0.0.0.0` → `local ... dev lo` 实证），STUN 永远到不了 mediasoup。

**根因**: WebRtcServerOptions ListenInfo `ip: 0.0.0.0` + `announced_address: None` 违反 mediasoup 官方要求（"0.0.0.0 必须配 announcedAddress"）；`expose_internal_ip: true` 仅在 announced_address 非空时生效（worker 源码 WebRtcTransport.cpp else 分支）。mediasoup 维护者明确不校验 0.0.0.0（issue #717），仅文档约束。

**解法**: 容器场景启动时探测本机 IP（零依赖 UDP connect 技巧）作 announced_address；生产按 mediasoup F.A.Q. 配方 `0.0.0.0` + `announcedAddress: 公网/可达 IP`。
```rust
fn detect_local_ip() -> String {
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = socket.local_addr() { return addr.ip().to_string(); }
        }
    }
    "0.0.0.0".to_string()
}
```

**验证**: 修复后 transport 候选为 172.18.0.2:20000（remote SDP 打印确认）。

## PIT-43: webrtc-sys on_ice_candidate 回调空桩 (2026-08-04)

**症状**: webrtc_sys.rs:625 `fn on_ice_candidate(&self, _) {}`——本地候选被静默丢弃，P2P relay 路径无法 trickle，且掩盖本地收集状态（无法区分"无候选"与"回调丢失"）。

**根因**: 封装层空实现（livekit 客户端走完整回调转发，audemsp-webrtc 未实现）。

**解法**: 至少记录日志（已实现 tracing::debug + gathering 状态日志）；P2P 路径需完整转发到 ObserverCallbacks。

**验证**: RUST_LOG=debug 可观察 ICE gathering/candidate 事件。

## PIT-46: SDP a=candidate 行必须在 m= 行之后（media section 内）— webrtc-sys "Linux gathering 失效"真根因 (2026-08-04)

**症状**: Host（webrtc-sys）连 mediasoup SFU 30s ICE 超时、tcpdump 0 STUN、answer 无候选行、所有 observer 回调零触发——容器（bridge/host 网络）与原生桌面一致失败。曾被误判为"webrtc-sys 库层 Linux gathering 失效"（PIT-45，已推翻）。

**根因**: Host 手工构造 remote SDP 时把 `a=candidate:...` 放在 `m=video` **之前**（会话级）——SDP 规范中 candidate 属性必须属于 media section（m= 行之后）→ libwebrtc 忽略会话级 candidate → **remote candidate 从未被接受** → ICE 无对端可 ping（0 STUN）+ P2PTransportChannel 未进入连接阶段（无内部日志）。strace 证明 libwebrtc 实际正常枚举接口（netlink RTM_GETLINK）并 bind UDP socket（gathering 在工作）——问题纯在应用层 SDP 构造。

**解法**: candidate 行移到 m= 行之后（media section 内）：
```
m=video 7 UDP/TLS/RTP/SAVPF 101
c=IN IP4 172.18.0.2
a=mid:video
a=candidate:udpcandidate 1 UDP 1076302079 172.18.0.2 20000 typ host
a=end-of-candidates
```
修复后 ICE 秒连（Checking→Connected→Completed）+ Produce 发送成功。

**验证**: 修复后 Host 日志 `SFU ICE state: Connected` + `Produce (Video) sent` + server 侧 `OnIceServerCompleted() | ICE completed`。

## PIT-47: WebSocket 子协议认证 — RFC 6455 token 禁止空格，JWT 必须纯子协议 (2026-08-04)

**症状**: 浏览器 sfu-client 连 server /ws 反复失败：先 "Failed to construct WebSocket: subprotocol 'Bearer xxx' is invalid"（空格），修后 "closed before connection established"（server 未回显子协议），再修后认证失败（signaling 的 jwt_secret 未配置）。

**根因**: ① WebSocket 子协议是 RFC 6455 token（禁止空格）——`Bearer <jwt>` 前缀非法，浏览器构造即抛错；② server（axum）必须 `ws.protocols(...)` 回显客户端子协议，否则浏览器协商失败；③ signaling 的 JWT 用 `jwt_secret`（非 `admin_jwt_secret`），未配置则 JWT 路径不可用（PSK fallback 又因浏览器不发 PSK 而失败）。

**解法**: ① 浏览器传纯 JWT 子协议：`new WebSocket(url, [token])`；② server 解析兼容 `Bearer ` 前缀与纯 JWT，并 `protocols(client_protocols)` 回显；③ server.docker.yaml 配 `jwt_secret`（与 admin_jwt_secret 同值，admin token 可验证）；④ sfu-client 有 JWT 子协议时不再发明文 PSK。

**验证**: 页面内 `new WebSocket('ws://127.0.0.1:5173/ws', [TOKEN])` open + 收到 `{"code":0,"message":"authenticated"}`；server 日志 `JWT authenticated: peer=admin`。

## PIT-48: React StrictMode 双挂载 — close() 必须设标志防 onclose 重连 (2026-08-04)

**症状**: Dashboard 的 VideoPlayer（React 组件）SFU 连接失败（Signal Lost），而页面内直接调用 SfuConsumerClient 成功——同一 token/URL 行为不同。

**根因**: `main.tsx` 用 `<React.StrictMode>`（dev 双挂载：mount→unmount→remount）——第一个 client 的 `close()` 触发 WS onclose → `reconnect()`（无关闭标志）→ 泄漏连接与第二个 client 竞争。

**解法**: sfu-client 加 `private closed` 标志：`connect()` 重置、`onclose` 检查跳过重连、`close()` 先置标志。
```ts
this.ws.onclose = () => { if (this.closed) return; ... };
close() { this.closed = true; ... }
```

**验证**: 修复后 VideoPlayer（React 路径）SFU 连接正常（server 侧 JWT authenticated + transport 流程）。

## PIT-49: mediasoup Router codec preferred_payload_type 必须显式 — 自动分配与 produce 参数冲突 (2026-08-04)

**症状**: Host produce 消息到达 server（`Produce received`）但 producer 未创建（list_producers 0）；早期报 `Duplicated preferred payload type 101`。

**根因**: `default_router_options()` 的 codec `preferred_payload_type: None`——mediasoup 自动分配 payloadType（VP8 可能自动分配 101 与 H264 冲突；H264 自动分配 ≠ Host produce 发的 101 → produce 失败）。Host 的 rtp_parameters 固定 payloadType 101。

**解法**: Router codec 显式化：Opus=111、VP8=96、H264=101（与 Host produce 匹配）。注意字段类型是 `Option<u8>`（非 NonZeroU8）。

**验证**: 显式化后 Router 创建成功（无 duplicated 错误）；produce 进入 `transport.produce().await`（注：当前 await 挂起为独立问题，见会话记录）。

## PIT-50: WebRTC 调试归因顺序 — 先验证协议层事实，勿过早归因库层 (2026-08-04)

**症状/教训**: "webrtc-sys Linux gathering 失效"结论（PIT-45）在投入大量实验后被推翻——真根因是应用层 SDP 构造 bug（PIT-46）。libwebrtc 一直正常（strace 证明接口枚举 + UDP bind 正常）。

**根因**: 调试时先假设库层问题（webrtc-kit/LiveKit 预编译），跳过了协议层验证（SDP 结构是否符合规范、remote candidate 是否被接受）。

**正确调试链（WebRTC 类问题）**:
1. **tcpdump/strace** — 网络事实（0 包 vs 有包、socket 是否创建）
2. **libwebrtc 内部日志**（LogSink：`webrtc_sys::webrtc::ffi::new_log_sink` → LS_VERBOSE 全级别）— 库内部状态
3. **SDP 规范对照** — 结构校验（candidate 位置、媒体段顺序）
4. **最小复现对照**（页面内直接调用 vs React 组件 → 隔离环境问题）
5. 最后才归因库层（且要有上游证据：CI 是否真验证过、官方文档/issue）

**验证**: 按此链定位 PIT-46/47/48 均为应用层问题；PIT-45 已修订（"库层问题"不成立）。

## PIT-51: pixi.toml 重复 key 与缺失 feature 定义 — pixi install 从未成功过 (2026-08-04)

**症状**: `pixi install` 报 `duplicate key: coverage`（两个 coverage task）+ `feature 'test' is not defined`（[environments] test 引用不存在 feature）。

**根因**: pixi.toml L57-58 两个 coverage 任务重复；`[feature.test]` 从未定义（只有 dev/ci）。项目原生构建链路（pixi）从未真正运行过——与 PIT-39（Docker dev 链路从未成功）同类。

**解法**: 合并 coverage task（--out Html --out Lcov）；补 `[feature.test.dependencies]` 空表。

**验证**: `pixi install` EXIT 0 + `.pixi/envs/default/bin/cargo --version` 可用（原生编译链路首次打通）。

## PIT-52: trickle 候选双向转发——libwebrtc 候选回调在信令线程触发，不能 tokio::spawn；用 std::mpsc 通道交付、主任务泵 add_ice_candidate（2026-11-13 依据 crates/mediaservo-webrtc/tests/ice_connect_e2e.rs:76 引用上下文补录，audit r42 H2）
## PIT-53: P2P 双 full ICE 不连接 — webrtc-sys trickle 候选激活失败 (2026-08-04)

**症状**: 新增真实 ICE 连接测试（ice_connect_e2e：双 PC SDP 交换 + trickle 候选双向转发 + 等待 Connected）15s 超时失败；libwebrtc 无 p2p_transport/PortAllocator 日志（ICE transport 未激活）；候选 gather 正常（回调产生 172.18.0.1/192.168.2.127 host 候选）+ add_ice_candidate 全部 OK。对照：Host→mediasoup（ICE-Lite remote + SDP 内嵌候选）连接正常（PIT-46 修复后）。

**根因**: webrtc-sys（livekit libwebrtc）的 P2P 双 full ICE 场景——trickled 候选添加成功但 ICE transport 未激活（无内部日志）。与 ICE-Lite 场景（remote 候选内嵌 SDP）行为不同。**测试门禁暴露**：此前测试套件从不等待真实连接，此缺陷从未被发现（PIT-50 方法论）。

**解法**: ① 测试保留（#[ignore] 标记）作为门禁——P2P ICE 修复后启用；② 修复方向：webrtc-sys 封装的 ICE transport 激活条件、候选 generation/ufrag 匹配、或双 full ICE 角色协商；③ Host→SFU 生产路径（ICE-Lite）不受影响。

**验证**: `cargo test -p audemsp-webrtc --features backend-webrtc-sys --test ice_connect_e2e -- --ignored` 当前失败（预期）；移除 #[ignore] 且通过 = 修复完成。

## PIT-54: produce 报 UnsupportedCodec 却表现"挂起" — Err 分支无日志 + Host 不处理响应 (2026-08-04)

**症状**: Host produce 后 server 无 Producer created 日志、无失败日志，表现如 `transport.produce().await` 挂起；实际是快速失败——`RTP mapping error: Unsupported codec [Video(H264), payloadType:101]`。

**根因**: ① **真根因**：Host 手工构造 rtp_parameters（main.rs json!）缺 codec parameters——mediasoup match_codecs 对 H264 strict 匹配，producer 缺省 `packetization-mode` 按 0 处理，Router capability 是 1 → 不匹配 → UnsupportedCodec（PIT-51 显式 payloadType 只是必要条件）。② **静默假象**：signaling.rs Err 分支只构造 Error 响应**不打日志**，且 Host 发完 produce 后**不读响应**（main.rs:386 后直接跑帧循环）→ 错误在两端都被静默吞掉，看起来像挂起。

**解法**: ① Host produce JSON 补 H264 parameters：`{"level-asymmetry-allowed":1,"packetization-mode":1,"profile-level-id":"4d0032"}`（与 Router 一致，4d0032=Main profile，mediasoup-demo 标准）。② signaling.rs Err 分支加 `tracing::error!`。③ Host 应处理 produce 响应（当前忽略）。

**验证**: server 日志 `Producer <id> (Video) created` + `SFU: broadcast NewProducer`；Host `SFU produce transport ready — I420 frame loop started`。

**调试教训**: ① 日志矛盾（response sent 出现在 produce() 之后）指向 Err 分支无日志——gdb 断点（signaling.rs:691/704/716）一锤定音。② 容器 gdb 需要 `cap_add: [SYS_PTRACE]`（已加入 docker-compose.dev.yml）；apt 包每次容器重建丢失 → gdb 已入 dev Dockerfile。③ **设计缺陷**：Host 手工构造 rtp_parameters 是双硬编码（SDP + produce JSON 各自写死 PT/SSRC），且两处已不一致——SDP fmtp 是 `profile-level-id=42e01f`（Baseline, main.rs:293），produce JSON 是 `4d0032`（Main, main.rs:380），靠 mediasoup answer 用 Router codec (4d0032) 应答才偶然对齐；正确形态是 audemsp-webrtc 补 `get_rtp_parameters(track_id)` API 从协商结果提取——记入待办。

## PIT-55: 浏览器手拼 SDP 全 codec 字段拼接是债务——已被 mediasoup-client 正统实现取代（PIT-173/PIT-56 债务簇成员；2026-11-13 依据 www/packages/client/src/transport/sfu-client.ts:7,473 引用上下文补录，audit r42 H2）
## PIT-56: 浏览器 consume 链路 6 个问题 — rtp_capabilities/候选/DTLS/方向 (2026-08-04)

**症状**: Host produce 成功后浏览器 consume 成功（Consumer created）但 videoWidth=0、ontrack 不触发（仅 audio 空轨）。逐层定位出 6 个独立 bug。

**根因（按发现顺序）**:
1. **rtp_capabilities 格式**：`RtpCodecCapability` 是 `#[serde(tag="kind", rename_all="lowercase")]`——kind 字段必需（"video"）；且 match_codecs strict 匹配要求 clockRate/parameters（4d0032, pm=1）与 Router 一致。
2. **ice_candidates 被 handleMessage 丢弃**：transportResolver 只传 transport_id/ice_parameters/dtls_parameters——offer 无候选 → 浏览器 ICE 永不发起（mediasoup ICE-Lite 需候选在 offer 的 m= 段内，PIT-46 同教训）。
3. **server IceCandidate 是字段格式**（ip/port/protocol/foundation/priority/candidateType camelCase）非 SDP 字符串——需转 `a=candidate:...` 行。
4. **offer `a=setup:active` → DTLS 死锁**：浏览器 answer 为 passive，mediasoup 是 DTLS server 等待——双方不发起 ClientHello。offer 应 `a=setup:passive`（浏览器 active 发起）。
5. **connect 消息 fingerprints 传错**：传了 sfuResult 的（mediasoup 指纹）→ DTLS fingerprint mismatch（WARN `does not match the announced one`）→ 无 SRTP → Consumer 不转发。必须从本地 answer SDP 提取浏览器证书指纹（Host 侧用 pc.local_dtls_fingerprint() 同理）。
6. **offer `a=recvonly` + 浏览器 transceiver recvonly → 协商 inactive**：消费方向 offer 应 `a=sendonly`（描述 mediasoup 发送方）→ 浏览器 answer recvonly → video 轨建立。

**解法**: sfu-client.ts 逐项修复（videoRtpCapabilities() helper / candidates 传递+转换 / setup:passive / 本地指纹 / sendonly）。调试工具：容器 tcpdump（注意宿主 NAT 使浏览器源 IP 变 172.18.0.1，过滤时按端口区分）+ mediasoup worker 日志链（OnDtlsTransportConnected/GetNegotiatedSrtpCryptoSuite 缺失 = 上层问题）。

**验证**: E2E `videoWidth=640, videoHeight=480` + 截图棋盘格渲染 + `ONTRACK fired, track=video`。

## PIT-57: VideoFrame 时间戳固定 0 — libwebrtc 编码输出极小帧 (2026-08-04)

**症状**: Host produce 后 RTP 持续发出但每包仅 37 字节（25 字节载荷）——mediasoup 判定为 key frame（0.8s 一个）但内容极小，浏览器解码无图像。抓包发现帧大小分布全部 ≤37 字节。

**根因**: webrtc_sys.rs `write_raw_i420` 的 `builder.set_timestamp_us(0)` 固定 0——libwebrtc 编码管线按时间戳调度（帧率/时序），全 0 → 编码器输出异常极小帧（空帧）。Host 帧循环正常（5.7 万帧无错误）但编码结果无效。

**解法**: WebrtcSysTrack 加 `next_timestamp_us: AtomicU64`，每帧 `fetch_add(33_333)`（30fps 微秒）后 set_timestamp_us。修复后帧大小 968-1008 字节（正常 H264 帧）。

> **⚠️ 已修订 (2026-08-05, PIT-63)**：PIT-57 的"+33333us 假时钟"是**临时解**（恰好匹配 tokio 33ms 节流才有效）——假时钟本身是 PIT-63 停摆根因。最终解 = 锚定单调真实时钟（`ts_base_us + Instant::elapsed()`）。PIT-57 的"时间戳必须变化"结论仍有效，实现已被 PIT-63 取代。

**验证**: tcpdump 帧大小分布（>500 字节帧出现）+ 浏览器渲染成功。

**调试教训**: RTP 载荷是 SRTP 密文无法直接分析——用"帧大小分布"判断编码质量（37 字节 = 异常，1000 字节 = 正常）。时间戳/时序类问题在 WebRTC 发送管线中影响编码器输出，日志无错误时抓包看帧大小是高效诊断。

## PIT-58: announced_address 容器内网 IP — 其他主机 ICE 不可达 Signal Lost (2026-08-04)

**症状**: 本机 localhost:5173 拉流正常渲染，其他主机访问 http://192.168.2.127:5173/ 拉流 Signal Lost（WebRTC 层失败，WS 信令正常）。

**根因**: `detect_local_ip()` 在容器内 UDP connect 探测 → **容器内网 IP 172.18.0.2** 作为 mediasoup announced_address → ICE 候选公告 172.18.0.2:20000 → **其他主机无法路由到 docker 网桥内部地址** → ICE 建连失败。本机因走 docker 网桥（172.18.0.0/16 路由存在）恰好可达——**本机验证通过 ≠ 局域网可用**（PIT-50 方法论：验证场景要覆盖真实部署拓扑）。

**解法**: announced_address 配置化——`AUDEMSP_SFU_ANNOUNCED_IP` 环境变量（宿主可达 IP，docker-compose 透传 `${AUDEMSP_SFU_ANNOUNCED_IP:-}`），未设置时 fallback 容器探测。生产用公网/内网可达 IP。

**验证**: transport 候选 `{"ip":"192.168.2.127","port":20000}`（E2E transport msg cands 日志）；其他主机可拉流。

**运维**: server 重启前需 `export AUDEMSP_SFU_ANNOUNCED_IP=<宿主IP>`，否则回退容器 IP。建议后续写 .env 持久化。

## PIT-59: server 重启后 RoomLeave 广播误杀新 Host (2026-08-04)

**症状**: server 重启后立即启动 Host，Host 报 `Error: SFU: unexpected RoomLeave { room_id: "test-room", ... }` 退出——produce 未开始就死亡。

**根因**: server 重启清理旧 peer（旧 Host 连接）时 broadcast RoomLeave；新 Host 加入同一 room 的 forward loop 收到**旧连接的 RoomLeave**（broadcast channel 无连接隔离）→ Host 把别人的 RoomLeave 当成自己的 → 退出。

**解法**: ① Host 侧忽略 peer_id ≠ 自己的 RoomLeave（校验消息内 peer_id）；② server 侧 room 清理延迟/按 peer 隔离。当前未修（已记录方向）。

**验证**: server 重启 + Host 重启竞态不再触发 Host 退出。

**调试教训**: server 重启后旧连接清理事件可能污染新连接——重启服务后重启客户端要间隔几秒（等清理完成），或客户端做 peer_id 校验。

## PIT-60: 用户要求视频帧生成器动态多色矩形 — 非调试棋盘格 (2026-08-04)

**症状/背景**: Host SFU 帧循环 (B5) 是 PIT-46 调试期的手工黑白棋盘格；用户要求使用"视频帧生成器"的动态多色矩形视频帧。

**根因**: 调试简化实现遗留——Host 的 SFU 帧循环未接入 audemsp-media 的视频帧生成器，直接构造 I420 棋盘格喂 write_raw_i420。

**解法**: 交付手写动态多色矩形 (4 色块循环 + 彩色 U/V) + tokio 循环 (E2E 通过)；VideoFrameGenerator/SquaresPattern 集成兼容问题见 PIT-62。

**验证**: E2E 截图 4 色对角循环网格 (非棋盘格)。

## PIT-61: wall-clock ts 实验曾回滚 — SquaresPattern 变量污染 (2026-08-04)

**症状**: 真实 wall-clock 时间戳实验 (debug23: wall-clock + generator/mpsc + SquaresPattern) 编码器停摆，代码注释记录"与 ts 无关"并回滚 (webrtc_sys.rs:556)。

**根因**: **变量污染**——实验中同时混入 3 个变量 (wall-clock ts + generator/mpsc 架构 + SquaresPattern 图案)，停摆被误归因于 ts。PIT-63 隔离验证推翻此结论。

**解法**: 教训 = 单变量实验 (PIT-50 方法论)；结论以 PIT-63 为准 (真实时间戳是修复，非根因)。

**验证**: PIT-63 T2.5 隔离验证 (wall-clock + 手写图案 + mpsc 组合) 通过。

## PIT-62: VideoFrameGenerator 架构与 libwebrtc 管线不兼容 — 多色矩形帧交付 (2026-08-04)

**症状**: 用户要求"视频帧生成器的动态多色矩形帧"（非调试期棋盘格）。接入 audemsp-media VideoFrameGenerator 后 E2E 渲染失败（videoWidth=0）。实验矩阵:
- 手写图案（棋盘格/4色块）+ tokio 循环 → **通过** (关键帧 ~1s)
- 手写 4 色块 + VideoFrameGenerator 架构 (线程→mpsc→tokio) → **失败**
- SquaresPattern 直接绘制 (tokio 循环) → **失败** (关键帧 ~40s, 90s E2E 无渲染)
- 手写 4 色块 + 彩色 U/V + tokio 循环 → **通过** (关键帧 ~11s)

**根因**: 未完全定位。write_raw_i420 调用正常 (30fps/ts 递增/内容合法) 但编码器输出稀疏 (仅偶发关键帧)——VideoFrameGenerator 的 mpsc 架构与 SquaresPattern 图案两种场景都触发。候选: ① generator 实际帧率 ≠ ts 步进 (AdaptFrame 帧率估计丢帧); ② libwebrtc 静态内容检测 (SquaresPattern 背景不变); ③ mpsc burst 抖动。需 libwebrtc verbose 日志 (webrtc-sys 未暴露全局日志 API) 或最小复现深入。

**解法（当前交付）**: 手写动态多色矩形 (4 色块循环, 彩色 U/V) + tokio 循环 — E2E 通过 (640x480)。SquaresPattern/VideoFrameGenerator 集成标记为待办 (生产优化: PLI/关键帧请求路径也需验证)。

**验证**: E2E videoWidth=640x480 + 截图 4 色对角循环网格。

**调试教训**: ① tcpdump 在容器内抓"宿主→容器"流量不可靠 (docker-proxy NAT 路径) — 以 server 侧 ReceiveRtpPacket 日志和 E2E 结果为准。② 帧质量/编码问题用"关键帧间隔"判断 (ReceiveRtpPacket 只打关键帧) 而非总包数。③ 变量分离: 图案/架构/线程逐一二分, 不要同时改多个变量。

## PIT-63: 假时钟是编码器停摆根因 — 锚定单调 wall-clock 时间戳修复 (2026-08-05)

**症状**: write_raw_i420 假时钟 (+33333us/次固定步进) 下，VideoFrameGenerator/mpsc 集成 E2E 失败 (编码器仅稀疏关键帧)；手写图案 + tokio 循环靠"假时钟恰好匹配 33ms 节流"的巧合通过。

**根因**: 假时钟与 livekit VideoTrackSource 的 TimestampAligner (delta-preserving, 将帧 ts 映射到 wall-clock 时间域) 不一致 → 帧率估计异常 → AdaptFrame 丢帧。PIT-61 的实验混入 SquaresPattern 变量导致误判"与 ts 无关"。

**解法**: 锚定单调时间戳——`ts_base_us (SystemTime 锚点, wall-clock 量级) + Instant::elapsed() (单调增量)`。**不用裸 SystemTime::now()** (NTP 跳变/挂起恢复 → ts 倒退)。删除 next_timestamp_us 假时钟。

**验证 (T2/T2.5 假设验证门)**: ① 手写多色矩形 + tokio + 新时间戳 → E2E 640x480 ✓ + 关键帧间隔 **2.35s** (假时钟基线 11s → 大幅改善)；② **mpsc 组合 + 新时间戳 → E2E 640x480 ✓ + 关键帧 2.3s** — R1 假设证实: 假时钟是根因, mpsc 架构本身无问题 (T7 生成器重构降级为可选)。

**调试教训**: 单变量实验 (PIT-50) — 之前 wall-clock 失败是 3 变量污染 (PIT-61)；时间戳语义问题用"关键帧间隔"量化 (11s → 2.35s 是修复证据)。

## PIT-64: SquaresPattern 渲染失败 — 帧率必须匹配 libwebrtc 编码器配置 (2026-08-05)

**症状**: 真实时间戳下 SquaresPattern 关键帧间隔正常（2.6-13s），但 E2E 渲染失败/不稳定（初判"Consumer 0 转发"，重测为偶发）；手写图案同链路稳定。

**根因**: **SquaresPattern::draw 耗时 7-17ms**（比手写图案 <1ms 慢）→ "固定 sleep 33ms" 循环实际帧率 ~20fps ≠ libwebrtc 编码器配置（30fps）→ 编码器 rate control 异常 → RTP 输出异常/稀疏。早期"Consumer 0 转发"为偶发误判（debug47 单次观察，非稳定问题）。

**解法**: **绝对时间轴**（`sleep_until(next); next += 33ms;`——OpenCTK RepeatingTask 同机制，tokio 等价落地）——吸收 draw/write 耗时抖动，帧率稳定 30fps 匹配编码器配置。修复后 Squares 从 0% → 可渲染（人工验证成功，MVP 交付）。

**验证**: 人工测试 SquaresPattern 动态方块浏览器渲染成功（640x480）；E2E 连跑 40-60%（PIT-65 剩余竞态）。

**调试教训**: ① "0 转发"单次观察不可靠——多次重测确认稳定性（竞态 vs 稳定问题）。② **帧率与编码器配置的匹配是硬约束**（内容 draw 耗时会破坏——见 PIT-65 已写）。③ 排查顺序: 关键帧频率 → PLI → 残留 → 帧率 → 传输（PIT-65 逐步排除）。

## PIT-65: Squares 流 E2E 不稳定 — 帧率匹配是必须条件, 剩余竞态待查 (2026-08-05)

**症状**: SquaresPattern（生成器图案）+ 真实时间戳：E2E 通过率 ~40-60%（手写图案 5/5 稳定）；成功轮次解码正常（147 帧），失败轮次浏览器 0 包（inbound-rtp 空）尽管 server 有 Consumer sync 转发。

**根因（已定位部分）**: ① **帧率必须匹配 libwebrtc 编码器配置（30fps）**——SquaresPattern::draw 耗时 7-17ms + 固定 sleep 33ms → 实际 ~20fps → 编码器 rate control 异常 → RTP 输出异常。修复 = 绝对时间轴（sleep_until + next += 33ms，OpenCTK RepeatingTask 同机制）。② **剩余不稳定未定位**：排除关键帧频率（RandomPerFrame 无效）、PLI 请求（request_key_frame 无效）、transport 残留（干净 server 无效）。候选: libwebrtc 关键帧 SPS/PPS 携带不稳定（浏览器无法初始化解码）或 Consumer→浏览器传输时序。

**解法（当前）**: ① **b=AS:2000（SDP 码率预算）必要修复**——Squares 复杂内容 → 编码器默认码率不足 → rate control 跳帧 → RTP seq 周期跳变 → mediasoup Consumer seq manager 拒绝后续 P 帧 → 0 转发 → 黑屏。b=AS 后 seq 100% 连续 + E2E 成功轮次 153 帧解码。② **前端 SFU peer_id 唯一化**（每连接随机后缀）——修复多网页同 peer_id 导致 SfuManager recv_transport 覆盖（架构正确性，非黑屏根因——唯一化后仍黑）。③ **剩余竞态（多网页黑屏）未定位**：多 Consumer 并发时部分 Consumer 只转发 sync 不转发 P 帧。**已排除**：编码器跳帧（b=AS 修，seq 连续）、PLI 风暴（移除 request_key_frame 无效）、分辨率（320x240 更差）、peer_id 覆盖（signaling 用 session relay_peer_id=admin 覆盖仍存，但唯一化/非唯一化都黑，非主因）、IsActive（CONS-DUMP score=10 满活跃）、ICE/DTLS（全就绪）。**剩余候选**：mediasoup Consumer 对"流运行后加入"（late-joiner）的 seq 管理竞态——**需 mediasoup worker 编译日志（MS_LOG_DEV_LEVEL / MS_RTC_LOGGER_RTP）或 mediasoup-rs 升级验证**。手写流稳定对照（内容简单无此竞态）。

**验证**: 手写 5/5 E2E 通过；Squares 2/5（绝对时间轴后）。

**调试教训**: ① 帧率与编码器配置的匹配是硬约束（内容 draw 耗时会破坏）。② E2E 不稳定排查: 关键帧频率/PLI/残留逐一排除, 剩余候选 SPS/PPS（需 trace 级工具）。③ decoder stats（inbound-rtp）是"包是否到浏览器"的直接证据（比 videoWidth 更早的信号）。

**根因确认 (2026-08-05 深入)**: 黑屏根因 = **Host 编码器每 ~99s 才出一关键帧 + PLI 无法强制提前**。晚加入 consumer 60s 窗口内等不到关键帧 → syncRequired 不解除 → 只转 sync packet 不转帧。之前"late-joiner seq 竞态"结论被推翻。证据链见 `docs/reference/webrtc/keyframe-black-screen-analysis.md`。
**关键发现**: ① mediasoup 侧正常——`ConsumerOptions.paused=false` 时 mediasoup 立即向 producer 请求关键帧（mediasoup-rs consumer.rs:112-115）; ② Host 不响应 PLI——consumer 连接后 28s 无 producer 关键帧; ③ b=AS:2000 与 500 稳态 GOP 均 ~99s → 非码率驱动; ④ **raw I420 路径不检查 `keyframe_request_flag`（该 flag 仅 encoded 路径用）**，但 raw 路径与原生 track 走同一 VideoStreamEncoder，原生 PLI→RequestKeyFrame→IDR 理论上应正常 → 待诊断 PLI 断点（H1 producer 未发 PLI / H2 webrtc-sys PC sendonly 未收 RTCP / H3 OpenH264 忽略 PLI）。
**对标官方**: libmediasoupclient 用原生 track + 零关键帧配置 + 原生 PLI 正常；mediasoup-client(JS) 浏览器原生。我们 Host 用自定义 raw I420 source。**架构最优 = 让原生 PLI 生效（诊断断点），非切 encoded 路径（过度反应，已修正）**。战术备选: SDP fmtp 加 `x-google-max-keyframe-interval=2000`（libwebrtc 官方机制，快速验证）。

## PIT-66: Consumer.connected_since 被 serde(skip) — 前端 undefined.slice 崩溃 (2026-08-05)

**症状**: Dashboard 点击 device 展开项报 `StreamDetail.tsx:35 Cannot read properties of undefined (reading 'slice')`——`c.connected_since` 为 undefined。

**根因**: room.rs `Consumer.connected_since: Instant` 带 `#[serde(skip)]`（Instant 无 serde 支持）——server API 返回的 consumer JSON 无该字段 → 前端 `.slice(0, 19)` 崩溃。Instant 除构造外无其他用途（无过期判断逻辑）。

**解法**: ① server: `connected_since` 改 `String`（chrono RFC3339）——序列化给 API；② 前端: `(c.connected_since ?? '')` 空值保护（双保险）。Instant import 移除（不再使用）。

**验证**: API 返回 `{"connected_since": "2026-08-05T06:22:50.455+00:00", "peer_id": ...}`；浏览器展开项无错误，consumer-since 显示正常。

**调试教训**: serde(skip) 字段前端引用 = 隐藏契约破坏——API 序列化字段变更需前后端同步验证（前端 interface Consumer 声明了 connected_since: string 但 server 从未发过——类型契约与实际不符）。

## PIT-67: 文档链接验证脚本路径解析错误 — 假性 MISSING 误报 (2026-08-06)

**症状**: 重组 docs/reference 后验证文档间引用，脚本报告 `✗ MISSING: ../reference/codec/ffmpeg-static-build-strategy.md`，但文件实际存在（`ls` 确认）。

**根因**: 验证脚本把 `../reference/...` 用 `sed 's|\.\./|reference/|'` 处理后拼到 `docs/modules/` 下（`docs/modules/reference/...`），而非从引用文件所在目录正确上溯解析（应为 `docs/`）。路径解析基准错误 → 假阳性。

**解法**: 解析相对路径引用必须**以引用文件所在目录为基准**上溯，不能用 cwd 拼接。正确：`../reference/` 从 `docs/modules/` → `docs/reference/`；验证时 `rel="${p#../}"` 再去掉一级模块前缀。

**验证**: 修正后 `grep -rEoh "\.\./reference/[A-Za-z_/-]+\.md" docs/modules/*.md | while read p; do f="docs/${p#../}"; [ -f "$f" ] && echo "✓" || echo "✗"; done` — 全部 ✓。

**调试教训**: 验证脚本本身也可能有 bug——报告 MISSING 时先确认是"文件真缺"还是"脚本路径解析错"，用 `ls` 直接核对目标文件，勿盲目相信脚本输出（C14 验证精神的延伸）。

## PIT-68: git restore 批量恢复 staged 删除，部分目录工作区未实际写回 (2026-08-06)

**症状**: 误删 10 个非项目语言规则目录后，用 `git restore --staged <paths> && git restore <paths>` 批量恢复。验证时 `ls` 部分目录显示文件存在，误以为全部恢复。随后 `git status` 仍显示 `golang/perl/php` 为 ` D`（未 staged 删除），实测 `git ls-files`（index=5）与 `ls`（worktree=0）不一致——3 个目录磁盘为空。

**根因**: ① `git restore` 对已 staged 删除的路径恢复**不完整**——index 恢复但某些路径的 worktree 未写回；② 验证只 `ls` 了部分目录（cpp/python/kotlin 等），未**全量对比 index 与 worktree**，3 个空目录被遗漏。

**解法**: ① 恢复已 staged 删除**优先用 `git checkout HEAD -- <paths>`**（强制从 HEAD 写回工作区，可靠）；② 验证必须**全量对比**：`for d in <dirs>; do echo "[$d] index=$(git ls-files $d/ | wc -l) worktree=$(ls $d/ 2>/dev/null | wc -l)"; done`，index 与 worktree 计数必须全部相等。

**验证**: `git checkout HEAD -- .agents/rules/golang .agents/rules/perl .agents/rules/php` 后，10 目录 index=worktree=5，`git status` 干净。

**禁止**: 批量恢复/删除后只 `ls` 抽样验证；`git restore` 恢复 staged 删除后不核对 worktree。

## PIT-69: 根分区磁盘满 — 编译产物撑爆 100%，隐藏历史 target (2026-08-06)

**症状**: webrtc-sys 测试编译失败 `No space left on device`，`df -h /` 显示 98G 已 100% 满（仅 98M 可用）。

**根因**: ① `/home/maxsense/audemsp-target`（11G，maxsense 所有）是历史遗留的 cargo target，含 webrtc-sys/libwebrtc 全量编译产物，从未清理；② `/tmp/w3c-target`（5.9G）本次编译新增；③ `.cache/rattler`（3.2G，pixi 包缓存）。三者叠加撑爆根分区。

**解法**: 删除历史编译缓存——`rm -rf ~/audemsp-target`（11G，非当前 target，当前用项目 `target/` 或 `/tmp/w3c-target`）+ `rm -rf ~/.cache/rattler/cache/*`（pixi 包缓存，可重建）+ `rm -rf /tmp/opencode`。腾出 13G。**注意 audemsp-target 是 maxsense 所有（非 root），无需 sudo**。

**验证**: `df -h /` 从 100% → 87%（13G 可用）；webrtc-sys 测试编译恢复。

**禁止**: ① 多个 cargo target 目录并存不清理（历史 `audemsp-target` + 新 `/tmp/w3c-target`）；② 编译前不检查 `df -h /`。编译大 crate（libwebrtc）前先确认磁盘 > 5G 可用。

**检查**: `df -h /` 可用 > 5G；`du -sh ~/audemsp-target /tmp/*-target` 排查历史编译产物。

## PIT-70: 符号链接规避第三方硬编码路径 — 被用户否决 (2026-08-07)

**症状**: mediasoup-sys 0.14.1 `tasks.py:82` 硬编码 `os.environ["NINJA"] = "/home/maxsense/Documents/OMSPBase/.pixi/envs/default/bin/ninja"`（项目改名前的旧路径，已不存在）。为让构建通过，创建符号链接 `/home/maxsense/Documents/OMSPBase/.pixi/envs/default/bin/ninja → /home/maxsense/Documents/AUDEMSP/.pixi/envs/default/bin/ninja`，让旧路径"生效"。

**根因**: ① mediasoup-sys 上游把开发者本机路径硬编码进 tasks.py（上游 bug，`os.environ["NINJA"] = ...` 无条件赋值覆盖外部 NINJA env）；② 我未先评估"官方覆盖机制"（tasks.py 是否支持 NINJA env）就直接用符号链接规避——用硬编码绕硬编码，且未获用户同意。

**解法**: ① 撤销符号链接（已删，OMSPBase 目录清空）；② 正确路径：先查官方覆盖机制（tasks.py `os.getenv("NINJA")`？这里是无条件赋值，不生效）→ 若无官方机制，**向用户说明并取得同意**后选：cargo `[patch]` 本地修复 tasks.py（把硬编码改 `os.getenv("NINJA", default)`）/ vendored 依赖 / 接受 Docker 构建（C13）。

**验证**: `ls /home/maxsense/Documents/OMSPBase` → 不存在（符号链接已清）；`grep -rn "OMSPBase" .pixi/ scripts/` → 无规避残留。

**禁止**: ① 创建符号链接/伪造目录让第三方硬编码路径"生效"；② 修改 cargo registry 缓存源码（hash 校验会被检测）；③ 未经用户同意做任何本地 patch 或 workaround（C20 约束）。

## PIT-71: e2e_sfu.rs 进程内模式链接必挂 — webrtc-sys × mediasoup-sys OpenSSL 冲突 (2026-08-07)

**症状**: `cargo test -p audemsp-host --features sfu-mediasoup --test e2e_sfu` 链接失败：`rust-lld: error: duplicate symbol: X509_PUBKEY_it`——webrtc-sys（libwebrtc 内嵌 OpenSSL）与 mediasoup-sys（静态 openssl-3.0.8）都定义该符号。cargo check 通过（只查类型），test 链接失败（真实链接）。

**根因**: audemsp-host 的 e2e_sfu.rs 为"进程内 spawn SfuManager"引入了 audemsp-server 依赖（f7705f4, 966 行）——**违背 C12/C21 依赖方向**（mediasoup 仅限 server）。host 测试二进制同时链接 webrtc-sys + mediasoup-sys → 双 OpenSSL 静态链接符号冲突（架构性，无法绕过）。且该测试在 Linux 下从未编译通过过（CI 不覆盖此文件，macOS 因 `#![cfg(target_os="linux")]` 跳过整个文件——"编译通过"是假象，C14）。

**解法**: ① e2e_sfu.rs 移除 audemsp_server import + 进程内分支 → **纯外部模式**（SFU_E2E_WS_URL 连 Docker server，通过 WS 信令断言，不 import server 类型）；② audemsp-host/Cargo.toml 移除 audemsp-server 依赖（sfu-mediasoup feature 删除）；③ mediasoup 状态断言改走 server API/WS 响应。C21 约束固化。

**验证**: `cargo tree -p audemsp-host -i mediasoup-sys` 应为空；容器内 `cargo test -p audemsp-host --features sfu-mediasoup --test e2e_sfu`（外部模式）通过。

**禁止**: ① host/client/SDK 任何代码（含测试）依赖含 mediasoup 的 crate；② 进程内 spawn mediasoup 的测试设计（测试便利不得凌驾架构边界）。

## PIT-72: 测试文件 build_remote_sdp 未同步 PIT-48 修复 — candidate 在会话级被忽略 (2026-08-07)

**症状**: e2e_sfu 首次 Linux 真跑，3/4 测试 ICE/DTLS 超时 30s；容器内 tcpdump 抓 20000 端口 **0 个包**——libwebrtc 从未发起 STUN。

**根因**: 测试文件 `build_remote_sdp` 把 `a=candidate` 行放在 `m=video` 行**之前**（会话级）——libwebrtc 忽略会话级 candidate → 无候选对 → ICE 不发 STUN。main.rs 已修过 PIT-48（candidate 必须在 m= 行之后），但测试文件是旧拷贝未同步。

**解法**: build_remote_sdp 把 candidate 块移到 m= 段内（media section 后、end-of-candidates 前）。同时修正方向 `a=sendonly`→`a=recvonly`（remote 是 server 视角）。

**验证**: 修复后 ICE 3ms Connected（worker 日志 `ICE connected` + `DTLS connecting`）。

**禁止**: 测试/生产代码重复维护 SDP 构造逻辑（同一函数两份拷贝漂移）——main.rs 与 e2e_sfu.rs 的 build_remote_sdp 应共用 sfu_media 模块。

## PIT-73: 协商顺序错误 → answer a=inactive → codecs=0 → produce 被拒 (2026-08-07)

**症状**: Host 二进制 produce 被 mediasoup 拒：`empty codecs`。调试发现 answer SDP 是 `a=inactive`、`get_sending_rtp_parameters` 返回 codecs=0。

**根因**: ① `set_remote_description` 必须**先于** `add_track`（对齐 libmediasoupclient Handler.cpp 顺序）——反之 transceiver 不匹配 remote m-line → answer inactive。② `add_transceiver_with_track` + 空 `send_encodings` → libwebrtc 生成无 encoding 的 sender → inactive；`add_track` 自动生成默认 encoding。③ `add_track` 内部 `register_track` 会消费 staged_media_tracks 队列 → 之后 `add_transceiver_with_track` 取空报 "no staged media track"。

**解法**: main.rs 用 `add_track`（sendrecv + 默认 encoding）替代 `create_track_sender + add_transceiver_with_track` 组合，且 set_remote_description 先于 add_track。

**验证**: answer 变 `a=sendonly` + ssrc 生成 + codecs=1 → Producer created。

**禁止**: 协商顺序倒置（先 addTrack 后 setRemoteDescription）；空 send_encodings 的 add_transceiver_with_track 用于发送轨。

## PIT-74: 浏览器 E2E 黑屏 — 宿主残留 Firefox 僵尸进程劫持 ICE tuple (2026-08-07)

**症状**: 浏览器 consume 成功（ONTRACK fired + consumed）但 videoWidth=0、getStats 无 inbound RTP；tcpdump 显示 mediasoup 持续向 `192.168.2.127:40218` 发 RTP，而浏览器每次 candidate 端口不同（36547/37266...）。

**根因**: 宿主有残留 Firefox 僵尸进程（8月04 起的 `Socket Process`）占着 UDP 40218，**持续向 mediasoup 发 STUN 保活** → mediasoup 的 ICE tuple 绑定到僵尸端口 → RTP 全发给僵尸进程，当前浏览器收不到。

**解法**: `ss -ulnp | grep <端口>` 找到占端口的僵尸进程（`Socket Process`/firefox），kill 后重跑立即渲染。

**验证**: kill 1989369 后浏览器 E2E videoWidth=640×480、153 帧解码。

**禁止**: 调试前先 `ps aux | grep -i firefox/chromium` 确认无残留浏览器进程（尤其跨日期的僵尸）；怀疑 ICE tuple 异常时用 tcpdump 对比 mediasoup 实际发包端口 vs 浏览器 candidate 端口。

## PIT-75: SDP 字符串注入必须 split/join '\n' — lines()+join('\r\n') 产生 \r\r\n 破坏 SDP (2026-08-07)

**症状**: local answer 注入 fmtp 后 set_local_description 报 `SDP error: ...Invalid SDP line`。

**根因**: Rust `sdp.lines()` 保留行尾 `\r`，再 `join("\r\n")` 变成 `\r\r\n`——SDP 解析失败。SDP 是 `\r\n` 行分隔，注入必须用 `split('\n')` 保留原行 + `join('\n')`。

**解法**: inject_keyframe_interval 用 `sdp.split('\n')` 迭代（strip_suffix('\r') 做匹配），`out.join('\n')` 保持结构。

**验证**: 注入后 set_local_description 通过，关键帧间隔 99s→0.3s。

**禁止**: 对含 `\r\n` 的字符串用 `lines()` + `join("\r\n")` 重组（CRLF 会翻倍）。

## PIT-76: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-77: libwebrtc SetParameters 校验 codecs/transaction_id — 上层映射往返必炸 (2026-08-10)

**症状**: 按计划在 audemsp-webrtc 上层实现 `sender_set_parameters`（RTCRtpParameters → cxx RtpParameters 正向转换）前，审查发现 libwebrtc `RtpSenderBase::SetParameters` 校验三个不变条件：`parameters.codecs != params_.codecs`、`encodings.size()` 变化、`transaction_id != params_.transaction_id` → 均 INVALID_MODIFICATION 报错。上层 `map_rtp_parameters` 映射丢弃 codec `name`/`kind`/`rtcp_feedback`，重建 codecs 必然与内部不一致 → 每次 set 失败。

**根因**: W3C API 往返（get→modify→set）要求**保真**，但 cxx 结构体的扁平字段无法表达"未指定"；任何信息损失都会触发 libwebrtc 的不变校验。transaction_id 同理（必须原值往返）。

**解法**: `request_key_frame()` 在 webrtc-sys 后端 **override 为 cxx 保真往返**——`sender.get_parameters()` 拿 cxx 原样 → 只改 `encodings[i].request_key_frame = true` → `set_parameters` 原样传回。codecs/encodings 数量/transaction_id 三个校验天然满足。上层 `sender_set_parameters` 保持 NotSupported（codecs 保真限制，若要实现需先扩展 RTCRtpCodecParameters 保真字段）。

**验证**: 周期触发实测 mediasoup `key frame received` 间隔 99s→2.0s（连续 12 周期），e2e_sfu 4/4。

**禁止**: 用上层映射往返调 libwebrtc `set_parameters`（codecs 必然不保真 → INVALID_MODIFICATION 静默失败）；改 transaction_id（libwebrtc 校验原值）。

## PIT-78: libwebrtc 大文件下载 TLS 中断 — 缓存复制 + 重试 (2026-08-10)

**症状**: 换构建目录（CARGO_TARGET_DIR）后 `webrtc-sys` build.rs 报 `peer closed connection without sending TLS close_notify`（下载 https://github.com/livekit/rust-sdks/releases/download/webrtc-51ef663/...zip 失败），构建必挂。

**根因**: ① 代理（http_proxy）对 ~150MB github releases 大文件下载间歇性 TLS 中断；② webrtc-sys-build 0.3.18 **无重试**（一次失败即 panic unwrap）；③ 下载缓存绑定 build script OUT_DIR（`target/debug/build/scratch-<hash>/out/livekit_webrtc/livekit/<triple>-webrtc-<tag>/`）——换 CARGO_TARGET_DIR 缓存不命中重新下载。

**解法**: ① vendored build.rs 包装重试（默认 3 次、退避 2s*attempt、`LK_WEBRTC_RETRIES` 可配）；② 已有缓存的机器可复制：`cp -r <旧target>/debug/build/scratch-*/out/livekit_webrtc/livekit <新target>/debug/build/scratch-*/out/livekit_webrtc/`（注意可能有多个 scratch-<hash> 变体，逐个补）；③ 官方 env 备选：`LK_CUSTOM_WEBRTC=<本地已解压目录>` 直接指定。

**验证**: 复制缓存后构建 2m51s 完成零下载；重试逻辑正常路径无副作用。

**禁止**: 换 CARGO_TARGET_DIR 后不检查缓存直接重下（687MB 缓存可复制）；依赖单次下载成功（网络波动必现）。

## PIT-79: CLI 启动 server 未注入 ANNOUNCED_IP — mediasoup 公告 0.0.0.0 拉流失败 (2026-08-10)

**症状**: 用 audemsp restart/up 启动 server 后，浏览器拉流失败：ICE candidate `{"ip":"0.0.0.0","port":20000}`（不可路由），transport_connected 后 room_leave。

**根因**: docker-compose.dev.yml `AUDEMSP_SFU_ANNOUNCED_IP: ${AUDEMSP_SFU_ANNOUNCED_IP:-}` 从 shell env 读取——CLI subprocess 未注入该变量（此前手动 export 才生效）→ 容器 env 空 → mediasoup announced address 默认 0.0.0.0。

**解法**: CLI `_compose_env()` — 显式 env 优先，否则 `hostname -I` 自动探测宿主机第一 IP 注入；up/restart 的 docker compose 调用统一传 env。C22 关联：announced IP 必须宿主可达 IP（非容器网段）。

**验证**: `docker inspect audemsp-server-1 --format '{{range .Config.Env}}{{println .}}{{end}}' | grep ANNOUNCED` 应显示 192.168.2.127；浏览器 candidate 应为 192.168.2.127。

**禁止**: 用 CLI 启动 server 后不检查容器 env；浏览器 candidate 出现 0.0.0.0 时先查 ANNOUNCED_IP 再查网络。

## PIT-80: clean 删 target 后容器启动重建 root target — 权限污染复发 (2026-08-10)

**症状**: `audemsp clean host` 删除 target 后，`up server` 或后续 cargo build 报 `Permission denied (os error 13)`——target 目录被重建且属主 root:root（空目录）。

**根因**: 时序竞态——clean 的 shutil.rmtree 删除期间（5.5G 需数秒），docker compose up 的容器启动（cargo run）以 root 尝试创建挂载点/工作目录 → 宿主 target 被 root 重建。chown 修复后同样操作不再污染（属主保持 maxsense）。

**解法**: ① 修复: `docker run --rm -v $PWD/target:/work ubuntu:22.04 chown -R 1000:1000 /work`（daemon root 权限，无需 sudo）；② 预防: clean 与 up 不要并发（顺序执行，rmtree 完成后再启动容器）；③ 构建前若 Permission denied，先查 `ls -ld target` 属主，root 则 chown。

**验证**: chown 后 up server + cargo build 12m 全量成功，target 属主 maxsense，0 root 文件。

**禁止**: 在 clean（rmtree 大目录）未完成时启动容器；Permission denied 时不查属主直接重试。

## PIT-81: 同步帧生成器绑定 if 分支作用域 — Drop 提前停线程 (2026-08-11)

**症状**: B5 帧循环替换为 VideoFrameGenerator 后，`omsp-video-gen` 线程启动即消失，无帧推流（浏览器黑屏，videoWidth 恒 0）。诊断日志显示 `thread entered (running=false)` ——线程首次调度前 running 已被置 false。

**根因**: 生成器是**同步对象**（std::thread + Drop impl stop()）。`let _generator = {...}` 绑定在 `if config.sfu_produce { ... }` **分支块内**——分支执行完（ready 日志后 `} else {`）即离开作用域 → Drop → stop() → running=false → 线程首轮循环即退出。原 B5 代码是 `tokio::spawn` detached task（不受作用域影响），替换时未意识到同步对象的作用域语义差异。

**解法**: 帧生成器提升到 main 级作用域：`let mut frame_generator: Option<VideoFrameGenerator> = None;`（main 开头声明），分支内 `frame_generator = Some(generator);`，main 结束才 Drop。

**验证**: `ps -L -p <pid> -o comm | grep omsp` 线程持续存在；server 日志 key frame 间隔 2.0s（PIT-76 不回归）；浏览器首帧渲染 + 左上角时间戳水印。

**禁止**: 生命周期需超出分支的对象绑定在分支块内（if/loop/块表达式）——检查对象是否有 Drop 副作用（线程/连接/文件）；异步 spawn 对象（JoinHandle）可脱离作用域，同步对象不行。

## PIT-82: 双数据源交替 setState 覆盖 — stats 面板闪烁 (2026-08-11)

**症状**: Web stats 面板不断闪烁，编码器字段一会显示"OpenH264"一会"-"，浏览器字段一会数值一会 0。

**根因**: 两个数据源（浏览器 getStats 2s 轮询 + Host encoder_status 2s 上报）各自回调**不完整 metrics 对象**，
前端 setMetrics 直接整体替换 → 交替覆盖（getStats 回调缺 encoder 字段 → 面板编码器显示 fallback；
encoder_status 回调缺浏览器字段 → 连接质量显示 0）。非渲染问题，是状态管理问题。

**解法**: 单一合并累加器 — `emitMetrics(partial)` 内部 `mergedMetrics = {...merged, ...partial}` 后整体回调，
部分字段只覆盖不重置。码率同轮修复: 累计 bytesReceived 当瞬时值 → 增量计算（字节差/时间窗）。

**验证**: 3 次采样（间隔 2.5s 覆盖 2s 上报周期）字段稳定: libvpx/VP8/30fps/软编。

**禁止**: 多数据源分别回调不完整对象直接 setState 整体替换；累计统计值当瞬时值展示。

## PIT-83: mediasoup 动态 PT 池冲突 — 显式 PT 撞自动分配 (2026-08-11)

**症状**: Router 创建失败 `RTP capabilities generation error: Duplicated preferred payload type 100/102`——VP9/AV1 加入 default_router_options 后，每次 transport 创建都失败，host 无法协商。

**根因**: mediasoup-rs 的 `DYNAMIC_PAYLOAD_TYPES = [100..127, 96..99]`（ortc.rs:27）——**池首 100-102 与自动分配交互冲突**。机制细节：generate_router_rtp_capabilities 对显式 PT 从池移除（retain），但**池首值（100/101/102）与 supported codecs 生成路径存在隐藏占用**——实测 100/102 冲突、101 不冲突（H264 原有）、97/99（池尾）稳定。Rust 侧 media_codecs 打印无重复，但生成时仍报重复（跨 Rust/C++ 校验路径差异）。

**解法**: 新增 codec 的显式 PT 避开动态池首部——用**池尾 97/98/99**（VP9=99, AV1=97 实测稳定）；Host offer PT 映射同步（PIT-51: produce PT 必须与 router 一致）。

**验证**: `docker compose logs server | grep "Router created"` 应出现；host codec=vp9/av1 produce 成功 + 浏览器渲染。

**禁止**: 新 codec 显式 PT 用 100-102（池首）；Router 创建失败时只查 media_codecs 内部重复（无重复也可能生成冲突）——先用池尾 PT 实验。

## PIT-84: python 批量替换脚本 assert 失败 → 全盘无写盘 (2026-08-11)

**症状**: 多次批量替换脚本（web-stats 修复、sfu-client 修补）在**最后一个** assert 失败 → 整个脚本中止 → **前面已成功的替换全部丢失**（写盘在脚本末尾）→ 重跑时必须重新构造所有 old 文本。

**根因**: 脚本模式 `for each block: assert → replace → ... 最后 open(p,'w')`——单块 assert 失败即 panic，写盘永不执行。

**解法**: ① 批量替换脚本**逐块写盘**（每块 replace 后立即 open write）或 ② 全部 assert 前置（先验证所有 old 存在再统一替换）或 ③ 失败时保留中间结果（try/finally 写盘）。

**验证**: 脚本执行后 `grep -c "新内容" <file>` 确认生效；失败的脚本重跑前先确认哪些块已写盘。

**禁止**: 多块替换脚本在末尾一次性写盘；assert 失败后假设前面已生效。

## PIT-85: Jetson(linux-aarch64) host/client 构建 — conda 工具链无法链接 JetPack 系统库，统一改系统工具链 (2026-08-12)

**症状**: Jetson 上 `cargo build -p audemsp-host -p audemsp-client` 链接失败，错误随阶段演进：`cannot find -lv4l2` → 传递依赖 `libv4lconvert/libEGL/libnvrm_mem/libnvos not found` → `libpthread.so.0: undefined reference to __twalk_r@GLIBC_PRIVATE`。此前 `pixi.toml` 缺 `linux-aarch64` 平台 → bootstrap 报 `unsupported-platform`。

**根因**: 该机器是 Jetson（`/usr/src/jetson_multimedia_api` 存在），webrtc-sys 检测到 Jetson MMAPI 即启用 JetPack 硬编，链接 `nvv4l2/nvbufsurface/nvbuf_utils/v4l2`（预编译 libwebrtc.a + 系统库）。conda 交叉工具链（GCC 14.4/glibc 新）与 JetPack 系统库（glibc 2.35）**根本性不兼容**：① 可执行链接（-pie）的传递依赖搜索不用 -L，只用 -rpath-link/-rpath；② `cargo:rustc-link-arg` 不从 rlib 传播到最终二进制（最初两处修复「v4l2 精确路径 + rpath-link」均无效，链接命令实证无此参数）；③ 把系统 multiarch 目录加入搜索 → 拉入系统 glibc → 与 conda glibc 符号冲突；④ 加系统目录还遮蔽 libstdc++（GCC14→GCC10）。

**解法（正确方案）**: 在 Jetson 平台**统一改用 JetPack 系统工具链**（与 livekit 官方 Jetson 流程一致，C18）：
1. pixi.toml 加 `linux-aarch64` 平台 + `[target.linux-aarch64.activation.env]`：`CC=/usr/bin/gcc CXX=/usr/bin/g++ CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/gcc CFLAGS=CXXFLAGS=LDFLAGS=""`（pixi env 在 conda activate.d 之后应用 → 压过 conda 的 CC/CXX 及 rust.sh 的 LINKER env）。
2. .cargo/config.toml `[target.aarch64-unknown-linux-gnu]`：`linker="/usr/bin/gcc"` + `rustflags=["-C","link-arg=-B/usr/bin/"]`。
   - **`-B/usr/bin/` 是必要项（团队审核发现 + 实证）**：pixi PATH 把 conda bin 放首位 → 系统 gcc 的 collect2 经 PATH 找到 conda bin/ld（GCC14 ld，搜 conda sysroot）→ 传递依赖仍失败。`-B/usr/bin/` 强制用系统 binutils（as/ld）→ 原生找到 /usr/lib/aarch64-linux-gnu + tegra。
3. vendor/webrtc-sys/build.rs **回滚**到上游 `cargo:rustc-link-lib=dylib=v4l2`（系统 gcc 原生能找 libv4l2）。

**验证**: `bash audemsp.sh build host` → `Finished`；`ldd target/debug/audemsp-host | grep -c "not found"` = 0；`strings <rlib> | grep GCC:` 含 `(Ubuntu 10.5.0...)` 系统 gcc；二进制可运行（无 WS server 时报连接拒绝属正常）。

**禁止**: ① 依赖 `cargo:rustc-link-arg` 从 rlib 传播——它不传播；② 把系统 multiarch 目录整体加入 link-search/-L（遮蔽 libstdc++ + 拉系统 glibc 冲突）；③ 用符号链接伪造库路径（C20）；④ 用 `source .pixi/envs/default/activate` 验证环境——该脚本在 pixi 0.66 静默不生效（CONDA_PREFIX 空），会误用系统工具链造成**假成功**（曾致误判方案成功）。

## PIT-86: BWE 反馈闭环三段缺口 — produce rtcpFeedback 缺 transport-cc 导致 mediasoup TCCS 不启用 (2026-08-12)
- **症状**: host 已协商 transport-cc（answer SDP extmap 3 实证）+ produce headerExtensions 带 transport-cc，但实测发送码率停在 min 值（502k@640x360），mediasoup 端口 22s 无任何 RTCP 包；libwebrtc quality adaptation 把分辨率降到 640x360
- **根因**: mediasoup 启用 TransportCongestionControlServer 的**双重条件**（Transport.cpp:699-724）：① produce rtpParameters.headerExtensions 有 transportWideCc01 ② **codecs[].rtcpFeedback 必须含 {"type":"transport-cc"}**。produce 参数只补了 ① 缺 ② → TCCS 不创建 → 无 transport-cc feedback → host BWE 无输入。另两个缺口：浏览器 consume 侧 buildRemoteSdp 无 extmap（feedback 源头断）+ videoRtpCapabilities 无 headerExtensions（mediasoup 输出 RTP 不加扩展）
- **解法**: 三段同步修复 — ① host 自构 offer 补 extmap/rtcp-fb（T1）② produce 参数补 headerExtensions（T2）+ rtcpFeedback transport-cc/nack/pli/fir（T4）③ 浏览器 consume 侧 buildRemoteSdp 补 extmap + rtpCaps 补 headerExtensions（preferredId/preferredEncrypt/direction 三字段，mediasoup-rs RtpHeaderExtension 结构）
- **验证**: 浏览器接收 1987-2003 kbps（max=2000 命中）+ 1280x720 恢复 + 30fps + 关键帧 2s；e2e_sfu 4/4
- **教训**: produce 参数必须完整镜像协商能力（headerExtensions + rtcpFeedback 缺一不可）；BWE 是端到端闭环（host offer → produce → mediasoup TCCS → consume rtpCaps → 浏览器 feedback → 转发回 host），任何一段断都表现为"码率停在 min"

## PIT-87: host ICE Failed 无重连 — server 重启后 host 永久挂起 (2026-08-13)
- **症状**: `restart server`（容器重建, mediasoup WebRtcServer 重启）后, host 进程仍活着但 `SFU ICE state: Failed` / `PC state: Failed`, server 侧 peer 被清理（rooms 空）; web play 显示 "No active devices"; host 无恢复行为
- **根因**: host SFU 流程是**一次性协商**（create transport → connect → produce → 帧循环），无 ICE Failed 监听/重连/退出逻辑——mediasoup 侧断开后 host 永久挂着
- **解法**: ✅ 已修复 (2026-08-13, 05d89db) — `on_ice_connection_state_change(Failed) → error 日志 + exit(1)`, 由守护拉起（systemd Restart=always / audemsp.sh start host）; 验证: server 重启 → Disconnected → Failed → 进程 10s 内退出
- **验证**: `pgrep -x audemsp-host` 后 grep host 日志 "ICE state"; server 重启后 host 应能在 30s 内自愈
- **教训**: 诊断"web 拉流失败"先查 host 进程/ICE 状态 与 server room（`/api/admin/rooms`）; 9800 入口的 embedded dist 需 `npm run build` + 重启 server 才更新（rust-embed 编译期嵌入）

## PIT-88: cargo fmt 无路径过滤 — 误格式化整个 workspace 112 文件 (2026-08-12)
- **症状**: `pixi run cargo fmt -- crates/audemsp-host/src/sfu_media.rs` 把整个 workspace（112 文件, 3103 insertions）格式化——`cargo fmt` 的 `--` 后参数**不是路径过滤**，fmt 永远处理全部 target；且当前工作区历史格式与 rustfmt 期望不一致（rustfmt 版本漂移），全量 fmt 产生巨大 diff
- **根因**: 误以为 `cargo fmt -- <path>` 能单文件格式化（rustfmt CLI 支持单文件，但 cargo fmt 包装器不支持路径参数）; 工作区历史格式与当前 rustfmt 版本漂移（预存在）
- **解法**: `git checkout -- .` 全量恢复（本次无数据损失）; 需要单文件格式化时用 `rustfmt --edition 2024 <file>`（若可用）或**手动保持格式**（不跑 cargo fmt）
- **验证**: 格式化后 `git diff --stat | wc -l` 必须 == 目标文件数; `git status --short | wc -l` 控制在目标范围
- **禁止**: 任何 `pixi run cargo fmt` / `cargo fmt` 无差别运行（含 `-- <path>` 形式）— workspace 存在 rustfmt 版本漂移, 单文件需 rustfmt 直接调用

## PIT-89: 外部无差别全局替换破坏保留面 (2026-08-13)
- **症状**: 用户终端 16:10:58 执行批量 audemsp→mediaservo 替换, 污染 33 文件（5 memorys + 28 docs/research + 2 vendor 源）——D209 历史改名记录被改写为 "OMSPBase → MediaServo"（失去 AUDEMSP 中间态）、D221 变 "MediaServo → MediaServo"（自指荒谬）、调研存档 "对 AUDEMSP 的启示" 语义失实
- **根因**: 全局 sed/python 替换不区分保留面边界; 约定（D221 条款）无法强制外部脚本行为
- **解法**: git checkout 恢复全部污染文件; 保留面边界需**工具链强制**而非约定——建议: memorys/下文件加入 git hook 保护或文档标注 "禁止全局替换"
- **验证**: `grep -rn "AUDEMSP" .agents/memorys/decisions.md` — D209 应为 "OMSPBase → AUDEMSP", D221 应为 "AUDEMSP → MediaServo"（非自指）
- **教训**: 全仓替换类操作必须排除保留面目录（.agents/memorys/ + research 存档）; 发现历史记录语义反转（X→Y 变 X→Z）立即 git checkout 恢复

## PIT-90: 重命名后旧名进程/容器残留占端口，新脚本管不到 (2026-08-14)
- **症状**: D221 重命名后 `mediaservo.sh start host` 报 `Address already in use (9801)`；host 连信令 PSK auth failed；`stop server` 也释放不了 9800
- **根因**: 重命名前的 `audesp-host` 进程 + `audesp-server-1` 容器（compose project=`audesp`）仍在运行，占着 9801/9800。新脚本按**新名**杀进程（`pkill -x mediaservo-host`）、且 `docker compose -f docker-compose.dev.yml stop server` **只管 `mediaservo` 这一个 compose project**——都碰不到旧名 `audesp` 的残留进程/容器
- **解法**: `ss -tlnp | grep <port>` 定位占用者 → 旧进程按 PID `kill <pid>`（root/Docker 进程用 `docker stop <container>` 或 `docker compose -p <old-project> down`）→ 再启新服务
- **验证**: `ss -tlnp | grep -E '9800|9801'` 应只剩新 mediaservo 进程；`docker ps -a | grep -i audesp` 应无 Up 容器
- **教训**: 重命名后启动新服务前，先查旧名残留：`ps -eo pid,comm | grep <oldname>` + `docker ps -a | grep <oldname>`；**`docker compose stop` 只释放自己 project 内容器的端口，释放不了别的 project 容器占的端口**

## PIT-91: admin dist 在 build.rs 跑过后才构建 → 不嵌入，需 cargo clean；"optional" 是假象 (2026-08-14)
- **症状**: `pnpm build` 建好 `www/apps/admin/dist` 后，server 构建仍报 `admin dist/ not found` + `couldn't read .../out/embedded_admin_dist.rs: No such file` + `include!(...)` 编译错误
- **根因**: build.rs 每构建只跑一次；它在 dist 存在**之前**就跑过（未生成 `embedded_admin_dist.rs`），cargo 缓存该结果并回放警告；而源码**无条件** `include!(concat!(env!("OUT_DIR"), "/embedded_admin_dist.rs"))` → 文件不存在即编译失败。**build.rs 注释自称 "admin SPA is optional (warn but don't fail)"，但 include! 无条件 → "optional" 意图实际是坏的：dist 缺失=构建必挂**
- **解法**: `cargo clean -p mediaservo-server` 强制 build.rs 重跑（重跑后发现 dist、生成嵌入文件）；根治：先 `pnpm build` 再编 server，或把 include! 真正条件化修复 optional 假象
- **验证**: `ls www/apps/admin/dist/index.html` 存在；server 日志无 `admin dist not found`；`curl /admin` 返回 200
- **教训**: build.rs 生成文件 + 源码 include! 的组合，若生成条件（如 dist 存在）在构建中途才满足，必须 `cargo clean -p` 强制重跑；"optional" 必须让 include! 真正条件化，否则名不副实。关联 PIT-13（cargo clean -p 与 build script 缓存）

## PIT-92: Recorder worker 残留代码段 — 重复编码首帧导致无 trailer (2026-08-17)

- **症状**: 闭环测试生成的 MP4 ffprobe 报 "moov atom not found"（文件不完整）
- **根因**: python 批量替换时残留了旧 while 循环 → worker 完成正常循环后再次 `encode_and_mux(first)`
  把首帧二次编码 → muxer 遇时间戳倒退写失败 → 函数提前 Err 返回 → **write_trailer 从未执行**
- **解法**: 删除重复段；确保 worker 收尾路径（flush→trailer）唯一
- **验证**: `ffprobe -v error file.mp4` 无 moov 报错；`ffmpeg -v error -i file -f null -` 解码零错误

## PIT-93: codecpar 手动填缺 extradata — codec_name=unknown (2026-08-17)

- **症状**: MP4 文件可打开但 ffprobe `codec_name=unknown`，无法解码
- **根因**: 手动填 `codecpar{codec_id,width,height,format}` 未复制 **SPS/PPS extradata**（编码器运行时才生成）
- **解法**: 复制完整参数 `stream.copy_parameters_from_context(&enc.0)`（ffmpeg-the-third 的 Encoder(pub Context)
  保留 avctx 指针，open 后仍可访问）；官方 muxing.c 模式如此
- **验证**: `ffprobe -show_entries stream=codec_name` 输出 `h264`；`decode_exit=0`

## PIT-94: FFmpeg time_base 单位不匹配 — duration 假时长 (2026-08-17)

- **症状**: MP4 duration=117s（实际 1.8s），r_frame_rate=0/0
- **根因**: encoder/stream time_base=1/fps=1/30，但喂给 avframe 的 pts 是 **µs**（源帧 ts_mono_ns/1000）——
  FFmpeg 把 µs 值当 30fps tick 解释 → 每帧 64s 巨额 pts
- **解法**: time_base 统一 `Rational(1, 1_000_000)`（µs 标尺）与 pts 单位一致
- **验证**: `ffprobe -show_entries format=duration` = 1.799s（55帧@30fps ≈ 1.83s）✓

## PIT-95: 磁盘满致 ld Bus error — workspace 回归假失败 (2026-08-17)

- **症状**: `cargo test --workspace` 多 crate 报 `error: linking with cc failed: collect2:
  fatal error: ld terminated with signal 7 [Bus error], core dumped`
- **根因**: 根分区 99% 满 (仅 1.1G 可用) — target/debug/deps 11G + build 2.7G; ld 写临时
  文件失败触发 bus error。深层原因: deck 引入 ffmpeg-the-third 双版本链 + 全量测试二进
  制膨胀, 复现早前 (mediaservo-rename T4) 的"疑磁盘/并行竞态"
- **解法**: `cargo clean` (释放 17G → 84% 使用率) 后重跑。预防: 定期清理旧 target;
  CI 用 dev 镜像预构建 (D207) 避免本地重复构建
- **验证**: `df -h /` 可用 >10G; cargo test --workspace 无 linker 错误

## PIT-96: supportsReasoning 标注错误 → reasoning_content 被摊进 content 文本 (2026-08-17)

- **症状**: 推理模型的思考过程以 `<thinking>` 标签形式混入 content 存储，快模型（fast 层）读历史时消费到推理模型的完整思维链，上下文膨胀 + 格式串扰；多轮后 token 成倍燃烧。
- **根因**: provider 模型定义 `supportsReasoning: false`（premium-max/deepseek-v4-pro 等）与 OMO 层 `reasoningEffort: "high"` 直接矛盾——适配器被告知"此模型不支持推理"→ 不将 `reasoning_content` 解析为结构化 thinking part，降级为普通文本处理；且 fast 层未显式设 low，网关默认全量输出 thinking。
- **解法**: ① `supportsReasoning` 与模型实际能力对齐（5 个推理模型 false→true）；② fast 层 8 agent 显式 `reasoningEffort: "low"`；③ `compaction.tail_turns: 15` 保留尾部原文；④ 验证：session 存储应出现 `"type":"thinking"` part 而非 content 内 `<thinking>` 文本。
- **验证**: `grep '"supportsReasoning"' ~/.config/opencode/opencode.jsonc`（推理模型=true）；`grep -c '"type":"thinking"' ~/.local/share/opencode/storage/session/*.json`（结构化 part 存在）。

## PIT-97: OMO 配置迁移把 `model`+`fallback_models` 写成 `models` — z.$strip 静默丢弃，模型回落默认值 (2026-08-18)
- **症状**: `.omo/omo.jsonc` 中 agents 配了模型但实际不生效（agent 用插件内置默认模型）；无任何报错/警告；categories 看起来"生效"但语义是回退列表
- **根因**: OMO 迁移时把 `model`+`fallback_models` 两个字段合并成了 `models`（复数）；v4.19.4 schema 中 `agents.*.models` 不存在（`models` 仅 `categories` 有，语义是回退别名），且 validate.ts `parseConfig` 用 `z.$strip` safeParse → **未知 key 静默丢弃**，配置被 strip 后只剩 temperature/reasoningEffort
- **解法**: agents/categories 一律用 `model`（单数主模型）+ `fallback_models`（复数回退链）；对照迁移备份 `.omo/migration-backup-*/oh-my-openagent.jsonc`（旧格式即正确格式）
- **验证**: `grep -c '"models"' .omo/omo.jsonc` = 0；`grep -c '"model"' .omo/omo.jsonc` = 19（11 agents + 8 categories）；`grep -c '"fallback_models"' .omo/omo.jsonc` = 19；重启 opencode 后 agent 实际使用配置模型
- **教训**: z.$strip 静默丢 key 是配置"看似生效实则无效"的最隐蔽形态——不报错不警告；任何配置迁移/改动后必须 diff 备份 + grep 关键字段验证，不能只看文件存在（关联 C27）

## PIT-98: 仓级重命名与运行中子代理冲突 — 被 git checkout 整体冲掉 (2026-08-18)
- **症状**: mediaservo_ 前缀重命名（10 文件 ~1050 处）应用后，link-c 代理已完成但 deck-c 代理仍在运行；deck-c 代理提交竞态修复时把重命名误判为 "edit 工具污染"（提交信息明说），`git checkout 恢复全 bindings/c` → 全部重命名改动丢失，三 crate 源码回到 ms_*，需完整重做（重命名 → 重建 → 三端 e2e）。
- **根因**: 重命名时 deck-c 代理（bg_c1ad52e1）尚未结束（其后又提交 5a27374），代理在工作区执行 git checkout 恢复其认知中的"污染"；编排者未等 ALL 代理完成通知就执行仓级操作。
- **解法**: 重命名/批量替换后立即验证（grep ms_ = 0）；重做时确认代理已全部结束（git log 静止 + 无 background 任务在跑）。代理侧: 禁止对未触碰文件执行 git checkout/restore 全目录。
- **验证**: `grep -rc "ms_" bindings/c/*/src bindings/c/*/include bindings/c/*/examples` 全 0；`readelf -W --dyn-syms target/debug/libmediaservo_*.so | grep -c " ms_"` = 0。
- **教训**: 仓级重命名/跨文件批量编辑是"代理并发禁区"——必须先等全部子代理完成（含其后续修复提交），再执行；重命名后必须符号级验证（readelf），不能只看文件内容。

## PIT-99: ffmpeg-the-third 链接标志跨 crate 传播不完整 — .node 仅 libavdevice 致 Protocol not found (2026-08-18)
- **症状**: napi-rs 绑定（bindings/node）的 Player open 报 `open input: Protocol not found`；deck-c 的 .so 同环境工作（90 帧回放）
- **根因**: ffmpeg-the-third 的 build.rs 链接标志（cargo:rustc-link-lib）跨依赖链传播不完整——napi cdylib 产物 DT_NEEDED 仅 libavdevice.so.63（缺 avformat/avcodec/avutil），deck-c 产物 4 库齐全
- **解法**: napi crate build.rs 显式补 `cargo:rustc-link-search=native=<pixi lib>` + `rustc-link-lib=dylib={avformat,avcodec,avutil,avdevice,swscale,swresample}`（PIXI_PROJECT_ROOT env）
- **验证**: `readelf -d libmediaservo_node.so | grep NEEDED` 含 4 个 libav*；Player 打开 mp4 解码 16 帧
- **教训**: 依赖第三方 C 库的 cdylib，构建后必须 readelf 核对 DT_NEEDED 与对照产物一致；链接标志传播不能假设跨 crate 完整

## PIT-100: deck Recorder::record 阻塞至 stop — 直接 await 致 JS 死锁 (2026-08-18)
- **症状**: node 绑定 `await rec.record(cam)` 永不返回（timeout 杀）；录制已启动（x264 日志）但 stop 永远不执行
- **根因**: `Recorder::record(frames)` 语义 = 消费帧流至 stop/结束才返回（worker 生命周期）；napi 直接 await = 死锁（stop 在 await 后，永不达）
- **解法**: 后台任务 + stop_signal（deck-c C ABI 同款模式）：take recorder + recorder.stop_signal() 存共享 → spawn task → stop() 触发 signal → worker flush+trailer
- **验证**: 录制→回放闭环（1.5s/16 帧）+ node:test 闭环用例
- **教训**: 异步 API 的"阻塞至外部信号"语义，绑定层必须后台化（spawn + 信号），await 直调 = 死锁

## PIT-101: conda 工具链 libstdc++ 与系统 node ABI 不匹配 (2026-08-18)
- **症状**: require .node 报 `libstdc++.so.6: version CXXABI_1.3.15 not found`（系统 6.0.30/gcc12 无 1.3.15；conda gcc14 产物需要）
- **根因**: pixi conda 工具链（gcc 14.4 → CXXABI_1.3.15）编译的 .node 被系统 node 用系统 libstdc++（gcc 12）加载
- **解法**: 运行加 `LD_PRELOAD=$PWD/.pixi/envs/default/lib/libstdc++.so.6`；分发按目标系统编译 napi 平台二进制（livekit 同——每平台预编译）
- **验证**: LD_PRELOAD 后 .node 加载成功（exports 正常）
- **教训**: 混合工具链（conda 编译 + 系统运行时）的 C++ ABI 匹配检查；napi 平台二进制分发矩阵的必要性

## PIT-102: "订阅端跨发布端崩溃 stale" 是测试断言工件 — latest-slot 吞掉重启归零帧 (2026-08-19)
- **症状**: C5 crash_recovery e2e（杀 capturer → oxmgr 重启）断言"旧订阅端不再收帧"持续失败；探针"新订阅端正常收帧" → 误判为 iceoryx2 订阅端跨发布端重启不恢复（探针结论"stale"）
- **根因**: ① iceoryx2 0.9.3 实际自动恢复（seq 调试实证：重启点 seq 2→0 归零且后续 0..644 连续无缺口）——旧订阅端连接照常工作；② 失败原因是测试自身：FrameBus 是 latest-slot（一帧槽），重启后头几帧（seq 0/1）在重启探测轮询（500ms）完成前已被后续帧覆盖，断言循环此后取到的全是 seq≥杀前基线 的帧 → 永久误判 stale
- **解法**: 判别式改为确定性可捕获：杀前等 ≥30 帧抬高基线（seq≥29）+ 后台 drainer 全程记录 seq，断言"出现 seq < 基线"（重启实例归零必被 drainer 捕获）；测试内 [record] enabled 使 host-recorder 成为真实长生命周期订阅端（pid 不变 + running 断言）
- **验证**: crash_recovery 3/3 稳定（~3s/run）；host 全量绿；link framebus_crash_recovery 2/2（64B@10fps + 1080p@30fps 双参数）
- **教训**: 故障注入测试的断言必须能捕获"瞬态信号"（latest-slot 下别等取到归零帧——窗口已被轮询延迟吃掉）；先验证"被断言方是否真的故障"再下结论（seq 全量记录是金标准）；iceoryx2 0.9.3 发布端 SIGKILL 重启后订阅端连接自动重建（容器 change counter 驱动），无需应用层干预

## PIT-104: mediasoup-rs 0.24.1 worker→app 通知通道整体失效 (2026-08-19, H1)
- **症状**: DataConsumer.on_message / on_data_producer_close / Worker.on_close 回调全部静默不触发（回调闭包被 drop，同步通道报 Disconnected/Closed）；请求-响应全部正常（dump/get_stats/produce/consume 均通）。官方 mediasoup-rs data_consumer::tests::data_producer_close_event 同构复刻（plain transport + future::block_on + async_oneshot）在本部署同样失败。
- **根因**: mediasoup-rs 0.24.1 channel 通知分发（worker→app 通道）在本部署失效。已排除：worker 侧路由（consumer stats messages_sent=1 实证 Router::OnTransportDataProducerMessageReceived 投递成功，官方源码逐级核对 DirectTransport::SendMessage→ChannelNotifier::Emit→ChannelSocket::Send→channelWriteFn）；fbs 事件映射（DATACONSUMER_MESSAGE 解析路径完整）；tokio 交互（future::block_on 复刻同样失败）。丢失点为 Rust 侧通知分发（channel.rs 缓冲/订阅生命周期，疑 buffer_messages_for guard 竞态）——所有通知类型一致静默丢失，无 error 日志。
- **解法**: H1 范围内不可修（upstream 域）——data_message_roundtrip_direct 标 #[ignore] 文档化；e2e 以实体创建 + worker 侧 stats 指标证明路由；host 侧 SFU-DC 消息接线（H2）依赖上游修复或走 DirectTransport 绕行方案（需用户决策）。
- **验证**: `cargo test -p mediaservo-server --features sfu-mediasoup --lib sfu::` — 5 过 1 ignore；e2e_sfu 5/5。
- **教训**: mediasoup-rs 的"通知型"事件（on_message/on_trace/on_close/on_data_producer_close）此前从未在仓库 e2e 中被实际触发（现有测试全走请求-响应）；接入任何依赖通知的事件前，先用官方测试同构复刻验证通知通道可用（本次复刻即暴露部署级失效）。归属: 修复时先对照 mediasoup-rs upstream（github.com/versatica/mediasoup rust-0.24.1 分支 channel.rs 通知分发）。

## PIT-105: webrtc-sys 音频发送链路不产 RTP — AudioTrackSource 收 PCM 但 outbound 零包 (2026-08-19, H2)
- **症状**: host-audio/e2e 音频参与者完整协商（answer 含 `a=sendonly` + ssrc + opus/48000/2, DTLS/ICE Connected），capture_frame 逐帧成功（tone 10ms 帧推入 AudioTrackSource, queue 模式 sink 交付实证 70 次回调），但 server 侧 producer `rtp_stats` 恒 0（PROD-TRACE 零事件, PROD-DUMP scores 空/初始 10）；host 侧 outbound-rtp bytesSent=0。
- **根因**: 未定位（vendor libwebrtc 内部）——已排除: ① SDP 协商（answer 正确 sendonly+ssrc）② 传输（DTLS 连接实证）③ 源→轨道 sink 链（FFI 探针: capture_frame→AudioTrack sink 回调 70 次, livekit 快路径/queue 双路径均通）④ external_audio_source.patch 存在性（prebuilt libwebrtc.a 字符串实证 12 处）⑤ 帧节奏/大小（10ms/480 样本校验通过, 无 queue-full 拒绝）。丢失点在 libwebrtc 音频发送通道（LocalAudioSinkAdapter 挂载或 channel StartSend 状态）——需要 C++ 级对照程序（/tmp/opencode/pull_webrtc_test.cpp 半成品同源）或升级 livekit webrtc fork 验证。
- **解法**: H2 范围内不可修（vendor 域）——音频 RTP 媒体面证据（byte_count>0）挂起；H2 交付完整接线（信令/transport/produce/consume/统计/策略）+ 文档化阻塞；e2e 断言 wiring 证据（kind=Audio + 统计可达）。修复优先级: 对照 livekit-go 官方 publish 流程写 C++ 最小复现（C11），或换 webrtc-rs TrackLocalStaticSample 音频路径（需先验证 webrtc-rs ICE vs mediasoup）。
- **验证**: e2e_audio_conf 2/2（3 方 produce/consume + 4031 负例）+ host_audio_e2e 2/2（进程全流程+优雅退出）；`docker logs` PROD-TRACE 计数 0 为 PIT-105 复发判据。
- **教训**: "FFI 存在 + 源侧交付通" ≠ "RTP 出包"——音频发送链有五段（源→轨道→sink 适配器→媒体通道→编码器→RTP），逐段实证才能定位；与 PIT-104 同属 vendor 集成盲区，接入新 FFI 能力前先做端到端最小验证（本轮的 FFI 探针 audio_source_sink_probe 即为该模式）。

## PIT-107: host-recorder MP4 mux 失败 — libwebrtc 内嵌 demuxer-only 静态 FFmpeg 抢先满足 ffmpeg-the-third 符号 (2026-08-20)
- **症状**: host-recorder 落盘失败 `[AVFormatContext] Unable to choose an output format for '.../cam0.mp4'` + `recorder worker failed: io: open output: Invalid argument`；recorder_e2e 2/4（坏参/disabled 绿，两真进程闭环红）；deck closed_loop/独立 deckrec/C 探针全部正常。
- **根因**: livekit 预构建 `libwebrtc.a` 内嵌 demuxer-only 静态 FFmpeg（ff_*_demuxer 有、muxer 零）；host 二进制最终链接时 deck 的 ffmpeg-the-third `av_guess_format` UNDEF 被 webrtc-sys rlib 内嵌 `format.o`（静态副本）抢先满足（`ld --trace-symbol=av_guess_format` 实证 definition 在 libwebrtc_sys rlib）→ avformat_alloc_output_context2 走静态副本（无 mp4 muxer）→ guess 失败。gdb 断点确认 av_guess_format 落主二进制 PIE 地址。
- **解法**: 归属 webrtc-sys 构建层——对 libwebrtc.a 的 av* 符号 `objcopy --prefix-symbols` 或控制链接顺序（动态 -lavformat 先于静态 webrtc）；修复后全量回归 webrtc/host。
- **验证**: `gdb -batch -ex 'break av_guess_format' -ex run --args host-recorder ...` → 符号落主二进制 = 复发判据；`ld --trace-symbol=av_guess_format` 输出 definition 在 webrtc_sys rlib = 根因判据。
- **教训**: 预编译静态库（尤其 libwebrtc 这种巨型 blob）可能内嵌同名 FFmpeg/OpenSSL 等符号 — 与新 FFmpeg 绑定同进程共存 = 符号抢先满足竞态（与 C21 双 OpenSSL 冲突同族）；"本机某进程/某二进制能用" ≠ "目标二进制能用"，须在目标进程内验证（gdb/ld trace 二件套）。

## PIT-108: 人工部署演练发现三集成缺口 — host-audio --room / Pusher stats 发布权 / devices 配发实操 (2026-08-20)
- **症状**: 本机全流程部署（install host → init → token → start）后：① host-audio errored（缺 --room）② streamer 推流状态永空（bytes_sent=0）但 server 实际收帧 ③ 设备认证 4010 Unknown（已注册却失败）
- **根因**: ① translate.rs oxfile 未给 host-audio 生成 `--room audio-<room>`（H2 必需参数，G1/I1 只接了 agent/streamer/recorder）② acl.rs Pusher 矩阵 publish=[]——streamer 的 stats/stream-<id> 发布被静默拒（E2 审查 M3 已注"实盘未验证"）③ devices.yaml 配发是人工编辑——YAML 结构错误（条目插在注释区）→ server 畸形 fallback 空注册表（G2-M3 warn-only，无 fail-fast）→ 4010
- **解法**: ① translate.rs host-audio 生成 --room（signaling_room 缺省 vehicle）② acl.rs Pusher publish += stats/*（矩阵 + 测试同步）③ 演练教训: devices 配发需 CLI 辅助（H 阶段 hash-device 预留在案）; G2-M3 畸形 fail-fast 升级建议
- **验证**: 修复后 7 进程全 running + server 收关键帧（ssrc:1223256448）+ bytes_sent=5506/239 帧/connected=true
- **教训**: 脚本 e2e（e2e-install-host.sh/e2e-package.sh）只验证布局/冒烟，未覆盖"生产语义"（进程真实职责/ACL 门/凭证配发）——人工端到端部署演练是集成缺口的必要验证层

## PIT-103: admin API 零认证 — check_auth 死代码（G2 顺带发现，2026-08-20）
- **症状**: admin REST 端点（rooms/stats/config/kick）无 token 直接 200；security 审计发现 check_auth 从未被调用（死代码）
- **根因**: 早期实现写了认证函数但未挂中间件——功能"看起来有"实则零保护（PIT-54 类"静默失效"）
- **解法**: JWT 中间件全路由挂载（Bearer header + events WS ?token=）+ admin_auth_required RED→GREEN 测试 + H3 前端登录页/路由守卫（用户驱动）
- **验证**: `curl -s -o /dev/null -w "%{http_code}" http://127.0.0.1:9800/api/admin/rooms` 无 token = 401
- **教训**: 安全关键函数"存在但未接线"= 不存在；auth 类功能必须有负向测试（无凭证必须失败）

## PIT-106: rtc_ice_candidate 消息名错配 — serde snake_case vs 客户端字面（2026-08-20）
- **症状**: 浏览器 consume 视频帧不到达（status.md Web UI 🟡 根因）；ICE candidate 静默丢弃
- **根因**: 客户端发 `"rtc_ice_candidate"`，server 的 `RTCIceCandidate` 变体 + `rename_all="snake_case"` 期望 `"r_t_c_ice_candidate"`——字面与 serde 派生名不一致，消息被静默丢（非白名单）
- **解法**: 协议变体加 `#[serde(alias = "rtc_ice_candidate")]`（additive）+ 客户端入站双名兼容 + vite proxy `ws:true` 附带根因
- **验证**: Playwright 19/19 + 浏览器 ONTRACK 1280x720 readyState 4（真实收帧）
- **教训**: serde rename_all 派生名 ≠ 人类直觉名——跨语言消息名必须由 wire 测试锁定（roundtrip + 别名测试）

## PIT-109: python 多块替换 assert 中途失败不写盘 — C10 规则 10 复发（2026-08-20）
- **症状**: 两次多块 python 替换（translate.rs 访问器、host.rs 模板）assert 失败后文件未更新——后续补写时又因"已存在调用处"误判跳过（检查条件用了调用处而非定义处）
- **根因**: 违反 C10（多块替换每块写盘或前置验证）；且"存在性检查"用模糊子串（调用处也算）导致跳过
- **解法**: 每块 replace 后立即写盘；存在性检查用精确定义特征（`pub fn signaling_server_url` 而非任意出现）
- **验证**: 补写后 `grep -c "pub fn signaling_server_url" translate.rs` = 1
- **教训**: C10 复发——检查条件必须精确（定义特征），勿用模糊子串

## PIT-110: 生产 compose 含 dev 凭证豁免 — I2 守卫部署语义削弱（2026-08-20）
> 2026-11-19 追记：已有 `gate-prod-compose-safety.sh` 门守护（生产 compose 禁 ALLOW_DEV* / 禁引用 dev 凭证文件），此事故形态可机检；启动守卫 guard_dev_credentials 放行时亦发 WARN（不再静默）。
- **症状**: 部署语义审查发现 docker-compose.yml（生产）也设 MEDIASERVO_ALLOW_DEV_CREDENTIALS=1 + 挂载 dev 账号文件——生产开箱即带 admin123
- **根因**: I2 fix 时"两个 compose 都设豁免"——dev 豁免逻辑被复制到生产（未区分环境语义）
- **解法**: 生产 compose 移除豁免 + 挂载 accounts.production.yaml（空模板）；带 dev 账号启动 = fail-fast 拒绝（强制真实账号）
- **验证**: `grep -c "ALLOW_DEV" docker-compose.yml` = 0；生产启动带 dev 账号 = panic
- **教训**: 安全豁免 env 必须按环境严格区分——dev 便利逻辑复制到生产 = 漏洞；compose 审查清单含"豁免 env 只应在 dev 文件"

## PIT-111: server 重启后 host 媒体面不自动恢复 — B1 只覆盖信令（2026-08-20）
- **症状**: server 重启（前端 rebuild 等）后，host streamer 显示 connected=true + bytes_sent 增长（本地统计），但 server 收 0 RTP、vehicle 房间 0 producer → web play 无帧
- **根因**: B1 信令重连覆盖网关/信令 WS；但 streamer 的媒体 PC（libwebrtc）只在启动时创建——server 重启销毁 mediasoup worker 全部 transport 后，host 侧 PC 未重建 → RTP 发往新 worker 无对应 transport 被丢弃（本地发送计数正常——"假推流"）
- **解法**: 临时 = `mediaservo-host restart`（重建媒体面）；长期 = streamer 检测信令重连后重建 PC/重新 produce（媒体面自愈——待实现，C5 崩溃恢复哲学的扩展）
- **验证**: restart 后 server ReceiveRtpPacket>0 + web play 有帧
- **教训**: 信令重连 ≠ 媒体恢复——双层面都要自愈；"本地 bytes_sent 增长"是假健康信号（对端无 transport）

## PIT-112: OxMgr [apps.logs] 路径 override 未接线 — daemon 忽略（upstream 缺陷）（2026-08-20）
- **症状**: oxfile 配 `[apps.logs] stdout = "logs/<name>.out.log"` 后日志仍写默认 ~/.local/share/oxmgr/logs/
- **根因**: OxMgr 0.5.0 oxfile.rs 解析出 stdout_log_override（merge_logs→flatten_logs）但 daemon 端 spawn 进程时忽略该字段（daemon.rs 只有测试用 None）——死配置
- **解法**: host apply/start 后自动 symlink oxmgr 日志到 <dir>/run/logs/（实例视图）；轮转由 OXMGR_LOG_MAX_SIZE_MB/MAX_FILES/MAX_DAYS（daemon env）控制
- **验证**: run/logs/host-*.out.log 链接可见 + tail 实时
- **教训**: 第三方配置字段"解析存在"≠"daemon 生效"——配置落地必须实证（C18/C11 官方行为核实）

## PIT-113: 多 oxmgr daemon 分裂 — 全局数据目录共享 + 二进制路径不同（2026-08-20）
- **症状**: host restart 报 "process not found"（全部）——进程在跑但 oxmgr 不认；随后进程全部消失
- **根因**: ~/.local/bin/oxmgr 老 daemon（8月18 起）与 install/bin/oxmgr（start 自动拉起的新 daemon）共用 ~/.local/share/oxmgr 数据目录——state.json 视角分裂（老 daemon 0 进程、新 daemon 管进程）；新 daemon 消亡时带走管理的 host 进程
- **解法**: OXMGR_DATA_DIR=<dir>/run/oxmgr 实例化——每个实例独立 daemon 状态/日志/轮转；多 PATH/多实例彻底隔离
- **验证**: run/oxmgr/ 存在 + restart 全量成功 + 单 daemon
- **教训**: 双二进制同数据目录 = 状态分裂；daemon 类组件数据目录必须实例化或全局唯一

## PIT-114: P2P 房间 SDP 全房间广播污染 web consume 协商（2026-08-20）
- **症状**: 浏览器 consume 时收到房间广播的 host 侧协商 SDP → setRemoteDescription 状态错乱（stable + m-line 顺序冲突）→ 协商失败无帧
- **根因**: vehicle 房间为 P2P 类型（Host 创建）→ SDP/ICE 全房间广播（Sdp.target 字段存在但 relay 未按 target 路由）——浏览器把无关 SDP 当自己的协商
- **解法**: sfu-client sfuMode 标志（startPlay 即置位）——SFU 流程全程忽略 sdp 广播 + 协商前忽略 ICE 广播；**transportId 判断不够**（create 请求发出到 transport_created 的窗口仍污染）
- **验证**: Playwright 1280x720 readyState=4 真实帧
- **教训**: 广播协议的消息必须按协商状态过滤（状态机门）；修复要看"整个流程窗口"而非单点

## PIT-115: Text file busy 系列 — 运行中二进制被覆盖失败（2026-08-20）
- **症状**: install host 报 bin/oxmgr busy、cp mediaservo-host busy——运行中进程占用二进制文件
- **根因**: ① install 自动 stop 只停 host 进程未停 oxmgr daemon（daemon 占用 bin/oxmgr）② monit（TUI）进程本身持有 bin/mediaservo-host
- **解法**: install 自动 stop 扩展（host 进程 + daemon）；cp 前停实例；monit 占用需用户退出
- **验证**: 重装成功全链
- **教训**: 自更新/重装的二进制替换必须考虑"谁在占用"（daemon/CLI 自身/TUI）——stop 清单要全

## PIT-116: C2 迁移丢失 EncoderStatus 上报 + oxmgr IPC 自动拉起 daemon（2026-08-20）
- **症状**: web stats 面板编解码器/帧率/编码耗时缺失；install host 反复 Text file busy（bin/oxmgr 被新 daemon 占用）
- **根因**: ① C2 streamer 重构未移植旧 host 的 EncoderStatus 周期上报（数据源缺失）② oxmgr IPC 命令在 daemon 未跑时**自动拉起 daemon**——install auto-stop 的 oxmgr CLI 调用（stop/daemon stop）自身制造新 daemon → 复制恒 busy ③ 全局 daemon（~/.local/bin）存在时 apply 复用（OXMGR_DATA_DIR 注入被绕过）
- **解法**: ① streamer 采集编码字段（StreamerStats 扩展 + get_stats 增量）→ agent 转发 EncoderStatus 信令 ② install auto-stop 改直接 pkill 进程族 + kill 占用（零 oxmgr CLI 调用）③ 杀全局 daemon 后 start 拉起实例 daemon（env 生效）
- **验证**: 浏览器收到 encoder_status + 面板 fps/耗时 + 重装成功
- **教训**: 功能迁移（重构）必须清单核对"旧实现有哪些能力"（EncoderStatus 遗漏）；第三方 CLI 的"自动拉起"副作用（IPC 命令非纯查询）；OXMGR_DATA_DIR 生效前提 = 无全局 daemon 复用

## PIT-117: oxmgr daemon 互斥 = TCP 端口 + 全局 unit 隐藏复活源（2026-08-20）
- **症状**: OXMGR_HOME 注入后实例 daemon 仍起不来/复用全局——run/oxmgr 空 + daemon 无 env；install 反复 Text file busy（daemon 被杀 1 秒内复活）
- **根因**: ① oxmgr daemon 互斥检测 = `daemon_socket_available(OXMGR_DAEMON_ADDR)`（TCP 端口）——只注入 OXMGR_HOME 时全局 daemon 占默认端口 → 实例 daemon 启动报 DaemonAlreadyRunning → apply 复用全局（数据/日志错位）② `oxmgr.service`（早期 `oxmgr service install` 装的全局 unit，Restart=always，ExecStart=~/.local/bin/oxmgr）是隐藏复活源——install auto-stop 只枚举 oxmgr-host-* 漏掉它 ③ systemctl stop 不接受 glob（需枚举 unit 文件逐个停）
- **解法**: 双 env 实例化（OXMGR_HOME + OXMGR_DAEMON_ADDR=18000+dir哈希%400——三处注入: oxmgr_env/oxmgr_apply/startup unit）；install auto-stop 三连停顺序（unit 枚举 → daemon → 进程族——daemon restart_policy=always 会在进程被杀后立即重启——竞态）；停用+禁用 oxmgr.service
- **验证**: oxmgr.service 停用后 daemon 不再复活；功能链（推流+面板）正常
- **遗留**: apply 自动拉起的 daemon 二进制仍取 PATH 全局（~/.local/bin）——ensure_daemon_running 的 current_exe 语义待查（env 生效但二进制来源未解——功能不受阻）
- **教训**: "数据目录隔离"≠"daemon 实例化"——互斥机制（端口/锁）也要隔离；service install 装的全局 unit 是永久复活源（卸载服务要 disable+stop 双清）

## PIT-118: translate namespace 占位符残留 {ns} → oxmgr 拒收 → apply 挂 30s×重试（2026-08-21）
- **症状**: e2e-install-host.sh start roundtrip 卡死（apply 无限重试）；手动 start 间歇成功——run/oxmgr/state.json 里 `"namespace":"{ns}"` 字面残留
- **根因**: 品牌化 translate.rs 替换时 `'namespace = "{ns}"'.replace("{ns}", "{ns}")`——**replace 目标即自身** → 永远输出字面 `{ns}`（不是 format! 注入品牌值）——oxmgr validate 拒收非法 namespace → apply 挂起。**默认品牌也中招**（不依赖 env）——lib 测试无 `[defaults]` 行断言（测试缺口）
- **解法**: 改为 `format!("...namespace = \"{}\"...", media_brand().namespace)` + 回归测试 `defaults_namespace_is_concrete_not_placeholder`（断言具体值 + 禁 `{ns}`）
- **验证**: 测试全绿 + e2e-install-host PASS
- **教训**: 字符串 local 替换用 replace 时——**replacement 不得与模式同串**；模板字符串一律 format! 而非 replace 自指；测试需断言生成物的关键行（namespace 属 validate/oxmgr 硬校验面）

## PIT-119: package host 打包 1.2GB debug 二进制未 strip — tarfile w:gz 压缩超时/截断（2026-08-21）
- **症状**: e2e-package.sh 卡在"已签发令牌"后（timeout 124/60 杀）；tar.gz gzip -t 报 unexpected end of file（半成品）；日志"identity 已存在跳过"（staging 复用假象——实为压缩慢）
- **根因**: package 打包 target/debug 二进制未 strip（host-agent 单 135-155MB——libwebrtc 静态链接）；tarfile `w:gz` 默认最高压缩级别（9）串行压缩 1.2GB → >60s（工具/k8s 超时）——表现为"卡死"实为慢
- **解法**: `strip_package_binaries(staging)`（strip --strip-unneeded，失败仅 warn）+ `compresslevel=6`——1.2GB→60MB（-90%+），压缩 <30s
- **验证**: `gzip -t` ✓ + e2e-package PASS + `du -sh dist`
- **教训**: 打包/发布物默认 strip（debug 构建体积巨大）；tarfile w:gz 用 compresslevel=6；"卡住"先查是否慢（看产物时间戳/gzip -t）而非死锁

## PIT-120: pkill 无匹配 → exit 1 → set -e 脚本自杀 — 看似"卡死"实为秒退（2026-08-21）
- **症状**: e2e-brand.sh start/smoke 段"卡住"（timeout 外层 225s+ 无推进）；tail 时间戳停在段头——实为 `pkill -x oxmgr` 无进程返回 1 → `set -euo pipefail` 秒退 + trap 清理吞掉现场
- **根因**: pkill 无匹配进程时 exit 1（bash set -e 视为命令失败）——清理型 pkill 是"尽力而为"不该触发退出
- **解法**: 所有清理 pkill 加 `|| true`；诊断用 `bash -x` 追踪（trace 显示最后执行命令 = 自杀点——本类问题第一诊断工具）
- **验证**: `bash -x scripts/e2e-brand.sh` 尾行显示 `+ pkill` 后直接 trap 清理（无 start）→ 修复后 PASS
- **教训**: ① `set -euo pipefail` 下清理 pkill/pkill 类命令必须 `|| true`（脚本终止信号类反模式）②"卡住"先看 bash -x trace 尾行（秒退 vs 真卡）③ 静态观察（tail 停在段头）可能误导——trace/时间戳双查

## PIT-121: cmd_oxmgr（ps/monit/logs）按 cwd 推断实例目录 — 不吃目录参数（2026-08-21）
- **症状**: e2e-brand.sh 在项目根跑 `ps "$TMP"` → "No managed processes"（实例实际有 cp-agent running）
- **根因**: cmd_oxmgr 的 dir = `parse_dir(&mut std::iter::empty())`（cwd 推断）——`ps <dir>` 参数被忽略；status 才消费目录参数
- **解法**: 脚本断言用 `status "$TMP"`（dir-aware）；ps/monit/logs 语义 = "当前实例"（cwd）
- **验证**: e2e-brand PASS
- **教训**: host CLI 子命令目录语义二分——status/start/apply/stop 吃参数，ps/monit/logs 按 cwd——调用前查清（README/help 注明）


## PIT-122: D252 品牌化遗漏 — streamer/expected_process_names 硬编码 host-*（2026-08-21）

- **症状**: brand=msrtc 时 install 后 start 失败：`failed to spawn .../bin/host-streamer`——oxfile command 仍是 host-*；monitor 永久 ProcessMissing
- **根因**: translate.rs 两处未走 app_name()：① to_oxfile streamer 实例 `exe_cmd("host-streamer")` 硬编码（capturer 已品牌化，streamer 不一致）；② expected_process_names `retain(n != "host-recorder")` + `instance_name("host-capturer"/"host-streamer")` 字面前缀——品牌模式下 monitor 期望名与 oxfile 实际名不匹配
- **解法**: 三处改 `app_name("streamer"/"capturer"/"recorder")`（FIXED_APP_BASES 已有 5 类走 app_name，实例类补上）
- **验证**: brand=msrtc start → oxfile name=msrtc-capturer-cam0/msrtc-streamer-cam0-stream；monit 全部 msrtc-*
- **教训**: 品牌化改造检查清单要含**实例化进程**（capturer/streamer 按 camera/stream 参数化）——FIXED_APP_BASES 只覆盖固定 5 类，实例类的 command 生成与 expected 列表是独立路径，都需过 app_name()

## PIT-123: oxmgr 同目录查找存在未接线 — cmd_oxmgr 仍纯 PATH（2026-08-21）

- **症状**: 从安装目录 `./msrtc-host doctor` 报 `[fail] oxmgr 不可用: No such file`，虽 bin/oxmgr 与二进制同目录；需手动 export PATH
- **根因**: `oxmgr_path()`（current_exe().parent().join("oxmgr")）早已存在，但 cmd_oxmgr/run_oxmgr_in(None)/doctor/translate::oxmgr_apply/list/delete 全部 `Command::new("oxmgr")` 纯 PATH 查找——同目录能力存在未接线（D-H13 打包 oxmgr 进 bin/ 的意图未落地）
- **解法**: host.rs 3 处 + translate.rs 3 处改 `Command::new(oxmgr_path()/oxmgr_cmd())`
- **验证**: 无 PATH `./msrtc-host doctor` → `[ok] oxmgr 可用`
- **教训**: "同目录依赖"（current_exe().parent()）的实现要 grep 全部 Command::new 接线点——定义 helper 后必须逐个调用点替换，缺一个就出现"doctor 好但 apply/start 坏"的分裂


## PIT-124: 任意目录执行 msrtc-host 生成 .host 于 cwd — parse_dir 按 cwd 定位 (2026-08-21)

- **症状**: 从 out/ 目录 `./host/msrtc-host monit/doctor` 生成 `out/.host`（实例目录错位到调用方 cwd）
- **根因**: parse_dir 默认「cwd 有 etc/host.toml → '.'，否则 '.host'」——纯 cwd 绑定；从任意目录执行时实例目录跟随 cwd，而非 host 安装位置
- **解法**: parse_dir 默认增强为安装根发现（current_exe()）：① cwd → ② exe 同目录 → ③ **exe 父目录（<inst>/bin 的上级，etc/ 与 bin/ 同级）** → ④ .host 兜底
- **验证**: out/ 下 `./host/msrtc-host doctor` → 解析到 out/host/etc/host.toml；无 .host 生成；monit TUI 正常
- **教训**: install 布局是「二进制在 <inst>/bin/，实例数据在 <inst>/」——current_exe().parent() 是 bin/，实例根是其**上级**。同类「自身定位」逻辑都要考虑 bin/ 子目录结构，不是 exe_dir 直接就是根


## PIT-125: sync_host_logs 匹配 host-* 品牌遗漏 + OxMgr [apps.logs] 已接线 (2026-08-21)

- **症状**: brand=msrtc 时 run/logs 为空（无日志 symlink）；用户疑"mediaservo 日志功能失效"
- **根因**: ① sync_host_logs `name.starts_with("host-")` 硬编码——D252 品牌化后进程日志是 msrtc-*，前缀不匹配（品牌遗漏系列之一）；② 另发现 OxMgr 0.5.0 的 [apps.logs] override **已接线**（实测直写实例 run/logs），host.rs 注释"daemon 忽略"过时
- **解法**: ① sync_host_logs 改 `starts_with(brand::media_brand().app_prefix)`（默认 host-，品牌 msrtc-）；② 注释更正（[apps.logs] 已接线，本函数降为老版本兜底）
- **验证**: brand=msrtc start → run/logs/msrtc-agent.out.log（21KB JSON tracing，持续写入）；之前"空"= 未 start 无进程
- **教训**: 品牌化遗漏检查清单要覆盖**日志/监控类 helper 的命名前缀匹配**（sync/expected/process 名等字符串 starts_with）——不只 command 生成；且测试"功能失效"前先确认进程真在跑（空日志 ≠ 日志坏了，可能是没 start）

## PIT-126: token 签发 sources/streams 同名 — Capture 占位致 Pusher 永签不出 → FrameBus acl denied (2026-08-25)
- **症状**: streamer 循环报 `订阅 camera/<id> 失败: acl denied`；capturer ready 正常。
- **根因**: `host token issue --all` sources 循环（Capture）与 streams 循环（Pusher）输出同名 `{id}.token`——先签的 Capture 占位，Pusher 因 `exists→continue` 幂等 skip 永签不出（Capture subscribe_allow 空）。
- **解法**: streams 循环输出 `{id}-stream.token`（host.rs）+ translate streamer `--token` 同改；重新签发 + apply。
- **验证**: `ls etc/link/ | grep stream` 有 `<id>-stream.token`；streamer 无 acl denied。
- **禁止**: 多 role 令牌共用同名文件。

## PIT-127: streamer 硬编码房间 stream-<id> — 消费端按整车房间 Play 0 producers (2026-08-25)
- **症状**: host ICE Connected、producers 建立，浏览器按 vehicle Play 黑帧；server `found 0 producers in room vehicle`。
- **根因**: host-streamer.rs 主链路与 vision DC RoomJoin 硬编码 `stream-{id}`；agent/audio 用整车房间（[signaling].room 缺省 vehicle）——房间约定分叉。
- **解法**: streamer 改读 `translate::signaling_room`（缺省 vehicle），与 agent 同房间。
- **验证**: `grep "streamer ready" ...out.log` 含 `room=vehicle`；server `found N producers in room vehicle`。
- **禁止**: 推流端/消费端房间各自硬编码——统一 [signaling].room。

## PIT-128: compose ${VAR:-} 空默认注入空 env — announced IP 失效 → ICE 0.0.0.0 黑屏 (2026-08-25)
- **症状**: web Play 无帧；SDP candidate `0.0.0.0:20000`；ICE checking 卡死。
- **根因**: `${MEDIASERVO_SFU_ANNOUNCED_IP:-}` 宿主未设 → 注入**空值** → `std::env::var` 返回 Ok("") 不走 fallback（unwrap_or_else 只对 Err）→ announced 空 → candidate 0.0.0.0。
- **解法**: compose 默认值给宿主 IP；容器重建后日志 `announced: ["192.168.2.127"]`。
- **禁止**: 空默认值给"可选"配置——空串 env 与未设置是两回事；代码对空串再兜底或 compose 给非空默认。

## PIT-129: 默认构建二进制替换品牌实例 bin — oxfile 生成 host-* 名 spawn 失败 (2026-08-25)
- **症状**: 手动更新 out/host/bin 后 start 报 `failed to spawn .../bin/host-streamer`。
- **根因**: media_brand() = env MEDIASERVO_BRAND > 编译期 > 默认（host-*）；cp 默认构建二进制 → oxfile 用 host-* 名与品牌 bin（msrtc-*）不匹配。
- **解法**: 构建/启动带 `MEDIASERVO_BRAND=msrtc`（install --brand 已注入；手动维护显式带）。
- **验证**: `grep "^name =" <dir>/run/oxfile.toml` 为 msrtc-*。
- **禁止**: 默认构建二进制直接覆盖品牌实例 bin。

## PIT-130: Room.device_id/stream_id 恒 None — list_devices 的"设备+流"聚合是 pseudo（2026-08-25）
- **症状**: /api/admin/rooms 的 DeviceSnapshot.streams 显示 `host: <8位>` label（伪流）；真实流（test-30fps 等）不可见。
- **根因**: signaling RoomJoin → `room_manager.join_room(&room_id, &peer_id, &role)` **不传 device_id/stream_id**（room.rs join_room 创建 Room 时两者恒 None；`replace_device_room`（按 device_id+stream_id 键）**无调用者**）——list_devices 按 device_id 分组退化为 room.id 伪设备 + label 伪流。真正的流标识与在线状态在 **host-agent 整车聚合的 StatusReport.streams**（每 5s 上报，monitor/signal.rs build_status_report，流 id = host.yaml streams[].id）。
- **解法**: list_devices 注入 `&StatusRegistry`，streams 从 `status.get(room_id)` 的 StatusReport.streams 构造（StreamSnapshot{stream_id: sf.id, consumers: room.consumers.clone(), online: sf.connected}）；无报告 → streams 空。Room 聚合路径废弃（测试同步重写）。
- **验证**: `curl /api/admin/rooms` → streams 含真实流 id + online；`cargo test -p mediaservo-server` 全绿。
- **禁止**: 依赖 Room.device_id/stream_id 做设备流聚合（恒 None）；把 StatusRegistry 键冲突当多流问题（agent 整车一份上报，无冲突）。

## PIT-131: 网关 rewrite_room 吞 per-stream 房间 — 多流按流隔离失效（2026-08-25）
- **症状**: streamer ready 日志 room=vehicle_test-30fps，但 server 收到 join 的 room=vehicle（"Peer joined room" + list_producers for room vehicle）；send transport 建在整车房间，多流 producer 混室。
- **根因**: host 网关 rewrite_room（gateway.rs:346）对非 audio- 房间**无条件改写为整车房间**（upstream 方向 room 参数=整车）——PIT-140 v2 的 per-stream 房间（<vehicle>_<stream>）被吞并；audio- 房间有直通例外（H2），per-stream 视频房间无。
- **解法**: rewrite_room 增加 per-stream 直通——消息 room_id 以 `<整车>_` 开头（且非 audio-）→ 不改写（与 audio- 同原则：消息自身 room_id 语义优先）；补直通单测。
- **验证**: server 日志 `creating "send" transport for peer host in room vehicle_test-30fps`（非 vehicle）；浏览器 consume 出帧（late-joiner sync NewProducer → consumed → readyState=4）。
- **禁止**: 新增房间形态（per-stream/音频）时忘记网关重写面——rewrite_room 是 host 进程房间语义的唯一出口，改房间约定必须同步检查。

## PIT-132: Host 首进 per-stream 房间创建为 P2P — list_devices 归一见伪设备（2026-08-25）
- **症状**: 运行/播放一会后 Active Devices 下出现 `vehicle_test-30fps` 伪设备（应有归一 vehicle）。
- **根因**: join_room 房间类型判定 `Host → P2P` 无条件——streamer（Host role）首进 per-stream 房间（<vehicle>_<stream>）时创建为 P2P 类型；list_devices 归一（P3）只拆分 DeviceStream 房间 → P2P 的 per-stream 房间不拆分 → 显示为独立设备。Play 触发 = streamer 首进房间发生在重连/播放时刻。
- **解法**: join_room 判定补 per-stream 约定——Host 首进 + room_id 含 `_` → DeviceStream（纯整车保持 P2P）；补单测（per-stream → DeviceStream / vehicle → P2P）。
- **验证**: `curl /api/admin/rooms` → devices 仅 vehicle（双流）；无 vehicle_test-30fps。
- **禁止**: 新增房间形态时只改创建方（streamer/前端）不改 room.rs 的类型判定与归一——房间类型决定 list_devices 分组语义，两处必须同步。

## PIT-133: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-134: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-135: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-136: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-137: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-138: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-139: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-140: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
> Alias: PIT-140a (placeholder; cite this entry as PIT-140a).
## PIT-141: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-142: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-143: 多 announced 每 IP 一个 ListenInfo（listen 0.0.0.0 同端口）→ bind 冲突 panic（2026-08-25）
- **症状**: 配双 announced IP 后容器启动 panic——`uv_udp_bind() failed [ip:'0.0.0.0', port:20000]: address already in use`；HTTP 000。
- **根因**: sfu.rs 多 IP 实现（PIT-58 时代）为每个 announced IP 建一个 ListenInfo 且**都 listen 0.0.0.0:20000**——同端口二次 bind 冲突（多 IP 从未实测；PIT-58 只验证过单 IP）。且容器内 announced 宿主 IP 不在容器接口列表——多 ListenInfo 本就不适用。
- **解法**: 多 announced 仅**裸机**支持——每个 ListenInfo **listen 各自具体 IP**（if_addrs 本机接口过滤，非本机接口跳过）；容器场景**单 ListenInfo**（0.0.0.0 + 首 announced——容器无法公告多地址）；compose 默认把主访问网络 IP 放首位。
- **验证**: 容器无 panic；`docker logs | grep announced` 首 IP = 主路径；`curl http://<主IP>:9800/admin` 200。
- **禁止**: 多 announced 复用 listen 0.0.0.0（同端口）；容器场景期待多地址公告（mediasoup 单 0.0.0.0 bind 限制——多地址需裸机 listen 具体 IP）。

## PIT-144: conda gcc 激活脚本注入 MESON_ARGS 与 mediasoup-sys tasks.py 冲突 (2026-08-27)
- **症状**: `pixi run cargo build -p mediaservo-server` 失败——meson 报 `Got argument buildtype as both -Dbuildtype and --buildtype`
- **根因**: conda compilers 包的 `activate-gcc_linux-64.sh` L127 注入 `_MESON_ARGS="-Dbuildtype=release"` → `MESON_ARGS` env 被 mediasoup-sys tasks.py 的 `os.getenv("MESON_ARGS")` 读取 → 与 tasks.py 的 `--buildtype debug` 双参 → meson 拒绝（任何版本 1.8/1.11/1.12 均拒绝）
- **解法**: `unset MESON_ARGS` 在 cargo 命令前（`sh -c 'unset MESON_ARGS; cargo build -p mediaservo-server'`）
- **验证**: `pixi run build-server-native` 应 Finished；`grep MESON_ARGS .pixi/envs/default/etc/conda/activate.d/activate-gcc_linux-64.sh | head -1` 确认注入源

## PIT-145: tasks.py NINJA env 覆盖指向不存在目录（meson_ninja skip）(2026-08-27)
- **症状**: meson `ERROR: Could not detect Ninja v1.8.2 or newer`——pixi ninja 1.13.2 在 PATH 但检测不到
- **根因**: mediasoup-sys tasks.py L45 `MESON = os.getenv("MESON") or f"{PIP_MESON_NINJA_DIR}/bin/meson"`；pixi 激活注入 `MESON=$CONDA_PREFIX/bin/meson` 存在 → meson_ninja task L120 `if os.path.isfile(MESON): return` 跳过 pip 装 ninja → L80 `os.environ["NINJA"] = f"{PIP_MESON_NINJA_DIR}/bin/ninja"`（目录未创建）→ meson 读 NINJA 指向不存在文件
- **解法**: `unset MESON`（tasks.py L45 fallback 到 `PIP_MESON_NINJA_DIR/bin/meson` → meson_ninja 不跳过 → pip 装 meson+ninja）；或 pixi.toml 收紧 meson 版本
- **验证**: `pixi run bash -c 'unset MESON; cargo build -p mediaservo-server'` 应过 ninja 检测

## PIT-146: build server --native --release 静默出 debug 产物 (2026-08-27)
- **症状**: `build server --native --release` 输出到 `target/debug/`（release 无效）
- **根因**: `_cmd_build_server` native 分支硬编码 `cargo build` 未透传 `args.release`；argparse build_p 有 `--release` 参数但函数签名不接收
- **解法**: 函数签名 `_cmd_build_server(image=None, native=False, release=False)` + native 分支 `["cargo","build"] + (["--release"] if release else [])`
- **验证**: `./mediaservo.sh build server --native --release && ls target/release/mediaservo-server` 存在

## PIT-147: build server 组装段被 `if not exists` 守卫跳过 (2026-08-27)
- **症状**: `build server` 后 `out/server/etc/accounts.yaml` 不存在（accounts.docker.yaml 残留）
- **根因**: `_cmd_build_server` 组装逻辑有 `if not (etc_dir / "server.yaml").exists():` 守卫——server.yaml 已存在（上次生成）→ accounts.yaml 复制也被跳过
- **解法**: 去掉守卫（每次 build 重写模板——用户配置改后 build 更新）；组装段从 `return` 后移到 cargo build 后（死代码修复）
- **验证**: `rm out/server/etc/server.yaml && build server && ls out/server/etc/accounts.yaml` 存在

## PIT-148: MSRTC_OUT_ROOT 双 out 位置（主仓 out vs 子模块 out）(2026-08-27)
- **症状**: `build server` 组装到主仓 out/（MSRTC_OUT_ROOT）；直接 python CLI 无 env 时写子模块 out/——两个不同目录
- **根因**: `msrtc.sh` 注入 `MSRTC_OUT_ROOT=${MSRTC_ROOT}/out`；`_out_root()` 读 env → 主仓 out；裸 CLI 无 env → `ROOT/"out"`（子模块）
- **解法**: 正常行为——经 msrtc.sh 品牌壳操作统一用主仓 out；裸 CLI 子模块 out 是 fallback（兼容上游裸用）
- **验证**: `ls /home/maxsense/Documents/ms_rtc/out/server/etc/`（主仓 out 有文件）；`ls 3rdparty/MediaServo/out/server/etc/`（子模块 out——仅裸 CLI 用）

## PIT-149: 直接跑 server 二进制缺 dev 凭据豁免 (2026-08-27)
- **症状**: `./out/server/bin/mediaservo-server` → `FATAL PANIC: DEVELOPMENT CREDENTIALS DETECTED`
- **根因**: main.rs check_dev_credentials 检测 dev 占位账号（admin/dispatcher/operator）→ 未设 `MEDIASERVO_ALLOW_DEV_CREDENTIALS=1` → panic（fail-fast 安全设计 C33）
- **解法**: 经 `run server`（CLI 自动注入）或 `MEDIASERVO_ALLOW_DEV_CREDENTIALS=1 ./bin/mediaservo-server`
- **验证**: `bash msrtc.sh run server` 不 panic；`curl POST /api/auth/login admin/admin123` → 200

## PIT-150: stop server 只做 compose stop 不杀裸机进程 (2026-08-27)
- **症状**: `stop server` 后裸机 server 继续运行占端口
- **根因**: `_cmd_stop` L710 原 server 分支只做 `COMPOSE_BASE + ["stop", "server"]`——无 native pid 处理
- **解法**: server 分支增加 pid 文件驱动杀（读 server-native.pid → SIGTERM → SIGKILL → 删 pid）；后改为按 mode 限定（both/native/compose）
- **验证**: `stop server` 后 `ss -tulnp | grep :9800` 空

## PIT-151: clean server --mode native 只删 pid 文件不杀进程 (2026-08-27)
- **症状**: clean 后裸机进程仍在（孤儿），下次 run 报"端口被占"
- **根因**: `_cmd_clean` native 分支先 `_rm_path(pid_file)` 删 pid → 再无从读 pid 杀进程
- **解法**: **先读 pid 杀进程再删文件**（stop 语义前置 clean）
- **验证**: `run server --native` → `clean server --mode native` → `ss -tulnp | grep 9800` 空

## PIT-152: e2e sfu 走 ws://127.0.0.1 loopback 与 announced 无关 (2026-08-27)
- **症状**: 之前误归因"hairpin 死结解开 e2e sfu 全绿"——实际 e2e 不经 announced IP
- **根因**: e2e_sfu.rs L136 `ws://127.0.0.1:9800/ws`（loopback）——与 announced IP 无关；"hairpin 死结"是 host→server media 链路问题，e2e 只测 WS 信令
- **解法**: 不在 T5 验证矩阵加 hairpin 归因叙事；e2e sfu 是"同 config/同 PSK 的信令功能验证"，非 media 链路验证
- **验证**: 不在计划/e2e 注释里写"hairpin 解锁"

## PIT-153: 原生 server 构建实为 Docker 实证 (2026-08-27)
- **症状**: 计划声称"本机已实证原生编译 mediasoup-sys"——首次原生 build 就失败（meson 报错）
- **根因**: "本机已实证"实为 Docker 编译实证（target/ 有 mediasoup-sys 产物是 Docker cargo-cache 卷或容器内编译——不是 pixi 激活的宿主原生路径）
- **解法**: 区分"Docker 实证"与"原生 pixi 实证"——原生需处理 conda 激活环境（PIT-144/145）；mediasoup-sys .wrap 文件指向外部 URL（首次需联网）——不是 vendored
- **验证**: `MESON_ARGS='' MESON='' cargo build -p mediaservo-server`（无 pixi 激活 env）= 真正原生实证

## PIT-154: build server 未组装 out/server/bin/（与 host/bindings 不对称）(2026-08-27)
- **症状**: `build host` → out/host/bin/ ✓；`build server` → target/debug/（未组装到 out/）
- **根因**: `_cmd_build_server` 无 `_stage_to_out` 调用；`_cmd_build_host` 已有
- **解法**: `_stage_to_out("server", [server_bin])` + `--release` 透传
- **验证**: `ls out/server/bin/mediaservo-server` 存在

## PIT-155: find_other_instance_dir 品牌不感知 — 接管失效 → 双实例竞争 → web 黑屏 (2026-08-27)
- **症状**: 连续两次 `msrtc-host start`（第二次 y 接管）后，web play 黑屏；capturer 进程 57 次重启循环（open 失败/negotiated 交替）；streamer subscriber 反复重建；日志 "（未能定位旧实例目录——端口被其他程序占用？）"
- **根因**: host.rs `find_other_instance_dir` 只匹配 `cmdline.contains("host-agent")`——品牌化部署进程名是 `msrtc-agent` → 定位失败 → 接管路径跳过 oxmgr stop/delete → 旧实例进程族存活 → 新 start 清 iceoryx2（旧进程在用）+ apply 同 dir → 新旧 capturer 抢 /dev/video0（EBUSY 崩溃循环）+ iceoryx2 死节点残留（max_publishers=1 端口阻塞）→ 帧流断 → web 黑屏
- **解法**: ① `is_agent_cmdline` 品牌兼容（exe basename 以 `-agent` 结尾——host-agent/msrtc-agent 均命中）+ `probe_agent_dir` 抽纯函数；② 接管时 old_dir 定位失败 → **中止启动**（提示手动停旧实例，防混战）；③ 3 单测（官方名/品牌名/非 agent 拒绝）
- **验证**: `pixi run cargo test -p mediaservo-host --bin mediaservo-host` 3 通过；复现场景（两次 start + y）应正常接管
- **禁止**: 进程名硬编码官方名（品牌化后失配）；接管定位失败仍继续启动

## PIT-156: Jetson encoder_backend auto/hardware → MMAPI AV1 编码器 — 协商不匹配黑屏 (2026-08-27)
- **症状**: host.yaml codec=h264 + encoder_backend=hardware（或 auto），streamer 日志 `codec=av1 enc="Jetson MMAPI AV1 Encoder"`——实际推 AV1 但 produce/协商是 h264 → web 按 h264 解 AV1 载荷 → 黑屏
- **根因**: livekit webrtc-sys 的 Jetson（tegra）硬编选择器（SetEncoderSelector Hardware/Auto）匹配到 MMAPI **AV1** 编码器而非 H264——**编码器后端选择与 codec 协商解耦**（选择器按"硬件优先"选编码器，不保证与 codec 一致）
- **解法**: ① codec=h264 时用 software（OpenH264）或 auto 验证实际编码器；② 若用 Jetson 硬编：codec 必须配 av1（且 server router/web 需支持 av1——mediasoup router codecs 须含 av1）；③ 上线前必须验证 `streamer stats` 的 codec 字段 == 配置 codec
- **验证**: `grep "streamer stats" run/logs/msrtc-streamer-*.out.log | grep -o "codec=[a-z0-9]*"` 应与 host.yaml 配置一致
- **禁止**: hardware 后端 + h264 组合直接上线（协商不匹配）；不检查实际编码 codec 就断言推流成功

> 编号与主仓 ms_rtc 同步（157-162 存于主仓未回填）。2026-08-31 frontend-process-split 轮镜像：

## PIT-157: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-158: first-writer-wins——re-stage 不覆盖运行时数据，devices.yaml 热写内容必须保留（2026-11-13 依据 cmake/MediaServoAppTree.cmake:11 引用上下文补录，audit r42）
## PIT-159: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-160: PSK 编辑过的 server.yaml 在每次 re-stage 后必须保留——PSK 不因重新装配而重置（2026-11-13 依据 cmake/MediaServoAppTree.cmake:11 引用上下文补录，audit r42）
## PIT-161: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-162: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-163: psk 未配置时提交的 JWT 被整体跳过——账号退化 Legacy，produce/data 授权门旁路 (2026-08-31)
- **症状/根因/解法/验证/禁止**: 同主仓——`signaling.rs handle_socket` 守卫 `if !authenticated`
  在 `authenticated = psk_auth.is_none()` 预置下吞掉验证；修为 `!authenticated || jwt_token.is_some()`；
  e2e_sfu 双姿态 6/6。生产影响面：psk 未配 + jwt 已配的部署组合。

## PIT-164: admin_router `.layer(auth)` 吞隐式 404——无 secret 时未匹配路径全 503 (2026-08-31)
- 判据修正：验证"不嵌入"用「配 admin_jwt_secret 后 /admin=401 JSON（非 HTML）」；中期可加显式 fallback。

## PIT-165: integration_test 审计断言并行抖动（全局 audit ring 冲刷）(2026-08-31)
- `g3_emergency_audit_and_matrix` 并行套件红、单跑/`--test-threads=1` 恒绿；门禁命令固定串行；
  根治（per-test ring/按 room 过滤）另立项。

## PIT-166: pkill -x 截断名误杀同名兄弟实例 (2026-08-31)
- 多实例机清理**只按 pid**（pidfile/ss 归属 + `ps -p <pid> -o args=` 核验），禁 pkill/killall 族签名。

## PIT-167: mediasoup 0.24 worker 是进程内线程（mediasoup-sys），非子进程 (2026-08-31)
- 全源码无 `Command::new`；C++ 崩溃=整进程亡（restart 覆盖），`/ready` 的 `!Worker::closed()`
  覆盖线程优雅死/channel 关闭；"中继独立进程"表述作废，worker 无独立内存墙。

## PIT-168: H6 自愈仅覆盖优雅重启——SIGKILL 后 video streamer 不重建 produce (2026-08-31)
- audio 走 5001 退避重建，video transport 半开黑洞（bytes_sent 增长≠链路健康）；
  即时=host 集群重启；根治=streamer 收包/RTCP 超时检测→会话重放（与 respawn 同批另立项）。
  判断媒体路径以 消费出画 + sfu/rooms producer 计数 为准。

**补充证据（2026-09-01 play-layout-stats 轮）**: 非 SIGKILL 场景同样触发——server 经 build:deploy 迁移重启后，host streamer produce 会话不重放（房间无 producer 而 streamer 自报 published、bytes_sent 增长），`msrtc-host restart out/host` 恢复。判定法固化：`GET /api/admin/sfu/rooms` 查目标房间 producer 存在性 × 对照 streamer out.log `streamer ready ... room=`。

## PIT-169: su-exec 在 Ubuntu 无包——e56650c 起 runtime 镜像从未构建成功 (2026-08-31)
- 降权改 `setpriv --reuid=$(id -u ...) --regid=$(id -g ...) --clear-groups`（util-linux 自带，
  exec 不 fork，PID-1 保真）；教训：改 Dockerfile 运行层必须真构建验证。

## PIT-170: oxmgr CLI 对闲置前缀的 stop 回落默认地址——连坐其他 daemon（deploy 演练事故实录）(2026-08-31)
- **症状**: deploy server 重跑的"无条件 stop 守卫"在未 start 过的前缀上执行 `oxmgr stop` →
  本机 host 簇（另一 daemon）与 stray daemon 被连坐杀掉（agent 日志中断实锤）。
- **根因**: oxmgr 0.5 IPC 命令在**目标 daemon 不存在**时回落默认地址，命中同机其他 daemon；
  且 CLI 旧 `_kill_using` 以 basename 匹配 cmdline 判"占用"（同名兄弟全中，PIT-166 同族）。
- **解法**（已落地）: ① CLI 守卫改「仅当前缀的 binary/oxmgr 经 `/proc/<pid>/exe` inode 精确匹配
  确认在执行中才 stop」（`_pids_using`）；② 二进制侧 stop 恒走带 `OXMGR_HOME/DATA_DIR/
  DAEMON_ADDR/API_ADDR` 四件套作用域的 `oxmgr_cmd(dir)`，闲置前缀 list 失败即幂等成功。
- **验证**: 事故复现测试——运行中的 host 簇存在时对从未 init 的前缀 `stop` → 0 命中、
  agent pid 前后一致；decoy daemon 两阶段（idle 部署/运行中部署）均存活。
- **禁止**: 任何 oxmgr/进程管理 CLI 封装在无作用域地址的情况下对"可能没人"的前缀发 stop；
  占用判定禁 basename 签名（只认 exe inode）。

## PIT-171: 命令行内联凭证被脱敏为 *** 发送——50 分钟假"登录劣化" (2026-09-01)
- **症状**: server 401 "invalid credentials"，跨 live/新二进制/沙箱全复现，一度误判为实例运行时状态劣化（fgh5 轮 3×200 与后续 401 无法调和）。
- **根因**: ① 最初 curl body 从 deploy 输出指引 `MEDIASERVO_ADMIN_PASSWORD=***` 复制了脱敏占位符；② 后续会话中书写的 `"password":"admin123"` 内联串被输出/脱敏层改写为 `"***"` 送达（TEMP-DEBUG 实证 handler 收 `pass_len=3, pass_head='*'`）。
- **解法**: 凭证类请求体一律 `json.dumps` 写临时文件 + `curl --data @file`（拼接构造如 'adm'+'in123' 亦可绕过脱敏）；401 排查第一步 = handler 侧打印收到值的 len/head，而非归因服务端状态。
- **验证**: --data @file 后 live/簇均 200+token；系统从未有 bug。

## PIT-172: cp -al 夹具把生产 pid 文件硬链进测试树——clean 反孤儿 kill -9 杀了生产 9800 (2026-09-01)
- **症状**: 验收矩阵 clean server 后，生产裸机实例（pid 989026）消失。
- **根因**: `clean server` 设计含"读 server-native.pid → kill 防孤儿"；cp -al 全树硬链夹具把 out/server/logs/server-native.pid 一并链入，clean 按夹具路径读到**生产 pid** → kill -9 真身。硬链共享 inode 对"删除"安全（unlink 只掉链接），对"按内容 kill"完全不安全。
- **解法**: 构建 out 树夹具排除运行态目录（logs/run），用 `rsync -a --exclude logs --exclude run` 或选择性 cp；涉及 kill 语义的命令（clean/stop）测试前，先核对 pid 文件内容归属；测试矩阵首尾 `ss -tlnp` 快照断言生产端口。
- **验证**: 本轮已按此恢复（oxmgr 簇接管，restart_policy 自愈路径验证）；今后 deploy 验收夹具模板化时内置排除清单。

## PIT-173: 浏览器端手拼 remote offer SDP——PIT-65 反模式的 web 镜像（2026-09-01 存量发现）
- **症状**: `www/apps/admin/src/sfu/sfu-client.ts` L420-440 以字符串模板手工拼装 remote offer（`m=video 7 UDP/TLS/RTP/SAVPF 96 101 99 97` PT 硬编码、`a=sendonly` 描述 mediasoup、server 的 dtls/ice JSON→SDP 手写桥），浏览器再 createAnswer 完成协商。
- **根因**: server 是 mediasoup（无原生 SDP 层），当初为省协议工作量把 mediasoup JSON 在浏览器侧手工映射成 SDP——绕过 `mediasoup-client` 官方 Device/rtpMapping 路径（C18 违例；与 host 侧 PIT-65 同类心态）。
- **解法**: 见 D270-b——采纳 mediasoup-client + server RPC 式信令面（协议契约变更走 api-interface-design）；或最小修：SDP 组装参数化（PT/fingerprint/candidates 全从信令注入）。
- **验证**: `grep -c "m=video 7 UDP" www/apps/admin/src/sfu/sfu-client.ts` 修复后 = 0；codec 增删（如 VP9/SVC profile）不再需要三方同步改字符串模板。
- **附带发现（b 轮处理）**: `console.log` 观测残留 L36/261/265/267/271（PIT-64 调试期产物，违反 TS 规约"生产禁 console.log"）；重连无退避（`maxRetries=5` 固定节奏，C15 重试纪律待对齐）。

## PIT-174: Playwright 拦不住 WebSocket——route abort/continue 对 WS 握手无效或崩浏览器（2026-09-01）
- **症状**: 验收断联 failed 态时 `page.route('**/ws*', r=>r.abort())` 不生效（WS 握手不被 http route 拦截）；改 catch-all `route('**/*')+continue()` 后页面/浏览器整个关闭（Target closed）。
- **根因**: Playwright 的 `page.route` 只覆盖 HTTP 资源请求；WebSocket 握手是 Upgrade GET，普通 route 不拦（1.48+ 有实验性 `routeWebSocket`）。catch-all + continue 对 WS 走 fallback 路径触发崩溃（上游已知缺陷）。
- **解法**: **构造注入法**——`addInitScript` 包一层 `window.WebSocket`，按标志位（`window.__wsFail`）+ URL 后缀（`/ws`）精准抛错，其它 WS 通道（admin events）不碰；`new WebSocket` throw 沿 `connect().catch` 走真实 error 状态机，验的是产品代码路径而非 mock。
- **验证**: a14 独立脚本 PASS（截图 t11-failed.png「连接失败」）；同类需求（网络断开/超时注入）一律先想构造注入，再想 route。
- **附带**: 3 个 context 并发的长跑脚本崩溃假象多源于此；验收脚本按 context 拆小文件跑。

## PIT-175: package tar flat layout 容易撒出包内容 (2026-09-02)
- **症状**: host/server/bindings tar 解包直接生成 `bin/`、`etc/`、`identity.json` 等根级内容；直接 `tar -xzf` 会污染当前目录。
- **根因**: `_cmd_package()` 原使用逐 entry `tar.add(entry, arcname=entry.name)`，包内容是“前缀目录内容”，不是常见发布包的版本顶层目录。
- **解法**: host/server/bindings 包统一改为 `tar.add(staging, arcname=f"{brand}-{target}-{ver}")`；需要前缀落地用 `--strip-components=1`；`e2e-package.sh` 同步断言 `$ROOT/bin/...` 和解包 `$TMP/extract/$ROOT`。
- **验证**:
  ```bash
  tar -tzf dist/mediaservo-host-0.1.0.tar.gz | awk -F/ '{print $1}' | sort -u
  bash -n scripts/e2e-package.sh
  ```

## PIT-176: MEDIASERVO_BRAND=mediaservo 在 Python 与 Rust 映射不一致 (2026-09-02)
- **症状**: 直接跑 package/e2e 时，Python deploy 可能把 `host-agent` 复制成 `mediaservo-agent`，或临时包 start 生成/查找 `msrtc-agent` 但 bin 下只有 `host-agent`，spawn failure。
- **根因**: Rust `media_brand_from(Some("mediaservo"))` 视为显式默认，映射 legacy `host-*`；旧 Python `_cmd_deploy_host()` 把任意非空 env brand 都当自定义品牌。当前本机 target/debug 二进制可能编译期带 `msrtc` brand，unset env 不会回到 legacy 布局。
- **解法**: Python 部署层归一化 `MEDIASERVO_BRAND=mediaservo` 为空布局，同时给 init/env 传 `rust_brand=brand or "mediaservo"`，用显式默认覆盖编译期 brand。MSRTC 用户传 `msrtc` 时保持品牌化布局。
- **验证**:
  ```bash
  python3 -m py_compile scripts/mediaservo_cli.py
  env MEDIASERVO_BRAND=mediaservo python3 scripts/mediaservo_cli.py package host --dist /tmp/pkg-brand-test
  tar -tzf /tmp/pkg-brand-test/mediaservo-host-0.1.0.tar.gz | grep '/bin/host-agent$'
  ```

## PIT-177: RoomJoin 4031 owner 冲突会伪装成 streamer 5001 推流失败 (2026-09-02)
- **症状**: server healthy，host agent 连上后被 `room join failed [4031]: device host-x1 cannot join room owned by another vehicle dev-host (room=vehicle)` 拒绝；streamer/controller/audio/emergency 全报 `[5001]: gateway not connected to server`，但 capturer FrameBus topic 仍有 30fps。
- **根因**: server `room_owners` 是连接期房间主登记；默认 room `vehicle` 被旧设备占用后，不同 device 不能加入。agent 未 joined 时本地网关拒绝子进程上游请求，streamer 直接 exit，形成黑屏/无 producer。
- **解法**: 多 host 共用一个 server 时配置唯一 `signaling.room`；复用默认房间必须让旧 owner 房间完全空掉（host/remote/consumer 都离开）触发 `room_owners.remove(room)`，或重启 server 清内存态。排查黑屏先按 C38，但 4031 证据优先于 codec/ICE。
- **验证**:
  ```bash
  grep -E "room join failed \[4031\]|gateway not connected to server" out/host/run/logs/msrtc-agent.*.log out/host/run/logs/msrtc-streamer-*.err.log
  grep -E "capture device negotiated|camera/cam0|fps" out/host/run/logs/msrtc-capturer-cam0.out.log
  ```

## PIT-178: 网关上报键禁用信封 src——必须捕获消息体实键 (2026-09-03)
- **症状**: S4 首跑 DownstreamGone 全部「无 SFU 实体」空手清理。
- **根因**: `Conn.src` = LocalEnvelope 信封声明，随最后一条消息漂移（vision 子连接= `msrtc-streamer-testN-vision`），与 SFU 层 producer 宿主键（produce 消息自报 peer，视频流常为字面 `host`）不同源。信封身份 ≠ 协议身份。
- **解法**: `upstream()` 拦截 Produce 消息记录 `(msg.peer_id, msg.room_id)` 为 `producer_key`，close 上报以此为准。
- **验证**: 配对审计行（gateway「DownstreamGone 上报」↔ server「broadcast ProducerClosed for peer host」）双侧 info 常开；S4 单杀只清该房间。

## PIT-179: ProducerClosed 取证检索式必须覆盖全部四种日志形态 (2026-09-03)
- **症状**: 「05:43 轮清理从未发生」的误判。
- **根因**: 检索式只写了 `device cleanup`/`ProducerClosed`，漏了 `device-owned cleanup`（removed 行）与 `broadcast: no receivers`/`N channel receivers`（send 分级行）；oxmgr 日志轮转把旧窗口挪进 .1 文件。
- **解法**: 清理链取证统一 grep `-E "ProducerClosed|removed from SFU|owned empty|missed|no receivers|channel receivers"` 且带上 `.log*` 通配 + 时间戳 awk 双确认。

## PIT-180: curl 不是 WS 升级探测器 + 多服务共本机先查端口归属 (2026-09-03)
- **症状**: 压测排障时用 curl upgrade 探测 :9800/:8080 /ws 得出「server WS 全挂」结论，实际浏览器/agent WS 正常。
- **根因**: ①curl 手工拼 upgrade 头缺浏览器实现细节（扩展协商等），被 vite/axum 侧直接断连=000；②:8080 上真有问题但形态是 1panel 栈 Nuxt 站应答（200 HTML X-Powered-By），与 curl 假阴性叠加把水搅浑。
- **解法**: WS 链路探测一律用真客户端（node/ws 或 playwright 页内 new WebSocket）；端口异常先 `ls /opt/1panel`、ps 全量比对归属，再怀疑自家栈。

## PIT-181: 日志时间戳是 UTC——取证先换算，化石 err.log 误判当轮事故 (2026-09-03)
- **症状**: 压测排障把 err.log 的 8 行 PANIC（mtime=09-01）当成本轮崩溃；"05:43 清理静默"结论部分来自本地时钟(UTC+8)去 grep Z 时间戳窗口的错位漏检。
- **根因**: tracing 日志全 UTC(Z)，人/脚本操作全本地；err/out 文件长期无写时 mtime 属旧时代——文件里有内容 ≠ 本轮发生。
- **解法**: 证据引用前 `date -u` 换算窗口；err.log 结论先看 `stat -c %y`；日志文件轮转后旧窗口去 `.log*` 通配里找。
- **验证**: 每条引用的日志行时间戳必须落在 [事件时刻 ±2h]；不满足即化石。

## PIT-182: oxmgr 非交互拒启静默——启停脚本必须就绪硬判据断言 (2026-09-03)
- **症状**: 矩阵 M1 r2/r3「connecting×8 全灭」被误判为客户端状态机回归；实为 stop 后 3-10s 即 start，被 oxmgr「非交互多实例防护」拒启（exit≠0 被脚本 try/catch 吞掉）——host 根本没起，connecting 是正确显示。
- **根因**: 测试脚本以「命令返回」代替「系统就绪」断言。
- **解法**: start/stop 封装一律包成就绪硬判据循环（ps 计数/端口/health，max N 轮），ready=true/false 作为断言列打印；false 时矩阵立即终止不带病续跑。
- **验证**: stress.mjs 每轮打印 `[M1 rN] stop=true start=true`；缺列或 false = 环境失效非代码失败。

## PIT-183: 浏览器消费者全关 → RoomManager last-peer 连坐销毁 router（producer 存活黑洞）(2026-09-04)
- **症状**: 测量脚本关掉浏览器后，新会话所有瓦片永「源离线」；server `SFU: list_producers for room X` 后无 "found N" 行（返回 None=router 不存在）；host 侧 bytes_sent 持续增长、ICE Completed、零报错——发进黑洞。恢复唯一路径=host 重 produce（restart）。
- **根因**: out/host 多流测试拓扑下，RoomManager 中 vehicle_testN 的 WS 成员只有 admin-* consumer peer（streamer 的 signaling 经 gateway 挂 room "vehicle"，mediasoup producer/router 独立于该成员表）；最后 consumer 断开 → "Room destroyed (last peer left)" → 连坐 `SFU room destroyed`。producer 存活但永不重列（host 无感：UDP 发送成功、mediasoup 不回了 RTCP BYE）。
- **解法**: ①运维规避：涉及"浏览器全关"的测试轮之间必须 `msrtc-host restart`（或 apply 重建）重 produce；②根修（另案待做）：room 销毁判据并入 SFU producer 计数（producer>0 不毁 router），或 producer peer 计入房间成员、或 host 侧无 RTCP 反应超时触发 SIGNAL_FAIL_STREAK。
- **验证**: 断测复现判据 = server 日志 `grep "Room destroyed"` 后紧跟同 room 的 join 无 `found .* producers`；恢复确认 = 重 produce 后 "SFU: Produce received" 新行。
- **禁止**: 测试脚本把「上一轮浏览器关闭」当作无害事件；PIT-168（server 重建 streamer 会话死）同族——触发面=consumer 清零即断。
- **状态（2026-09-04 已修，D275/router-destroy-guard）**：两判据纯函数 `should_teardown`/`should_deferred_cleanup`（sfu.rs 顶层）+ `room_has_producers` 双姿态 API；leave 路径带 producer 不毁 router，announce 漏斗尾部 producer 全灭时刻补毁 registry/owners。实盘：消费者全关 0 毁房、新会话 T+5s 直接 LIVE（未重启 host）、补毁恰在 device 断连时刻 ×9；计划与证据=主仓 docs/plans/router-destroy-guard/。
- **存量债顺记**：`cargo test -p mediaservo-server --no-default-features`（stub 姿态 **--tests 目标**）HEAD 即挂（signaling.rs:1786/1809 handle_sfu_message 无 cfg 门）——本刀前既有，lib `cargo check` stub 姿态保持 rc=0 奇偶，测试门修另案。
- **关联**: 顺手清理了 8-21 起占据 /dev/video0 的 4 个 `cp-capturer` 僵尸（e2e-package 夹具 tmp 目录残留，C37 同款）——旧品牌测试产物会偷资源，测相机前 `ps -eo pid,lstart,args | grep cp-` 巡检。

## PIT-184: ubuntu:22.04 基底无 iproute2——netem 弱网模拟静默 no-op（2026-09-04）
- **症状**: `docker run --privileged --net host ubuntu:22.04 sh -c 'tc qdisc add dev lo root netem rate ...'` 无报错（stderr 进了重定向日志），限流"看起来生效"（码率确实 ~100k）——实际数据是 yaml 里遗留的 bitrate_kbps: 100 天花板造成的巧合，被错误归因为 netem。
- **根因**: ubuntu:22.04 基底镜像不带 /sbin/tc（`sh: 1: tc: not found`）；且激励实验轮间未清残留配置（上一轮激励键未撤 → 下一轮"撤限回升"测的仍是限流态）。
- **解法**: 网络注入类工具链每步硬核验——加完必 `tc qdisc show dev lo` 回读含 netem 行才算挂上；镜像先 `which tc || apt-get install -y iproute2`；解释下一轮数据前先 diff 本轮激励配置与上一轮的差异清单。
- **验证**: 本例回读输出为空 = 当场识破。
- **禁止**: 注入命令输出不回读；激励残留态下开新对照组；min_bitrate_kbps 配 > bitrate_kbps（min>max 未定义行为，模板注释已加警告）。

## PIT-185: 浏览器异常断开的 consumer 滞留行——SfuPeer 清理链只覆盖 relay peer (2026-09-07)
- **症状**: T1 刀 A 列表模式实盘，浏览器关窗 5 分钟后 consumers 行持续在列（rp=null），计数只增（8→16 跨两 session）。

- **根因（E 轮日志修正版）**: 断开清理**有**执行（`remove_peer_global(admin-xxx)`）但键不对——consumer 实际注册在合成 peer 键 `<room>-consumer-<rand>` 下（consume 路径自建），WS 会话 id 与该合成键无倒排索引 → "0 sfu rooms touched"，SfuPeer/consumers 永不清理；transport 由 worker 侧 ICE 超时消亡（句柄 closed() 不置真）→ 死行挂表。F1 只修了设备 producer 键的同类问题。

- **解法（当下）**: 读侧谓词=**stats 可达**（E1 活 8/8 vs E3 死全灭双向实证；closed() 在此场景不可信已弃用为主判据），非活行整行跳过——列表模式「表内即活」。**根因修（另案立项）**: consume 路径记录 WS 会话 id→合成 peer 键倒排，WS 尾部清理据此 remove；动 H1/H6 交互面需独立回归矩阵。
- **验证**: 部署后列表 consumers=0（滞留全隐）、开窗会话 rp 非空互异恢复可见（D0/C1 双向）；`grep -c "left room"` 关窗时段=0 佐证清理链未触发。

## PIT-186: 常驻子进程 spawn 继承 stdio——管道调用方阻塞至 duration 终点 (2026-09-08)
- **症状**: `mediaservo-weaknet apply … | tee` 类管道调用卡死整整一个保险丝周期（实测 180s），rc 迟迟不回。
- **根因**: watchdog 长驻子进程 spawn 只 null 了 stdin；stdout/stderr 继承管道写端 → 父进程退出后写端仍被 watchdog 持有，读端永远等不到 EOF。
- **解法**: 守护/看门狗类 spawn **三流全 Stdio::null()**（bash 原型 `>/dev/null 2>&1 < /dev/null` 同形）；诊断信息经 timeline 落盘不丢，不靠 stdio。
- **验证**: 审所有长驻 spawn 的 Stdio::null 三行齐（`grep -A3 "process_group" src/fuse.rs` 见三 null）；管道冒烟 `timeout 10 sh -c '… apply --duration 60 --dry-run | cat'` 秒回。

## PIT-187: teardown「比 bash 更严」的 created_root 门控 = clear 留树 bug (2026-09-08)
- **症状**: CLI/REST 二次 apply（root 已由前次创建，state.created_root=false）→ clear/watchdog 均 200/幂等回声，但 `htb 1: + netem 10:` 全树滞留 lo（T7 实盘三连复现）。
- **根因**: 救援轮把 bash `do_clear` 的无条件 `qdisc del root` 改成按 `created_root` 归因门控（当时自评「比 bash 更严」）——但 root 存在且 guard 放行时只可能是「我方前次会话残留」，门控把该删的情况删成了空计划；空计划 + state 删除 + 200 回声 = 全链路无错误信号的静默留树。
- **解法**: `plan_teardown` root-del 恒常无条件（bash parity），幂等交给 `is_not_exist`；`created_root` 降级为状态记录字段（status 观测用）。外米 qdisc 的防线本来就在 apply 期 guard_foreign_root，不在撤除期。
- **验证**: 复现链双 apply→created_root=false→clear→`tc qdisc show dev lo`=noqueue；回归钉=plan_teardown created=false 案断言含 root-del 步（engine tests）。
- **教训泛化**: 移植既有工具语义时「更严格」不是默认改良——先证原语义为何宽松（bash 的宽松=救火通道要无条件），再谈收紧。

## PIT-188: 同 netns 的 veth 双端 local 短路——ingress qdisc 永远看不见自发自收 (2026-09-08)
- **症状**: netns 用例里 `apply --iface vethA --dir in`（dport 腿挂 vethA ingress），流量却从 vethA 所在 netns 发往本 netns 的 vethB IP → leaf Sent 恒 0→0，apply 报"媒体未命中过滤"回滚（引擎行为正确，测试拓扑错误）。
- **根因**: 目的地址=本地地址走内核 local delivery，在路由前短路，完全不经过 veth 设备的 ingress 路径；同 ns 内无论哪端发都一样。
- **解法**: peer-namespace 拓扑——`unshare -n sleep N &` 造 PEER、`ip link set vethB netns $PEER`、nsenter 进 peer 配地址+打流；vethA ingress 只见"从外面进来"的包（netns_ifb.sh / netns_vehicle.sh 均此形）。
- **验证**: 设计 netns tc 用例先两证：① 双向 ping 连通 ② apply 的 verify leaf 增量非零（=可观测性自证）；缺任一 = 拓扑错。`bash tests/netns_ifb.sh` 命中案 Δ>0 即此判据。

## PIT-189: 进程内 SIGTERM 自杀测试在 libtest 并发下 unsound——signal_hook 向全进程所有 listener 广播 (2026-09-08)
- **症状**: scenario `--auto-clear` 单测：A 案 killer 对整测试进程发真 SIGTERM（+100ms）→ 并发跑的 B 案 run_full_auto_clear 自己的 listener 也被唤醒 → B 提前消费旗标后，B 的 flagger（300ms）再写入的旗标无人消费 → 末断言随机红（单跑绿、全量红）。
- **根因**: tokio::signal（底层 signal_hook）注册的 handler 是**进程级**资源，process-directed 信号广播给所有 listener；libtest 多线程同进程 → 真信号案与任何持 listener 的案天然互斥。
- **解法**: 等价替换——单测只验 handler 的**效应**（request_stop 写旗标 + 幂等案），handler 本体按 tokio 公共 API 细包装处理不做 e2e；确需真信号 e2e 必须放独立进程（专用测试二进制/子进程 harness），进程内 killer 一律禁止。
- **验证**: 测试集内无 self-kill（`grep -rn 'kill.*\$\$\|SignalKind' tests/ src/*/tests* 设计用例评审`）；`cargo test -p mediaservo-weaknet` 连跑 3 次稳定全绿。
> Alias: PIT-189a (process-signal test note; cite this entry as PIT-189a).

## PIT-189: deploy host 重渲染可能由 bin 替换前的旧件执行——oxfile 静默出旧参数 (2026-09-10)
- **症状**：改 translate 渲染逻辑后 `build host && deploy host`，新 oxfile 不含新 flag（grep=0），无报错。
- **根因**：deploy 内部 init/渲染所用二进制与拷贝顺序存在旧件窗口（本次 deploy 首渲 = 旧 bin 产物；随后手动 apply 即正确=8 flags）。同族先例=「部署新鲜度教训：部署后行为断言勿信 mtime」。
- **解法**：验证渲染参数变更时，deploy 后**必须再 `msrtc-host apply <dir>` 一次**并以 apply 后的 oxfile 为断言对象；根治（deploy 尾部自校重渲）另案。
- **验证**：`grep -c -- "--degradation" run/oxfile.toml` 等新 flag 计数与预期流数一致后才可下"功能未生效"结论。
> Alias: PIT-189b (deploy stale-artifact note; cite this entry as PIT-189b).

## PIT-190: `host apply` = 受管动作（reconcile+拉起），不是纯渲染 (2026-09-10)
- **症状**：等价性测试连跑三次 `msrtc-host apply <dir>` 比对 oxfile——实例实际被整簇拉起（20 进程在跑），后续 start 反被端口守卫拒。
- **根因**：apply 语义 = oxfile 渲染 + oxmgr reconcile（差异即启停），无 dry-run 面。
- **解法**：纯渲染比对用 `to_oxfile` 库级测试（translate 单测路径）；实例 apply 前确认簇应停（先 stop）。
- **验证**：渲染实验期间 `pgrep -c msrtc-` 保持 as-found 基线。

## PIT-191: build server 装配落 legacy 名——集群静默跑旧二进制 (2026-09-11)
- **症状**: device-enroll V2 前测，新协议消息被旧 secret 分支拒（"both device_id and device_secret required"），但二进制字符串在盘上命中 5 次。
- **根因**: `msrtc.sh build server` 装配写 `out/server/bin/mediaservo-server`（legacy 名），unit command 指 `msrtc-server`（品牌名，09-10 旧件）——两文件并存，restart 拉起的是**旧件**。09-10 weaknet bin 单名化的树内派生未覆盖 server 装配路径。
- **解法**: 走品牌正门 `build:deploy server`（装配+os.replace 品牌改名，双名收敛）；验证新码生效= `grep -ac <新字符串> /proc/$(pgrep -f "<unit-cmd>" | head -1)/exe` 或 python 全量读二进制计数（grep -c 行计数会漏）。
- **验证**: 装配后 `ls -la out/server/bin/` 仅品牌名单文件 + 运行体字符串命中 >0。

- **状态（2026-09-11 根治）**: `build server` 装配已品牌名单点化（server + weaknet 两 stage 同刀：env→树派生→上游名 + legacy 兄弟名回收 os.replace 终态形）；msrtc 树 bin 恒 {brand}-server/{brand}-weaknet/oxmgr 三件。

## PIT-192: 夹具 msrtc-host start 的 C25 全局 SHM 清理连坐其他在跑实例 (2026-09-11)
- **症状**: /tmp 夹具 start 后，用户 09:07 起跑的 out/host 实例 agent 进 crash-loop（"static storage was already removed"）。
- **根因**: `msrtc-host start/restart` 内置 C25 清理 `rm -rf /tmp/iceoryx2 /dev/shm/iox2_*` 是**机器全局**的——同机多实例时代清任何实例的 SHM。
- **解法**: 夹具与在用实例互斥（先 stop 其他实例再夹具 start）；实例已受管时复活/重启绕开 CLI——`kill <app-pid>` 由 oxmgr restart_policy always 自动重拉（不过 CLI 清理路径），或 `OXMGR_DATA_DIR=<实例>/run/oxmgr oxmgr restart <app>`。
- **验证**: 事故后 `msrtc-host status` 全活 + server `device-authenticated`（本单实证自愈）。

## PIT-193: mediasoup 姿态构建=干净 shell 跑 pixi——父 shell 环境残留换指纹触发 tasks.py 重建失败 (2026-09-14, S0)
- **症状**: `pixi run test-server-native` 直跑报 mediasoup-sys build script 失败（Failed to build libmediasoup-worker）；同命令在 `env -i HOME=... bash -lc` 干净子 shell 里 100% 绿。
- **根因**: 持久化 agent shell 累积的 PATH 导出 / unset MESON 等改动进入 build script 输入指纹 → hash 变 → 强制重建 → pip bootstrap meson 在代理/网络姿态下与 tasks.py 语义冲突（09-08 meson double-buildtype 旧伤的新入口）。缓存产物没错，错在"何时被迫重跑"。
- **解法**: 凡涉 mediasoup/webrtc 重依赖的门禁命令，用 `env -i HOME="$HOME" PATH="/usr/local/bin:/usr/bin:/bin" bash -lc '~/.pixi/bin/pixi run <task>'` 执行；不要手动 export/清理 pixi 环境后直跑 cargo。
- **验证**: SRV2=0（145 lib + 全套件绿）同指令在污染 shell = 101。
- **禁止**: 在持久 shell 里 `unset MESON` 后裸跑 cargo check server（指纹污染+无 LIBCLANG/PKG_CONFIG，双输）。

## PIT-194: `build web` 新鲜度只盯 apps/admin/src——workspace 包（packages/client）改动零感知 (2026-09-14, S0)
- **症状**: 改 `www/packages/client/src/transport/sfu-client.ts` 后 `msrtc.sh build web` 打印"src 无变更—跳过前端构建"，装配的是旧 bundle（不含 `protocol:2`）。
- **根因**: `_ensure_admin_dist()` 的 rglob 只扫 `www/apps/admin/src`；vite 经 workspace 依赖把 packages/client 打进 admin bundle——依赖面与监视面不一致。
- **解法（当下）**: 改包源码后手动 `cd www && pnpm build:admin` 再 `build web` 装配；产物字节核验（`grep -l "protocol:2" apps/admin/dist/assets/*.js`）。
- **修法（在册待做）**: rglob 集合扩 `www/packages/*/src`（或 turbo 产物指纹）——小刀另案，勿混进功能批。
- **验证**: 部署后 served bundle 名与 dist 新物一致（curl index.html 比对 hash 名）。

## PIT-195: tokio interval 首拍立即就绪——心跳/定时器新建立即发帧污染握手窗 (2026-09-15, S0.5)
- **症状**: server ack 后 ping task 的 `interval(5s)` 第一拍 t=0 即 Ready → 立即发 Ping；gateway_e2e `room_join_intercepted_not_forwarded`（2s 无上行泄漏窗）与并发协商测试吃到控制帧误红；device_enroll 读序同雷区。
- **根因**: tokio::time::interval 语义=首拍 immediate（missed_tick 补偿设计）。
- **解法**: 心跳类 timer 创建后循环前 `tick.tick().await` 吞首拍（server ping task + link session tick 双处）；或 `interval_at(Instant::now()+period, period)`。
- **验证**: gateway_e2e 回 HEAD 同款 4 红集（diff 空）；heartbeat_e2e 正向窗仍 ≥2 ping。
- **禁止**: 新加周期性控制帧不改既有测试读窗假设又不吞首拍。

## PIT-196: tokio select biased 放在多分支泵=低优分支饿死高吞吐分支——gateway 上行假死 (2026-09-15, S0.5)
- **症状**: run_session select 加 `biased;`（events→hi→lo）后，gateway_e2e reconnect/concurrent 两测试挂死超时——上行队列在 events 持续就绪时被饿死（biased 按序取第一个 ready）。
- **根因**: biased 的序约只有在**网络出口 writer**（link session_task：hi>lo，入站支带 continue）语义成立；在"下行广播/上行泵"复合 select 里，events 是常驻热支，任何排它优先都会饿死兄弟支。
- **解法**: gateway 层去 biased 回公平轮询（hi/lo 优先序契约只存于 link 出口层，注释钉死）；复合泵保持 random-ordered select。
- **验证**: gateway_e2e 红集 == HEAD 基线；b3gw 复跑通过。
- **禁止**: 见"顺序不对"就全局加 biased——先问这条 select 里有没有常驻就绪支。

## PIT-197: webrtc-sys consume sink 交付在 ~1s(29帧) 后断流——S2c 重挂挂在重建前旧轨道，历轮"首帧判据"全在幸存窗内 (2026-09-16, p3 spike)
- **症状**: Rust/C 双层 consume_video 单 session 均：首帧 1280x720 正常、fired 恰 29 次（≈966ms@30fps）后归零；server stats 四 consumer 全速外发、client packets/frames_decoded 持续增长（解码正常）——帧在 C++ 内 decoded 但 Rust sink 永不再触发。
- **根因**: mediasoup consume（client=answerer）`SetLocalDescription(answer)` 重建接收轨道；首挂 on_track 的 track=重建**前**轨道（交付 ~1s 幸存窗）；S2c 延迟重挂线程捕获的 track2 **同为旧轨道句柄**——重挂永远救不到重建后的新 track。本 spike 另证：对已交付同 track 重复 add_sink = 自我破坏（替换 sink 且新实例零触发），已修「hits>0 跳过」为部分缓解。
- **为何历轮不可见**: S2c/S2d/S3/S4 活体判据=**首帧**（basic 打一行 first frame 即过）——首帧全部落在重建前幸存窗内；web 走浏览器栈不经 webrtc-sys sink，无关。教训升格：**持续媒体判据必须"60s 帧计数不衰减"，首帧不是交付证据**。
- **全修尝试与再立案（09-16 下午追实）**：`transceiver.receiver().track()` 证实**指针确实变了**
  （0x…9d50→0x…0ce0），追踪版对**新指针** add_sink 仍 60s 零回调、指针此后不再变——断点比
  "轨道代理替换"更深（新代理的 sink 注册不生效，疑 libwebrtc VideoReceiveStream 输出注册/
  render 调度换代面）。**R3b 另案**：需 libwebrtc 语义深查（对照 livekit rust-sdk answerer 先例
  + webrtc video_receive_stream RenderFrames 路径），追踪重挂基础设施已就位（改一处生效）。
- **排除实验第二轮（09-16 晚，信号线程假设证伪）**：`ObserverCallbacks::pending_video` 救援名单 +
  `on_signaling_change(Stable)`（setLocal 完成、重建落定、**libwebrtc 信号线程**）现取 transceiver track 补挂
  ——hits 仍全零。**信号线程 ≠ 答案**；残余假设域收窄至 **worker 线程契约**（VideoTrackProxy broadcaster/
  channel 输出的线程语义，vendored webrtc-sys 无 dispatcher 导出——下一步侦查入口：读 rtp_receiver.cc
  proxy 族 + 必要时 3 行 C++ ffi）。机制件（pending_video/Stable 钩子/R3SinkAdapter）已合入备用。
- **验证**: `zz_spike_probe` 式双源对照（cb_frames vs frames_decoded diff 持续增长）——诊断探针法入册。

## PIT-198: `rt.block_on(timeout(d, fut))` 外侧实参在无 context 线程构造 = reactor panic——C 层泵线程实锤 (2026-09-16, p3 spike)
- **症状**: C 层 video_pump（std::thread）四连 panic "there is no reactor running" at `block_on(timeout(VIDEO_POLL, rx.recv()))`——**timeout() 是普通 fn，其 Sleep 实参在 block_on 建立 context 之前、于无 runtime 的泵线程上构造**→Handle::current() panic。block_on 只包裹求值期，不救参数构造期。
- **解法**: 实参挪进 async 块：`rt.block_on(async { timeout(d, rx.recv()).await })`。
- **连带账**: 该 panic 线程无 catch_unwind（ABI 入口才有）=泵静默死亡；且 client-c 自 S4（sig/hmac_key additive 字段）起从未重编译——E0063 缺字段腐烂，本地门禁（test-cxx job 未推=CI 未跑）抓不到，spike 亲撞补 `sig:None`/`hmac_key:None` 迁移形。**common::protocol 扩字段后必须 `pixi run build-c` + cxx 三连过编译——列入后续提交前检查单（V 批门禁化）**。
- **验证**: 修后 spike 无 panic、首帧+ack 双绿。

## PIT-199: sfu_surface 串跑第三案 SIGSEGV（webrtc 跨用例 teardown 泄漏，存量）(2026-09-16)
- **症状**: `cargo test -p mediaservo-client --test sfu_surface -- --test-threads=1` 稳定崩在第 3 案 `old_server_negotiated_1_pre_refuses_control`（signal 11）；各案单跑 ×3 稳定过；W2-B 晚 cargo 默认并行姿态 4/4 绿。
- **根因**: 同二进制内前两案（consume/control_denied）各建真 webrtc-sys PeerConnection，teardown 与后续用例构造竞态（libwebrtc worker 线程残留句柄跨用例）。**stash 归因铁证：W2-C 改动全摘后 HEAD 同款复崩=非本轮引入**。
- **解法**: 根修另案（候选=用例间强制 factory 静默窗 / pc.close join 收敛断言，与 PIT-197 worker 契约案同域可并查）。临时纪律：sfu_surface 验收按单案跑（或 `--skip old_server` 后单补该 case）。
- **验证**: 单案 ×3 稳定绿 + 串跑必崩（复现命令即上）。**CI 风险在册**: ubuntu runner 上 cargo test 并行调度若撞上同序=红——观察，连红 ≥2 次升级门禁跳过。
- **禁止**: 把本崩归因到 bindings/client 改动上（stash 实验已排除）；禁止为过门删用例。

## PIT-200: bin 顶层文件的 //! inner-doc 在任何位置都非法 (2026-09-18, all-gates 首日抓)
- **症状**: `bin/webrtc_transport.rs` E0753×8（expected outer doc comment）——潜伏一月（08-18 骨架期引入），历史 check/clippy/test 全绿无感。
- **根因**: ① 文件首行 `#[cfg(feature)]` 后接 `//!` 想「整文件 cfg」= 非法且 cfg 也没包住全文件（只贴住了下一个 item）；② 该 bin 从未进过任何已跑门的目标面（workspace check 历史多被 mediasoup 编译失败掩盖/只跑 lib）。二轮修复教训：只挪首行 = 半成品，被 fmt 门再次打回——**正解 = bin 顶层文件用 `//` 普通注释 + 整文件门控要 `#![cfg(...)]` inner attribute**。
- **解法**: //! 全块 12 行转 //；需要整文件 cfg 用 #![cfg(feature = ...)]（inner attr 可置于 //! 块后）。
- **验证**: `cargo fmt --check` 单文件干净 + `cargo check -p <crate> --bins` 过；all-gates fmt/clippy 门常态覆盖 bins。

## PIT-201: pip 三缓存面——「构建产物=源之真像」在 pip 生态是错的 (2026-09-17/18)
- **症状**: ① setuptools `build/` 旧 `_libs/*.so` 被 `pip wheel` 原样带出（域收缩后 wheel 仍含旧件，pip wheel 不吃变更检测）；② `pip install --prefix` 装树实体在 `lib/python3.x/site-packages/`（非顶层 `python/`，摘除 tuple 写错位=静默脱靶）；③ `pip install --prefix` **不删旧 data_files**——上一轮残留 .so 混进新装树（wheel 干净、装树脏）。
- **根因**: pip/wheel 生态三层缓存各自独立（build/ 目录、--prefix 装树、dist-info data_files），任何「装配即新态」假设都不成立。
- **解法**: 装配每轮**主动清扫**三连（mediaservo_cli build bindings 已内置）：`rmtree(py_src/build)` + `wheel_dir.glob("*.whl") unlink` + `装前 rmtree(site-packages/mediaservo)`；摘除判据用 glob("python3.*") 非硬编码目录名。
- **验证**: e2e-delivery/e2e-package 断言含「混入=红」项；`unzip -l wheel | grep -oE '_libs/[^/]+\.so' | sort -u` 对账域清单。

## PIT-202: grep 判据自伤家族——过滤词/词边界/子串三式 (2026-09-17/18 四例)
- **症状**: ① `grep -iv "crate"` 把 `crates/` 全路径排除 = 扫描目标自己漏网（漏 10 处夹具致三轮返工）；② `\bav` 词边界永远咬不到 `[libavformat]`（lib 前缀吃掉边界）= requires_ffmpeg 假全 False；③ 判据用正文关键词匹配 = 相邻条目带火（"GET /api/rooms" 出现在别条目）；④ `tar tzf` 与 `-O` 混用读到空 = 验证命令自身坏被当成产品错。
- **根因**: 判据命令是代码也是证据源；排除/匹配词与被扫对象的命名空间重叠时自我干扰。
- **解法**: 排除词禁用目标路径子串（扫 crates/ 就别 `-iv crate`）；匹配带真实前后缀（`[libav` 而非 `\bav`）；存在性判据锚定**结构前缀**（`- [tag]` 行首形）而非正文词；tar 取内容用 `tar xzf ... -O --wildcards`，列名用 `tzf`，永不混。
- **验证**: 判据脚本先对「已知红/已知绿」各测一例（阳性/阴性对照）再采信其结论。


## PIT-203: cargo clippy --fix 不判 feature 姿态删 import——多姿态 crate 被"修"炸（2026-09-18）
- **症状**: N8 债务战 --fix 后 server stub 姿态编译炸（rooms.rs SessionIdentity/AccountIdentity「unused」被删，stub 姿态 tests 分支在用）；benches/bench.rs SignalingServer/monitor_router 被删；w3c_api_tests stub 姿态门测的 rtp import 被删（姿态盲区三例同轮）。
- **根因**: --fix 的 unused 判定基于**当前编译姿态**；default(sfu) 姿态 unused ≠ 全姿态 unused。多姿态 crate（sfu/stub、backend-* 家族）必炸。
- **解法**: 按当前姿态实况回滚 import + `#[allow(unused_imports)]` 注释钉死「本姿态-unused 是他姿态在用」；防线纪律 = **--fix 后必跑双姿态 --all-targets 全编译**（本轮 stub 门就是这条防线抓的）。
- **附带翻案**: 同日「stub 集成测试挂死 21 分钟」= **误判**——test 二进制 sleeping 实为首次全量编译+运行的正常耗时（rustc 子进程消失后 test harness 独活假象）。判挂死前先看编译阶段占比（etime 对比 cargo 父进程）。
- **验证**: `cargo clippy --workspace --all-targets -- -D warnings` 双姿态全绿（本日 gate 实跑）。
- **禁止**: 对多姿态 crate 跑 --fix 后只验单一姿态就提交。

## PIT-204: Xlib 默认 error handler 在失败往返即 exit——NULL 守护救不了（2026-09-21）
- **症状**: SDL3 无全局 Xlib error handler，Xwayland（GNOME/mutter）下 clipboard/DnD 协商收到 atom=0(None) → `XGetAtomName(0)` → BadAtom → 进程 exit(1)。报错 serial 每轮漂移（305→398）=任意失败调用皆杀，非固定行。
- **根因（关键机制）**: Xlib 默认 handler **在错误到达那一刻就 exit**，`XGetAtomName` 根本不会「返回 NULL 让下游判空」——所以只在调用后加 `if (name)` 守护 = 完全无效（本人连判两轮，白烧 ~3 轮测试）。
- **解法（组合，缺一即崩，实测钉）**: ① app 侧进程级非 exit handler（`XSetErrorHandler` return 0，**须在 SDL_Init 前装**——SDL 建窗期间已订阅 clipboard 属性，装晚了早期错误仍杀）；② handler 放行后失败调用返 NULL，**再补 None/NULL 守护**防二阶 segfault（SDL events.c 四处裸 strlen/stpcpy/strncmp；librarian 定案 3.4.16 与 main 均未修）。
- **验证**: 循环 ≥6 轮 exit=124/0 且 handler 吞错日志非零；`-DSDL_X11=OFF` 独立树编译过（CI headless 零扰动）。
- **同场连带**: conda/pixi 编译器默认不搜 /usr/include（"XKBlib.h not found"文件却在=假象，C23 家族反向变体）；pixi 自带 x11.pc 指残缺 conda 头目录盖过系统 → PKG_CONFIG_PATH 系统段前置。

## PIT-205: 测试批插串行锁只认"无参 {"形状，连 helper 一起插 = 非重入锁自死锁（2026-09-20）
- **症状**: deck-c TEST_LOCK 手术（22 守卫批插）后 camera/enumerate 全部 60s+ 卡相，link-c 却两连跑绿（无 helper 调用链，侥幸）。
- **根因**: 批插正则匹配 `fn name() {`（含带返回值形），把 helper `fn open_camera() -> *mut ...` 也插了守卫；持锁测试（camera_open_*_roundtrip）内部调用 open_camera → 同线程二次 lock 非重入 std::Mutex → 永久阻塞，锁被死后其余测试排队全灭。「通过=首刀 link-c 骗过了形状审查」。
- **解法**: 插锁批脚本必须以 `#[test]`/`#[tokio::test]` **属性在场**为唯一判据（doc 注释与空行可穿越），非属性 fn 一律跳过；批插后立即单包跑（勿只跑看起来干净的那个）+卡相>60s 首查锁链非慢测试。
- **验证**: `grep -n "TEST_LOCK.lock()" lib.rs` 计数 == `grep -c "#\[test\]\|#\[tokio::test\]"` 计数（helper 零守卫形状等式）；deck-c 21/0 0.01s（拆 helper 后从卡死到秒级）。

## PIT-206: link WS 泵读错误支只发 Error 不发 Disconnected——RST 形断链下游永久失声（2026-09-21）
- **症状**: S6 drill e/f `wait_state` 2s 超时——kick（对端裸 drop）后 client supervisor 的 dead 信永不到达；正向 Close/None 路径正常。
- **根因**: signal.rs 泵 `Some(Err(e))` 臂 `events_tx.send(Error)` + break——「连接已死」这一事实在错误支被吞。凡按事件分派的下游只等 Disconnected 语义 = 永久静默。旧兜底唯一=心跳 15s 静默判死（把协议错误伪装成慢）。
- **解法**: Err 支 Error 后**追发** Disconnected{reason}（与 Close/None 同事实三臂对齐）；消费方核查纪律：Error 臂语义各有真实消费者（controller 致命返错/streamer warn 续）不可挪用，断开=独立事件补发。
- **验证**: ⚠ 修复 7439cc2 **当前无回归钉**（link tests grep 0 命中）——1c 首刀补：mock WS 发畸形帧制造 Some(Err) → 断言 events 序列含 Error 后跟 Disconnected。
- **禁止**: 任何「事件面单臂沉默终态事实」的泵实现；新增事件消费方前先对表泵的全部 break 臂各发了什么。

## PIT-207: conda/系统双工具链在 examples 构建链互踩四连爆（2026-09-28，focal）
- **症状**: Ubuntu 20.04 `build example` 装齐 xorg 头后连环：SDL `Threads ... cannot be disabled` FATAL → 系统编译器 `#include_next <stdlib.h>` 找不到 → `libiconv_open/xcb_*` undefined → `GLIBCXX_3.4.29/30` 版本符号 undefined。
- **根因**: conda cc+sysroot 头与 glibc 2.31 混编（`-isystem /usr/include` hack 引发 bits/endian guard 冲突）；反向系统 gcc 被 pixi 激活 env 烘进 cache 的 flags/CONDA_PREFIX 劫持探测（conda pkg-config 内置默认路径拦不住、collect2 按 PATH 拾 conda ld 不认 multiarch）；SDK 制品引用 conda libstdc++ 新符号，系统 ld 需显式 `-L+rpath-link+rpath` 三连。
- **解法**: `mediaservo_cli.py::_example_env()`（configure+build 共用）剥 conda env + PATH 前置 /usr/bin + `PKG_CONFIG_LIBDIR` 锁系统 + 钉 `/usr/bin/cc|c++` + SDL_LIBURING/DBUS/LIBUSB OFF；`examples/CMakeLists.txt` isystem hack 条件化（compiler MATCHES conda）+ SDK INTERFACE conda lib 三连。
- **验证**: build example RC=0 · DISPLAY=:0 10s 真出窗 · ldd 零缺失 · dummy headless 心跳绿 · test example RC=0。
- **禁止**: pixi shell 里给 CMake 传系统编译器却不剥 conda env（半混态最糟）；对系统 gcc 施加 `-isystem /usr/include`（include_next 去重断链=结构性）；把 "No available video device" 归因 DISPLAY（先查 CMakeCache SDL_X11）。

## PIT-208: psk-discover 排障两课——远程机物理定位 + 拆簇残留毒化（2026-09-29）
- **症状**: ① 用户报 viewer PSK 发现 `invalid credentials`，第一轮答"升级 server 即可"但用户仍报错——因为 `192.168.2.127` 是**另一台机器**（本机无该网卡），升级的是本机旧簇；② T5 收口拆临时簇后 `/proc/<pid>/exe` 显示 `(deleted)` 的旧 server 仍占 9800，行为=旧二进制（无 psk-discover），毒化后续验证。
- **根因**: ① "server"一词未做物理定位（uptime 5.2h/网卡枚举都是现成证据，没查）；② 收口清等于"跑了 stop 命令"而非"端口清零验证"——stop 失败/漏管 daemon 无复核。
- **解法**: ① 排障第一问=**哪台机器**（`ip addr` 对 IP / `ss -tlnp` 对端口 / uptime 对版本窗口），本机探活结果不能外推远程；② 拆环境后必须 `ss -tlnp | grep <端口>` 计数为 0 才算拆完；`(deleted)` exe=确定证据。
- **验证**: `ss -tlnp | grep 9800` 空；升级后 `curl -H "Authorization: Psk <真psk>" /api/rooms` 回 200 全量。
- **禁止**: 拿本机修复结果回答远程环境问题；用"执行过 stop"当"环境已干净"（C37 as-found 纪律的自查面）。


## PIT-209: 8 流共源 ACL 错位 + 非标准 PKCS#8 PEM（2026-09-29，out/host 推流链排障）
- **症状**: ① streamer 全员实时刷 `ACL deny subscribe camera/generator`（订阅被 link ACL 拒）；② openssl `pkey -in signing.pem` 报 wrong tag 拒载，而 host（ed25519-dalek）正常跑。
- **根因**: ① out/host 配 8 流**共享 1 个 source**（source=generator → capturer 发 `camera/generator`），但 streamer 令牌按 **stream id** 签（`camera/generatorN` 带编号）→ 订阅目标与 ACL 永远对不上——配置形态与令牌签发规则的结构性冲突，埋于 09-20 FrameBus 32 订阅轮；② out/host 的 signing.pem 是 **83B 非标准 PKCS#8**（seed OCTET 内多嵌 32B pub），openssl 严格 ASN.1 校验拒载、dalek 宽容解析（读出 seed 即用）——工具链分歧掩盖文件非标。
- **解法**: ① yaml 改 8 源 1:1（sources/streams 各 generator1..8，capturer 每 source 一只）→ 重签 8 令牌（ACL=camera/generatorN 与订阅目标一致）；② vk 提取绕过 openssl：PEM base64 解 DER 取**末 32 字节**即 Ed25519 vk（非标形下 openssl 不可用时的通用法）。
- **验证**: streamer stats 663→724 帧/2s（~30fps）bytes 持续增长；发现接口 8 个 video 房全列。
- **禁止**: "N 流共享 1 源"配置形态（与令牌 per-stream 签发规则冲突=地雷）；用 openssl 校验结果判定 dalek 生态 PEM 有效性（宽容度不同，非标 PEM 在 dalek 下静默可用）。

## PIT-140 语义升级注记（2026-09-29，用户裁断）——"每流=一房"是底层实现非产品语义
- **裁断**: per-stream 房间（`<vehicle>_<stream>`）是 **SFU 底层隔离粒度**（produce/consume/权限/容错的合理单位），**不是产品语义**——用户/发现/UI 层的正确表达 = **1 整车房 + N 路流子项**（vehicle 下挂 generator1..8）。
- **事故**: psk-discover 与 viewer 把底层房形直接漏到 UI——8 路流显示为 8 个独立房间（含去重丢失 video 项的次生 bug，已修 rooms.rs 去重钉）；第三方集成方照 wire 平铺形消费会复刻同一误解。
- **规则**: ①发现层（/api/rooms 及后续 wire 演进）必须表达**归属关系**（streams 内嵌或 parent 字段——wire additive 批在册）；②UI/树按 base 房分组、流为子项；③新写消费端不得把 room_id 平铺当房间列表语义；④底层（join/produce/ACL/令牌）per-stream 粒度**不动**。
- **修复锚**: rooms.rs psk_discover 去重钉（同日）；wire streams 内嵌=开放项（O5）。
> Alias: PIT-140b (semantic upgrade note; cite this entry as PIT-140b).

## PIT-210: bindings 构建产物就地写源码树（2026-09-29，观感+卫生债清偿）
- **症状**: `build bindings` 过程中 `bindings/node/mediaservo.node`、`bindings/python/mediaservo/{build,_libs,*.egg-info}` 在 **git 源码树**里生成/变新（node 树 180MB 大半是构建物）——`git status` 噪音、误提交风险、跨机 clone 体感差；且与 server/host 的 `target/→out/` 两段形态不一致。
- **根因**: napi/pip 构建流程就地用源码目录当工作区（C28 时代落的，早于 out/ 交付根成形）；`.gitignore` 只盖部分路径。
- **解法**: build bindings 引入 `target/bindings-staging/`（gitignore 区）：.node 拷 staging；python wheel 构建=staging 镜像层（copytree 剥产物/缓存→_libs 与 pip build 全在 staging，pip wheel cwd=staging 根）。装配读 staging+源码（package.json/index.mjs 等真源码仍读源码树）。
- **验证**: 构建后 `git status bindings/` 零 diff、`bindings/node/mediaservo.node` 不存在、无 build/_libs/egg-info；staging 有物；out/bindings 交付完整（.node/whl/site-packages/docs 四面）。
- **禁止**: 新绑定构建流程往 `bindings/` 源码树写任何产物；用 `.gitignore` 盖产物路径当"卫生方案"（掩盖不解决）。

## PIT-211: DashMap 同 shard 写锁内重入读锁 = 同任务自锁死 (2026-10-08)
- **症状**: server 收到带 label 的 Produce 后整体 hang——进程活、CPU 0%、全部 tokio 任务 sleep、TCP accept 后 HTTP 不处理、CLOSE-WAIT 堆积；100% 复现于 producer 建立即刻。
- **根因**: create_producer 内已持 `self.rooms.get_mut()`（DashMap 同 shard 写守卫），producer-label 功能首版在其作用域内重入 `self.rooms.get()`（同 shard 读锁）——DashMap 锁不可重入，同任务自死锁；该 shard 被永久持锁后所有 SFU 操作（rooms 任意访问）排队挂起，表现为"server 全任务 park"。
- **解法**: 复用作用域内已持有的守卫（`room.producer_labels.insert(...)` 直接用 `room` 变量）；跨 map 操作时严格审视守卫持有链。
- **验证**: hang 场景复现脚本（agent+capturer+streamer 三进程 + e2e_labeled 消费探针）全绿——producer 建立、http 持续 401 不挂、C++ 端 wait_video_labeled("fl") 匹配 + I420 帧持续到达。
- **禁止**: DashMap 任何守卫（get/get_mut/iter）作用域内再触碰同一 DashMap；跨 DashMap 操作需文档化锁序。

## PIT-212: 设备房多流同 peer_id="host" 互相顶替 → produce "Peer host not found" (2026-10-09)
- **症状**: producer-label 设备房形态下 6 路 host-streamer 随机 2 路黑屏；server 日志 `SFU: Producer creation failed: Peer host not found in room vehicle`；掉线路 ICE Connected→Failed 后不再自愈（编码器空转，bytes_sent 假增长）。
- **根因**: `mediaservo-field` session.rs `peer_id(role)` 按角色返回静态名——6 路 streamer 全部 `peer_id="host"` join 同一 vehicle 房。server `join_room` 的 Host 槽单值（后 join 顶掉先 join），被顶者 transport/producer 连坐失效，后续 produce 报 Peer not found。**PIT-65 的 host 侧翻版**（client 侧多网页同 peer_id 早已修过：随机后缀）——设备房聚合让旧派生房"同名不同房"的隐性安全失效。
- **解法**: `PushConfig.peer_suffix`（Option<String>）+ `peer_id(role, cfg)` 拼接；host-streamer 传 `stream.id`（`host-generator3`）——同流重启顶替自己的旧会话（接管语义正确），异流互不冲突。Pull 侧保持纯 role 名（pull_peer_id）。
- **验证**: build:deploy host + start → vehicle producers=6/6、6 路 streamer bytes_sent 全涨、headless 浏览器 6/6 video readyState=4。
- **禁止**: 任何"同房多会话"设计允许静态 peer_id；新增 peer 维度功能（label/DC/resume）时必须先过 peer_id 唯一性审计——角色名只是 P2P 单会话时代的遗产。

## PIT-213: announced=loopback 同机测试假阳性 — 远端浏览器黑屏而本机全绿 (2026-10-09)
- **症状**: admin web play 在用户远程浏览器（VPN 10.144.x）黑屏，但同机 headless Chrome 6/6 出帧——两轮会话"修复后验证通过"与用户实测矛盾。
- **根因**: out/server/etc/server.yaml 被手工改为 `announced_ips: [127.0.0.1]`（gitignore 无法追溯 actor）；`use_bare_metal_listen` 判定 loopback∈本机接口 → bind 127.0.0.1:20000 → 浏览器收到 candidate 127.0.0.1:20000 = **它自己机器**的回环 → 远端 ICE 永远 Failed；信令走 TCP 8080 正常故状态"已 connected"——假象完好。同机 headless 的 127.0.0.1 恰好就是 server → 假阳性全绿。
- **解法**: announced_ips 恢复宿主可达 IP（本拓扑 10.144.0.7 VPN）。三重防线已列 config-unification P2：①doctor 值级校验（announced∈loopback → WARN "远端 ICE 必败"）②启动期 listen 0.0.0.0 + announced loopback 矛盾 tracing::warn ③/api/admin/config 暴露 effective announced。
- **验证**: `ss -ulnp | grep 20000` bind 地址 == announced_ips[0] 且非 127.0.0.1；远程浏览器 ICE Connected。
- **禁止**: **同机 headless 测试不能作为跨机 WebRTC 的验收依据**——candidate 可达性必须在"消费方视角"验证（远程浏览器/console 读 ice_candidates）；loopback 公告在任何多机拓扑下都是错的。
- **关联**: PIT-58 同族（本机可达地址公告）；检测缺口修复归 config-unification P2 provenance。

## PIT-214: mediasoup worker 丢失无健康探测 — server park 但 /health 全绿 (2026-10-09)
- **症状**: server 主进程存活、HTTP/信令/admin API 全部正常，但 mediasoup-worker 子进程消失 → 20000 端口 bind 在但对 STUN 零应答 → 全部推流/消费 ICE 失败；`/health` 只探 signaling 报 healthy——黑屏期间观测面全绿，排障被迫人肉抓包。
- **根因**: worker 创建失败/退出后 server park（PIT-140 族），健康检查组件清单缺 SFU 项；`pgrep mediasoup-worker` 为空 + STUN 探测无应答是仅有的两个可靠判据。
- **解法**: ①即时判据：`pgrep -af mediasoup-worker`（空=worker 死）+ python STUN binding request 打 announced:20000（无应答=ICE 层死）；②恢复处方：server 完全 stop → 端口释放确认（ss 20000/9800 空）→ start（restart 有 worker 竞态复发风险）。
- **验证**: `/api/admin/sfu/stats` producer packet_count 增长 + STUN 探测有应答。
- **禁止**: /health 组件清单不含 SFU/worker 存活 → P2 必补（黑屏 40min 靠抓包定位的成本不可接受）。

## PIT-215: deploy 条件打包硬依赖 oxmgr = "PATH 有才打包"部署陷阱 (2026-10-09)
- **症状**: build:deploy 成功 exit 0 → 实例 start/stop 全部 `oxmgr: No such file or directory`——错误离根因隔一个完整 deploy 周期。
- **根因**: deploy server/host 只从 `shutil.which("oxmgr")` 打包，缺失时"非致命提示"继续——但 oxmgr 是进程簇硬依赖（无它 start/stop/daemon 全废）。本机 PATH 无 oxmgr → bin/ 缺件。
- **解法**: 三层固化（方案 Y，对齐主仓 msrtc.sh）：①`3rdparty/oxmgr/` 档案层（上游 tar.gz+.sha256，x86_64/aarch64）②`mediaservo.sh` sha256 对账解包 .cache/oxmgr → PATH 前置 ③CLI `_resolve_oxmgr_or_die()`：PATH → 缓存回收 → 缺失 exit 2（硬门）。
- **验证**: `ls out/server/bin/oxmgr` 存在；deploy 日志含 "oxmgr 已打包: oxmgr 0.5.0"。
- **禁止**: 硬依赖二进制"找不到仅提示"——必须阻断 deploy 或从已知缓存自愈；新增强依赖先问"缺它 deploy 该成功吗"。

## PIT-216: on_qoe 在非 runtime 线程注册 panic——Handle::current() 调用点陷阱 (2026-10-10)
- **症状**: TPHMI 真流测试 consume 建立后 0 帧，日志 `panicked at consumer.rs: there is no reactor running`——consumer task 全灭（panic 杀掉整个 spawn 链）。
- **根因**: `on_qoe_inner` 在**调用点**取 `tokio::runtime::Handle::current()`——C++ worker 是普通线程无 runtime → panic。单测全在 `#[tokio::test]` 内跑 → 盲区（PASS 但真实集成炸）。
- **解法**: Handle 在 `Consumer::new`（async consume() 上下文=必在 runtime 内）构造时捕获存 struct，`on_qoe_inner` 用 `self.rt.clone()`。教训：**Handle 捕获点=构造点，不是 API 调用点**；FFI 暴露的同步方法禁止触碰 thread-local runtime。
- **验证**: `grep -c "PIT-216" crates/mediaservo-client/src/consumer.rs` ≥2；TPHMI 真流 3/3（QOE_Fps=30）。
- **禁止**: 同步 FFI 方法内 `Handle::current()`/`block_on`；新增 async 桥接时必须审计调用线程模型（单测 runtime 内跑 ≠ 生产线程模型）。

## PIT-217: ICE-lite 被动端 currentRoundTripTime 恒 0——RTT 口径陷阱 (2026-10-10)
- **症状**: connection_stats 按 W3C 标准取 candidate-pair.currentRoundTripTime，真流实测恒 0（probe 实证 totalRoundTripTime=0.001s/responsesReceived=5 存在真值）。
- **根因**: client 为 ICE-lite 被动端（requestsReceived:0/responsesSent:0）——consent/response 不计 currentRoundTripTime，libwebrtc 只在主动发 request 方报该字段。
- **解法**: 口径回退链 currentRoundTripTime>0 → totalRoundTripTime/responsesReceived（平均 RTT）→ ceil 到 1ms（亚毫秒 round 抹零）。
- **验证**: `grep -c "totalRoundTripTime" crates/mediaservo-webrtc/src/backend/webrtc_sys.rs` ≥1；真流 QOE_Rtt=1ms（内网）。
- **禁止**: 直接信任 currentRoundTripTime 单字段；亚毫秒指标用 round（改 ceil/at-least-1）。

## PIT-218: QOE_Decd 语义撞车——"Decd" 字面义与历史契约冲突 (2026-10-10)
- **症状**: TPHMI 码率修复后"解码耗时"UI 一直递增——实际显示的是 decoded_total 累计帧数。
- **根因**: `QOE_Decd` 字面像 "decoded 帧数"（AI 切换 consumer-qoe 时按字面直觉喂 decoded_total），但项目历史契约 = 解码耗时 ms（TRRO tpMediaTrroRemoteBackend.cpp:478 "decd 解帧耗时ms" + DTH 30ms + unit "ms"）。字面直觉≠项目契约。
- **解法**: 裁决全迁 `QOE_Vdec`（名实相符 + 告警链 Warning_VdecElapsedAbnormal 已接 + V 系列耗时组一致），Decd 枚举/告警位/4 case 全删，QOEEnumNum 21→20。TRRO SDK 形参名 decd 保留（ABI）。
- **验证**: `grep -rn "QOE_Decd" src/TPHMI/src --include=*.cpp --include=*.h | grep -v 已退役 | wc -l` = 0；真流 Vdec≈2ms 稳定不递增。
- **禁止**: 接手既有枚举行位时凭字面义推语义——必须 grep 该枚举的全部历史喂值点（喂什么、DTH、unit）三方互证后再接。

## PIT-219: sanitizer 构建三连环——QML 插件 TLS 崩/模式切换陈旧产物/验证方法学 (2026-10-10)
- **症状**: TPHMI san 构建后进程存活但无窗口；`qmlplugindump` 构建期崩 `libasan.so.8/liblsan.so.0 无法在静态 TLS 块中分配内存`；模式切换（asan↔lusan）后旧产物运行崩。
- **根因**: ① QExt QML 插件 POST_BUILD 用非插桩 qmlplugindump dlopen 插桩 .so → 静态 TLS 崩 → 插件 target 失败；② 模式切换增量构建不重编 QML 插件 → 陈旧插桩产物（asan 插件带 liblsan）运行崩；③ libasan 版本错位（gcc-10=so.6, gcc-11+/pixi libsanitizer14=so.8——preload 必须与链接版本同源）。
- **解法**: ① QExt 加 `QEXT_SKIP_QMLPLUGINDUMP` option（san 模式 TPSanitizer.cmake 自动 FORCE ON——qmltypes 仅 IDE 元数据）；② launcher 补建/刷新分支（.so 缺失或 mtime 早于构建系统文件=过期）；③ preload 从链接目录派生（-L 路径/pixi env），禁用编译器 print-file-name（版本错位实证）。
- **验证**: lusan/asan 双模式 build rc=0 + run 窗口在位（xwininfo root 树 "TPHMI" 5760x1050）+ QML 零错误。
- **禁止**: 修改构建产物文件（build.ninja/build.make）期望持久——re-configure 必冲；用 `xdotool search --pid` 找 Qt 窗口（Qt 不设 _NET_WM_PID 必漏报）；凭窗口尺寸历史值判窗（分辨率会变）。

## PIT-220: QOE on_qoe 回调三层泄漏——FFI 闭包生命周期收口 (2026-10-10)
- **症状**: lsan 报告 64B×2 泄漏，栈指向 C++ 桥 `client.hpp:420 on_qoe`（`new std::function` 拷贝）——B'' 每次重开注册一份，车机 7×24 重连累积。
- **根因**: 三层各漏一环：① Rust on_qoe task 只在 slot.is_dead() 退出，进程退出时 tokio runtime 不 shutdown → Box<dyn Fn> 残留；② C ABI handle 无 qoe task 槽 → close 无法 abort；③ C++ 桥 ctx 指针无释放路径（move 未转移 + close 未 delete）。
- **解法**: Rust on_qoe 返回 JoinHandle；C ABI handle +qoe_task 槽（on_qoe 存/close abort/重复注册替换）；C++ Consumer +qoe_ctx_ 成员（on_qoe 存/close 删/move 双向转移）。
- **验证**: `lsan.supp` 沉淀第三方良性后，正常退出报告 on_qoe 命中 = 0。
- **禁止**: FFI 回调注册只存不收——必须有对称释放路径（abort/free/delete）且 move 语义全字段转移。

## PIT-221: on_qoe 回调上下文 use-after-free——abort 不等于 join (2026-10-12)
- **症状**: TPHMI 真机长跑 SIGSEGV@0x1（crash_d036，Thread 27=msrtc worker），栈=client.hpp:436 `(*fn)(q)` 调已 delete 的 ctx——Rust qoe 节拍 task abort 后仍在途触发一次。
- **根因**: tokio `abort()` 只保证 task 不再推进到下一 await 点，**不打断同步执行中的回调**；C++ 层 `delete qoe_ctx_` 不等旧 task 退出 → 悬垂 `std::function` 被 `(*fn)(q)` 调用跳飞。
- **解法**: C 层（bindings/c）close/重复注册两路径 abort 后 `runtime().block_on(task)` join 真退出再返回（`join_qoe_task` 辅助 + `Handle::try_current` 守卫防 runtime 线程误用 panic；join 在锁外——take 后 guard 即 drop，防回调违规重入互锁）。
- **验证**: 判别形测试（task 带 30ms 同步段+严格 `settled==after` 断言，未修代码实证 RED after=1 settled=4）+ cargo test 46/46 + clippy -D warnings 0 + TPHMI 真流 3/3 QOE_Fps=30 + lusan 报告 qoe/trampoline 零泄漏。
- **禁止**: FFI 回调生命周期声称「close 后停」却只用 abort 实现；跨 FFI 的 delete-与-回调时序必须由「join 后返回」硬保证，不得靠调用方时序自律。

## PIT-222: 拉流初次失败重试才成——C++ 全家桶首调饿死 ws 心跳 (2026-10-12)
- **症状**: TPHMI msrtc 拉流时好时坏——初次/前两次失败（30s 黑洞或秒断），重试即成；失败率随连续重开/系统负载波动（实测 0%~50%）。
- **根因**: libwebrtc C++ CreatePeerConnection 首调同步初始化全家桶（VAAPI DRM 扫描/PulseAudio/X11），实测可 >15s 且**直接占用 tokio worker（runtime 仅 2 worker）**→ 同 runtime 的 link ws 心跳任务饿死 → 15s 入站静默判死主动断链 → server 侧见 Close 后清理 peer → 客户端 consume 卡 broadcast 收不到响应。双端日志实证：server 发 GetRouter 响应后 1-2ms 见 Close，客户端零感知。
- **解法**: 三层——① webrtc_sys create_peer_connection 包 spawn_blocking（重型 ffi 出 worker，心跳永不饿死——治本）；② client-c runtime() 初始化后后台预热空跑一次 create_pc（首调成本摊到加载期）；③ TPHMI tst break 条件 >0→>=3（连带修掉 502ms 型测试误报）。
- **验证**: cargo test 18 result 全 ok + bindings 重部署 + TPHMI 12 轮连锤 0 失败（修复前同条件 10-50% 失败率）。
- **禁止**: tokio worker 上直接调用可能秒级以上的 C/C++ 同步初始化（spawn_blocking 强制）；把「重试就成功」当网络抖动放过——自愈型失败先查本进程阻塞链。

## PIT-223: Raw-line text judges false-red on comment-stripping diffs (2026-10-14, G3 gate design)
- **Symptom**: G3 gate draft scanned `git diff -- protocol.rs` line-wise for wire-shape
  patterns; the english-only migration commit (2bea311) touched `#[serde(...)]` attribute
  lines (only delta = removed trailing Chinese comments) and reflowed format!/assert! —
  a raw-line judge false-reds a wire-neutral commit, training everyone to distrust/skip
  the gate. Caught by ops-live seat F3 before implementation.
- **Root cause**: comment removal shifts the line itself, so line-granular diff cannot
  distinguish cosmetic from wire changes; additionally string literals INSIDE wire lines
  (serde tags) are wire and must NOT be stripped.
- **Solution**: judge = comment-stripped CODE-PROJECTION diff — strip // and /* */
  respecting string/char escapes, cut the #[cfg(test)] tail, collapse whitespace, then set-
  compare wire-shaped lines. The i18n diff is kept as the standing hard-negative FIXTURE
  (case c of the gate self-test), not as a live scan case. Related same-gate pitfalls
  (cross main-repo PIT-227): baseline must be `@{u}`-derived (this repo tracks
  origin/main; literal origin/master = bad revision = silent degrade), and the unpushed
  range can be EMPTY — gate proof = fixture matrix, never a vacuous green live run.
- **Verify**: `bash scripts/gate-wire-changelog.sh` fixture trio (synthetic wire line +
  entry outside Unreleased = RC 1; same + entry inside = RC 0; comment-only delta = RC 0).

## PIT-224: i18n round dropped a CSS comment opener — parser ate the whole grid rule (2026-10-14)
- **Symptom**: admin play grid stuck at one column; Columns buttons changed React state and
  inline grid-template-columns but nothing visually moved. `getComputedStyle(grid).display`
  = block; CSSOM contained no `.video-grid` rule at all, while the deployed CSS text did.
- **Root cause**: english-only migration rewrote a two-line `/* ... */` comment and lost the
  second line's opener (stray `*/` left). An orphan `*/` at stylesheet top-level makes the
  CSS parser drop the following rule block as junk — the rule exists in text, vanishes from
  the parse tree. No gate catches it: vite build only minifies CSS, vitest never renders it,
  and the earlier Playwright checks asserted the `gridTemplateColumns` computed STRING, which
  is reported even on a block container (false-green trap).
- **Solution**: repair comment pairing; sweep balance per file (`open-count != close-count`
  grep loop + a parser-mode scan). For any layout assertion in browser checks, read the
  element's resolved PIXEL WIDTH (or computed display), never the property string alone.
- **Verify**: `for f in $(find www -name '*.css' -not -path '*node_modules*' -not -path
  '*dist*'); do [ "$(grep -o '/*' $f | wc -l)" != "$(grep -o '*/' $f | wc -l)" ] && echo
  IMBALANCE $f; done` empty + playwright: `.video-grid` first-row child widths shrink when
  Columns=4 is clicked.

## PIT-225: K3 v1 explicit-dir gate deadbolt — monit/ps permanently unusable (2026-10-14)
- **Symptom**: `msrtc-host monit` / `ps <dir>` print "an explicit instance-dir positional
  argument is required" for EVERY invocation — passing the dir the message itself suggests
  changes nothing; the commands are dead regardless of usage.
- **Root cause**: the K3 v1 rewrite of `cmd_oxmgr` collected tail args only when
  `fixed[0] == "logs"`; for monit/ps the collection stayed empty, so the new "explicit dir
  required" gate could never be satisfied — plus `cmd.args(fixed)` was applied twice
  (`oxmgr ui ui`). No test covered the arg path and the live verification round exercised
  apply/start/status, never monit/ps — the deadbolt shipped unnoticed to today's deployed
  binary.
- **Fix (K3 v2)**: unified tail collection; dir = last pathlike positional else strict smart
  default (cwd instance / beside-binary; no `.host` legacy guess); single args pass; pure
  functions `split_dir_arg`/`proxy_smart_dir` table-pinned; server twin aligned.
- **Verify**: `msrtc-host ps out/host` prints the list; bare `ps` inside the instance dir works;
  bare `ps` in a random dir exits 2 with "no instance found ... pass the instance dir".
- **Prevent rule**: arg-path changes to CLI proxies need one LIVE invocation per subcommand
  (not just the primary verb) + a pure-function pin test for the parsing itself.

## PIT-226: grep -P Unicode class silently matches NOTHING under non-UTF-8 locale (2026-10-15)
- **Symptom**: `scripts/check-english-only.sh` reports PASS (0 CJK / 680 artifacts) inside pixi
  while the identical bare-shell run FAILs with 123 CJK lines in the same file — the C51
  enforcement layer was blind exactly when automated (LANG= empty in pixi env), and it blessed
  doc 25 (created after C51, fully Chinese, tracked + committed) plus every "guard PASS" quote
  from pixi-wrapped sessions (this session's morning ledger line included — re-judged false).
- **Root cause**: `grep -P '[\x{4e00}-\x{9fff}]'` compiles the \x{...} class against the
  current locale's charset; with LANG/LC_ALL unset (C/POSIX = bytes) the multibyte range
  degenerates to never-matching, exit status 1 with zero output — looks like "clean", is
  "not looking".
- **Solution**: any Unicode-class grep/PCRE tool must pin its locale explicitly
  (`export LC_ALL=C.UTF-8` at script top; Ubuntu/Debian base images always provide it);
  and every enforcement gate needs (a) environment-pinned self-test (positive control:
  feed a known-CJK fixture under the SAME env the gate runs in) and (b) a duty roster —
  a script nobody schedules is a rumor, not a gate. Pending execution = doc25 T10
  (LC_ALL line + all-gates wiring after the T15 English conversion so the first duty run is green).
- **Verify**: `env -i bash -c 'bash scripts/check-english-only.sh'` before fix = false PASS
  (or exit 2); after fix on a Chinese fixture = FAIL. Cross-ref main-repo ledger: this is
  the #17 false-green family hitting our own measurement layer.
- **[rev3 erratum 2026-10-15, doc25 ruling #14=A]** mechanism refinement from re-measurement:
  in the failing env grep -P actually *errors* (exit 2: PCRE compile unavailable/mode-conflict
  under C locale on some builds) and the script's `2>/dev/null || true` **swallows** it — so the
  observable is not only "never-matching exit 1" but also "checker fault masked as success".
  Consequence for the fix: LC_ALL pin alone is insufficient — the un-swallow clause is mandatory
  (exit vocabulary 0=clean / 1=violation / >=2=checker-broken; broken must never read as PASS).

## PIT-227: conda-forge gcc's `-static-libstdc++` is a SILENT NO-OP for cdylib links (2026-10-15)
- **Symptom**: `.so` keeps versioned GLIBCXX/CXXABI UND + dynamic NEEDED libstdc++.so.6 despite `-static-libstdc++ -static-libgcc` in build.rs (node build.rs:18 precedent since 09-17 never bound the archive; `.node` measured UND=80 today).
- **Root cause**: conda driver does not convert the plain `-lstdc++` already emitted by cc/cxx-crate metadata; ld binds the DSO at first match and a trailing `-Bstatic` sandwich loses the race. Minimal repro: `cc -static-libstdc++ x.cpp` => undefined `operator new` / `__gxx_personality_v0`.
- **Fix**: ask the active compiler for the archive's absolute path (`CXX||CC -print-file-name=libstdc++.a`) => `cargo:rustc-link-search=native=<dir>` + `cargo:rustc-link-lib=static=stdc++`. Root-crate user libs are emitted BEFORE dependency native libs, so the archive wins — measured UND 78->0 and the NEEDED entry vanishes entirely. Keep the sandwich only as fallback.
- **Anti-patterns**: trusting `-static-libstdc++` on conda toolchains; `.cargo/config.toml` rustflags with repo-relative `-L` (resolves against rustc CWD and breaks rlib compilation — reverted).

## PIT-228: stop self-proof brand-needle vacuity — legacy name list matches NOTHING on branded trees (2026-10-16)
- **Symptom**: `msrtc-host stop` prints "sweep verified ✓" while branded processes (msrtc-agent…) are still alive; dev/CI (default `host-*` names) behaves correctly, masking it fleet-wide. Contributing illusion in the vehicle "stop does nothing" incident (main-repo host-ops-hardening PLAN F15).
- **Root cause**: cmd_stop hardcoded legacy family names (`host-agent` …); `diagnose_app_gone` builds needles `{msrtc-,mediaservo-}<app> ∪ app` FROM the passed name — "msrtc-host-agent" and "host-agent" never match argv0 `/…/out/host/bin/msrtc-agent` ("host/bin" ≠ contiguous "host-agent"). Needles matching nothing reads as "all gone" = permanent green.
- **Fix**: e53d0a9 `stop_sweep_names(app_prefix)` = current-brand forms ∪ legacy `host-` forms; unit pin + live negative fixture (a /bin/sleep COPY named `msrtc-agent` must be detected). Tests authored+compiled here but FIRST EXECUTION on a link-healthy box (vehicle box: host lib-test link = baseline-proven conda-gobject env flake, honest non-run).
- **Verify**: after W1 deploys the build, stop on the branded vehicle must now report real survivors.
- **Prohibited**: hardcoding family literals in any process-name scan — derive from app_name()/brand with legacy union; ANY "zero matches = clean" check must ship with a must-hit negative fixture (otherwise you never learn the needles are dead). Same class as comm-15-truncation (PIT-15/155) — name-based tooling rots silently under rebrand.

## PIT-229: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-230: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-231: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-232: （占位）原条目从未写入、无引用、内容不可考——编号保留不重排（2026-11-13 登记为有意空缺，r43 编号门首跑发现）
## PIT-233: include_str! 模板变更不被增量编译拾取（PIT-189 家族新形态，2026-10-19 room 缺省轮）
- **症状**: 改 host.yaml.template 后跑 `host init` 冒烟，渲染产物仍是旧文案（两版前的注释形）；touch bin 源文件重链（22s）后新 template 才现形。
- **根因**: include_str! 的 rerun-if-changed 依赖在增量编译的指纹判断中被缓存吞掉——模板内容变了但 bin 未重链（与 PIT-189 "部署树旧件"同族，但这里旧件在 target/ 编译缓存里）。
- **解法**: 改 include_str! 引用的资产后，断言渲染产物前必 `touch <包含 include_str! 的源文件> && cargo build`；或直接 `cargo clean -p <crate>`（重链成本换确定性）。
- **验证**: `grep "<新文案特征串>" /tmp/smoke/etc/host.yaml` 在重链后再断言；首轮冒烟渲染旧文案不算失败、算编译缓存未清。
- **禁止**: 模板/资产改动后直接跑行为断言。

## PIT-234: 字符串 replace 锚不含行尾注释 → 残尾甩到新行（2026-10-19 init bake 排版 bug）
- **症状**: init 把 `signaling.room: "msrtv302"` 插入 device_id 行后，原 device_id 行的行尾注释（`# empty = auto-filled...`）被甩到新插入行的行尾，渲染出一行双注释的畸形。
- **根因**: replace 锚 `"host:\n  device_id: \"\""` 只匹配到 device_id 值为止，模板里该行的行尾注释不在锚内 → replace 保留锚后剩余文本（注释）贴在新插入文本之后。
- **解法**: 字符串模板插值/replace 的锚**必须锚到整行**（含行尾注释），或锚后紧跟 `\n`（行边界）；插值前先 `grep -n` 模板确认锚行的完整字面量。
- **验证**: 渲染冒烟逐行 `awk 'NF>1 && /^  [a-z_]+:.*#.*#/` 查双注释行；本例由 init 冒烟直接现形。
- **禁止**: 对带行尾注释的模板行用"值前缀"做 replace 锚。

## PIT-235: package 连坐停生产簇——品牌 glob 杀 unit + staging 生 daemon（2026-10-19 实车事故，k17 根治）
- **症状**: 改模板轮跑 `msrtc.sh package host`（14:50:16），实车 out/host 簇归零、unit inactive；out/packages 下长出 149M 解包树，其 run/oxmgr 被孵出 daemon（端口 18187=该目录路径哈希，PIT-224 同族）。
- **根因**: `_cmd_deploy_host` 的"已运行实例先停族"分支里 unit 枚举是 **品牌 glob `oxmgr-{brand}-*.service`，不筛归属前缀**（与 stop-global-reap B1 BLOCKER 同款雷，deploy 语境合法、package staging 复用该函数即误伤）；且 staging 内 init 链路可孵 daemon 落在 dist 树。
- **解法（k17 四件）**: ①`allow_stop` 参数，package 传 False（只读打包永不动运行实例）；②unit 停令按 `Environment=OXMGR_HOME=<resolved prefix>/run/oxmgr` 精确匹配（C50 进程身份三键落到 unit 文件层）；③package 收尾扫 /proc 收割 OXMGR_HOME∈dist 的 oxmgr 孤儿；④want_home 用 resolve()（防相对 prefix 错杀生产 deploy）。
- **验证**: 活簇在线跑 package → apps/daemons/unit/remote_connected 四指标原封 + 零残树（本机实测）；`bash -n`/py_compile 过。
- **禁止**: 任何"打包/校验/只读语义"命令走带 stop 副作用的共享函数；unit/进程杀令必须按实例归属精确匹配，品牌 contains/glob 一律禁。

## PIT-236: 冷启假时钟窗口内 daemon 清盘名册——开机自启"活了但不出流"（2026-10-19 device-day 首撞）
- **症状**: 物理重启后 unit active、daemon 在跑，但车队 0 进程、state.json 30B 空名册（mtime=开机秒）；之后任何 CLI 动词（status/monit）反而把车孵起来（PIT-224 寄生形）——"只有调命令才启动推流"。
- **根因**: Jetson 无 RTC 电池，开机 fake clock=2023-11-22；unit 16:12:19 起 daemon，NTP 16:13:32 才同步。vendor 恢复逻辑在无同步时钟下把"未来时间戳（2026）"的名册条目判损坏整盘清空（黑盒推定；温重启对照实验同文件恢复 8/8 = 冷热差异定谳，见 upstream-feedback 附节）。
- **解法（我方兜底 k19）**: unit 模板加 `ExecStartPost` 幂等 apply 钩（等 NTP ≤~120s 后尽力而为、恒 exit 0 防 Restart 风暴；`TimeoutStartSec=240` 防默认 90s 判超时）。车队复活从此不赌 vendor 恢复路径。
- **验证**: 钩子三行渲染 + 探针 `systemd-run -p ConditionPathExists=/nonexistent` clean skip；同轮实弹：stop→start 钩跑通、8/8、remote true、bytes 增。物理断电终验=device-day 待办。
- **禁止**: 把"开机自启已验证"的口径从"unit 会起"升级为"会起 ≠ 车队会活"——凡 fleet 型守护必须验到应用层三件套（apps 计数/remote/bytes）。

## PIT-237: 裸 cargo build+手工 cp 交付 = 无品牌件——unit 名分裂 legacy `oxmgr-host-*`（2026-10-19，PIT-189 家族第 6 例）
- **症状**: 急修想跳过 build:deploy，直接 `cargo build` 后 cp 到 out/host/bin/msrtc-host；`startup on` 渲染出 `oxmgr-host-home-…` 名（legacy mediaservo 品牌）≠ 现役 `oxmgr-msrtc-…`，enable --now 打在不存在/错名 unit 上报 rc=1。
- **根因**: 品牌=**编译期注入**（build:deploy 设 MEDIASERVO_BRAND），不在 argv0 也不在运行 env；裸构建产物自报默认品牌 → unit 名/oxfile 名/进程签名全套漂移。
- **解法**: host/server 二进制更新一律 `bash msrtc.sh build:deploy <t>`（先 stop 防 ETXTBSY）；已写错的 legacy 名 unit 文件手动 rm + daemon-reload 清场。
- **验证**: 部署后 `python3 -c "marker in bin bytes"`（C49）+ `systemctl --user cat <现役unit>` 名实对账。

## PIT-238: deploy 备货柄三连坑——展示壳/单 bin 柄/无桥 cargo（2026-11-05 C+ 轮实测）
- **症状**: 给 deploy 按钮加"自动先编译"边，三连翻车：① 挂 `mediaservo-host-build`——Makefile 依赖边在、cargo 从没跑（"Built" 秒过，零产物）；② 换 `mediaservo-host-bin-build`——真跑 cargo 但 8 个 bin 只出 1 个；③ 内联 `cargo build`——cargo 起来报 rustc not found（env -i 干净 PATH 下）。
- **根因**: ① `polyorch_rust_ide_mount` 是 SOFT display-only 挂载（给 IDE 看源码），名字带 `-build` 不代表它是编译 target；② BINARY lane 每柄只 `--bin` 一个具名 bin，而 mediaservo-host 是多 bin crate（8 个产品一个 Cargo.toml）；③ face 调 cargo 自带 PIT-14 消毒桥（六 unset + PATH 前置 + LIBCLANG_PATH 钉死），手拼命令没带，cargo spawn 不到同目录 rustc。
- **解法**: 复用/挂靠任何 target 前验 COMMAND 本体：grep 生成树 `build.make` 有无真实命令（`grep -c cargo <build.make>`）；备货一律镜像 CLI `build <tree>` 的 cargo 形态（`-p <pkg>` 全 bins + face 同款消毒桥——桥配方直接从 face 生成的 build.make 里抄，不自造）。
- **验证**: env -i 干净环境全链跑通 + 数落地 bin（8/8）；`ls -la target/debug/<bin>` mtime 动。
- **禁止**: 按 target 名字语感当编译柄；多 bin crate 用单 bin lane 备货。

## PIT-239: 专用树 cache 冻结崩溃现场的开关值——"不传"≠"清除"（PIT-189 家族，2026-11-05 bindings 轮）
- **症状**: 修好 bindings 分支（新 configure 不再传 APP_TREE）后仍 FATAL `MEDIASERVO_APP_TREE='bindings' is not one of ''|host|server`。
- **根因**: 首次点击崩溃前 `-DMEDIASERVO_APP_TREE=bindings` 已写进专用树 CMakeCache；修复版 configure 不传该变量 → cache 旧值复活进 `if(MEDIASERVO_APP_TREE)`。configure 对已存在的 cache 变量"不传只保留"，从不清除。
- **解法**: 专用树 configure 对"本次不该激活的开关"显式传空覆盖（`-DMEDIASERVO_APP_TREE=`），每次调用洗掉历史残留；排查同族症状先 `grep <VAR> <bdir>/CMakeCache.txt`。
- **验证**: grep cache 值为空 + 全链 [100%]（4f64b68 实测 out/bindings 落 4 cdylib）。
- **禁止**: 假设专用树 cache 干净；复用 binaryDir 而不显式钉全部意图开关。

## PIT-240: install_manifest 不含 install(CODE) 产物——swap leg/entry link 无痕（2026-11-05 deploy-server 取证轮）
- **症状**: deploy-server 后 install_manifest.txt 只有 4 个 web 文件，bin/etc 全不在——差点误判"install 没装 bin"。
- **根因**: manifest 只由 file(INSTALL) 型规则（install(FILES/DIRECTORY/PROGRAMS/TARGETS)）写入；install(CODE)（swap leg / entry link / reclaim 全家）执行不留 manifest 记录。
- **解法**: 取证 install 行为三源对账：manifest（仅文件型）+ `--install` 输出的 STATUS 行（swap leg 有 "staged via swap install"）+ 落地现场 mtime/md5。
- **验证**: tail install 输出找 STATUS + `ls` 落地物对账。
- **禁止**: 拿 install_manifest 当 install 全量证据。


## PIT-241: Dockerfile 全局 ARG 必须在首个 FROM 之前（FROM 插值盲区）(2026-11-19)

**症状**: `docker build -f Dockerfile.tree` 报 `ERROR: failed to solve: base name (${BUILDER_IMAGE}) should not be blank`——ARG 已声明且带默认值，FROM 仍取空。连错两次（先以为"ARG 放使用点之前即可"）。

**根因**: FROM 行插值只认**首个 FROM 之前**声明的全局 ARG；放在 `FROM scratch AS wrapcache` 哨兵之后的 ARG 不参与后续 FROM 插值（BuildKit 实测，dockerfile2llb 行为）。

**解法**: 全局 ARG（BUILDER_IMAGE/BRAND 等）一律置于文件头**所有 FROM 之前**；进 stage 内使用需在 stage 内重新 `ARG` 声明。

**验证**: `docker build --check -f <file> .` 无警告 + 实际构建 FROM 解析成功；`grep -n "^FROM\|^ARG" <file>` 确认全局 ARG 行号先于首个 FROM。

**禁止**: 把全局 ARG 放在两个 FROM 之间"靠近使用点"。

## PIT-242: compose `${VAR:?}` fail-fast 同样拦截 `docker compose config`(2026-11-19)

**症状**: CI/脚本里 `docker compose -f docker-compose.yml config --quiet` 校验直接报 `required variable TAG is missing a value` 退出——compose 文件本身语法没问题。docker.yml 校验步自 B3.4 引入 `${TAG:?}` 起潜在破损，数日后才暴露。

**根因**: `${VAR:?}` 插值发生在 config 解析期，变量未设即中止——它不只拦 `up`，也拦一切读取面的 `config`。

**解法**: 结构校验前喂哑变量（`TAG=ci MEDIASERVO_SFU_ANNOUNCED_IP=127.0.0.1 MEDIASERVO_ADMIN_PASSWORD=ci docker compose ... config --quiet`）或 `--env-file` 指向模板。

**验证**: 无变量跑 config rc≠0、带哑变量 rc=0，两者都符合预期才算理解到位。

## PIT-243: 编辑工具"save failed: unknown"可能是幽灵写入——盲重试产重复(2026-11-19)

**症状**: SearchReplace 对 PLAN.md 报 `save file failed, reason: unknown`，重试一次仍报错——实际两次都已落盘，§5b 出现同一长条目双份；另一文件（entrypoint.sh 头注）同款"失败"实已写入。

**根因**: 工具保存失败的报错与实际写入不原子对应（写盘成功但回执失败），错误不可作为"未写入"的证据。

**解法**: 报此错后**先取证再重试**：`grep -c "<新插入锚文本>" <file>`——>0 即已写入（去重/收尾），==0 才重试；大文件/长文本优先 python `open().write()` 原子重写绕开。

**验证**: 重试前必须留一条 grep 计数输出；提交前 `git diff` 查重复行对。

## PIT-244: 本地基像缺失时 FROM 退走 registry 镜像加速器 → 403 误导读(2026-11-19)

**症状**: `build image prod` 失败于 `failed to resolve source metadata for docker.io/library/msrtc-builder:v1 ... docker.xuanyuan.me ... 403 Forbidden`——像网络问题，实为本地 `msrtc-builder:v1` 已消失（去向未明，环境事件）。

**根因**: FROM 解析先查本地、缺失即按 daemon mirrors 走远端；本地专用基像（never pushed）在远端必然 403，报错误导读为"镜像源故障"。

**解法**: 树镜像构建前预检基像：`docker image inspect <brand>-builder:v1` 缺失则先 `build image dev`（层缓存热，秒级）再 prod。

**验证**: 构建脚本/人工先跑 inspect（rc=0）再 build。

## PIT-245: COPY 入口脚本 ≠ 接线——builder entry 自 B2 起 COPY 未 ENTRYPOINT(2026-11-19)

**症状**: `docker/builder/entrypoint.sh`（原 builder-entry.sh）被 COPY 进镜像却从未出现在 Config.Entrypoint——死资产数月未发现；dev up 侥幸可用是因为等价初始化（sshd host key/mkdir）在 build 期 RUN 里另做了一份。

**根因**: Dockerfile 写了 COPY+chmod 但漏了 `ENTRYPOINT`；CMD 直跑掩盖了缺接线（无报错、功能等价）。

**解法**: 任何镜像 COPY entry 脚本后必须显式 `ENTRYPOINT [...]`；接线后跑透传验证 `docker run --rm <img> echo ok` 期望原样输出。

**验证**: `docker inspect <img> --format '{{.Config.Entrypoint}}'` 非空 + 透传 echo 输出。

## PIT-246: 并行会话 git 礼仪——锁等待勿删、指针包含性验证(2026-11-19)

**症状**: 父仓提交撞 `index.lock: File exists`（并行会话正持锁）；另一刻我 staged 的指针被并行 bump 越过（其提交先落，指向我子仓提交之前的 rev）。

**解法**: ① 撞锁→sleep 重试，**绝不删他人锁**；② 提交前后各跑 `git -C <sub> merge-base --is-ancestor <mine> HEAD` 验包含性——指针被并行前进不慌，只要我的子仓提交是其祖先即无回退；混合 hunk 用 `git apply --cached --unidiff-zero` 只暂存自己的行。

**验证**: 提交后 ancestry 断言输出 ✓ 再收工。


## PIT-247: 管道尾命令吞退出码——cargo test | tail 把失败报成 RC=0 (2026-11-19)

**症状**: `cargo test ... | tail -45; echo RC=$?` 在编译失败时仍打印 `RC=0`——差点把红灯当绿灯。

**根因**: 管道退出码 = **最后一个命令**（tail）的状态；cargo 的 101 被丢弃。

**解法**: 用 `set -o pipefail` 包裹，或取 `${PIPESTATUS[0]}`；日志管线（`| tail` / `| tee`）一律套 pipefail。

**验证**: 故意造错跑一次，断言 `RC≠0`；正常路径断言 `RC=0`，双向都测才算懂。

## PIT-248: 既有 Rust 模块插入两连坑——fn 进 struct 体内 / test helper 重名 (2026-11-19)

**症状**: ① `resolve_allow_dev_enroll` 被插进 `pub struct ServerConfig` 字段之间（struct 内不允许 fn 定义）；② 新加 `dev_registry` 测试 helper 与既有 :686 同名 → `E0428 the name dev_registry is defined multiple times`。同轮两连，根因同类。

**根因**: 用字段/相邻项做锚点插入，没先 grep 目标符号与模块边界；锚点错误时 python/SearchReplace 可能静默 no-op 或落到错误层级。

**解法**: 插入前必做两查：`grep -n "fn <新名>" <file>`（防重名）+ `grep -n "pub struct\|^}" <file>`（对齐 struct 闭合/模块边界）；脚本替换用 `assert old in s`（锚错立即炸，不静默）。插入后先读 diff 再编译。

**验证**: `grep -c "fn <name>"` == 预期数；`cargo check` 通过。

## PIT-249: slim 镜像内验证二进制字符串——`strings` 不在，空输出≠不存在 (2026-11-19)

**症状**: 在 bookworm-slim 容器里 `strings <bin> | grep -c "<串>"` 返回 0，误以为镜像未含新串；实际 `strings`（binutils）未安装，stderr 被 2>/dev/null 吞掉。

**根因**: slim/scratch 镜像默认无 binutils；空输出被当成"串不存在"。

**解法**: 用 `grep -a`（按文本读二进制）直接计数；先 `command -v strings` 确认工具在（参见 PIT 二进制验证先例 :1602）。

**验证**: `grep -ac "<串>" <bin>` 结果与源码预期一致；无 2>/dev/null 掩盖错误。

## PIT-250: compose 交付集演练三坑——项目名/-p、缺 .env、/tmp 只读 (2026-11-19)

**症状**: ① `COMPOSE_PROJECT_NAME=<名>` 不生效，容器仍是 `<name:>-server-1`；② 产物集目录只有 `.env.example`，`--env-file .env up` 静默失败（容器没起）；③ 沙箱内 `cp /tmp/x.bak` 报 `Read-only file system`。

**根因**: ① compose v2 项目名优先级——`-p` 旗标最高，`COMPOSE_PROJECT_NAME` ≠ 覆盖 compose 顶层 `name:`（本次实测 name: 生效）；② 产物集不含 `.env`（模板叫 .env.example）；③ 本宿主沙箱只允许写工作区。

**解法**: 演练一律 `docker compose -p <隔离名> --env-file .env up -d`，且先 `cp .env.example .env` 并填值（在**沙目录**做，勿污染交付目录）；临时备份/日志写工作区 `.cache/`，不写 `/tmp`。

**验证**: `docker ps` 见 `<隔离名>-server-1`；`docker inspect` 挂载/健康符合预期；脚本备份路径在 `.cache/`。

## PIT-251: 停原生实例遇 upgrade residue 时停“守护”而非“app” (2026-11-19)

**症状**: `msrtc-server stop` 报 `pid … (deleted) [!] upgrade residue (exe deleted)` 且 `stopped 0 processes`；手动 kill app 后 oxmgr 的 restart=always 秒拉新 app（PID 变化），端口不释。

**根因**: 二进制被重建覆盖后运行中 exe 为 deleted，实例 CLI 的归因纪律拒杀认不准的进程；app 由 oxmgr 守护托管，杀 app 必然被重启拉起。

**解法**: 找到持有该实例的守护（`tr '\0' '\n' < /proc/<daemon>/environ | grep OXMGR_HOME` 对齐实例树），对它 `kill -INT`（守护优雅停 app 后退出）；再核对 `ss -ltnup` 端口释放。空转无端口旧守护可另清。

**验证**: `ss -ltnup | grep -E ':(8080|9800|20000)\b'` 为空；`pgrep -af "oxmgr daemon|caddy run|msrtc-server run"` 无该实例残留。

## PIT-252: 双品牌交付面各有一套镜像——smoke 金丝雀在 mediaservo 面 (2026-11-19/20)

**症状**: psk-bootstrap-env 冒烟两断言红：Config.Env 明明带着 MEDIASERVO_PSK（正控 OK），init 却两次都生成随机 64-hex；而 msrtc 品牌手动栈与镜像内直接 init 均能钉住。

**根因**: `./msrtc.sh build image prod` 只重建 **msrtc** 品牌镜像；e2e-prod-smoke 默认跑 **mediaservo** 品牌面（输出实证 `/opt/mediaservo/`）——那边的 `mediaservo-server:<tag>` 还是旧镜像（无 bootstrap 代码）。此前 manual-polish/EXPOSE 各轮同样只重建 msrtc 面，mediaservo tar 一直包着旧镜像（随包手册新、镜像内手册旧的内部漂移）。

**解法**: 交付面任何镜像内容变更（Rust/入口/烤入手册/EXPOSE）后，**双品牌各自 `build image prod`**（父壳 msrtc.sh + 子仓 mediaservo.sh），再各自 `package image`；判定哪个面在跑看容器路径 `/opt/<brand>/` 或 PID1 cmdline。冒烟=mediaservo 面金丝雀，天然兜底。

**验证**: mediaservo 面重建（315s）后全链冒烟 PASS（PSK 三断言+正控+scrub 全绿）；两品牌 tar 的镜像内 grep 均含新串。

## PIT-253: 转述的"已验证事实"换机/换版本必须重测——命令名都会变 (2026-11-25)

**症状**: 任务书以"实测事实"给出 playwright 安装命令 `install-browser chromium`，本机照抄执行报 `error: unknown command 'install-browser'`。

**根因**: 事实来自另一会话的另一版本（0.0.82 → playwright 1.64-alpha），CLI 命令面是 `install [options] [browser...]`；"已验证"只对来源环境成立。

**解法**: 任何来自转述的命令，先跑其 `--help` 核对命令面与参数形态，再接线；命令名/旗标进断言（测试里钉 `install`，钉死 `--browser/--headless` 不进 args）。

**验证**: `node <pin>/node_modules/playwright-core/cli.js --help | grep -E '^  (install|install-deps)'` 输出 `install [options] [browser...]`，无 `install-browser`；`python3 -m unittest scripts.agents.test_mcp_browser` 的 RegistryTests 钉注册表形状。

## PIT-254: 长任务（下载/安装）输出不得 pipe 到 head/tail——SIGPIPE 会杀进程 (2026-11-25)

**症状**: 187MB 浏览器下载跑到 70% 突然终止（rc=1），缓存里没有产物；命令形如 `node cli.js install chromium 2>&1 | head -10`。

**根因**: `head` 读够行数即关管道，写端收到 SIGPIPE 终止——进度条输出恰好每行都写，第 10 行后整进程被杀。

**解法**: 长任务一律 `> /tmp/x.log 2>&1 &`（或 nohup）后台跑 + 轮询 `tail -2` 与产物存在性；判完成看退出码/产物，不看输出行数。

**验证**: 下载后 `ls ~/.cache/ms-playwright/ | grep chromium-<rev>` 存在且 `du -sh` 为实测量级（本机 394M）；轮询命令只用 `tail` 读文件，不接在被跑进程的管道上。

## PIT-255: `node --check` 只验语法——ESM 顶层调用早于 const 初始化（TDZ）是运行时错 (2026-11-25)

**症状**: `mcp-serve.mjs` 顶层 `spawnNpm()` 调用引用了文件后部声明的 `const RECORD_PATH`；`node --check` 通过，真跑报 `ReferenceError: Cannot access 'RECORD_PATH' before initialization`。

**根因**: `const/let` 有暂时性死区（TDZ），函数声明会提升但 const 不会；语法检查不执行代码，抓不到。

**解法**: 常量声明统一提到模块顶部（import 之后、任何顶层调用之前）；改完 ESM **必须真跑一次入口**（launcher/probe），不能只 --check。

**验证**: `bash scripts/agents/mcp-launch.sh local-playwright` 3 秒内无 `ReferenceError`；`python3 scripts/agents/mcp_probe.py` 出 `PROBE OK`。

## PIT-256: 浏览器二进制安装与系统依赖安装是两件事——unsupported host 走 platform override，不追 deps (2026-11-25)

**症状**: `playwright install chromium`（无 --with-deps）在 ubuntu20.04 报 `Playwright does not support chromium on ubuntu20.04-x64`；加 `--with-deps` 同样被拒且要 sudo apt。

**根因**: Playwright 对掉出支持面的 OS 拒装"官方支持"路径；但 `PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu22.04-x64` 会让安装器下载**同一 pin 构建**的 fallback（CfT，本机 154.0.8037.0 / chromium-1246），该构建真能启动——系统级 lib 依赖由宿主已有环境满足，不需要 playwright 的 apt 安装。

**解法**: 安装逻辑分两段：浏览器二进制（override + 自家安装器 + 自家 CDN/缓存）+ 系统依赖（缺时才 install-deps，且视为 OS 运维面，不阻塞 setup）。unsupported 判据走 override 默认值，env 可覆写。

**验证**: `PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu22.04-x64 node <pin>/node_modules/playwright-core/cli.js install chromium` rc=0 且缓存出现 pin 对应 rev；`python3 -c "from playwright-core 启动 about:blank"` → `LAUNCH_OK`（真启动，非 --version）。

## PIT-257: 验收负证明用环境覆盖模拟缺失——不移动真实缓存，才可重复 (2026-11-25)

**症状**: 负证明（"记录缺失/缓存缺失必须红"）若靠 `mv` 真实缓存 + 事后恢复，任何中断都破坏环境，且难进自动化。

**根因**: 被测读取面是 `HOME`（缓存路径）与记录文件；二者都可用环境变量/临时文件替换，无需动真身。

**解法**: 负证明统一用：① 记录文件 = 备份→写空→恢复（try/finally）；② 缓存缺失 = 子进程 `HOME=<空临时目录>`（gate 读的正是 `~/.cache/ms-playwright`）。断言"红"的判据写进脚本，可反复跑。

**验证**: `python3 scripts/agents/mcp_selftest.py` 的 8n/9n 组即此形态：14/14 PASS，连跑两次不改环境。

## PIT-258: 经 shell heredoc 内嵌 Python 改文件，转义会写进字面量——改完必看首行 (2026-11-25)

**症状**: 用 heredoc 跑 Python 在文件头插入声明，写入后文件首行出现字面 `\n` 串（整段声明挤成一行），markdown 结构坏。

**根因**: heredoc 与 Python 字符串双层转义叠加，`"\\n".join(...)` 在 shell 层已折算，Python 收到的是字面 `\n`。

**解法**: 文件头/结构化插入优先用编辑器替换工具（非 heredoc）；确需 heredoc 时，写完立刻 `head -3 <file>` 验收形态（应见真实换行与预期行数），发现字面 `\n` 立即修。

**验证**: `head -3 .agents/rules/common/code-review.md` 显示标题与引用块各自成行；`grep -cF '\\n' <file>` 为 0（字面反斜杠 n 不得出现）。

## PIT-259: 批量替换脚本必须 fail-loud——只 print miss 会把"部分失败"当成功 (2026-11-26)

**症状**: 补丁脚本用 `rep()` 收集未命中项但只打印，继续写盘；结果 `renderFleetStrip()` 调用残留（函数已被重命名删除），页面一进 devices 就抛错，直到跑 `node --check`/手工 grep 才发现；另有 CSS 注入因 `.tbl-wrap{` 出现两次静默跳过。

**根因**: 脚本把"锚点没找到"当成可忽略警告；多锚点批量替换天然存在部分成功，静默继续会把残缺状态写进文件。

**解法**: 每个锚点 `assert count==1`（或在末尾 `sys.exit(1 if miss else 0)`）；写完立刻跑目标语言语法检查（JS: 抽取 `<script>` 逐段 `node --check`）与"旧符号应为 0"的 grep。

**验证**: `python3 <patch>.py` 退出码 0 且输出 `miss: []`；`grep -c 'renderFleetStrip' <file>` = 0；`node --check` rc=0。

## PIT-260: re-render 后旧 DOM 引用失效——断言跨渲染持节点会读到陈旧属性 (2026-11-26)

**症状**: 筛选条断言先取 `var sig=document.querySelector('#devHealthChips button[data-h=signal]')`，点击后组件重渲染，第二次读 `sig.getAttribute('aria-pressed')` 得到旧值 false（节点已 detached），断言误红。

**根因**: 列表/计数条每次渲染整块 `innerHTML`，旧节点被替换；JS 变量仍指向 detached 节点，属性停留在生成时。

**解法**: 断言/脚本每一步都重新 `querySelector`（不跨 render 持有节点）；需要"点击两次"时第二次也重新查。

**验证**: 断言内出现 `document.querySelector` 次数 ≥ 交互次数；全量跑该 case 绿且截图行为一致（MCP 复核 aria-pressed=true）。

## PIT-261: 改名/换默认值类决策必须"反例词 grep 归零"，不是改正文就算完 (2026-11-26)

**症状**: D77 把"权威包"从 broadsheet 改为 mediaservo，正文多数改了，但 P3-6（本身就是"权威措辞钉死"任务）、断言 #12、红线 12、§9 回滚、T2 行仍写 broadsheet，共 9 处；四席复审据此判 CRITICAL。

**根因**: 手工逐句改 + 只改"显眼段落"；旧词散落在表格单元格、断言判据、回滚步骤等短句里。

**解法**: 改名类改动固定三步：① `grep -n '<旧词>'` 出全量清单（含表格/判据/步骤）；② 逐条勾销；③ 改完再 grep 一次要求**只剩历史注记**（版本历史/改判注记可留）；把该 grep 写进 PR 清单。

**验证**: `grep -n '权威.*broadsheet\|回落 broadsheet\|默认 broadsheet' PLAN.md` = 0；`grep -c 'mediaservo' PLAN.md` ≥ 覆盖处数。

## PIT-262: 计划的"合计人日"必须等于分项加总——手写区间会自相矛盾 (2026-11-26)

**症状**: 同一份计划 §8 分项 3–4 / 6.5–8.5 / 4.5–5.5 / 2.5–3.5（加总 16.5–21.5），合计却写 30–41，D77 注记又写 30–40；被证据席逐格相加抓出。

**根因**: 合计在扩范围时"手感上修"，分项没跟着重算；三处数字无脚本校验。

**解法**: 分项与合计由同一脚本生成/校验（解析表格数字求和比对）；改范围时先改分项再让合计自动等于和。

**验证**: `python3 - <<'PY'` 读 §8 表格求和，与"合计"行相等；不等即红。

## PIT-263: 筛选类断言不能用"非空"当通过条件——0 行是合法结果 (2026-11-26)

**症状**: 健康筛选（Signal lost）断言 `rows.length>0 && rows.length<=before`；当前数据下恰好 0 行，功能正确但断言红。

**根因**: 把"有匹配"当默认预期；筛选结果集合本可为空（且空态正是要验的）。

**解法**: 断言写成"子集 + 单调性 + 状态位"：`after.length<=before.length`、每行都满足条件、chip `aria-pressed=true`；另配一条"Clear 后恢复"断言覆盖非空路径。

**验证**: 该 case 在"0 匹配"与"有匹配"两种注入下都绿（可用 devtools sim 或状态注入切换）。

## PIT-264: 内嵌 JS 的补丁脚本先过 py_compile——引号/反引号会连环炸 (2026-11-26)

**症状**: heredoc 里写 Python，用单引号包 JS 片段（`$('#devBody')`）未转义 → `SyntaxError: invalid syntax`，同一行反复两次；另有反引号模板串导致二次失败。

**根因**: shell heredoc + Python 字符串 + JS 引号三层嵌套；单引号字符串里出现 `'` 直接截断。

**解法**: 补丁写成独立 `.py` 文件；JS 片段统一用双引号 Python 字符串（内部 `'` 无需转义），避免在 Python 字符串里放反引号；写完先 `python3 -m py_compile`。

**验证**: `python3 -m py_compile <patch>.py` rc=0，再执行。

## PIT-265: 相对路径脚本必须绑定工作目录——从父仓根跑子仓脚本必 FileNotFoundError (2026-11-26)

**症状**: 补丁脚本用 `docs/ui/prototypes/...` 相对路径，实际从父仓根执行 → `FileNotFoundError`；同一脚本在子仓目录执行才成功。

**根因**: 相对路径依赖 cwd，而调用方（父仓/子仓/CI）不固定。

**解法**: 脚本内 `os.chdir(ROOT)` 或全部用绝对路径；并在首行打印 `os.getcwd()` 便于诊断。

**验证**: 分别在父仓根与子仓目录各跑一次，均 rc=0。

## PIT-266: 开新轮次前先取 N-编号全局最大值——N-32 已被占用，误用即撞号 (2026-11-26)

**症状**: 把"Fleet 退役+筛选条"记为 N-32，实际 N-32 已是监控页头收窄（v1.124），N-33..N-37 也已用；文档里出现两个 N-32。

**根因**: 凭记忆续号，未查计划正文与 CHANGELOG 的最大 N 号。

**解法**: 开轮前 `grep -o 'N-[0-9]\+' docs/plans/web-portal-ui/PLAN.md | sort -t- -k2 -n | tail -1` 取最大值 +1；同笔在 PLAN/CHANGELOG 两处一致。

**验证**: `grep -o 'N-[0-9]\+' PLAN.md | sort | uniq -d` 为空（无重号）。

## PIT-267: 端口被残留 harness 占用 / Firefox profile 锁 → ECONNREFUSED 或整跑挂起，先清场再跑 (2026-11-26)

**症状**: 一次 `timeout 700` 跑到 rc=124 且无输出；或日志首行 `ECONNREFUSED 127.0.0.1:8201`；`pgrep -af ui-harness` 能看到上一次被取消的进程仍占端口/profile。

**根因**: 被中断的运行不会释放 marionette 端口与 `.cache/tmp/ffprof` 的 `parent.lock`；下一次启动连不上或等待锁。

**解法**: 跑前 `pkill -f ui-harness.mjs`，删 `.cache/tmp/ffprof/parent.lock`（必要时换 `HARNESS_PORT`）；批量跑用 2–3 次重试循环，日志出现 ECONNREFUSED 才重试。

**验证**: `pgrep -af ui-harness` 无输出；随后单 case `H9ONLY=<case>` 5–7s 内 `HARNESS ALL GREEN`。

## PIT-268: bridge 强制 PATH 前缀 → 系统旧工具胜出，新版被挡住 (2026-12-03)
- **症状**: `./mediaservo.sh build bindings` 在 Ubuntu 20.04 上报
  `CMake 3.24 or higher is required. You are running version 3.16.3`，
  紧接着 `Error: mediaservo-framebus-stats missing ... after auto-build (G4)`，
  整个 bindings 构建被 `set -e` 杀掉。而同一台机器上 `/usr/local/bin/cmake` 是 3.31.12、
  pixi 环境里是 3.31.8，**两个都够用**。
- **根因**: `_ms_bridge_env()` 输出 `PATH=/usr/bin:$sp`，把 `/usr/bin` 强行插到最前。
  宿主 PATH 本身把 `/usr/local/bin`（第 16 位）排在 `/usr/bin`（第 18 位）之前——FHS 惯例。
  这个前缀把惯例反转，于是解析到发行版的 3.16.3。
  **bridge 的本职只是隔离 conda/pixi 污染，不该决定系统工具优先级。**
- **加重因素**: 这个问题只在「发行版 cmake 太旧」的机器上暴露。远程 CI 用 `ubuntu-latest`
  + `apt install cmake`（Ubuntu 24.04 → 3.28+），所以 CI 全程绿灯，缺陷从未被发现。
- **解法**: 去掉固定目录前缀，`PATH=$sp`（空时用 `PATH=/usr/local/bin:/usr/bin:/bin`）。
  `_ms_scrubbed_path()` 的 `.pixi/envs` 剔除逻辑保持不变。
- **验证**: `env PATH="$(_ms_scrubbed_path)" bash -c 'command -v cmake; cmake --version'`
  应命中宿主期望版本；`./mediaservo.sh build:deploy bindings` 应 rc=0。
- **连带教训**: 修好后 FrameBus 工具与 SDL3 都自动构建成功，**原本看似独立的
  `_ms_ensure_viewer` + `set -e` 致命性问题并未触发**——说明先修根因能顺带消掉一批下游症状，
  不要在根因未清时逐个打靶。
- **同族**: 与父仓 PIT-273（引用数值前核对主语）无关，但与「CI 环境恰好掩盖了缺陷」同型。

## PIT-269: conda 注入 MESON_ARGS → mediasoup-sys 重复 buildtype；换 meson 版本后旧 build 目录也会炸 (2026-12-03)
- **症状**: 三种形态依次出现——① `Got argument buildtype as both -Dbuildtype and --buildtype. Pick one.`；清目录后 ② `Build directory has been generated with Meson version 1.11.2, incompatible with the current version 1.12.0`；再清后 ③ `ERROR: Could not detect Ninja v1.8.2 or newer`。
- **根因**: pixi 的 conda gcc 激活脚本导出 `MESON_ARGS=-Dbuildtype=release`；`mediasoup-sys` 的 `tasks.py` 把它与自己的 `--buildtype=<MEDIASOUP_BUILDTYPE>` 一起拼进 `meson setup`。入口脚本（`mediaservo.sh:768` 的 `env -u`、`all-gates.sh:12` 的 `unset`）已经处理，但裸 `cargo` / IDE / `pixi run cargo` 不经过它们。第二个报错是旧 `target/` 里跨 meson 版本的 build 目录残留。
- **解法**: `.cargo/config.toml` 的 `[env]` 同时清空 **`MESON` 和 `MESON_ARGS`**（都 `force = true`；空串在 `tasks.py` 的 `os.getenv(...) or ...` 与 `if os.getenv(...)` 里等价于未设置）。只清 `MESON_ARGS` 会留下 conda 的 meson 1.12：`tasks.py:118` 看到 `$MESON` 存在就跳过 pip 安装，却仍把 `NINJA` 指向 `{PIP_MESON_NINJA_DIR}/bin/ninja`（不存在）→ 形态③。环境升级换了 meson 版本后还要 `rm -rf target/debug/build/mediasoup-sys-*/out`。
- **验证**: `pixi run cargo check -p mediaservo-server` 通过（1m13s）；`pixi run cargo check --workspace` 通过（3m51s，0 error）；`clippy --workspace -- -D warnings` 通过（先修了 webrtc_sys 的 `map_or`/嵌套 if 与 host 的 `while let` 两处 1.97 新 lint）；`cargo test --workspace --lib` 通过（15 个 test binary 全绿，0 failed）。
- **禁止**: 用裸 `cargo` 的失败判断“仓库编译坏了”（先看是否走了 pixi/入口脚本）；遇到 meson 版本冲突时不要 `--reconfigure`，直接清掉 `mediasoup-sys-*/out`。

## PIT-270: 脚本化批量改动的“假成功”——锚点不匹配/断言被吞，文件其实没变 (2026-12-03)
- **症状**: 连续三次用 python 脚本改 `targets.json` 与 `.gitignore`，脚本“跑完、无报错”，但文件原样；后面 `grep -c` 才发现那一行还在。
- **根因**: ① 断言/`s.index()` 在 heredoc 里抛异常，但宿主只回传 stdout，stderr 被吞，看起来像成功；② 同一语义在父仓/子仓是两种布局（父仓 `generated` 是单行数组，子仓是逐行数组），行级锚点只在其中一种里存在；③ 锚点少了前导点号（`"opencode/..."` vs `".opencode/..."`），`count==1` 从未成立。
- **解法**: 改完立刻**换一个命令回读**（`grep -c`、`json.load` 打印实际值），不以“脚本无输出”当成功；下手前先 `grep -n` 探一次真实文本与布局；结构化 JSON 优先 `json.load` → 改 → `json.dump`（容忍重新排版），否则按该文件实际布局处理。
- **验证**: 独立命令断言旧值消失、新值存在；JSON 另跑一次 `python -c 'json.load(open(p))'` 确认可解析。
- **禁止**: 拿“退出码 0”当编辑成功的证据；一个 heredoc 里连改多文件却不逐项回读。

## PIT-271: 周期信号探针只采前 N 帧 → 假阴性 (2026-12-03)
- **症状**: 原生接收侧探 `abs-capture-time`，前 5 帧 `CaptureTime()` 全 none，几乎误判"libwebrtc 不填充"。
- **根因**: 该扩展按规范**周期发送**（~1/s），不是每帧带；前 N 帧恰好都没带扩展 → 采样假象。
- **解法**: 周期信号要**扫足够多帧并计数命中**（本次扫 450 帧统计 capture/header/offset 非零次数），而非打前几条就下结论。配合 SDP extmap dump 分清"没协商"与"没填充"。
- **验证**: `MEDIASERVO_CAPTURE_TIME_PROBE=1` 扫 450 帧 `summary frames=450 capture=0 header=0 offset=0` + offer/answer 都带 extmap:5 → 定性"协商成功但接收侧不填充"。
- **禁止**: 用前 N 帧的阴性结果给周期信号下"不可用"结论。

## PIT-272: 有界通道 + 读前 sleep 注入延迟 → 积压累积假 shift (2026-12-03)
- **症状**: 闭环延迟例子注入 100ms，实测 shift 跑到 389ms（应 ~100）。
- **根因**: 在 `frames.recv()` 后、读前 `sleep(inject)`，有界 mpsc 通道在 sleep 期间积压，每帧排队延迟累积 → 越读越旧。
- **解法**: 用**延迟队列**：每帧 `due = 到达时刻 + inject`，到点释放（`while front.due <= now`）， recv 循环不阻塞。每帧延迟恒为 inject、不累积。
- **验证**: 注入 100ms → e2e p50 移位 100–103ms（±10）；attempts 不塌陷。
- **禁止**: 用"读前 sleep"在有界通道上模拟恒定延迟。

## PIT-273: 最近邻时间配对抵消注入证伪 (2026-12-03)
- **症状**: Web 包尾路线 LAT 注入 100ms 后 p50 不变（假阴性），证伪失败。
- **根因**: 交付时刻与采集戳用**最近邻时间**配对——延迟后的交付被配到**另一帧**的采集戳，差值抵消。
- **解法**: 用**流属性锚点**配对：`ts_us = (1000/90)·rtp + b`，按帧序对齐 k 使 `var(ts−a·rtp)` 最小，逐帧配同一帧。b 与注入无关（跨基线/注入一致）。
- **验证**: 锚点 b 基线/注入完全相同；注入 100ms → LAT shift 100.6ms。
- **禁止**: 用时间最近邻给"采集→交付"配对做延迟证伪。

## PIT-274: SFU simulcast 交付最低层；烧字/测试分辨率须 == 交付层 (2026-12-03)
- **症状**: 原生烧毫秒字 1280×720 推流，收端字形读回 decode_rate=0。
- **根因**: mediasoup simulcast 默认交付**最低层 320×180**，1280 上烧的 6×10 字缩到 ~1.5px 不可读。
- **解法**: 烧字/像素级测试的**源分辨率须等于收端实际交付层**（本次定 320×180）；或显式选层。读回前先看 `frame.width/height`。
- **验证**: 320×180 烧字==交付 → decode_rate 1.0；`[clock-debug] w=320 h=180`。
- **禁止**: 假设收端分辨率==推流分辨率（simulcast 会降层）。

## PIT-275: 探针/MSTP 生命周期误绑 metrics tick 重置 (2026-12-03)
- **症状**: Web LAT 恒 `—`，诊断 `mstp=0`（MSTP 收不到帧）。
- **根因**: `startMetrics()` 开头调 `stopMetrics()`，而 stopMetrics 里取消了刚在 `attachMstp` 启动的 reader → MSTP 立即被杀。
- **解法**: 资源（MSTP/探针）生命周期**与 metrics tick 重置解耦**：独立 `teardownProbe()`，只在 stream swap/reconnect/close 调用，不在 stopMetrics。
- **验证**: 解耦后 mstp=239、产品 LAT=12ms。
- **禁止**: 把长生命周期资源的清理放进会被频繁调用的 metrics 重置路径。

## PIT-276: 共享预算 acquire/release 须按 owner 配平 (2026-12-03)
- **症状**: 复审发现多 producer/reconnect 后探针预算泄漏 → 全 tile 永久 `—`。
- **根因**: 每个 video producer 都 `acquire` 预算槽，但 `probeSlotHeld` 是单 bool、close 只 release 一次；restartStream 不释放 → active 只增不减。
- **解法**: **每 owner（客户端）一槽**：acquire 加 `!held` 守卫；`teardownProbe()` 在 restartStream/close 释放，acquire/release 按 owner 配平。
- **验证**: 9 路全墙 8 探针+1 `—`（maxSlots=8 精确）；reconnect 路径释放后再 acquire。
- **禁止**: 多实例共享计数预算却按单 bool 释放。

## PIT-277: “默认开” tracing 日志仍被 RUST_LOG 过滤 (2026-12-03)
- **症状**: 延迟日志改"默认开"后，裸跑（无 RUST_LOG）仍看不到日志。
- **根因**: `tracing::info!` 受 subscriber 过滤；`EnvFilter::from_default_env()` 无 RUST_LOG 时默认 ERROR → info 被吞。"默认开门"≠"默认捕获"。
- **解法**: 要恒捕获的字段日志走 **stderr（`eprintln!`）**，不依赖 tracing 过滤；opt-out 用独立 env（`MEDIASERVO_LATENCY_LOG=0`）。
- **验证**: 无任何 env/RUST_LOG → stderr 直出 JSON；`=0` → 0 条。
- **禁止**: 把"必须被采集"的日志只挂在 info 级 tracing 上。

## PIT-278: web insertable-streams LAT 在 insecure context 静默失效；localhost 同机 lab 双重掩盖 (2026-12-03)
- **症状**: 部署 monitor（caddy 纯 HTTP `:8080`，Mac 浏览器访问 `http://<LAN IP>:8080/monitor`）**所有 tile LAT `—`**，但 FPS/BIT/JIT/RTT/DEC/LOSS 全正常；lab（`127.0.0.1`）同一份 bundle LAT 12–48ms 正常。
- **根因**: web LAT 依赖两个"读原始媒体帧"的浏览器 API——insertable streams（`encodedInsertableStreams`/`RTCRtpScriptTransform` 剥 LKTS 包尾）+ `MediaStreamTrackProcessor`（解码交付）。浏览器把这类 API 限定 **secure context**（HTTPS / localhost 回环豁免 / file://）。`http://<LAN IP>` = insecure → Chromium 拒绝 `encodedInsertableStreams` → mediasoup-client `new RTCPeerConnection({...})` 抛错 → sfu-client restartStream 捕获为 `device not supported`（console ×25）→ 探针根本没启动 → `trailerFrames`/`mstpSamples` 空 → `e2eValid` 不置 true → LAT `—`。`getStats` 是聚合统计、不拿原始帧，不受限 → 其它格正常。**lab 全跑 127.0.0.1（回环=secure）+ 浏览器与发端同机（无跨机 skew）→ 双重掩盖**。
- **解法**: 部署侧上 HTTPS（caddy `tls internal` 自签需信任 / 正式域名自动 TLS）或访问走 localhost 隧道（`ssh -L`）；产品侧 insecure context 时 LAT 格给"需 HTTPS"提示而非静默 `—`（**挂账待修**）。**native SDK 不受此限**：走 webrtc_sys C++ libwebrtc 包层 `new_packet_trailer_receiver`（on_track）读包尾 → `fold_e2e_sample` → QoE，非浏览器 JS、无 secure context 概念（qoe_probe 实测 e2e=15–16ms valid）。
- **验证**: 同部署实例 A/B **只换 origin**：`http://192.168.2.125:8080` → `isSecureContext=false` + 10 路全 LAT `—` + console `device not supported`×25；`http://127.0.0.1:8080` → `isSecureContext=true` + LAT 40–48ms + 探针 `attached true`/`transform`/`first` 帧流。证据 `docs/plans/web-stat-latency/evidence/s8-securectx/`（ab-result.json + lan-console.json + 截图 + repro.cjs）。
- **禁止**: 用 localhost 同机 lab 的通过，给"浏览器原始帧测量"类功能下"部署可用"结论；须验真实部署 origin（secure context）+ 跨机时钟。
- **同族**: 跨机时钟 skew 是**第二坑**（LAT=收端墙钟−发端采集墙钟，`performance.timeOrigin` 桥接；裁决 23/D308，NTP/PTP）——修好 secure context 后才暴露；native fold 对负偏/absurd/陈旧置 `e2e_valid=false`。

## PIT-279: 完整性门把未实现生产者列入必需 → 成功路径恒不可达（SDK finalize web leg） (2026-12-05)
- **症状**: `package sdk`（全量）要 MANIFEST `complete=true`，但完整 `deploy sdk` 跑完仍 `complete=false`，报错却叫 "run full 'deploy sdk'"——死循环提示，全量打包永远被堵（只能 `--allow-dirty`）。
- **根因**: `_ms_sdk_finalize` 的 `required="native python node web"`（mediaservo.sh:957）含 web leg，但完整 deploy 循环只装 `native python node`（:1110），web 的 build/deploy 均 "not yet migrated (S2)" exit 1（:1034/:1111），且无任何路径写 web 分片（`_ms_sdk_write_manifest_shard` 仅 native/python/node，:1094/1101/1108）→ web 分片恒缺 → complete 恒 false。**必需列表含一个生产者未实现的项 = 门恒红、成功路径死锁**。
- **解法（2026-12-07 已裁定 A，见 D310）**: web 是纯 JS/TS 前端交付单元（`www/packages/*`，走 WS/REST，不链接 native 核心），移出 required——`required` 收为 **native/python/node**（链接核心三类）；web 保留 `--only web` 单独出包、不计入原生 SDK 完整度。通用原则：完整性/必需列表不得纳入**生产者未实现**或**产物类别不同**的项；报错提示须与可达路径一致（别叫用户跑一条修不好的命令）。
- **验证**: `sed -n '957p;1110,1111p' mediaservo.sh` 见 required 含 web 而 deploy 循环不含；`grep -n write_manifest_shard mediaservo.sh` 无 web 写入。修复后完整 deploy → MANIFEST complete=true。
- **禁止**: 完整性/必需列表纳入生产者尚 stub/未实现的项；门提示用户走一条恒失败的路。

## PIT-280: 追加记忆节漏登索引行 → MEMORY-INDEX 门红（rows≠sections），跨多轮累积 (2026-12-05)
- **症状**: `check_memory_index.py` 报 `conventions.md: index rows 59 != sections 64 (stale index)`——C67–C71 五节正文在、索引行缺。
- **根因**: 向带 memory-index 块的台账追加 `## C/PIT/D` 节时，只写正文未在同笔补 `| ID | 标题 |` 索引行；本会话三轮 harvest（C67/68、C69、C70/71）连续漏登，累积 5 行漂移。同轮 pitfalls/decisions 登了行（PIT-278/D309），conventions 漏——纪律不一致。门是**校验非生成**（check_memory_index.py docstring "never writes; regenerate an index with the same shape"），须手登行。
- **解法**: 追加记忆节＝正文 + 索引行**同一笔**；写完跑 `python3 scripts/agents/check_memory_index.py` 验 rows==sections。门计**所有** `^## ` 头（含非编号节，如 pitfalls `## 参见`），别用 `grep '^## PIT-'` 近似（会差 1）。
- **验证**: `python3 scripts/agents/check_memory_index.py` → `MEMORY-INDEX ✓ N indexed ledger(s) consistent`。
- **禁止**: 只追加正文不登索引行；以近似 grep 节数代替门的全头计数自验。

## PIT-281: `build:deploy <target> --brand` 被转给 deploy，而 deploy host/server 拒绝 --brand (2026-12-07)
- **症状**: `./msrtc.sh build:deploy host --brand msrtc` → cargo 构建成功，deploy 报 `deploy host: unexpected argument --brand` 退出 2。
- **根因**: `build:deploy` 把 `--brand` 无条件并进 `DEPLOY_FLAGS`（mediaservo.sh:2844），但只有 `deploy image` 解析 `--brand`；`deploy host`/`deploy server` 只认 `--prefix`/`--release`，其余一律 unexpected。品牌在 deploy 腿靠 **env `MEDIASERVO_BRAND`** 或从已装树派生（`*-agent` → brand）。
- **解法**: 传品牌走环境变量：`MEDIASERVO_BRAND=msrtc ./msrtc.sh build:deploy host`；不要给 build:deploy 追加 `--brand`。
- **验证**: `MEDIASERVO_BRAND=msrtc ./msrtc.sh build:deploy host` 成功且 `out/host/bin` 为 `msrtc-*`；加 `--brand` 则 deploy 报 unexpected。
- **禁止**: 假设 build:deploy 的 `--brand` 对所有 target 可用；只有 deploy image 吃 `--brand`。

## PIT-282: `deploy sdk` 的 complete 脏位取自 deploy 时 git 状态 → 先提交再 deploy (2026-12-07)
- **症状**: 改完代码/记忆后立刻 `deploy sdk`，`MANIFEST.json` 仍 `complete=false`，全量 `package sdk` 被拒（需 `--allow-dirty`）；树干净后重跑才 `complete=true`。
- **根因**: `_ms_sdk_write_manifest_shard` 用**运行 deploy 时**的 `git status --porcelain --untracked-files=no` 判 `source_dirty`；deploy 时若有未提交改动（哪怕只改了 memory/docs）→ 每 shard `source_dirty=true` → finalize `complete=false`。
- **解法**: 顺序固定为 **编辑 → 提交（子仓干净）→ `deploy sdk`（finalize 出 complete=true）→ `package sdk`**；或在干净树上只重跑 `deploy sdk` 再打包。
- **验证**: `git -C <子仓> status --porcelain` 为空时 `deploy sdk` → `MANIFEST.json complete=true`；非空时 `complete=false`。
- **禁止**: 有未提交改动时 deploy sdk 后判定"完整性门坏了"；先提交再看。

## PIT-283: host 发布包携带 build 机 identity.json → 站点 init 跳过、全站共用 device_id (2026-12-07)
- **症状**: `out/packages/msrtc-host-<ver>-*.tar.gz` 内含 `identity.json`（`{"device_id":"<build机 id>"}`，39B）及空 `run/`、`recordings/`；站点解包后 `init` 见 identity.json 已存在 → skip → 各站点继承同一个 build 机 device_id。
- **根因**: host 打包从已部署的 `out/host` 读整棵树（`_ms_cpack_stage_app` → cmake app-tree install），而 `out/host/identity.json` 是本机 deploy 时 `init` 生成的真身；打包未排除运行态。
- **解法（2026-12-07 已修 A）**：`cmake/pack-legs/host-legs.cmake.in` 在 staged `init` 后 `file(REMOVE "${_root}/identity.json")`，host 包不再含 build 机 identity.json（保留空 `run/logs`/`recordings` 目录与 etc/tokens）；站点 `init` 逐实例生成 device_id。已重打 host 包验证：无 identity.json、目录骨架与 etc 均在。
- **验证**: `tar tzf out/packages/msrtc-host-*-*.tar.gz | grep -E 'identity\.json|/recordings/|/run/'` 应为空（修复后）。
- **禁止**: 发布包携带构建机的身份/运行态文件；device_id 必须每实例唯一。

## PIT-284: 别用 install-over 语义断言"不清旧版本"；先读 cmake STALE_GLOB/keep-manifest 清扫 (2026-12-07)
- **症状**: 讨论 `deploy bindings` 会不会混版时，先断言"方案 A 仍会混（cmake install 不同名不删旧→累积）"，随后读代码发现相反，需当场更正。
- **根因**: 默认套用通用 `install` 的"同名覆盖、异名保留"语义；但本项目 `cmake/MediaServoBindings.cmake` 的 `polyorch_rust_install` 注册了 `STALE_GLOB "libmediaservo_*.so.[0-9]*"` keep-manifest 清扫——装新版前删掉不在本次 keep 集里的旧版本后缀 corpse。
- **解法**: 判定"某安装路径是否清旧/累积"前，先读该目标的 cmake install/pack 规则（`STALE_GLOB`/keep-manifest/sweep），不要从 install 通用语义推断。
- **验证**: `grep -n 'STALE_GLOB\|keep-manifest' cmake/*.cmake`；`deploy bindings` 后 `ls out/bindings/lib/*.so.0.1.*` 只应有一个版本。
- **禁止**: 未读清扫规则就下"会累积/会混版"结论并据此改设计。

## PIT-285: 子仓 pre-commit 的 agents sync 会重生成 AGENTS.md 但不会自动暂存 → 提交记忆后生成层留脏 (2026-12-07)
- **症状**: 提交 `.agents/memorys/*.md` 后 `git status` 仍显示 `M AGENTS.md`（生成层），父仓子模块显示 ` m`，需再补一笔提交。
- **根因**: 子仓 pre-commit 钩子跑 `agents sync/check`，`agents sync` 重写 `AGENTS.md` 的记忆摘要（如 status 摘要滚动），但钩子只改文件不 `git add`，新内容落在工作树未暂存。
- **解法**: 改完记忆源后，先手动 `./msrtc.sh agents sync`，再 `git add` **记忆源 + AGENTS.md** 一起提交；或提交后补一笔生成层提交再 bump 父仓指针。
- **验证**: 提交后 `git -C 3rdparty/MediaServo status --short` 应为空、`./msrtc.sh agents check` 绿。
- **禁止**: 只提交记忆源、把重新生成的 AGENTS.md 留在工作树（父仓 ` m` 脏，易被漏掉/误扫）。

## PIT-286: install(DIRECTORY) 依 mtime 跳过 -> 目的地比源新则头文件树冻结 (2026-12-08; 评审后更正根因)
- **症状**: `out/bindings/lib/*.so` 是新的，但 `out/bindings/include/mediaservo/*.hpp` 仍是旧版（新符号 0 命中、时间戳停在旧日期）；`deploy bindings` 每次"成功"却不更新头。
- **根因（实测，非推测）**: cmake 生成的 `cmake_install.cmake` 里 `file(INSTALL ... TYPE DIRECTORY)` 的跳过判据是 **mtime**：目的地文件比源新即打印 `Up-to-date` 而不复制。安装清单 `install_manifest.txt` 是**只写**产物（该脚本只有 `file(WRITE)`，没有任何读取它来规划安装）。故头冻结的真因是**目的地 mtime 被顶到源之上**（历史 `cp -a`/rsync 镜像或恢复的树），不是清单内容与 prefix 不符。
  - 反证：篡改清单指向别的 prefix 并同时更新源文件 -> 仍 `-- Installing: .../a.h` 写入新内容；只有把目的地 mtime 顶到源之上才出现 `Up-to-date`（本机 cmake 3.31.8 探针复现）。
- **解法**: 1) 真修：删目的地再装（`rm -rf <prefix>/include` 后重装最稳）或刷新目的地 mtime；2) 防御：`deploy bindings` 只删**清单单文件**（`rm -f build/presets/bindings/install_manifest.txt`，绝不 `rm -rf` 整个 build face）；3) 要检查就检查真正被 install 用的 `build/presets/bindings/install_manifest.txt`（不是 `deploy-bindings/`、`packages/bindings/` 那些别的 face）。
- **验证**: 把目的地 `link.hpp` 的 mtime 顶到源之上 -> 出现 `Up-to-date` 且内容不变；删目的地后重装 -> 内容更新。
- **禁止**: 1) 把"清单决定跳过"当机制写守卫（清单只写不读）；2) 为修此问题 `rm -rf` 整个 build face（连带删 CMakeCache，误伤且掩盖真因）；3) 在错的文件上做 prefix 比对（那些别的 face 清单与本次 install 无关）。

## PIT-287: 测试"测副本"而非生产实现 -> 改坏生产代码测试仍绿 (2026-12-08)
- **症状**: 两处测试都在**测试文件里重写一份**被测逻辑：①`attach_open` 的 Monitor 前缀谓词在测试中复制了一个 lambda；②节点 id 生成器在测试里复制了 `unique_id_probe()`。把生产实现改成固定 id / 改坏谓词，这些测试**依然全绿**，制造"已覆盖"的错觉。
- **根因**: 复制一份"看起来一样"的实现来断言，等于测试自己的副本；副本与生产各自演化，测试绿≠行为对。这是**假测试**，比没测试更危险。
- **解法**: 断言必须打到**生产入口**——① 用真实 `FrameBus::attach_open([t])` 的 `is_ok()`/`AclDenied` 做行为级断言；② 真建两个 bus 比较 `bus.node_id()`。宁可测试重一点（建 bus 需 SHM），也不要测副本。
- **验证**: `grep -n 'LOCAL_NODE_SEQ' crates/mediaservo-link/tests/attach_open.rs` 应无命中（生产符号不该出现在测试里）；故意把生产 id 改成常量 -> 该测试必须变红。
- **禁止**: 在测试里重写被测逻辑再做断言；用"我照抄了一份"来证明"实现是对的"。

## PIT-288: 未实测就写进记忆的"根因"会误导后人；写记忆前必须能复现 (2026-12-08)
- **症状**: 我把"cmake 比对 install_manifest 决定跳过"当作 PIT-286 根因写进记忆，还标注"已验证"。独立评审用 `cmake_install.cmake` 证伪：manifest 只有 `file(WRITE)`、**没有任何读取**；真正判据是 `install(DIRECTORY)` 的 **mtime**（目的地比源新 -> `Up-to-date`）。记忆里那条"已验证"是错的，会让下一个人照错机制写守卫。
- **根因**: 观察到"deploy 成功但头没更新"就**猜**了一个机制，并用一个**同义反复**的实验（篡改清单 + 恰好源也更新了）"证实"了猜测。没有做**能证伪**的对照（只改清单、不动 mtime）。
- **解法**: 写进记忆的根因必须带**可复现命令 + 反证**：先证明"A 不成立"（grep 证明 manifest 不被读），再证明"B 成立"（把 dest mtime 顶到 src 之上 -> 复现冻结），两条都过才写。发现写错要**立即更正记忆**（本会话已改）。
- **验证**: 记忆条目里应同时有"反证"和"正证"两段；`grep -n 'file(WRITE)' build/presets/bindings/cmake_install.cmake` 与 `grep -n 'file(READ' ...`（后者应为空）。
- **禁止**: 把"猜的机因"写成"已验证的根因"；用一个恰好也能通过的实验当证明（同义反复）。

## PIT-289: 用 python/heredoc 做多行替换易整段吞错；改后必须立即编译 (2026-12-08)
- **症状**: 本会话三次自伤：① 改 `link_discovery.h` 时 `oldString` 多带了 `typedef struct {`，替换后**吞掉了结构体头**，`f_d_bus_credential_t` 变成裸字段在函数体里；② 删测试 mirror helper 后留下**孤儿 doc comment**，编译报 `expected item after doc comment`；③ 第一次 python 替换因换行格式没匹配，`camera` 仍留在"应放行"列表，测试报 `should admit camera` 才抓到。
- **根因**: 多行文本替换（尤其含 `{`/`}`、doc comment、跨行数组）靠**肉眼对齐**；`assert old in s` 只能保证"锚点存在"，不能保证"锚点边界选对"（吞掉相邻结构）。改完不立刻编译，错误就攒着。
- **解法**: ① 多行替换的 `oldString` **只取待改的那几行**，不要把上下文结构一起框进去；② 改完**立即**跑最小验证（`cargo check -p <crate>` / `cc -fsyntax-only` / `bash -n`），不通过就 `git checkout -- <file>` 重来，不叠加修；③ 删除函数/块时，连带检查其上方 doc comment 与下方空行。
- **验证**: 每次多行替换后 `cargo check -p mediaservo-link`（或对应最小编译）必须通过；`git diff` 里不应出现无关的结构体/注释消失。
- **禁止**: 多行替换后不编译就继续下一步；发现结构被吞后"在上面再补一段"（应回滚重做）。

## PIT-303: ffmpeg-sys 的 native-lib 沿依赖边广播——required-features 挡不住 (2026-12-09；原误编为 PIT-290，与索引「编辑器缓冲区/gen」同号冲突，2026-12-10 重编号)
- **症状**: host 全部 9 个 bin 的 NEEDED 里出现 5 个 av 库，即使该 bin 的 av 符号引用为 0（readelf 实测 host-agent UND=0 但 NEEDED=5）。「每个 bin 都不该依赖 ffmpeg」的用户要求看似无解——cargo 层面没有任何开关能挡住。
- **根因**: ffmpeg-sys 的 build.rs 发 `cargo:rustc-link-lib`，该指令录入**依赖方 rlib 的元数据**；最终链接时 rustc **无条件**把整包 native libs 追加给 ld——不管 bin 自身是否引用。`required-features` 只控制 target 是否构建，**不控制**已构建 target 的 native-lib 集合。native-lib 的传播沿**依赖边**走，唯一的收窄手段是切边。
- **解法**: 依赖边分刀——deck 裸依赖（不带 feature），`backend-ffmpeg` 经 host 的 feature 转发，仅 host-recorder 的 `required-features` 引它。合法构建命令两条：裸包 / `--bin host-recorder --features backend-ffmpeg`；**任何 workspace 级 `--features` 都会整包连坐复发**（实测矩阵在案）。守卫 = `gate-ffmpeg-isolation.sh`（7+1+4 全矩阵 readelf 断言）。
- **验证**: `readelf -d target/debug/<bin> | grep -c 'NEEDED.*lib(av|sw)'`——7 bin=0、recorder=6、deck.so=7、field/client/link.so=0（基线 2026-12-09 实测；deck 首轮记 4 系陈旧部分闭包产物，复验轮更正为 7——含 avutil。教训：基线数字取自全量重建后的产物，别拿历史 target/ 残留当基线）。
- **禁止**: 以为 `required-features`/feature 开关能挡 native-lib 传播；bundle 清单手写（5 个的手写猜测漏 40+ 传递依赖——必须 ldd 闭包算）。

## PIT-296: CUDA_HOME 被 PATH 式冒号追加污染 → webrtc-sys 探针静默丢掉 NVIDIA 硬编腿 (2026-12-09)
- **症状**: 构建日志打 `cargo:warning=cuda.h not found; building without hardware accelerated video codec support for NVidia GPUs`，而机器上 CUDA 明明装着（`/usr/local/cuda*/include/cuda.h` 实测存在）；产物里 NVIDIA 编解码工厂代码完全不在（`strings -a` 命中 0）。
- **根因**: `~/.bashrc:121` 的 `export CUDA_HOME=$CUDA_HOME:/usr/local/cuda-11.4` 把单值变量当 PATH 追加（空值起手 + 反复 source → `:/usr/local/cuda-11.4:/usr/local/cuda-11.4`）；`vendor/webrtc-sys/build.rs` 把整串当**单一路径**拼 `include/cuda.h` → 探测失败 → 只打一行 warning 就跳过整条腿（11 个 nvidia 源 + `-DUSE_NVIDIA_VIDEO_CODEC=1`）。变量**未设**反而命中默认 `/usr/local/cuda`——脏值比不设更坏。
- **解法**: 探针按候选列表读——取第一个非空段，全空/未设回退默认（build.rs 13 增 4 删，2026-12-09 落地未提交）。用户机器的 `.bashrc` 那行属用户文件，未代改。
- **验证**: `grep 'cuda.h not found' target/debug/build/webrtc-sys/*/output` 归零；`nm target/debug/build/webrtc-sys/*/out/libwebrtcsys-cxx.a | grep -c NvEnc` >0（实测 541）；`strings -a target/debug/libmediaservo_field.so | grep -ciE 'nvidia|nvcuvid'` >0（实测 1682）。同轮实测 GCC14×CUDA11.4 头文件墙**未出现**（构建 RC=0）。
- **禁止**: 把 build script 的 `cargo:warning=... not found` 当事实——它是探测结论，可能被脏环境变量骗；只修自己机器的 bashrc 而不修探针（同类脏环境在别的机器/CI 复发，dGPU 机器会静默掉硬编）。

## PIT-297: dlopen 的依赖永不进 UND 符号——判"腿在不在"要看代码在场，不能用未定义符号计数否证 (2026-12-09)
- **症状**: 探针补丁落地并重编后，`nm -D --undefined-only libmediaservo_field.so | grep -cE 'cuInit|NvEnc|nvcuvid'` 仍是 0，差点据此判"腿没编进去"。
- **根因**: webrtc-sys 的 build.rs 明写 "libcuda and libnvcuvid are dlopened, so do not link them"——dlopen 的库既无 NEEDED 也无 UND 符号；用 UND 计数当判据在这个设计下**恒为 0**，与编没编无关。
- **解法**: 判据换成"代码在场"——静态库成员符号 / 产物字符串 / 运行时工厂日志三者任一。实测：cxx 静态库 541 个 nvidia 符号、产物 1682 条 nvidia 串、运行时 `NvidiaVideoDecoderFactory created without NVDEC support because the runtime library is unavailable.`（工厂已注册且 `IsSupported()` 在跑；本机 Jetson 无 libnvcuvid 故运行时不支持——编译在场 ≠ 运行时可用）。
- **验证**: 同一产物上两种判据必须一致——UND=0 且 strings>0 = dlopen 腿在场；只有 strings=0 才是真没编。
- **禁止**: 用 `nm -D --undefined-only` 的 0 计数否证一个 dlopen 依赖的在场；把"符号没引用"当"功能没编"。

## PIT-298: `cargo build -p mediaservo-field` 不产出 `libmediaservo_field.so`——那是 field-c 绑定的 cdylib (2026-12-09)
- **症状**: 改完 webrtc-sys 并 `cargo build -p mediaservo-field` 报 Finished，但 `target/debug/libmediaservo_field.so` 时间戳不动（停在 16:13）、查符号 0 命中 → 误判"没重链/补丁无效"，白跑多轮。
- **根因**: 顶层那个 `.so` 是 `bindings/c/mediaservo-field-c`（`crate-type = ["cdylib"]`）的产物；`crates/mediaservo-field` 只出 rlib。同名族但不是同一个包，cargo 不会因前者变化重链后者。
- **解法**: 先认领产物归属再断言——`grep -rn 'crate-type' bindings/c/*/Cargo.toml` 定位 cdylib 归属；重链用 `cargo build -p mediaservo-field-c`（实测 12.9s 出产物，nvidia 串 1682）。同族判据见 PIT-292（以干净重跑为准，别信截断输出）。
- **验证**: `stat -c %y target/debug/libmediaservo_field.so` 在 `-p mediaservo-field-c` 后必须更新；`ls -li` 可见它与 `deps/libmediaservo_field.so` 同 inode（硬链）。
- **禁止**: 拿"cargo 报 Finished + 时间戳没动"直接推"补丁没生效"——先证明你查的产物就是被改的那个包出的。

## PIT-299: cargo feature unification 跨 workspace 成员把 ffmpeg 拉回——`--bin` 不带 `-p` 就中招 (2026-12-09)
- **症状**: deck 禁用轮单包验证 recorder av NEEDED=0，但 `./msrtc.sh deploy host` 后 recorder 又变 av=6，部署树重新装满 av 闭包。
- **根因**: deploy 第二段用 `cargo build --bin host-recorder`（无 `-p`）。无 `-p` 时 cargo 在 **workspace 上下文**解析 feature；成员 `bindings/c/mediaservo-deck-c`（Cargo.toml:14）与 `bindings/node/rust/mediaservo-node`（Cargo.toml:18）都开 `mediaservo-deck/backend-ffmpeg`，feature unification 把它统一给 host-recorder。与 PIT-303（native-lib 沿依赖边广播）同构、一层之差：required-features 管 target 会不会被**构建**，unification 管它带哪些 feature 去**链接**。
- **解法**: 构建命令必带 `-p <package>`——`cargo build -p mediaservo-host --bin host-recorder`。段二已加 `-p mediaservo-host`（MediaServoDeployTargets.cmake）。
- **验证**: `cargo build --bin host-recorder` → `readelf -d target/debug/host-recorder | grep -c 'NEEDED.*lib(av|sw)'`=6；加 `-p mediaservo-host` → 0。gate-ffmpeg-isolation.sh 基线 recorder=0 守结果。
- **禁止**: 任何 `--bin`/`--features` 构建不带 `-p`；拿单包 `-p` 验证的 av=0 推断 deploy（可能无 `-p`）也干净。

## PIT-300: 手改 sync 管理的投影面必被下次 sync 覆盖——要改单一源 (2026-12-09)
- **症状**: 12-08 从 `.opencode/opencode.json` 删了 websearch 死条目并提交，19:02 它又回来（工作区被重写，撤销了清理）。
- **根因**: opencode.json 的 MCP 段是 agents sync **整段由单一源重写**的（cli.py B4-1：`disk["mcp"]` 完全由 `.agents/mcp.json` 算出，源外孤儿消失）。12-08 只删了投影面，没删源 `.agents/mcp.json`（仍含 websearch enabled:false）→ 任何 sync 都把它投影回来。手改一个 sync 管理的段 = 手改渲染输出，必被覆盖（chezmoi/nix home-manager 同纪律）。
- **解法**: 改源（子仓 `.agents/mcp.json` 删 websearch）→ re-sync（主仓 + 子仓各一次）→ 所有投影面一起掉。
- **验证**: `grep -c websearch` 源 mcp.json / 主仓 opencode.json / 子仓 opencode.json 三处均 0；删源后 sync 不再现。
- **禁止**: 手改 sync 管理的段（mcp/instructions/agents）来持久删除条目；只改投影不改源。改前先认该段是否 sync 管理（targets.json surfaces + cli.py 整段重写）。

## PIT-301: 跑二进制的探针要在它能启动的环境里跑——吞 stderr 把缺库误判成"外来二进制" (2026-12-09)
- **症状**: deploy 报 `Warning: ... version output anomalous — possible foreign byte-copy riding this deploy`，但二进制是本仓刚编的，并无外来拷贝。
- **根因**: mediaservo.sh 守卫跑 `mediaservo-host version` 时 shell 无 LD_LIBRARY_PATH → 解析到系统旧 libstdc++ → `version GLIBCXX_3.4.29 not found`（stderr）→ 守卫 `2>/dev/null` 吞掉 → stdout 空 → 正则不匹配 → 误判外来二进制。缺库被报成安全问题。
- **解法**: 探针补工具链 lib 路径（`LD_LIBRARY_PATH=$ROOT/.pixi/envs/default/lib`）让它能启动；失败时打印 probe stderr（别再吞）。
- **验证**: `env -u LD_LIBRARY_PATH target/debug/mediaservo-host version` → GLIBCXX 错；补 lib 后 → `msrtc 0.1.5`。
- **禁止**: 跑二进制的守卫用 `2>/dev/null` 吞 stderr 后只凭 stdout 形状下结论；不确认二进制能在探针环境里启动就判"输出异常=外来拷贝"。

## PIT-302: 异步 API log-and-return-Ok 隐藏失败——deck Recorder::record() 缺后端仍返回成功 (2026-12-09)
- **症状**: deck 禁用 ffmpeg 后，配 `[record] enabled=true` 的站点 recorder 正常退出（exit 0）、无录像文件，看着像录成功。
- **根因**: `Recorder::record()`（record.rs:81-124）把 mux_worker 的错误吞进 `tracing::error!` 后仍返回 `Ok(())`；无 backend-ffmpeg 时 mux_worker（:313-320）返回 Err 但只进日志。失败被藏进日志，调用方拿到成功。
- **解法**: 依赖某能力前先探能力——host-recorder.rs 启动时 `cfg!(feature = "backend-ffmpeg")` 探测，未开则明确提示并 exit 0（oxmgr 对 recorder 用 on_failure，translate.rs:820，非零会重启风暴，故零码）。
- **验证**: 配 enabled=true + 无 ffmpeg 后端 → recorder 打印 "recording unavailable" 并 exit 0，日志有 ERROR；不再静默"成功"。
- **禁止**: 拿异步 API 返回 Ok 当"操作成功"——它可能把 worker 失败吞进日志；用能力探测/产物核验代替返回值信任。

## PIT-304: 改渲染就改了回读的前提——`ExecStart=` 加引号后 `strip_prefix("OXMGR_HOME=")` 当场失配 (2026-12-11)
- **症状**: 给 systemd 单元的 `Environment=` 加引号（`Environment="OXMGR_HOME=/x"`）后，`host startup status` 的实例目录变 `None`、server 的 `oxfile_cmd_stem` 把 `msrtc-server` 读成 `msrtc-server\"`——漂移检测静默失效、weaknet 条目每次 init 都判 stale。
- **根因**: 文本格式的"写"与"读"是两个函数，改了一侧，另一侧的前提（值未被引号包裹、`%` 未被转义）就错了。同一轮还牵出 `token_paths()`（`--token` 值以 `"` 开头 → `end == 0` → 一个都不检查，C40 门空转）。
- **解法**: 渲染与回读**成对**放进同一个模块（`mediaservo-common/src/path_safe.rs`：`quote_systemd_item` ↔ `split_systemd_argv`、`quote_oxmgr_arg` ↔ `split_oxmgr_command`），并给每一对写往返测试；回读端不再假设"裸值"。
- **验证**: `cargo test -p mediaservo-common path_safe`（12 个往返/矩阵用例）；真跑见 `scripts/e2e-path-safety.sh` 的 "unit name matches systemd-escape" + "ExecStart is quoted"。
- **禁止**: 改一个文本格式的渲染器而不搜同格式的回读点（`grep -n 'strip_prefix("<KEY>=")\|split_whitespace'`）；把"渲染"和"解析"分散在两个 crate 各自手写。

## PIT-305: `oxmgr daemon` 常驻，`stop` 不杀它——日志句柄不放，临时树永远删不掉 (2026-12-11)
- **症状**: 真跑脚本 `cleanup()` 里 `rm -rf` 反复失败：`rm: cannot remove '…/run/logs': Directory not empty`，但 `ls` 看不到任何文件；反复清理 6 轮仍残留 6 个目录 + 55 个 `oxmgr` daemon 进程。
- **根因**: `mediaservo-host stop` 只停**应用**，每个实例的 `oxmgr daemon` 还活着（设计如此：daemon 持久化 app 状态、负责开机复活），它继续持有 `run/logs/*.log` 的写句柄 → 目录永远非空。叠加上 `restart_policy=always`，杀 app 也会被拉回。
- **解法**: 清理顺序必须是 `stop <inst>` → `oxmgr daemon stop`（带该实例的 `OXMGR_HOME`）→ 等进程真死 → 再 `rm -rf`；兜底再加一条"按 `OXMGR_HOME` 前缀扫残留 daemon 并 kill"。
- **验证**: 跑完 `scripts/e2e-path-safety.sh` 后 `ls -d /tmp/path-safety.* | wc -l` 为 0，且 `pgrep -f oxmgr` 里没有 `OXMGR_HOME=/tmp/path-safety*` 的项。
- **禁止**: 把 `rm -rf` 失败当成"文件系统怪癖"而加 `-f` 重试；先确认是哪个进程还开着该目录下的文件（`lsof +D <dir>` 或看 `/proc/*/environ` 的 `OXMGR_HOME`）。

## PIT-306: `systemctl start` 同步等 `ExecStartPost`——固定 sleep 判"启动失败"是假阴性 (2026-12-11)
- **症状**: 真跑脚本里 `systemctl --user start` 之后 `sleep 4` 读 `Result`，结果 unit 还在 `activating (start-post)`，判成 "unit could not be started"——而同一用例上一轮是通过的。
- **根因**: `systemctl start` 会**同步等待** `ExecStartPost=` 执行完；我们的 `ExecStartPost` 跑 `… apply <dir>`（含 NTP 等待与整套 reconcile），耗时数十秒，4 秒必然不足。描述性失败信息指向"启动失败"，实际是"还没结束"。
- **解法**: 用 `systemctl start --no-block` 起 job，然后轮询 `systemctl show -p Result --value` 直到非空（配 60×2s 上限），最后再读 `is-active` 区分 success/failed。
- **验证**: `scripts/e2e-path-safety.sh` 的 "quoted/backslashed path: unit loads for real (Result=success)" 连续两次通过。
- **禁止**: 对带 `ExecStartPost`/`Type=notify` 的 unit 用固定 `sleep` 判定启动结果；用 `Result=`/`is-active` 这类终态字段。

## PIT-307: 打包路径主动 `--unset=CC/CXX` 且 PATH 钉 conda bin——C++ 桥接被 gcc 14 编译，20.04 加载失败；包内自带 libstdc++ 让故障在构建机上不可见 (2026-12-14)
- **症状**: `msrtc-host-0.1.5` 在 Ubuntu 20.04 报 `/lib/aarch64-linux-gnu/libstdc++.so.6: version 'GLIBCXX_3.4.29' not found (required by msrtc-host)`；构建机上同一包 `init`/`version` 全部正常。
- **根因**: 三层叠加。① `cmake/MediaServoDeployTargets.cmake` 的 `_goods_env` 跑 cargo 前 `--unset=CC --unset=CXX`，同时 `PATH=${_cargo_dir}:/usr/bin:/bin` 把 conda bin 放首位 → `cc` crate 从 PATH 找到 conda `g++` 14.4；② 产物 `.comment` 同时含 `conda-forge gcc 14.4.0` 与 `Ubuntu 10.5.0`（链接用系统 gcc、对象用 conda 编，**不同源**）；③ `cmake/MediaServoAppTree.cmake` 的 recorder 闭包把 `libstdc++.so.6.0.36`（3.4.36）打进 `lib/`，`RUNPATH=$ORIGIN/../lib` 抢在系统库之前加载——这就是"构建机能跑"的原因，也是验证盲区。`pixi.toml:131` 的 `CXX=/usr/bin/g++` 本身**没坏**（pixi 路径实测生效），坏的是打包这条绕过 pixi 的路径。
- **解法**: `_goods_env` 显式注入 `CC=/usr/bin/gcc CXX=/usr/bin/g++`（Linux 守卫；macOS 无 `/usr/bin/g++`），删掉 12-09 为绕 597 未定义引用加的 conda `LIBRARY_PATH`（同源后实测 597 不重现）。修复后 10 个 bin 全部 `GLIBCXX ≤ 3.4.26`。**决定性验证**：bin 单独拷出（丢 `../lib`）在系统 libstdc++（3.4.28）下 `version` 正常；0.1.5 同条件原样复现报错。
- **验证**: `readelf -p .comment target/release/mediaservo-host | grep -c conda` 应为 0；`objdump -T <bin> | grep -oE 'GLIBCXX_[0-9.]+' | sort -Vu | tail -1` ≤ 3.4.28；`bash scripts/gate-abi-ceiling.sh <pkg>` exit 0。
- **禁止**: 用 `ldd | grep libstdc++` 或"构建机上能跑"作为 ABI 合格判据；在打包/部署路径上 unset 编译器变量却不显式回填。判据只能是**产物的符号版本需求**，且要在**不借助包内自带库**的条件下测。
- **同源原则的硬边界**: 在 C++ 对象由 gcc 14 编译的前提下，静态嵌入 gcc 10 的 `libstdc++.a` **不可能成功**——`_ZSt28__throw_bad_array_new_lengthv` 是 GCC 11 引入的，gcc 10 的 `.a` 和 `.so`(3.4.28) 里都不存在。原计划"静态嵌入是唯一出路"的前提（C++ 对象永远由 conda 编）被实测推翻，钉回工具链后静态嵌入降为可选加固。

## PIT-308: `install(CODE "...")` 块的四个转义陷阱——正则元字符 / 字面 `\n\t` / 括号紧邻转义引号 / 注释里的双引号 (2026-12-14)
- **症状**: 改 `MediaServoAppTree.cmake` 的 recorder 闭包（在 `install(CODE "...")` 内）加"跳过系统已有的库"，连续四版 configure 失败或生成的 `cmake_install.cmake` 被截断：① `RegularExpression::compile(): Error`；② `"${_ldc}" MATCHES "${_name} "` 对 `libstdc++.so.6` 炸（`+` 是元字符）；③ `Parse error. Function missing ending ")"`（括号紧跟 `\"`）；④ 生成脚本从注释行 `"no such file"` 处**直接断掉**，后面的 `list(APPEND)`/`endif()`/`endforeach()` 全部消失，install 报 `Flow control statements are not properly nested`。
- **根因**: 整个块是**一层 cmake 字符串**，configure 时先解一层转义，install 时再解一层。任何 `"` 都会提前闭合它——包括注释里的；`\n`/`\t` 在 configure 阶段就被解释成真实字符；正则元字符在 `MATCHES` 里没有转义通道；`)` 紧跟 `\"` 让解析器误判字符串边界。
- **解法**: 块内**只用**以下形态：`string(ASCII 9 _tab)` 取控制字符；`string(CONCAT _needle \"\${_tab}\${_name} \")` 运行时拼接；`string(FIND ...)` 做**子串搜索**代替 `MATCHES`；注释不写双引号（写 `a bare call fails` 而不是 `"no such file"`）。改完**必须**检查生成物：`sed -n '/<锚点>/,/^endif()/p' build/<dir>/cmake_install.cmake`，确认 `if/endif`、`foreach/endforeach` 成对出现。
- **验证**: `cmake --preset default -B <tmp> -DMEDIASERVO_PKG=host ...` exit 0 且 `grep -c 'CMake Error' <log>` = 0；生成脚本里 `grep -cE '^\s*(endif|endforeach)\(\)'` 与 `if(`/`foreach(` 数量配对。
- **禁止**: 在 `install(CODE "...")` 里用 `MATCHES` 匹配含 `+`/`.`/`(` 的文件名；在块内注释里写双引号；只看 configure 通过就算完——**生成物才是磁盘真相**（同 §20）。

## PIT-309: `ldconfig` 在 `/usr/sbin`——sanitize 后的 PATH 不含它，裸调失败让过滤静默失效 (2026-12-14)
- **症状**: 加了"跳过 `ldconfig -p` 能解析的库"后，`package host` 的 staging 里过滤生效（lib/ 5 个文件），但 `deploy host --release` 落地的 `out/host/lib/` 又是 25 个文件，conda `libstdc++.so.6.0.36` 回来了。
- **根因**: `execute_process(COMMAND ldconfig -p ...)` 不经 shell，按 cmake 进程的 PATH 找；`ldconfig` 在 `/usr/sbin`，而打包/部署路径的 PATH 是 `${_cargo_dir}:/usr/bin:/bin`——找不到 → `RESULT_VARIABLE` 非零 → 代码里 `if(_ldc_rc EQUAL 0 AND ...)` 整体为假 → `continue()` 不执行 → 过滤被**跳过**，且没有任何报错。
- **解法**: `find_program(_ldc NAMES ldconfig PATHS /usr/sbin /sbin /usr/bin)`，找不到 `FATAL_ERROR`（宁可不打包，不要盲打包）。这也是 B1 评审项（门禁缺 `objdump` 时放行一切）的同一形态：**检查工具缺席 = 检查通过**，必须反过来。
- **验证**: `env PATH=/usr/bin:/bin cmake -P <probe>.cmake` 里 `execute_process(COMMAND ldconfig -p)` 的 `rc=no such file or directory`，而 `find_program` 能定位到 `/usr/sbin/ldconfig`。
- **禁止**: 在 `execute_process` 里裸调 `/sbin`、`/usr/sbin` 下的工具（`ldconfig`、`ip`、`iptables`）；把 `RESULT_VARIABLE` 非零当作"没找到匹配"继续往下走。

## PIT-310: `ldd` 闭包 + `LD_LIBRARY_PATH` 指向 pixi lib——系统库也被解析进 env 并一起打包 (2026-12-14)
- **症状**: host 包 `lib/` 有 25 个文件：`libstdc++.so.6.0.36`、`libglib-2.0.so.0`、`libz.so.1`、`libEGL.so.1`……其中 10 个系统本来就有；包体积多出约 5 MB；`RUNPATH=$ORIGIN/../lib` 让包内副本**覆盖**系统副本。
- **根因**: `MediaServoAppTree.cmake` 的 recorder av 闭包对 `host-recorder` 跑 `ldd`，`LD_LIBRARY_PATH` 被设成 pixi env 的 lib（为了让 ldd 能解析 av 库），然后拷贝**所有** `ldd` 解析到 `.pixi/` 下的库。但这个 `LD_LIBRARY_PATH` 同样把 `libstdc++`、`libglib` 等**系统库**诱导到 conda 版本——它们也"解析进了 pixi env"，于是一起被拷。注释写的本意是"站点自带的不拷"（"the site carries whatever the build machine's system also provides"），实现漏了这一步。recorder 自 deck 禁用轮后已不链 av，这段逻辑拷的**全部**是被诱导的系统库。
- **解法**: 闭包循环里跳过 `ldconfig -p` 能解析到的库（配合 PIT-309 的 `find_program`）。实测 `lib/` 降到 5 个（`libffi`/`libiconv` 各带版本链 + `libmediaservo_link.so`）。
- **验证**: `ls out/host/lib | grep -c stdc` 应为 0；`ls out/host/lib | wc -l` ≤ 6；`bash scripts/gate-abi-ceiling.sh out/host` exit 0（门禁首次真跑就是被 `lib/libstdc++.so.6.0.36 needs GLIBCXX_3.4.36` 拦下的——**门禁判红是对的，被拦的东西是真问题**）。
- **禁止**: 把 `ldd` 输出中"解析到某目录"等同于"需要打包"；用包内自带的基础库（libstdc++/glibc/zlib）解决兼容问题——它只会在构建机上掩盖问题（PIT-307 的第③层）。

## PIT-311: 门禁判据绑定了"将来可能做"的方案——方案降级后判据永远红 (2026-12-14)
- **症状**: `gate-abi-ceiling.sh` 原设计四条判据，其中"`NEEDED` 不含 libstdc++"和"`_Z UND == 0`"是为"静态嵌入 C++ 运行时"设计的。裁决把静态嵌入降为可选后，修复好的产物对这两条**永远判红**（`NEEDED_stdc++=1`、`_Z UND=17/97`）。
- **根因**: 判据是从方案推导的，不是从**故障**推导的。故障是"产物要求的 GLIBCXX 超过 20.04 上限"，对应的判据只有版本上限；`NEEDED`/`UND` 是"静态嵌入是否成功"的判据，不是"能否在 20.04 加载"的判据。方案换了，判据没跟着换。
- **解法**: 判据只保留在**当前修复路径**下有效的：`GLIBCXX ≤ 3.4.28`、`CXXABI ≤ 1.3.12`、`GLIBC ≤ 2.30`（三者均为 20.04 实测；`GLIBC` 写 2.31 是错的——glibc 2.31 包提供的最高符号版本是 `GLIBC_2.30`，`≤ 2.31` 永不触发）。`CXXABI` 是原计划漏掉的一条，比 `GLIBCXX` 更早暴露（4 个 bin 带 `CXXABI_1.3.15`）。
- **验证**: 对修复后产物 `bash scripts/gate-abi-ceiling.sh <pkg>` exit 0；对旧 0.1.5 包 exit 1 且 ≥ 14 条 FAIL；`--self-test` 双向通过（合格样本接受、3.4.29 样本拒绝）。
- **禁止**: 常红门禁（比空转更糟——训练所有人无视门禁）；把方案级判据（"做了 X"）和故障级判据（"不再出现 Y"）混在一起；凭记忆写上限数值（`GLIBC ≤ 2.31` 就是从包版本号猜的）。
- **自检的价值（本轮两次实证）**: ① 自检第一版用 C 编译样本，纯 C 不带 `GLIBCXX` 标签，自检自己报 `probe has no GLIBCXX_3.4.2x tag` 而非静默通过；② 改 `max_ver` 时误让它读 stdin，在 `$(...)` 嵌套里读到外层脚本，坏样本被**静默接受**——自检当场报 `needs-3.4.29 sample was ACCEPTED`。两次若无自检，门禁都是空的。


## PIT-312: 检查用的编译器 ≠ 构建用的编译器 -> 空转门禁 (2026-12-14)
- **症状**: 决定给 host 的 C++20 需求加个 CMake `CheckCXXSourceCompiles` 断言（裁决 39=C）。实测发现：pixi 激活态下 `cmake -S . -B x` 把 `CMAKE_CXX_COMPILER` 定成 `.pixi/envs/default/bin/c++`（conda **14.4**，天然支持 C++20，check 必过）；而 host 真正的 goods leg 用 `cmake -E env --unset=CC --unset=CXX ... CC=/usr/bin/gcc CXX=/usr/bin/g++ cargo build`（系统 **10.5**）。两个编译器不同，check 测的是 A、编的是 B → 断言永远绿灯，构建该崩还崩。
- **根因**: 本仓把编译器通过 `cmake -E env` 在 **CMake 之外**注入 goods leg；CMake configure 期看不到它，用的是自己探测到的 conda c++。任何"在 configure 内做能力检查"的方案都会测错对象。
- **解法**: 检查必须放在**与构建同一 env / 同一编译器**处。本仓 → shell 层（`_ms_deploy_via_target` 调 cmake 前用 `/usr/bin/g++ -std=c++20` 探测），与 X11 gate 同款范式。复议裁决 39=C→B。
- **验证**: `cmake -S . -B /tmp/p && grep CMAKE_CXX_COMPILER /tmp/p/CMakeCache.txt` 与 `MediaServoDeployTargets.cmake` 的 `_goods_toolchain` 对比——两者路径不同即证明检查点与构建点分离。`g++ -dumpversion` 两处应一致才算"同编译器"。
- **禁止**: 在 CMake configure 内做能力检查，却让构建用外部注入的另一个编译器；把"命令里写了 `-std=c++20`"当成"这个 flag 真的传给了编 host 的编译器"。

## PIT-313: 读计划先信状态头、不核对代码——"代码零改动"背后是 34 个已交付提交 (2026-12-15)
- **症状**: 用户要 `plan-brief`。我按技能的抽取配方 grep 了计划文件（行数、`□`/`✅`、批次表、开放项），原样复述：状态 `planned`、"代码零改动"、Phase C/H/S 全部 `⏳`。这些全是文档里的字。同一天稍后用户问"host 实现了？server 实现了？"，我这才去 `git log -- crates/mediaservo-diag`：**34 个提交、3027 行、52+1 测试全绿**——Phase C/H 早已交付，计划头和 §0 一行都没回写。brief 把一个做了大半的计划报成了"未开工"。
- **根因**: `plan-brief` 技能 Rule 5 写着 "Stale beats silent"，但它只覆盖"计划与磁盘矛盾**被我看见时**要标 STALE"；抽取配方本身（`grep -c '□'`、`grep '^## '`）**只读计划、不碰代码**，所以矛盾根本不会进入视野。我把"计划里的状态"当成了"项目的状态"——这两者在有回写纪律的仓库里才相等，而本仓这份计划恰恰没回写。`plan-brief` 的 Verification 清单最后一条"No sentence claims a fact the plan does not contain"更是把方向定反了：它要求**忠于计划**，而此刻计划本身是错源。
- **解法**: 任何"计划状态"汇报，**先跑一条对账命令再读计划**：`git log --oneline --since=<计划开轮日> -- <计划点名的 crate/目录> | wc -l`。提交数 >0 而计划写"零代码"→ 计划是错源，以 git 为准并在 brief 首行标 `STALE:`；提交数 =0 → 计划可信。本轮若先跑这条，brief 第一行就该是"Phase C/H 已交付 34 commits，计划头过期"，而不是"planned / 零改动"。
- **验证**: 对任意 `docs/plans/<slug>/PLAN.md`：`grep -c "代码零改动" PLAN.md` 与 `git log --oneline -- $(grep -o 'crates/[a-z-]*' PLAN.md | sort -u | tr '\n' ' ') | wc -l` 并排看；前者 >0 且后者 >0 即复现本坑。修复后 brief 必须含对账行。
- **禁止**: 只 grep 计划文件就报"状态"；把 `plan-brief` 的"忠于计划"理解成"计划即事实"——它只保证不篡改计划，不保证计划为真。

## PIT-314: 裁决文字写进计划前未对照代码——"实例名展开"订阅一个总线上不存在的主题 (2026-12-15)
- **症状**: 裁决 21 写"订阅名单从 `FIXED_APP_BASES` 推导 + 实例名展开（如 `cam0` 的 capturer）"，用户裁了 B，我落账。复审时才发现：capturer **发布端**用的 role 是字面量 `"capturer"`（`host-capturer.rs` 的 `init_logging("capturer")`），**不带实例后缀**；按裁决原文实现，订阅端会去订 `diag/log/capturer-cam0`——总线上根本没有这个名字，capturer 的日志照样录不进去，而且不报错。同样的事在裁决 19 又发生一次：写的落盘路径 `run/diag/` 只有 `host-diag` 知道，业务进程（tee 所在）拿不到。
- **根因**: 两条裁决都是**从计划文本推出来的**（§1.9.2 说主题叫 `capturer-<id>`，我就假设发布端已经这么发），没有回到代码里看一眼**真实的发布/消费两端**。裁决的"改动面"只列了我要改的那一端，另一端的事实没核。落账前的自检只查了"表格列数对不对、编号撞不撞"——结构检查，不是事实检查。
- **解法**: 每条裁决落账前，对裁决里出现的**每个符号/路径/主题名**做一次 `grep -rn` 确认它在代码里的真实形态（谁写、谁读、字面量是什么）。涉及两端（发布/订阅、写/读）的，**两端都要 grep**，并把对端事实写进裁决的"前提"栏。复审阶段专门加一项："裁决引用的事实锚点是否存在且形态一致"。
- **验证**: `grep -rn "<裁决里的字面量>" crates/` 必须命中且形态与裁决描述一致；例如 `grep -n 'init_logging(' crates/mediaservo-host/src/bin/host-capturer.rs` 显示 `"capturer"` 而非 `"capturer-cam0"`，即证明裁决 21 原文与事实不符。裁决表每行应能在 1 条 grep 内被证实或证伪。
- **禁止**: 用计划里"应该叫什么"代替代码里"实际叫什么"；只核对自己要改的那一端。

## PIT-315: 配置项"接受并校验、但零消费者"——三类静默失效一次挖出四个 (2026-12-15)
- **症状**: 对账一轮在已交付代码里挖出四个"编译过、测试过、功能不生效"的点：`slice_size_bytes`（解析+两条范围校验，无任何代码读它去关切片）；`log_level`（热更打印 "reloaded" + hash，但 hash 后面没接任何过滤）；`host status` 的 `dropped`/`degraded`（`let (dropped, degraded) = (None, None)` 硬编码，永远 `unavailable`）；`LOG_ROLES`（手写 5 个，发布端 7 个）。全部不报错。
- **根因**: 这类缺陷的共同形态是**"字段有定义、有解析、有校验、有测试覆盖解析——唯独没有生产消费者"**。rustc 的 dead_code 抓不到 `pub` 字段（库内 pub 对外可达），clippy 也不管；单测只测"解析对了没"，自然全绿。交付时按"测试绿 + 功能跑起来"判完成，没有一条检查去问"这个配置值最终改变了什么行为"。
- **解法**: 对配置结构体每个字段做一次**消费者 grep**：`grep -rn "\.<field>" --include=*.rs crates/ | grep -v "config.rs\|/tests/\|#\[cfg(test)\]"`。零命中 = 死字段，要么接上、要么删掉、要么在文档写明不生效——**三者必须选一个，不能留着**。交付验收里加一条："每个用户可见的配置项，要有一条测试证明改它会改变行为"。
- **验证**: 对 `DiagConfig`/`DiagRuntimeConfig` 的每个 `pub` 字段跑上面的 grep；本轮 `slice_size_bytes` 与 `log_level` 在修复前均为 0 命中（`slice_size_bytes` 仅 config.rs 的解析/校验行）。
- **禁止**: 以"有字段、有校验、有单测"作为"功能已实现"的证据；把配置项当成文档写完就算。

## PIT-316: e2e 脚本不进 CI 等于不存在；SKIP 分支让"进了 CI"变成空壳 (2026-12-15)
- **症状**: `scripts/e2e-diag.sh` 七段、283 行，计划 §1.10 写"新增 CI job"，交付行写"e2e-diag.sh ✅"。实际 `ci.yml` 和 `pixi.toml` 里 `e2e-diag` 均 **0 命中**——它从未自动跑过。更要紧的是脚本有三个 `SKIP` 分支（无 oxmgr、磁盘空余过半、无 python `mcap`），CI 环境三者都没装；即便直接挂上去，七段会跳三段，而**脚本退出码仍是 0**，job 绿。
- **根因**: "写了 e2e 脚本"与"e2e 在跑"是两件事，交付记录只认前者。SKIP 分支的本意是"本机环境不全时别误报"，副作用是**把环境缺失降级成了通过**——在 CI 上这恰好把"没装依赖"伪装成"全绿"。
- **解法**: ① e2e 脚本交付的定义 = **已挂到 CI job 或 pixi task**，否则交付行不得写 ✅；② 挂载时把每个 SKIP 分支分成两类：环境固有的（如"需要空盘"）允许 SKIP；依赖缺失的（工具/库没装）在 CI 模式下**必须判失败**——用 `CI=true` 环境变量或 `--strict` 开关区分。
- **验证**: `grep -c "<script>" .github/workflows/ci.yml pixi.toml` ≥1 才算挂载；`CI=true bash scripts/<script>` 在缺依赖时退出码应非 0。
- **禁止**: 交付记录里把"脚本存在"写成"e2e 已覆盖"；让 SKIP 在 CI 上等价于 PASS。

## PIT-317: 长审计不开口——用户中途问"为什么这么久？你在干什么？" (2026-12-15)
- **症状**: 用户要"分析计划状态与功能实现状态"。我连续跑了约 20 次定向探针 + 一次 `cargo test`（编译 44 s），全程没有一句说明在做什么、还要多久。用户打断："为什么这么久？你在干什么？"——此时我已经拿到了全部结论，但用户看到的是一段沉默。
- **根因**: 我把"少说话多干活"理解成了"不说话"。超过 3–4 次工具调用的任务，用户没有进度感，只能假设卡住或跑偏。审计类任务的产出是一次性的（最后才给结论），过程本身对用户不可见——这和写代码不同（写代码每步有 diff 可看）。
- **解法**: 预计 ≥5 次工具调用的任务，**开头一句话报预算与目的**（"我要核对 X/Y/Z 三块，预计 10 分钟，先跑测试再对计划"）；每完成一块报一行。不是要用户确认，是让用户知道沉默里在发生什么。
- **验证**: 回看本会话：审计任务的首条助手消息是否含"预计/目的"；中途是否有分段进度行。
- **禁止**: 长任务全程静默；把"工具调用很多"当成"用户知道我在干活"。

## PIT-318: Git 2.25.1 子模块 worktree 两坑——无 `--recurse-submodules`，普通 remove 拒删 (2026-12-16)

- **症状**: `git worktree add --recurse-submodules` 在 Git 2.25.1 不存在；新建 linked worktree 的 `3rdparty/MediaServo` 为空。清理时 `git worktree remove <path>` 报 `fatal: working trees containing submodules cannot be moved or removed`，即使工作区干净。
- **根因**: 本机 Git 版本较旧（不支持 worktree add 的递归子模块参数）；Git 对含 submodule 的 linked worktree 的 remove 保护要求显式 `--force`（本机实测普通 remove 拒绝、`--force` 才移除）。
- **解法**: 创建后在 worktree 内先 `test -f 3rdparty/MediaServo/mediaservo.sh || ./msrtc.sh init`，再 `source bootstrap.sh`（或至少 `./msrtc.sh agents sync`），并在子仓建任务分支 `git -C 3rdparty/MediaServo switch -c wt/<name>`（linked worktree 子仓默认 detached）。清理时先确认无未提交/未跟踪文件并征得用户同意，再 `git worktree remove --force <path>`；严禁用 `--force` 掩盖未提交工作。linked worktree 内的子模块有独立 gitdir（`.git/worktrees/<name>/modules/...`），不会与主工作区共用子仓 index。
- **验证**: 在 `/tmp/opencode/wtprobe` 临时仓实测：`git worktree add ../wt1 -b wt1` 后子模块为空 → 在 wt1 内 `git submodule update --init --recursive` 后 `3rdparty/sub/.git` 指向 `.git/worktrees/wt1/modules/3rdparty/sub`；`git worktree remove ../wt1` 报上述 fatal，`--force` 成功。本仓 worktree 同法。
- **禁止**: 假设 OpenCode/Git 新建 worktree 已带子模块；对含子模块 worktree 未确认干净就 `--force`；把“普通 remove 失败”误判成目录有未提交改动而放弃清理。

## PIT-290: （占位）旧摘要：编辑器缓冲区把标识符改回 gen——先核磁盘再诊断 (2026-12-16 有意空缺，摘要见 d2bf8e9^)

## PIT-291: （占位）旧摘要：零回归须先 stash 对照基线——fake_drills 原有 2 红 (2026-12-16 有意空缺，摘要见 d2bf8e9^)

## PIT-292: （占位）旧摘要：tail/head 截断致仍红误判——以干净重跑与 git log 为准 (2026-12-16 有意空缺，摘要见 d2bf8e9^)

## PIT-293: （占位）旧摘要：裁决引用的 API 须先在代码证实——PcHandle::close 不存在 (2026-12-16 有意空缺，摘要见 d2bf8e9^)

## PIT-294: （占位）旧摘要：父仓 commit-anchor 前向锁——历史改写 fail-closed (2026-12-16 有意空缺，摘要见 d2bf8e9^)

## PIT-295: （占位）旧摘要：计数断言正则须容忍标题变体——`^## C45:` 漏无冒号 (2026-12-16 有意空缺，摘要见 d2bf8e9^)

## PIT-319: 计划写死"硬门"但代码提前改 auto——能力探测通过不等于关闭前置闭环 (2026-12-16)
- **症状**: S5 实现把 `resolved_encoder_backend` 的 h264 `None/auto` 从 `software` 改成 `auto`，本机 FFI 探测报告 Jetson MMAPI supported，streamer 运行时直接走硬件；但 PLAN §2.8 关闭条件 4 明写“硬门：B6-0 未闭环不得进「改 auto」”，B6-0 黑屏根因尚未闭。复审才发现。
- **根因**: 把“探测到硬件能力”当成“硬门已解除”；S5 测试只覆盖 auto 探测/回落路径，没有把计划前置条件写成断言；实施证据又把 auto 探测记为已完成项。
- **解法**: B6-0 闭环前 h264 auto 固定 `software`（显式 hardware/software 仍透传）；模板/注释对齐硬门；证据文档区分“探测可用”与“允许启用”。以后改这一格前先检查 B6-0 关闭证据。
- **验证**: `cargo test -p mediaservo-host --lib h264_backend_truth_table_auto_probed_at_runtime` 与 `codec_default_h264_flows_into_backend_pin` 断言 `--encoder-backend software`；`resolved_encoder_backend("h264", Some("auto")) == Some("software")`；`grep -n '硬门' docs/plans/camera-chain/PLAN.md` 核对前置条件。
- **禁止**: 用 `available_encoder_backends()`/FFI 探测成功作为硬门解除证据；跳过“前置未闭不得启用”的关闭条件。

## PIT-320: iceoryx2 service 静态配置冻结在创建时刻——probe 与 create builder 漂移、旧残留报 Incompatible (2026-12-16)
- **症状**: S3 把 `topic_service` 的 `subscriber_max_buffer_size`/`subscriber_max_borrowed_samples` 改成 2，但 `probe_topic_live` 仍用 buffer_size=1 的 builder，自己的服务被 probe 成 Incompatible；旧版本遗留的 `/tmp/iceoryx2` 服务也可能因静态配置不同拒绝 `open_or_create`。
- **根因**: iceoryx2 service static config 在创建时冻结且跨重启残留；probe 和 create 两份 builder 手写配置漂移；升级路径没有把 SHM 残留清理当成迁移步骤。
- **解法**: probe builder 与 `topic_service` 保持完全同配置并加测试；旧残留由 `config-core` step4 在 apply 时清 `/tmp/iceoryx2` + `/dev/shm/iox2_*`（或人工清理，C25）；不得静默把 Incompatible 折叠或随意删活跃服务；若要自动重建必须先证明无 live node。
- **验证**: `cargo test -p mediaservo-link --test framebus probe_matches_own_service_builder_config`；`grep -n 'subscriber_max_buffer_size(2)\|subscriber_max_borrowed_samples(2)' crates/mediaservo-link/src/bus/framebus.rs` 在 probe 与 topic_service 两处一致。
- **禁止**: 只改 create builder 不改 probe；没有活跃节点检查就删除旧 service 目录。

## PIT-321: spawn 测试 panic 留下子进程 + 机器高负载——timing 帧数集成测试假失败 (2026-12-16)
- **症状**: `flow_e2e::real_capturer_flow_then_stall` 在 3 秒内只看到 18 帧（断言 >20）并连续失败；`ps` 发现多个残留 `target/debug/host-capturer --config /tmp/.tmp...`（部分约 99% CPU），机器 load average 约 33（同时有本机 msrtc-capturer 负载）。
- **根因**: 测试在 `child.kill()` 前断言失败 panic，spawn 的 host-capturer 无 Drop guard 继续运行；失败重跑叠加多个残留进程，高负载下启动/收帧窗口缩水，帧数阈值测试随机红。
- **解法**: 先查机器负载与测试残留，按 PID 精确清理仅属测试路径的 host-capturer（不用 `pkill -f` 自匹配）；spawn 测试用 Drop guard 保证 panic 也 kill；负载正常后再复跑，若仅该测试红应在证据中记录环境负载而非代码回归。
- **验证**: `ps -eo pid,pcpu,args | grep 'target/debug/host-capturer' | grep '/tmp/.tmp'` 应为空；`uptime` 记录 load；清残留后单跑 `cargo test -p mediaservo-host --test flow_e2e real_capturer_flow_then_stall`（本轮高负载下仍红，需负载正常机器复验）。
- **禁止**: 把 timing/帧率阈值测试的红直接归因于代码改动；从包含 `host-capturer` 字样的 shell 命令里跑 `pkill -f` 导致自匹配。

## PIT-322: oxmgr --only 是白名单会停非白名单进程——apply 后健康检查必须按 expected 集合过滤 (2026-12-17)
- **症状**: `msrtc-server start --no-web` 被新加的启动失败检测报 `process msrtc-web FAILED (status=stopped)` 并 exit 1；diag 也被顺带停掉（白名单只有 server+weaknet）。
- **根因**: oxmgr `apply --only` 是 allowlist 语义，非白名单条目会被停止（不删除，live 验证见 `lifecycle/mod.rs` 注释）；失败检测扫全量 oxmgr rows 把故意 stopped 的 web 当故障；oxfile 新增 diag 后白名单/status/logs/expected 多份硬编码清单未同步。
- **解法**: `expected_apps(no_web, has_wnet, has_diag)` 作为单源生成期望集合；`no_web_only_list` 从其派生（`--no-web` 白名单 = server + weaknet + diag，只去 web，用户裁决 A / D315）；失败检测只校验 expected（含缺失检测），status/logs 纳入 diag。
- **验证**: `cargo test -p mediaservo-server --bin mediaservo-server lifecycle::`（110 通过，含 `failed_expected_apps_scopes_to_expected_names`、`no_web_only_list_keeps_weaknet_never_web`）；`./msrtc-server logs diag --lines 2` 命中 diag 日志；`./msrtc-server status` exit 0。
- **禁止**: apply 后把 oxmgr 全量 rows 当“都应运行”；oxfile 新增 app 只改模板不改 allowlist/status/logs/expected。

## PIT-323: `/proc/<pid>/stat` 存活判断漏 Z/X 状态——子进程已被 SIGTERM 杀成 zombie 仍被等 5s 判"still alive" (2026-12-17)
- **症状**: `residue_cli` 的 `residue_clean_current_scope_terminates_fixture` 等清理测试失败：输出 `clean: pid ... still alive after TERM (no --force)`；fixture `sleep` 其实已被 SIGTERM 杀死，但测试父进程仍在 `Command::output()` 阻塞，未 `wait()` 回收子进程，进程是 zombie (state `Z`)。
- **根因**: 退出等待只读 `/proc/<pid>/stat` 是否存在/starttime 是否匹配；zombie 在被父进程回收前仍保留 `/proc/<pid>/stat` 且 starttime 不变；之前只测注入 `wait_exit` 闭包，没有真实 SIGTERM+zombie 路径。
- **解法**: 解析 stat 的 state 字段（在最后一个 `)` 后第一个 token），把 `Z`/`X` 视为已退出，同时保留 starttime 比对防 PID 复用；不要用 `/proc/<pid>` 目录存在性当存活判据。
- **验证**: `cargo test -p mediaservo-host --test residue_cli residue_clean_current_scope_terminates_fixture`；`cargo test -p mediaservo-host --lib residue`（signal_tests 全绿）。
- **禁止**: 仅凭 `/proc/<pid>` 存在或 starttime 相等判进程仍存活；假定子进程死亡后会被立即回收。

## PIT-324: pidfd 必须每个 survivor 只 open 一次并复用 TERM→KILL；打开后还要复核身份 (2026-12-17)
- **症状**: 代码评审 B1：`pidfd_send(pid, sig)` 每次信号都 `pidfd_open` 再 `close`；`terminate_survivor` 对 TERM 和 `--force` KILL 各调用一次，且打开 pidfd 后没有再次身份复核；TERM 超时后若 PID 被复用，KILL 会重新打开指向新进程的 pidfd。
- **根因**: seam 抽象成 `send(pid, sig)` 而不是 `open(pid) -> fd` 生命周期；测试只注入发送闭包，无法发现重复 open/close 与缺少 post-open 复核。
- **解法**: `TerminateOps` 暴露 `pidfd_open`/`pidfd_signal`/`pidfd_close`；每个 survivor 只 open 一次，打开成功后立刻复核 starttime/cmdline/owner，TERM 与 `--force` KILL 复用同一 fd（通过 `SignalChannel::Pidfd(fd)`），退出统一 close 一次；仅 Unsupported 才 WARN 降级并每次复核后 `libc::kill`。
- **验证**: `cargo test -p mediaservo-host --lib residue::signal_tests`（断言 `(7,SIGTERM)`/`(7,SIGKILL)` 同 fd、open/close 各 1、post-open 身份变化 close 后不发信号）。
- **禁止**: 每个信号重新 open pidfd；不等待 TERM 结果就直接 KILL；用 PID 字符串当身份；ESRCH/其他错误静默 fallback。

## PIT-325: owner 状态探测只看 oxmgr 注册表会假 Idle——存活 family 进程必须同时算 Active (2026-12-17)
- **症状**: 代码评审 B2：owner 目录存在且有一个带 `OXMGR_HOME=owner` 的存活 `capturer` fixture 时，`residue list` 仍显示 `owner_state=Idle`（因为 `oxmgr list --json` 返回空/停止状态）；默认 `clean --yes` 会绕过 `--allow-live-owner` 直接杀活实例。
- **根因**: 把 oxmgr daemon 注册表当 "Active" 的唯一真源；daemon 重启/注册表漂移/孤儿 gateway/agent 仍可能在 /proc 存活；已有 `conflict::stop_survivors` family 扫描未接入 probe。
- **解法**: 在 `Missing` 判定之后，先扫描 owner 匹配的存活 family 进程（归一化 owner 比较）→ 任一存在即返回 `Active`；再查询 oxmgr 区分 Idle/Active，daemon 不可达仍 `Unknown`（保守视同 Active）。
- **验证**: `cargo test -p mediaservo-host --test residue_cli residue_list_owner_with_live_process_is_active`；手测 owner 目录存在 + live fixture 的 `residue list` 输出 `owner_state=Active`。
- **禁止**: 仅凭 `oxmgr list --json` 为空/无 running 就判 `Idle`；把 Active 保护只挂在 oxmgr app 上。

## PIT-326: 配置解析入口 grep 门只搜 turbofish 会漏 type-annotated `serde_yaml::from_str` 与 helper crate (2026-12-17)
- **症状**: ServerConfig 两阶段解析全量迁移后 `cargo test -p mediaservo-server --test server_diag_e2e` 失败：`server-diag: server config: diag: unknown field runtime`；遗漏点是 `crates/mediaservo-diag/src/metadata.rs` 的 `let cfg: ServerConfig = serde_yaml::from_str(raw)`（类型标注写法，不是 `from_str::<ServerConfig>`），且它不在原 T2 的 host/server 文件清单里。
- **根因**: grep 门只匹配 turbofish `from_str::<ServerConfig>`/`<HostConfig>`，且迁移清单假设所有解析都在 host/server crate；`mediaservo-diag` 的 metadata 安全快照也在解析 ServerConfig，直到 e2e 才触发。
- **解法**: metadata 的 `server_safe_snapshot` 也走 `strip_diag_runtime` 两阶段视图，并加 `server_safe_snapshot_accepts_diag_runtime`；迁移门禁改按类型名搜所有 `serde_yaml::from_(str|slice|reader|value)` 写法并覆盖 helper crate。
- **验证**: `grep -rnE 'serde_yaml::from_(str|slice|reader|value)' crates/mediaservo-{host,server,diag}/src | grep -E 'ServerConfig|HostConfig|DiagConfig'`（只允许共享 loader/两阶段 helper 内部）；`cargo test -p mediaservo-server --test server_diag_e2e`；`cargo test -p mediaservo-diag server_safe_snapshot_accepts_diag_runtime`。
- **禁止**: 只用 turbofish 模式搜索解析入口；假定依赖/内核 crate 不做 consumer config 解析。

## PIT-327: 剥离 `diag.runtime` 留下空 `diag: {}` → 首次 runtime-only 编辑改变静态指纹并触发 teardown (2026-12-17)
- **症状**: 代码评审 B4：`host.yaml` 模板 `diag:` 段默认全注释；用户首次只添加 `diag:\n  runtime:\n    log_level: debug` 时，`strip_diag_runtime` 删掉 runtime 后留下 `diag: {}`，与无 `diag` 键的旧配置 canonical hash 不同，config_core 会把它当静态变更执行 teardown/apply；原有 `runtime_change_keeps_static_hash` 测试从已有静态 `diag.quota_bytes` 的配置出发，未覆盖该转换。
- **根因**: 删除嵌套键会保留空父 mapping；host 的 `diag: {}` 与缺省语义等价，但 shared strip 同时服务 server（server 中 `diag: {}` 表示 `Some(default)` 启用，不能等同 absent），所以不能直接在共享 strip 里删空 mapping。
- **解法**: 只在 host 静态指纹的 `canonical_static_form` 中把空/null `diag` mapping 归一化为不存在；server `config_loader` 仍用原 `strip_diag_runtime` 保留空 `diag` 以保持 `Option<ServerDiagConfig>` 语义；新增 `runtime_only_addition_to_config_without_diag_section_keeps_hash` 与 pinned canonical/SHA 向量测试。
- **验证**: `cargo test -p mediaservo-host --lib config_core::static_hash`（6 passed，含无 diag 段添加 runtime 指纹不变与固定向量）。
- **禁止**: 在共享解析 strip 中删除空 `diag` 影响 server 语义；静态指纹测试只覆盖已有静态 diag 字段的配置。

## PIT-328: brand env 不匹配让 residue list 报假 `(none)`——`MEDIASERVO_BRAND=msrtc` 才匹配真实 msrtc-capturer (2026-12-17)
- **症状**: 用裸 `target/debug/mediaservo-host residue list out/host` 取证时输出 `CURRENT (none)` / `UNKNOWN WARNING (none)`，误以为旧进程不存在；加上 `MEDIASERVO_BRAND=msrtc` 后同一命令列出 `/tmp/opencode/.../run/oxmgr` 的 4 个旧 `msrtc-capturer` 及 2 个新进程。
- **根因**: residue 的 family sweep 使用 `media_brand().app_prefix`（env `MEDIASERVO_BRAND` > 编译期 > 默认 `host-`）；裸 debug 二进制是默认品牌 `host-*`，而现场实例由品牌 `msrtc-*` 进程组成。
- **解法**: 残留现场验证/证据命令一律带部署品牌环境（本工作区 `MEDIASERVO_BRAND=msrtc`），并与 `ps -p <pids>` 交叉核对；证据文件记录品牌与二进制。
- **验证**: `MEDIASERVO_BRAND=msrtc 3rdparty/MediaServo/target/debug/mediaservo-host residue list out/host --owner /tmp/opencode/cleanhost/run/oxmgr` 应列出预期 PID；证据见 `docs/plans/host-config-unification/evidence/residue-2026-12-16.md`。
- **禁止**: 把默认品牌输出的空列表当作“无残留”证据；在未确认品牌前缀时下残留结论。

## PIT-329: `residue clean` 无目标遇 Active/Unknown 曾返回拒绝 exit 1；裁决 C：无目标 exit 0 + WARN (2026-12-17)
- **症状**: 代码评审 B3：`run_clean_flow()` 在 `targets.is_empty()` 前先执行 `live_guard_refusal()`；临时实例 owner 状态 `Unknown` 且无匹配 residue 进程时，`residue clean <dir> --yes` 输出 `clean: refused ...` 并退出 1，与计划 A11“无目标退出 0”冲突。
- **根因**: 保护检查与目标选择顺序耦合，未定义“零目标 + 阻断状态”组合；单测 `residue_clean_no_targets_exits_zero` 只用了 Missing owner，未覆盖 Active/Unknown。
- **解法（用户裁决 C）**: 先算 targets；为空时一律退出 0，若 owner 为 Active/Unknown 额外输出 `WARN: owner ... state is ...; no residue targets to clean`（不发信号、不拒绝）；非空时保留 Active/Unknown 拒绝与 `--allow-live-owner --yes` 放行 WARN；同步修订 PLAN §3.8/A11。
- **验证**: `cargo test -p mediaservo-host --lib residue`（含 `residue_clean_no_targets_active_or_unknown_exits_zero_with_warning`）；`cargo test -p mediaservo-host --test residue_cli`（含 `residue_clean_no_targets_unknown_owner_warns_and_exits_zero`）。
- **禁止**: 零目标时因 owner 状态返回非零拒绝；零目标阻断状态静默不警告；把该例外改成只对 `--yes` 生效而不覆盖 dry-run。

## PIT-330: mcap::Writer 的 Drop 会自动 finish——模拟崩溃遗留 .tmp 的夹具直接 drop 会变成完整可读文件 (2026-12-17)
- **症状**: recovery 单测 `recovers_messages_and_preserves_metadata_attachment_and_headers` / `truncated_tail_keeps_prefix_and_marks_lossy` 最初断言 `lossy=true` 失败；用 `mcap::Writer` 写完 `flush()` 后直接 `drop(w)` 得到的 `.tmp` 实际带 DataEnd/Footer，扫描判定 `saw_data_end=true` 且无解析错误。
- **根因**: `mcap` 0.26 `impl Drop for Writer` 调用 `let _ = self.finish();`（`write.rs:1364-1368`）；Rust 作用域结束/Drop 自动补完文件尾部，与 SIGKILL 不执行 Drop 的崩溃语义相反。
- **解法**: 崩溃夹具在 flush 后调用 `w.into_inner()` 取出底层 writer 并 flush，阻止 `finish()` 写 DataEnd/Footer（`recovery/tests.rs::abandon_writer`）；真实 crash e2e 仍用子进程 SIGKILL 验证。
- **验证**: `cargo test -p mediaservo-diag --lib recovery::`（断言 crash/truncated 夹具 `lossy=true`）；`grep -n 'fn drop' ~/.cargo/registry/src/*/mcap-0.26.0/src/write.rs`。
- **禁止**: 在“模拟崩溃未关闭 `.tmp`”夹具中直接 drop `mcap::Writer`；用完整 `.mcap` 冒充崩溃残片测试 salvage。

## PIT-331: oxmgr stop_timeout_secs 超时强杀仍返回 0——stop 契约必须靠耗时/残留判定 (2026-12-17)
- **症状**: 隔离 oxmgr 0.7.0 探针（ignore SIGTERM + `stop_timeout_secs=2`）：`oxmgr stop` 耗时 2019ms 强杀进程，退出码 0，输出 `stopped x-ignore (2)`；普通优雅退出 210ms 也输出 `stopped x-fast (1)` 且 rc=0，仅凭返回码无法区分。
- **根因**: oxmgr stop 把超时升级 SIGKILL 视作成功停止；返回值不携带“是否超时/强杀”状态码或文本标记。
- **解法**: host/server 所有 app 渲染统一 `stop_timeout_secs = 5`；stop 侧在 `oxmgr stop` 前后计时，`stop_timeout_exceeded(elapsed)`（≥5s）即视为强制 kill 并置 failed/非零；保留 diag `.tmp` 残留检查兜底。
- **验证**: `cargo test -p mediaservo-host --test host_stop_shutdown host_stop_marks_forced_kill_nonzero`；`cargo test -p mediaservo-diag --lib shutdown::tests::stop_timeout_boundary_is_explicit`；探针见 `docs/plans/diag-slice-crash-resilience/evidence/crash-recovery-2026-12-17.md` §4。
- **禁止**: 只按 `oxmgr stop` 退出码判断优雅停止；不记录 stop 耗时；只给 diag 设超时而让非 diag 强杀假绿。

## PIT-332: iceoryx2 服务清理窗口超过 5×5ms 固定重试——连续 server-diag 测试/快速重启报 SystemInFlux (2026-12-17)
- **症状**: `server_diag_e2e` 三个测试串行启动/停止真实 `server-diag`，曾随机在第二个测试失败：`bus attach: bus error: open topic service failed after retries: Some("SystemInFlux")`，进程在打开 slice 前退出。
- **根因**: `FrameBus::topic_service` 只做 5 次×5ms 固定重试；前一进程退出后 iceoryx2 服务删除/重建窗口可超过 25ms，`open_or_create` 连续命中 `SystemInFlux`。
- **解法**: `topic_service` 改为 1s 总预算指数退避（5→10→20→40→80→100ms 上限），只对 `SystemInFlux` 重试，其他错误立即返回；新增分类/上限单测。
- **验证**: `cargo test -p mediaservo-link --lib retry_policy_only`；隔离 iceoryx2 root 下 `cargo test -p mediaservo-server --no-default-features --test server_diag_e2e -- --test-threads=1` 连续 3 轮均 `3 passed`。
- **禁止**: 用极短固定次数重试处理服务清理窗口；对所有错误无限重试或吞掉非瞬态错误。

## PIT-333: 测试二进制优先用 current_exe 同目录的旧 oxmgr，而不是 PATH 新版本 (2026-12-17)
- **症状**: 本地 `target/debug/oxmgr` 是旧 0.5.0，PATH 注入 0.7.0 后跑 `host_stop_shutdown`：测试用 PATH 0.7.0 apply 启动 daemon，host 二进制经 `oxmgr_cmd()` 优先 sibling `target/debug/oxmgr`(0.5.0)，报 `daemon did not become ready in time`，host stop 走失败分支。
- **根因**: `translate::oxmgr_cmd()` 先查 `current_exe().parent()/oxmgr` 再看 PATH；`target/debug` 残留旧版本覆盖 PATH，CLI/daemon 协议/版本错配。
- **解法**: 测试需要 PATH 版本的二进制时，把被测二进制复制到无 sibling oxmgr 的临时目录执行（`copy_host_bin`），让 `oxmgr_cmd()` 回退 PATH；生产打包目录仍保持同版本 sibling。
- **验证**: 恢复 `target/debug/oxmgr`(0.5.0) 后 `PATH=<0.7.0> cargo test -p mediaservo-host --test host_stop_shutdown -- --test-threads=1` 仍 3 passed；`grep -n 'fn oxmgr_cmd' -A6 crates/mediaservo-host/src/translate.rs` 确认 sibling 优先逻辑。
- **禁止**: 假设 PATH 版本优先于 `current_exe` sibling；直接在含旧 oxmgr 的 `target/debug` 里混测不同版本 daemon。

## PIT-334: 临时在已有仓库目录里放测试配置后又 rm -rf 整个目录——误删 tracked 文件 (2026-12-17)
- **症状**: 为隔离 iceoryx2 配置在 `crates/mediaservo-server/config/` 写入 `iceoryx2.toml`，测试后 `rm -rf crates/mediaservo-server/config` 清理，`git status` 出现 `D crates/mediaservo-server/config/server.conf`（该目录原本已有 tracked 配置）。
- **根因**: 假设目录是自己创建的，没有先检查目录是否含仓库既有文件；`rm -rf` 递归删除把同目录既有 tracked 文件一并删掉。
- **解法**: 临时配置优先放独立临时目录/唯一子目录，只删除自己创建的单个文件；若必须复用既有目录，先 `git ls-files <dir>` 确认无 tracked 文件，清理时只 `rm -f` 自己写入的文件；误删后用 `git checkout HEAD -- <path>` 恢复并核对。
- **验证**: `git status --short | grep '^ D'` 应为空；`git ls-files crates/mediaservo-server/config/` 与 `ls crates/mediaservo-server/config/` 条目一致；`test ! -e crates/mediaservo-server/config/iceoryx2.toml`。
- **禁止**: 对未确认由本会话创建的目录执行 `rm -rf`；把测试临时文件放进已有 tracked 目录后递归删目录。

## PIT-335: MCP Python SDK 2.3.0 的 ToolError 会被包上一层前缀；精确错误 JSON 需直接返回 CallToolResult 并 override 未知工具 (2026-12-17)
- **症状**: `mcp-mcap.py` 工具内 raise `ToolError('{"error":...}')` 后，MCP 结果 content.text 变成 `Error executing tool <name>: {"error":...}`，不是契约要求的单个 JSON 对象；未知工具默认返回 `result.isError=true`，不是 JSON-RPC `-32602`。
- **根因**: SDK `ToolBase.run` 对 `ToolError` 加 `Error executing tool {name}: ` 前缀，`_handle_call_tool` 再把 `ToolError` 转成 `CallToolResult(is_error=True)`；`ToolManager` 对未知工具也抛 `ToolError`；而 `MCPServer.convert_result` 对直接返回的 `CallToolResult` 原样透传。
- **解法**: 工具包装捕获自身 `ToolError` 并返回 `CallToolResult(content=[TextContent(text=str(exc))], is_error=True)`；覆盖 `_handle_call_tool`，对未知工具抛 `MCPError(code=INVALID_PARAMS, message=...)`；schema/校验错误走 `-32602` 映射（review #1=C，待实施）。
- **验证**: `pixi run -e mcap mcp-selftest-mcap` 的 `access_denied` 错误可 `json.loads` 成功且 `unknown tool` 返回 `error.code == -32602`；直接对 stdio 发 `tools/call describe_slice /etc/passwd` 检查 text 无 `Error executing tool` 前缀。
- **禁止**: 在要求固定 JSON 错误负载的工具里直接 raise `ToolError` 而不接管；假设未知工具默认就是 JSON-RPC error。

## PIT-336: mcap Python 1.7 Writer.register_channel 无显式 id 参数——稀疏 channel id 需注入 pinned 私有字段并双向验证 (2026-12-17)
- **症状**: `write_slice` 允许 channel id 1..65535 任意唯一值，但 `mcap.writer.Writer.register_channel(topic, encoding, schema_id)` 返回内部递增 id（1..N），无法按输入 id=7/9 创建通道。
- **根因**: 上游 Python `mcap` 1.7.0 公开 API 没有 channel id 参数，id 由 `len(self.__channels)+1` 决定；消息打包按传入 channel_id 写入，重编号会导致读写不一致。
- **解法**: 固定 `mcap==1.7.0`，在 `_write_mcap` 注入 `writer._Writer__channels`、`_Writer__chunk_builder.add_channel`、`_Writer__statistics.channel_count` 并调用 `_Writer__maybe_finalize_chunk`/record builder；代码写 `shortcut:` 注释并记录升级条件（上游公开显式 id 参数时替换）；Python selftest 用稀疏 id 7/9 round-trip，Rust `mcap 0.26` 读回校验。
- **验证**: `pixi run -e mcap mcp-selftest-mcap` 的 `write_slice no schema and requested ids`/round-trip；`grep -n 'shortcut: mcap 1.7' scripts/agents/mcp_mcap_store.py`；本机 Rust `mcap 0.26 MessageReader` 读 fixture.mcap `count=2 first=1 1000 {...}`。
- **禁止**: 静默把请求的 channel id 重排成连续 id；用私有字段却不钉版本、不留 shortcut 说明、不做跨语言读回验证。

## PIT-337: mcap Python 流式校验必须显式调 breakup_chunk(validate_crc=True)；CRCValidationError 不是 McapError 且损坏 chunk 会级联噪声 (2026-12-17)
- **症状**: `verify_slice` 初版把 CRC 错映射成 `container_malformed`（漏 catch `CRCValidationError`）；对坏 chunk 若继续扫描，后续消息引用被跳过的 channel 记录，产生 100+ 条 `message references unknown channel` 级联 `container_malformed`，且在 DataEnd 再报一次 data-section CRC mismatch。
- **根因**: `mcap.stream_reader.CRCValidationError` 继承 `ValueError` 而非 `McapError`；`StreamReader(emit_chunks=True, validate_crcs=True)` 只校验 data-section CRC，chunk 压缩/CRC 校验发生在 `breakup_chunk(record, validate_crc=True)`；坏 chunk 内的 Channel 定义丢失后继续解析后续 chunk 会连锁报错。
- **解法**: `verify` 用 `StreamReader(emit_chunks=True, validate_crcs=True, record_size_limit=...)` + 显式 `breakup_chunk(record, validate_crc=True)`；异常映射顺序先 `CRCValidationError` 再 `McapError`/`struct.error`；记录第一个致命 chunk 错误（crc_mismatch/unsupported_compression/truncated_record）后停止扫描，避免级联；逐 code 夹具覆盖。
- **验证**: `pixi run -e mcap mcp-selftest-mcap` 的 `7 verify crc-bad.mcap -> crc_mismatch` 等逐 code 断言；`grep -n 'breakup_chunk(record, validate_crc=True)' scripts/agents/mcp_mcap_verify.py`。
- **禁止**: 只捕获 `McapError` 映射 CRC 错；在致命 chunk 错误后继续扫描并把级联 unknown-channel 噪声当独立错误；依赖 `validate_crcs=True` 自动校验 chunk CRC。

## PIT-338: MCP Python SDK 2.3.0 对非法 JSON 行静默丢弃、对 schema 失败返回 isError——协议错误需在接受层显式映射 (2026-12-17)
- **症状**: 向 `mcp-mcap.py` stdio 发 `{bad json\n` 或缺 `method` 的 JSON 帧：无任何响应、进程存活；发 `tools/call describe_slice {}`（缺必填 path）返回 `result.isError=true` 的 pydantic 校验文本，而不是 JSON-RPC `-32602`；Java SDK 社区 issue #1172 也记录非法 JSON 行期望 `-32700`。
- **根因**: pinned `mcp==2.3.0` 的 stdio 传输/调度层不把非法行转成 JSON-RPC parse error；`ToolBase.run` 把 schema 校验 `ValidationError` 包成 `ToolError`，`_handle_call_tool` 再转 `CallToolResult(isError=True)`；只有 unknown tool 可由配置层 override。
- **解法**: review #1 裁决 C：在 `_LocalMcapServer._handle_call_tool` 识别 `ValidationError` 并抛 `MCPError(code=INVALID_PARAMS, ...)`；原始非法 JSON 帧明确记为 SDK 传输层限制（不宣称支持 `-32700`），selftest 固定“坏帧后 server 存活且后续 tools/list 成功”；如未来要求完整 `-32700` 再评估自建传输层。
- **验证**: 复现命令发送 `{bad json` + 后续 `tools/list`；修复后 selftest 断言缺必填/错类型返回 JSON-RPC error、坏帧后连接可用；`grep -n '_handle_call_tool' scripts/agents/mcp-mcap.py`。
- **禁止**: 把 schema `ValidationError` 当业务 `isError` 返回却宣称协议级错误完整；假设 SDK stdio 会自动回复 `-32700` 或在坏帧后给出错误。

## PIT-339: 脚本化函数拆分把尾部调用同时留在两段——selftest 检查数 131 变 137；拆分后必须对照基线检查数 (2026-12-17)
- **症状**: 用脚本按标记把 `check_write_edges` 拆成 `check_write_existing_and_outside` / `check_write_special_targets` 并插入 wrapper 调用后，`mcp-selftest-mcap` 通过但输出 `== 137/137 passed ==`（基线 131）；多出的 6 条正是 `check_write_invalid_args` 被两段各调用一次。
- **根因**: 按行号切分时尾部的 `check_write_invalid_args(ctx)` 留在第二段，模板又在第一段/wrapper 补了调用；selftest 只断言最终 rc=0，没有把检查数作为显式基线差异审阅。
- **解法**: 脚本化拆分/移动代码后，立刻对比拆分前后的 PASS 计数与检查清单，确认 delta 全部来自预期新增；移除非预期重复调用（恢复到 131/131）并重跑 ruff/unittest/selftest。
- **验证**: `pixi run -e mcap mcp-selftest-mcap | tail -1` 的 `== N/N passed ==` 与拆分前基线对照；`grep -n 'check_write_invalid_args(ctx)' scripts/agents/mcp_selftest_mcap_write.py` 应只有 wrapper 一处调用（+ 定义）。
- **禁止**: 拆分后只看 rc=0 就认为无回归；不处理 PASS 数变化；用脚本按行切割移动多行函数后不复核尾部语句归属。

## PIT-340: 读允许根并集若盲目包含写根 env，无效写根（如 /etc）会静默扩大读面 (2026-12-17)
- **症状**: `code-review-and-quality` 评审发现 `allowed_read_roots()` 直接 `_read_root_entries()+_write_root_entries()`；设置 `MEDIASERVO_MCAP_WRITE_ROOTS=/etc` 后，读工具 `--describe /etc/definitely-missing.mcap` 返回 `not_found`（已过根白名单），而不是 `access_denied`；写操作本身仍会因非 owner 拒绝。
- **根因**: 读根集合把所有配置写根无差别并入，未复用写根有效性校验（存在/非 symlink 目录/当前 euid 属主/可写/不与读根重叠）；环境变量错误因此只影响写边界、却静默扩大读边界。
- **解法**: review #2 裁决 B（待实施）：`allowed_read_roots()` 先通过无副作用的写根结构校验过滤，无效写根不并入读允许根；`list_roots` 只展示有效根或明确标记；补 selftest 反例。
- **验证**: 修复后 `MEDIASERVO_MCAP_WRITE_ROOTS=/etc pixi run -e mcap python scripts/agents/mcp-mcap.py --describe /etc/definitely-missing.mcap` 应返回 `access_denied`；`pixi run -e mcap mcp-selftest-mcap` 新增反例通过。
- **禁止**: 从 env 收集的目录不经有效性检查就并入读允许根；只校验写操作而让同一配置在读路径生效。

## PIT-341: MCAP 消息字段有 uint 宽度上限；边界不校验会让越界值在 writer 打包时才报 struct.error 并误归 write_failed (2026-12-17)
- **症状**: `code-review-and-quality` 评审发现 `write_slice` 的 `messages[]` 只校验 `>=0`；传 `sequence=2**32` 时校验通过，写入阶段 `writer.add_message` 抛 `struct.error: 'I' format requires 0 <= number <= 4294967295`，最终返回 `write_failed` 而非 `invalid_argument`。
- **根因**: MCAP Message 记录 `channel_id` uint16、`sequence` uint32、`log_time/publish_time` uint64；`_validate_messages` 未校验上界，底层 `struct.pack` 在已创建临时文件后才失败；MCP 规范要求值越界属于工具输入校验错误（`isError:true` 可读反馈）。
- **解法**: review #3 裁决 B（待实施）：在 `_validate_messages` 显式校验 `sequence <= 2**32-1`、`log_time_ns/publish_time_ns <= 2**64-1`，越界在打开临时文件前返回 `invalid_argument`；补边界夹具。
- **验证**: 修复后 `write_slice_data(..., sequence=2**32)` 返回 `invalid_argument` 且无 tmp/final 残留；selftest 新增边界用例；`pixi run -e mcap mcp-selftest-mcap` 全绿。
- **禁止**: 把字段越界留给 writer 打包异常兜底成 `write_failed`；只校验下界不校验格式宽度上界。

## PIT-342: MCAP 无 schema JSON 通道 message_encoding 必须是 `json`；`application/json` 本地可读但 Foxglove 报错 (2026-12-17)
- **症状**: 宿主录制切片 `describe_slice` 显示 `message_encoding=application/json`、schema 0；Rust/Python reader 与 `verify_slice` 全通过且无警告，但 Foxglove 读取报错（官方文档：无 schema JSON 通道要求 message encoding `json` 且 schema ID 0）。
- **根因**: `SliceWriter::add_channel` 与 local-mcap 校验使用 HTTP media type `application/json`；verify 只认 `application/json`，漏报不兼容录制。
- **解法**: Rust `add_channel` 改 `"json"`；local-mcap 读/verify 兼容 `"json"` 与旧 `"application/json"`，verify 对旧编码告警 `legacy_json_encoding`；`write_slice` 默认输出 `"json"`，旧别名归一化为 `"json"`；Rust/selftest 增加编码与 schema 断言。
- **验证**: `cargo test -p mediaservo-diag --lib` 130 passed；`pixi run -e mcap mcp-selftest-mcap` 133/133；重新 build/deploy/restart host 后新切片全部通道 `message_encoding=json`、schema 0、local MCP verify ok 无警告。
- **禁止**: 用 `application/json` 作 MCAP channel message_encoding；只靠本地 reader 可读就认为 Foxglove 兼容。

## PIT-343: Foxglove Log 面板只识别 `foxglove.Log`/ROS Log schema，不看 topic 名；无 schema 的 `/diag/log/*` 不显示 (2026-12-17)
- **症状**: `/diag/log/*` 通道 `message_encoding=json`、`schema_id=0`，Foxglove Data 面板可见，但 Log 面板不列出；旧 payload 把原始日志字符串放在顶层 `line`，缺 `timestamp/level/message/name/file/line` 中的多数 required 字段，且 tee envelope 未解包（与 §1.9.3 L3 结构化字段偏差）。
- **根因**: Foxglove Log 面板按 schema 名识别 `foxglove.Log`（JSON `jsonschema`）/`rosgraph_msgs/Log`/`rcl_interfaces/msg/Log`，topic 名无特殊含义；current host-diag 直接写 envelope，`line` 与 `foxglove.Log.line`（uint 源码行号）冲突。
- **解法**: 裁决采纳方案 A：`foxglove_log::foxglove_log_payload` 解包 tee envelope 映射 `timestamp{sec,nsec}`、数值 `level`、`message`、`name=role`、`file`、`line`（原文改 `raw_line`），纯文本 `kind=text`/`level=0`；`SliceWriter::add_log_channel` 注册官方 `foxglove.Log`（`jsonschema`）；host-diag 与 server-diag 共用；local-mcap verify 对旧日志通道告警 `foxglove_log_schema_missing`。
- **验证**: `cargo test -p mediaservo-diag --lib` 135 passed；`pixi run -e mcap mcp-selftest-mcap` 134/134；build/deploy/restart host 后 `20261217-101058-log-000008.mcap` summary 含 `foxglove.Log/jsonschema`（1790 B），`/diag/log/*` channel schema_id=1，payload 顶层 required 字段合规，local MCP verify ok warnings=[]。
- **禁止**: 认为 topic 名或 JSON 出现 log 字样就能进 Log 面板；把原始日志字符串 `line` 与 `foxglove.Log.line` 混用。

## PIT-344: Foxglove Log 面板单 topic 无通配——per-role `/diag/log/<role>` 需 N 个面板；MCAP 应聚合到单 `/diag/log` 用 `name` 分 Namespace (2026-12-17)
- **症状**: Foxglove Log 面板的 Topic 选择框只能选一个精确 topic；输入 `/diag/log/` 只是搜索过滤（非前缀通配），下拉列出每个 role 的 topic，一个 Log 面板无法同时显示所有角色日志。
- **根因**: Foxglove Log 面板按单 topic 订阅，`Namespaces` 过滤所选 topic 消息中的 `name` 字段，不是跨 topic 聚合；ROS 2 `/rosout` 也是单 topic + logger name 模型。
- **解法**: 用户裁决方案 A：总线层保持 per-role `diag/log/<role>` 隔离，MCAP 写入层聚合到单通道 `/diag/log`（schema `foxglove.Log`，payload 顶层保留原 `topic`/`role`、`name=role`）；host-diag 与 server-diag 共用 `FOXGLOVE_LOG_CHANNEL`；旧 per-role 切片保留为历史格式。
- **验证**: build/deploy/restart host 后 `20261217-102943-log-000017.mcap` channels=`[/diag/log(json,schema_id=1), /diag/media, /diag/rtp]`，93 条日志聚合；local MCP `read_messages(topics=['/diag/log'])` 返回 `name` 含 streamer-cam0/streamer-generator 等多角色，verify ok warnings=[]。
- **禁止**: 把 topic 选择框 `/diag/log/` 当通配前缀；在 MCAP 按 role 拆日志 channel 却期望 Foxglove 单 Log 面板汇总。

## PIT-345: CC25 限制 telemetry/video/* 仅 Capture 角色可发布；共享 iceoryx2 环境会令 host-diag 订阅 attach 报 SystemInFlux (2026-12-18)
- **症状**: 用 `framebus_pub_loop ... json`（Role::Recorder）发布 `telemetry/video/cam0` 时 panic `AclDenied`；同一机器上已有 live host/capturer 实例时，host-diag 的 `attach_log_subscriber` 可能在 1s 重试后失败 `SystemInFlux`，导致 e2e 只能收到自采样通道。
- **根因**: `NodeAcl::can_publish` 的 CC25 规则禁止非 Capture 角色发布相机状态命名空间；iceoryx2 0.9.3 固定共享运行时根（/tmp/iceoryx2 + /dev/shm/iox2_*），共享环境有活动服务时新订阅创建会 SystemInFlux。
- **解法**: e2e 的 `telemetry/video/*` 使用 Capture 角色/非-json 路径（或真实 capturer）；需要 bus 的 e2e/测试在 clean-bus CI 运行，脚本在本地共享环境失败时按 blocked 记录，不用自采样模块测试冒充通过；验证前检查 live 实例，勿随意清共享 SHM（PIT/C25 约束）。
- **验证**: `bash scripts/e2e-foxglove-bridge.sh`（clean bus 环境通过；共享环境记录 blocked）；`cargo test -p mediaservo-host --test foxglove_bridge_security -- --nocapture`（不依赖 bus，5 passed）。
- **禁止**: 用 Recorder 角色发布 `telemetry/video/*`；在共享活动实例环境清空 `/tmp/iceoryx2` 或把 `SystemInFlux` 当作测试通过。

## PIT-346: 共享 iceoryx2 总线可用项目本地 config/iceoryx2.toml 隔离；官方 Foxglove Studio 2.9.0/网页版有账号登录墙 (2026-12-18)
- **症状**: 本机存在 live host/capturer 实例时，`scripts/e2e-foxglove-bridge.sh` 的 host-diag 订阅 attach 报 `SystemInFlux`；下载官方 Foxglove Studio 2.9.0 linux-arm64 桌面版（X11 `:0` + CDP）及访问 `https://app.foxglove.dev/` 均停在账号登录页（“Create a free account / Sign in”），无法完成 O-4 UI 验收。
- **根因**: iceoryx2 0.9.3 支持项目本地 `config/iceoryx2.toml`（cwd 相对路径）覆盖 `[global] root-path`/`prefix`；共享根有活动服务时新订阅创建冲突。Foxglove Studio 2.9.0 与网页版账号墙为上游产品行为，无离线/跳过入口，不得用自定义网页或模块测试冒充真实 UI。
- **解法**: e2e 在临时工作目录写 `config/iceoryx2.toml`（独立 `root-path` 与 `prefix`）并让 host-diag/发布者以该 cwd 运行，实现 clean-bus 隔离且不触碰 live host SHM；O-4 保持 blocked，需用户登录 Foxglove Studio 后连接 `ws://127.0.0.1:8765` 核验 Log/Plot/Raw Messages/Namespaces 并记录证据。
- **验证**: `bash scripts/e2e-foxglove-bridge.sh` → `e2e-foxglove-bridge: OK`（8 通道 jsonschema 全过）；live bridge Python WS 实测真实 `/diag/log` level 2/3/4（capturer-generator/capturer-warn）。
- **禁止**: 在共享活动实例环境清空 `/tmp/iceoryx2`；把签名/网页自造客户端或仅 mcap/schema 校验当作真实 Foxglove Studio UI 验收。

## PIT-347: 随包预编译 FrameBus 工具携带构建机绝对 RUNPATH，目标机优先加载旧 libmediaservo_link.so 报 undefined symbol (2026-12-23)
- **症状**: 解压 `msrtc-host-0.2.0-rc.2-linux-arm64.tar.gz` 后运行 `./bin/msrtc-framebus-top|stats|viewer` 报 `undefined symbol: mediaservo_link_list_topics_info`（msrtv055 截图）；同包 `lib/libmediaservo_link.so` 实际导出该符号。
- **根因**: 三个工具由 `install(PROGRAMS target/examples/bin/...)` 从构建树直接拷入包/出树，CMake 不重写 RPATH；工具 RUNPATH 为 `.../target/{debug,release}:.../.pixi/envs/default/lib:$ORIGIN/../lib:...`，清空 `LD_LIBRARY_PATH` 后 `ldd` 仍解析到构建机 `target/.../libmediaservo_link.so.0`。目标机若有同路径旧构建库（rc.1 之前，无新 C ABI 符号），动态加载器先命中旧库。`BUILD_RPATH "$ORIGIN/../lib"` 仅影响 CMake 自动项，显式 `-Wl,-rpath` 仍在。
- **解法**: 新增 `cmake/install-fix-framebus-rpath.cmake`，在 `MediaServoAppTree.cmake`（host）与 `MediaServoBindings.cmake`（SDK delivery tree）install 阶段扫描 `bin/*framebus-{stats,top,viewer}`，用 readelf 取旧 RUNPATH 后 `file(RPATH_CHANGE ... NEW_RPATH "$ORIGIN/../lib")`；新增 `scripts/gate-package-rpath.sh`（`--self-test` + 真实 tar 校验）并接入 `all-gates.sh` 与 `e2e-package.sh`。
- **验证**: `bash scripts/gate-package-rpath.sh --self-test` 通过（合成污染 ELF 被改为 `$ORIGIN/../lib`，无关 binary 保持原 RPATH）；旧 rc.2 host tar 跑 gate 红（positive control）；rc.3 host/sdk/sdk-native tar gate 通过；`env -u LD_LIBRARY_PATH ldd` 解析到包内 `bin/../lib/libmediaservo_link.so.0`。
- **禁止**: 用 `install(PROGRAMS)` 直接把带构建期 RPATH 的可执行文件拷入包而不规范化 RUNPATH；只清 `LD_LIBRARY_PATH` 或只看 `readelf -d` 里是否存在 `$ORIGIN/../lib` 就认为包可迁移；把设备 `undefined symbol` 当作库版本缺失而盲目重编库。
