//! S2-Native closed-loop ground-truth example (headless).
//!
//! Single process: push ONE clock-burned stream to the server SFU AND pull the
//! same stream back, then read the burned UTC timestamp out of the decoded I420
//! frame. Same wall clock on both sides -> e2e = decode_now - burned_ms, no clock
//! sync needed. Cross-checks the packet-trailer e2e (QoE) against the burned clock.
//!
//! Reuses: PushSession (field), RoomSession/consumer.frames (client), the built-in
//! TimestampOverlay(DateTime) watermark (== trailer user_timestamp), BitmapFont glyphs.
//! Shared readback core: clock_loop/core.rs (also used by e2e_clock_loop_egui).
//!
//! Prereq: a mediaservo server running. Driven by scripts/e2e-clock-loop.sh.
//! ```bash
//! SFU_E2E_WS_URL=ws://127.0.0.1:9801/ws SFU_E2E_JWT=<jwt> \
//! MSRTC_USER=admin MSRTC_PASS=admin123 MSRTC_RUN_SECS=12 INJECT_DELAY_MS=0 \
//!   cargo run -p examples --example e2e_clock_loop
//! ```

#[path = "clock_loop/core.rs"]
mod core;

use std::time::Duration;

use mediaservo_client::{ClientConfig, RoomSession, auth::login, config::http_base_from_signaling};
use mediaservo_common::protocol::PeerRole;
use mediaservo_field::{PublishOptions, PushConfig, PushSession};
use mediaservo_media::pipeline::generator::BitmapFont;

use core::{digit_templates, env_parse, now_us, read_datetime_ms};

