#!/usr/bin/env bash
# bench-video-copy.sh — isolated 1080p30 video-copy acceptance bench / log parser.
#
# Modes:
#   --mode synthetic  run host-capturer generator 1080p30 on a private iceoryx2
#                     bus, parse one `capture stats:` window, assert thresholds
#   --mode log --log FILE
#                     parse an existing host-capturer log (T0/device evidence);
#                     threshold assertions only when --assert is also given
#
# Flags:
#   --profile debug|release   build/parse profile (default debug)
#   --wire v1|dual            wire.legacy_v0=false|true (default v1)
#   --secs N                  synthetic run seconds (default 11 -> two 5s windows)
#   --soak N                  alias for --secs N
#   --out FILE                write a 2-line TSV (header + row) to FILE
#   --no-build                reuse existing cargo binaries
#   --assert / --no-assert    force/skip threshold assertions (log mode default off;
#                             synthetic default on; CI may pass --no-assert to record TSV)
#
# Thresholds are frozen from docs/plans/video-copy-optimization/PLAN.md §1.5.4:
#   Release v1-only: frames >= 145/5s, drops == 0, publish_ms <= 2ms, writes/frame == 1
#   Debug   v1-only: frames >= 140/5s, drops == 0, publish_ms <= 5ms, writes/frame == 1
#   dual: writes/frame == 2 (v0+v1)
# This script NEVER deletes /tmp/iceoryx2 or /dev/shm/iox2_*; cleanup only removes
# its own mktemp dir.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"

MODE=synthetic
PROFILE=debug
WIRE=v1
SECS=11
LOG=""
OUT=""
DO_BUILD=1
ASSERT=0
ASSERT_FLAG=0
NO_ASSERT=0

while [ $# -gt 0 ]; do
    case "$1" in
        --mode) MODE="${2:?--mode needs synthetic|log}"; shift 2 ;;
        --profile) PROFILE="${2:?--profile needs debug|release}"; shift 2 ;;
        --wire) WIRE="${2:?--wire needs v1|dual}"; shift 2 ;;
        --secs) SECS="${2:?--secs needs a value}"; shift 2 ;;
        --soak) SECS="${2:?--soak needs a value}"; shift 2 ;;
        --log) LOG="${2:?--log needs a file}"; shift 2 ;;
        --out) OUT="${2:?--out needs a file}"; shift 2 ;;
        --no-build) DO_BUILD=0; shift ;;
        --assert) ASSERT=1; ASSERT_FLAG=1; shift ;;
        --no-assert) NO_ASSERT=1; shift ;;
        -h|--help) sed -n '1,24p' "$0"; exit 0 ;;
        *) echo "bench-video-copy: unknown argument: $1" >&2; exit 2 ;;
    esac
done

case "$PROFILE" in debug|release) ;; *) echo "bad --profile '$PROFILE' (debug|release)" >&2; exit 2 ;; esac
case "$WIRE" in v1|dual) ;; *) echo "bad --wire '$WIRE' (v1|dual)" >&2; exit 2 ;; esac
case "$MODE" in synthetic|log) ;; *) echo "bad --mode '$MODE' (synthetic|log)" >&2; exit 2 ;; esac
if [ "$MODE" = log ] && [ -z "$LOG" ]; then
    echo "bench-video-copy: --mode log requires --log FILE" >&2; exit 2
fi
if [ "$MODE" = synthetic ] && [ "$NO_ASSERT" = 0 ]; then ASSERT=1; fi
if [ "$MODE" = log ] && [ "$ASSERT_FLAG" = 1 ]; then ASSERT=1; fi

TMP=""
CAP_PID=""
cleanup() {
    if [ -n "$CAP_PID" ]; then
        kill -TERM "$CAP_PID" 2>/dev/null || true
        wait "$CAP_PID" 2>/dev/null || true
    fi
    if [ -n "$TMP" ]; then rm -rf "$TMP"; fi
}
trap cleanup EXIT

if [ "$MODE" = synthetic ]; then
    if [ "$DO_BUILD" = 1 ]; then
        CFLAGS=(-p mediaservo-host --bin mediaservo-host --bin host-capturer)
        if [ "$PROFILE" = release ]; then CFLAGS+=(--release); fi
        cargo build "${CFLAGS[@]}" >&2
    fi
    PROFILE_DIR="$PROFILE"
    HOST_BIN="$ROOT/target/$PROFILE_DIR/mediaservo-host"
    CAP_BIN="$ROOT/target/$PROFILE_DIR/host-capturer"
    [ -x "$HOST_BIN" ] || { echo "missing $HOST_BIN (build $PROFILE first)" >&2; exit 1; }
    [ -x "$CAP_BIN" ] || { echo "missing $CAP_BIN (build $PROFILE first)" >&2; exit 1; }

    TMP=$(mktemp -d "${TMPDIR:-/tmp}/bench-video-copy.XXXXXX")
    BUS_ROOT="$TMP/iox2"
    BUS_PREFIX="bench$(printf '%s' "$$" | tail -c 16)"
    mkdir -p "$BUS_ROOT" "$TMP/inst"
    LEGACY=$([ "$WIRE" = dual ] && echo true || echo false)
    cat > "$TMP/host.yaml" <<EOF
