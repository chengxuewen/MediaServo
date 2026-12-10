//! Self-sampled recording loop (B2-1 slice 1b, O1=B: in-process channels).
//!
//! diag samples system/gpu in-process (zero IPC) and writes JSON messages
//! into mcap slices through [`SliceWriter`]. Cross-process channels
//! (log/media/rtp/event) join later slices via their own loops — this loop
//! owns only the self-sampled faces.
//!
//! Slice lifecycle here is intentionally minimal (slice 1b): fixed slice
//! duration rollover, no quota/retention (that is B2-2's life model).

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sysinfo::System;

use crate::channels::channel;
use crate::sampler::{sample_gpu, sample_system};
use crate::slice::{SliceError, SliceWriter};
use crate::trigger::{EventQueue, take_pending};

/// Wall-clock nanoseconds since epoch (the mcap `log_time`; the dual
/// timestamp discipline keeps `ts_mono_ns` inside payloads).
fn wall_ns() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or_default()
}

/// Record self-sampled channels (system/gpu) into one slice at `path`,
/// sampling at `interval` until `slice_duration` elapses, sealing a chunk
/// every `seal_interval`. Returns messages written and bytes of the closed
/// slice — both observable for the acceptance gate (real mcap file holds
/// system/gpu JSON messages, closed slice readable).
///
/// Never panics: sampling folds into defaults (capability-predicate rule);
/// write errors propagate as `SliceError` to the caller (observable
/// degradation, not a crash).
pub fn record_self_sampled(
    path: &std::path::Path,
    interval: Duration,
    slice_duration: Duration,
    seal_interval: Duration,
) -> Result<(u64, u64), SliceError> {
    record_with_events(path, interval, slice_duration, seal_interval, None)
}

/// `record_self_sampled` + the trigger-event queue (B3-1: trigger records
/// ride the `/diag/event` channel of the SAME slice the samples write
/// into — one timeline).
pub fn record_with_events(
    path: &std::path::Path,
    interval: Duration,
    slice_duration: Duration,
    seal_interval: Duration,
    events: Option<EventQueue>,
) -> Result<(u64, u64), SliceError> {
    let mut sys = System::new();
    sys.refresh_cpu_usage(); // prime the usage rate (needs two points)

    let mut writer = SliceWriter::create(path)?;
    let system_ch = writer.add_channel(channel::SYSTEM)?;
    let gpu_ch = writer.add_channel(channel::GPU)?;
    let event_ch = writer.add_channel(channel::EVENT)?;

    let started = Instant::now();
    let mut last_seal = Instant::now();
    let mut written = 0u64;
    while started.elapsed() < slice_duration {
        std::thread::sleep(interval);
        sys.refresh_cpu_usage();

        let ts = wall_ns();
        let system_json =
            serde_json::to_string(&sample_system(&mut sys)).unwrap_or_else(|_| "{}".to_string());
        writer.write_message(system_ch, ts, system_json.as_bytes())?;
        let gpu_json = serde_json::to_string(&sample_gpu()).unwrap_or_else(|_| "{}".to_string());
        writer.write_message(gpu_ch, ts, gpu_json.as_bytes())?;
        written += 2;

        // B3-1: trigger records drained once per tick onto /diag/event.
        if let Some(q) = &events {
            for json in take_pending(q) {
                writer.write_message(event_ch, ts, json.as_bytes())?;
                written += 1;
            }
        }

        if last_seal.elapsed() >= seal_interval {
            writer.seal_chunk()?;
            last_seal = Instant::now();
        }
    }
    // Close: finish + fsync + rename + dir fsync — the closed slice at
    // `path` is now readable (Z2 gate).
    writer.close()?;
    let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or_default();
    Ok((written, bytes))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn records_self_sampled_slice_readable() {
        let dir = std::env::temp_dir().join(format!("diag-rec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("slice.mcap");

        // 3s slice, 100ms sampling, 500ms seal — fast test, same shape as
        // the 60s smoke gate (1 Hz / 1s seal) at scaled-down intervals.
        let (written, bytes) = record_self_sampled(
            &path,
            Duration::from_millis(100),
            Duration::from_secs(3),
            Duration::from_millis(500),
        )
        .expect("self-sampled recording must not fail");

        assert!(written >= 20, "expected >=20 messages, got {written}");
        assert!(bytes > 0, "closed slice must have bytes on disk");

        // Closed slice readable: every message parses back through the
        // official reader; both channel topics present; payloads are JSON.
        let file = std::fs::File::open(&path).unwrap();
        let reader = mcap::io::MessageReader::new(std::io::BufReader::new(file));
        let mut seen = std::collections::HashSet::new();
        let mut n = 0u64;
        for msg in reader {
            let msg = msg.expect("closed slice message must read back");
            seen.insert(msg.channel.topic.clone());
            serde_json::from_slice::<serde_json::Value>(&msg.data).expect("payload is JSON");
            n += 1;
        }
        assert_eq!(n, written, "reader count must equal written count");
        assert!(seen.contains(channel::SYSTEM), "missing system channel");
        assert!(seen.contains(channel::GPU), "missing gpu channel");

        std::fs::remove_dir_all(&dir).ok();
    }
}
