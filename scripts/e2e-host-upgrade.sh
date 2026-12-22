#!/usr/bin/env bash
# e2e-host-upgrade.sh — repo-only .15 upgrade/rollback drill driver (NOT shipped in host package).
#
# Manual directory-upgrade model under test:
#   prepare new dir -> read-only doctor precheck/compare ->
#   non-interactive refusal -> start --take-over [--wait-ready] (auto rollback on failure) ->
#   startup on (registration only) -> doctor --wait-ready (final acceptance) ->
#   stop --disable-autostart -> rollback to old dir -> auto-rollback on forced failure.
#
# Safety:
#   - uses ONLY isolated temp dirs (mktemp -d); refuses /opt, live out/host and .21 targets
#   - isolated room/local_port/OXMGR_HOME/FrameBus namespace per instance (per-instance env rendered)
#   - never calls the server admin force-release API by default
#   - never modifies the old instance config/identity (checksummed)
#
# Usage:
#   scripts/e2e-host-upgrade.sh --server-url ws://<host>:9800/ws --psk-file <host.yaml> [--smoke|--acceptance]
# Environment:
#   E2E_HOST_TREE=<deployed msrtc host tree>   reuse a deployed tree instead of deploying a temp one
#   E2E_EVIDENCE_DIR=<dir>                     write drill summary log (secrets never written)

set -euo pipefail

MODE="smoke"
SERVER_URL="${E2E_SERVER_URL:-}"
PSK_FILE="${E2E_PSK_FILE:-}"
ROOM_TAG="e2e-upgrade-$(date +%s)-$$"
LOCAL_PORT="${E2E_LOCAL_PORT:-}"
EVIDENCE_DIR="${E2E_EVIDENCE_DIR:-}"
KEEP_TMP="${E2E_KEEP_TMP:-0}"

while [ $# -gt 0 ]; do
    case "$1" in
        --server-url) SERVER_URL="${2:?--server-url needs value}"; shift 2 ;;
        --psk-file) PSK_FILE="${2:?--psk-file needs value}"; shift 2 ;;
        --room) ROOM_TAG="${2:?--room needs value}"; shift 2 ;;
        --local-port) LOCAL_PORT="${2:?--local-port needs value}"; shift 2 ;;
        --evidence-dir) EVIDENCE_DIR="${2:?--evidence-dir needs value}"; shift 2 ;;
        --smoke) MODE="smoke"; shift ;;
        --acceptance) MODE="acceptance"; shift ;;
        -h|--help) sed -n '1,30p' "$0"; exit 0 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done

if [ "$MODE" = "acceptance" ]; then
    SWITCH_WAIT=300
    FINAL_WAIT=300
else
    SWITCH_WAIT=30
    FINAL_WAIT=30
fi

[ -n "$SERVER_URL" ] || { echo "Error: --server-url required (isolated server endpoint)" >&2; exit 2; }
[ -n "$PSK_FILE" ] || { echo "Error: --psk-file required (reads signaling.psk without printing it)" >&2; exit 2; }
[ -f "$PSK_FILE" ] || { echo "Error: psk file not found: $PSK_FILE" >&2; exit 2; }
case "$PSK_FILE" in
    *out/host/etc/host.yaml) : ;; # read-only source allowed
esac

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
LIVE_OUT_HOST="$(cd "$ROOT_DIR/../.." >/dev/null 2>&1 && pwd)/out/host"
TMP="$(mktemp -d /tmp/opencode/msrtc-e2e-upgrade.XXXXXX)"
if [ -z "$LOCAL_PORT" ]; then
    LOCAL_PORT="$(python3 - <<'PY'
import socket
s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()
PY
)"
fi
log() { echo "[e2e] $*"; }

