# MediaServo Status

**生成**: 2026-12-17 | 决策: 120 条目 (D196-D315, 含跳号) | Phase: 3 完成 + deck 三域 + field + diag/weaknet

> Archived convention references C36-C42 (cited below) are defined in the shell memory archive; they are historical references, not active child conventions.

| Crate | 单元测试 | e2e | 备注 |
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
| mediaservo-field-c | 4 | — | C ABI 绑定 (bindings/c) |
| mediaservo-diag | — | — | 诊断黑盒：采集/切片/触发/上传 (Phase S) |
| mediaservo-weaknet | — | — | 弱网模拟/测量工具 |


> Archived: 7-9 月条目已按 archive exception 移入 `status-archived.md`（2026-11-27，原文逐字保留）。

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

> 2026-11 至 2026-12-03 的逐条记录已移入 `status-archived.md`（2026-12-03 归档，逐字保留）。

## 2026-12-07: 0.1.5 打包统一 + S6 重建 + bindings 独立树

- D310 裁决 1–7 全部落地：image 工作集→`out/images/` + arch 归档→`out/packages/`（MANIFEST os/arch、`.env` 排除）、sdk arch 归一 + versioned wrapper + brand env 优先、bindings 独立真实树并退 `refresh_window` 窗口（复用 `STALE_GLOB` 清扫）。
- PIT-279 裁定 A（用户）：web 为独立 JS/TS 交付单元，SDK `complete` 只算 native/python/node。
- S6 全量 0.1.5 重建：host/server/sdk/sdk-native/sdk-field/sdk-client/image 全部 0.1.5 出包并核验（client `.so` 含 `e2e_valid`/`native_qoe`；web bundle 含 `trailer`/`msr_latency`；bindings 无混版 `.so`）。
- 仍挂账：V6 弱网上车采集、S6 发布说明、双仓推送。PIT-283（host 包 identity.json 共享 device_id）已修 A：打包排除 identity.json，站点 init 逐实例生成，已重打 host 包验证。

## 2026-12-08: link-open-subscribe B1–B4 + 两轮独立评审修复

- B1 Rust `attach_open` / B2 C ABI（`ERR_ACL_DENIED -8`、`WIRE_MAJOR_MAX`）/ B3 C++ `Bus::attach_open` / B4a/B4b 示例回落 + C 兼容 `link_discovery.h` + README 安全五点：全部落地并实测（ABI 19==19、examples e2e PASS、C 冒烟 rc=0/越权 rc=-8）。
- 两轮独立评审（evidence-critic + code-reviewer）共 3 Blocking + 多项 Optional，全部处理：PIT-286 根因更正为 mtime（原判 manifest 有误）、守卫改 `rm -f` 单文件并指向真的 presets 清单、C 头补 `<stdio.h>`、裸族名改为拒绝（消除静默 0 帧）、C ABI 三层错误码、`attach_local` 复用 helper（净 -16 行）、唯一 id 测试改真建两 bus。
- 新增门：`scripts/check-link-discovery-parity.sh`（C/C++ 两份发现头的相对根表比对）。
- 仍挂账：viewer 未真构建（需 X11/imgui）；`e2e-bindings` 的 server key-frame 段需活容器；O1/O2/O4 未裁。

## 2026-12-09: deploy-ffmpeg-chain 全刀落地（T1–T7 完成）

- deploy host 四层连环修全绿：T1 examples 注册表问 cargo（qoe_probe FATAL 根修）、T2 四 bindings build.rs 删 version-script 行（ABI 零泄漏 19/8/34 全 public）、T3 deploy init 注入 LD_LIBRARY_PATH（RUNTIME_LIB_DIR）、T5 ffmpeg 收窄到 host-recorder 单 bin 的初版（7 bin NEEDED=0、recorder=6；随后 deck 禁用轮 D1 暂停：required-features 移除、recorder NEEDED=0、`backend-ffmpeg` 空定义——当前合法构建命令为裸 workspace 包，见 D311 amendment）。
- D311 十九项裁决全落地：field 断 deck（裁决 B，D230 supersede 注记在案）+ 双构建面 + 三级断言 + rpath `$ORIGIN/../lib` + ldd 闭包 bundle（禁手写清单）。
- 四个常驻闸挂 all-gates：`gate-ffmpeg-isolation.sh`（全矩阵，quick+full 双档，12 产物缺=SKIP）、`gate-no-deck.sh`（G1 执行时修订：compile_fail doctest 实测恒绿假守卫→换 cargo tree+git grep 双判据）、`gate-example-registry.sh`（G4）+ e2e-deploy-host 闸 3（env -i 实跑，非 127 判据）。三闸全双向证伪。
- e2e-deploy-host 全链 RC=0（含顺手修 PIT-283 欠的同步账：identity.json 断言翻转，用户裁决）。
- 记忆四笔：D311、D230 supersede、PIT-303（native-lib 沿依赖边广播，required-features 挡不住）、C75（连坐排查纪律+守卫必须真跑证伪）。
- 待办：T8 六批提交（§6 批次纪律）；all-gates quick 全量跑超时（570s）未完整过（编译段卡 server stub --all-targets，三新闸单验全绿）。

