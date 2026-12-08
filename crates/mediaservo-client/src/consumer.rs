//! S6/K4: the Consumer object model -- one handle per subscription path, no cross-path coupling.
//!
//! Shape reconciliation (frozen design):
//! - [`ConsumerSlot`] = the session-side ledger entry (frame outlet + current recv pc); the K1 re-mount replay
//!   swaps the pc not the slot -- the [`Consumer::frames`] receiver the app holds keeps streaming across reconnects;
//! - [`Consumer`] = the app-side handle (**no Drop impl**): `close(self)` consumes itself, which
//!   removes the receiver; the ledger slot is declared dead via `frame_tx.is_closed()` (the replay skips that path).
//!
//! The legacy `consume_video` form stays as a bridge (returns the bare receiver), byte-identical behavior (R3).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use mediaservo_webrtc::stats::RTCStats;
use serde::Serialize;
use tokio::sync::{Notify, mpsc};

use crate::engine::PcHandle;
use crate::session::{VideoFrame, VideoStreamStats, fold_inbound_stats};

/// The converted QOE snapshot (consumer-qoe-callback: units aligned with TRRO OnMediaState).
///
/// `epoch` = the differential-baseline generation -- the first round after a renegotiation/pc swap returns 0s and bumps the generation; consumers use it only
/// for break identification, **never for business decisions** (plan §5 gate).
#[derive(Clone, Copy, Debug, Serialize)]
pub struct QoeSnapshot {
    /// Decoded frames per second over the last differential window (0 on the first round).
    pub fps: u32,
    /// bitrate kbps (differential bytesReceived inside the SDK, rounded; first round placeholder 0)
    pub kbps: u32,
    /// loss % (packets_lost / (lost + received) x 100; 0 when received=0)
    pub lost_percent: f32,
    /// Cumulative decoded frames since the session started (monotonic; resets when `epoch` bumps).
    pub decoded_total: u64,
    /// average decode ms/frame (delta totalDecodeTime x 1000 / delta framesDecoded; first round/no increment = 0)
    pub avg_decode_ms: u32,
    /// jitter ms (inbound jitter seconds x 1000, rounded; max across paths)
    pub jitter_ms: u32,
    /// RTT ms (candidate-pair currentRoundTripTime; 0 when the backend has no source)
    pub rtt_ms: u32,
    /// R2/T1.3: capture -> decoded-frame delivery ms (sampled in the decoded-frame
    /// callback; 0 = no source / stale / stalled -- the fold never invents a value).
    pub e2e_latency_ms: u32,
    /// B2/A: whether `e2e_latency_ms` is a fresh, sane sample. False = no source,
    /// stale, clock skew (arrival before capture) or absurd (> 9999 ms); callers
    /// must show n/a rather than 0.
    pub e2e_valid: bool,
    /// Negotiated decoded frame width in pixels (0 until the first decodable frame).
    pub width: u32,
    /// Negotiated decoded frame height in pixels (0 until the first decodable frame).
    pub height: u32,
    pub epoch: u32,
}

/// V6 field logging: DEFAULT ON (opt-out via MEDIASERVO_LATENCY_LOG=0) so field
/// weaknet capture is never forgotten. Structured JSON QoE for offline analysis.
fn latency_log_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("MEDIASERVO_LATENCY_LOG").map(|v| v != "0").unwrap_or(true))
}

/// R2/T1.3: E2E sample defensive fold (the TRRO 6600904ms lesson): clamp to a
/// sane max, drop stale samples (freshness window), and freeze on stall (no new
/// sample keeps the last good value). Pure -> unit-testable.
pub(crate) fn fold_e2e_sample(
    last_ms: u32,
    sample: Option<(u64, u64, bool)>, // (arrival_us, e2e_us, sample_valid)
    now_ms: u64,
) -> (u32, bool) {
    const MAX_MS: u64 = 9_999; // sane upper bound (the TRRO-6600904 lesson)
    const FRESH_US: u64 = 5_000_000; // 5s freshness window (same order as the 3s FrameLoss bar)
    let Some((arrival_us, e2e_us, sample_valid)) = sample else {
        return (last_ms, false); // no sample (stall / no trailer source) -> freeze, invalid
    };
    if !sample_valid {
        return (last_ms, false); // clock skew: arrival before capture
    }
    let now_us = now_ms.saturating_mul(1000);
    if now_us.saturating_sub(arrival_us) > FRESH_US {
        return (last_ms, false); // stale sample -> freeze, invalid
    }
    let ms = e2e_us.saturating_add(500) / 1000;
    if ms > MAX_MS {
        return (last_ms, false); // absurd -> invalid, never a clamped lie
    }
    (ms as u32, true)
}

