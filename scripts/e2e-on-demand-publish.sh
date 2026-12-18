#!/usr/bin/env bash
# e2e-on-demand-publish.sh — isolated on-demand publishing acceptance entry.
# Usage: bash scripts/e2e-on-demand-publish.sh [--quick|--soak] [--only-t1]
# Runs all frozen acceptance suites inside the isolated helper and writes evidence logs.
set -uo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
WS_ROOT="$(cd "$ROOT/../.." && pwd)"
MODE="full"
SOAK=0
ONLY_T1=0
for a in "$@"; do
    case "$a" in
        --quick) MODE="quick" ;;
        --soak) SOAK=1; MODE="soak" ;;
        --only-t1) ONLY_T1=1 ;;
        *) echo "unknown arg: $a" >&2; exit 2 ;;
    esac
done
PREFIX="${ON_DEMAND_SOAK_SECS:-}"
if [ "$SOAK" = 1 ] && [ -z "$PREFIX" ]; then
    export ON_DEMAND_SOAK_SECS=600
fi
if [ -z "${ON_DEMAND_IDLE_SECS:-}" ]; then
    export ON_DEMAND_IDLE_SECS=120
fi
if [ "$SOAK" = 1 ]; then
    export ON_DEMAND_LIVE_IDLE_SECS="${ON_DEMAND_SOAK_SECS:-600}"
else
    export ON_DEMAND_LIVE_IDLE_SECS="$ON_DEMAND_IDLE_SECS"
fi
EVID="${ON_DEMAND_EVIDENCE_DIR:-$WS_ROOT/docs/plans/on-demand-publish/evidence}"
mkdir -p "$EVID"
TS="$(date +%Y%m%d-%H%M%S)"
LOG="$EVID/e2e-on-demand-publish-${MODE}-${TS}.log"
FAIL=0
say() { printf '%s\n' "$*" | tee -a "$LOG"; }
run_suites() {
    local suites=("$@")
    if ! CHECK_MANIFEST_DETAIL_LOG="$LOG" bash "$WS_ROOT/3rdparty/MediaServo/scripts/e2e-on-demand-env.sh" with -- \
        bash "$WS_ROOT/3rdparty/MediaServo/scripts/check-test-manifest.sh" "${suites[@]}" >>"$LOG" 2>&1; then
        say "FAIL suites: ${suites[*]}"
        FAIL=1
    else
        say "PASS suites: ${suites[*]}"
    fi
}

say "== on-demand publish acceptance (${MODE}, soak=${SOAK}, idle=${ON_DEMAND_IDLE_SECS}s, live_idle=${ON_DEMAND_LIVE_IDLE_SECS}s) =="
# The isolated helper launches target/debug/mediaservo-server; make sure it matches the working tree.
pb="$(command -v pixi || true)"
if [ -z "$pb" ] && [ -x "$HOME/.pixi/bin/pixi" ]; then pb="$HOME/.pixi/bin/pixi"; fi
if [ -n "$pb" ]; then
    if ! (cd "$ROOT" && "$pb" run --manifest-path "$ROOT/pixi.toml" cargo build -q -p mediaservo-server --features sfu-mediasoup) >>"$LOG" 2>&1; then
        say "FAIL build mediaservo-server --features sfu-mediasoup"
        say "RESULT: FAIL"
        exit 1
    fi
else
    say "FAIL pixi not found (required to build mediaservo-server)"
    say "RESULT: FAIL"
    exit 1
fi
if [ "$ONLY_T1" = 1 ]; then
    run_suites field:on_demand_probe field:push_e2e tool:on_demand_env_selftest tool:test_manifest_selftest
    say "RESULT: $([ $FAIL -eq 0 ] && echo PASS || echo FAIL)"
    exit $FAIL
fi
if [ "$MODE" = "quick" ]; then
    run_suites tool:on_demand_env_selftest tool:test_manifest_selftest \
        field:on_demand_gate field:on_demand_e2e tool:on_demand_docs_check
else
    # Full/soak: all on-demand test suites + required regressions + docs/tool checks.
    run_suites tool:on_demand_env_selftest tool:test_manifest_selftest tool:on_demand_docs_check \
        common:on_demand_protocol host:translate server:on_demand_config server:demand_lib \
        server:on_demand field:on_demand_probe field:on_demand_gate field:on_demand_e2e field:push_e2e \
        host:on_demand_streamer_e2e host:on_demand_live
    run_suites regression:common_sig_vectors regression:server_full regression:field_push_full \
        regression:host_streamer_gateway regression:ts_client_test regression:ts_client_typecheck \
        regression:e2e_compat_v5
    if [ "$SOAK" = 1 ]; then
        say "soak window ${ON_DEMAND_LIVE_IDLE_SECS}s covered by host:on_demand_live (real host-streamer dormant zero-RTP)"
    fi
fi
say "RESULT: $([ $FAIL -eq 0 ] && echo PASS || echo FAIL)"
exit $FAIL
