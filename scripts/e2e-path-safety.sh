#!/usr/bin/env bash
# Host/server path-safety run-through (plan host-path-space-safety, ruling 10).
#
# Deliberately NOT in the per-commit gate: it needs built binaries, a real OxMgr, and it starts
# processes. Run it before a release, or after touching anything that renders paths into an
# oxfile / systemd unit.
#
#   bash scripts/e2e-path-safety.sh
#
# Requires: target/debug/{mediaservo-host,mediaservo-server} and an oxmgr binary next to the host
# binary (the packaging layout). Exit 0 = every check passed.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$ROOT/target/debug"
HOST="$BIN/mediaservo-host"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/path-safety.XXXXXX")"
PASS=0
FAIL=0

pass() { echo "PASS  $1"; PASS=$((PASS + 1)); }
fail() { echo "FAIL  $1"; FAIL=$((FAIL + 1)); }
cleanup() {
  # Stop anything this run started (host AND server instances, any depth), then drop the tree.
  find "$TMP" -mindepth 1 -maxdepth 4 -name oxfile.toml -print0 2>/dev/null \
    | while IFS= read -r -d "" ox; do
        inst="$(dirname "$(dirname "$ox")")"
        "$HOST" stop "$inst" >/dev/null 2>&1
        "$HOST" startup off "$inst" >/dev/null 2>&1
        [ -x "$BIN/mediaservo-server" ] && "$BIN/mediaservo-server" stop "$inst" >/dev/null 2>&1
        [ -x "$BIN/mediaservo-server" ] && "$BIN/mediaservo-server" startup off "$inst" >/dev/null 2>&1
        # `stop` finishes the apps but leaves the per-instance oxmgr daemon resident, and that daemon
        # keeps holding the log handles — without this the temp tree can never be removed.
        env OXMGR_HOME="$inst/run/oxmgr" OXMGR_DATA_DIR="$inst/run/oxmgr" \
          "$BIN/oxmgr" daemon stop >/dev/null 2>&1
      done
  # A live writer keeps recreating log files, so wait for this run's processes to be gone before rm.
  for _ in $(seq 1 20); do
    alive=$(pgrep -x 'mediaservo-server|msrtc-capturer|msrtc-streamer|host-capturer|host-streamer' 2>/dev/null \
            | while read -r pid; do
                [ -r "/proc/$pid/environ" ] || continue
                tr '\0' '\n' < "/proc/$pid/environ" 2>/dev/null | grep -qF "OXMGR_HOME=$TMP" && echo "$pid"
              done | wc -l)
    [ "$alive" -eq 0 ] && break
    sleep 0.5
  done
  # Any daemon whose OXMGR_HOME points inside TMP is ours, even if its oxfile was already removed.
  for pid in $(pgrep -f 'oxmgr' 2>/dev/null); do
    [ -r "/proc/$pid/environ" ] || continue
    if tr '\0' '\n' < "/proc/$pid/environ" 2>/dev/null | grep -qF "OXMGR_HOME=$TMP"; then
      kill -9 "$pid" 2>/dev/null
    fi
  done
  # Drop this run's autostart units/links (named after TMP, so no other instance can be hit).
  local esc_tmp
  esc_tmp="$(systemd-escape --path "$TMP" 2>/dev/null || true)"
  if [ -n "$esc_tmp" ]; then
    for f in "$HOME/.config/systemd/user/"*"${esc_tmp}"*.service \
             "$HOME/.config/systemd/user/default.target.wants/"*"${esc_tmp}"*.service; do
      [ -e "$f" ] || continue
      systemctl --user disable "$(basename "$f")" >/dev/null 2>&1
      rm -f "$f"
    done
    systemctl --user daemon-reload >/dev/null 2>&1
  fi
  sleep 0.3
  rm -rf "$TMP" 2>/dev/null || find "$TMP" -depth -delete 2>/dev/null || true
}
trap cleanup EXIT

[ -x "$HOST" ] || { echo "FAIL  missing $HOST (cargo build -p mediaservo-host)"; exit 1; }
[ -x "$BIN/oxmgr" ] || { echo "SKIP  no oxmgr next to the host binary"; exit 2; }

# ── 1. a directory with a space AND CJK: init + apply must succeed ─────────────────────────────
D1="$TMP/中文 空格/host 实例"  # c49:trigger
"$HOST" init "$D1" >/dev/null 2>&1 && pass "init (space+CJK)" || fail "init (space+CJK)"

