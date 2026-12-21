//! S0 (camera-chain T0) lightweight stage timings and `/proc/self` sampling.
//!
//! One shared counter block is recorded by host-capturer (capture wait / convert /
//! publish) and host-streamer (subscribe wait / encode entry). The periodic summary
//! line is deliberately plain text (`capture stats: ...`) so field evidence can be
//! grepped without a metrics backend.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Stage timings accumulated over the reporting window. All fields are nanoseconds.
#[derive(Default)]
pub struct CaptureStats {
    frames: AtomicU64,
    publish_write_passes: AtomicU64,
    capture_wait_ns: AtomicU64,
    convert_ns: AtomicU64,
    publish_ns: AtomicU64,
    subscribe_wait_ns: AtomicU64,
    encode_entry_ns: AtomicU64,
    drops: AtomicU64,
    reconnects: AtomicU64,
    streamer_frames: AtomicU64,
}

impl CaptureStats {
    /// Record one successfully published frame with its capturer-side stage timings.
    pub fn record_frame(&self, capture_wait_ns: u64, convert_ns: u64, publish_ns: u64) {
        self.frames.fetch_add(1, Ordering::Relaxed);
        self.capture_wait_ns.fetch_add(capture_wait_ns, Ordering::Relaxed);
        self.convert_ns.fetch_add(convert_ns, Ordering::Relaxed);
        self.publish_ns.fetch_add(publish_ns, Ordering::Relaxed);
    }

    /// Record SHM publish write passes for published frames (FrameBus counter delta).
    pub fn record_write_passes(&self, passes: u64) {
        self.publish_write_passes.fetch_add(passes, Ordering::Relaxed);
    }

    /// Record streamer-side wait for the next frame (before delivery).
    pub fn record_subscribe_wait(&self, ns: u64) {
        self.subscribe_wait_ns.fetch_add(ns, Ordering::Relaxed);
    }

    /// Record streamer-side time spent entering the encoder (write call duration).
    pub fn record_encode_entry(&self, ns: u64) {
        self.encode_entry_ns.fetch_add(ns, Ordering::Relaxed);
    }

    /// Record one frame processed by the streamer (subscribe wait + encoder entry).
    pub fn record_streamer_frame(&self, subscribe_wait_ns: u64, encode_entry_ns: u64) {
        self.streamer_frames.fetch_add(1, Ordering::Relaxed);
        self.subscribe_wait_ns.fetch_add(subscribe_wait_ns, Ordering::Relaxed);
        self.encode_entry_ns.fetch_add(encode_entry_ns, Ordering::Relaxed);
    }

    /// Count one dropped/invalid frame.
    pub fn record_drop(&self) {
        self.drops.fetch_add(1, Ordering::Relaxed);
    }

    /// Count one reconnect attempt/event.
    pub fn record_reconnect(&self) {
        self.reconnects.fetch_add(1, Ordering::Relaxed);
    }

    pub fn frames(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    /// Render `capture stats: ...` with per-frame averages and a process CPU/IO sample.
    ///
    /// `streamer_frames` is the count used for subscribe/encode averages; pass 0 when
    /// this process has no streamer-side records (fields then print `not_measured`).
    pub fn format_capture_stats(
        &self,
        _window: Duration,
        sampler: &mut ProcSampler,
        extra: &str,
    ) -> String {
        let frames = self.frames.load(Ordering::Relaxed);
        let streamer_frames = self.streamer_frames.load(Ordering::Relaxed);
        let avg_ms = |total: &AtomicU64, n: u64| {
            if n == 0 {
                "not_measured".to_string()
            } else {
                format!("{:.3}", total.load(Ordering::Relaxed) as f64 / n as f64 / 1_000_000.0)
            }
        };
        let proc = sampler.sample();
        format!(
            "capture stats: frames={frames} publish_write_passes={} streamer_frames={streamer_frames} capture_wait_ms={} convert_ms={} publish_ms={} subscribe_wait_ms={} encode_entry_ms={} drops={} reconnects={} cpu_pct={:.1} write_bytes={} allocs=not_measured pool_empty=not_measured {}",
            self.publish_write_passes.load(Ordering::Relaxed),
            avg_ms(&self.capture_wait_ns, frames),
            avg_ms(&self.convert_ns, frames),
            avg_ms(&self.publish_ns, frames),
            avg_ms(&self.subscribe_wait_ns, streamer_frames),
            avg_ms(&self.encode_entry_ns, streamer_frames),
            self.drops.load(Ordering::Relaxed),
            self.reconnects.load(Ordering::Relaxed),
            proc.cpu_pct,
            proc.write_bytes,
            extra,
        )
    }

    /// Reset the window counters after emitting a periodic line.
    pub fn reset_window(&self) {
        // Keep structural counters (drops/reconnects) monotonic over process lifetime;
        // only stage averages are per-window.
        self.frames.store(0, Ordering::Relaxed);
        self.publish_write_passes.store(0, Ordering::Relaxed);
        self.capture_wait_ns.store(0, Ordering::Relaxed);
        self.convert_ns.store(0, Ordering::Relaxed);
        self.publish_ns.store(0, Ordering::Relaxed);
        self.subscribe_wait_ns.store(0, Ordering::Relaxed);
        self.encode_entry_ns.store(0, Ordering::Relaxed);
        self.streamer_frames.store(0, Ordering::Relaxed);
    }
}

/// One `/proc/self` observation: process CPU% over the interval since the previous
/// sample, plus cumulative `write_bytes` from `/proc/self/io`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProcSample {
    pub cpu_pct: f64,
    pub write_bytes: u64,
}

