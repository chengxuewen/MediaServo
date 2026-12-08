//! S2-Native closed-loop ground-truth example (GUI, side-by-side).
//!
//! Left pane = a locally generated live clock frame ("source now"); right pane =
//! the frame pulled back through the SFU ("received past"). Both carry the same
//! burned UTC timestamp format, so the visible difference IS the latency — the
//! camera same-frame method moved onto one screen. The numeric e2e (read - burned)
//! and decode count are shown on top. Background thread does push + pull.
//!
//! Prereq: a mediaservo server running.
//! ```bash
//! SFU_E2E_WS_URL=ws://127.0.0.1:9801/ws SFU_E2E_PSK=mediaservo-dev \
//! MSRTC_USER=admin MSRTC_PASS=admin123 cargo run -p examples --example e2e_clock_loop_egui
//! ```

#[path = "clock_loop/core.rs"]
mod core;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use mediaservo_client::{ClientConfig, RoomSession, auth::login, config::http_base_from_signaling};
use mediaservo_common::protocol::PeerRole;
use mediaservo_field::{PublishOptions, PushConfig, PushSession};
use mediaservo_media::pipeline::generator::{
    Anchor, BitmapFont, TextBurner, TimestampFormat, TimestampOverlay,
};

use core::{digit_templates, env_parse, i420_to_rgb, now_us, read_datetime_ms};

const W: u32 = 320;
const H: u32 = 180;

struct Received {
    rgb: Vec<u8>,
    e2e_ms: i64,
}

#[derive(Default)]
struct Stats {
    room: String,
    count: u64,
    valid: u64,
    last_e2e: i64,
    status: String,
}

type Latest = Arc<Mutex<Option<Received>>>;
type SharedStats = Arc<Mutex<Stats>>;

fn spawn_loop(latest: Latest, stats: SharedStats) {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        let st = Arc::clone(&stats);
        rt.block_on(async move {
            if let Err(e) = loop_async(latest, stats).await
                && let Ok(mut s) = st.lock()
            {
                s.status = format!("error: {e}");
            }
        });
    });
}

async fn loop_async(latest: Latest, stats: SharedStats) -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("SFU_E2E_WS_URL").unwrap_or_else(|_| "ws://127.0.0.1:9801/ws".into());
    let psk = std::env::var("SFU_E2E_PSK").unwrap_or_else(|_| "mediaservo-dev".into());
    let user = std::env::var("MSRTC_USER").unwrap_or_else(|_| "admin".into());
    let pass = std::env::var("MSRTC_PASS").unwrap_or_else(|_| "admin123".into());
    let room = format!("clockgui-{}", std::process::id());
    if let Ok(mut s) = stats.lock() {
        s.room = room.clone();
        s.status = "connecting".into();
    }

    let mut pcfg = PushConfig::new(url.clone(), psk, room.clone());
    pcfg.width = W;
    pcfg.height = H;
    pcfg.framerate = 30;
    pcfg.bitrate_kbps = env_parse("SFU_E2E_BITRATE", 2000);
    #[allow(deprecated)] // kept for parity with the CLI flag; the SDK field is not wired
    {
        pcfg.keyframe_interval = 2;
    }
    let (mut push, _events) = PushSession::connect(pcfg.clone()).await?;
    let mut opts = PublishOptions::default();
    if let Ok(c) = std::env::var("SFU_E2E_CODEC") {
        opts.codec = c;
    }
    push.publish_video(&pcfg, &opts).await?;
    push.start_video_frames(&pcfg)?;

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
    if let Ok(mut s) = stats.lock() {
        s.status = "playing".into();
    }

    let font = BitmapFont::new();
    let templates = digit_templates(&font);
    let frames = consumer.frames();
    loop {
        let f = match tokio::time::timeout(Duration::from_millis(200), frames.recv()).await {
            Ok(Some(f)) => f,
            _ => continue,
        };
        let read_us = now_us();
        let burned = read_datetime_ms(&f.data, f.width as usize, f.width, f.height, &templates);
        if let Ok(mut s) = stats.lock() {
            s.count += 1;
            if let Some(b) = burned {
                let e2e = read_us / 1000 - b;
                if (-2000..=10000).contains(&e2e) {
                    s.valid += 1;
                    s.last_e2e = e2e;
                    if let Ok(mut l) = latest.lock() {
                        *l = Some(Received {
                            rgb: i420_to_rgb(&f.data, f.width, f.height),
                            e2e_ms: e2e,
                        });
                    }
                }
            }
        }
    }
}

