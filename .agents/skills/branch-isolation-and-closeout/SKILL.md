---
name: branch-isolation-and-closeout
description: Isolate a long or risky change in a worktree, then close the branch: verify the suite, determine the base, present the merge / pull-request / keep-as-is menu, and clean up only what this skill created. Use when starting work that must not disturb the current workspace, or when implementation is complete and integration is the next decision. Not for the release itself (shipping-and-launch) and not for pipeline mechanics (ci-cd-automation).
license: MIT
metadata:
  source: mediaservo
  donor: obra/superpowers@v6.4.2
---

# branch-isolation-and-closeout — isolate first, integrate on purpose

> Ported from `obra/superpowers@v6.4.2` (MIT) and rewritten for this repo: its own
> role roster and gate chain, opencode's native worktree tools, and no assumption
> about how the checkout is nested.

Two halves of one decision: get the work off the shared branch before it starts,
and put it back only when the suite is green and the user picked how.

## Trigger Conditions

- Starting a long or risky change that must not disturb the current workspace.
- Implementation is complete and integration is the next decision.
- The user says "worktree" / "隔离工作区" / "分支收尾" / "开个分支干活". <!-- c49:trigger -->

**Explicit non-triggers:**

- Release, tag, artifact, rollback -> `shipping-and-launch`.
- Pipeline mechanics (CI jobs, docker, pixi tasks) -> `ci-cd-automation`.
- Slicing one implementation into commits -> `incremental-implementation`.
- Who executes each task -> `parallel-subagent-delivery`.

## Step 0: detect before creating

```bash
GIT_DIR=$(cd "$(git rev-parse --git-dir)" && pwd -P)
GIT_COMMON=$(cd "$(git rev-parse --git-common-dir)" && pwd -P)
git rev-parse --show-superproject-working-tree 2>/dev/null
```

`GIT_DIR != GIT_COMMON` is true in **both** a linked worktree and a submodule.
A product repo is routinely checked out nested inside a host workspace, so the
submodule guard is not a footnote — nested is the common case. A non-empty
`--show-superproject-working-tree` means submodule: treat it as a normal repo,
do not create a worktree inside it.

| State | Do |
|---|---|
| already in a linked worktree (not a submodule) | skip creation; report path + branch state |
| normal repo or submodule | ask for consent, then Step 1 |
| detached HEAD | report it; branch naming happens at closeout |

## Step 1: create (consent first)

Ask before creating, unless the user already declared a preference:

> "Set up an isolated worktree? It keeps your current branch untouched."

**1a. Native tools first.** opencode v2 ships worktree tools — `worktree_create`,
`worktree_list`, `worktree_remove` — and a `worktree.directory` config key that
sets where they land. Use them when available: they handle placement, branch
creation, and cleanup in one step, and the harness knows about the result.
Running `git worktree add` while a native tool exists creates state the harness
cannot manage.

**1b. Git fallback** only when no native tool is reachable:

```bash
mkdir -p ../ms_rtc-worktrees
git worktree add ../ms_rtc-worktrees/<name> -b <branch>
```

In this repo, both native tools and the Git fallback use the sibling directory
`../ms_rtc-worktrees/<name>` (`.opencode/opencode.json` sets
`worktree.directory`). Keep it outside the repo; if a worktree path inside the
repo is ever used, `git check-ignore -q <path>` must pass before creation.

**Sandbox fallback:** if creation is refused by permissions, say so and work in
place. Do not silently pretend isolation exists.

