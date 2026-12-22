#!/usr/bin/env bash
# version-lib.sh — MediaServo SemVer helpers shared by mediaservo.sh and tests.
#
# Accepted version forms (C43 single source):
#   X.Y.Z            formal release
#   X.Y.Z-rc.N       release candidate (lowercase rc, dot-separated N >= 1)
# Numeric segments have no leading zeros; other channels/fourth segments are invalid.
#
# Source this file: . "$ROOT/scripts/version-lib.sh"
if [ -n "${_MEDIASERVO_VERSION_LIB_LOADED:-}" ]; then
    return 0
fi
_MEDIASERVO_VERSION_LIB_LOADED=1

ms_semver_valid() {  # <version>
    local v="${1:-}"
    [ -n "$v" ] || return 1
    [[ "$v" =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-rc\.[1-9][0-9]*)?$ ]]
}

ms_semver_is_rc() {  # <version>
    [[ "${1:-}" == *-rc.* ]]
}

ms_semver_core() {  # <version> -> X.Y.Z
    local v="${1:-}"
    ms_semver_valid "$v" || return 1
    printf '%s\n' "${v%%-*}"
}

_ms_semver_num() {  # <version> <major|minor|patch|rc>
    local v="$1" part="$2" core rc major minor patch
    core="${v%%-*}"
    rc=""
    if ms_semver_is_rc "$v"; then rc="${v##*-rc.}"; fi
    IFS=. read -r major minor patch <<< "$core"
    case "$part" in
        major) printf '%s\n' "$major" ;;
        minor) printf '%s\n' "$minor" ;;
        patch) printf '%s\n' "$patch" ;;
        rc) printf '%s\n' "${rc:-0}" ;;
        *) return 1 ;;
    esac
}

ms_semver_cmp() {  # <a> <b> -> -1 | 0 | 1 on stdout
    local a="${1:-}" b="${2:-}" i x y
    ms_semver_valid "$a" || return 1
    ms_semver_valid "$b" || return 1
    for i in major minor patch; do
        x="$(_ms_semver_num "$a" "$i")"
        y="$(_ms_semver_num "$b" "$i")"
        if [ "$x" -lt "$y" ]; then echo -1; return 0; fi
        if [ "$x" -gt "$y" ]; then echo 1; return 0; fi
    done
    if ms_semver_is_rc "$a" && ! ms_semver_is_rc "$b"; then echo -1; return 0; fi
    if ! ms_semver_is_rc "$a" && ms_semver_is_rc "$b"; then echo 1; return 0; fi
    if ! ms_semver_is_rc "$a" && ! ms_semver_is_rc "$b"; then echo 0; return 0; fi
    x="$(_ms_semver_num "$a" rc)"
    y="$(_ms_semver_num "$b" rc)"
    if [ "$x" -lt "$y" ]; then echo -1; elif [ "$x" -gt "$y" ]; then echo 1; else echo 0; fi
}

