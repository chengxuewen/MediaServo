---
name: adjudication-walkthrough
description: "裁决逐项过 -- one-at-a-time adjudication protocol. Use when the user says '裁决逐项过', '一个个来', '不要一起列出', '每项列出细节，方案和对应优缺点、来源、影响、推荐，说人话', '社区主流项目做法', '长远考虑', '最合理优雅的方案', or 'walk the options one by one'. Pure text, never batch, seven-part template (details / options / community practice / sources / impact / long-term view / recommendation), plain language."  # c49:trigger
---

# adjudication-walkthrough — One-at-a-Time Adjudication Protocol

> One adjudication per message. Plain text only. Seven-part template -- including
> **community practice** (what mainstream projects/crates actually do) and
> **long-term view** (restore cost, evolution, elegance), not just cheapest-now.
> Plain language.

## Trigger Conditions (user phrases -- these are the activation surface)

- Chinese: "裁决逐项过" / "一个个来" / "不要一起列出" / "每项列出细节，方案和对应优缺点、来源、影响、推荐，说人话" (kept verbatim -- they ARE the trigger keywords) <!-- c49:trigger -->
- Chinese: "社区主流项目做法" / "长远考虑" / "最合理优雅的方案" -- these name the Community Practice and Long-term View sections explicitly; when present, those two sections carry extra weight and must not be compressed away <!-- c49:trigger -->
- English: "walk the options one by one", "decide between options", "go through the decision points"
- A plan document contains multiple adjudication points and the user asks to walk them
- Any multi-option design walkthrough where the user asks for one-by-one presentation

## Hard Rules (all from live session lessons -- violating any means rework)

1. **ONE at a time**: one message presents exactly one adjudication. The next one starts only after the user replies ("A" / "pick X" / other opinion). NEVER list several adjudications in one message -- not even two.
2. **Plain text**: the interactive `question` tool is FORBIDDEN for this protocol -- its JSON escaping mangles option formatting (the \r-injection / format-error incident, three times). Present each adjudication as plain text ending with "Reply: Adjudication N -- A / B / C".
3. **Seven-part template**: every adjudication carries all seven sections; missing any means rework:
   - **Details**: what exactly is being decided (2-3 sentences, state the boundary)
   - **Options with pros/cons**: each option gets its own subsection (A/B/C); pros and cons appear in pairs; never hide one side's weakness
   - **Community practice**: what mainstream projects/crates/tools actually do here. Researched BEFORE the options are designed, presented after them. Comparison table: name / form (library vs tool vs vendor SDK) / coverage / license / cost. Cite official docs (docs.rs, upstream README, project docs). **Never assert "no existing solution" or "library X does not support Y" from memory.**
   - **Sources**: official docs / repo anchors (file:line) / verified assets -- every claim has provenance
   - **Evidence caliber** (from `decision-lenses`): every community-practice row declares verified (opened this session) vs second-hand (snippet only) vs model knowledge; when web tools exist, research is mandatory before options are designed, and Sources records the query strings, opened URLs, and access date. "Not run" is valid only after a failed attempt or offline, stating the query and failure
   - **Impact**: what changes for code / docs / users if chosen
   - **Long-term view**: each option's consequence beyond this round -- restore cost, maintenance burden, evolution path, whether it becomes dead code or tech debt. Distinguish "temporary make-way" from "permanent decision". Ask: is this still the right choice in three years?
   - **Recommendation**: an explicit stand + one-line reason; if there is no room for debate, say "no-contest". Must state why this is the most reasonable/elegant choice **long-term**, not merely the cheapest now. If a more elegant option exists at higher cost, name the trade-off explicitly.
