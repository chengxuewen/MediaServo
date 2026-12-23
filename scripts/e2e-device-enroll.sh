#!/usr/bin/env bash
# M2 device-identity regression entry (registry metadata/enrollment tokens/v2 signature).
# Full browser/live-fleet e2e lane is completed in M6 (identity-e2e).
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$PWD/.pixi/envs/default/bin:$PATH"
cargo test -q -p mediaservo-server --lib devices::m2_tests
cargo test -q -p mediaservo-server --lib enrollment::tests
cargo test -q -p mediaservo-server --test device_m2_test --test device_enroll_test --test admin_device_test
