//! v5 on-demand server-side contracts: owner registry, consumer lifecycle, demand
//! reconciliation, admin observability counters and floor watchdog exemption.

use std::time::Instant;

use mediaservo_common::config::DemandConfig;
use mediaservo_common::floor::{FloorEvent, FloorLimits, FloorMode};
use mediaservo_common::protocol::{MediaKind, PublishMode, PublishStateKind, SignalingMessage};
use mediaservo_server::demand::DemandAction;
use mediaservo_server::floor::FloorRoom;
use mediaservo_server::on_demand::{
    AckOutcome, CloseConsumerOutcome, MonotonicRtpCounter, OnDemandHub,
};

fn hub() -> OnDemandHub {
    OnDemandHub::new(DemandConfig::default())
}

async fn od_producer(hub: &OnDemandHub, conn: &str, room: &str, pid: &str) -> Vec<DemandAction> {
    hub.register_producer(
        conn,
        room,
        pid,
        "host",
        Some("fl".into()),
        MediaKind::Video,
        Some(PublishMode::OnDemand),
        5,
        0,
    )
}

fn is_send_demand(a: &[DemandAction], active: bool, generation: u64) -> bool {
    a.iter().any(|x| {
        matches!(
            x,
            DemandAction::SendPublishDemand { active: a_active, generation: g, .. }
                if *a_active == active && *g == generation
        )
    })
}

#[tokio::test]
async fn consumer_create_and_close_decrements_demand() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    let a = h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 100).await;
    assert!(is_send_demand(&a, true, 1), "first consumer activates gen1: {a:?}");
    assert_eq!(h.consumer_count(), 1);
    let removal = h.remove_consumer("c1", 200).await.expect("removed");
    assert_eq!(removal.consumer_id, "c1");
    assert_eq!(h.consumer_count(), 0);
    assert!(
        removal
            .producer_actions
            .iter()
            .any(|x| matches!(x, DemandAction::ScheduleGrace { generation: 1, .. }))
    );
    let a = h.tick_producer("p1", 3_300).await;
    assert!(is_send_demand(&a, false, 2), "grace expiry sends inactive gen2: {a:?}");
    let out =
        h.ack_publish_state("connA", "r", "p1", 2, PublishStateKind::Dormant, None, 3_400).await;
    assert!(matches!(out, AckOutcome::Applied(_)));
    assert_eq!(h.observed_state("p1").await.unwrap().as_str(), "dormant");
}

#[tokio::test]
async fn close_consumer_non_owner_dropped() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 100).await;
    let out = h.close_consumer("connB", "r", "c1", 200).await;
    assert!(matches!(out, CloseConsumerOutcome::Ignored("non_owner")), "non-owner must be dropped");
    assert_eq!(h.consumer_count(), 1, "non-owner close must not decrement demand");
}

#[tokio::test]
async fn close_consumer_idempotent() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 100).await;
    assert!(matches!(
        h.close_consumer("connA", "r", "c1", 200).await,
        CloseConsumerOutcome::Removed(_)
    ));
    assert!(matches!(
        h.close_consumer("connA", "r", "c1", 300).await,
        CloseConsumerOutcome::Ignored(_)
    ));
    assert_eq!(h.consumer_count(), 0);
}

#[tokio::test]
async fn consumer_closed_targeted_to_owner() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 100).await;
    let removal = match h.close_consumer("connA", "r", "c1", 200).await {
        CloseConsumerOutcome::Removed(r) => r,
        other => panic!("expected removed, got {other:?}"),
    };
    assert_eq!(removal.owner_conn, "connA", "notice targets the consumer owner only");
    assert_eq!(removal.producer_id, "p1");
    assert_eq!(removal.room_id, "r");
    // No owner connection registered -> deliver drops (never broadcasts, no panic).
    let msg = SignalingMessage::ConsumerClosed {
        room_id: removal.room_id.clone(),
        consumer_id: removal.consumer_id.clone(),
        producer_id: removal.producer_id.clone(),
        reason: Some("closed".into()),
    };
    assert!(!h.send_to_conn(&removal.owner_conn, &msg).await);
}

#[tokio::test]
async fn connection_disconnect_cleans_owned_consumers() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 100).await;
    h.register_consumer("connA", "r", "p1", "remote", "c2", MediaKind::Video, 110).await;
    let cleanup = h.connection_gone("connA", 200).await;
    assert_eq!(cleanup.consumers.len(), 2);
    assert_eq!(cleanup.producers, vec!["p1".to_string()]);
    assert_eq!(h.consumer_count(), 0);
    assert_eq!(h.producer_count(), 0);
    assert!(h.connection_negotiated("connA").is_none());
}

