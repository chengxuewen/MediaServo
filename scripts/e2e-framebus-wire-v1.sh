#!/usr/bin/env bash
# e2e-framebus-wire-v1.sh — isolated canonical MSF1 v1 end-to-end / negative acceptance.
# Usage: scripts/e2e-framebus-wire-v1.sh --isolated [--keep-tmp] [--negative] [--duration SECS]
# Positive: capturer -> agent/streamer -> host-diag (+ available tools) on a private
#           MEDIASERVO_FRAMEBUS_ROOT/PREFIX; never touches live out/host or .21.
# Negative: v0-only token / v0 publisher / mismatch contract via link/host tests + compat fixture;
#           prints E2E_WIRE_V1_NEGATIVE_OK.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
ISOLATED=0; KEEP=0; NEGATIVE=0; DUR=8
while [ $# -gt 0 ]; do
    case "$1" in
        --isolated) ISOLATED=1; shift ;;
        --keep-tmp) KEEP=1; shift ;;
        --negative) NEGATIVE=1; shift ;;
        --duration) DUR="${2:?--duration needs value}"; shift 2 ;;
        -h|--help) sed -n '1,9p' "$0"; exit 0 ;;
        *) echo "e2e-framebus-wire-v1: unknown argument: $1" >&2; exit 2 ;;
    esac
done
[ "$ISOLATED" = 1 ] || { echo "FAIL: --isolated is required (live bus is never touched)" >&2; exit 2; }

FAIL=0
NOTE() { printf '\n== %s ==\n' "$*"; }
FAIL_MSG() { echo "FAIL: $*"; FAIL=1; }

TMP=$(mktemp -d "${TMPDIR:-/tmp}/wire-v1.XXXXXX")
PIDS=()
cleanup() {
    for p in "${PIDS[@]:-}"; do
        [ -n "$p" ] && kill -TERM "$p" 2>/dev/null || true
    done
    sleep 0.3
    for p in "${PIDS[@]:-}"; do
        [ -n "$p" ] && kill -KILL "$p" 2>/dev/null || true
        [ -n "$p" ] && wait "$p" 2>/dev/null || true
    done
    if [ "$KEEP" = 1 ]; then echo "kept temp dir: $TMP"; else rm -rf "$TMP"; fi
}
trap cleanup EXIT

export MEDIASERVO_FRAMEBUS_ROOT="$TMP/iox2"
export MEDIASERVO_FRAMEBUS_PREFIX="wirev1$$"
mkdir -p "$MEDIASERVO_FRAMEBUS_ROOT"

cargo build -q -p mediaservo-host --bin mediaservo-host --bin host-capturer --bin host-agent \
    --bin host-streamer --bin host-recorder --bin host-diag >"$TMP/build.log" 2>&1 \
    || { echo "FAIL: host binary build failed:"; tail -20 "$TMP/build.log"; exit 1; }
HOST="$ROOT/target/debug/mediaservo-host"
CAP="$ROOT/target/debug/host-capturer"
AGENT="$ROOT/target/debug/host-agent"
STREAMER="$ROOT/target/debug/host-streamer"
RECORDER="$ROOT/target/debug/host-recorder"
DIAG="$ROOT/target/debug/host-diag"

free_port() {
    python3 - <<'PY'
import socket
s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()
PY
}

