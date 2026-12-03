//! S2-Native closed-loop ground-truth example (headless).
//!
//! Single process: push ONE clock-burned stream to the server SFU AND pull the
//! same stream back, then read the burned UTC timestamp out of the decoded I420
//! frame. Same wall clock on both sides -> e2e = decode_now - burned_ms, no clock
//! sync needed. Cross-checks the packet-trailer e2e (QoE) against the burned clock.
//!
//! Reuses: PushSession (field), RoomSession/consumer.frames (client), the built-in
//! TimestampOverlay(DateTime) watermark (== trailer user_timestamp), BitmapFont glyphs.
//!
//! Prereq: a mediaservo server running. Driven by scripts/e2e-clock-loop.sh.
//! ```bash
//! SFU_E2E_WS_URL=ws://127.0.0.1:9801/ws SFU_E2E_PSK=mediaservo-dev \
//! MSRTC_USER=admin MSRTC_PASS=admin123 MSRTC_RUN_SECS=12 INJECT_DELAY_MS=0 \
//!   cargo run -p examples --example e2e_clock_loop
//! ```

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mediaservo_client::{auth::login, config::http_base_from_signaling, ClientConfig, RoomSession};
use mediaservo_common::protocol::PeerRole;
use mediaservo_field::{PublishOptions, PushConfig, PushSession};
use mediaservo_media::pipeline::generator::BitmapFont;

fn now_us() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as i64).unwrap_or(0)
}

