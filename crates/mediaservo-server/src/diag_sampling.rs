//! Server-process diagnostic sampling publisher (Phase S S2).
//!
//! Cheap 1 Hz room/peer counters + 0.1 Hz full `list_stream_stats` traversal
//! (A7; never per-ID `producer_stats`/`consumer_stats` loops) + audit events
//! via the bounded bypass in `audit.rs`. The memory ring lives in server-diag
//! (ruling 10/23), not in this process.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use mediaservo_common::config::ServerDiagConfig;
use mediaservo_link::{FrameBus, FrameMeta, FrameTopic};

use crate::signaling::SignalingServer;

pub struct PublisherStats {
    pub rooms_published: AtomicU64,
    pub sfu_published: AtomicU64,
    pub publish_failures: AtomicU64,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn publish(
    bus: &FrameBus,
    topic: &str,
    seq: u64,
    payload: &serde_json::Value,
    stats: &PublisherStats,
    which: u8,
) -> bool {
    let started = std::time::Instant::now();
    let meta = FrameMeta {
        seq,
        format: FrameMeta::FORMAT_JSON,
        ts_mono_ns: started.elapsed().as_nanos() as u64,
        ..Default::default()
    };
    match bus.publish(&FrameTopic::new(topic.to_string()), payload.to_string().as_bytes(), &meta) {
        Ok(()) => {
            if which == 0 {
                stats.rooms_published.fetch_add(1, Ordering::Relaxed);
            } else {
                stats.sfu_published.fetch_add(1, Ordering::Relaxed);
            }
            true
        }
        Err(e) => {
            stats.publish_failures.fetch_add(1, Ordering::Relaxed);
            tracing::warn!(topic, "diag publish failed: {e}");
            false
        }
    }
}

/// Spawn the periodic server sampling task. Runs until the process exits.
pub fn spawn_publisher(
    bus: Arc<FrameBus>,
    signaling: SignalingServer,
    _cfg: ServerDiagConfig,
    stats: Arc<PublisherStats>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
        let mut rooms_seq = 0u64;
        let mut sfu_seq = 0u64;
        let mut sfu_div = 10u64; // publish an initial full traversal immediately (TODO(A7): tune after benchmark)
        loop {
            tick.tick().await;
            let rooms = signaling.room_manager.list_rooms();
            let mut rooms_json = Vec::with_capacity(rooms.len());
            let mut total_peers = 0usize;
            for r in &rooms {
                let peers =
                    (r.host.is_some() as usize) + (r.remote.is_some() as usize) + r.consumers.len();
                total_peers += peers;
                rooms_json.push(serde_json::json!({
                    "id": r.id,
                    "room_type": format!("{:?}", r.room_type),
                    "device_id": r.device_id,
                    "stream_id": r.stream_id,
                    "host": r.host,
                    "remote": r.remote,
                    "peers": peers,
                    "consumer_count": r.consumers.len(),
                    "consumers": r.consumers.iter().map(|c| c.peer_id.clone()).collect::<Vec<_>>(),
                }));
            }
            let payload = serde_json::json!({
                "ts_ms": now_ms(),
                "total_rooms": rooms.len(),
                "total_peers": total_peers,
                "rooms": rooms_json,
            });
            publish(&bus, "telemetry/server/rooms", rooms_seq, &payload, &stats, 0);
            rooms_seq += 1;

            // 0.1 Hz full traversal (every 10th 1Hz tick).
            sfu_div += 1;
            if sfu_div >= 10 {
                sfu_div = 0;
                let streams = sfu_stream_stats(&signaling).await;
                let payload = serde_json::json!({
                    "ts_ms": now_ms(),
                    "streams": streams,
                });
                publish(&bus, "telemetry/server/sfu", sfu_seq, &payload, &stats, 1);
                sfu_seq += 1;
            }
        }
    })
}

#[cfg(feature = "sfu-mediasoup")]
async fn sfu_stream_stats(signaling: &SignalingServer) -> Vec<serde_json::Value> {
    signaling.sfu_manager.list_stream_stats(None, |room| signaling.room_owner_of(room)).await
}

#[cfg(not(feature = "sfu-mediasoup"))]
async fn sfu_stream_stats(_signaling: &SignalingServer) -> Vec<serde_json::Value> {
    Vec::new()
}
