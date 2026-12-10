//! host-diag — the diag process skeleton (B2-1 closure form, ruling 8=B).
//!
//! Assembles the delivered pieces into the resident process shape:
//! - self-sampled loop (system/gpu, O1=B in-process channels) -> mcap
//! - log-channel subscription (diag/log/* via attach_open, Monitor preset)
//!   -> drain -> mcap (same-name channel per §1.5)
//! - slice lifecycle: fixed duration rollover (quota/retention is B2-2)
//!
//! B2-4 will wire the fd takeover into init_logging (ruling 8 boundary:
//! real-process-fd-level verification rides B2-4) and the roster
//! (FIXED_APP_BASES 5->6). Until then this skeleton proves the crate
//! closure end-to-end and serves the 60s smoke gate.

use std::path::PathBuf;

use mediaservo_diag::bus_sink::{attach_log_subscriber, drain_logs, mcap_log_channel};
use mediaservo_diag::recorder::record_self_sampled;
use mediaservo_diag::slice::SliceWriter;

/// Defaults for the skeleton; B2-3 replaces them with the config faces.
mod defaults {
    use std::time::Duration;

    pub const SLICE_DURATION: Duration = Duration::from_secs(60);
    pub const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);
    pub const SEAL_INTERVAL: Duration = Duration::from_secs(1);
    pub const DRAIN_POLL: Duration = Duration::from_millis(50);
    /// Log roles to subscribe (L2: same-source with the oxfile roster is a
    /// B2-4 wiring; skeleton uses the fixed app bases minus recorder's
    /// disable semantics — see plan §5.1 "subscribed but not started").
    pub const LOG_ROLES: &[&str] = &["agent", "recorder", "controller", "emergency", "audio"];
}

fn main() {
    let out_dir = PathBuf::from(std::env::var("DIAG_OUT_DIR").unwrap_or_else(|_| {
        eprintln!("host-diag: DIAG_OUT_DIR unset — defaulting to ./diag-out");
        "diag-out".to_string()
    }));
    std::fs::create_dir_all(&out_dir).expect("create diag out dir");

    let rt =
        tokio::runtime::Builder::new_current_thread().enable_all().build().expect("diag runtime");

    println!("host-diag skeleton: out={} slice=60s sample=1s drain=50ms", out_dir.display());

    rt.block_on(async move {
        let mut slice_seq = 0u64;
        loop {
            let slice_path = out_dir.join(format!("2026-{slice_seq:04}.mcap"));
            // Self-sampled channels: run the recorder for one slice duration
            // on a worker thread (record_self_sampled blocks).
            let rec_path = slice_path.clone();
            let rec = std::thread::spawn(move || {
                record_self_sampled(
                    &rec_path,
                    defaults::SAMPLE_INTERVAL,
                    defaults::SLICE_DURATION,
                    defaults::SEAL_INTERVAL,
                )
            });

            // Log channel: attach + drain for the same slice window. A real
            // slice file would be shared between both writers; the skeleton
            // keeps them in one slice via a second channel on a separate
            // file per slice index is B2-2's problem — here: separate file.
            let log_path = out_dir.join(format!("2026-log-{slice_seq:04}.mcap"));
            let topics: Vec<String> =
                defaults::LOG_ROLES.iter().map(|r| format!("diag/log/{r}")).collect();
            let drain_task = tokio::task::spawn(async move {
                if let Ok((bus, streams)) = attach_log_subscriber(&topics) {
                    let mut writer = SliceWriter::create(&log_path).expect("slice create");
                    // one channel per role topic (L2 per-process channels)
                    let chs: Vec<(String, u16)> = topics
                        .iter()
                        .map(|t| {
                            let role = t.trim_start_matches("diag/log/");
                            (t.clone(), writer.add_channel(&mcap_log_channel(role)).unwrap())
                        })
                        .collect();
                    let slice_start = std::time::Instant::now();
                    while slice_start.elapsed() < defaults::SLICE_DURATION {
                        let streams_v = streams.clone();
                        drain_logs(streams_v, |frame| {
                            let ts = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_nanos() as u64)
                                .unwrap_or_default();
                            let role = frame.topic.trim_start_matches("diag/log/").to_string();
                            let payload = serde_json::json!({
                                "topic": frame.topic,
                                "line": String::from_utf8_lossy(&frame.payload).trim_end(),
                            })
                            .to_string();
                            let ch = chs
                                .iter()
                                .find(|(t, _)| *t == frame.topic)
                                .map(|(_, id)| *id)
                                .expect("channel exists for drained topic");
                            writer.write_message(ch, ts, payload.as_bytes()).ok();
                            let _ = role;
                        })
                        .await;
                        tokio::time::sleep(defaults::DRAIN_POLL).await;
                    }
                    writer.close().expect("log slice close");
                    drop(bus);
                }
            });

            let rec = rec.join().expect("self-sample thread");
            let _ = drain_task.await;
            match rec {
                Ok((written, _bytes)) => {
                    println!("host-diag: slice {slice_seq} closed, {written} self-sampled messages")
                }
                Err(e) => eprintln!("host-diag: self-sample failed: {e:?}"),
            }
            slice_seq += 1;
        }
    });
}
