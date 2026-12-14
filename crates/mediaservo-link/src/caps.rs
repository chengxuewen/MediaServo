//! Local read-only capability file (`caps.json`) for `attach_local`.
//!
//! Shape:
//! ```json
//! { "wire_versions": [0, 1], "open_subscribe": ["video/raw/*", "video/*"] }
//! ```
//! Missing fields are empty (secure default: no open topics). The file is a policy input, not a hard ACL;
//! a process that bypasses the SDK can still open iceoryx2 services directly.

use serde::Deserialize;

use crate::error::LinkError;
use crate::frame::FrameMeta;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Caps {
    /// Wire majors the host supports. Missing/empty = `[0]` (old host).
    #[serde(default)]
    pub wire_versions: Vec<u8>,
    /// Topic patterns the local observer may subscribe to. Empty = no open topics.
    #[serde(default)]
    pub open_subscribe: Vec<String>,
}

impl Caps {
    pub fn parse(json: &str) -> Result<Self, LinkError> {
        serde_json::from_str(json).map_err(|e| LinkError::Bus(format!("caps.json: {e}")))
    }

    pub fn from_file(path: &str) -> Result<Self, LinkError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| LinkError::Bus(format!("caps {path}: {e}")))?;
        Self::parse(&text)
    }

    /// Negotiated major: min(host max, SDK max); missing/empty = 0.
    pub fn wire_major(&self) -> u8 {
        self.wire_versions.iter().copied().max().unwrap_or(0).min(FrameMeta::WIRE_MAJOR_MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_caps_and_clamps() {
        let c = Caps::parse(r#"{"wire_versions":[0,9],"open_subscribe":["camera/*"]}"#).unwrap();
        assert_eq!(c.wire_major(), FrameMeta::WIRE_MAJOR_MAX);
        assert_eq!(c.open_subscribe, vec!["camera/*"]);
    }

    #[test]
    fn missing_fields_are_secure_defaults() {
        let c = Caps::parse("{}").unwrap();
        assert_eq!(c.wire_major(), 0);
        assert!(c.open_subscribe.is_empty());
    }

    #[test]
    fn bad_json_is_error() {
        assert!(Caps::parse("{not json").is_err());
    }
}
