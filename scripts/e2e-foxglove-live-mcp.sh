#!/usr/bin/env bash
# e2e-foxglove-live-mcp.sh — real host-diag Foxglove bridge + local-mcap live MCP.
#
# Isolated clean-bus fixture: real host-diag with the bridge enabled on a
# loopback port, real FrameBus publishers for log/stream/source channels, and
# a real local-mcap MCP stdio JSON-RPC client calling list_live_channels /
# read_live with schema validation and bounded truncation.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"

note() { echo "$(date +%T) == $1"; }

PY="${FOXGLOVE_PYTHON:-}"
if [ -z "$PY" ]; then
    for cand in ./.pixi/envs/mcap/bin/python python3; do
        if "$cand" -c 'import jsonschema, mcp' >/dev/null 2>&1; then PY="$cand"; break; fi
    done
fi
if [ -z "$PY" ]; then
    echo "FAIL: Python with jsonschema + mcp required (run via pixi mcap env)" >&2
    exit 2
fi

stale() {
    [ ! -x "$1" ] || [ -n "$(find crates/ -newer "$1" -name '*.rs' -print -quit 2>/dev/null)" ]
}
if stale target/debug/host-diag; then
    note "building host-diag"
    unset MESON_ARGS MESON
    cargo build -q -p mediaservo-host --bin host-diag >/dev/null
fi
if stale target/debug/framebus_pub_loop; then
    note "building framebus_pub_loop"
    unset MESON_ARGS MESON
    cargo build -q -p mediaservo-link --bin framebus_pub_loop >/dev/null
fi

TMP=$(mktemp -d)
WORK="$TMP/work"
mkdir -p "$WORK/config" "$WORK/iox2"
cat > "$WORK/config/iceoryx2.toml" <<EOF
[global]
root-path = "$WORK/iox2"
prefix = "iox2foxlive_"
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
    "$PY" - <<'PY'
import socket
s = socket.socket()
s.bind(("127.0.0.1", 0))
print(s.getsockname()[1])
s.close()
PY
}

wait_log() { # <file> <needle> <timeout_secs>
    local file="$1" needle="$2" secs="$3" i
    for i in $(seq 1 $((secs * 10))); do
        grep -qF "$needle" "$file" 2>/dev/null && return 0
        sleep 0.1
    done
    return 1
}

note "enabled bridge: local-mcap live MCP tools"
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

(cd "$WORK" && exec "$ROOT/target/debug/framebus_pub_loop" \
    telemetry/stream/s0 64 2 0 json >"$TMP/pub-stream.log" 2>&1) &
PIDS+=("$!")
(cd "$WORK" && exec "$ROOT/target/debug/framebus_pub_loop" \
    telemetry/video/cam0 64 1 0 >"$TMP/pub-source.log" 2>&1) &
PIDS+=("$!")
(cd "$WORK" && exec "$ROOT/target/debug/framebus_pub_loop" \
    diag/log/recorder 64 2 0 json >"$TMP/pub-log.log" 2>&1) &
PIDS+=("$!")

if ! "$PY" - "$ROOT" "$PORT" "$OUT" <<'PYEOF'
import json
import os
import select
import subprocess
import sys
import time

import jsonschema

root, port, out_dir = sys.argv[1], int(sys.argv[2]), sys.argv[3]
endpoint = f"live=ws://127.0.0.1:{port}"
url = f"ws://127.0.0.1:{port}"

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


class Mcp:
    def __init__(self):
        env = os.environ.copy()
        env["MEDIASERVO_FOXGLOVE_LIVE_ENDPOINTS"] = endpoint
        env.pop("MEDIASERVO_MCAP_ROOTS", None)
        self.proc = subprocess.Popen(
            [sys.executable, os.path.join(root, "scripts/agents/mcp-mcap.py")],
            cwd=root, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, text=True, bufsize=1, env=env,
        )
        self.next_id = 0
        init = self.request("initialize", {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "e2e-live", "version": "1"},
        })
        assert "result" in init, init
        self.notify("notifications/initialized", {})

    def _send(self, payload):
        self.proc.stdin.write(json.dumps(payload) + "\n")
        self.proc.stdin.flush()

    def notify(self, method, params):
        self._send({"jsonrpc": "2.0", "method": method, "params": params})

    def request(self, method, params=None):
        self.next_id += 1
        rid = self.next_id
        self._send({
            "jsonrpc": "2.0", "id": rid, "method": method,
            "params": params or {},
        })
        deadline = time.time() + 25
        while time.time() < deadline:
            ready, _, _ = select.select([self.proc.stdout], [], [], max(0, deadline - time.time()))
            if not ready:
                break
            line = self.proc.stdout.readline()
            if not line:
                break
            msg = json.loads(line)
            if msg.get("id") == rid:
                return msg
        raise RuntimeError(f"no JSON-RPC response for {method}")

    def call_tool(self, name, arguments=None):
        return self.request("tools/call", {"name": name, "arguments": arguments or {}})

    def text(self, response):
        result = response.get("result") or {}
        content = result.get("content") or []
        return content[0].get("text", "") if content else ""

    def tool_json(self, name, arguments=None):
        response = self.call_tool(name, arguments)
        result = response.get("result") or {}
        if result.get("isError"):
            raise RuntimeError(f"tool {name} failed: {self.text(response)}")
        return json.loads(self.text(response))

    def close(self):
        self.proc.terminate()
        try:
            _, stderr = self.proc.communicate(timeout=10)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            _, stderr = self.proc.communicate()
        return stderr or ""


