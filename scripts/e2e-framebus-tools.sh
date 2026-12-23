#!/usr/bin/env bash
# e2e-framebus-tools — acceptance for the T0/T1 FrameBus debug tools (gui-deps-supply G4).
#
# T0 mediaservo-framebus-stats: non-TTY line output, script-friendly.
# T1 mediaservo-framebus-top:   non-TTY line output + TUI on a pty (alt screen, quits on 'q').
# Both must run without X11 (they link no SDL), so this gate passes on a headless box.
#
# Prereqs: the tools (cmake --build <examples build> --target mediaservo-framebus-stats
# mediaservo-framebus-top), target/debug/framebus_pub_loop, a token file.
# Usage: scripts/e2e-framebus-tools.sh [--token FILE] [--bin-dir DIR] [--duration SEC]
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
ROOT=$PWD
FAIL=0
NOTE() { printf '\n== %s ==\n' "$*"; }
FAIL_MSG() { echo "FAIL: $*"; FAIL=1; }

TOKEN=${TOKEN_FILE:-}
BIN_DIR=${TOOLS_BIN_DIR:-target/examples/bin}
DURATION=2
while [ $# -gt 0 ]; do
    case "$1" in
        --token) TOKEN=$2; shift 2 ;;
        --bin-dir) BIN_DIR=$2; shift 2 ;;
        --duration) DURATION=$2; shift 2 ;;
        *) echo "usage: $0 [--token FILE] [--bin-dir DIR] [--duration SEC]" >&2; exit 2 ;;
    esac
done

STATS="$BIN_DIR/mediaservo-framebus-stats"
TOP="$BIN_DIR/mediaservo-framebus-top"
if [ ! -x "$STATS" ] || [ ! -x "$TOP" ]; then
    # self-sufficient gate: build the two targets (no viewer, no X11 needed)
    bash ./mediaservo.sh build example framebus_stats framebus_top >&2 || true
fi
[ -x "$STATS" ] || { echo "FAIL: $STATS missing (build example framebus_stats)" >&2; exit 2; }
[ -x "$TOP" ] || { echo "FAIL: $TOP missing (build example framebus_top)" >&2; exit 2; }

TMP=$(mktemp -d "${TMPDIR:-/tmp}/framebus-tools.XXXXXX")
PUB_PID=
cleanup() {
    [ -n "$PUB_PID" ] && kill "$PUB_PID" 2>/dev/null || true
    rm -rf "$TMP"
}
trap cleanup EXIT

[ -x "$ROOT/target/debug/framebus_pub_loop" ] || cargo build -q -p mediaservo-link --bin framebus_pub_loop || exit 1
if [ -z "$TOKEN" ]; then
    cargo build -q -p mediaservo-host --bin mediaservo-host || exit 1
    "$ROOT/target/debug/mediaservo-host" init "$TMP/instance" >/dev/null 2>&1 || exit 1
    "$ROOT/target/debug/mediaservo-host" token issue --for-ros "$TMP/instance" >/dev/null 2>&1 || exit 1
    TOKEN="$TMP/instance/etc/link/ros-vision.token"
fi

case "$(uname -s)" in
    Darwin) RUNTIME_PATH_VAR=DYLD_LIBRARY_PATH ;;
    *) RUNTIME_PATH_VAR=LD_LIBRARY_PATH ;;
esac

start_publisher() {
    rm -rf /tmp/iceoryx2 /dev/shm/iox2_* 2>/dev/null || true
    "$ROOT/target/debug/framebus_pub_loop" video/raw/sdk 3110400 30 1 >"$TMP/pub.log" 2>&1 &
    PUB_PID=$!
    sleep 1
}

NOTE "non-TTY line output (stats + top)"
start_publisher
env "$RUNTIME_PATH_VAR=$ROOT/target/debug" "$STATS" --token "$TOKEN" --duration "$DURATION" \
    --interval-ms 500 >"$TMP/stats.out" 2>"$TMP/stats.err"