## 2026-12-09: webrtc-sys NVIDIA 硬编探针修复（未提交）

- 根因：`CUDA_HOME` 被 PATH 式冒号追加污染（`~/.bashrc:121` → `:/usr/local/cuda-11.4:...`），`vendor/webrtc-sys/build.rs` 把整串当单一路径探测 `cuda.h` 失败 → 静默跳过 NVIDIA 腿（只打一行 warning，产物里工厂代码全无）。
- 修法：探针改候选列表（第一个非空段，全空/未设回退默认 `/usr/local/cuda`），13 增 4 删；用户机器的 `.bashrc` 未代改。
- 验证全链：webrtc-sys RC=0（GCC14×CUDA11.4 头文件墙实测未出现）· warning 归零 · 11 个 nvidia 源全编 · cxx 静态库 541 nvidia 符号 · field-c cdylib 1682 nvidia 串 · Jetson 腿（nvbufsurface/v4l2 NEEDED）未受影响。
- 记忆三笔：PIT-296（脏环境变量骗过静默探针）、PIT-297（dlopen 依赖不能用 UND 符号否证）、PIT-298（产物归属认错：field rlib vs field-c cdylib）。
- 仍挂账：deck 禁用语义未裁（用户喊停）、examples C 例 conda-ld 墙 A/B/C 未裁、T8 六批提交等令；memory-index 门在本轮之前已红（pitfalls 298≠293、conventions 67≠68、decisions 115≠116），本轮保持差值未加剧。

## 2026-12-14: decision-lenses 技能移植（mechanism-porting，user-ruled A）
- 机制：任何“选项集”出现时三视角默认开启——社区/主流做法（**每行标注证据口径**：本会话一手核对 vs 模型记忆）、跨版本视野的长期账、明确推荐或 no-contest。
- 来源：用户提供的提案文本；机制移植而非内容移植——正文改英文（C49 英文门），去掉来源仓的触发标记与决策编号引用，“适用范围”重映射到本仓实际技能。
- 落点：`.agents/skills/decision-lenses/SKILL.md`（新，技能数 39→40）；`adjudication-walkthrough` 第 3 条新增证据口径要求、第 5 条指向本技能、Relations 加一行；`TRIGGERS.md` 加一行 + 一条边界说明；来源台账 `docs/reference/visiaengine.md` 登记。
- 验证：英文门对本轮 4 个文件无新增 CJK（门本身红是既存：`23-binding-guide.md` / `fake_drills.rs`）；新技能引用的 5 个技能目录均存在；`agents check` 识别到新技能（需 sync 生成层）。
- 开放项（非本轮范围，user-ruled A 登记）：`CONSTRAINTS.md` 门清单计数由 `cli.py sync` 生成，当前输出 61，而 `all-gates.sh` 的 `gate "` 字面站点为 60（HEAD 与工作树一致），HEAD 中旧值 57 三者互不一致——生成器计数口径与字面不同（疑含内联/条件调用）。生成层按纪律随 sync 提交；口径核对另立。
- 适配面复核（用户质询后）：子仓自身生成层（`SKILL.md` 目录块 / `AGENTS.md` / `.codebuddy`+`.qoder` 链接）此前**漏 sync**，已补齐（`cli.py check` 5 处漂移→clean，二次 sync 0 写入）。`PolyOrch/.agents/skills/` 是独立仓库的冻结分叉（10 技能，2026-10-16 后未动，无生成器同步），**不镜像**新技能，留给其所有者。

## 2026-12-16: 多会话/多分支并行开发治理（裁决 A 最小增量）

