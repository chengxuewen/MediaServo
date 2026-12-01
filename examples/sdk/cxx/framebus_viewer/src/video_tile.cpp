#include "video_tile.hpp"

#include <algorithm>
#include <cstdio>
#include <utility>

#include <imgui.h>

#include "frame_v1.h"
#include "video_plane.hpp"

namespace framebus_viewer {

VideoTile::VideoTile(std::string topic) : topic_(std::move(topic)) {}

bool VideoTile::subscribe(mediaservo::link::Bus& bus, std::string* err) {
    auto stream = bus.subscribe(topic_);
    if (!stream.has_value()) {
        if (err) *err = stream.error().message;
        return false;
    }
    auto registered = stream.value().on_frame(
        [this](const mediaservo::link::FrameView& frame) { on_frame(frame); });
    if (!registered.has_value()) {
        if (err) *err = registered.error().message;
        return false;
    }
    stream_ = std::move(stream.value());
    return true;
}

void VideoTile::on_frame(const mediaservo::link::FrameView& frame) {
    const mediaservo_frame_meta_t& meta = frame.meta;
    if (!framebus_tools::is_video_format(meta.format)) {
        set_note("non-video payload (JSON) — skipped");   // ruling 36
        return;
    }
    stats_.on_frame(meta, frame.len);

    if (meta.version == 1) {
        msf1_ext_t ext;
        const char* parse_err = nullptr;
        if (msf1_parse(frame.data, frame.len, &ext, &parse_err) != 0) {
            stats_.on_bad_frame();
            set_note(std::string("bad v1 frame: ") + (parse_err ? parse_err : "invalid"));
            return;
        }
        const std::uint32_t w = ext.planes[0].width;
        const std::uint32_t h = ext.planes[0].height;
        // Packed I420 (v0 layout) is the texture path; padded planes would need a repack.
        const bool packed = ext.plane_count == 3 && ext.planes[0].offset == 0 &&
                            ext.planes[0].stride == w && ext.planes[1].offset == w * h &&
                            ext.planes[1].stride == w / 2 &&
                            ext.planes[2].offset == w * h * 5 / 4 && ext.planes[2].stride == w / 2 &&
                            ext.payload_len >= w * h * 3 / 2;
        if (!packed) {
            set_note("v1 layout: padded planes unsupported");
            return;
        }
        set_note("");
        staging_.push(ext.payload, ext.payload_len, w, h);
        return;
    }

    if (meta.format == 4) {
        set_note("JSON topic");
        return;
    }
    if (meta.format != 1) {
        set_note(std::string(Stats::format_name(meta.format)) + " unsupported");
        return;
    }
    if (frame.len < static_cast<std::size_t>(meta.width) * meta.height * 3 / 2) {
        stats_.on_bad_frame();
        set_note("short I420 payload");
        return;
    }
    set_note("");
    staging_.push(frame.data, frame.len, meta.width, meta.height);
}

void VideoTile::set_note(const std::string& note) {
    std::lock_guard<std::mutex> lock(note_mu_);
    note_ = note;
}

void VideoTile::update_texture(void* renderer) {
    std::uint32_t w = 0;
    std::uint32_t h = 0;
    while (staging_.pop(scratch_, &w, &h)) {
        texture_.update(renderer, scratch_.data(), scratch_.size(), w, h);
    }
}

void VideoTile::draw(bool header) {
    const Stats::Snapshot s = stats_.snapshot();
    std::string note;
    {
        std::lock_guard<std::mutex> lock(note_mu_);
        note = note_;
    }

    ImGui::PushID(topic_.c_str());
    if (header) {
        ImGui::Text("%s", topic_.c_str());
        if (!screenshot_) {
            ImGui::SameLine();
            if (s.version > 1) {
                ImGui::TextDisabled("wire=%u unsupported  %s %ux%u",
                                    static_cast<unsigned>(s.version), Stats::format_name(s.format),
                                    static_cast<unsigned>(s.width),
                                    static_cast<unsigned>(s.height));
            } else {
                ImGui::TextDisabled(
                    "wire=%u %s %ux%u fps=%.1f %.2fms p99=%.2f gaps=%llu bytes=%llu",
                    static_cast<unsigned>(s.version), Stats::format_name(s.format),
                    static_cast<unsigned>(s.width), static_cast<unsigned>(s.height), s.fps,
                    s.latency_avg_ms, s.latency_p99_ms, static_cast<unsigned long long>(s.gaps),
                    static_cast<unsigned long long>(s.last_bytes));
            }
        }
    }

    const ImVec2 avail = ImGui::GetContentRegionAvail();
    const float box_w = avail.x > 32 ? avail.x : 32;
    const float box_h = avail.y > 32 ? avail.y : 32;
    if (texture_.texture_id() && texture_.width() > 0 && texture_.height() > 0) {
        const float scale = std::min(box_w / static_cast<float>(texture_.width()),
                                     box_h / static_cast<float>(texture_.height()));
        ImGui::Image(static_cast<ImTextureID>(
                         reinterpret_cast<std::uintptr_t>(texture_.texture_id())),
                     ImVec2(static_cast<float>(texture_.width()) * scale,
                            static_cast<float>(texture_.height()) * scale));
    } else {
        ImGui::TextDisabled("%s", note.empty() ? "waiting for frames..." : note.c_str());
    }
    if (!header && !screenshot_ && ImGui::GetContentRegionAvail().y > 14) {
        ImGui::TextDisabled("%s  fps=%.1f  %.2fms  gaps=%llu", Stats::format_name(s.format), s.fps,
                            s.latency_avg_ms, static_cast<unsigned long long>(s.gaps));
    }
    ImGui::PopID();
}

} // namespace framebus_viewer