/// Local live-clock frame ("source now"), same burned format as the pushed stream.
fn local_clock_rgb() -> Vec<u8> {
    let (w, h) = (W as usize, H as usize);
    let cw = w.div_ceil(2);
    let ch = h.div_ceil(2);
    let mut data = vec![128u8; w * h + 2 * cw * ch];
    for v in data.iter_mut().take(w * h) {
        *v = 100;
    } // gray luma background
    let burner = TextBurner::new(BitmapFont::new(), true, Anchor::TopLeft);
    let overlay = TimestampOverlay::new(burner, TimestampFormat::DateTime);
    let (y, rest) = data.split_at_mut(w * h);
    let (u, v) = rest.split_at_mut(cw * ch);
    overlay.burn_i420(y, u, v, w, cw, cw, now_us(), 0, W, H);
    i420_to_rgb(&data, W, H)
}

struct App {
    latest: Latest,
    stats: SharedStats,
    src_tex: Option<egui::TextureHandle>,
    recv_tex: Option<egui::TextureHandle>,
}

impl App {
    fn new() -> Self {
        let latest: Latest = Arc::new(Mutex::new(None));
        let stats: SharedStats = Arc::new(Mutex::new(Stats::default()));
        spawn_loop(Arc::clone(&latest), Arc::clone(&stats));
        Self { latest, stats, src_tex: None, recv_tex: None }
    }
}

fn show_image(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    tex: &mut Option<egui::TextureHandle>,
    name: &str,
    rgb: &[u8],
    size: [usize; 2],
) {
    let rgba: Vec<u8> = rgb.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    let img = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
    if let Some(t) = tex.as_mut() {
        t.set(img, egui::TextureOptions::LINEAR);
    } else {
        *tex = Some(ctx.load_texture(name, img, egui::TextureOptions::LINEAR));
    }
    if let Some(t) = tex {
        let avail = ui.available_size();
        let scale = (avail.x / W as f32).min(avail.y / H as f32).min(2.0);
        ui.image(egui::load::SizedTexture::new(t.id(), [W as f32 * scale, H as f32 * scale]));
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(33));
        let (room, count, valid, last_e2e, status) = {
            let s = self.stats.lock().unwrap();
            (s.room.clone(), s.count, s.valid, s.last_e2e, s.status.clone())
        };
        egui::TopBottomPanel::top("stats").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("room: {room}  status: {status}"));
                ui.separator();
                ui.label(format!("e2e: {last_e2e} ms"));
                ui.separator();
                let rate = if count > 0 { valid as f64 / count as f64 } else { 0.0 };
                ui.label(format!("decode: {valid}/{count} ({rate:.2})"));
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.columns(2, |cols| {
                cols[0].vertical(|ui| {
                    ui.label("SOURCE (local live clock = now)");
                    let rgb = local_clock_rgb();
                    show_image(ui, ctx, &mut self.src_tex, "src", &rgb, [W as usize, H as usize]);
                });
                cols[1].vertical(|ui| {
                    ui.label("RECEIVED (pulled through SFU = past)");
                    let got = self.latest.lock().unwrap().take();
                    if let Some(r) = got {
                        ui.label(format!("e2e = {} ms", r.e2e_ms));
                        show_image(
                            ui,
                            ctx,
                            &mut self.recv_tex,
                            "recv",
                            &r.rgb,
                            [W as usize, H as usize],
                        );
                    } else {
                        ui.label("waiting for frames...");
                    }
                });
            });
        });
    }
}

fn main() -> Result<(), eframe::Error> {
    eframe::run_native(
        "MediaServo Clock Loop E2E (source vs received)",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([900.0, 400.0]),
            ..Default::default()
        },
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
}
