//! Single source of truth for FrameBus topic names, schemas, wire versions and service attributes.
//!
//! Every FrameBus publisher/subscriber resolves its topic through [`spec`]; business code must
//! build topic names with the helpers here instead of scattering string literals.

use crate::frame::FrameMeta;

pub const VIDEO_RAW_PREFIX: &str = "video/raw/";
pub const VIDEO_PROC_PREFIX: &str = "video/proc/";
pub const VISION_PREFIX: &str = "vision/";
pub const TELEMETRY_VIDEO_PREFIX: &str = "telemetry/video/";
pub const TELEMETRY_STREAM_PREFIX: &str = "telemetry/stream/";
pub const DIAG_LOG_PREFIX: &str = "diag/log/";
pub const TELEMETRY_SERVER_PREFIX: &str = "telemetry/server/";
pub const DIAG_LOG_SERVER: &str = "diag/log/server";
pub const CONTROL_CMD: &str = "control/cmd";
pub const CONTROL_ACK: &str = "control/ack";
pub const CONTROL_TELEMETRY: &str = "control/telemetry";
pub const DIAG_ROOM_PREFIX: &str = "diag/room/";

/// Canonical pixel wire major/minor and schema.
pub const PIXEL_WIRE_MAJOR: u8 = 1;
pub const PIXEL_WIRE_MINOR: u8 = 1;
pub const PIXEL_SCHEMA: &str = "video.msf1.packed";
pub const PIXEL_FORMATS: &str = "i420";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopicClass {
    VideoRaw,
    VideoProc,
    Vision,
    TelemetryVideo,
    TelemetryStream,
    Control,
    DiagLog,
    Status,
    TelemetryServer,
    DiagRoom,
}

impl TopicClass {
    pub fn is_pixel(self) -> bool {
        matches!(self, Self::VideoRaw | Self::VideoProc)
    }

    pub fn topic_class(self) -> &'static str {
        match self {
            Self::VideoRaw => "video.raw",
            Self::VideoProc => "video.proc",
            Self::Vision => "vision",
            Self::TelemetryVideo => "telemetry.video",
            Self::TelemetryStream => "telemetry.stream",
            Self::Control => "control",
            Self::DiagLog => "diag.log",
            Self::Status => "status",
            Self::TelemetryServer => "telemetry.server",
            Self::DiagRoom => "diag.room",
        }
    }

    pub fn schema(self) -> &'static str {
        match self {
            Self::VideoRaw | Self::VideoProc => PIXEL_SCHEMA,
            Self::Vision => "json.vision.v1",
            Self::TelemetryVideo => "json.telemetry.video.v1",
            Self::TelemetryStream => "json.telemetry.stream.v1",
            Self::Control => "json.control.v1",
            Self::DiagLog => "json.diag.log.v1",
            Self::Status => "json.status.v1",
            Self::TelemetryServer => "json.telemetry.server.v1",
            Self::DiagRoom => "json.diag.room.v1",
        }
    }
}

/// Resolved catalog entry for a concrete topic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicSpec {
    pub class: TopicClass,
    pub schema: &'static str,
    pub wire_major: u8,
    pub wire_minor: u8,
    pub formats: &'static str,
    pub topic_class: &'static str,
}

impl TopicSpec {
    /// Whether the token/caps `wire_versions` capability gate applies (pixel topics only).
    pub fn requires_wire_capability(&self) -> bool {
        self.class.is_pixel()
    }

    pub fn is_pixel(&self) -> bool {
        self.class.is_pixel()
    }

    /// Stable layout/type hash for the service attributes (FNV-1a over schema + class + formats).
    pub fn layout_hash(&self) -> String {
        let mut hash = 0xcbf29ce484222325u64;
        for part in [self.schema, self.topic_class, self.formats] {
            for b in part.as_bytes() {
                hash ^= u64::from(*b);
                hash = hash.wrapping_mul(0x100000001b3);
            }
            hash ^= 0xff;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        format!("{hash:016x}")
    }

    /// Ordered service attributes written/verified by FrameBus for this topic.
    pub fn attributes(&self) -> Vec<(&'static str, String)> {
        vec![
            ("wire.major", self.wire_major.to_string()),
            ("wire.minor", self.wire_minor.to_string()),
            ("wire.schema", self.schema.to_string()),
            ("layout_hash", self.layout_hash()),
            ("formats", self.formats.to_string()),
            ("topic.class", self.topic_class.to_string()),
        ]
    }
}

fn non_empty_suffix<'a>(topic: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = topic.strip_prefix(prefix)?;
    if rest.is_empty() || rest.starts_with('/') || rest.ends_with('/') {
        return None;
    }
    Some(rest)
}

