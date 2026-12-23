#!/usr/bin/env bash
# e2e-prod-smoke.sh — R8 parameterized production smoke (container-build-rework B3.5)
#
# One script, mounted twice (CI PR leg always + all-gates --full). Isolated compose
# project + random admin password + shifted host ports so it never fights a live
# instance. Assertions go through the caddy 8080 entry (R16/R8 post-R11 redirect):
# /health, /admin + /voice content-discriminated, admin first-boot login, auth
# closed, device-provision atomic write, down->up persistence, MemLimit inspect.
#
# M3 0.2.0: PSK retired. Auth-closed is asserted from the generated server.yaml
# (no psk key, JWT secrets provisioned) + admin-login + device enrollment-token
# flow + "Server ready" boot marker.
#
# Prereq: the tree prod image present (docker/server/Dockerfile / `build image prod`).
# Env knobs (all optional): TAG MEDIASERVO_BRAND WEB_PORT AGENT_PORT SSH_PORT
#   SFU_PORT MEDIASERVO_SFU_ANNOUNCED_IP MEM_LIMIT.
set -euo pipefail
cd "$(dirname "$0")/.."

# Scratch inside the repo: host sandboxes sometimes mount /tmp read-only and
# mktemp would silently produce an empty path.
export TMPDIR="$(pwd)/.smoke-tmp"
mkdir -p "$TMPDIR"

