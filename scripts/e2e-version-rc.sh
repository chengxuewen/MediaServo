#!/usr/bin/env bash
# e2e-version-rc.sh — SemVer release/RC scheme regression.
#
# Covers the version-parsing surface without bumping the workspace:
#   1. version syntax + SemVer ordering (X.Y.Z / X.Y.Z-rc.N only)
#   2. candidate-core monotonicity (RC core must not already have a released heading)
#   3. deploy version-probe shape + image-tag validation
#   4. clean sdk --keep ordering fixture + SUPERSEDED marker fixture
#   5. CMake workspace-version parser fixture
#   6. pkg-config numeric-core assertions fixture
#   7. workspace member version uniformity + mediaservo.sh version parity
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
# shellcheck source=scripts/version-lib.sh
. "$ROOT/scripts/version-lib.sh"

TMP=$(mktemp -d "${TMPDIR:-/tmp}/ms-version-rc.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
FAIL=0
ok() { echo "  ok   $1"; }
bad() { echo "FAIL: $1"; FAIL=1; }

echo "== 1. version syntax + ordering =="
for v in 0.1.7 0.1.7-rc.1 0.1.7-rc.2 0.1.7-rc.10 0.2.0-rc.1; do
    ms_semver_valid "$v" && ok "valid $v" || bad "valid $v rejected"
done
for v in "" 0.1 0.1.7-rc2 0.1.7-RC2 0.1.7-rc.02 0.1.7-rc.0 0.1.7-weak.1 \
         0.1.7.1 01.2.3 0.01.7 0.1.07 0.1.7-alpha.1 0.1.7-rc. 0.1.7-rc; do
    if ms_semver_valid "$v"; then bad "invalid '$v' accepted"; else ok "rejected '$v'"; fi
done

sorted=$(printf '%s\n' 0.1.7 0.1.7-rc.10 0.1.6 0.1.7-rc.2 0.2.0-rc.1 0.1.7-rc.1 | ms_semver_sort | tr '\n' ' ')
[ "$sorted" = "0.1.6 0.1.7-rc.1 0.1.7-rc.2 0.1.7-rc.10 0.1.7 0.2.0-rc.1 " ] \
    && ok "SemVer order" || bad "SemVer order: '$sorted'"
[ "$(ms_semver_cmp 0.1.7-rc.2 0.1.7)" = -1 ] && [ "$(ms_semver_cmp 0.1.7 0.1.7)" = 0 ] \
    && [ "$(ms_semver_cmp 0.1.7-rc.10 0.1.7-rc.2)" = 1 ] \
    && ok "cmp precedence" || bad "cmp precedence"

echo "== 2. monotonicity =="
cat > "$TMP/CHANGELOG.fixture.md" <<'EOF'
# Changelog
## v0.1.7 (2026-12-18) — released
EOF
if ms_candidate_core_allowed 0.1.7-rc.2 "$TMP/CHANGELOG.fixture.md"; then
    bad "0.1.7-rc.2 must be rejected after v0.1.7 release"
else
    ok "0.1.7-rc.2 rejected as candidate"
fi
ms_candidate_core_allowed 0.2.0-rc.1 "$TMP/CHANGELOG.fixture.md" \
    && ok "0.2.0-rc.1 accepted as candidate" || bad "0.2.0-rc.1 rejected"
if ms_candidate_core_allowed 0.1.7-rc.2 "$ROOT/CHANGELOG.md"; then
    bad "fixture core 0.1.7-rc.2 must be rejected against repo CHANGELOG.md"
else
    ok "repo CHANGELOG rejects released-core RC"
fi
ms_candidate_core_allowed 0.2.0-rc.1 "$ROOT/CHANGELOG.md" \
    && ok "repo CHANGELOG allows unpublished-core RC" || bad "repo CHANGELOG rejected 0.2.0-rc.1"

echo "== 2b. packaging RC requirement =="
for v in 0.2.0-rc.1 0.1.7-rc.2; do
    ms_require_rc_version "$v" "test" >/dev/null 2>&1 && ok "package accepts RC $v" \
        || bad "package rejects RC $v"
done
for v in 0.1.7 0.1.8 0.1.8-rc2 0.1.8-RC.1 ""; do
    if ms_require_rc_version "$v" "test" >/dev/null 2>&1; then
        bad "package accepts non-RC/invalid '$v'"
    else
        ok "package rejects non-RC/invalid '$v'"
    fi
done
MEDIASERVO_NO_PIXI=1 bash ./mediaservo.sh package -h 2>&1 | grep -q 'PACKAGING REQUIRES AN RC VERSION' \
    && ok "package -h documents RC requirement" || bad "package -h missing RC requirement"
MEDIASERVO_NO_PIXI=1 bash ./mediaservo.sh package image -h 2>&1 | grep -q 'Requires an RC workspace version' \
    && ok "package image -h documents RC requirement" || bad "package image -h missing RC requirement"
MEDIASERVO_NO_PIXI=1 bash ./mediaservo.sh package sdk -h 2>&1 | grep -q 'Requires RC workspace version' \
    && ok "package sdk -h documents RC requirement" || bad "package sdk -h missing RC requirement"
MEDIASERVO_NO_PIXI=1 bash ./mediaservo.sh -h 2>&1 | grep -q 'requires an RC' \
    && ok "top-level -h documents RC package requirement" || bad "top-level -h missing RC package requirement"

echo "== 3. deploy probe + tag validation =="
for line in "msrtc 0.1.7-rc.2" "msrtc-server 0.1.7-rc.2" "msrtc 0.1.7"; do
    ms_version_line_valid "$line" && ok "probe accepts '$line'" || bad "probe rejects '$line'"
done
for line in "msrtc 0.1.7-rc.02" "msrtc 0.1.7-RC.2" "msrtc 0.1.7-rc" "msrtc 0.1.7.1" "0.1.7-rc.2"; do
    if ms_version_line_valid "$line"; then bad "probe accepts invalid '$line'"; else ok "probe rejects '$line'"; fi
done
printf 'banner\nmsrtc 0.1.7-rc.2\n' | ms_version_probe_stdout_ok \
    && ok "probe stdout matcher" || bad "probe stdout matcher"
if printf 'msrtc 0.1.7-weak.1\n' | ms_version_probe_stdout_ok; then
    bad "probe stdout accepts invalid line"
else
    ok "probe stdout rejects invalid line"
fi
ms_require_tag 0.1.7-rc.2 "e2e" && ok "tag accepts rc" || bad "tag rejects 0.1.7-rc.2"
if ms_require_tag "0.1.7+abc" "e2e" 2>/dev/null; then bad "tag accepts +build"; else ok "tag rejects +build"; fi
if ms_require_tag "" "e2e" 2>/dev/null; then bad "tag accepts empty"; else ok "tag rejects empty"; fi

echo "== 4. clean sdk --keep + SUPERSEDED fixtures =="
sdk_out="$TMP/out"
mkdir -p "$sdk_out/sdk/0.1.6" "$sdk_out/sdk/0.1.7-rc.1" "$sdk_out/sdk/0.1.7-rc.2" \
    "$sdk_out/sdk/0.1.7-rc.10" "$sdk_out/sdk/0.1.7" "$sdk_out/sdk/not-a-version"
if MEDIASERVO_NO_PIXI=1 MSRTC_OUT_ROOT="$sdk_out" bash ./mediaservo.sh clean sdk --keep 2 \
    >"$TMP/clean.log" 2>&1; then
    {
        [ -d "$sdk_out/sdk/0.1.7-rc.10" ] && [ -d "$sdk_out/sdk/0.1.7" ] \
            && [ ! -e "$sdk_out/sdk/0.1.6" ] && [ ! -e "$sdk_out/sdk/0.1.7-rc.1" ] \
            && [ ! -e "$sdk_out/sdk/0.1.7-rc.2" ] && [ -d "$sdk_out/sdk/not-a-version" ]
    } && ok "clean sdk --keep 2 order" || { bad "clean sdk --keep 2 kept wrong set"; cat "$TMP/clean.log"; }
else
    bad "clean sdk --keep 2 failed"; cat "$TMP/clean.log"
fi

dist="$TMP/dist"
mk_set() {  # <tag>
    local d="$dist/brand-server-image-$1"
    mkdir -p "$d"
    : > "$d/brand-server-$1.tar"
    : > "$d/SHA256SUMS"
}
for tag in 0.1.7-rc.1 0.1.7-rc.2 0.1.7-rc.10 0.1.7-weak.1; do mk_set "$tag"; done
ms_superseded_mark "$dist" brand 0.1.7-rc.10
{
    grep -q 'superseded by 0.1.7-rc.10' "$dist/brand-server-image-0.1.7-rc.1/SUPERSEDED" \
        && grep -q 'superseded by 0.1.7-rc.10' "$dist/brand-server-image-0.1.7-rc.2/SUPERSEDED" \
        && [ ! -e "$dist/brand-server-image-0.1.7-rc.10/SUPERSEDED" ] \
        && [ ! -e "$dist/brand-server-image-0.1.7-weak.1/SUPERSEDED" ]
} && ok "SUPERSEDED RC ordering" || bad "SUPERSEDED RC ordering"
mk_set 0.1.7
ms_superseded_mark "$dist" brand 0.1.7
{
    grep -q 'superseded by 0.1.7' "$dist/brand-server-image-0.1.7-rc.10/SUPERSEDED" \
        && [ ! -e "$dist/brand-server-image-0.1.7/SUPERSEDED" ]
} && ok "SUPERSEDED mixed final > rc" || bad "SUPERSEDED mixed final > rc"

echo "== 5. CMake workspace-version parser fixture =="
if command -v cmake >/dev/null 2>&1; then
    cat > "$TMP/check-cmake.cmake" <<'CM'
include("${ROOT}/cmake/MediaServoVersion.cmake")
mediaservo_read_workspace_version("${CARGO_TOML}" _full _core)
if(DEFINED EXPECT_FULL AND NOT _full STREQUAL "${EXPECT_FULL}")
    message(FATAL_ERROR "full=${_full} != ${EXPECT_FULL}")
endif()
if(DEFINED EXPECT_CORE AND NOT _core STREQUAL "${EXPECT_CORE}")
    message(FATAL_ERROR "core=${_core} != ${EXPECT_CORE}")
endif()
CM
    write_cargo() { # <file> <version>
        printf '[package]\nversion = "9.9.9"\n\n[workspace.package]\nversion = "%s"\nedition = "2024"\n' "$2" > "$1"
    }
    write_cargo "$TMP/Cargo.final.toml" 0.1.7
    cmake -DROOT="$ROOT" -DCARGO_TOML="$TMP/Cargo.final.toml" -DEXPECT_FULL=0.1.7 -DEXPECT_CORE=0.1.7 \
        -P "$TMP/check-cmake.cmake" >/dev/null && ok "CMake parses final" || bad "CMake parses final"
    write_cargo "$TMP/Cargo.rc.toml" 0.1.7-rc.2
    cmake -DROOT="$ROOT" -DCARGO_TOML="$TMP/Cargo.rc.toml" -DEXPECT_FULL=0.1.7-rc.2 -DEXPECT_CORE=0.1.7 \
        -P "$TMP/check-cmake.cmake" >/dev/null && ok "CMake parses rc (ignores decoy [package])" || bad "CMake parses rc"
    for badver in 0.1.7-rc.02 0.1.7-rc.0 0.1.7.1 0.1.7-weak.1 01.2.3 0.1.7-RC.2; do
        write_cargo "$TMP/Cargo.bad.toml" "$badver"
        if cmake -DROOT="$ROOT" -DCARGO_TOML="$TMP/Cargo.bad.toml" \
            -P "$TMP/check-cmake.cmake" >/dev/null 2>&1; then
            bad "CMake accepts invalid version $badver"
        else
            ok "CMake rejects $badver"
        fi
    done
else
    bad "cmake not found (CMake parser fixture)"
fi

echo "== 6. pkg-config numeric-core fixture =="
if command -v pkg-config >/dev/null 2>&1; then
    mkdir -p "$TMP/pc/lib/pkgconfig"
    pc_core=$(ms_semver_core 0.1.7-rc.2)
    sed "s/@VERSION@/${pc_core}/" \
        "$ROOT/bindings/c/mediaservo-field-c/mediaservo-field.pc.in" \
        > "$TMP/pc/lib/pkgconfig/mediaservo-field.pc"
    got=$(PKG_CONFIG_PATH="$TMP/pc/lib/pkgconfig" pkg-config --modversion mediaservo-field)
    [ "$got" = "0.1.7" ] && ok "pkg-config --modversion core" || bad "pkg-config --modversion '$got' != 0.1.7"
    PKG_CONFIG_PATH="$TMP/pc/lib/pkgconfig" pkg-config --atleast-version=0.1.7 mediaservo-field \
        && ok "pkg-config atleast core passes" || bad "pkg-config atleast 0.1.7 failed"
    if PKG_CONFIG_PATH="$TMP/pc/lib/pkgconfig" pkg-config --atleast-version=0.1.8 mediaservo-field; then
        bad "pkg-config atleast 0.1.8 should fail"
    else
        ok "pkg-config atleast next core fails"
    fi
else
    echo "  SKIP pkg-config fixture (pkg-config not installed)"
fi

echo "== 7. workspace uniformity + mediaservo.sh version =="
WS_VER=$(sed -n '/\[workspace\.package\]/,/^\[/p' Cargo.toml \
    | sed -n 's/^version *= *"\(.*\)"/\1/p' | head -1)
ms_semver_valid "$WS_VER" && ok "workspace version valid ($WS_VER)" || bad "workspace version invalid '$WS_VER'"
if ms_semver_is_rc "$WS_VER"; then
    ms_candidate_core_allowed "$WS_VER" "$ROOT/CHANGELOG.md" \
        && ok "current RC candidate core unpublished" \
        || bad "current RC candidate core $WS_VER already has a released CHANGELOG heading"
else
    if MEDIASERVO_NO_PIXI=1 MSRTC_OUT_ROOT="$TMP/out" bash ./mediaservo.sh package host --release \
        >"$TMP/package-refuse.log" 2>&1; then
        bad "package host accepted non-RC workspace version $WS_VER"
    elif grep -q 'requires a release-candidate version' "$TMP/package-refuse.log"; then
        ok "package host refuses non-RC workspace version $WS_VER"
    else
        bad "package host refusal missing RC error: $(tail -1 "$TMP/package-refuse.log")"
    fi
fi
META_JSON=$(cargo metadata --no-deps --format-version 1 --locked 2>/dev/null) \
    || bad "cargo metadata --locked failed"
if [ -n "${META_JSON:-}" ]; then
    printf '%s' "$META_JSON" | WS_VER="$WS_VER" python3 -c '
import json, os, sys
meta = json.load(sys.stdin)
want = os.environ["WS_VER"]
pkgs = meta["packages"]
bad = [p["name"] + "=" + p["version"] for p in pkgs if p["version"] != want]
if bad:
    sys.exit("FAIL: workspace members drift from " + want + ": " + ", ".join(bad))
print(f"  ok   {len(pkgs)} workspace members inherit {want}")
' || FAIL=1
fi
literal_hits=""
while IFS= read -r f; do
    [ -n "$f" ] || continue
    if grep -q '^version = "' "$f"; then literal_hits="$literal_hits $f"; fi
done < <(git ls-files '*Cargo.toml' | grep -Ev '^(Cargo.toml$|vendor/)')
[ -z "$literal_hits" ] && ok "no workspace member carries a version literal" || bad "version literal in:$literal_hits"

cli_ver=$(MEDIASERVO_NO_PIXI=1 bash ./mediaservo.sh version)
[ "$cli_ver" = "$WS_VER" ] && ok "mediaservo.sh version == Cargo.toml" \
    || bad "mediaservo.sh version '$cli_ver' != '$WS_VER'"

echo
if [ "$FAIL" = 0 ]; then
    echo "e2e-version-rc: PASS"
    exit 0
fi
echo "e2e-version-rc: FAIL"
exit 1
