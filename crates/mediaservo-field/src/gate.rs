//! Publish gate: source-side media gate and publish-state machine (always / on_demand).

use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::time::Duration;

use mediaservo_common::protocol::{PublishMode, PublishStateKind, SignalingMessage};
use mediaservo_link::{SignalEvent, SignalSender};
use mediaservo_webrtc::stats::RTCStats;
use mediaservo_webrtc::traits::PeerConnectionApi;
use mediaservo_webrtc::{RTCPeerConnection, TrackSender};
use tokio::sync::broadcast;
use tokio::sync::{Mutex as AsyncMutex, watch};

use crate::error::FieldError;
use crate::session::{EventSender, SessionEvent};

/// Activation must produce and confirm a keyframe within this window; otherwise the gate
/// reports `Failed` and lets the server's same-generation retry drive re-activation.
const ACTIVATION_TIMEOUT: Duration = Duration::from_millis(3_000);
/// How long activation waits for a real outbound-rtp stats baseline before failing (`stats_unavailable`).
/// A missing OutboundRtp stat is unknown, never zero: an old cumulative count must not be mistaken for a new IDR.
const STATS_BASELINE_WAIT: Duration = Duration::from_millis(500);

/// Additive gate state exposed to SDK users (wire ack values are Dormant/Streaming/Failed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PublishingState {
    Dormant,
    Resuming,
    Streaming,
    Failed,
}

/// Result of one gate submission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FrameSubmit {
    Submitted,
    Skipped,
}

#[derive(Debug)]
struct GateState {
    state: PublishingState,
    generation: u64,
    active: bool,
    room_id: String,
    producer_id: String,
    failure_reason: Option<String>,
    demand_recv_ts_us: Option<i64>,
    first_idr_ts_us: Option<i64>,
}

pub(crate) struct GateInner {
    mode: StdMutex<PublishMode>,
    state: StdMutex<GateState>,
    pc: StdMutex<Option<RTCPeerConnection>>,
    sender: StdMutex<Option<TrackSender>>,
    track_id: StdMutex<Option<String>>,
    signal: StdMutex<Option<SignalSender>>,
    events: EventSender,
    watch_tx: watch::Sender<PublishingState>,
    submit_lock: AsyncMutex<()>,
}

/// Cloneable gate handle returned by `PushSession::publish_gate()`.
#[derive(Clone)]
pub struct PublishGate {
    pub(crate) inner: Arc<GateInner>,
}

fn hook_enabled(name: &str) -> bool {
    #[cfg(feature = "test-hooks")]
    {
        std::env::var(format!("ON_DEMAND_TEST_HOOK_{name}"))
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    }
    #[cfg(not(feature = "test-hooks"))]
    {
        let _ = name;
        false
    }
}

fn outbound_keyframes(pc: &RTCPeerConnection, track_id: &str) -> Option<u32> {
    if hook_enabled("MISSING_STATS") {
        return None;
    }
    pc.sender_get_stats(track_id).into_iter().find_map(|s| match s {
        RTCStats::OutboundRtp(o) => Some(o.key_frames_encoded),
        _ => None,
    })
}

