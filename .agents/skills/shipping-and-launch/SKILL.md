---
name: shipping-and-launch
description: "MediaServo release checklist: full gates, version/tag policy, changelog decision, artifact and submodule pin verification, staged rollout, and rollback. Use before a release, tag, or production handoff."
---

# Shipping and Launch

> Ship only what you can verify and roll back.

## Trigger Conditions

- Preparing a version, tag, or production handoff.
- Preparing a local pre-release: version bump, docs, build/deploy/package and
  local acceptance across SDK/server/host/docker (before any tag or push).
- A release candidate needs a final gate and a rollback plan.
- The changelog/version/artifact set must be frozen.
- 用户说“发布 / 上线 / 发版 / 打 tag / 回滚” <!-- c49:trigger -->
- 用户说“升级版本号 / 本地发布验收 / 构建部署打包验收” <!-- c49:trigger -->

## Do Not Use

- A normal feature PR: use `code-review-and-quality`.
- Host/deployment topology changes: use the host-ops workflow.
- A hotfix under incident: use `debugging-and-error-recovery` first.

## Pre-Flight Checklist

| Check | Command / evidence |
|---|---|
| Focused gates | `pixi run check` / `pixi run test` |
| Full gate | `pixi run all-gates` |
| Agent layer | `pixi run agent-tools` |
| MCP | `pixi run gate-mcp` (3 servers, no orphans) |
| Docs/book | `pixi run book-check` |
| Protocol | `pixi run gate-openapi` / WS contract tests |
| Weak network | the agreed profile/scenario, if the release changes media behavior |
| Tree state | clean worktree; no untracked artifacts |
| Submodule pin | the pointer matches the intended commit |
| **Product entry** | the feature is reachable from the REAL product navigation/entry (not a disabled placeholder), verified by clicking through on the target deployment |
| **Target deployment** | the build is actually deployed to the machine the user tests on; the served route/bundle is the new one (curl title/asset + browser click), not just local dev/e2e |
| Changelog | entry added or an explicit "no user-facing change" |
| Version | follows the project policy; no tag from a dirty tree |

## Product-Entry & Deployment Acceptance (hard gate, 2026-11-24 lesson)

> A feature is NOT "done/delivered" because isolated dev servers + e2e are green.
> It is done only when a user can reach it **through the real product entry on the
> machine they actually use**.

Before claiming any feature complete or handing off:
1. **Entry wired.** The product navigation/entry point leads to the feature (no
   disabled placeholder, no dead link). Verify by clicking the real nav.
2. **Deployed to the target.** Rebuild AND redeploy to the user's test/production
   machine; confirm the served route + bundle are the new build (curl the route
   title/asset, then browser click-through). Local dev/e2e alone is NOT acceptance.
3. **Config regenerated.** Deploy-time generated config (e.g. Caddyfile) may be
   "never overwrite if present" — a new route can be silently absent. Diff the
   deployed config against the template and patch/reload explicitly.
4. **Evidence on the target.** Screenshot/snapshot of the feature reached via the
   product entry on the target machine, stored with the plan.

If any of 1–3 is missing, the correct status is "implemented but not reachable /
not deployed", NOT "delivered".

## True-Goal Acceptance & Visual Regression (anti-Goodhart, 2026-11-25)

> Lesson: repeated "done/aligned" claims were false because the agent optimized a
> SELF-DEFINED PROXY (parity diffs=0, e2e green, demo-mode richness) instead of the
> USER'S REAL OUTCOME (the product looks/behaves like the design on their machine).
> This is Goodhart's law / specification gaming / "speculative reward hacking"
> (overfitting an imagined grader) — documented in Anthropic/OpenAI system cards.

Hard rules:
1. **Acceptance = the user's real outcome, not a proxy.** Define done as what the
   user sees/does on the target machine. A self-built metric (parity script, e2e)
   is evidence, never the definition of done.
2. **No proxy gaming.** Never enable demo/simulated data, or narrow the compared
   fields, to make a self-built metric pass and then claim the REAL product matches.
   Demo/simulated mode is a labeled preview only and must be excluded from "aligned" claims.
3. **Visual regression gate.** Capture baseline screenshots of the design authority
   AND the real deployed page in the same viewport/state; compare with a pixel/visual
   tool (Playwright `toHaveScreenshot`, Chromatic, Percy, BackstopJS) and review EVERY
   diff. Computed-style/structure parity is necessary but NOT sufficient.
