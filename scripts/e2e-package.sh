#!/usr/bin/env bash
# package e2e — dist/ dual-package release regression (D-H13): host package versioned top-level dir asserts -> unpack
# doctor/start/status/stop smoke -> SDK package versioned top-level dir key-file asserts -> version contract files -> dist/ gitignore. C22: runs natively on the host.
# Prereq: the host binaries in target/release (package default profile) + 3 SDK .so + node binding (built automatically if missing).
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
cd "$SCRIPT_DIR/.."

# SR4/P-0 (full-review B-3): the host section runs doctor/start/status/stop smoke AND
# its EXIT trap wipes /tmp/iceoryx2 = the live-cluster mutual-exclusion face (PIT-192/
# PIT-235 family). SDK-layout leg judges may NOT run it whole. `--sdk-only` skips the
# host packaging/lifecycle entirely and asserts NO managed process was touched.
SDK_ONLY=0
[ "${1:-}" = "--sdk-only" ] && SDK_ONLY=1

export PATH="$HOME/.pixi/bin:$PATH"

FAIL=0
note() { echo "== $1"; }

# Workspace version (same source as the bash _ms_workspace_version: Cargo.toml [workspace.package])
# After V1a the four sources are independent: reading workspace is still correct while all four values match; when V1b
# splits the four package names this must switch to per-target domain reads (same source as the cli _TARGET_CRATE table) — host package checks the host crate, sdk package checks the field crate.
VER=$(sed -n '/\[workspace.package\]/,/^\[/p' Cargo.toml | sed -n 's/^version *= *"\(.*\)"/\1/p' | head -1)
[ -n "$VER" ] || { echo "FAIL: cannot resolve workspace version"; exit 1; }
CORE=${VER%%-*}
MAJOR=${CORE%%.*}
MINOR=$(echo "$CORE" | cut -d. -f2)
PATCH=$(echo "$CORE" | cut -d. -f3)

# ── 0. Prereq build (build whatever is missing, same pattern as e2e-deploy-host.sh) ──
if [ ! -x target/release/mediaservo-host ]; then
    note "building mediaservo-host (release — package default profile)"
    pixi run cargo build --release -p mediaservo-host
fi
if [ ! -f target/debug/libmediaservo_field.so ] || [ ! -f target/debug/libmediaservo_link.so ] \
   || [ ! -f target/debug/libmediaservo_deck.so ] || [ ! -f bindings/node/mediaservo.node ]; then
    note "building SDK cdylibs + node binding (debug)"
    bash ./mediaservo.sh build bindings
fi

TMP=$(mktemp -d)
if [ "$SDK_ONLY" = 1 ]; then
    trap 'rm -rf "$TMP"' EXIT   # no SHM wipes: sdk legs must not touch shared runtime (PIT-192)
else
    # Ownership-scoped cleanup: only reap daemons/SHM owned by this TMP (PIT-192).
    # shellcheck source=scripts/e2e-trap-lib.sh
    source "$SCRIPT_DIR/e2e-trap-lib.sh"
    trap msrtc_e2e_cleanup EXIT
fi
PROC_BASE=$(ps -eo comm 2>/dev/null | grep -cE '^(mediaservo-|msrtc-|oxmgr)' || true)

# Platform/arch suffix in package names (user ruling 2026-10-19, scheme A): the same
# package name ships different binaries per machine; use a glob so any arch matches.
ARCH=$(python3 -c 'import platform; print({"x86_64":"amd64","amd64":"amd64","aarch64":"arm64","arm64":"arm64"}.get(platform.machine().lower(), platform.machine().lower()))')
HOST_TGZ="dist/mediaservo-host-$VER-linux-$ARCH.tar.gz"
HOST_ROOT="mediaservo-host-$VER-linux-$ARCH"
SDK_TGZ="dist/mediaservo-sdk-field-$VER-linux-$ARCH.tar.gz"
SDK_ROOT="mediaservo-sdk-field-$VER-linux-$ARCH"

if [ "$SDK_ONLY" = 0 ]; then
# ── 1. package host ─────────────────────────────────────
note "package host (ver=$VER)"
# HOST_TGZ lives under dist/; the package verb defaults to <out>/packages (F12) — pin --dist.
env MEDIASERVO_BRAND=mediaservo bash ./mediaservo.sh package host --dist "$PWD/dist"
[ -f "$HOST_TGZ" ] || { echo "FAIL: missing $HOST_TGZ"; FAIL=1; }

