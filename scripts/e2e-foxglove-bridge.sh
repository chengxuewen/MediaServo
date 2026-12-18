#!/usr/bin/env bash
# e2e-foxglove-bridge.sh — unified-logging Phase 5 live bridge full/clean-bus e2e.
#
# Real host-diag process with the bridge enabled receives synthetic/real
# FrameBus frames; a real WebSocket client (subprotocol foxglove.sdk.v1)
# advertises all 8 channels, subscribes, receives binary messageData frames,
# and validates every payload with Python jsonschema from the advertised schema.
# Also covers disabled (no listener), direct invalid config (recording stays on,
# status failed: invalid config), slice-window continuation, and a slow
# unreading client not blocking mcap slice production.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"

FAIL=0
note() { echo "$(date +%T) == $1"; }

# Python with jsonschema (mcap pixi env is the verified home; fall back to python3).
PY="${FOXGLOVE_PYTHON:-}"
if [ -z "$PY" ]; then
    for cand in ./.pixi/envs/mcap/bin/python python3; do
        if "$cand" -c 'import jsonschema' >/dev/null 2>&1; then PY="$cand"; break; fi
    done
fi
if [ -z "$PY" ]; then
    echo "FAIL: Python jsonschema required (set FOXGLOVE_PYTHON or install jsonschema)" >&2
    exit 2
fi

stale() {
    [ ! -x "$1" ] || [ -n "$(find crates/ -newer "$1" -name '*.rs' -print -quit 2>/dev/null)" ]
}
if stale target/debug/host-diag; then
    note "building host-diag"
    unset MESON_ARGS MESON
    cargo build -p mediaservo-host --bin host-diag >/dev/null
fi
if stale target/debug/framebus_pub_loop; then
    note "building framebus_pub_loop"
    unset MESON_ARGS MESON
    cargo build -p mediaservo-link --bin framebus_pub_loop >/dev/null
fi

TMP=$(mktemp -d)
# Isolated iceoryx2 bus (project-local config): the e2e never touches a live
# host instance's /tmp/iceoryx2 SHM root or its services.
WORK="$TMP/work"
mkdir -p "$WORK/config" "$WORK/iox2"
cat > "$WORK/config/iceoryx2.toml" <<EOF
[global]
root-path = "$WORK/iox2"
prefix = "iox2fox_"
EOF
PIDS=()
cleanup() {
    for pid in "${PIDS[@]:-}"; do
        kill -TERM "$pid" 2>/dev/null || true
    done
    wait 2>/dev/null || true
    rm -rf "$TMP"
}
trap cleanup EXIT

free_port() {
    "$PY" -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()'
}

wait_log() { # <file> <needle> <timeout_secs>
    local file="$1" needle="$2" secs="$3" i
    for i in $(seq 1 $((secs * 10))); do
        grep -qF "$needle" "$file" 2>/dev/null && return 0
        sleep 0.1
    done
    return 1
}

# ── 1. enabled bridge: 8 channels + jsonschema + slice window + slow client ──
note "enabled bridge: advertise/subscribe/payload validation"
PORT=$(free_port)
OUT="$TMP/out"
CFG="$TMP/host-diag.yaml"
cat > "$CFG" <<EOF
sources:
  - id: cam0
    mode: generator
    fps: 30
streams:
  - id: s0
    source: cam0
diag:
  enabled: true
  out_dir: $OUT
  slice_duration_secs: 2
  slice_size_bytes: 1048576
  runtime:
    log_level: info
    sample_interval_secs: 1
  foxglove_bridge:
    enabled: true
    bind_host: 127.0.0.1
    port: $PORT
EOF

(cd "$WORK" && exec "$ROOT/target/debug/host-diag" --config "$CFG" >"$TMP/diag.log" 2>&1) &
DIAG_PID=$!
PIDS+=("$DIAG_PID")
if ! wait_log "$TMP/diag.log" "foxglove_bridge=ws://127.0.0.1:$PORT" 10; then
    echo "FAIL: bridge startup URL missing; log:"; tail -20 "$TMP/diag.log" || true
    exit 1
fi

