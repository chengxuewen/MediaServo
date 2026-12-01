/* One topic tile: subscription + frame callback + latest-frame staging + SDL texture.
 *
 * Threading: the SDK pump thread calls the callback (stats + FrameStaging::push, latest-only);
 * the UI thread drains staging into the SDL texture and draws ImGui::Image.
 */
#ifndef MEDIASERVO_FRAMEBUS_VIEWER_VIDEO_TILE_HPP
#define MEDIASERVO_FRAMEBUS_VIEWER_VIDEO_TILE_HPP

#include <cstdint>
#include <mutex>
#include <string>
#include <vector>

#include "imgui_shell/texture.hpp"
#include "mediaservo/link.hpp"

#include "stats.hpp"

namespace framebus_viewer {

class VideoTile {
public:
    explicit VideoTile(std::string topic);

    VideoTile(const VideoTile&) = delete;
    VideoTile& operator=(const VideoTile&) = delete;

    /// Subscribe and register the frame callback; false = error text in *err.
    bool subscribe(mediaservo::link::Bus& bus, std::string* err);

    /// UI thread: drain the latest frame into the texture (call once per frame per tile).
    void update_texture(void* renderer);

    /// UI thread: draw the tile body + overlay. `header` = the one-line stats caption
    /// above the image (screenshot/pixel-baseline mode keeps it; the wall layout hides it).
    void draw(bool header = true);

    const std::string& topic() const { return topic_; }
    Stats& stats() { return stats_; }

    /// Deterministic screenshot mode: draw topic + texture only (no live counters).
    void set_screenshot(bool on) { screenshot_ = on; }

private:
    void on_frame(const mediaservo::link::FrameView& frame);
    void set_note(const std::string& note);

    std::string topic_;
    mediaservo::link::Stream stream_;
    imgui_shell::FrameStaging staging_;
    imgui_shell::VideoTexture texture_;
    Stats stats_;
    std::vector<std::uint8_t> scratch_;
    std::string note_;
    std::mutex note_mu_;
    bool screenshot_ = false;
};

} // namespace framebus_viewer

#endif /* MEDIASERVO_FRAMEBUS_VIEWER_VIDEO_TILE_HPP */