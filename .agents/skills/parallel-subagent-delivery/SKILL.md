---
name: parallel-subagent-delivery
description: Dispatch work to subagents inside one session: one fresh implementer per task, a spec-and-quality review after each, a bounded fix loop, and parallel dispatch only across independent domains with no shared state. Use when a plan has mostly independent tasks, or when 3+ unrelated failures need separate investigation. Not for reviewing one artifact (expert-panel-review), for slicing an implementation (incremental-implementation), or for landing a ruled port (mechanism-porting).
license: MIT
metadata:
  source: mediaservo
  donor: obra/superpowers@v6.4.2
---

# parallel-subagent-delivery — one plan, many isolated contexts

> Ported from `obra/superpowers@v6.4.2` (MIT) and rewritten for this repo: the
> workers are the registered role roster, the gates are this repo's gates, and the
> controller is the main session. Method borrowed, content replaced.

The controller's job is coordination, not typing. A worker gets exactly the
context its task needs; the controller keeps its own context clean for reviews,
rulings, and the ledger that survives compaction.

## Trigger Conditions

- A plan exists whose tasks are mostly independent, and the work is large enough
  that one context would smear across tasks.
- 3+ unrelated failures need separate investigation (different crates, different
  root causes, no shared state).
- The user says "并行派发" / "子代理执行计划" / "dispatch subagents" / "parallel agents". <!-- c49:trigger -->

**Explicit non-triggers (routing fence — do not steal these words):**

- Slicing and sequencing one implementation -> `incremental-implementation`.
- Adjudicating ONE artifact across roles -> `expert-panel-review`.
- Landing an already-ruled external mechanism -> `mechanism-porting`.
- One failure, one root cause -> `debugging-and-error-recovery`.
- Deciding whether to act at all -> `think-before-act`.
- Across sessions or worktrees -> `branch-isolation-and-closeout` (multi-session
  section); this skill's workers stay inside one session.

## Position: controller, worker, reviewer

| Seat | Who | Owns |
|---|---|---|
| Controller | the main session | dispatch briefs, review dispatch, rulings, ledger, final merge |
| Worker | one registered role per task (`.agents/agents/`) | the edit, its own tests, its own commit |
| Task reviewer | `code-reviewer`; add `evidence-critic` when the claim is the deliverable | task-scoped verdict: spec compliance **and** quality |
| Final reviewer | `code-reviewer` on the strongest model the roster offers | whole-branch verdict before closeout |

Map the task to a role by artifact surface: `crates/` -> `rust-core`;
`bindings/` or C++ glue -> `ffi-abi`; `cmake/`, `pixi.toml`, gates -> `build-ci`;
`www/` -> `web-frontend`; `deploy/`, `docker/` -> `deploy-ops`; measurement ->
`e2e-weaknet`; `scripts/agents/` -> `agent-infra`. No registered role owns the
surface means the task is mis-triaged: go to `repo-triage` first.

## Forbidden

1. **No nested dispatch.** v2 defaults `subagent_depth` to 1: a subagent cannot
   launch subagents. A worker that tries to spawn its own reviewer is a defect,
   not extra rigor — review dispatch belongs to the controller.
