#!/usr/bin/env bash
# M6 admin + monitor + live media Web UI gate: client vitest + lint/build + real
# browser Playwright against a real SFU server + lab host-legacy producer + Vite
# entries (cookie session/CSRF, seeded devices, live floor, wall/picker/restart).
# Prereq binaries: mediaservo-server (default SFU features, optionally admin-dashboard)
# and mediaservo-host --bin host-legacy. CI job: admin-ui (blocking).
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
export PATH="$ROOT/.pixi/envs/default/bin:$PATH"

ADMIN_PORT="${M6_ADMIN_PORT:-5173}"
MONITOR_PORT="${M6_MONITOR_PORT:-5176}"
API_PORT=9800
SERVER_BIN="${MEDIASERVO_SERVER_BIN:-$ROOT/target/debug/mediaservo-server}"
[ -x "$SERVER_BIN" ] || { echo "FAIL: server binary missing: $SERVER_BIN (build mediaservo-server first)"; exit 2; }
if ss -tln 2>/dev/null | grep -q ":$API_PORT "; then
    echo "FAIL: port $API_PORT is already in use"; exit 2
fi

LAB="$(mktemp -d "${TMPDIR:-/tmp}/ms-e2e-admin-ui.XXXXXX")"
SERVER_PID=""
HOST_PID=""
ADMIN_PID=""
MONITOR_PID=""
WEBHOOK_PID=""
cleanup() {
    for p in "$ADMIN_PID" "$MONITOR_PID"; do
        [ -n "$p" ] && kill -- -"$p" 2>/dev/null || true
    done
    if [ -f "$LAB/host.pid" ]; then kill "$(cat "$LAB/host.pid")" 2>/dev/null || true; fi
    [ -n "$HOST_PID" ] && kill "$HOST_PID" 2>/dev/null || true
    [ -n "$SERVER_PID" ] && kill "$SERVER_PID" 2>/dev/null || true
    [ -n "$WEBHOOK_PID" ] && kill "$WEBHOOK_PID" 2>/dev/null || true
    if [ "${KEEP_ADMIN_UI_LAB:-0}" != 1 ]; then rm -rf "$LAB"; else echo "lab kept at $LAB"; fi
}
trap cleanup EXIT

export PATH="$PWD/.pixi/envs/default/bin:$PATH"
echo "== client vitest + lint/build =="
(cd www && pnpm --filter @mediaservo/client test >/dev/null && pnpm --filter @mediaservo/client lint)
(cd www && pnpm --filter @mediaservo/admin lint && pnpm --filter @mediaservo/admin build >/dev/null)
(cd www && pnpm --filter @mediaservo/monitor lint && pnpm --filter @mediaservo/monitor build >/dev/null)

echo "== init server lab + dev accounts + device fixture =="
"$SERVER_BIN" init "$LAB" >/dev/null 2>&1 || true
python3 - "$LAB/etc/server.yaml" <<'PY'
import re, sys
p = sys.argv[1]
s = open(p).read()
s = re.sub(r'(?m)^(\s*host:\s*)["\']?0\.0\.0\.0["\']?', r'\1"127.0.0.1"', s)
if 'allow_dev_credentials:' not in s or re.search(r'(?m)^#\s*allow_dev_credentials:\s*true', s):
    s = re.sub(r'(?m)^#\s*allow_dev_credentials:\s*true', 'allow_dev_credentials: true', s)
if 'allow_dev_credentials: true' not in s:
    s += '\nallow_dev_credentials: true\n'
open(p, 'w').write(s)
PY
python3 - "$LAB/etc/accounts.yaml" <<'PY'
import hashlib, sys
def h(u, p): return "sha256:" + hashlib.sha256(f"{u}:{p}".encode()).hexdigest()
with open(sys.argv[1], "w") as f:
    f.write("accounts:\n")
    for u, p, r, veh in [
        ("admin", "admin123", "admin", []),
        ("dispatcher", "dispatch123", "dispatcher", []),
        ("operator", "operator123", "operator", ["ms-dev-vehicle"]),
        ("viewer", "viewer123", "viewer", ["ms-dev-vehicle"]),
    ]:
        f.write(f'  {u}:\n    password_hash: "{h(u, p)}"\n    role: {r}\n')
        if veh:
            f.write('    vehicles: ["' + '", "'.join(veh) + '"]\n')
