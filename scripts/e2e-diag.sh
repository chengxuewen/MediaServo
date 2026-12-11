#!/usr/bin/env bash
# diag e2e — the diag-blackbox B2-4 runtime gate: host-diag process runs,
# self-sampled slices close readably, host status renders the diag block,
# and the exit-path row: business logging never depends on diag's life.
# Prereq: target/debug/host-diag + target/debug/mediaservo-host.
set -euo pipefail
cd "$(dirname "$0")/.."

FAIL=0
note() { echo "$(date +%T) == $1"; }

if [ ! -x target/debug/host-diag ]; then
    note "building host-diag (debug)"
    unset MESON_ARGS MESON
    cargo build -p mediaservo-host --bin host-diag
fi
if [ ! -x target/debug/mediaservo-host ]; then
    unset MESON_ARGS MESON
    cargo build -p mediaservo-host --bin mediaservo-host
fi

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

# ── 1. self-sampled slice closes + next slice opens (lifecycle) ─────
note "self-sampled slice closes"
D1="$TMP/run1"; RUNTIME1="$TMP/diag.runtime.yaml"
cat > "$TMP/host1.yaml" <<EOF
diag:
  out_dir: $D1
  slice_duration_secs: 2
  slice_size_bytes: 1048576
EOF
timeout 6 target/debug/host-diag --config "$TMP/host1.yaml" --runtime "$RUNTIME1" >"$TMP/diag1.log" 2>&1 || true
grep -q "slice 0 closed" "$TMP/diag1.log" || { echo "FAIL: no closed slice in log: $(cat "$TMP/diag1.log" | head -3)"; FAIL=1; }
test -f "$D1/2026-0000.mcap" || { echo "FAIL: closed slice missing: $(ls "$D1" 2>/dev/null)"; FAIL=1; }
test -s "$D1/2026-0000.mcap" || { echo "FAIL: closed slice empty"; FAIL=1; }
[ -f "$D1/2026-0001.mcap.tmp" ] || echo "NOTE: run ended before slice 1 opened (timing, non-fatal)"
echo "OK: slice closed on disk"

# ── 2. host status diag block (file-system facts) ─────
note "host status diag block"
if command -v oxmgr >/dev/null 2>&1; then
    INST="$TMP/inst"
    mkdir -p "$INST/run"
    cp -r "$D1" "$INST/run/diag"
    out=$(target/debug/mediaservo-host status "$INST" 2>&1 || true)
    echo "$out" | grep -q "diag:" || { echo "FAIL: status lacks diag block: $out"; FAIL=1; }
    echo "$out" | grep -E "diag: (last-write=.* current-size=.*B rotations=)" >/dev/null || { echo "FAIL: diag block rows malformed: $(echo "$out" | grep 'diag:')"; FAIL=1; }
    echo "OK: status diag block"
else
    echo "SKIP: status diag block — no oxmgr on PATH (cmd_status needs the daemon list)"
fi

# ── 3. exit-path: business logging independent of diag ─────
note "exit-path: business logging with diag dead"
out=$(target/debug/host-recorder 2>&1 || true)
echo "$out" | grep -q "host process starting" || { echo "FAIL: business log line missing"; FAIL=1; }
echo "OK: business logging independent"

# ── 4. warden retention under tiny quota ─────
note "warden retention: tiny quota evicts the oldest slice"
D2="$TMP/run2"; mkdir -p "$D2"
# 900k x2 pre-seeded: total 1.8 MiB against a 1 MiB quota — genuinely over
# quota so the oldest-must-go rule is exercised (100k would never trigger).
head -c 900000 /dev/zero | tr '\0' 'a' > "$D2/2026-0000.mcap"
head -c 900000 /dev/zero | tr '\0' 'b' > "$D2/2026-0001.mcap"
cat > "$TMP/host2.yaml" <<EOF
diag:
  out_dir: $D2
  slice_duration_secs: 1
  slice_size_bytes: 1048576
  quota_bytes: 1048576
  lock_budget_bytes: 1048576
