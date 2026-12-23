/* MediaServo link C++ header-only binding (signaling + frame bus) — device-side C++ consumption.
 *
 * Thin wrapper over bindings/c/mediaservo-link-c/include/mediaservo/link.h (D247).
 * Lifecycle contract: the C ABI header (link.h, "Lifecycle contract (R2)") is the single source;
 * the RAII translation is:
 *   - SignalSession / Bus / Stream are move-only; the destructor closes automatically (idempotent).
 *   - Default construction = closed (null handle). Calling an API on a closed object returns
 *     Error{INVALID_ARG, "closed"} without touching the C ABI; use operator bool() to test.
 *   - Event / frame trampolines fire on the internal pump thread. Callback objects are owned by the
 *     wrapper and released by close(), which joins that thread first.
 *   - The error channel is Result (not exceptions); misusing value()/error() throws
 *     tl::bad_expected_access<Error>.
 *
 * Single header on purpose: `#include <mediaservo/link.hpp>` is the published contract (the
 * install table and every reference page cite this path), so it stays one file even past the
 * usual module-size threshold.
 */
#ifndef MEDIASERVO_LINK_HPP
#define MEDIASERVO_LINK_HPP

#include <atomic>
#include <cstddef>
#include <cstdint>
#include <list>
#include <functional>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <mediaservo/common.h>
#include <mediaservo/detail/result.hpp>
#include <mediaservo/link.h>

namespace mediaservo {
namespace link {

using mediaservo::Error;
using mediaservo::Result;

/// Frame-size cap of the bus, mirroring `MAX_FRAME_BYTES` in
/// crates/mediaservo-link/src/bus/framebus.rs: the publish side rejects anything larger, so this
/// is also the right capacity for Stream::recv() / Stream::recv_into().
constexpr std::size_t kMaxFrameBytes = 4u * 1024u * 1024u;

namespace detail {

/// Build an error from the C ABI last_error (call after a C API returns <0).
inline Error make_error(int code) {
    char buf[512];
    mediaservo_link_last_error(buf, sizeof(buf));
    return Error{code, std::string(buf)};
}

/// Misuse of a closed wrapper object. Deliberately distinct from MEDIASERVO_LINK_ERR_CLOSED,
/// which reports a runtime shutdown of the peer/stream.
inline Error closed_error() {
    return Error{MEDIASERVO_LINK_ERR_INVALID_ARG, "closed"};
}

/// Handle reclaimers: the C close entry points, so RAII and the explicit close() cannot diverge.
struct SignalDeleter {
    void operator()(mediaservo_link_signal_t *h) const noexcept {
        (void)mediaservo_link_signal_close(h);
    }
};

struct BusDeleter {
    void operator()(mediaservo_link_bus_t *h) const noexcept {
        (void)mediaservo_link_bus_close(h);
    }
};

struct StreamDeleter {
    void operator()(mediaservo_link_stream_t *h) const noexcept {
        (void)mediaservo_link_stream_close(h);
    }
};

} // namespace detail

/// SDK version (MAJOR.MINOR.PATCH).
inline Result<std::string> version() {
    char buf[64];
    int rc = mediaservo_link_version(buf, sizeof(buf));
    if (rc != MEDIASERVO_OK) {
        return Result<std::string>(tl::unexpect, detail::make_error(rc));
    }
    return Result<std::string>(std::string(buf));
}

class Stream; // frame-stream handle, defined after Bus
/// Signaling configuration (mirrors mediaservo_link_signal_config_t).
struct SignalConfig {
    std::string url;
    std::string jwt;
    std::string identity_dir;
    std::string room;
    /// MEDIASERVO_LINK_ROLE_* spelling (Role::Host → "Host", Role::Remote → "Client" via
    /// role_name()); empty string = Host.
    std::string role;
};

/// Signaling role, mirroring the accepted `SignalConfig::role` spellings.
enum class Role : std::uint8_t { Host, Remote };

/// C-side spelling for `SignalConfig::role`.
inline const char *role_name(Role role) noexcept {
    return role == Role::Remote ? MEDIASERVO_LINK_ROLE_CLIENT : MEDIASERVO_LINK_ROLE_HOST;
}

/// Signaling session (move-only RAII; the destructor closes automatically; default construction =
/// closed).
class SignalSession {
public:
    /// Connect signaling and create the session (blocking; returns an error on failure, throws
    /// nothing).
    static Result<SignalSession> connect(const SignalConfig &cfg);

