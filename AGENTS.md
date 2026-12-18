# AGENTS.md — MediaServo Project Knowledge Base

**Generated:** 2026-12-16

MediaServo — Real-Time Media Servo Platform. A standalone video/media service platform covering surveillance camera ingest and recording/playback (NVR), video conferencing, remote desktop, teleoperation, live streaming push/pull, and more. Current state: 12-crate workspace (23 workspace members including bindings, examples and tools), WebRTC backends webrtc-sys / webrtc-rs / stub (str0m planned), mediaservo-codec three backends (stub+FFmpeg+GStreamer); see `docs/modules/README.md` for per-module status.

## STRUCTURE

<!-- BEGIN:structure-tree -->
```
MediaServo/
├── .agents/  # agent system (rules / skills / agents / teams / memorys)
├── .cargo/
├── .codebuddy/
├── .devcontainer/
├── .githooks/
├── .github/
├── .opencode/  # OpenCode configuration (plugins, MCP, LSP, instructions)
├── .qoder/
├── .vscode/
├── PolyOrch/  # product-surface submodule (orchestration UI)
├── bindings/  # FFI bindings (c / cxx / node)
├── book/  # documentation build (toc + vendored web assets)
├── cmake/  # CMake modules (app tree assembly)
├── config/  # configuration presets
├── crates/  # Rust workspace
│   ├── mediaservo-client/  # Remote app (pull+decode+control)
│   ├── mediaservo-codec/  # Codec: stub + FFmpeg + GStreamer three backends
│   ├── mediaservo-common/  # Shared foundation: config, error, metrics, protocol, auth
│   ├── mediaservo-host/  # Host app (headless, capture+encode+push)
│   ├── mediaservo-media/  # Media pipeline: pipeline, broadcast, engine, transform
│   ├── mediaservo-server/  # Server app (signaling+relay+monitoring)
│   └── mediaservo-webrtc/  # WebRTC abstraction (stub / webrtc-rs / webrtc-sys)
├── deploy/  # deployment presets (oxmgr services)
├── dist/
├── docker/  # container build + compose
├── docs/  # design docs (architecture + modules + reference + research)
├── examples/  # example programs (cxx / rs / py)
├── run/
├── scripts/  # engineering scripts (gates / agent toolchain / book)
│   └── agents/  # agent toolchain (generator, MCP launcher, guards, lints)
├── tools/  # build/host tools (mediaservo-gates)
├── vendor/  # vendored dependencies (ffmpeg, SDL+imgui)
└── www/  # web frontends (admin / voice) + packages (client / ui)
```
<!-- END:structure-tree -->

## WHERE TO LOOK

| Task | Location | Notes |
|------|----------|-------|
| Project overview | `README.md` | Feature scope, architecture positioning, tech stack |
| Agent config | `.opencode/opencode.json` | instructions, MCP, LSP |
| Model choice | role frontmatter (`model:`) + `.opencode/opencode.json` | Per-role model; the five-tier doc was retired (D305) |
| Language rules | `.agents/rules/{lang}/` | Per-language rules |
| Common rules | `.agents/rules/common/` | Security, coding style, testing, Git workflow |
| Architecture doc | `docs/architecture.md` | Overall architecture design |
| Module docs | `docs/modules/` | Detailed per-domain designs (index in `docs/modules/README.md`) |
| Operational scripts | `scripts/` | `build-server.sh` (docker dev compose), `e2e-prod-smoke.sh` (prod smoke suite), `e2e-compat.sh` + `e2e-compat-probe.mjs` (legacy dialect probe) |
| Project memory | `.agents/memorys/` | Decision records (decisions.md), status tracking (status.md) |
| Rust source | `crates/` | 12 crates: mediaservo-{host,client,server,common,webrtc,media,codec,link,deck,field,diag,weaknet} (see `Cargo.toml`)

## SKILL DIRECTORY

For skill routing, use the single matrix in `.agents/skills/TRIGGERS.md`; the generated skill registry block appears below (search `BEGIN:agents-skills`). Do not maintain a second routing table here.

## CODE MAP

_Project has entered the code implementation phase. Current state:_

