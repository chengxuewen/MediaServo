#!/usr/bin/env bash
# M4 OIDC dev-provider e2e: real Keycloak (compose profile oidc-dev) + real server.
# Covers: discovery/roles mapping (admin/viewer/operator), no-role fail-closed,
# local password login disabled, capabilities health, RP-initiated logout redirect.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
export PATH="$HOME/.pixi/bin:$PATH"

OIDC_DEV_PORT="${OIDC_DEV_PORT:-18089}"
WEB_PORT=9801
CLIENT_SECRET="mediaservo-oidc-dev-secret"
PROJECT="msrtc-oidc-dev-$$"
SERVER_BIN="${MEDIASERVO_SERVER_BIN:-$ROOT/target/debug/mediaservo-server}"
LAB="$(mktemp -d "${TMPDIR:-/tmp}/msrtc-oidc-dev.XXXXXX")"
ENVF="$LAB/oidc-dev.env"
SERVER_PID=""

cleanup() {
    RC=$?
    if [ -n "$SERVER_PID" ]; then
        kill "$SERVER_PID" 2>/dev/null || true
        wait "$SERVER_PID" 2>/dev/null || true
    fi
    if [ "$RC" != 0 ] && [ "${KEEP_OIDC_LAB:-0}" != 1 ] && [ -f "$LAB/server.log" ]; then
        echo "-- server.log (oidc lines) --"
        grep -i "oidc" "$LAB/server.log" | tail -15
        echo "-- server.log (tail) --"
        tail -8 "$LAB/server.log"
    fi
    docker compose -p "$PROJECT" -f "$ROOT/docker-compose.yml" --env-file "$ENVF" \
        --profile oidc-dev down -v --remove-orphans >/dev/null 2>&1 || true
    if [ "${KEEP_OIDC_LAB:-0}" != 1 ]; then
        rm -rf "$LAB"
    else
        echo "lab kept at $LAB"
    fi
}
trap cleanup EXIT

[ -x "$SERVER_BIN" ] || { echo "FAIL: server binary missing: $SERVER_BIN (cargo build -p mediaservo-server --no-default-features)"; exit 2; }
if ss -tln 2>/dev/null | grep -q ":$WEB_PORT "; then
    echo "FAIL: port $WEB_PORT is already in use (OIDC redirect_uri is fixed to $WEB_PORT)"; exit 2
fi

cat > "$ENVF" <<EOF
TAG=oidc-dev
MEDIASERVO_SFU_ANNOUNCED_IP=127.0.0.1
MEDIASERVO_ADMIN_PASSWORD=unused-local-login-disabled
SSH_PORT=2222
OIDC_DEV_PORT=$OIDC_DEV_PORT
OIDC_DEV_ADMIN_PASSWORD=oidc-dev-admin-pass
EOF

echo "== start Keycloak (compose profile oidc-dev, 127.0.0.1:$OIDC_DEV_PORT) =="
docker compose -p "$PROJECT" -f "$ROOT/docker-compose.yml" --env-file "$ENVF" \
    --profile oidc-dev up -d keycloak >/dev/null

DISCOVERY="http://127.0.0.1:$OIDC_DEV_PORT/realms/msrtc/.well-known/openid-configuration"
READY=0
for _ in $(seq 1 90); do
    if curl --noproxy '*' -sf --max-time 3 "$DISCOVERY" >/dev/null 2>&1; then READY=1; break; fi
    sleep 2
done
if [ "$READY" != 1 ]; then
    echo "FAIL: Keycloak did not become ready"
    docker compose -p "$PROJECT" -f "$ROOT/docker-compose.yml" --env-file "$ENVF" --profile oidc-dev logs keycloak 2>&1 | tail -40
    exit 1
fi
echo "OK: Keycloak discovery ready"