#[tokio::test]
async fn owner_disconnect_returns_other_owner_consumer_removals() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    h.register_consumer("connB", "r", "p1", "remote", "cOther", MediaKind::Video, 100).await;
    let cleanup = h.connection_gone("connA", 200).await;
    assert_eq!(cleanup.consumers.len(), 1, "other owner's consumer removal must surface");
    assert_eq!(cleanup.consumers[0].consumer_id, "cOther");
    assert_eq!(cleanup.consumers[0].owner_conn, "connB");
    assert_eq!(h.consumer_count(), 0);
}

#[tokio::test]
async fn producer_closed_cleans_demand_and_mappings() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 100).await;
    let removals = h.remove_producer("p1", 200).await;
    assert_eq!(removals.len(), 1);
    assert_eq!(removals[0].consumer_id, "c1");
    assert!(h.producer("p1").is_none());
    assert_eq!(h.consumer_count(), 0);
}

#[tokio::test]
async fn reconnect_snapshot_inactive_generation_zero() {
    let h = hub();
    let actions = od_producer(&h, "connA", "r", "p-reconnect").await;
    assert!(
        is_send_demand(&actions, false, 0),
        "new producer snapshot is inactive gen0: {actions:?}"
    );
    assert!(actions.iter().any(|a| matches!(
        a,
        DemandAction::SendPublishDemand { reason, .. } if reason == "initial_snapshot"
    )));
    assert_eq!(h.observed_state("p-reconnect").await.unwrap().as_str(), "dormant");
    // If a sink already exists on a fresh controller, false->true bumps gen to 1.
    let actions = h
        .register_consumer("connA", "r", "p-reconnect", "remote", "c1", MediaKind::Video, 10)
        .await;
    assert!(is_send_demand(&actions, true, 1));
}

#[tokio::test]
async fn publish_state_non_owner_rejected() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 10).await;
    let out =
        h.ack_publish_state("connB", "r", "p1", 1, PublishStateKind::Streaming, None, 20).await;
    assert!(matches!(out, AckOutcome::Ignored("non_owner")));
    assert_eq!(h.observed_state("p1").await.unwrap().as_str(), "activating");
}

#[tokio::test]
async fn publish_state_stale_generation_ignored() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 10).await;
    // desired generation is 1; generation 0 / 99 must be ignored.
    let out =
        h.ack_publish_state("connA", "r", "p1", 0, PublishStateKind::Streaming, None, 20).await;
    assert!(matches!(out, AckOutcome::Ignored("stale_generation")));
    let out =
        h.ack_publish_state("connA", "r", "p1", 99, PublishStateKind::Dormant, None, 30).await;
    assert!(matches!(out, AckOutcome::Ignored("stale_generation")));
    assert_eq!(h.observed_state("p1").await.unwrap().as_str(), "activating");
}

#[tokio::test]
async fn always_mode_ignores_unexpected_demand() {
    let h = hub();
    h.register_producer("connA", "r", "p-always", "host", None, MediaKind::Video, None, 5, 0);
    assert_eq!(h.producer_mode("p-always"), Some(PublishMode::Always));
    let out = h
        .ack_publish_state("connA", "r", "p-always", 0, PublishStateKind::Streaming, None, 10)
        .await;
    assert!(matches!(out, AckOutcome::Ignored("always_mode")));
    let actions =
        h.register_consumer("connA", "r", "p-always", "remote", "c1", MediaKind::Video, 20).await;
    assert!(actions.iter().any(|a| matches!(a, DemandAction::RequestKeyFrame { .. })));
    assert!(!actions.iter().any(|a| matches!(a, DemandAction::SendPublishDemand { .. })));
}