| Module | Status | Notes |
|------|------|------|
| mediaservo-host | ✅ implemented | Host app: capture, encode, push, signaling, config |
| mediaservo-client | ✅ implemented | Remote app: pull, decode, render, control |
| mediaservo-server | ✅ implemented | Server app: signaling relay, monitoring, session management |
| mediaservo-common | ✅ implemented | Shared foundation: config, error, metrics, protocol, auth |
| mediaservo-media | ✅ implemented | Media pipeline: pipeline, broadcast, engine, transform |
| mediaservo-webrtc | ✅ three backends | WebRTC abstraction layer (webrtc-sys / webrtc-rs / stub; str0m planned) |
| mediaservo-codec | ✅ three backends | Codec: stub + FFmpeg (static) + GStreamer (dynamic, pixi) |
| mediaservo-link | ✅ implemented | Device-side SDK: FrameBus / Registry / ACL / tokens |
| mediaservo-deck | ✅ implemented | Capture / record / playback domains |
| mediaservo-field | ✅ implemented | Push/pull session SDK (link + webrtc) |
| mediaservo-diag | ✅ implemented | Diagnostic black-box pipeline (Phase S) |
| mediaservo-weaknet | ✅ implemented | Weak-network simulation and measurement |

## CONVENTIONS

### Rust
- Edition 2024, `cargo clippy -- -D warnings`
- `thiserror` for libraries, `anyhow` for applications
- `&str` over `String`, `&[T]` over `Vec<T>`
- Every `unsafe` block must have a `// SAFETY:` comment
- Business-critical enums use exhaustive match, no wildcard `_`

### TypeScript
- Explicit type annotations on public APIs
- `interface` over `type` (for object shapes)
- `unknown` > `any`
- Zod for boundary-layer schema validation
- No `as any` / `@ts-ignore` / `console.log`

### C++
- RAII everywhere — no bare `new`/`delete`, use smart pointers
- Forbidden: `malloc`/`free`, C-style arrays, `strcpy`/`strcat`/`sprintf`
- Always: `std::array`/`std::vector`, `std::string`, initialize variables

### General
- Immutability first (never mutate, always create new copies)
- Small files > large files (200-400 lines typical, 800 max)
- Explicit error handling, no silently swallowed exceptions
- Boolean prefixes `is`/`has`/`should`/`can`
- Official usage first — when using libraries/projects/tools, follow official docs, official repo source, official examples, and community-recommended usage; no invented speculative usage or minimal interfaces (see conventions.md C18)

## ANTI-PATTERNS

- **`as any` / `@ts-ignore`** — never use, zero exceptions
- **`console.log`** — forbidden in production code
- **Silently swallowed exceptions** — `catch(e) {}` absolutely not allowed
- **Object mutation** — always return new objects, never modify in place
- **Hardcoded secrets/ports/URLs** — use environment variables, config, or a secret manager; temporary values must be marked TODO
- **Unnecessary file writes** — create doc files only when the user explicitly asks
- **Rust `unwrap()` in production** — use `?` with `thiserror`/`anyhow`
- **Invented speculative usage / minimal interfaces** — external dependencies (webrtc/mediasoup/GStreamer etc.) must use official usage and examples; no trimming to minimal interfaces or invented semantics for convenience (PIT-65 lesson, C18)

## NOTES

- **Implementation active** — Docker/CI/DevContainer in place, SFU connect_transport implemented (per-module status in `docs/modules/README.md`)
- **Workspace** — 12 crates under `crates/` plus bindings, examples and tools members (see `Cargo.toml`)
- **Ecosystem shared dependency** — third-party platforms consume this repo via statically linked Rust crates or node napi bindings

<!-- BEGIN:agents-skills -->
## SKILL DIRECTORY (generated -- edit .agents/skills/*, not this block)

