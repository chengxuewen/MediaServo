#!/usr/bin/env bash
# all-gates — local merged gate for the 14 ci.yml jobs (verified 09-18: the remote has no Actions runner,
# this script = the gate's real execution form; ci.yml stays for auto-activation on the GitHub mirror day, both forms share one semantics).
# Usage: pixi run all-gates [--full]
#   Default quick: static/compile/pure-test gates; --full adds heavy gates (bindings assembly/cxx/gui/gstreamer/deploy/packaging).
#   mediasoup e2e / weaknet gates = auto-SKIP while port 9800 is occupied (PIT-192 live-instance mutual exclusion).
# Honesty principle: outstanding lint debt (logged in the V batch) stays red — no downgrade, no whitelist — it goes green when paid off.
set -uo pipefail
cd "$(dirname "$0")/.."
FULL=0; [ "${1:-}" = "--full" ] && FULL=1
# PIT-193: MESON vars inherited from the parent shell change the build fingerprint → rebuild conflicts; clear inside the task
unset MESON_ARGS MESON 2>/dev/null || true
declare -a RESULTS=() FAILS=0 SKIPS=0 REQ_SKIPS=0
GATE_FACE="${MEDIASERVO_GATE_FACE:-host-pixi}"
WORK_TMP="${TMPDIR:-/tmp}"
mkdir -p "$WORK_TMP"
PIXI="${PIXI_BIN:-pixi}"
PASS() { RESULTS+=("✅ $1"); }
FAIL() { RESULTS+=("❌ $1"); FAILS=$((FAILS+1)); }
SKIP() { RESULTS+=("⏭️ $1 (skip: $2)"); SKIPS=$((SKIPS+1)); }
REQ_SKIP() { RESULTS+=("⏭️ $1 (REQUIRED skip: $2)"); SKIPS=$((SKIPS+1)); REQ_SKIPS=$((REQ_SKIPS+1)); FAILS=$((FAILS+1)); }
gate() {  # gate <name> <command...> (per-gate mktemp log — first run caught a shared-name race)
    local name=$1 log fail_log; shift
    log=$(mktemp "$WORK_TMP/all-gate.XXXXXX")
    fail_log="$WORK_TMP/all-gate-fail-$(echo "$name" | tr ' /' '__').log"
    echo "▶ $name"
    if "$@" >"$log" 2>&1; then PASS "$name"; rm -f "$log"
    else FAIL "$name"; mv "$log" "$fail_log"
         # keep a workspace-visible copy (container /tmp dies with the run —
         # twice a failing gate's evidence was unrecoverable post-exit). Anchored to
         # the context-aware build-root (parent ms_rtc/build, else submodule build).
         _gl="${MSRTC_BUILD_ROOT:-$PWD/build}/gate-logs"; mkdir -p "$_gl" 2>/dev/null || true
         cp "$fail_log" "$_gl/all-gate-fail-$(echo "$name" | tr ' /' '__').log" 2>/dev/null || true
         echo "   ↳ $(grep -m1 -E "^error" "$fail_log" 2>/dev/null | cut -c1-80)"; fi
}
port_busy() {
    local ss_bin
    ss_bin="$(command -v ss 2>/dev/null || true)"
    [ -n "$ss_bin" ] || ss_bin=/usr/sbin/ss
    [ -x "$ss_bin" ] || return 1
    "$ss_bin" -tln 2>/dev/null | grep -q ':9800 '
}

# ── gate checker face (SR6 P3): checker logics live in tools/mediaservo-gates (N4 ruling A′) ──
gate "build mediaservo-gates"      cargo build -q -p mediaservo-gates
# Agent single-source layer (plan agent-infra-thin-shell): generated view and guards.
gate "agent single source"         python3 scripts/agents/cli.py check
gate "agent toolchain"             bash scripts/agents/tools-check.sh
gate "mcp registry"               python3 scripts/agents/gate_mcp.py
gate "mcp mcap selftest"          "$PIXI" run -e mcap mcp-selftest-mcap
gate "design-library tests"       python3 -m unittest discover -s .agents/skills/design-library/scripts/tests -q
# Book structure: check-only; SKIPs when build/book-src/SUMMARY.md is absent (bare clone).
gate "book structure"              python3 scripts/book/book-check.py --structure

