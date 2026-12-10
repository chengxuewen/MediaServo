//! FrameBus transport for the log channel (B2-1 slice 1d-ii, rulings
//! L1/L2 + adjudication 9=B).
//!
//! Two halves:
//! - [`FrameBusSink`]: a `tee::LineSink` that publishes each diverted log
//!   line to `diag/log/<role>` on the FrameBus (the business-process side;
//!   rides the Pusher/Recorder publish preset, ACL commit 7714b0a4).
//! - [`drain_logs`]: the diag side — attach read-only (Monitor preset),
//!   subscribe the namespace, drain arrived frames into a callback for
//!   mcap writing.
//!
//! Publishing rules (L5 discipline): never block, never panic — a publish
//! error counts into an atomic (observable), the line is dropped.

use std::sync::atomic::{AtomicU64, Ordering};

use mediaservo_link::{FrameBus, FrameMeta, FrameStream, FrameTopic};

use crate::channels::channel;
use crate::tee::LineSink;

/// FrameBus topic for a log role — the bus namespace has no leading slash
/// (same family as `telemetry/...`; the mcap channel name keeps §1.5's
/// `/diag/log/<role>` form — two namespaces, mapped at the mcap side).
const BUS_LOG_PREFIX: &str = "diag/log/";

/// mcap channel name for a log role (§1.5 form, leading slash).
pub fn mcap_log_channel(role: &str) -> String {
    // LOG_PREFIX already ends with '/': appending "/{role}" produced a
    // double slash (`/diag/log//agent`), violating the §1.5 namespace.
    format!("{}{role}", channel::LOG_PREFIX)
}

/// Publish diverted log lines to `diag/log/<role>` (FrameMeta::FORMAT_JSON
/// marker — same wire form as the telemetry/stream precedent).
pub struct FrameBusSink {
    bus: std::sync::Arc<FrameBus>,
    topic: FrameTopic,
    seq: AtomicU64,
    started: std::time::Instant,
    /// Transport-side drops (publish failures) — observable, never panics.
    publish_failures: AtomicU64,
}

impl FrameBusSink {
    /// Attach with a token-carrying bus (business-process side; the
    /// Pusher/Recorder preset carries the diag/log/* publish right).
    /// `bus` shared (two sinks of one process — stdout/stderr streams —
    /// share one attach; publish is `&self`).
    pub fn new(bus: std::sync::Arc<FrameBus>, role: &str) -> Self {
        Self {
            bus,
            topic: FrameTopic::new(format!("{BUS_LOG_PREFIX}{role}")),
            seq: AtomicU64::new(0),
            started: std::time::Instant::now(),
            publish_failures: AtomicU64::new(0),
        }
    }

    /// Transport-side drop counter (for /metrics surfacing in B2-4).
    pub fn publish_failures(&self) -> u64 {
        self.publish_failures.load(Ordering::Relaxed)
    }

    /// Publish an already-wrapped payload (the host tee builds the L3
    /// payload with role/stream fields; this skips the line double-wrap).
    pub fn accept_pub(&self, payload: &[u8]) {
        let meta = FrameMeta {
            seq: self.seq.fetch_add(1, Ordering::Relaxed),
            format: FrameMeta::FORMAT_JSON,
            ts_mono_ns: self.started.elapsed().as_nanos() as u64,
            ..Default::default()
        };
        if self.bus.publish(&self.topic, payload, &meta).is_err() {
            self.publish_failures.fetch_add(1, Ordering::Relaxed);
        }
    }
}

impl LineSink for FrameBusSink {
    fn accept(&mut self, line: &[u8]) {
        let meta = FrameMeta {
            seq: self.seq.fetch_add(1, Ordering::Relaxed),
            format: FrameMeta::FORMAT_JSON,
            ts_mono_ns: self.started.elapsed().as_nanos() as u64,
            ..Default::default()
        };
        if self.bus.publish(&self.topic, line, &meta).is_err() {
            // L5: drop + count, never block, never panic.
            self.publish_failures.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// One drained frame from the bus (topic + meta + payload) for the mcap
/// side.
pub struct LogFrame {
    pub topic: String,
    pub meta: FrameMeta,
    pub payload: Vec<u8>,
}

/// Attach read-only and subscribe the log topics; returns the bus and
/// streams for polling with [`drain_logs`].
pub fn attach_log_subscriber(
    topics: &[String],
) -> Result<(FrameBus, Vec<(FrameTopic, FrameStream)>), mediaservo_link::LinkError> {
    let bus = FrameBus::attach_open(topics.iter().map(|t| t.as_str()))?;
    let mut streams = Vec::with_capacity(topics.len());
    for t in topics {
        let topic = FrameTopic::new(t.clone());
        streams.push((topic.clone(), bus.subscribe(&topic)?));
    }
    Ok((bus, streams))
}

/// Drain arrived frames (at most one per stream — buffer=1 overwrite
/// semantics) into `out`; driven on the provided runtime handle. Never
/// panics; recv errors end that stream's turn.
pub async fn drain_logs(
    streams: Vec<(FrameTopic, FrameStream)>,
    mut on_frame: impl FnMut(LogFrame),
) {
    for (topic, stream) in streams {
        // recv() waits for the NEXT frame — a pure await would block the
        // loop on quiet topics. Drive each stream with a timeout budget so
        // quiet topics cost one timer, not a stuck loop.
        let frame = tokio::time::timeout(std::time::Duration::from_millis(1), stream.recv()).await;
        let topic_str = topic.as_str().to_string();
        if let Ok(Some(f)) = frame {
            on_frame(LogFrame {
                topic: topic_str,
                meta: *f.meta(), // FrameMeta is Copy
                payload: f.payload().to_vec(),
            });
        } // quiet topic or shutdown — next poll takes the newest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_channel_has_single_slash_per_segment() {
        // Regression: LOG_PREFIX ends with '/', so a naive format!("{}/{role}")
        // produced `/diag/log//agent` (double slash, §1.5 violation).
        let ch = mcap_log_channel("agent");
        assert_eq!(ch, "/diag/log/agent");
        assert!(!ch.contains("//"), "no doubled separator in the log namespace");
    }
}
