---
name: decision-lenses
description: "Three lenses are ALWAYS ON whenever options are presented for a choice: community/mainstream practice (with an evidence-caliber column), long-term evolution across version horizons, and a most-reasonable-option stand. Use when the user says 'community practice', 'long-term', 'most reasonable option', or when any A/B/C option set is presented for a ruling -- inside or outside a formal adjudication. Community claims require live web research when web tools exist; no memory-only practice tables."
---

# decision-lenses -- The Three Default Lenses on Any Option Set

> The user should not have to re-type the same three follow-up prompts at every option
> set. This skill makes the three lenses default-on. The trigger phrases stay as a
> manual fallback: if a lens was omitted, the phrase summons it.

## The Three Lenses (default-on, not opt-in)

Every message that presents options for a choice -- an adjudication, a dependency pick,
a design A/B/C, a "which one should we use" -- carries all three lenses or names why one
is empty:

1. **Community / mainstream practice**: a comparison table of what real projects do,
   WITH an evidence-caliber column naming the source opened this session (official
   docs, upstream README, release notes, repo anchor `file:line`), a second-hand
   search snippet, or model knowledge. **When web search/fetch tools are available,
   live research is mandatory BEFORE the options are designed** — do not present an
   external-practice table from memory alone. If a page is blocked or the network is
   down, record the attempted query and failure, and mark every affected row
   `model knowledge (unverified)`. Never present model memory as first-hand, and
   never claim "no existing solution" or "X does not support Y" without a search
   attempt.
2. **Long-term account**: each option's evolution across this repo's horizons (the
   version and roadmap anchors the plan names) -- what it locks in now, what it costs to
   reverse later, where it breaks under growth. An option that only looks good at today's
   scale gets named as such.
3. **Most-reasonable-option stand**: an explicit recommendation with a one-line reason.
   Where there is no real discretion, say "no-contest" and fix it immediately instead of
   staging a fake choice.

## Research Protocol (mandatory when web tools exist)

When an option set touches external projects, libraries, tools, vendors, versions,
licenses, or community practice:

1. **Search first, options second.** Run the harness's web search before designing the
   A/B/C set; then open at least one primary source (official docs, upstream README,
   release notes, license). Keep it bounded: 2-3 targeted queries plus 1-2 primary
   pages; stop once every table row has a source.
2. **Record the trail.** Under Sources list the query strings, the URLs actually
   opened, and the access date (`YYYY-MM-DD`). Label each community row:
   `verified (opened <date>)`, `second-hand (snippet only)`, or
   `model knowledge (unverified)`.
3. **Blocked or offline is evidence too.** If a page returns 403 or the network is
   down, name the query and the failure; keep affected rows labelled unverified.
   "Did not search" is forbidden while a web tool is available.
4. **Repo-internal exemption.** If the decision only concerns this repo's own
   files/rules (no external project claim), state `external research not applicable`
   and omit the community table rather than inventing one.
5. **No capability or absence claims from memory.** "No existing solution", "library X
   lacks Y", or "license is Z" requires a search/open attempt this session; otherwise
   source it or drop the claim.

## Where the Lenses Apply

- `adjudication-walkthrough`: every adjudication carries the lenses by default (its
  rule 5 points here). The lenses are content requirements; the seven-part template and
  one-at-a-time protocol still govern the presentation.
- Any ad-hoc option presentation outside a formal adjudication: a dependency choice, a
  config pick, a mechanism-port fit check, a library A vs B.
- `expert-panel-review`: a finding that cites community practice declares its evidence
  caliber the same way (verified / second-hand / model knowledge).

## Trigger Phrases (the manual fallback)

When a lens was omitted and the user summons it, the phrase routes HERE:

- "community practice" -> re-present the option set with lens 1 only; same options, no
  new ones.
- "long-term" / "most reasonable option" -> lens 2 (and lens 3 if missing), presented
  before the recommendation.

Each fallback re-presentation is ONE message about the SAME option set -- it is not a new
adjudication and not scope creep.

## Relations to Other Skills

- `adjudication-walkthrough`: the protocol skill (one at a time, seven parts); this skill
  supplies the always-on content lenses its rule 5 requires.
- `think-before-act`: the decision gate (whether to ask at all) -- lenses apply once
  options are being presented.
- `source-driven-development`: lens 1's first-hand evidence comes from that skill's
  verification discipline; cite what was actually opened, not what is remembered.
- `mechanism-porting`: its fit check is an option set (rewrite-to-fit vs discard) and
  carries the lenses.

## Anti-Patterns (forbidden)

| Anti-pattern | Correct behavior |
|---|---|
| Community table without an evidence-caliber column | Every row declares verified / second-hand / model knowledge |
| "Online verification was not run" while web tools exist | Run search + open a primary source first; record query/URL/date under Sources |
| Community table built only from model memory | Cite opened sources; use model memory only as labelled fallback after a failed attempt |
| "No existing solution" or "X lacks Y" without a search | Search and open official docs first, or source the claim |
| Long-term analysis with no horizon anchor | Name the versions/years the claim rests on |
| "Recommendation withheld to stay neutral" | Lens 3 always takes a stand or declares no-contest |
| Lens content re-typed by the user every time | The lenses are default-on; the phrases are a fallback, not the interface |
