// video_plane.hpp — what counts as "video" for the FrameBus debug tools
// (rulings 34/36 + wire evolution): the source plane is canonical `video/raw/<source-id>`
// carrying MSF1 v1 only, and a frame is video only when its payload is pixels.
// Topic names are a convenience filter; the format marker is the invariant.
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

// Source plane: canonical raw frames live under `video/raw/<id>` (MSF1 v1 only; no version alias).
// Processed frames (`video/proc/…`) and analysis (`vision/…`) are NOT the source plane.
inline bool is_source_topic(const std::string& topic) {
    if (topic.rfind("video/raw/v1/", 0) == 0) return false;
    return topic.rfind("video/raw/", 0) == 0;
}

} // namespace framebus_tools