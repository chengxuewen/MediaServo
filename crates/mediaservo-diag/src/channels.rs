//! Channel definitions for the diagnostic black-box (diag-blackbox plan §1.5).
//!
//! Channels are the topic namespace diag samples into. Field schemas live in
//! `docs/reference/` once B1 produces them (the plan is the single source of
//! truth; this module only names the channels so both host and server share
//! one spelling).

/// Channel topic constants (diag-blackbox §1.5). One place, both surfaces.
pub mod channel {
    /// System resources: CPU/memory/disk/network/temperature.
    pub const SYSTEM: &str = "/diag/system";
    /// Per-process CPU/RSS/threads/FD (+IO per R1).
    pub const PROCESS: &str = "/diag/process";
    /// GPU metrics or `unsupported` (capability-probed, never panics).
    pub const GPU: &str = "/diag/gpu";
    /// Media stream (push) stage: fps/bps/stalled/dropped frames/encoder impl.
    pub const MEDIA_STREAM: &str = "/diag/media/stream";
    /// Media source (capture/image output) stage: source id + camera status.
    pub const MEDIA_SOURCE: &str = "/diag/media/source";
    /// RTP/ICE quality: jitter/RTT/loss/NACK/resolution.
    pub const RTP: &str = "/diag/rtp";
    /// Triggered events (type/severity/evidence fields).
    pub const EVENT: &str = "/diag/event";
    /// Tiered logs bus namespace, per-process/instance (`diag/log/<role>`);
    /// MCAP aggregates all roles into `/diag/log`.
    pub const LOG_PREFIX: &str = "/diag/log/";
}

/// Log tier for `/diag/log/<role>` payloads (ruling 2=C: metrics/events/WARN+
/// resident; INFO budgeted in the ring; DEBUG opt-in with TTL).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogTier {
    /// Warn-and-above: resident, always captured.
    Warn,
    /// Info: budgeted in the ring window.
    Info,
    /// Debug: explicit opt-in only, TTL'd.
    Debug,
}

impl LogTier {
    /// Parse a tracing level word (`INFO`, `warn`, …) into a tier. Unknown
    /// words return `None` — a level is never guessed (§1.9.3).
    pub fn from_level_str(level: &str) -> Option<Self> {
        match level.trim().to_ascii_lowercase().as_str() {
            "error" | "warn" => Some(Self::Warn),
            "info" => Some(Self::Info),
            "debug" | "trace" => Some(Self::Debug),
            _ => None,
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::Debug => 0,
            Self::Info => 1,
            Self::Warn => 2,
        }
    }
}

/// Tier of a drained log frame payload.
///
/// The tee wraps each line as `{"role","stream","line"}` where `line` is the
/// raw tracing JSON (which carries `level`); a bare tracing JSON line is
/// accepted too (the `accept` sink shape). Plain text / unparsable → `None`
/// (never guessed — §1.9.3).
pub fn payload_tier(payload: &[u8]) -> Option<LogTier> {
    let v: serde_json::Value = serde_json::from_slice(payload).ok()?;
    if let Some(t) = v.get("level").and_then(|l| l.as_str()).and_then(LogTier::from_level_str) {
        return Some(t);
    }
    let line = v.get("line")?.as_str()?;
    let inner: serde_json::Value = serde_json::from_str(line).ok()?;
    inner.get("level").and_then(|l| l.as_str()).and_then(LogTier::from_level_str)
}

/// Rank threshold for a configured `log_level` word (0 = debug/trace,
/// 1 = info, 2 = warn/error, default 1).
///
/// The contract is one level word (`trace/debug/info/warn/error`,
/// case-insensitive), validated by `DiagRuntimeConfig::validate`. This
/// reader is defensive for callers that bypass validation: unknown words
/// fall back to `info`, never to a guessed level.
pub fn level_threshold(configured: &str) -> u8 {
    match configured.trim().to_ascii_lowercase().as_str() {
        "trace" | "debug" => 0,
        "warn" | "error" => 2,
        _ => 1, // "info" and anything unrecognized — the default
    }
}

