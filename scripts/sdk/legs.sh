#!/usr/bin/env bash
# scripts/sdk/legs.sh — single source of truth for SDK leg/language values.
# Sourced by mediaservo.sh (never executed directly). English-only (submodule gate).
# R18: `--only` dispatch, help text, and validation all read these arrays, so the
# legal-value list can never drift between the three.
# shellcheck shell=bash

# build/deploy legs accepted by `--only` (native-all = the three real legs at once)
SDK_BUILD_LEGS="native python node web native-all"

# package languages accepted by `--only` (c/cxx are package-only; not build legs)
SDK_PACKAGE_LANGS="c cxx python node web"

# package language -> build leg (c/cxx ship from the native leg; R18: `build --only c` is an error)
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

# predicate: is $1 a valid package language?
sdk_is_package_lang() {
    case " $SDK_PACKAGE_LANGS " in
        *" ${1:-} "*) return 0 ;;
        *)            return 1 ;;
    esac
}