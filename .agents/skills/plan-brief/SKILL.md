---
name: plan-brief
description: Compress one plan document into a browsable brief — a status card, a condensed ruling ledger, an ASCII task graph, acceptance progress, and every open item kept verbatim. Caller-named extras (e.g. 产出物/deliverables) become labeled blocks, never dropped. Handles checkbox plans and status-marker plans (✅/⏳/⛔) alike. Use when a plan is too long to re-read and the user asks for its outline, task graph, a diagram, deliverables, or a plain-language summary. Not an audit of the plan (doc-audit), not a repo scan (repo-audit), and not a decision walkthrough (adjudication-walkthrough). # c49:trigger
metadata:
  source: mediaservo
---

# plan-brief — one plan, one screen

> Read-only. This skill never edits the plan, never re-derives its decisions, and
> never hides a section the caller asked to see. It turns a long plan into the six
> things a human actually reads: what it is, what was decided, what runs in what
> order, one picture, how far along it is, and what is still open. When the caller
> names an extra aspect (deliverables is the common one), it becomes a labeled
> block after the six — never silently dropped, never compressed away.
>
> **Plain language is a hard requirement, not a style preference.** A brief that
> reads like the plan it compresses has failed — the reader came here *because*
> the plan was unreadable. Explain in words a colleague outside this subsystem
> would follow; keep the plan's paths, numbers and conditions intact.

## Trigger Conditions

- A plan document exists and the user asks for 大纲 / 任务图 / 示意图 / "把计划说人话" / "这计划太长了，给我摘要". <!-- c49:trigger -->
- The user asks what the current state of a batch is, or wants the shape of the
  work before starting it.
- The user points at a plan by slug (`<slug>`) instead of reading it.
- The user names an extra aspect to include: 产出物 / deliverables / 交付物 / 风险清单 <!-- c49:trigger -->
  — these become caller-requested blocks (see Output contract), not reasons to
  switch skills.

**Explicit non-triggers (routing fence):**

- **"说人话" alone is not this skill.** <!-- c49:trigger --> When the object is a set of open options,
  `adjudication-walkthrough` owns that phrase (it is one of its verbatim triggers).
  This skill owns it only when the object is a plan *and* the ask is a summary.
- Auditing a plan or a doc set for contradictions -> `doc-audit`.
- Scanning the whole repo for health -> `repo-audit`.
- Walking decision points one at a time -> `adjudication-walkthrough`.
- Slicing one implementation into commits -> `incremental-implementation`.
- Judging whether the plan is good -> `expert-panel-review`.

## Input resolution (do this before reading anything)

1. Given a slug, take the main doc from `docs/plans/README.md`'s **Main doc**
   column for that row.
2. Otherwise look for `docs/plans/<slug>/PLAN.md`; if absent, take the only
   top-level `*.md` in that directory.
3. **Conversation context resolves the target** when there is no usable slug: a
   file the user has selected/open, or the plan under active discussion in this
   session, is the intended plan (live: `/plan-brief` with an invalid argument
   resolved to the plan being revised in-session). Context is a legitimate
   resolver, not a guess.
4. Two or more candidates (`proposal.md`, `design.md`, `tasks.md`), no index
   row, **and no context signal** -> ask which one; do not guess.
5. Archived plans (`docs/plans/_archive/<slug>/`) are history: use the short form
   in Rule 7.

## Output contract (fixed order, do not reorder)

Emit these blocks in this order. Omit a block only when the plan has nothing for
it, and say so in one line instead of silently dropping it.

**Caller-requested additions**: when the caller names an aspect outside the six
(deliverables is the common one), emit it as a labeled block after block 6,
extracted from the plan's own wording per batch. It is never silently dropped and
never compressed away to fit one screen (Rule 4). If the plan has no data for it,
say so in one line.

**1. Status card**

| Field | Value |
|---|---|
| Status | planned / active / delivered (+ date) |
| Executable batches | N, named |
| Task count | total, split per batch; **if the plan numbers no tasks, say so — never invent ids or counts** |
| Acceptance progress | the plan's **own marker vocabulary** with counts (checkbox `□`/`✅`, or status markers `✅`/`⏳`/`⛔`/`⏸`); show the counting command. **No `□` found ≠ everything done** — a marker-style plan has no checkboxes at all |
| Document size | lines / bytes (this is why the brief exists) |

**2. Ruling ledger, condensed**

