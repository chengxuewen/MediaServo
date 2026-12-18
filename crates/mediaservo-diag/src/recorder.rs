//! Self-sampled recording loop (B2-1 slice 1b, O1=B: in-process channels).
//!
//! diag samples system/gpu in-process (zero IPC) and writes JSON messages
//! into mcap slices through [`SliceWriter`]. Cross-process channels
//! (log/media/rtp/event) join later slices via their own loops — this loop
//! owns only the self-sampled faces.
//!
//! Slice lifecycle here is intentionally minimal (slice 1b): fixed slice
//! duration rollover, no quota/retention (that is B2-2's life model).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sysinfo::System;

use crate::channels::channel;
use crate::sampler::{ProcessSampleConfig, ProcessSampler, sample_gpu, sample_system};
use crate::slice::{SliceError, SliceMeta, SliceWriter};
use crate::trigger::{EventQueue, take_pending};

/// Optional extra context for a self-sampled slice (O47): metadata/attachment
/// snapshot and process sampling config.
pub struct RecordContext {
    pub meta: Option<SliceMeta>,
    pub process_cfg: Option<ProcessSampleConfig>,
}

/// Optional message tap receiving every self-sampled message at the same write
/// point as mcap (`topic`, `ts_ns`, JSON bytes). Host-diag uses it to fan out
/// to the live Foxglove bridge without adding a foxglove dependency here.
pub type MessageTap = Arc<dyn Fn(&str, u64, &[u8]) + Send + Sync>;

/// Reusable in-process sampler for the `/diag/system`, `/diag/gpu`,
/// `/diag/process`, and `/diag/event` channels. Host-diag shares one
/// [`SliceWriter`] with its log/telemetry drain; standalone recording uses
/// the same sampler through [`record_with_events`].
pub struct SelfSampler {
    sys: System,
    process_sampler: Option<ProcessSampler>,
    process_cfg: Option<ProcessSampleConfig>,
    events: Option<EventQueue>,
    system_ch: u16,
    gpu_ch: u16,
    event_ch: u16,
    process_ch: Option<u16>,
    tap: Option<MessageTap>,
}

impl SelfSampler {
    pub fn new(
        writer: &mut SliceWriter,
        process_cfg: Option<ProcessSampleConfig>,
        events: Option<EventQueue>,
    ) -> Result<Self, SliceError> {
        let mut sys = System::new();
        sys.refresh_cpu_usage(); // prime the usage rate (needs two points)
        let system_ch = writer.add_channel(channel::SYSTEM)?;
        let gpu_ch = writer.add_channel(channel::GPU)?;
        let event_ch = writer.add_channel(channel::EVENT)?;
        let process_ch = match &process_cfg {
            Some(_) => Some(writer.add_channel(channel::PROCESS)?),
            None => None,
        };
        let process_sampler = process_cfg.as_ref().map(|_| ProcessSampler::system());
        Ok(Self {
            sys,
            process_sampler,
            process_cfg,
            events,
            system_ch,
            gpu_ch,
            event_ch,
            process_ch,
            tap: None,
        })
    }

    /// Install (or clear) the optional message tap.
    pub fn set_tap(&mut self, tap: Option<MessageTap>) {
        self.tap = tap;
    }

    fn tap_emit(&self, topic: &str, ts: u64, bytes: &[u8]) {
        if let Some(tap) = &self.tap {
            tap(topic, ts, bytes);
        }
    }