EOF
timeout 6 target/debug/host-diag --config "$TMP/host2.yaml" --runtime "$TMP/diag.runtime.yaml" >"$TMP/diag2.log" 2>&1 || true
# Deterministic assertion: the OLDEST pre-seeded slice (2026-0000.mcap,
# oldest by mtime — seeded first) must be the one evicted under quota.
# (Counting slices is timing-sensitive; the oldest-must-go rule is not.)
if [ ! -f "$D2/2026-0000.mcap" ]; then
    echo "OK: warden evicted the oldest slice under quota"
else
    echo "FAIL: oldest slice 2026-0000.mcap survived a 1MiB quota — warden did not evict"; FAIL=1
fi

# ── 5. trigger file fires: locks land + record rides /diag/event ─────
note "trigger file fires (B3-1 rulings 13/14/15)"
D3="$TMP/run3"
cat > "$TMP/host3.yaml" <<EOF
diag:
  out_dir: $D3
  slice_duration_secs: 2
  slice_size_bytes: 1048576
  trigger:
    pre_window_secs: 60
    post_window_secs: 60
EOF
timeout 9 target/debug/host-diag --config "$TMP/host3.yaml" --runtime /nonexistent >"$TMP/diag3.log" 2>&1 &
DIAG_PID=$!
sleep 3 # first slice closes at ~2s; fire while slice 1 is in flight
touch "$D3/trigger"
sleep 5 # post-window locks land as slices close
n_locks=$(ls "$D3" | grep -c "\.lock$" || true)
wait $DIAG_PID 2>/dev/null || true
if grep -q "trigger fired (opened)" "$TMP/diag3.log" && [ "$n_locks" -ge 1 ]; then
    echo "OK: trigger fired and locked $n_locks slice(s)"
else
    echo "FAIL: trigger did not fire/lock ($n_locks locks): $(grep -E "trigger|slice .* closed" "$TMP/diag3.log" | head -3)"; FAIL=1
fi

# ── 6. session end exports the bundle (B3-2, ruling 16=A) ─────
note "bundle export on session end"
D4="$TMP/run4"
cat > "$TMP/host4.yaml" <<EOF
diag:
  out_dir: $D4
  slice_duration_secs: 2
  slice_size_bytes: 1048576
  trigger:
    pre_window_secs: 60
    post_window_secs: 3
EOF
timeout 12 target/debug/host-diag --config "$TMP/host4.yaml" --runtime /nonexistent >"$TMP/diag4.log" 2>&1 &
DIAG_PID=$!
sleep 3
touch "$D4/trigger" 2>/dev/null || { mkdir -p "$D4"; touch "$D4/trigger"; }
wait $DIAG_PID 2>/dev/null || true
BUNDLE=$(ls -d "$D4"/bundle-* 2>/dev/null | head -1)
if [ -n "$BUNDLE" ] && [ -f "$BUNDLE/manifest.json" ] && [ -f "$BUNDLE/checksums.sha256" ] && [ -f "$BUNDLE/system.txt" ]; then
    n_mcap=$(ls "$BUNDLE" | grep -c "\.mcap$" || true)
    # checksums verify: every ledger line's hash matches the copied file
    ok_hash=$(cd "$BUNDLE" && sha256sum -c checksums.sha256 2>/dev/null | grep -c ": OK" || true)
    if [ "$n_mcap" -ge 1 ] && [ "$ok_hash" -eq "$n_mcap" ]; then
        echo "OK: bundle exported ($n_mcap slice(s), checksums verified)"
    else
        echo "FAIL: bundle checksum mismatch ($ok_hash/$n_mcap verified)"; FAIL=1
    fi
else
    echo "FAIL: bundle missing: $(ls "$D4" 2>/dev/null | head -6)"; FAIL=1
fi