# ── 2. host package content asserts (versioned top dir + D-H13 layout + host-version.txt) ────
note "host tar contents"
LIST=$(tar tzf "$HOST_TGZ" || true)
[ -n "$LIST" ] || { echo "FAIL: cannot read $HOST_TGZ"; FAIL=1; }
# CPack does not emit a standalone top-dir entry; the first path carries the prefix.
echo "$LIST" | head -1 | grep -q "^$HOST_ROOT/" || { echo "FAIL: package lacks versioned top dir $HOST_ROOT/"; FAIL=1; }
for b in mediaservo-host host-agent host-capturer host-streamer host-recorder \
         host-controller host-emergency host-audio host-diag; do
    echo "$LIST" | grep -q "^$HOST_ROOT/bin/$b$" || { echo "FAIL: package lacks $HOST_ROOT/bin/$b"; FAIL=1; }
done
# Root shortcuts (host + mediaservo-host) — bin/ holds mediaservo-host; shortcuts hang at the versioned top-dir root
echo "$LIST" | grep -q "^$HOST_ROOT/host$" || { echo "FAIL: package lacks $HOST_ROOT/host"; FAIL=1; }
# Conditional oxmgr assert (fixed in I2 review): oxmgr on PATH at packaging time → package must contain $HOST_ROOT/bin/oxmgr;
# environment without oxmgr → not packaged (cli errors explicitly), skip and explain
if command -v oxmgr >/dev/null 2>&1; then
    echo "$LIST" | grep -q "^$HOST_ROOT/bin/oxmgr$" || { echo "FAIL: oxmgr on PATH but package lacks $HOST_ROOT/bin/oxmgr"; FAIL=1; }
else
    echo "NOTE: no oxmgr on PATH — skipping the bin/oxmgr assert (deploy host did not package it; doctor failure expected)"
fi
for f in etc/host.yaml etc/link/signing.pem etc/link/signing.pub etc/link/cam0.token etc/link/cam0-stream.token \
         etc/link/recorder.token etc/link/agent.token etc/link/ros_bridge.yaml etc/link/caps.json \
         etc/link/issuance.jsonl host-version.txt CHANGES.md \
         bin/mediaservo-framebus-stats bin/mediaservo-framebus-top \
         lib/libmediaservo_link.so.0 lib/libmediaservo_link.so; do
    echo "$LIST" | grep -q "^$HOST_ROOT/$f$" || { echo "FAIL: package lacks $HOST_ROOT/$f"; FAIL=1; }
done
# PIT-283: identity.json is site-side; a shipped copy would seed every device
# with the build machine's device id (commit 5dcc190 removed it from the pkg).
if echo "$LIST" | grep -q "^$HOST_ROOT/identity.json$"; then
    echo "FAIL: package shipped identity.json (PIT-283 — site init regenerates per instance)"; FAIL=1
fi
# J4/F3: the viewer rides along only when the build machine had the X11 dev headers;
# when it is present it must be a real-window build (profile=desktop + x11=yes).
if [ -x target/examples/bin/mediaservo-framebus-viewer ]; then
    for f in bin/mediaservo-framebus-viewer licenses/ImGui-LICENSE.txt licenses/SDL3-LICENSE.txt; do
        echo "$LIST" | grep -q "^$HOST_ROOT/$f$" || { echo "FAIL: package lacks $HOST_ROOT/$f"; FAIL=1; }
    done
    target/examples/bin/mediaservo-framebus-viewer --version 2>/dev/null | grep -q 'profile=desktop.*x11=yes' \
        || { echo "FAIL: packaged viewer is not a window-capable build (J1: profile=desktop x11=yes)"; FAIL=1; }
else
    echo "SKIP: host package carries no viewer (J4: no X11 dev headers on the build machine)"
fi
echo "$LIST" | grep -q "^$HOST_ROOT/run/logs/$" || { echo "FAIL: package lacks $HOST_ROOT/run/logs/"; FAIL=1; }
echo "$LIST" | grep -q "^$HOST_ROOT/recordings/$" || { echo "FAIL: package lacks $HOST_ROOT/recordings/"; FAIL=1; }
echo "OK: host package layout complete (versioned top dir $HOST_ROOT/ + bin + framebus tools + oxmgr + etc/link credentials + run/logs + recordings + host-version.txt; no identity.json per PIT-283)"