    /// Write one self-sampled tick; returns the number of messages written.
    pub fn write_tick(&mut self, writer: &mut SliceWriter) -> Result<u64, SliceError> {
        self.sys.refresh_cpu_usage();
        let ts = wall_ns();
        let system_json =
            serde_json::to_string(&sample_system(&mut self.sys)).unwrap_or_else(|_| "{}".into());
        writer.write_message(self.system_ch, ts, system_json.as_bytes())?;
        self.tap_emit(channel::SYSTEM, ts, system_json.as_bytes());
        let gpu_json = serde_json::to_string(&sample_gpu()).unwrap_or_else(|_| "{}".into());
        writer.write_message(self.gpu_ch, ts, gpu_json.as_bytes())?;
        self.tap_emit(channel::GPU, ts, gpu_json.as_bytes());
        let mut written = 2;

        if let (Some(ch), Some(cfg), Some(sampler)) =
            (self.process_ch, self.process_cfg.as_ref(), self.process_sampler.as_mut())
        {
            let snapshot = sampler.sample(&mut self.sys, cfg);
            let json = serde_json::to_string(&snapshot).unwrap_or_else(|_| "{}".into());
            writer.write_message(ch, ts, json.as_bytes())?;
            self.tap_emit(channel::PROCESS, ts, json.as_bytes());
            written += 1;
        }
        if let Some(q) = &self.events {
            for json in take_pending(q) {
                writer.write_message(self.event_ch, ts, json.as_bytes())?;
                self.tap_emit(channel::EVENT, ts, json.as_bytes());
                written += 1;
            }
        }
        Ok(written)
    }
}

/// Wall-clock nanoseconds since epoch (the mcap `log_time`; the dual
/// timestamp discipline keeps `ts_mono_ns` inside payloads).
fn wall_ns() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or_default()
}

/// `record_self_sampled` + the trigger-event queue (B3-1: trigger records
/// ride the `/diag/event` channel of the SAME slice the samples write
/// into — one timeline).
///
/// `slice_max_bytes` is the size half of ruling 22=A ("close by duration OR
/// size, whichever first"). Pass `u64::MAX` for duration-only.
///
/// `early_close` is the shared slice-early-close signal (ruling 27=A): the
/// loop stops promptly when it is already set (another channel closed the
/// slice by size), and sets it when this loop's own size cap fires.
#[allow(clippy::too_many_arguments)]
pub fn record_with_events(
    path: &std::path::Path,
    interval: Duration,
    slice_duration: Duration,
    seal_interval: Duration,
    fsync_interval_secs: u64,
    events: Option<EventQueue>,
    slice_max_bytes: u64,
    early_close: Option<&AtomicBool>,
    ctx: Option<RecordContext>,
) -> Result<(u64, u64), SliceError> {
    let (meta, process_cfg) = match ctx {
        Some(c) => (c.meta, c.process_cfg),
        None => (None, None),
    };

    let mut writer = SliceWriter::create(path)?;
    let mut sampler = SelfSampler::new(&mut writer, process_cfg, events)?;
    if let Some(meta) = &meta
        && let Err(e) = meta.write_into(&mut writer, wall_ns())
    {
        tracing::warn!("diag recorder: slice metadata write failed: {e}");
    }

    let started = Instant::now();
    let mut last_seal = Instant::now();
    let fsync_interval = crate::slice::periodic_sync_interval(fsync_interval_secs);
    let mut last_fsync = Instant::now();
    let mut written = 0u64;
    // Check the on-disk size at most once a second (a stat per sample tick is
    // cheap, but this keeps the gate's "no periodic filesystem churn" spirit).
    let mut last_size_check = Instant::now();
    while started.elapsed() < slice_duration {
        if early_close.is_some_and(|f| f.load(Ordering::Relaxed)) {
            break;
        }
        if !sleep_interruptible(interval, early_close) {
            break;
        }
        written += sampler.write_tick(&mut writer)?;

        if last_seal.elapsed() >= seal_interval {
            writer.seal_chunk()?;
            last_seal = Instant::now();
        }
        let now = Instant::now();
        if crate::slice::periodic_sync_due(fsync_interval, last_fsync, now) {
            writer.sync_data()?;
            last_fsync = now;
        }

        // Ruling 22=A: size is the other half of "whichever first". Checked
        // after the seal so the stat sees the bytes just flushed; at most once
        // a second so a 100 ms sample tick does not stat 10x/s.
        if last_size_check.elapsed() >= Duration::from_secs(1) {
            last_size_check = Instant::now();
            if slice_max_bytes != u64::MAX && writer.current_size_bytes() >= slice_max_bytes {
                if let Some(f) = early_close {
                    f.store(true, Ordering::Relaxed);
                }
                break;
            }
        }
    }
    // Close: finish + fsync + rename + dir fsync — the closed slice at
    // `path` is now readable (Z2 gate).
    writer.close()?;
    let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or_default();
    Ok((written, bytes))
}

