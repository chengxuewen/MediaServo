//! Server-side on-demand publishing registry and reconciliation hub.
//!
//! Owns the connection-level resource registry (producer/consumer -> owner connection),
//! per-producer DemandController instances, consumer bookkeeping, admin observability
//! fields and the monotonic RTP counter state. Signaling handlers call these synchronous
//! state methods and execute the returned `DemandAction`s (send commands, request
//! keyframes, arm timers). No mediasoup calls live here.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use dashmap::DashMap;
use futures_util::SinkExt;
use mediaservo_common::config::DemandConfig;
use mediaservo_common::protocol::{
    MediaKind, PROTOCOL_MIN_ON_DEMAND, PublishMode, PublishStateKind,
};
use tokio::sync::Mutex;

use crate::demand::{DemandAction, DemandController, DemandState};
use crate::signaling::WsSender;

#[derive(Clone)]
pub struct ConnEntry {
    pub conn_id: String,
    pub peer_id: String,
    pub room_id: String,
    pub negotiated: u32,
    pub sender: WsSender,
}

pub struct ProducerEntry {
    pub producer_id: String,
    pub room_id: String,
    /// Owning signaling connection id (relay peer id / UUID).
    pub owner_conn: String,
    /// SFU-layer publisher peer key (e.g. "host" or "remote-...").
    pub publisher_peer_id: String,
    pub label: Option<String>,
    pub kind: MediaKind,
    pub mode: PublishMode,
    pub negotiated: u32,
    pub controller: Arc<Mutex<DemandController>>,
    /// Server CLOCK_MONOTONIC microseconds of the latest Consume for this producer.
    pub consume_recv_us: AtomicI64,
    /// Server CLOCK_MONOTONIC microseconds of the matching dormant ack (0 = none yet).
    pub dormant_ack_ts_us: AtomicI64,
    pub failed_reason: std::sync::Mutex<Option<String>>,
}

impl ProducerEntry {
    pub async fn observed_state(&self) -> DemandState {
        if self.mode == PublishMode::Always {
            return DemandState::Streaming;
        }
        self.controller.lock().await.state()
    }
}

#[derive(Clone, Debug)]
pub struct ConsumerEntry {
    pub consumer_id: String,
    pub room_id: String,
    pub producer_id: String,
    pub owner_conn: String,
    /// SFU-layer peer key that owns the recv transport/consumer (for keyframe RPC).
    pub sfu_peer_id: String,
    pub kind: MediaKind,
    pub created_us: i64,
}

#[derive(Debug)]
pub struct ConsumerRemoval {
    pub consumer_id: String,
    pub room_id: String,
    pub producer_id: String,
    pub owner_conn: String,
    pub producer_actions: Vec<DemandAction>,
}

#[derive(Debug)]
pub enum CloseConsumerOutcome {
    Removed(ConsumerRemoval),
    /// Unknown consumer, wrong room, non-owner or already removed: drop + audit/warn, never an error code.
    Ignored(&'static str),
}

#[derive(Debug)]
pub enum AckOutcome {
    Applied(Vec<DemandAction>),
    Ignored(&'static str),
}

#[derive(Debug, Default)]
pub struct ConnectionCleanup {
    pub consumers: Vec<ConsumerRemoval>,
    pub producers: Vec<String>,
    pub actions: Vec<(String, Vec<DemandAction>)>,
}

/// Guarded monotonic cumulative RTP counter (fallback sampler formula from PLAN §2.9).
/// `epoch_base` accumulates closed epochs; a stream-identity change or cumulative reset
/// starts a new epoch and adds the previous cumulative value to the base.
#[derive(Debug, Default, Clone)]
pub struct MonotonicRtpCounter {
    pub epoch_base_packets: u64,
    pub last_cumulative_packets: u64,
    pub epoch_base_bytes: u64,
    pub last_cumulative_bytes: u64,
    pub identity: Option<u64>,
    pub saw_stream: bool,
}

impl MonotonicRtpCounter {
    /// Feed one guarded sampler observation. `identity = None` means no RtpStream/stats empty:
    /// keep totals unchanged. Returns the monotonic (packets, bytes) totals.
    pub fn observe(
        &mut self,
        current_packets: u64,
        current_bytes: u64,
        identity: Option<u64>,
    ) -> (u64, u64) {
        let Some(id) = identity else {
            return (
                self.epoch_base_packets + self.last_cumulative_packets,
                self.epoch_base_bytes + self.last_cumulative_bytes,
            );
        };
        let reset = self.identity.is_some_and(|old| old != id)
            || current_packets < self.last_cumulative_packets
            || current_bytes < self.last_cumulative_bytes;
        if self.saw_stream && reset {
            self.epoch_base_packets =
                self.epoch_base_packets.saturating_add(self.last_cumulative_packets);
            self.epoch_base_bytes =
                self.epoch_base_bytes.saturating_add(self.last_cumulative_bytes);
        }
        self.identity = Some(id);
        self.saw_stream = true;
        self.last_cumulative_packets = current_packets;
        self.last_cumulative_bytes = current_bytes;
        (
            self.epoch_base_packets + self.last_cumulative_packets,
            self.epoch_base_bytes + self.last_cumulative_bytes,
        )
    }