    /// Default construction = closed session.
    SignalSession() noexcept = default;
    ~SignalSession() {
        (void)close();
    }

    SignalSession(const SignalSession &) = delete;
    SignalSession &operator=(const SignalSession &) = delete;
    SignalSession(SignalSession &&) = default;
    SignalSession &operator=(SignalSession &&) = default;

    /// Whether a valid session is held.
    explicit operator bool() const noexcept {
        return h_ != nullptr;
    }

    /// Send one signaling message (JSON; the SignalingMessage type tag is snake_case).
    Result<void> send(const std::string &json) {
        if (!h_)
            return Result<void>(tl::unexpect, detail::closed_error());
        int rc = mediaservo_link_signal_send(h_.get(), json.c_str(), json.size());
        if (rc != MEDIASERVO_OK) {
            return Result<void>(tl::unexpect, detail::make_error(rc));
        }
        return Result<void>();
    }

    /// Register the event callback (any time after connect; re-registration replaces; the callback
    /// fires on the internal pump thread). The event string is valid only inside the callback
    /// (copy it to keep it); calling any method on this object from within the callback is
    /// forbidden. Returns an error when the C side refuses (closed session, internal lock or
    /// pump-spawn failure).
    Result<void> on_event(std::function<void(const std::string &)> cb) {
        if (!h_)
            return Result<void>(tl::unexpect, detail::closed_error());
        // std::list: insertion never invalidates references to existing elements, so the pointer
        // handed to the C side stays valid for the life of this session. Do not switch this to a
        // contiguous container (vector/deque) — a reallocation would dangle the C-side pointer.
        cbs_.emplace_back(std::move(cb));
        int rc =
            mediaservo_link_signal_on_event(h_.get(), &SignalSession::trampoline, &cbs_.back());
        if (rc != MEDIASERVO_OK) {
            // Deliberately NOT popped: the C side stores the callback before the pump step can
            // fail, so removing it here would leave a dangling pointer. It is released at close();
            // a caller that retries a permanently failing registration grows this list by one entry
            // per attempt (bounded by the retry count, not unbounded).
            return Result<void>(tl::unexpect, detail::make_error(rc));
        }
        return Result<void>();
    }

    /// Close the session and release the handle (idempotent; callback objects are freed only after
    /// the C side has joined the event pump).
    Result<void> close() noexcept {
        if (!h_)
            return Result<void>();
        int rc = mediaservo_link_signal_close(h_.release());
        cbs_.clear();
        if (rc != MEDIASERVO_OK) {
            return Result<void>(tl::unexpect, detail::make_error(rc));
        }
        return Result<void>();
    }

private:
    explicit SignalSession(mediaservo_link_signal_t *h) : h_(h) {}
    static void trampoline(mediaservo_link_signal_t *, const char *event_json, void *user) {
        (*static_cast<std::function<void(const std::string &)> *>(user))(std::string(event_json));
    }

