/*
 * framebus_top.cpp — T1 FrameBus dashboard (ANSI + termios, no SDL, no curses).
 *
 * Full-screen table over the same C ABI as the console examples:
 *
 *   topic                         wire  fmt   size        fps   avg ms   p99 ms   gaps  bad      bytes
 *
 * Keys: space toggles the row under the cursor (display only), a/n select all/none,
 * r restarts the rate window, j/k move the cursor, q quits. Non-TTY output (a pipe,
 * a CI job) or --duration degrades to the framebus_stats line format, so scripts and
 * smoke gates keep working without a terminal.
 *
 * Usage:
 *   ./mediaservo-framebus-top                       # auto-discover token/caps
 *   ./mediaservo-framebus-top --token /path/etc/link/ros-vision.token
 *   ./mediaservo-framebus-top --caps /path/etc/link/caps.json --duration 5
 */
#define _POSIX_C_SOURCE 200809L

#include <termios.h>
#include <unistd.h>

#include <algorithm>
#include <chrono>
#include <csignal>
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
#include "video_plane.hpp"
#include "link_discovery.hpp"

namespace {

constexpr std::size_t kMaxTopics = 64;
constexpr std::size_t kLatRing = 256;

volatile std::sig_atomic_t g_quit = 0;

void on_sigint(int) { g_quit = 1; }

std::uint64_t now_ns(bool wall_clock) {
    if (wall_clock) {
        const auto now = std::chrono::system_clock::now().time_since_epoch();
        return static_cast<std::uint64_t>(
            std::chrono::duration_cast<std::chrono::nanoseconds>(now).count());
    }
    const auto now = std::chrono::steady_clock::now().time_since_epoch();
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

struct TopicStats {
    std::string topic;
    std::uint64_t frames = 0;
    std::uint64_t gaps = 0;
    std::uint64_t bad = 0;
    std::uint64_t nonvideo = 0;   // FORMAT_JSON frames on this topic (ruling 36)
    std::uint64_t seq_last = 0;
    std::uint64_t last_bytes = 0;
    std::uint64_t win_frames = 0;
    std::uint64_t win_start_ns = 0;
    double win_lat_sum_ms = 0.0;
    std::uint64_t win_lat_n = 0;
    double lat_ring[kLatRing] = {};
    std::size_t lat_pos = 0;
    std::size_t lat_fill = 0;
    unsigned planes = 0;
    std::uint8_t wire = 0;
    std::uint8_t fmt = 0;
    std::uint32_t width = 0;
    std::uint32_t height = 0;
    bool checked = true;
};

// One lock for the whole table: callbacks are short, the render takes a snapshot.
std::mutex g_mu;

void push_latency(TopicStats& s, double ms) {
    s.lat_ring[s.lat_pos] = ms;
    s.lat_pos = (s.lat_pos + 1) % kLatRing;
    if (s.lat_fill < kLatRing) {
        ++s.lat_fill;
    }
}

double percentile(const TopicStats& s, double p) {
    if (s.lat_fill == 0) {
        return 0.0;
    }
    std::vector<double> v(s.lat_ring, s.lat_ring + s.lat_fill);
    std::sort(v.begin(), v.end());
    std::size_t idx = static_cast<std::size_t>(p * static_cast<double>(v.size() - 1));
    return v[idx];
}

void on_frame(TopicStats& s, const mediaservo::link::FrameView& frame) {
    const mediaservo_frame_meta_t& meta = frame.meta;
    if (!framebus_tools::is_video_format(meta.format)) {
        std::lock_guard<std::mutex> guard(g_mu);
        ++s.nonvideo;   // ruling 36: telemetry/result payloads are not video rows
        return;
    }
    std::uint64_t lat_ns = 0;
    bool has_lat = false;

    if (meta.version == 1) {
        msf1_ext_t ext;
        const char* err = nullptr;
        if (msf1_parse(frame.data, frame.len, &ext, &err) != 0) {
            std::lock_guard<std::mutex> guard(g_mu);
            ++s.bad; // ruling 8: drop the whole frame, keep the stream
            return;
        }
        s.planes = static_cast<unsigned>(ext.plane_count);
    } else {
        s.planes = 0;
    }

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

    std::lock_guard<std::mutex> guard(g_mu);
    if (s.seq_last != 0 && meta.seq != s.seq_last + 1) {
        ++s.gaps;
    }
    s.seq_last = meta.seq;
    ++s.frames;
    s.last_bytes = frame.len;
    ++s.win_frames;
    s.wire = meta.version;
    s.fmt = meta.format;
    s.width = meta.width;
    s.height = meta.height;
    if (has_lat) {
        const double ms = static_cast<double>(lat_ns) / 1e6;
        s.win_lat_sum_ms += ms;
        ++s.win_lat_n;
        push_latency(s, ms);
    }
}

struct WindowRate {
    double fps;
    double lat_avg_ms;
};

WindowRate take_rate(TopicStats& s) {
    const std::uint64_t now = now_ns(false);
    std::uint64_t elapsed = now > s.win_start_ns ? now - s.win_start_ns : 0;
    if (elapsed == 0) {
        elapsed = 1;
    }
    WindowRate r;
    r.fps = static_cast<double>(s.win_frames) * 1e9 / static_cast<double>(elapsed);
    r.lat_avg_ms = s.win_lat_n > 0 ? s.win_lat_sum_ms / static_cast<double>(s.win_lat_n) : 0.0;
    s.win_frames = 0;
    s.win_lat_sum_ms = 0.0;
    s.win_lat_n = 0;
    s.win_start_ns = now;
    return r;
}

// -- line mode (non-TTY or --duration): the framebus_stats format -----------------

void print_line(TopicStats& s) {
    std::lock_guard<std::mutex> guard(g_mu);
    const WindowRate r = take_rate(s);
    std::printf(
        "[stats] topic=%s wire=%u fmt=%s %ux%u fps=%.1f latency_avg_ms=%.2f frames=%llu gaps=%llu "
        "bad=%llu planes=%u bytes=%llu\n",
        s.topic.c_str(), static_cast<unsigned>(s.wire), fmt_name(s.fmt),
        static_cast<unsigned>(s.width), static_cast<unsigned>(s.height), r.fps, r.lat_avg_ms,
        static_cast<unsigned long long>(s.frames), static_cast<unsigned long long>(s.gaps),
        static_cast<unsigned long long>(s.bad), s.planes,
        static_cast<unsigned long long>(s.last_bytes));
    std::fflush(stdout);
}

// -- TUI -------------------------------------------------------------------------

/// Raw mode with the screen/hidden-cursor state restored on every exit path.
class Terminal {
public:
    Terminal() {
        if (tcgetattr(STDIN_FILENO, &saved_) != 0) {
            return;
        }
        termios raw = saved_;
        raw.c_lflag &= static_cast<tcflag_t>(~(ICANON | ECHO));
        raw.c_cc[VMIN] = 0;
        raw.c_cc[VTIME] = 0;
        if (tcsetattr(STDIN_FILENO, TCSANOW, &raw) == 0) {
            raw_ = true;
        }
        std::fputs("\x1b[?1049h\x1b[?25l\x1b[2J", stdout); // alt screen, hide cursor
        std::fflush(stdout);
    }
    ~Terminal() {
        std::fputs("\x1b[?25h\x1b[?1049l", stdout);
        std::fflush(stdout);
        if (raw_) {
            (void)tcsetattr(STDIN_FILENO, TCSANOW, &saved_);
        }
    }
    Terminal(const Terminal&) = delete;
    Terminal& operator=(const Terminal&) = delete;

    /// Append the next key; a lone ESC is dropped (no meta bindings to serve).
    void tick() {
        char buf[8];
        const ssize_t n = ::read(STDIN_FILENO, buf, sizeof(buf));
        for (ssize_t i = 0; i < n; ++i) {
            const char c = buf[i];
            if (c == 'q' || c == 3) {
                g_quit = 1;
                return;
            }
            if (c == ' ') {
                toggle(cursor_);
            } else if (c == 'a' || c == 'n') {
                set_all(c == 'a');
            } else if (c == 'r') {
                restart_window();
            } else if (c == 'j') {
                move(+1);
            } else if (c == 'k') {
                move(-1);
            }
        }
    }

    void clamp() {
        const std::size_t n = count();
        if (n == 0) {
            cursor_ = 0;
        } else if (cursor_ >= n) {
            cursor_ = n - 1;
        }
    }

private:
    std::size_t count();
    void toggle(std::size_t i);
    void set_all(bool on);
    void restart_window();
    void move(int delta);

    termios saved_{};
    bool raw_ = false;
    std::size_t cursor_ = 0;
    friend void draw(Terminal&);
};

// The registry is a plain vector; the helpers above need it, so keep it global-ish.
std::vector<std::unique_ptr<TopicStats>>* g_items = nullptr;

std::size_t Terminal::count() { return g_items != nullptr ? g_items->size() : 0; }

void Terminal::toggle(std::size_t i) {
    if (g_items == nullptr || i >= g_items->size()) {
        return;
    }
    std::lock_guard<std::mutex> guard(g_mu);
    (*g_items)[i]->checked = !(*g_items)[i]->checked;
}

void Terminal::set_all(bool on) {
    if (g_items == nullptr) {
        return;
    }
    std::lock_guard<std::mutex> guard(g_mu);
    for (auto& item : *g_items) {
        item->checked = on;
    }
}

void Terminal::restart_window() {
    if (g_items == nullptr) {
        return;
    }
    std::lock_guard<std::mutex> guard(g_mu);
    for (auto& item : *g_items) {
        item->win_frames = 0;
        item->win_lat_sum_ms = 0.0;
        item->win_lat_n = 0;
        item->win_start_ns = now_ns(false);
    }
}

void Terminal::move(int delta) {
    const std::size_t n = count();
    if (n == 0) {
        return;
    }
    if (delta < 0) {
        cursor_ = cursor_ == 0 ? n - 1 : cursor_ - 1;
    } else {
        cursor_ = (cursor_ + 1) % n;
    }
}

void draw(Terminal& term) {
    std::string out = "\x1b[H\x1b[2J";
    char line[512];
    std::size_t shown = 0;

    std::lock_guard<std::mutex> guard(g_mu);
    std::snprintf(line, sizeof(line),
                  "FrameBus top — %zu topic(s)   keys: space toggle  a/n all/none  r reset  j/k move  q "
                  "quit\n\n",
                  g_items != nullptr ? g_items->size() : 0);
    out += line;
    std::snprintf(line, sizeof(line), "%-4s %-28s %4s %-5s %11s %7s %8s %8s %6s %5s %11s\n", "", "topic",
                  "wire", "fmt", "size", "fps", "avg ms", "p99 ms", "gaps", "bad", "bytes");
    out += line;
    if (g_items != nullptr) {
        for (std::size_t i = 0; i < g_items->size(); ++i) {
            TopicStats& s = *(*g_items)[i];
            if (!s.checked) {
                continue;
            }
            const WindowRate r = take_rate(s);
            char size[32];
            std::snprintf(size, sizeof(size), "%ux%u", static_cast<unsigned>(s.width),
                          static_cast<unsigned>(s.height));
            std::snprintf(line, sizeof(line), "%s %-28.28s %4u %-5s %11s %7.1f %8.2f %8.2f %6llu %5llu %11llu\n",
                          i == term.cursor_ ? ">" : " ", s.topic.c_str(),
                          static_cast<unsigned>(s.wire), fmt_name(s.fmt), size, r.fps,
                          r.lat_avg_ms, percentile(s, 0.99),
                          static_cast<unsigned long long>(s.gaps),
                          static_cast<unsigned long long>(s.bad),
                          static_cast<unsigned long long>(s.last_bytes));
            out += line;
            ++shown;
        }
    }
    if (shown == 0) {
        out += g_items != nullptr && !g_items->empty() ? "  (all topics hidden — press a)\n"
                                                       : "  (no topics; is a publisher running?)\n";
    }
    std::fputs(out.c_str(), stdout);
    std::fflush(stdout);
}

void usage(const char* argv0) {
    std::fprintf(stderr,
                 "usage: %s [--token PATH | --caps PATH] [--topic TOPIC]... [--duration SEC]\n"
                 "       no credential flags = auto-discover token/caps (env, instance dir, cwd,\n"
                 "       the executable's dir); no --topic = every discovered topic.\n"
                 "       TUI needs a terminal; --duration (or a pipe) prints stats lines instead.\n",
                 argv0);
}

} // namespace

int main(int argc, char** argv) {
    std::string token;
    std::string caps;
    std::vector<std::string> cli_topics;
    int duration_s = -1; // not given: TUI on a terminal, 5s otherwise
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
        // U1 parity with the viewer: no credential flags = discover, and print the pick.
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

    const bool terminal = isatty(STDIN_FILENO) != 0 && isatty(STDOUT_FILENO) != 0;
    const bool tui = terminal && duration_s == 0;
    if (!tui && duration_s == 0) {
        duration_s = 5; // piped/CI run: bounded by default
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
            // ruling 34: no --topic = canonical source plane video/raw/<id> (MSF1 v1).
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
    if (!tui) {
        std::printf("[bus] wire=%u\n", static_cast<unsigned>(bus.wire_major()));
        std::fflush(stdout);
    }

    std::vector<mediaservo::link::Stream> streams;
    std::vector<std::unique_ptr<TopicStats>> items;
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
        auto s = std::unique_ptr<TopicStats>(new TopicStats());
        s->topic = topic;
        s->win_start_ns = now_ns(false);
        TopicStats* raw = s.get();
        auto registered = stream.value().on_frame(
            [raw](const mediaservo::link::FrameView& frame) { on_frame(*raw, frame); });
        if (!registered.has_value()) {
            std::fprintf(stderr, "on_frame(%s) failed: %s\n", topic.c_str(),
                         registered.error().message.c_str());
            continue;
        }
        streams.push_back(std::move(stream.value()));
        items.push_back(std::move(s));
        if (!tui) {
            std::fprintf(stderr, "subscribed %s\n", topic.c_str());
        }
    }
    if (acl_skipped > 0) {
        std::fprintf(stderr,
                     "[bus] skipped %d topic(s): this token's ACL does not grant them\n",
                     acl_skipped);
    }
    if (items.empty()) {
        std::fprintf(stderr, "no stream subscribed (check the token's topic grants)\n");
        (void)bus.close();
        return 2;
    }

    g_items = &items;
    std::signal(SIGINT, on_sigint);
    std::signal(SIGTERM, on_sigint);

    if (tui) {
        Terminal term;
        while (!g_quit) {
            term.tick();
            term.clamp();
            draw(term);
            std::this_thread::sleep_for(std::chrono::milliseconds(250));
        }
    } else {
        const auto deadline = std::chrono::steady_clock::now() +
                              std::chrono::seconds(duration_s > 0 ? duration_s : 1);
        auto next = std::chrono::steady_clock::now();
        while (!g_quit && std::chrono::steady_clock::now() < deadline) {
            next += std::chrono::milliseconds(interval_ms);
            std::this_thread::sleep_until(std::min(next, deadline));
            for (auto& s : items) {
                if (s->frames == 0 && s->nonvideo > 0) continue;   // ruling 36
                print_line(*s);
            }
        }
    }

    // Bus close stops/joins every pump first; then the stream handles are safe to release.
    (void)bus.close();
    streams.clear();
    g_items = nullptr;
    int nonvideo_topics = 0;
    for (auto& s : items) {
        if (s->frames == 0 && s->nonvideo > 0) ++nonvideo_topics;
    }
    if (nonvideo_topics > 0) {
        std::fprintf(stderr, "[bus] skipped %d non-video topic(s)\n", nonvideo_topics);
    }
    return 0;
}