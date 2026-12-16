# Skill Trigger Matrix (B2a)

> This is a boundary map, not a skill. The skill loader only reads directories
> containing `SKILL.md`; this file exists so future agents do not add overlapping
> triggers.

| Intent | Owning skill | Hand-off / non-goal |
|---|---|---|
| Reproduce and fix a failure | `debugging-and-error-recovery` | Design/scope -> `think-before-act`; performance -> `performance-optimization` |
| Write a failing test first | `test-driven-development` | Coverage skeletons from specs -> `test-harness` |
| Find the layer/files for a broad ask | `repo-triage` | Skill choice -> `skill-router`; requirements -> `openspec-explore` |
| Retire a public surface safely | `deprecation-and-migration` | New contract -> `api-interface-design`; rollout slices -> `incremental-implementation` |
| Record a decision / fix docs | `documentation-and-adrs` | Whole-set audit -> `doc-audit`; draft proposal -> `openspec-propose` |
| Add logs/metrics/traces/alerts | `observability-and-instrumentation` | Tuning -> `performance-optimization`; one failure -> `debugging-and-error-recovery` |
| Review a diff / merge verdict | `code-review-and-quality` | Deep security -> `security-hardening`; complexity -> `code-simplification` |
| Release / tag / rollback | `shipping-and-launch` | Pipeline mechanics -> `ci-cd-automation`; security sign-off -> `security-hardening` |
| Semantic impact before editing a symbol | `lsp-code-analysis` | Layer map -> `repo-triage`; contract -> `api-interface-design` |
| Build vs borrow before writing a new mechanism | `reuse-first` | Approval to act -> `think-before-act`; upstream/external docs -> `source-driven-development` |
| Multi-role review of one plan/verdict/decision | `expert-panel-review` | Whole doc corpus -> `doc-audit`; act/convene gate -> `think-before-act`; item-by-item verdicts -> `adjudication-walkthrough` |
| Convert a book/document into a skill | `book-to-skill` | Registration -> a TRIGGERS row here (the old `create-skill` handoff is retired -- no such skill ships in this repo) |
| Verify a browser-facing feature | `browser-testing` | Network-impairment angle -> `weaknet-testing`; UI code changes -> `incremental-implementation` |
| Review interface quality / a11y / three states | `ui-ux-review` | Functional verification -> `browser-testing`; token mechanics -> `design-system` |
| Consume/extend design tokens, style a component | `design-system` | Visual-quality verdict -> `ui-ux-review`; implementation -> `web-frontend` role |
| Visual conformance to a prototype (pixel diff, layering) | `ui-conformance` | Acceptance method -> `ui-ux-review`; prototype home -> `www/prototype` |
| Design exploration / style selection / palette candidates / industry anti-patterns | `design-library` | Token/theme landing -> `design-system`; acceptance -> `ui-ux-review`; quality floor -> design-quality.md |
| Pick the right context for a polyglot task | `context-engineering` | Which layer/files -> `repo-triage`; symbol impact -> `lsp-code-analysis` |
| Audit .agents/ or scan the community for adoptables | `repo-audit` | Internal doc consistency -> `doc-audit`; whether to adopt -> `think-before-act` |
| Three lenses on an option set outside a formal adjudication (dependency pick, config A/B/C, library A vs B) | `decision-lenses` | One-at-a-time protocol with seven parts -> `adjudication-walkthrough`; whether to ask at all -> `think-before-act` |
| Execute a ruled mechanism adoption/port | `mechanism-porting` | Discovery -> `repo-audit`; whether to adopt -> `think-before-act` (user ruling required) |
| Execute a plan by dispatching subagents task by task | `parallel-subagent-delivery` | Slicing one implementation -> `incremental-implementation`; adjudicating one artifact across roles -> `expert-panel-review`; landing a ruled port -> `mechanism-porting` |
| Isolate work in a worktree / close out a branch | `branch-isolation-and-closeout` | Release and rollback -> `shipping-and-launch`; pipeline mechanics -> `ci-cd-automation` |
| Compress a plan into a browsable brief | `plan-brief` | Auditing the plan -> `doc-audit`; scanning the repo -> `repo-audit`; bare "说人话" over open options -> `adjudication-walkthrough` |

