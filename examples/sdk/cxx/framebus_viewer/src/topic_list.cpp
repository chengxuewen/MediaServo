#include "topic_list.hpp"

#include "video_plane.hpp"

#include <algorithm>
#include <map>

#include <imgui.h>

#include "mediaservo/link.hpp"

namespace framebus_viewer {

namespace {

std::string base_of(const std::string& topic) {
    const std::size_t slash = topic.rfind('/');
    return slash == std::string::npos ? topic : topic.substr(0, slash);
}

} // namespace

std::size_t TopicList::alive_nodes() const {
    std::size_t total = 0;
    for (const auto& e : entries_) {
        total += e.alive_nodes;
    }
    return total;
}

void TopicList::set_all(bool checked) {
    for (auto& e : entries_) {
        e.checked = checked;
    }
}

void TopicList::refresh(const std::vector<std::string>& preselect, bool check_sources_if_none) {
    std::map<std::string, bool> checked;
    for (const auto& e : entries_) {
        checked[e.name] = e.checked;
    }

    std::vector<TopicEntry> next;
    auto listed = mediaservo::link::list_topics();
    if (listed.has_value()) {
        for (const auto& info : listed.value()) {
            if (info.topic.empty()) continue;
            TopicEntry e;
            e.name = info.topic;
            e.alive_nodes = info.alive_nodes;
            e.wire_major = info.wire_major;
            e.wire_minor = info.wire_minor;
            e.schema = info.schema;
            auto it = checked.find(e.name);
            e.checked = it != checked.end() ? it->second : false;
            next.push_back(std::move(e));
        }
    }

    // Preselected topics stay visible even when no publisher exists yet.
    for (const auto& name : preselect) {
        const bool known = std::any_of(next.begin(), next.end(),
                                       [&](const TopicEntry& e) { return e.name == name; });
        if (!known) {
            TopicEntry e;
            e.name = name;
            e.checked = true;
            next.push_back(std::move(e));
        } else {
            for (auto& e : next) {
                if (e.name == name) e.checked = true;
            }
        }
    }

    std::sort(next.begin(), next.end(),
              [](const TopicEntry& a, const TopicEntry& b) { return a.name < b.name; });

    if (check_sources_if_none) {
        const bool any = std::any_of(next.begin(), next.end(),
                                     [](const TopicEntry& e) { return e.checked; });
        if (!any) {
            // ruling 34: no --topic/--all = canonical source plane `video/raw/<id>`,
            // not the first topic alphabetically (which could be a foreign or telemetry one).
            for (auto& e : next) {
                if (framebus_tools::is_source_topic(e.name)) e.checked = true;
            }
        }
    }
    entries_ = std::move(next);
}

void TopicList::draw(const std::function<void(const std::string&, bool)>& on_toggle) {
    if (!screenshot_) {
        ImGui::TextDisabled("alive: %zu   topics: %zu", alive_nodes(), entries_.size());
        ImGui::Separator();
    }
    std::string last_base;
    for (auto& e : entries_) {
        const std::string base = base_of(e.name);
        if (base != last_base) {
            ImGui::TextDisabled("[%s]", base.c_str());
            last_base = base;
        }
        ImGui::PushID(e.name.c_str());
        bool checked = e.checked;
        if (ImGui::Checkbox(e.name.c_str(), &checked)) {
            e.checked = checked;
            if (on_toggle) on_toggle(e.name, checked);
        }
        if (!screenshot_) {
            ImGui::SameLine();
            if (e.wire_major != 0 || !e.schema.empty()) {
                ImGui::TextDisabled("(alive=%u wire=%u.%u %s)", static_cast<unsigned>(e.alive_nodes),
                                    static_cast<unsigned>(e.wire_major),
                                    static_cast<unsigned>(e.wire_minor), e.schema.c_str());
            } else {
                ImGui::TextDisabled("(%u)", static_cast<unsigned>(e.alive_nodes));
            }
        }
        ImGui::PopID();
    }
}

} // namespace framebus_viewer