(cd "$WORK" && exec "$ROOT/target/debug/framebus_pub_loop" telemetry/stream/s0 64 2 0 json >"$TMP/pub-stream.log" 2>&1) &
PIDS+=("$!")
# telemetry/video/* is Capture-role-only (CC25); non-json payload exercises the raw fallback.
(cd "$WORK" && exec "$ROOT/target/debug/framebus_pub_loop" telemetry/video/cam0 64 1 0 >"$TMP/pub-source.log" 2>&1) &
PIDS+=("$!")
# Synthetic log envelope on the fixed recorder role topic (valid foxglove.Log payload).
(cd "$WORK" && exec "$ROOT/target/debug/framebus_pub_loop" diag/log/recorder 64 2 0 json >"$TMP/pub-log.log" 2>&1) &
PIDS+=("$!")

if ! "$PY" - "$PORT" "$OUT" "$DIAG_PID" <<'PYEOF'
import base64
import glob
import json
import os
import socket
import struct
import sys
import time

import jsonschema

port = int(sys.argv[1])
out_dir = sys.argv[2]
diag_pid = int(sys.argv[3])
host = "127.0.0.1"

EXPECTED = {
    "/diag/log": "foxglove.Log",
    "/diag/system": "mediaservo.diag.System",
    "/diag/gpu": "mediaservo.diag.Gpu",
    "/diag/process": "mediaservo.diag.Process",
    "/diag/event": "mediaservo.diag.Event",
    "/diag/media/stream": "mediaservo.diag.MediaStream",
    "/diag/media/source": "mediaservo.diag.MediaSource",
    "/diag/rtp": "mediaservo.diag.Rtp",
}


class WS:
    def __init__(self, timeout=5.0):
        self.sock = socket.create_connection((host, port), timeout=timeout)
        key = base64.b64encode(os.urandom(16)).decode()
        req = (
            f"GET / HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\n"
            f"Connection: Upgrade\r\nSec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: foxglove.sdk.v1\r\n\r\n"
        )
        self.sock.sendall(req.encode())
        buf = b""
        while b"\r\n\r\n" not in buf:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise RuntimeError("closed during handshake")
            buf += chunk
        head, rest = buf.split(b"\r\n\r\n", 1)
        if b" 101 " not in head.split(b"\r\n", 1)[0]:
            raise RuntimeError(f"handshake rejected: {head!r}")
        if b"foxglove.sdk.v1" not in head:
            raise RuntimeError("subprotocol not negotiated")
        self.buf = bytearray(rest)

    def _read_exact(self, n, timeout):
        self.sock.settimeout(timeout)
        while len(self.buf) < n:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise EOFError("websocket closed")
            self.buf.extend(chunk)
        out = bytes(self.buf[:n])
        del self.buf[:n]
        return out

    def send_frame(self, opcode, payload):
        if isinstance(payload, str):
            payload = payload.encode()
        mask = os.urandom(4)
        header = bytes([0x80 | opcode])
        n = len(payload)
        if n < 126:
            header += bytes([0x80 | n])
        elif n < 65536:
            header += bytes([0x80 | 126]) + struct.pack("!H", n)
        else:
            header += bytes([0x80 | 127]) + struct.pack("!Q", n)
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        self.sock.sendall(header + mask + masked)

    def send_json(self, obj):
        self.send_frame(1, json.dumps(obj))

    def recv(self, timeout=5.0):
        b1, b2 = self._read_exact(2, timeout)
        opcode = b1 & 0x0F
        masked = b2 & 0x80
        ln = b2 & 0x7F
        if ln == 126:
            ln = struct.unpack("!H", self._read_exact(2, timeout))[0]
        elif ln == 127:
            ln = struct.unpack("!Q", self._read_exact(8, timeout))[0]
        mask = self._read_exact(4, timeout) if masked else None
        data = self._read_exact(ln, timeout)
        if mask:
            data = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
        if opcode == 9:  # ping -> pong
            self.send_frame(10, data)
            return self.recv(timeout)
        return opcode, data


