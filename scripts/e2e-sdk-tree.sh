#!/usr/bin/env bash
# scripts/e2e-sdk-tree.sh — S1a: native SDK tree contract (D310: the old
# out/bindings symlink window is retired; deploy sdk no longer creates it).
# English-only (submodule gate). Exit 0 = pass. Builds into an isolated out root.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
OWN_OUT=0
if [ -z "${MEDIASERVO_SDK_TREE_E2E_OUT:-}" ]; then
    OUT="$(mktemp -d)"; OWN_OUT=1
else
    OUT="$MEDIASERVO_SDK_TREE_E2E_OUT"
fi
cleanup() { [ "$OWN_OUT" = 1 ] && rm -rf "$OUT"; }
trap cleanup EXIT

pass=0; fail=0
ok() { echo "PASS  $1"; pass=$((pass + 1)); }
no() { echo "FAIL  $1"; fail=$((fail + 1)); }
ck() { if eval "$2" >/dev/null 2>&1; then ok "$1"; else no "$1"; fi; }

echo "e2e-sdk-tree: OUT=$OUT"
if ! MSRTC_OUT_ROOT="$OUT" "$ROOT/mediaservo.sh" build sdk --only native >"$OUT/build.log" 2>&1; then
    echo "FAIL build sdk --only native (log: $OUT/build.log)"; tail -5 "$OUT/build.log"; exit 1
fi
if ! MSRTC_OUT_ROOT="$OUT" "$ROOT/mediaservo.sh" deploy sdk --only native >"$OUT/deploy.log" 2>&1; then
    echo "FAIL deploy sdk --only native (log: $OUT/deploy.log)"; tail -5 "$OUT/deploy.log"; exit 1
fi

ver="$(ls -d "$OUT"/sdk/*/ 2>/dev/null | head -1 | xargs -r basename)"
tree="$OUT/sdk/$ver"; win="$OUT/bindings"
[ -n "$ver" ] && ok "version tree exists ($ver)" || no "version tree exists"

# tree structure
for d in include lib bin examples docs licenses; do ck "tree/$d present" "[ -e '$tree/$d' ]"; done
ck "native headers present" "ls '$tree'/include/mediaservo/*.h"
ck "native cdylib present" "[ -e '$tree/lib/libmediaservo_field.so' ]"

# D310 §3.1: out/bindings is an independent real tree built by `build
# bindings`; deploy sdk must not recreate or link the retired window.
ck "no retired out/bindings window created" "[ ! -e '$win' ]"

# R12 negative: a --only (partial) build must NOT finalize
ck "no MANIFEST.json after --only build" "[ ! -e '$tree/MANIFEST.json' ]"
ck "no SHA256SUMS after --only build" "[ ! -e '$tree/SHA256SUMS' ]"

# C compile against the native SDK tree itself
if command -v cc >/dev/null 2>&1; then
    printf '#include <mediaservo/common.h>\nint main(void){return 0;}\n' >"$OUT/t.c"
    if cc -I "$tree/include" -c "$OUT/t.c" -o "$OUT/t.o" >/dev/null 2>&1; then ok "C compile via tree include"; else no "C compile via tree include"; fi
fi

echo "e2e-sdk-tree: $pass pass / $fail fail"
[ "$fail" = 0 ]