#[tokio::test]
async fn keyframe_pending_always_and_second_consumer() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    let a1 = h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 0).await;
    assert!(is_send_demand(&a1, true, 1));
    assert!(!a1.iter().any(|a| matches!(a, DemandAction::RequestKeyFrame { .. })));
    let a2 = h.register_consumer("connA", "r", "p1", "remote", "c2", MediaKind::Video, 10).await;
    assert!(!a2.iter().any(|a| matches!(a, DemandAction::RequestKeyFrame { .. })));
    // streaming ack fans out keyframe requests to all pending video consumers.
    let ack =
        h.ack_publish_state("connA", "r", "p1", 1, PublishStateKind::Streaming, None, 20).await;
    match ack {
        AckOutcome::Applied(actions) => {
            let ids: Vec<_> = actions
                .into_iter()
                .filter_map(|a| match a {
                    DemandAction::RequestKeyFrame { consumer_id } => Some(consumer_id),
                    _ => None,
                })
                .collect();
            assert_eq!(ids, vec!["c1".to_string(), "c2".to_string()]);
        }
        other => panic!("expected applied, got {other:?}"),
    }
    // second/later consumer while Streaming gets immediate keyframe request.
    let a3 = h.register_consumer("connA", "r", "p1", "remote", "c3", MediaKind::Video, 30).await;
    assert!(a3.iter().any(
        |a| matches!(a, DemandAction::RequestKeyFrame { consumer_id } if consumer_id == "c3")
    ));
}

#[tokio::test]
async fn floor_watchdog_dormant_exempt_and_rearm() {
    let mut limits = FloorLimits::default();
    limits.media_grace_secs = 0;
    let mut room = FloorRoom::new("r", FloorMode::Hybrid, limits);
    let grant = FloorEvent::Request { peer: "peer1".into(), priority: 0, preempt: false };
    room.apply(grant);
    let now = Instant::now();
    assert!(
        room.media_grace_due(now).contains(&"peer1".to_string()),
        "fresh grant without media is armed"
    );
    // demand dormant -> explicit exemption: no MediaDown even past media_grace.
    room.media_exempt("peer1");
    assert!(room.media_grace_due(Instant::now()).is_empty());
    let again = FloorEvent::Request { peer: "peer1".into(), priority: 0, preempt: false };
    room.apply(again);
    assert!(room.media_grace_due(Instant::now()).is_empty(), "exemption survives apply");
    // demand activates -> re-arm; still no media -> MediaDown becomes due again.
    room.media_rearm("peer1");
    assert!(room.media_grace_due(Instant::now()).contains(&"peer1".to_string()));
    // confirmed media clears the watchdog.
    room.media_confirm("peer1");
    assert!(room.media_grace_due(Instant::now()).is_empty());
    // Hub state pairing: dormant -> activating -> streaming maps to exempt/rearm/confirm.
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    room.media_exempt("peer2");
    h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 0).await;
    assert_eq!(h.observed_state("p1").await.unwrap().as_str(), "activating");
    room.media_rearm("peer2");
    assert!(room.media_grace_due(Instant::now()).contains(&"peer2".to_string()));
    h.ack_publish_state("connA", "r", "p1", 1, PublishStateKind::Streaming, None, 10).await;
    assert_eq!(h.observed_state("p1").await.unwrap().as_str(), "streaming");
}

#[tokio::test]
async fn monotonic_rtp_counter_active_idle_resume() {
    // Pure guarded counter formula: epoch_base + last_cumulative, no growth while empty/idle.
    let mut c = MonotonicRtpCounter::default();
    assert_eq!(c.observe(0, 0, None), (0, 0));
    assert_eq!(c.observe(10, 1000, Some(1)), (10, 1000));
    assert_eq!(c.observe(10, 1000, Some(1)), (10, 1000), "idle zero delta");
    assert_eq!(c.observe(10, 1000, Some(1)), (10, 1000), "idle zero delta repeated");
    assert_eq!(c.observe(20, 2000, Some(1)), (20, 2000), "resume grows monotonically");
    assert_eq!(c.observe(0, 0, None), (20, 2000), "empty stats keep total");
    // reset/stream switch accumulates previous epoch into base.
    assert_eq!(c.observe(5, 500, Some(2)), (25, 2500));
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    assert_eq!(h.sample_rtp("p1", 3, 300, Some(0)), (3, 300));
    assert_eq!(h.sample_rtp("p1", 3, 300, Some(0)), (3, 300));
    assert_eq!(h.rtp_totals("p1"), (3, 300));
    h.sample_rtp("p1", 7, 700, Some(0));
    assert_eq!(h.rtp_totals("p1"), (7, 700));
}