ms_semver_sort() {  # stdin: one version per line -> stdout ascending
    local line i j key
    local -a arr=()
    while IFS= read -r line; do
        [ -n "$line" ] || continue
        if ! ms_semver_valid "$line"; then
            echo "ms_semver_sort: invalid version '$line'" >&2
            return 1
        fi
        arr+=("$line")
    done
    local n=${#arr[@]}
    if [ "$n" -eq 0 ]; then return 0; fi
    i=1
    while [ "$i" -lt "$n" ]; do
        key="${arr[$i]}"
        j=$((i - 1))
        while [ "$j" -ge 0 ] && [ "$(ms_semver_cmp "${arr[$j]}" "$key")" = 1 ]; do
            arr[$((j + 1))]="${arr[$j]}"
            j=$((j - 1))
        done
        arr[$((j + 1))]="$key"
        i=$((i + 1))
    done
    printf '%s\n' "${arr[@]}"
}

ms_require_rc_version() {  # <version> <what> — packaging is candidate-only
    local v="${1:-}" what="${2:-package}"
    if ! ms_semver_valid "$v"; then
        echo "ERROR: $what: version '$v' is not a valid SemVer RC (expected X.Y.Z-rc.N; lowercase rc, dot-separated N >= 1, no leading zeros)" >&2
        return 1
    fi
    if ! ms_semver_is_rc "$v"; then
        echo "ERROR: $what requires a release-candidate version X.Y.Z-rc.N (got '$v'). Bump Cargo.toml [workspace.package] version to an unpublished core candidate (e.g. X.Y.Z-rc.1), sync the version pins + CHANGELOG.md, commit, then retry." >&2
        return 1
    fi
}

ms_candidate_core_allowed() {  # <version> <changelog> — RC core must not already be released
    local ver="${1:-}" changelog="${2:-}" core escaped
    core="$(ms_semver_core "$ver")" || return 1
    if ! ms_semver_is_rc "$ver"; then return 0; fi
    [ -f "$changelog" ] || return 0
    escaped="$(printf '%s' "$core" | sed 's/\./\\./g')"
    if grep -Eq "^## v${escaped}([[:space:]]|$)" "$changelog"; then
        return 1
    fi
    return 0
}

ms_require_tag() {  # <value> <what>: empty or image-name-hostile names fail loudly, not at docker
    [ -n "${1:-}" ] || { echo "ERROR: $2: value is empty — Cargo.toml [workspace.package] unreadable?" >&2; return 1; }
    case "$1" in
        [A-Za-z0-9]*) ;;
        *) echo "ERROR: $2: '$1' must start with a letter or digit (docker image-name rule)" >&2; return 1 ;;
    esac
    case "$1" in
        *[!A-Za-z0-9._-]*) echo "ERROR: $2: '$1' has characters outside [A-Za-z0-9._-] (breaks image names and sed)" >&2; return 1 ;;
    esac
}

ms_version_line_valid() {  # <logical line> — "<product> <semver>" version probe shape
    local line="${1:-}"
    [[ "$line" =~ ^[A-Za-z0-9][A-Za-z0-9_-]*\ (0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-rc\.[1-9][0-9]*)?$ ]]
}

ms_version_probe_stdout_ok() {  # stdin -> 0 if any line matches the version probe shape
    local line
    while IFS= read -r line; do
        if ms_version_line_valid "$line"; then return 0; fi
    done
    return 1
}

ms_superseded_mark() {  # <dist> <brand> <tag just packaged> — D303/Q4 newest-wins markers
    local dist="$1" brand="$2" newest="$3" d t max
    local -a tags=()
    if ! ms_semver_valid "$newest"; then
        echo "WARN: tag '$newest' is not semver — SUPERSEDED marks skipped (cannot order sets)" >&2
        return 0
    fi
    for d in "$dist/$brand"-server-image-*; do
        [ -d "$d" ] || continue
        t="${d##*/}"; t="${t#"$brand"-server-image-}"
        if ! ms_semver_valid "$t"; then
            echo "WARN: skipping non-semver set '$t'" >&2
            continue
        fi
        # A set is "complete" only when its SHA256SUMS exists too.
        [ -f "$d/$brand-server-$t.tar" ] && [ -f "$d/SHA256SUMS" ] \
            || { echo "WARN: skipping incomplete set '$t' (tar or SHA256SUMS missing)" >&2; continue; }
        tags+=("$t")
    done
    [ "${#tags[@]}" -gt 0 ] || return 0
    max="$(printf '%s\n' "${tags[@]}" | ms_semver_sort | tail -n1)"
    for t in "${tags[@]}"; do
        d="$dist/$brand-server-image-$t"
        if [ "$t" = "$max" ]; then rm -f "$d/SUPERSEDED"
        else printf 'superseded by %s (newest in this dist)\n' "$max" > "$d/SUPERSEDED"; fi
    done
}