pub struct ProcSampler {
    prev_ticks: Option<u64>,
    prev_at: Instant,
    prev_write: Option<u64>,
}

impl Default for ProcSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcSampler {
    pub fn new() -> Self {
        Self { prev_ticks: None, prev_at: Instant::now(), prev_write: None }
    }

    pub fn sample(&mut self) -> ProcSample {
        let now = Instant::now();
        let ticks = read_self_ticks();
        let cpu_pct = match (self.prev_ticks, ticks) {
            (Some(old), Some(new)) if now > self.prev_at => {
                let elapsed = now.duration_since(self.prev_at).as_secs_f64();
                let hz = clock_ticks_per_sec() as f64;
                if elapsed > 0.0 && hz > 0.0 && new >= old {
                    ((new - old) as f64 / hz / elapsed) * 100.0
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        let write = read_self_write_bytes();
        let write_bytes = write.or(self.prev_write).unwrap_or(0);
        if let Some(t) = ticks {
            self.prev_ticks = Some(t);
        }
        self.prev_at = now;
        if write.is_some() {
            self.prev_write = write;
        }
        ProcSample { cpu_pct, write_bytes }
    }
}

/// Parse `utime + stime` (fields 14+15) from `/proc/<pid>/stat` text.
fn parse_stat_ticks(stat: &str) -> Option<u64> {
    let after_comm = stat.rsplit_once(')')?.1;
    let fields: Vec<&str> = after_comm.split_whitespace().collect();
    // After comm, field 3 is index 0; utime (field 14) is index 11, stime (15) index 12.
    let utime = fields.get(11)?.parse::<u64>().ok()?;
    let stime = fields.get(12)?.parse::<u64>().ok()?;
    Some(utime + stime)
}

/// Parse `write_bytes: N` kB from `/proc/<pid>/io` text.
fn parse_write_bytes(io: &str) -> Option<u64> {
    io.lines().find_map(|line| {
        let rest = line.strip_prefix("write_bytes:")?;
        rest.trim().parse::<u64>().ok().map(|kib| kib * 1024)
    })
}

fn read_self_ticks() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/stat").ok()?;
    parse_stat_ticks(&text)
}

fn read_self_write_bytes() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/io").ok()?;
    parse_write_bytes(&text)
}

fn clock_ticks_per_sec() -> i64 {
    // SAFETY: sysconf is a read-only libc query with no pointer arguments.
    unsafe { libc::sysconf(libc::_SC_CLK_TCK) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_self_stat_utime_and_stime() {
        // Minimal stat line: pid (comm with spaces/parens) state ... utime=100 stime=50.
        // Fields after ')': state(3), ppid(4), pgrp(5), session(6), tty_nr(7), tpgid(8),
        // flags(9), minflt(10), cminflt(11), majflt(12), cmajflt(13), utime(14), stime(15).
        let mut fields =
            vec!["S", "1", "1", "1", "0", "-1", "4194304", "0", "0", "0", "0", "100", "50"];
        fields.resize(30, "0");
        let stat = format!("1234 (host (capturer)) {}", fields.join(" "));
        assert_eq!(parse_stat_ticks(&stat), Some(150));
    }

    #[test]
    fn parses_self_io_write_bytes_in_kib() {
        let io = "rchar: 10\nwchar: 20\nsyscr: 1\nsyscw: 2\nread_bytes: 0\nwrite_bytes: 42\n";
        assert_eq!(parse_write_bytes(io), Some(42 * 1024));
        assert_eq!(parse_write_bytes("rchar: 1\n"), None);
    }

    #[test]
    fn capture_stats_line_contains_all_five_stages_and_unknown_markers() {
        let stats = CaptureStats::default();
        stats.record_frame(1_000_000, 2_000_000, 3_000_000);
        let mut sampler = ProcSampler::new();
        let line = stats.format_capture_stats(
            Duration::from_secs(5),
            &mut sampler,
            "wire=legacy_v0:true,WIRE_VERSION:0,msf1:true",
        );
        assert!(line.starts_with("capture stats: "), "{line}");
        for needle in [
            "capture_wait_ms=1.000",
            "convert_ms=2.000",
            "publish_ms=3.000",
            "subscribe_wait_ms=not_measured",
            "encode_entry_ms=not_measured",
            "drops=0",
            "reconnects=0",
            "cpu_pct=",
            "write_bytes=",
            "allocs=not_measured",
            "pool_empty=not_measured",
            "wire=legacy_v0:true",
        ] {
            assert!(line.contains(needle), "missing {needle} in {line}");
        }
        assert!(!line.contains('\n'), "summary must stay one line");
    }

    #[test]
    fn streamer_counters_format_when_present() {
        let stats = CaptureStats::default();
        stats.record_streamer_frame(4_000_000, 5_000_000);
        stats.record_streamer_frame(4_000_000, 5_000_000);
        let mut sampler = ProcSampler::new();
        let line = stats.format_capture_stats(Duration::from_secs(5), &mut sampler, "source=test");
        assert!(line.contains("streamer_frames=2"), "{line}");
        assert!(line.contains("subscribe_wait_ms=4.000"), "{line}");
        assert!(line.contains("encode_entry_ms=5.000"), "{line}");
    }
}
