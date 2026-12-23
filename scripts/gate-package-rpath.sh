#!/usr/bin/env bash
# gate-package-rpath.sh — PIT-347: packaged ELF RUNPATHs must stay relocatable and
# the shipped FrameBus tools must resolve libmediaservo_link.so.0 from the package.
#
# Usage:
#   gate-package-rpath.sh --self-test          # fast gate; exercises the CMake fixer
#   gate-package-rpath.sh <pkg.tar.gz> [...]   # full gate; validates real package tars
set -uo pipefail
# Resolve package arguments against the caller's cwd before cd'ing to repo root.
_args=()
for _a in "$@"; do
    case "$_a" in
        --self-test|/*) _args+=("$_a") ;;
        *) _args+=("$PWD/$_a") ;;
    esac
done
set -- "${_args[@]}"
cd "$(dirname "$0")/.."
FIX_SCRIPT="cmake/install-fix-framebus-rpath.cmake"

rpath_of() {
    readelf -d "$1" 2>/dev/null \
        | sed -n 's/.*(\(RPATH\|RUNPATH\)).*\[\(.*\)\].*/\2/p' \
        | head -1
}

if [ "${1:-}" = "--self-test" ]; then
    command -v cmake >/dev/null 2>&1 || { echo "FAIL: cmake missing"; exit 1; }
    command -v readelf >/dev/null 2>&1 || { echo "FAIL: readelf missing"; exit 1; }
    CC_BIN="${CC:-$(command -v cc || command -v gcc || command -v clang || true)}"
    [ -n "$CC_BIN" ] || { echo "FAIL: no C compiler for self-test"; exit 1; }
    TMP=$(mktemp -d)
    trap 'rm -rf "$TMP"' EXIT
    mkdir -p "$TMP/bin" "$TMP/lib"
    printf 'int main(void){return 0;}\n' > "$TMP/t.c"
    "$CC_BIN" "$TMP/t.c" -o "$TMP/bin/mediaservo-framebus-top" \
        -Wl,-rpath,"/build/target/debug:\$ORIGIN/../lib:/build/target/debug"
    "$CC_BIN" "$TMP/t.c" -o "$TMP/bin/other-tool" -Wl,-rpath,/build/target/debug
    cmake -DCMAKE_INSTALL_PREFIX="$TMP" -P "$FIX_SCRIPT" >/dev/null 2>&1 \
        || { echo "FAIL: self-test fixer script failed"; exit 1; }
    got=$(rpath_of "$TMP/bin/mediaservo-framebus-top")
    [ "$got" = '$ORIGIN/../lib' ] \
        || { echo "FAIL: self-test framebus RUNPATH='$got' (want \$ORIGIN/../lib)"; exit 1; }
    other=$(rpath_of "$TMP/bin/other-tool")
    [ "$other" = "/build/target/debug" ] \
        || { echo "FAIL: self-test rewrote unrelated tool RUNPATH='$other'"; exit 1; }
    echo "GATE-PACKAGE-RPATH ✓ self-test (framebus RUNPATH pinned; unrelated tool untouched)"
    exit 0
fi

[ "$#" -gt 0 ] || { echo "Usage: $0 [--self-test | <package.tar.gz> ...]"; exit 2; }
command -v readelf >/dev/null 2>&1 || { echo "FAIL: readelf missing"; exit 1; }

FAIL=0
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
idx=0
for tar_path in "$@"; do
    [ -f "$tar_path" ] || { echo "FAIL: missing package $tar_path"; exit 1; }
    idx=$((idx + 1))
    xdir="$TMP/x$idx"
    mkdir -p "$xdir"
    tar xzf "$tar_path" -C "$xdir" || { echo "FAIL: cannot extract $tar_path"; FAIL=1; continue; }
    root=$(find "$xdir" -mindepth 1 -maxdepth 1 -type d | head -1)
    [ -n "$root" ] || { echo "FAIL: $tar_path lacks versioned top dir"; FAIL=1; continue; }
    root=$(cd "$root" && pwd -P)

    # 1) no packaged ELF may carry an absolute RUNPATH/RPATH (build-host leakage).
    while IFS= read -r -d '' f; do
        readelf -h "$f" >/dev/null 2>&1 || continue
        rp=$(rpath_of "$f")
        [ -n "$rp" ] || continue
        case ":$rp:" in
            *:/[!$]*)
                echo "FAIL: $tar_path: ${f#$root/} has absolute RUNPATH '$rp'"
                FAIL=1
                ;;
        esac
        case "$rp" in
            *target/debug*|*target/release*|*.pixi*|*/home/*)
                echo "FAIL: $tar_path: ${f#$root/} RUNPATH leaks build path '$rp'"
                FAIL=1
                ;;
        esac
    done < <(find "$root/bin" "$root/lib" -maxdepth 1 -type f -print0 2>/dev/null)

    # 2) shipped FrameBus tools must pin $ORIGIN/../lib and resolve the packaged lib.
    found=0
    while IFS= read -r f; do
        [ -n "$f" ] || continue
        found=$((found + 1))
        rp=$(rpath_of "$f")
        if [ "$rp" != '$ORIGIN/../lib' ]; then
            echo "FAIL: $tar_path: ${f#$root/} RUNPATH='$rp' (want \$ORIGIN/../lib)"
            FAIL=1
            continue
        fi
        ldd_line=$(env -u LD_LIBRARY_PATH ldd "$f" 2>&1 \
            | grep 'libmediaservo_link.so.0 =>' | head -1 || true)
        case "$ldd_line" in
            *"$root/"*) ;;
            *)
                echo "FAIL: $tar_path: ${f#$root/} does not resolve packaged libmediaservo_link.so.0"
                echo "  ldd: ${ldd_line:-<missing>}"
                FAIL=1
                ;;
        esac
    done < <(find "$root/bin" -maxdepth 1 -type f \
        \( -name '*framebus-stats' -o -name '*framebus-top' -o -name '*framebus-viewer' \) \
        | sort)
    if [ "$found" -eq 0 ]; then
        echo "FAIL: $tar_path carries no FrameBus tools"
        FAIL=1
    fi
done

if [ "$FAIL" -eq 0 ]; then
    echo "GATE-PACKAGE-RPATH ✓ ($idx package tar(s): relocatable RUNPATH + packaged link lib resolution)"
fi
exit "$FAIL"