| Batch-review a session and bank the lessons | `lesson-review` | One concrete failure -> `debugging-and-error-recovery`; durable decision -> `documentation-and-adrs` |
| Quick hardcoded secrets/ports/URLs scan | `security-hardening` | Phase 1 covers the quick scan (absorbed `review-hardcode`, B11); the full audit is the same skill |
| Reproduce/measure under network impairment | `weaknet-testing` | Latency/bitrate tracing -> `performance-optimization`; reproduce-first discipline -> `debugging-and-error-recovery` |
| Present a decision point one at a time for a verdict | `adjudication-walkthrough` | Three-lens content -> `decision-lenses`; whether to convene a panel -> `think-before-act` |
| Design a Rust trait, WS message or REST contract first | `api-interface-design` | Layer/files -> `repo-triage`; upstream docs -> `source-driven-development` |
| Change CI, Docker, pixi or release pipeline mechanics | `ci-cd-automation` | Release decision -> `shipping-and-launch`; whole-repo health -> `repo-audit` |
| Simplify complex Rust/TS code | `code-simplification` | Code review -> `code-review-and-quality`; route/layering -> `repo-triage` |
| Audit documentation consistency and gaps | `doc-audit` | External scan -> `repo-audit`; plan summary -> `plan-brief` |
| Deliver a multi-file change as thin slices | `incremental-implementation` | Task DAG/worker dispatch -> `parallel-subagent-delivery`; review -> `code-review-and-quality` |
| Explore an idea or requirement before proposing a change | `openspec-explore` | Structured proposal -> `openspec-propose`; act gate -> `think-before-act` |
| Propose a structured change with design and tasks | `openspec-propose` | Exploration -> `openspec-explore`; implementation slices -> `incremental-implementation` |
| Profile and optimize latency/throughput | `performance-optimization` | Failure debugging -> `debugging-and-error-recovery`; metrics -> `observability-and-instrumentation` |
| Route an ambiguous ask to the right skill | `skill-router` | Codebase area -> `repo-triage`; act gate -> `think-before-act` |
| Ground a dependency decision in official docs | `source-driven-development` | Build-vs-borrow -> `reuse-first`; act gate -> `think-before-act` |
| Generate test skeletons/coverage scaffolds from specs | `test-harness` | Red-green-refactor -> `test-driven-development`; code changes -> `incremental-implementation` |
| Check whether to act before a non-trivial change | `think-before-act` | Debugging a failure -> `debugging-and-error-recovery`; panel convene gate -> `expert-panel-review` |

## Trigger Boundaries

- `debugging-and-error-recovery` owns "reproduce -> root cause"; `think-before-act` owns "should we act".
- `test-driven-development` owns red-green-refactor; `test-harness` owns skeleton/coverage generation.
- `repo-triage` owns "which layer/files"; `skill-router` owns "which skill".
- `deprecation-and-migration` owns compatibility windows; `api-interface-design` owns the replacement contract.
- `documentation-and-adrs` owns the durable decision; `doc-audit` owns finding inconsistencies.
- `observability-and-instrumentation` owns signal design; `performance-optimization` owns measurement/tuning.
- `code-review-and-quality` owns the five-axis verdict; `security-hardening` owns the deep security pass.
- `shipping-and-launch` owns the release decision; `ci-cd-automation` owns the pipeline that executes it.
- `lsp-code-analysis` owns the symbol impact map; `repo-triage` owns the layer/file map.
- `reuse-first` owns "build vs borrow" for in-repo faces (C60 ladder); `source-driven-development` owns upstream/external docs; `think-before-act` owns the act gate that follows both.
- `adjudication-walkthrough` owns the one-at-a-time protocol; `decision-lenses` owns the lens content (community practice with evidence caliber / long-term / stand) and also serves ad-hoc option sets outside a formal adjudication.
- `expert-panel-review` owns running one multi-role review (execution engine); `doc-audit` owns whole-corpus audits; `think-before-act` owns the convene-or-not gate; `adjudication-walkthrough` owns presenting disagreements for user verdicts.
- `book-to-skill` owns document-to-skill conversion (the retired `create-skill` reference is dropped -- no such skill ships).
- `browser-testing` owns browser-facing verification; `weaknet-testing` owns network-impairment measurement (tc netem + the weaknet agent).
- `context-engineering` owns task-context routing; `repo-triage` owns the layer/file map.
- `repo-audit` owns the external community scan; `doc-audit` owns internal consistency.
- `lesson-review` owns batch lesson extraction; `documentation-and-adrs` owns the durable decision record.
- `openspec-apply-change` was retired to `docs/archive/skills/` on 2026-11-30 (it required the missing `openspec` CLI and was kept only as a family skeleton; the slot went to `plan-brief` under the quarterly net +2 cap); `openspec-propose` / `openspec-explore` remain usable (file-surface only, no CLI).
- The quick hardcoded-values scan lives in `security-hardening` Phase 1 (absorbed `review-hardcode`, retired B11); the deep security pass is the same skill.

## Naming Rule

A new skill must state its own boundary and hand-off here before it is added.