/// Is `configured` a valid single `log_level` word? Surrounding whitespace
/// is tolerated, case is ignored; comma lists and unknown words are rejected.
pub fn is_valid_log_level(configured: &str) -> bool {
    matches!(
        configured.trim().to_ascii_lowercase().as_str(),
        "trace" | "debug" | "info" | "warn" | "error"
    )
}

/// Does an already-computed threshold admit this tier? (the hot-reload path
/// keeps the threshold in an atomic so the drain loop reads it per frame).
pub fn admits_threshold(threshold: u8, tier: Option<LogTier>) -> bool {
    let Some(tier) = tier else { return true };
    tier.rank() >= threshold
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_from_tracing_level_words() {
        assert_eq!(LogTier::from_level_str("INFO"), Some(LogTier::Info));
        assert_eq!(LogTier::from_level_str("warn"), Some(LogTier::Warn));
        assert_eq!(LogTier::from_level_str("ERROR"), Some(LogTier::Warn));
        assert_eq!(LogTier::from_level_str("DEBUG"), Some(LogTier::Debug));
        assert_eq!(LogTier::from_level_str("TRACE"), Some(LogTier::Debug));
        assert_eq!(LogTier::from_level_str("nominal"), None, "never guess a level");
    }

    #[test]
    fn payload_tier_reads_the_wrapped_line_and_the_bare_shape() {
        let wrapped = serde_json::json!({
            "role": "agent",
            "stream": "out",
            "line": r#"{"level":"WARN","target":"x","fields":{"msg":"boom"}}"#,
        })
        .to_string();
        assert_eq!(payload_tier(wrapped.as_bytes()), Some(LogTier::Warn));

        let bare = r#"{"level":"INFO","target":"x"}"#;
        assert_eq!(payload_tier(bare.as_bytes()), Some(LogTier::Info));

        let text =
            serde_json::json!({"role": "agent", "stream": "out", "line": "plain eprintln line"})
                .to_string();
        assert_eq!(payload_tier(text.as_bytes()), None, "plain text has no level");
    }

    #[test]
    fn log_level_gates_debug_but_keeps_warn_always() {
        let admits =
            |level: &str, tier: Option<LogTier>| admits_threshold(level_threshold(level), tier);
        let dbg = Some(LogTier::Debug);
        let inf = Some(LogTier::Info);
        let wrn = Some(LogTier::Warn);

        // info (default): INFO and above enter the mcap; DEBUG does not.
        assert!(!admits("info", dbg));
        assert!(admits("info", inf));
        assert!(admits("info", wrn));

        // debug: opt-in opens DEBUG/Trace.
        assert!(admits("debug", dbg));
        assert!(admits("trace", dbg));

        // warn: only WARN+.
        assert!(!admits("warn", inf));
        assert!(admits("warn", wrn));

        // plain text (no level) is always admitted.
        assert!(admits("warn", None));
        // unrecognized values fall back to the default (info).
        assert!(admits("weird", inf));
        assert!(!admits("weird", dbg));
    }

    #[test]
    fn log_level_contract_is_a_single_level_word() {
        for word in ["trace", "DEBUG", "Info", "warn", "error", " info "] {
            assert!(is_valid_log_level(word), "{word:?} must be accepted");
        }
        for bad in ["", "weird", "info,debug", "debug,warn", "trace2"] {
            assert!(!is_valid_log_level(bad), "{bad:?} must be rejected");
        }
        // Comma lists are not silently split into the first word: the
        // threshold reader shares the single-word contract.
        assert_eq!(level_threshold("info,debug"), 1);
        assert_eq!(level_threshold("DEBUG"), 0);
        assert_eq!(level_threshold("error"), 2);
    }
}
