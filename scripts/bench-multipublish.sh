#!/usr/bin/env bash
# bench-multipublish — window multi-publish (v0+v1) cost gate (PLAN ruling 28).
#
# Measures host-capturer (generator, 1920x1080@30) in two modes:
#   v1-only : wire.legacy_v0=false
#   dual    : wire.legacy_v0=true (v0 + v1)
# Asserts:
#   extra CPU <= MULTIPUBLISH_CPU_PCT (default 25) percent of one core per 1080p30 stream
#   no gaps / no bad frames on the subscribed topics
#   1080p I420 payload ratio (v0+v1)/v1 in [1.9, 2.1]
#
# Runs in --full / release (not per-PR): CPU is machine-dependent; use a fixed runner.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
FAIL=0
NOTE() { printf '\n== %s ==\n' "$*"; }
FAIL_MSG() { echo "FAIL: $*"; FAIL=1; }

SECS=${MULTIPUBLISH_SECS:-8}
CPU_LIMIT=${MULTIPUBLISH_CPU_PCT:-25}
SDK=${SDK_DIR:-$ROOT/out/bindings}
[ -d "$SDK/include/mediaservo" ] || { echo "FAIL: $SDK missing — run build bindings first" >&2; exit 2; }
bash "$ROOT/scripts/check-bindings-fresh.sh" --sdk "$SDK" || exit 2
[ -x "$ROOT/target/debug/host-capturer" ] || { echo "FAIL: host-capturer not built" >&2; exit 2; }

TMP=$(mktemp -d "${TMPDIR:-/tmp}/mpbench.XXXXXX")
CAP_PID=
cleanup() { [ -n "$CAP_PID" ] && kill "$CAP_PID" 2>/dev/null || true; rm -rf "$TMP"; }
trap cleanup EXIT

# Subscriber for frame/gap/bytes evidence.
cc -std=c11 -O2 -Wall -Wextra -Werror -I "$SDK/include" -I "$ROOT/examples/sdk/common" \
    "$ROOT/examples/sdk/c/framebus_stats.c" -L "$SDK/lib" -lmediaservo_link \
    -o "$TMP/stats" || { echo "FAIL: stats build" >&2; exit 2; }

"$ROOT/target/debug/mediaservo-host" init "$TMP/inst" >/dev/null 2>&1 || { echo "FAIL: host init" >&2; exit 1; }
"$ROOT/target/debug/mediaservo-host" token issue --for-ros "$TMP/inst" >/dev/null 2>&1 || { echo "FAIL: token" >&2; exit 1; }
TOKEN="$TMP/inst/etc/link/ros-vision.token"

write_cfg() {
    cat > "$TMP/inst/etc/host.yaml" <<EOF
sources:
  - id: "generator"
    mode: "generator"
    width: 1920
    height: 1080
    fps: 30
wire:
  legacy_v0: $1
EOF
}

