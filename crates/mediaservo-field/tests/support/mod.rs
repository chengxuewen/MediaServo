//! Shared helpers for on-demand field acceptance tests.
#![allow(dead_code)]

use std::ffi::OsString;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mediaservo_common::protocol::{PeerRole, SignalingMessage};
use mediaservo_field::{
    PublishGate, PublishMode, PublishOptions, PublishingState, PullConfig, PullSession, PushConfig,
    PushSession, SessionEvent, SessionEvents,
};
use mediaservo_webrtc::traits::PeerConnectionApi;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// RAII guard restoring a process env var on Drop (including test panic).
/// Test-hook suites run with `--test-threads=1`, so process-global mutation is serialized.
#[must_use = "EnvGuard must stay bound until the hook is no longer needed"]
pub struct EnvGuard {
    key: &'static str,
    previous: Option<OsString>,
}

impl EnvGuard {
    pub fn set(key: &'static str, value: &str) -> Self {
        let previous = std::env::var_os(key);
        // SAFETY: serialized test-hook suites (--test-threads=1); no concurrent env mutation.
        unsafe { std::env::set_var(key, value) };
        Self { key, previous }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        // SAFETY: same serialized test invariant as EnvGuard::set.
        unsafe {
            match &self.previous {
                Some(v) => std::env::set_var(self.key, v),
                None => std::env::remove_var(self.key),
            }
        }
    }
}

/// W3C inbound-rtp counters `(frames_decoded, key_frames_decoded)` for a pull session.
pub fn receiver_decoded_counts(pull: &PullSession) -> Option<(u32, u32)> {
    use mediaservo_webrtc::stats::RTCStats;
    pull.receiver_stats().into_iter().find_map(|s| match s {
        RTCStats::InboundRtp(i) => Some((i.frames_decoded, i.key_frames_decoded)),
        _ => None,
    })
}

pub fn ws_url() -> String {
    std::env::var("SFU_E2E_WS_URL").expect("SFU_E2E_WS_URL required (run via e2e-on-demand-env.sh)")
}
/// 0.2.0: direct connections require exactly one of JWT / device identity dir.
pub fn jwt() -> Option<String> {
    std::env::var("SFU_E2E_JWT").ok().filter(|s| !s.is_empty())
}
pub fn identity_dir() -> Option<std::path::PathBuf> {
    std::env::var("SFU_E2E_IDENTITY_DIR").ok().filter(|s| !s.is_empty()).map(Into::into)
}
pub fn direct_cfg(url: String, room: String) -> PushConfig {
    let mut cfg = PushConfig::new(url, room);
    cfg.jwt = jwt();
    cfg.identity_dir = identity_dir();
    cfg
}
pub fn unique_room(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    )
}
pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_test_writer()
        .try_init();
}

