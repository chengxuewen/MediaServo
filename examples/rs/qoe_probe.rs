//! B2 probe: consume one video producer and print QoE snapshots once per second.
//!
//! This is the smallest native receiver that drives the client QoE tick (the same
//! code path the SDK uses), so it can also produce the raw `getStats` report:
//!   MEDIASERVO_STATS_DUMP=1 [MEDIASERVO_STATS_DUMP_PATH=/tmp/x.json]
//!
//! Env: MSRTC_WS_URL, MSRTC_ROOM, MSRTC_USER, MSRTC_PASS, MSRTC_RUN_SECS (default 12).

use std::time::Duration;

use mediaservo_client::ClientConfig;
use mediaservo_client::{RoomSession, auth::login, config::http_base_from_signaling};
use mediaservo_common::protocol::PeerRole;

#[tokio::main]
async fn main() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
    if let Err(e) = run().await {
        eprintln!("qoe_probe FAILED: {e:#}");
        std::process::exit(1);
    }
}

fn required_env(key: &str) -> Result<String, Box<dyn std::error::Error>> {
    std::env::var(key).map_err(|_| format!("{key} is required").into())
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let signaling_url = required_env("MSRTC_WS_URL")?;
    let room_id = required_env("MSRTC_ROOM")?;
    let user = required_env("MSRTC_USER")?;
    let pass = required_env("MSRTC_PASS")?;
    let run_secs = std::env::var("MSRTC_RUN_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(12);

    let http_base = http_base_from_signaling(&signaling_url)?;
    let token = login(&http_base, &user, &pass).await?;
    let cfg = ClientConfig {
        signaling_url,
        room_id,
        psk: None,
        jwt: Some(token.jwt),
        role: PeerRole::Consumer,
        hmac_key: None,
        identity_dir: None,
    };
    let mut session = RoomSession::connect(&cfg).await?;
    let producer = session.wait_video_producer(Duration::from_secs(30)).await?;
    println!("video producer: {producer}");

    let consumer = session.consume(&producer).await?;
    let qoe = consumer.on_qoe(
        Duration::from_secs(1),
        Box::new(|s| {
            println!(
                "qoe fps={} kbps={} loss={:.2}% decoded={} decode_ms={} jitter={} rtt={} e2e={} valid={}",
                s.fps,
                s.kbps,
                s.lost_percent,
                s.decoded_total,
                s.avg_decode_ms,
                s.jitter_ms,
                s.rtt_ms,
                s.e2e_latency_ms,
                s.e2e_valid
            );
        }),
    );

    // The frame channel may back up; the QoE tick reads stats from the slot and
    // does not depend on consumption. Keep the session/slot alive for the window.
    tokio::time::sleep(Duration::from_secs(run_secs)).await;
    qoe.abort();
    consumer.close();
    println!("done");
    Ok(())
}