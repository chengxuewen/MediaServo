#!/usr/bin/env bash
# gate-ffmpeg-isolation.sh — the ffmpeg edge must stay on host-recorder ONLY.
#
# T5 (2026-12-09): ffmpeg-sys's cargo:rustc-link-lib metadata rides rlib
# dependency edges and lands on EVERY dependent bin at link time — even when
# the bin's av symbol references are 0 (measured: host-agent UND=0, NEEDED=5).
# The narrowing keeps the edge only on host-recorder (required-features).
# This gate makes any regression ("coupling recurrence") a red light instead
# of an archaeology session.
#
# Full-matrix assertion (N2 ruling A): host 7 bins av NEEDED = 0,
# host-recorder = 0 (deck-disable round 2026-12-09 D1: the recorder no longer carries the
# ffmpeg edge — it rides the bare package build and deck sits in its no-feature
# state; the baseline was 6 before that round),
# libmediaservo_deck.so = 7 (deck-c builds with backend-ffmpeg; the
# full av set: avcodec/avdevice/avfilter/avformat/avutil/swscale/swresample — the old
# baseline "4" was a partial-closure stale artifact, corrected 2026-12-09 T2 re-verify),
# the other SDK .so = 0.
# NOTE: deck-c is a BINDINGS face, not part of the host output tree (the host leg
# stages only libmediaservo_link.so*), so deck.so=7 stays asserted while deck is
# disabled on the host face.
# Two baselines must not be conflated: the NEEDED counts here are DT_NEEDED
# entries; the 19/8/34 export-whitelist numbers (T2) are symbol counts.
#
# Preconditions (N3 ruling A): the probe list is exactly the assertion list
# (12 artifacts: 8 bins + 4 .so). ANY missing artifact -> SKIP with a reason
# ("not built" must not masquerade as "regression"); all-gates mounts this
# gate in BOTH quick and full modes — full is the backstop for a permanently
# skipped quick gate.
set -uo pipefail
cd "$(dirname "$0")/.."

PROFILE="${1:-debug}"

# name:expected  (the recorder face builds into the same target dir)
BINS="mediaservo-host:0 host-agent:0 host-capturer:0 host-streamer:0
      host-controller:0 host-emergency:0 host-audio:0 host-legacy:0
      host-recorder:0"
SOS="libmediaservo_deck.so:7 libmediaservo_field.so:0 libmediaservo_client.so:0 libmediaservo_link.so:0"

# ── precondition: all 12 artifacts exist, else SKIP (whole gate) ───────────
missing=0
for pair in $BINS $SOS; do
    art="target/$PROFILE/${pair%%:*}"
    [ -f "$art" ] || { missing=1; echo "MISS: $art"; }
done
if [ "$missing" -ne 0 ]; then
    # The mount site (all-gates.sh) pre-checks artifact presence and SKIPs the
    # whole gate there; reaching this branch means the artifacts vanished
    # between mount-time and run-time — that is a red, not a skip.
    echo "FAIL: ffmpeg-isolation — artifacts vanished between mount and run (re-run the build legs)"
    exit 1
fi

# ── assertion: av NEEDED counts per artifact ────────────────────────────────
FAIL=0
check() {  # <path> <expected>
    local got
    got=$(readelf -d "$1" 2>/dev/null | grep -cE 'NEEDED.*lib(av|sw)')
    if [ "$got" -ne "$2" ]; then
        echo "FAIL: $1 av NEEDED=$got, expected $2 (coupling recurrence — an ffmpeg edge reached this artifact)"
        FAIL=1
    fi
}

for pair in $BINS $SOS; do
    check "target/$PROFILE/${pair%%:*}" "${pair##*:}"
done

if [ "$FAIL" -eq 0 ]; then
    echo "OK: ffmpeg isolation holds (7 bins=0, recorder=0, deck.so=7, field/client/link.so=0; profile $PROFILE)"
fi
exit $FAIL