- 用户选 A：不新增技能/平台/门禁；补 2 个现有 skill（`branch-isolation-and-closeout`、`parallel-subagent-delivery`）+ 2 条 common rule（`development-workflow`、`lesson-memory`）+ 父仓 `.opencode/opencode.json` 的 `worktree.directory=../ms_rtc-worktrees`。D313/C79/PIT-318 入册。
- 要点：一任务一 worktree + 一分支 + 一会话；主工作区唯一集成线；热点单写者；共享 `3rdparty/MediaServo/target/` 与单运行时车道；子仓任务分支串行合入 `main` 后父指针指向合并后提交；子模块 worktree 在 Git 2.25.1 需 `./msrtc.sh init` 和清理 `--force`（确认干净 + 用户同意）。
- 验证：`agents check` / `skill_lint` / `rules_lint` / `MEMORY-INDEX` / `NUMBERING` / JSON / `git diff --check` 全绿；`ci` 剩余红项为既存 G1 golden 漂移、commit-lint 历史提交、child-refs 高水位（本笔记同步更新）和 16 个既存英文门文件；native Windows 与 OpenCode 原生 worktree 子模块自动初始化未实测。

## 2026-12-16: repo-audit Full #6

- Scope: 11 local domains (static/deep subset), 2B/2C external scan, 2D eight-asset inventory; heavy cargo/e2e gates not re-run.
- Local gates: 15 PASS / 4 FAIL. FAIL: tools-check (GATE-GUARDS: docs-numbers + no-parent), english-only (16 files), docs-numbers (PIT-290..295 ghost), brand-neutrality (7 files). Parent `./msrtc.sh ci`: FAIL (G1 golden drift; commit-lint history); parent memory ownership PASS (95,566 B <= 98,304 B). Heavy gates: not re-run (cargo check/clippy/test, all-gates --full).
- Findings: P1/BLOCKING new NO-PARENT regression in `branch-isolation-and-closeout/SKILL.md` (12 parent literals) + `development-workflow.md:178` from commit `52d79b5`; GATE-GUARDS red. P1 pre-existing: docs-numbers PIT-290..295, parent golden drift, commit-lint history. P2: 3 orphan scripts (`e2e-server-diag.sh`, `check-bindings-fresh.selftest.sh`, `e2e-deliver-diag.sh`), 16 CJK files, 7 brand hits. Info: parent memory 95,566/98,304 B; child ledgers 660,908 B indexed (no prune).
- External: no P1 installs. P2 reference-only (not security-cleared): addyosmani/agent-skills, full-stack-skills/rust-skills, rewrite-rs/skills, po4yka/rust-skills, jbr/cargo-mcp, github/github-mcp-server. Rejected: anthropics/skills (license not detected), VoltAgent/claude-code-skills (1000+ low specificity), ECC (constitution/overlap), B143KC47/autoskills (2 stars); superpowers and shadcn/improve patterns already present.
- 2D: agent_lint/check_quotas/skill_lint/rules_lint/gate_mcp all PASS; 40 skills, 10+1 roles, 4 teams + router, 3 MCP; memory has no 2D asset home -> 3D candidate (needs user ruling).
- Dismissal log: (1) openspec skill descriptions "duplicate" = YAML folded parse artifact, full text distinct; (2) 48 repeated rule headings = per-language template sections, rules_lint/rule_ref pass; (3) build/out/target absent from STRUCTURE tree = generated territories; (4) non-exec helper/test scripts = invoked explicitly, scripts_lint pass.
- 3D candidates: NO-PARENT repair; PIT-290..295 VOID/restore; parent golden re-shot; commit-lint debt; 16 English + 7 brand repairs; 3 orphans wire/delete; memory ninth-asset ruling; no new skill install this round.

## 2026-12-16: doc-audit full（20 项裁决全部 A 实施）

- 4 条并行 lane（决策验证、文档一致性、agent 系统、缺口优化）+ 复审修订后合并 20 项；全部按 A 修复，未新增裁决编号。
- 主要落点：认证/安全/TLS/运维/错误码/CI/升级/SDK/版本/路线图/索引/归档文档；agent 生成器（memory digest 非英文标题保留 ID、YAML folded description、TRIGGERS 单一路由、父仓 instructions 覆盖校验）；记忆账本消歧与重复 ID 门禁。
- 验证：tools-check（ruff + guards + 87 tests）、parent ci、父子 agents check（0 drift）、doc links/promises/numbers/english/brand/book、`cargo check -p mediaservo-webrtc` 全绿；未跑 `all-gates --full` 全量重门。
- 待办：本轮改动尚未提交；deck 禁用语义仍挂账（用户喊停）；AUTH-1 安全债（12h TTL、无盐 SHA-256、全局限流）与 TLS min-version 配置为 backlog。

