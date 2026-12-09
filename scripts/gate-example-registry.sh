#!/usr/bin/env bash
# gate-example-registry.sh — examples' CMake registry must match cargo's truth.
#
# T1 (2026-12-09): examples/CMakeLists.txt derives its registry from
# `cargo metadata` (a stale hand list made qoe_probe's target vanish with a
# FATAL at configure). This gate is the standing round-trip audit: cargo's
# example count must equal the .rs files on disk — adding an example file
# without its Cargo.toml [[example]] entry (the FATAL shape) goes red here.
#
# Quick mode, no build products needed: it reads the manifest and the tree.
set -uo pipefail
cd "$(dirname "$0")/.."

cargo metadata --no-deps --format-version 1 2>/dev/null > /tmp/opencode/.gate-ex-meta.json || {
    echo "FAIL: example-registry — cargo metadata failed (broken toolchain is a red, not a skip)"
    exit 1
}

cargo_examples=$(python3 -c "
import json
m = json.load(open('/tmp/opencode/.gate-ex-meta.json'))
p = [t for t in m['packages'] if t['name'] == 'examples']
print(len([t for t in p[0]['targets'] if t['kind'] == ['example']]) if p else 0)
")

disk_examples=$(ls examples/rs/*.rs 2>/dev/null | wc -l)

if [ "$cargo_examples" -eq 0 ]; then
    echo "FAIL: example-registry — 'examples' package not found in metadata (manifest broken?)"
    exit 1
fi
if [ "$cargo_examples" -ne "$disk_examples" ]; then
    echo "FAIL: example registry drift — cargo metadata has $cargo_examples examples, disk has $disk_examples .rs files (an [[example]] entry is missing in examples/Cargo.toml → configure-time FATAL for that target)"
    exit 1
fi
echo "OK: example registry in sync (cargo $cargo_examples == disk $disk_examples)"