def read_advertise(ws):
    deadline = time.time() + 6.0
    while time.time() < deadline:
        opcode, data = ws.recv(max(0.1, deadline - time.time()))
        if opcode != 1:
            continue
        msg = json.loads(data.decode())
        if msg.get("op") == "advertise":
            return msg["channels"]
    raise RuntimeError("advertise timeout")


ws = WS()
channels = read_advertise(ws)
by_topic = {}
for ch in channels:
    topic = ch["topic"]
    schema_name = ch.get("schemaName")
    schema_encoding = ch.get("schemaEncoding")
    if EXPECTED.get(topic) != schema_name:
        raise RuntimeError(f"unexpected schema for {topic}: {schema_name}")
    if schema_encoding != "jsonschema" or ch.get("encoding") != "json":
        raise RuntimeError(f"unexpected encodings for {topic}: {ch}")
    by_topic[topic] = ch
if set(by_topic) != set(EXPECTED):
    raise RuntimeError(f"advertised topics mismatch: {sorted(by_topic)}")

subs = []
topic_by_sub = {}
for idx, (topic, ch) in enumerate(sorted(by_topic.items()), start=1):
    subs.append({"id": idx, "channelId": ch["id"]})
    topic_by_sub[idx] = topic
ws.send_json({"op": "subscribe", "subscriptions": subs})
time.sleep(0.3)

# Fire /diag/event via the trigger file.
trigger = os.path.join(out_dir, "trigger")
if os.path.isdir(out_dir):
    open(trigger, "a").close()

received = {}
deadline = time.time() + 20.0
last_system_ts = 0
while time.time() < deadline and len(received) < len(EXPECTED):
    try:
        opcode, data = ws.recv(max(0.2, deadline - time.time()))
    except (TimeoutError, socket.timeout):
        break
    if opcode != 2:
        continue
    if data[0] != 1:
        raise RuntimeError(f"unexpected binary opcode {data[0]}")
    sub_id = struct.unpack("<I", data[1:5])[0]
    log_time = struct.unpack("<Q", data[5:13])[0]
    topic = topic_by_sub[sub_id]
    payload = json.loads(data[13:].decode())
    schema = json.loads(by_topic[topic]["schema"])
    jsonschema.validate(instance=payload, schema=schema)
    if topic == "/diag/system":
        last_system_ts = max(last_system_ts, log_time)
    received.setdefault(topic, (log_time, payload))
if set(received) != set(EXPECTED):
    raise RuntimeError(f"missing live topics: {sorted(set(EXPECTED) - set(received))}")
for topic, (log_time, payload) in sorted(received.items()):
    if log_time <= 0:
        raise RuntimeError(f"{topic}: missing log_time")
    print(f"schema OK {topic} ({EXPECTED[topic]})")

log_time, log_payload = received["/diag/log"]
if log_payload.get("name") != "recorder":
    raise RuntimeError(f"/diag/log name expected recorder, got {log_payload.get('name')}")
if not isinstance(log_payload.get("message"), str) or not log_payload.get("message"):
    raise RuntimeError(f"/diag/log message missing: {log_payload}")

# Slice-window boundary: wait for a new closed slice, then receive a newer system sample.
def closed_count():
    return len(glob.glob(os.path.join(out_dir, "*.mcap")))

base_slices = closed_count()
deadline = time.time() + 8.0
while time.time() < deadline and closed_count() <= base_slices:
    time.sleep(0.1)
if closed_count() <= base_slices:
    raise RuntimeError("no new closed slice after first message burst")
fresh = False
deadline = time.time() + 8.0
while time.time() < deadline:
    opcode, data = ws.recv(max(0.2, deadline - time.time()))
    if opcode != 2 or data[0] != 1:
        continue
    sub_id = struct.unpack("<I", data[1:5])[0]
    log_time = struct.unpack("<Q", data[5:13])[0]
    if topic_by_sub[sub_id] == "/diag/system" and log_time > last_system_ts:
        fresh = True
        break
if not fresh:
    raise RuntimeError("no fresh /diag/system message after slice boundary")

