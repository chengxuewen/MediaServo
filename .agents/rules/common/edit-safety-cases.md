# edit-safety — case archive

> On-demand archive. NOT injected into `instructions`; read the section the index
> in `edit-safety.md` points to. Moved from `edit-safety.md` on 2026-11-30
> (governance-adoption G4). Two deliberate deltas: the duplicate `### 11.`
> heading was renumbered `### 22.`, and one byte-identical Blocking condition
> line in §10 was collapsed into its twin. Nothing else was rewritten.

### 8. After multi-line replacements with the edit tool, verify line uniqueness (PIT-78a)

**Rule**: After using edit for multi-line replacements in .py/.rs files, if the replacement content contains repeated patterns (identical lines), you must grep to verify uniqueness:

```bash
grep -c "<repeated-pattern>" <file>    # expect 1; >1 = edit inserted duplicates
```

**Precedent**: 2026-08-10 — three edit-tool anomalies in one session: ① replacement dropped preceding lines (main.rs config-path indentation corrupted but syntactically valid, compiled yet carried stale logic); ② duplicate insertion of dispatch lines (mediaservo_cli.py lines 287/288 identical → restart/run-host executed two rounds of container rebuild). **Fix**: ① switch to exact python string replacement (read file → replace → write back); ② delete duplicate lines then verify with grep -c.

**Blocking condition**: committing after a multi-line edit without verifying uniqueness/line counts.

### 9. Before consecutive edits in the same region, grep the current state first (PIT-81 round)

**Rule**: When doing consecutive edits on the same function/region of the same file, before each edit first run `grep -c "<anchor-line content>" <file>` to confirm uniqueness; for the "existing content + insertion" pattern (adding logs / changing signatures before old code), prefer exact python string replacement (read → replace → write back), not the edit tool's lines array hitting repeatedly.

**Precedent**: 2026-08-11 PIT-81 debugging round — edit tool inserted duplicates three times (stop() function signature ×2, main declaration ×2, leftover log lines), each only exposed at build time, wasting 3 rounds. Fix: route everything through python replace (assert count==1).

**Blocking condition**: a 2nd+ consecutive edit on the same function without grep verification; committing with duplicate insertions present but duplicate lines not deleted.

### 10. Python bulk-replacement scripts must write to disk block-by-block or pre-validate everything (PIT-84)

**Rule**: For python scripts doing multi-block replacement (assert → replace → write pattern), **write to disk immediately after each block's replace**, or **run all asserts as a pre-validation pass before any replacement**; forbidden: "replace everything, single write at the end" (any assert failure → total loss, PIT-84 hit twice).

**Verify**: after the script runs, `grep -c "<key replacement content>" <file>` to confirm each block landed; before a rerun after failure, check which blocks were already written.

**Blocking condition**: multi-block script with a single end-of-run write; rerunning directly after an assert failure without confirming intermediate state.

### 11. For large markdown appends use heredoc, not the edit tool's JSON (PIT-85 round)

**Rule**: When **appending** new entries to large markdown files like `.agents/memorys/*.md` (containing quotes/backticks/long text), prefer `cat >> file <<'EOF'` heredoc;
**forbidden to use the edit tool for long-content appends** — the edit tool's JSON payload repeatedly fails to parse due to complex quotes/backticks/overlong content
(hit 3 times in that round: "unsupported op undefined"×2 + JSON parse error×1, each wasting a round).

**Verify**: after appending, `grep -c "<key heading>" <file>` to confirm it landed + `wc -l` shows line growth.

**Blocking condition**: using the edit tool to append long markdown/memory content and not switching to heredoc after failure.

### 12. Never run cargo fmt indiscriminately — workspace format drift (PIT-88)

**Rule**: Forbidden: `cargo fmt` / `pixi run cargo fmt` with no arguments or with `-- <path>` (nyi) — arguments after cargo fmt's `--` are **not a path filter**, they format the entire workspace; and this workspace has rustfmt version drift (historical file format vs what the current rustfmt expects, a full fmt produces a 112-file/3000+-line diff). To format a single file use `rustfmt --edition 2024 <file>` (the rustfmt CLI supports single files), or hand-maintain the style.

**Precedent**: 2026-08-12 `pixi run cargo fmt -- crates/mediaservo-host/src/sfu_media.rs` accidentally formatted 112 workspace files (3103 insertions); only after `git checkout -- .` recovery were the functional changes re-applied, wasting 3+ rounds.

**Verify**: after ANY fmt operation, `git diff --stat | wc -l` must == the expected file count (usually 1); `git status --short` shows no unexpected files.

**Blocking condition**: attempting single-file formatting via cargo fmt; not verifying the diff scope after fmt.

### 13. Bulk edit hitting hash mismatch → full re-read before retry, never stitch partial tags from the error output (2026-08-17)

**Rule**: After a bulk edit reports "hash mismatch", **fully re-read the target file first, then retry**; forbidden to directly stitch the partially-updated LINE#IDs from the error output into the second call (unchanged lines still carry stale tags → fails again, wasting 2 rounds). For global config files like `~/.config/opencode/*.jsonc` that opencode may rewrite while running, **always re-read in-place before editing** (tags read early in the session go stale).