## 2026-12-16: camera-chain CC37–CC41 实施与复审修复
- 子仓 `88c661ab` / 外仓 `69dd2169`：S5 硬门恢复 h264 auto→software（B6-0 未闭不得改 auto）；CC38 V4L2 转码接 `FramePool` + `alloc_count`/write-pass 夹具 + MJPG scratch 复用；CC39/CC40 `source backend` 默认 auto→resolved v4l2、非法值 validate 拒绝、显式不改写、启动/`capture stats` 打印；CC41 状态竖切片（monitor `telemetry/video/<id>` → 协议 additive state/reason/message + `last_apply_error` + 一次性 `stopped` → server 透传 → admin 展示），`last_apply_error` 实例根脱敏+256B 截断；复审修复 FrameBus probe builder 与 `topic_service` 统一、DeviceLock `/tmp` 回退 0700、streamer 订阅状态主题、S-4 tee 字段测试。
- 验证：media 28、link acl 10/framebus 8、common protocol 72、host lib 153、host-capturer 7、host-agent 2、token_cli 21、capturer_framebus 5、diag_tee 4、status_report_e2e 1、flow_e2e camera_status 1、webrtc rtp 7、server no-default status 4；`cargo check -p mediaservo-media -p mediaservo-link -p mediaservo-host --all-targets` 通过；DOC-LINKS ✓。
- 记忆四笔：PIT-319（S5 硬门）、PIT-320（FrameBus 静态配置/probe）、PIT-321（spawn 测试残留+高负载 timing 假失败）、C80（零分配计数/稳态复用证明）。
- 仍挂账：CC37 真机/硬件/人工项（V4L2 D-state、F3/F5、E2/E3、B6-0/30min 黑屏、MJPG CPU、真机 systemd、E1 书面确认）；旧 SHM service Incompatible 残留风险（apply step4 可清）；`www` 缺 pnpm/node_modules 未做 TS typecheck/build；完整 workspace 与默认特性 server 测试未跑；`flow_e2e::real_capturer_flow_then_stall` 在当前高负载下失败（18 帧 vs >20，PIT-321）。

## 2026-12-16: host-config-unification 实施收口（T1–T7 / T9–T12；T8 另批）
- 配置单文件化：host.yaml/server.yaml 内 `diag.runtime` 字段级热加载；`mediaservo-diag` 两阶段解析 helper（提取/剥离 runtime，静态 `deny_unknown_fields` 不放松）、`RuntimeWatch::load_main` 主配置+legacy fallback/冲突 WARN/启动非法 defaults+WARN；`mediaservo-host` 新增 `config_core::static_hash` 规范化静态指纹并切换全部 hash 消费者（raw hash 仅留 host-agent 文件监听）；`mediaservo-server` 新增 `config_loader::load_static_server_config` 收拢所有真实 ServerConfig 入口（含 metadata 安全快照）。
- 迁移/CLI：`mediaservo-diag::migrate` 共享矩阵（dry-run/仅 legacy/一致/冲突拒绝/prefer-main|legacy/校验失败不动文件/备份+`.legacy.<ts>`/原子替换+回滚）；host `config migrate|validate` + server `config migrate`；新 init 只生成主配置（host 模板注释 runtime，server 模板含 runtime），不再生成 `diag.runtime.yaml`；doctor 显示配置路径/legacy/runtime source。
- 残留安全：`mediaservo-host::residue` 共享 `classify_survivor`（owner/home 同一词法规范化；UnknownOwner 不入当前门禁/默认清理）、owner 状态探测 Missing/Idle/Active/Unknown（Active/Unknown 默认拒绝，需 `--allow-live-owner --yes`；外部另需 `--owner`）、`residue list` 双区块只读输出、`residue clean` dry-run/`--yes`/`--force`/身份复核/pidfd 优先+Unsupported 降级 WARN/ESRCH 不降级/权限错误不升级；`path_safe::quote_shell_arg` + start/apply/restart/stop/host-agent residue hint（ApplyState/ledger 短 reason 不含 hint）。
- 验证：diag 118；host config_core 39、residue lib 34、residue_cli 15、config_cli 8、host bin 45、host-agent 4、path_safe 14；server lib 248(+4 ignored)/bin 111 + server_diag_e2e；diag 四件套整合测试全绿；config_push_e2e 3 绿（进程数期望含已落地 host-diag 修正为 7）；`scripts/e2e-diag.sh` / `scripts/e2e-server-diag.sh` exit 0；DOC-LINKS ✓、父仓 `agents check` ✓、diff check ✓。
- 只读现场证据：`docs/plans/host-config-unification/evidence/residue-2026-12-16.md`（旧 4 进程仍在，默认 list 不再误判当前实例；未杀进程）；`docs/plans/host-config-unification/PLAN.md` 状态回写，`diag-blackbox` 计划加载体指针。
- 仍挂账：真实 `/tmp` 旧实例进程终止需用户显式 `residue clean --owner ... --yes`（Active owner 加 `--allow-live-owner`）；`crash_recovery` 在残留进程环境下 frame 等待 0 帧失败待清理后复跑；T8 legacy 移除另立/另批；`ros_bridge.yaml` 物理迁出与在线配置推送不在本轮。

