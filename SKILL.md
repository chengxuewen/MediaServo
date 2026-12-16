# MediaServo Skills Registry

## Superpowers

General skills loaded via the `superpowers` plugin; applicable to all projects.

## Project Skills

MediaServo project-specific skills, located in `.agents/skills/`:

| Skill | Type | Description |
|-------|------|------|
| `book-to-skill` | Tooling | Convert books/documents into skill files |
| `doc-audit` | Tooling | Documentation audit and consistency checks |
| `openspec-propose` | Spec workflow | Create OpenSpec change proposals |
| `openspec-apply-change` | Spec workflow | Apply OpenSpec changes |
| `openspec-explore` | Spec workflow | Explore existing specs and changes |
| `openspec-archive-change` | Spec workflow | Archive completed changes |
| `openspec-sync-specs` | Spec workflow | Sync specs and archive changes |
| `test-harness` | Testing | Multi-language test framework (Rust/TS/Python/C++/C) |

## Usage

Skills are auto-activated by AI agents based on task context. No manual invocation needed.

<!-- BEGIN:skill-registry -->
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
<!-- END:skill-registry -->