PY
cat > "$LAB/etc/devices.yaml" <<'YAML'
devices:
  ms-dev-vehicle:
    public_key: "ed25519:A6EHv/POEL4dcN0Y50vAmWfk1jCbpQ1fHdyGZBJVMbg="
    name: "Dev Vehicle"
    status: approved
    labels:
      site: lab
  ms-retired-1:
    public_key: "ed25519:A6EHv/POEL4dcN0Y50vAmWfk1jCbpQ1fHdyGZBJVMbg="
    name: "Retired unit"
    status: revoked
  ms-dup-1:
    public_key: "ed25519:A6EHv/POEL4dcN0Y50vAmWfk1jCbpQ1fHdyGZBJVMbg="
    name: "Dev Vehicle"
    status: approved
YAML
# Expired enrollment token fixture (browser renders status=expired + disabled revoke).
cat > "$LAB/etc/enrollment.yaml" <<'ENRFIX'
schema_version: 1
tokens:
  deadbeef01:
    prefix: deadbeef01
    secret_hash: "fixture-expired-not-a-real-secret"
    created_at: 1
    expires_at: 2
    status: unused
    label: expired-fixture
ENRFIX
# Live SFU producer fixture: approved host identity + lab config (device_v2 Ed25519).
mkdir -p "$LAB/host/etc/link"
openssl genpkey -algorithm ED25519 -out "$LAB/host/etc/link/signing.pem" 2>/dev/null
chmod 600 "$LAB/host/etc/link/signing.pem"
HOST_VK="$(openssl pkey -in "$LAB/host/etc/link/signing.pem" -pubout -outform DER 2>/dev/null | tail -c 32 | base64 -w0)"
[ -n "$HOST_VK" ] || { echo "FAIL: could not derive host Ed25519 public key"; exit 1; }
python3 - "$LAB/etc/devices.yaml" "$HOST_VK" <<'DEVKEY'
import sys
p, vk = sys.argv[1], sys.argv[2]
s = open(p).read()
old = 'ed25519:A6EHv/POEL4dcN0Y50vAmWfk1jCbpQ1fHdyGZBJVMbg='
assert old in s
open(p, 'w').write(s.replace(old, f'ed25519:{vk}'))
DEVKEY
cat > "$LAB/host/identity.json" <<'JSON'
{"device_id":"ms-dev-vehicle","device_name":"Dev Vehicle"}
JSON
chmod 600 "$LAB/host/identity.json"
python3 - "$ROOT/crates/mediaservo-host/config/host.conf" "$LAB/host/etc/host.conf" <<'HOSTCFG'
import sys
s = open(sys.argv[1]).read()
s = s.replace('ws://localhost:9800/ws', 'ws://127.0.0.1:9800/ws')
s = s.replace('resolution: "1280x720"', 'resolution: "640x480"')
open(sys.argv[2], 'w').write(s)
HOSTCFG
HOST_CONFIG="$LAB/host/etc/host.conf"
export M6_HOST_CONFIG="$HOST_CONFIG"
chmod 600 "$LAB/etc/server.yaml" "$LAB/etc/accounts.yaml" "$LAB/etc/devices.yaml" "$LAB/etc/enrollment.yaml" 2>/dev/null || true

# Break-glass admin + one-time credential (browser success path, no local password).
BG_USER=bg-admin
MEDIASERVO_INSTANCE_DIR="$LAB" MEDIASERVO_BREAK_GLASS_PASSWORD='bg-pass-e2e-123' \
    "$SERVER_BIN" admin break-glass create --username "$BG_USER" >/dev/null 2>"$LAB/bg.log" \
    || { echo "FAIL: break-glass create failed"; cat "$LAB/bg.log"; exit 1; }
export M6_BREAK_GLASS_USER="$BG_USER"
M6_BREAK_GLASS_CREDENTIAL="$(MEDIASERVO_INSTANCE_DIR="$LAB" "$SERVER_BIN" admin break-glass credential --username "$BG_USER" --ttl 900 2>>"$LAB/bg.log")"
[ -n "$M6_BREAK_GLASS_CREDENTIAL" ] || { echo "FAIL: break-glass credential not issued"; cat "$LAB/bg.log"; exit 1; }
export M6_BREAK_GLASS_CREDENTIAL

# Local webhook sink proves the break-glass login emits an out-of-band alert.
cat > "$LAB/webhook.py" <<'WEBHOOK'
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer
class H(BaseHTTPRequestHandler):
    def do_POST(self):
        n = int(self.headers.get("content-length", "0"))
        body = self.rfile.read(n)
        with open(sys.argv[2], "ab") as f:
            f.write(body + b"\n")
        self.send_response(200)
        self.end_headers()
    def log_message(self, *a):
        pass
srv = HTTPServer(("127.0.0.1", 0), H)
with open(sys.argv[1], "w") as f:
    f.write(str(srv.server_port))
