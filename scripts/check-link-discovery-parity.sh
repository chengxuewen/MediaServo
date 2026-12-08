#!/usr/bin/env bash
# link-discovery parity: the C header and the C++ header must walk the same relative roots.
#
# Two parallel implementations (examples/sdk/common/link_discovery.{h,hpp}) are intentional:
# the C tools are C11 and cannot include the C++ header. A drift in the search table makes a
# debug tool silently read another instance's bus, so pin the relative-root table.
#
# The two files express the same list differently (C: `rels_tail[]` prefix literals; C++:
# `std::string("../") + instance_rel` inline literals), so this extracts the *path prefix
# literals* from each and compares the sets. Anything that is a bare identifier (instance_rel)
# is the shared third component and is ignored on both sides.
set -euo pipefail
cd "$(dirname "$0")/.."

C_HDR="examples/sdk/common/link_discovery.h"
CXX_HDR="examples/sdk/common/link_discovery.hpp"

[ -f "$C_HDR" ] || { echo "FAIL: missing $C_HDR" >&2; exit 2; }
[ -f "$CXX_HDR" ] || { echo "FAIL: missing $CXX_HDR" >&2; exit 2; }

# C prefixes: the rels_tail block literals, minus the empty root.
c_rels=$(awk '/rels_tail\[\] *= *\{/,/\};/' "$C_HDR" \
    | sed 's/.*{//; s/};.*//' | tr ',' '\n' \
    | grep -oE '"[^"]*"' | tr -d '"' | sed '/^$/d' | sort -u)

# C++ prefixes: every `std::string("<prefix>")` literal in the rels block.
cxx_rels=$(awk '/rels *= *\{/,/\};/' "$CXX_HDR" \
    | grep -oE 'std::string\("[^"]*"\)' | sed 's/std::string("//; s/")//' | sort -u)

fail=0

if [ "$c_rels" != "$cxx_rels" ]; then
    echo "FAIL: link-discovery relative-root prefixes drifted" >&2
    echo "--- C ($C_HDR) ---" >&2; printf '%s\n' "$c_rels" >&2
    echo "--- C++ ($CXX_HDR) ---" >&2; printf '%s\n' "$cxx_rels" >&2
    fail=1
fi

n_c=$(printf '%s\n' "$c_rels" | grep -c . || true)
if [ "$n_c" -ne 4 ]; then
    echo "FAIL: expected 4 shared prefixes (../, ../../, ../../host/, out/host/), got $n_c" >&2
    fail=1
fi

if [ "$fail" -eq 0 ]; then
    echo "OK: link-discovery prefixes agree ($n_c): $(printf '%s' "$c_rels" | paste -sd' ')"
else
    exit 1
fi