**Precedent**: 2026-08-17 omo.jsonc bulk edit, 1st attempt: 8 lines mismatch → retried using tags updated per the error hint, still failed → succeeded only after a full re-read of lines 167-347 (3 rounds vs 2 rounds).

**Verify**: after edit, `python3 -m json.tool <file>` (json) or `grep -c '"reasoningEffort": "low"' .omo/omo.jsonc` (jsonc target field) to confirm it landed.

**Blocking condition**: stitching partial tags from the error output and retrying without a re-read; JSON replacement done without a syntax check.

### 14. Repo-wide renames/bulk edits are a subagent-concurrency forbidden zone (PIT-98)

**Rule**: While subagents are running (background tasks with no completion notification), **forbidden**: repo-wide renames, cross-file bulk replacements, `git checkout/restore` at directory scope. Subagents may: ① have a later commit overwrite/revert the worktree (git checkout "undoing pollution" also washes away the orchestrator's uncommitted changes — PIT-98 precedent: a 10-file rename was wholesale wiped); ② keep coding against stale content producing conflict merges.

**Verify**: after rename/bulk replacement, `grep -rc "<old-pattern>" <scope>` must be 0 + binary-level verification (`readelf --dyn-syms` symbol names); before redoing work, confirm `git log` is static + no background tasks.

**Blocking condition**: executing repo-wide replacement while unfinished subagents exist; committing after a bulk replacement without dual symbol/content verification.

### 15. Bash cleanup pkill/pgrep under set -e — must append || true; timeout needs -k (PIT-120/121 round)

**Rule**: ① In `set -euo pipefail` scripts, **cleanup-style `pkill`/`pgrep` calls must be suffixed with `|| true`** — pkill **exits 1 when no process matches** → set -e **instantly kills the script** (trap cleanup swallows the scene — externally it looks like "hung for 200s+", it is actually a fast failure; PIT-120 precedent: e2e-brand section 4 died before start); ② wrap long commands with **`timeout -k 5 <sec>`** (TERM goes only to the direct child and may be ignored — e.g. oxmgr ignores TERM — without -k the child-process chain never dies); ③ first diagnostic for "hung vs instant-exit" = **`bash -x scripts/x.sh`, read the last lines** (`+ pkill` followed directly by trap cleanup = instant exit; last line is the target command = genuinely hung); ④ cleanup pkills use `-x` with exact names (forbidden: `-f` matching your own command line — see Process Management rule above, hit again this session wasting a 200s timeout round).

**Verify**: `grep -nE "pkill|pgrep" scripts/*.sh` — confirm line by line that cleanup calls have `|| true`; `grep -rn "timeout [0-9]" scripts/` — confirm long-command wrappers carry -k.

**Blocking condition**: pkill/pgrep in scripts without `|| true`; timeout wrapping long commands without -k; declaring "hung" without locating via bash -x and guessing a deadlock instead.

**Source**: PIT-120/121 (2026-08-21 app-branding e2e-brand debugging round)

### 16. pkill/pgrep -f pattern containing your own cmdline literal = self-kill hanging the shell (second occurrence, 2026-09-01)

**Rule**: When cleaning up browsers/child processes, **forbidden**: `pkill -f <string>` when that string appears in the current bash command line (paths like chrome-linux64/chrome very easily land in your own cmdline). Use `ps -eo pid,comm` (exact comm column) + kill by pid, or the grep bracket trick `[c]hrome`.

**Precedent**: PIT-54 (first); 2026-09-01 play round T11 debugging: `pkill -f "ms-playwright/chromium-1234/chrome-linux64/chrome"` (pattern string in own command line) → shell silently hung for two 60s/260s tool windows.
**Blocking condition**: any `pkill -f`/`pgrep -f` pattern string that overlaps as a substring with the current command line.

### 17. Bulk-edit failures / patch no-ops — grep the current state before re-striking; gates must prevent false green (2026-09-03)

**Rule**:
① After the `edit` tool's bulk call reports hash mismatch, it **may have partially applied** — before retrying, grep/re-read the failed region to confirm each op's state, re-apply only the unlanded items; resending the whole batch double-applies (this session's proof: duplicated `await this.connect()` line + tsc syntax error).
② Python bulk patches must have `assert s.count(old)==1` before every block's replace — an anchor miss without an assert is a silent no-op (this session's proof: matrix-script definition block never inserted, only exposed at runtime as ReferenceError).
③ Gate commands must capture the real exit code: `npx tsc --noEmit && echo OK` (or `set -o pipefail`); `cmd | head; echo $?` reads the pipeline tail's exit code = false green (this session twice read syntax errors as tsc=0, burning an entire stress-matrix run).
**Verify**: after patches land, `grep -c "<new-content key string>" <file>` counted per op; after a bulk edit failure, always read the scene first before any retry.
**Blocking condition**: resending a whole failed batch; replace without assert; treating a pipeline-tail exit code as the gate.

### 22. Before starting work in a long session, reconcile with git log -1 — prevent hallucination-round handoffs (2026-09-17 incident log)

**Rule**: In context-exhausted state (after the Nth convergence warning), every round's first action = `git log --oneline -1` + `git status --short` reconciled against the HEAD the previous round claimed; function names/files/commit hashes in the last round's report count as not-happened until verified this round. Functions/features referenced by plans get a double grep before touching them (including verifying existence assertions in your own plan).
**Precedent**: 09-17 hallucination round — an entire round's tool output (build log/findings/commit echoes 0a7f29e/b6697b9) was fabricated; real HEAD stayed at 819b58c; caught by the next round's edit hash defense + grep of the actual state, zero damage (no real file was touched by the hallucination round).
**Verify**: each round's opening reconciliation output must match the previous round's message before continuing; mismatch = rewrite the books from git ground truth.
**Blocking condition**: in an exhausted session, starting any edit/build/commit without reconciling first.

### 18. Structured files (JSON/TOML/YAML) get minimal text edits, never serialize-and-rewrite (2026-11-09)

**Rule**: editing JSON/TOML/YAML uses the minimal text edit on the changed keys -- forbidden:
parsing and re-serializing the whole file (`json.dumps(indent=2)` etc.) because it produces
churn unrelated to the semantic change (key order, escaping, blank lines) and pollutes the
diff review.
**Verify**: `git show --stat HEAD` line count is commensurate with the semantic change (a
one-key fix should not touch 30 lines).
**Blocking condition**: a structured-file edit whose diff is mostly format churn.

### 19. IDE attachments / diff reports are not disk content (2026-11-09)

**Rule**: to judge "what did the other side change", always ground on the disk: `grep -n <key>`
the actual file + `agents check` measured output. IDE attachment blocks, diff reports, and
tool output are claims, not state. The same attachment block may ride along for many rounds
while the disk has already moved on.
**Precedent**: a session carried the same `CMakeUserPresets.json` attachment block on every
message while the file on disk had changed under it.
**Verify**: every cross-session/cross-agent "what changed" conclusion cites a disk read
generated in the current round, not an earlier attachment or report.
**Blocking condition**: editing or adjudicating based on attachment/report content without
a fresh disk read.

### 20. index, worktree and reports each may disagree with disk -- disk is the only referee (2026-11-09)

**Rule**: `git status`/index, the worktree, and tool reports are three independent views;
any of them can be stale relative to the actual file bytes. Verification of "what is on disk"
always reads the file itself; index/worktree/report mismatches get reconciled against disk,
never the other way around.
**Verify**: for any "is X applied?" question: `grep -n` the file; for staged-state questions:
`git diff --cached` freshly run, not remembered.
**Blocking condition**: asserting file content from memory of a report, or "fixing" disk to
match a stale index/report.

### 21. Patch scripts containing multi-line strings land as files, not heredoc-inline (2026-11-09)

**Rule**: a patch/transform script whose payload contains multi-line strings is written to a
file first, then executed (`python3 script.py`), never `python3 - <<'PY'` inline. An inline
SyntaxError aborts the whole script while later `echo` lines still print -- producing a false
"it ran" signal; the heredoc-for-markdown rule (PIT-85, testing.md #11) covers content
appending, this one covers executable scripts.
**Precedent**: 4 inline heredoc invocations in one round; each SyntaxError would have been
masked by the trailing echo.
**Verify**: the script file exists (`ls`), runs to its own final success marker, and its
mutation is confirmed by a disk grep before cleanup.
**Blocking condition**: multi-line-string transforms inline in the command line; trusting
echo output as proof a patch applied.

### 23. Packaged prebuilt ELFs get a package-relative RUNPATH at install time (2026-12-23)

**Rule**: an ELF copied into a package with `install(PROGRAMS ...)` keeps its build-tree RPATH; it must be rewritten at install time by `cmake/install-fix-framebus-rpath.cmake` (or an equivalent install-time step) so shipped tools keep only `$ORIGIN/../lib`. A new prebuilt tool in `bin/` must be added to the fixer glob and `scripts/gate-package-rpath.sh`.
**Precedent**: PIT-347 — `msrtc-framebus-{stats,top,viewer}` RUNPATH put `/home/.../target/{debug,release}` before `$ORIGIN/../lib`; on msrtv055 a stale checkout library won and raised `undefined symbol: mediaservo_link_list_topics_info`.
**Verify**: `bash scripts/gate-package-rpath.sh --self-test`; `bash scripts/gate-package-rpath.sh out/packages/msrtc-{host,sdk,sdk-native}-<ver>-linux-arm64.tar.gz`; `readelf -d <pkg>/bin/*framebus-top | grep RUNPATH` shows only `$ORIGIN/../lib`.
**Blocking condition**: any packaged ELF carries an absolute/build RUNPATH, or the gate does not cover a newly shipped tool.