/// The differential state machine (exclusive within the slot -- plan §2.2).
///
/// `last_ts == 0` = baseline not built (first round returns 0 placeholders); a pc swap (the K1 replay) goes through
/// `ConsumerSlot::set_pc`, which calls `bump_epoch`, bumping the generation and resetting the baseline.
#[derive(Debug, Default)]
pub(crate) struct QoeDiffer {
    last_bytes: u64,
    last_ts_ms: u64,
    last_decode_time: f64,
    last_frames_decoded: u64,
    epoch: u32,
}

impl QoeDiffer {
    /// Fold the latest stats -> snapshot. `now_ms` injected by the caller's clock (testability).
    pub(crate) fn diff(&mut self, stats: &VideoStreamStats, now_ms: u64) -> QoeSnapshot {
        let mut kbps = 0u32;
        let mut avg_decode_ms = 0u32;
        if self.last_ts_ms > 0 && now_ms > self.last_ts_ms {
            let elapsed_s = (now_ms - self.last_ts_ms) as f64 / 1000.0;
            let delta = stats.bytes_received.saturating_sub(self.last_bytes);
            kbps = ((delta as f64 * 8.0 / elapsed_s) / 1000.0).round() as u32;
            // the decode-time differential ratio (same convention as host-streamer avg_encode_ms):
            // delta totalDecodeTime x 1000 / delta framesDecoded; renegotiation reset/no increment -> 0.
            let delta_decoded = stats.frames_decoded.saturating_sub(self.last_frames_decoded);
            if delta_decoded > 0 {
                let delta_decode_s = (stats.total_decode_time - self.last_decode_time).max(0.0);
                avg_decode_ms = (delta_decode_s * 1000.0 / delta_decoded as f64).round() as u32;
            }
        }
        self.last_bytes = stats.bytes_received;
        self.last_ts_ms = now_ms;
        self.last_decode_time = stats.total_decode_time;
        self.last_frames_decoded = stats.frames_decoded;
        let lost = stats.packets_lost;
        let total = lost + stats.packets_received;
        QoeSnapshot {
            fps: stats.frames_per_second.round() as u32,
            kbps,
            lost_percent: if total > 0 { (lost as f64 / total as f64 * 100.0) as f32 } else { 0.0 },
            decoded_total: stats.frames_decoded,
            avg_decode_ms,
            jitter_ms: (stats.jitter * 1000.0).round() as u32,
            rtt_ms: 0, // connection_stats sampled at the tick fills this (keeps the diff signature testable)
            e2e_latency_ms: 0, // trailer_e2e_us folded at the tick (clamp/freshness/validity)
            e2e_valid: false, // set by the tick after the fold
            width: stats.frame_width,
            height: stats.frame_height,
            epoch: self.epoch,
        }
    }

    pub(crate) fn bump_epoch(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.last_ts_ms = 0; // the next round re-placeholders (break identification)
        self.last_decode_time = 0.0;
        self.last_frames_decoded = 0;
    }
}

/// One consumer path's shared skeleton (the session ledger holds an Arc; the app handle holds one too).
///
/// Liveness predicate = every receiver of `frame_tx` dropped (Consumer drop / bare receiver drop,
/// same shape); the slot itself is reclaimed with the session ledger (no per-path removal, same semantics as the old `_pcs`).
pub struct ConsumerSlot {
    producer_id: String,
    frame_tx: mpsc::Sender<VideoFrame>,
    /// The current recv pc -- replaced wholesale once a replay (K1) succeeds; None = establishing/dead.
    pc: Mutex<Option<Arc<dyn PcHandle>>>,
    /// The QOE differential state (consumer-qoe-callback) -- bumps the epoch on pc swap.
    pub(crate) qoe_differ: Mutex<QoeDiffer>,
    /// R2/T1.3: last folded E2E ms (the freeze anchor across ticks).
    last_e2e_ms: std::sync::atomic::AtomicU32,
    /// B6: the running QOE cadence task -- on_qoe promises idempotency, so a re-registration
    /// aborts the previous task instead of leaving two tickers racing the differential state.
    qoe_task: std::sync::Mutex<Option<tokio::task::AbortHandle>>,
    /// B1: the 1-slot overwrite cell. The frame sink writes the newest frame here (never awaits);
    /// the per-path relay task moves it into `frame_tx`, so an app pause can never drop the newest
    /// frame (the pre-B1 try_send dropped it whenever the channel was full).
    cell: Arc<Mutex<Option<VideoFrame>>>,
    notify: Arc<Notify>,
}

