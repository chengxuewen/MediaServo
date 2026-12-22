#!/usr/bin/env bash
# V5 delivery-surface smoke (the pure-library-consumption lightweight twin of e2e-package): after out/bindings assembly,
# ① component purity (link/field lightweight components must not have FFmpeg DT_NEEDED = V1 sdk-field componentization dependency assertion)
# ② find_package COMPONENTS link+client: compile, link and run against real symbols (V2 drill, full form in CI)
# ③ pkg-config/Config version == numeric core of workspace version (C43 parity; RC keeps full version elsewhere)
# Prereq: ./mediaservo.sh build bindings (this script runs it itself; zero extra CI steps).
set -euo pipefail
cd "$(dirname "$0")/.."
TMP=$(mktemp -d "${TMPDIR:-/tmp}/ms-delivery.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
FAIL=0

bash ./mediaservo.sh build bindings >/dev/null
OUT="$PWD/out/bindings"
VER=$(python3 -c 'import tomllib;print(tomllib.load(open("Cargo.toml","rb"))["workspace"]["package"]["version"])')
CORE="${VER%%-*}"

# ① Lightweight components: FFmpeg immunity
for lib in link field; do
    if readelf -d "$OUT/lib/libmediaservo_$lib.so" | grep -qE "NEEDED.*(avformat|avcodec|swresample)"; then
        echo "FAIL: lightweight component libmediaservo_$lib.so has FFmpeg in DT_NEEDED (lightweight surface polluted)"; FAIL=1
    fi
done
[ "$FAIL" = 0 ] && echo "OK: no FFmpeg DT_NEEDED in link/field (deck/sdk surface is exempt)"

# ①b B1 examples payload: the console examples + reference v1 parser ship with sdk-field.
for f in examples/README.md examples/common/frame_v1.h examples/c/framebus_stats.c \
         examples/cxx/framebus_stats.cpp; do
    [ -f "$OUT/$f" ] || { echo "FAIL: delivery tree lacks $f (B1 examples payload)"; FAIL=1; }
done
[ "$FAIL" = 0 ] && echo "OK: examples/sdk payload present (README + frame_v1.h + C/C++ stats)"

# ①c B2 prebuilt viewer (present only after `build example framebus_viewer`).
if [ -x "target/examples/bin/mediaservo-framebus-viewer" ]; then
    [ -x "$OUT/bin/mediaservo-framebus-viewer" ] || { echo "FAIL: delivery tree lacks bin/mediaservo-framebus-viewer"; FAIL=1; }
    [ -f "$OUT/licenses/ImGui-LICENSE.txt" ] && [ -f "$OUT/licenses/SDL3-LICENSE.txt" ] \
        || { echo "FAIL: delivery tree lacks the viewer third-party licenses"; FAIL=1; }
    [ "$FAIL" = 0 ] && echo "OK: prebuilt viewer + licenses staged"
else
    echo "NOTE: viewer not built — bin/licenses asserts skipped (run: ./mediaservo.sh build example framebus_viewer)"
fi

# ② find_package three surfaces
mkdir -p "$TMP/pkg"
cat > "$TMP/pkg/CMakeLists.txt" <<'CM'
cmake_minimum_required(VERSION 3.16)
project(delivery_smoke LANGUAGES C)
find_package(mediaservo REQUIRED COMPONENTS link client)
add_executable(smoke main.c)
target_link_libraries(smoke PRIVATE mediaservo::link mediaservo::client)
CM
cat > "$TMP/pkg/main.c" <<'C'
#include <mediaservo/link.h>
#include <mediaservo/client.h>
/* Symbol-existence criterion (proved at link time; not called — avoids network/device dependencies). */
int main(void) {
    void *a = (void *)mediaservo_link_version;
    void *b = (void *)mediaservo_client_login;
    return (a != 0 && b != 0) ? 0 : 1;
}
C
# Generator auto-adapt (pixi has ninja but no make / ubuntu runner the other way)
GEN=""
command -v make >/dev/null 2>&1 || GEN="Ninja"
cmake -S "$TMP/pkg" -B "$TMP/pkg/build" ${GEN:+-G "$GEN"} -DCMAKE_PREFIX_PATH="$OUT/lib/cmake/mediaservo" >/dev/null
cmake --build "$TMP/pkg/build" >/dev/null
LD_LIBRARY_PATH="$OUT/lib" "$TMP/pkg/build/smoke" && echo "OK: find_package(link,client) + real-symbol link & run"

# ③ pkg-config version reconciliation (S3: per-DOMAIN stamp, workspace inheritance
# resolved — the renderer is cmake/MediaServoBindings.cmake; a workspace-only assert
# would silently pass while domains drift). Config = suite numeric core.
ver_of() {  # domain crate version; version.workspace=true resolves against the root manifest
    python3 - "$1" <<'PY'
import sys, tomllib
t = tomllib.load(open(sys.argv[1], 'rb'))
v = t['package'].get('version')
if isinstance(v, dict):  # `version.workspace = true` parses to {'workspace': True}
    v = tomllib.load(open('Cargo.toml', 'rb'))['workspace']['package']['version']
print(v)
PY
}
for sdk in link client deck field; do
    want_full=$(ver_of "crates/mediaservo-$sdk/Cargo.toml")
    want="${want_full%%-*}"
    next="${want%.*}.$(( ${want##*.} + 1 ))"
    got=$(PKG_CONFIG_PATH="$OUT/lib/pkgconfig" pkg-config --modversion "mediaservo-$sdk")
    [ "$got" = "$want" ] || { echo "FAIL: mediaservo-$sdk.pc version $got != domain core $want"; FAIL=1; }
    PKG_CONFIG_PATH="$OUT/lib/pkgconfig" pkg-config --atleast-version="$want" "mediaservo-$sdk" \
        || { echo "FAIL: mediaservo-$sdk.pc atleast $want should pass"; FAIL=1; }
    if PKG_CONFIG_PATH="$OUT/lib/pkgconfig" pkg-config --atleast-version="$next" "mediaservo-$sdk"; then
        echo "FAIL: mediaservo-$sdk.pc atleast $next should fail (version $got)"; FAIL=1
    fi
done
[ "$FAIL" = 0 ] && echo "OK: four pkg-config files == their domain numeric core versions"
grep -q "set(PACKAGE_VERSION \"$CORE\")" "$OUT/lib/cmake/mediaservo/mediaservoConfigVersion.cmake" \
  || { echo "FAIL: ConfigVersion != suite/workspace core $CORE"; FAIL=1; }

# ④ Reuse existing drift checks (zero-cost hardening)
bash scripts/check-abi-drift.sh
exit $FAIL
