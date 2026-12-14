// link_discovery.hpp — bus credential discovery shared by the FrameBus debug tools
// (T2 framebus_viewer, T0 framebus_stats, T1 framebus_top). One cascade, one
// message: MEDIASERVO_LINK_TOKEN/CAPS env -> MEDIASERVO_INSTANCE_DIR -> cwd ->
// the executable's directory, each tried with the relative instance roots a
// deployed host tree uses (../../host/etc/link, out/host/etc/link).
//
// Header-only on purpose: the SDK ships the sources, and the three tools must
// agree on "which token did we pick" — a divergent copy is how a debug tool
// silently reads another instance's bus. C++11 on purpose (framebus_stats.cpp is
// documented as C++11-compilable): POSIX stat, no <filesystem>.
#pragma once

#include <sys/stat.h>

#include <cstdlib>
#include <string>
#include <vector>

namespace framebus_tools {

inline bool credential_readable(const std::string& path) {
    struct stat st {};
    return ::stat(path.c_str(), &st) == 0 && S_ISREG(st.st_mode);
}

// Directory part of argv0 ("" -> "."), so a PATH-resolved invocation still works.
inline std::string executable_dir(const std::string& argv0) {
    const auto slash = argv0.find_last_of('/');
    if (slash == std::string::npos) return ".";
    if (slash == 0) return "/";
    return argv0.substr(0, slash);
}

// Returns the first readable candidate, appending every attempt to *tried so the
// caller can print the full search path on failure. Empty string = not found.
inline std::string discover_credential(const char* env_key, const char* instance_rel, const char* name,
                                       const std::string& argv0, std::vector<std::string>* tried) {
    const char* env_value = std::getenv(env_key);
    if (env_value != nullptr && *env_value != '\0') {
        if (credential_readable(env_value)) return env_value;
        tried->push_back(std::string(env_key) + "=" + env_value);
    }
    std::vector<std::string> roots;
    const char* inst = std::getenv("MEDIASERVO_INSTANCE_DIR");
    if (inst != nullptr && *inst != '\0') roots.push_back(inst);
    roots.push_back(".");
    const std::string exe_dir = executable_dir(argv0);
    if (exe_dir != ".") roots.push_back(exe_dir);
    const std::vector<std::string> rels = {
        instance_rel,
        std::string("../") + instance_rel,
        std::string("../../") + instance_rel,
        std::string("../../host/") + instance_rel,
        std::string("out/host/") + instance_rel,
    };
    for (const auto& root : roots) {
        for (const auto& rel : rels) {
            const std::string candidate = root + "/" + rel + "/" + name;
            if (credential_readable(candidate)) return candidate;
            tried->push_back(candidate);
        }
    }
    return {};
}

struct BusCredential {
    std::string token;
    std::string caps;

    bool empty() const { return token.empty() && caps.empty(); }
};

// Read-capable presets first: Monitor (video/* + telemetry/* + diag/log/*) is the debug tools' best
// default (ros-vision is a publisher role whose subscribe is video/raw/* only), then the
// Perception and Recorder tokens; caps.json is the fallback when no token is readable.
inline BusCredential discover_bus_credential(const std::string& argv0, std::vector<std::string>* tried) {
    BusCredential cred;
    for (const char* name : {"agent.token", "ros-vision.token", "recorder.token"}) {
        cred.token = discover_credential("MEDIASERVO_LINK_TOKEN", "etc/link", name, argv0, tried);
        if (!cred.token.empty()) return cred;
    }
    cred.caps = discover_credential("MEDIASERVO_LINK_CAPS", "etc/link", "caps.json", argv0, tried);
    return cred;
}

} // namespace framebus_tools