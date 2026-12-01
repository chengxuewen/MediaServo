# framebus_stats (T0) — CLI stats tool shipped in the host and SDK packages.
# Compiled from the example source itself (one source of truth, no copied logic).
add_executable(mediaservo-framebus-stats ../framebus_stats.cpp)
set_target_properties(mediaservo-framebus-stats PROPERTIES
    FOLDER "${MEDIASERVO_IDE_ROOT}examples/sdk/cxx"
    BUILD_RPATH "$ORIGIN/../lib")
target_include_directories(mediaservo-framebus-stats PRIVATE
    "${REPO_ROOT}/examples/sdk/common")   # frame_v1.h (shared with the console examples)
target_link_libraries(mediaservo-framebus-stats PRIVATE
    mediaservo::link
    mediaservo-examples-toolchain-patch)