## 2026-12-17: 状态/diag 路径与启动失败提示收口

- `status` 增加 `msrtc-server-diag` 行；`start/restart` apply 后检测失败进程并打印 `last_error`/stderr 尾/日志路径（约 1.8s 窗口）；`logs diag` 支持。
- diag 默认路径 `var/diag`→`run/diag`，`diag-capture`→`run/diag-capture`（`capture_dir` 单源、init 建目录 0700、compose 5 卷、docs 34/35 同步）；live `out/server` 已迁移，`var` 已清空删除。
- 评审阻塞修复（用户裁决 A / D315）：`--no-web` 只去 web、保留 weaknet+diag；失败检测按 `expected_apps` 过滤；提示语/logs/测试/注释已收口。
- 验证：lifecycle 110、common 158、diag 103、server_diag_e2e 通过；clippy clean；live status exit 0 + run/diag 出片；compose YAML+安全门通过。未做：Docker 镜像重建、live `--no-web` e2e（同机 iceoryx 总线冲突）。

## 2026-12-17: diag-slice-crash-resilience 实施与代码评审收口（未提交）

- T1–T7 全部落地：mediaservo-diag 共享 `.mcap.tmp` salvage/quarantine（官方 mcap streaming reader + CRC 预校验 + 有界扫描）、host/server 启动自动恢复、`diag.runtime.fsync_interval_secs` 默认 1s/0 关闭、SliceWriter 目录 fsync + sync_data seam、host/server SIGTERM/SIGINT 优雅 close（250ms drain）、host/server 有序停机（非 diag→diag 最后）与 5s 有界等待。
- 代码评审 R1–R7 全 A（user-adjudicated one by one）：FrameBus SystemInFlux 1s 指数退避重试、metadata 16MiB 聚合上限、残留计数统一 owned 普通文件、recovering temp 启动清理、所有 app stop_timeout_secs=5 + 耗时强杀判定、注释归属、证据回写（见 `docs/plans/diag-slice-crash-resilience/evidence/crash-recovery-2026-12-17.md` §6）。
- 验证：diag lib 130 + tests 1；host lib 202；server lib 225/3 ignored + bin 117；link retry 单测；host_stop_shutdown 3；server_diag_e2e 隔离 root 连续 3 轮 3 passed；e2e-diag/e2e-server-diag exit 0；clippy diag/link clean；agents check/DOC-LINKS/diff check ✓。
- 记忆七笔：PIT-330（mcap Writer Drop 自动 finish 破坏 crash fixture）、PIT-331（oxmgr 超时强杀 rc=0）、PIT-332（SystemInFlux 25ms 重试窗口过短）、PIT-333（sibling 旧 oxmgr 覆盖 PATH）、PIT-334（复用已有仓库目录后 rm -rf 误删 tracked server.conf）；C83（单条+聚合资源上限）、C84（诊断临时文件 owned 普通文件范围统一）。
- 仍挂账：改动未提交/未推送；quarantine 无自动清理策略；Jetson/慢盘 fsync/stop 边界待真机；既有 `translate.rs` 6 项旧断言失败与 host clippy 4 项基线告警不在本轮。

## 2026-12-17: diag-mcap-mcp M2/M3 落地 + code-simplification + 代码评审裁决（未提交/未推送）