4. **Plain language**: no jargon pileup; every paragraph must survive being read aloud to a colleague outside the CMake/compiler domain. Analogies allowed, jargon stacking forbidden.
5. **Borrow before build** (lenses supplied by `decision-lenses`): research community practice BEFORE designing options. If a mainstream crate/tool already covers the need, "write our own" is not a default option -- it must justify itself against the existing supplier. Claiming a library lacks a feature without checking its official docs is a rework-level failure (live lesson: misjudged `sysinfo` as not exposing per-process IO; it does, via `Process::disk_usage()` -- the whole adjudication's premise was nearly built on that error).
6. **Long-term over convenient**: every option carries its restore/maintenance cost. A choice that is cheapest now but expensive to undo or evolve must say so. "Temporary make-way" decisions are judged by restore cost, not by implementation effort alone.

## Output Template (follow verbatim)

```
# Adjudication N / total: <title>

## Details
<what is being decided, where the boundary is>

## Options with Pros/Cons

**A. <option name>**
- Pros: ...
- Cons: ...

**B. <option name>**
...

## Community Practice
<what mainstream projects/crates/tools do; comparison table: name / form / coverage / license / cost>
<official-doc citations; if nothing exists, say so WITH the search evidence>

## Sources
- <official docs / repo anchor file:line / verified asset>

## Impact
<concrete changes per party if chosen>

## Long-term View
<per option: restore cost, maintenance burden, evolution path, dead-code/tech-debt risk>
<temporary make-way vs permanent decision; is this still right in three years?>

## Recommendation
**<option>**. <one-line reason>. <why this is the most reasonable/elegant long-term, not just cheapest now; name the trade-off if a more elegant option costs more>.

Reply: Adjudication N -- A / B / C (or state your own take)
```

## Closure Protocol

After all adjudications are walked:

1. **Summary table**: one table with all N adjudications (# / decision / one-line key note);
2. **Write-back**: record the results in the plan document's adjudication section (or a D-entry), dated, marked "user-adjudicated one by one";
3. **Open items**: any adjudication the user skipped or deferred is listed EXPLICITLY -- never silently swallowed.

## Relations to Other Skills

- `think-before-act` governs WHETHER to ask before acting (the decision gate) -- this skill governs the PRESENTATION protocol once asking is warranted. They stack: gate triggers, this protocol presents.
- `lesson-review`: if the user corrects format or method during a walkthrough, file the PIT/rule afterward per lesson-review.
- `skill-router`: routes explicit how-do-I-decide questions here (the Adjudication row).
- `decision-lenses`: supplies the always-on content of Community Practice (evidence caliber), Long-term View and Recommendation; this skill supplies the seven-part protocol that presents them.
- `source-driven-development`: supplies the official-doc grounding that Community Practice requires -- every external-dependency claim traces to upstream docs, not memory.
- `reuse-first`: supplies the "prove the existing supplier face cannot take it" evidence chain before any build-our-own option is allowed.
- `plan-brief`: reports decisions already made; this skill produces them. Both now share the plain-language requirement.

## Anti-Patterns (forbidden)

| Anti-pattern | Correct behavior |
|---|---|
| Listing 3+ adjudications in one message | One at a time; wait for the reply |
| Presenting adjudications via the question tool | Plain text + "Reply: Adjudication N -- A / B / C" |
| Pros/cons only for the recommended option | Every option gets paired pros AND cons; cons are not hidden |
| Jargon pileup ("semantically isomorphic to") | Plain language: "the name says RUST but serves node -- that is technical debt" |
| Adjudication results not written back | Closure protocol: summary table + plan/D-entry write-back |
| Asserting "library X can't do Y" from memory | Check official docs first; a wrong premise invalidates every option built on it (live: `sysinfo` per-process IO) |
| Designing options before checking what exists | Community practice first; "build our own" must beat the existing supplier, not merely be available |
| Recommending cheapest-now without restore cost | Long-term view is mandatory; temporary make-way is judged by how cheaply it reverses |
| Compressing away Community Practice / Long-term View to fit one screen | Those two are the point when the user names them; shrink prose elsewhere, never drop a section |