sources:
  - id: "generator"
    mode: "generator"
    width: 1920
    height: 1080
    fps: 30
wire:
  legacy_v0: $LEGACY
EOF
    MEDIASERVO_BRAND=msrtc "$HOST_BIN" init "$TMP/inst" >"$TMP/init.log" 2>&1 \
        || { echo "host init failed:"; tail -20 "$TMP/init.log"; exit 1; }
    MEDIASERVO_BRAND=msrtc "$HOST_BIN" token issue --all "$TMP/inst" >"$TMP/token.log" 2>&1 \
        || { echo "token issue failed:"; tail -20 "$TMP/token.log"; exit 1; }
    TOKEN="$TMP/inst/etc/link/generator.token"
    [ -f "$TOKEN" ] || { echo "missing generated token $TOKEN" >&2; exit 1; }

    LOG="$TMP/capturer.log"
    MEDIASERVO_FRAMEBUS_ROOT="$BUS_ROOT" MEDIASERVO_FRAMEBUS_PREFIX="$BUS_PREFIX" \
        "$CAP_BIN" --camera generator --config "$TMP/host.yaml" --token "$TOKEN" \
        >"$LOG" 2>&1 &
    CAP_PID=$!
    sleep "$SECS"
    kill -TERM "$CAP_PID" 2>/dev/null || true
    wait "$CAP_PID" || true
    CAP_PID=""
fi

[ -f "$LOG" ] || { echo "bench-video-copy: log not found: $LOG" >&2; exit 1; }

ROW=$(python3 - "$LOG" "$PROFILE" "$MODE" "$WIRE" "$ASSERT" <<'PY'
import json, re, sys
log_path, profile, mode, wire, do_assert = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5] == "1"
lines = []
for raw in open(log_path, encoding="utf-8", errors="replace"):
    try:
        v = json.loads(raw)
    except Exception:
        continue
    msg = (v.get("fields") or {}).get("message")
    if isinstance(msg, str) and msg.startswith("capture stats: "):
        lines.append(msg)
if not lines:
    sys.exit(f"FAIL: no `capture stats:` line in {log_path}")
msg = lines[-1]

def field(name):
    m = re.search(rf"(?:^|\s){re.escape(name)}=([^\s]+)", msg)
    if not m:
        sys.exit(f"FAIL: capture stats missing {name}=: {msg}")
    return m.group(1)

frames = int(field("frames"))
passes = int(field("publish_write_passes"))
passes_per_frame = passes / frames if frames else 0.0
publish_ms = float(field("publish_ms"))
convert_ms = float(field("convert_ms"))
capture_wait_ms = float(field("capture_wait_ms"))
drops = int(field("drops"))
reconnects = int(field("reconnects"))
cpu_pct = float(field("cpu_pct"))
wire_flag = field("wire").split("legacy_v0:")[-1].split(",")[0]

if do_assert:
    if mode == "synthetic":
        min_frames = 145 if profile == "release" else 140
        max_publish = 2.0 if profile == "release" else 5.0
    else:
        min_frames = 150 if profile == "release" else 140
        max_publish = 2.0 if profile == "release" else 5.0
    expected_wire = "false" if wire == "v1" else "true"
    expected_passes = 1 if wire == "v1" else 2
    problems = []
    if frames < min_frames:
        problems.append(f"frames={frames} < {min_frames}")
    if drops != 0:
        problems.append(f"drops={drops} != 0")
    if publish_ms > max_publish:
        problems.append(f"publish_ms={publish_ms} > {max_publish}")
    if wire_flag != expected_wire:
        problems.append(f"wire legacy_v0:{wire_flag} != {expected_wire}")
    if passes != frames * expected_passes:
        problems.append(
            f"publish_write_passes={passes} != frames*{expected_passes}={frames * expected_passes}"
        )
    if problems:
        sys.exit("FAIL: " + "; ".join(problems) + f" (log={log_path})")

print("\t".join([
    profile, mode, wire, str(frames), str(passes), f"{passes_per_frame:.2f}",
    f"{publish_ms:.3f}", f"{convert_ms:.3f}", f"{capture_wait_ms:.3f}",
    str(drops), str(reconnects), f"{cpu_pct:.1f}",
]))
PY
)

HEADER=$'profile\tmode\twire\tframes\tpublish_write_passes\twrite_passes_per_frame\tpublish_ms\tconvert_ms\tcapture_wait_ms\tdrops\treconnects\tcpu_pct'
if [ -n "$OUT" ]; then
    mkdir -p "$(dirname "$OUT")"
    printf '%s\n%s\n' "$HEADER" "$ROW" > "$OUT"
fi
printf '%s\n' "$ROW"