    std::unique_ptr<mediaservo_link_signal_t, detail::SignalDeleter> h_;
    std::list<std::function<void(const std::string &)>> cbs_;
};

// Factories are defined out of line: `Result<Self>` is instantiated by tl::expected, which
// inspects the value type — an in-class body would see this class as still incomplete.
inline Result<SignalSession> SignalSession::connect(const SignalConfig &cfg) {
    mediaservo_link_signal_config_t c = MEDIASERVO_LINK_SIGNAL_CONFIG_DEFAULT;
    c.url = cfg.url.empty() ? nullptr : cfg.url.c_str();
    c.jwt = cfg.jwt.empty() ? nullptr : cfg.jwt.c_str();
    c.identity_dir = cfg.identity_dir.empty() ? nullptr : cfg.identity_dir.c_str();
    c.room = cfg.room.empty() ? nullptr : cfg.room.c_str();
    c.role = cfg.role.empty() ? nullptr : cfg.role.c_str();

    mediaservo_link_signal_t *h = nullptr;
    int rc = mediaservo_link_signal_connect(&c, &h);
    if (rc != MEDIASERVO_OK) {
        return Result<SignalSession>(tl::unexpect, detail::make_error(rc));
    }
    return Result<SignalSession>(SignalSession(h));
}

/// Frame bus (move-only RAII; the destructor closes automatically).
class Bus {
public:
    /// Attach the frame bus (signature verification + ACL + iceoryx2 node, blocking). endpoint is
    /// reserved for Phase 1 (an empty string is fine).
    static Result<Bus> attach(const std::string &endpoint, const std::string &token_pem,
                              const std::string &vk_pem);

    /// Attach from a self-describing MSTK token file (verifying key embedded).
    static Result<Bus> attach_file(const std::string &token_path);

    /// Local read-only observer from caps.json (open_subscribe + wire_versions; no token, no
    /// publish).
    static Result<Bus> attach_local(const std::string &caps_path);

    /// Credential-free read-only observer (link-open-subscribe): subscribe to `topics` with no
    /// token, no caps.json and no socket. Every topic must fall inside the Monitor preset
    /// (video/*, telemetry/* or diag/log/*); anything else fails with MEDIASERVO_LINK_ERR_ACL_DENIED.
    /// An empty list is MEDIASERVO_LINK_ERR_INVALID_ARG. Read-only and cooperative: depends on
    /// same-host iceoryx2 SHM access and performs no peer UID check.
    static Result<Bus> attach_open(const std::vector<std::string> &topics);

    /// Local auth endpoint: request a short-lived token, verify with the pinned trusted_vk_path,
    /// attach.
    static Result<Bus> attach_auth(const std::string &endpoint, const std::string &role,
                                   const std::string &trusted_vk_path);

    /// Default construction = closed bus.
    Bus() noexcept = default;
    ~Bus() {
        (void)close();
    }

    Bus(const Bus &) = delete;
    Bus &operator=(const Bus &) = delete;
    Bus(Bus &&) = default;
    Bus &operator=(Bus &&) = default;

    /// Whether a valid bus is held.
    explicit operator bool() const noexcept {
        return h_ != nullptr;
    }

    /// Negotiated wire major (0 = v0, 1 = v1; missing token claim = 0). A credential-free
    /// `attach_open` bus reports the capability ceiling (`MEDIASERVO_LINK_WIRE_MAJOR_MAX`);
    /// read each frame's `meta.version` for the actual version.
    std::uint8_t wire_major() const noexcept {
        if (!h_)
            return 0;
        std::uint8_t v = 0;
        return mediaservo_link_bus_wire_major(h_.get(), &v) == MEDIASERVO_OK ? v : 0;
    }

    /// Publish one frame from an owning buffer (ACL check + SHM loan + send, blocking).
    Result<void> publish(const std::string &topic, const std::vector<std::uint8_t> &payload,
                         const mediaservo_frame_meta_t &meta) {
        return publish(topic, payload.empty() ? nullptr : payload.data(), payload.size(), meta);
    }

    /// Publish one frame from caller memory — no copy into an intermediate buffer. `data` may be
    /// NULL if and only if `len == 0`.
    Result<void> publish(const std::string &topic, const void *data, std::size_t len,
                         const mediaservo_frame_meta_t &meta) {
        if (!h_)
            return Result<void>(tl::unexpect, detail::closed_error());
        int rc = mediaservo_link_bus_publish(h_.get(), topic.c_str(),
                                             static_cast<const std::uint8_t *>(data), len, &meta);
        if (rc != MEDIASERVO_OK) {
            return Result<void>(tl::unexpect, detail::make_error(rc));
        }
        return Result<void>();
    }

