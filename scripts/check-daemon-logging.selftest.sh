#!/usr/bin/env bash
# Red/green self-test for the daemon raw-print gate
# (docs/reference/logging.md §5, unified-logging T4.2).
#
# Proves, without touching the real working tree:
#   1. every active daemon bin still carries the crate-level raw-print deny;
#   2. a fixture with `println!` fails clippy with clippy::print_stdout;
#   3. a fixture with `eprintln!` fails clippy with clippy::print_stderr;
#   4. a clean fixture passes clippy.
set -euo pipefail
cd "$(dirname "$0")/.."

tmp="$(mktemp -d "${TMPDIR:-/tmp}/daemon-logging-selftest.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

bins=(
  crates/mediaservo-host/src/bin/host-agent.rs
  crates/mediaservo-host/src/bin/host-audio.rs
  crates/mediaservo-host/src/bin/host-capturer.rs
  crates/mediaservo-host/src/bin/host-controller.rs
  crates/mediaservo-host/src/bin/host-emergency.rs
  crates/mediaservo-host/src/bin/host-recorder.rs
  crates/mediaservo-host/src/bin/host-streamer.rs
  crates/mediaservo-host/src/bin/host-legacy.rs
  crates/mediaservo-host/src/bin/host-diag/main.rs
  crates/mediaservo-server/src/bin/server_diag.rs
)
for b in "${bins[@]}"; do
  if ! grep -q '^#!\[deny(clippy::print_stdout, clippy::print_stderr)\]' "$b"; then
    echo "check-daemon-logging: FAIL — missing crate-level raw-print deny in $b"
    exit 1
  fi
done

fixture="$tmp/fixture"
mkdir -p "$fixture/src"
cat > "$fixture/Cargo.toml" <<'EOF'
[package]
name = "rawprint-fixture"
version = "0.0.0"
edition = "2021"
EOF

run_fixture() { # <body> <log>
  printf '%s\n' "$1" > "$fixture/src/main.rs"
  (cd "$fixture" && CARGO_TARGET_DIR="$tmp/target" \
    cargo clippy --offline --quiet -- -D warnings > "$2" 2>&1)
}

# Negative 1: println must be rejected by the crate-level deny.
if run_fixture '#![deny(clippy::print_stdout, clippy::print_stderr)]
fn main() {
    println!("seeded stdout");
}' "$tmp/stdout.log"; then
  echo "check-daemon-logging: FAIL — println fixture passed clippy"
  exit 1
fi
if ! grep -q 'print_stdout' "$tmp/stdout.log"; then
  echo "check-daemon-logging: FAIL — println rejection did not name print_stdout:"
  cat "$tmp/stdout.log"
  exit 1
fi

# Negative 2: eprintln must be rejected by the crate-level deny.
if run_fixture '#![deny(clippy::print_stdout, clippy::print_stderr)]
fn main() {
    eprintln!("seeded stderr");
}' "$tmp/stderr.log"; then
  echo "check-daemon-logging: FAIL — eprintln fixture passed clippy"
  exit 1
fi
if ! grep -q 'print_stderr' "$tmp/stderr.log"; then
  echo "check-daemon-logging: FAIL — eprintln rejection did not name print_stderr:"
  cat "$tmp/stderr.log"
  exit 1
fi

# Positive control: the same crate shape without raw prints passes.
if ! run_fixture '#![deny(clippy::print_stdout, clippy::print_stderr)]
fn main() {}' "$tmp/clean.log"; then
  echo "check-daemon-logging: FAIL — clean fixture failed clippy:"
  cat "$tmp/clean.log"
  exit 1
fi

echo "check-daemon-logging selftest ✓ (stdout red / stderr red / clean green / deny present in ${#bins[@]} bins)"