mcp = Mcp()
try:
    listed = mcp.request("tools/list", {})["result"]["tools"]
    names = {tool["name"] for tool in listed}
    assert {"list_live_channels", "read_live", "list_slices", "read_messages"} <= names, names

    channels_doc = mcp.tool_json("list_live_channels", {"endpoint": "live"})
    assert channels_doc["endpoint"] == url, channels_doc["endpoint"]
    by_topic = {ch["topic"]: ch for ch in channels_doc["channels"]}
    assert set(by_topic) == set(EXPECTED), sorted(by_topic)
    for topic, schema_name in EXPECTED.items():
        ch = by_topic[topic]
        assert ch["schema_name"] == schema_name, (topic, ch["schema_name"])
        assert ch["schema_encoding"] == "jsonschema", (topic, ch["schema_encoding"])
        assert ch["message_encoding"] == "json", (topic, ch["message_encoding"])
        json.loads(ch["schema"])

    # Fire /diag/event through the trigger file, then read live bounded window.
    trigger = os.path.join(out_dir, "trigger")
    if os.path.isdir(out_dir):
        open(trigger, "a").close()

    live = mcp.tool_json("read_live", {
        "endpoint": "live",
        "topics": ["/diag/system", "/diag/log", "/diag/event"],
        "duration_ms": 5000,
        "limit": 50,
        "min_level": "info",
    })
    assert live["endpoint"] == url
    assert {c["topic"] for c in live["channels"]} == {
        "/diag/system", "/diag/log", "/diag/event"
    }
    topics_seen = {m["topic"] for m in live["messages"]}
    assert "/diag/system" in topics_seen, topics_seen
    assert "/diag/log" in topics_seen, topics_seen
    assert live["truncated"] is True, live
    assert live["truncated_by"] in ("limit", "duration", "bytes"), live["truncated_by"]
    assert live["skipped_oversize"] == 0, live["skipped_oversize"]
    for message in live["messages"]:
        assert set(message) == {"channel_id", "topic", "log_time_ns", "payload"}, message
        jsonschema.validate(
            message["payload"], json.loads(by_topic[message["topic"]]["schema"])
        )

    limited = mcp.tool_json("read_live", {
        "endpoint": "live",
        "topics": ["/diag/system"],
        "duration_ms": 3000,
        "limit": 1,
    })
    assert len(limited["messages"]) == 1, limited
    assert limited["truncated"] is True and limited["truncated_by"] == "limit", limited

    bad = mcp.call_tool("read_live", {
        "endpoint": "live",
        "topics": ["/not/advertised"],
        "duration_ms": 200,
        "limit": 1,
    })
    bad_result = bad.get("result") or {}
    assert bad_result.get("isError") is True, bad
    bad_payload = json.loads(mcp.text(bad))
    assert bad_payload["error"]["code"] == "invalid_argument", bad_payload
    print("OK: live MCP 8 channels, bounded read, schema validation, limit, errors")
finally:
    stderr = mcp.close()
    if "Traceback" in stderr:
        print("FAIL: MCP stderr contained traceback:\n" + stderr[-1000:], file=sys.stderr)
        sys.exit(1)
PYEOF
then
    echo "FAIL: live MCP e2e python client"
    exit 1
fi

if grep -qE 'password=|token=' "$TMP/diag.log"; then
    echo "FAIL: credential-looking value in host-diag log"
    exit 1
fi
echo "PASS: e2e foxglove live mcp"