echo "== init server lab + oidc.yaml =="
"$SERVER_BIN" init "$LAB" >/dev/null 2>&1 || { echo "FAIL: mediaservo-server init"; exit 1; }
python3 - "$LAB/etc/server.yaml" <<'PY'
import re, sys
p = sys.argv[1]
s = open(p).read()
s = re.sub(r'(?m)^(\s*host:\s*)["\']?0\.0\.0\.0["\']?', r'\1"127.0.0.1"', s)
s = s.replace('port: 9800', 'port: 9801', 1)
open(p, 'w').write(s)
PY
cat > "$LAB/etc/oidc.yaml" <<YAML
schema_version: 1
provider_id: "keycloak-dev"
issuer: "http://127.0.0.1:${OIDC_DEV_PORT}/realms/msrtc"
client_id: "mediaservo-backend"
client_secret_env: "MEDIASERVO_OIDC_CLIENT_SECRET"
redirect_uri: "http://127.0.0.1:${WEB_PORT}/api/auth/oidc/callback"
post_logout_redirect_uris: ["http://127.0.0.1:${WEB_PORT}/admin/login"]
scopes: ["openid", "profile"]
clock_skew_secs: 60
allow_insecure_loopback_http: true
access_token:
  format: "jwt"
  expected_audience: "mediaservo-api"
  allowed_algs: ["RS256", "ES256"]
claims_mapping:
  roles:
    - { claim: "ms_roles", kind: array }
    - claim: "realm_access.roles"
      kind: array
      ignore_values: ["offline_access", "uma_authorization", "default-roles-msrtc"]
  role_values:
    "ms-viewer": "viewer"
    "ms-operator": "operator"
    "ms-admin": "admin"
    "ms-dispatcher": "dispatcher"
  device_scope:
    claim: "ms_device_scope"
    kind: array
    optional: true
    item_pattern: "^[A-Za-z0-9._:-]{1,64}$"
backchannel_logout: { supported: true, uri: "/api/auth/backchannel-logout" }
YAML

echo "== start server on 127.0.0.1:$WEB_PORT =="
MEDIASERVO_OIDC_CLIENT_SECRET="$CLIENT_SECRET" \
    "$SERVER_BIN" run --config "$LAB/etc/server.yaml" >"$LAB/server.log" 2>&1 &
SERVER_PID=$!
UP=0
for _ in $(seq 1 40); do
    if curl --noproxy '*' -sf --max-time 2 "http://127.0.0.1:$WEB_PORT/health" >/dev/null 2>&1; then UP=1; break; fi
    sleep 0.5
done
if [ "$UP" != 1 ]; then
    echo "FAIL: server not ready"; tail -40 "$LAB/server.log"; exit 1
fi

echo "== browser-style OIDC flow against real Keycloak =="
python3 - "$WEB_PORT" "$OIDC_DEV_PORT" <<'PY'
import http.client, json, re, sys, urllib.error, urllib.parse, urllib.request
from http.cookiejar import CookieJar, DefaultCookiePolicy
from html.parser import HTMLParser

class LoopbackCookiePolicy(DefaultCookiePolicy):
    # Keycloak marks its cookies Secure even on the dev http endpoint; browsers
    # treat loopback as a secure context, Python's CookieJar does not.
    def return_ok_secure(self, cookie, request):
        host = (request.host or "").split(":")[0].strip("[]")
        if cookie.secure and request.type == "http" and host in ("127.0.0.1", "localhost", "::1"):
            return True
        return super().return_ok_secure(cookie, request)

WEB = int(sys.argv[1])
KC = int(sys.argv[2])
BASE = f"http://127.0.0.1:{WEB}"
ISSUER = f"http://127.0.0.1:{KC}/realms/msrtc"

class NoProxy(urllib.request.ProxyHandler):
    def __init__(self):
        super().__init__({})

def opener():
    jar = CookieJar(policy=LoopbackCookiePolicy())
    op = urllib.request.build_opener(NoProxy(), urllib.request.HTTPCookieProcessor(jar))
    op.addheaders = [("User-Agent", "msrtc-oidc-e2e")]
    return op, jar

class LoginForm(HTMLParser):
    def __init__(self):
        super().__init__()
        self.action = None
        self.inputs = {}
        self.in_form = False
    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form" and a.get("id") == "kc-form-login":
            self.action = a.get("action")
            self.in_form = True
        elif tag == "input" and self.in_form and a.get("name"):
            self.inputs[a["name"]] = a.get("value", "")
    def handle_endtag(self, tag):
        if tag == "form":
            self.in_form = False

