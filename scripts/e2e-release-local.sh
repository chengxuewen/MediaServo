#!/usr/bin/env bash
# scripts/e2e-release-local.sh — local pre-release bump/build/deploy/package/accept orchestrator.
# Reference: .agents/skills/shipping-and-launch/references/release-prep-acceptance.md
# Usage: e2e-release-local.sh [all|bump|build|package|accept]
# Never edits version pins/changelogs, never creates tags, never pushes.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
PARENT_ROOT="$(cd "$ROOT/../.." 2>/dev/null && pwd -P || true)"
HAS_PARENT=0
if [ -n "$PARENT_ROOT" ] && [ -x "$PARENT_ROOT/msrtc.sh" ] \
    && git -C "$PARENT_ROOT" rev-parse --git-dir >/dev/null 2>&1; then
    HAS_PARENT=1
fi
WS_ROOT="$ROOT"
[ "$HAS_PARENT" = 1 ] && WS_ROOT="$PARENT_ROOT"
if [ "$HAS_PARENT" = 1 ]; then
    BRAND="${MSRTC_BRAND:-msrtc}"
else
    BRAND="${MEDIASERVO_BRAND:-mediaservo}"
fi
OUT_ROOT="${MSRTC_OUT_ROOT:-$WS_ROOT/out}"

VER="$(sed -n '/\[workspace\.package\]/,/^\[/p' "$ROOT/Cargo.toml" \
    | sed -n 's/^version *= *"\(.*\)"/\1/p' | head -1)"
if [ -z "$VER" ]; then
    echo "ERROR: cannot resolve workspace version from $ROOT/Cargo.toml" >&2
    exit 2
fi
LOG_DIR="$OUT_ROOT/release/$VER"
mkdir -p "$LOG_DIR"
SUMMARY="$LOG_DIR/summary.txt"
: > "$SUMMARY"

PASS_COUNT=0
FAIL_COUNT=0
OXMGR_READY=0

say() { printf '[release-accept] %s\n' "$*"; }
log_summary() { printf '%s\n' "$*" | tee -a "$SUMMARY"; }
ms_run() {
    if [ "$HAS_PARENT" = 1 ]; then
        (cd "$WS_ROOT" && ./msrtc.sh "$@")
    else
        (cd "$ROOT" && ./mediaservo.sh "$@")
    fi
}

ensure_cargo() {
    if ! command -v cargo >/dev/null 2>&1; then
        # shellcheck disable=SC1091
        source "$ROOT/scripts/pixi-shell.sh" >/dev/null 2>&1 || true
    fi
    if ! command -v cargo >/dev/null 2>&1; then
        log_summary "FAIL tool_cargo: cargo not found (run via pixi or source bootstrap.sh)"
        FAIL_COUNT=$((FAIL_COUNT + 1))
        return 1
    fi
    return 0
}

ensure_oxmgr() {
    [ "$OXMGR_READY" = 1 ] && return 0
    local cur="" cache="" tar_dir="" arch="" tar="" want="" got="" dir=""
    cur="$(command -v oxmgr 2>/dev/null || true)"
    if [ -n "$cur" ] && "$cur" --version 2>/dev/null | grep -q '^oxmgr 0\.7\.0$'; then
        OXMGR_READY=1
        return 0
    fi
    if [ -x "$HOME/.cache/oxmgr/oxmgr-v0.7.0/oxmgr" ] \
        && "$HOME/.cache/oxmgr/oxmgr-v0.7.0/oxmgr" --version 2>/dev/null | grep -q '^oxmgr 0\.7\.0$'; then
        PATH="$HOME/.cache/oxmgr/oxmgr-v0.7.0:$PATH"
        export PATH
        OXMGR_READY=1
        return 0
    fi
    arch="$(uname -m)"
    case "$arch" in
        x86_64|aarch64) ;;
        *) arch="" ;;
    esac
    if [ -n "$arch" ] && [ "$HAS_PARENT" = 1 ]; then
        tar_dir="$PARENT_ROOT/3rdparty/oxmgr"
        tar="$tar_dir/oxmgr-v0.7.0-${arch}-unknown-linux-musl.tar.gz"
        if [ -f "$tar" ]; then
            if [ -f "$tar.sha256" ]; then
                want="$(awk '{print $1}' "$tar.sha256" | head -1)"
                got="$(sha256sum "$tar" | awk '{print $1}')"
                if [ -z "$want" ] || [ "$want" != "$got" ]; then
                    log_summary "FAIL tool_oxmgr: pinned tarball sha256 mismatch: $tar"
                    FAIL_COUNT=$((FAIL_COUNT + 1))
                    return 1
                fi
            fi
            dir="$OUT_ROOT/release/tools/oxmgr-0.7.0"
            mkdir -p "$dir"
            if ! tar xzf "$tar" -C "$dir" oxmgr; then
                log_summary "FAIL tool_oxmgr: cannot extract pinned tarball: $tar"
                FAIL_COUNT=$((FAIL_COUNT + 1))
                return 1
            fi
            chmod 755 "$dir/oxmgr"
            PATH="$dir:$PATH"
            export PATH
            if "$dir/oxmgr" --version 2>/dev/null | grep -q '^oxmgr 0\.7\.0$'; then
                OXMGR_READY=1
                return 0
            fi
        fi
    fi
    log_summary "FAIL tool_oxmgr: oxmgr 0.7.0 not found in PATH/cache/tarball (required to package host/server and run host e2e)"
    FAIL_COUNT=$((FAIL_COUNT + 1))
    return 1
}

