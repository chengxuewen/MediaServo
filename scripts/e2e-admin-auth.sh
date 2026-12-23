#!/usr/bin/env bash
# M1 admin auth regression entry (cookie/CSRF/roles/401/429/last-admin/API-key).
# Runs the real server crate integration stack; full browser/Playwright lane is M6.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$PWD/.pixi/envs/default/bin:$PATH"
cargo test -q -p mediaservo-server --test auth_m1_test --test admin_account_test --test admin_device_test --test device_enroll_test