/// Sleep up to `duration`, waking every 50 ms to honor the shared early-close
/// signal. Returns `false` when the signal arrived (stop), `true` otherwise.
pub fn sleep_interruptible(duration: Duration, early_close: Option<&AtomicBool>) -> bool {
    let Some(flag) = early_close else {
        std::thread::sleep(duration);
        return true;
    };
    let deadline = Instant::now() + duration;
    while !flag.load(Ordering::Relaxed) {
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        std::thread::sleep((deadline - now).min(Duration::from_millis(50)));
    }
    false
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// No-event-queue shape of [`record_with_events`] (test-only: production
    /// records through the event-queue form).
    fn record_self_sampled(
        path: &std::path::Path,
        interval: Duration,
        slice_duration: Duration,
        seal_interval: Duration,
    ) -> Result<(u64, u64), SliceError> {
        record_with_events(
            path,
            interval,
            slice_duration,
            seal_interval,
            1,
            None,
            u64::MAX,
            None,
            None,
        )
    }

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

    /// Ruling 22=A: a slice closes early when it hits the size cap, not only
    /// when the duration expires. Without this the config knob was accepted and
    /// ignored (audit G1) — a burst could grow one slice to the whole quota.
    #[test]
    fn closes_early_when_size_cap_reached() {
        let dir = std::env::temp_dir().join(format!("diag-rec-size-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("slice.mcap");

        // 60 s duration vs a 1 KiB cap: duration can never be the closer here,
        // so a closure proves the size branch fired.
        let started = Instant::now();
        let early = AtomicBool::new(false);
        let (_written, bytes) = record_with_events(
            &path,
            Duration::from_millis(20),
            Duration::from_secs(60),
            Duration::from_millis(100),
            1,
            None,
            1024,
            Some(&early),
            None,
        )
        .expect("size-capped recording must not fail");
        assert!(early.load(Ordering::Relaxed), "size cap must raise the shared early-close signal");
        let elapsed = started.elapsed();

        assert!(bytes >= 1024, "closed slice should have reached the cap, got {bytes}B");
        assert!(
            elapsed < Duration::from_secs(30),
            "must close on size, not wait out the 60s duration (took {elapsed:?})"
        );

        // Still a valid, readable slice (the Z2 gate applies to early closes too).
        let file = std::fs::File::open(&path).unwrap();
        let mut n = 0u64;
        for msg in mcap::io::MessageReader::new(std::io::BufReader::new(file)) {
            msg.expect("early-closed slice must read back");
            n += 1;
        }
        assert!(n > 0, "early-closed slice has no messages");

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Ruling 27=A: another channel's early close stops this loop promptly,
    /// even when the sample interval is much larger than the remaining wait.
    #[test]
    fn shared_early_close_signal_stops_self_sampling() {
        let dir = std::env::temp_dir().join(format!("diag-rec-early-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("slice.mcap");

        let flag = std::sync::Arc::new(AtomicBool::new(false));
        let flag_setter = flag.clone();
        let setter = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            flag_setter.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let (_written, bytes) = record_with_events(
            &path,
            Duration::from_millis(100),
            Duration::from_secs(60),
            Duration::from_millis(500),
            1,
            None,
            u64::MAX,
            Some(&flag),
            None,
        )
        .expect("early-closed recording must not fail");
        let elapsed = started.elapsed();
        setter.join().unwrap();

        assert!(bytes > 0, "early-closed slice must still close with bytes");
        assert!(
            elapsed < Duration::from_secs(3),
            "must react to the shared signal, not wait out 60s (took {elapsed:?})"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
