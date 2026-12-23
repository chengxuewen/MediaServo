#!/usr/bin/env bash
# Topic catalog / legacy dialect gate.
# Canonical topic names live in crates/mediaservo-link/src/catalog.rs; legacy dialect aliases
# (`dialect_topic`, `video/raw/v1/*`, `raw_v1`) are forbidden in production sources.
# Usage: scripts/check-topic-catalog.sh [--self-test]
set -euo pipefail
cd "$(dirname "$0")/.."

SELF_TEST=0
[ "${1:-}" = "--self-test" ] && SELF_TEST=1

scan() {
    local root="$1"
    local fail=0
    local out

    # 1) dialect helper must be gone everywhere in crates/bindings/examples source.
    out=$(grep -rnE '\bdialect_topic\b' "$root/crates" "$root/bindings" "$root/examples" \
        --include='*.rs' --include='*.c' --include='*.cpp' --include='*.h' --include='*.hpp' \
        --exclude-dir=tests 2>/dev/null || true)
    if [ -n "$out" ]; then
        echo "FAIL: dialect_topic legacy helper remains:"
        echo "$out"
        fail=1
    fi

    # 2) legacy v1 alias / raw_v1 segment outside tests and explicit negative guards.
    out=$(grep -rnE 'video/raw/v1|raw_v1' "$root/crates" "$root/bindings" "$root/examples" \
        --include='*.rs' --include='*.c' --include='*.cpp' --include='*.h' --include='*.hpp' 2>/dev/null \
        | grep -v '/tests/' \
        | grep -v 'crates/mediaservo-link/src/catalog.rs' \
        | grep -v 'crates/mediaservo-link/src/bin/framebus_compat_pub.rs' \
        | grep -v 'crates/mediaservo-link/src/error.rs' \
        | grep -v 'crates/mediaservo-host/src/link_tokens.rs' \
        | grep -v 'examples/sdk/common/video_plane.hpp' \
        | grep -v 'examples/sdk/c/framebus_stats.c' \
        || true)
    if [ -n "$out" ]; then
        echo "FAIL: legacy v1 alias / raw_v1 literals remain outside allowed guards:"
        echo "$out"
        fail=1
    fi

    # 3) business source must not format canonical topic names by hand outside catalog/migrations.
    out=$(grep -rnE 'format!\("(video/raw|video/proc|vision|telemetry/video|telemetry/stream|diag/log|telemetry/server)/' \
        "$root/crates" "$root/bindings" "$root/examples" \
        --include='*.rs' 2>/dev/null \
        | grep -v '/tests/' \
        | grep -v 'crates/mediaservo-link/src/catalog.rs' \
        | grep -v 'crates/mediaservo-link/src/error.rs' \
        | grep -v 'crates/mediaservo-host/src/link_tokens.rs' \
        | grep -v 'crates/mediaservo-link/src/bin/framebus_compat_pub.rs' \
        || true)
    if [ -n "$out" ]; then
        echo "FAIL: hardcoded FrameBus topic formatting outside catalog.rs:"
        echo "$out"
        fail=1
    fi

    return "$fail"
}

if [ "$SELF_TEST" = 1 ]; then
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    mkdir -p "$tmp/crates/bad/src" "$tmp/bindings" "$tmp/examples"
    echo 'let t = "video/raw/v1/cam0";' > "$tmp/crates/bad/src/lib.rs"
    if scan "$tmp" >/dev/null 2>&1; then
        echo "FAIL: catalog gate self-test did not catch a seeded legacy alias"
        exit 1
    fi
    rm -rf "$tmp/crates/bad"
    if ! scan "$tmp" >/dev/null 2>&1; then
        echo "FAIL: catalog gate self-test false-positive on clean tree"
        exit 1
    fi
    echo "TOPIC CATALOG SELF-TEST PASS"
    exit 0
fi

if scan "$PWD"; then
    echo "TOPIC CATALOG PASS"
else
    exit 1
fi
