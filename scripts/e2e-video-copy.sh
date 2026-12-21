#!/usr/bin/env bash
# e2e-video-copy.sh — full-lane video-copy / v1 wire acceptance summary.
#
# Runs on isolated iceoryx2 roots/prefixes only (never wipes /tmp/iceoryx2):
#   1. capturer v1-only window test (U4/U6 capturer leg)
#   2. synthetic 1080p30 Debug bench: v1-only (1 write/frame) + dual/rollback (2 writes/frame)
#   3. host-streamer v1-only gateway e2e when SFU_E2E_WS_URL is exported (U6)
#   4. host-recorder v1-only MP4 e2e when the built host carries FFmpeg (U6)
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
FAIL=0
note() { echo "== $1"; }
fail() { echo "FAIL: $1"; FAIL=1; }

TMP=$(mktemp -d "${TMPDIR:-/tmp}/e2e-video-copy.XXXXXX")
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT

note "capturer v1-only window (isolated bus)"
cargo test -p mediaservo-host --test capturer_framebus v1_only_window_skips_v0_topic -- --nocapture \
    || fail "capturer v1-only window test"

note "synthetic 1080p30 Debug v1-only (1 SHM write/frame)"
bash scripts/bench-video-copy.sh --mode synthetic --profile debug --wire v1 --secs 6 --out "$TMP/v1.tsv" \
    || fail "synthetic debug v1-only bench"
cat "$TMP/v1.tsv" 2>/dev/null || true

note "rollback synthetic 1080p30 Debug dual v0+v1 (2 SHM writes/frame)"
bash scripts/bench-video-copy.sh --mode synthetic --profile debug --wire dual --secs 6 --no-build --out "$TMP/dual.tsv" \
    || fail "synthetic debug dual bench"
cat "$TMP/dual.tsv" 2>/dev/null || true
if [ -f "$TMP/v1.tsv" ] && [ -f "$TMP/dual.tsv" ]; then
    v1_w=$(awk -F'\t' 'NR==2 {print $6}' "$TMP/v1.tsv")
    dual_w=$(awk -F'\t' 'NR==2 {print $6}' "$TMP/dual.tsv")
    [ "$v1_w" = "1.00" ] || fail "v1 write_passes/frame=$v1_w (expected 1.00)"
    [ "$dual_w" = "2.00" ] || fail "dual write_passes/frame=$dual_w (expected 2.00)"
    echo "OK: wire flip/rollback passes/frame v1=$v1_w dual=$dual_w"
fi

note "host-streamer v1-only gateway e2e"
if [ -n "${SFU_E2E_WS_URL:-}" ]; then
    cargo test -p mediaservo-host --test streamer_e2e streamer_pushes_v1_only_through_gateway_to_server -- --nocapture \
        || fail "streamer v1-only e2e"
else
    echo "SKIP: SFU_E2E_WS_URL unset (external mediasoup fixture required)"
fi

note "host-recorder v1-only MP4 e2e"
cargo build -q -p mediaservo-host --bin host-recorder || fail "build host-recorder"
REC_BIN="$ROOT/target/debug/host-recorder"
cat > "$TMP/rec-probe.yaml" <<EOF
sources:
  - id: "cam0"
    mode: "generator"
record:
  enabled: true
  out_dir: "$TMP/recordings"
wire:
  legacy_v0: false
EOF
if [ -x "$REC_BIN" ]; then
    probe_out=$("$REC_BIN" --config "$TMP/rec-probe.yaml" --token "$TMP/missing.token" 2>&1 || true)
    if echo "$probe_out" | grep -q "no FFmpeg backend"; then
        echo "SKIP: host build carries no FFmpeg backend — recorder v1-only MP4 leg blocked (deck-disable D8)"
    else
        cargo test -p mediaservo-host --test recorder_e2e recorder_writes_mp4_from_capturer_frames_v1_only -- --ignored --nocapture \
            || fail "recorder v1-only MP4 e2e"
    fi
else
    fail "host-recorder binary missing after build"
fi

if [ "$FAIL" = 0 ]; then
    echo "PASS: e2e-video-copy (isolated bus; no live SHM touched)"
else
    echo "FAIL: e2e-video-copy"
fi
exit "$FAIL"
