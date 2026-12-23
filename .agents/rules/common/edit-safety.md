# Code Edit Safety

> **Target audience**: AI agents editing MediaServo source code.
> **Violation of these rules causes token waste from repeated fix cycles.**

## Tool Selection

| Change Size | Tool | Reason |
|-------------|------|--------|
| Rewrite entire function/file | `write` | Guarantees brace balance, no stale lines |
| ≤20 line single-location edit | `edit` | Minimal diff, safe for small changes |
| Structural pattern replacement | `ast_grep_replace` | Syntax-aware, preserves matching |
| Complex multi-file refactor | Delegate to subagent | Isolated context, verify independently |

## Forbidden Patterns

| Anti-Pattern | Why |
|--------------|-----|
| `sed` for code modification | Quote escaping errors, regex silent failures |
| Multiple sequential `edit` calls without re-reading | Line numbers drift, stale hash IDs |
| Deleting a line by replacing with empty `lines: []` and assuming brace count is still correct | May leave unbalanced braces |
| Appending `}` to "fix" an unclosed delimiter without counting braces first | Masks root cause, may create double-close |

## Verify Immediately

After EVERY code change (edit, write, or ast_grep_replace):

```
Rust:   cargo check -p <crate>       (5-15s)
TS/TSX: npx tsc --noEmit             (3-5s)
YAML:   docker compose config --quiet (compose files)
Shell:  bash -n <script>             (scripts)
```

### Batch edits arrays must be verified operation-by-operation (PIT-41)