    /// Subscribe to a topic and create a frame stream (blocking).
    Result<Stream> subscribe(const std::string &topic);

    /// Close the frame bus and release the handle (idempotent; shuts down all streams, stream recv
    /// returns CLOSED).
    Result<void> close() noexcept {
        if (!h_)
            return Result<void>();
        int rc = mediaservo_link_bus_close(h_.release());
        if (rc != MEDIASERVO_OK) {
            return Result<void>(tl::unexpect, detail::make_error(rc));
        }
        return Result<void>();
    }

private:
    explicit Bus(mediaservo_link_bus_t *h) : h_(h) {}

    std::unique_ptr<mediaservo_link_bus_t, detail::BusDeleter> h_;
};

inline Result<Bus> Bus::attach(const std::string &endpoint, const std::string &token_pem,
                               const std::string &vk_pem) {
    mediaservo_link_bus_t *b = nullptr;
    int rc = mediaservo_link_bus_attach(endpoint.c_str(), token_pem.c_str(), vk_pem.c_str(), &b);
    if (rc != MEDIASERVO_OK) {
        return Result<Bus>(tl::unexpect, detail::make_error(rc));
    }
    return Result<Bus>(Bus(b));
}

inline Result<Bus> Bus::attach_file(const std::string &token_path) {
    mediaservo_link_bus_t *b = nullptr;
    int rc = mediaservo_link_bus_attach_file(token_path.c_str(), &b);
    if (rc != MEDIASERVO_OK) {
        return Result<Bus>(tl::unexpect, detail::make_error(rc));
    }
    return Result<Bus>(Bus(b));
}

inline Result<Bus> Bus::attach_local(const std::string &caps_path) {
    mediaservo_link_bus_t *b = nullptr;
    int rc = mediaservo_link_bus_attach_local(caps_path.c_str(), &b);
    if (rc != MEDIASERVO_OK) {
        return Result<Bus>(tl::unexpect, detail::make_error(rc));
    }
    return Result<Bus>(Bus(b));
}

inline Result<Bus> Bus::attach_open(const std::vector<std::string> &topics) {
    std::vector<const char *> ptrs;
    ptrs.reserve(topics.size());
    for (const auto &t : topics)
        ptrs.push_back(t.c_str());
    mediaservo_link_bus_t *b = nullptr;
    int rc = mediaservo_link_bus_attach_open(ptrs.data(), ptrs.size(), &b);
    if (rc != MEDIASERVO_OK) {
        return Result<Bus>(tl::unexpect, detail::make_error(rc));
    }
    return Result<Bus>(Bus(b));
}

inline Result<Bus> Bus::attach_auth(const std::string &endpoint, const std::string &role,
                                    const std::string &trusted_vk_path) {
    mediaservo_link_bus_t *b = nullptr;
    int rc = mediaservo_link_bus_attach_auth(endpoint.c_str(), role.c_str(),
                                             trusted_vk_path.c_str(), &b);
    if (rc != MEDIASERVO_OK) {
        return Result<Bus>(tl::unexpect, detail::make_error(rc));
    }
    return Result<Bus>(Bus(b));
}

/// One topic discovered on the frame bus (alive_nodes counts all connected nodes in iceoryx2
/// 0.9.3; publisher/subscriber counts require a read-only probe).
struct TopicInfo {
    std::string topic;
    std::uint32_t alive_nodes = 0;
    std::uint8_t wire_major = 0;
    std::uint8_t wire_minor = 0;
    std::string schema;
    std::vector<std::pair<std::string, std::string>> attributes;
};

namespace detail {
inline void topic_info_trampoline(const mediaservo_topic_info_t *info, void *user) {
    auto *out = static_cast<std::vector<TopicInfo> *>(user);
    TopicInfo t;
    t.topic = info->topic ? info->topic : "";
    t.alive_nodes = info->alive_nodes;
    t.wire_major = info->wire_major;
    t.wire_minor = info->wire_minor;
    t.schema = info->schema ? info->schema : "";
    if (info->attributes) {
        std::string raw(info->attributes);
        std::size_t pos = 0;
        while (pos < raw.size()) {
            auto end = raw.find(';', pos);
            auto item = raw.substr(pos, end == std::string::npos ? std::string::npos : end - pos);
            auto eq = item.find('=');
            if (eq != std::string::npos) {
                t.attributes.emplace_back(item.substr(0, eq), item.substr(eq + 1));
            }
            if (end == std::string::npos) break;
            pos = end + 1;
        }
    }
    out->push_back(std::move(t));
}
} // namespace detail

/// Enumerate PublishSubscribe services (no attach/token required).
inline Result<std::vector<TopicInfo>> list_topics() {
    std::vector<TopicInfo> out;
    int rc = mediaservo_link_list_topics_info(&detail::topic_info_trampoline, &out);
    if (rc != MEDIASERVO_OK) {
        return Result<std::vector<TopicInfo>>(tl::unexpect, detail::make_error(rc));
    }
    return Result<std::vector<TopicInfo>>(std::move(out));
}

/// One frame (metadata + payload copy).
struct Frame {
    mediaservo_frame_meta_t meta{};
    std::vector<std::uint8_t> data;
};

/// Borrowed frame view (never owning). Lifetime depends on the producer:
///   - from Stream::on_frame: valid only inside the callback;
///   - from Stream::recv_into: borrows the caller's buffer, valid until that buffer is reused or
///     freed (the stream does not copy it).
struct FrameView {
    mediaservo_frame_meta_t meta;
    const std::uint8_t *data;
    std::size_t len;
};

/// Frame stream (move-only RAII; the destructor closes automatically).
class Stream {
public:
    /// Default construction = closed stream.
    Stream() noexcept = default;
    ~Stream() {
        (void)close();
    }