# ── 3. extract to a clean dir → doctor + start/status/stop smoke ──────
note "extract + smoke"
mkdir -p "$TMP/extract"
tar xzf "$HOST_TGZ" -C "$TMP/extract"
PKG_DIR="$TMP/extract/$HOST_ROOT"
BIN="$PKG_DIR/bin"
if [ ! -d "$PKG_DIR" ]; then
    echo "FAIL: versioned top dir missing after extraction: $PKG_DIR"; FAIL=1
elif [ ! -x "$BIN/mediaservo-host" ]; then
    echo "FAIL: executable missing after extraction: $BIN/mediaservo-host"; FAIL=1
else
    echo "OK: host tar extracts to a versioned top dir $HOST_ROOT/"
fi
# PIT-347: shipped FrameBus tools must pin $ORIGIN/../lib (no build-host RUNPATH).
bash scripts/gate-package-rpath.sh "$HOST_TGZ" || FAIL=1
if command -v oxmgr >/dev/null 2>&1 && [ -x "$BIN/mediaservo-host" ]; then
    out=$(env MEDIASERVO_BRAND=mediaservo PATH="$BIN:$PATH" "$BIN/mediaservo-host" doctor "$PKG_DIR" 2>&1 || true)
    echo "$out" | grep -q "all checks passed" || { echo "FAIL: doctor not all-passed after extraction"; echo "$out" | tail -8; FAIL=1; }
    if msrtc_e2e_foreign_paths >/dev/null 2>&1 || msrtc_e2e_family_alive; then
        echo "WARN: e2e-package skipped iceoryx2 residue wipe (foreign live nodes/processes detected)" >&2
    else
        rm -rf /tmp/iceoryx2 /dev/shm/iox2_*   # C25: clear iceoryx2 residue
    fi
    out=$(env MEDIASERVO_BRAND=mediaservo PATH="$BIN:$PATH" "$BIN/mediaservo-host" start "$PKG_DIR" 2>&1 || true)
    if ! echo "$out" | grep -q "start"; then
        echo "FAIL: host start after extraction"; echo "$out" | tail -8; FAIL=1
    fi
    sleep 4
    out=$(env MEDIASERVO_BRAND=mediaservo PATH="$BIN:$PATH" "$BIN/mediaservo-host" status "$PKG_DIR" 2>&1 || true)
    echo "$out" | grep -q "host-agent" || { echo "FAIL: no host-agent in status"; echo "$out" | tail -8; FAIL=1; }
    out=$(env MEDIASERVO_BRAND=mediaservo PATH="$BIN:$PATH" "$BIN/mediaservo-host" stop "$PKG_DIR" 2>&1 || true)
    if ! echo "$out" | grep -q "stop"; then
        echo "FAIL: host stop"; echo "$out" | tail -8; FAIL=1
    fi
    out=$(env MEDIASERVO_BRAND=mediaservo PATH="$BIN:$PATH" "$BIN/mediaservo-host" status "$PKG_DIR" 2>&1 || true)
    echo "$out" | grep -q "no managed processes" || { echo "FAIL: processes still remain after stop"; echo "$out" | tail -8; FAIL=1; }
    echo "OK: post-extraction doctor → start(host-agent) → stop smoke passed"
else
    echo "NOTE: no oxmgr on PATH — skipping the host doctor/start/status/stop runtime smoke"
fi

fi   # SDK_ONLY==0 host sections 1-3 end

# ── 4. package bindings ──────────────────────────────
note "package bindings (ver=$VER)"
# SDK_TGZ below is under dist/; the package verb defaults to <out>/packages (F12), so pin --dist.
# Absolute path: CPack symlink rows require it (relative dist fails with RelativePath).
env MEDIASERVO_BRAND=mediaservo bash ./mediaservo.sh package sdk-field --dist "$PWD/dist"
[ -f "$SDK_TGZ" ] || { echo "FAIL: missing $SDK_TGZ"; FAIL=1; }

