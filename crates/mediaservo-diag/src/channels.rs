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
    /// Media pipeline: fps/bps/stalled/dropped frames/encoder impl.
    pub const MEDIA: &str = "/diag/media";
    /// RTP/ICE quality: jitter/RTT/loss/NACK/resolution.
    pub const RTP: &str = "/diag/rtp";
    /// Triggered events (type/severity/evidence fields).
    pub const EVENT: &str = "/diag/event";
    /// Tiered logs, per-process/instance topics (`/diag/log/<role>`).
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
