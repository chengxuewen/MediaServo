// framebus_viewer — FrameBus debugging tool: live topic list + one textured tile per checked topic.
//
// Headless acceptance: SDL_VIDEODRIVER=dummy MSRTC_RUN_SECS=3 ./mediaservo-framebus-viewer --token ...
// exits 0 and prints "[frame] topics=N frames=... fps=...".
//
// Usage: --token PATH | --caps PATH, --topic NAME (repeatable), --refresh-ms N.
// Wire major per tile comes from FrameMeta.version; topic-as-dialect already separates v0/v1 topics,
// so the viewer subscribes to the enumerated names instead of synthesizing a dialect name.

#include <algorithm>
#include <cmath>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <iterator>
#include <map>
#include <memory>
#include <string>
#include <vector>

#include <imgui.h>
#include <imgui_shell/shell.hpp>
#include <SDL3/SDL.h>

#include "mediaservo/link.hpp"

#include "link_discovery.hpp"
#include "video_plane.hpp"

#include "message_tile.hpp"
#include "topic_list.hpp"
#include "video_tile.hpp"

namespace {

struct Args {
    std::string token;
    std::string caps;
    std::vector<std::string> topics;
    int refresh_ms = 2000;
    int run_secs = 0;
    bool all_topics = false;
    bool list_topics = false;
    std::string screenshot_out;
    bool screenshot = false;
};

const char* env_or(const char* key, const char* fallback) {
    const char* value = std::getenv(key);
    return (value && *value) ? value : fallback;
}

// Credential discovery lives in examples/sdk/common/link_discovery.hpp: the viewer,
// T0 and T1 must pick the same credential (a divergent copy reads another bus).

// J1/F5: the shipped binary must prove it can open a window. Ask SDL for its
// compiled-in driver list (legal before SDL_Init) — a compile-time marker only
// reports the build's intent, and intent/artifact drift is exactly the 12-01
// incident (`profile=desktop` on a binary that had no X11 driver).
bool x11_driver_compiled() {
    const int n = SDL_GetNumVideoDrivers();
    for (int i = 0; i < n; ++i) {
        const char* d = SDL_GetVideoDriver(i);
        if (d != nullptr && std::strcmp(d, "x11") == 0) return true;
    }
    return false;
}

Args parse_args(int argc, char** argv) {
    Args a;
    a.run_secs = std::atoi(env_or("MSRTC_RUN_SECS", "0"));
    for (int i = 1; i < argc; ++i) {
        const std::string arg = argv[i];
        if (arg == "--token" && i + 1 < argc) {
            a.token = argv[++i];
        } else if (arg == "--caps" && i + 1 < argc) {
            a.caps = argv[++i];
        } else if (arg == "--topic" && i + 1 < argc) {
            a.topics.emplace_back(argv[++i]);
        } else if (arg == "--refresh-ms" && i + 1 < argc) {
            a.refresh_ms = std::atoi(argv[++i]);
        } else if (arg == "--duration" && i + 1 < argc) {
            a.run_secs = std::atoi(argv[++i]);
        } else if (arg == "--all") {
            a.all_topics = true;
        } else if (arg == "--list-topics") {
            a.list_topics = true;
        } else if (arg == "--screenshot-out" && i + 1 < argc) {
            a.screenshot_out = argv[++i];
            a.screenshot = true;
        } else if (arg == "--screenshot") {
            a.screenshot = true;
        } else if (arg == "--help" || arg == "-h") {
            std::printf(
                "usage: %s [--token PATH | --caps PATH] [--topic TOPIC]... [--all] "
                "[--list-topics] [--refresh-ms MS] [--duration SEC]\n"
                "  no credential flags = auto-discover token/caps (env, instance dir, out/host)\n"
                "  --all         check every discovered topic at startup\n"
                "  --list-topics print the bus topics and exit (no credential needed)\n"
                "  --screenshot-out FILE  render a deterministic frame and write PPM (dummy/Xvfb)\n",
                argv[0]);
            std::exit(0);
        } else if (arg == "--version") {
            // Deploy/package checks this line (J1: profile=desktop is the only build;
            // x11= is the RUNTIME driver answer, not a compile-time claim).
            std::printf("mediaservo-framebus-viewer profile=desktop x11=%s\n",
                        x11_driver_compiled() ? "yes" : "no");
            std::exit(0);
        } else {
            std::fprintf(stderr, "unknown argument: %s\n", arg.c_str());
            std::exit(2);
        }
    }
    if (a.refresh_ms < 250) a.refresh_ms = 250;
    return a;
}

} // namespace