**1c. Initialize the worktree (this repo).** A fresh worktree has an empty
submodule (this host's Git 2.25.1 has no `worktree add --recurse-submodules`):

```bash
test -f 3rdparty/MediaServo/mediaservo.sh || ./msrtc.sh init
source bootstrap.sh          # submodule + pixi + agents sync (or: ./msrtc.sh agents sync)
git -C 3rdparty/MediaServo switch -c wt/<name>   # linked worktree starts detached; main is checked out elsewhere
```

Generated host layers are untracked, so `./msrtc.sh agents sync` must run before
using agent surfaces; `./msrtc.sh agents check` must pass. Native OpenCode
worktree creation may or may not populate the submodule — run the `test -f`
check rather than assuming. Native Windows (no WSL): verify these bash setup
steps there before claiming worktree support.

## Step 2: baseline

Run the cheap half of the gate chain and record the exact command used:

```bash
./msrtc.sh agents check        # generated layers consistent
cargo check -p <touched crate> # or: npx tsc --noEmit
```

A dirty baseline makes every later failure ambiguous. If the baseline is red,
report it and ask — proceeding past a red baseline is the user's call, not
yours. Do not run the full gate chain here; it belongs to batch closeout.

## Multi-session parallel work (this repo)

One task or batch = one worktree + one branch + one session. Within a session,
`parallel-subagent-delivery` governs the worker/reviewer seats; across sessions:

- **One integration lane.** The main checkout (currently parent
  `chengxuewen/dev`, submodule `main`) does not host feature edits. It merges
  one branch at a time and re-runs the gates on the merged tree.
- **Small concurrency.** Keep active worktrees to what review capacity, CPU
  and disk can absorb (2-4); start only independent work with disjoint write
  sets.
- **Single writer for hot spots.** `.opencode/opencode.json`, both repos'
  `.agents/memorys/*`, and `docs/plans/README.md` belong to the
  integration/closeout session. Workers write only branch-local plans/evidence;
  closeout assigns IDs and updates memory/status, then runs
  `3rdparty/MediaServo/scripts/agents/check_memory_index.py`,
  `3rdparty/MediaServo/scripts/agents/check_numbering.py`, `agents sync`, and
  `agents check`.
- **Shared cache, one runtime lane.** Point `CARGO_TARGET_DIR` at the main
  checkout's `3rdparty/MediaServo/target/` (or run heavy builds only in the
  integration lane); a private target re-downloads the webrtc cache and costs
  ~48G per worktree. Cargo's lock serializes concurrent builds. Only one session
  runs Docker, SFU, weaknet or browser tests at a time — worktrees isolate
  files, not ports, containers or devices.
- **Git safety.** Stage and commit path-scoped; never delete `index.lock`
  (wait and retry, PIT-246); no repo-wide rename, bulk replace or
  `git checkout/restore` while another agent runs (PIT-98).

## Step 3: closeout

**3.1 Verify.** Run the suite on the tree you are about to integrate. A green
run earlier in the session only proves the tree it ran on.

**3.2 Detect the environment** — the same `GIT_DIR`/`GIT_COMMON` values from Step
0, captured **before** any `cd` (cleanup runs from outside the worktree).

| State | Menu | Cleanup |
|---|---|---|
| `GIT_DIR == GIT_COMMON` | 3 options | nothing to clean |
| linked worktree, named branch | 3 options | only if this skill created it |
| linked worktree, detached HEAD | 2 options (no local merge) | leave it to the host |

**3.3 Confirm the base.** The base is what the branch forked from. If it is not
stated in the plan or the conversation, ask. Merging into the wrong base is
expensive to undo.

**3.4 Present the menu** — exactly these options, then wait:

```
1. Merge back to <base> locally
2. Push and open a pull request
3. Keep the branch as-is (I'll handle it later)
```

Discarding is **not** a menu item. It happens only when the user asks for it in
words, and then only after they type `discard` in reply to a list of what will
be destroyed (branch, commits, path).

**3.5 Execute the choice.**

- Merge: `cd` to the main repo root first, merge, then **re-run the suite on the
  merged result**. A failure there stops everything: nothing was pushed, so the
  merge is local and recoverable.
- PR: push and open it with the forge's tooling; the worktree stays, because PR
  feedback is fixed there.
- Keep: report branch and path; change nothing.

