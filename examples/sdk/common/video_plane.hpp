// video_plane.hpp — what counts as "video" for the FrameBus debug tools
// (rulings 34/36, 2026-12-01): the source plane is `video/raw/<source-id>` (and its
// v1 twin `video/raw/v1/<source-id>`), and a frame is video only when its payload is
// pixels. Topic names are a convenience filter; the format marker is the invariant.
//
// Header-only, C++11 (same reason as link_discovery.hpp: framebus_stats.cpp is
// documented as C++11-compilable).
#pragma once

#include <cstdint>
#include <string>

namespace framebus_tools {

// mediaservo_frame_meta_t.format — 0 unknown, 1 I420, 2 NV12, 3 RGBA, 4 JSON payload
// (bindings/c/mediaservo-link-c/include/mediaservo/common.h; FrameMeta::FORMAT_JSON).
// C++11: namespace-scope constexpr (not `inline constexpr`, which is C++17).
constexpr std::uint8_t kFormatJson = 4;

inline bool is_video_format(std::uint8_t format) { return format != kFormatJson; }

// Source plane: raw frames live under `video/raw/<id>` (v0) and `video/raw/v1/<id>` (v1
// dialect). Processed frames (`video/proc/…`) and analysis (`vision/…`) are NOT the source plane.
inline bool is_source_topic(const std::string& topic) {
    return topic.rfind("video/raw/", 0) == 0;
}

} // namespace framebus_tools