#!/usr/bin/env bash
# check-test-manifest.sh — run frozen on-demand-publish acceptance suites and verify exact test names/counts.
#
# Usage: bash 3rdparty/MediaServo/scripts/check-test-manifest.sh [suite ...]
#        bash 3rdparty/MediaServo/scripts/check-test-manifest.sh --self-test
#
# Frozen contract (docs/plans/on-demand-publish/PLAN.md §4):
# - manifest: docs/plans/on-demand-publish/acceptance-manifest.tsv (override: ON_DEMAND_MANIFEST)
# - `expected_total` is enforced ONLY for new dedicated test targets; existing targets
#   host:translate / field:push_e2e only require their listed test names to pass.
# - `command_ok` suites require exit 0 plus the suite's non-vacuous result marker.
# - This script is a pure runner: it never starts an isolated server/port/runtime itself.
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SUBMODULE_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
WORKSPACE_ROOT="$(cd "$SUBMODULE_ROOT/../.." && pwd)"
MANIFEST="${ON_DEMAND_MANIFEST:-$WORKSPACE_ROOT/docs/plans/on-demand-publish/acceptance-manifest.tsv}"

say() { printf '[check-test-manifest] %s\n' "$*" >&2; }

pixi_bin() {
    if command -v pixi >/dev/null 2>&1; then
        command -v pixi
    elif [[ -x "$HOME/.pixi/bin/pixi" ]]; then
        echo "$HOME/.pixi/bin/pixi"
    else
        return 1
    fi
}

# Frozen suite -> command mapping. Value is executed via `bash -c` with the suite cwd described below.
suite_command() {
    case "$1" in
        common:on_demand_protocol) echo "cargo test -p mediaservo-common --test on_demand_protocol" ;;
        host:translate) echo "cargo test -p mediaservo-host --test translate" ;;
        server:on_demand_config) echo "cargo test -p mediaservo-server --test on_demand_config" ;;
        server:demand_lib) echo "cargo test -p mediaservo-server --features sfu-mediasoup --lib -- demand::tests::" ;;
        server:on_demand) echo "cargo test -p mediaservo-server --features sfu-mediasoup --test on_demand" ;;
        field:on_demand_gate) echo "cargo test -p mediaservo-field --features test-hooks --test on_demand_gate -- --test-threads=1" ;;
        field:on_demand_probe) echo "cargo test -p mediaservo-field --features test-hooks --test on_demand_probe -- --test-threads=1" ;;
        field:on_demand_e2e) echo "cargo test -p mediaservo-field --features test-hooks --test on_demand_e2e -- --test-threads=1" ;;
        field:push_e2e) echo "cargo test -p mediaservo-field --test push_e2e -- --test-threads=1" ;;
        host:on_demand_streamer_e2e) echo "cargo test -p mediaservo-host --test on_demand_streamer_e2e -- --test-threads=1" ;;
        host:on_demand_live) echo "cargo test -p mediaservo-host --test on_demand_live -- --test-threads=1 --show-output" ;;
        tool:on_demand_env_selftest) echo "bash 3rdparty/MediaServo/scripts/e2e-on-demand-env.sh --self-test" ;;
        tool:test_manifest_selftest) echo "bash 3rdparty/MediaServo/scripts/check-test-manifest.sh --self-test" ;;
        tool:on_demand_docs_check) echo "bash 3rdparty/MediaServo/scripts/check-on-demand-docs.sh" ;;
        regression:common_sig_vectors) echo "cargo test -p mediaservo-common --test sig_vector --test sig_vector_sf" ;;
        regression:server_full) echo "cargo test -p mediaservo-server --features sfu-mediasoup -- --test-threads=1 --skip server_diag_records_bus_topics_into_readable_slice" ;;
        regression:field_push_full) echo "bash 3rdparty/MediaServo/scripts/e2e-on-demand-env.sh with -- cargo test -p mediaservo-field --test push_e2e -- --test-threads=1" ;;
        regression:host_streamer_gateway) echo "bash 3rdparty/MediaServo/scripts/e2e-on-demand-env.sh with -- cargo test -p mediaservo-host --test translate --test streamer_e2e --test gateway_e2e --test e2e_sfu -- --test-threads=1" ;;
        regression:ts_client_test) echo "./msrtc.sh pixi pnpm --dir www --filter @mediaservo/client test" ;;
        regression:ts_client_typecheck) echo "./msrtc.sh pixi pnpm --dir www --filter @mediaservo/client lint" ;;
        regression:e2e_compat_v5) echo "bash 3rdparty/MediaServo/scripts/e2e-compat.sh" ;;
        *) return 1 ;;
    esac
}

