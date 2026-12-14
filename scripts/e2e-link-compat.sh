#!/usr/bin/env bash
# e2e-link-compat — Linux-runnable rows of the PLAN §1.10 version matrix.
#
# Covered here (wire-level, no display, no platform deps):
#   #1  v0 producer  -> v0 consumer surface      wire=0, frames > 0
#   #2  v0 producer  -> new consumer (fallback)  wire=0, frames > 0   (same binary; capability approximation)
#   #3  dual producer -> v0 consumer             video/raw/<id> still v0, frames > 0
#   #4  dual producer -> v1 consumer             video/raw/v1/<id> wire=1, frames > 0, no parse errors
#   #5  dual producer -> v0 + v1 consumers       both sides fine
#   #7  v2 producer  -> v1 consumer              delivered (frames > 0), version reported, payload not parsed
#   #8  v1 + unknown TLV -> v1 consumer          frames > 0, no parse errors
#   #13 v1.1 (minor=1) + unknown TLV -> v1        frames > 0, no parse errors
#   #9  truncated v1 -> v1 consumer              frame delivered and rejected (bad_v1 > 0)
#   #30 frozen v0 consumer (old ABI) -> v0        frames > 0, wire=0 (see PREV_SDK_DIR below)
#
# #30: the frozen fixture uses only the pre-B0a ABI (bus_attach with PEMs). Set PREV_SDK_DIR=<unpacked
# previous SDK> to also build it against the previous release's headers/libs (strongest evidence);
# without it the leg degrades to the frozen source only (ruling 30 fallback B).
#
# Not executed here (mapped to their own gates / environment):
#   #6 v1-only host, #10 residue, #11 old token   -> capturer_framebus (v1_only_window_skips_v0_topic) /
#                                                    framebus_crash_recovery / token::missing_wire_versions_claim_means_v0
#   #12 iceoryx2 mismatch (isolated env, release-time manual)
#   #14 v2 window (not implemented this round)
#   #15 36B layout -> scripts/check-frame-meta-layout.sh
#   #16 root/ACL                                  -> pending (needs a root/ACL environment)
#   #17 host link CLI                             -> cargo test -p mediaservo-host --test link_cli
#   #18 C++ 3-strike -> cargo test -p mediaservo-link-c (self-stop test)
#   #19 close order  -> cargo test -p mediaservo-link-c
#   #20 attach_local -> cargo test -p mediaservo-link (caps/local_auth)
#   #21 attach_auth  -> cargo test -p mediaservo-link (local auth)
#   #22 macOS/Windows -> B0b/B0c
#
# Usage: scripts/e2e-link-compat.sh [--sdk DIR] [--token FILE]
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
FAIL=0
NOTE() { printf '\n== %s ==\n' "$*"; }
CHECK() { # <label> <condition-cmd...>
    local label=$1
    shift
    if "$@"; then echo "  OK   $label"; else echo "  FAIL $label"; FAIL=1; fi
}

SDK=${SDK_DIR:-$ROOT/out/bindings}
TOKEN=${TOKEN_FILE:-}
while [ $# -gt 0 ]; do
    case "$1" in
        --sdk) SDK=$2; shift 2 ;;
        --token) TOKEN=$2; shift 2 ;;
        *) echo "usage: $0 [--sdk DIR] [--token FILE]" >&2; exit 2 ;;
    esac
done
[ -d "$SDK/include/mediaservo" ] || { echo "FAIL: $SDK/include/mediaservo missing (run ./mediaservo.sh build bindings && ./mediaservo.sh deploy bindings)" >&2; exit 2; }
bash "$ROOT/scripts/check-bindings-fresh.sh" --sdk "$SDK" || exit 2

TMP=$(mktemp -d "${TMPDIR:-/tmp}/link-compat.XXXXXX")
PUB_PID=
cleanup() {
    [ -n "$PUB_PID" ] && kill "$PUB_PID" 2>/dev/null || true
    [ -n "$PUB_PID" ] && wait "$PUB_PID" 2>/dev/null || true
    rm -rf "$TMP"
}
trap cleanup EXIT

case "$(uname -s)" in
    Darwin) RUNTIME_PATH_VAR=DYLD_LIBRARY_PATH ;;
    *) RUNTIME_PATH_VAR=LD_LIBRARY_PATH ;;
esac

