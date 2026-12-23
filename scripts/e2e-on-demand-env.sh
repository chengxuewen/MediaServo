#!/usr/bin/env bash
# e2e-on-demand-env.sh — isolated runtime environment helper for on-demand publish tests.
#
# Contract (docs/plans/on-demand-publish/PLAN.md §3 T1):
#   with -- <command> [args...]  create isolated env, run command, cleanup, propagate exit code
#   up --print-env               start isolated server and print export lines
#   down                         stop the server created by the last `up --print-env`
#   --self-test                  verify the helper contract without touching live port 9800
#
# Isolation: per-run free loopback ports, temporary state directory, private server config/log,
# unique runtime/topic id. Only processes/directories started by this helper are cleaned.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
SERVER_BIN="${ON_DEMAND_SERVER_BIN:-$ROOT/target/debug/mediaservo-server}"
TMP_ROOT="${TMPDIR:-/tmp}/msrtc-on-demand-env"

say() { printf '[e2e-on-demand-env] %s\n' "$*" >&2; }
die() { say "ERROR: $*"; exit 2; }

pixi_bin() {
    if command -v pixi >/dev/null 2>&1; then
        command -v pixi
    elif [[ -x "$HOME/.pixi/bin/pixi" ]]; then
        echo "$HOME/.pixi/bin/pixi"
    else
        return 1
    fi
}

free_port() {
    python3 - <<'PY'
import socket
s = socket.socket()
s.bind(("127.0.0.1", 0))
print(s.getsockname()[1])
s.close()
PY
}

wait_port() {
    local host="$1" port="$2" pid="$3" deadline=$((SECONDS + 30))
    while (( SECONDS < deadline )); do
        if ! kill -0 "$pid" 2>/dev/null; then
            return 1
        fi
        if python3 - "$host" "$port" <<'PY'
import socket, sys
s = socket.socket()
s.settimeout(0.2)
try:
    s.connect((sys.argv[1], int(sys.argv[2])))
    sys.exit(0)
except OSError:
    sys.exit(1)
finally:
    s.close()
PY
        then
            return 0
        fi
        sleep 0.1
    done
    return 1
}

start_state() {
    [[ -x "$SERVER_BIN" ]] || die "server binary missing: $SERVER_BIN (build with: cargo build -p mediaservo-server --features sfu-mediasoup)"
    local state_dir
    state_dir="$(mktemp -d "$TMP_ROOT.XXXXXX")"
    local ws_port sfu_port weaknet_port web_port env_id
    ws_port="$(free_port)"
    sfu_port="$(free_port)"
    weaknet_port="$(free_port)"
    web_port="$(free_port)"
    env_id="od-$$-$RANDOM-$(date +%s%N)"
    local iox_root="$state_dir/iox2"
    local iox_prefix="ods_${$}_${RANDOM}"
    mkdir -p "$iox_root"
    python3 - "$state_dir/accounts.yaml" <<'PY'
import hashlib, sys
def h(u,p): return "sha256:"+hashlib.sha256(f"{u}:{p}".encode()).hexdigest()
with open(sys.argv[1], "w") as f:
    f.write("accounts:\n")
    for u,p,r in [("admin","admin123","admin"),("dispatcher","dispatch123","dispatcher"),("operator","operator123","operator")]:
        f.write(f'  {u}:\n    password_hash: "{h(u,p)}"\n    role: {r}\n')
PY
    cat > "$state_dir/server.yaml" <<YAML
version: 4
listen:
  host: "127.0.0.1"
  port: ${ws_port}
jwt_secret: "e2e-on-demand-jwt-secret"
admin_jwt_secret: "e2e-on-demand-jwt-secret"
accounts_file: "accounts.yaml"
allow_dev_credentials: true
sfu:
  announced_ips: ["127.0.0.1"]
  port: ${sfu_port}
  weaknet_port: ${weaknet_port}
web:
  port: ${web_port}
YAML
    : > "$state_dir/server.log"
    MEDIASERVO_SFU_PORT="$sfu_port" MEDIASERVO_SFU_ANNOUNCED_IP="127.0.0.1" \
        MEDIASERVO_ALLOW_DEV_CREDENTIALS=1 \
        MEDIASERVO_FRAMEBUS_ROOT="$iox_root" MEDIASERVO_FRAMEBUS_PREFIX="$iox_prefix" \
        "$SERVER_BIN" --config "$state_dir/server.yaml" >"$state_dir/server.log" 2>&1 &
    local pid=$!
    echo "$pid" > "$state_dir/pid"
    if ! wait_port "127.0.0.1" "$ws_port" "$pid"; then
        say "server failed to become ready (state=$state_dir)"
        tail -40 "$state_dir/server.log" >&2 || true
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
        rm -rf "$state_dir"
        return 1
    fi
    local jwt_token=""
    jwt_token="$(curl --noproxy '*' -sf -X POST "http://127.0.0.1:${ws_port}/api/auth/login" \
        -H 'Content-Type: application/json' -d '{"username":"admin","password":"admin123"}' \
        | python3 -c 'import json,sys; print(json.load(sys.stdin).get("token",""))' 2>/dev/null || true)"
    if [ -z "$jwt_token" ]; then
        say "server login failed; cannot mint test JWT (state=$state_dir)"
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
        rm -rf "$state_dir"
        return 1
    fi
    cat > "$state_dir/env" <<ENV