srv.serve_forever()
WEBHOOK
python3 "$LAB/webhook.py" "$LAB/webhook.port" "$LAB/webhook.log" >/dev/null 2>&1 &
WEBHOOK_PID=$!
for _ in $(seq 1 30); do [ -s "$LAB/webhook.port" ] && break; sleep 0.1; done
WEBHOOK_PORT="$(cat "$LAB/webhook.port" 2>/dev/null || true)"
[ -n "$WEBHOOK_PORT" ] || { echo "FAIL: break-glass webhook receiver not ready"; exit 1; }

start_server() {
    MEDIASERVO_ALLOW_DEV_CREDENTIALS=1 MEDIASERVO_BREAK_GLASS_WEBHOOK_URL="http://127.0.0.1:$WEBHOOK_PORT/hook" \
        MEDIASERVO_FLOOR_ENABLED=1 MEDIASERVO_FLOOR_ROOMS="talk-alpha,talk-charlie,talk-bravo,talk-tst" \
        "$SERVER_BIN" run --config "$LAB/etc/server.yaml" >"$LAB/server.log" 2>&1 &
    SERVER_PID=$!
    UP=0
    for _ in $(seq 1 60); do
        if curl --noproxy '*' -sf --max-time 2 "http://127.0.0.1:$API_PORT/health" >/dev/null 2>&1; then UP=1; break; fi
        sleep 0.5
    done
    if [ "$UP" != 1 ]; then echo "FAIL: server not ready"; tail -40 "$LAB/server.log"; exit 1; fi
}
start_host() {
    local host_bin="$ROOT/target/debug/host-legacy"
    [ -x "$host_bin" ] || { echo "FAIL: host binary missing: $host_bin (cargo build -p mediaservo-host --bin host-legacy)"; exit 2; }
    RUST_LOG=info "$host_bin" --config "$HOST_CONFIG" >"$LAB/host.log" 2>&1 &
    HOST_PID=$!
    echo "$HOST_PID" > "$LAB/host.pid"
    export M6_HOST_PIDFILE="$LAB/host.pid"
    local token rooms
    token="$(curl --noproxy '*' -s --max-time 5 -X POST "http://127.0.0.1:$API_PORT/api/auth/login" \
        -H 'Content-Type: application/json' \
        -d '{"username":"admin","password":"admin123","client":"sdk"}' \
        | python3 -c 'import sys,json; print(json.load(sys.stdin).get("token",""))' 2>/dev/null || true)"
    [ -n "$token" ] || { echo "FAIL: start_host SDK login failed"; exit 1; }
    export M6_LIVE_ADMIN_TOKEN="$token"
    for _ in $(seq 1 30); do
        rooms="$(curl --noproxy '*' -s --max-time 3 -H "Authorization: Bearer $token" \
            "http://127.0.0.1:$API_PORT/api/admin/sfu/rooms" 2>/dev/null || true)"
        if printf '%s' "$rooms" | grep -q '"producers":[1-9]'; then
            echo "host producer ready: ms-dev-vehicle (test-room)"
            return 0
        fi
        sleep 1
    done
    echo "FAIL: host producer not ready"; tail -30 "$LAB/host.log" 2>/dev/null || true; exit 1
}
echo "== start server on 127.0.0.1:$API_PORT =="
start_server
start_host

echo "== start admin vite :$ADMIN_PORT + monitor vite :$MONITOR_PORT =="
setsid bash -c "cd www/apps/admin && exec pnpm exec vite --host 0.0.0.0 --port '$ADMIN_PORT' --strictPort" >"$LAB/admin-vite.log" 2>&1 &
ADMIN_PID=$!
setsid bash -c "cd www/apps/monitor && exec pnpm exec vite --host 0.0.0.0 --port '$MONITOR_PORT' --strictPort" >"$LAB/monitor-vite.log" 2>&1 &
MONITOR_PID=$!
for pair in "$ADMIN_PORT:admin" "$MONITOR_PORT:monitor"; do
    port="${pair%%:*}"; name="${pair##*:}"
    ready=0
    for _ in $(seq 1 60); do
        if curl --noproxy '*' -sf --max-time 2 "http://127.0.0.1:$port/" >/dev/null 2>&1; then ready=1; break; fi
        sleep 0.3
    done
    [ "$ready" = 1 ] || { echo "FAIL: $name vite not ready"; tail -30 "$LAB/$name-vite.log"; exit 1; }
done