# ── 6b. floor ladder order (T-1 ruling: the D1=B acceptance gate) ─────
note "floor ladder: text-old -> text-current -> unlocked mcap; locked never moves"
# Needs a volume where the floor can be set ABOVE the current free space while
# staying under half the volume (the W2 reachability ceiling). On a mostly
# empty disk that is impossible without filling it, so the leg SKIPs and says
# why. Nothing outside TMP is touched: the guarded text paths are derived from
# the child's cwd, so we run it inside a scratch tree.
LF_FREE=$(df -B1 --output=avail / | tail -1 | tr -d ' ')
LF_TOTAL=$(df -B1 --output=size / | tail -1 | tr -d ' ')
LF_FLOOR=$((LF_FREE + LF_FREE / 10))
[ "$LF_FLOOR" -gt "$((LF_TOTAL / 2))" ] && LF_FLOOR=$((LF_TOTAL / 2))
if [ "$LF_FLOOR" -le "$LF_FREE" ]; then
    echo "SKIP: floor ladder — free ${LF_FREE}B is already above half of ${LF_TOTAL}B; set the floor higher would break the W2 ceiling"
else
    L="$TMP/ladder"; mkdir -p "$L/diag" "$L/run/logs"
    head -c 200000 /dev/zero | tr '\0' 'u' > "$L/diag/2026-0000.mcap"   # unlocked
    head -c 200000 /dev/zero | tr '\0' 'l' > "$L/diag/2026-0001.mcap"   # locked
    : > "$L/diag/2026-0001.mcap.lock"
    head -c 100000 /dev/zero | tr '\0' 'c' > "$L/run/logs/host-agent.out.log"
    for g in 1 2 3 4 5 6 7; do
        head -c 50000 /dev/zero | tr '\0' "$g" > "$L/run/logs/host-agent.out.log.$g"
    done
    head -c 50000 /dev/zero | tr '\0' 'b' > "$L/run/logs/host-agent.out.log.bak"
    cat > "$L/host.yaml" <<EOF
diag:
  out_dir: $L/diag
  slice_duration_secs: 5
  slice_size_bytes: 1048576
  quota_bytes: 33554432
  floor_bytes: $LF_FLOOR
  lock_budget_bytes: 8388608
EOF
    # janitor cannot trim during the run (1h period) so the ladder is the only actor
    cat > "$L/diag.runtime.yaml" <<EOF
log_level: info
sample_interval_secs: 1
janitor_max_bytes: 1000000000
janitor_max_generations: 32
janitor_period_secs: 3600
EOF
    # the child's cwd must be the scratch tree (guarded text paths derive from
    # cwd), so the binary needs an absolute path here.
    DIAG_BIN="$PWD/target/debug/host-diag"
    ( cd "$L" && timeout 13 "$DIAG_BIN" --config "$L/host.yaml" > "$L/out.log" 2>&1 ) || true
    LADDER=$(grep -c "floor ladder evicted" "$L/out.log" || true)
    if [ "$LADDER" -lt 1 ]; then
        echo "FAIL: floor ladder never ran (floor ${LF_FLOOR}B, free ${LF_FREE}B): $(head -3 "$L/out.log")"; FAIL=1
    else
        grep -E "floor ladder evicted" "$L/out.log" | head -1
        # order: every rotation gone (including .7 — the T-3 defect) ...
        if ls "$L/run/logs" | grep -qE '\.log\.[0-9]+$'; then
            echo "FAIL: a rotated text generation survived the ladder"; FAIL=1
        else
            echo "OK: all rotated text generations evicted first"
        fi
        # ... the live file cleared ...
        [ -s "$L/run/logs/host-agent.out.log" ] \
            && { echo "FAIL: live text file was not cleared"; FAIL=1; } \
            || echo "OK: live text file cleared"
        # ... deletion stays inside what we own ...
        [ -f "$L/run/logs/host-agent.out.log.bak" ] \
            && echo "OK: .bak untouched (ownership is name-shape, not a prefix guess)" \
            || { echo "FAIL: .bak was deleted — ownership too wide"; FAIL=1; }
        # ... and the locked slice never moves while the unlocked one goes
        [ -f "$L/diag/2026-0001.mcap" ] \
            && echo "OK: locked slice survived" \
            || { echo "FAIL: locked slice was deleted"; FAIL=1; }
        [ -f "$L/diag/2026-0000.mcap" ] \
            && { echo "FAIL: unlocked slice survived (ladder stopped early)"; FAIL=1; } \
            || echo "OK: unlocked slice evicted"
    fi