def parse_form(html):
    p = LoginForm()
    p.feed(html)
    assert p.action, "Keycloak login form action not found"
    return p.action, p.inputs

def login(username, password):
    op, jar = opener()
    url = BASE + "/api/auth/oidc/login?return_to=/api/auth/session"
    try:
        resp = op.open(url, timeout=20)
    except urllib.error.HTTPError as e:
        return e, jar, None
    html = resp.read().decode()
    action, fields = parse_form(html)
    fields["username"] = username
    fields["password"] = password
    data = urllib.parse.urlencode(fields).encode()
    req = urllib.request.Request(action, data=data, method="POST")
    try:
        resp2 = op.open(req, timeout=20)
    except urllib.error.HTTPError as e:
        err_body = ""
        try:
            err_body = e.read().decode(errors="replace")
        except Exception:
            pass
        return e, jar, err_body
    body = resp2.read().decode()
    return resp2, jar, body

# 1) capabilities before any login: oidc local-disabled schema
with opener()[0].open(BASE + "/api/auth/capabilities", timeout=10) as r:
    cap = json.loads(r.read())
assert cap["schema_version"] == 1 and cap["provider_id"] == "keycloak-dev", cap
assert cap["auth_mode"] == "oidc", cap
print("OK: capabilities oidc schema")

# 2) admin login through real Keycloak -> callback -> session
r, jar, body = login("admin", "msrtc-dev-pass")
assert r.status == 200, f"admin login status {r.status} body={body}"
sess = json.loads(body)
assert sess["auth_mode"] == "oidc", sess
assert sess["role"] == "admin", sess
assert sess.get("username"), sess
print("OK: admin OIDC login -> local session (role=admin)")

# 3) viewer login with device_scope
r, jar_v, body_v = login("viewer", "msrtc-dev-pass")
assert r.status == 200, f"viewer login status {r.status} body={body_v}"
sv = json.loads(body_v)
assert sv["role"] == "viewer" and sv["vehicles"] == ["v1"], sv
print("OK: viewer OIDC login (role=viewer, vehicles=[v1])")

# 4) no-ms_roles user: Keycloak default roles only -> callback 400 fail-closed
r, _, _ = login("noroles", "msrtc-dev-pass")
assert r.code == 400, f"noroles must fail closed at callback, got {r.code}"
print("OK: no-role user rejected (fail-closed)")

# 5) capabilities now health=reachable / source=live
with opener()[0].open(BASE + "/api/auth/capabilities", timeout=10) as r:
    cap = json.loads(r.read())
assert cap["health"] == "reachable" and cap["source"] == "live", cap
print("OK: capabilities health=reachable source=live")

# 6) local password login disabled in OIDC mode
req = urllib.request.Request(
    BASE + "/api/auth/login",
    data=json.dumps({"username": "admin", "password": "x"}).encode(),
    headers={"Content-Type": "application/json"},
    method="POST",
)
try:
    opener()[0].open(req, timeout=10)
    raise AssertionError("local login must be disabled in oidc mode")
except urllib.error.HTTPError as e:
    assert e.code == 403, e.code
print("OK: local password login 403 in OIDC mode")

# 7) RP-initiated logout redirect + local session revoked (raw http.client to inspect 303)
cookie = None
for c in jar:
    if c.name in ("ms_session_dev", "__Host-ms_session"):
        cookie = f"{c.name}={c.value}"
assert cookie, list(c.name for c in jar)
conn = http.client.HTTPConnection("127.0.0.1", WEB, timeout=10)
conn.request("GET", "/api/auth/oidc/logout", headers={"Cookie": cookie})
resp = conn.getresponse()
loc = resp.getheader("Location") or ""
resp.read()
assert resp.status in (302, 303), resp.status
assert loc.startswith(ISSUER + "/protocol/openid-connect/logout"), loc
assert "id_token_hint=" in loc and "state=" in loc, loc
conn.close()
conn = http.client.HTTPConnection("127.0.0.1", WEB, timeout=10)
conn.request("GET", "/api/auth/session", headers={"Cookie": cookie})
resp = conn.getresponse()
resp.read()
assert resp.status == 401, resp.status
conn.close()
print("OK: RP-initiated logout redirect + session revoked")
PY

