/*
 * framebus_stats.cpp — minimal FrameBus consumer (C++11, mediaservo/link.hpp).
 *
 * Same output as the C example, but through the RAII C++ wrapper: `Bus::attach_file/attach_local`,
 * `Stream::on_frame` (exceptions are caught by the wrapper; 3 consecutive ones stop that stream),
 * and `Stream::callback_errors()`.
 *
 * No credential flags = auto-discover (env -> instance dir -> cwd -> the executable's dir),
 * same cascade as framebus_viewer/framebus_top; no --topic = every discovered topic.
 *
 * Build (inside the SDK tree, lib in ../lib):
 *   c++ -std=c++11 -O2 -I include -I examples/sdk/common examples/sdk/cxx/framebus_stats.cpp \
 *       -L lib -lmediaservo_link -o framebus_stats_cxx
 */
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

#include "mediaservo/link.hpp"

#include "frame_v1.h"
#include "link_discovery.hpp"
#include "video_plane.hpp"

namespace {

constexpr std::size_t kMaxTopics = 64;

struct Stats {
    std::string topic;
    std::uint64_t frames = 0;
    std::uint64_t gaps = 0;
    std::uint64_t bad = 0;
    std::uint64_t nonvideo = 0;   // FORMAT_JSON frames seen on this topic (ruling 36)
    std::uint64_t seq_last = 0;
    std::uint64_t last_bytes = 0;
    std::uint64_t win_frames = 0;
    std::uint64_t win_start_ns = 0;
    double win_lat_sum_ms = 0.0;
    std::uint64_t win_lat_n = 0;
    std::uint64_t interval_ns = 0;
    unsigned planes = 0;
    std::uint8_t wire = 0;
    std::uint8_t fmt = 0;
    std::uint32_t width = 0;
    std::uint32_t height = 0;
};

std::mutex g_print_lock;

std::uint64_t now_ns(bool wall_clock) {
    using clock = std::chrono::steady_clock;
    if (wall_clock) {
        const auto now = std::chrono::system_clock::now().time_since_epoch();
        return static_cast<std::uint64_t>(
            std::chrono::duration_cast<std::chrono::nanoseconds>(now).count());
    }
    const auto now = clock::now().time_since_epoch();
    return static_cast<std::uint64_t>(
        std::chrono::duration_cast<std::chrono::nanoseconds>(now).count());
}

const char* fmt_name(std::uint8_t fmt) {
    switch (fmt) {
        case 1: return "I420";
        case 2: return "NV12";
        case 3: return "RGBA";
        case 4: return "JSON";
        default: return "unknown";
    }
}

void print_stats(Stats& s, bool force) {
    std::lock_guard<std::mutex> guard(g_print_lock);
    const std::uint64_t now = now_ns(false);
    std::uint64_t elapsed = now > s.win_start_ns ? now - s.win_start_ns : 0;
    if (!force && elapsed < s.interval_ns) {
        return;
    }
    if (elapsed == 0) {
        elapsed = 1;
    }
    const double fps = static_cast<double>(s.win_frames) * 1e9 / static_cast<double>(elapsed);
    const double lat_avg =
        s.win_lat_n > 0 ? s.win_lat_sum_ms / static_cast<double>(s.win_lat_n) : 0.0;
    std::printf(
        "[stats] topic=%s wire=%u fmt=%s %ux%u fps=%.1f latency_avg_ms=%.2f frames=%llu gaps=%llu "
        "bad=%llu planes=%u bytes=%llu\n",
        s.topic.c_str(),
        static_cast<unsigned>(s.wire),
        fmt_name(s.fmt),
        static_cast<unsigned>(s.width),
        static_cast<unsigned>(s.height),
        fps,
        lat_avg,
        static_cast<unsigned long long>(s.frames),
        static_cast<unsigned long long>(s.gaps),
        static_cast<unsigned long long>(s.bad),
        s.planes,
        static_cast<unsigned long long>(s.last_bytes));
    std::fflush(stdout);
    s.win_frames = 0;
    s.win_lat_sum_ms = 0.0;
    s.win_lat_n = 0;
    s.win_start_ns = now;
}

void on_frame(Stats& s, const mediaservo::link::FrameView& frame) {
    const mediaservo_frame_meta_t& meta = frame.meta;
    if (!framebus_tools::is_video_format(meta.format)) {
        ++s.nonvideo;   // ruling 36: telemetry/result payloads are not video rows
        return;
    }
    std::uint64_t lat_ns = 0;
    bool has_lat = false;

    if (meta.version == 1) {
        msf1_ext_t ext;
        const char* err = nullptr;
        if (msf1_parse(frame.data, frame.len, &ext, &err) != 0) {
            ++s.bad; // ruling 8: drop the whole frame, keep the stream
            print_stats(s, false);
            return;
        }
        s.planes = static_cast<unsigned>(ext.plane_count);
    } else {
        s.planes = 0;
    }

    if (s.seq_last != 0 && meta.seq != s.seq_last + 1) {
        ++s.gaps;
    }
    s.seq_last = meta.seq;
    if (meta.ts_epoch_ns != 0) {
        const std::uint64_t now = now_ns(true);
        if (now >= meta.ts_epoch_ns) {
            lat_ns = now - meta.ts_epoch_ns;
            has_lat = true;
        }
    } else if (meta.ts_mono_ns != 0) {
        const std::uint64_t now = now_ns(false);
        if (now >= meta.ts_mono_ns) {
            lat_ns = now - meta.ts_mono_ns;
            has_lat = true;
        }
    }

    ++s.frames;
    s.last_bytes = frame.len;
    ++s.win_frames;
    s.wire = meta.version;
    s.fmt = meta.format;
    s.width = meta.width;
    s.height = meta.height;
    if (has_lat) {
        s.win_lat_sum_ms += static_cast<double>(lat_ns) / 1e6;
        ++s.win_lat_n;
    }
    print_stats(s, false);
}

void usage(const char* argv0) {
    std::fprintf(stderr,
                 "usage: %s [--token PATH | --caps PATH] [--topic TOPIC]... [--duration SEC] "
                 "[--interval-ms MS]\n"
                 "       no credential flags = auto-discover token/caps (env, instance dir, cwd,\n"
                 "       the executable's dir); no --topic = every discovered topic\n",
                 argv0);
}

} // namespace

