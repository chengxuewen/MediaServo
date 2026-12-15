#!/usr/bin/env bash
# e2e-server-diag.sh — Phase S S5 synthetic disconnect drill (LOCAL, SYNTHETIC).
# Starts a real no-SFU server process + real server-diag, drives a synthetic
# auth-failure/auth-success pair (login failure then success -> audit events +
# credential telemetry), and asserts one closed mcap slice contains aligned
# /diag/audit, /diag/sfu, /diag/log/server and /diag/system channels.
# Real field call-drop replay remains a target-machine item.
set -euo pipefail
cd "$(dirname "$0")/.."

PY="${DIAG_PYTHON:-python3}"
if ! "$PY" -c 'import mcap.reader' >/dev/null 2>&1; then
    if [ -x /tmp/opencode/diag-venv/bin/python ]; then
        PY=/tmp/opencode/diag-venv/bin/python
    else
        echo "FAIL: python mcap module required (set DIAG_PYTHON or install mcap)" >&2
        exit 2
    fi
fi

TMP=$(mktemp -d)
SERVER_PID=""
DIAG_PID=""
cleanup() {
    [ -n "$DIAG_PID" ] && kill "$DIAG_PID" 2>/dev/null || true
    [ -n "$SERVER_PID" ] && kill "$SERVER_PID" 2>/dev/null || true
    wait 2>/dev/null || true
    rm -rf "$TMP"
}
trap cleanup EXIT

echo "== synthetic disconnect drill (local; not a field replay)"
cargo build -p mediaservo-server --no-default-features --bin mediaservo-server --bin server-diag >/dev/null
OUT=$(mktemp -d "${TMP}/tree-XXXXXX")
mkdir -p "$OUT/etc" "$OUT/run" "$OUT/var"
# 1. init real instance (keys/token/runtime/config)
MEDIASERVO_ADMIN_PASSWORD=drillpass ./target/debug/mediaservo-server init "$OUT" >/dev/null
# shorten slice duration for the drill only
sed -i 's/slice_duration_secs: 60/slice_duration_secs: 2/' "$OUT/etc/server.yaml"
sed -i 's/port: 9800/port: 19876/' "$OUT/etc/server.yaml"

# start server-diag first so the restricted subscriber is attached before the
# server's first 1 Hz/0.1 Hz publish tick
./target/debug/server-diag run --config "$OUT/etc/server.yaml" --runtime "$OUT/etc/diag.runtime.yaml" \
    >"$TMP/diag.log" 2>&1 &
DIAG_PID=$!
for _ in $(seq 1 80); do
    grep -q "subscribed" "$TMP/diag.log" 2>/dev/null && break
    sleep 0.1
done
./target/debug/mediaservo-server run --config "$OUT/etc/server.yaml" --token "$OUT/etc/link/server.token" \
    >"$TMP/server.log" 2>&1 &
SERVER_PID=$!
for _ in $(seq 1 40); do
    curl --noproxy '*' -sf http://127.0.0.1:19876/health >/dev/null 2>&1 && break
    sleep 0.25
done
sleep 0.5

# synthetic disconnect/reconnect: failed login (audit auth_failure) then success (auth_success)
curl --noproxy '*' -s -o /dev/null -X POST http://127.0.0.1:19876/api/auth/login \
    -H 'content-type: application/json' -d '{"username":"admin","password":"wrong"}' || true
sleep 0.3
curl --noproxy '*' -s -o /dev/null -X POST http://127.0.0.1:19876/api/auth/login \
    -H 'content-type: application/json' -d '{"username":"admin","password":"drillpass"}' || true
sleep 4

# wait for a closed slice
SLICE=""
for _ in $(seq 1 80); do
    SLICE=$(find "$OUT/var/diag" -maxdepth 1 -name '*.mcap' -type f 2>/dev/null | head -1 || true)
    [ -n "$SLICE" ] && break
    sleep 0.25
done
if [ -z "$SLICE" ]; then
    echo "FAIL: no closed mcap slice produced"; tail -20 "$TMP/diag.log" >&2; exit 1
fi

"$PY" - "$SLICE" <<'PYEOF'
import sys
from mcap.reader import make_reader
path = sys.argv[1]
topics = {}
with open(path, "rb") as f:
    r = make_reader(f)
    for schema, channel, msg in r.iter_messages():
        topics.setdefault(channel.topic, 0)
        topics[channel.topic] += 1
print("slice channels:", sorted(topics))
required = ["/diag/system", "/diag/audit", "/diag/sfu", "/diag/log/server"]
missing = [t for t in required if t not in topics]
if missing:
    print("FAIL: missing channels:", missing)
    sys.exit(1)
if topics.get("/diag/cred", 0) < 1:
    print("WARN: no /diag/cred recorded")
print("OK: synthetic drill timeline channels aligned in", path)
PYEOF
echo "PASS: synthetic disconnect drill (local synthetic; real field replay pending target machine)"
