#!/bin/bash
# R18 load-test server setup: host networking (reliable WebRTC ICE, no docker NAT)
# + pre-seeded server.yaml (init first-writer-wins skips it) on ports that avoid
# the live dev stack (listen 19800 / SFU 21000 / web 18080). Mints an admin JWT
# and writes it to r18-jwt.txt next to this script for the driver (0.2.0).
#
# Usage: IMAGE=<brand>-server:<ver> bash setup-server.sh   (default: workspace version)
set -e
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
# Default = workspace version (D303 single source) — a stale pin here would point
# at a build that no longer exists.
IMAGE="${IMAGE:-msrtc-server:$(sed -n '/\[workspace.package\]/,/^\[/p' "$REPO_ROOT/Cargo.toml" | sed -n 's/^version *= *"\([^"]*\)".*/\1/p' | head -1)}"
[ -n "${IMAGE##*:}" ] || { echo "FAIL: cannot derive the version from $REPO_ROOT/Cargo.toml — pass IMAGE=<brand>-server:<ver>" >&2; exit 1; }
NAME="${NAME:-msrtc-r18}"
VOL="${NAME}-etc"
JWT=$(openssl rand -hex 32)
docker rm -f "$NAME" >/dev/null 2>&1 || true
docker volume rm "$VOL" >/dev/null 2>&1 || true
docker volume create "$VOL" >/dev/null
# Brand-agnostic tree (0.1.3 = /opt/msrtc, 0.1.4 default brand = /opt/mediaservo):
# pre-seeding the wrong path lets `init` generate defaults (listen 9800) and collide with a live stack.
TREE="$(docker run --rm --entrypoint sh "$IMAGE" -c 'for d in /opt/*/; do [ -x "${d}bin/$(basename "$d")-server" ] && echo "${d%/}" && exit 0; done; exit 1' || true)"
[ -n "$TREE" ] || { echo "FAIL: cannot locate the server tree inside $IMAGE"; exit 1; }
echo "tree=$TREE"
docker run --rm -v "$VOL:$TREE/etc" -e JWT="$JWT" -e TREE="$TREE" --entrypoint sh "$IMAGE" -c '
cat > "$TREE/etc/server.yaml" <<EOF
version: 1
listen:
  host: "0.0.0.0"
  port: 19800
room_capacity: 50
rate_limit: 10000
consumer_limit_per_stream: 50
jwt_secret: "$JWT"
admin_jwt_secret: "$JWT"
devices_file: "devices.yaml"
accounts_file: "accounts.yaml"
sfu:
  port: 21000
  announced_ips:
    - "127.0.0.1"
web:
  port: 18080
EOF
chown 1000:1000 "$TREE/etc/server.yaml"; chmod 600 "$TREE/etc/server.yaml"'
docker run -d --name "$NAME" --network host \
  ${DOCKER_CPUS:+--cpus=$DOCKER_CPUS} ${DOCKER_MEM:+--memory=$DOCKER_MEM} \
  -e MEDIASERVO_SFU_ANNOUNCED_IP=127.0.0.1 -e MEDIASERVO_SFU_PORT=21000 \
  -e MEDIASERVO_ADMIN_PASSWORD=r18-load-pass -e RUST_LOG=info \
  -v "$VOL:$TREE/etc" "$IMAGE" >/dev/null
for i in $(seq 1 24); do sleep 5; H=$(curl --noproxy '*' -s -o /dev/null -w '%{http_code}' --max-time 4 http://127.0.0.1:18080/health 2>/dev/null||true); [ "$H" = 200 ] && break; done
[ "$H" = 200 ] || { echo "FAIL: server not healthy"; exit 1; }
TOKEN=$(curl --noproxy '*' -sf -X POST http://127.0.0.1:18080/api/auth/login \
  -H 'Content-Type: application/json' -d '{"username":"admin","password":"r18-load-pass"}' \
  | python3 -c 'import json,sys; print(json.load(sys.stdin).get("token",""))' 2>/dev/null || true)
[ -n "$TOKEN" ] || { echo "FAIL: cannot mint admin JWT"; exit 1; }
echo "$TOKEN" > "$SCRIPT_DIR/r18-jwt.txt"
echo "health=$H container=$NAME WS=ws://127.0.0.1:19800/ws JWT_FILE=$SCRIPT_DIR/r18-jwt.txt"