# MediaServo workspace version parser (C43 single source).
#
# Reads `[workspace.package] version` from Cargo.toml and accepts only the
# release/RC SemVer forms: X.Y.Z or X.Y.Z-rc.N (lowercase rc, dot-separated
# numeric N, no leading zero in any numeric segment).
#
#   mediaservo_read_workspace_version(<cargo_toml> <full_var> <core_var>)
#   mediaservo_semver_core(<version> <out_var>)
include_guard(GLOBAL)

function(mediaservo_semver_core version out_var)
    if(NOT "${version}" MATCHES "^(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)(-rc\\.[1-9][0-9]*)?$")
        message(FATAL_ERROR
            "Invalid MediaServo version '${version}' (expected X.Y.Z or X.Y.Z-rc.N)")
    endif()
    string(REGEX REPLACE "-rc\\.[1-9][0-9]*$" "" _core "${version}")
    set(${out_var} "${_core}" PARENT_SCOPE)
endfunction()

function(mediaservo_read_workspace_version cargo_toml full_var core_var)
    if(NOT EXISTS "${cargo_toml}")
        message(FATAL_ERROR "MediaServo workspace manifest not found: ${cargo_toml}")
    endif()
    file(STRINGS "${cargo_toml}" _lines)
    set(_in_ws FALSE)
    set(_version "")
    foreach(_line IN LISTS _lines)
        if("${_line}" MATCHES "^[ \t]*\\[([^]]+)\\]")
            if(CMAKE_MATCH_1 STREQUAL "workspace.package")
                set(_in_ws TRUE)
            else()
                set(_in_ws FALSE)
            endif()
            continue()
        endif()
        if(_in_ws AND "${_line}" MATCHES "^[ \t]*version[ \t]*=[ \t]*\"([^\"]+)\"")
            set(_version "${CMAKE_MATCH_1}")
            break()
        endif()
    endforeach()
    if(_version STREQUAL "")
        message(FATAL_ERROR
            "Failed to read the Cargo.toml workspace version (single-source contract broken)")
    endif()
    mediaservo_semver_core("${_version}" _core)
    set(${full_var} "${_version}" PARENT_SCOPE)
    set(${core_var} "${_core}" PARENT_SCOPE)
endfunction()
