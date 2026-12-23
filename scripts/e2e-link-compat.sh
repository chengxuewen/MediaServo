#!/usr/bin/env bash
# e2e-link-compat.sh — canonical MSF1 v1 compatibility contract (wire evolution).
# The old v0/dual compatibility matrix is retired: canonical `video/raw/<id>` is MSF1 v1 only,
# old v0-only tokens are rejected on pixel topics (JSON/telemetry remain major=0), and v1 TLV/minor
# evolution is covered by frame_v1/version_mismatch tests.
#
# Usage: scripts/e2e-link-compat.sh [--sdk DIR] [--token FILE]  (flags accepted for caller compat)
set -uo pipefail
cd "$(dirname "$0")/.."
FAIL=0
NOTE() { printf '\n== %s ==\n' "$*"; }
FAIL_MSG() { echo "FAIL: $*"; FAIL=1; }

while [ $# -gt 0 ]; do
    case "$1" in
        --sdk|--token) shift 2 ;;
        -h|--help) sed -n '1,10p' "$0"; exit 0 ;;
        *) echo "e2e-link-compat: unknown argument: $1" >&2; exit 2 ;;
    esac
done

NOTE "canonical v1 + version/attribute mismatch contract"
cargo test -q -p mediaservo-link --test version_mismatch --test framebus --test acl --test token --test frame \
    || FAIL_MSG "mediaservo-link compatibility tests failed"

NOTE "v1 frame envelope (TLV/minor/flags/I420-only)"
cargo test -q -p mediaservo-link --lib frame_v1 || FAIL_MSG "frame_v1 tests failed"

NOTE "legacy token renewal to mixed [0,1]"
cargo test -q -p mediaservo-host --test token_migration --test token_runtime_acl \
    || FAIL_MSG "token migration tests failed"

NOTE "catalog residue gate"
bash scripts/check-topic-catalog.sh || FAIL_MSG "legacy dialect residue found"

if [ "$FAIL" = 0 ]; then
    echo "OK: e2e-link-compat (canonical MSF1 v1; v0-only tokens rejected on pixels; JSON unaffected; single-write)"
    exit 0
fi
echo "e2e-link-compat: FAIL"
exit 1
