//! T1 on-demand publish probes (isolated real server via scripts/e2e-on-demand-env.sh).
//!
//! Pre-registered tests (docs/plans/on-demand-publish/acceptance-manifest.tsv):
//! - probe_active_positive_control
//! - probe_idle_zero_rtp_keeps_pc_and_producer
//! - probe_request_key_frame_produces_idr
//! - probe_pull_session_receives_decoded_frame
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use mediaservo_common::protocol::{PeerRole, SignalingMessage};
use mediaservo_field::{
    PublishOptions, PullConfig, PullSession, PushConfig, PushSession, SessionEvent,
};
use mediaservo_webrtc::stats::RTCStats;
use mediaservo_webrtc::traits::PeerConnectionApi;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_test_writer()
        .try_init();
}

fn ws_url() -> String {
    std::env::var("SFU_E2E_WS_URL").expect("SFU_E2E_WS_URL is required (run via e2e-on-demand-env.sh)")
}

fn jwt() -> Option<String> {
    std::env::var("SFU_E2E_JWT").ok().filter(|s| !s.is_empty())
}
fn identity_dir() -> Option<std::path::PathBuf> {
    std::env::var("SFU_E2E_IDENTITY_DIR").ok().filter(|s| !s.is_empty()).map(Into::into)
}
fn push_cfg_for(room: String) -> PushConfig {
    let mut cfg = PushConfig::new(ws_url(), room);
    cfg.jwt = jwt();
    cfg.identity_dir = identity_dir();
    cfg
}

fn unique_room(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    )
}

async fn wait_produced_id(events: &mut mediaservo_field::SessionEvents) -> String {
    tokio::time::timeout(CONNECT_TIMEOUT, async {
        loop {
            match events.recv().await {
                Some(SessionEvent::Message(SignalingMessage::Produced { producer_id, .. })) => {
                    return producer_id;
                }
                Some(SessionEvent::Error(e)) => panic!("push session error: {e:?}"),
                Some(_) => continue,
                None => panic!("push event stream closed before Produced"),
            }
        }
    })
    .await
    .expect("Produced timeout")
}

async fn query_producer_stats(
    push: &PushSession,
    events: &mut mediaservo_field::SessionEvents,
    producer_id: &str,
) -> (u64, u64) {
    push.signal()
        .send(SignalingMessage::SfuStatsRequest {
            producer_id: Some(producer_id.to_string()),
            consumer_id: None,
        })
        .await
        .expect("send SfuStatsRequest");
    tokio::time::timeout(CONNECT_TIMEOUT, async {
        loop {
            match events.recv().await {
                Some(SessionEvent::Message(SignalingMessage::SfuStats {
                    byte_count,
                    packet_count,
                    ..
                })) => return (byte_count, packet_count),
                Some(SessionEvent::Error(e)) => panic!("SfuStats error: {e:?}"),
                Some(_) => continue,
                None => panic!("event stream closed before SfuStats"),
            }
        }
    })
    .await
    .expect("SfuStats timeout")
}

fn outbound_counters(pc: &mediaservo_webrtc::RTCPeerConnection, track_id: &str) -> (u32, u32) {
    pc.sender_get_stats(track_id)
        .into_iter()
        .find_map(|s| match s {
            RTCStats::OutboundRtp(o) => Some((o.frames_encoded, o.key_frames_encoded)),
            _ => None,
        })
        .unwrap_or((0, 0))
}

