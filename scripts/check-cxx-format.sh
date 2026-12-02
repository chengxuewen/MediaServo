#!/usr/bin/env bash
# check-cxx-format — public SDK header format gate (plan sdk-header-quality, rulings 1/9/7).
#
# Style: bindings/.clang-format. Exemptions: .clang-format-ignore (other bindings until their
# own round, plus the vendored tl header) — clang-format applies that file per input, so the
# walk below stays recursive and new headers are covered automatically.
#
# Tool: clang-format 23.1.x. Pinned in pixi `dev` (`clang-format = "23.1.4"`) and installed in
# CI with the same version: a different major rewraps the same code and makes the gate flap.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

REQUIRED_VERSION='23.1.'

find_cf() {
    if [ -n "${CLANG_FORMAT:-}" ]; then printf '%s' "$CLANG_FORMAT"; return 0; fi
    local c
    for c in .pixi/envs/*/bin/clang-format; do
        [ -x "$c" ] && { printf '%s' "$c"; return 0; }
    done
    command -v clang-format 2>/dev/null || return 1
}

CF=$(find_cf) || {
    echo "FAIL: clang-format not found (run \`pixi install\`, or set CLANG_FORMAT=<path>)" >&2
    exit 2
}
ver=$("$CF" --version 2>/dev/null | head -1)
case "$ver" in
    *"$REQUIRED_VERSION"*) ;;
    *)
        echo "FAIL: $CF reports '$ver'; this gate is pinned to clang-format $REQUIRED_VERSION" >&2
        exit 2
        ;;
esac

# Negative proof: a deliberately mis-formatted file inside the styled tree must be rejected.
if [ "${1:-}" = "--self-test" ]; then
    tmp="bindings/cxx/mediaservo-link-cxx/include/mediaservo/.format-selftest.hpp"
    trap 'rm -f "$tmp"' EXIT
    printf 'int  main(){return 0;}\n' >"$tmp"
    if "$CF" --dry-run --Werror "$tmp" >/dev/null 2>&1; then
        echo "FAIL: self-test — a mis-formatted file passed the gate" >&2
        exit 1
    fi
    echo "OK: check-cxx-format self-test (mis-formatted input rejected)"
    exit 0
fi

mapfile -t files < <(
    find bindings/c bindings/cxx -path '*/include/mediaservo/*' \( -name '*.h' -o -name '*.hpp' \) |
        sort
)
[ "${#files[@]}" -gt 0 ] || { echo "FAIL: no SDK headers matched" >&2; exit 2; }

echo "check-cxx-format: $("${CF}" --version | head -1) over ${#files[@]} header(s)"
if "${CF}" --dry-run --Werror "${files[@]}"; then
    echo "OK: check-cxx-format ($(grep -v '^#' .clang-format-ignore | grep -c .) file(s) exempted via .clang-format-ignore)"
    exit 0
fi
echo "FAIL: run \`$CF -i <file>\` (same version) or fix the diff above" >&2
exit 1