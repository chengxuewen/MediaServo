//! T5 PublishGate / PublishMode / PullSession additive SDK contracts.
#![cfg(target_os = "linux")]

#[path = "support/mod.rs"]
mod support;

use std::time::Duration;

use mediaservo_field::{
    FrameSubmit, PublishMode, PublishingState, PullSession, PushConfig, PushSession, SessionEvent,
};
use support::*;

static TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn consume_producer(
    h: &PushHarness,
) -> (PullSession, tokio::sync::mpsc::Receiver<mediaservo_field::session::PullFrame>) {
    let (mut pull, _ev, cfg) = pull_connect(&h.cfg.room).await;
    let frames = tokio::time::timeout(CONNECT_TIMEOUT, pull.subscribe(&cfg, &h.producer_id))
        .await
        .expect("subscribe timeout")
        .expect("subscribe");
    (pull, frames)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publish_mode_default_before_publish() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let cfg = PushConfig::new(ws_url(), psk(), unique_room("gate-default"));
    let (mut session, _events) = PushSession::connect(cfg).await.expect("connect");
    assert_eq!(session.publish_mode(), PublishMode::Always);
    assert_eq!(session.publishing_state(), PublishingState::Streaming);
    assert!(session.publish_gate().is_active());
    session.set_publish_mode(PublishMode::OnDemand).expect("set mode before publish");
    assert_eq!(session.publish_mode(), PublishMode::OnDemand);
    assert_eq!(session.publishing_state(), PublishingState::Dormant);
    assert!(!session.publish_gate().is_active());
    session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn set_publish_mode_after_publish_invalid_state() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let mut h = push_always("gate-after-publish").await;
    let err = h.session.set_publish_mode(PublishMode::OnDemand).unwrap_err();
    assert!(matches!(err, mediaservo_field::FieldError::InvalidState(_)), "got {err:?}");
    assert_eq!(h.session.publish_mode(), PublishMode::Always);
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publish_gate_starts_dormant_on_demand() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let h = push_on_demand("gate-dormant").await;
    assert_eq!(h.gate.state(), PublishingState::Dormant);
    assert!(!h.gate.is_active());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(h.gate.state(), PublishingState::Dormant, "initial snapshot keeps gate dormant");
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publish_gate_submit_skipped_while_dormant() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let h = push_on_demand("gate-submit").await;
    let frame = gradient_i420(640, 360, 0);
    let r = h.gate.submit_video_i420(&frame, 640, 360, None).await.expect("submit");
    assert_eq!(r, FrameSubmit::Skipped, "dormant gate must skip media submission");

    let (pull, _frames) = consume_producer(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(
        wait_state(&h.gate, PublishingState::Streaming, Duration::from_secs(10)).await,
        "activation should reach Streaming"
    );
    let r = h.gate.submit_video_i420(&frame, 640, 360, None).await.expect("submit");
    assert_eq!(r, FrameSubmit::Submitted);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("pull close");
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publish_gate_activation_timeout_marks_failed() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let _hook = EnvGuard::set("ON_DEMAND_TEST_HOOK_BLOCK_IDR", "1");
    let h = push_on_demand("gate-activation-timeout").await;
    let (pull, _frames) = consume_producer(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(
        wait_state(&h.gate, PublishingState::Failed, Duration::from_secs(6)).await,
        "missing IDR must time out to Failed within the activation window"
    );
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("close pull");
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_hook_missing_stats_blocks_streaming_ack() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let hook = EnvGuard::set("ON_DEMAND_TEST_HOOK_MISSING_STATS", "1");
    let h = push_on_demand("gate-missing-stats").await;
    let (pull, _frames) = consume_producer(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(
        wait_state(&h.gate, PublishingState::Failed, Duration::from_secs(5)).await,
        "missing stats baseline must not confirm Streaming"
    );
    assert_ne!(h.gate.state(), PublishingState::Streaming);
    drop(hook);
    assert!(
        wait_state(&h.gate, PublishingState::Streaming, Duration::from_secs(15)).await,
        "real stats baseline must recover activation after stats return"
    );
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("close pull");
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_demand_start_video_frames_rejected() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let mut h = push_on_demand("gate-start-frames-rejected").await;
    let err = h.session.start_video_frames(&h.cfg).unwrap_err();
    assert!(
        matches!(err, mediaservo_field::FieldError::InvalidState(_)),
        "OnDemand start_video_frames must be rejected, got {err:?}"
    );
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publish_gate_failed_same_generation_retries_activation() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let hook = EnvGuard::set("ON_DEMAND_TEST_HOOK_FAIL_REQUEST_KEY_FRAME", "1");
    let h = push_on_demand("gate-failed-retry").await;
    let (pull, _frames) = consume_producer(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(
        wait_state(&h.gate, PublishingState::Failed, Duration::from_secs(10)).await,
        "hook should produce Failed"
    );
    let failed_gen = h.gate.generation();
    drop(hook);
    // Server retries the same generation on backoff; host retries activation and recovers.
    assert!(
        wait_state(&h.gate, PublishingState::Streaming, Duration::from_secs(15)).await,
        "failed activation must recovers on same-generation retry"
    );
    assert_eq!(h.gate.generation(), failed_gen, "retry keeps the same generation");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("pull close");
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publish_gate_dormant_ack_after_no_inflight_frame() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let h = push_on_demand("gate-dormant-ack").await;
    let (pull, _frames) = consume_producer(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_state(&h.gate, PublishingState::Streaming, Duration::from_secs(10)).await);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("pull close");
    assert!(
        wait_state(&h.gate, PublishingState::Dormant, Duration::from_secs(10)).await,
        "grace expiry should ack dormant"
    );
    let frame = gradient_i420(640, 360, 1);
    let r = h.gate.submit_video_i420(&frame, 640, 360, None).await.expect("submit");
    assert_eq!(r, FrameSubmit::Skipped, "no frames accepted after dormant ack");
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pull_session_auto_unique_peer_suffix() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let room = unique_room("gate-pull-peer");
    let (p1, _e1, _c1) = pull_connect(&room).await;
    let (p2, _e2, _c2) = pull_connect(&room).await;
    let id1 = p1.peer_id().to_string();
    let id2 = p2.peer_id().to_string();
    assert_ne!(id1, id2, "two PullSessions must get unique peer ids");
    let pid = std::process::id();
    assert!(
        id1.starts_with(&format!("consumer-{pid}-")),
        "format {{role_base}}-{{pid}}-{{seq}}: {id1}"
    );
    assert!(
        id2.starts_with(&format!("consumer-{pid}-")),
        "format {{role_base}}-{{pid}}-{{seq}}: {id2}"
    );
    p1.close().await.expect("close1");
    p2.close().await.expect("close2");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn frame_metadata_and_pull_frame_timestamp() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let mut h = push_always("gate-frame-meta").await;
    h.session.start_video_frames(&h.cfg).expect("start frames");
    let (mut pull, mut pull_events, cfg) = pull_connect(&h.cfg.room).await;
    let mut frames = tokio::time::timeout(CONNECT_TIMEOUT, pull.subscribe(&cfg, &h.producer_id))
        .await
        .expect("subscribe timeout")
        .expect("subscribe");
    let frame = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Some(f) = frames.recv().await {
                return f;
            }
        }
    })
    .await
    .expect("frame timeout");
    assert!(frame.ts_us > 0, "PullFrame.ts_us must be filled from decode timestamp");
    let mut first_meta_keyframe = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        match pull_events.try_recv() {
            Ok(SessionEvent::FrameMetadata { keyframe, ts_us }) => {
                assert!(ts_us > 0);
                first_meta_keyframe = Some(keyframe);
                break;
            }
            Ok(_) => continue,
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => break,
        }
    }
    assert!(first_meta_keyframe.is_some(), "first frame FrameMetadata must be emitted");
    // webrtc-sys cannot prove per-frame keyframes: it must report false, never the old 200ms heuristic.
    assert_eq!(first_meta_keyframe, Some(false), "webrtc-sys keyframe must stay honest false");
    let mut keyframe_stat = false;
    for _ in 0..30 {
        if let Some((_frames, keyframes)) = receiver_decoded_counts(&pull)
            && keyframes >= 1
        {
            keyframe_stat = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(keyframe_stat, "W3C keyFramesDecoded must increment for the first keyframe");
    // Subsequent frames: per-frame timestamps stay on PullFrame; no per-frame event flood.
    for _ in 0..10 {
        let _ = tokio::time::timeout(Duration::from_secs(5), frames.recv())
            .await
            .expect("sustained frame timeout")
            .expect("frame closed");
        while let Ok(ev) = pull_events.try_recv() {
            assert!(
                !matches!(ev, SessionEvent::FrameMetadata { .. }),
                "FrameMetadata must be boundary-only (no per-frame events): {ev:?}"
            );
        }
    }
    h.session.stop_video_frames();
    h.session.close().await.expect("close push");
    pull.close().await.expect("close pull");
}
