---
name: plan-brief
description: Compress one plan document into a browsable brief — a one-table status card, a condensed ruling ledger, an ASCII task graph, acceptance progress, and every open item kept verbatim. Use when a plan is too long to re-read and the user asks for the outline, the task graph, a diagram, or "explain it in plain language". Not an audit of the plan (doc-audit), not a repo scan (repo-audit), and not a decision walkthrough (adjudication-walkthrough).
license: MIT
metadata:
  source: mediaservo
---

# plan-brief — one plan, one screen

> Read-only. This skill never edits the plan, never re-derives its decisions, and
> never hides a section the user asked to see. It turns a long `PLAN.md` into the
> five things a human actually reads: what it is, what was decided, what runs in
> what order, how far along it is, and what is still open.

## Trigger Conditions

- A plan document exists and the user asks for 大纲 / 任务图 / 示意图 / 说人话 / "summarize the plan" / "walk me through it". <!-- c49:trigger -->
- The user says the plan is too long to read directly, or asks what the current
  state of a batch is.
- Before starting a batch, when the user wants the shape of the work without
  re-reading every task row.

**Explicit non-triggers (routing fence):**

- Auditing a plan or a doc set for contradictions -> `doc-audit`.
- Scanning the whole repo for health -> `repo-audit`.
- Walking decision points one at a time -> `adjudication-walkthrough`.
- Slicing one implementation into commits -> `incremental-implementation`.
- Judging whether the plan is good (that is a panel, not a brief) ->
  `expert-panel-review`.

## Output contract (fixed order, do not reorder)

Emit these blocks in this order. Omit a block only when the plan genuinely has
nothing for it, and say so in one line instead of silently dropping it.

**1. One-table status card**

| Field | Value |
|---|---|
| Status | planned / active / delivered (+ date) |
| Executable batches | N (and their names) |
| Task count | total, split per batch |
| Acceptance progress | done / total checkboxes |
| Document size | lines / bytes (this is why the brief exists) |

**2. Ruling ledger, condensed**

One line per ruling: number, decision, and the *one* reason that decided it.
Keep the rejected options only when they explain the decision in a clause; never
re-argue them. If the plan has more than 12 rulings, group them by theme and say
how many are in each group.

**3. Task graph (ASCII)**

Group by batch; show dependencies, the longest chain, and the one crossing point
where two batches meet. Mark which batch is shortest and which is heaviest. Use
the plan's own task ids; do not invent new ones.

**4. Diagram (only when it earns its place)**

Draw an ASCII picture only when there is a before/after comparison, a signal
path, or a layer stack to show. One diagram, not three. If the plan has none of
those, skip this block and say "no diagram earned".

**5. Acceptance progress**

Count the `□` and `✅` items per block of the acceptance table. List the
unfinished ones by their text, not by section number, so the user can act
without opening the plan.

**6. Open items and risks, verbatim**

Every `O<n>` row of the plan, plus every risk line the user must know. Never
merge two open items, never drop one because it is "minor", never soften a risk
into an opportunity. If an open item names a decision, say who owes the decision.

## Extraction recipe (no new files)

Get the skeleton and the numbers with three cheap reads, then open only the
sections you need. Do not read the whole file when these are enough:

```bash
grep -n '^## \|^### ' PLAN.md          # structure
grep -n '^| [0-9] |' PLAN.md           # rulings ledger
grep -c '□' PLAN.md; grep -c '✅' PLAN.md   # acceptance progress
grep -n '^| O[0-9]' PLAN.md            # open items
```

## Rules

1. **Numbers come from the plan, not from re-counting.** Quote the plan's own
   figures. If you must recompute, show the command beside the number so the
   user can check it.
2. **Nothing is dropped.** Unfinished acceptance items and open items are always
   listed in full. The brief may shorten prose, never obligations.
3. **Read-only.** Never edit the plan, never mark a checkbox, never reorder
   batches.
4. **One screen by default** (roughly 60 lines). If it overflows, compress the
   ruling ledger first (decisions stay, reasons shrink), then the diagram — never
   the open items.
5. **Follow the user's language.** ASCII only; no images, no external renderers.
6. **Delivered plans get a short form**: result + deviations + open items, in
   three blocks. The task graph of a finished plan is history, not a plan.

## Anti-excuses

| Excuse | Reality |
|---|---|
| "The plan is long, I'll summarize the parts I remember" | Memory is how a brief turns into a different plan. Read the ledger and the acceptance table. |
| "These two open items are basically the same" | Merging them hides an owner. List both, one line each. |
| "The rejected options matter for context" | One clause at most; the full argument lives in the plan. |
| "A diagram for every batch would be clearer" | Three diagrams is not a brief. One, or none. |
| "I'll tick the boxes as I summarize" | Read-only. Ticking is execution, not summarization. |

## Relations

- `doc-audit` finds contradictions inside the plan; this skill only restates it.
- `repo-audit` checks the repo the plan will touch; this skill checks nothing.
- `adjudication-walkthrough` presents decisions for verdicts; this skill reports
  decisions already made.
- `incremental-implementation` turns a batch into commits; this skill turns a
  batch into a picture.