impl ConsumerSlot {
    pub(crate) fn new(producer_id: &str, frame_tx: mpsc::Sender<VideoFrame>) -> Self {
        Self {
            producer_id: producer_id.to_string(),
            frame_tx,
            pc: Mutex::new(None),
            qoe_differ: Mutex::new(QoeDiffer::default()),
            last_e2e_ms: std::sync::atomic::AtomicU32::new(0),
            qoe_task: std::sync::Mutex::new(None),
            cell: Arc::new(Mutex::new(None)),
            notify: Arc::new(Notify::new()),
        }
    }

    /// Swap in a new pc; returns the previous one (if any). The QOE baseline reset stays with the
    /// callers so `set_pc` (initial) and `swap_pc` (replay) keep identical epoch semantics.
    fn replace_pc(&self, pc: Arc<dyn PcHandle>) -> Option<Arc<dyn PcHandle>> {
        self.pc.lock().unwrap_or_else(|e| e.into_inner()).replace(pc)
    }

    /// Renegotiation = a media-path break: the differential baseline resets and the generation
    /// bumps (the next QoE round returns 0 placeholders).
    fn bump_qoe_epoch(&self) {
        self.qoe_differ.lock().unwrap_or_else(|e| e.into_inner()).bump_epoch();
    }

    pub(crate) fn set_pc(&self, pc: Arc<dyn PcHandle>) {
        self.replace_pc(pc);
        self.bump_qoe_epoch();
    }

    /// K1 replay: replace the pc and **actively close the old one** (best effort, 1s cap).
    /// The sink of the old generation shares this slot's overwrite cell; closing it before the
    /// new generation starts delivering removes the "does Drop really stop callbacks?" assumption
    /// (a stale callback could otherwise overwrite a newer frame and quietly break newest-wins).
    pub(crate) async fn swap_pc(&self, pc: Arc<dyn PcHandle>) {
        if let Some(old) = self.replace_pc(pc)
            && tokio::time::timeout(Duration::from_secs(1), old.close()).await.is_err()
        {
            tracing::warn!(
                target: "mediaservo_client::consumer",
                "replay: old pc close timed out; relying on Drop"
            );
        }
        self.bump_qoe_epoch();
    }

    #[must_use]
    pub(crate) fn producer_id(&self) -> &str {
        &self.producer_id
    }

    /// B1: the overwrite cell shared by the sink (writer) and the relay task (reader).
    #[must_use]
    pub(crate) fn frame_cell(&self) -> Arc<Mutex<Option<VideoFrame>>> {
        Arc::clone(&self.cell)
    }

    /// B1: wake-up handle for the relay task (Notify, not a bool -- a bool never wakes).
    #[must_use]
    pub(crate) fn frame_notify(&self) -> Arc<Notify> {
        Arc::clone(&self.notify)
    }

    /// All receivers dropped = this path's app side has withdrawn (the K1 replay skip predicate).
    #[must_use]
    pub(crate) fn is_dead(&self) -> bool {
        self.frame_tx.is_closed()
    }

    /// The frame outlet clone (feeds the replayed new pc's on_track sinks; the slot holds the original = the persistence anchor).
    pub(crate) fn frame_tx(&self) -> mpsc::Sender<VideoFrame> {
        self.frame_tx.clone()
    }

    /// The current pc's "video" inbound-rtp readout (no pc = empty table).
    pub(crate) fn receiver_stats(&self) -> Vec<RTCStats> {
        let guard = self.pc.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            Some(pc) => pc.receiver_stats("video"),
            None => Vec::new(),
        }
    }
}

/// The app-side single-path video consumption handle (the output of [`crate::RoomSession::consume`]).
///
/// The frame stream and stats share the ledger slot as their source: after a reconnect replay frames continue from the **same** receiver
/// (imperceptible to the app), stats automatically switch to the new pc. No Drop impl -- withdrawing means `close(self)`
/// or directly dropping the handle/bare receiver (same semantics: receivers closed -> the replay declares it dead).
pub struct Consumer {
    producer_id: String,
    slot: Arc<ConsumerSlot>,
    frames: mpsc::Receiver<VideoFrame>,
    /// Captured at construction (inside async consume() = runtime context) -- on_qoe can then safely register from any
    /// non-runtime thread (a C++ worker). PIT-216: Handle::current() taken at the call site would panic (the TPHMI worker has no runtime).
    /// taken at the call site would panic (the TPHMI worker has no runtime).
    rt: tokio::runtime::Handle,
}

