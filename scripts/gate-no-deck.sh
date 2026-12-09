#!/usr/bin/env bash
# gate-no-deck.sh — mediaservo-field must not depend on mediaservo-deck.
#
# The 2026-12-09 severance (D230 superseded, ruling B) removed deck from field:
# capture/record/playback is depended on DIRECTLY by its consumers, never
# re-exported through field. This gate is the machine-checked guard against a
# silent regression.
#
# Why not a `compile_fail` doctest (G1 original form): on this machine every
# field doctest dies at LINK time (webrtc-sys objects need GLIBCXX_3.4.30, the
# resolved libstdc++ is older), and rustdoc counts a link failure as "compilation
# failed" — so `compile_fail` was satisfied unconditionally. A gate that runs
# `cargo tree` does not link anything and cannot be fooled that way.
#
# Judged twice (either hit = FAIL):
#   1. dependency graph: `cargo tree -p mediaservo-field` must not contain
#      mediaservo-deck (authoritative — resolves path+optional+feature edges).
#   2. Rust source: no `mediaservo_deck::` path anywhere under the crate
#      (catches a stray re-export left behind after the dependency is dropped).
set -uo pipefail
cd "$(dirname "$0")/.."

FAIL=0

deps=$(cargo tree -p mediaservo-field --prefix none 2>/dev/null || true)
if [[ -z "$deps" ]]; then
    echo "FAIL: cargo tree produced no output (broken toolchain is a red, not a skip)"
    exit 1
fi
if grep -q 'mediaservo-deck' <<<"$deps"; then
    echo "FAIL: mediaservo-field's dependency graph contains mediaservo-deck:"
    grep 'mediaservo-deck' <<<"$deps" | sed 's/^/  /'
    FAIL=1
fi

if hits=$(git grep -I -n 'mediaservo_deck' -- 'crates/mediaservo-field/**/*.rs' 2>/dev/null); then
    echo "FAIL: mediaservo-field source still references mediaservo_deck:"
    sed 's/^/  /' <<<"$hits"
    FAIL=1
fi

if [[ $FAIL -eq 0 ]]; then
    echo "OK: mediaservo-field has no mediaservo-deck dependency (graph + source clean)"
fi
exit $FAIL