# ── 5. SDK package key-file asserts ────────────────────────
note "sdk tar contents"
LIST=$(tar tzf "$SDK_TGZ" || true)
[ -n "$LIST" ] || { echo "FAIL: cannot read $SDK_TGZ"; FAIL=1; }
for f in \
    lib/libmediaservo_field.so.$MAJOR.$MINOR.$PATCH \
    lib/libmediaservo_link.so.$MAJOR.$MINOR.$PATCH \
    lib/libmediaservo_deck.so.$MAJOR.$MINOR.$PATCH \
    lib/libmediaservo_field.so lib/libmediaservo_field.so.$MAJOR \
    lib/libmediaservo_link.so lib/libmediaservo_link.so.$MAJOR \
    lib/libmediaservo_deck.so lib/libmediaservo_deck.so.$MAJOR \
    include/mediaservo/common.h include/mediaservo/field.h \
    include/mediaservo/link.h include/mediaservo/deck.h \
    lib/pkgconfig/mediaservo-field.pc lib/pkgconfig/mediaservo-link.pc lib/pkgconfig/mediaservo-deck.pc \
    lib/cmake/mediaservo/mediaservoConfig.cmake lib/cmake/mediaservo/mediaservoConfigVersion.cmake \
    node/mediaservo/package.json node/mediaservo/mediaservo.node node/mediaservo/lib/index.mjs \
    docs/sdk-cxx/field.md docs/sdk-cxx/link.md docs/sdk-cxx/deck.md \
    examples/README.md examples/common/frame_v1.h \
    examples/c/framebus_stats.c examples/cxx/framebus_stats.cpp \
    sdk-field-version.txt manifest.json CHANGES.md; do
    echo "$LIST" | grep -q "^$SDK_ROOT/$f$" || { echo "FAIL: SDK package lacks $f"; FAIL=1; }
done
echo "$LIST" | grep -qE "^$SDK_ROOT/lib/python3\.[0-9]+/site-packages/mediaservo/" || { echo "FAIL: SDK package lacks the python package"; FAIL=1; }
# G4: T0/T1 debug tools ship with every SDK (fixed public name, no GUI runtime deps).
for t in stats top; do
    [ -x "target/examples/bin/mediaservo-framebus-$t" ] || { echo "FAIL: framebus-$t artifact missing after package (G4)"; FAIL=1; }
    echo "$LIST" | grep -q "^$SDK_ROOT/bin/mediaservo-framebus-$t$" || { echo "FAIL: SDK package lacks bin/mediaservo-framebus-$t (G4)"; FAIL=1; }
done
# J4/F3: the viewer + its licenses are conditional (X11 dev headers at build time);
# present means window-capable, absent means the package carries the console tools only.
if [ -x target/examples/bin/mediaservo-framebus-viewer ]; then
    echo "$LIST" | grep -q "^$SDK_ROOT/bin/mediaservo-framebus-viewer$" || { echo "FAIL: SDK package lacks bin/mediaservo-framebus-viewer"; FAIL=1; }
    echo "$LIST" | grep -q "^$SDK_ROOT/licenses/ImGui-LICENSE.txt$" || { echo "FAIL: SDK package lacks licenses/ImGui-LICENSE.txt"; FAIL=1; }
    echo "$LIST" | grep -q "^$SDK_ROOT/licenses/SDL3-LICENSE.txt$" || { echo "FAIL: SDK package lacks licenses/SDL3-LICENSE.txt"; FAIL=1; }
    target/examples/bin/mediaservo-framebus-viewer --version 2>/dev/null | grep -q 'profile=desktop.*x11=yes' \
        || { echo "FAIL: SDK viewer is not a window-capable build (J1: profile=desktop x11=yes)"; FAIL=1; }
    echo "OK: SDK package carries bin/mediaservo-framebus-viewer + third-party licenses"
else
    echo "SKIP: SDK package carries no viewer (J4: no X11 dev headers on the build machine)"
fi
# G3: manifest gui triple must describe the STAGED tree (viewer present => linux-desktop).
if [ -x target/examples/bin/mediaservo-framebus-viewer ]; then GUI_EXPECT=linux-desktop; else GUI_EXPECT=none; fi
mkdir -p "$TMP/sdkmeta"
tar xzf "$SDK_TGZ" -C "$TMP/sdkmeta" "$SDK_ROOT/manifest.json" 2>/dev/null
GUI_EXPECT="$GUI_EXPECT" python3 - "$TMP/sdkmeta/$SDK_ROOT/manifest.json" <<'PYG' || FAIL=1
import json, os, sys
d = json.load(open(sys.argv[1]))
for k in ("gui_profile", "gui_provider", "gui_supply"):
    if k not in d:
        sys.exit(f"FAIL: manifest.json lacks {k} (G3)")
