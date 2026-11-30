# framebus_viewer — FrameBus debugging tool. Mounted explicitly from examples/cxx (not the G4 glob):
# the source ships as reference material, the artifact ships as a prebuilt bin in the SDK package.
add_executable(mediaservo-framebus-viewer
    src/main.cpp
    src/topic_list.cpp
    src/video_tile.cpp
    src/stats.cpp)
set_target_properties(mediaservo-framebus-viewer PROPERTIES
    FOLDER "${MEDIASERVO_IDE_ROOT}examples/sdk/cxx/framebus_viewer"
    # Shipped copy: out/bindings/bin/../lib = the package lib dir. The build tree keeps its
    # target/debug rpath from mediaservo::link, so the same binary works in both layouts.
    BUILD_RPATH "$ORIGIN/../lib")
# D5 release marker: a real-window build needs the desktop SDL profile (X11/Wayland);
# the headless profile only has the dummy driver and must not ship as the GUI tool.
if(TARGET MediaServoGui::X11)
    target_compile_definitions(mediaservo-framebus-viewer PRIVATE MSRTC_VIEWER_DESKTOP=1)
endif()
target_include_directories(mediaservo-framebus-viewer PRIVATE
    src
    "${REPO_ROOT}/examples/sdk/common")   # frame_v1.h (shared with the console examples)
target_link_libraries(mediaservo-framebus-viewer PRIVATE
    mediaservo-example-imgui_shell
    mediaservo::link
    mediaservo-examples-toolchain-patch)