async fn await_keyframe_baseline(pc: &RTCPeerConnection, track_id: &str) -> Option<u32> {
    let deadline = tokio::time::Instant::now() + STATS_BASELINE_WAIT;
    loop {
        if let Some(v) = outbound_keyframes(pc, track_id) {
            return Some(v);
        }
        if tokio::time::Instant::now() >= deadline {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

impl PublishGate {
    pub(crate) fn new(mode: PublishMode, events: EventSender) -> Self {
        let initial = match mode {
            PublishMode::Always => PublishingState::Streaming,
            PublishMode::OnDemand => PublishingState::Dormant,
            _ => PublishingState::Dormant,
        };
        let (watch_tx, _) = watch::channel(initial);
        Self {
            inner: Arc::new(GateInner {
                mode: StdMutex::new(mode),
                state: StdMutex::new(GateState {
                    state: initial,
                    generation: 0,
                    active: mode == PublishMode::Always,
                    room_id: String::new(),
                    producer_id: String::new(),
                    failure_reason: None,
                    demand_recv_ts_us: None,
                    first_idr_ts_us: None,
                }),
                pc: StdMutex::new(None),
                sender: StdMutex::new(None),
                track_id: StdMutex::new(None),
                signal: StdMutex::new(None),
                events,
                watch_tx,
                submit_lock: AsyncMutex::new(()),
            }),
        }
    }

    pub(crate) fn set_mode(&self, mode: PublishMode) -> Result<(), FieldError> {
        if self.inner.pc.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            return Err(FieldError::InvalidState(
                "publish_mode must be set before publish_video".into(),
            ));
        }
        *self.inner.mode.lock().unwrap_or_else(|e| e.into_inner()) = mode;
        let state = match mode {
            PublishMode::Always => PublishingState::Streaming,
            PublishMode::OnDemand => PublishingState::Dormant,
            _ => PublishingState::Dormant,
        };
        {
            let mut st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            st.state = state;
            st.active = mode == PublishMode::Always;
        }
        let _ = self.inner.watch_tx.send(state);
        Ok(())
    }

    pub(crate) fn attach(
        &self,
        room_id: String,
        pc: RTCPeerConnection,
        sender: TrackSender,
        track_id: String,
        signal: SignalSender,
    ) {
        *self.inner.pc.lock().unwrap_or_else(|e| e.into_inner()) = Some(pc);
        *self.inner.sender.lock().unwrap_or_else(|e| e.into_inner()) = Some(sender);
        *self.inner.track_id.lock().unwrap_or_else(|e| e.into_inner()) = Some(track_id);
        *self.inner.signal.lock().unwrap_or_else(|e| e.into_inner()) = Some(signal);
        let mut st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        st.room_id = room_id;
    }

    /// Current publishing state.
    pub fn state(&self) -> PublishingState {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).state
    }

    /// Current demand generation (0 before first demand / always mode).
    pub fn generation(&self) -> u64 {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).generation
    }

    /// Current producer id from demand (empty before the first demand).
    pub fn producer_id(&self) -> String {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).producer_id.clone()
    }

    /// CLOCK_MONOTONIC microseconds when the latest matching demand was received.
    pub fn demand_recv_ts_us(&self) -> Option<i64> {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).demand_recv_ts_us
    }

    /// CLOCK_MONOTONIC microseconds when the latest activation's first IDR was confirmed.
    pub fn first_idr_ts_us(&self) -> Option<i64> {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).first_idr_ts_us
    }

    /// Whether media submissions are currently accepted.
    pub fn is_active(&self) -> bool {
        let st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        st.active && matches!(st.state, PublishingState::Resuming | PublishingState::Streaming)
    }

    /// Wait for the next state change and return the new state.
    pub async fn wait_state_change(&self) -> PublishingState {
        let mut rx = self.inner.watch_tx.subscribe();
        let current = *rx.borrow();
        loop {
            if rx.changed().await.is_err() {
                return self.state();
            }
            let now = *rx.borrow();
            if now != current {
                return now;
            }
        }
    }

    fn set_state_locked(&self, st: &mut GateState, new: PublishingState) {
        if st.state != new {
            st.state = new;
            let _ = self.inner.watch_tx.send(new);
        }
    }

    fn emit_state(&self, state: PublishingState, generation: u64) {
        let _ = self.inner.events.send(SessionEvent::PublishingStateChanged { state, generation });
    }

    async fn send_publish_state(
        &self,
        room_id: &str,
        producer_id: &str,
        generation: u64,
        state: PublishStateKind,
        reason: Option<String>,
    ) {
        let sender = self.inner.signal.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some(sender) = sender else {
            return;
        };
        let msg = SignalingMessage::PublishState {
            room_id: room_id.to_string(),
            producer_id: producer_id.to_string(),
            generation,
            state,
            reason,
        };
        if let Err(e) = sender.send(msg).await {
            tracing::warn!("PublishState send failed: {e}");
        }
    }

    async fn handle_demand(&self, active: bool, generation: u64) {
        let mode = *self.inner.mode.lock().unwrap_or_else(|e| e.into_inner());
        if mode == PublishMode::Always {
            tracing::debug!("always host ignoring inbound PublishDemand gen={generation}");
            return;
        }
        tracing::info!("gate handle_demand active={active} generation={generation}");
        if !active {
            // Stop: close the gate, wait for in-flight submissions, then ack dormant.
            let _inflight = self.inner.submit_lock.lock().await;
            let (room_id, producer_id, already_dormant, stale) = {
                let mut st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                if generation < st.generation {
                    (st.room_id.clone(), st.producer_id.clone(), false, true)
                } else if st.state == PublishingState::Dormant && st.generation == generation {
                    let r = (st.room_id.clone(), st.producer_id.clone(), true, false);
                    st.active = false;
                    r
                } else {
                    st.generation = generation;
                    st.active = false;
                    st.failure_reason = None;
                    self.set_state_locked(&mut st, PublishingState::Dormant);
                    (st.room_id.clone(), st.producer_id.clone(), false, false)
                }
            };
            if stale {
                return;
            }
            if !already_dormant {
                self.emit_state(PublishingState::Dormant, generation);
            }
            self.send_publish_state(
                &room_id,
                &producer_id,
                generation,
                PublishStateKind::Dormant,
                None,
            )
            .await;
            return;
        }

        // Active demand: validate/stale handling and decide whether to (re)start activation.
        let (room_id, producer_id, need_start, already_streaming) = {
            let mut st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            if generation < st.generation {
                tracing::debug!(
                    "stale active PublishDemand gen={generation} current={}",
                    st.generation
                );
                return;
            }
            if generation == st.generation {
                match st.state {
                    PublishingState::Streaming => {
                        (st.room_id.clone(), st.producer_id.clone(), false, true)
                    }
                    PublishingState::Resuming => {
                        // Idempotent duplicate of an in-flight activation: do not restart / re-request.
                        (String::new(), String::new(), false, false)
                    }
                    PublishingState::Dormant | PublishingState::Failed => {
                        // Re-activation (failed retry or same-gen retry after dormant) starts fresh.
                        st.active = true;
                        st.failure_reason = None;
                        st.demand_recv_ts_us = Some(mediaservo_common::time::monotonic_us());
                        st.first_idr_ts_us = None;
                        self.set_state_locked(&mut st, PublishingState::Resuming);
                        (st.room_id.clone(), st.producer_id.clone(), true, false)
                    }
                }
            } else {
                st.generation = generation;
                st.active = true;
                st.failure_reason = None;
                st.demand_recv_ts_us = Some(mediaservo_common::time::monotonic_us());
                st.first_idr_ts_us = None;
                self.set_state_locked(&mut st, PublishingState::Resuming);
                (st.room_id.clone(), st.producer_id.clone(), true, false)
            }
        };
        if already_streaming {
            self.send_publish_state(
                &room_id,
                &producer_id,
                generation,
                PublishStateKind::Streaming,
                None,
            )
            .await;
            return;
        }
        if !need_start {
            return;
        }
        tracing::info!("gate active demand -> activation generation={generation}");
        self.emit_state(PublishingState::Resuming, generation);
        self.start_activation(generation).await;
    }

    async fn start_activation(&self, generation: u64) {
        let (room_id, producer_id) = {
            let st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            (st.room_id.clone(), st.producer_id.clone())
        };
        // Failure injection: request_key_frame disabled/failed.
        if hook_enabled("FAIL_REQUEST_KEY_FRAME") {
            self.fail_activation(&room_id, &producer_id, generation, "request_key_frame_failed")
                .await;
            return;
        }
        let pc = self.inner.pc.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let track_id = self
            .inner
            .track_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_default();
        let (Some(pc), false) = (pc, track_id.is_empty()) else {
            self.fail_activation(&room_id, &producer_id, generation, "not_published").await;
            return;
        };
        let Some(baseline) = await_keyframe_baseline(&pc, &track_id).await else {
            self.fail_activation(&room_id, &producer_id, generation, "stats_unavailable").await;
            return;
        };
        if !hook_enabled("BLOCK_RESUME")
            && let Err(e) = pc.request_key_frame(&track_id)
        {
            tracing::warn!("request_key_frame failed: {e}");
            self.fail_activation(&room_id, &producer_id, generation, "request_key_frame_failed")
                .await;
            return;
        }
        let inner = Arc::clone(&self.inner);
        let gate = self.clone();
        tokio::spawn(async move {
            let block_idr = hook_enabled("BLOCK_IDR");
            let block_resume = hook_enabled("BLOCK_RESUME");
            let drop_first = hook_enabled("DROP_FIRST_KEYFRAME");
            let mut target = baseline.saturating_add(1);
            let mut dropped_once = false;
            let deadline = tokio::time::Instant::now() + ACTIVATION_TIMEOUT;
            loop {
                tokio::time::sleep(Duration::from_millis(50)).await;
                {
                    let st = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    if st.generation != generation
                        || !st.active
                        || st.state != PublishingState::Resuming
                    {
                        return;
                    }
                }
                if tokio::time::Instant::now() >= deadline {
                    gate.fail_activation(&room_id, &producer_id, generation, "idr_timeout").await;
                    return;
                }
                if block_idr || block_resume {
                    continue;
                }
                let Some(keys) = outbound_keyframes(&pc, &track_id) else {
                    continue;
                };
                if keys < target {
                    continue;
                }
                if drop_first && !dropped_once {
                    dropped_once = true;
                    target = keys.saturating_add(1);
                    continue;
                }
                {
                    let mut st = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    if st.generation != generation
                        || !st.active
                        || st.state != PublishingState::Resuming
                    {
                        return;
                    }
                    st.first_idr_ts_us = Some(mediaservo_common::time::monotonic_us());
                    gate.set_state_locked(&mut st, PublishingState::Streaming);
                }
                gate.emit_state(PublishingState::Streaming, generation);
                gate.send_publish_state(
                    &room_id,
                    &producer_id,
                    generation,
                    PublishStateKind::Streaming,
                    None,
                )
                .await;
                return;
            }
        });
    }

    async fn fail_activation(
        &self,
        room_id: &str,
        producer_id: &str,
        generation: u64,
        reason: &str,
    ) {
        tracing::warn!("gate activation failed: {reason} (generation={generation})");
        {
            let mut st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            if st.generation != generation {
                return;
            }
            st.active = false;
            st.failure_reason = Some(reason.to_string());
            self.set_state_locked(&mut st, PublishingState::Failed);
        }
        self.emit_state(PublishingState::Failed, generation);
        self.send_publish_state(
            room_id,
            producer_id,
            generation,
            PublishStateKind::Failed,
            Some(reason.to_string()),
        )
        .await;
    }

    /// Submit an I420 frame through the gate. Dormant/Failed -> Skipped (no encode/RTP);
    /// Resuming/Streaming -> Submitted (serialized with stop-ack ordering).
    pub async fn submit_video_i420(
        &self,
        data: &[u8],
        width: u32,
        height: u32,
        ts_us: Option<i64>,
    ) -> Result<FrameSubmit, FieldError> {
        let _serial = self.inner.submit_lock.lock().await;
        let mode = *self.inner.mode.lock().unwrap_or_else(|e| e.into_inner());
        {
            let st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            let open = match mode {
                PublishMode::Always => st.state == PublishingState::Streaming,
                PublishMode::OnDemand => {
                    st.active
                        && matches!(
                            st.state,
                            PublishingState::Resuming | PublishingState::Streaming
                        )
                }
                _ => false,
            };
            if !open {
                return Ok(FrameSubmit::Skipped);
            }
        }
        let sender = self.inner.sender.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some(sender) = sender else {
            return Err(FieldError::InvalidState("publish_video first (no video track)".into()));
        };
        sender
            .write_raw_i420_with_ts(data, width, height, ts_us)
            .await
            .map_err(|e| FieldError::WebRtc(format!("write frame: {e}")))?;
        Ok(FrameSubmit::Submitted)
    }

    pub(crate) fn shutdown(&self) {
        *self.inner.signal.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub(crate) fn spawn_pump(
        &self,
        mut events: broadcast::Receiver<SignalEvent>,
    ) -> tokio::task::JoinHandle<()> {
        let gate = self.clone();
        tokio::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(SignalEvent::Message(SignalingMessage::PublishDemand {
                        room_id,
                        producer_id,
                        active,
                        generation,
                        ..
                    })) => {
                        // Server only sends PublishDemand on negotiated >= v5 connections.
                        {
                            let mut st = gate.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                            if !st.room_id.is_empty() && st.room_id != room_id {
                                continue;
                            }
                            st.room_id = room_id;
                            st.producer_id = producer_id;
                            st.demand_recv_ts_us = Some(mediaservo_common::time::monotonic_us());
                        }
                        gate.handle_demand(active, generation).await;
                    }
                    Ok(SignalEvent::Disconnected { reason }) => {
                        tracing::warn!("gate pump disconnected: {reason}");
                        break;
                    }
                    Ok(_) => {}
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        tracing::warn!("gate pump lagged {n}");
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        })
    }
}
