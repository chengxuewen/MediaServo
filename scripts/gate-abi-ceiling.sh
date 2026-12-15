#!/usr/bin/env bash
# gate-abi-ceiling.sh — no shipped artifact may demand a glibc/libstdc++ version
# newer than Ubuntu 20.04 provides.
#
# Why this gate exists (2026-12-14): the 0.1.5 host package died on 20.04 with
# "`GLIBCXX_3.4.29' not found". Root cause was a build-environment slip (the
# package build unset CC/CXX and conda's gcc 14.4 got picked up), and the
# failure was invisible on the build machine because the package also shipped
# its own libstdc++.so.6 and RUNPATH found it. Symbol-version ceilings are the
# only check that catches this before a user does.
#
# Ceilings are MEASURED on Ubuntu 20.04.6 (aarch64), not guessed. x86_64 was
# checked on one 20.04 host and the three numbers came out identical — that is a
# single-point cross-check, not a second measurement campaign:
#   glibc 2.31 package version provides symbol versions up to GLIBC_2.30
#   (there is no GLIBC_2.31 symbol — asserting <= 2.31 would never fire, which
#   is exactly the kind of permanently-green check this repo keeps re-learning
#   to avoid); libstdc++ from gcc 10.5 tops out at GLIBCXX_3.4.28, CXXABI_1.3.12.
#
# Usage:
#   bash scripts/gate-abi-ceiling.sh [<root-dir>...]       # default out/packages
#   bash scripts/gate-abi-ceiling.sh --self-test       # prove the gate can fail
#
# Exit: 0 all within ceiling (or --self-test passed), 1 any violation.
# There is deliberately no "warn only" switch: every mount point (_ms_package
# hard block, all-gates self-test) relies on "violation == non-zero", and a
# strictness flag that a caller can forget to pass is how a gate goes hollow.
# -e is safe here: every fallible command is either in an `if !` / `||` shape
# or intentionally last in a $(...) assignment.
set -euo pipefail
cd "$(dirname "$0")/.."

# Fail CLOSED when the inspector itself is missing: every check below treats
# "no version string found" as "no demand", so an unresolvable objdump would
# pass every artifact — including the exact 0.1.5 failure this gate exists for.
for tool in objdump sort find; do
    command -v "$tool" >/dev/null 2>&1 || {
        echo "FAIL: abi-ceiling needs '$tool' on PATH — refusing to scan without it (a blind scan reports OK on broken artifacts)"
        exit 1
    }
done

MAX_GLIBCXX="3.4.28"
MAX_CXXABI="1.3.12"
MAX_GLIBC="2.30"

# version compare: ver_le <a> <b> -> true when a <= b (both dotted numerics)
ver_le() {
    [ "$1" = "$2" ] && return 0
    [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | head -1)" = "$1" ]
}
# max_ver <newline-separated versions> -> the largest, "-" when none. Explicit
# ver_le fold instead of `sort -V | tail -1` so the ordering rule is the same
# one the ceilings are checked with.
max_ver() {  # <newline-separated versions> as $1 (NOT stdin: a $(...) caller's
             # stdin is the caller's own, and reading it silently consumes the
             # calling script — measured)
    local v best=""
    while IFS= read -r v; do
        [ -n "$v" ] || continue
        [ -z "$best" ] || ver_le "$best" "$v" || continue
        best=$v
    done <<<"$1"
    echo "${best:--}"
}

# max symbol version an ELF demands for a given prefix ("GLIBCXX_", "CXXABI_",
# "GLIBC_"). GLIBC_ excludes the GLIBCXX_/GLIBC_PRIVATE noise by matching a
# numeric second component.
# objdump runs ONCE per file here (not three times) and its stderr is kept:
# "no dynamic symtab" is the expected text for a static ELF, anything else
# (truncated file, unsupported arch) is an inspection failure and must not
# read as "no version demand".
elf_versions() {  # <file>  -> prints "<glibcxx> <cxxabi> <glibc>" space-separated, "-" for none
    local dump
    if ! dump=$(objdump -T "$1" 2>&1); then
        case "$dump" in
            *"no dynamic symtab"*|*"Not an ELF file"*|*"has no dynamic symbol table"*|*"no symbols"*) ;;
            *) echo "INSPECT-FAIL: $dump" >&2; return 1 ;;
        esac
    fi
    local gxx cxa glibc
    gxx=$(max_ver "$(grep -oE 'GLIBCXX_[0-9.]+' <<<"$dump" | sed 's/^GLIBCXX_//')")
    cxa=$(max_ver "$(grep -oE 'CXXABI_[0-9.]+'  <<<"$dump" | sed 's/^CXXABI_//')")
    glibc=$(max_ver "$(grep -oE 'GLIBC_[0-9]+\.[0-9]+(\.[0-9]+)?' <<<"$dump" | sed 's/^GLIBC_//')")
    echo "${gxx:--} ${cxa:--} ${glibc:--}"
}

is_elf() { head -c4 "$1" 2>/dev/null | od -An -tx1 | tr -d ' \n' | grep -q '^7f454c46$'; }

# ── scan one file; echoes violations, returns 1 when any ────────────────────
scan_file() {  # <path> <label-for-messages>
    local f=$1 label=$2 vers gxx cxa glibc fail=0
    if ! vers=$(elf_versions "$f"); then
        echo "FAIL: $label could not be inspected (objdump error) — treating as a violation"
        return 1
    fi
    read -r gxx cxa glibc <<<"$vers"
    [ "$gxx" = "-" ]   || ver_le "$gxx"   "$MAX_GLIBCXX" || { echo "FAIL: $label needs GLIBCXX_$gxx > $MAX_GLIBCXX (unloadable on Ubuntu 20.04)"; fail=1; }
    [ "$cxa" = "-" ]   || ver_le "$cxa"   "$MAX_CXXABI"  || { echo "FAIL: $label needs CXXABI_$cxa > $MAX_CXXABI (unloadable on Ubuntu 20.04)"; fail=1; }
    [ "$glibc" = "-" ] || ver_le "$glibc" "$MAX_GLIBC"   || { echo "FAIL: $label needs GLIBC_$glibc > $MAX_GLIBC (unloadable on Ubuntu 20.04)"; fail=1; }
    return $fail
}