find_python() {
    local stmt="$1" cand=""
    for cand in "${DIAG_PYTHON_OVERRIDE:-}" "$ROOT/.pixi/envs/mcap/bin/python" \
        "/tmp/opencode/diag-venv/bin/python" python3; do
        [ -n "$cand" ] || continue
        if "$cand" -c "$stmt" >/dev/null 2>&1; then
            printf '%s\n' "$cand"
            return 0
        fi
    done
    return 1
}

run_step() {
    local name="$1" marker="$2"
    shift 2
    local log="$LOG_DIR/$name.log" rc=0 t0 t1 dur
    t0="$(date +%s)"
    log_summary "RUN  $name"
    printf '$ %s\n' "$*" > "$log"
    (cd "$ROOT" && "$@") >> "$log" 2>&1
    rc=$?
    t1="$(date +%s)"
    dur=$((t1 - t0))
    if [ "$rc" -eq 0 ] && [ -n "$marker" ] && grep -Eq -- "$marker" "$log" 2>/dev/null; then
        PASS_COUNT=$((PASS_COUNT + 1))
        log_summary "PASS $name (${dur}s)"
        return 0
    fi
    FAIL_COUNT=$((FAIL_COUNT + 1))
    log_summary "FAIL $name (rc=$rc, ${dur}s, log: $log)"
    if [ "$rc" -ne 0 ] || ! grep -Eq -- "$marker" "$log" 2>/dev/null; then
        tail -n 8 "$log" | sed 's/^/    /'
    fi
    return 1
}

check_clean_sub() {
    local dirty
    dirty="$(git -C "$ROOT" status --porcelain)"
    [ -z "$dirty" ] || { echo "dirty submodule: $dirty"; return 1; }
    echo "clean-submodule"
}

check_clean_parent() {
    local dirty
    dirty="$(git -C "$WS_ROOT" status --porcelain)"
    [ -z "$dirty" ] || { echo "dirty parent workspace: $dirty"; return 1; }
    echo "clean-parent"
}

check_parent_pointer() {
    local sub link
    sub="$(git -C "$ROOT" rev-parse HEAD)"
    link="$(git -C "$WS_ROOT" ls-tree HEAD 3rdparty/MediaServo | awk '{print $3}')"
    [ "$sub" = "$link" ] || { echo "parent gitlink=$link submodule HEAD=$sub"; return 1; }
    echo "pointer-ok"
}

phase_bump() {
    ensure_cargo || return 1
    log_summary "=== phase bump (version $VER, brand $BRAND) ==="
    run_step bump_release_pins 'release pins ok \(' cargo run --quiet -p mediaservo-gates -- release-pins || return 1
    run_step bump_changelog 'changelog markers ok' cargo run --quiet -p mediaservo-gates -- changelog || return 1
    run_step bump_parity 'bindings parity ok \(' cargo run --quiet -p mediaservo-gates -- parity || return 1
    run_step bump_version_rc 'e2e-version-rc: PASS' bash scripts/e2e-version-rc.sh || return 1
    run_step bump_docs 'DOCS-CHECK PASS' bash scripts/check-on-demand-docs.sh || return 1
    run_step bump_doc_links '0 broken links' python3 scripts/agents/check_docs_links.py || return 1
    run_step bump_clean_sub '^clean-submodule$' check_clean_sub || return 1
    if [ "$HAS_PARENT" = 1 ]; then
        run_step bump_clean_parent '^clean-parent$' check_clean_parent || return 1
        run_step bump_parent_pointer '^pointer-ok$' check_parent_pointer || return 1
    else
        log_summary "NOTE bump_parent_pointer: standalone checkout (no parent gitlink)"
    fi
    return 0
}

