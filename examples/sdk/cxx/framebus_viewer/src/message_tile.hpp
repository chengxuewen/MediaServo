/* One non-video topic: subscription + counters only (no texture, no video tile).
 *
 * Non-source topics (`telemetry/*`, `vision/*`) carry JSON payloads; a video tile would be
 * an empty 260px box (the 2026-12-01 report). They live in the message table instead.
 */
#ifndef MEDIASERVO_FRAMEBUS_VIEWER_MESSAGE_TILE_HPP
#define MEDIASERVO_FRAMEBUS_VIEWER_MESSAGE_TILE_HPP

#include <string>

#include "mediaservo/link.hpp"

#include "stats.hpp"

namespace framebus_viewer {

class MessageTile {
public:
    explicit MessageTile(std::string topic);

    MessageTile(const MessageTile&) = delete;
    MessageTile& operator=(const MessageTile&) = delete;

    /// Subscribe and register the frame callback; false = error text in *err.
    bool subscribe(mediaservo::link::Bus& bus, std::string* err);

    /// UI thread: one compact table row (topic + wire/format/fps/bytes).
    void draw_row();

    const std::string& topic() const { return topic_; }

private:
    void on_frame(const mediaservo::link::FrameView& frame);

    std::string topic_;
    mediaservo::link::Stream stream_;
    Stats stats_;
};

} // namespace framebus_viewer

#endif /* MEDIASERVO_FRAMEBUS_VIEWER_MESSAGE_TILE_HPP */