#[tokio::test]
async fn malformed_and_unknown_messages_dropped() {
    assert!(serde_json::from_str::<SignalingMessage>(r#"{"type":"unknown_v99"}"#).is_err());
    assert!(serde_json::from_str::<SignalingMessage>("{bad json").is_err());
    assert!(serde_json::from_str::<SignalingMessage>(
        r#"{"type":"publish_state","room_id":"r","producer_id":"p","generation":1,"state":"resuming"}"#
    )
    .is_err());
    // Non-owner / wrong-room / unknown producer state acks are dropped without error surface.
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    assert!(matches!(
        h.ack_publish_state("connA", "wrong-room", "p1", 0, PublishStateKind::Dormant, None, 0)
            .await,
        AckOutcome::Ignored("room_mismatch")
    ));
    assert!(matches!(
        h.ack_publish_state("connA", "r", "unknown", 0, PublishStateKind::Dormant, None, 0).await,
        AckOutcome::Ignored("unknown_producer")
    ));
}

#[tokio::test]
async fn same_device_two_sessions_owner_isolated() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    let _ = od_producer(&h, "connB", "r", "p2").await;
    h.register_consumer("connA", "r", "p1", "remote-a", "c1", MediaKind::Video, 10).await;
    h.register_consumer("connB", "r", "p2", "remote-b", "c2", MediaKind::Video, 20).await;
    // p1 ack/close must only be accepted from connA.
    assert!(matches!(
        h.ack_publish_state("connB", "r", "p1", 1, PublishStateKind::Streaming, None, 30).await,
        AckOutcome::Ignored("non_owner")
    ));
    assert!(matches!(
        h.close_consumer("connB", "r", "c1", 40).await,
        CloseConsumerOutcome::Ignored("non_owner")
    ));
    // own resources still work.
    assert!(matches!(
        h.ack_publish_state("connA", "r", "p1", 1, PublishStateKind::Streaming, None, 50).await,
        AckOutcome::Applied(_)
    ));
    assert!(matches!(
        h.close_consumer("connA", "r", "c1", 60).await,
        CloseConsumerOutcome::Removed(_)
    ));
    assert_eq!(h.consumer_count(), 1, "connB consumer untouched");
}

#[tokio::test]
async fn downstream_gone_cleans_demand_and_mappings() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 10).await;
    let pids = h.producers_for_publisher("r", "host").await;
    assert_eq!(pids, vec!["p1".to_string()]);
    for pid in pids {
        let removals = h.remove_producer(&pid, 20).await;
        assert_eq!(removals.len(), 1);
    }
    assert!(h.producer("p1").is_none());
    assert_eq!(h.consumer_count(), 0);
    assert!(h.producers_for_publisher("r", "host").await.is_empty());
}

#[tokio::test]
async fn draining_from_streaming_consumer_gets_keyframe_and_close_clears_pending() {
    let h = hub();
    let _ = od_producer(&h, "connA", "r", "p1").await;
    h.register_consumer("connA", "r", "p1", "remote", "c1", MediaKind::Video, 0).await;
    h.ack_publish_state("connA", "r", "p1", 1, PublishStateKind::Streaming, None, 10).await;
    // Last consumer leaves -> Draining (from Streaming).
    let removal = h.remove_consumer("c1", 20).await.unwrap();
    assert!(
        removal.producer_actions.iter().any(|a| matches!(a, DemandAction::ScheduleGrace { .. }))
    );
    // New consumer during Draining-from-Streaming: immediate keyframe request (observed is Streaming).
    let a = h.register_consumer("connA", "r", "p1", "remote", "c2", MediaKind::Video, 30).await;
    assert!(a.iter().any(|x| matches!(x, DemandAction::CancelGrace)));
    assert!(a.iter().any(
        |x| matches!(x, DemandAction::RequestKeyFrame { consumer_id } if consumer_id == "c2")
    ));
    h.remove_consumer("c2", 40).await;
    // Pending cleanup: a consumer that closes while pending is removed from keyframe_pending.
    let h2 = hub();
    let _ = od_producer(&h2, "connA", "r", "p2").await;
    h2.register_consumer("connA", "r", "p2", "remote", "c3", MediaKind::Video, 0).await;
    h2.register_consumer("connA", "r", "p2", "remote", "c4", MediaKind::Video, 10).await;
    let _ = h2.remove_consumer("c3", 20).await;
    let ack =
        h2.ack_publish_state("connA", "r", "p2", 1, PublishStateKind::Streaming, None, 30).await;
    match ack {
        AckOutcome::Applied(actions) => {
            let reqs: Vec<_> = actions
                .into_iter()
                .filter_map(|a| match a {
                    DemandAction::RequestKeyFrame { consumer_id } => Some(consumer_id),
                    _ => None,
                })
                .collect();
            assert_eq!(
                reqs,
                vec!["c4".to_string()],
                "closed pending consumer must not be requested"
            );
        }
        other => panic!("expected applied, got {other:?}"),
    }
}