phase_build() {
    ensure_cargo || return 1
    ensure_oxmgr || return 1
    log_summary "=== phase build ==="
    run_step build_host 'host deployed to .*\(release\)' ms_run deploy host --release || return 1
    run_step build_server 'Built target mediaservo-deploy-server' ms_run deploy server --release || return 1
    run_step build_sdk 'finalized: .*complete=true' ms_run build:deploy sdk --release || return 1
    run_step build_bindings 'bindings build complete:' ms_run build bindings --release || return 1
    return 0
}

verify_packaged_artifacts() {
    local dist="$OUT_ROOT/packages" images="$OUT_ROOT/images" f miss=0
    local set="$images/${BRAND}-server-image-${VER}"
    for f in \
        "$dist/${BRAND}-host-${VER}-"*.tar.gz \
        "$dist/${BRAND}-server-${VER}-"*.tar.gz \
        "$dist/${BRAND}-sdk-${VER}-"*.tar.gz \
        "$dist/${BRAND}-sdk-field-${VER}-"*.tar.gz \
        "$dist/${BRAND}-sdk-client-${VER}-"*.tar.gz \
        "$dist/${BRAND}-server-image-${VER}-"*.tar.gz; do
        if [ ! -f "$f" ]; then
            echo "missing artifact: $f"
            miss=1
        fi
    done
    [ "$miss" = 0 ] || return 1
    [ -d "$set" ] || { echo "missing image set: $set"; return 1; }
    grep -qx "tag=$VER" "$set/MANIFEST" || { echo "MANIFEST tag != $VER"; return 1; }
    grep -qx 'dirty=false' "$set/MANIFEST" || { echo "MANIFEST dirty != false"; return 1; }
    grep -qx "git_sha=$(git -C "$ROOT" rev-parse HEAD)" "$set/MANIFEST" \
        || { echo "MANIFEST git_sha != submodule HEAD"; return 1; }
    if [ "$HAS_PARENT" = 1 ]; then
        grep -qx "parent_sha=$(git -C "$WS_ROOT" rev-parse HEAD)" "$set/MANIFEST" \
            || { echo "MANIFEST parent_sha != parent HEAD"; return 1; }
        grep -qx 'parent_dirty=false' "$set/MANIFEST" \
            || { echo "MANIFEST parent_dirty != false"; return 1; }
    fi
    grep -qx "TAG=$VER" "$set/.env.example" || { echo ".env.example TAG != $VER"; return 1; }
    (cd "$set" && sha256sum -c SHA256SUMS) || return 1
    docker image inspect "${BRAND}-server:${VER}" >/dev/null 2>&1 \
        || { echo "docker image ${BRAND}-server:${VER} missing"; return 1; }
    echo "artifacts-ok"
}

phase_package() {
    ensure_cargo || return 1
    ensure_oxmgr || return 1
    log_summary "=== phase package ==="
    # All package verbs require an RC workspace version (enforced by mediaservo.sh).
    run_step package_host 'packaged: .*host-.*\.tar\.gz' ms_run package host --release || return 1
    run_step package_server 'packaged: .*server-.*\.tar\.gz' ms_run package server --release || return 1
    run_step package_sdk_field 'packaged: .*sdk-field-.*\.tar\.gz' ms_run package sdk-field --release || return 1
    run_step package_sdk_client 'packaged: .*sdk-client-.*\.tar\.gz' ms_run package sdk-client --release || return 1
    run_step package_sdk 'packaged: .*sdk-.*\.tar\.gz' ms_run package sdk --release || return 1
    run_step package_image_build "built image .*-server:${VER}" ms_run build image prod || return 1
    run_step package_image 'packaged image artifact set:' ms_run package image || return 1
    run_step package_verify '^artifacts-ok$' verify_packaged_artifacts || return 1
    return 0
}