impl Consumer {
    pub(crate) fn new(
        producer_id: String,
        slot: Arc<ConsumerSlot>,
        frames: mpsc::Receiver<VideoFrame>,
    ) -> Self {
        Self { producer_id, slot, frames, rt: tokio::runtime::Handle::current() }
    }

    /// The consumed producer id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.producer_id
    }

    /// The frame receiver borrow (B1 weak promise: the newest frame is always delivered; a paused
    /// app may first see up to 3 stale frames -- capacity 3, overflow carried by the slot relay).
    pub fn frames(&mut self) -> &mut mpsc::Receiver<VideoFrame> {
        &mut self.frames
    }

    /// Hand over the bare receiver (the equivalent of the old `consume_video` return shape).
    ///
    /// Replay-deregistration semantics: this method consumes the handle and hands over the receiver -- the ledger slot's
    /// liveness predicate is `frame_tx` **receivers closed**, i.e. this path is declared dead the moment the handed-over
    /// receiver drops (handing over does not detach; holding the receiver = staying replay-eligible).
    #[must_use]
    pub fn into_receiver(self) -> mpsc::Receiver<VideoFrame> {
        self.frames
    }

    /// This path's video stats (the K4 gain: single-path readout, without the session summary).
    /// Never touches the QOE differential state (qoe_snapshot/on_qoe own it exclusively -- pulling and pushing never pollute each other's baselines).
    #[must_use]
    pub fn stats(&self) -> VideoStreamStats {
        fold_inbound_stats(self.slot.receiver_stats())
    }

    /// The current QOE snapshot (shares the differential state with [`Self::on_qoe`]; a pull is one tick).
    #[must_use]
    pub fn qoe_snapshot(&self) -> QoeSnapshot {
        let stats = fold_inbound_stats(self.slot.receiver_stats());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        self.slot.qoe_differ.lock().unwrap_or_else(|e| e.into_inner()).diff(&stats, now)
    }

    /// The QOE periodic callback (consumer-qoe-callback: mirrors the TRRO OnMediaState shape).
    ///
    /// The SDK's built-in cadence/differentials/conversion -- the callback receives a ready [`QoeSnapshot`]. Idempotent: re-registering
    /// replaces the previous callback; dropping the Consumer or `close(self)` stops it. The callback fires inside the SDK's
    /// cadence task -- **blocking inside the callback is forbidden** (plan §5 gate).
    pub fn on_qoe(
        &self,
        period: Duration,
        cb: Box<dyn Fn(QoeSnapshot) + Send + Sync>,
    ) -> tokio::task::JoinHandle<()> {
        self.on_qoe_inner(period, cb)
    }

    pub(crate) fn on_qoe_inner(
        &self,
        period: Duration,
        cb: Box<dyn Fn(QoeSnapshot) + Send + Sync>,
    ) -> tokio::task::JoinHandle<()> {
        // a sync fn -- the C++/FFI side calls it from any thread. The Handle was captured in Consumer::new
        // (the async consume() context) -- never taking current() here (PIT-216).
        let handle = self.rt.clone();
        let slot = Arc::clone(&self.slot);
        // B6: re-registration replaces the previous cadence task (the documented idempotency; the
        // old code spawned a second ticker that raced the differential baseline).
        if let Some(old) = slot.qoe_task.lock().unwrap_or_else(|e| e.into_inner()).take() {
            old.abort();
        }
        let task_slot = Arc::clone(&slot);
        let join = handle.spawn(async move {
            let mut tick = tokio::time::interval(period);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                // the slot dead (all app-side receivers dropped) -> stop the cadence
                if slot.is_dead() {
                    break;
                }
                let stats = fold_inbound_stats(slot.receiver_stats());
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let mut snap =
                    slot.qoe_differ.lock().unwrap_or_else(|e| e.into_inner()).diff(&stats, now);
                // rtt connection-level sample (no backend source/no succeeded pair -> None -> 0)
                if let Some(conn) = slot
                    .pc
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                    .and_then(|pc| pc.connection_stats())
                {
                    snap.rtt_ms = conn.rtt_ms.round() as u32;
                }
                // R2/T1.3: receive-side E2E with the defensive fold (clamp 9999 /
                // 5s freshness / stall freeze; 0 = no source ever).
                let e2e_sample = slot
                    .pc
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                    .and_then(|pc| pc.trailer_e2e_us());
                let last = slot.last_e2e_ms.load(std::sync::atomic::Ordering::Relaxed);
                let (folded, valid) = fold_e2e_sample(last, e2e_sample, now);
                slot.last_e2e_ms
                    .store(folded, std::sync::atomic::Ordering::Relaxed);
                snap.e2e_latency_ms = folded;
                snap.e2e_valid = valid;
                // V6 field logging (DEFAULT ON, opt-out MEDIASERVO_LATENCY_LOG=0): JSON to
                // stderr so capture never depends on the tracing filter / RUST_LOG.
                if latency_log_enabled() {
                    eprintln!(
                        "{{\"kind\":\"native_qoe\",\"ts_ms\":{now},\"e2e_ms\":{},\"e2e_valid\":{},\"rtt_ms\":{},\"jitter_ms\":{},\"loss_pct\":{},\"decode_ms\":{},\"fps\":{},\"kbps\":{},\"res\":\"{}x{}\"}}",
                        snap.e2e_latency_ms, snap.e2e_valid, snap.rtt_ms, snap.jitter_ms,
                        snap.lost_percent, snap.avg_decode_ms, snap.fps, snap.kbps, snap.width, snap.height
                    );
                }
                cb(snap);
            }
        });
        // Store only the abort handle (JoinHandle is not Clone); callers still own the handle they get back.
        *task_slot.qoe_task.lock().unwrap_or_else(|e| e.into_inner()) = Some(join.abort_handle());
        join
    }

    /// Actively withdraw this path (consumes self -> the receiver drops -> the slot declared dead, the replay no longer continues it).
    /// The pc is reclaimed with the session (same lifecycle semantics as the old `_pcs`).
    pub fn close(self) {
        // an empty body: self leaving scope drops the frames receiver + the slot Arc reference.
    }
}