echo "== real browser OIDC flow (Chromium against real Keycloak) =="
node "$ROOT/www/scripts/oidc-real-browser.mjs" "$WEB_PORT" "$OIDC_DEV_PORT" admin msrtc-dev-pass

# N3: real Keycloak client without the audience mapper must fail closed at callback.
echo "== N3 negative: real Keycloak client without audience mapper =="
kill "$SERVER_PID" 2>/dev/null || true
wait "$SERVER_PID" 2>/dev/null || true
python3 - "$LAB/etc/oidc.yaml" <<'PY'
import sys
p = sys.argv[1]
s = open(p).read()
assert 'client_id: "mediaservo-backend"' in s
open(p, 'w').write(s.replace('client_id: "mediaservo-backend"', 'client_id: "mediaservo-backend-noaud"', 1))
PY
MEDIASERVO_OIDC_CLIENT_SECRET="$CLIENT_SECRET" \
    "$SERVER_BIN" run --config "$LAB/etc/server.yaml" >"$LAB/server-noaud.log" 2>&1 &
SERVER_PID=$!
UP=0
for _ in $(seq 1 40); do
    if curl --noproxy '*' -sf --max-time 2 "http://127.0.0.1:$WEB_PORT/health" >/dev/null 2>&1; then UP=1; break; fi
    sleep 0.5
done
if [ "$UP" != 1 ]; then
    echo "FAIL: noaud server not ready"; tail -40 "$LAB/server-noaud.log"; exit 1
fi
python3 - "$WEB_PORT" <<'PY'
import sys, urllib.error, urllib.parse, urllib.request
from http.cookiejar import CookieJar, DefaultCookiePolicy
from html.parser import HTMLParser

class LoopbackCookiePolicy(DefaultCookiePolicy):
    def return_ok_secure(self, cookie, request):
        host = (request.host or "").split(":")[0].strip("[]")
        if cookie.secure and request.type == "http" and host in ("127.0.0.1", "localhost", "::1"):
            return True
        return super().return_ok_secure(cookie, request)

class NoProxy(urllib.request.ProxyHandler):
    def __init__(self):
        super().__init__({})

class LoginForm(HTMLParser):
    def __init__(self):
        super().__init__()
        self.action = None
        self.inputs = {}
        self.in_form = False
    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form" and a.get("id") == "kc-form-login":
            self.action = a.get("action")
            self.in_form = True
        elif tag == "input" and self.in_form and a.get("name"):
            self.inputs[a["name"]] = a.get("value", "")
    def handle_endtag(self, tag):
        if tag == "form":
            self.in_form = False

base = f"http://127.0.0.1:{int(sys.argv[1])}"
jar = CookieJar(policy=LoopbackCookiePolicy())
op = urllib.request.build_opener(NoProxy(), urllib.request.HTTPCookieProcessor(jar))
op.addheaders = [("User-Agent", "msrtc-oidc-noaud-e2e")]
resp = op.open(base + "/api/auth/oidc/login?return_to=/api/auth/session", timeout=20)
html = resp.read().decode()
form = LoginForm(); form.feed(html)
assert form.action, "Keycloak login form action not found"
form.inputs["username"] = "admin"; form.inputs["password"] = "msrtc-dev-pass"
req = urllib.request.Request(form.action, data=urllib.parse.urlencode(form.inputs).encode(), method="POST")
try:
    r = op.open(req, timeout=20)
    raise AssertionError(f"missing audience must fail closed, got HTTP {r.status}")
except urllib.error.HTTPError as e:
    assert e.code == 400, f"missing audience must fail at callback with 400, got {e.code}"
print("OK: missing-audience token rejected (callback 400)")
PY
grep -Eq "oidc token: missing/invalid aud|expected audience missing" "$LAB/server-noaud.log" || {
    echo "FAIL: callback rejection was not the audience check"; tail -20 "$LAB/server-noaud.log"; exit 1
}
echo "OK: N3 real Keycloak missing-audience negative rejected (fail-closed)"
echo "OIDC DEV E2E PASS"