pub async fn wait_produced_id(events: &mut SessionEvents) -> String {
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

pub struct PushHarness {
    pub session: PushSession,
    pub events: SessionEvents,
    pub gate: PublishGate,
    pub cfg: PushConfig,
    pub track_id: String,
    pub producer_id: String,
}

pub async fn push_on_demand(prefix: &str) -> PushHarness {
    let cfg = direct_cfg(ws_url(), unique_room(prefix));
    let (mut session, mut events) = PushSession::connect(cfg.clone()).await.expect("connect");
    session.set_publish_mode(PublishMode::OnDemand).expect("set mode");
    let opts = PublishOptions::default();
    let track_id = tokio::time::timeout(CONNECT_TIMEOUT, session.publish_video(&cfg, &opts))
        .await
        .expect("publish timeout")
        .expect("publish");
    let producer_id = wait_produced_id(&mut events).await;
    let gate = session.publish_gate();
    PushHarness { session, events, gate, cfg, track_id, producer_id }
}

pub async fn push_always(prefix: &str) -> PushHarness {
    let cfg = direct_cfg(ws_url(), unique_room(prefix));
    let (mut session, mut events) = PushSession::connect(cfg.clone()).await.expect("connect");
    let opts = PublishOptions::default();
    let track_id = tokio::time::timeout(CONNECT_TIMEOUT, session.publish_video(&cfg, &opts))
        .await
        .expect("publish timeout")
        .expect("publish");
    let producer_id = wait_produced_id(&mut events).await;
    let gate = session.publish_gate();
    PushHarness { session, events, gate, cfg, track_id, producer_id }
}

pub async fn query_stats(
    push: &PushSession,
    events: &mut SessionEvents,
    producer_id: &str,
) -> (u64, u64) {
    push.signal()
        .send(SignalingMessage::SfuStatsRequest {
            producer_id: Some(producer_id.to_string()),
            consumer_id: None,
        })
        .await
        .expect("SfuStatsRequest");
    tokio::time::timeout(CONNECT_TIMEOUT, async {
        loop {
            match events.recv().await {
                Some(SessionEvent::Message(SignalingMessage::SfuStats {
                    byte_count,
                    packet_count,
                    ..
                })) => return (byte_count, packet_count),
                Some(SessionEvent::Error(e)) => panic!("SfuStats error {e:?}"),
                Some(_) => continue,
                None => panic!("event stream closed before SfuStats"),
            }
        }
    })
    .await
    .expect("SfuStats timeout")
}

pub async fn pull_connect(room: &str) -> (PullSession, SessionEvents, PullConfig) {
    #[allow(deprecated)]
    let cfg = PullConfig {
        url: ws_url(),
        jwt: jwt(),
        identity_dir: identity_dir(),
        room: room.to_string(),
        role: PeerRole::Consumer,
        auto_subscribe: true,
    };
    let (pull, events) = PullSession::connect(cfg.clone()).await.expect("pull connect");
    (pull, events, cfg)
}

/// Non-black synthetic I420 frame (gradient Y plane, neutral chroma).
pub fn gradient_i420(width: u32, height: u32, phase: u8) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let cw = w.div_ceil(2);
    let ch = h.div_ceil(2);
    let mut data = vec![0u8; w * h + 2 * cw * ch];
    for y in 0..h {
        for x in 0..w {
            let v = ((x * 255 / w.max(1)) as u8)
                .wrapping_add((y as u8).wrapping_mul(2))
                .wrapping_add(phase);
            data[y * w + x] = v.max(24).min(232);
        }
    }
    for i in 0..cw * ch {
        data[w * h + i] = 128;
        data[w * h + cw * ch + i] = 128;
    }
    data
}

/// Spawn a frame pump submitting gradient frames until stop is set.
pub fn spawn_frame_pump(
    gate: PublishGate,
    width: u32,
    height: u32,
) -> (Arc<AtomicBool>, tokio::task::JoinHandle<u64>) {
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = Arc::clone(&stop);
    let handle = tokio::spawn(async move {
        let mut phase = 0u8;
        let mut submitted = 0u64;
        while !stop2.load(Ordering::Relaxed) {
            let frame = gradient_i420(width, height, phase);
            if let Ok(mediaservo_field::FrameSubmit::Submitted) =
                gate.submit_video_i420(&frame, width, height, None).await
            {
                submitted += 1;
            }
            phase = phase.wrapping_add(7);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        submitted
    });
    (stop, handle)
}

pub async fn wait_state(gate: &PublishGate, want: PublishingState, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if gate.state() == want {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

pub async fn outbound_counters(session: &PushSession, track_id: &str) -> (u32, u32) {
    let Some(pc) = session.peer_connection() else {
        return (0, 0);
    };
    pc.sender_get_stats(track_id)
        .into_iter()
        .find_map(|s| match s {
            mediaservo_webrtc::stats::RTCStats::OutboundRtp(o) => {
                Some((o.frames_encoded, o.key_frames_encoded))
            }
            _ => None,
        })
        .unwrap_or((0, 0))
}

pub fn luma_non_black(i420: &[u8], width: u32, height: u32) -> bool {
    let n = (width * height) as usize;
    let y = &i420[..n.min(i420.len())];
    if y.is_empty() {
        return false;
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
    var >= 16.0 && (max - min) >= 32
}