One line per ruling: number, decision, and the *one* reason that decided it. Keep
a rejected option only when one clause explains the choice; never re-argue it.
Above 12 rulings, group by theme and give each group's count.

**The reason must be plain words (Rule 9).** "The evidence collector cannot be
the subject under investigation" is a reason. "L4=A writes to oxmgr, tee only
writes back and does not take over persistence" is a term stack wearing a
reason's clothes — rewrite it as "the orchestrator writes the logs; the
diagnostics module only copies one, it does not persist its own".

**Scope and expiry conditions survive compression.** "this round is offline
yaml only", "this decision expires when X recovers", "placeholder value,
pending B0" are decision qualifiers, not prose — dropping them changes what was
decided. Shrink the argument, never the boundary.

**3. Task graph (ASCII)**

Group by batch; show dependencies, the longest chain, and the crossing point
where two batches meet. Mark the shortest and the heaviest batch. Use the plan's
own task ids; never invent new ones.

**4. One diagram, only when it earns its place**

Draw ASCII only for a before/after, a signal path, or a layer stack. One diagram,
not three. If none applies, skip the block and write "no diagram earned".

**Every node needs a plain label of what it DOES, not just its mechanism name.**
"a tee thread (copy the log once and send it to the recorder)" beats a bare
"tee"; "an external renamer (when the file is too large, rename it so the
writer starts a new file automatically)" beats "janitor". A diagram whose nodes are all
mechanism names is a second plan, not a picture.

**5. Acceptance progress**

First detect the plan's progress vocabulary (`grep -o` the markers, `sort | uniq -c`).
Checkbox plans: count `□` and `✅` per block of the acceptance table. Marker plans
(`✅`/`⏳`/`⛔`/`⏸`, no `□`): count each marker and list every non-done item by its
own text. List unfinished items by their own text, not by section number, so the
user can act without opening the plan. **Never report "0 unchecked" as "complete"
for a plan that uses no checkboxes.**

**6. Open items and risks, verbatim**

Every open item row, plus every risk the user must know. Never merge two, never
drop one as minor, never soften a risk into an opportunity. If an item names a
decision, say who owes it.

## Extraction recipe (no new files)

```bash
grep -n '^## \|^### ' <plan-file>      # structure
grep -n '^| [0-9] |' <plan-file>       # rulings ledger
grep -o '✅\|⏳\|⛔\|⏸\|□\|☑' <plan-file> | sort | uniq -c   # marker vocabulary FIRST
grep -c '□' <plan-file>; grep -c '✅' <plan-file>   # checkbox plans only
grep -n '^| O[0-9]' <plan-file>        # open items
grep -n '产出\|交付物\|新增 crate\|deliverable' <plan-file>   # caller-requested deliverables (c49:trigger)
```

## Rules

1. **Numbers come from the plan, not from re-counting.** Quote its own figures; if
   you must recompute, show the command beside the number.
2. **Nothing is dropped.** Unfinished acceptance items and open items are copied
   **verbatim, qualifiers included** (paths, counts, "in a container", "= 30
   runs"). Prose may shrink; obligations never do. A shortened clause that loses
   a path, a number or a condition is a failure, not compression.
3. **Read-only.** Never edit the plan, tick a checkbox, or reorder batches.
4. **One screen by default** (about 60 lines). If it overflows, compress the ruling
   ledger first (decisions stay, reasons shrink), then the diagram. Open items may
   overflow — say why, and keep them all. **Caller-requested blocks are never
   compressed away** — they are the point of the ask.
5. **Stale beats silent.** If the plan contradicts what is on disk (a path that no
   longer exists, a count that has moved), still summarize it, add one `STALE:`
   line naming the contradiction, and route the discrepancy to `doc-audit`. Never
   quietly restate a stale number as current.
6. **Open items are copied, not paraphrased.** Reproduce each open item row’s
   own words (status column and owner included). Summarizing its conditions
   hides exactly what the reader needs.
7. **Delivered plans get three blocks**: result, deviations, open items. The task
   graph of a finished plan is history, not a plan.
8. **Follow the user's language.** ASCII only; no images, no external renderers.
9. **Say it in plain words.** Every explanatory sentence must survive being read
   aloud to a colleague who does not work on this subsystem. Concretely:
   - A term the reader cannot be expected to know (`tee`, `fd`, `mcap`, `janitor`,
     `MSRV`, `fail-closed`, `payload`, `crate`, `rlib`, `unification`) gets **one
     plain-language gloss on first use** — e.g. "tee (a splitter that writes the
     log to two places at once)". After that the bare term is fine.
   - **Never stack three or more unglossed terms in one clause.**
     "fd takeover + tee write-back + iceoryx2 publish" is a failure;
     "take over the process's output handle, write it back unchanged on one side
     and publish it to shared memory on the other" is the same fact, readable.
   - Analogies are allowed and encouraged; jargon pileup is not.
   - **Plain words apply to explanations, never to obligations.** Paths, counts,
     thresholds, 「in a container」, 「= 30 runs」 stay exactly as the plan wrote
     them (Rules 2 and 6). Glossing a risk is fine; softening it is not.
   - Verbatim blocks (open items, acceptance items, risk rows) keep their original
     wording; if a row is unreadable as-is, **append** a one-line plain gloss
     after it rather than rewriting it.