async fn wait_outbound_frames(
    pc: &mediaservo_webrtc::RTCPeerConnection,
    track_id: &str,
) -> (u32, u32) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let (frames, keys) = outbound_counters(pc, track_id);
        if frames > 0 {
            return (frames, keys);
        }
        if Instant::now() >= deadline {
            panic!("no outbound encoded frames within 15s (track={track_id})");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

fn luma_stats(i420: &[u8], width: u32, height: u32) -> (f64, f64, u8, u8) {
    let n = (width * height) as usize;
    let y = &i420[..n.min(i420.len())];
    if y.is_empty() {
        return (0.0, 0.0, 0, 0);
    }
    let mut min = u8::MAX;
    let mut max = 0u8;
    let mut sum = 0.0f64;
    for &v in y {
        min = min.min(v);
        max = max.max(v);
        sum += f64::from(v);
    }
    let mean = sum / y.len() as f64;
    let var = y.iter().map(|&v| (f64::from(v) - mean).powi(2)).sum::<f64>() / y.len() as f64;
    (mean, var, min, max)
}

fn assert_non_black(i420: &[u8], width: u32, height: u32) {
    let (mean, var, min, max) = luma_stats(i420, width, height);
    assert!(
        var >= 16.0 && (max - min) >= 32,
        "decoded frame looks black/flat: mean={mean:.2} var={var:.2} range={}",
        max - min
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn probe_active_positive_control() {
    init_tracing();
    let room = unique_room("probe-active");
    let push_cfg = push_cfg_for(room);
    let (mut push, mut push_events) =
        PushSession::connect(push_cfg.clone()).await.expect("push connect");
    let opts = PublishOptions::default();
    let track = tokio::time::timeout(CONNECT_TIMEOUT, push.publish_video(&push_cfg, &opts))
        .await
        .expect("publish timeout")
        .expect("publish failed");
    let producer_id = wait_produced_id(&mut push_events).await;
    push.start_video_frames(&push_cfg).expect("start frames");

    let pc = push.peer_connection().expect("pc");
    let (frames, _keys) = wait_outbound_frames(pc, &track).await;
    assert!(frames > 0, "sender frames_encoded must be > 0");

    // Repeat a few times: server producer stats must become non-empty (positive control before zero checks).
    let mut packets = 0;
    let mut bytes = 0;
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let (b, p) = query_producer_stats(&push, &mut push_events, &producer_id).await;
        packets = p;
        bytes = b;
        if packets > 0 && bytes > 0 {
            break;
        }
    }
    assert!(
        packets > 0 && bytes > 0,
        "producer stats positive control failed: packets={packets} bytes={bytes}"
    );
    tracing::info!(
        "probe_active_positive_control: producer={producer_id} packets={packets} bytes={bytes} frames={frames}"
    );

    push.stop_video_frames();
    push.close().await.expect("push close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn probe_idle_zero_rtp_keeps_pc_and_producer() {
    init_tracing();
    let idle_secs: u64 = std::env::var("ON_DEMAND_PROBE_IDLE_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30);
    let room = unique_room("probe-idle");
    let push_cfg = push_cfg_for(room);
    let (mut push, mut push_events) =
        PushSession::connect(push_cfg.clone()).await.expect("push connect");
    let opts = PublishOptions::default();
    let track = tokio::time::timeout(CONNECT_TIMEOUT, push.publish_video(&push_cfg, &opts))
        .await
        .expect("publish timeout")
        .expect("publish failed");
    let producer_id = wait_produced_id(&mut push_events).await;
    push.start_video_frames(&push_cfg).expect("start frames");
    let pc = push.peer_connection().expect("pc");
    let _ = wait_outbound_frames(pc, &track).await;

    // Active positive control before the idle window.
    let (mut active_packets, mut active_bytes) = (0, 0);
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let (b, p) = query_producer_stats(&push, &mut push_events, &producer_id).await;
        active_packets = p;
        active_bytes = b;
        if p > 0 && b > 0 {
            break;
        }
    }
    assert!(active_packets > 0 && active_bytes > 0, "active positive control must pass first");

    // Stop writing frames: PC + producer stay alive, server RTP counts must not grow.
    push.stop_video_frames();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (b0, p0) = query_producer_stats(&push, &mut push_events, &producer_id).await;
    // Wait for counter settle (in-flight packets finish).
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (b1, p1) = query_producer_stats(&push, &mut push_events, &producer_id).await;
    let idle_deadline = Instant::now() + Duration::from_secs(idle_secs);
    while Instant::now() < idle_deadline {
        tokio::time::sleep(Duration::from_secs(1.min(idle_secs.max(1)))).await;
        let pc_now = push.peer_connection().expect("PC must stay alive during idle");
        assert_eq!(pc_now.track_count(), 1, "video track must remain");
        let (b2, p2) = query_producer_stats(&push, &mut push_events, &producer_id).await;
        assert!(
            p2 == p1 && b2 == b1,
            "idle RTP grew: packets {p0}->{p1}->{p2}, bytes {b0}->{b1}->{b2} (idle={idle_secs}s)"
        );
    }
    tracing::info!(
        "probe_idle_zero_rtp_keeps_pc_and_producer: idle={idle_secs}s packets={p1} bytes={b1} pc_tracks=1"
    );

    push.close().await.expect("push close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn probe_request_key_frame_produces_idr() {
    init_tracing();
    let room = unique_room("probe-idr");
    let push_cfg = push_cfg_for(room);
    let (mut push, mut push_events) =
        PushSession::connect(push_cfg.clone()).await.expect("push connect");
    let opts = PublishOptions::default();
    let track = tokio::time::timeout(CONNECT_TIMEOUT, push.publish_video(&push_cfg, &opts))
        .await
        .expect("publish timeout")
        .expect("publish failed");
    let _producer_id = wait_produced_id(&mut push_events).await;
    push.start_video_frames(&push_cfg).expect("start frames");
    let pc = push.peer_connection().expect("pc");
    let (frames, keys_before) = wait_outbound_frames(pc, &track).await;
    tracing::info!("before request_key_frame: frames={frames} keys={keys_before}");

    pc.request_key_frame(&track).expect("request_key_frame");

    let deadline = Instant::now() + Duration::from_secs(10);
    let keys_after;
    loop {
        let (_f, k) = outbound_counters(pc, &track);
        if k > keys_before {
            keys_after = k;
            break;
        }
        if Instant::now() >= deadline {
            panic!(
                "request_key_frame produced no new IDR within 10s (keys_before={keys_before} keys_after={k})"
            );
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    tracing::info!(
        "probe_request_key_frame_produces_idr: keys {keys_before}->{keys_after}"
    );
    push.stop_video_frames();
    push.close().await.expect("push close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn probe_pull_session_receives_decoded_frame() {
    init_tracing();
    let room = unique_room("probe-pull");
    let push_cfg = push_cfg_for(room.clone());
    #[allow(deprecated)]
    let pull_cfg = PullConfig {
        url: ws_url(),
        jwt: jwt(),
        identity_dir: identity_dir(),
        room,
        role: PeerRole::Consumer,
        auto_subscribe: true,
    };
    let (mut pull, mut pull_events) =
        PullSession::connect(pull_cfg.clone()).await.expect("pull connect");
    let (mut push, _push_events) =
        PushSession::connect(push_cfg.clone()).await.expect("push connect");
    let opts = PublishOptions::default();
    let track = tokio::time::timeout(CONNECT_TIMEOUT, push.publish_video(&push_cfg, &opts))
        .await
        .expect("publish timeout")
        .expect("publish failed");
    push.start_video_frames(&push_cfg).expect("start frames");
    let _ = track;

    let producer_id = tokio::time::timeout(CONNECT_TIMEOUT, async {
        loop {
            match pull_events.recv().await {
                Some(SessionEvent::Message(SignalingMessage::NewProducer {
                    producer_id, ..
                })) => return producer_id,
                Some(SessionEvent::Error(e)) => panic!("pull session error: {e:?}"),
                Some(_) => continue,
                None => panic!("pull event stream closed before NewProducer"),
            }
        }
    })
    .await
    .expect("NewProducer timeout");

    let mut frames = tokio::time::timeout(CONNECT_TIMEOUT, pull.subscribe(&pull_cfg, &producer_id))
        .await
        .expect("subscribe timeout")
        .expect("subscribe failed");

    let frame = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Some(f) = frames.recv().await {
                return f;
            }
        }
    })
    .await
    .expect("no decoded PullFrame within 15s");
    assert!(frame.width > 0 && frame.height > 0, "frame dims");
    assert!(!frame.data.is_empty(), "frame data");
    assert_non_black(&frame.data, frame.width, frame.height);
    tracing::info!(
        "probe_pull_session_receives_decoded_frame: {}x{} bytes={}",
        frame.width,
        frame.height,
        frame.data.len()
    );

    push.stop_video_frames();
    push.close().await.expect("push close");
    pull.close().await.expect("pull close");
}
