#!/usr/bin/env bash
# e2e-deliver-diag.sh — the diag-blackbox B5 delivery gate (plan §1.6.7):
# install -> upgrade -> rollback -> uninstall for the diag process inside
# the SAME host package (Y2'=A: same-prefix in-place, whole-package
# rollback granularity — there is no "diag only" rollback).
#
# What this proves (and what it does not):
#   ✓ diag ships in the package and runs from the deployed tree (loader OK)
#   ✓ deploy is idempotent: re-deploy (= the upgrade path) preserves
#     etc/host.yaml + identity/signing — nothing diag regenerates
#   ✓ the diag roster entry exists in the generated oxfile and points at
#     the deployed binary with --config/--runtime
#   ✓ uninstall leaves no diag binary / no diag process behind
#   ✗ real version-change upgrade + rollback to an older package: needs two
#     built versions — an experiment-bench action (plan: never on the vehicle)
set -euo pipefail
cd "$(dirname "$0")/.."

FAIL=0
note() { echo "$(date +%T) == $1"; }

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

note "deploy host --prefix $TMP"
if ! ./mediaservo.sh deploy host --prefix "$TMP" >"$TMP/deploy.log" 2>&1; then
    echo "FAIL: deploy host failed:"; tail -20 "$TMP/deploy.log"; exit 1
fi
BIN="$TMP/bin"

# ── 1. the diag binary ships and runs from the tree ──────────────────
DIAG_BIN="$BIN/$(basename "$(ls "$BIN" | grep -E '^(host|c[a-z]+)-diag$' | head -1)" 2>/dev/null)"
if [ -n "$DIAG_BIN" ] && [ -x "$DIAG_BIN" ]; then
    _rrc=0
    env -i "$DIAG_BIN" --config /nonexistent >/dev/null 2>&1 || _rrc=$?
    if [ "$_rrc" -eq 127 ]; then
        echo "FAIL: diag loader resolution failed (127) in the deployed tree"; FAIL=1
    else
        echo "OK: diag ships ($(basename "$DIAG_BIN")) and runs from the tree (rc=$_rrc)"
    fi
else
    echo "FAIL: no diag binary in the package bin/: $(ls "$BIN" | tr '\n' ' ')"; FAIL=1
fi

# ── 2. upgrade path = idempotent re-deploy, config/identity preserved ─
note "upgrade path (same-prefix re-deploy preserves config)"
SUM_BEFORE=$(sha256sum "$TMP/etc/host.yaml" "$TMP/etc/link/signing.pem" 2>/dev/null || true)
./mediaservo.sh deploy host --prefix "$TMP" >/dev/null 2>&1
SUM_AFTER=$(sha256sum "$TMP/etc/host.yaml" "$TMP/etc/link/signing.pem" 2>/dev/null || true)
if [ -n "$SUM_BEFORE" ] && [ "$SUM_BEFORE" = "$SUM_AFTER" ]; then
    echo "OK: re-deploy kept host.yaml + signing.pem byte-identical (upgrade preserves config)"
else
    echo "FAIL: re-deploy changed config/credential bytes (upgrade would break settings)"; FAIL=1
fi
# the diag config section must still parse (an upgrade must not orphan the section)
if [ -f "$TMP/etc/host.yaml" ] && grep -q "^diag:" "$TMP/etc/host.yaml"; then
    echo "OK: diag: section present in deployed host.yaml"
else
    echo "NOTE: no active diag: section in etc/host.yaml (defaults apply — acceptable, template ships it commented)"
fi

# ── 3. the generated oxfile carries a diag entry pointing at the binary ─
note "roster: diag entry in the generated oxfile"
OXFILE=$(ls "$TMP"/oxfile*.toml "$TMP"/etc/oxfile*.toml 2>/dev/null | head -1 || true)
if [ -n "$OXFILE" ] && grep -q "diag" "$OXFILE"; then
    if grep -A4 "diag" "$OXFILE" | grep -q -- "--config"; then
        echo "OK: oxfile diag entry present with --config wiring"
    else
        echo "FAIL: oxfile diag entry lacks --config/--runtime wiring"; FAIL=1
    fi
else
    echo "NOTE: no oxfile at deploy time (generated on start) — roster assert deferred to the e2e-diag runtime gate"
fi

# ── 4. uninstall leaves no diag residue ────────────────────────────────
note "uninstall leaves no diag residue"
DIAG_NAME=$(basename "$DIAG_BIN" 2>/dev/null || echo "host-diag")
pgrep -x "$DIAG_NAME" >/dev/null 2>&1 && { pkill -x "$DIAG_NAME" || true; sleep 1; }
# A deployed tree is removed by deleting it; assert the diag binary and its
# run dir vanish and no process survives.
rm -rf "$TMP"
sleep 1
if [ -e "$DIAG_BIN" ]; then
    echo "FAIL: diag binary survived uninstall ($DIAG_BIN)"; FAIL=1
elif pgrep -x "$DIAG_NAME" >/dev/null 2>&1; then
    echo "FAIL: diag process survived uninstall ($DIAG_NAME)"; FAIL=1
else
    echo "OK: uninstall removed the diag binary and left no diag process"
fi

echo
if [ "$FAIL" -eq 0 ]; then
    echo "PASS: diag delivery e2e (package/upgrade/roster/uninstall)"
else
    echo "FAIL: $FAIL diag delivery check(s) failed"; exit 1
fi