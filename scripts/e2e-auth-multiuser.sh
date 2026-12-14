#!/usr/bin/env bash
# e2e-auth-multiuser — cross-user local-auth matrix in Docker (PLAN ruling 29).
#
# Cases (inside one container):
#   root server + shared group: ros (member) allowed; other (not member) denied;
#                               ros with a role not in policy denied
#   non-root server (ms):       same-uid ms allowed; ros denied (socket 0600)
#   ACL (when setfacl exists):  other user granted connect via ACL
# SKIPs loudly when Docker is unavailable.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
FAIL=0
NOTE() { printf '\n== %s ==\n' "$*"; }
FAIL_MSG() { echo "FAIL: $*"; FAIL=1; }

command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1 || {
    echo "SKIP: Docker unavailable — cross-user matrix not executed (ruling 29 requires Docker)"
    exit 0
}

SDK=${SDK_DIR:-$ROOT/out/bindings}
[ -d "$SDK/include/mediaservo" ] || { echo "FAIL: $SDK missing — run build bindings first" >&2; exit 2; }
bash "$ROOT/scripts/check-bindings-fresh.sh" --sdk "$SDK" || exit 2
TMP=$(mktemp -d "${TMPDIR:-/tmp}/authmu.XXXXXX")
cleanup() { docker image rm -f mediaservo-auth-test >/dev/null 2>&1 || true; rm -rf "$TMP"; }
trap cleanup EXIT

NOTE "build server + probe + keys"
cargo build -q -p mediaservo-link --bin framebus_auth_server || { echo "FAIL: auth server build" >&2; exit 1; }
SERVER="$ROOT/target/debug/framebus_auth_server"
cc -std=c11 -O2 -Wall -Wextra -Werror -I "$SDK/include" \
    "$ROOT/crates/mediaservo-link/tests/compat/auth_probe.c" \
    -L "$SDK/lib" -lmediaservo_link -o "$TMP/auth_probe" || { echo "FAIL: probe build" >&2; exit 1; }
"$ROOT/target/debug/mediaservo-host" init "$TMP/inst" >/dev/null 2>&1 || { echo "FAIL: host init" >&2; exit 1; }
cp "$TMP/inst/etc/link/signing.pem" "$TMP/inst/etc/link/signing.pub" "$TMP/"
cp "$SERVER" "$TMP/framebus_auth_server"

cat > "$TMP/run.sh" <<'SH'
#!/bin/sh
set -u
ok=0
fail() { echo "FAIL: $*"; ok=1; }
reset_shm() { rm -rf /tmp/iceoryx2 /dev/shm/iox2_* 2>/dev/null || true; }
probe() { # user role endpoint
    reset_shm
    su "$1" -s /bin/sh -c "/usr/local/bin/auth_probe '$3' '$2' /etc/link/signing.pub"
}
start_root() {
    /usr/local/bin/framebus_auth_server --socket /run/link-auth.sock \
        --signing-key /etc/link/signing.pem --group mediaservo \
        --consumer 1002:processor --consumer 1003:monitor &
    SRV=$!
    i=0; while [ ! -S /run/link-auth.sock ] && [ $i -lt 50 ]; do i=$((i+1)); sleep 0.1; done
}
start_ms() {
    rm -f /tmp/ms.sock
    cp /etc/link/signing.pem /tmp/ms-signing.pem
    chown ms /tmp/ms-signing.pem
    chmod 600 /tmp/ms-signing.pem
    su ms -s /bin/sh -c 'nohup /usr/local/bin/framebus_auth_server --socket /tmp/ms.sock \
        --signing-key /tmp/ms-signing.pem --consumer 1001:processor >/tmp/ms.log 2>&1 & echo $! > /tmp/ms.pid'
    i=0; while [ ! -S /tmp/ms.sock ] && [ $i -lt 50 ]; do i=$((i+1)); sleep 0.1; done
}

echo "== root + group =="
start_root
probe ros processor /run/link-auth.sock || fail "ros processor should be allowed"
if probe ros monitor /run/link-auth.sock; then fail "ros with wrong role must be denied"; else echo "OK: wrong role denied"; fi
if probe other monitor /run/link-auth.sock; then fail "unlisted uid (not in group) must be denied"; else echo "OK: unlisted uid denied"; fi
if command -v setfacl >/dev/null 2>&1; then
    setfacl -m u:other:rw /run/link-auth.sock
    probe other monitor /run/link-auth.sock || fail "ACL-granted uid should be allowed"
    setfacl -b /run/link-auth.sock
else
    echo "NOTE: setfacl absent — ACL leg skipped"
fi
kill "$SRV" 2>/dev/null

echo "== non-root ms server =="
start_ms
probe ms processor /tmp/ms.sock || fail "same-uid ms should be allowed"
if probe ros processor /tmp/ms.sock; then fail "ros must be denied on ms-owned 0600 socket"; else echo "OK: cross-uid denied (0600)"; fi
kill "$(cat /tmp/ms.pid)" 2>/dev/null

exit $ok
SH
chmod +x "$TMP/run.sh"

cat > "$TMP/Dockerfile" <<'DOCKER'
FROM ubuntu:24.04
RUN apt-get update && apt-get install -y --no-install-recommends acl passwd && rm -rf /var/lib/apt/lists/*
RUN groupadd -g 2000 mediaservo \
 && useradd -m -u 1001 ms \
 && useradd -m -u 1002 ros \
 && useradd -m -u 1003 other \
 && usermod -aG mediaservo ros
RUN mkdir -p /etc/link /usr/local/lib
COPY framebus_auth_server auth_probe /usr/local/bin/
COPY signing.pem signing.pub /etc/link/
COPY run.sh /
COPY libmediaservo_link.so* /usr/local/lib/
RUN chmod 600 /etc/link/signing.pem \
 && chmod 755 /usr/local/bin/framebus_auth_server /usr/local/bin/auth_probe /run.sh
ENV LD_LIBRARY_PATH=/usr/local/lib
ENTRYPOINT ["/run.sh"]
DOCKER

# delivery libs for the probe
cp -a "$SDK"/lib/libmediaservo_link.so* "$TMP/" 2>/dev/null || true

NOTE "docker build + run"
if ! docker build -q -t mediaservo-auth-test "$TMP" >/tmp/opencode/authmu-build.log 2>&1; then
    echo "FAIL: docker build"; tail -20 /tmp/opencode/authmu-build.log; exit 1
fi
out=$(docker run --rm mediaservo-auth-test 2>&1); rc=$?
echo "$out"
[ "$rc" = 0 ] || FAIL_MSG "container matrix failed (rc=$rc)"

if [ "$FAIL" = 0 ]; then
    echo "OK: auth-multiuser matrix passed (group / wrong-role / unlisted / non-root / ACL)"
else
    echo "e2e-auth-multiuser: FAIL"
fi
exit "$FAIL"