    Stream(const Stream &) = delete;
    Stream &operator=(const Stream &) = delete;
    Stream(Stream &&) = default;
    Stream &operator=(Stream &&) = default;

    /// Whether a valid stream is held.
    explicit operator bool() const noexcept {
        return h_ != nullptr;
    }

    /// Blocking frame fetch (metadata + payload copy into the returned Frame).
    Result<Frame> recv() {
        if (!h_)
            return Result<Frame>(tl::unexpect, detail::closed_error());
        // One buffer, allocated once, never zero-initialised (POD array): no per-frame allocation.
        if (!buf_)
            buf_.reset(new std::uint8_t[kMaxFrameBytes]);
        Frame frame;
        std::size_t len = 0;
        int rc = mediaservo_link_bus_recv(h_.get(), &frame.meta, buf_.get(), kMaxFrameBytes, &len);
        if (rc != MEDIASERVO_OK) {
            return Result<Frame>(tl::unexpect, detail::make_error(rc));
        }
        frame.data.assign(buf_.get(), buf_.get() + len);
        return Result<Frame>(std::move(frame));
    }

    /// Blocking zero-copy fetch: the payload lands directly in `dst` and the returned view borrows
    /// it. Pass `cap = kMaxFrameBytes`; a smaller `cap` silently truncates (the C ABI reports the
    /// bytes copied, not the frame size). After shutdown → CLOSED.
    Result<FrameView> recv_into(std::uint8_t *dst, std::size_t cap) {
        if (!h_)
            return Result<FrameView>(tl::unexpect, detail::closed_error());
        FrameView view{};
        std::size_t len = 0;
        int rc = mediaservo_link_bus_recv(h_.get(), &view.meta, dst, cap, &len);
        if (rc != MEDIASERVO_OK) {
            return Result<FrameView>(tl::unexpect, detail::make_error(rc));
        }
        view.data = dst;
        view.len = len;
        return Result<FrameView>(view);
    }

