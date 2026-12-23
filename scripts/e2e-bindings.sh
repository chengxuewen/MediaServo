#!/usr/bin/env bash
# Bindings matrix live e2e — positive-path regression across three languages (C field/link/deck + Python field).
# Freezes verified capabilities into a repeatable gate (previously session-only manual proof).
# Prereq: pixi run build-c + docker available; if the server is not running it is started automatically.
set -euo pipefail
cd "$(dirname "$0")/.."

export PATH="$HOME/.pixi/bin:$PATH"
export LD_LIBRARY_PATH="$PWD/target/debug${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export MEDIASERVO_LIB_DIR="$PWD/target/debug"
export PYTHONPATH="$PWD/bindings/python/mediaservo${PYTHONPATH:+:$PYTHONPATH}"

FAIL=0
note() { echo "== $1"; }

# ── 1. server prereq ───────────────────────────────────────
if ! ss -tln 2>/dev/null | grep -q ":9800"; then
    note "server not running, starting..."
    timeout 60 ./mediaservo.sh up --env dev server >/dev/null 2>&1 || true
    for _ in $(seq 1 30); do ss -tln 2>/dev/null | grep -q ":9800" && break; sleep 1; done
fi
ss -tln 2>/dev/null | grep -q ":9800" || { echo "FAIL: server not up on :9800"; exit 1; }
note "server up"
JWT_TOKEN="${MEDIASERVO_JWT:-$(curl --noproxy '*' -sf -X POST "http://127.0.0.1:9800/api/auth/login" \
    -H 'Content-Type: application/json' -d '{"username":"admin","password":"admin123"}' \
    | python3 -c 'import json,sys; print(json.load(sys.stdin).get("token",""))' 2>/dev/null || true)}"
[ -n "$JWT_TOKEN" ] || { echo "FAIL: cannot mint test JWT (login admin/admin123 failed)"; exit 1; }
export MEDIASERVO_JWT="$JWT_TOKEN"

# ── 2. shared check helper ─────────────────────────────────
# check <label> <grep-pattern> <cmd...>  — asserts on output even after a timeout kill
check() {
    local label="$1" pattern="$2"; shift 2
    local out
    out=$(stdbuf -oL timeout 25 "$@" 2>&1 || true)
    if echo "$out" | grep -q "$pattern"; then
        echo "OK: $label"
    else
        echo "FAIL: $label (pattern '$pattern' not found)"; echo "$out" | tail -5; FAIL=1
    fi
}

# ── 3. C field: push to a real server ───────────────────────
note "C field push"
gcc examples/c/field/vehicle_push.c \
    -I bindings/c/mediaservo-field-c/include -I bindings/c/include \
    -L target/debug -lmediaservo_field -o /tmp/opencode/e2e_vp
check "C field: connected + published + frames" "frames running" \
    env LD_LIBRARY_PATH="$PWD/target/debug" /tmp/opencode/e2e_vp

# ── 4. C link: signaling + event pump ───────────────────────
note "C link signal"
gcc examples/c/link/vehicle_signal.c \
    -I bindings/c/mediaservo-link-c/include -I bindings/c/include \
    -L target/debug -lmediaservo_link -o /tmp/opencode/e2e_vs
check "C link: connected + event echo" '"type":"message"' \
    env LD_LIBRARY_PATH="$PWD/target/debug" /tmp/opencode/e2e_vs

# ── 5. C deck: capture→record→playback closed loop ──────────
note "C deck record/playback"
gcc examples/c/deck/record_playback.c \
    -I bindings/c/mediaservo-deck-c/include -I bindings/c/include \
    -L target/debug -lmediaservo_deck -o /tmp/opencode/e2e_rp
out=$(stdbuf -oL timeout 40 env LD_LIBRARY_PATH="$PWD/target/debug" /tmp/opencode/e2e_rp 2>&1 || true)
if echo "$out" | grep -q "playback decoded" && echo "$out" | grep -q "recording"; then
    dur=$(pixi run bash -c 'ffprobe -v error -show_entries format=duration -of csv=p=0 /tmp/opencode/deck_test.mp4' 2>/dev/null | tail -1)
    if python3 -c "exit(0 if 2.5 <= float('$dur') <= 3.5 else 1)" 2>/dev/null; then
        echo "OK: C deck closed-loop (duration=${dur}s)"
    else
        echo "FAIL: C deck duration=$dur"; FAIL=1
    fi
else
    echo "FAIL: C deck closed-loop"; echo "$out" | tail -5; FAIL=1
fi

# ── 6. C++ field: push to a real server (header-only RAII) ───
note "C++ field push"
g++ -std=c++11 -Wall -Wextra \
    -I bindings/cxx/mediaservo-field-cxx/include -I bindings/cxx/include \
    -I bindings/c/mediaservo-field-c/include -I bindings/c/include \
    examples/cxx/crate-examples/vehicle_field.cpp \
    -L target/debug -lmediaservo_field -o /tmp/opencode/e2e_cxx
check "C++ field: published" "published track" \
    env LD_LIBRARY_PATH="$PWD/target/debug" \
        MEDIASERVO_SIGNAL_URL="ws://127.0.0.1:9800/ws" \
        MEDIASERVO_JWT="$JWT_TOKEN" MEDIASERVO_ROOM="vehicle-cxx-e2e" \
        /tmp/opencode/e2e_cxx < /dev/null

# ── 7. Python field: push to a real server ──────────────────
note "Python field push"
check "Python field: connected + published" "frames running" \
    env MEDIASERVO_JWT="$JWT_TOKEN" python3 -c "
import os
from mediaservo.field import PushConfig, PushSession
s = PushSession.connect(PushConfig(url='ws://127.0.0.1:9800/ws', jwt=os.environ['MEDIASERVO_JWT'], room='vehicle-py-e2e'))
print('connected')
t = s.publish_video(); print('published:', t)
s.start_video_frames(); print('frames running')
s.stop_video_frames(); s.close()"

# ── 8. server-side key-frame evidence ───────────────────────
note "server key-frame evidence"
# Environment-dependent (same posture as e2e-package.sh:78): no server container means the
# evidence cannot be collected -> SKIP with a reason, never a false FAIL. A running container
# that shows no key frame is still a real regression.
if ! docker inspect mediaservo-server-1 >/dev/null 2>&1; then
    echo "SKIP: no mediaservo-server-1 container (environment, not a code regression)"
else
    KF=$(docker logs mediaservo-server-1 2>&1 | grep -c "ReceiveRtpPacket.*key frame" || true)
    if [ "${KF:-0}" -ge 1 ]; then echo "OK: server received key frames ($KF)"; else echo "FAIL: no key frames in server log"; FAIL=1; fi
fi

# ── Summary ─────────────────────────────────────────────────
if [ "$FAIL" -eq 0 ]; then echo "BINDINGS E2E PASS"; else echo "BINDINGS E2E FAIL"; exit 1; fi
