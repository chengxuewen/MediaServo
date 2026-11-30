#!/usr/bin/env bash
# e2e-sdk-examples — B1 acceptance for the standalone console examples.
#
# Compiles examples/sdk/c/framebus_stats.c and examples/sdk/cxx/framebus_stats.cpp against the
# staged SDK tree, runs each against a live publisher, and asserts the stats line contract for
# both wire majors:
#   [stats] topic=... wire=<0|1> fmt=I420 WxH fps=<n> latency_avg_ms=<n> frames=... gaps=... bad=... planes=<n>
#
# Prereqs: out/bindings staged (./mediaservo.sh build bindings) and a C/C++ toolchain.
# Usage: scripts/e2e-sdk-examples.sh [--sdk DIR] [--token FILE]
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
FAIL=0
NOTE() { printf '\n== %s ==\n' "$*"; }
FAIL_MSG() { echo "FAIL: $*"; FAIL=1; }

SDK=${SDK_DIR:-$ROOT/out/bindings}
TOKEN=${TOKEN_FILE:-}
while [ $# -gt 0 ]; do
    case "$1" in
        --sdk) SDK=$2; shift 2 ;;
        --token) TOKEN=$2; shift 2 ;;
        *) echo "usage: $0 [--sdk DIR] [--token FILE]" >&2; exit 2 ;;
    esac
done

[ -d "$SDK/include/mediaservo" ] || { echo "FAIL: $SDK/include/mediaservo missing — run ./mediaservo.sh build bindings" >&2; exit 2; }
LIBDIR="$SDK/lib"
[ -d "$LIBDIR" ] || { echo "FAIL: $LIBDIR missing" >&2; exit 2; }

TMP=$(mktemp -d "${TMPDIR:-/tmp}/sdk-examples.XXXXXX")
cleanup() {
    [ -n "${PUB_PID:-}" ] && kill "$PUB_PID" 2>/dev/null || true
    [ -n "${PUB_PID:-}" ] && wait "$PUB_PID" 2>/dev/null || true
    rm -rf "$TMP"
}
trap cleanup EXIT

NOTE "build toolchain + publisher + token"
command -v cc >/dev/null || { echo "FAIL: no cc" >&2; exit 2; }
command -v c++ >/dev/null || { echo "FAIL: no c++" >&2; exit 2; }
cargo build -q -p mediaservo-link --bin framebus_pub_loop || { echo "FAIL: publisher build" >&2; exit 1; }
PUB="$ROOT/target/debug/framebus_pub_loop"
[ -x "$PUB" ] || { echo "FAIL: $PUB missing" >&2; exit 1; }
if [ -z "$TOKEN" ]; then
    cargo build -q -p mediaservo-host --bin mediaservo-host || { echo "FAIL: host build" >&2; exit 1; }
    "$ROOT/target/debug/mediaservo-host" init "$TMP/instance" >/dev/null 2>&1 || { echo "FAIL: host init" >&2; exit 1; }
    "$ROOT/target/debug/mediaservo-host" token issue --for-ros "$TMP/instance" >/dev/null 2>&1 \
        || { echo "FAIL: token issue" >&2; exit 1; }
    TOKEN="$TMP/instance/etc/link/ros-vision.token"
fi
[ -f "$TOKEN" ] || { echo "FAIL: token $TOKEN missing" >&2; exit 1; }

NOTE "compile examples against $SDK"
cc -std=c11 -O2 -Wall -Wextra -Werror \
    -I "$SDK/include" -I "$ROOT/examples/sdk/common" \
    "$ROOT/examples/sdk/c/framebus_stats.c" \
    -L "$LIBDIR" -lmediaservo_link -o "$TMP/framebus_stats_c" \
    || FAIL_MSG "C example compile"
c++ -std=c++11 -O2 -Wall -Wextra -Werror \
    -I "$SDK/include" -I "$ROOT/examples/sdk/common" \
    "$ROOT/examples/sdk/cxx/framebus_stats.cpp" \
    -L "$LIBDIR" -lmediaservo_link -o "$TMP/framebus_stats_cxx" \
    || FAIL_MSG "C++ example compile"
if [ "$FAIL" = 1 ]; then echo "e2e-sdk-examples: FAIL (compile)"; exit 1; fi

case "$(uname -s)" in
    Darwin) RUNTIME_PATH_VAR=DYLD_LIBRARY_PATH ;;
    *) RUNTIME_PATH_VAR=LD_LIBRARY_PATH ;;
esac

run_case() { # <binary> <topic> <wire> <label>
    local bin=$1 topic=$2 wire=$3 label=$4 out
    rm -rf /tmp/iceoryx2 /dev/shm/iox2_* 2>/dev/null || true
    "$PUB" "$topic" 3110400 30 "$wire" >"$TMP/pub-$wire.log" 2>&1 &
    PUB_PID=$!
    sleep 1
    out=$(env "$RUNTIME_PATH_VAR=$LIBDIR" "$bin" --token "$TOKEN" --topic "$topic" \
        --duration 3 --interval-ms 1000 2>"$TMP/$label.err" || true)
    kill "$PUB_PID" 2>/dev/null || true
    wait "$PUB_PID" 2>/dev/null || true
    PUB_PID=
    echo "$out" | head -3
    echo "$out" | grep -qE "^\[stats\] topic=.* wire=$wire " || FAIL_MSG "$label: no stats line with wire=$wire (stderr: $(tail -1 "$TMP/$label.err" 2>/dev/null))"
    echo "$out" | grep -q 'fmt=I420' || FAIL_MSG "$label: fmt=I420 missing"
    echo "$out" | grep -q '1920x1080' || FAIL_MSG "$label: frame size missing"
    echo "$out" | grep -qE 'fps=[0-9]+\.[0-9]' || FAIL_MSG "$label: fps missing"
    echo "$out" | grep -qE 'latency_avg_ms=[0-9]+\.[0-9]' || FAIL_MSG "$label: latency_avg_ms missing"
    if [ "$wire" = 1 ]; then
        echo "$out" | grep -q 'planes=3' || FAIL_MSG "$label: v1 plane_count not parsed (planes=3 missing)"
    fi
}

NOTE "v0 frames (C and C++)"
run_case "$TMP/framebus_stats_c" "camera/sdk/raw" 0 "c-v0"
run_case "$TMP/framebus_stats_cxx" "camera/sdk/raw" 0 "cxx-v0"

NOTE "v1 frames + v1 topic dialect (C and C++)"
run_case "$TMP/framebus_stats_c" "camera/v1/sdk" 1 "c-v1"
run_case "$TMP/framebus_stats_cxx" "camera/v1/sdk" 1 "cxx-v1"

NOTE "real capturer frames (host-capturer -> FrameBus, same wire path)"
rm -rf /tmp/iceoryx2 /dev/shm/iox2_* 2>/dev/null || true
cargo test -q -p mediaservo-host --test capturer_framebus || FAIL_MSG "capturer_framebus (real capturer frames)"

if [ "$FAIL" = 0 ]; then
    echo "OK: e2e-sdk-examples passed (C/C++ x v0/v1: wire/fmt/fps/latency lines, v1 planes=3)"
else
    echo "e2e-sdk-examples: FAIL"
fi
exit "$FAIL"