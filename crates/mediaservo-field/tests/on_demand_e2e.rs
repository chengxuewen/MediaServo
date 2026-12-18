//! T5 on-demand field e2e: warm PC/Producer, zero idle RTP, IDR resume, grace,
//! multiple viewers, always mode and test-hook negative controls.
#![cfg(target_os = "linux")]

#[path = "support/mod.rs"]
mod support;

use std::time::Duration;

use mediaservo_field::PublishingState;
use mediaservo_webrtc::traits::PeerConnectionApi;
use support::*;

static TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn subscribe_pull(
    h: &PushHarness,
) -> (
    mediaservo_field::PullSession,
    tokio::sync::mpsc::Receiver<mediaservo_field::session::PullFrame>,
) {
    let (mut pull, _ev, cfg) = pull_connect(&h.cfg.room).await;
    let frames = tokio::time::timeout(CONNECT_TIMEOUT, pull.subscribe(&cfg, &h.producer_id))
        .await
        .expect("subscribe timeout")
        .expect("subscribe");
    (pull, frames)
}

async fn wait_active_streaming(h: &PushHarness, timeout: Duration) -> bool {
    wait_state(&h.gate, PublishingState::Streaming, timeout).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_demand_active_idle_zero_rtp_positive_control() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let mut h = push_on_demand("e2e-zero-rtp").await;
    let (pull, _frames) = subscribe_pull(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_active_streaming(&h, Duration::from_secs(10)).await, "must reach streaming");
    // Active positive control: producer RTP grows > 0.
    let mut active = (0u64, 0u64);
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let (b, p) = query_stats(&h.session, &mut h.events, &h.producer_id).await;
        active = (b, p);
        if b > 0 && p > 0 {
            break;
        }
    }
    assert!(active.0 > 0 && active.1 > 0, "active positive control failed: {active:?}");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("pull close");
    assert!(
        wait_state(&h.gate, PublishingState::Dormant, Duration::from_secs(10)).await,
        "grace should stop media"
    );
    // Idle: no new RTP after settle (repeated sampling via existing stats).
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (b1, p1) = query_stats(&h.session, &mut h.events, &h.producer_id).await;
    for _ in 0..5 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let (b2, p2) = query_stats(&h.session, &mut h.events, &h.producer_id).await;
        assert_eq!((b2, p2), (b1, p1), "idle RTP must not grow");
        assert!(h.session.peer_connection().is_some(), "PC must stay alive while idle");
    }
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_demand_recovers_first_frame_idr_non_black() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let h = push_on_demand("e2e-recover-nonblack").await;
    let t0 = std::time::Instant::now();
    let (pull, mut frames) = subscribe_pull(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_active_streaming(&h, Duration::from_secs(10)).await, "recover to streaming");
    let frame = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Some(f) = frames.recv().await {
                return f;
            }
        }
    })
    .await
    .expect("first frame timeout");
    eprintln!("ON_DEMAND_METRIC first_frame_ms={:.1}", t0.elapsed().as_secs_f64() * 1000.0);
    assert!(
        !frame.data.is_empty() && frame.width > 0 && frame.height > 0,
        "decoded frame dims/data"
    );
    assert!(
        luma_non_black(&frame.data, frame.width, frame.height),
        "first frame must be non-black"
    );
    assert!(frame.ts_us > 0);
    let mut keyframe_stat = false;
    for _ in 0..30 {
        if let Some((_decoded, keyframes)) = receiver_decoded_counts(&pull)
            && keyframes >= 1
        {
            keyframe_stat = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(keyframe_stat, "W3C keyFramesDecoded must increment for the first keyframe");
    // Sustained frames + monotonic timestamps.
    let mut last_ts = frame.ts_us;
    for _ in 0..5 {
        let f = tokio::time::timeout(Duration::from_secs(5), frames.recv())
            .await
            .expect("sustained frame timeout")
            .expect("frame closed");
        assert!(f.ts_us >= last_ts, "timestamps must be monotonic");
        last_ts = f.ts_us;
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("close pull");
    h.session.close().await.expect("close push");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_demand_three_cycles_no_pc_recreate() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let h = push_on_demand("e2e-three-cycles").await;
    let original_pid = h.producer_id.clone();
    for cycle in 0..3 {
        let (pull, _frames) = subscribe_pull(&h).await;
        let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
        assert!(
            wait_active_streaming(&h, Duration::from_secs(10)).await,
            "cycle {cycle} streaming"
        );
        assert_eq!(h.gate.producer_id(), original_pid, "producer_id must not change");
        assert!(h.session.peer_connection().is_some(), "PC present");
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = pump.await;
        pull.close().await.expect("pull close");
        assert!(
            wait_state(&h.gate, PublishingState::Dormant, Duration::from_secs(10)).await,
            "cycle {cycle} dormant"
        );
    }
    assert!(h.session.peer_connection().is_some(), "PC kept across all cycles");
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_demand_grace_period_and_cancel_race() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let h = push_on_demand("e2e-grace-race").await;
    let (pull1, _f1) = subscribe_pull(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_active_streaming(&h, Duration::from_secs(10)).await);
    pull1.close().await.expect("close pull1");
    // New sink appears inside grace: drain cancels, media keeps streaming without bump.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let (pull2, _f2) = subscribe_pull(&h).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(h.gate.state(), PublishingState::Streaming, "grace cancel keeps streaming");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull2.close().await.expect("close pull2");
    assert!(wait_state(&h.gate, PublishingState::Dormant, Duration::from_secs(10)).await);
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_demand_retry_after_failed_recovers() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let hook = EnvGuard::set("ON_DEMAND_TEST_HOOK_FAIL_REQUEST_KEY_FRAME", "1");
    let h = push_on_demand("e2e-retry-failed").await;
    let (pull, _frames) = subscribe_pull(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_state(&h.gate, PublishingState::Failed, Duration::from_secs(10)).await);
    let generation = h.gate.generation();
    drop(hook);
    assert!(wait_state(&h.gate, PublishingState::Streaming, Duration::from_secs(15)).await);
    assert_eq!(h.gate.generation(), generation);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("close pull");
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_demand_multiple_viewers_keep_streaming() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let h = push_on_demand("e2e-multi-viewers").await;
    let (pull1, _f1) = subscribe_pull(&h).await;
    let (pull2, _f2) = subscribe_pull(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_active_streaming(&h, Duration::from_secs(10)).await);
    pull1.close().await.expect("close p1");
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(
        h.gate.state(),
        PublishingState::Streaming,
        "second viewer keeps stream active past grace"
    );
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull2.close().await.expect("close p2");
    assert!(wait_state(&h.gate, PublishingState::Dormant, Duration::from_secs(10)).await);
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn always_mode_continuous_rtp() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let mut h = push_always("e2e-always").await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    let mut last = (0u64, 0u64);
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let cur = query_stats(&h.session, &mut h.events, &h.producer_id).await;
        if cur.0 > 0 && cur.1 > 0 && cur.1 > last.1 {
            last = cur;
            break;
        }
    }
    assert!(
        last.0 > 0 && last.1 > 1,
        "always mode must send RTP continuously without consumers: {last:?}"
    );
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_hook_request_keyframe_failure_blocks_streaming_ack() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let _hook = EnvGuard::set("ON_DEMAND_TEST_HOOK_FAIL_REQUEST_KEY_FRAME", "1");
    let h = push_on_demand("e2e-hook-reqkf").await;
    let (pull, _frames) = subscribe_pull(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_state(&h.gate, PublishingState::Failed, Duration::from_secs(10)).await);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_ne!(h.gate.state(), PublishingState::Streaming, "failure must not ack streaming");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("close pull");
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_hook_idle_injected_rtp_detected() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let mut h = push_on_demand("e2e-hook-idle-inject").await;
    assert_eq!(h.gate.state(), PublishingState::Dormant);
    let sender = h.session.video_sender().expect("sender");
    // Bypass the gate and inject raw frames during idle: the server stats probe must detect RTP growth.
    let mut detected = false;
    for i in 0..20 {
        let frame = gradient_i420(320, 180, i as u8);
        sender.write_raw_i420_with_ts(&frame, 320, 180, None).await.expect("inject frame");
        tokio::time::sleep(Duration::from_millis(250)).await;
        let (_b, p) = query_stats(&h.session, &mut h.events, &h.producer_id).await;
        if p > 0 {
            detected = true;
            break;
        }
    }
    assert!(
        detected,
        "idle-injected RTP must be detected by server stats (negative control validates probe)"
    );
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_hook_blocked_idr_no_streaming_ack() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let _hook = EnvGuard::set("ON_DEMAND_TEST_HOOK_BLOCK_IDR", "1");
    let h = push_on_demand("e2e-hook-block-idr").await;
    let (pull, _frames) = subscribe_pull(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_state(&h.gate, PublishingState::Resuming, Duration::from_secs(5)).await);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_ne!(h.gate.state(), PublishingState::Streaming, "blocked IDR must not ack streaming");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("close pull");
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_hook_dropped_first_keyframe_no_ack_until_next_idr() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let _hook = EnvGuard::set("ON_DEMAND_TEST_HOOK_DROP_FIRST_KEYFRAME", "1");
    let h = push_on_demand("e2e-hook-drop-first-kf").await;
    let (pull, _frames) = subscribe_pull(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_state(&h.gate, PublishingState::Resuming, Duration::from_secs(5)).await);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_ne!(
        h.gate.state(),
        PublishingState::Streaming,
        "first keyframe dropped -> still no streaming ack"
    );
    // Force the next IDR: gate must then confirm streaming.
    let pc = h.session.peer_connection().expect("pc").clone();
    pc.request_key_frame(&h.track_id).expect("request key frame");
    assert!(
        wait_state(&h.gate, PublishingState::Streaming, Duration::from_secs(10)).await,
        "next IDR should allow streaming ack"
    );
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("close pull");
    h.session.close().await.expect("close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_hook_blocked_resume_keeps_retrying() {
    let _g = TEST_LOCK.lock().await;
    let _ = init_tracing();
    let _hook = EnvGuard::set("ON_DEMAND_TEST_HOOK_BLOCK_RESUME", "1");
    let h = push_on_demand("e2e-hook-block-resume").await;
    let (pull, _frames) = subscribe_pull(&h).await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_state(&h.gate, PublishingState::Resuming, Duration::from_secs(5)).await);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        h.gate.state(),
        PublishingState::Resuming,
        "blocked resume must keep retrying/awaiting, never streaming"
    );
    assert!(h.gate.is_active(), "resuming gate remains active for activation frames");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.expect("close pull");
    h.session.close().await.expect("close");
}