- M2/M3 已落地：`pixi.toml` 独立 `mcap` env（`mcp==2.3.0`/`mcap==1.7.0`/`lz4==4.4.5`/`zstandard==0.26.0`）+ tasks；`scripts/agents/mcp-mcap.py` + `mcp_mcap_{common,store,verify}.py` 提供 6 工具（list_roots/list_slices/describe_slice/read_messages/write_slice/verify_slice）+ 边界/原子写/流式校验/调试 flags；`scripts/fixtures/mcap/` 提交 4 夹具 + PROVENANCE/SHA256SUMS；`mcp_cli.py` 通用 `probe` 在 pixi env 内执行 + `test_mcp_cli_probe.py`；registry/`.agents/mcp.json` 登记 + 两仓 `agents sync` 生成全部宿主面；`all-gates.sh` 接线 quick `mcp-selftest-mcap` + `--full` `mcp-perf-mcap`。
- code-simplification：`mcp-mcap.py` 1220→4 个域模块（入口 204 + common 262 + store 441 + verify 273，单文件 <500）；selftest 1244→5 个模块（入口 125 + support/read/write/system），修复拆分时重复调用导致的 137→131 检查数偏差。
- 验证：`pixi run -e mcap mcp-selftest-mcap` 131/131；`pixi run -e mcap mcp-perf-mcap` 275.6MB 合成片 0.76s / 65.3MiB（threshold 128MiB/10s，evidence `out/mcap-perf.json`）；`mcp_cli.py status` 显示 `local-mcap 2.3.0`；`mcp-launch.sh local-mcap` 握手列 6 工具；Rust `mcap 0.26` 读回 Python `write_slice` 输出 count=2 first=1 1000；ruff + 91 unittest 通过；`gate_mcp`/agents check/DOC-LINKS/DOCS-NUMBERS/diff check 通过；`all-gates.sh` quick 中 `mcp mcap selftest` 通过（整体另有 12 道无关既存/环境门红）。
- code-review-and-quality 评审：7 条 Optional/Nit/FYI 逐项裁决 user-adjudicated one by one = C/B/B/A/A/A/A（#1 schema 畸形请求映射 `-32602` + 原始非法 JSON 帧记为 SDK 限制；#2 只读校验过滤无效写根后再并入读根；#3 write_slice uint 上界校验归 invalid_argument；#4 删 `Context.add_client`；#5 合并 `_stream_error` 重复分支；#6 同步 README 行尾状态；#7 补齐 5 类 selftest 反例/正例）。已回写 `docs/plans/diag-mcap-mcp/PLAN.md` §8 第四轮；**7 项代码修复待实施**。
- 记忆七笔：PIT-335（MCP SDK ToolError 前缀/未知工具 isError → CallToolResult+MCPError）、PIT-336（mcap Python Writer 稀疏 channel id 私有字段注入）、PIT-337（mcap 流式校验 CRCValidationError/breakup_chunk/级联停止）、PIT-338（MCP SDK 非法 JSON 行静默丢弃与 schema isError）、PIT-339（脚本化拆分重复调用/检查数基线）、PIT-340（无效写根扩读面，待实施 #2）、PIT-341（MCAP uint 宽度边界，待实施 #3）；C85（MCP server 独立 env/registry/probe/宿主面单源）。
- 仍挂账：改动未提交/未推送；评审 #1–#7 修复未实施；`all-gates.sh --full` 未跑；真实宿主 MCP 客户端实连与 TOCTOU 压测未做。

## 2026-12-17: Foxglove MCAP 解码修复（application/json → json）