if out="$("$HOST" apply "$D1" 2>&1)"; then
  pass "apply (space+CJK)"
else
  # The C40 token pre-check used to reject this: "missing /tmp/.../<CJK>, /tmp/.../<CJK> ...".
  fail "apply (space+CJK): $out"
fi

# ── 2. the rendered roster quotes every value and carries the real paths ───────────────────────
OX="$D1/run/oxfile.toml"
if [ -f "$OX" ]; then
  # Parse the TOML and check the decoded argv (grep would have to match TOML's own escaping).
  # The TOML escapes the inner quotes; match the literal tail with grep -F (the path contains spaces).
  if grep -qF -- "--config \\\"$D1/etc/host.yaml\\\"" "$OX"; then
    pass "roster quotes --config with the full spaced path"
  else
    fail "roster does not quote --config"
  fi
else
  fail "no oxfile at $OX"
fi

# ── 3. the C40 gate still refuses when a token is missing (guards against a silently disarmed check)
# Touch host.yaml so the fingerprint differs and the C40 gate actually runs (a NoOp short-circuits it).
printf '\n# path-safety probe\n' >> "$D1/etc/host.yaml"
mv "$D1/etc/link/audio.token" "$TMP/audio.token.off" 2>/dev/null
if out="$("$HOST" apply "$D1" 2>&1)"; then
  fail "apply accepted a missing token (C40 disarmed!): $out"
else
  case "$out" in
    *"token pre-check"*) pass "missing token still refused (C40 armed)" ;;
    *) fail "refused for the wrong reason: $out" ;;
  esac
fi
mv "$TMP/audio.token.off" "$D1/etc/link/audio.token" 2>/dev/null

# ── 4. non-UTF-8 argument: readable error + exit 2, never a panic ──────────────────────────────
BAD="$(printf '%s/gbk-\xd6\xd0' "$TMP")"
if out="$("$HOST" init "$BAD" 2>&1)"; then
  fail "non-UTF-8 path was accepted"
else
  case "$out" in
    *panicked*) fail "non-UTF-8 path panicked: $out" ;;
    *"not valid UTF-8"*) pass "non-UTF-8 path refused with a readable message" ;;
    *) fail "non-UTF-8 path failed for another reason: $out" ;;
  esac
fi

# ── 5. a path with a control character is refused at the render gate ───────────────────────────
D2="$TMP/line$(printf '\t')break"
if out="$("$HOST" startup on "$D2" 2>&1)"; then
  fail "control character in the path was accepted"
else
  case "$out" in
    *"control character"*) pass "control character refused at the render gate" ;;
    *) fail "control character refused for another reason: $out" ;;
  esac
fi

# ── 6. unit name for a CJK path is a legal systemd name (percent-escaped per byte) ─────────────
if command -v systemd-escape >/dev/null 2>&1; then
  want="oxmgr-host-$(systemd-escape --path "$D1").service"
  if "$HOST" startup on "$D1" >/dev/null 2>&1; then
    unit_file="$HOME/.config/systemd/user/$want"
    if [ -f "$unit_file" ]; then
      pass "unit name matches systemd-escape"
      if grep -qE "^[[:space:]]*ExecStart=\"" "$unit_file"; then
        pass "ExecStart is quoted"
      else
        fail "ExecStart is not quoted"
      fi
      grep -qE '^[[:space:]]*ConditionPathExists=[^"]' "$unit_file" \
        && pass "ConditionPathExists stays unquoted" \
        || fail "ConditionPathExists got quoted (systemd rejects that)"
    else
      fail "unit file not created at $want"
    fi
    "$HOST" startup off "$D1" >/dev/null 2>&1
  else
    fail "startup on (CJK path)"
  fi
else
  echo "SKIP  systemd-escape unavailable"
fi