# Non-vacuous marker required for command_ok suites (SKIP-only / zero-test output is not a pass).
command_ok_marker() {
    case "$1" in
        tool:on_demand_env_selftest|tool:test_manifest_selftest) echo "self-test PASS" ;;
        tool:on_demand_docs_check) echo "DOCS-CHECK PASS" ;;
        regression:common_sig_vectors|regression:server_full|regression:field_push_full|regression:host_streamer_gateway) echo "test .* \.\.\. ok" ;;
        regression:ts_client_test) echo "passed" ;;
        regression:ts_client_typecheck) echo "" ;;
        regression:e2e_compat_v5) echo "P1-dialect-quads.*PASS" ;;
        *) echo "" ;;
    esac
}

suite_cwd() {
    case "$1" in
        host:translate|common:on_demand_protocol|server:on_demand_config|server:demand_lib|server:on_demand|field:on_demand_gate|field:on_demand_probe|field:on_demand_e2e|field:push_e2e|host:on_demand_streamer_e2e|host:on_demand_live|regression:common_sig_vectors|regression:server_full)
            echo "$SUBMODULE_ROOT" ;;
        *) echo "$WORKSPACE_ROOT" ;;
    esac
}

# ---- verification primitives (also exercised by --self-test) -------------------------------

# verify_cargo_output <suite> <expected_total_or_empty> <required_names_file> <output_file> <exit_code>
verify_cargo_output() {
    local suite="$1" expected_total="$2" names_file="$3" out_file="$4" rc="$5"
    if [[ "$rc" -ne 0 ]]; then
        printf 'FAIL %s: command exited %s\n' "$suite" "$rc"
        return 1
    fi
    local name
    local failed=0
    while IFS= read -r name; do
        [[ -n "$name" ]] || continue
        if ! grep -Fxq "test $name ... ok" "$out_file"; then
            printf 'FAIL %s: required test missing or not ok: %s\n' "$suite" "$name"
            failed=1
        fi
    done < "$names_file"
    if [[ -n "$expected_total" ]]; then
        local passed
        passed="$(grep -cE '^test .* \.\.\. ok$' "$out_file" || true)"
        if [[ "$passed" -ne "$expected_total" ]]; then
            printf 'FAIL %s: passed total=%s expected=%s\n' "$suite" "$passed" "$expected_total"
            failed=1
        fi
    fi
    if [[ "$failed" -ne 0 ]]; then
        return 1
    fi
    printf 'PASS %s\n' "$suite"
    return 0
}

# verify_command_ok <suite> <marker_regex> <output_file> <exit_code>
verify_command_ok() {
    local suite="$1" marker="$2" out_file="$3" rc="$4"
    if [[ "$rc" -ne 0 ]]; then
        printf 'FAIL %s: command_ok exited %s\n' "$suite" "$rc"
        return 1
    fi
    if [[ -n "$marker" ]]; then
        if ! grep -Eq -- "$marker" "$out_file"; then
            printf 'FAIL %s: required result marker missing (%s)\n' "$suite" "$marker"
            return 1
        fi
        if ! grep -Eq '[^[:space:]]' "$out_file"; then
            printf 'FAIL %s: command produced empty output\n' "$suite"
            return 1
        fi
    fi
    printf 'PASS %s\n' "$suite"
    return 0
}