| Skill | Purpose |
|-------|---------|
| `adjudication-walkthrough` | one-at-a-time adjudication protocol. |
| `api-interface-design` | Contract-first design for MediaServo: Rust traits (Component/Plugin), WebSocket signaling protocol (SignalingMessage enum), and REST API bou |
| `book-to-skill` | Converts books and documents (PDF, EPUB, DOCX, HTML, Markdown, plain text, RTF, MOBI/AZW with Calibre) into structured agent skills, extract |
| `branch-isolation-and-closeout` | Isolate a long or risky change in a worktree, then close the branch: verify the suite, determine the base, present the merge / pull-request  |
| `browser-testing` | Admin Dashboard testing via Playwright/DevTools MCP. |
| `ci-cd-automation` | MediaServo CI/CD pipeline management: Docker compose (server + SFU), GitHub Actions (fmt/check/clippy/test/mediasoup/benchmark), pixi tasks  |
| `code-review-and-quality` | Review MediaServo changes on five axes (correctness, security, maintainability, tests, docs/ops), label findings Nit/Optional/FYI/Blocking,  |
| `code-simplification` | Reduce complexity in MediaServo Rust/TS code. |
| `context-engineering` | Feed MediaServo agents the right context for its multi-crate polyglot workspace. |
| `debugging-and-error-recovery` | Systematic debugging for MediaServo: reproduce, capture evidence, localize the layer, narrow with bisect or a minimal input, fix minimally,  |
| `decision-lenses` | Three lenses are ALWAYS ON whenever options are presented for a choice: community/mainstream practice (with an evidence-caliber column), lon |
| `deprecation-and-migration` | Deprecate and migrate MediaServo surfaces safely: mark the old surface, publish a migration path, keep an alias until consumers move, then r |
| `design-library` | Design intelligence library (ported from ui-ux-pro-max, MIT). |
| `design-system` | Govern the MediaServo design-token layer (@mediaservo/ui). |
| `doc-audit` | MediaServo document & architecture audit. |
| `documentation-and-adrs` | Record MediaServo decisions and keep docs consistent: D-series entries, architecture and protocol updates, book chapters, changelog, and lin |
| `expert-panel-review` | Multi-role expert panel reviewing ONE artifact (a plan, a conclusion, a decision, a design): independence first, isolation discipline, a man |
| `incremental-implementation` | Thin vertical slices across Rust+TS. |
| `lesson-review` | Batch session review: systematically extract lessons learned and write them to project memory. |
| `lsp-code-analysis` | Semantic pre-change impact analysis for MediaServo: find definitions, implementors, references, and call paths across Rust crates, C ABI/FFI |
| `mechanism-porting` | Execute a USER-RULED adoption of an external mechanism (agent-subagent-layer B11, N31). |
| `observability-and-instrumentation` | Instrument MediaServo with useful logs, metrics, and traces: structured fields, RED metrics, spans across signaling/media, symptom-based ale |
| `openspec-explore` | Enter explore mode — a thinking partner for exploring ideas, investigating problems, and clarifying requirements for MediaServo (Rust + HAL  |
| `openspec-propose` | Propose a new change for MediaServo with structured artifacts (proposal, design, tasks). |
| `parallel-subagent-delivery` | Dispatch work to subagents inside one session: one fresh implementer per task, a spec-and-quality review after each, a bounded fix loop, and |
| `performance-optimization` | MediaServo performance profiling and optimization. |
| `plan-brief` | Compress one plan document into a browsable brief — a status card, a condensed ruling ledger, an ASCII task graph, acceptance progress, and  |
| `repo-audit` | Whole-repo engineering audit across 11 domains (skills, rules, mcp, scripts, docs, book, cli, tests, structure, naming, agents/teams) + gove |
| `repo-triage` | Triage an ambiguous MediaServo task into the right layer and files before editing: Rust crates, C ABI/FFI, mediasoup, Admin Dashboard, agent |
| `reuse-first` | Borrow before build: prove the existing supplier face cannot take it BEFORE writing any new mechanism (CMake target/function, script verb, w |
| `security-hardening` | MediaServo security audit and hardening. |
| `shipping-and-launch` | MediaServo release checklist: full gates, version/tag policy, changelog decision, artifact and submodule pin verification, staged rollout, a |
| `skill-router` | Analyze user intent and output a recommended skill list. |
| `source-driven-development` | Ground every external dependency decision in official docs. |
| `test-driven-development` | Red-green-refactor for MediaServo Rust and protocol work: write the failing test first, make it pass minimally, then refactor under the gate |
| `test-harness` | MediaServo multi-language automated test harness. |
| `think-before-act` | Meta-constraint: check before acting, list options for user approval, no brute-forcing. |
| `ui-conformance` | Fourth layer of the UI workflow -- pixel-diff the implemented surface against the prototype (screenshot evidence, C1/C2/C3 checks) before ha |
| `ui-ux-review` | Structured interface-quality review method. |
| `weaknet-testing` | Weak-network reproduction and measurement discipline for MediaServo (tc netem + the mediaservo-weaknet agent, optional web panel). |
<!-- END:agents-skills -->

<!-- BEGIN:agents-memory -->
## MEMORY DIGEST (generated -- titles only; full text in .agents/memorys/)

### decisions (last 25)
- D292: wire-compat-governance — four-plane compatibility governance (2026-10-14, user-ratified; codified as C50)
- D293: SDK artifact ABI compatibility baseline (doc 25; 2026-10-15, rulings #1-#11 user-ratified)
- D294: ABI recipe + decode-sink contract shipped in-tree (2026-10-15, consumer-side session; commits 721f47c..9c6745a)
- D295: (non-English title omitted; see memorys/decisions.md)
- D296: (non-English title omitted; see memorys/decisions.md)
- D290: (non-English title omitted; see memorys/decisions.md)
- D297: (non-English title omitted; see memorys/decisions.md)
- D298: (non-English title omitted; see memorys/decisions.md)
- D299: (non-English title omitted; see memorys/decisions.md)
- D300: (non-English title omitted; see memorys/decisions.md)
- D301: (non-English title omitted; see memorys/decisions.md)
- D302: (non-English title omitted; see memorys/decisions.md)
- D303: (non-English title omitted; see memorys/decisions.md)
- D304: (non-English title omitted; see memorys/decisions.md)
- D305: (non-English title omitted; see memorys/decisions.md)
- D306: (non-English title omitted; see memorys/decisions.md)
- D307: (non-English title omitted; see memorys/decisions.md)
- D308: (non-English title omitted; see memorys/decisions.md)
- D309: (non-English title omitted; see memorys/decisions.md)
- D310: (non-English title omitted; see memorys/decisions.md)
- D311: (non-English title omitted; see memorys/decisions.md)
- D312: (non-English title omitted; see memorys/decisions.md)
- D313: (non-English title omitted; see memorys/decisions.md)
- D314: (non-English title omitted; see memorys/decisions.md)
- D315: (non-English title omitted; see memorys/decisions.md)

### pitfalls (last 15)
- PIT-332: (non-English title omitted; see memorys/pitfalls.md)
- PIT-333: (non-English title omitted; see memorys/pitfalls.md)
- PIT-334: (non-English title omitted; see memorys/pitfalls.md)
- PIT-335: (non-English title omitted; see memorys/pitfalls.md)
- PIT-336: (non-English title omitted; see memorys/pitfalls.md)
- PIT-337: (non-English title omitted; see memorys/pitfalls.md)
- PIT-338: (non-English title omitted; see memorys/pitfalls.md)
- PIT-339: (non-English title omitted; see memorys/pitfalls.md)
- PIT-340: (non-English title omitted; see memorys/pitfalls.md)
- PIT-341: (non-English title omitted; see memorys/pitfalls.md)
- PIT-342: (non-English title omitted; see memorys/pitfalls.md)
- PIT-343: (non-English title omitted; see memorys/pitfalls.md)
- PIT-344: (non-English title omitted; see memorys/pitfalls.md)
- PIT-345: (non-English title omitted; see memorys/pitfalls.md)
- PIT-346: (non-English title omitted; see memorys/pitfalls.md)

### conventions (last 10)
- C81: (non-English title omitted; see memorys/conventions.md)
- C82: (non-English title omitted; see memorys/conventions.md)
- C83: (non-English title omitted; see memorys/conventions.md)
- C84: (non-English title omitted; see memorys/conventions.md)
- C85: (non-English title omitted; see memorys/conventions.md)
- C86: (non-English title omitted; see memorys/conventions.md)
- C87: (non-English title omitted; see memorys/conventions.md)
- C88: (non-English title omitted; see memorys/conventions.md)
- C89: (non-English title omitted; see memorys/conventions.md)
- C90: (non-English title omitted; see memorys/conventions.md)

### status (last 6)
- 2026-12-17: (non-English title omitted; see memorys/status.md)
- 2026-12-17: (non-English title omitted; see memorys/status.md)
- 2026-12-17: (non-English title omitted; see memorys/status.md)
- 2026-12-18: (non-English title omitted; see memorys/status.md)
- 2026-12-18: (non-English title omitted; see memorys/status.md)
- 2026-12-18: (non-English title omitted; see memorys/status.md)
<!-- END:agents-memory -->

<!-- BEGIN:rules-index -->
## Rule index (generated -- read the rule file when its condition applies)

Paths are relative to this file's directory.

| Rule | When to read |
|------|--------------|
| `.agents/rules/php/coding-style.md` | php work |
| `.agents/rules/php/hooks.md` | php work |
| `.agents/rules/php/patterns.md` | php work |
| `.agents/rules/php/security.md` | php work |
| `.agents/rules/php/testing.md` | php work |
| `.agents/rules/cpp/coding-style.md` | cpp work |
| `.agents/rules/cpp/hooks.md` | cpp work |
| `.agents/rules/cpp/patterns.md` | cpp work |
| `.agents/rules/cpp/security.md` | cpp work |
| `.agents/rules/cpp/testing.md` | cpp work |
| `.agents/rules/swift/coding-style.md` | swift work |
| `.agents/rules/swift/hooks.md` | swift work |
| `.agents/rules/swift/patterns.md` | swift work |
| `.agents/rules/swift/security.md` | swift work |
| `.agents/rules/swift/testing.md` | swift work |
| `.agents/rules/web/coding-style.md` | web work |
| `.agents/rules/web/design-quality.md` | web work |
| `.agents/rules/web/hooks.md` | web work |
| `.agents/rules/web/patterns.md` | web work |
| `.agents/rules/web/performance.md` | web work |
| `.agents/rules/web/security.md` | web work |
| `.agents/rules/web/testing.md` | web work |
| `.agents/rules/typescript/coding-style.md` | typescript work |
| `.agents/rules/typescript/hooks.md` | typescript work |
| `.agents/rules/typescript/patterns.md` | typescript work |
| `.agents/rules/typescript/security.md` | typescript work |
| `.agents/rules/typescript/testing.md` | typescript work |
| `.agents/rules/perl/coding-style.md` | perl work |
| `.agents/rules/perl/hooks.md` | perl work |
| `.agents/rules/perl/patterns.md` | perl work |
| `.agents/rules/perl/security.md` | perl work |
| `.agents/rules/perl/testing.md` | perl work |
| `.agents/rules/java/coding-style.md` | java work |
| `.agents/rules/java/hooks.md` | java work |
| `.agents/rules/java/patterns.md` | java work |
| `.agents/rules/java/security.md` | java work |
| `.agents/rules/java/testing.md` | java work |
| `.agents/rules/kotlin/coding-style.md` | kotlin work |
| `.agents/rules/kotlin/hooks.md` | kotlin work |
| `.agents/rules/kotlin/patterns.md` | kotlin work |
| `.agents/rules/kotlin/security.md` | kotlin work |
| `.agents/rules/kotlin/testing.md` | kotlin work |
| `.agents/rules/golang/coding-style.md` | golang work |
| `.agents/rules/golang/hooks.md` | golang work |
| `.agents/rules/golang/patterns.md` | golang work |
| `.agents/rules/golang/security.md` | golang work |
| `.agents/rules/golang/testing.md` | golang work |
| `.agents/rules/common/agents.md` | common work |
| `.agents/rules/common/code-review.md` | common work |
| `.agents/rules/common/coding-style.md` | common work |
| `.agents/rules/common/communication.md` | common work |
| `.agents/rules/common/constraints.md` | common work |
| `.agents/rules/common/development-workflow.md` | common work |
| `.agents/rules/common/docker.md` | common work |
| `.agents/rules/common/edit-safety-cases.md` | common work |
| `.agents/rules/common/edit-safety.md` | common work |
| `.agents/rules/common/hooks.md` | common work |
| `.agents/rules/common/lesson-memory.md` | common work |
| `.agents/rules/common/patterns.md` | common work |
| `.agents/rules/common/performance.md` | common work |
| `.agents/rules/common/platform.md` | common work |
| `.agents/rules/common/security.md` | common work |
| `.agents/rules/common/testing.md` | common work |
| `.agents/rules/common/tool-routing.md` | common work |
| `.agents/rules/dart/coding-style.md` | dart work |
| `.agents/rules/dart/hooks.md` | dart work |
| `.agents/rules/dart/patterns.md` | dart work |
| `.agents/rules/dart/security.md` | dart work |
| `.agents/rules/dart/testing.md` | dart work |
| `.agents/rules/csharp/coding-style.md` | csharp work |
| `.agents/rules/csharp/hooks.md` | csharp work |
| `.agents/rules/csharp/patterns.md` | csharp work |
| `.agents/rules/csharp/security.md` | csharp work |
| `.agents/rules/csharp/testing.md` | csharp work |
| `.agents/rules/python/coding-style.md` | python work |
| `.agents/rules/python/hooks.md` | python work |
| `.agents/rules/python/patterns.md` | python work |
| `.agents/rules/python/security.md` | python work |
| `.agents/rules/python/testing.md` | python work |
| `.agents/rules/rust/coding-style.md` | rust work |
| `.agents/rules/rust/hooks.md` | rust work |
| `.agents/rules/rust/patterns.md` | rust work |
| `.agents/rules/rust/security.md` | rust work |
| `.agents/rules/rust/testing.md` | rust work |
<!-- END:rules-index -->
