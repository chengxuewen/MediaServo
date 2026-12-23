/* Live topic list for the FrameBus viewer: list_topics + checkbox state preservation. */
#ifndef MEDIASERVO_FRAMEBUS_VIEWER_TOPIC_LIST_HPP
#define MEDIASERVO_FRAMEBUS_VIEWER_TOPIC_LIST_HPP

#include <cstdint>
#include <functional>
#include <string>
#include <vector>

namespace framebus_viewer {

struct TopicEntry {
    std::string name;
    std::uint32_t alive_nodes = 0;
    std::uint8_t wire_major = 0;
    std::uint8_t wire_minor = 0;
    std::string schema;
    bool checked = false;
};

class TopicList {
public:
    /// Re-enumerate topics; checkbox state is preserved by name. Unknown names from `preselect`
    /// are kept (a publisher may start after the viewer).
    void refresh(const std::vector<std::string>& preselect, bool check_sources_if_none);

    /// Draw the list; on_toggle(name, checked) fires when a checkbox changes.
    void draw(const std::function<void(const std::string&, bool)>& on_toggle);

    /// Check/uncheck every entry (viewer All/None buttons and `--all`).
    void set_all(bool checked);

    /// Deterministic screenshot mode: hide live counts that change every frame.
    void set_screenshot(bool on) { screenshot_ = on; }

    const std::vector<TopicEntry>& entries() const { return entries_; }
    std::size_t alive_nodes() const;

private:
    std::vector<TopicEntry> entries_;
    bool screenshot_ = false;
};

} // namespace framebus_viewer

#endif /* MEDIASERVO_FRAMEBUS_VIEWER_TOPIC_LIST_HPP */