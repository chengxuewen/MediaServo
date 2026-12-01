#include "message_tile.hpp"

#include <imgui.h>

namespace framebus_viewer {

MessageTile::MessageTile(std::string topic) : topic_(std::move(topic)) {}

bool MessageTile::subscribe(mediaservo::link::Bus& bus, std::string* err) {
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

void MessageTile::on_frame(const mediaservo::link::FrameView& frame) {
    // Counters only: the payload is JSON telemetry, never pixel data (ruling 36).
    stats_.on_frame(frame.meta, frame.len);
}

void MessageTile::draw_row() {
    const Stats::Snapshot s = stats_.snapshot();
    ImGui::Text("%s", topic_.c_str());
    ImGui::SameLine(360.0f);
    ImGui::TextDisabled("wire=%u %s fps=%.1f last=%llu B total=%llu B", static_cast<unsigned>(s.version),
                        Stats::format_name(s.format), s.fps,
                        static_cast<unsigned long long>(s.last_bytes),
                        static_cast<unsigned long long>(s.bytes));
}

} // namespace framebus_viewer