    /// Register a frame callback (pump thread; `data` borrowed, valid only inside the callback).
    /// Re-registration replaces the callback; old callback objects are freed on close.
    /// Callback exceptions never cross the C ABI; three consecutive exceptions stop the stream
    /// (ruling 12).
    Result<void> on_frame(std::function<void(const FrameView &)> fn) {
        if (!h_)
            return Result<void>(tl::unexpect, detail::closed_error());
        // Same reference-stability requirement as SignalSession::on_event (std::list, not vector).
        cbs_.emplace_back();
        cbs_.back().fn = std::move(fn);
        int rc = mediaservo_link_stream_on_frame(h_.get(), &Stream::trampoline, &cbs_.back());
        if (rc != MEDIASERVO_OK) {
            cbs_.pop_back();
            return Result<void>(tl::unexpect, detail::make_error(rc));
        }
        return Result<void>();
    }

    /// Total callback exceptions swallowed so far (visible for logging; ruling 12).
    unsigned callback_errors() const noexcept {
        unsigned n = 0;
        for (const auto &cb : cbs_)
            n += cb.errors.load();
        return n;
    }

    /// Close the frame stream and release the handle (idempotent; wakes a blocked recv so it
    /// returns CLOSED).
    Result<void> close() noexcept {
        if (!h_)
            return Result<void>();
        int rc = mediaservo_link_stream_close(h_.release());
        cbs_.clear();
        if (rc != MEDIASERVO_OK) {
            return Result<void>(tl::unexpect, detail::make_error(rc));
        }
        return Result<void>();
    }

private:
    friend class Bus;
    explicit Stream(mediaservo_link_stream_t *h) : h_(h) {}

    /// Callback state. std::atomic is not movable, so the move constructor is hand-written to keep
    /// std::list<FrameCb> usable (MoveInsertable is required by emplace_back).
    struct FrameCb {
        FrameCb() = default;
        FrameCb(const FrameCb &) = delete;
        FrameCb &operator=(const FrameCb &) = delete;
        FrameCb(FrameCb &&other) noexcept
            : fn(std::move(other.fn)), consecutive(other.consecutive.load()),
              errors(other.errors.load()) {}

        std::function<void(const FrameView &)> fn;
        std::atomic<unsigned> consecutive{0};
        std::atomic<unsigned> errors{0};
    };

    static void trampoline(mediaservo_link_stream_t *st, const mediaservo_frame_meta_t *meta,
                           const std::uint8_t *data, std::size_t len, void *user) {
        auto *cb = static_cast<FrameCb *>(user);
        try {
            FrameView view{*meta, data, len};
            cb->fn(view);
            cb->consecutive.store(0);
        } catch (...) {
            // Never let an exception cross the FFI boundary. Three consecutive callback errors stop
            // the stream (ruling 12); the C ABI permits this one self-stop call from the pump.
            cb->errors.fetch_add(1);
            if (cb->consecutive.fetch_add(1) + 1 >= 3) {
                (void)mediaservo_link_stream_on_frame(st, nullptr, nullptr);
            }
        }
    }

    std::unique_ptr<mediaservo_link_stream_t, detail::StreamDeleter> h_;
    /// Reused recv buffer for recv() (kMaxFrameBytes, allocated on first use).
    std::unique_ptr<std::uint8_t[]> buf_;
    /// Callback state lives until close (the pump thread may still be executing one).
    std::list<FrameCb> cbs_;
};

inline Result<Stream> Bus::subscribe(const std::string &topic) {
    if (!h_)
        return Result<Stream>(tl::unexpect, detail::closed_error());
    mediaservo_link_stream_t *st = nullptr;
    int rc = mediaservo_link_bus_subscribe(h_.get(), topic.c_str(), &st);
    if (rc != MEDIASERVO_OK) {
        return Result<Stream>(tl::unexpect, detail::make_error(rc));
    }
    return Result<Stream>(Stream(st));
}

} // namespace link
} // namespace mediaservo

#endif /* MEDIASERVO_LINK_HPP */