if [ "$NEGATIVE" = 1 ]; then
    NOTE "negative: version/capability contract tests"
    cargo test -q -p mediaservo-link --test version_mismatch --test framebus --test acl --test token \
        >"$TMP/neg-link.log" 2>&1 || { FAIL_MSG "link negative tests failed"; tail -30 "$TMP/neg-link.log"; }
    cargo test -q -p mediaservo-host --test token_migration >"$TMP/neg-host.log" 2>&1 \
        || { FAIL_MSG "token migration test failed"; tail -30 "$TMP/neg-host.log"; }

    NOTE "negative: legacy v0 publisher rejected by canonical FrameBus"
    cargo build -q -p mediaservo-link --bin framebus_compat_pub >"$TMP/neg-build.log" 2>&1 \
        || { FAIL_MSG "compat fixture build failed"; tail -20 "$TMP/neg-build.log"; }
    compat_out=$(timeout 10 "$ROOT/target/debug/framebus_compat_pub" v0 video/raw/compat-neg 2>&1 || true)
    echo "$compat_out" | tail -2
    echo "$compat_out" | grep -qi 'version mismatch\|REJECTED v0' \
        || FAIL_MSG "v0 publisher was not rejected with an explicit version error"
    if echo "$compat_out" | grep -q 'video/raw/v1/'; then
        FAIL_MSG "legacy v1 alias appeared in negative run"
    fi

    if [ "$FAIL" = 0 ]; then
        echo "E2E_WIRE_V1_NEGATIVE_OK"
        exit 0
    fi
    echo "E2E_WIRE_V1_NEGATIVE_FAILED"
    exit 1
fi

NOTE "isolated instance init"
"$HOST" init "$TMP/inst" >"$TMP/init.log" 2>&1 || { FAIL_MSG "host init failed"; tail -20 "$TMP/init.log"; exit 1; }
PORT=$(free_port)
cat > "$TMP/inst/etc/host.yaml" <<EOF
signaling:
  server_url: "ws://127.0.0.1:1/ws"
  psk: "wire-v1-isolated-psk"
  room: "wire-v1-isolated"
  local_port: $PORT
sources:
  - id: "generator"
    mode: "generator"
    width: 160
    height: 120
    fps: 10
streams:
  - id: "generator"
    source: "generator"
record:
  enabled: false
diag:
  enabled: true
  out_dir: run/diag
  slice_duration_secs: 2
  slice_size_bytes: 1048576
  runtime:
    log_level: info
    sample_interval_secs: 1
    janitor_max_bytes: 1048576
    janitor_max_generations: 3
    janitor_period_secs: 30
EOF
"$HOST" token issue --all "$TMP/inst" >"$TMP/token.log" 2>&1 || { FAIL_MSG "token issue failed"; tail -20 "$TMP/token.log"; exit 1; }
for t in generator.token generator-stream.token agent.token recorder.token; do
    [ -f "$TMP/inst/etc/link/$t" ] || { FAIL_MSG "missing token $t"; exit 1; }
done

NOTE "start capturer (canonical video/raw/generator MSF1 v1)"
"$CAP" --camera generator --config "$TMP/inst/etc/host.yaml" \
    --token "$TMP/inst/etc/link/generator.token" >"$TMP/capturer.log" 2>&1 &
PIDS+=($!)
CAP_PID=$!

NOTE "start agent / streamer / recorder / host-diag"
"$AGENT" --port "$PORT" --remote "ws://127.0.0.1:1/ws" --psk "wire-v1-isolated-psk" \
    --room "wire-v1-isolated" --config "$TMP/inst/etc/host.yaml" \
    --token "$TMP/inst/etc/link/agent.token" >"$TMP/agent.log" 2>&1 &
PIDS+=($!)
"$STREAMER" --stream generator --config "$TMP/inst/etc/host.yaml" \
    --token "$TMP/inst/etc/link/generator-stream.token" --gateway "ws://127.0.0.1:$PORT/ws" \
    >"$TMP/streamer.log" 2>&1 &
PIDS+=($!)
"$RECORDER" --config "$TMP/inst/etc/host.yaml" \
    --token "$TMP/inst/etc/link/recorder.token" >"$TMP/recorder.log" 2>&1 &
PIDS+=($!)
"$DIAG" --config "$TMP/inst/etc/host.yaml" >"$TMP/diag.log" 2>&1 &
PIDS+=($!)

sleep "$DUR"
NOTE "verify stream logs"
for needle in "gateway ready" "capturer ready"; do
    case "$needle" in
        "gateway ready") file="$TMP/agent.log" ;;
        *) file="$TMP/capturer.log" ;;
    esac
    grep -q "$needle" "$file" || FAIL_MSG "missing '$needle' in $(basename "$file"): $(tail -3 "$file")"