    pub fn totals(&self) -> (u64, u64) {
        (
            self.epoch_base_packets + self.last_cumulative_packets,
            self.epoch_base_bytes + self.last_cumulative_bytes,
        )
    }
}

pub struct OnDemandHub {
    pub config: DemandConfig,
    connections: DashMap<String, ConnEntry>,
    producers: DashMap<String, Arc<ProducerEntry>>,
    consumers: DashMap<String, ConsumerEntry>,
    rtp_counters: DashMap<String, MonotonicRtpCounter>,
    /// One active reconciliation timer per producer (replaced, never duplicated).
    timers: DashMap<String, tokio::task::JoinHandle<()>>,
    sampler_started: AtomicBool,
}

impl OnDemandHub {
    pub fn new(config: DemandConfig) -> Self {
        Self {
            config,
            connections: DashMap::new(),
            producers: DashMap::new(),
            consumers: DashMap::new(),
            rtp_counters: DashMap::new(),
            timers: DashMap::new(),
            sampler_started: AtomicBool::new(false),
        }
    }

    /// Replace the producer's reconciliation timer; the previous task is aborted.
    pub fn replace_timer(&self, producer_id: &str, handle: tokio::task::JoinHandle<()>) {
        if let Some(old) = self.timers.insert(producer_id.to_string(), handle) {
            old.abort();
        }
    }

    /// Cancel the producer's reconciliation timer, if any.
    pub fn cancel_timer(&self, producer_id: &str) {
        if let Some((_, old)) = self.timers.remove(producer_id) {
            old.abort();
        }
    }

    pub fn register_connection(
        &self,
        conn_id: String,
        sender: WsSender,
        peer_id: String,
        room_id: String,
        negotiated: u32,
    ) {
        self.connections
            .insert(conn_id.clone(), ConnEntry { conn_id, peer_id, room_id, negotiated, sender });
    }

    pub fn set_negotiated(&self, conn_id: &str, negotiated: u32) {
        if let Some(mut c) = self.connections.get_mut(conn_id) {
            c.negotiated = negotiated;
        }
    }

    pub fn connection_negotiated(&self, conn_id: &str) -> Option<u32> {
        self.connections.get(conn_id).map(|c| c.negotiated)
    }

    pub fn connection_sender(&self, conn_id: &str) -> Option<WsSender> {
        self.connections.get(conn_id).map(|c| c.sender.clone())
    }

    pub fn unregister_connection(&self, conn_id: &str) {
        self.connections.remove(conn_id);
    }

    pub async fn send_to_conn(
        &self,
        conn_id: &str,
        msg: &mediaservo_common::protocol::SignalingMessage,
    ) -> bool {
        let Some(sender) = self.connection_sender(conn_id) else {
            return false;
        };
        let Ok(text) = serde_json::to_string(msg) else {
            return false;
        };
        sender.lock().await.send(axum::extract::ws::Message::Text(text)).await.is_ok()
    }

    /// Mark sampler started; returns true for the first caller (to spawn the 100ms task).
    pub fn claim_sampler(&self) -> bool {
        !self.sampler_started.swap(true, Ordering::AcqRel)
    }