echo "== Playwright admin M6 suite =="
(cd www/apps/admin && M6_ADMIN_URL="http://localhost:$ADMIN_PORT" pnpm exec playwright test \
    login.spec.ts m6.spec.ts admin.spec.ts accounts.spec.ts apikeys.spec.ts devices.spec.ts \
    diagnostics.spec.ts evidence.spec.ts roles.spec.ts roles-dispatcher.spec.ts roles-operator.spec.ts \
    nav-collapse.spec.ts shell-monitor.spec.ts sfu.spec.ts restart-heal.spec.ts \
    vehicle-live.spec.ts vehicle-content.spec.ts vehicle-metrics.spec.ts --workers=1 --reporter=line)

for _ in $(seq 1 25); do grep -q 'break_glass_login' "$LAB/webhook.log" 2>/dev/null && break; sleep 0.2; done
grep -q 'break_glass_login' "$LAB/webhook.log" 2>/dev/null || {
    echo "FAIL: break-glass alert webhook not received"; cat "$LAB/webhook.log" 2>/dev/null || true; exit 1;
}
echo "break-glass alert webhook received"

echo "== restart server (fresh rate-limit buckets) for monitor suite =="
kill "$HOST_PID" 2>/dev/null || true
wait "$HOST_PID" 2>/dev/null || true
if [ -f "$LAB/host.pid" ]; then kill "$(cat "$LAB/host.pid")" 2>/dev/null || true; fi
kill "$SERVER_PID" 2>/dev/null || true
wait "$SERVER_PID" 2>/dev/null || true
sleep 1
start_server
start_host

echo "== Playwright live intercom suite (real floor + SFU audio via vite entry) =="
# M12 playback-clock assertion needs a real audio output device (headless Chromium
# keeps the remote <audio> currentTime at 0); it stays in the live config for
# desktop/CI-with-audio runs, while the lab gate covers the other 19 real-state tests.
(cd www/apps/admin && M6_LIVE_URL="http://localhost:$ADMIN_PORT" pnpm exec playwright test \
    --config playwright.live.config.ts --grep-invert "M12 audio actually flows")

echo "== Playwright monitor M6 suite =="
(cd www/apps/monitor && M6_MONITOR_URL="http://localhost:$MONITOR_PORT" pnpm exec playwright test \
    guard.spec.ts shell.spec.ts demo.spec.ts elastic.spec.ts layout-gallery.spec.ts pixel-align.spec.ts \
    responsive-matrix.spec.ts stagebar-metrics.spec.ts stats-card.spec.ts tile-chrome.spec.ts toolbar-icons.spec.ts \
    rail.spec.ts zoom-stats.spec.ts wall-regression.spec.ts wall-style.spec.ts wall.spec.ts picker.spec.ts \
    alert.spec.ts finishing.spec.ts --reporter=line)

echo "== ui-conformance (dual screenshots + diff ledger, CRITICAL=0 blocking) =="
if [ -d "$ROOT/../../docs/plans/auth-unification/evidence" ]; then
    CONF_OUT="${UI_CONFORMANCE_OUT:-$ROOT/../../docs/plans/auth-unification/evidence/ui-conformance}"
else
    CONF_OUT="${UI_CONFORMANCE_OUT:-$LAB/ui-conformance}"
fi
mkdir -p "$CONF_OUT"
rm -f "$CONF_OUT"/report-*.json "$CONF_OUT"/*.png
(cd www/apps/admin && VISUAL_INSHELL=1 node ../../scripts/ui-conformance.mjs --page monitor --mode real \
    --app "http://localhost:$ADMIN_PORT" --out "$CONF_OUT") >/dev/null
(cd www/apps/admin && node ../../scripts/ui-conformance.mjs --page bundles \
    --app "http://localhost:$ADMIN_PORT" --auth .auth/admin.json --out "$CONF_OUT") >/dev/null
python3 - "$CONF_OUT" <<'CHECK'
import glob, json, sys
out = sys.argv[1]
reports = sorted(glob.glob(out + "/report-*.json"))
if len(reports) < 2:
    print(f"FAIL: ui-conformance reports missing in {out} (got {len(reports)})")
    sys.exit(1)
bad = []
for f in reports:
    d = json.load(open(f))
    for l in d.get("layoutLedger", []):
        if l.get("critical"):
            bad.append(f"{f.rsplit('/', 1)[-1]}:{l['region']}")
if bad:
    print("FAIL: ui-conformance CRITICAL layout diffs: " + ", ".join(bad))
    sys.exit(1)
print(f"ui-conformance CRITICAL=0 ({len(reports)} reports)")
CHECK

echo "ADMIN UI E2E PASS"