# Documentation quality: language, dead links, overclaims (C1).
gate "english gate self-test"      bash scripts/check-english-only.sh --self-test
gate "english only"               bash scripts/check-english-only.sh
gate "brand neutrality"           bash scripts/gate-brand-neutrality.sh
# field must not depend on deck again (D230 severance, ruling B 2026-12-09).
gate "no deck in field"            bash scripts/gate-no-deck.sh
# examples registry follows cargo metadata (T1); pure-manifest gate, quick-safe.
gate "example registry"            bash scripts/gate-example-registry.sh
gate "prod compose safety"        bash scripts/gate-prod-compose-safety.sh
gate "docs link self-test"        python3 scripts/agents/check_docs_links.py --self-test
gate "docs links"                 python3 scripts/agents/check_docs_links.py
gate "docs numbering"             python3 scripts/agents/check_docs_numbers.py
gate "promises self-test"         python3 scripts/agents/check_promises.py --self-test
gate "doc promises"               python3 scripts/agents/check_promises.py
gate "auth hardening (M1)"         bash scripts/e2e-admin-auth.sh
gate "device identity (M2)"        bash scripts/e2e-device-enroll.sh
gate "PSK zero surface (M3)"      bash scripts/gate-no-psk-surface.sh
if port_busy; then SKIP "admin ui (M6)" "port 9800 busy"; else gate "admin ui (M6)" bash scripts/e2e-admin-ui.sh; fi

# ── fmt job, three fragments ──
gate "fmt --check (incremental)"  bash -c '
  base=$(git rev-parse --abbrev-ref "@{u}" 2>/dev/null || echo HEAD)
  files=$(git diff --name-only "$base" -- "*.rs")
  [ -z "$files" ] && { echo "no changed .rs files (base $base)"; exit 0; }
  echo "checking $(echo "$files" | grep -c .) changed files (base $base)"
  # cargo fmt (crate mode) is the authority: bare rustfmt --check on bin main
  # files disagrees with crate mode about the doc-comment gap (PIT-200 family,
  # measured) — per-crate check keeps the incremental scope without the drift
  for c in $(cargo metadata --no-deps --format-version 1 2>/dev/null | python3 -c "import json,sys; print(" ".join(p["name"] for p in json.load(sys.stdin)["packages"]))"); do
    cargo fmt --check -p "$c" || exit 1
  done'
gate "changelog markers (F11-X)"  target/debug/mediaservo-gates changelog
gate "wire changelog pairing (G3)"  bash scripts/gate-wire-changelog.sh
gate "bindings version parity"    target/debug/mediaservo-gates parity
gate "release pins (D303)"        target/debug/mediaservo-gates release-pins
gate "package rpath self-test"    bash scripts/gate-package-rpath.sh --self-test
gate "version rc scheme"          bash scripts/e2e-version-rc.sh
gate "crate literal versions"     bash -c '
  hits=$(git ls-files "*Cargo.toml" | grep -Ev "^(Cargo.toml$|vendor/)" | xargs -r grep -l "^version = \"" || true)
  [ -z "$hits" ] || { echo "$hits"; exit 1; }
'
gate "crate lanes reconciliation" target/debug/mediaservo-gates lanes
if [ -f "$PWD/../../scripts/gate-py-retirement.sh" ]; then # SR6 P4: tracked .py minus the allowlist = 0, permanently (checker spans both repos = parent-owned)
    gate "python retirement closure"  bash "$PWD/../../scripts/gate-py-retirement.sh" --final
else
    SKIP "python retirement closure" "parent release shell not colocated (standalone checkout)"
fi

# ── shell face (adjudication 7=A+: entry contract + golden snapshot + shellcheck; B1) ──
gate "entry contract (E1-E3+golden)"  bash scripts/gate-entry-contract.sh
SC_BIN="$(command -v shellcheck || true)"
[ -z "$SC_BIN" ] && SC_BIN="$PWD/.pixi/envs/default/bin/shellcheck"
if [ -x "$SC_BIN" ]; then
    gate "shellcheck mediaservo.sh (warning+)"  "$SC_BIN" -S warning mediaservo.sh
    gate "shellcheck verify-deploy.sh"  "$SC_BIN" -S warning scripts/verify-deploy.sh
    if [ -f "$PWD/../../msrtc.sh" ]; then # parent shell colocated (same standalone-checkout pattern as py-retirement above)
        gate "shellcheck parent shell (warning+)"  "$SC_BIN" -S warning "$PWD/../../msrtc.sh"
    else
        SKIP "shellcheck parent shell" "parent shell not colocated (standalone checkout)"
    fi
else
    SKIP "shellcheck" "pixi default env not installed (pixi install -e default)"
fi
gate "verify-deploy self-test"  bash scripts/verify-deploy.sh --self-test
gate "bindings fresh self-test" bash scripts/check-bindings-fresh.selftest.sh

# ── compile surface ──
gate "check --workspace"          cargo check --workspace
gate "frame meta layout"          bash scripts/check-frame-meta-layout.sh
gate "topic catalog"              bash scripts/check-topic-catalog.sh
gate "topic catalog self-test"    bash scripts/check-topic-catalog.sh --self-test
# J3 negative gate: on a box without X11 headers an EXPLICIT viewer build must refuse
# (it must never silently produce a dummy-only binary). The all-targets form is covered
# by the "gui example" gate below, which must stay green there.
if [ ! -f /usr/include/X11/Xlib.h ]; then
    gate "viewer x11 gate"        bash -c 'bash mediaservo.sh build example framebus_viewer >/dev/null 2>&1; [ $? -ne 0 ]'