/// Resolve a concrete canonical topic name. Returns `None` for legacy/unknown names.
pub fn spec(topic: &str) -> Option<TopicSpec> {
    let class = if non_empty_suffix(topic, VIDEO_RAW_PREFIX).is_some() {
        // `video/raw/v1/<id>` was the old dialect alias; it is not a canonical topic.
        if topic.starts_with("video/raw/v1/") {
            return None;
        }
        TopicClass::VideoRaw
    } else if non_empty_suffix(topic, VIDEO_PROC_PREFIX).is_some() {
        TopicClass::VideoProc
    } else if non_empty_suffix(topic, VISION_PREFIX).is_some() {
        TopicClass::Vision
    } else if non_empty_suffix(topic, TELEMETRY_VIDEO_PREFIX).is_some() {
        TopicClass::TelemetryVideo
    } else if non_empty_suffix(topic, TELEMETRY_STREAM_PREFIX).is_some() {
        TopicClass::TelemetryStream
    } else if topic == CONTROL_CMD || topic == CONTROL_ACK || topic == CONTROL_TELEMETRY {
        TopicClass::Control
    } else if non_empty_suffix(topic, DIAG_LOG_PREFIX).is_some() || topic == DIAG_LOG_SERVER {
        TopicClass::DiagLog
    } else if non_empty_suffix(topic, "status/").is_some() {
        TopicClass::Status
    } else if non_empty_suffix(topic, TELEMETRY_SERVER_PREFIX).is_some() {
        TopicClass::TelemetryServer
    } else if non_empty_suffix(topic, DIAG_ROOM_PREFIX).is_some() {
        TopicClass::DiagRoom
    } else {
        return None;
    };
    let pixel = class.is_pixel();
    Some(TopicSpec {
        class,
        schema: class.schema(),
        wire_major: if pixel { PIXEL_WIRE_MAJOR } else { 0 },
        wire_minor: if pixel { PIXEL_WIRE_MINOR } else { 0 },
        formats: if pixel { PIXEL_FORMATS } else { "json" },
        topic_class: class.topic_class(),
    })
}

/// Whether `topic` is a pixel topic (video raw/proc). Legacy/unknown names are not pixel.
pub fn is_pixel_topic(topic: &str) -> bool {
    spec(topic).is_some_and(|s| s.is_pixel())
}

/// FrameMeta format for a catalog class: pixels are I420; all non-pixel topics use JSON marker.
pub fn expected_format(class: TopicClass) -> u8 {
    if class.is_pixel() { 1 } else { FrameMeta::FORMAT_JSON }
}

pub fn video_raw(source: &str) -> String {
    format!("{VIDEO_RAW_PREFIX}{source}")
}

pub fn video_proc(stream: &str) -> String {
    format!("{VIDEO_PROC_PREFIX}{stream}")
}

pub fn vision(source: &str) -> String {
    format!("{VISION_PREFIX}{source}")
}

pub fn telemetry_video(source: &str) -> String {
    format!("{TELEMETRY_VIDEO_PREFIX}{source}")
}

pub fn telemetry_stream(stream: &str) -> String {
    format!("{TELEMETRY_STREAM_PREFIX}{stream}")
}

pub fn diag_log(role: &str) -> String {
    format!("{DIAG_LOG_PREFIX}{role}")
}

pub fn telemetry_server(leaf: &str) -> String {
    format!("{TELEMETRY_SERVER_PREFIX}{leaf}")
}

pub fn diag_room(room: &str) -> String {
    format!("{DIAG_ROOM_PREFIX}{room}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_catalog_contract() {
        let s = spec("video/raw/cam0").expect("raw spec");
        assert_eq!(s.class, TopicClass::VideoRaw);
        assert_eq!(s.schema, PIXEL_SCHEMA);
        assert_eq!((s.wire_major, s.wire_minor), (1, 1));
        assert_eq!(s.formats, "i420");
        assert!(s.requires_wire_capability());
        assert_eq!(s.attributes().len(), 6);
        assert!(s.attributes().iter().any(|(k, v)| *k == "wire.major" && v == "1"));
        assert!(s.attributes().iter().any(|(k, v)| *k == "formats" && v == "i420"));
        assert_eq!(spec("video/raw/cam0").unwrap().layout_hash(), s.layout_hash());
        assert_ne!(s.layout_hash(), spec("video/proc/s0").unwrap().layout_hash());
    }

    #[test]
    fn legacy_v1_alias_and_unknown_are_not_catalog() {
        assert!(spec("video/raw/v1/cam0").is_none());
        assert!(spec("camera/cam0").is_none());
        assert!(spec("").is_none());
        assert!(spec("video/raw/").is_none());
        assert!(!is_pixel_topic("telemetry/video/cam0"));
    }

    #[test]
    fn json_topics_keep_major_zero_and_no_pixel_gate() {
        for t in [
            "vision/cam0",
            "telemetry/video/cam0",
            "telemetry/stream/s0",
            "control/cmd",
            "diag/log/agent",
            "telemetry/server/rooms",
            "diag/room/r1",
        ] {
            let s = spec(t).expect(t);
            assert_eq!(s.wire_major, 0, "{t}");
            assert!(!s.requires_wire_capability(), "{t}");
            assert_eq!(s.formats, "json", "{t}");
        }
        assert_eq!(spec("control/cmd").unwrap().class, TopicClass::Control);
        assert_eq!(spec("diag/log/server").unwrap().class, TopicClass::DiagLog);
    }

    #[test]
    fn helpers_build_canonical_names() {
        assert_eq!(video_raw("cam0"), "video/raw/cam0");
        assert_eq!(video_proc("s0"), "video/proc/s0");
        assert_eq!(vision("cam0"), "vision/cam0");
        assert_eq!(telemetry_video("cam0"), "telemetry/video/cam0");
        assert_eq!(telemetry_stream("s0"), "telemetry/stream/s0");
        assert_eq!(diag_log("agent"), "diag/log/agent");
        assert_eq!(telemetry_server("rooms"), "telemetry/server/rooms");
        assert_eq!(diag_room("r1"), "diag/room/r1");
    }
}