cleanup() {
    local rc=$?
    trap - EXIT
    if [ -d "$TMP" ]; then
        # stop known instance daemons/processes under TMP (never touches live out/host or .21)
        for d in old new bad; do
            if [ -x "$TMP/$d/bin/msrtc-host" ] && [ -f "$TMP/$d/run/oxfile.toml" ]; then
                timeout 15 "$TMP/$d/bin/msrtc-host" stop "$TMP/$d" >/dev/null 2>&1 || true
            fi
        done
        if [ "$KEEP_TMP" != "1" ]; then
            ps -eo pid,comm,args | awk -v d="$TMP/" '$2 != "awk" && index($0,d)>0 {print $1}' | while read -r p; do
                [ "$p" != "$$" ] && kill -9 "$p" 2>/dev/null || true
            done
            rm -rf "$TMP"
        else
            log "kept temp dir $TMP"
        fi
    fi
    exit $rc
}
trap cleanup EXIT

# Never target /opt or the live out/host tree.
case "$TMP" in
    /opt/*) echo "refusing /opt temp path" >&2; exit 2 ;;
esac
[ "$TMP" != "$LIVE_OUT_HOST" ] || { echo "refusing live out/host" >&2; exit 2; }

EVIDENCE_FILE=""
if [ -n "$EVIDENCE_DIR" ]; then
    mkdir -p "$EVIDENCE_DIR"
    EVIDENCE_FILE="$EVIDENCE_DIR/T5-upgrade-drill-${MODE}.log"
    exec > >(tee "$EVIDENCE_FILE") 2>&1
fi
log "mode=$MODE room=$ROOM_TAG local_port=$LOCAL_PORT tmp=$TMP"
log "force-release: not called (default waits for old room release; admin token never read)"

# ── prepare deployed trees (old/new/bad) ─────────────────────────────────────
if [ -n "${E2E_HOST_TREE:-}" ]; then
    SRC="$E2E_HOST_TREE"
    [ -x "$SRC/bin/msrtc-host" ] || { echo "E2E_HOST_TREE invalid: $SRC" >&2; exit 2; }
    log "reusing deployed tree $SRC"
else
    SRC="$TMP/base"
    log "deploying release tree into $SRC (no out/ pollution)"
    (cd "$ROOT_DIR" && MEDIASERVO_BRAND=msrtc ./mediaservo.sh deploy host --prefix "$SRC" --release >/dev/null)
fi
for d in old new bad; do
    cp -a "$SRC" "$TMP/$d"
    rm -rf "$TMP/$d/run/oxmgr" "$TMP/$d/run/logs" "$TMP/$d/run/oxfile.toml" "$TMP/$d/run/config-state.json"
    rm -f "$TMP/$d/identity.json"
done

# Test HOME with one owned unit for old dir (created later, before takeover; systemctl mocked)
export HOME="$TMP/home"
mkdir -p "$HOME/.config/systemd/user" "$TMP/fakebin"
cat > "$TMP/fakebin/systemctl" <<'EOF'
#!/bin/sh
echo "systemctl $*" >> "$E2E_FAKE_LOG"
case "$*" in
 *is-enabled*) echo enabled; exit 0;;
 *is-active*) echo active; exit 0;;
 *) exit 0;;
esac
EOF
chmod +x "$TMP/fakebin/systemctl"
export E2E_FAKE_LOG="$TMP/fake-systemctl.log"
: > "$E2E_FAKE_LOG"
export PATH="$TMP/fakebin:$PATH"

# Helper: write generator-only config (PSK comes from file; never printed).
write_cfg() {
    local dir="$1" room="$2" port="$3"
    python3 - "$PSK_FILE" "$dir/etc/host.yaml" "$SERVER_URL" "$room" "$port" <<'PY'
import sys, re
psk_file, out, url, room, port = sys.argv[1:]
raw = open(psk_file, encoding='utf-8').read()
m = re.search(r'^\s*psk:\s*"([^"]+)"', raw, re.M) or re.search(r"^\s*psk:\s*'([^']+)'", raw, re.M)
if not m:
    raise SystemExit("no signaling.psk found in psk file")
psk = m.group(1)
cfg = f'''defaults:
  streams:
    codec: h264
    stream_mode: smooth
    keyframe_interval: 2
    publish_mode: always
  sources:
    backend: auto
    width: 320
    height: 240
    fps: 15
    reconnect_ms: 5000
sources:
  - id: "generator"
    mode: "generator"
streams:
  - id: "generator"
    source: "generator"
signaling:
  server_url: "{url}"
  psk: "{psk}"
  room: "{room}"
  local_port: {port}
record:
  enabled: false
control:
  enabled: false
'''
open(out, 'w', encoding='utf-8').write(cfg)
PY
}
ROOM="${ROOM_TAG}"
write_cfg "$TMP/old" "$ROOM" "$LOCAL_PORT"
write_cfg "$TMP/new" "$ROOM" "$LOCAL_PORT"
write_cfg "$TMP/bad" "$ROOM" "$LOCAL_PORT"

# old dir simulates legacy 0.1.2 CLI: only plain start/stop/status/doctor, rejects new flags.
mv "$TMP/old/bin/msrtc-host" "$TMP/old/bin/msrtc-host.real"
cat > "$TMP/old/bin/msrtc-host" <<'EOF'
#!/bin/bash
for a in "$@"; do
    case "$a" in --wait-ready|--take-over|--compare|--json|--disable-autostart) echo "legacy 0.1.2 CLI: unsupported flag $a" >&2; exit 2;; esac
done
case "${1:-}" in
    start|stop|status|doctor) exec "$(dirname "$0")/msrtc-host.real" "$@" ;;
    -h|--help) echo "legacy 0.1.2 host CLI (simulated flag set)"; exit 0 ;;
    *) echo "legacy CLI unsupported: ${1:-}" >&2; exit 2 ;;
esac
EOF
chmod +x "$TMP/old/bin/msrtc-host"
OLD_HOST="$TMP/old/bin/msrtc-host"
NEW_HOST="$TMP/new/bin/msrtc-host"
BAD_HOST="$TMP/bad/bin/msrtc-host"
OLD_CFG_SUM="$(sha256sum "$TMP/old/etc/host.yaml" | awk '{print $1}')"
OLD_LINK_SUM="$(find "$TMP/old/etc/link" -type f -exec sha256sum {} + | sort | sha256sum | awk '{print $1}')"

# ── identity branch checks (reuse vs new/different vs missing) ───────────────
log "identity branch: reuse"
cp "$TMP/old/identity.json" "$TMP/new/identity.json" 2>/dev/null || {
    # deploy tree removed identity above; create synthetic identity files for branch checks
    echo '{"device_id":"msrtc-e2e00000001"}' > "$TMP/old/identity.json"
    cp "$TMP/old/identity.json" "$TMP/new/identity.json"
}
OUT="$("$NEW_HOST" doctor "$TMP/new" --compare "$TMP/old" --json)"
python3 - "$OUT" <<'PY'
import json,sys
v=json.loads(sys.argv[1])
assert v["compare"]["identity"]["mode"]=="reuse", v
assert v["compare"]["identity"]["enroll_pending"] is False, v
PY
log "identity branch: different/new -> enroll_pending reported"
echo '{"device_id":"msrtc-e2e0000ffff"}' > "$TMP/new/identity.json"
OUT="$("$NEW_HOST" doctor "$TMP/new" --compare "$TMP/old" --json)"
python3 - "$OUT" <<'PY'
import json,sys
v=json.loads(sys.argv[1])
assert v["compare"]["identity"]["mode"]=="different", v
assert v["compare"]["identity"]["enroll_pending"] is True, v
PY
log "identity branch: missing -> compare precheck fails (expected)"
rm -f "$TMP/new/identity.json"
if "$NEW_HOST" doctor "$TMP/new" --compare "$TMP/old" --json >/dev/null 2>&1; then
    echo "missing identity must fail compare precheck" >&2; exit 1
fi
rm -f "$TMP/old/identity.json"
# lab drill uses PSK fallback (no enroll approval available); default precheck (no compare) passes
"$NEW_HOST" doctor "$TMP/new" --json > "$TMP/doctor-new.json"
python3 - "$TMP/doctor-new.json" <<'PY'
import json,sys
v=json.load(open(sys.argv[1]))
assert v["ok"] is True, v
ident=[c for c in v["checks"] if c["name"]=="identity"][0]
assert ident["ok"] is True and "PSK fallback" in ident["detail"], ident
PY
log "precheck ok (read-only, identity PSK fallback)"

# Owned autostart unit fixture for old dir (for takeover disable + rollback restore checks)
OLD_CANON="$(cd "$TMP/old" && pwd -P)"
cat > "$HOME/.config/systemd/user/e2e-owned-old.service" <<EOF
[Service]
Environment=OXMGR_HOME=$OLD_CANON/run/oxmgr
ExecStart=$OLD_CANON/bin/oxmgr daemon run
EOF

# ── start old instance ───────────────────────────────────────────────────────
log "start old instance"
"$OLD_HOST" start "$TMP/old" > "$TMP/old-start.log" 2>&1 || { cat "$TMP/old-start.log"; exit 1; }
"$NEW_HOST" doctor "$TMP/old" --wait-ready 30 --json > "$TMP/old-health.json"
python3 - "$TMP/old-health.json" <<'PY'
import json,sys
v=json.load(open(sys.argv[1]))
assert v["ok"] is True, v
assert v["wait_ready"]["ok"] is True and v["wait_ready"]["smoke"] is True, v
PY
log "old instance healthy (smoke 30s non-acceptance)"

# ── non-interactive refusal ──────────────────────────────────────────────────
log "non-interactive start without --take-over must refuse"
set +e
"$NEW_HOST" start "$TMP/new" < /dev/null > "$TMP/refuse.log" 2>&1
RC=$?
set -e
[ "$RC" -eq 1 ] || { echo "expected refusal rc=1 got $RC"; cat "$TMP/refuse.log"; exit 1; }
grep -q 'preflight found conflicting' "$TMP/refuse.log"
grep -q 'non-interactive' "$TMP/refuse.log"
"$NEW_HOST" doctor "$TMP/old" --wait-ready 5 --json >/dev/null
log "refusal safe: old instance unaffected"

# ── explicit takeover + wait-ready (acceptance 300s or smoke 30s) ───────────
log "explicit takeover start new --take-over --wait-ready $SWITCH_WAIT"
START_OUT="$TMP/new-switch.log"
"$NEW_HOST" start "$TMP/new" --take-over --wait-ready "$SWITCH_WAIT" > "$START_OUT" 2>&1
grep -q 'takeover: switched to new instance' "$START_OUT"
grep -q 'wait-ready ok' "$START_OUT"
if [ -f "$TMP/old/run/oxmgr/state.json" ]; then
    # old agent must be gone; old config/link files unchanged
    OLD_PIDS="$(ps -eo pid,comm,args | awk -v d="$TMP/old/" '$2 ~ /-agent$/ && index($0,d)>0 {print $1}')"
    [ -z "$OLD_PIDS" ] || { echo "old agent still running: $OLD_PIDS"; exit 1; }
fi
[ "$(sha256sum "$TMP/old/etc/host.yaml" | awk '{print $1}')" = "$OLD_CFG_SUM" ]
[ "$(find "$TMP/old/etc/link" -type f -exec sha256sum {} + | sort | sha256sum | awk '{print $1}')" = "$OLD_LINK_SUM" ]
grep -q 'systemctl --user disable e2e-owned-old.service' "$E2E_FAKE_LOG"
log "switch ok: old config/link unchanged, old agent stopped, old unit disabled"

# ── startup on (pure registration; mock systemctl) ──────────────────────────
log "startup on new (pure registration)"
"$NEW_HOST" startup on "$TMP/new" > "$TMP/startup-on.log" 2>&1
grep -q 'no processes were started' "$TMP/startup-on.log"
grep -q 'systemctl --user enable' "$E2E_FAKE_LOG"
NEW_UNIT="$(grep -o 'oxmgr-msrtc-[^ ]*\.service' "$TMP/startup-on.log" | head -1 || true)"
[ -n "$NEW_UNIT" ]
log "startup on ok ($NEW_UNIT)"

# ── independent final health (300s acceptance or smoke) ─────────────────────
log "independent doctor --wait-ready $FINAL_WAIT --json"
"$NEW_HOST" doctor "$TMP/new" --wait-ready "$FINAL_WAIT" --json > "$TMP/final-health.json"
python3 - "$TMP/final-health.json" "$MODE" <<'PY'
import json,sys
v=json.load(open(sys.argv[1])); mode=sys.argv[2]
assert v["ok"] is True, v
wr=v["wait_ready"]
assert wr["ok"] is True, v
assert wr["sample"]["remote_connected"] is True, v
assert wr["sample"]["procs_running"] == wr["sample"]["procs_expected"], v
if mode=="acceptance":
    assert wr["acceptance"] is True and wr["smoke"] is False, v
else:
    assert wr["acceptance"] is False and wr["smoke"] is True, v
PY
log "final health ok ($MODE)"

# ── no-systemd degrade for startup status (PATH without systemctl) ───────────
mkdir -p "$TMP/emptybin"
set +e
PATH="$TMP/emptybin" "$NEW_HOST" startup status "$TMP/new" > "$TMP/degrade.log" 2>&1
DRC=$?
set -e
[ "$DRC" -ne 0 ] || { echo "startup status without systemd must be non-zero degraded"; exit 1; }
grep -q 'systemd user services unavailable' "$TMP/degrade.log" || { cat "$TMP/degrade.log"; exit 1; }
log "no-systemd degraded status reported (rc=$DRC)"

# ── post-switch rollback: stop new --disable-autostart -> start old ─────────
log "post-switch rollback to old"
set +e
"$NEW_HOST" stop "$TMP/new" --disable-autostart > "$TMP/stop-new.log" 2>&1
SRC_RC=$?
set -e
# On .15 with a live unrelated out/host instance stop reports foreign-owner survivors (rc=1); own apps must be gone.
if [ "$SRC_RC" -ne 0 ]; then
    grep -q 'foreign-owner process(es) remain' "$TMP/stop-new.log"
    ! grep -q 'scope=Current' "$TMP/stop-new.log"
fi
[ ! -f "$HOME/.config/systemd/user/$NEW_UNIT" ] || { echo "new unit not unregistered"; exit 1; }
grep -Fq "systemctl --user disable $NEW_UNIT" "$E2E_FAKE_LOG"
"$OLD_HOST" start "$TMP/old" > "$TMP/old-restart.log" 2>&1
"$NEW_HOST" doctor "$TMP/old" --wait-ready 30 --json > "$TMP/old-health2.json"
python3 - "$TMP/old-health2.json" <<'PY'
import json,sys
v=json.load(open(sys.argv[1]))
assert v["ok"] is True and v["wait_ready"]["ok"] is True, v
PY
log "manual rollback ok: new stopped+unregistered, old restored and healthy"

# ── forced failure auto-rollback: bad new dir missing token after old stopped ─
log "auto-rollback failure path (missing token in bad dir)"
rm -f "$TMP/bad/etc/link/agent.token"
set +e
"$BAD_HOST" start "$TMP/bad" --take-over --wait-ready 2 > "$TMP/bad-switch.log" 2>&1
BRC=$?
set -e
[ "$BRC" -ne 0 ] || { echo "bad start should fail"; exit 1; }
grep -q 'rolling back to old instance' "$TMP/bad-switch.log"
grep -q 'rollback: restored old instance' "$TMP/bad-switch.log"
"$NEW_HOST" doctor "$TMP/old" --wait-ready 30 --json > "$TMP/old-health3.json"
python3 - "$TMP/old-health3.json" <<'PY'
import json,sys
v=json.load(open(sys.argv[1]))
assert v["ok"] is True and v["wait_ready"]["ok"] is True, v
PY
log "auto-rollback ok: old restored after bad new failure"

log "ALL DRILL CHECKS PASSED (mode=$MODE, switch_wait=${SWITCH_WAIT}s, final_wait=${FINAL_WAIT}s)"