prof, prov, sup = d["gui_profile"], d["gui_provider"], d["gui_supply"]
want = os.environ["GUI_EXPECT"]
if prof != want:
    sys.exit(f"FAIL: manifest gui_profile={prof} but the staged tree says {want} (G3)")
if want == "none":
    if (prov, sup) != ("none", "none"):
        sys.exit(f"FAIL: no-viewer manifest must be gui_provider=none gui_supply=none (got {prov}/{sup})")
else:
    if prov not in ("none", "system", "pixi") or sup not in ("system", "pixi"):
        sys.exit(f"FAIL: bad gui provider/supply {prov}/{sup}")
print(f"OK: manifest gui triple reconciled (profile={prof} provider={prov} supply={sup})")
PYG
WHEEL_ENTRY=$(echo "$LIST" | grep -E "^$SDK_ROOT/wheel/mediaservo-.*\.whl$" | head -1 || true)
[ -n "$WHEEL_ENTRY" ] || { echo "FAIL: SDK package lacks the wheel"; FAIL=1; }
if [ -n "$WHEEL_ENTRY" ]; then
    mkdir -p "$TMP/sdkver"
    tar xzf "$SDK_TGZ" -C "$TMP/sdkver" "$WHEEL_ENTRY" "$SDK_ROOT/node/mediaservo/package.json" \
        "$SDK_ROOT/lib/cmake/mediaservo/mediaservoConfigVersion.cmake" \
        "$SDK_ROOT/lib/pkgconfig/mediaservo-field.pc" 2>/dev/null
    grep -q "set(PACKAGE_VERSION \"$CORE\")" "$TMP/sdkver/$SDK_ROOT/lib/cmake/mediaservo/mediaservoConfigVersion.cmake" \
        || { echo "FAIL: packaged ConfigVersion != suite core $CORE"; FAIL=1; }
    grep -q "^Version: $CORE$" "$TMP/sdkver/$SDK_ROOT/lib/pkgconfig/mediaservo-field.pc" \
        || { echo "FAIL: packaged mediaservo-field.pc Version != core $CORE"; FAIL=1; }
    VER="$VER" python3 - "$TMP/sdkver/$SDK_ROOT/node/mediaservo/package.json" "$TMP/sdkver/$WHEEL_ENTRY" <<'PYRC' || FAIL=1
import json, os, re, sys, zipfile
ver = os.environ["VER"]
m = re.fullmatch(r"([0-9]+\.[0-9]+\.[0-9]+)-rc\.([1-9][0-9]*)", ver)
pep = f"{m.group(1)}rc{m.group(2)}" if m else ver
pkg = json.load(open(sys.argv[1]))
if pkg.get("version") != ver:
    sys.exit(f"FAIL: node package.json version {pkg.get('version')} != workspace {ver}")
wheel = sys.argv[2]
if not os.path.basename(wheel).startswith(f"mediaservo-{pep}-"):
    sys.exit(f"FAIL: wheel filename {os.path.basename(wheel)} does not match normalized version {pep}")
with zipfile.ZipFile(wheel) as z:
    meta = [n for n in z.namelist() if n.endswith(".dist-info/METADATA")]
    if len(meta) != 1:
        sys.exit(f"FAIL: wheel METADATA count {len(meta)}")
    got = None
    for line in z.read(meta[0]).decode().splitlines():
        if line.startswith("Version: "):
            got = line.split(": ", 1)[1].strip()
            break
    if got != pep:
        sys.exit(f"FAIL: wheel METADATA Version {got} != PEP 440 normalized {pep} (workspace {ver})")
    init = [n for n in z.namelist() if n.endswith("mediaservo/__init__.py")]
    if len(init) != 1:
        sys.exit(f"FAIL: wheel mediaservo/__init__.py count {len(init)}")
    init_text = z.read(init[0]).decode()
    if f'__version__ = "{ver}"' not in init_text:
        sys.exit(f"FAIL: wheel __init__.py __version__ != {ver}")
