#!/usr/bin/env bash
# check-on-demand-docs.sh — verify on-demand publish templates, module/deployment/ops manuals and changelog.
# Default invocation runs positive checks plus a negative self-test (missing item must fail).
set -uo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

fail=0
ok() { printf 'PASS %s\n' "$1"; }
bad() { printf 'FAIL %s\n' "$1"; fail=1; }

check_file_has() {
    local file="$1" label="$2"; shift 2
    if [[ ! -f "$ROOT/$file" ]]; then bad "$label (missing file $file)"; return; fi
    for needle in "$@"; do
        if ! grep -Fq -- "$needle" "$ROOT/$file"; then
            bad "$label (missing '$needle' in $file)"
            return
        fi
    done
    ok "$label"
}

run_positive() {
    local base="${1:-$ROOT}"
    check_file_has_base "$base" "host-template" "crates/mediaservo-host/src/host.yaml.template" \
        "publish_mode" "always | on_demand" "stream_mode" "publish_mode: on_demand" "stream restart"
    check_file_has_base "$base" "server-template" "crates/mediaservo-server/src/lifecycle/templates.rs" \
        "demand:" "grace_ms" "retry_initial_ms" "retry_max_ms" "must be >= retry_initial_ms" "deny_unknown_fields"
    check_file_has_base "$base" "docs-07-protocols" "docs/modules/07-protocols.md" \
        "on_demand" "v5" "PublishDemand" "PublishState" "CloseConsumer" "ConsumerClosed" "publish_mode"
    check_file_has_base "$base" "docs-10-signaling" "docs/modules/10-signaling-architecture.md" \
        "on_demand" "desired" "observed" "generation" "keyframe pending"
    check_file_has_base "$base" "docs-13-server" "docs/modules/13-server-architecture.md" \
        "on_demand" "floor" "producer.pause" "media_missing" "consumer_id" "owner"
    check_file_has_base "$base" "docs-20-sdk" "docs/modules/20-sdk-api-contract.md" \
        "PublishGate" "PublishMode" "PublishingState" "FrameSubmit" "FrameMetadata" "peer" "start_video_frames" "3000 ms"
    check_file_has_base "$base" "docs-22-field-guide" "docs/modules/22-field-guide.md" \
        "publish_mode" "defaults.streams" "--publish-mode" "stream_mode" "on_demand" "start_video_frames"
    check_file_has_base "$base" "docs-29-operations" "docs/modules/29-operations.md" \
        "/api/admin/sfu/stats" "producer_exists" "transport_state" "rtp_packets_total" "rtp_bytes_total" \
        "consume_recv_us" "demand_observed_state" "dormant_ack_ts_us" "ON_DEMAND_STATE" "connected" "unknown"
    check_file_has_base "$base" "docs-31-upgrade" "docs/modules/31-upgrade-migration.md" \
        "v5" "always" "on_demand" "fallback" "rollback"
    check_file_has_base "$base" "docs-33-sfu" "docs/modules/33-sfu-mediasoup-integration.md" \
        "keyFramesEncoded" "keyFramesDecoded" "requestKeyFrame" "monotonic" "epoch_base"
    check_file_has_base "$base" "docs-34-deploy" "docs/modules/34-site-deployment.md" \
        "publish_mode" "always" "on_demand" "v5" "restart"
    check_file_has_base "$base" "docs-35-ops" "docs/modules/35-container-ops-manual.md" \
        "on_demand" "/api/admin/sfu/stats" "ON_DEMAND_STATE" "rollback" "troubleshoot"
    check_file_has_base "$base" "docs-03-client-host" "docs/modules/03-client-host.md" \
        "on_demand" "always" "warm"
    check_file_has_base "$base" "docs-30-testing" "docs/modules/30-testing-strategy.md" \
        "Quick" "Full" "acceptance-manifest.tsv" "e2e-on-demand-env.sh"
    check_file_has_base "$base" "changelog" "CHANGELOG.md" "publish_mode" "on_demand" "demand."
    check_file_has_base "$base" "manual-packaging-map" "mediaservo.sh" "34-site-deployment.md" "35-container-ops-manual.md"
    (( fail == 0 ))
}

check_file_has_base() {
    local base="$1" label="$2" file="$3"; shift 3
    if [[ ! -f "$base/$file" ]]; then bad "$label (missing file $file)"; return; fi
    for needle in "$@"; do
        if ! grep -Fq -- "$needle" "$base/$file"; then
            bad "$label (missing '$needle' in $file)"
            return
        fi
    done
    ok "$label"
}

# Negative self-test: a copy missing one manual section/field must fail.
run_negative_selftest() {
    local tmp
    tmp="$(mktemp -d "${TMPDIR:-/tmp}/odocs-selftest.XXXXXX")"
    trap 'rm -rf "$tmp"' RETURN
    mkdir -p "$tmp/docs/modules" "$tmp/crates/mediaservo-host/src" "$tmp/crates/mediaservo-server/src/lifecycle"
    # Build a minimal tree that satisfies all checks, then break one item at a time.
    cp "$ROOT/crates/mediaservo-host/src/host.yaml.template" "$tmp/crates/mediaservo-host/src/"
    cp "$ROOT/crates/mediaservo-server/src/lifecycle/templates.rs" "$tmp/crates/mediaservo-server/src/lifecycle/"
    cp "$ROOT/mediaservo.sh" "$tmp/mediaservo.sh"
    cp "$ROOT/CHANGELOG.md" "$tmp/CHANGELOG.md"
    for f in 03-client-host 07-protocols 10-signaling-architecture 13-server-architecture 20-sdk-api-contract 22-field-guide 29-operations 30-testing-strategy 31-upgrade-migration 33-sfu-mediasoup-integration 34-site-deployment 35-container-ops-manual; do
        cp "$ROOT/docs/modules/$f.md" "$tmp/docs/modules/$f.md"
    done
    # Broken host template field -> must fail.
    sed -i 's/publish_mode/removed_field/g' "$tmp/crates/mediaservo-host/src/host.yaml.template"
    local saved_fail=$fail
    if run_positive "$tmp" >/dev/null 2>&1; then
        printf 'FAIL docs-selftest-negative\n'; fail=1
    else
        printf 'PASS docs-selftest-negative\n'
        fail=$saved_fail
    fi
}

if [[ "${1:-}" == "--self-test" ]]; then
    # positive path + negative mutation check
    run_positive "$ROOT" >/dev/null
    local_ok=$?
    run_negative_selftest
    if (( local_ok != 0 || fail != 0 )); then
        printf 'DOCS-CHECK FAIL\n'
        exit 1
    fi
    printf 'DOCS-CHECK PASS\n'
    exit 0
fi

run_positive "$ROOT"
run_negative_selftest
if (( fail != 0 )); then
    printf 'DOCS-CHECK FAIL\n'
    exit 1
fi
printf 'DOCS-CHECK PASS\n'
exit 0