fn env_parse<T: std::str::FromStr>(key: &str, default: T) -> T {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// Howard Hinnant days_from_civil: UTC civil date -> days since 1970-01-01.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

const GW: usize = 6; // glyph width px (BitmapFont::new() default scale_x=1 -> 6*1)
const GH: usize = 10; // glyph height px (default scale_y=1 -> 10*1)
const OX: usize = 4; // TopLeft anchor
const OY: usize = 4;
/// Digit cell indices in "YYYY-MM-DD HH:MM:SS.mmm" (separators are fixed by format).
const DIGIT_CELLS: [usize; 17] = [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18, 20, 21, 22];

/// Pre-render the 10 digit glyph masks (binary) once.
fn digit_templates(font: &BitmapFont) -> [[u8; GW * GH]; 10] {
    let mut t = [[0u8; GW * GH]; 10];
    for d in 0..10u8 {
        let mut buf = [0u8; GW * GH];
        font.draw_glyph(&mut buf, GW, char::from(b'0' + d), 0, 0, GW as u32, GH as u32);
        for i in 0..GW * GH {
            t[d as usize][i] = if buf[i] > 0 { 1 } else { 0 };
        }
    }
    t
}

/// Read the burned DateTime line from the decoded Y plane -> UTC epoch ms.
/// Only the 17 digit cells are recognized; separators are assumed from the format.
fn read_datetime_ms(y: &[u8], stride: usize, width: u32, height: u32, t: &[[u8; GW * GH]; 10]) -> Option<i64> {
    if (width as usize) < OX + 23 * GW || (height as usize) < OY + GH {
        return None;
    }
    let mut digits = [0u8; 17];
    for (k, &cell) in DIGIT_CELLS.iter().enumerate() {
        let cx = OX + cell * GW;
        // binary mask of this cell (glyph strokes are 240; threshold isolates them)
        let mut mask = [0u8; GW * GH];
        for py in 0..GH {
            for px in 0..GW {
                let v = y[(OY + py) * stride + (cx + px)];
                mask[py * GW + px] = if v > 200 { 1 } else { 0 };
            }
        }
        let mut best = 0usize;
        let mut best_score = usize::MAX;
        for d in 0..10 {
            let score: usize = mask.iter().zip(t[d].iter()).map(|(a, b)| (*a ^ *b) as usize).sum();
            if score < best_score {
                best_score = score;
                best = d;
            }
        }
        digits[k] = best as u8;
    }
    let num = |a: usize, b: usize| -> i64 {
        let mut v = 0i64;
        for i in a..=b {
            v = v * 10 + digits[i] as i64;
        }
        v
    };
    let (year, month, day) = (num(0, 3), num(4, 5), num(6, 7));
    let (hour, min, sec, ms) = (num(8, 9), num(10, 11), num(12, 13), num(14, 16));
    if !(1970..2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day)
        || hour > 23 || min > 59 || sec > 60 || ms > 999
    {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400_000 + hour * 3_600_000 + min * 60_000 + sec * 1000 + ms)
}

#[tokio::main]
async fn main() {
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).try_init();
    if let Err(e) = run().await {
        eprintln!("e2e_clock_loop FAILED: {e:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("SFU_E2E_WS_URL").unwrap_or_else(|_| "ws://127.0.0.1:9801/ws".into());
    let psk = std::env::var("SFU_E2E_PSK").unwrap_or_else(|_| "mediaservo-dev".into());
    let user = std::env::var("MSRTC_USER").unwrap_or_else(|_| "admin".into());
    let pass = std::env::var("MSRTC_PASS").unwrap_or_else(|_| "admin123".into());
    let run_secs: u64 = env_parse("MSRTC_RUN_SECS", 12);
    let inject_ms: u64 = env_parse("INJECT_DELAY_MS", 0);
    let room = format!("clock-{}", std::process::id());

    // ---- push one clock-burned stream ----
    let mut pcfg = PushConfig::new(url.clone(), psk, room.clone());
    pcfg.width = env_parse("SFU_E2E_WIDTH", 320u32);
    pcfg.height = env_parse("SFU_E2E_HEIGHT", 180u32);
    pcfg.framerate = 30;
    pcfg.bitrate_kbps = env_parse("SFU_E2E_BITRATE", 2000); // burn resolution == SFU delivered layer keeps glyphs crisp
    pcfg.keyframe_interval = 2;
    let (mut push, _events) = PushSession::connect(pcfg.clone()).await?;
    let mut opts = PublishOptions::default();
    if let Ok(c) = std::env::var("SFU_E2E_CODEC") {
        opts.codec = c;
    }
    let _track = push.publish_video(&pcfg, &opts).await?;
    push.start_video_frames(&pcfg)?; // Squares + TimestampOverlay(Combined), ts == trailer
    println!("pushing clock stream to room {room} ({}x{})", pcfg.width, pcfg.height);

    // ---- pull the same stream back (admin login on the same server) ----
    let http_base = http_base_from_signaling(&url)?;
    let token = login(&http_base, &user, &pass).await?;
    let ccfg = ClientConfig {
        signaling_url: url.clone(),
        room_id: room.clone(),
        psk: None,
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
    let qoe = consumer.on_qoe(Duration::from_secs(1), Box::new(move |s| {
        tsink.lock().unwrap_or_else(|e| e.into_inner()).push((s.e2e_latency_ms, s.e2e_valid));
    }));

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
    let mut queue: std::collections::VecDeque<(mediaservo_client::VideoFrame, i64)> = std::collections::VecDeque::new();
    let inject_us = inject_ms as i64 * 1000;

    while now_us() < deadline {
        while queue.front().map_or(false, |(_, due)| *due <= now_us()) {
            let (f, _) = queue.pop_front().unwrap();
            attempts += 1;
            let read_us = now_us();
            let stride = f.width as usize;
            if let Some(burned_ms) = read_datetime_ms(&f.data, stride, f.width, f.height, &templates) {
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
                for py in OY..OY + GH { for px in OX..OX + 23 * GW {
                    if (py * st + px) < f.data.len() { let v = f.data[py * st + px]; mx = mx.max(v); sum += v as u64; n += 1; }
                } }
                eprintln!("[clock-debug] w={} h={} data_len={} text_region max={} avg={}", f.width, f.height, f.data.len(), mx, if n > 0 { sum / n } else { 0 });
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
        if e2e_samples.is_empty() { return 0; }
        e2e_samples[((e2e_samples.len() - 1) as f64 * q) as usize]
    };
    let decode_rate = if attempts > 0 { valid as f64 / attempts as f64 } else { 0.0 };
    // trailer-based e2e (QoE, sampled at decoded-frame callback) for side-by-side comparison.
    // burned e2e is sampled later (example read), so burned - trailer = the client delivery
    // path delay (frames channel + read); a small positive gap confirms a consistent source.
    let mut tr: Vec<i64> = trailer.lock().unwrap_or_else(|e| e.into_inner())
        .iter().filter(|(_, v)| *v).map(|(e, _)| *e as i64).collect();
    tr.sort_unstable();
    let tr_p50 = if tr.is_empty() { 0 } else { tr[tr.len() / 2] };
    let gap = p(0.5) - tr_p50;
    println!(
        "{{\"example\":\"e2e_clock_loop\",\"room\":\"{room}\",\"inject_delay_ms\":{inject_ms},\
         \"attempts\":{attempts},\"valid\":{valid},\"decode_rate\":{decode_rate:.3},\
         \"e2e_ms\":{{\"p10\":{},\"p50\":{},\"p90\":{},\"min\":{},\"max\":{}}},\
         \"trailer_e2e_p50_ms\":{tr_p50},\"burned_minus_trailer_p50_ms\":{gap}}}",
        p(0.1), p(0.5), p(0.9),
        e2e_samples.first().copied().unwrap_or(0),
        e2e_samples.last().copied().unwrap_or(0),
    );
    Ok(())
}