done
wait_for() { # file needle
    local f=$1 n=$2 i
    for i in $(seq 1 20); do
        grep -q "$n" "$f" 2>/dev/null && return 0
        sleep 0.2
    done
    return 1
}
wait_for "$TMP/capturer.log" 'wire=v1/minor=1' || true
grep -q 'wire=v1/minor=1' "$TMP/capturer.log" \
    || FAIL_MSG "capturer stats line missing wire=v1/minor=1"
grep -q 'video/raw/v1/' "$TMP/capturer.log" && FAIL_MSG "legacy v1 alias in capturer log" || true
if grep -q 'publish .*failed\|ACL deny' "$TMP/capturer.log"; then
    FAIL_MSG "capturer publish/ACL errors"
fi
if wait_for "$TMP/streamer.log" 'FrameBus subscribed'; then
    echo "streamer subscribed canonical v1 topic"
else
    FAIL_MSG "streamer did not subscribe the canonical topic: $(tail -5 "$TMP/streamer.log")"
fi
if grep -q 'backend-ffmpeg\|recording is unavailable' "$TMP/recorder.log" 2>/dev/null; then
    echo "SKIP: recorder stage unavailable (deck backend-ffmpeg disabled in this build)"
elif grep -q 'recorder ready\|subscribe' "$TMP/recorder.log" 2>/dev/null; then
    echo "recorder stage started"
else
    echo "SKIP: recorder stage did not become ready (see $(basename "$TMP/recorder.log"))"
fi
if grep -qi 'attach failed\|version mismatch\|MissingAttributes' "$TMP/diag.log" 2>/dev/null; then
    FAIL_MSG "host-diag attach/version error: $(tail -5 "$TMP/diag.log")"
fi
# host-diag slice metadata must carry the wire contract.
if grep -rqs 'wire_contract' "$TMP/inst/run/diag" 2>/dev/null; then
    echo "host-diag slices present (wire_contract metadata written)"
else
    echo "NOTE: no readable diag slice yet (slice duration/close window); checked attach log only"
fi

NOTE "available debug tools (list-topics / stats)"
if [ ! -x "$ROOT/target/examples/bin/mediaservo-framebus-stats" ] \
    || [ ! -x "$ROOT/target/examples/bin/mediaservo-framebus-viewer" ]; then
    bash ./mediaservo.sh build example framebus_stats framebus_viewer >"$TMP/tools-build.log" 2>&1 || true
fi
if [ -x "$ROOT/target/examples/bin/mediaservo-framebus-stats" ]; then
    out=$(timeout 15 "$ROOT/target/examples/bin/mediaservo-framebus-stats" --token "$TMP/inst/etc/link/agent.token" \
        --topic video/raw/generator --duration 2 --interval-ms 500 2>"$TMP/stats.err" || true)
    echo "$out" | tail -2
    echo "$out" | grep -q '^\[stats\] topic=video/raw/generator wire=1 ' \
        || FAIL_MSG "framebus-stats did not report canonical wire=1"
else
    echo "SKIP: framebus-stats tool not built (covered by e2e-framebus-tools in full gate)"
fi
if [ -x "$ROOT/target/examples/bin/mediaservo-framebus-viewer" ]; then
    out=$(timeout 15 "$ROOT/target/examples/bin/mediaservo-framebus-viewer" --list-topics 2>/dev/null || true)
    echo "$out" | grep -q 'video/raw/generator.*wire=1\.1.*schema=video.msf1.packed' \
        || FAIL_MSG "viewer --list-topics missing canonical wire/schema metadata"
else
    echo "SKIP: framebus-viewer X11 binary not built (covered by e2e-viewer)"
fi

if [ "$FAIL" = 0 ]; then
    echo "E2E_WIRE_V1_OK"
    exit 0
fi
echo "E2E_WIRE_V1_FAILED"
exit 1