#[cfg(test)]
mod qoe_tests {
    use super::*;
    use crate::session::VideoStreamStats;

    /// B6: re-registering on_qoe replaces the previous cadence task (documented idempotency).
    #[tokio::test]
    async fn on_qoe_replaces_the_previous_task() {
        let (tx, rx) = mpsc::channel(3);
        let slot = Arc::new(ConsumerSlot::new("p", tx));
        let consumer = Consumer {
            producer_id: "p".into(),
            slot,
            frames: rx,
            rt: tokio::runtime::Handle::current(),
        };
        let first = consumer.on_qoe(Duration::from_millis(10), Box::new(|_| {}));
        let second = consumer.on_qoe(Duration::from_millis(10), Box::new(|_| {}));
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(first.is_finished(), "the previous cadence must be aborted on re-registration");
        assert!(!second.is_finished(), "the latest cadence keeps running");
        second.abort();
    }

    #[test]
    fn e2e_fold_defenses() {
        // normal: fresh 120ms sample passes through (+0.5 rounding)
        assert_eq!(fold_e2e_sample(0, Some((1_000_000, 120_000, true)), 1_100), (120, true));
        // absurd 30s sample: invalid (do not present a clamped lie)
        assert_eq!(fold_e2e_sample(0, Some((1_000_000, 30_000_000, true)), 1_100), (0, false));
        // stale: sample older than 5s keeps the last good value but marks it invalid
        assert_eq!(fold_e2e_sample(777, Some((1_000_000, 120_000, true)), 7_000), (777, false));
        // stall: no sample keeps the last good value (freeze, invalid)
        assert_eq!(fold_e2e_sample(777, None, 1_100), (777, false));
        // clock skew: arrival before capture is flagged, never presented as 0
        assert_eq!(fold_e2e_sample(777, Some((1_000_000, 5_000, false)), 1_100), (777, false));
    }

    fn stats_of(bytes: u64, fps: f64, lost: u64, received: u64, decoded: u64) -> VideoStreamStats {
        VideoStreamStats {
            bytes_received: bytes,
            frames_per_second: fps,
            packets_lost: lost,
            packets_received: received,
            frames_decoded: decoded,
            frame_width: 1920,
            frame_height: 1080,
            ..VideoStreamStats::default()
        }
    }

