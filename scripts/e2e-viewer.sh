#!/usr/bin/env bash
# e2e-viewer — acceptance for the FrameBus imgui viewer (B2).
#
# dummy:  SDL_VIDEODRIVER=dummy + MSRTC_RUN_SECS -> exit 0 + "[frame] topics=N frames=M fps=..."
# xvfb:   real X server, then a screenshot sanity check (PNG exists, plausible size, not a flat frame).
#         SKIPs loudly when Xvfb/ImageMagick are not installed.
#
# Prereqs: the viewer binary (cmake --build <examples build> --target mediaservo-framebus-viewer),
# target/debug/framebus_pub_loop, a token file.
# Usage: scripts/e2e-viewer.sh [--token FILE] [--viewer BIN] [--duration SEC]
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
FAIL=0
NOTE() { printf '\n== %s ==\n' "$*"; }
FAIL_MSG() { echo "FAIL: $*"; FAIL=1; }

TOKEN=${TOKEN_FILE:-}
VIEWER=${VIEWER_BIN:-}
DURATION=3
while [ $# -gt 0 ]; do
    case "$1" in
        --token) TOKEN=$2; shift 2 ;;
        --viewer) VIEWER=$2; shift 2 ;;
        --duration) DURATION=$2; shift 2 ;;
        *) echo "usage: $0 [--token FILE] [--viewer BIN] [--duration SEC]" >&2; exit 2 ;;
    esac
done

TMP=$(mktemp -d "${TMPDIR:-/tmp}/viewer-e2e.XXXXXX")
PUB_PID=
XVFB_PID=
cleanup() {
    [ -n "$PUB_PID" ] && kill "$PUB_PID" 2>/dev/null || true
    [ -n "$XVFB_PID" ] && kill "$XVFB_PID" 2>/dev/null || true
    rm -rf "$TMP"
}
trap cleanup EXIT

[ -n "$VIEWER" ] || VIEWER="$ROOT/target/examples/bin/mediaservo-framebus-viewer"
# J4 (2026-12-01): a missing viewer is a SKIP, not a red gate. CI's GUI job installs the
# X11 dev headers and asserts the artifact exists, so it can never silently skip.
[ -x "$VIEWER" ] || {
    echo "SKIP: viewer binary $VIEWER missing — no X11 dev headers on this box."
    echo "  Build one with: ./mediaservo.sh build example framebus_viewer  (needs the X11 dev group)"
    exit 0
}
# J1/F5: the artifact must prove it can open a window (runtime SDL driver list).
ver=$("$VIEWER" --version 2>/dev/null || true)
case "$ver" in
    *profile=desktop*x11=yes*) echo "viewer: $ver" ;;
    *) echo "FAIL: viewer --version lacks profile=desktop + x11=yes (got '${ver:-nothing}')" >&2; exit 1 ;;
esac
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

start_publishers() {
    rm -rf /tmp/iceoryx2 /dev/shm/iox2_* 2>/dev/null || true
    "$ROOT/target/debug/framebus_pub_loop" video/raw/sdk 3110400 30 0 >"$TMP/pub0.log" 2>&1 &
    PUB_PID=$!
    "$ROOT/target/debug/framebus_pub_loop" video/raw/v1/sdk 3110400 30 1 >"$TMP/pub1.log" 2>&1 &
    local v1_pid=$!
    sleep 1
    echo "$v1_pid" > "$TMP/v1.pid"
}

stop_publishers() {
    [ -n "$PUB_PID" ] && kill "$PUB_PID" 2>/dev/null || true
    [ -n "$PUB_PID" ] && wait "$PUB_PID" 2>/dev/null || true
    PUB_PID=
    if [ -f "$TMP/v1.pid" ]; then
        kill "$(cat "$TMP/v1.pid")" 2>/dev/null || true
        rm -f "$TMP/v1.pid"
    fi
}

start_v0_only() {
    rm -rf /tmp/iceoryx2 /dev/shm/iox2_* 2>/dev/null || true
    "$ROOT/target/debug/framebus_pub_loop" video/raw/sdk 3110400 30 0 >"$TMP/pub0.log" 2>&1 &
    PUB_PID=$!
    sleep 1
}

NOTE "dummy driver (headless)"
start_publishers
out=$(env SDL_VIDEODRIVER=dummy MSRTC_RUN_SECS="$DURATION" "$RUNTIME_PATH_VAR=$ROOT/target/debug" \
    timeout $((DURATION + 30)) "$VIEWER" --token "$TOKEN" \
    --topic video/raw/sdk --topic video/raw/v1/sdk --duration "$DURATION" 2>"$TMP/dummy.err" || true)
