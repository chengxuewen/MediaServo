#!/usr/bin/env bash
# e2e-foxglove-bridge-server.sh — server-diag Foxglove bridge clean-bus e2e.
# Runs real server-diag + real WebSocket client (isolated temp iceoryx2 root):
# default 7-channel whitelist/schema/payloads, opt-in audit/cred/dynamic room,
# disabled no-listener, invalid bridge fail-open recording, slow-client safety,
# plus server_diag_e2e clean-bus regressions.
set -euo pipefail
cd "$(dirname "$0")/.."
unset MESON_ARGS MESON 2>/dev/null || true

echo "== server Foxglove bridge clean-bus e2e =="
cargo test -q -p mediaservo-server --no-default-features --test foxglove_bridge -- --test-threads=1
cargo test -q -p mediaservo-server --no-default-features --test server_diag_e2e -- --test-threads=1
echo "PASS: server Foxglove bridge clean-bus e2e"
