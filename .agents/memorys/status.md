# MediaServo Status

**生成**: 2026-08-26 | 决策: 53 条目 (D196-D254, 含跳号) | Phase: 3 完成 + deck 三域 + field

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
| mediaservo-field-c | 4 | — | C ABI 绑定 (bindings/c, 11th member) |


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

- 2026-11-27: opencode-v2-migration B4a+B4c delivered. B4a: six slash commands (audit/docs/review/ui/secure/lesson) bound to roles and run as subagents. B4c: the archive exception is now written into rules/common/lesson-memory.md (four conditions: copy first then remove, leave a pointer on line 4, never rewrite the moved text, never archive current-state material) because the parent shell had been using the practice 240KB deep with no rule behind it. Executed: 1050 lines (2026-07..09 entries) moved verbatim into a new status-archived.md -- byte-identical verified against HEAD -- leaving status.md at 76KB from 213KB. Also repaired a historical edit accident at status.md lines 3-21 (a table title had been crushed into a data row and a duplicate partial header appeared mid-table); the region is now one coherent table.
- 2026-11-27: opencode-v2-migration B5 delivered. Two skills merged from obra/superpowers@v6.4.2 (MIT; donor pinned in frontmatter, `license: MIT`) and rewritten in house dialect: `parallel-subagent-delivery` (subagent-driven-development 568 + dispatching-parallel-agents 167) and `branch-isolation-and-closeout` (using-git-worktrees 167 + finishing-a-development-branch 225). House rewrites rather than copies: workers are the registered roster (not "general-purpose"), review is `code-reviewer` + `evidence-critic`, the ledger lives in the plan dir plus this file, model ownership stays in role frontmatter (per-role assignment), and each skill carries the four required sections (Forbidden / positive handoff / evidence standard / gate boundary). Retirement (ruling 13): `openspec-archive-change` + `openspec-sync-specs` moved by `git mv` to `docs/archive/skills/` (4 files incl. `.skill_id`, history preserved) and their two now-dead TRIGGERS routing rows deleted -- `skill_lint` only checks live skills against the registry, so dead rows do not go red and must be removed by hand. `openspec-apply-change` kept deliberately although the same inoperative criterion hits it (ruling 15: it is the family's only landing path; its TRIGGERS row keeps the literal INOPERATIVE that `skill_lint.py:83-91` requires). TRIGGERS also gained the 2 new routing rows and lost the 2 `documentation-and-adr` typos (4 correct mentions now). Counts: 39 skills before and after (39 +2 -2); description bytes 11230 -> 11853 (net +623, ~+156 tokens). Gates: skill_lint 39 / agent-lint 10 / quotas 11 roles + 39 skills / docs-links 96 files 0 broken (archived files joined the docs corpus clean: 0 links, 0 cite tokens, 0 CJK) / docs-numbers D302-PIT267-C64 ghost 0 / rule-ref / no-parent / C10 green; both contexts `agents sync` idempotent (0 writes on the second run). C49 remains red on 10 pre-existing www/session files from the parallel UI batch -- not this plan's surface. Review: one read-only evidence-critic seat raised 11 defects (2 blocking -- the missing agents-sync step for 4 stale generated faces, and a wrong `documentation-and-adrs` count), all absorbed before landing, plus correction of a false rejected-option rationale in PLAN.md.
- 2026-11-27: repo-audit QUICK #4 (main session, after repo-state-hygiene). 11 domains all mechanically green: SKILL-LINT 39 (only openspec-apply-change inoperative) / NUMBERING D302-PIT-267-C64 / RULE-REF / GATE-MCP pins 3 + browser mode=playwright / scripts 61 sh + 33 py syntax 0 fail / DOC-LINKS 96 files 0 broken / DOCS-NUMBERS ghost 0 / PROMISES 3 clean / book toc 25 chapters 0 missing sources / smoke entries 0 missing files / structure 0 real drift (`.serena` absent from the tree by design -- it is a STRUCTURE_TERRITORIES entry, dismissed as a false positive) / naming 0 case collisions and 0 CRLF in docs / QUOTAS roles 11/11, teams 3-2-4-3 (cap 4), skills 39. REDS (both pre-existing, neither in this batch): C49 english 9 files / 44 lines (all www/** + scripts/preflight-build.sh + crates/mediaservo-server/src/admin.rs; owned by the parallel UI batch, registered as H4 in docs/plans/repo-state-hygiene) and parent memory-ownership (active 133183 B > 59292 cap; child-refs stale D297/PIT-240/C56 vs D302/PIT-267/C64; files untouched since 11-26). External delta (one lane, Quick): orgShtora-1/omo (V2 orchestrator, the fold-back pattern already rejected), madsoftwaredev/opencode-plugins (11 V2 plugins incl. background subagents), universam1/jevselector (per-turn skill/tool selector to cut context), zenox (orchestration); no P1, one P2 pattern (dynamic skill selection), security gate not run in Quick mode. Quick counter: #4 since the last Full.
- 2026-11-30: skill `plan-brief` added (pure prose, no script, 123 lines): compresses one PLAN.md into six fixed blocks -- status card, condensed ruling ledger, ASCII task graph, one diagram when it earns its place, acceptance progress, and every open item verbatim. Trigger words carry the c49:trigger pragma; TRIGGERS row added; both contexts re-synced (40 skills, second sync 0 writes); C49 clean for the new file. **QUOTA DEBT**: Q4 net +2 was already spent (design-library 11-19, ui-conformance 11-25), so this takes the count to 40 = +1 over the cap. Registered as a pending waiver, not silently absorbed; resolution options: (a) retire `openspec-apply-change` as a quota-neutral replacement (it is the last inoperative skill, kept only as family skeleton per ruling 15 -- retiring it would overturn that ruling), (b) wait for the next quarter, (c) explicit user waiver. The skills quota is report-only in `check_quotas.py`, so no gate turns red; the debt lives here until resolved.
- 2026-11-30: quota debt resolved by replacement (net +2 restored, 39 skills). Retired `openspec-apply-change` to `docs/archive/skills/` via `git mv` (history kept) and pointed its slot at `plan-brief`, which was the +1 over cap. Rationale: apply-change had been inoperative since the CLI never existed here; ruling 15 kept it only as the family's theoretical landing path, and `openspec-propose` / `openspec-explore` still cover the file-surface half. TRIGGERS: routing row removed, prose line rewritten as a tombstone naming the archive. Projections pruned automatically by `agents sync` in both contexts (40 -> 39 on the true source, CodeBuddy and Qoder faces alike); second sync 0 writes. Gates: SKILL-LINT 39 (no inoperative left), GATE-AGENTS clean both contexts, CHECK-QUOTAS reports 39 with net +2/quarter. Supersedes ruling 15 of docs/plans/opencode-v2-migration (recorded there as a new ledger row, not by editing the old one).
- 2026-11-30: governance-adoption G1 delivered (daily canary, zero model cost). `scripts/quick-check.sh` (parent) reuses the existing faces (`./msrtc.sh agents check` + submodule `check_guards.py`) and owns only what nothing else did: a liveness record (`last_ok` RFC3339 + epoch, `last_ok_epoch`, `last_red`, `last_rc`), a 1 MB-capped log, `--stale-hours`, `--status`, `--self-test`. Heartbeat is dual-surface by design: `gate-shell.sh` FAILS on >48h staleness (so `ci` shows it) while `msrtc.sh agents|ci` prints a non-blocking WARN (the command pre-commit runs); a missing status file is WARN-only so a fresh clone is not born red -- `ci` is already red on the memory gate (O4), which would drown a second red there. G1.6 closes a real gap: parent `scripts/*.sh` had no syntax gate (`scripts_lint.py` scans the submodule only), so `gate-shell.sh` now runs `bash -n` over them. Automation `quick-check-daily` created via the host (cron `0 9 * * *` Asia/Shanghai, action `shell`, no model, id aut_22a4ceef…); list-before-create shows exactly one. Verified: self-test PASS (red fixture -> rc!=0 + red log line); state keeps last_ok through a red streak; log trimmed to exactly 1,048,576 B; stale 72h -> gate-shell FAIL + agents check WARN; bad-syntax fixture -> GATE-SHELL ✗.
- 2026-11-30: governance-adoption G4 delivered (resident rules slimmed) plus one real defect found on the way. Split: `edit-safety.md` lines 132-278 (the numbered case block) moved to `rules/common/edit-safety-cases.md`; the resident file keeps its 1-131 head plus a 15-line case index. Two deliberate deltas, both recorded in the case-file header: the duplicate `### 11.` heading (two DIFFERENT topics -- heredoc appends vs long-session reconciliation) was renumbered `### 22.`, and the byte-identical Blocking-condition pair in §10 was collapsed to one line. Measured: resident 9,867 B (cap 12,288), cases 14,903 B, 15 headings / 15 unique numbers / 15 Blocking conditions, index 15 rows. Fidelity: reconstructing the original from head+cases (undoing both deltas) is byte-identical to the pre-split file. Gates: RULE-REF ✓ (citations inside the new file are still checked because it stays under `.agents/rules/`), RULES-LINT ✓, NUMBERING ✓, DOCS-NUMBERS ✓, DOC-LINKS 97 files 0 broken, C49 clean for both files. DEFECT FOUND AND FIXED: all five `references` entries in both `opencode.json` files were dead -- the host resolves `references.path` relative to the CONFIG FILE's directory (`.opencode/`), while the entries were written repo-root-relative, so they pointed at `.opencode/docs/plans` and `.opencode/3rdparty/...`, which do not exist. Present since B3; nothing checked them (no generator face, no gate -- O5). Fixed by prefixing `../` in all five, verified by resolving each path against its config dir (all exist now). G4.7 (a live session citing the case file) was NOT executed -- recorded as unverified.
- 2026-11-30: repo-audit FULL #4 (main session; 4-seat team unavailable -- new-api/fast, fast-2 and deepseek-v4-pro all returned "Model unavailable"). 11 domains: SKILL-LINT 39 / NUMBERING D302-PIT267-C64 / RULE-REF / RULES-LINT (85 rule files, 84 folders, 39 gate sites) / GATE-MCP pins 3 / scripts 32 sh + 33 py syntax 0 fail / DOC-LINKS 97 files / DOCS-NUMBERS ghost 0 / PROMISES 3 / book toc 25 chapters 0 missing / smoke 0 missing / structure 0 drift / naming 0 case collisions / three-host parity 10-10-10 / QUOTAS roles 11-11 teams 3-2-4-3 skills 39. FINDINGS: (a) parent `docs/plans/intercom-board/` is not registered in `docs/plans/README.md` (the convention requires same-commit registration) -- MEDIUM, owner = that round; (b) `scripts/e2e-compat.sh` has zero references outside its own header -- a hand-run e2e wired to no task, will rot -- MEDIUM; (c) four `.sh` are not executable (weaknet.sh, e2e-trap-lib.sh, e2e-deploy-host.sh, e2e-compat.sh) but are invoked via `bash`, so convention-only -- LOW; (d) existing reds unchanged: C49 9 files, parent memory 133183 B > 59292, and the governance plan's §1 still carries pre-G4 injection numbers (40,413 / 23,173) while §6.5 has the correct 27,107 / 9,867 -- MEDIUM, plan owner. DISMISSALS (gatekeeper): the 25 CRLF hits are all under `scripts/agents/node_modules/.mcp/**` (vendored MCP packages, not ours); `build-server.sh` is referenced by AGENTS.md (my first scan missed it); the "duplicate H1" is a `#` comment inside a fenced rust example; the 0% "enforcement coverage" figure came from matching rule FILE NAMES against gate sources -- not a real ratio, so it is reported as uncomputed rather than as a failure. EXTERNAL: no new P1; this session already evaluated OpenMoat (0.30.0), opencode-sandbox, guardrails-md, jevselector and the omo/zenox orchestrators with recorded verdicts. 2D: experts/teams/skills/rules/config/scripts/MCP mechanical cells green, judgment follows the plan's O-items. 3D candidates: register intercom-board; wire or retire e2e-compat.sh; archive parent memory; close C49; refresh the plan's §1 numbers. Counter reset: Full #4; Quick #5 since Full #3.
- 2026-11-30: Full #4 findings closed (3 of 5). intercom-board registered in `docs/plans/README.md` (it was the 29th plan dir with no row); `scripts/e2e-compat.sh` now has a `pixi` task (`e2e-compat`, pixi task list shows it) instead of being referenced by nothing; `weaknet.sh` / `e2e-deploy-host.sh` / `e2e-compat.sh` gained the exec bit while `e2e-trap-lib.sh` stays 644 as a sourced library; and the governance plan's §1 now states the measured post-G4 numbers (27,107 / 9,867 / 54,505) instead of the pre-split 40,413 / 23,173 / 67,811. Remaining from that scan: C49 (9 files, owner = the parallel UI batch) and parent memory 133 KB (repo-state-hygiene O5).
- 2026-11-30: C49 closed (0 offenders, was 9 files / 44 lines). Translated to English: `www/packages/ui/TOKENS.md` (the 29-line design-token contract, rewritten line by line, values and tables unchanged), `scripts/preflight-build.sh` (7 user-facing messages), two comments in `crates/mediaservo-server/src/admin.rs`, and six inline comments/test title in www (B4/口径 -> convention, 壳迁移批 -> shell-migration batch, S13雏形 -> S13 prototype, 退出即清 -> cleared on exit). Every diff line is a comment or a string literal -- verified with `git diff -U0` rather than assumed. `cargo check -p mediaservo-server` could NOT be used as the Rust gate: it dies in mediaservo-sys's meson step ("Got argument buildtype as both -Dbuildtype and --buildtype"), a pre-existing environment issue unrelated to this change. Gate result: `check-english-only: PASS (0 CJK lines in 922 tracked artifacts)`. Remaining repo red: parent memory 133183 B > 59292 (repo-state-hygiene O5).
- 2026-11-30: parent memory limit raised 58 -> 96 KiB (user ruling A; `check_memory_ownership.py` LIMIT + docstring). Context: the archive pass moved 45,500 B of dated history out of the parent status.md and 1,912 B of PIT-148..239 out of pitfalls.md (byte-identical, pointers left), taking the parent active ledger from 133,202 to 86,059 B; the remaining 26.7 KB is current material (PIT-240+ 45,925, conventions 23,257, decisions 10,042), so cutting further would have traded recent lessons for a green light. Gate now reads `MEMORY-OWNERSHIP ✓ active 86059 B <= 98304 B` and parent `ci` is 5/5.
- 2026-11-30: memory ledgers gained generated section indexes, plus a gate that keeps them honest. `pitfalls.md` (270 sections), `decisions.md` (107) and `conventions.md` (57) now open with a `| ID | Section |` block between `memory-index` markers; every line was an addition (git diff --numstat shows 275/112/62 insertions, 0 deletions) and the section bodies were not touched. New gate `scripts/agents/check_memory_index.py` wired into `check_guards.py`: an active ledger over 100 KiB must carry the block, and a present block must have exactly one row per `## ` heading. Negative proven by deleting one row from conventions.md (`index rows 56 != sections 57`) and restoring it. Rationale from the sizing study: resident context is already only 1.0-1.7% of the window (39-67 KB), while pitfalls is 253 KB over 270 sections, so the remaining cost is retrieval precision, not tokens -- indexes beat more slimming.
- 2026-11-30: governance-adoption closed (ruling 15, option A: G3 not adopted, evidence banked). The plan is delivered: G1 (daily canary + heartbeat) and G4 (rule split + references fix) shipped; G3's eight lab findings stand (3/3 negatives, 8/8 sensitive paths, 5/5 bypass attempts, self-protection on three vectors, ledger redaction across five secret shapes, adapter contract for execute.before / tool.execute.before, 0 deny-review over 27 hook-level positives), while the three gaps that would decide real use -- a live opencode session (gateway models unavailable), three working days, and a Windows host (O6) -- are unobtainable here. Those seven acceptance items are deferred to O10 with explicit reopen conditions; nothing was deleted. Note the distinction recorded in the plan: not adopting is "cannot complete this evaluation on this machine", not "the tool failed".

## 2026-12-03: e2e stash 合并 + bridge PATH 修复（未提交）

### e2e 管线落地（父仓 D63 裁决，本次在子仓执行）
- `stash@{0} "stats"`（base `8b688d7a`）合入当前 HEAD `63d6b2c4`（远程领先 216 提交）：
  **10 源码文件 +251/−15**，逐文件 `git apply` 全部干净落在（文本冲突 0）。
- 补丁与 stash 原内容**逐字节一致**（正文 266 行对 266 行），说明 216 提交的新基座未造成偏移。
- `pixi.lock` **刻意排除**：stash 里那份被 `pixi 0.67.2`（读不了 v7 锁）重写过，
  平台段从 4 个掉到 1 个（`osx-64`/`osx-arm64`/`linux-aarch64` 丢失，包数 84→80）——
  属工具副作用而非有意的依赖变更，保留 HEAD 版本。
- 验证：`cargo check -p mediaservo-client -p mediaservo-webrtc` rc=0；
  `cargo test -p mediaservo-client --lib` **38/38**（含新增 `e2e_fold_defenses` 4 断言）；
  `cargo test -p mediaservo-webrtc --lib` **53/53**。
- bindings 重建：`out/bindings/lib/libmediaservo_client.so.0.1.4`（174MB），
  `include/mediaservo/client.h` 尾部追加 `e2e_latency_ms`（ABI additive-only 纪律保持）。

### bridge PATH 修复（C65 / PIT-268）
- `_ms_bridge_env()` 去掉 `PATH=/usr/bin:$sp` 的强制前缀。
- 触发场景：Ubuntu 20.04 的 `/usr/bin/cmake` 3.16.3 挡死 gui-deps(≥3.24) 与根 CMakeLists(≥3.25)，
  而 `/usr/local/bin/cmake` 3.31.12 被前缀挡住。
- 修复后 `./mediaservo.sh build:deploy bindings` **rc=0**，FrameBus stats/top 与 SDL3 一并构建成功。

### 未决（明确记录，未修）
- **`_ms_ensure_viewer` 的 `set -e` 缺陷**: `_ms_ensure_tools 1 "$release" || return 1`
  （`mediaservo.sh:891`）在 supply 判断**之前**执行且 required=1；三个调用点
  （`:921` 无兜底受 set -e 影响、`:413` `|| return 1`、`:1172` `|| exit 1`）的注释都写着
  「optional / WARN / never fatal」——注释与代码矛盾。本次因工具能造出来而未触发，换机器可能复现。
- **`pixi 0.67.2` vs lock v7**: 每次 `pixi run` 都把 `pixi.lock` 从 v7 重写成 v6 并删平台段。
  本轮已多次 `git checkout -- pixi.lock` 还原。根治需升级 pixi 或让远程用 v6 生成。
- **接收端时钟域**: `webrtc_sys.rs:1930` 用裸 `SystemTime::now()` 取到达时刻，发送端用
  `ts_base_us`（SystemTime 锚 + `Instant::elapsed()` 单调增量，PIT-63 刻意设计）。跨主机依赖
  NTP 对齐（代码注释已声明假设），跨机漂移会直接反映成 e2e 偏差。
- **高频路径取锁**: `webrtc_sys.rs:1926` 每个解码帧取一次 `video_trailer_rx` 全局锁。
  30fps 下为未争用取锁（纳秒级），无实测数据支撑优化，父仓裁决 4/A 记录待办不改。

- 2026-12-03: repo-audit FULL #5 (main session, static subset). 16 static gates green (agent source/toolchain, mcp registry, design-lib, book, english-only, brand, prod-compose, docs links/numbers/promises, entry contract, wire changelog, frame meta, leaks, guards); cargo/compile gates not run (mediaservo-sys meson buildtype conflict + time). Fixed in-round: ruff E741 in check_memory_index.py; entry-contract G1 golden re-shot after the new agents/mcp help section; sync summary now reports the cumulative write count (test_cli_behavior was red). Gap checks: scripts 87 py / 86 sh with 0 syntax errors, 0 orphan modules, 0 CRLF, 4 non-executable .sh (all invoked via bash); structure tree == disk (no drift); 0 case collisions; 0 skills missing frontmatter; 5 teams all <=4 members with existing roles; read-only negative 0. Coverage holes: book structure SKIP (no build/book-src/SUMMARY.md); compile gates not exercised here. Dismissals: "missing_on_disk [.githooks,.github]" and "12 case collisions" were checker bugs (dot-dir filter / global basename); rechecked per directory = 0. External: no install candidate clears the fit bar (VoltAgent index has no Rust/C++/WebRTC skill that is not SDK documentation; uucz/moyu overlaps ponytail).
