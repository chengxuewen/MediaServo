#!/usr/bin/env bash
# e2e-deploy-profile.sh — T7 / F6=B deploy & package profile contract gate.
#
# Default (fast): assert the Release default + --debug/--release compatibility
# in CMake and the CLI faces, and that build/test stay Debug by default.
# --full: also run real `deploy host` default / --debug / --release into temp
# prefixes and verify the receipt + CMake cache profile.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
FULL=0
[ "${1:-}" = "--full" ] && FULL=1
FAIL=0
note() { echo "== $1"; }
ok() { echo "  OK   $1"; }
bad() { echo "  FAIL $1"; FAIL=1; }

note "CMake deploy profile default = Release"
grep -q 'set(MEDIASERVO_DEPLOY_PROFILE "Release" CACHE STRING' cmake/MediaServoDeployTargets.cmake \
    && ok "MEDIASERVO_DEPLOY_PROFILE default Release" || bad "CMake deploy profile default is not Release"

note "CLI help/flags contract"
./mediaservo.sh deploy -h >/tmp/e2e-deploy-profile.help 2>&1 || true
grep -q 'release.*default' /tmp/e2e-deploy-profile.help && grep -q -- '--debug' /tmp/e2e-deploy-profile.help \
    && ok "deploy -h documents Release default + --debug" || bad "deploy -h missing Release default/--debug"
./mediaservo.sh build:deploy -h >/tmp/e2e-deploy-profile.bd 2>&1 || true
grep -q 'Default profile = Release' /tmp/e2e-deploy-profile.bd && grep -q -- '--debug' /tmp/e2e-deploy-profile.bd \
    && ok "build:deploy -h documents Release default + --debug" || bad "build:deploy -h missing Release default/--debug"
./mediaservo.sh package -h >/tmp/e2e-deploy-profile.pkg 2>&1 || true
grep -q 'Release configuration (default)' /tmp/e2e-deploy-profile.pkg && grep -q -- '--debug' /tmp/e2e-deploy-profile.pkg \
    && ok "package -h documents Release default + --debug" || bad "package -h missing Release default/--debug"
./mediaservo.sh build -h >/tmp/e2e-deploy-profile.build 2>&1 || true
grep -q 'Release configuration (default Debug)' /tmp/e2e-deploy-profile.build \
    && ok "build -h keeps Debug default" || bad "build -h no longer documents Debug default"
# build parser accepts --debug without triggering argument errors.
./mediaservo.sh build host --debug -h >/tmp/e2e-deploy-profile.builddbg 2>&1 || true
grep -q 'usage: mediaservo build' /tmp/e2e-deploy-profile.builddbg \
    && ok "build host --debug accepted" || bad "build host --debug rejected"
# Shell syntax for every touched entry face.
bash -n mediaservo.sh && ok "bash -n mediaservo.sh" || bad "bash -n mediaservo.sh"
bash -n scripts/e2e-deploy-host.sh && ok "bash -n e2e-deploy-host.sh" || bad "e2e-deploy-host.sh syntax"
bash -n scripts/e2e-package.sh && ok "bash -n e2e-package.sh" || bad "e2e-package.sh syntax"

if [ "$FULL" = 1 ]; then
    note "real deploy host profile receipt/cache checks"
    TMP=$(mktemp -d "${TMPDIR:-/tmp}/deploy-profile.XXXXXX")
    cleanup() { rm -rf "$TMP"; }
    trap cleanup EXIT
    check_profile() { # <expected-lower> <args...>
        local want="$1"; shift
        local prefix="$TMP/$want-$RANDOM"
        local log="$TMP/$want.log"
        if ! ./mediaservo.sh deploy host --prefix "$prefix" "$@" >"$log" 2>&1; then
            bad "deploy host $* failed (see $log): $(tail -3 "$log" | tr '\n' ' ')"
            return
        fi
        grep -q "host deployed to .*($want)" "$log" \
            && ok "deploy host $* -> $want receipt" || bad "deploy host $* receipt missing ($want)"
        grep -q "MEDIASERVO_DEPLOY_PROFILE:STRING=$([ "$want" = release ] && echo Release || echo Debug)" \
            build/deploy-host/CMakeCache.txt 2>/dev/null \
            && ok "deploy host $* CMake cache profile" || bad "deploy host $* CMake cache profile mismatch"
    }
    check_profile release
    check_profile debug --debug
    check_profile release --release
fi

if [ "$FAIL" = 0 ]; then
    echo "PASS: e2e-deploy-profile"
else
    echo "FAIL: e2e-deploy-profile"
fi
exit "$FAIL"