# ── --self-test: build a known-bad and a known-good ELF and assert both ─────
# Fixtures are generated at run time, not committed: a checked-in .so is a
# 9 KB opaque blob nobody can review, and a gitignore change or a fresh clone
# would silently turn this self-test into a no-op.
#
# Both halves call scan_file (the real detector), so the self-test proves the
# shipped code path — not a copy of it.

# Pass when the detector ACCEPTS the untouched probe.
selftest_good() {  # <probe>
    if scan_file "$1" "selftest/within-ceiling"; then
        echo "  PASS: within-ceiling sample accepted"; return 0
    fi
    echo "  FAIL: within-ceiling sample was REJECTED (gate is over-strict)"
    # Expected on a host whose g++ is >= 11: the probe itself then demands
    # GLIBCXX_3.4.29+, which is exactly what this gate refuses to ship.
    echo "        (if the local g++ is >= 11 this is the gate working, not a bug — run the self-test on a gcc 10 box)"
    return 1
}

# Pass when the detector REJECTS the probe after its GLIBCXX tag is bumped to
# 3.4.29 (same byte length, so the ELF stays valid).
selftest_bad() {  # <probe> <dir>
    local bad=$2/probe-bad
    grep -qa 'GLIBCXX_3\.4\.2[0-9]' "$1" || {
        echo "  FAIL: probe has no GLIBCXX_3.4.2x tag to rewrite — self-test cannot prove detection"; return 1; }
    sed 's/GLIBCXX_3\.4\.2[0-9]/GLIBCXX_3.4.29/' "$1" > "$bad"
    cmp -s "$1" "$bad" && {
        echo "  FAIL: could not synthesise the bad sample (byte rewrite was a no-op)"; return 1; }
    if scan_file "$bad" "selftest/needs-3.4.29" >/dev/null; then
        echo "  FAIL: needs-3.4.29 sample was ACCEPTED (gate cannot detect the 0.1.5 failure)"; return 1
    fi
    echo "  PASS: needs-3.4.29 sample rejected"
}

self_test() {
    local tmp rc=0
    tmp=$(mktemp -d "${TMPDIR:-/tmp}/abi-ceiling-selftest-XXXXXX") || {
        echo "FAIL: cannot create temp dir"; return 1; }
    # shellcheck disable=SC2064
    trap "rm -rf '$tmp'" RETURN

    printf '#include <stdexcept>\nvoid poke(){throw std::runtime_error("x");}\nint main(){poke();return 0;}\n' > "$tmp/probe.cpp"
    if ! g++ -o "$tmp/probe" "$tmp/probe.cpp" 2>"$tmp/cc.err"; then
        echo "FAIL: self-test needs a C++ compiler (g++): $(head -1 "$tmp/cc.err")"
        return 1
    fi
    selftest_good "$tmp/probe" || rc=1
    selftest_bad  "$tmp/probe" "$tmp" || rc=1
    [ $rc -eq 0 ] && echo "OK: abi-ceiling self-test — gate detects 3.4.29 and accepts the ceiling" \
                  || echo "FAIL: abi-ceiling self-test"
    return $rc
}

if [ "${1:-}" = "--self-test" ]; then
    self_test
    exit $?
fi

# One or more roots; default out/packages. Missing roots are reported (never
# silently skipped) and only matter when ALL of them are missing or ELF-free.
ROOTS=("$@"); [ ${#ROOTS[@]} -gt 0 ] || ROOTS=("out/packages")
missing=()
for r in "${ROOTS[@]}"; do [ -d "$r" ] || missing+=("$r"); done
if [ ${#missing[@]} -gt 0 ]; then
    echo "abi-ceiling: root(s) not found: ${missing[*]}"
    if [ ${#missing[@]} -eq ${#ROOTS[@]} ]; then
        echo "abi-ceiling: scanner did NOT run (nothing to check) — build a package first"
        exit 0
    fi
fi

# Every regular file under the roots is inspected by its magic bytes (is_elf
# below), never by name or directory: a gate that guesses "bin/ and *.so" goes
# silently hollow the day the package layout grows a new corner.
FILES=()
for r in "${ROOTS[@]}"; do
    [ -d "$r" ] || continue
    while IFS= read -r f; do FILES+=("$f"); done < <(find "$r" -type f 2>/dev/null)
done
ELVES=()
for f in "${FILES[@]:-}"; do [ -n "$f" ] && is_elf "$f" && ELVES+=("$f"); done

echo "abi-ceiling: scanning ${#ELVES[@]} ELF(s) under ${ROOTS[*]}"
echo "abi-ceiling: ceilings GLIBCXX_<=$MAX_GLIBCXX CXXABI_<=$MAX_CXXABI GLIBC_<=$MAX_GLIBC (Ubuntu 20.04; aarch64 measured, x86_64 single-point checked)"

FAIL=0
for f in "${ELVES[@]}"; do
    label=$f
    for r in "${ROOTS[@]}"; do label=${f#"$r"/}; done
    scan_file "$f" "$label" || FAIL=1
done

if [ "$FAIL" -eq 0 ]; then
    echo "OK: abi-ceiling — every artifact is loadable on Ubuntu 20.04"
fi
exit $FAIL
