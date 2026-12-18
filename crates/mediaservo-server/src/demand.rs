//! Pure on-demand publishing state machine (desired/observed + generation).
//!
//! No I/O and no mediasoup calls: callers feed events (sink add/remove, host ack,
//! timer tick) and execute the returned actions (send PublishDemand, request a
//! consumer keyframe, arm timers). floor owns mediasoup producer.pause/resume.

use std::collections::BTreeSet;

use mediaservo_common::config::DemandConfig;
use mediaservo_common::protocol::{PublishMode, PublishStateKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemandState {
    Dormant,
    Activating,
    Streaming,
    Draining,
}

impl DemandState {
    pub fn as_str(self) -> &'static str {
        match self {
            DemandState::Dormant => "dormant",
            DemandState::Activating => "activating",
            DemandState::Streaming => "streaming",
            DemandState::Draining => "draining",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DemandAction {
    SendPublishDemand { active: bool, generation: u64, reason: String },
    RequestKeyFrame { consumer_id: String },
    ScheduleGrace { delay_ms: u64, generation: u64 },
    ScheduleRetry { delay_ms: u64, generation: u64 },
    CancelGrace,
    CancelRetry,
    AuditFailure { generation: u64, reason: String },
}

#[derive(Debug)]
pub struct DemandController {
    mode: PublishMode,
    config: DemandConfig,
    state: DemandState,
    /// Last state reported by the host for `desired_generation` (None before first ack).
    host_state: Option<PublishStateKind>,
    /// Host last acked generation (for staleness diagnostics/tests).
    host_generation: Option<u64>,
    desired_active: bool,
    desired_generation: u64,
    /// Consumers currently attached to this producer.
    consumers: BTreeSet<String>,
    /// Video consumers awaiting the first streaming ack (keyframe fan-out set).
    keyframe_pending: BTreeSet<String>,
    grace_deadline_ms: Option<u64>,
    retry_deadline_ms: Option<u64>,
    next_retry_delay_ms: u64,
    last_failure_reason: Option<String>,
}

impl DemandController {
    /// Create a controller and return the initial reconciliation actions.
    /// On-demand producers start with an explicit inactive snapshot (generation 0).
    /// `now_ms` is the caller's absolute monotonic millisecond clock (same clock used by `tick`).
    pub fn new(mode: PublishMode, config: DemandConfig, now_ms: u64) -> (Self, Vec<DemandAction>) {
        let mut c = Self {
            mode,
            config,
            state: DemandState::Dormant,
            host_state: None,
            host_generation: None,
            desired_active: false,
            desired_generation: 0,
            consumers: BTreeSet::new(),
            keyframe_pending: BTreeSet::new(),
            grace_deadline_ms: None,
            retry_deadline_ms: None,
            next_retry_delay_ms: config.retry_initial_ms,
            last_failure_reason: None,
        };
        let actions = if mode == PublishMode::OnDemand {
            // Generation 0 inactive snapshot is retried until the host acks dormant (host may be absent briefly).
            c.arm_retry(now_ms);
            vec![DemandAction::SendPublishDemand {
                active: false,
                generation: 0,
                reason: "initial_snapshot".into(),
            }]
        } else {
            Vec::new()
        };
        (c, actions)
    }

    pub fn mode(&self) -> PublishMode {
        self.mode
    }
    pub fn state(&self) -> DemandState {
        self.state
    }
    pub fn host_state(&self) -> Option<PublishStateKind> {
        self.host_state
    }
    pub fn host_generation(&self) -> Option<u64> {
        self.host_generation
    }
    pub fn desired_active(&self) -> bool {
        self.desired_active
    }
    pub fn desired_generation(&self) -> u64 {
        self.desired_generation
    }
    pub fn consumer_count(&self) -> usize {
        self.consumers.len()
    }
    pub fn pending_keyframes(&self) -> usize {
        self.keyframe_pending.len()
    }
    pub fn last_failure_reason(&self) -> Option<&str> {
        self.last_failure_reason.as_deref()
    }
    /// Earliest armed timer deadline (ms) so the caller can sleep/tick accordingly.
    pub fn next_deadline_ms(&self) -> Option<u64> {
        match (self.grace_deadline_ms, self.retry_deadline_ms) {
            (Some(g), Some(r)) => Some(g.min(r)),
            (Some(g), None) => Some(g),
            (None, Some(r)) => Some(r),
            (None, None) => None,
        }
    }

    fn arm_retry(&mut self, now_ms: u64) {
        let delay = self.next_retry_delay_ms.max(self.config.retry_initial_ms);
        self.retry_deadline_ms = Some(now_ms.saturating_add(delay));
    }

    fn advance_retry_delay(&mut self) {
        self.next_retry_delay_ms =
            (self.next_retry_delay_ms.saturating_mul(2)).min(self.config.retry_max_ms);
    }

    fn reset_retry_delay(&mut self) {
        self.next_retry_delay_ms = self.config.retry_initial_ms;
    }

    fn send_demand(&mut self, active: bool, reason: &str, now_ms: u64) -> DemandAction {
        self.arm_retry(now_ms);
        DemandAction::SendPublishDemand {
            active,
            generation: self.desired_generation,
            reason: reason.to_string(),
        }
    }

    /// A consumer was created for this producer. `is_video` controls keyframe requests.
    pub fn sink_added(
        &mut self,
        consumer_id: &str,
        is_video: bool,
        now_ms: u64,
    ) -> Vec<DemandAction> {
        let mut actions = Vec::new();
        if self.mode == PublishMode::Always {
            self.consumers.insert(consumer_id.to_string());
            if is_video {
                actions
                    .push(DemandAction::RequestKeyFrame { consumer_id: consumer_id.to_string() });
            }
            return actions;
        }
        self.consumers.insert(consumer_id.to_string());
        if is_video {
            let host_streaming = self.host_state == Some(PublishStateKind::Streaming);
            if self.state == DemandState::Streaming || host_streaming {
                actions
                    .push(DemandAction::RequestKeyFrame { consumer_id: consumer_id.to_string() });
            } else {
                self.keyframe_pending.insert(consumer_id.to_string());
            }
        }
        match self.state {
            DemandState::Dormant => {
                self.desired_active = true;
                self.desired_generation = self.desired_generation.saturating_add(1);
                self.state = DemandState::Activating;
                self.grace_deadline_ms = None;
                self.retry_deadline_ms = None;
                self.reset_retry_delay();
                self.host_state = None;
                actions.push(self.send_demand(true, "sink_added", now_ms));
            }
            DemandState::Draining => {
                let had_grace = self.grace_deadline_ms.take().is_some();
                if had_grace {
                    actions.push(DemandAction::CancelGrace);
                }
                if self.desired_active {
                    // Grace had not expired (no inactive was sent): cancel drain, keep generation.
                    self.state = if self.host_state == Some(PublishStateKind::Streaming) {
                        DemandState::Streaming
                    } else {
                        DemandState::Activating
                    };
                } else {
                    // Inactive had already been sent: false->true bumps generation and supersedes it.
                    self.desired_active = true;
                    self.desired_generation = self.desired_generation.saturating_add(1);
                    self.state = DemandState::Activating;
                    self.retry_deadline_ms = None;
                    self.reset_retry_delay();
                    self.host_state = None;
                    actions.push(self.send_demand(true, "sink_returned", now_ms));
                }
            }
            DemandState::Activating | DemandState::Streaming => {}
        }
        actions
    }

    /// A consumer was removed/closed.
    pub fn sink_removed(&mut self, consumer_id: &str, now_ms: u64) -> Vec<DemandAction> {
        self.consumers.remove(consumer_id);
        self.keyframe_pending.remove(consumer_id);
        if self.mode == PublishMode::Always {
            return Vec::new();
        }
        if !self.consumers.is_empty() {
            return Vec::new();
        }
        let mut actions = Vec::new();
        if matches!(self.state, DemandState::Activating | DemandState::Streaming) {
            if self.config.grace_ms == 0 {
                self.expire_grace(now_ms, &mut actions);
            } else {
                self.state = DemandState::Draining;
                let deadline = now_ms.saturating_add(self.config.grace_ms);
                self.grace_deadline_ms = Some(deadline);
                actions.push(DemandAction::ScheduleGrace {
                    delay_ms: self.config.grace_ms,
                    generation: self.desired_generation,
                });
            }
        }
        actions
    }

    fn expire_grace(&mut self, now_ms: u64, actions: &mut Vec<DemandAction>) {
        self.grace_deadline_ms = None;
        if self.desired_active {
            self.desired_active = false;
            self.desired_generation = self.desired_generation.saturating_add(1);
            self.retry_deadline_ms = None;
            self.reset_retry_delay();
            self.host_state = None;
            self.state = DemandState::Draining;
            actions.push(self.send_demand(false, "drain_expired", now_ms));
        }
    }

    /// Advance timers to `now_ms` (grace expiry / retry backoff).
    pub fn tick(&mut self, now_ms: u64) -> Vec<DemandAction> {
        if self.mode == PublishMode::Always {
            return Vec::new();
        }
        let mut actions = Vec::new();
        if let Some(deadline) = self.grace_deadline_ms
            && now_ms >= deadline
        {
            self.expire_grace(now_ms, &mut actions);
        }
        if let Some(deadline) = self.retry_deadline_ms
            && now_ms >= deadline
            && (self.state == DemandState::Activating
                || (self.state == DemandState::Draining && !self.desired_active)
                || (self.state == DemandState::Dormant
                    && !self.desired_active
                    && self.host_state != Some(PublishStateKind::Dormant)))
        {
            // Re-send the same generation (idempotent retry), then back off for the next attempt.
            self.retry_deadline_ms = None;
            let delay = self.next_retry_delay_ms;
            let active = self.desired_active;
            let generation = self.desired_generation;
            actions.push(DemandAction::SendPublishDemand {
                active,
                generation,
                reason: "retry".into(),
            });
            actions.push(DemandAction::ScheduleRetry { delay_ms: delay, generation });
            self.advance_retry_delay();
            let next = self.next_retry_delay_ms.max(self.config.retry_initial_ms);
            // Schedule the following attempt after the *next* delay (250 -> 500 -> 1000 -> 2000 -> 2000).
            self.retry_deadline_ms = Some(now_ms.saturating_add(next));
        }
        actions
    }

    /// Host reported a PublishState ack.
    pub fn ack(
        &mut self,
        state: PublishStateKind,
        generation: u64,
        reason: Option<String>,
        now_ms: u64,
    ) -> Vec<DemandAction> {
        if self.mode == PublishMode::Always {
            return Vec::new();
        }
        if generation != self.desired_generation {
            return Vec::new();
        }
        let mut actions = Vec::new();
        match state {
            PublishStateKind::Dormant => {
                if self.desired_active {
                    return Vec::new();
                }
                if self.host_state == Some(PublishStateKind::Dormant) {
                    return Vec::new();
                }
                self.host_state = Some(PublishStateKind::Dormant);
                self.host_generation = Some(generation);
                self.state = DemandState::Dormant;
                self.retry_deadline_ms = None;
                self.grace_deadline_ms = None;
                self.reset_retry_delay();
                actions.push(DemandAction::CancelRetry);
            }
            PublishStateKind::Streaming => {
                if !self.desired_active {
                    return Vec::new();
                }
                if self.host_state == Some(PublishStateKind::Streaming) {
                    return Vec::new();
                }
                let draining_empty =
                    self.state == DemandState::Draining && self.consumers.is_empty();
                self.host_state = Some(PublishStateKind::Streaming);
                self.host_generation = Some(generation);
                // A late streaming ack racing the last consumer's removal must not cancel the
                // drain grace: the host is streaming but there are no sinks left, so keep the
                // existing grace deadline armed and let it expire to an inactive generation.
                if !draining_empty {
                    self.state = DemandState::Streaming;
                    self.grace_deadline_ms = None;
                }
                self.retry_deadline_ms = None;
                self.reset_retry_delay();
                actions.push(DemandAction::CancelRetry);
                let pending: Vec<String> = self
                    .keyframe_pending
                    .iter()
                    .filter(|id| self.consumers.contains(*id))
                    .cloned()
                    .collect();
                self.keyframe_pending.clear();
                for consumer_id in pending {
                    actions.push(DemandAction::RequestKeyFrame { consumer_id });
                }
            }
            PublishStateKind::Failed => {
                self.host_state = Some(PublishStateKind::Failed);
                self.host_generation = Some(generation);
                self.last_failure_reason = reason.clone();
                actions.push(DemandAction::AuditFailure {
                    generation,
                    reason: reason.unwrap_or_else(|| "failed".into()),
                });
                // Keep retrying the same generation (never permanent give-up while a sink/awaiting inactive exists).
                if self.retry_deadline_ms.is_none() {
                    self.reset_retry_delay();
                    self.arm_retry(now_ms);
                    actions.push(DemandAction::ScheduleRetry {
                        delay_ms: self.next_retry_delay_ms,
                        generation,
                    });
                }
            }
        }
        actions
    }

    /// Host connection vanished: stop retrying (connection cleanup owns the producer).
    pub fn host_disconnected(&mut self) -> Vec<DemandAction> {
        self.retry_deadline_ms = None;
        self.grace_deadline_ms = None;
        vec![DemandAction::CancelRetry, DemandAction::CancelGrace]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> DemandConfig {
        DemandConfig::default()
    }

    fn new_on_demand() -> (DemandController, Vec<DemandAction>) {
        DemandController::new(PublishMode::OnDemand, cfg(), 0)
    }

    #[test]
    fn always_mode_never_gates() {
        let (mut c, init) = DemandController::new(PublishMode::Always, cfg(), 0);
        assert!(init.is_empty());
        assert_eq!(c.state(), DemandState::Dormant);
        assert_eq!(c.desired_generation(), 0);
        let a = c.sink_added("c1", true, 1_000);
        assert_eq!(a, vec![DemandAction::RequestKeyFrame { consumer_id: "c1".into() }]);
        assert_eq!(c.desired_generation(), 0);
        assert!(!c.desired_active());
        assert!(c.tick(10_000).is_empty());
        assert!(c.sink_removed("c1", 11_000).is_empty());
        assert!(c.ack(PublishStateKind::Streaming, 0, None, 12_000).is_empty());
        assert_eq!(c.state(), DemandState::Dormant);
    }

    #[test]
    fn initial_snapshot_inactive_generation_zero() {
        let (c, init) = new_on_demand();
        assert_eq!(c.state(), DemandState::Dormant);
        assert!(!c.desired_active());
        assert_eq!(c.desired_generation(), 0);
        assert_eq!(
            init,
            vec![DemandAction::SendPublishDemand {
                active: false,
                generation: 0,
                reason: "initial_snapshot".into()
            }]
        );
        assert!(c.next_deadline_ms().is_some(), "inactive snapshot is retried until acked");
    }

    #[test]
    fn initial_inactive_snapshot_retries_in_dormant_until_acked() {
        let (mut c, init) = DemandController::new(PublishMode::OnDemand, cfg(), 1_000);
        assert_eq!(init.len(), 1);
        let deadline = c.next_deadline_ms().expect("initial snapshot arms retry");
        assert_eq!(deadline, 1_000 + cfg().retry_initial_ms);
        assert!(c.tick(deadline - 1).is_empty(), "retry must wait for its deadline");
        let a = c.tick(deadline);
        assert!(
            a.iter().any(|x| matches!(
                x,
                DemandAction::SendPublishDemand { active: false, generation: 0, .. }
            )),
            "dormant initial snapshot must retry same generation: {a:?}"
        );
        assert!(
            a.iter()
                .any(|x| matches!(x, DemandAction::ScheduleRetry { delay_ms: 250, generation: 0 }))
        );
        let a = c.ack(PublishStateKind::Dormant, 0, None, deadline + 10);
        assert!(a.contains(&DemandAction::CancelRetry));
        assert!(c.next_deadline_ms().is_none());
        assert!(c.tick(deadline + 10_000).is_empty(), "acked dormant stops retry");
    }

    #[test]
    fn first_sink_activates_generation_one() {
        let (mut c, _init) = new_on_demand();
        let a = c.sink_added("c1", true, 1_000);
        assert_eq!(
            a,
            vec![DemandAction::SendPublishDemand {
                active: true,
                generation: 1,
                reason: "sink_added".into()
            }]
        );
        assert_eq!(c.state(), DemandState::Activating);
        assert_eq!(c.desired_generation(), 1);
        assert_eq!(c.pending_keyframes(), 1);
        let a = c.ack(PublishStateKind::Streaming, 1, None, 1_500);
        assert!(a.contains(&DemandAction::RequestKeyFrame { consumer_id: "c1".into() }));
        assert_eq!(c.state(), DemandState::Streaming);
        assert_eq!(c.pending_keyframes(), 0);
    }

    #[test]
    fn cancel_in_flight_supersedes_inactive_generation() {
        let (mut c, _init) = new_on_demand();
        c.sink_added("c1", true, 0);
        // In-flight active gen=1; last sink leaves -> draining with grace.
        let a = c.sink_removed("c1", 100);
        assert_eq!(a, vec![DemandAction::ScheduleGrace { delay_ms: 3000, generation: 1 }]);
        assert_eq!(c.state(), DemandState::Draining);
        let a = c.tick(3_100);
        assert_eq!(
            a,
            vec![DemandAction::SendPublishDemand {
                active: false,
                generation: 2,
                reason: "drain_expired".into()
            }]
        );
        assert_eq!(c.desired_generation(), 2);
        // Late streaming ack for superseded gen=1 is stale and ignored.
        assert!(c.ack(PublishStateKind::Streaming, 1, None, 3_200).is_empty());
        assert_eq!(c.state(), DemandState::Draining);
        let a = c.ack(PublishStateKind::Dormant, 2, None, 3_300);
        assert!(a.contains(&DemandAction::CancelRetry));
        assert_eq!(c.state(), DemandState::Dormant);
        assert_eq!(c.host_state(), Some(PublishStateKind::Dormant));
    }

    #[test]
    fn streaming_ack_during_draining_keeps_grace_armed() {
        let (mut c, _init) = new_on_demand();
        c.sink_added("c1", true, 1_000);
        let a = c.sink_removed("c1", 1_100);
        assert!(a.iter().any(|x| matches!(x, DemandAction::ScheduleGrace { .. })));
        // Late streaming ack arrives after the sink already left (race).
        let a = c.ack(PublishStateKind::Streaming, 1, None, 1_200);
        assert!(a.contains(&DemandAction::CancelRetry));
        assert_eq!(c.state(), DemandState::Draining, "grace must stay armed");
        assert_eq!(c.next_deadline_ms(), Some(4_100));
        let a = c.tick(4_100);
        assert!(
            a.iter().any(|x| matches!(
                x,
                DemandAction::SendPublishDemand { active: false, generation: 2, .. }
            )),
            "grace expiry after late ack must stop the stream: {a:?}"
        );
    }

    #[test]
    fn drain_grace_cancel_keeps_generation() {
        let (mut c, _init) = new_on_demand();
        c.sink_added("c1", true, 0);
        c.ack(PublishStateKind::Streaming, 1, None, 100);
        let a = c.sink_removed("c1", 200);
        assert_eq!(a, vec![DemandAction::ScheduleGrace { delay_ms: 3000, generation: 1 }]);
        assert_eq!(c.state(), DemandState::Draining);
        // New sink returns inside grace: cancel drain, keep generation 1, immediate keyframe (observed streaming).
        let a = c.sink_added("c2", true, 1_000);
        assert_eq!(c.desired_generation(), 1);
        assert_eq!(c.state(), DemandState::Streaming);
        assert!(a.contains(&DemandAction::CancelGrace));
        assert!(a.contains(&DemandAction::RequestKeyFrame { consumer_id: "c2".into() }));
        assert!(
            !a.iter().any(|x| matches!(x, DemandAction::SendPublishDemand { .. })),
            "cancel inside grace must not bump/send a new generation: {a:?}"
        );
        assert_eq!(c.pending_keyframes(), 0);
    }

    #[test]
    fn drain_expiry_sends_inactive_generation() {
        let (mut c, _init) = new_on_demand();
        c.sink_added("c1", true, 0);
        c.ack(PublishStateKind::Streaming, 1, None, 50);
        c.sink_removed("c1", 100);
        assert_eq!(c.state(), DemandState::Draining);
        assert!(c.tick(3_099).is_empty(), "before grace deadline");
        let a = c.tick(3_100);
        assert_eq!(
            a,
            vec![DemandAction::SendPublishDemand {
                active: false,
                generation: 2,
                reason: "drain_expired".into()
            }]
        );
        assert_eq!(c.desired_generation(), 2);
        assert!(!c.desired_active());
        assert_eq!(c.state(), DemandState::Draining);
    }

    #[test]
    fn drain_expiry_then_new_sink_generation_two() {
        let (mut c, _init) = new_on_demand();
        c.sink_added("c1", true, 0);
        c.ack(PublishStateKind::Streaming, 1, None, 50);
        c.sink_removed("c1", 100);
        let a = c.tick(3_100);
        assert_eq!(
            a,
            vec![DemandAction::SendPublishDemand {
                active: false,
                generation: 2,
                reason: "drain_expired".into()
            }]
        );
        // Inactive gen=2 sent (not yet acked); new sink arrives -> restore desired active at gen=3 (+2 from gen=1).
        let a = c.sink_added("c2", true, 3_500);
        assert_eq!(
            a,
            vec![DemandAction::SendPublishDemand {
                active: true,
                generation: 3,
                reason: "sink_returned".into()
            }]
        );
        assert_eq!(c.desired_generation(), 3);
        assert_eq!(c.state(), DemandState::Activating);
        // Host streams; pending keyframe for c2 is fanned out on the matching ack.
        let a = c.ack(PublishStateKind::Streaming, 3, None, 3_700);
        assert!(a.contains(&DemandAction::RequestKeyFrame { consumer_id: "c2".into() }));
    }

    #[test]
    fn retry_same_generation_with_capped_backoff() {
        let (mut c, _init) = new_on_demand();
        let a = c.sink_added("c1", true, 0);
        assert!(matches!(
            a[0],
            DemandAction::SendPublishDemand { active: true, generation: 1, .. }
        ));
        // Retry intervals: 250 -> 500 -> 1000 -> 2000 -> 2000 (capped), same generation.
        let mut now = 0u64;
        let mut delays = Vec::new();
        for expected in [250u64, 500, 1000, 2000, 2000] {
            now += expected;
            let a = c.tick(now);
            assert!(
                a.iter().any(|x| matches!(
                    x,
                    DemandAction::SendPublishDemand { active: true, generation: 1, .. }
                )),
                "retry must reuse generation 1: {a:?}"
            );
            let sched = a.iter().find_map(|x| match x {
                DemandAction::ScheduleRetry { delay_ms, generation } => {
                    Some((*delay_ms, *generation))
                }
                _ => None,
            });
            assert_eq!(sched, Some((expected.max(250), 1)), "backoff schedule mismatch: {a:?}");
            delays.push(expected);
        }
        assert_eq!(delays, vec![250, 500, 1000, 2000, 2000]);
        assert_eq!(c.desired_generation(), 1);
    }

    #[test]
    fn failed_ack_retries_until_recovery() {
        let (mut c, _init) = new_on_demand();
        c.sink_added("c1", true, 0);
        let a = c.ack(PublishStateKind::Failed, 1, Some("idr_timeout".into()), 100);
        assert!(a.iter().any(|x| matches!(x, DemandAction::AuditFailure { generation: 1, .. })));
        assert_eq!(c.last_failure_reason(), Some("idr_timeout"));
        assert_eq!(c.desired_generation(), 1);
        let deadline = c.next_deadline_ms().expect("retry armed");
        let a = c.tick(deadline);
        assert!(a.iter().any(|x| matches!(
            x,
            DemandAction::SendPublishDemand { active: true, generation: 1, .. }
        )));
        let a = c.ack(PublishStateKind::Streaming, 1, None, deadline + 50);
        assert!(a.iter().any(|x| matches!(x, DemandAction::RequestKeyFrame { .. })));
        assert_eq!(c.state(), DemandState::Streaming);
        assert!(c.next_deadline_ms().is_none(), "recovery stops retry timer");
    }

    #[test]
    fn stale_and_duplicate_ack_ignored() {
        let (mut c, _init) = new_on_demand();
        c.sink_added("c1", true, 0);
        assert!(c.ack(PublishStateKind::Streaming, 0, None, 10).is_empty());
        assert!(c.ack(PublishStateKind::Dormant, 1, None, 10).is_empty());
        let a = c.ack(PublishStateKind::Streaming, 1, None, 20);
        assert!(a.contains(&DemandAction::RequestKeyFrame { consumer_id: "c1".into() }));
        let st = c.state();
        let a2 = c.ack(PublishStateKind::Streaming, 1, None, 30);
        assert!(a2.is_empty(), "duplicate ack ignored: {a2:?}");
        assert_eq!(c.state(), st);
        assert!(c.ack(PublishStateKind::Streaming, 99, None, 40).is_empty());
    }

    #[test]
    fn keyframe_pending_immediate_and_fanout() {
        let (mut c, _init) = new_on_demand();
        // While activating: pending, no immediate request.
        let a = c.sink_added("c1", true, 0);
        assert!(a.iter().any(|x| matches!(x, DemandAction::SendPublishDemand { .. })));
        assert_eq!(c.pending_keyframes(), 1);
        assert!(!a.iter().any(|x| matches!(x, DemandAction::RequestKeyFrame { .. })));
        c.sink_added("c2", true, 10);
        assert_eq!(c.pending_keyframes(), 2);
        // Remove c2 before ack: pending entry cleaned.
        c.sink_removed("c2", 20);
        assert_eq!(c.pending_keyframes(), 1);
        // streaming ack fans out only the still-present consumer.
        let a = c.ack(PublishStateKind::Streaming, 1, None, 30);
        let requests: Vec<_> = a
            .into_iter()
            .filter_map(|x| match x {
                DemandAction::RequestKeyFrame { consumer_id } => Some(consumer_id),
                _ => None,
            })
            .collect();
        assert_eq!(requests, vec!["c1".to_string()]);
        assert_eq!(c.pending_keyframes(), 0);
        // Second consumer while Streaming: immediate request, no pending.
        let a = c.sink_added("c3", true, 40);
        assert_eq!(a, vec![DemandAction::RequestKeyFrame { consumer_id: "c3".into() }]);
        assert_eq!(c.pending_keyframes(), 0);
        // Draining-from-Activating cancel keeps pending until streaming ack.
        let (mut c2, _init) = new_on_demand();
        c2.sink_added("c1", true, 0);
        c2.sink_removed("c1", 10);
        assert_eq!(c2.pending_keyframes(), 0);
        c2.sink_added("c9", true, 20); // while drain-cancel from activating
        assert_eq!(c2.pending_keyframes(), 1);
        let a = c2.ack(PublishStateKind::Streaming, 1, None, 30);
        assert!(a.contains(&DemandAction::RequestKeyFrame { consumer_id: "c9".into() }));
        // Draining-from-Streaming new sink: immediate request.
        let (mut c3, _init) = new_on_demand();
        c3.sink_added("c1", true, 0);
        c3.ack(PublishStateKind::Streaming, 1, None, 10);
        c3.sink_removed("c1", 20);
        let a = c3.sink_added("c2", true, 30);
        assert!(a.contains(&DemandAction::RequestKeyFrame { consumer_id: "c2".into() }));
        assert_eq!(c3.pending_keyframes(), 0);
    }
}
