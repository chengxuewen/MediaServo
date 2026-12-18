#!/usr/bin/env bash
# e2e-server-diag.sh — Phase S S5 synthetic disconnect drill (LOCAL, SYNTHETIC).
# Starts a real no-SFU server process + real server-diag, drives a synthetic
# auth-failure/auth-success pair (login failure then success -> audit events +
# credential telemetry), and asserts one closed mcap slice contains aligned
# /diag/audit, /diag/sfu, aggregated foxglove.Log /diag/log and /diag/system channels.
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
ROOT="$PWD"
cargo build -p mediaservo-server --no-default-features --bin mediaservo-server --bin server-diag >/dev/null
OUT=$(mktemp -d "${TMP}/tree-XXXXXX")
mkdir -p "$OUT/etc" "$OUT/run"
# Isolated iceoryx2 bus (project-local config, PIT-346): never touches a live
# server/host instance's shared /tmp/iceoryx2 services.
WORK="$TMP/work"
mkdir -p "$WORK/config" "$WORK/iox2"
cat > "$WORK/config/iceoryx2.toml" <<EOF
[global]
root-path = "$WORK/iox2"
prefix = "iox2srvdiag_"
EOF
# 1. init real instance (keys/token/runtime/config)
MEDIASERVO_ADMIN_PASSWORD=drillpass ./target/debug/mediaservo-server init "$OUT" >/dev/null
# shorten slice duration for the drill only
sed -i 's/slice_duration_secs: 60/slice_duration_secs: 2/' "$OUT/etc/server.yaml"
sed -i 's/port: 9800/port: 19876/' "$OUT/etc/server.yaml"

# start server-diag first so the restricted subscriber is attached before the
# server's first 1 Hz/0.1 Hz publish tick
(cd "$WORK" && exec "$ROOT/target/debug/server-diag" run --config "$OUT/etc/server.yaml") \
    >"$TMP/diag.log" 2>&1 &
DIAG_PID=$!
DIAG_READY=0
for _ in $(seq 1 80); do
    if grep -q "subscribed" "$TMP/diag.log" 2>/dev/null; then
        DIAG_READY=1
        break
    fi
    sleep 0.1
done
if [ "$DIAG_READY" -ne 1 ]; then
    echo "FAIL: server-diag did not subscribe within timeout" >&2
    tail -20 "$TMP/diag.log" >&2 || true
    exit 1
fi
(cd "$WORK" && exec "$ROOT/target/debug/mediaservo-server" run --config "$OUT/etc/server.yaml" --token "$OUT/etc/link/server.token") \
    >"$TMP/server.log" 2>&1 &
SERVER_PID=$!
HEALTHY=0
for _ in $(seq 1 40); do
    if curl --noproxy '*' -sf http://127.0.0.1:19876/health >/dev/null 2>&1; then
        HEALTHY=1
        break
    fi
    sleep 0.25
done
if [ "$HEALTHY" -ne 1 ]; then
    echo "FAIL: server health timeout" >&2
    tail -20 "$TMP/server.log" >&2 || true
    exit 1
fi

latest_slice() {
    ls -1t "$OUT/run/diag"/*.mcap 2>/dev/null | head -1 || true
}

# Barrier: wait for one closed slice before sending requests; the requests
# then fall into the following slice, independent of startup timing.
FIRST_SLICE=""
for _ in $(seq 1 120); do
    FIRST_SLICE=$(latest_slice)
    [ -n "$FIRST_SLICE" ] && break
    sleep 0.25
done
if [ -z "$FIRST_SLICE" ]; then
    echo "FAIL: no barrier closed mcap slice produced" >&2
    tail -20 "$TMP/diag.log" >&2 || true
    exit 1
fi

# synthetic disconnect/reconnect: failed login (audit auth_failure) then success (auth_success)
curl --noproxy '*' -s -o /dev/null -X POST http://127.0.0.1:19876/api/auth/login \
    -H 'content-type: application/json' -d '{"username":"admin","password":"wrong"}' || true
sleep 0.3
curl --noproxy '*' -s -o /dev/null -X POST http://127.0.0.1:19876/api/auth/login \
    -H 'content-type: application/json' -d '{"username":"admin","password":"drillpass"}' || true

# Wait for the slice after the barrier (must contain the post-request events).
SLICE=""
for _ in $(seq 1 120); do
    CANDIDATE=$(latest_slice)
    if [ -n "$CANDIDATE" ] && [ "$CANDIDATE" != "$FIRST_SLICE" ]; then
        SLICE="$CANDIDATE"
        break
    fi
    sleep 0.25
done
if [ -z "$SLICE" ]; then
    echo "FAIL: no post-request closed mcap slice produced" >&2
    tail -20 "$TMP/diag.log" >&2 || true
    exit 1
fi

"$PY" - "$SLICE" "$FIRST_SLICE" <<'PYEOF'
import json
import sys
from mcap.reader import make_reader

def read_info(path):
    topics = {}
    log_schema = None
    log_payloads = []
    with open(path, "rb") as f:
        r = make_reader(f)
        for schema, channel, msg in r.iter_messages():
            topics.setdefault(channel.topic, 0)
            topics[channel.topic] += 1
            if channel.topic == "/diag/log":
                if schema is not None:
                    log_schema = (schema.name, schema.encoding)
                log_payloads.append(json.loads(msg.data))
    return topics, log_schema, log_payloads

path, first_path = sys.argv[1], sys.argv[2]
topics, log_schema, log_payloads = read_info(path)
first_topics, first_log_schema, first_log_payloads = read_info(first_path)
print("slice channels:", sorted(topics))
print("barrier slice channels:", sorted(first_topics))
# Post-request events must be on the post-request slice; /diag/sfu is 0.1 Hz
# (initial publish only), so accept it on either the barrier or the selected slice.
required = ["/diag/system", "/diag/audit", "/diag/log"]
missing = [t for t in required if t not in topics]
if "/diag/sfu" not in topics and "/diag/sfu" not in first_topics:
    missing.append("/diag/sfu")
if missing:
    print("FAIL: missing channels:", missing)
    sys.exit(1)
if "/diag/log/server" in topics or "/diag/log/server" in first_topics:
    print("FAIL: legacy per-role log channel still present")
    sys.exit(1)
if log_schema is None:
    log_schema = first_log_schema
if log_schema != ("foxglove.Log", "jsonschema"):
    print("FAIL: /diag/log schema:", log_schema)
    sys.exit(1)
log_records = log_payloads or first_log_payloads
if not log_records:
    print("FAIL: no /diag/log records")
    sys.exit(1)
for record in log_records:
    ts = record.get("timestamp")
    if not (
        isinstance(ts, dict)
        and isinstance(ts.get("sec"), int)
        and isinstance(ts.get("nsec"), int)
        and isinstance(record.get("level"), int)
        and isinstance(record.get("message"), str)
        and isinstance(record.get("name"), str)
        and isinstance(record.get("file"), str)
        and isinstance(record.get("line"), int)
    ):
        print("FAIL: /diag/log payload does not match foxglove.Log:", record)
        sys.exit(1)
if topics.get("/diag/cred", 0) < 1:
    print("WARN: no /diag/cred recorded")
print("OK: synthetic drill timeline channels aligned in", path)
PYEOF
echo "PASS: synthetic disconnect drill (local synthetic; real field replay pending target machine)"