rc=$?
[ "$rc" = 0 ] || FAIL_MSG "stats exited $rc ($(tail -1 "$TMP/stats.err"))"
grep -q '^\[stats\] topic=video/raw/sdk wire=1 .*fps=[0-9]' "$TMP/stats.out" ||
    FAIL_MSG "stats printed no wire=1 [stats] line"
grep -q 'video/raw/v1/' "$TMP/stats.out" && FAIL_MSG "stats output contains legacy v1 alias" || true
env "$RUNTIME_PATH_VAR=$ROOT/target/debug" "$TOP" --token "$TOKEN" --duration "$DURATION" \
    >"$TMP/top.out" 2>"$TMP/top.err"
rc=$?
[ "$rc" = 0 ] || FAIL_MSG "top exited $rc ($(tail -1 "$TMP/top.err"))"
grep -q '^\[stats\] topic=video/raw/sdk wire=1 ' "$TMP/top.out" ||
    FAIL_MSG "top (piped) did not degrade to the stats line format"
grep -q '^\[topic\] video/raw/sdk wire=1\.1 schema=video.msf1.packed' "$TMP/top.out" ||
    FAIL_MSG "top discovery did not print canonical wire/schema metadata"
grep -q '^\[bus\] wire=1' "$TMP/top.out" || FAIL_MSG "top (piped) printed no [bus] wire line"

NOTE "no-arg discovery (U1 parity with the viewer)"
# cwd = the instance root: discovery must find etc/link/<token> without any flags,
# report which file it picked, and never fall back to the usage text.
STATS_ABS=$(cd "$(dirname "$STATS")" && pwd)/$(basename "$STATS")
TOP_ABS=$(cd "$(dirname "$TOP")" && pwd)/$(basename "$TOP")
INST_ROOT=$(cd "$(dirname "$TOKEN")/../.." 2>/dev/null && pwd || true)
if [ -d "${INST_ROOT:-/nonexistent}/etc/link" ]; then
    for tool in "$STATS_ABS" "$TOP_ABS"; do
        out=$(cd "$INST_ROOT" && env "$RUNTIME_PATH_VAR=$ROOT/target/debug" \
            timeout 30 "$tool" --duration 1 2>"$TMP/narg.err" || true)
        name=$(basename "$tool")
        echo "$out" | grep -q '^\[stats\] topic=' || FAIL_MSG "$name (no args): no '[stats]' line"
        grep -q '^using .*\.\(token\|json\)$' "$TMP/narg.err" ||
            FAIL_MSG "$name (no args): did not report the discovered credential"
        grep -q 'usage:' "$TMP/narg.err" && FAIL_MSG "$name (no args): fell back to usage (discovery failed)"
    done
    [ "$FAIL" = 0 ] && echo "OK: both tools discover the credential with no arguments"
else
    echo "SKIP: token is not under <instance>/etc/link — the no-arg discovery leg needs that layout"
fi

NOTE "TUI on a pty (alt screen + 'q')"
if command -v script >/dev/null 2>&1; then
    printf 'q' | timeout 20 script -qec "$TOP --token $TOKEN" /dev/null >"$TMP/tui.out" 2>&1
    rc=$?
    [ "$rc" = 0 ] || FAIL_MSG "TUI exited $rc under a pty"
    if grep -q $'\x1b\[?1049h' "$TMP/tui.out"; then
        echo "OK: TUI entered the alternate screen and quit on 'q'"
    else
        FAIL_MSG "TUI emitted no alternate-screen escape (did it fall back to line mode?)"
    fi
else
    echo "SKIP: 'script' not installed — TUI pty leg not exercised"
fi

if [ "$FAIL" = 0 ]; then
    echo "OK: e2e-framebus-tools passed (T0 line output + T1 line/TUI, no X11)"
    exit 0
fi
echo "e2e-framebus-tools: FAIL"
exit 1