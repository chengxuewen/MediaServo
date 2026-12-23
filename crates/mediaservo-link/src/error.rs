//! link IPC error types.

/// What the topic-denial probe found about the topic the caller asked for.
///
/// Probe outcomes are never folded together (adjudication 13=A): "does not exist",
/// "exists but configured differently", and "probe failed" are different facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopicLive {
    /// The topic service exists and has this many publishers (0 = nobody is publishing yet).
    Publishers(usize),
    /// No service under that name.
    Absent,
    /// A service exists but was created with incompatible settings (e.g. an older build).
    Incompatible(String),
    /// The probe could not determine the topic state (e.g. transient bus churn); no claim is made.
    Unavailable(String),
}

impl std::fmt::Display for TopicLive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Publishers(n) => write!(f, "{n} publisher(s)"),
            Self::Absent => f.write_str("no such topic"),
            Self::Incompatible(why) => {
                write!(f, "exists but is configured incompatibly ({why}; possibly an older build)")
            }
            Self::Unavailable(why) => write!(f, "probe unavailable ({why})"),
        }
    }
}

/// Render the denial message once, so every surface (Rust, C `last_error`, Python) reads the same.
fn acl_denied_message(
    topic: &str,
    role: &str,
    allowed: &[String],
    live: &Option<TopicLive>,
) -> String {
    let mut msg = format!("acl denied: {topic} (role {role})");
    if allowed.is_empty() {
        msg.push_str("; this role may not publish or subscribe anything");
    } else {
        msg.push_str(&format!("; allowed: {}", allowed.join(", ")));
    }
    if let Some(live) = live {
        msg.push_str(&format!("; topic is {live}"));
    }
    if let Some(hint) = migration_hint(topic) {
        msg.push_str(&format!("; did you mean {hint}?"));
    }
    msg
}

/// Migration-window rename hint: old `camera/…` and `video/…` names map to the new tree.
///
/// Side-aware by construction: the hint only proposes the *read* name, because the
/// caller's role already tells which side it is on and a wrong hint is worse than none.
/// **Expires with the migration** — delete this function once the window closes
/// (a stale hint sends people to a name that no longer exists).
fn migration_hint(topic: &str) -> Option<String> {
    if let Some(rest) = topic.strip_prefix("camera/") {
        return Some(format!("video/raw/{rest}"));
    }
    if let Some(rest) = topic.strip_prefix("video/raw/v1/") {
        return Some(format!("video/raw/{rest}"));
    }
    // Old `video/<id>` meant "processed frame"; the raw tree now owns the prefix.
    if topic.starts_with("video/")
        && !topic.starts_with("video/raw/")
        && !topic.starts_with("video/proc/")
    {
        let rest = topic.strip_prefix("video/").unwrap_or_default();
        return Some(format!("video/proc/{rest}"));
    }
    None
}

/// link IPC error.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LinkError {
    /// attach failed (node creation / signature verify / registration).
    #[error("attach failed: {0}")]
    Attach(String),

    /// ACL denied (unauthorized publish/subscribe).
    ///
    /// Carries the diagnosis a caller needs to fix the call instead of guessing:
    /// its own role, the patterns it *is* allowed, and — on token-bearing paths only —
    /// a typed `live` answer about the topic (see [`TopicLive`]).
    /// `attach_open` denials leave `live` as `None`: that path rejects a *name-family*
    /// mismatch before any iceoryx2 node exists, so it cannot probe without creating
    /// resources (adjudication 14=A).
    #[error("{}", acl_denied_message(topic, role, allowed, live))]
    AclDenied { topic: String, role: String, allowed: Vec<String>, live: Option<TopicLive> },

    /// single-publisher conflict (D239): topic already has a publisher.
    #[error("topic already has a publisher: {topic}")]
    TopicConflict { topic: String },

    /// Token/caps or service-attribute wire version mismatch.
    #[error(
        "version mismatch on {topic}: required wire.major={required}, available={available:?}, schema={schema}; refresh a stale token with `msrtc-host token renew <dir>`"
    )]
    VersionMismatch { topic: String, required: u8, available: Vec<u8>, schema: String },

    /// A topic service exists without the catalog-required attributes.
    #[error(
        "topic {topic} is missing required service attributes {missing:?}; recreate the service with current MediaServo (same topic name cannot mix old/new wire formats)"
    )]
    MissingAttributes { topic: String, missing: Vec<String> },

    /// Frame extension minor is newer than this SDK supports and requires an unknown extension.
    #[error("unsupported frame wire_minor {minor} (this SDK supports up to {max})")]
    UnsupportedMinor { minor: u8, max: u8 },

    /// Frame extension flags contain reserved bits.
    #[error("unsupported frame flags 0x{flags:08x}: reserved flag bits must be zero")]
    UnsupportedFlags { flags: u32 },

    /// capability token invalid (verify failed / expired / malformed).
    #[error("token invalid: {0}")]
    Token(String),

    /// Registry operation failed.
    #[error("registry error: {0}")]
    Registry(String),

    /// frame bus operation failed (loan/send/subscribe etc.).
    #[error("bus error: {0}")]
    Bus(String),

    /// signaling error (WS connect/auth/send-recv).
    #[error("signal error: {0}")]
    Signal(String),

    /// device enrolled, awaiting admin approval (device-enroll manual mode, `DeviceAuthPending` reply).
    #[error("device enroll pending: {device_id}")]
    EnrollPending { device_id: String },

    /// Closed.
    #[error("closed")]
    Closed,
}