# ---- self-test ------------------------------------------------------------------------------
self_test() {
    local failed=0
    local tmp
    tmp="$(mktemp -d "${TMPDIR:-/tmp}/check-manifest-selftest.XXXXXX")"
    # shellcheck disable=SC2064
    trap "rm -rf '$tmp'" RETURN

    local expect_fail
    check_case() {
        local label="$1" expect="$2" actual="$3"
        if [[ "$expect" == pass && "$actual" -eq 0 ]] || [[ "$expect" == fail && "$actual" -ne 0 ]]; then
            printf 'PASS %s\n' "$label"
        else
            printf 'FAIL %s (expected %s)\n' "$label" "$expect"
            failed=1
        fi
    }
    run_cargo_case() {
        local out_file="$1" expected_total="$2" rc="$3" names="$4"
        printf '%s\n' "$names" > "$tmp/names"
        verify_cargo_output "test:case" "$expected_total" "$tmp/names" "$out_file" "$rc" >/dev/null 2>&1
        return $?
    }

    printf 'test alpha ... ok\ntest beta ... ok\n\ntest result: ok. 2 passed; 0 failed; 0 ignored\n' > "$tmp/ok.out"
    run_cargo_case "$tmp/ok.out" 2 0 $'alpha\nbeta'; check_case "required-names-and-total-pass" pass $?

    printf 'test alpha ... ok\n' > "$tmp/missing.out"
    run_cargo_case "$tmp/missing.out" 2 0 $'alpha\nbeta'; check_case "missing-test-fails" fail $?

    printf 'test alpha_renamed ... ok\ntest beta ... ok\n' > "$tmp/renamed.out"
    run_cargo_case "$tmp/renamed.out" 2 0 $'alpha\nbeta'; check_case "renamed-test-fails" fail $?

    printf 'test alpha ... ok\n' > "$tmp/fewer.out"
    run_cargo_case "$tmp/fewer.out" 2 0 $'alpha'; check_case "fewer-than-expected-total-fails" fail $?

    printf 'test alpha ... ok\ntest beta ... ok\ntest extra ... ok\n' > "$tmp/extra.out"
    run_cargo_case "$tmp/extra.out" 2 0 $'alpha\nbeta'; check_case "extra-on-new-target-fails" fail $?

    # Existing targets carry NO expected_total: an extra ordinary test must not fail the suite.
    run_cargo_case "$tmp/extra.out" "" 0 $'alpha\nbeta'; check_case "existing-target-extra-test-allowed" pass $?

    printf 'test alpha ... ok\ntest beta ... FAILED\n' > "$tmp/fail.out"
    run_cargo_case "$tmp/fail.out" 2 0 $'alpha\nbeta'; check_case "failed-test-fails" fail $?
    run_cargo_case "$tmp/ok.out" 2 101 $'alpha\nbeta'; check_case "nonzero-exit-fails" fail $?

    printf 'self-test PASS\n' > "$tmp/cmd_ok.out"
    verify_command_ok "tool:case" "self-test PASS" "$tmp/cmd_ok.out" 0 >/dev/null 2>&1
    check_case "command-ok-marker-pass" pass $?
    verify_command_ok "tool:case" "self-test PASS" "$tmp/cmd_ok.out" 3 >/dev/null 2>&1
    check_case "command-ok-nonzero-fails" fail $?
    printf 'SKIP (missing)\n' > "$tmp/skip.out"
    verify_command_ok "tool:case" "self-test PASS" "$tmp/skip.out" 0 >/dev/null 2>&1
    check_case "command-ok-skip-only-fails" fail $?

    # Manifest structural guard: expected_total must equal listed test rows when present.
    cat > "$tmp/manifest.tsv" <<'TSV'
s:new	expected_total	*	2
s:new	test	alpha	1
s:new	test	beta	1
s:existing	test	gamma	1
TSV
    # Direct structural check (same rule as main path):
    local bad_total
    bad_total="$(awk -F'\t' '$2=="expected_total"{want[$1]=$4; seen[$1]=1}
        $2=="test"{cnt[$1]++}
        END{bad=0; for(s in want){ if ((cnt[s]+0) != want[s]) bad=1 } print bad}' "$tmp/manifest.tsv")"
    check_case "manifest-expected-total-matches-test-rows" pass "$((bad_total == 0 ? 0 : 1))"

    cat > "$tmp/manifest_bad.tsv" <<'TSV'
s:new	expected_total	*	3
s:new	test	alpha	1
TSV
    bad_total="$(awk -F'\t' '$2=="expected_total"{want[$1]=$4}
        $2=="test"{cnt[$1]++}
        END{bad=0; for(s in want){ if ((cnt[s]+0) != want[s]) bad=1 } print bad}' "$tmp/manifest_bad.tsv")"
    check_case "manifest-total-mismatch-fails" fail "$((bad_total == 0 ? 0 : 1))"

    if (( failed != 0 )); then
        say "self-test FAILED"
        return 1
    fi
    say "self-test PASS"
    return 0
}

# ---- manifest load + execution --------------------------------------------------------------

if [[ "${1:-}" == "--self-test" ]]; then
    self_test
    exit $?
fi

[[ -f "$MANIFEST" ]] || { say "manifest not found: $MANIFEST"; exit 2; }

declare -A EXPECTED_TOTAL=()
declare -A SUITE_TESTS=()
declare -A SUITE_KIND=()
declare -a ORDER=()

