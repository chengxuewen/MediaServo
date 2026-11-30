/* Per-topic statistics for the FrameBus viewer (no SDL, no ImGui).
 *
 * The pump thread only touches atomics + a small latency ring under a mutex; the UI thread takes
 * snapshots (fps window advances at most once per second). Latency uses ts_epoch_ns when present,
 * else ts_mono_ns on the same monotonic clock as the producer.
 */
#ifndef MEDIASERVO_FRAMEBUS_VIEWER_STATS_HPP
#define MEDIASERVO_FRAMEBUS_VIEWER_STATS_HPP

#include <atomic>
#include <cstddef>
#include <cstdint>
#include <mutex>
#include <string>

#include <mediaservo/link.hpp>

namespace framebus_viewer {

class Stats {
public:
    struct Snapshot {
        std::uint64_t frames = 0;
        std::uint64_t gaps = 0;
        std::uint64_t bad = 0;
        std::uint64_t bytes = 0;
        std::uint64_t last_bytes = 0;
        std::uint32_t width = 0;
        std::uint32_t height = 0;
        std::uint8_t format = 0;
        std::uint8_t version = 0;
        double fps = 0.0;
        double latency_avg_ms = 0.0;
        double latency_p99_ms = 0.0;
    };

    /// Frame callback (pump thread): meta is the 36B prefix, payload_len excludes the prefix.
    void on_frame(const mediaservo_frame_meta_t& meta, std::size_t payload_len);
    /// Rejected frame (v1 bounds/TLV failure): counted, not sampled.
    void on_bad_frame();

    /// UI-thread snapshot; the fps window advances at most once per second.
    Snapshot snapshot();

    static const char* format_name(std::uint8_t format);

private:
    static constexpr std::size_t kLatencyWindow = 300;

    std::atomic<std::uint64_t> frames_{0};
    std::atomic<std::uint64_t> gaps_{0};
    std::atomic<std::uint64_t> bad_{0};
    std::atomic<std::uint64_t> bytes_{0};
    std::atomic<std::uint64_t> last_bytes_{0};
    std::atomic<std::uint64_t> seq_last_{0};
    std::atomic<std::uint32_t> width_{0};
    std::atomic<std::uint32_t> height_{0};
    std::atomic<std::uint8_t> format_{0};
    std::atomic<std::uint8_t> version_{0};
    std::atomic<std::uint64_t> win_frames_{0};
    std::atomic<std::uint64_t> win_start_ns_{0};
    double win_fps_ = 0.0; // UI-thread only

    std::mutex lat_mu_;
    double lat_ring_[kLatencyWindow] = {};
    std::size_t lat_pos_ = 0;
    std::size_t lat_count_ = 0;
    double latency_sum_ms_ = 0.0;   // guarded by lat_mu_
    std::uint64_t latency_n_ = 0;   // guarded by lat_mu_

    Snapshot last_{}; // latency averages carried across snapshots
};

} // namespace framebus_viewer

#endif /* MEDIASERVO_FRAMEBUS_VIEWER_STATS_HPP */