#!/usr/bin/env bash
# Self-check for check-bindings-fresh.sh: each case mutates a scratch copy of the deployed tree.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
ROOT=$PWD
S=$ROOT/scripts/check-bindings-fresh.sh
REAL=$ROOT/out/bindings
WORK=$ROOT/out/.bf-selftest.$$      # inside the repo so the "foreign tree" SKIP does not swallow every case
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK"
pass=0; fail=0
t() { # <name> <expected_rc> <setup-cmd>
    local name=$1 want=$2 setup=$3 rc
    rm -rf "$WORK/include"; cp -a "$REAL/include" "$WORK/include"
    ( cd "$WORK" && eval "$setup" )
    rc=0; bash "$S" --sdk "$WORK" >/dev/null 2>&1 || rc=$?
    if [ "$rc" = "$want" ]; then pass=$((pass+1)); echo "  ok   $name (rc=$rc)"
    else fail=$((fail+1)); echo "  FAIL $name: want rc=$want got $rc"; fi
}
echo "check-bindings-fresh self-check"
t "fresh copy"                     0 'true'
t "modified deployed header"       2 'echo "/* stale */" >> include/mediaservo/link.h'
t "zero-byte deployed header"      2 ': > include/mediaservo/link.h'
t "modified nested header"         2 'echo x >> include/mediaservo/detail/result.hpp'
t "corpse header (no source)"      2 'echo x > include/mediaservo/zz_corpse.h'
t "removed deployed header"        2 'rm include/mediaservo/link.h'
mkdir -p /tmp/opencode/bf-foreign/include/mediaservo && echo x > /tmp/opencode/bf-foreign/include/mediaservo/link.h
rc=0; bash "$S" --sdk /tmp/opencode/bf-foreign >/dev/null 2>&1 || rc=$?; rm -rf /tmp/opencode/bf-foreign
if [ "$rc" = 0 ]; then pass=$((pass+1)); echo "  ok   foreign tree -> SKIP (rc=0)"; else fail=$((fail+1)); echo "  FAIL foreign tree: want rc=0 got $rc"; fi
echo "pass=$pass fail=$fail"
[ "$fail" -eq 0 ]