while IFS=$'\t' read -r suite kind name expected; do
    [[ -z "${suite:-}" || "$suite" == \#* ]] && continue
    if [[ -z "${SUITE_KIND[$suite]:-}" ]]; then
        SUITE_KIND[$suite]="$kind"
        ORDER+=("$suite")
    fi
    case "$kind" in
        expected_total)
            EXPECTED_TOTAL[$suite]="$expected"
            SUITE_KIND[$suite]="cargo"
            ;;
        test)
            SUITE_TESTS[$suite]+="${name}"$'\n'
            [[ "${SUITE_KIND[$suite]}" == "cargo" || "${SUITE_KIND[$suite]}" == "test" ]] || SUITE_KIND[$suite]="cargo"
            ;;
        command_ok)
            SUITE_KIND[$suite]="command_ok"
            ;;
        *)
            say "unknown manifest kind '$kind' for suite $suite"
            exit 2
            ;;
    esac
done < "$MANIFEST"

# Structural validation: expected_total (when present) must equal number of test rows for that suite.
for suite in "${ORDER[@]}"; do
    if [[ -n "${EXPECTED_TOTAL[$suite]:-}" ]]; then
        n="$(printf '%s' "${SUITE_TESTS[$suite]:-}" | grep -c . || true)"
        if [[ "$n" -ne "${EXPECTED_TOTAL[$suite]}" ]]; then
            say "manifest invariant violation: $suite expected_total=${EXPECTED_TOTAL[$suite]} but has $n test rows"
            exit 2
        fi
    fi
done

snapshot_manifest_structure() {
    awk -F'\t' '$2=="expected_total"{want[$1]=$4}
        $2=="test"{cnt[$1]++}
        END{bad=0; for(s in want){ if ((cnt[s]+0) != want[s]) bad=1 } print bad}' "$MANIFEST"
}

if [[ $# -gt 0 ]]; then
    suites=("$@")
else
    suites=("${ORDER[@]}")
fi

overall=0
for suite in "${suites[@]}"; do
    [[ -n "${SUITE_KIND[$suite]:-}" ]] || { say "unknown suite: $suite"; exit 2; }
    cmd="$(suite_command "$suite")" || { say "no frozen command mapping for suite: $suite"; exit 2; }
    cwd="$(suite_cwd "$suite")"
    out_file="$(mktemp "${TMPDIR:-/tmp}/check-manifest-out.XXXXXX")"
    rc=0
    if [[ "$cmd" == cargo\ * ]]; then
        pb="$(pixi_bin)" || { say "pixi not found (required to run cargo suites)"; exit 2; }
        read -r -a cmd_argv <<< "$cmd"
        (
            cd "$SUBMODULE_ROOT" || exit 2
            "$pb" run --manifest-path "$SUBMODULE_ROOT/pixi.toml" "${cmd_argv[@]}"
        ) >"$out_file" 2>&1 || rc=$?
    else
        (
            cd "$cwd" || exit 2
            bash -c "$cmd"
        ) >"$out_file" 2>&1 || rc=$?
    fi
    if [[ "${SUITE_KIND[$suite]}" == "command_ok" ]]; then
        marker="$(command_ok_marker "$suite")"
        verify_command_ok "$suite" "$marker" "$out_file" "$rc" || overall=1
    else
        names_file="$(mktemp "${TMPDIR:-/tmp}/check-manifest-names.XXXXXX")"
        printf '%s' "${SUITE_TESTS[$suite]:-}" > "$names_file"
        verify_cargo_output "$suite" "${EXPECTED_TOTAL[$suite]:-}" "$names_file" "$out_file" "$rc" || overall=1
        rm -f "$names_file"
    fi
    if [[ "$overall" -ne 0 ]]; then
        say "--- output for $suite ($cmd) ---"
        tail -60 "$out_file" >&2 || true
    fi
    if [[ -n "${CHECK_MANIFEST_DETAIL_LOG:-}" && -f "$out_file" ]]; then
        {
            printf '\n--- detail: %s (%s) ---\n' "$suite" "$cmd"
            cat "$out_file"
        } >> "$CHECK_MANIFEST_DETAIL_LOG" 2>/dev/null || true
    fi
    rm -f "$out_file"
done

# Self-check the manifest used in this run (guards accidental row/count drift).
if [[ "$(snapshot_manifest_structure)" != "0" ]]; then
    say "manifest invariant violation: expected_total rows do not match test rows"
    exit 2
fi

exit "$overall"