stop_publishers
echo "$out" | tail -4
echo "$out" | grep -q '^\[frame\] t=.*topics=2' || FAIL_MSG "dummy: no '[frame] ... topics=2' line"
frames=$(echo "$out" | sed -n 's/.* frames=\([0-9][0-9]*\).*/\1/p' | tail -1)
[ -n "$frames" ] && [ "$frames" -gt 0 ] || FAIL_MSG "dummy: no frames consumed (got '${frames:-none}')"

NOTE "deterministic screenshot (dummy renderer, pixel baseline)"
start_v0_only
env SDL_VIDEODRIVER=dummy MSRTC_RUN_SECS=3 "$RUNTIME_PATH_VAR=$ROOT/target/debug" \
    "$VIEWER" --token "$TOKEN" --topic video/raw/sdk \
    --screenshot-out "$TMP/shot.ppm" --duration 3 >"$TMP/shot.out" 2>"$TMP/shot.err" || true
stop_publishers
if [ ! -s "$TMP/shot.ppm" ]; then
    FAIL_MSG "screenshot: no PPM produced (stderr: $(tail -1 "$TMP/shot.err"))"
else
    dims=$(head -2 "$TMP/shot.ppm" | tail -1)
    [ "$dims" = "1280 720" ] || FAIL_MSG "screenshot: dimensions '$dims' != '1280 720'"
    actual=$(sha256sum "$TMP/shot.ppm" | cut -d' ' -f1)
    baseline="$ROOT/examples/sdk/cxx/framebus_viewer/tests/screenshot.sha256"
    if [ "${UPDATE_BASELINE:-0}" = 1 ]; then
        printf '%s\n' "$actual" > "$baseline"
        echo "baseline updated: $actual"
    elif [ -f "$baseline" ]; then
        want=$(head -1 "$baseline")
        [ "$actual" = "$want" ] || FAIL_MSG "screenshot hash $actual != baseline $want (UPDATE_BASELINE=1 to accept)"
        [ "$actual" = "$want" ] && echo "screenshot matches baseline ($actual)"
    else
        echo "NOTE: no baseline at $baseline — run with UPDATE_BASELINE=1 once on the pinned toolchain"
    fi
fi

NOTE "xvfb + screenshot"
if command -v Xvfb >/dev/null 2>&1 && command -v import >/dev/null 2>&1 && command -v identify >/dev/null 2>&1; then
    DISP=:99
    Xvfb "$DISP" -screen 0 1280x800x24 >"$TMP/xvfb.log" 2>&1 &
    XVFB_PID=$!
    sleep 1
    start_publishers
    ( env DISPLAY="$DISP" MSRTC_RUN_SECS=8 "$RUNTIME_PATH_VAR=$ROOT/target/debug" \
        "$VIEWER" --token "$TOKEN" --topic video/raw/sdk --topic video/raw/v1/sdk \
        --duration 8 >"$TMP/xvfb.out" 2>"$TMP/xvfb.err" ) &
    VIEW_PID=$!
    sleep 3
    import -display "$DISP" -window root "$TMP/shot.png" >/dev/null 2>&1 || true
    wait "$VIEW_PID" 2>/dev/null || true
    stop_publishers
    if [ ! -s "$TMP/shot.png" ]; then
        FAIL_MSG "xvfb: screenshot not captured"
    else
        dims=$(identify -format '%wx%h' "$TMP/shot.png" 2>/dev/null || echo '?')
        colors=$(identify -format '%k' "$TMP/shot.png" 2>/dev/null || echo 0)
        echo "screenshot: $dims, ${colors} colors"
        [ "$dims" = "1280x800" ] || FAIL_MSG "xvfb: screenshot size $dims != 1280x800"
        [ "${colors:-0}" -gt 16 ] || FAIL_MSG "xvfb: screenshot looks flat (${colors} colors)"
        grep -q '^\[frame\] t=.*topics=2' "$TMP/xvfb.out" || FAIL_MSG "xvfb: viewer did not consume both topics"
    fi
else
    echo "SKIP: Xvfb/ImageMagick not installed (dummy gate still ran); pixel baseline stays pending a display-capable CI image"
fi

if [ "$FAIL" = 0 ]; then
    echo "OK: e2e-viewer passed (dummy headless smoke)"
else
    echo "e2e-viewer: FAIL"
fi
exit "$FAIL"