export ON_DEMAND_ENV_STATE="$state_dir"
export ON_DEMAND_ENV_ID="$env_id"
export ON_DEMAND_WS_PORT="$ws_port"
export ON_DEMAND_SFU_PORT="$sfu_port"
export ON_DEMAND_WEAKNET_PORT="$weaknet_port"
export ON_DEMAND_HTTP_URL="http://127.0.0.1:${ws_port}"
export SFU_E2E_WS_URL="ws://127.0.0.1:${ws_port}/ws"
export SFU_E2E_JWT="$jwt_token"
export MS_WS="ws://127.0.0.1:${ws_port}/ws"
export MS_HTTP="http://127.0.0.1:${ws_port}"
export MS_JWT="$jwt_token"
# Unique iceoryx2 runtime/topic namespace for host-streamer / FrameBus tests.
export MEDIASERVO_FRAMEBUS_ROOT="$iox_root"
export MEDIASERVO_FRAMEBUS_PREFIX="$iox_prefix"
ENV
    echo "$state_dir"
}

cleanup_state() {
    local state_dir="$1"
    [[ -d "$state_dir" ]] || return 0
    local pid=""
    [[ -f "$state_dir/pid" ]] && pid="$(cat "$state_dir/pid" 2>/dev/null || true)"
    if [[ -n "$pid" ]]; then
        kill "$pid" 2>/dev/null || true
        for _ in $(seq 1 30); do
            kill -0 "$pid" 2>/dev/null || break
            sleep 0.1
        done
        kill -9 "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$state_dir"
}

do_up() {
    local state_dir
    state_dir="$(start_state)" || return $?
    cat "$state_dir/env"
}

do_down() {
    local state_dir="${1:-${ON_DEMAND_ENV_STATE:-}}"
    [[ -n "$state_dir" ]] || die "down: ON_DEMAND_ENV_STATE is not set (run up --print-env first)"
    [[ -d "$state_dir" ]] || die "down: state directory not found: $state_dir"
    cleanup_state "$state_dir"
}

