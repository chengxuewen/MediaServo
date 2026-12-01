// framebus_viewer — FrameBus debugging tool: live topic list + one textured tile per checked topic.
//
// Headless acceptance: SDL_VIDEODRIVER=dummy MSRTC_RUN_SECS=3 ./mediaservo-framebus-viewer --token ...
// exits 0 and prints "[frame] topics=N frames=... fps=...".
//
// Usage: --token PATH | --caps PATH, --topic NAME (repeatable), --refresh-ms N.
// Wire major per tile comes from FrameMeta.version; topic-as-dialect already separates v0/v1 topics,
// so the viewer subscribes to the enumerated names instead of synthesizing a dialect name.

#include <algorithm>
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

bool readable(const std::filesystem::path& p) {
    std::error_code ec;
    return std::filesystem::is_regular_file(p, ec);
}

/// Credential discovery: explicit flags win; otherwise env, instance dir, cwd patterns and the
/// sibling host tree (running from out/bindings/bin). Keeps `--token` optional for local debugging.
std::string discover_credential(const char* env_key, const char* instance_rel, const char* name,
                                const std::string& argv0, std::vector<std::string>* tried) {
    const char* env_value = std::getenv(env_key);
    if (env_value && *env_value) {
        if (readable(env_value)) return env_value;
        tried->push_back(std::string(env_key) + "=" + env_value);
    }
    std::vector<std::filesystem::path> roots;
    std::error_code ec;
    const auto cwd = std::filesystem::current_path(ec);
    if (!ec) roots.push_back(cwd);
    const auto exe_dir = std::filesystem::absolute(argv0, ec).parent_path();
    if (!ec && !exe_dir.empty()) roots.push_back(exe_dir);
    if (const char* inst = std::getenv("MEDIASERVO_INSTANCE_DIR"); inst && *inst) {
        roots.insert(roots.begin(), std::filesystem::path(inst));
    }
    const std::vector<std::string> rels = {
        instance_rel,
        std::string("../") + instance_rel,
        std::string("../../") + instance_rel,
        std::string("../../host/") + instance_rel,
        std::string("out/host/") + instance_rel,
    };
    for (const auto& root : roots) {
        for (const auto& rel : rels) {
            const auto candidate = root / rel / name;
            if (readable(candidate)) return candidate.string();
            tried->push_back(candidate.string());
        }
    }
    return {};
}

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
            std::printf("%s\talive=%u\n", info.topic.c_str(), static_cast<unsigned>(info.alive_nodes));
        }
        return 0;
    }

    if (args.token.empty() && args.caps.empty()) {
        std::vector<std::string> tried;
        // Read-capable presets first: Perception (camera/*), Monitor (camera/* + stats/*), Recorder.
        const char* token_names[] = {"ros-vision.token", "agent.token", "recorder.token"};
        for (const char* name : token_names) {
            args.token = discover_credential("MEDIASERVO_LINK_TOKEN", "etc/link", name, argv[0],
                                             &tried);
            if (!args.token.empty()) break;
        }
        if (args.token.empty()) {
            args.caps = discover_credential("MEDIASERVO_LINK_CAPS", "etc/link", "caps.json",
                                            argv[0], &tried);
        }
        if (args.token.empty() && args.caps.empty()) {
            std::fprintf(stderr,
                         "no token/caps found; pass --token/--caps, set MEDIASERVO_LINK_TOKEN, "
                         "or run --list-topics. Tried:\n");
            for (const auto& p : tried) std::fprintf(stderr, "  %s\n", p.c_str());
            std::fprintf(stderr,
                         "hint: host token issue --for-ros <instance>   (or host init <instance>)\n");
            return 2;
        }
    }
    std::fprintf(stderr, "using %s\n",
                 args.caps.empty() ? args.token.c_str() : args.caps.c_str());

    auto bus_result = args.caps.empty() ? mediaservo::link::Bus::attach_file(args.token)
                                        : mediaservo::link::Bus::attach_local(args.caps);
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

        // Checkbox state -> subscriptions. Unchecking closes that stream (join happens in close).
        for (const auto& entry : list.entries()) {
            auto it = tiles.find(entry.name);
            if (entry.checked && it == tiles.end()) {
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
            }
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
        ImGui::BeginChild("tiles", ImVec2(0, 0));
        if (tiles.empty()) {
            ImGui::TextDisabled("check a topic on the left (or wait for a publisher)");
        }
        for (auto& pair : tiles) {
            ImGui::BeginChild(pair.first.c_str(), ImVec2(0, 260), ImGuiChildFlags_Borders);
            pair.second->draw();
            ImGui::EndChild();
        }
        for (const auto& err : errors) {
            ImGui::TextDisabled("%s: %s", err.first.c_str(), err.second.c_str());
        }
        ImGui::EndChild();
        ImGui::End();
        app.end_frame();

        // Deterministic screenshot: capture after a few frames so textures have a frame.
        if (!args.screenshot_out.empty() && ++frames_rendered == 10) {
            auto* renderer = static_cast<SDL_Renderer*>(app.sdl_renderer());
            if (renderer != nullptr) {
                SDL_Surface* raw = SDL_RenderReadPixels(renderer, nullptr);
                SDL_Surface* rgb =
                    raw != nullptr ? SDL_ConvertSurface(raw, SDL_PIXELFORMAT_RGB24) : nullptr;
                if (raw != nullptr) SDL_DestroySurface(raw);
                if (rgb != nullptr) {
                    int w = rgb->w;
                    int h = rgb->h;
                    if (FILE* f = std::fopen(args.screenshot_out.c_str(), "wb")) {
                        std::fprintf(f, "P6\n%d %d\n255\n", w, h);
                        for (int y = 0; y < h; ++y) {
                            std::fwrite(static_cast<const std::uint8_t*>(rgb->pixels) +
                                            static_cast<std::size_t>(y) * rgb->pitch,
                                        1, static_cast<std::size_t>(w) * 3, f);
                        }
                        std::fclose(f);
                        std::fprintf(stderr, "[screenshot] %s %dx%d\n",
                                     args.screenshot_out.c_str(), w, h);
                    } else {
                        std::fprintf(stderr, "[screenshot] cannot open %s\n",
                                     args.screenshot_out.c_str());
                    }
                    SDL_DestroySurface(rgb);
                } else {
                    std::fprintf(stderr, "[screenshot] convert pixels failed: %s\n",
                                 SDL_GetError());
                }
            }
        }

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