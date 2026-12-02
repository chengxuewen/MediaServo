#!/usr/bin/env bash
# verify-deploy.sh — did this site actually switch to the build in THIS folder?
#
# The failure it exists for is silent: you load the new tar, forget to bump TAG in
# .env, `docker compose up -d` sees no config change and keeps the old container.
# .env and the running container then AGREE on the old version — so comparing them
# to each other proves nothing. The expected values come from the artifact itself:
# the tag from the stamped .env.example, the image Id from MANIFEST. The Id matters
# because tags are reused (a rebuilt 0.1.4 has the same tag, different bytes).
#
# Usage: ./verify-deploy.sh     (in the deploy folder; exit 0 = PASS)
set -uo pipefail

fail() { echo "FAIL: $*" >&2; exit 1; }
cd "$(dirname "$0")" || fail "cannot cd to the script's folder"

# `.env` values: compose accepts CRLF, quotes and trailing `# comments` — normalize
# them away before comparing, or a correct deployment reads as a mismatch.
norm() { printf '%s' "$1" | tr -d '\r' | sed 's/[[:space:]]#.*$//' | tr -d "\"'" | xargs; }

# The decision table, pure enough to self-test: 0 = pass.
verdict() {  # <expected-tag> <env-tag> <running-tag> <health> <expected-id> <running-id>
    [ "$2" = "$1" ] || { echo ".env TAG ($2) != package tag ($1)"; return 1; }
    [ "$3" = "$1" ] || { echo "running image tag ($3) != package tag ($1)"; return 1; }
    [ "$4" = ok ] || { echo "/health: $4"; return 1; }
    if [ "$6" != "$5" ]; then
        echo "running image Id ($6) != package image Id ($5) — same tag, different build"
        return 1
    fi
    return 0
}

if [ "${1:-}" = "--self-test" ]; then
    verdict 0.1.4 0.1.4 0.1.4 ok sha256:a sha256:a || { echo "self-test: clean case failed"; exit 1; }
    verdict 0.1.4 0.1.3 0.1.3 ok sha256:a sha256:a >/dev/null && { echo "self-test: forgot-the-sed case PASSED (must fail)"; exit 1; }
    verdict 0.1.4 0.1.4 0.1.3 ok sha256:a sha256:a >/dev/null && { echo "self-test: old container PASSED (must fail)"; exit 1; }
    verdict 0.1.4 0.1.4 0.1.4 'unreachable' sha256:a sha256:a >/dev/null && { echo "self-test: dead health PASSED (must fail)"; exit 1; }
    verdict 0.1.4 0.1.4 0.1.4 ok sha256:a sha256:b >/dev/null && { echo "self-test: same-tag rebuild PASSED (must fail)"; exit 1; }
    echo "self-test ok (5 cases)"
    exit 0
fi

[ -f .env.example ] || fail "no .env.example in $(pwd) — run this from the package/deploy folder"
[ -f .env ] || fail "no .env in $(pwd) — copy .env.example to .env and fill the values first"
[ -f MANIFEST ] || fail "no MANIFEST in $(pwd) — this is not a complete package set"

EXPECTED="$(norm "$(sed -n 's/^TAG=//p' .env.example | tail -1)")"
[ -n "$EXPECTED" ] || fail ".env.example has no TAG= line — the package is incomplete"
ENV_TAG="$(norm "$(sed -n 's/^TAG=//p' .env | tail -1)")"
EXPECTED_ID="$(norm "$(sed -n 's/^image_id=//p' MANIFEST | tail -1)")"
[ -n "$EXPECTED_ID" ] || fail "MANIFEST has no image_id — repackage the artifact set"
[ "$EXPECTED_ID" != unknown ] \
    || fail "MANIFEST recorded image_id=unknown — the package cannot prove its build; repackage it"

# Locate the container the way compose does (no container_name in the compose file).
CID="$(docker compose ps -q server 2>/dev/null || true)"
if [ -z "$CID" ]; then
    # Fallback: resolve the project name the same way compose would (the compose
    # file writes `name: ${MEDIASERVO_BRAND:-mediaservo}`, which is not expandable).
    PROJECT="$(sed -n 's/^name:[[:space:]]*//p' docker-compose.yml 2>/dev/null | head -1)"
    case "$PROJECT" in
        *'${'*':-'*) PROJECT="${PROJECT##*:-}"; PROJECT="${PROJECT%\}}" ;;
        *'${'*)      PROJECT="${MEDIASERVO_BRAND:-mediaservo}" ;;
        '')          PROJECT="mediaservo" ;;
    esac
    CID="$(docker ps -q --filter "label=com.docker.compose.project=$PROJECT" \
                          --filter "label=com.docker.compose.service=server" | head -1)"
fi
[ -n "$CID" ] || fail "no running server container found (compose project here: $(pwd))"

IMG="$(docker inspect --format '{{.Config.Image}}' "$CID")"
case "$IMG" in
    *@*) fail "running image is pinned by digest ($IMG) — cannot compare tags; re-pin TAG in .env" ;;
esac
RUNNING="${IMG##*:}"
# {{.Image}} (the image the container was created from), NOT {{.Id}} (the
# container's own Id) — comparing a container Id to a MANIFEST image Id never
# matches.
RUNNING_ID="$(docker inspect --format '{{.Image}}' "$CID")"

PORT="$(norm "$(sed -n 's/^WEB_PORT=//p' .env | tail -1)")"
# compose lets the process environment override .env; honour the same order.
PORT="${PORT:-${WEB_PORT:-8080}}"
if curl --noproxy '*' -fsS --max-time 5 "http://127.0.0.1:$PORT/health" >/dev/null; then
    HEALTH="ok"
else
    HEALTH="unreachable (http://127.0.0.1:$PORT/health)"
fi

echo "expected (this package): $EXPECTED  ($EXPECTED_ID)"
echo ".env TAG:                $ENV_TAG"
echo "running image:           $IMG  ($RUNNING_ID)"
echo "health:                  $HEALTH"

verdict "$EXPECTED" "$ENV_TAG" "$RUNNING" "$HEALTH" "$EXPECTED_ID" "$RUNNING_ID" \
    || fail "this site is NOT running the build in this folder"
echo "PASS: this site runs $EXPECTED ($EXPECTED_ID)"