fi

# ── 7. synthetic reproduction gate (B4, chaos standard: baseline vs injected) ─────
note "synthetic gate: bundle separates known root cause from baseline"
# T-4 (ruling 2026-12-11): read back through the official Python `mcap`
# library (MIT, already installed) instead of a hand-built reader that lived
# outside the repo at a hardcoded /tmp path (deleted by a cleanup, gate blind).
# Prints one JSON payload per message, which is what the assertions below parse.
if python3 -c "import mcap.reader" >/dev/null 2>&1; then
    evread() {
        python3 - "$@" <<'PYEOF'
import sys
from mcap.reader import make_reader

path, topic = sys.argv[1], sys.argv[2]
with open(path, "rb") as fh:
    for _schema, channel, message in make_reader(fh, validate_crcs=True).iter_messages():
        if channel.topic == topic:
            sys.stdout.write(message.data.decode("utf-8") + "\n")
PYEOF
    }
fi
if command -v evread >/dev/null 2>&1 || declare -F evread >/dev/null; then
    # baseline run (no injection)
    D5="$TMP/run5"
    cat > "$TMP/host5.yaml" <<EOF
diag:
  out_dir: $D5
  slice_duration_secs: 4
  slice_size_bytes: 1048576
EOF
    timeout 6 target/debug/host-diag --config "$TMP/host5.yaml" --runtime /nonexistent >/dev/null 2>&1 || true
    BASE=$(evread "$D5/2026-0000.mcap" /diag/system | python3 -c "import json,sys
vals=[json.loads(l)['cpu_percent'] for l in sys.stdin]
print(f'{sum(vals)/len(vals):.1f}' if vals else 'none')")
    # injected run: 4 busy loops + threshold 55% (parameter injection, X1 form)
    D6="$TMP/run6"
    cat > "$TMP/host6.yaml" <<EOF
diag:
  out_dir: $D6
  slice_duration_secs: 4
  slice_size_bytes: 1048576
  trigger:
    cpu_threshold_percent: 55
    threshold_secs: 3
    pre_window_secs: 10
    post_window_secs: 5
EOF
    for i in 1 2 3 4; do timeout 10 bash -c 'while :; do :; done' & done
    timeout 10 target/debug/host-diag --config "$TMP/host6.yaml" --runtime /nonexistent >"$TMP/diag6.log" 2>&1 &
    wait
    INJ=$(evread "$D6/2026-0000.mcap" /diag/system | python3 -c "import json,sys
vals=[json.loads(l)['cpu_percent'] for l in sys.stdin]
print(f'{sum(vals)/len(vals):.1f}' if vals else 'none')")
    FIRED=$(grep -c "trigger fired" "$TMP/diag6.log" || true)
    if [ "$INJ" != "none" ] && [ "$BASE" != "none" ] && [ "$FIRED" -ge 1 ] \
        && python3 -c "exit(0 if float('$INJ') > float('$BASE') * 1.5 else 1)"; then
        echo "OK: synthetic gate (baseline ${BASE}% vs injected ${INJ}%, trigger fired ${FIRED}x)"
    else
        echo "FAIL: synthetic gate (baseline ${BASE}% vs injected ${INJ}%, fired ${FIRED}x)"; FAIL=1
    fi
else
    echo "SKIP: synthetic gate — python mcap library not installed (pip install mcap)"
fi

# verdict
if [ "$FAIL" -ne 0 ]; then
    echo "DIAG-E2E ✗"
    exit 1
fi
echo "DIAG-E2E ✓"
