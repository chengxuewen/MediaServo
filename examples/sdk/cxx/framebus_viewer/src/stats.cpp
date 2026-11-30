#include "stats.hpp"

#include <algorithm>
#include <chrono>
#include <vector>

namespace framebus_viewer {

namespace {

std::uint64_t steady_ns() {
    const auto now = std::chrono::steady_clock::now().time_since_epoch();
    return static_cast<std::uint64_t>(
        std::chrono::duration_cast<std::chrono::nanoseconds>(now).count());
}

std::uint64_t system_ns() {
    const auto now = std::chrono::system_clock::now().time_since_epoch();
    return static_cast<std::uint64_t>(
        std::chrono::duration_cast<std::chrono::nanoseconds>(now).count());
}

} // namespace

const char* Stats::format_name(std::uint8_t format) {
    switch (format) {
        case 1: return "I420";
        case 2: return "NV12";
        case 3: return "RGBA";
        case 4: return "JSON";
        default: return "unknown";
    }
}

void Stats::on_frame(const mediaservo_frame_meta_t& meta, std::size_t payload_len) {
    const std::uint64_t seq = meta.seq;
    const std::uint64_t prev = seq_last_.load(std::memory_order_relaxed);
    if (prev != 0 && seq > prev + 1) {
        gaps_.fetch_add(seq - prev - 1, std::memory_order_relaxed);
    }
    seq_last_.store(seq, std::memory_order_relaxed);

    double latency_ms = 0.0;
    bool has_latency = false;
    if (meta.ts_epoch_ns != 0) {
        const std::uint64_t now = system_ns();
        if (now >= meta.ts_epoch_ns) {
            latency_ms = static_cast<double>(now - meta.ts_epoch_ns) / 1e6;
            has_latency = true;
        }
    } else if (meta.ts_mono_ns != 0) {
        const std::uint64_t now = steady_ns();
        if (now >= meta.ts_mono_ns) {
            latency_ms = static_cast<double>(now - meta.ts_mono_ns) / 1e6;
            has_latency = true;
        }
    }

    if (win_start_ns_.load(std::memory_order_relaxed) == 0) {
        win_start_ns_.store(steady_ns(), std::memory_order_relaxed);
    }
    frames_.fetch_add(1, std::memory_order_relaxed);
    win_frames_.fetch_add(1, std::memory_order_relaxed);
    bytes_.fetch_add(payload_len, std::memory_order_relaxed);
    last_bytes_.store(payload_len, std::memory_order_relaxed);
    width_.store(meta.width, std::memory_order_relaxed);
    height_.store(meta.height, std::memory_order_relaxed);
    format_.store(meta.format, std::memory_order_relaxed);
    version_.store(meta.version, std::memory_order_relaxed);
    if (has_latency) {
        std::lock_guard<std::mutex> lock(lat_mu_);
        latency_sum_ms_ += latency_ms;
        ++latency_n_;
        lat_ring_[lat_pos_] = latency_ms;
        lat_pos_ = (lat_pos_ + 1) % kLatencyWindow;
        if (lat_count_ < kLatencyWindow) {
            ++lat_count_;
        }
    }
}

void Stats::on_bad_frame() {
    bad_.fetch_add(1, std::memory_order_relaxed);
    last_bytes_.store(0, std::memory_order_relaxed);
}

Stats::Snapshot Stats::snapshot() {
    const std::uint64_t now = steady_ns();
    std::uint64_t start = win_start_ns_.load(std::memory_order_relaxed);
    if (start == 0) {
        start = now;
        win_start_ns_.store(start, std::memory_order_relaxed);
    }
    const std::uint64_t elapsed = now - start;
    if (elapsed >= 1000000000ull) {
        const std::uint64_t frames = win_frames_.exchange(0, std::memory_order_relaxed);
        win_fps_ = static_cast<double>(frames) * 1e9 / static_cast<double>(elapsed);
        win_start_ns_.store(now, std::memory_order_relaxed);
    }

    Snapshot out = last_;
    out.frames = frames_.load(std::memory_order_relaxed);
    out.gaps = gaps_.load(std::memory_order_relaxed);
    out.bad = bad_.load(std::memory_order_relaxed);
    out.bytes = bytes_.load(std::memory_order_relaxed);
    out.last_bytes = last_bytes_.load(std::memory_order_relaxed);
    out.width = width_.load(std::memory_order_relaxed);
    out.height = height_.load(std::memory_order_relaxed);
    out.format = format_.load(std::memory_order_relaxed);
    out.version = version_.load(std::memory_order_relaxed);
    out.fps = win_fps_;

    std::vector<double> samples;
    {
        std::lock_guard<std::mutex> lock(lat_mu_);
        samples.assign(lat_ring_, lat_ring_ + lat_count_);
        if (latency_n_ > 0) {
            last_.latency_avg_ms = latency_sum_ms_ / static_cast<double>(latency_n_);
            latency_sum_ms_ = 0.0;
            latency_n_ = 0;
        }
    }
    if (!samples.empty()) {
        const std::size_t idx = (samples.size() * 99) / 100;
        std::nth_element(samples.begin(), samples.begin() + static_cast<std::ptrdiff_t>(idx),
                         samples.end());
        out.latency_p99_ms = samples[idx];
    } else {
        out.latency_p99_ms = 0.0;
    }
    return out;
}

} // namespace framebus_viewer