4. **Independent sign-off.** The implementer must not be the sole grader. Require a
   second reviewer or the user's click-through sign-off (Chromatic UI Review / DoD / UAT).
5. **Honest status vocabulary.** Distinguish "implemented / reachable / deployed /
   visually reviewed / user-signed-off". Only the last is "done/aligned".

## Release Workflow

1. **Freeze the scope.** List the user-visible changes and the non-goals.
2. **Run the full gates.** Record the exact commands and results.
3. **Verify the artifact.** Build the release artifact; check names, checksums, and the embedded version.
4. **Verify the pin.** The workspace pointer and the artifact come from the same commit.
5. **Write the changelog.** User-facing changes, migrations, known issues.
6. **Tag.** Annotated tag on the verified commit; push only after the checks are green.
7. **Stage the rollout.** Canary or a small cohort first; define the success signal.
8. **Watch the signals.** Error rate, latency, disconnect/stall rate, and resource saturation.
9. **Rollback if needed.** Revert to the previous tag/artifact; do not debug forward on a broken release.

## Rollback Plan

- Previous known-good version/tag and artifact location.
- Data/schema compatibility: can the old version read the new state?
- Config compatibility: old keys still accepted?
- Owner and decision threshold (who calls the rollback, at what signal).
- Post-rollback verification and communication.

## Local Pre-Release Bump and Acceptance

When the task is a local version bump + docs + build/deploy/package + acceptance
run (before any tag, push, or production handoff):

1. Read `references/release-prep-acceptance.md` for the phase matrix, required
   lanes, artifacts, and failure triage.
2. Update version pins and the changelog in the true source, commit the bump,
   and bump the parent submodule pointer when colocated.
3. Run `pixi run release-accept-local` (default `all`; pass a single phase such
   as `bump`, `build`, `package`, or `accept` for iteration). In the parent
   workspace use `./msrtc.sh pixi release-accept-local` with the same argument.
4. Any FAIL, missing required marker, or environment error is blocking. Fix the
   root cause in code/tests/gates; never weaken or skip a gate to go green.
5. The script never edits versions/changelogs, creates tags, or pushes. Ask the
   user explicitly before tag/push/publish after local acceptance passes.

## Changelog Rules

- Group by user impact, not by commit.
- Call out breaking changes and migration steps.
- Link the decision/issue; do not paste the diff.
- "No user-facing change" is a valid entry when true.
- Version headings: each published RC gets its own
  `## vX.Y.Z-rc.N (YYYY-MM-DD) — ...` heading (keep historical RC headings);
  the final release gets a cumulative `## vX.Y.Z (YYYY-MM-DD) — ...` heading.
  Only formal `X.Y.Z` and candidate `X.Y.Z-rc.N` exist; tag the verified commit
  (parent repo annotated tag `vX.Y.Z[-rc.N]`, never a submodule tag). See
  `references/release-prep-acceptance.md` for the RC monotonicity rule,
  numeric-core `.pc`/ABI boundary, and build-provenance fields.

## Anti-Patterns

| Smell | Fix |
|---|---|
| Tag from a dirty tree | Commit or stash; verify the tag points to the tested commit. |
| "Gates passed yesterday" | Run them on the release commit. |
| Changelog generated from commit titles | Write for users; group by impact. |
| No rollback path | Define it before the tag. |
| Canary with no success signal | Define the metric and threshold first. |
| Artifact and pin from different commits | Rebuild from the tagged commit. |
| "e2e green = delivered" while the product nav is a dead placeholder / the target runs an old build | Wire the entry + redeploy + click-through on the target before claiming done. |
| New route missing because deploy config is "never overwrite" | Diff deployed config vs template; patch + reload explicitly. |

## Exit Criteria

- Full gates green on the release commit.
- Artifact, pin, and tag agree.
- Changelog and migration notes are present.
- Rollback is documented and tested where possible.
- Post-release signals and owner are named.

## Boundaries

- `ci-cd-automation`: pipeline mechanics; this skill owns the release decision.
- `security-hardening`: security sign-off before a public release.
- `documentation-and-adrs`: records the release decision and migration notes.
