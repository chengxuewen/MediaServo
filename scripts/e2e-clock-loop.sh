#!/usr/bin/env bash
# S2-Native closed-loop ground-truth E2E (self-contained: builds + starts its own server).
# Single-process example pushes ONE clock-burned stream through the SFU and pulls it back,
# reads the burned UTC timestamp from decoded frames -> e2e = read_now - burned_ms.
# Runs baseline + injected-100ms and asserts the falsification shift (~100ms +/-10).
#
# Usage: bash scripts/e2e-clock-loop.sh [run_secs] [inject_ms]
#   EVIDENCE_DIR=<dir>  optional: write baseline/injected JSON there
#   MSRTC_PORT / MEDIASERVO_SFU_PORT  optional port overrides (default 9801 / 21000)
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$(pwd)"

RUN_SECS="${1:-10}"
INJECT_MS="${2:-100}"
PORT="${MSRTC_PORT:-9801}"
SFU_PORT="${MEDIASERVO_SFU_PORT:-21000}"

# toolchain (pixi env if present)
if [ -d "$ROOT/.pixi/envs/default/bin" ]; then
  export PATH="$ROOT/.pixi/envs/default/bin:$PATH"
  export LIBCLANG_PATH="${LIBCLANG_PATH:-$ROOT/.pixi/envs/default/lib}"
fi

echo "== build server + example =="
cargo build -p mediaservo-server -p examples --example e2e_clock_loop

LAB="$(mktemp -d /tmp/e2e-clock-XXXXXX)"
SRV_PID=""
cleanup() {
  [ -n "$SRV_PID" ] && kill "$SRV_PID" 2>/dev/null || true
  rm -rf "$LAB"
}
trap cleanup EXIT

echo "== init lab $LAB =="
./target/debug/mediaservo-server init "$LAB" >/dev/null
# seed a known dev admin (admin/admin123) and listen port
cat > "$LAB/etc/accounts.yaml" <<'YAML'
accounts:
  admin:
    password_hash: "sha256:bf6b5bdb74c79ece9fc0ad0ac9fb0359f9555d4f35a83b2e6ec69ae99e09603d"
    role: admin
YAML
sed -i "s/port: 9800/port: $PORT/" "$LAB/etc/server.yaml"
# init bootstraps a random PSK; pin the dev PSK the example uses
sed -i 's/^psk: .*/psk: "mediaservo-dev"/' "$LAB/etc/server.yaml"

echo "== start server (port $PORT, sfu $SFU_PORT) =="
MEDIASERVO_SFU_PORT="$SFU_PORT" MEDIASERVO_SFU_ANNOUNCED_IP=127.0.0.1 \
  MEDIASERVO_ALLOW_DEV_CREDENTIALS=1 \
  ./target/debug/mediaservo-server run --config "$LAB/etc/server.yaml" >"$LAB/server.log" 2>&1 &
SRV_PID=$!
for _ in $(seq 1 25); do
  curl -sf --noproxy '*' "http://127.0.0.1:$PORT/health" >/dev/null && break
  sleep 1
done
curl -sf --noproxy '*' "http://127.0.0.1:$PORT/health" >/dev/null || { echo "ERROR: server not healthy"; tail -5 "$LAB/server.log"; exit 1; }

run_example() { # $1 = inject ms
  RUST_LOG=warn SFU_E2E_WS_URL="ws://127.0.0.1:$PORT/ws" SFU_E2E_PSK=mediaservo-dev \
    MSRTC_USER=admin MSRTC_PASS=admin123 MSRTC_RUN_SECS="$RUN_SECS" INJECT_DELAY_MS="$1" \
    SFU_E2E_BITRATE=2000 ./target/debug/examples/e2e_clock_loop 2>/dev/null | tail -1
}

echo "== baseline (inject 0) =="
BASE="$(run_example 0)"; echo "$BASE"
echo "== injected (inject $INJECT_MS) =="
INJ="$(run_example "$INJECT_MS")"; echo "$INJ"

if [ -n "${EVIDENCE_DIR:-}" ]; then
  mkdir -p "$EVIDENCE_DIR"
  echo "$BASE" > "$EVIDENCE_DIR/baseline.json"
  echo "$INJ" > "$EVIDENCE_DIR/injected.json"
fi

echo "== assert =="
python3 - "$BASE" "$INJ" "$INJECT_MS" <<'PY'
import json, sys
base, inj, inject = json.loads(sys.argv[1]), json.loads(sys.argv[2]), int(sys.argv[3])
bp, ip = base["e2e_ms"]["p50"], inj["e2e_ms"]["p50"]
shift = ip - bp
ok_shift = abs(shift - inject) <= 10
ok_decode = base["decode_rate"] > 0.5 and inj["decode_rate"] > 0.5
print(f"baseline_p50={bp}ms injected_p50={ip}ms shift={shift}ms (expect {inject}+/-10)")
print(f"decode_rate base={base['decode_rate']} inj={inj['decode_rate']} (>0.5 required)")
print(f"trailer_e2e_p50 base={base['trailer_e2e_p50_ms']}ms inj={inj['trailer_e2e_p50_ms']}ms")
if not ok_shift: print("FAIL: falsification shift out of tolerance"); sys.exit(1)
if not ok_decode: print("FAIL: decode rate too low"); sys.exit(1)
print("PASS")
PY
echo "== done =="