BRAND="${MEDIASERVO_BRAND:-mediaservo}"
# Default tag = workspace version (C43/D303 single source) — never a literal that
# can go stale. Same extraction as mediaservo.sh `_ms_workspace_version`.
TAG="${TAG:-$(sed -n '/\[workspace.package\]/,/^\[/p' Cargo.toml | sed -n 's/^version *= *"\([^"]*\)".*/\1/p' | head -1)}"
[ -n "$TAG" ] || { echo "ERROR: cannot derive workspace version from Cargo.toml — pass TAG=<tag>" >&2; exit 2; }
IMAGE="$BRAND-server:$TAG"
PROJECT="smoke-$$-$RANDOM"
WEB_PORT="${WEB_PORT:-18080}"
AGENT_PORT="${AGENT_PORT:-19800}"
SSH_PORT="${SSH_PORT:-12222}"
SFU_PORT="${SFU_PORT:-21000}"
ANNOUNCED="${MEDIASERVO_SFU_ANNOUNCED_IP:-127.0.0.1}"
PASS="$(openssl rand -hex 12)"
TREE="/opt/$BRAND"

FAIL=0
note() { echo "== $1"; }
ok()   { echo "OK: $1"; }
bad()  { echo "FAIL: $1"; FAIL=1; }
CURL=(curl --noproxy '*' -s --max-time 5)

ENVF="$(mktemp)"
cat > "$ENVF" <<EOF
TAG=$TAG
MEDIASERVO_BRAND=$BRAND
MEDIASERVO_SFU_ANNOUNCED_IP=$ANNOUNCED
MEDIASERVO_ADMIN_PASSWORD=$PASS
SSH_PORT=$SSH_PORT
WEB_PORT=$WEB_PORT
AGENT_PORT=$AGENT_PORT
SFU_PORT=$SFU_PORT
EOF
COMPOSE=(docker compose -p "$PROJECT" -f docker-compose.yml --env-file "$ENVF")
cleanup() {
    "${COMPOSE[@]}" down -v --remove-orphans >/dev/null 2>&1 || true
    [ -n "${BADCOMPOSE:-}" ] && "${BADCOMPOSE[@]}" down -v --remove-orphans >/dev/null 2>&1 || true
    rm -f "$ENVF" "${BADENV:-}"
}
trap cleanup EXIT

docker image inspect "$IMAGE" >/dev/null 2>&1 || { echo "FAIL: image $IMAGE absent — build it first (docker/server/Dockerfile)"; exit 1; }

wait_health() {
    local h
    for _ in $(seq 1 24); do
        sleep 5
        h=$("${CURL[@]}" -o /dev/null -w '%{http_code}' "http://127.0.0.1:$WEB_PORT/health" 2>/dev/null || true)
        [ "$h" = 200 ] && return 0
    done
    return 1
}

note "up (isolated project $PROJECT, image $IMAGE)"
"${COMPOSE[@]}" up -d >/dev/null 2>&1
CID="$("${COMPOSE[@]}" ps -q server)"
[ -n "$CID" ] || { echo "FAIL: no server container"; exit 1; }

note "health via caddy 8080 entry"
wait_health && ok "/health = 200 (8080)" || bad "/health not ready"

note "content discrimination (/admin vs /voice vs /monitor through 8080)"
AT=$("${CURL[@]}" "http://127.0.0.1:$WEB_PORT/admin" | grep -oE '<title>[^<]*</title>' | head -1)
VT=$("${CURL[@]}" "http://127.0.0.1:$WEB_PORT/voice/" | grep -oE '<title>[^<]*</title>' | head -1)
MT=$("${CURL[@]}" "http://127.0.0.1:$WEB_PORT/monitor/" | grep -oE '<title>[^<]*</title>' | head -1)
[ "$AT" = "<title>MediaServo Admin</title>" ] && ok "/admin = $AT" || bad "/admin = '$AT'"
[ "$VT" = "<title>MediaServo Voice</title>" ] && ok "/voice = $VT" || bad "/voice = '$VT'"
[ "$MT" = "<title>MediaServo Monitor</title>" ] && ok "/monitor = $MT" || bad "/monitor = '$MT'"
DISTINCT=$(printf '%s\n' "$AT" "$VT" "$MT" | sort -u | grep -c .)
[ "$DISTINCT" = 3 ] && ok "three apps discriminated" || bad "apps NOT discriminated ($DISTINCT distinct titles)"

note "host-agent direct face (9800)"
N=$("${CURL[@]}" -o /dev/null -w '%{http_code}' "http://127.0.0.1:$AGENT_PORT/health")
[ "$N" = 200 ] && ok "9800 /health = 200" || bad "9800 = $N"

note "admin first-boot login"
login() { "${CURL[@]}" -X POST "http://127.0.0.1:$WEB_PORT/api/auth/login" -H 'Content-Type: application/json' -d "{\"username\":\"admin\",\"password\":\"$PASS\"}" | grep -oE '"token":"[^"]+"' | head -1; }
TOK="$(login)"
[ -n "$TOK" ] && ok "admin JWT issued" || bad "admin login failed"

note "0.2.0 auth closed (no PSK surface, JWT secrets) + boot marker"
if docker exec "$CID" sh -c "grep -q '^psk:' $TREE/etc/server.yaml"; then # gate-no-psk-allow: D1.3 retired-key absence guard
    bad "retired psk key present in server.yaml"
else
    ok "no psk key in server.yaml"
fi
docker exec "$CID" sh -c "grep -q 'jwt_secret:' $TREE/etc/server.yaml && grep -q 'admin_jwt_secret:' $TREE/etc/server.yaml" \
    && ok "JWT secrets provisioned" || bad "JWT secrets missing"
docker exec "$CID" sh -c "grep -q 'Server ready' $TREE/run/logs/*.out.log" && ok "run/logs Server ready marker" || bad "no Server ready log"

note "device identity: unauth 401 + enrollment-token provisioning (atomic write, no EBUSY fallback)"
UNAUTH=$("${CURL[@]}" -o /dev/null -w '%{http_code}' "http://127.0.0.1:$WEB_PORT/api/admin/devices")
[ "$UNAUTH" = 401 ] && ok "admin devices without token = 401" || bad "unauth devices = $UNAUTH"
if [ -n "$TOK" ]; then
    TOKEN="${TOK#\"token\":\"}"; TOKEN="${TOKEN%\"}"
    ENR=$("${CURL[@]}" -X POST "http://127.0.0.1:$WEB_PORT/api/admin/enrollment-tokens" \
        -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
        -d '{"count":1,"ttl_secs":3600,"label":"smoke"}')
    echo "$ENR" | grep -q '"token":"' && ok "enrollment token issued (one-time plaintext)" || bad "enrollment token issue failed: $ENR"
    echo "$ENR" | grep -q '"count":1' && ok "enrollment token count=1" || bad "enrollment count mismatch"
    ENRL=$("${CURL[@]}" "http://127.0.0.1:$WEB_PORT/api/admin/enrollment-tokens" -H "Authorization: Bearer $TOKEN")
    echo "$ENRL" | grep -q '"tokens"' && ok "enrollment list endpoint responds" || bad "enrollment list failed"
    if docker exec "$CID" sh -c "grep -q 'falling back to direct write' $TREE/run/logs/*.out.log" 2>/dev/null; then
        bad "atomic write fell back (EBUSY?)"
    else
        ok "provisioning without EBUSY fallback"
    fi
fi

note "resource limits inspect (R9/R13: MemLimit present, cpus absent)"
MEM=$(docker inspect "$CID" --format '{{.HostConfig.Memory}}')
NANO=$(docker inspect "$CID" --format '{{.HostConfig.NanoCpus}}')
[ "$MEM" -gt 0 ] 2>/dev/null && ok "MemLimit = $MEM bytes" || bad "MemLimit = $MEM"
[ "$NANO" = 0 ] && ok "cpus unset (NanoCpus=0, RTP bursts free)" || bad "NanoCpus = $NANO"

note "PID1 = oxmgr daemon run (R11), privilege-dropped"
P1=$(docker exec "$CID" sh -c 'tr "\0" " " < /proc/1/cmdline')
echo "$P1" | grep -q "oxmgr daemon run" && ok "PID1 = $P1" || bad "PID1 = $P1"

note "persistence (down -> up, same named volumes)"
docker exec "$CID" sh -c "grep -E '^(jwt_secret|admin_jwt_secret):' $TREE/etc/server.yaml" > "$ENVF.secrets-before"
"${COMPOSE[@]}" down >/dev/null 2>&1
"${COMPOSE[@]}" up -d >/dev/null 2>&1
CID="$("${COMPOSE[@]}" ps -q server)"
wait_health || bad "health after re-up"
TOK2="$(login)"
[ -n "$TOK2" ] && ok "admin login survives down->up" || bad "persistence login failed"
docker exec "$CID" sh -c "grep -E '^(jwt_secret|admin_jwt_secret):' $TREE/etc/server.yaml" > "$ENVF.secrets-after"
diff "$ENVF.secrets-before" "$ENVF.secrets-after" >/dev/null && ok "JWT secrets not regenerated (persisted)" || bad "JWT secrets regenerated"
rm -f "$ENVF.secrets-before" "$ENVF.secrets-after"

note "volume recreation (down -v -> up, isolated fixture) + env scrub"
"${COMPOSE[@]}" down -v --remove-orphans >/dev/null 2>&1
"${COMPOSE[@]}" up -d >/dev/null 2>&1
CID="$("${COMPOSE[@]}" ps -q server)"
wait_health || bad "health after volume recreate"
TOK3="$(login)"
[ -n "$TOK3" ] && ok "admin login works after volume recreation" || bad "login after recreate failed"
if docker exec "$CID" sh -c "grep -q '^psk:' $TREE/etc/server.yaml"; then # gate-no-psk-allow: D1.3 retired-key absence guard
    bad "retired psk key present after recreate"
else
    ok "no psk key after recreate"
fi
# positive control: the container CONFIG carries the var (docker inspect face);
# negative: the PID1 PROCESS env does not (entrypoint unset) — needs root.
docker inspect "$CID" --format '{{range .Config.Env}}{{println .}}{{end}}' | grep -q "^MEDIASERVO_ADMIN_PASSWORD=$PASS$" && ok "container config carries MEDIASERVO_ADMIN_PASSWORD (inspect face)" || bad "container config lost MEDIASERVO_ADMIN_PASSWORD"
docker exec -u 0 "$CID" sh -c '! grep -q MEDIASERVO_ADMIN_PASSWORD /proc/1/environ' && ok "MEDIASERVO_ADMIN_PASSWORD scrubbed from PID1 env" || bad "MEDIASERVO_ADMIN_PASSWORD visible in PID1 env"

note "graceful stop (STOPSIGNAL SIGINT baked)"
docker stop "$CID" >/dev/null 2>&1
EC=$(docker inspect "$CID" --format '{{.State.ExitCode}}')
[ "$EC" = 0 ] && ok "docker stop graceful exit = 0" || bad "stop exit = $EC"

echo
if [ "$FAIL" = 0 ]; then
    echo "PASS: prod smoke all green (project $PROJECT)"
else
    echo "FAIL: $FAIL checks failed"; exit 1
fi