# run_mode <legacy true|false> <label> [extra stats topic...]
run_mode() {
    local legacy=$1 label=$2; shift 2
    write_cfg "$legacy"
    rm -rf /tmp/iceoryx2 /dev/shm/iox2_* 2>/dev/null || true
    "$ROOT/target/debug/host-capturer" --camera generator --config "$TMP/inst/etc/host.yaml" \
        --token "$TMP/inst/etc/link/generator.token" >"$TMP/cap-$label.log" 2>&1 &
    CAP_PID=$!
    sleep 1.5
    [ -d "/proc/$CAP_PID" ] || { FAIL_MSG "$label: capturer exited"; tail -3 "$TMP/cap-$label.log"; return 1; }
    local t0 t1
    t0=$(awk '{print $14+$15}' "/proc/$CAP_PID/stat")
    env LD_LIBRARY_PATH="$SDK/lib" "$TMP/stats" --token "$TOKEN" "$@" --duration "$SECS" \
        >"$TMP/stats-$label.log" 2>"$TMP/stats-$label.err" || true
    t1=$(awk '{print $14+$15}' "/proc/$CAP_PID/stat" 2>/dev/null || echo "$t0")
    kill -TERM "$CAP_PID" 2>/dev/null || true
    wait "$CAP_PID" 2>/dev/null || true
    CAP_PID=
    local hz; hz=$(getconf CLK_TCK)
    python3 - "$t0" "$t1" "$SECS" "$hz" "$label" <<'PY' > "$TMP/cpu-$label.txt"
import sys
t0, t1, secs, hz, label = int(sys.argv[1]), int(sys.argv[2]), float(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
pct = (t1 - t0) / hz / secs * 100.0
print(f"{label} cpu_pct={pct:.2f}")
PY
    cat "$TMP/cpu-$label.txt"
    if grep -q 'publish .*failed\|ACL deny' "$TMP/cap-$label.log"; then
        FAIL_MSG "$label: publish/ACL errors in capturer log"
    fi
    cat "$TMP/stats-$label.log" | tail -2
}

NOTE "v1-only (legacy_v0=false)"
run_mode false v1only --topic video/raw/v1/generator
NOTE "dual (legacy_v0=true)"
run_mode true dual --topic video/raw/generator --topic video/raw/v1/generator

cpu_v1=$(sed -n 's/.*cpu_pct=\([0-9.]*\).*/\1/p' "$TMP/cpu-v1only.txt")
cpu_dual=$(sed -n 's/.*cpu_pct=\([0-9.]*\).*/\1/p' "$TMP/cpu-dual.txt")
[ -n "$cpu_v1" ] && [ -n "$cpu_dual" ] || FAIL_MSG "could not read CPU measurements"
if [ -n "$cpu_v1" ] && [ -n "$cpu_dual" ]; then
    echo "extra CPU (dual - v1only) = $(python3 -c "print(f'{float('$cpu_dual')-float('$cpu_v1'):.2f}')")% of one core"
    if python3 -c "import sys; sys.exit(0 if float('$cpu_dual')-float('$cpu_v1') <= float('$CPU_LIMIT') else 1)"; then
        echo "OK: extra CPU within ${CPU_LIMIT}%"
    else
        FAIL_MSG "extra CPU above ${CPU_LIMIT}% (v1=${cpu_v1}%, dual=${cpu_dual}%)"
    fi
fi

# Gaps/bad must stay zero on every subscribed topic.
for f in "$TMP"/stats-v1only.log "$TMP"/stats-dual.log; do
    [ -f "$f" ] || continue
    if grep -qE 'gaps=[1-9]|bad=[1-9]' "$f"; then
        FAIL_MSG "$(basename "$f"): gaps/bad > 0"
    fi
done

# Payload ratio from the dual run: (v0 bytes + v1 bytes) / v1 bytes.
v0b=$(grep -oE 'bytes=[0-9]+' "$TMP/stats-dual.log" | sed -n '1p' | cut -d= -f2)
v1b=$(grep -oE 'bytes=[0-9]+' "$TMP/stats-dual.log" | sed -n '2p' | cut -d= -f2)
if [ -n "$v0b" ] && [ -n "$v1b" ] && [ "$v1b" != 0 ]; then
    ratio=$(python3 -c "print(f'{(int('$v0b')+int('$v1b'))/int('$v1b'):.3f}')")
    echo "payload ratio (v0+v1)/v1 = $ratio"
    if python3 -c "import sys; sys.exit(0 if 1.9 <= float('$ratio') <= 2.1 else 1)"; then
        echo "OK: payload ratio within [1.9, 2.1]"
    else
        FAIL_MSG "payload ratio $ratio outside [1.9, 2.1]"
    fi
else
    FAIL_MSG "could not read payload bytes from dual stats"
fi

if [ "$FAIL" = 0 ]; then
    echo "OK: multipublish bench passed (CPU delta <= ${CPU_LIMIT}%, no gaps/bad, ratio in range)"
else
    echo "multipublish bench: FAIL"
fi
exit "$FAIL"