# Slow unreading client: subscribe then never read; recording must continue.
slow = WS()
slow_channels = read_advertise(slow)
slow_subs = [
    {"id": i + 1, "channelId": ch["id"]}
    for i, ch in enumerate(slow_channels)
]
slow.send_json({"op": "subscribe", "subscriptions": slow_subs})
slow_before = closed_count()
time.sleep(5.5)
slow_after = closed_count()
if slow_after < slow_before + 1:
    raise RuntimeError(
        f"mcap slices stalled with slow client: before={slow_before} after={slow_after}"
    )
try:
    os.kill(diag_pid, 0)
except OSError as exc:
    raise RuntimeError(f"host-diag exited under slow client: {exc}")
print(f"slow client OK: slices {slow_before} -> {slow_after}, recorded intervals ~2s")
print("OK: 8 live channels validated (jsonschema), /diag/log, slice window, slow client")
PYEOF
then
    echo "FAIL: live bridge python client"
    FAIL=1
fi

kill -TERM "$DIAG_PID" 2>/dev/null || true
wait "$DIAG_PID" 2>/dev/null || true
if grep -qE 'password=|token=' "$TMP/diag.log"; then
    echo "FAIL: credential-looking value in host-diag log"; FAIL=1
fi

# ── 2. disabled bridge binds no listener ──
note "disabled bridge: no listener"
PORT2=$(free_port)
CFG2="$TMP/host-diag-disabled.yaml"
cat > "$CFG2" <<EOF
diag:
  enabled: true
  out_dir: $TMP/out2
  slice_duration_secs: 2
  slice_size_bytes: 1048576
  runtime:
    sample_interval_secs: 1
  foxglove_bridge:
    enabled: false
    bind_host: 127.0.0.1
    port: $PORT2
EOF
(cd "$WORK" && exec "$ROOT/target/debug/host-diag" --config "$CFG2" >"$TMP/diag2.log" 2>&1) &
PID2=$!
PIDS+=("$PID2")
if ! wait_log "$TMP/diag2.log" "foxglove_bridge=disabled" 10; then
    echo "FAIL: disabled status missing"; FAIL=1
fi
if "$PY" - "$PORT2" <<'PYEOF'
import socket, sys
port = int(sys.argv[1])
s = socket.socket()
s.settimeout(0.4)
try:
    s.connect(("127.0.0.1", port))
    sys.exit(1)
except OSError:
    sys.exit(0)
PYEOF
then
    echo "OK: disabled bridge has no listener"
else
    echo "FAIL: disabled bridge bound a listener"; FAIL=1
fi
kill -TERM "$PID2" 2>/dev/null || true
wait "$PID2" 2>/dev/null || true

# ── 3. direct invalid bridge config: recording continues, status failed ──
note "invalid bridge config: recording continues + failed status"
INST3="$TMP/invalid"
mkdir -p "$INST3/etc"
cat > "$INST3/etc/host.yaml" <<EOF
diag:
  enabled: true
  slice_duration_secs: 1
  slice_size_bytes: 1048576
  foxglove_bridge:
    enabled: true
    bind_host: localhost
    port: 8765
EOF
(cd "$WORK" && exec "$ROOT/target/debug/host-diag" --config "$INST3/etc/host.yaml" >"$TMP/diag3.log" 2>&1) &
PID3=$!
PIDS+=("$PID3")
if ! wait_log "$TMP/diag3.log" "foxglove_bridge=failed: invalid config" 10; then
    echo "FAIL: invalid config status missing"; FAIL=1
fi
sleep 0.5
if ! kill -0 "$PID3" 2>/dev/null; then
    echo "FAIL: host-diag exited on invalid bridge config"; FAIL=1
else
    found_tmp=0
    for f in "$INST3/run/diag"/*.mcap*; do
        [ -e "$f" ] && found_tmp=1
    done
    if [ "$found_tmp" -eq 1 ]; then
        echo "OK: invalid bridge config keeps recording (status failed: invalid config)"
    else
        echo "FAIL: no recording file under fallback out_dir"; FAIL=1
    fi
fi
kill -TERM "$PID3" 2>/dev/null || true
wait "$PID3" 2>/dev/null || true

if [ "$FAIL" -ne 0 ]; then
    echo "e2e-foxglove-bridge: FAIL"
    exit 1
fi
echo "e2e-foxglove-bridge: OK"