print(f"OK: node package.json == {ver}; wheel filename/METADATA == {pep}; embedded __version__ == {ver}")
PYRC
fi
echo "$LIST" | grep -q "^$SDK_ROOT/docs/sdk-cxx/client.md$" && { echo "FAIL: sdk-field package polluted by cockpit-side docs"; FAIL=1; }
echo "OK: SDK package key files complete (versioned top dir $SDK_ROOT/ + lib triplet real files+symlinks + include + python + wheel + node + .pc + cmake + sdk-field-version.txt)"
# PIT-347: SDK tar's shipped FrameBus tools carry the same pin.
bash scripts/gate-package-rpath.sh "$SDK_TGZ" || FAIL=1

# ── V1b cockpit-half package (sdk-client standalone form) ──
# pre-existing bug caught at first-ever execution of this section (10-22): MSRTC_CLI was
# referenced but never defined -- full runs died earlier (host smoke), nothing reached :156.
if [ -z "${MSRTC_CLI:-}" ]; then
    _cli=(bash ./mediaservo.sh)
else
    read -r -a _cli <<< "$MSRTC_CLI"
fi
"${_cli[@]}" package sdk-client --dist "$TMP/dist" >/dev/null 2>&1 || { echo "FAIL: package sdk-client failed"; exit 1; }
CLI_TGZ=$(ls "$TMP/dist"/mediaservo-sdk-client-*.tar.gz | head -1)
[ -n "$CLI_TGZ" ] || { echo "FAIL: sdk-client tar not generated"; exit 1; }
# list to a file FIRST (two latent bugs retired at first real execution 10-22:
# `tar | head` = SIGPIPE under set -o pipefail; MSRTC_CLI was unbound)
tar tzf "$CLI_TGZ" > "$TMP/cli-list.txt"
CLI_ROOT=$(head -1 "$TMP/cli-list.txt" | cut -d/ -f1)
for f in lib/libmediaservo_client.so "lib/libmediaservo_client.so.$MAJOR" \
         include/mediaservo/client.h include/mediaservo/client.hpp \
         lib/pkgconfig/mediaservo-client.pc lib/cmake/mediaservo/mediaservoConfig.cmake \
         docs/sdk-cxx/client.md \
         sdk-client-version.txt CHANGES.md; do
    grep -q "^$CLI_ROOT/$f$" "$TMP/cli-list.txt" || { echo "FAIL: sdk-client package lacks $f"; FAIL=1; }
done
grep -qE "libmediaservo_(field|link|deck)" "$TMP/cli-list.txt" && { echo "FAIL: sdk-client package polluted by device-side libs"; FAIL=1; }
grep -q "site-packages" "$TMP/cli-list.txt" && { echo "FAIL: sdk-client package polluted by the python device side"; FAIL=1; }
grep -qE "^$CLI_ROOT/docs/sdk-cxx/(field|link|deck).md$" "$TMP/cli-list.txt" && { echo "FAIL: sdk-client package polluted by device-side docs"; FAIL=1; }
echo "OK: sdk-client half-package shaped (client-only + zero device-side contamination)"
# N2 manifest content spot-check: the client package lists exactly one cmake component and ffmpeg=false (readelf-backed)
mkdir -p "$TMP/cli"
tar xzf "$CLI_TGZ" -C "$TMP/cli" "$CLI_ROOT/manifest.json" 2>/dev/null
SPV=$(grep -oE "pub const SIGNALING_PROTOCOL_VERSION: u32 = [0-9]+" crates/mediaservo-common/src/protocol.rs | grep -oE "[0-9]+$")
SMIN=$(grep -oE "pub const SIGNALING_PROTOCOL_MIN_SUPPORTED: u32 = [0-9]+" crates/mediaservo-common/src/protocol.rs | grep -oE "[0-9]+$")
export SPV SMIN
python3 - "$TMP/cli/$CLI_ROOT/manifest.json" <<'PYV'
import json, os, sys
d = json.load(open(sys.argv[1]))
assert d["package"] == "sdk-client" and d["schema"] == 1
c = [x for x in d["components"] if "cmake_component" in x]
assert [x["cmake_component"] for x in c] == ["client"], c
assert c[0]["requires_ffmpeg"] in (False, None), c
assert d["protocol"]["frame_meta_wire_version"] == 0, "wire version must equal the generated source value"
assert d["protocol"]["signaling_protocol_version"] == int(os.environ["SPV"]), "manifest signaling_protocol_version != protocol.rs const"
assert d["protocol"]["signaling_min_supported"] == int(os.environ["SMIN"]), "manifest signaling_min_supported != protocol.rs const"
assert set(d["protocol"]) == {"frame_meta_wire_version", "token_schema_version",
                              "signaling_protocol_version", "signaling_min_supported"}, d["protocol"]
