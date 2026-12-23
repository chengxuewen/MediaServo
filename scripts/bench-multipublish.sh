#!/usr/bin/env bash
# bench-multipublish — single-write v1 throughput/no-gap gate (wire evolution T20).
# Replaces the old dual-publish cost comparison: every 1080p30 frame is published once
# to canonical `video/raw/generator` as MSF1 v1 (`publish_write_passes == frames`).
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
FAIL=0
NOTE() { printf '\n== %s ==\n' "$*"; }
FAIL_MSG() { echo "FAIL: $*"; FAIL=1; }

SECS=${MULTIPUBLISH_SECS:-8}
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

cat > "$TMP/inst/etc/host.yaml" <<EOF
sources:
  - id: "generator"
    mode: "generator"
    width: 1920
    height: 1080
    fps: 30
EOF

BUS_ROOT="$TMP/iox2"
BUS_PREFIX="mpbench$$"
mkdir -p "$BUS_ROOT"
env MEDIASERVO_FRAMEBUS_ROOT="$BUS_ROOT" MEDIASERVO_FRAMEBUS_PREFIX="$BUS_PREFIX" \
    "$ROOT/target/debug/host-capturer" --camera generator --config "$TMP/inst/etc/host.yaml" \
    --token "$TMP/inst/etc/link/generator.token" >"$TMP/cap.log" 2>&1 &
CAP_PID=$!
sleep 1.5
[ -d "/proc/$CAP_PID" ] || { FAIL_MSG "capturer exited"; tail -3 "$TMP/cap.log"; exit 1; }

NOTE "single-write v1 canonical (video/raw/generator)"
env LD_LIBRARY_PATH="$SDK/lib" MEDIASERVO_FRAMEBUS_ROOT="$BUS_ROOT" MEDIASERVO_FRAMEBUS_PREFIX="$BUS_PREFIX" \
    "$TMP/stats" --token "$TOKEN" --topic video/raw/generator --duration "$SECS" \
    >"$TMP/stats.log" 2>"$TMP/stats.err" || true
kill -TERM "$CAP_PID" 2>/dev/null || true
wait "$CAP_PID" 2>/dev/null || true
CAP_PID=
tail -3 "$TMP/stats.log" || true

if grep -q 'publish .*failed\|ACL deny' "$TMP/cap.log"; then
    FAIL_MSG "publish/ACL errors in capturer log"
fi
if ! grep -qE '^\[stats\] topic=video/raw/generator .*wire=1 ' "$TMP/stats.log"; then
    FAIL_MSG "stats printed no canonical wire=1 line"
fi
if grep -qE 'gaps=[1-9]|bad=[1-9]' "$TMP/stats.log"; then
    FAIL_MSG "gaps/bad > 0 on canonical topic"
fi
if grep -q 'video/raw/v1/' "$TMP/cap.log" "$TMP/stats.log"; then
    FAIL_MSG "legacy v1 alias appeared in runtime output"
fi
python3 - "$TMP/cap.log" <<'PY' || FAIL=1
import json, re, sys
lines = []
for raw in open(sys.argv[1], encoding="utf-8", errors="replace"):
    try: v = json.loads(raw)
    except Exception: continue
    msg = (v.get("fields") or {}).get("message")
    if isinstance(msg, str) and msg.startswith("capture stats: "): lines.append(msg)
if not lines:
    sys.exit("FAIL: no capture stats line")
msg = lines[-1]
def field(name):
    m = re.search(rf"(?:^|\s){re.escape(name)}=([^\s]+)", msg)
    if not m: sys.exit(f"FAIL: capture stats missing {name}=: {msg}")
    return m.group(1)
frames = int(field("frames"))
passes = int(field("publish_write_passes"))
if passes != frames:
    sys.exit(f"FAIL: publish_write_passes={passes} != frames={frames} (dual publish regression)")
if not field("wire").startswith("v1/minor=1"):
    sys.exit(f"FAIL: wire={field('wire')} is not v1/minor=1")
print(f"OK: frames={frames} publish_write_passes={passes} single-write v1")
PY

if [ "$FAIL" = 0 ]; then
    echo "OK: multipublish single-write bench passed"
else
    echo "multipublish bench: FAIL"
fi
exit "$FAIL"
