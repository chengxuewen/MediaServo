#!/usr/bin/env bash
# 36B FrameMeta layout gate (PLAN §1.7 B0a): compile a C and a C++ probe, assert size + every field offset.
# The prefix is frozen for all wire majors; changing it must be an intentional edit to common.h and this baseline.
set -euo pipefail
cd "$(dirname "$0")/.."

CC="${CC:-cc}"
CXX="${CXX:-c++}"
EXPECTED="size=36 seq=0 width=8 height=12 format=16 version=17 is_keyframe=18 reserved=19 ts_mono_ns=20 ts_epoch_ns=28"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

cat > "$tmp/probe.c" <<'EOF'
#include <stddef.h>
#include <stdio.h>
#include "mediaservo/common.h"
int main(void) {
    printf("size=%zu seq=%zu width=%zu height=%zu format=%zu version=%zu "
           "is_keyframe=%zu reserved=%zu ts_mono_ns=%zu ts_epoch_ns=%zu\n",
           sizeof(mediaservo_frame_meta_t),
           offsetof(mediaservo_frame_meta_t, seq),
           offsetof(mediaservo_frame_meta_t, width),
           offsetof(mediaservo_frame_meta_t, height),
           offsetof(mediaservo_frame_meta_t, format),
           offsetof(mediaservo_frame_meta_t, version),
           offsetof(mediaservo_frame_meta_t, is_keyframe),
           offsetof(mediaservo_frame_meta_t, reserved),
           offsetof(mediaservo_frame_meta_t, ts_mono_ns),
           offsetof(mediaservo_frame_meta_t, ts_epoch_ns));
    return 0;
}
EOF

cat > "$tmp/probe.cpp" <<'EOF'
#include <cstddef>
#include <cstdio>
#include "mediaservo/common.h"
int main() {
    std::printf("size=%zu seq=%zu width=%zu height=%zu format=%zu version=%zu "
                "is_keyframe=%zu reserved=%zu ts_mono_ns=%zu ts_epoch_ns=%zu\n",
                sizeof(mediaservo_frame_meta_t),
                offsetof(mediaservo_frame_meta_t, seq),
                offsetof(mediaservo_frame_meta_t, width),
                offsetof(mediaservo_frame_meta_t, height),
                offsetof(mediaservo_frame_meta_t, format),
                offsetof(mediaservo_frame_meta_t, version),
                offsetof(mediaservo_frame_meta_t, is_keyframe),
                offsetof(mediaservo_frame_meta_t, reserved),
                offsetof(mediaservo_frame_meta_t, ts_mono_ns),
                offsetof(mediaservo_frame_meta_t, ts_epoch_ns));
    return 0;
}
EOF

INC="bindings/c/include"
"$CC" -std=c11 -Wall -Wextra -Werror -I "$INC" "$tmp/probe.c" -o "$tmp/probe_c"
"$CXX" -std=c++11 -Wall -Wextra -Werror -I "$INC" "$tmp/probe.cpp" -o "$tmp/probe_cpp"

c_out="$("$tmp/probe_c")"
cpp_out="$("$tmp/probe_cpp")"

fail=0
if [ "$c_out" != "$EXPECTED" ]; then
    echo "FAIL: C layout mismatch"
    echo "  expected: $EXPECTED"
    echo "  actual:   $c_out"
    fail=1
fi
if [ "$cpp_out" != "$EXPECTED" ]; then
    echo "FAIL: C++ layout mismatch"
    echo "  expected: $EXPECTED"
    echo "  actual:   $cpp_out"
    fail=1
fi

[ "$fail" -eq 0 ] && echo "FRAME META LAYOUT PASS ($EXPECTED)" || exit 1