    fn stats_with_decode(decoded: u64, total_decode_s: f64, jitter_s: f64) -> VideoStreamStats {
        VideoStreamStats {
            frames_decoded: decoded,
            total_decode_time: total_decode_s,
            jitter: jitter_s,
            ..VideoStreamStats::default()
        }
    }

    #[test]
    fn qoe_first_tick_emits_zero_placeholder() {
        // the PIT-2026-10-09 pin: baseline not built (last_ts=0), the first round returns 0 placeholders -- the consumer UI
        // pipeline recognizes the key on its first round (the old pull-style first-round absence + integer truncation = the root cause of the stuck-at-0 bitrate illusion).
        let mut d = QoeDiffer::default();
        let snap = d.diff(&stats_of(100_000, 30.0, 0, 1000, 60), 1_000);
        assert_eq!(snap.kbps, 0, "first round placeholder 0");
        assert_eq!(snap.fps, 30, "instantaneous values are real from the first round");
        assert_eq!(snap.decoded_total, 60);
        assert_eq!(snap.epoch, 0);
    }

    #[test]
    fn qoe_diff_rounds_and_scales() {
        // 300KB/1s = 2400 kbps; loss 2%
        let mut d = QoeDiffer::default();
        let _ = d.diff(&stats_of(0, 30.0, 0, 0, 0), 1_000);
        let snap = d.diff(&stats_of(300_000, 30.0, 20, 980, 120), 2_000);
        assert_eq!(snap.kbps, 2400);
        assert!((snap.lost_percent - 2.0).abs() < 1e-4, "lost% = 20/1000");
        assert_eq!(snap.decoded_total, 120);
    }

    #[test]
    fn qoe_epoch_bump_resets_baseline() {
        // the K1 replay swapping the pc -> bump_epoch: the next round returns 0 placeholders (break identification)
        let mut d = QoeDiffer::default();
        let _ = d.diff(&stats_of(0, 30.0, 0, 0, 0), 1_000);
        let mid = d.diff(&stats_of(300_000, 30.0, 0, 0, 0), 2_000);
        assert_eq!(mid.kbps, 2400);
        d.bump_epoch();
        let after = d.diff(&stats_of(900_000, 30.0, 0, 0, 0), 3_000);
        assert_eq!(after.epoch, 1);
        assert_eq!(after.kbps, 0, "first round returns 0 placeholders after renegotiation");
        let next = d.diff(&stats_of(1_200_000, 30.0, 0, 0, 0), 4_000);
        assert_eq!(next.kbps, 2400);
    }

    #[test]
    fn qoe_jitter_passes_through_ms() {
        // qoe-full-metrics: jitter seconds -> ms passthrough rounded (0.0037s -> 4ms)
        let mut d = QoeDiffer::default();
        let _ = d.diff(&stats_with_decode(60, 1.0, 0.0037), 1_000);
        let snap = d.diff(&stats_with_decode(120, 2.0, 0.0037), 2_000);
        assert_eq!(snap.jitter_ms, 4, "jitter*1000 rounded");
    }

    #[test]
    fn qoe_avg_decode_ratio() {
        // delta decode=1.0s / delta frames=100 -> 10ms/frame; first-round placeholder 0
        let mut d = QoeDiffer::default();
        let first = d.diff(&stats_with_decode(0, 0.0, 0.0), 1_000);
        assert_eq!(first.avg_decode_ms, 0, "first-round placeholder");
        let snap = d.diff(&stats_with_decode(100, 1.0, 0.0), 2_000);
        assert_eq!(snap.avg_decode_ms, 10);
        // no frame increments -> 0 (divide-by-zero guard)
        let flat = d.diff(&stats_with_decode(100, 1.5, 0.0), 3_000);
        assert_eq!(flat.avg_decode_ms, 0);
        // renegotiation reset (totalDecodeTime regressed) -> negative differentials clamped to 0
        d.bump_epoch();
        let _ = d.diff(&stats_with_decode(200, 0.5, 0.0), 4_000);
        let after = d.diff(&stats_with_decode(300, 0.7, 0.0), 5_000);
        assert_eq!(after.avg_decode_ms, 2, "(0.7-0.5)s/100f");
    }

    #[test]
    fn qoe_rtt_none_yields_zero() {
        // the diff layer's rtt stays 0 (connection_stats fills it at the tick); None -> stays 0
        let mut d = QoeDiffer::default();
        let snap = d.diff(&stats_of(300_000, 30.0, 0, 1000, 60), 2_000);
        assert_eq!(snap.rtt_ms, 0);
    }
}
