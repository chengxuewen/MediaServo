#!/usr/bin/env bash
# M3/0.2.0 zero-PSK-surface gate (MC7): scans shipped source/config/scripts/CI/examples/www
# for retired PSK / legacy device-secret surface, with same-run red/green positive controls.
# Exemptions (D1.3 only): migration error handling / legacy fail-fast / old-yaml tolerance lines
# carry an inline `gate-no-psk-allow: D1.3 <reason>` marker; historical docs/CHANGELOG are out of scope.
set -euo pipefail
cd "$(dirname "$0")/.."

PATTERN='MEDIASERVO_PSK|SFU_E2E_PSK|MS_PSK|/api/admin/psk|getPsk|rotatePsk|PskResponse|PskViewed|PskRotated|mask_psk|write_back_psk|PskAuthenticator|SimplePskAuth|PskAuthFailed|SessionIdentity::Legacy|Entry::Secret|DeviceCredential|list_rooms_psk|ws_psk_wait_secs|ALLOW_DEV_ENROLL|allow_dev_enroll|signaling\.psk|--psk|"psk"|\.psk\b|psk:|AuthMode::Psk|device_secret|rename = "secret_hash"|secret_hash:[[:space:]]*(Option|None)|legacy[ _]secret_hash|secret_hash.*sha256|sha256.*secret_hash|devices.*secret_hash|secret_hash\.is_some|contains\("secret_hash"\)|starts_with\("Psk "\)'

SCAN_ROOTS=()
for d in crates bindings examples scripts www config docker .github; do
  [ -d "$d" ] && SCAN_ROOTS+=("$d")
done
for f in docker-compose.yml .env.example; do
  [ -f "$f" ] && SCAN_ROOTS+=("$f")
done

scan_raw() {
  grep -rnE "$PATTERN" \
    --include='*.rs' --include='*.ts' --include='*.tsx' --include='*.js' --include='*.mjs' \
    --include='*.c' --include='*.cc' --include='*.cpp' --include='*.h' --include='*.hpp' \
    --include='*.py' --include='*.sh' --include='*.yml' --include='*.yaml' --include='*.conf' \
    --include='*.ps1' --include='*.json' \
    --exclude-dir=target --exclude-dir=node_modules --exclude-dir=.git --exclude-dir=dist \
    --exclude-dir=build --exclude-dir=tests --exclude-dir=benches \
    --exclude='gate-no-psk-surface.sh' \
    "${SCAN_ROOTS[@]}" 2>/dev/null || true
}

# Same-run controls: a seeded violation must be caught (red) and a clean file must be silent (green).
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
printf 'let psk = std::env::var("MEDIASERVO_PSK").ok();\n' > "$tmp/seeded_bad.rs"
printf 'let jwt = std::env::var("MEDIASERVO_JWT").ok();\n' > "$tmp/seeded_clean.rs"
ctrl_hits="$(grep -cE "$PATTERN" "$tmp/seeded_bad.rs" || true)"
clean_hits="$(grep -cE "$PATTERN" "$tmp/seeded_clean.rs" || true)"
if [ "$ctrl_hits" -lt 1 ] || [ "$clean_hits" -ne 0 ]; then
  echo "GATE-NO-PSK ✗ controls failed (seeded_bad hits=$ctrl_hits, clean hits=$clean_hits)" >&2
  exit 2
fi

raw_hits="$(scan_raw)"
allow_count="$(printf '%s\n' "$raw_hits" | grep -c 'gate-no-psk-allow: D1\.3' || true)"
hits="$(printf '%s\n' "$raw_hits" | grep -v 'gate-no-psk-allow: D1\.3' | sed '/^$/d' || true)"
if [ -n "$hits" ]; then
  echo "GATE-NO-PSK ✗ retired PSK surface found (controls: bad=$ctrl_hits clean=$clean_hits, D1.3 allowlisted=$allow_count):"
  printf '%s\n' "$hits" | head -120
  echo "--- count: $(printf '%s\n' "$hits" | wc -l)"
  exit 1
fi
echo "GATE-NO-PSK ✓ 0 unallowlisted hits (controls: bad=$ctrl_hits clean=$clean_hits; D1.3 allowlisted lines=$allow_count)"