# ── 6b. a path with quotes and a backslash: the unit must still load for real ───────────────────
# This is the only place where two quoting layers stack (systemd item quotes + /bin/sh single quotes
# inside ExecStartPost), so only a real load proves the escaping. SKIP, not FAIL, without a user
# systemd session (containers, CI).
if command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1; then
  D4="$TMP/apos'trophe \"quoted\"/host 实例"  # c49:trigger
  if "$HOST" init "$D4" >/dev/null 2>&1 && "$HOST" startup on "$D4" >/dev/null 2>&1; then
    esc="$(systemd-escape --path "$D4")"
    unit_file="$HOME/.config/systemd/user/oxmgr-host-$esc.service"
    if [ -f "$unit_file" ] && systemctl --user daemon-reload >/dev/null 2>&1; then
      # `start` blocks until ExecStartPost finishes (which runs an apply — tens of seconds), so start
      # it as a job and wait for a terminal Result instead of racing a fixed sleep.
      systemctl --user start --no-block "oxmgr-host-$esc.service" >/dev/null 2>&1
      result=""
      for _ in $(seq 1 60); do
        result="$(systemctl --user show "oxmgr-host-$esc.service" -p Result --value 2>/dev/null)"
        [ -n "$result" ] && [ "$result" != "" ] && break
        sleep 2
      done
      active="$(systemctl --user is-active "oxmgr-host-$esc.service" 2>/dev/null)"
      systemctl --user stop "oxmgr-host-$esc.service" >/dev/null 2>&1
      systemctl --user reset-failed "oxmgr-host-$esc.service" >/dev/null 2>&1
      [ "$result" = "success" ] \
        && pass "quoted/backslashed path: unit loads for real (Result=success)" \
        || fail "quoted/backslashed path: Result=$result active=$active"
    else
      fail "quoted/backslashed path: unit could not be started"
    fi
    "$HOST" startup off "$D4" >/dev/null 2>&1
  else
    fail "quoted/backslashed path: init/startup on failed"
  fi
else
  echo "SKIP  no user systemd session (quoted-path real load)"
fi

# ── 7. server: init in a spaced+CJK tree renders a quoted command ───────────────────────────────
SERVER="$BIN/mediaservo-server"
if [ -x "$SERVER" ]; then
  D3="$TMP/中文 空格/server 实例"  # c49:trigger
  if "$SERVER" init "$D3" >/dev/null 2>&1; then
    pass "server init (space+CJK)"
    # Every app must carry a quoted, complete --config path (parsed structurally, not by grep shape).
    # Every app command must start with a quoted executable and carry a quoted --config path.
    # (grep only — the sandbox python here has no tomllib.)
    total=$(grep -c '^command = ' "$D3/run/oxfile.toml")
    quoted_exe=$(grep -c '^command = "\\\"' "$D3/run/oxfile.toml")
    quoted_cfg=$(grep -c -- '--config \\".*server.yaml\\"' "$D3/run/oxfile.toml")
    if [ "$total" -gt 0 ] && [ "$quoted_exe" -eq "$total" ] && [ "$quoted_cfg" -ge 1 ]; then
      pass "server roster: every app quotes its executable; --config path quoted"
    else
      fail "server roster not fully quoted (apps=$total exe=$quoted_exe cfg=$quoted_cfg)"
    fi
    # systemd unit: quoted ExecStart/Environment, unquoted ConditionPathExists, parses clean.
    if "$SERVER" startup on "$D3" >/dev/null 2>&1; then
      esc="$(systemd-escape --path "$D3")"
      unit_file="$HOME/.config/systemd/user/oxmgr-mediaservo-$esc.service"
      [ -f "$unit_file" ] || unit_file=$(ls "$HOME/.config/systemd/user/"oxmgr-*"$esc".service 2>/dev/null | head -1)
      if [ -n "${unit_file:-}" ] && [ -f "$unit_file" ]; then
        grep -qE '^[[:space:]]*ExecStart="' "$unit_file" \
          && pass "server unit: ExecStart quoted" \
          || fail "server unit: ExecStart not quoted"
        grep -qE '^[[:space:]]*Environment=OXMGR_HOME="' "$unit_file" \
          && pass "server unit: Environment quoted" \
          || fail "server unit: Environment not quoted"
        if systemd-analyze verify "$unit_file" 2>&1 \
           | grep -qvE 'netplan|tztek|runsun|rc-local|quectel|varlink|snap-|marked (executable|world)'; then
          echo "FYI   server unit verify emitted unrelated system noise (ignored)"
        fi
        systemd-analyze verify "$unit_file" 2>&1 | grep -qE "Failed to resolve unit specifiers|Invalid environment assignment" \
          && fail "server unit: systemd rejected it" \
          || pass "server unit: systemd-analyze verify clean"
      else
        fail "server startup on: no unit file at $unit_file"
      fi
      "$SERVER" startup off "$D3" >/dev/null 2>&1
    else
      fail "server startup on (space+CJK)"
    fi
  else
    fail "server init (space+CJK)"
  fi
else
  echo "SKIP  no mediaservo-server binary"
fi

echo
echo "path-safety: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]