- 根因：录制通道 `message_encoding` 用 `application/json`；Foxglove 无 schema JSON 要求 `json` + `schema_id=0`。Rust `slice.rs::add_channel` 改 `"json"` 并加编码/schema 断言；recovery/server e2e 夹具同步。
- local-mcap：读/verify 兼容 `json` 与旧 `application/json`，verify 对旧片发 `legacy_json_encoding` 警告；`write_slice` 默认输出 `json`，旧别名归一化；fixture.json/SHA256SUMS/selftest 更新（133/133）。
- 验证：`cargo test -p mediaservo-diag --lib` 130 passed；ruff、4 unittest、`server_diag_e2e --no-run` 通过；`./msrtc.sh build host` → `deploy host --prefix out/host` → `msrtc-host restart out/host`；local-mcap MCP stdio 实测最新数据/日志切片全部通道 `json`、schema 0、verify ok 无警告（日志片恢复 11 通道：log/media/rtp）。
- 记忆：PIT-342。旧录制切片仍为 `application/json`（verify 告警，未批量转换）；改动未提交/未推送；评审 #1–#7 修复仍未实施。
- 2026-12-17 裁决（Foxglove Log 面板）：采纳推荐方案 A——`/diag/log/*` 升级 `foxglove.Log` 并聚合到单 MCAP channel `/diag/log`（总线仍 per-role）；新增 `foxglove_log.rs` + 官方 `assets/foxglove.Log.json`；`SliceWriter::add_log_channel` 注册 schema；host-diag/server-diag 共用 payload 转换（timestamp/level/message/name/file/line，原文 `raw_line`，纯文本 kind=text/level=0）；local-mcap verify 对旧日志通道告警 `foxglove_log_schema_missing`；新录制 `20261217-102943-log-000017.mcap` channels `[/diag/log, /diag/media, /diag/rtp]`，`/diag/log` schema_id=1、93 条日志多角色聚合，local MCP read `/diag/log` + verify ok 无警告。记忆 PIT-343/PIT-344。
- 2026-12-17 裁决（非日志媒体 topic + deck）：`/diag/media` 拆为 `/diag/media/stream`（推流 MediaSample）与 `/diag/media/source`（出图/源 CameraStatus + source/ts_wall）；host-diag 订阅 `telemetry/video/<source>`；实体 id 留 payload；后续 deck 按同规则按域/阶段分子 topic。host 实测新日志片 channels `[/diag/log, /diag/media/stream, /diag/media/source, /diag/rtp]`，local MCP verify ok。同步更新 `docs/reference/diag-channels.md`/README、`diag_sampling` 测试、`server_diag_e2e` 测试、`e2e-server-diag.sh` 脚本（旧 `/diag/log/server` 期望改为聚合 `/diag/log` + foxglove.log payload 断言）；server e2e 在当前共享 iceoryx2 环境仍遇 SystemInFlux（既存环境问题），server 代码编译与单测通过。记忆 C86。
- 2026-12-17 裁决（host 单 mcap）：host-diag 合并自采样 `SelfSampler` 与日志/媒体 drain 到同一个 `SliceWriter`，每个 slice window 只产出一个 `<timestamp>-<seq>.mcap`，不再产出 `-log-` 文件；`recorder::record_with_events` 复用 `SelfSampler`，旧 `-log-` 文件仅影响序列续号兼容。更新 `diag_sampling` 单文件断言、docs/plan/PROVENANCE。
- 2026-12-17 裁决（diag 可读数值显示 A 纯数值）：新增 `mediaservo-diag::units` 数值换算/取整 helper；保留 raw base-unit 字段，新增派生**数值**字段（单位进名）：system `cpu_percent_1dp`/`mem_*_gib`/`swap_used_gib`/disks `used_gib,total_gib`/networks `rx_mib,tx_mib`；gpu `freq_mhz`；process `cpu_percent_1dp`/`rss_mib`/`virtual_mib`；media/stream `fps_1dp`/`bps_mbps`/`bytes_sent_mib`；无字符串字段。server 自采样复用 sampler 自动获得；更新 diag-channels 文档、sampler/diag_sampling 测试与记忆 C87。

## 2026-12-18: unified-logging Phase 1–5 实施（工作树未提交/未推送）