    pub fn sampler_active(&self) -> bool {
        self.sampler_started.load(Ordering::Acquire)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register_producer(
        &self,
        conn_id: &str,
        room_id: &str,
        producer_id: &str,
        publisher_peer_id: &str,
        label: Option<String>,
        kind: MediaKind,
        requested_mode: Option<PublishMode>,
        negotiated: u32,
        now_ms: i64,
    ) -> Vec<DemandAction> {
        let mode = if negotiated >= PROTOCOL_MIN_ON_DEMAND {
            requested_mode.unwrap_or(PublishMode::Always)
        } else {
            PublishMode::Always
        };
        let actions = self.new_producer_entry(
            conn_id,
            room_id,
            producer_id,
            publisher_peer_id,
            label,
            kind,
            mode,
            negotiated,
            now_ms,
        );
        self.rtp_counters.entry(producer_id.to_string()).or_default();
        actions
    }

    #[allow(clippy::too_many_arguments)]
    fn new_producer_entry(
        &self,
        conn_id: &str,
        room_id: &str,
        producer_id: &str,
        publisher_peer_id: &str,
        label: Option<String>,
        kind: MediaKind,
        mode: PublishMode,
        negotiated: u32,
        now_ms: i64,
    ) -> Vec<DemandAction> {
        let (controller, actions) = DemandController::new(mode, self.config, now_ms.max(0) as u64);
        let entry = Arc::new(ProducerEntry {
            producer_id: producer_id.to_string(),
            room_id: room_id.to_string(),
            owner_conn: conn_id.to_string(),
            publisher_peer_id: publisher_peer_id.to_string(),
            label,
            kind,
            mode,
            negotiated,
            controller: Arc::new(Mutex::new(controller)),
            consume_recv_us: AtomicI64::new(0),
            dormant_ack_ts_us: AtomicI64::new(0),
            failed_reason: std::sync::Mutex::new(None),
        });
        self.producers.insert(producer_id.to_string(), entry);
        actions
    }

    pub fn producer(&self, producer_id: &str) -> Option<Arc<ProducerEntry>> {
        self.producers.get(producer_id).map(|e| Arc::clone(e.value()))
    }

    pub fn producer_mode(&self, producer_id: &str) -> Option<PublishMode> {
        self.producers.get(producer_id).map(|e| e.mode)
    }

    pub fn producer_owner(&self, producer_id: &str) -> Option<String> {
        self.producers.get(producer_id).map(|e| e.owner_conn.clone())
    }

    pub fn producer_count(&self) -> usize {
        self.producers.len()
    }

    pub fn producer_ids(&self) -> Vec<String> {
        self.producers.iter().map(|e| e.key().clone()).collect()
    }

    pub fn consumer(&self, consumer_id: &str) -> Option<ConsumerEntry> {
        self.consumers.get(consumer_id).map(|e| e.value().clone())
    }

    pub fn consumer_count(&self) -> usize {
        self.consumers.len()
    }

    pub fn consumers_of_producer(&self, producer_id: &str) -> Vec<String> {
        self.consumers
            .iter()
            .filter(|e| e.producer_id == producer_id)
            .map(|e| e.consumer_id.clone())
            .collect()
    }

    pub fn consumers_of_connection(&self, conn_id: &str) -> Vec<String> {
        self.consumers
            .iter()
            .filter(|e| e.owner_conn == conn_id)
            .map(|e| e.consumer_id.clone())
            .collect()
    }

    /// Register a consumer and feed the producer's demand controller.
    #[allow(clippy::too_many_arguments)]
    pub async fn register_consumer(
        &self,
        conn_id: &str,
        room_id: &str,
        producer_id: &str,
        sfu_peer_id: &str,
        consumer_id: &str,
        kind: MediaKind,
        now_ms: i64,
    ) -> Vec<DemandAction> {
        let is_video = kind == MediaKind::Video;
        let entry = ConsumerEntry {
            consumer_id: consumer_id.to_string(),
            room_id: room_id.to_string(),
            producer_id: producer_id.to_string(),
            owner_conn: conn_id.to_string(),
            sfu_peer_id: sfu_peer_id.to_string(),
            kind,
            created_us: mediaservo_common::time::monotonic_us(),
        };
        self.consumers.insert(consumer_id.to_string(), entry);
        let Some(producer) = self.producer(producer_id) else {
            return Vec::new();
        };
        producer.consume_recv_us.store(mediaservo_common::time::monotonic_us(), Ordering::Relaxed);
        let mut c = producer.controller.lock().await;
        c.sink_added(consumer_id, is_video, now_ms.max(0) as u64)
    }

    /// Record the latest Consume timestamp independently (used by tests/admin).
    pub fn set_consume_recv_us(&self, producer_id: &str, ts_us: i64) {
        if let Some(p) = self.producers.get(producer_id) {
            p.consume_recv_us.store(ts_us, Ordering::Relaxed);
        }
    }

    /// Remove one consumer via the unified cleanup path (idempotent).
    pub async fn remove_consumer(&self, consumer_id: &str, now_ms: i64) -> Option<ConsumerRemoval> {
        let removed = self.consumers.remove(consumer_id).map(|(_, c)| c)?;
        let producer_actions = if let Some(producer) = self.producer(&removed.producer_id) {
            let mut c = producer.controller.lock().await;
            c.sink_removed(&removed.consumer_id, now_ms.max(0) as u64)
        } else {
            Vec::new()
        };
        Some(ConsumerRemoval {
            consumer_id: removed.consumer_id,
            room_id: removed.room_id,
            producer_id: removed.producer_id,
            owner_conn: removed.owner_conn,
            producer_actions,
        })
    }

    /// Explicit CloseConsumer handling: owner + room validation, idempotent, no error surface.
    pub async fn close_consumer(
        &self,
        conn_id: &str,
        room_id: &str,
        consumer_id: &str,
        now_ms: i64,
    ) -> CloseConsumerOutcome {
        let Some(entry) = self.consumer(consumer_id) else {
            return CloseConsumerOutcome::Ignored("unknown_consumer");
        };
        if entry.owner_conn != conn_id {
            return CloseConsumerOutcome::Ignored("non_owner");
        }
        if entry.room_id != room_id {
            return CloseConsumerOutcome::Ignored("room_mismatch");
        }
        match self.remove_consumer(consumer_id, now_ms).await {
            Some(r) => CloseConsumerOutcome::Removed(r),
            None => CloseConsumerOutcome::Ignored("already_removed"),
        }
    }

    /// PublishState ack handling: owner/room/producer/mode/generation validation.
    #[allow(clippy::too_many_arguments)]
    pub async fn ack_publish_state(
        &self,
        conn_id: &str,
        room_id: &str,
        producer_id: &str,
        generation: u64,
        state: PublishStateKind,
        reason: Option<String>,
        now_ms: i64,
    ) -> AckOutcome {
        let Some(producer) = self.producer(producer_id) else {
            return AckOutcome::Ignored("unknown_producer");
        };
        if producer.room_id != room_id {
            return AckOutcome::Ignored("room_mismatch");
        }
        if producer.mode != PublishMode::OnDemand {
            return AckOutcome::Ignored("always_mode");
        }
        if producer.owner_conn != conn_id {
            return AckOutcome::Ignored("non_owner");
        }
        let mut c = producer.controller.lock().await;
        if generation != c.desired_generation() {
            return AckOutcome::Ignored("stale_generation");
        }
        let actions = c.ack(state, generation, reason.clone(), now_ms.max(0) as u64);
        if state == PublishStateKind::Dormant {
            producer
                .dormant_ack_ts_us
                .store(mediaservo_common::time::monotonic_us(), Ordering::Relaxed);
        }
        if state == PublishStateKind::Failed
            && let Ok(mut slot) = producer.failed_reason.lock()
        {
            *slot = reason;
        }
        AckOutcome::Applied(actions)
    }

    pub async fn next_deadline_ms(&self, producer_id: &str) -> Option<u64> {
        let producer = self.producer(producer_id)?;
        let c = producer.controller.lock().await;
        c.next_deadline_ms()
    }

    pub async fn tick_producer(&self, producer_id: &str, now_ms: i64) -> Vec<DemandAction> {
        let Some(producer) = self.producer(producer_id) else {
            return Vec::new();
        };
        let mut c = producer.controller.lock().await;
        c.tick(now_ms.max(0) as u64)
    }

    pub async fn observed_state(&self, producer_id: &str) -> Option<DemandState> {
        let producer = self.producer(producer_id)?;
        Some(producer.observed_state().await)
    }

    pub fn consume_recv_us(&self, producer_id: &str) -> i64 {
        self.producers
            .get(producer_id)
            .map(|p| p.consume_recv_us.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    pub fn dormant_ack_ts_us(&self, producer_id: &str) -> Option<i64> {
        let p = self.producers.get(producer_id)?;
        let v = p.dormant_ack_ts_us.load(Ordering::Relaxed);
        (v > 0).then_some(v)
    }

    pub fn sample_rtp(
        &self,
        producer_id: &str,
        packets: u64,
        bytes: u64,
        identity: Option<u64>,
    ) -> (u64, u64) {
        let mut counter = self.rtp_counters.entry(producer_id.to_string()).or_default();
        counter.observe(packets, bytes, identity)
    }

    pub fn rtp_totals(&self, producer_id: &str) -> (u64, u64) {
        self.rtp_counters.get(producer_id).map(|c| c.totals()).unwrap_or((0, 0))
    }

    pub fn rtp_counter_snapshot(&self, producer_id: &str) -> Option<MonotonicRtpCounter> {
        self.rtp_counters.get(producer_id).map(|c| c.value().clone())
    }

    /// Producer removal: returns consumer removals for the unified path.
    pub async fn remove_producer(&self, producer_id: &str, now_ms: i64) -> Vec<ConsumerRemoval> {
        let consumer_ids = self.consumers_of_producer(producer_id);
        let mut removals = Vec::new();
        for cid in consumer_ids {
            // Remove consumers first so controller sink_removed doesn't run against a removed controller.
            if let Some(entry) = self.consumers.remove(&cid).map(|(_, c)| c) {
                removals.push(ConsumerRemoval {
                    consumer_id: entry.consumer_id,
                    room_id: entry.room_id,
                    producer_id: entry.producer_id,
                    owner_conn: entry.owner_conn,
                    producer_actions: Vec::new(),
                });
            }
        }
        let _ = now_ms;
        self.producers.remove(producer_id);
        self.rtp_counters.remove(producer_id);
        self.cancel_timer(producer_id);
        removals
    }

    /// DownstreamGone: match producers by (room, publisher peer key).
    pub async fn producers_for_publisher(
        &self,
        room_id: &str,
        publisher_peer_id: &str,
    ) -> Vec<String> {
        self.producers
            .iter()
            .filter(|e| e.room_id == room_id && e.publisher_peer_id == publisher_peer_id)
            .map(|e| e.producer_id.clone())
            .collect()
    }

    /// Connection disconnect cleanup: remove owned producers/consumers and stop demand retries.
    pub async fn connection_gone(&self, conn_id: &str, now_ms: i64) -> ConnectionCleanup {
        self.unregister_connection(conn_id);
        let mut cleanup = ConnectionCleanup::default();
        let producer_ids: Vec<String> = self
            .producers
            .iter()
            .filter(|e| e.owner_conn == conn_id)
            .map(|e| e.producer_id.clone())
            .collect();
        for pid in producer_ids {
            if let Some(producer) = self.producer(&pid) {
                let actions = {
                    let mut c = producer.controller.lock().await;
                    c.host_disconnected()
                };
                if !actions.is_empty() {
                    cleanup.actions.push((pid.clone(), actions));
                }
            }
            cleanup.consumers.extend(self.remove_producer(&pid, now_ms).await);
            cleanup.producers.push(pid);
        }
        let owned_consumers = self.consumers_of_connection(conn_id);
        for cid in owned_consumers {
            if let Some(r) = self.remove_consumer(&cid, now_ms).await {
                cleanup.consumers.push(r);
            }
        }
        cleanup
    }

    /// Test/helper: clear all state (per-test hub instances are preferred).
    pub fn clear(&self) {
        self.connections.clear();
        self.producers.clear();
        self.consumers.clear();
        self.rtp_counters.clear();
        for e in self.timers.iter() {
            e.value().abort();
        }
        self.timers.clear();
    }
}

impl Drop for OnDemandHub {
    fn drop(&mut self) {
        for e in self.timers.iter() {
            e.value().abort();
        }
    }
}

impl Default for OnDemandHub {
    fn default() -> Self {
        Self::new(DemandConfig::default())
    }
}

#[cfg(test)]
mod counter_tests {
    use super::MonotonicRtpCounter;

    #[test]
    fn monotonic_counter_formula_epoch_reset_and_empty_stats() {
        let mut c = MonotonicRtpCounter::default();
        assert_eq!(c.observe(0, 0, None), (0, 0));
        assert_eq!(c.observe(10, 100, Some(1)), (10, 100));
        assert_eq!(c.observe(20, 200, Some(1)), (20, 200));
        // stream identity switch starts a new epoch, base += last cumulative.
        assert_eq!(c.observe(5, 50, Some(2)), (25, 250));
        // cumulative reset on same identity also starts a new epoch.
        assert_eq!(c.observe(2, 20, Some(2)), (27, 270));
        // empty stats keep the total unchanged.
        assert_eq!(c.observe(0, 0, None), (27, 270));
    }
}

#[cfg(test)]
mod observed_state_tests {
    use super::{DemandState, OnDemandHub};
    use mediaservo_common::config::DemandConfig;
    use mediaservo_common::protocol::{MediaKind, PublishMode};

    #[tokio::test]
    async fn always_producer_reports_streaming_while_on_demand_stays_dormant() {
        let hub = OnDemandHub::new(DemandConfig::default());
        let _ = hub.register_producer(
            "conn",
            "room",
            "p-always",
            "peer",
            None,
            MediaKind::Video,
            Some(PublishMode::Always),
            5,
            0,
        );
        let _ = hub.register_producer(
            "conn",
            "room",
            "p-demand",
            "peer",
            None,
            MediaKind::Video,
            Some(PublishMode::OnDemand),
            5,
            0,
        );
        assert_eq!(hub.observed_state("p-always").await, Some(DemandState::Streaming));
        assert_eq!(hub.observed_state("p-demand").await, Some(DemandState::Dormant));
        assert_eq!(hub.observed_state("missing").await, None);
    }
}
