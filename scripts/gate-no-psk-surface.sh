#!/usr/bin/env bash
# M3/0.2.0 zero-PSK-surface gate (MC7) — WIP: NOT wired to all-gates yet (expected red until
# M3 exit cleanup of unit-test fixtures/examples/scripts/www lands).
# Exemptions (D1.3): 4014 migration error handling lines and historical docs/CHANGELOG.
set -euo pipefail
cd "$(dirname "$0")/.."
PATTERN='MEDIASERVO_PSK|ServerConfig[^[:alnum:]_]*\.psk|/api/admin/psk|PskViewed|PskRotated|SessionIdentity::Legacy|Entry::Secret|secret_hash|device_secret|DeviceCredential|SimplePskAuth|PskAuthFailed|ALLOW_DEV_ENROLL|ws_psk_wait_secs|list_rooms_psk|signaling\.psk|--psk|Authorization: Psk|Authorization", "Psk|SFU_E2E_PSK|"psk"|\.psk\b|psk:'
SCAN_DIRS=(crates bindings examples scripts www config docker .github)
SCAN_FILES=(docker-compose.yml .env.example)

scan() {
  local roots=()
  for d in "${SCAN_DIRS[@]}"; do [ -d "$d" ] && roots+=("$d"); done
  for f in "${SCAN_FILES[@]}"; do [ -f "$f" ] && roots+=("$f"); done
  grep -rnE "$PATTERN" --include='*.rs' --include='*.ts' --include='*.tsx' --include='*.js' --include='*.mjs' --include='*.c' --include='*.cpp' --include='*.h' --include='*.hpp' --include='*.py' --include='*.sh' --include='*.yml' --include='*.yaml' --include='*.conf' --include='*.ps1' --exclude-dir=target --exclude-dir=node_modules --exclude-dir=tests --exclude-dir=benches --exclude-dir=.git "${roots[@]}" 2>/dev/null \
    | grep -vE '/(tests?|benches|target)/|/docs/|CHANGELOG\.md|\.agents/|node_modules|4014|retired|migrate|M3/0\.2\.0|0\.2\.0: legacy PSK|legacy PSK text frame|^\s*#|//' || true
}

# Positive control: a seeded violation must be detected in the same run.
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
printf 'let psk = std::env::var("MEDIASERVO_PSK").ok();\n' > "$tmp/seeded.rs"
ctrl_hits="$(grep -cE "$PATTERN" "$tmp/seeded.rs" || true)"
if [ "$ctrl_hits" -lt 1 ]; then
  echo "GATE-NO-PSK ✗ positive control did not fire" >&2
  exit 2
fi

hits="$(scan | sort -u)"
if [ -n "$hits" ]; then
  echo "GATE-NO-PSK ✗ retired PSK surface found (positive control hit=$ctrl_hits):"
  printf '%s\n' "$hits" | head -60
  echo "--- count: $(printf '%s\n' "$hits" | wc -l)"
  exit 1
fi
echo "GATE-NO-PSK ✓ 0 hits (positive control hit=$ctrl_hits)"
