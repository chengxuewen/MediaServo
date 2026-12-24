# Sanitize prebuilt FrameBus tool RUNPATHs at install time.
#
# The tools are built in-tree (where target/debug or target/release and the
# pixi lib dir are needed) and then copied into packages with install(PROGRAMS),
# which does not rewrite RPATH. Those absolute build paths precede
# $ORIGIN/../lib and can load a stale libmediaservo_link.so on any machine that
# has a checkout at the same path (PIT-347: missing list_topics_info symbol).
if(NOT UNIX OR APPLE)
    return()
endif()

find_program(_ms_readelf NAMES readelf)
if(NOT _ms_readelf)
    message(FATAL_ERROR "install-fix-framebus-rpath: readelf not found — cannot sanitize package RPATH")
endif()

file(GLOB _ms_fb_bins LIST_DIRECTORIES FALSE
    "${CMAKE_INSTALL_PREFIX}/bin/*framebus-stats"
    "${CMAKE_INSTALL_PREFIX}/bin/*framebus-top"
    "${CMAKE_INSTALL_PREFIX}/bin/*framebus-viewer")
foreach(_f IN LISTS _ms_fb_bins)
    if(IS_SYMLINK "${_f}" OR NOT EXISTS "${_f}")
        continue()
    endif()
    execute_process(COMMAND "${_ms_readelf}" -d "${_f}"
                    OUTPUT_VARIABLE _dents ERROR_QUIET)
    string(REGEX MATCH "(RPATH|RUNPATH)[^\n]*\\[([^]]*)\\]" _hit "${_dents}")
    set(_old "${CMAKE_MATCH_2}")
    if(_old STREQUAL "$ORIGIN/../lib")
        continue()
    endif()
    if(NOT _old)
        message(FATAL_ERROR
            "install-fix-framebus-rpath: ${_f} has no RPATH/RUNPATH to replace with $ORIGIN/../lib")
    endif()
    file(RPATH_CHANGE FILE "${_f}" OLD_RPATH "${_old}" NEW_RPATH "$ORIGIN/../lib")
    message(STATUS "  rpath pinned: ${_f} -> $ORIGIN/../lib")
endforeach()
