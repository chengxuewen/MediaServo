#!/usr/bin/env bash
# scripts/sdk/legs.sh — single source of truth for SDK leg values.
# Sourced by mediaservo.sh (never executed directly). English-only (submodule gate).
# R18: `--only` dispatch, help text, and validation all read these arrays, so the
# legal-value list can never drift between the three.
# shellcheck shell=bash

# build/deploy legs accepted by `--only` (native-all is an alias of the native leg)
SDK_BUILD_LEGS="native python node web native-all"

# package legs accepted by `--only` — the SAME vocabulary as build/deploy (B ruling
# 2026-12-05: one leg vocabulary across build/deploy/package). c/cxx are one-cycle
# deprecated aliases of native: they always shipped the identical native tarball.
SDK_PACKAGE_LEGS="native python node web"
SDK_PACKAGE_LEG_ALIASES="c cxx"

# package leg -> build leg (deprecated c/cxx aliases ship from the native leg;
# R18: `build --only c` is an error — c/cxx are not build legs)
sdk_leg_for_lang() {
    case "${1:-}" in
        c|cxx) printf '%s\n' native ;;
        *)     printf '%s\n' "${1:-}" ;;
    esac
}

# predicate: is $1 a valid build/deploy leg?
sdk_is_build_leg() {
    case " $SDK_BUILD_LEGS " in
        *" ${1:-} "*) return 0 ;;
        *)            return 1 ;;
    esac
}

# predicate: is $1 a valid package leg (canonical or deprecated alias)?
sdk_is_package_lang() {
    case " $SDK_PACKAGE_LEGS $SDK_PACKAGE_LEG_ALIASES " in
        *" ${1:-} "*) return 0 ;;
        *)            return 1 ;;
    esac
}