int main(int argc, char** argv) {
    std::string token;
    std::string caps;
    std::vector<std::string> cli_topics;
    int duration_s = 5;
    int interval_ms = 1000;

    for (int i = 1; i < argc; ++i) {
        const std::string arg = argv[i];
        if (arg == "--token" && i + 1 < argc) {
            token = argv[++i];
        } else if (arg == "--caps" && i + 1 < argc) {
            caps = argv[++i];
        } else if (arg == "--topic" && i + 1 < argc) {
            if (cli_topics.size() < kMaxTopics) {
                cli_topics.emplace_back(argv[++i]);
            }
        } else if (arg == "--duration" && i + 1 < argc) {
            duration_s = std::atoi(argv[++i]);
        } else if (arg == "--interval-ms" && i + 1 < argc) {
            interval_ms = std::atoi(argv[++i]);
        } else if (arg == "--help" || arg == "-h") {
            usage(argv[0]);
            return 0;
        } else {
            usage(argv[0]);
            return 2;
        }
    }
    if (token.empty() && caps.empty()) {
        // U1 parity with the viewer: no credential flags = discover (env -> instance
        // dir -> cwd -> exe dir), and say which file we picked on stderr.
        std::vector<std::string> tried;
        const auto cred = framebus_tools::discover_bus_credential(argv[0], &tried);
        token = cred.token;
        caps = cred.caps;
        if (token.empty() && caps.empty()) {
            if (!cli_topics.empty()) {
                // D1=D: zero-config read-only fallback, loud, never silent.
                std::fprintf(stderr,
                             "no token/caps found -> open read-only attach (topics: %s)\n"
                             "  read-only; depends on same-host iceoryx2 SHM access; no peer UID check\n",
                             cli_topics[0].c_str());
            } else {
                std::fprintf(stderr, "no token/caps found; pass --token/--caps or set MEDIASERVO_LINK_TOKEN. Tried:\n");
                for (const auto& p : tried) std::fprintf(stderr, "  %s\n", p.c_str());
                usage(argv[0]);
                return 2;
            }
        }
    }
    std::fprintf(stderr, "using %s\n",
                 !caps.empty() ? caps.c_str() : (!token.empty() ? token.c_str() : "(open)"));
    if (interval_ms <= 0) {
        interval_ms = 1000;
    }
    if (duration_s < 0) {
        duration_s = 0;
    }

    auto bus_result =
        !caps.empty() ? mediaservo::link::Bus::attach_local(caps)
                      : !token.empty() ? mediaservo::link::Bus::attach_file(token)
                                       : mediaservo::link::Bus::attach_open(cli_topics);
    if (!bus_result.has_value()) {
        std::fprintf(stderr, "attach failed: %s\n", bus_result.error().message.c_str());
        return 1;
    }
    mediaservo::link::Bus bus = std::move(bus_result.value());
    std::printf("[bus] wire=%u\n", static_cast<unsigned>(bus.wire_major()));
    std::fflush(stdout);

    std::vector<std::string> topics;
    if (!cli_topics.empty()) {
        topics = cli_topics;
    } else {
        auto listed = mediaservo::link::list_topics();
        if (!listed.has_value()) {
            std::fprintf(stderr, "list_topics failed: %s\n", listed.error().message.c_str());
            return 1;
        }
        for (const auto& info : listed.value()) {
            if (info.topic.empty() || topics.size() >= kMaxTopics) continue;
            // ruling 34: no --topic = canonical source plane video/raw/<id> (MSF1 v1);
            // derived/telemetry topics need an explicit --topic.
            if (!framebus_tools::is_source_topic(info.topic)) continue;
            std::printf("[topic] %s wire=%u.%u schema=%s\n", info.topic.c_str(),
                        static_cast<unsigned>(info.wire_major),
                        static_cast<unsigned>(info.wire_minor), info.schema.c_str());
            topics.push_back(info.topic);
        }
    }
    if (topics.empty()) {
        std::fprintf(stderr, "no topics to subscribe (is a publisher running?)\n");
        return 2;
    }

    std::vector<mediaservo::link::Stream> streams;
    std::vector<std::unique_ptr<Stats>> stats;
    int acl_skipped = 0;
    for (const auto& topic : topics) {
        auto stream = bus.subscribe(topic);
        if (!stream.has_value()) {
            // A shared bus enumerates other consumers' topics too; "acl denied" is the
            // normal answer for those. One summary line, not a wall of errors.
            if (stream.error().message.find("acl denied") != std::string::npos) {
                ++acl_skipped;
                continue;
            }
            std::fprintf(stderr, "subscribe(%s) failed: %s\n", topic.c_str(),
                         stream.error().message.c_str());
            continue;
        }
        auto s = std::unique_ptr<Stats>(new Stats());
        s->topic = topic;
        s->interval_ns = static_cast<std::uint64_t>(interval_ms) * 1000000ull;
        s->win_start_ns = now_ns(false);
        Stats* raw = s.get();
        auto registered = stream.value().on_frame([raw](const mediaservo::link::FrameView& frame) {
            on_frame(*raw, frame);
        });
        if (!registered.has_value()) {
            std::fprintf(stderr, "on_frame(%s) failed: %s\n", topic.c_str(),
                         registered.error().message.c_str());
            continue;
        }
        streams.push_back(std::move(stream.value()));
        stats.push_back(std::move(s));
        std::fprintf(stderr, "subscribed %s\n", topic.c_str());
    }
    if (acl_skipped > 0) {
        std::fprintf(stderr,
                     "[bus] skipped %d topic(s): this token's ACL does not grant them\n",
                     acl_skipped);
    }
    if (streams.empty()) {
        std::fprintf(stderr, "no stream subscribed (check the token's topic grants)\n");
        (void)bus.close();
        return 2;
    }

    for (int elapsed_ms = 0; elapsed_ms < duration_s * 1000; elapsed_ms += 50) {
        std::this_thread::sleep_for(std::chrono::milliseconds(50));
    }

    // Bus close stops/joins every pump first; then the stream handles are safe to release.
    (void)bus.close();
    streams.clear();
    int nonvideo_topics = 0;
    for (auto& s : stats) {
        if (s->frames == 0 && s->nonvideo > 0) {
            ++nonvideo_topics;
            continue;
        }
        print_stats(*s, true);
    }
    if (nonvideo_topics > 0) {
        std::fprintf(stderr, "[bus] skipped %d non-video topic(s)\n", nonvideo_topics);
    }
    return 0;
}