- Phase 1–4：新增 `docs/reference/logging.md`（边界/初始化矩阵/级别/allowlist/检查）；host-controller/emergency/recorder/diag main+tasks/legacy 与 server_diag/diag 库运行时打印转 tracing；host-diag/server_diag 入口顺序固定 parse→init→config/recovery/runtime；10 个活跃 daemon bin 加 crate 级 `#![deny(clippy::print_stdout, clippy::print_stderr)]`；新增 `logging_contract` 测试与 `scripts/check-daemon-logging.selftest.sh`；all-gates quick/full 注册显式确定性测试与 full host e2e。
- Phase 5：T5.0 spike 通过（`foxglove = "=0.33.0"` default-features=false features=["websocket"]，MIT，MSRV 1.88，锁文件更新）；`DiagConfig.foxglove_bridge` 默认关闭 + 仅数字回环 IPv4/IPv6 校验；`host.yaml.template` 注释示例；`host validate/apply` 硬拒绝非法配置；bin-local `foxglove_bridge.rs` 同 Context 8 channel + 7 个 `mediaservo.diag.*` schema + 官方 `foxglove.Log`，host-diag slice window 同点发布 + SelfSampler MessageTap；bind 失败 fail-open，直接启动非法配置保留录制并标 `failed: invalid config`；新增 `foxglove_config`、`foxglove_bridge_security`、`scripts/e2e-foxglove-bridge.sh`（CI test-diag-e2e 增加 jsonschema + clean-bus leg）。
- 验证：host logging_contract 3 passed；host-diag 14 passed（含 8 通道 advertise/schema/时间戳/慢客户端 backlog 单测）；foxglove_config 3 passed；foxglove_bridge_security 5 passed（slow client slice intervals ~2.13s）；diag config 17 passed / lib 139 passed；server_diag bin 3 passed；`check-daemon-logging.selftest.sh` green/red 双向通过；cli touched targets check/clippy（`mediaservo-diag`/`server-diag` clippy 绿；host workspace clippy 仍有既有 `too_many_arguments`/`type_complexity` 基线红，另记 O-5）。
- 挂账：本地共享 iceoryx2 环境有 live host 实例，`scripts/e2e-foxglove-bridge.sh` 的 bus leg 失败为 SystemInFlux（脚本 disabled/invalid 两 leg 已通过；按计划记 blocked，需 clean-bus CI 重跑）；真实 Foxglove Studio UI 验收 O-4 未做（Phase 5 不标 delivered）；改动均未提交/未推送。记忆 C88/C89/PIT-345。

## 2026-12-18 续做：隔离总线 e2e 全绿 + 真实 Foxglove UI 登录墙阻塞（O-4）

- e2e：`scripts/e2e-foxglove-bridge.sh` 增加临时工作目录 `config/iceoryx2.toml`（独立 `root-path`+`prefix`），在存在 live host 实例的机器上实现隔离 clean-bus；完整运行通过：8 通道 advertise/jsonschema 全过、slice 边界续收、慢客户端 slices 1→3、disabled 无监听、invalid 配置保留录制并标 `failed: invalid config`。
- 真实日志 live bridge：隔离总线启动 host-diag bridge + host-capturer（generator/warn），Python WS 客户端收到真实 `/diag/log` level 2 INFO（capturer-generator capture stats）、3 WARN（device lock/stat failed）、4 ERROR（open/negotiation timeout FATAL）；mcap 同 payload 同级别。
- O-4：下载官方 `Foxglove Studio 2.9.0` linux-arm64 桌面版于 `/tmp/opencode/foxglove-desktop`（X11 `:0` + CDP port 9223）与访问 `https://app.foxglove.dev/`，两者均停在账号登录页（Create a free account / Sign in；无离线/跳过入口），本会话无凭据 → O-4 保持 blocked，Phase 5 不标 delivered；Foxglove 进程与测试 host-diag 已清理。
- 仍挂账：真实 Foxglove Studio UI 验收需用户登录后执行；`all-gates.sh` quick 480s 未跑完且前置红门为既有基线（english only/clippy/ffmpeg-sys）；改动未提交/未推送。记忆 PIT-346。


## 2026-12-18 续做：Foxglove 受信网络直连允许 + 类型错误 status 修复

- 用户裁决：`foxglove_bridge` 默认关闭/默认 `127.0.0.1` 不变，但允许显式数字 IPv4/IPv6（LAN IP 如 `10.144.0.15`、`0.0.0.0`）用于受信网络直连，无 token/鉴权；仍拒绝 hostname/非法 port，文档/模板注明仅受信网络/防火墙内开启。
- 代码：`FoxgloveBridgeConfig::parse_bind_ip` 改为数字 IPv4/IPv6 校验（不限制 loopback）；`host-diag` 独立解析原始 YAML `diag.foxglove_bridge` 子树，修复 `bind_host: [1,2]`/`port: "8765"` 类型错误被误报 `disabled` 的问题；`foxglove_config` 覆盖 `10.144.0.15` 接受与 hostname/port0 拒绝。
- 验证：`cargo test -p mediaservo-diag --lib config` 17 passed；`cargo test -p mediaservo-host --bin host-diag` 15 passed；`foxglove_config` 3 passed；`foxglove_bridge_security` 5 passed；`e2e-foxglove-bridge.sh` 隔离总线通过；文档/记忆门通过；§2.5/C90 已落档。
- 挂账：需重新 build/deploy out/host 二进制后 `./msrtc-host start` 才会接受 `bind_host: 10.144.0.15`；真实 Foxglove Studio UI 验收 O-4 仍 blocked（登录墙）；改动未提交/未推送。