else
    SKIP "viewer x11 gate" "X11 dev headers present (the explicit build is the normal path)"
fi
gate "clippy -D --workspace"      cargo clippy --workspace -- -D warnings
gate "server stub --all-targets"  cargo test -p mediaservo-server --no-default-features --all-targets -- --test-threads=1 # known g3 parallel-race flake (09-11/09-18 double evidence); gate = deterministic verdict
if [ "$FULL" = 1 ]; then
    gate "on-demand publish (isolated required)" bash scripts/e2e-on-demand-publish.sh
else
    gate "on-demand publish (isolated required)" bash scripts/e2e-on-demand-publish.sh --quick
fi

# ── test surface ──
gate "test --workspace (lib)"     cargo test --workspace --lib
# unified-logging T4.2/T4.6: quick deterministic logging contract + raw-print gate.
# Host integration e2e that needs FrameBus/SFU/clean bus stays in the full lane.
gate "daemon logging selftest"    bash scripts/check-daemon-logging.selftest.sh
gate "host logging contract"      cargo test -p mediaservo-host --test logging_contract
gate "foxglove config"            cargo test -p mediaservo-host --test foxglove_config
gate "host logging deterministic" cargo test -p mediaservo-host --test capturer_framebus --test capture_stats_baseline
gate "host logging bin units"     cargo test -p mediaservo-host --bin host-capturer --bin host-streamer --bin host-diag --bin host-controller --bin host-emergency --bin host-recorder --bin host-agent --bin host-audio
gate "host token acl preflight"   cargo test -p mediaservo-host --test token_cli --test doctor --test config_cli --test token_runtime_acl --test token_migration
gate "link version/attrs"         cargo test -p mediaservo-link --test version_mismatch --test acl --test token
gate "server diag bin units"      cargo test -p mediaservo-server --no-default-features --bin server-diag
gate "v1 fuzz (frame_v1)"         cargo test -p mediaservo-link --lib frame_v1
# video-copy T1/T2/T3/T5: U1-U5 targeted unit/e2e surface (isolated bus in tests).
gate "video-copy unit"            bash -c 'cargo test -p mediaservo-link --test framebus --test framebus_multiproc --test frame && cargo test -p mediaservo-media --lib && cargo test -p mediaservo-host --test capturer_framebus'
gate "openapi validate"           target/debug/mediaservo-gates openapi
# ffmpeg edge stays on host-recorder only (T5). The gate script skips itself
# (exit 2) when artifacts are missing, but gate() treats any nonzero as FAIL —
# so the SKIP decision lives HERE (port_busy precedent): quick does not build
# the 12 artifacts, full re-runs the same gate after its build legs (N3
# backstop arrangement).
if [ -f target/debug/host-recorder ] && [ -f target/debug/libmediaservo_deck.so ]; then
    gate "ffmpeg isolation"       bash scripts/gate-ffmpeg-isolation.sh
else
    SKIP "ffmpeg isolation" "12 artifacts not built (quick builds none; full re-runs it)"
fi

