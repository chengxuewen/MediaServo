# framebus_top (T1) — ANSI dashboard over the FrameBus C ABI. No SDL, no curses:
# it must run on a headless box and in CI (non-TTY degrades to stats lines).
add_executable(mediaservo-framebus-top framebus_top.cpp)
set_target_properties(mediaservo-framebus-top PROPERTIES
    FOLDER "${MEDIASERVO_IDE_ROOT}examples/sdk/cxx/framebus_top"
    # Shipped copy: out/bindings/bin/../lib and <host>/bin/../lib = the package lib dir.
    BUILD_RPATH "$ORIGIN/../lib")
target_include_directories(mediaservo-framebus-top PRIVATE
    "${REPO_ROOT}/examples/sdk/common")   # frame_v1.h (shared with the console examples)
target_link_libraries(mediaservo-framebus-top PRIVATE
    mediaservo::link
    mediaservo-examples-toolchain-patch)