do_with() {
    [[ "${1:-}" == "--" ]] || die "usage: with -- <command> [args...]"
    shift
    (( $# > 0 )) || die "with: command required after --"
    local state_dir
    state_dir="$(start_state)" || return $?
    # shellcheck disable=SC1091
    source "$state_dir/env"
    local rc=0
    trap 'cleanup_state "$state_dir"' EXIT INT TERM
    if [[ "$1" == "cargo" ]]; then
        local pb
        pb="$(pixi_bin)" || die "pixi not found (required to run cargo in the project environment)"
        ( cd "$ROOT" && "$pb" run --manifest-path "$ROOT/pixi.toml" "$@" ) || rc=$?
    else
        "$@" || rc=$?
    fi
    cleanup_state "$state_dir"
    trap - EXIT INT TERM
    return "$rc"
}

self_test() {
    local failed=0
    check() {
        local name="$1"; shift
        if "$@" >/dev/null 2>&1; then
            printf 'PASS %s\n' "$name"
        else
            printf 'FAIL %s\n' "$name"
            failed=1
        fi
    }
    local before_count
    before_count="$(find "$(dirname "$TMP_ROOT")" -maxdepth 1 -type d -name "$(basename "$TMP_ROOT").*" 2>/dev/null | wc -l)"

    # 1. with -- true returns 0 and exports an isolated non-9800 URL + private iceoryx namespace
    local out rc
    out="$(bash "$0" with -- bash -c 'printf "%s\n%s\n%s\n%s\n" "$SFU_E2E_WS_URL" "$ON_DEMAND_ENV_STATE" "$MEDIASERVO_FRAMEBUS_ROOT" "$MEDIASERVO_FRAMEBUS_PREFIX"' 2>/dev/null)" || rc=$?
    rc="${rc:-0}"
    local url state fb_root fb_prefix
    url="$(printf '%s\n' "$out" | sed -n '1p')"
    state="$(printf '%s\n' "$out" | sed -n '2p')"
    fb_root="$(printf '%s\n' "$out" | sed -n '3p')"
    fb_prefix="$(printf '%s\n' "$out" | sed -n '4p')"
    check "with-true-exit-0" test "$rc" -eq 0
    check "with-env-url-isolated" bash -c '[[ "$1" == ws://127.0.0.1:* && "$1" != *:9800/* ]]' _ "$url"
    check "with-framebus-namespace-isolated" bash -c '[[ -n "$1" && "$1" == "$2/iox2" && "$3" == ods_* ]]' _ "$fb_root" "$state" "$fb_prefix"
    check "with-cleanup-state-dir" test ! -e "$state"

    # 2. with -- false propagates non-zero
    if bash "$0" with -- false >/dev/null 2>&1; then
        printf 'FAIL with-false-nonzero\n'; failed=1
    else
        printf 'PASS with-false-nonzero\n'
    fi

    # 3. up --print-env is parseable/eval-able and down cleans pid + dir
    local env_out
    env_out="$(bash "$0" up --print-env 2>/dev/null)"
    check "up-print-env-export-line" grep -q '^export SFU_E2E_WS_URL="ws://127.0.0.1:' <<<"$env_out"
    local up_state up_pid
    up_state="$(sed -n 's/^export ON_DEMAND_ENV_STATE="\(.*\)"$/\1/p' <<<"$env_out")"
    up_pid="$(cat "$up_state/pid" 2>/dev/null || true)"
    check "up-state-dir-exists" test -d "$up_state"
    check "up-server-alive" bash -c 'kill -0 "$1" 2>/dev/null' _ "$up_pid"
    ON_DEMAND_ENV_STATE="$up_state" bash "$0" down >/dev/null 2>&1 || true
    check "down-state-dir-removed" test ! -e "$up_state"
    check "down-server-dead" bash -c '! kill -0 "$1" 2>/dev/null' _ "$up_pid"

    # 4. concurrent runs get distinct ports and clean up
    local o1 o2 p1 p2
    bash "$0" with -- bash -c 'printf "%s|%s\n" "$SFU_E2E_WS_URL" "$MEDIASERVO_FRAMEBUS_PREFIX"' >"${TMPDIR:-/tmp}/od-self-$$-1.out" 2>/dev/null &
    p1=$!
    bash "$0" with -- bash -c 'printf "%s|%s\n" "$SFU_E2E_WS_URL" "$MEDIASERVO_FRAMEBUS_PREFIX"' >"${TMPDIR:-/tmp}/od-self-$$-2.out" 2>/dev/null &
    p2=$!
    if wait "$p1" && wait "$p2"; then
        o1="$(cat "${TMPDIR:-/tmp}/od-self-$$-1.out")"
        o2="$(cat "${TMPDIR:-/tmp}/od-self-$$-2.out")"
        rm -f "${TMPDIR:-/tmp}/od-self-$$-1.out" "${TMPDIR:-/tmp}/od-self-$$-2.out"
        if [[ -n "$o1" && -n "$o2" && "$o1" != "$o2" ]]; then
            printf 'PASS concurrent-distinct-ports\n'
        else
            printf 'FAIL concurrent-distinct-ports (%s vs %s)\n' "$o1" "$o2"; failed=1
        fi
    else
        rm -f "${TMPDIR:-/tmp}/od-self-$$-1.out" "${TMPDIR:-/tmp}/od-self-$$-2.out"
        printf 'FAIL concurrent-runs\n'; failed=1
    fi

    # 5. no leftover temp dirs created by this self-test
    local after_count
    after_count="$(find "$(dirname "$TMP_ROOT")" -maxdepth 1 -type d -name "$(basename "$TMP_ROOT").*" 2>/dev/null | wc -l)"
    check "no-leftover-temp-dirs" test "$after_count" -le "$before_count"

    # 6. live 9800 is never part of the helper environment
    check "never-uses-9800" bash -c '! grep -q "9800" <(bash "$0" with -- bash -c "printf %s \"\$SFU_E2E_WS_URL \$ON_DEMAND_WS_PORT \$ON_DEMAND_SFU_PORT\"" 2>/dev/null)'

    if (( failed != 0 )); then
        say "self-test FAILED"
        return 1
    fi
    say "self-test PASS"
    return 0
}

case "${1:-}" in
    with)
        shift
        do_with "$@"
        ;;
    up)
        [[ "${2:-}" == "--print-env" ]] || die "usage: up --print-env"
        do_up
        ;;
    down)
        shift
        do_down "${1:-}"
        ;;
    --self-test)
        self_test
        ;;
    *)
        die "usage: e2e-on-demand-env.sh <with -- cmd... | up --print-env | down [state] | --self-test>"
        ;;
esac