#[tokio::main]
async fn main() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
    if let Err(e) = run().await {
        eprintln!("e2e_clock_loop FAILED: {e:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("SFU_E2E_WS_URL").unwrap_or_else(|_| "ws://127.0.0.1:9801/ws".into());
    let user = std::env::var("MSRTC_USER").unwrap_or_else(|_| "admin".into());
    let pass = std::env::var("MSRTC_PASS").unwrap_or_else(|_| "admin123".into());
    let run_secs: u64 = env_parse("MSRTC_RUN_SECS", 12);
    let inject_ms: u64 = env_parse("INJECT_DELAY_MS", 0);
    let room = format!("clock-{}", std::process::id());

    // ---- admin login first (JWT authenticates both push and pull on the same server) ----
    let http_base = http_base_from_signaling(&url)?;
    let token = login(&http_base, &user, &pass).await?;

    // ---- push one clock-burned stream ----
    let mut pcfg = PushConfig::new(url.clone(), room.clone());
    pcfg.jwt = Some(token.jwt.clone());
    pcfg.width = env_parse("SFU_E2E_WIDTH", 320u32);
    pcfg.height = env_parse("SFU_E2E_HEIGHT", 180u32);
    pcfg.framerate = 30;
    pcfg.bitrate_kbps = env_parse("SFU_E2E_BITRATE", 2000); // burn resolution == SFU delivered layer keeps glyphs crisp
    #[allow(deprecated)] // kept for parity with the CLI flag; the SDK field is not wired
    {
        pcfg.keyframe_interval = 2;
    }
    let (mut push, _events) = PushSession::connect(pcfg.clone()).await?;
    let mut opts = PublishOptions::default();
    if let Ok(c) = std::env::var("SFU_E2E_CODEC") {
        opts.codec = c;
    }
    let _track = push.publish_video(&pcfg, &opts).await?;
    push.start_video_frames(&pcfg)?; // Squares + TimestampOverlay(Combined), ts == trailer
    println!("pushing clock stream to room {room} ({}x{})", pcfg.width, pcfg.height);

    // ---- pull the same stream back (same admin session JWT) ----
    let ccfg = ClientConfig {
        signaling_url: url.clone(),
        room_id: room.clone(),
        jwt: Some(token.jwt),
        role: PeerRole::Consumer,
        hmac_key: None,
        identity_dir: None,
    };
    let mut pull = RoomSession::connect(&ccfg).await?;
    let producer = pull.wait_video_producer(Duration::from_secs(30)).await?;
    let mut consumer = pull.consume(&producer).await?;
    println!("pulling producer {producer}");

    // trailer-based e2e (QoE) for cross-check
    let trailer = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(u32, bool)>::new()));
    let tsink = std::sync::Arc::clone(&trailer);
    let qoe = consumer.on_qoe(
        Duration::from_secs(1),
        Box::new(move |s| {
            tsink.lock().unwrap_or_else(|e| e.into_inner()).push((s.e2e_latency_ms, s.e2e_valid));
        }),
    );

    let font = BitmapFont::new();
    let templates = digit_templates(&font);
    let frames = consumer.frames();
    let deadline = now_us() + (run_secs as i64) * 1_000_000;
    let mut attempts = 0u64;
    let mut valid = 0u64;
    let mut e2e_samples: Vec<i64> = Vec::new();
    // Delay queue: each frame is released at arrival + inject_ms, so the measured
    // span shifts by exactly inject_ms without queue accumulation (the bounded
    // frames channel would otherwise back up and inflate the delay run-away).
    let mut queue: std::collections::VecDeque<(mediaservo_client::VideoFrame, i64)> =
        std::collections::VecDeque::new();
    let inject_us = inject_ms as i64 * 1000;

    while now_us() < deadline {
        while queue.front().is_some_and(|(_, due)| *due <= now_us()) {
            let (f, _) = queue.pop_front().unwrap();
            attempts += 1;
            let read_us = now_us();
            let stride = f.width as usize;
            if let Some(burned_ms) =
                read_datetime_ms(&f.data, stride, f.width, f.height, &templates)
            {
                let e2e = read_us / 1000 - burned_ms;
                if (-2000..=10000).contains(&e2e) {
                    valid += 1;
                    e2e_samples.push(e2e);
                }
            }
        }
        let wait = match queue.front() {
            Some((_, due)) => Duration::from_micros((due - now_us()).max(1000) as u64),
            None => Duration::from_millis(50),
        };
        if let Ok(Some(f)) = tokio::time::timeout(wait, frames.recv()).await {
            if std::env::var_os("CLOCK_DEBUG").is_some() && attempts == 0 && queue.is_empty() {
                let st = f.width as usize;
                let (mut mx, mut sum, mut n) = (0u8, 0u64, 0u64);
                for py in core::OY..core::OY + core::GH {
                    for px in core::OX..core::OX + 23 * core::GW {
                        if (py * st + px) < f.data.len() {
                            let v = f.data[py * st + px];
                            mx = mx.max(v);
                            sum += v as u64;
                            n += 1;
                        }
                    }
                }
                eprintln!(
                    "[clock-debug] w={} h={} data_len={} text_region max={} avg={}",
                    f.width,
                    f.height,
                    f.data.len(),
                    mx,
                    sum.checked_div(n).unwrap_or(0)
                );
            }
            let due = now_us() + inject_us;
            queue.push_back((f, due));
        }
    }
    qoe.abort();
    consumer.close();
    push.stop_video_frames();
    push.close().await?;

    e2e_samples.sort_unstable();
    let p = |q: f64| -> i64 {
        if e2e_samples.is_empty() {
            return 0;
        }
        e2e_samples[((e2e_samples.len() - 1) as f64 * q) as usize]
    };
    let decode_rate = if attempts > 0 { valid as f64 / attempts as f64 } else { 0.0 };
    let mut tr: Vec<i64> = trailer
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(_, v)| *v)
        .map(|(e, _)| *e as i64)
        .collect();
    tr.sort_unstable();
    let tr_p50 = if tr.is_empty() { 0 } else { tr[tr.len() / 2] };
    let gap = p(0.5) - tr_p50;
    println!(
        "{{\"example\":\"e2e_clock_loop\",\"room\":\"{room}\",\"inject_delay_ms\":{inject_ms},\
         \"attempts\":{attempts},\"valid\":{valid},\"decode_rate\":{decode_rate:.3},\
         \"e2e_ms\":{{\"p10\":{},\"p50\":{},\"p90\":{},\"min\":{},\"max\":{}}},\
         \"trailer_e2e_p50_ms\":{tr_p50},\"burned_minus_trailer_p50_ms\":{gap}}}",
        p(0.1),
        p(0.5),
        p(0.9),
        e2e_samples.first().copied().unwrap_or(0),
        e2e_samples.last().copied().unwrap_or(0),
    );
    Ok(())
}