When multiple replace operations reference adjacent regions, boundary line numbers/content easily slip out of place (one operation may overwrite another operation's keep-region). Run the corresponding format verification immediately after each edit call; if breakage is found → re-read the file and restore, do not stack fixes on top.

If verification fails, STOP. Do NOT apply another edit on top. Instead:
1. `git diff` to see what changed
2. If the change is wrong, `git checkout -- <file>` to revert
3. Re-apply the fix correctly

## Brace Safety Checklist

Before marking any multi-line edit complete, verify:
- [ ] Every `{` has a matching `}` at the same indent level
- [ ] Every `(` has a matching `)`
- [ ] Every `[` has a matching `]`
- [ ] No duplicate function definitions or closing braces
- [ ] `cargo check` / `tsc --noEmit` passes

## When to Delegate

Delegate to a `deep` category subagent when:
- The change touches 3+ files
- The change requires understanding cross-module dependencies
- You've failed the same edit 2+ times

The subagent gets a clean context, reads the files fresh, and applies all changes atomically.

## Architectural Decision Gate (NON-NEGOTIABLE)

Before implementing ANY architectural change (protocol, data flow, transport mode, API contract):
- **ALWAYS ask the user first** using the `question` tool with explicit options
- **NEVER fall back to an alternative architecture** without user approval
- **NEVER silently switch** from the agreed architecture (e.g., SFU → P2P) even if it seems "easier"
- **NEVER implement a workaround** that changes the system's design without explicit user consent

If the agreed approach fails, report the failure and ask: "Approach X failed, cause is Y. I suggest switching to Z — do you agree?"

## Test Execution Constraint (NON-NEGOTIABLE)

After claiming tests are written or features are working:
- **ALWAYS run the tests** against the live system. Writing test files without executing them is a violation.
- **ALWAYS report actual test output** — pass/fail counts, error messages. Never claim "tests pass" without evidence.
- **E2E tests MUST run against the actual running service**, not mocked endpoints.
- If tests fail, fix them in the same turn. Do not defer to "later".

## Verification Honesty (NON-NEGOTIABLE)

- **NEVER claim a feature works based on a partial test.** A Python WS test passing does NOT mean the browser flow works.
- **ALWAYS verify at the actual user-facing layer.** If the feature is browser-based, test in the browser. If it's API-based, test with curl.
- **ALWAYS report exactly what was tested and what was NOT tested.** Example: "Python WS test passed. Browser flow NOT yet verified."
- **NEVER present a component test as end-to-end proof.** Each layer must be verified independently.
- **If you cannot verify at the user-facing layer, say so explicitly.** Do not imply success.

## Feature Flag Discipline

- **ALL required features MUST be in `default` features** in Cargo.toml — never require manual `--features` for core functionality
- **Build commands in docs MUST include all features** — never document `cargo build` without required features
- **Before running server, ALWAYS verify**: `cargo build -p mediaservo-server` (with defaults) produces working binary
- **If a feature is optional, it must be explicitly opt-out** (disable with `--no-default-features`)

## Self-Verification Requirement (NON-NEGOTIABLE)

- **ALWAYS verify browser-based features yourself using Playwright MCP tools** (`local-playwright_browser_navigate`, `local-playwright_browser_evaluate`, etc.)
- **NEVER ask the user to test what you can test yourself.** If Playwright is available, use it.
- **After fixing a browser bug, ALWAYS re-test in the browser** before reporting the fix.
- **Report the actual browser console output** as evidence of verification.

## User Confirmation Before Edit (NON-NEGOTIABLE)

- **NEVER start editing files without explicit user approval.** Describing a plan ≠ approval to execute.
- **When user asks 'what can be done' or 'is it possible to...', they are asking a question, not giving an instruction to edit.** Answer the question. Do NOT edit files.
- **Before editing, present the plan AND use the `question` tool to confirm.** Wait for affirmative response before touching files.
- **Silence / 'continue' / timeout ≠ approval.** Only explicit 'yes' / 'do it' / 'proceed' counts.

## Process Management (shell)

- **NEVER use `pgrep -f` / `pkill -f` with a pattern that matches your own shell command line** (e.g. `pgrep -f "mediaservo-host"` from a bash tool whose command string contains that literal) — it kills the shell itself, hanging the tool. Use `pgrep -x <exact-process-name>` (matches process name only, e.g. `mediaservo-host`), or exclude own PID.
- **Killing + relaunching in one shell command** can kill the just-started process (SIGTERM/SIGHUP to the process group on tool timeout). Launch with `setsid nohup ... < /dev/null & disown` and verify with `pgrep -x` in a separate call.
- **Port-in-use on relaunch** (e.g. `Failed to bind 0.0.0.0:9801`) almost always means the old process survived the kill — verify with `ss -tlnp | grep <port>` and kill by PID.
- **Container-recreated services lose apt-installed tools** (gdb etc.) — install debug tools in the Dockerfile dev target, not per-container.

**Source**: PIT-54 debugging round (2026-08-04: pgrep -f self-kill, container recreation lost gdb)

## Network Tooling (bash)

- **curl against local services must use --noproxy**: when the bash environment has `http_proxy`, `curl http://127.0.0.1:5173` goes through the proxy → timeout hang (presents as "Vite not responding"). Use `curl --noproxy "*" http://127.0.0.1:PORT/`.
- **Container tcpdump filters must account for NAT**: packets from the host to the container subnet (172.18.0.2) have their source IP rewritten to the gateway (172.18.0.1) — `not host 172.18.0.1` filters out this machine's browser/app traffic as well. Distinguish by **source port** (Host's fixed port vs browser's random ports), not by source IP.

**Source**: PIT-56/58 debugging round (2026-08-04)

## Git Recovery Operations

- **Bulk `git restore <paths>` recovering staged deletions may leave some directories not actually written back to the worktree** — `git ls-files` (index) shows files but the disk (worktree) is empty, grep in that directory returns nothing. Root cause: `restore` recovers staged-deleted paths incompletely. **Prefer `git checkout HEAD -- <paths>`** (force write-back from HEAD to the worktree).
- **Verification must be a full comparison, never a sample**: after restoring/deleting N directories, check each one with `for d in ...; do echo "[$d] index=$(git ls-files $d/ | wc -l) worktree=$(ls $d/ 2>/dev/null | wc -l)"; done` — index and worktree counts must all be equal. Only `ls`-ing some directories = missed gaps (PIT-68: 10 directories "restored", only 7 actually written back, 3 empty on disk went unnoticed).

**Source**: PIT-68 (2026-08-06 .agents trim recovery round)

## Case index (on demand)

> The numbered cases moved to `edit-safety-cases.md` on 2026-11-30 so they load
> only when needed. Every Blocking condition still exists there, verbatim; this
> block is the trigger map. Read the case file when a line below matches.

- §8 multi-line edit landed -> verify line uniqueness (PIT-78a)
- §9 consecutive edits in one region -> grep the current state first (PIT-81)
- §10 python bulk replacement -> write per block or pre-validate (PIT-84)
- §11 large markdown append -> heredoc, not the edit tool JSON (PIT-85)
- §12 formatting -> never `cargo fmt` without a file scope (PIT-88)
- §13 bulk edit hash mismatch -> re-read before retry
- §14 repo-wide rename / bulk replace while subagents run -> forbidden (PIT-98)
- §15 shell cleanup `pkill`/`pgrep` under `set -e` -> append `|| true`, `timeout -k` (PIT-120/121)
- §16 `pkill -f` matching your own command line -> self-kill
- §17 bulk edit silently no-ops -> grep before re-striking
- §18 JSON/TOML/YAML edit -> minimal text edit, never re-serialize
- §19 IDE attachment or diff report quoted as fact -> not disk content
- §20 index / worktree / report disagree -> disk is the referee
- §21 patch script with multi-line strings -> land it as a file, not inline
- §22 long session, exhausted context -> reconcile with `git log -1` first
- §23 packaged prebuilt ELF RUNPATH -> pin $ORIGIN/../lib and run package rpath gate (PIT-347)