2. **No parallel dispatch while a repo-wide rename, bulk replacement, or
   directory-scope `git checkout/restore` is in flight** (PIT-98: a 10-file
   rename was wiped by a sibling agent's cleanup).
3. **The controller never fixes a finding itself.** Resume the implementer.
   Controller fixes skip review and pollute the context coordination depends on.
4. **No dispatch before the user authorized the batch.** A plan row is not an
   authorization; silence is not approval.
5. **Never weaken a gate to close a finding.** A red gate is information.
6. **No one-worker-per-file for same-shape edits.** Compose ONE brief listing
   every file and change; review the resulting diff as one unit.
7. **No "fix all the tests" brief.** A task with no acceptance command is not
   ready to dispatch.
8. **No worker writes shared hot spots** (`.opencode/opencode.json`,
   `.agents/memorys/*`, `docs/plans/README.md`) — branch-local reports only;
   closeout owns write-back.

## Positive handoff (what every dispatch carries)

| Slot | Content | Why it is not optional |
|---|---|---|
| Where it fits | one line of project context | a fresh agent has no session memory |
| Requirements | the plan row or a brief file — never the whole plan | verbatim values live in exactly one place |
| Interfaces | decisions from earlier tasks the brief cannot know | stops contract re-invention |
| Boundaries | files and surfaces it must not touch | cheapest prevention of collateral edits |
| Acceptance | the exact command(s) that must pass | the verdict becomes mechanical |
| Return shape | status + commits + one-line test summary + concerns | keeps the report out of your context |

**Hand artifacts over as files.** Everything pasted into a dispatch prompt stays
resident in the controller's context and is re-read on every later turn. Write
the brief, the report, and the diff to files; pass paths.

## The per-task loop

| Step | Do | Exit condition |
|---|---|---|
| 0 Setup | isolate the workspace (`branch-isolation-and-closeout`), record `BASE=$(git rev-parse HEAD)`, read the plan once, scan it for tasks that contradict each other or a shared file | baseline green, BASE recorded |
| 1 Dispatch | brief + boundaries + acceptance + report path | worker returned a status |
| 2 Report | handle DONE / DONE_WITH_CONCERNS / NEEDS_CONTEXT / BLOCKED | concerns read; on NEEDS_CONTEXT or BLOCKED fix the context or the model — never a blind retry |
| 3 Task review | dispatch `code-reviewer` with the diff file, brief, report, and the binding constraints | both verdicts present (spec **and** quality) |
| 4 Fix loop | rounds 1-3 resume the same worker; rounds 4-5 a fresh worker one tier up; cap 5 | clean, or cap reached |
| 5 Breaker | at the cap, adjudicate every open finding yourself and record the ruling | every open finding parked with a ruling |
| 6 Complete | append the ledger line, mark the todo done | ledger line written |

**Ledger lines (exact shape).** The ledger is the recovery map after compaction —
controllers that trusted memory have re-dispatched entire completed tasks.

- `Task N: complete (commits a7..b7, review clean)`
- `Task N: minor (deferred): <one-liner>`
- `Task N: fix round R/5 (X addressed, Y open -- <one-liners>)`
- `Task N: parked -- <finding> -- Ruling: <why the code stands>`

Live ledger: the plan's own section under `docs/plans/<plan>/`. At batch end add
one append-only line to `.agents/memorys/status.md`. Never rewrite a wrong
ledger line — append the correction.

**The reviewer is not pre-judged.** Do not write "do not flag X", "at most
minor", or "the plan chose this" into a review dispatch. If you believe a
finding is a false positive, let it arrive and adjudicate it in the loop.

## Parallel dispatch

Dispatch in parallel only when all four hold:

1. disjoint write sets (no file appears in two tasks),
2. no shared runtime state (ports, containers, the one device),
3. neither task needs the other's output to start,
4. each has its own acceptance command.

Send them in **one response** — one dispatch per response is sequential. Cap at
4; past that the review surface grows faster than the wall-clock win. When they
return: read every report, confirm the write sets did not collide, then run the
batch gate chain yourself. Parallel green is not integrated green.

## Final review

- One whole-branch review, on the strongest model the roster offers, handed the
  `BASE..HEAD` diff as a file.
- **ONE** fix wave carrying the complete findings list. Per-finding fixers each
  rebuild context and re-run suites; that wave costs more than the tasks.
- Exactly one scoped re-review of the fix diff. Residual findings go to the user
  at closeout as rulings — there is no second wave.
- Then hand off to `branch-isolation-and-closeout`.

## Evidence standard

- Every finding carries `file:line` and a command that reproduces it. A claim
  with neither is labelled **speculation**.
- Verdicts are three-tier: Approve / Request Changes / Needs Discussion. Needs
  Discussion is passed through, never folded into "not ready".
- Test evidence is the command plus its output tail — never "tests pass".
- The reviewer sees the diff file, the brief, the report, and the binding
  constraints. Never the session history.

## Gate boundary

- **Per task:** the narrowest real gate for the touched surface —
  `cargo check -p <crate>`, `npx tsc --noEmit`, `bash -n <script>`.
- **Per batch:** the full chain (`./msrtc.sh check`, `agents check`,
  `check-english-only.sh`, the doc gates). Task-level green never substitutes.
- **Generated layers:** `agents sync` then `agents check`, in both repos.
- A finding that can only be closed by weakening a gate is escalated to the
  user, never implemented.

## Model choice

- Role frontmatter owns the model (this repo assigns per role). Do not override
  it per dispatch.
- The one exception is fix-loop escalation (rounds 4-5): one tier up, stated in
  the dispatch.
- Turn count beats token price: the cheapest model that takes 2-3x the turns
  costs more than a mid-tier model that takes one.

## Anti-excuses

| Excuse | Reality |
|---|---|
| "I'll just fix it myself, dispatching is overhead" | Controller fixes skip review and pollute the coordination context. |
| "Close enough on spec compliance" | A spec gap is not done: fix it or hit the cap and adjudicate. |
| "One more round will converge" | Past the cap the failure is structural. Adjudicate and route. |
| "The reviewer will find something new anyway" | Scoped re-reviews verify fixes; new findings on untouched code go to the ledger. |
| "This finding is obviously wrong, I'll drop it" | You adjudicate at the cap, in writing. Silent discards are forbidden. |
| "Parallel is faster" | Parallel is faster only when the write sets are disjoint; otherwise it is a merge conflict with extra steps. |
| "The worker spawned a reviewer — free assurance" | That is a duplicate seat and a defect. Review is the controller's dispatch. |

## Relations

- `incremental-implementation` slices work in one context; this skill decides who
  executes each slice.
- `branch-isolation-and-closeout` owns the workspace, the multi-session rules
  (one session = one worktree + branch; integration lane and hot-spot writers)
  and the merge menu; this skill ends at its final review.
- `expert-panel-review` adjudicates one artifact across roles; this skill reviews
  one task's diff at a time.
- `code-review-and-quality` is the method the task reviewer follows;
  `security-hardening` is the deep pass when the diff touches auth or secrets.
- `think-before-act` gates whether to act at all; this skill never overrides it.