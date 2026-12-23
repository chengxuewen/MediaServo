#!/usr/bin/env bash
# M6 admin + monitor Web UI gate: client vitest + lint/build + real browser Playwright
# against a real server (cookie session + CSRF, seeded devices fixture).
# CI job: admin-ui (blocking). Local: bash scripts/e2e-admin-ui.sh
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
ADMIN_PID=""
MONITOR_PID=""
cleanup() {
    for p in "$ADMIN_PID" "$MONITOR_PID"; do
        [ -n "$p" ] && kill -- -"$p" 2>/dev/null || true
    done
    [ -n "$SERVER_PID" ] && kill "$SERVER_PID" 2>/dev/null || true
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
chmod 600 "$LAB/etc/server.yaml" "$LAB/etc/accounts.yaml" "$LAB/etc/devices.yaml" 2>/dev/null || true

start_server() {
    MEDIASERVO_ALLOW_DEV_CREDENTIALS=1 "$SERVER_BIN" run --config "$LAB/etc/server.yaml" >"$LAB/server.log" 2>&1 &
    SERVER_PID=$!
    UP=0
    for _ in $(seq 1 60); do
        if curl --noproxy '*' -sf --max-time 2 "http://127.0.0.1:$API_PORT/health" >/dev/null 2>&1; then UP=1; break; fi
        sleep 0.5
    done
    if [ "$UP" != 1 ]; then echo "FAIL: server not ready"; tail -40 "$LAB/server.log"; exit 1; fi
}
echo "== start server on 127.0.0.1:$API_PORT =="
start_server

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
    nav-collapse.spec.ts shell-monitor.spec.ts --reporter=line)

echo "== restart server (fresh rate-limit buckets) for monitor suite =="
kill "$SERVER_PID" 2>/dev/null || true
wait "$SERVER_PID" 2>/dev/null || true
sleep 1
start_server

echo "== Playwright monitor M6 suite =="
(cd www/apps/monitor && M6_MONITOR_URL="http://localhost:$MONITOR_PORT" pnpm exec playwright test \
    guard.spec.ts shell.spec.ts --reporter=line)

echo "== ui-conformance (dual screenshots + diff ledger) =="
CONF_OUT="${UI_CONFORMANCE_OUT:-$ROOT/../../docs/plans/auth-unification/evidence/ui-conformance}"
if [ -d "$ROOT/../../docs/plans/auth-unification/evidence" ]; then
    mkdir -p "$CONF_OUT"
    (cd www/apps/admin && VISUAL_INSHELL=1 node ../../scripts/ui-conformance.mjs --page monitor --mode real \
        --app "http://localhost:$ADMIN_PORT" --out "$CONF_OUT") >/dev/null || echo "WARN: monitor ui-conformance ledger failed"
    (cd www/apps/admin && node ../../scripts/ui-conformance.mjs --page bundles \
        --app "http://localhost:$ADMIN_PORT" --auth .auth/admin.json --out "$CONF_OUT") >/dev/null || echo "WARN: bundles ui-conformance ledger failed"
    ls "$CONF_OUT" | head -20
else
    echo "SKIP: parent evidence dir not colocated"
fi

echo "ADMIN UI E2E PASS"