**3.6 Two-repo commit discipline (this repo only).** A change that spans the
shell and the product ships as: submodule commit first, parent pointer bump in
the **same** parent commit, and generated layers re-synced (`agents sync`)
before the pointer moves. A parent commit that bumps the pointer without the
matching submodule commit is a broken checkout for everyone else.

When several worktrees carry submodule branches, merge those branches into the
submodule's `main` **serially**. After each merge, point the parent integration
branch at the merged submodule `main` commit; never merge a stale task gitlink
from an older worktree. Verify with
`git -C 3rdparty/MediaServo merge-base --is-ancestor <task-commit> HEAD` and
re-run the gates on the merged tree. Memory/status/ID write-back happens here,
not in worker sessions.

**3.7 Clean up only your own.** If this skill created the worktree:
`git worktree remove <path>` then `git worktree prune`. If removal is refused,
the worktree holds files that exist nowhere else — show them and ask; never
`--force` on your own initiative. Worktrees this skill did not create belong to
the host: leave them.

This repo's worktrees contain the MediaServo submodule: Git 2.25.1 refuses
plain removal (`working trees containing submodules cannot be moved or
removed`). After confirming no uncommitted or untracked files remain and with
the user's explicit consent, use `git worktree remove --force <path>` then
`git worktree prune`. Never use `--force` to hide uncommitted work — show it
and ask first.

## Forbidden

1. Creating a worktree without consent (unless a preference was already stated).
2. Treating a submodule as a worktree, or creating a worktree inside one.
3. Merging, pushing, or discarding on your own judgment — integration is the
   user's decision.
4. `--force` removal, or `git branch -D`, without an explicit request.
5. Bumping the parent pointer without the submodule commit.
6. Cleaning up worktrees or branches this skill did not create.
7. Running the full gate chain as a "baseline" — it belongs to batch closeout.

## Evidence standard

- Every closeout report states: branch, base, the exact test command, its
  output tail, and what was cleaned up.
- "Tests pass" without the command and its output is not evidence.
- If the merged result was not re-tested, say so explicitly.

## Gate boundary

- Baseline (Step 2): cheap gates only.
- Pre-merge (3.1): the touched surface's real gate.
- Post-merge (3.5): same suite, on the merged tree.
- Before the pointer bump: `agents sync` then `agents check`, both repos; when
  memory changed, also
  `python3 3rdparty/MediaServo/scripts/agents/check_memory_index.py` and
  `python3 3rdparty/MediaServo/scripts/agents/check_numbering.py`.
- Release gates (`./msrtc.sh check`, packaging, artifacts) belong to
  `shipping-and-launch` — this skill hands off before them.

## Anti-excuses

| Excuse | Reality |
|---|---|
| "I'm obviously not in a worktree" | Submodules and harness worktrees both fool eyeballing. Run Step 0. |
| "The directory is surely ignored already" | `git check-ignore` costs one second; an unignored worktree commits the tree. |
| "Tests passed earlier this session" | Run them on the tree you are about to integrate. |
| "They obviously want it merged" | Integration is the user's decision. Present the menu and wait. |
| "Yeah, get rid of it counts as confirmation" | Only the typed word `discard` authorizes deletion. |
| "The merged-result failure is probably flaky" | A failing merged result stops the closeout. Investigate first. |
| "The push was rejected, force-push will fix it" | A rejected push means the remote moved. Force-push only on explicit request. |
| "This other worktree looks stale" | Not yours. Only remove what this skill created. |

## Relations

- `shipping-and-launch` starts where this ends: release, tag, artifacts, rollback.
- `incremental-implementation` produces the commits this skill integrates.
- `parallel-subagent-delivery` hands off after its final whole-branch review.
- `think-before-act` owns the act gate; a closeout decision is still a decision.
- `documentation-and-adrs` records a durable decision when the closeout settles
  one (base choice, deferred work).