int main(int argc, char** argv) {
    Args args = parse_args(argc, argv);

    if (args.list_topics) {
        auto listed = mediaservo::link::list_topics();
        if (!listed.has_value()) {
            std::fprintf(stderr, "list_topics failed: %s\n", listed.error().message.c_str());
            return 1;
        }
        for (const auto& info : listed.value()) {
            std::string attrs;
            for (const auto& kv : info.attributes) {
                if (!attrs.empty()) attrs += ";";
                attrs += kv.first + "=" + kv.second;
            }
            std::printf("%s\talive=%u\twire=%u.%u\tschema=%s\tattrs=%s\n", info.topic.c_str(),
                        static_cast<unsigned>(info.alive_nodes),
                        static_cast<unsigned>(info.wire_major),
                        static_cast<unsigned>(info.wire_minor), info.schema.c_str(),
                        attrs.c_str());
        }
        return 0;
    }

    if (args.token.empty() && args.caps.empty()) {
        std::vector<std::string> tried;
        const auto cred = framebus_tools::discover_bus_credential(argv[0], &tried);
        args.token = cred.token;
        args.caps = cred.caps;
        if (args.token.empty() && args.caps.empty()) {
            if (!args.topics.empty()) {
                // D1=D: zero-config read-only fallback, loud, never silent.
                std::fprintf(stderr,
                             "no token/caps found -> open read-only attach (topics: %s)\n"
                             "  read-only; depends on same-host iceoryx2 SHM access; no peer UID check\n",
                             args.topics[0].c_str());
            } else {
                std::fprintf(stderr,
                             "no token/caps found; pass --token/--caps, set MEDIASERVO_LINK_TOKEN, "
                             "or run --list-topics. Tried:\n");
                for (const auto& p : tried) std::fprintf(stderr, "  %s\n", p.c_str());
                std::fprintf(stderr,
                             "hint: host token issue --for-ros <instance>   (or host init <instance>)\n");
                return 2;
            }
        }
    }
    std::fprintf(stderr, "using %s\n",
                 !args.caps.empty() ? args.caps.c_str()
                                    : (!args.token.empty() ? args.token.c_str() : "(open)"));

    auto bus_result = !args.caps.empty() ? mediaservo::link::Bus::attach_local(args.caps)
                      : !args.token.empty() ? mediaservo::link::Bus::attach_file(args.token)
                                            : mediaservo::link::Bus::attach_open(args.topics);
    if (!bus_result.has_value()) {
        std::fprintf(stderr, "attach failed: %s\n", bus_result.error().message.c_str());
        return 1;
    }
    mediaservo::link::Bus bus = std::move(bus_result.value());
    std::printf("[bus] wire=%u\n", static_cast<unsigned>(bus.wire_major()));
    std::fflush(stdout);

    imgui_shell::WindowSpec spec;
    spec.title = "FrameBus Viewer";
    if (args.screenshot) {
        spec.width = 1280;
        spec.height = 720;
        if (args.run_secs == 0) args.run_secs = 3;
    }
    imgui_shell::ShellOptions options;
    options.docking = false;
    imgui_shell::App app(spec, options);
    if (!app.running() || !app.sdl_renderer()) {
        std::fprintf(stderr,
                     "framebus-viewer: cannot open a video device (SDL video init failed); "
                     "x11 driver compiled in: %s\n"
                     "  GUI: build on a machine with the X11 dev headers:\n"
                     "    ./mediaservo.sh build gui-deps\n"
                     "    ./mediaservo.sh build example framebus_viewer\n"
                     "  Headless smoke: SDL_VIDEODRIVER=dummy ./mediaservo-framebus-viewer "
                     "--token ... --duration 3\n",
                     x11_driver_compiled() ? "yes" : "no");
        return 3;
    }

    framebus_viewer::TopicList list;
    list.set_screenshot(args.screenshot);
    bool refresh_now = true;
    bool all_applied = false;
    std::map<std::string, std::unique_ptr<framebus_viewer::VideoTile>> tiles;
    std::map<std::string, std::unique_ptr<framebus_viewer::MessageTile>> msgs;
    std::map<std::string, std::string> errors;

    const auto t0 = std::chrono::steady_clock::now();
    auto last_refresh = t0 - std::chrono::milliseconds(args.refresh_ms);
    auto last_report = t0;
    std::uint64_t frames_at_report = 0;
    unsigned long long frames_rendered = 0;

    while (app.running()) {
        if (!app.pump_events()) break;

        const auto now = std::chrono::steady_clock::now();
        if (refresh_now ||
            now - last_refresh >= std::chrono::milliseconds(args.refresh_ms)) {
            refresh_now = false;
            last_refresh = now;
            list.refresh(args.topics, true);
            if (args.all_topics && !all_applied) {
                list.set_all(true);
                all_applied = true;
            }
        }

        // Checkbox state -> subscriptions. Video sources get a wall tile; everything else
        // (telemetry/vision JSON) goes to the message table (rulings 34/36; UI split 12-01).
        for (const auto& entry : list.entries()) {
            const bool is_video = framebus_tools::is_source_topic(entry.name);
            auto it = tiles.find(entry.name);
            auto mit = msgs.find(entry.name);
            if (entry.checked && is_video && it == tiles.end()) {
                auto tile = std::unique_ptr<framebus_viewer::VideoTile>(
                    new framebus_viewer::VideoTile(entry.name));
                tile->set_screenshot(args.screenshot);
                std::string err;
                if (tile->subscribe(bus, &err)) {
                    std::fprintf(stderr, "subscribed %s\n", entry.name.c_str());
                    tiles.emplace(entry.name, std::move(tile));
                    errors.erase(entry.name);
                } else {
                    errors[entry.name] = err;
                    std::fprintf(stderr, "subscribe(%s) failed: %s\n", entry.name.c_str(),
                                 err.c_str());
                }
            } else if (!entry.checked && it != tiles.end()) {
                tiles.erase(it);
            } else if (entry.checked && !is_video && mit == msgs.end()) {
                auto msg = std::unique_ptr<framebus_viewer::MessageTile>(
                    new framebus_viewer::MessageTile(entry.name));
                std::string err;
                if (msg->subscribe(bus, &err)) {
                    std::fprintf(stderr, "subscribed %s\n", entry.name.c_str());
                    msgs.emplace(entry.name, std::move(msg));
                    errors.erase(entry.name);
                } else {
                    errors[entry.name] = err;
                    std::fprintf(stderr, "subscribe(%s) failed: %s\n", entry.name.c_str(),
                                 err.c_str());
                }
            } else if (!entry.checked && mit != msgs.end()) {
                msgs.erase(mit);
            }
        }
        for (auto it = msgs.begin(); it != msgs.end();) {
            const bool still_listed = std::any_of(
                list.entries().begin(), list.entries().end(),
                [&](const framebus_viewer::TopicEntry& e) { return e.name == it->first; });
            it = still_listed ? std::next(it) : msgs.erase(it);
        }
        for (auto it = tiles.begin(); it != tiles.end();) {
            const bool still_listed = std::any_of(
                list.entries().begin(), list.entries().end(),
                [&](const framebus_viewer::TopicEntry& e) { return e.name == it->first; });
            it = still_listed ? std::next(it) : tiles.erase(it);
        }

        for (auto& pair : tiles) {
            pair.second->update_texture(app.sdl_renderer());
        }

        app.begin_frame();
        const ImGuiViewport* viewport = ImGui::GetMainViewport();
        ImGui::SetNextWindowPos(viewport->WorkPos);
        ImGui::SetNextWindowSize(viewport->WorkSize);
        ImGui::Begin("framebus", nullptr,
                     ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove |
                         ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoSavedSettings);

        ImGui::BeginChild("topics", ImVec2(340, 0), ImGuiChildFlags_Borders);
        if (ImGui::Button("refresh")) refresh_now = true;
        ImGui::SameLine();
        if (ImGui::SmallButton("all")) list.set_all(true);
        ImGui::SameLine();
        if (ImGui::SmallButton("none")) list.set_all(false);
        list.draw(nullptr);
        ImGui::EndChild();

        ImGui::SameLine();
        // Right pane = video wall (top) + message/telemetry table (bottom); the wall picks the
        // 1/2/4/6/9 grid from the number of video topics and keeps 16:9 tiles (12-01 UI split).
        // The right pane is its own child so both halves stack under it instead of falling back
        // to the window's left edge (that bug parked the table under the topic list).
        ImGui::BeginChild("right", ImVec2(0, 0));
        const float right_h = ImGui::GetContentRegionAvail().y;
        // The bottom pane carries the message table AND the subscribe/ACL errors; reserving it
        // only for `msgs` hid every "acl denied" behind a 0-height child (2026-12-01 report #2).
        const bool has_bottom = !msgs.empty() || !errors.empty();
        const float bottom_h = 140.0f;
        const float wall_h = has_bottom ? std::max(120.0f, right_h - bottom_h) : right_h;
        ImGui::BeginChild("wall", ImVec2(0, wall_h), ImGuiChildFlags_Borders);
        if (tiles.empty()) {
            ImGui::TextDisabled("check a camera topic on the left (or wait for a publisher)");
        } else {
            const int n = static_cast<int>(tiles.size());
            const int cols = static_cast<int>(std::ceil(std::sqrt(static_cast<double>(n))));
            const int rows = (n + cols - 1) / cols;
            const ImVec2 avail = ImGui::GetContentRegionAvail();
            const float spacing = ImGui::GetStyle().ItemSpacing.x;
            float tw = (avail.x - spacing * (cols - 1)) / cols;
            float th = tw * 9.0f / 16.0f;
            const float max_th = (avail.y - spacing * (rows - 1)) / rows;
            if (th > max_th) {
                th = max_th;
                tw = th * 16.0f / 9.0f;
            }
            tw = std::max(80.0f, tw);
            th = std::max(56.0f, th);
            int i = 0;
            for (auto& pair : tiles) {
                ImGui::PushID(pair.first.c_str());
                ImGui::BeginChild("tile", ImVec2(tw, th), ImGuiChildFlags_Borders);
                pair.second->draw(args.screenshot);
                ImGui::EndChild();
                ImGui::PopID();
                if (++i % cols != 0 && i < n) ImGui::SameLine();
            }
        }
        ImGui::EndChild();

        if (has_bottom) {
            ImGui::BeginChild("msgs", ImVec2(0, bottom_h), ImGuiChildFlags_Borders);
        if (!msgs.empty()) {
            ImGui::TextDisabled("messages / telemetry (not video)");
            for (auto& pair : msgs) {
                pair.second->draw_row();
            }
        }
            for (const auto& err : errors) {
                ImGui::TextDisabled("%s: %s", err.first.c_str(), err.second.c_str());
            }
            ImGui::EndChild();
        }
        ImGui::EndChild();  // right pane
        ImGui::End();
        ++frames_rendered;
        const char* shot =
            (!args.screenshot_out.empty() && frames_rendered == 10) ? args.screenshot_out.c_str()
                                                                   : nullptr;
        app.end_frame(shot);


        const auto secs =
            std::chrono::duration_cast<std::chrono::seconds>(now - t0).count();
        if (now - last_report >= std::chrono::seconds(1)) {
            std::uint64_t frames = 0;
            double fps = 0.0;
            for (auto& pair : tiles) {
                const auto s = pair.second->stats().snapshot();
                frames += s.frames;
                fps += s.fps;
            }
            const double dt =
                std::chrono::duration<double>(now - last_report).count();
            const double measured =
                dt > 0 ? static_cast<double>(frames - frames_at_report) / dt : 0.0;
            frames_at_report = frames;
            last_report = now;
            std::printf("[frame] t=%llds topics=%zu frames=%llu fps=%.1f fps_sum=%.1f\n",
                        static_cast<long long>(secs), tiles.size(),
                        static_cast<unsigned long long>(frames), measured, fps);
            // UI conformance probe (scripts/e2e-viewer-ui.sh parses this): wall tiles,
            // message rows and subscribe errors must line up with what the user checked.
            std::fprintf(stderr, "[ui] wall=%zu msgs=%zu errors=%zu\n", tiles.size(), msgs.size(),
                         errors.size());
            std::fflush(stdout);
        }
        if (args.run_secs > 0 && secs >= args.run_secs) break;
    }

    std::uint64_t frames = 0;
    for (auto& pair : tiles) {
        frames += pair.second->stats().snapshot().frames;
    }
    std::printf("[frame] exit topics=%zu frames=%llu\n", tiles.size(),
                static_cast<unsigned long long>(frames));
    std::fflush(stdout);

    // Bus close stops every pump first; tiles then release their (already stopped) stream handles.
    (void)bus.close();
    tiles.clear();
    return 0;
}