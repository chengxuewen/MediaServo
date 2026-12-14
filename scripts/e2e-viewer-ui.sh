#!/usr/bin/env bash
# e2e-viewer-ui — layout conformance for the FrameBus viewer (2026-12-01 report #2).
#
# Automates what used to be "open the window and look": build (if needed) -> run the viewer
# headless (dummy driver) against a video publisher + a telemetry publisher -> assert the
# machine-readable UI state line and *analyze the rendered PPM bands*.
#
# Asserts:
#   A) one video topic + one telemetry topic checked => wall=1 msgs=1 errors=0, and the
#      message table band under the right pane actually contains text pixels.
#   B) a token that cannot read the telemetry topic => errors=1, and the error band is
#      rendered (the failure must never hide behind a 0-height child).
#
# Prereqs: the viewer (built here if missing), target/debug/framebus_pub_loop,
# target/debug/mediaservo-host. No X11: SDL_VIDEODRIVER=dummy is enough.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
ROOT=$PWD
FAIL=0
NOTE() { printf '\n== %s ==\n' "$*"; }
FAIL_MSG() { echo "FAIL: $*"; FAIL=1; }

VIEWER="$ROOT/target/examples/bin/mediaservo-framebus-viewer"
if [ ! -x "$VIEWER" ]; then
    bash ./mediaservo.sh build example framebus_viewer >&2 || true
fi
[ -x "$VIEWER" ] || { echo "FAIL: $VIEWER missing" >&2; exit 2; }

TMP=$(mktemp -d "${TMPDIR:-/tmp}/viewer-ui.XXXXXX")
PIDS=()
cleanup() {
    for p in "${PIDS[@]:-}"; do [ -n "$p" ] && kill "$p" 2>/dev/null || true; done
    rm -rf "$TMP"
}
trap cleanup EXIT

command -v cargo >/dev/null 2>&1 || export PATH="$ROOT/.pixi/envs/default/bin:$PATH"
[ -x "$ROOT/target/debug/framebus_pub_loop" ] || cargo build -q -p mediaservo-link --bin framebus_pub_loop || exit 1
[ -x "$ROOT/target/debug/mediaservo-host" ] || cargo build -q -p mediaservo-host --bin mediaservo-host || exit 1

"$ROOT/target/debug/mediaservo-host" init "$TMP/i" >/dev/null 2>&1 || exit 1
"$ROOT/target/debug/mediaservo-host" token issue --all "$TMP/i" >/dev/null 2>&1 || exit 1
[ -f "$TMP/i/etc/link/agent.token" ] || { echo "FAIL: token issue --all produced no agent.token" >&2; exit 1; }

analyze() { # analyze <ppm> <y0> <y1> <x0> <min-bright>
    python3 - "$@" <<'PY'
import sys
path, y0, y1, x0, want = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5])
d = open(path, 'rb').read()
head = d.split(b'\n', 3)
w, h = map(int, head[1].split())
px = head[3]
bright = 0
for y in range(y0, min(y1, h)):
    row = px[y * w * 3:(y + 1) * w * 3]
    for x in range(x0, w):
        i = x * 3
        if row[i] + row[i + 1] + row[i + 2] > 300:   # text pixels; the shell background is ~30
            bright += 1
print(bright)
sys.exit(0 if bright >= want else 1)
PY
}

run_viewer() { # run_viewer <token> <ppm> <duration> [--topic ...]
    local token=$1 shot=$2 dur=$3; shift 3
    env SDL_VIDEODRIVER=dummy "LD_LIBRARY_PATH=$ROOT/target/debug" MSRTC_RUN_SECS="$dur" \
        timeout $((dur + 30)) "$VIEWER" --token "$token" --screenshot-out "$shot" \
        --duration "$dur" "$@" >"$TMP/out.log" 2>"$TMP/err.log"
}

start_pubs() {
    "$ROOT/target/debug/framebus_pub_loop" video/raw/v1/ui 1024 30 1 >"$TMP/pub_video.log" 2>&1 &
    PIDS+=($!)
    "$ROOT/target/debug/framebus_pub_loop" telemetry/stream/ui 200 5 0 json >"$TMP/pub_json.log" 2>&1 &
    PIDS+=($!)
    sleep 1
}

NOTE "A: video tile + telemetry table"
start_pubs
run_viewer "$TMP/i/etc/link/agent.token" "$TMP/a.ppm" 3 --topic video/raw/v1/ui --topic telemetry/stream/ui
ui=$(grep -o '\[ui\] wall=[0-9]* msgs=[0-9]* errors=[0-9]*' "$TMP/err.log" | tail -1)
echo "  $ui"
[ "$ui" = "[ui] wall=1 msgs=1 errors=0" ] || FAIL_MSG "A: expected wall=1 msgs=1 errors=0, got '${ui:-none}'"
grep -q '^\[screenshot\]' "$TMP/err.log" || FAIL_MSG "A: no screenshot line (capture never ran)"
if [ -s "$TMP/a.ppm" ]; then
    analyze "$TMP/a.ppm" 555 715 360 300 || FAIL_MSG "A: message table band has no text pixels (table not visible)"
else
    FAIL_MSG "A: no PPM produced"
fi

NOTE "B: denied topic keeps its error band visible"
run_viewer "$TMP/i/etc/link/cam0.token" "$TMP/b.ppm" 3 --topic telemetry/stream/ui
ui=$(grep -o '\[ui\] wall=[0-9]* msgs=[0-9]* errors=[0-9]*' "$TMP/err.log" | tail -1)
echo "  $ui"
[ "$ui" = "[ui] wall=0 msgs=0 errors=1" ] || FAIL_MSG "B: expected wall=0 msgs=0 errors=1, got '${ui:-none}'"
if [ -s "$TMP/b.ppm" ]; then
    analyze "$TMP/b.ppm" 555 715 360 80 || FAIL_MSG "B: error band rendered nothing (failure is invisible)"
else
    FAIL_MSG "B: no PPM produced"
fi

if [ "$FAIL" = 0 ]; then
    echo "OK: e2e-viewer-ui passed (wall/table/error bands rendered and counted)"
    exit 0
fi
echo "e2e-viewer-ui: FAIL"
exit 1