phase_accept() {
    ensure_cargo || return 1
    ensure_oxmgr || return 1
    log_summary "=== phase accept ==="
    local py_mcap="" py_json="" failed=0
    py_mcap="$(find_python 'import mcap.reader')" || {
        log_summary "FAIL tool_python_mcap: no Python with mcap.reader (set DIAG_PYTHON_OVERRIDE)"
        FAIL_COUNT=$((FAIL_COUNT + 1))
        return 1
    }
    py_json="$(find_python 'import jsonschema')" || {
        log_summary "FAIL tool_python_jsonschema: no Python with jsonschema (set DIAG_PYTHON_OVERRIDE)"
        FAIL_COUNT=$((FAIL_COUNT + 1))
        return 1
    }
    export DIAG_PYTHON="$py_mcap" FOXGLOVE_PYTHON="$py_json"
    log_summary "NOTE tools: python_mcap=$py_mcap python_jsonschema=$py_json oxmgr=$(command -v oxmgr)"

    run_step tool_docker '^docker-ok$' bash -c 'docker info >/dev/null 2>&1 && echo docker-ok' || failed=1
    run_step server_full 'test result: ok\. [1-9][0-9]* passed' \
        cargo test -q -p mediaservo-server --features sfu-mediasoup -- --test-threads=1 || failed=1
    run_step host_lib 'test result: ok\. [1-9][0-9]* passed' \
        cargo test -q -p mediaservo-host --lib || failed=1
    run_step host_targeted 'test result: ok\. [1-9][0-9]* passed' \
        cargo test -q -p mediaservo-host --test translate --test foxglove_config \
        --test foxglove_bridge_security -- --test-threads=1 || failed=1
    run_step workspace_lib 'test result: ok\. [1-9][0-9]* passed' \
        cargo test -q --workspace --exclude mediaservo-server --lib || failed=1
    run_step host_deploy_e2e 'PASS: deploy host e2e smoke all green' \
        bash scripts/e2e-deploy-host.sh || failed=1
    run_step brand_e2e 'PASS: brand e2e all green' \
        bash scripts/e2e-brand.sh || failed=1
    run_step server_diag_e2e '^PASS: synthetic disconnect drill' \
        bash scripts/e2e-server-diag.sh || failed=1
    run_step foxglove_host_e2e '^e2e-foxglove-bridge: OK$' \
        bash scripts/e2e-foxglove-bridge.sh || failed=1
    run_step foxglove_server_e2e '^PASS: server Foxglove bridge clean-bus e2e$' \
        bash scripts/e2e-foxglove-bridge-server.sh || failed=1
    run_step sdk_delivery_e2e 'ABI DRIFT CHECK PASS' \
        bash scripts/e2e-delivery.sh || failed=1
    run_step sdk_legs_e2e '^e2e-sdk-legs: [0-9]+ pass / 0 fail$' \
        bash scripts/e2e-sdk-legs.sh || failed=1
    run_step sdk_tree_e2e '^e2e-sdk-tree: [0-9]+ pass / 0 fail$' \
        bash scripts/e2e-sdk-tree.sh || failed=1
    run_step test_cxx 'common-cxx tests PASS' \
        env LD_LIBRARY_PATH="$ROOT/target/debug" bash scripts/test-cxx.sh || failed=1
    run_step test_py '^OK$' \
        env MEDIASERVO_LIB_DIR="$ROOT/target/debug" \
        python3 -m unittest discover -s bindings/python/mediaservo/tests || failed=1
    run_step package_sdk_only '^PASS: package e2e all green' \
        bash scripts/e2e-package.sh --sdk-only || failed=1
    run_step daemon_logging 'check-daemon-logging selftest' \
        bash scripts/check-daemon-logging.selftest.sh || failed=1
    run_step docker_smoke '^PASS: prod smoke all green' \
        env MEDIASERVO_BRAND="$BRAND" TAG="$VER" bash scripts/e2e-prod-smoke.sh || failed=1
    return "$failed"
}

usage() {
    printf 'usage: %s [all|bump|build|package|accept]\n' "$0"
}

PHASE="all"
if [ $# -gt 0 ]; then
    case "$1" in
        all|bump|build|package|accept) PHASE="$1" ;;
        -h|--help) usage; exit 0 ;;
        *) echo "ERROR: invalid phase '$1'" >&2; usage >&2; exit 2 ;;
    esac
    if [ $# -gt 1 ]; then
        echo "ERROR: unexpected extra arguments: ${*:2}" >&2
        exit 2
    fi
fi

log_summary "release-accept local: version=$VER brand=$BRAND phase=$PHASE workspace=$WS_ROOT"
status=0
case "$PHASE" in
    bump) phase_bump || status=1 ;;
    build) phase_build || status=1 ;;
    package) phase_package || status=1 ;;
    accept) phase_accept || status=1 ;;
    all)
        phase_bump || status=1
        if [ "$status" = 0 ]; then phase_build || status=1; fi
        if [ "$status" = 0 ]; then phase_package || status=1; fi
        if [ "$status" = 0 ]; then phase_accept || status=1; fi
        ;;
esac
if [ "$status" = 0 ] && [ "$FAIL_COUNT" = 0 ]; then
    log_summary "RELEASE-ACCEPT PASS (pass=$PASS_COUNT fail=$FAIL_COUNT)"
    log_summary "logs: $LOG_DIR"
    log_summary "artifacts: $OUT_ROOT/packages"
    exit 0
fi
log_summary "RELEASE-ACCEPT FAIL (pass=$PASS_COUNT fail=$FAIL_COUNT)"
log_summary "logs: $LOG_DIR"
exit 1