10. **Report, don't analyze.** This skill restates the plan; it does not add its
    own community-practice research, long-term opinions, or new rulings. The
    plan's own scope/expiry/restore-cost notes are preserved (block 2). Anything
    the brief *surfaces* as a gap or contradiction is routed out, never decided
    inside the brief: stale facts -> `doc-audit`; undecided gaps the user wants to
    resolve -> `adjudication-walkthrough`.

## Verification (evidence)

Before sending the brief:

- The counts in block 1 match the plan's own marker vocabulary (`grep -o ... |
  sort | uniq -c`); a checkbox-less plan is never reported as "all done".
- Every caller-requested block is present (or its absence explained in one line).
- No task id or task count was invented for a plan that numbers none.
- Every `O<n>` row of the plan appears in block 6 — count them both.
- Every task id in the graph exists in the plan (`grep -n '<id>'`).
- No sentence claims a fact the plan does not contain. Anything inferred is
  labelled "inferred".
- Every acceptance item and open item appears with its **original wording**; if
  you shortened one, diff it against the plan before sending.
- **Plain-language pass**: read the brief aloud in your head. Any clause carrying
  three or more unglossed terms gets rewritten before sending; every first-use
  term must have its one-line gloss. A brief that needs the plan open beside it
  to be understood has not compressed anything.

## Anti-excuses

| Excuse | Reality |
|---|---|
| "The plan is long, I'll summarize what I remember" | Memory is how a brief becomes a different plan. Read the ledger and the acceptance table. |
| "These two open items are basically the same" | Merging them hides an owner. One line each. |
| "The rejected options matter for context" | One clause at most; the full argument stays in the plan. |
| "A diagram per batch would be clearer" | Three diagrams is not a brief. One, or none. |
| "I'll tick the boxes as I summarize" | Read-only. Ticking is execution. |
| "The stale number is close enough" | Then say it is stale in one line. Silent drift is the one failure this skill exists to prevent. |
| "The terms are precise; plain words would lose information" | Precision lives in the paths, numbers and conditions — keep those verbatim. The explanation around them is what the reader came for. A term stack is not precision, it is a wall. |
| "The plan itself uses these terms, so I must too" | The plan is the source, not the audience. Quote its obligations verbatim; explain its mechanisms in words. |
| "grep -c '□' returned 0, so acceptance is complete" | The plan may use status markers (⏳/⛔) and no checkboxes at all. Detect the vocabulary first; 0 unchecked ≠ done. |
| "The contract has six blocks, so I dropped the deliverables the caller asked for" | Caller-requested aspects become labeled blocks. The opening promise — never hide a section the caller asked to see — outranks the default six. |
| "The card needs a task count, so I'll number the bullets myself" | Inventing ids fabricates plan structure. Say "no numbered tasks" and count batches instead. |

## Relations

- `doc-audit` finds contradictions inside the plan; this skill only restates it and
  flags what it cannot reconcile.
- `repo-audit` checks the repo the plan will touch; this skill checks nothing.
- `adjudication-walkthrough` presents decisions for verdicts; this skill reports
  decisions already made. **The live loop**: a brief surfaces a gap -> the user
  says "ruling" -> adjudication walks it -> write-back lands in the plan -> the next
  brief reflects it. Both skills share the plain-language requirement; this one
  never adds its own rulings (Rule 10).
- `incremental-implementation` turns a batch into commits; this skill turns a
  batch into a picture.