NOTE "build fixtures"
cargo build -q -p mediaservo-link --bin framebus_compat_pub || { echo "FAIL: fixture build" >&2; exit 1; }
PUB="$ROOT/target/debug/framebus_compat_pub"
cc -std=c11 -O2 -Wall -Wextra -Werror -I "$SDK/include" -I "$ROOT/examples/sdk/common" \
    "$ROOT/crates/mediaservo-link/tests/compat/consumer_v0.c" \
    -L "$SDK/lib" -lmediaservo_link -o "$TMP/consumer_v0" || { echo "FAIL: consumer fixture build" >&2; exit 1; }
# Frozen v0 consumer: old ABI only (bus_attach with PEMs, no attach_file/list_topics/on_frame).
cc -std=c11 -O2 -Wall -Wextra -Werror -I "$SDK/include" \
    "$ROOT/crates/mediaservo-link/tests/compat/consumer_v0_frozen.c" \
    -L "$SDK/lib" -lmediaservo_link -o "$TMP/consumer_v0_frozen" || { echo "FAIL: frozen fixture build" >&2; exit 1; }
# Split MSTK into token.jwt + vk.pem for the old-ABI fixture (after TOKEN resolution below).
if [ -z "$TOKEN" ]; then
    cargo build -q -p mediaservo-host --bin mediaservo-host || { echo "FAIL: host build" >&2; exit 1; }
    "$ROOT/target/debug/mediaservo-host" init "$TMP/instance" >/dev/null 2>&1 || { echo "FAIL: host init" >&2; exit 1; }
    "$ROOT/target/debug/mediaservo-host" token issue --for-ros "$TMP/instance" >/dev/null 2>&1 || { echo "FAIL: token" >&2; exit 1; }
    TOKEN="$TMP/instance/etc/link/ros-vision.token"
fi
# Split MSTK (magic + key_len + vk_pem + token_len + jwt) for the old-ABI frozen fixture.
python3 - "$TOKEN" "$TMP/token.jwt" "$TMP/vk.pem" <<'PY' || { echo "FAIL: cannot split MSTK token (expects a host-issued token file)" >&2; exit 1; }
import struct, sys
b = open(sys.argv[1], 'rb').read()
if b[:4] != b'MSTK':
    sys.exit(3)
kl = struct.unpack('<H', b[5:7])[0]
pem = b[7:7+kl]
rest = b[7+kl:]
tl = struct.unpack('<H', rest[:2])[0]
open(sys.argv[2], 'wb').write(rest[2:2+tl])
open(sys.argv[3], 'wb').write(pem)
PY

run_case() { # <mode> <pub-topic> <consume-topic> <seconds>
    local mode=$1 pub_topic=$2 consume_topic=$3 secs=${4:-2}
    rm -rf /tmp/iceoryx2 /dev/shm/iox2_* 2>/dev/null || true
    "$PUB" "$mode" "$pub_topic" 20 >"$TMP/pub.log" 2>&1 &
    PUB_PID=$!
    sleep 0.6
    env "$RUNTIME_PATH_VAR=$SDK/lib" "$TMP/consumer_v0" "$TOKEN" "$consume_topic" "$secs" \
        >"$TMP/consume.log" 2>"$TMP/consume.err" || true
    kill "$PUB_PID" 2>/dev/null || true
    wait "$PUB_PID" 2>/dev/null || true
    PUB_PID=
    cat "$TMP/consume.log"
}

field() { sed -n "s/.* $1=\\([0-9][0-9]*\\).*/\\1/p" "$TMP/consume.log" | tail -1; }
assert_field_gt() { # <field> <min>
    local value
    value=$(field "$1")
    [ -n "$value" ] && [ "$value" -gt "$2" ]
}
assert_field_eq() { # <field> <expected>
    local value
    value=$(field "$1")
    [ -n "$value" ] && [ "$value" -eq "$2" ]
}

run_frozen_case() { # <binary> <lib-dir> — old-ABI consumer against a v0 producer
    rm -rf /tmp/iceoryx2 /dev/shm/iox2_* 2>/dev/null || true
    "$PUB" v0 video/raw/compat-frozen 20 >"$TMP/pub.log" 2>&1 &
    PUB_PID=$!
    sleep 0.6
    env "$RUNTIME_PATH_VAR=$2" "$1" "$TMP/token.jwt" "$TMP/vk.pem" video/raw/compat-frozen 2 \
        >"$TMP/consume.log" 2>"$TMP/frozen.err" || true
    kill "$PUB_PID" 2>/dev/null || true
    wait "$PUB_PID" 2>/dev/null || true
    PUB_PID=
    cat "$TMP/consume.log"
}