# ── heavy gates (--full) ──
if [ "$FULL" = 1 ]; then
    gate "build-c cdylibs"        "$PIXI" run build-c
    gate "wire v1 isolated e2e"   bash scripts/e2e-framebus-wire-v1.sh --isolated
    gate "wire v1 negative e2e"   bash scripts/e2e-framebus-wire-v1.sh --isolated --negative
    # full backstop (N3): the build legs above have run; assert the matrix here.
    # Same SKIP-shape rule as quick: the decision is made here, not exit-2.
    if [ -f target/debug/host-recorder ] && [ -f target/debug/libmediaservo_deck.so ]; then
        gate "ffmpeg isolation (full backstop)"  bash scripts/gate-ffmpeg-isolation.sh
    else
        SKIP "ffmpeg isolation (full backstop)" "artifacts still missing after build legs"
    fi
    gate "test-cxx"               bash -c 'LD_LIBRARY_PATH=$PWD/target/debug bash scripts/test-cxx.sh'
    gate "abi drift+client"       bash -c 'bash scripts/check-abi-drift.sh && bash scripts/check-abi-client.sh'
    # Ceiling self-test only (2026-12-14): the daily lane has no package to
    # scan (out/packages is a gitignored build product), so this proves the
    # detector can fail rather than pretending to have checked anything. The
    # real scan rides the package verbs (mediaservo.sh _ms_package).
    gate "abi ceiling self-test"  bash scripts/gate-abi-ceiling.sh --self-test
    gate "delivery smoke"         bash scripts/e2e-delivery.sh
    # diag-blackbox ruling 23=A: the black-box runtime gate (oxmgr + python mcap
    # install on a CI runner; locally the script SKIPs those two legs).
    gate "diag e2e"               bash scripts/e2e-diag.sh
    gate "server diag e2e"        bash scripts/e2e-server-diag.sh
    # unified-logging T4.6/T5.8: full host integration suite + Foxglove bridge e2e
    gate "host e2e (full)"        cargo test -p mediaservo-host --tests
    gate "foxglove bridge security" cargo test -p mediaservo-host --test foxglove_bridge_security
    gate "e2e foxglove bridge"    bash scripts/e2e-foxglove-bridge.sh
    gate "e2e foxglove bridge server" bash scripts/e2e-foxglove-bridge-server.sh
    gate "e2e foxglove live mcp"  bash scripts/e2e-foxglove-live-mcp.sh
    gate "deploy host e2e"        bash scripts/e2e-deploy-host.sh
    gate "deploy profile e2e"     bash scripts/e2e-deploy-profile.sh
    gate "diag delivery e2e"      bash scripts/e2e-deliver-diag.sh
    gate "mcp mcap perf"          "$PIXI" run -e mcap mcp-perf-mcap
    # Packaging lane (host + sdk-field tars, extraction, doctor + start/stop
    # smoke). oxmgr is a hard packaging dependency (the host tree ships the
    # process manager): a box with it in PATH or ~/.cache/oxmgr runs the gate,
    # anything else skips with the install hint instead of a red gate.
    if command -v oxmgr >/dev/null 2>&1 || ls -1d "$HOME"/.cache/oxmgr/oxmgr-v*/oxmgr >/dev/null 2>&1; then
        gate "package e2e"        bash scripts/e2e-package.sh
    else
        SKIP "package e2e" "no oxmgr in PATH or ~/.cache/oxmgr (packaging needs the process manager)"
    fi
    gate "sdk examples (B1)"      bash scripts/e2e-sdk-examples.sh
    gate "sdk tree (S1a)"         bash scripts/e2e-sdk-tree.sh
    gate "sdk legs (S3)"          bash scripts/e2e-sdk-legs.sh
    gate "link compat matrix"     bash scripts/e2e-link-compat.sh
    gate "auth multiuser"         bash scripts/e2e-auth-multiuser.sh
    gate "multipublish bench"     bash scripts/bench-multipublish.sh
    gate "video-copy e2e"         bash scripts/e2e-video-copy.sh
    gate "gui example"            bash -c 'MSRTC_RUN_SECS=0 bash mediaservo.sh build example && ctest --test-dir target/examples/build -R core --output-on-failure'
    gate "viewer dummy"           bash scripts/e2e-viewer.sh
    gate "viewer ui layout"       bash scripts/e2e-viewer-ui.sh
    gate "framebus tools (G4)"    bash scripts/e2e-framebus-tools.sh
    gate "gstreamer"              "$PIXI" run test-gstreamer
    if port_busy; then REQ_SKIP "mediasoup e2e" "live instance on 9800, PIT-192"
    else gate "mediasoup"         cargo test -p mediaservo-server --features sfu-mediasoup; fi
else
    SKIP "7 heavy gates" "--full not given"
fi

# leaked-tracked gate pair runs BEFORE the summary so its verdict appears in it
gate "cxx header format"       bash scripts/check-cxx-format.sh
gate "tracked-file leaks"      bash scripts/check-leaks.sh
gate "leaks self-test"         bash scripts/check-leaks.sh --self-test

echo; echo "════════ all-gates summary ════════"
printf '%s\n' "${RESULTS[@]}"
echo "══════════════════════════════════════"
# census row (C46 extension): pass/skip/fail counts + skip list + execution
# face — skips must never read as green (vacuous-green family), the counts make
# them loud; evidence lines elsewhere name this face.
if [ "$FAILS" = 0 ] && [ "$REQ_SKIPS" = 0 ]; then echo "ALL-GATES: PASS"; fi
[ "$FAILS" = 0 ] || echo "ALL-GATES: $FAILS FAILED (required skips=$REQ_SKIPS)"
_np=0; for r in "${RESULTS[@]}"; do case "$r" in ✅*) _np=$(( _np + 1 ));; esac; done
echo "census (face=$GATE_FACE): pass=$_np skip=$SKIPS required_skips=$REQ_SKIPS fail=$FAILS"
for r in "${RESULTS[@]}"; do case "$r" in ⏭️*) echo "  $r";; esac; done
[ "$FAILS" = 0 ] && [ "$REQ_SKIPS" = 0 ] || exit 1
