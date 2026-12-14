#!/usr/bin/env bash
# check-bindings-fresh.sh — fail when an assembled SDK header is not the current source header.
#
# out/bindings is an assembly directory, so it drifts silently: edit a header, forget to
# re-assemble, and every consumer script compiles against an old API while reporting a
# compile error that points at the example, not at the stale tree. This gate names the
# real cause and the exact fix.
#
# Compared by content, never by mtime: a fresh clone has every mtime identical, so mtime
# cannot tell "assembled after the edit" from "assembled before it".
#
# Usage: check-bindings-fresh.sh [--sdk DIR]   (DIR defaults to $SDK_DIR or out/bindings)
# Exit: 0 fresh (or SDK outside this repo — a foreign tree is not our contract to police),
#       2 stale or missing.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
ROOT=$PWD
SDK=${SDK_DIR:-"$ROOT/out/bindings"}
if [ "${1:-}" = "--sdk" ]; then
    [ $# -ge 2 ] || { echo "usage: $0 [--sdk DIR]" >&2; exit 2; }
    SDK=$2
fi
[ -d "$SDK/include/mediaservo" ] || { echo "FAIL: $SDK/include/mediaservo missing (assemble the SDK first)" >&2; exit 2; }
# Resolve symlinks and relative segments so the "inside this repo" test and the
# ${src#"$ROOT"/} trimming below are done on the real path.
SDK=$(cd "$SDK" && pwd -P)

# A consumer may deliberately point --sdk at a previous release; only our own tree is asserted.
case "$SDK" in
    "$ROOT"/*) ;;
    *) echo "SKIP bindings freshness: $SDK is outside $ROOT"; exit 0 ;;
esac

# Source of truth = every header under bindings/**/include/, mirrored by relative path.
mapfile -t SRC_HEADERS < <(find "$ROOT"/bindings -path '*/include/*' \( -name '*.h' -o -name '*.hpp' \) -type f | sort)
mapfile -t DST_HEADERS < <(find "$SDK/include/mediaservo" \( -name '*.h' -o -name '*.hpp' \) -type f | sort)

# <rel> under include/ identifies a header on both sides (common.h, mediaservo/link.h, mediaservo/detail/result.hpp).
rel_of() { printf '%s\n' "${1#*/include/}"; }

stale=0
declare -A SRC_REL=() DST_REL=()
for f in "${SRC_HEADERS[@]}"; do SRC_REL["$(rel_of "$f")"]=$f; done
for f in "${DST_HEADERS[@]}"; do DST_REL["$(rel_of "$f")"]=$f; done

for rel in "${!SRC_REL[@]}"; do
    src=${SRC_REL[$rel]}
    dst=$SDK/include/$rel
    if [ ! -f "$dst" ]; then
        echo "STALE: $dst missing (source ${src#"$ROOT"/} was never assembled)" >&2; stale=1
    elif ! cmp -s "$dst" "$src"; then
        echo "STALE: $dst differs from ${src#"$ROOT"/}" >&2; stale=1
    fi
done
# A header deleted upstream but still sitting in the tree is a corpse the compiler can still pick up.
for rel in "${!DST_REL[@]}"; do
    [ -n "${SRC_REL[$rel]:-}" ] || { echo "STALE: $SDK/include/$rel has no source counterpart (removed upstream?)" >&2; stale=1; }
done

if [ "$stale" -ne 0 ]; then
    echo "FAIL: $SDK is not assembled from the current headers — run ./mediaservo.sh deploy bindings" >&2
    exit 2
fi
echo "OK: bindings headers fresh ($SDK)"
