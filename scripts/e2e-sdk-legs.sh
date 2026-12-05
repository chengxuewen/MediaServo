#!/usr/bin/env bash
# scripts/e2e-sdk-legs.sh — S3: --only dispatch / arg error contract (fast; no build).
# English-only (submodule gate). Exit 0 = pass.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
MS="$ROOT/mediaservo.sh"
pass=0; fail=0
expect() {  # $1=desc $2=want-exit $3..=args
    local desc="$1" want="$2"; shift 2
    "$MS" "$@" >/dev/null 2>&1; local rc=$?
    if [ "$rc" = "$want" ]; then echo "PASS  $desc (exit $rc)"; pass=$((pass + 1));
    else echo "FAIL  $desc (want $want, got $rc)"; fail=$((fail + 1)); fi
}

expect "build sdk --only bogus -> 2"              2 build sdk --only bogus
expect "build sdk --only native --only python -> 2 (repeat rejected)" 2 build sdk --only native --only python
expect "build sdk --only c -> 2 (c is not a build leg)"  2 build sdk --only c
expect "deploy sdk --only bogus -> 2"             2 deploy sdk --only bogus
expect "deploy sdk --only native --only node -> 2 (repeat)" 2 deploy sdk --only native --only node
expect "deploy sdk --clean -> 2 (not accepted)"   2 deploy sdk --clean
expect "deploy sdk --prefix X -> 2 (fixed tree)"  2 deploy sdk --prefix /tmp/x
expect "build host --only native -> 2 (sdk-only flag)" 2 build host --only native
expect "deploy sdk --only web -> 1 (not yet S2)"  1 deploy sdk --only web

# package --only vocabulary (B ruling 2026-12-05: one leg vocabulary across
# build/deploy/package; c/cxx are deprecated aliases). Isolate an empty SDK root so
# shard checks are deterministic: exit 2 = arg rejected, exit 1 = arg accepted but
# shard missing (fast, no build).
pkg_root="$(mktemp -d)"
export MEDIASERVO_SDK_ROOT="$pkg_root"
expect "package sdk --only bogus -> 2"                 2 package sdk --only bogus
expect "package sdk --only native-all -> 2 (build alias, not a package leg)" 2 package sdk --only native-all
expect "package sdk native -> 2 (positional; use --only)" 2 package sdk native
expect "package sdk --only native -> 1 (accepted; empty root)" 1 package sdk --only native
expect "package sdk --only c -> 1 (deprecated alias accepted)" 1 package sdk --only c
expect "package sdk --only cxx -> 1 (deprecated alias accepted)" 1 package sdk --only cxx
unset MEDIASERVO_SDK_ROOT
rm -rf "$pkg_root"

echo "e2e-sdk-legs: $pass pass / $fail fail"
[ "$fail" = 0 ]