NOTE "#1 v0 producer -> v0 consumer"
run_case v0 video/raw/compat-v0 video/raw/compat-v0
CHECK "#1 wire_max=0" assert_field_eq wire_max 0
CHECK "#1 frames > 0" assert_field_gt frames 0

NOTE "#2 v0 producer -> new consumer (fallback to v0)"
run_case v0 video/raw/compat-fallback video/raw/compat-fallback
CHECK "#2 wire_max=0" assert_field_eq wire_max 0
CHECK "#2 frames > 0" assert_field_gt frames 0

NOTE "#3/#5 dual producer -> v0 consumer"
run_case dual video/raw/compat-dual video/raw/compat-dual
CHECK "#3 v0 side wire_max=0" assert_field_eq wire_max 0
CHECK "#3 v0 side frames > 0" assert_field_gt frames 0
cp "$TMP/consume.log" "$TMP/dual_v0.log"

NOTE "#4/#5 dual producer -> v1 consumer"
run_case dual video/raw/compat-dual video/raw/v1/compat-dual
CHECK "#4 v1 side wire_max=1" assert_field_eq wire_max 1
CHECK "#4 v1 side frames > 0" assert_field_gt frames 0
CHECK "#4 v1 side no parse errors" assert_field_eq bad_v1 0

NOTE "#8 v1 + unknown TLV -> v1 consumer"
run_case v1-tlv video/raw/compat-tlv video/raw/compat-tlv
CHECK "#8 wire_max=1" assert_field_eq wire_max 1
CHECK "#8 frames > 0" assert_field_gt frames 0
CHECK "#8 unknown TLV skipped (bad_v1=0)" assert_field_eq bad_v1 0

NOTE "#13 v1.1 (minor=1) + unknown TLV -> v1 consumer"
run_case v1-minor1 video/raw/compat-minor video/raw/compat-minor
CHECK "#13 frames > 0" assert_field_gt frames 0
CHECK "#13 unknown minor still parses (bad_v1=0)" assert_field_eq bad_v1 0

NOTE "#9 truncated v1 -> v1 consumer"
run_case v1-truncated video/raw/compat-trunc video/raw/compat-trunc
CHECK "#9 truncated frame delivered" assert_field_gt frames 0
CHECK "#9 truncated frame rejected (bad_v1 > 0)" assert_field_gt bad_v1 0

NOTE "#7 v2 producer -> v1 consumer"
run_case v2 video/raw/compat-v2 video/raw/compat-v2
CHECK "#7 v2 delivered (frames > 0, not 0 fps)" assert_field_gt frames 0
CHECK "#7 v2 version reported" assert_field_eq wire_max 2

NOTE "#30 frozen v0 consumer (old ABI) -> v0 producer"
run_frozen_case "$TMP/consumer_v0_frozen" "$SDK/lib"
CHECK "#30 old-ABI consumer frames > 0" assert_field_gt frames 0
CHECK "#30 old-ABI consumer sees wire 0" assert_field_eq wire_max 0
if [ -n "${PREV_SDK_DIR:-}" ]; then
    NOTE "#30 frozen consumer vs previous SDK tree ($PREV_SDK_DIR)"
    cc -std=c11 -O2 -Wall -Wextra -Werror -I "$PREV_SDK_DIR/include" \
        "$ROOT/crates/mediaservo-link/tests/compat/consumer_v0_frozen.c" \
        -L "$PREV_SDK_DIR/lib" -lmediaservo_link -o "$TMP/consumer_v0_frozen_prev" \
        || { echo "FAIL: previous-SDK frozen fixture build" >&2; FAIL=1; }
    if [ -x "$TMP/consumer_v0_frozen_prev" ]; then
        run_frozen_case "$TMP/consumer_v0_frozen_prev" "$PREV_SDK_DIR/lib"
        CHECK "#30 previous-SDK frames > 0" assert_field_gt frames 0
        CHECK "#30 previous-SDK wire 0" assert_field_eq wire_max 0
    fi
else
    echo "NOTE: PREV_SDK_DIR unset — release old-SDK leg skipped (ruling 30 fallback B: frozen source only)"
fi

if [ "$FAIL" = 0 ]; then
    echo "OK: e2e-link-compat passed (rows #1-#5, #7-#9, #13, #30; other rows mapped to their gates)"
else
    echo "e2e-link-compat: FAIL"
fi
exit "$FAIL"