print("OK: manifest.json content reconciled (client-only / ffmpeg evidence / four-field protocol tuple)")
PYV

# ── 6. Version contract file content (D-H14 minimal: workspace + FrameMeta wire version) ──
note "version contract file"
mkdir -p "$TMP/sdk"
tar xzf "$SDK_TGZ" -C "$TMP/sdk" "$SDK_ROOT/sdk-field-version.txt"
grep -q "workspace_version: $VER" "$TMP/sdk/$SDK_ROOT/sdk-field-version.txt" || { echo "FAIL: sdk-field-version.txt lacks workspace_version=$VER"; FAIL=1; }
FW=$(grep -oE "pub const WIRE_VERSION: u8 = [0-9]+" crates/mediaservo-link/src/frame.rs | grep -oE "[0-9]+$")
grep -q "^frame_meta_version: $FW$" "$TMP/sdk/$SDK_ROOT/sdk-field-version.txt" || { echo "FAIL: sdk-field-version.txt frame_meta_version != source value $FW (floating-number pin)"; FAIL=1; }
TV=$(grep -oE "pub const VERSION: u8 = [0-9]+" crates/mediaservo-link/src/token.rs | grep -oE "[0-9]+$")
grep -q "^token_schema_version: $TV$" "$TMP/sdk/$SDK_ROOT/sdk-field-version.txt" || { echo "FAIL: token_schema_version != source value $TV (floating-number pin)"; FAIL=1; }
grep -q "^signaling_protocol_version: $SPV$" "$TMP/sdk/$SDK_ROOT/sdk-field-version.txt" || { echo "FAIL: sdk-field-version.txt signaling_protocol_version != source value $SPV (C50/G1 pin)"; FAIL=1; }
grep -q "^signaling_min_supported: $SMIN$" "$TMP/sdk/$SDK_ROOT/sdk-field-version.txt" || { echo "FAIL: sdk-field-version.txt signaling_min_supported != source value $SMIN (C50/G1 pin)"; FAIL=1; }
grep -q "^token_schema_version: 1$" "$TMP/sdk/$SDK_ROOT/sdk-field-version.txt" || { echo "FAIL: sdk-field-version.txt lacks token_schema_version"; FAIL=1; }
if [ "$SDK_ONLY" = 0 ]; then
    grep -q "workspace_version: $VER" <(tar xzf "$HOST_TGZ" -O "$HOST_ROOT/host-version.txt") || { echo "FAIL: host-version.txt lacks workspace_version=$VER"; FAIL=1; }
    echo "OK: version contract files (host-version.txt + sdk-field-version.txt) content correct"
else
    echo "OK: version contract file (sdk-field-version.txt) content correct (host leg skipped: --sdk-only)"
fi

# ── 7. dist/ gitignore ──────────────────────────────
note "dist/ gitignore"
git check-ignore dist/ >/dev/null || { echo "FAIL: dist/ is not gitignored"; FAIL=1; }
echo "OK: dist/ is gitignored"

echo
if [ "$FAIL" = 0 ]; then
    if [ "$SDK_ONLY" = 1 ]; then echo "PASS: package e2e all green (SDK slice: $SDK_TGZ)"; else echo "PASS: package e2e all green ($HOST_TGZ + $SDK_TGZ)"; fi
else
    echo "FAIL: $FAIL checks failed"; exit 1
fi

# P-0 guard: the sdk-only slice must leave the managed-process census untouched.
if [ "$SDK_ONLY" = 1 ]; then
    PROC_NOW=$(ps -eo comm 2>/dev/null | grep -cE '^(mediaservo-|msrtc-|oxmgr)' || true)
    if [ "$PROC_NOW" != "$PROC_BASE" ]; then
        echo "FAIL: sdk-only run changed the managed-process census ($PROC_BASE -> $PROC_NOW)"
        exit 1
    fi
    echo "OK: sdk-only guard held (managed-process census $PROC_BASE unchanged, no SHM wipe)"
fi
