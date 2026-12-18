//! Resource samplers (diag-blackbox §1.3 data-source matrix, R1/R2/R5).
//!
//! All sampling goes through the `sysinfo` abstraction (plan §1.4: no direct
//! `/proc`/`/sys` reads for system metrics — the GPU probe is the documented
//! exception, platform-specific by nature). Samples serialize as JSON; the
//! first consumer prints to stdout (B1: verify semantics and cost, no mcap).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sysinfo::{Components, Disks, Networks, ProcessesToUpdate, System};

use crate::gpu::{GpuProbe, probe_gpu};

/// One system-level sample (channel `/diag/system`).
#[derive(Debug, Clone, Serialize)]
pub struct SystemSample {
    /// Wall-clock seconds since epoch (dual-timestamp discipline: mcap
    /// `log_time` carries the wall clock, payloads keep `ts_mono_ns` — here
    /// the stdout consumer only needs the wall clock).
    pub ts_wall: f64,
    /// Aggregate CPU utilization percent across cores.
    pub cpu_percent: f32,
    /// CPU percent rounded to one decimal (numeric display companion).
    pub cpu_percent_1dp: f32,
    /// Load average (1 min) where available.
    pub load1: Option<f64>,
    /// Used memory bytes.
    pub mem_used_bytes: u64,
    /// Used memory GiB (IEC, numeric display companion).
    pub mem_used_gib: f64,
    /// Total memory bytes.
    pub mem_total_bytes: u64,
    /// Total memory GiB (IEC, numeric display companion).
    pub mem_total_gib: f64,
    /// Swap used bytes (0 when swap absent).
    pub swap_used_bytes: u64,
    /// Swap used GiB (IEC, numeric display companion).
    pub swap_used_gib: f64,
    /// Per-disk (mount point, used, total) — capacity view only.
    pub disks: Vec<DiskCap>,
    /// Per-interface (name, rx bytes, tx bytes) counters.
    pub networks: Vec<NetIf>,
    /// CPU package temperature (°C) where available.
    pub temp_c: Option<f32>,
}

/// Disk capacity sample (R2's IO bytes come through `DiskUsage` in a later
/// slice; capacity is what `sysinfo::Disk` exposes per mount).
#[derive(Debug, Clone, Serialize)]
pub struct DiskCap {
    pub mount: String,
    pub used_bytes: u64,
    pub used_gib: f64,
    pub total_bytes: u64,
    pub total_gib: f64,
}

/// Network interface counters.
#[derive(Debug, Clone, Serialize)]
pub struct NetIf {
    pub name: String,
    pub rx_bytes: u64,
    pub rx_mib: f64,
    pub tx_bytes: u64,
    pub tx_mib: f64,
}

/// GPU sample or the `unsupported` marker (channel `/diag/gpu`).
#[derive(Debug, Clone, Serialize)]
pub struct GpuSampleOut {
    pub ts_wall: f64,
    /// `sysfs` when the probe succeeded; the probe trail otherwise.
    pub source: &'static str,
    /// Present when the source was readable.
    pub load_percent: Option<u32>,
    pub freq_hz: Option<u64>,
    pub freq_mhz: Option<f64>,
}

fn now_wall() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or_default()
}

/// Sample system resources. Never panics; missing values fold into None/zero.
pub fn sample_system(sys: &mut System) -> SystemSample {
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    let load1 = System::load_average().one;
    let disks = Disks::new_with_refreshed_list();
    let networks = Networks::new_with_refreshed_list();

    let disks: Vec<DiskCap> = disks
        .list()
        .iter()
        .map(|d| {
            let used_bytes = d.total_space().saturating_sub(d.available_space());
            let total_bytes = d.total_space();
            DiskCap {
                mount: d.mount_point().to_string_lossy().into_owned(),
                used_bytes,
                used_gib: crate::units::bytes_to_gib(used_bytes),
                total_bytes,
                total_gib: crate::units::bytes_to_gib(total_bytes),
            }
        })
        .collect();
    let nets: Vec<NetIf> = networks
        .iter()
        .map(|(name, n)| {
            let rx_bytes = n.total_received();
            let tx_bytes = n.total_transmitted();
            NetIf {
                name: name.to_string(),
                rx_bytes,
                rx_mib: crate::units::bytes_to_mib(rx_bytes),
                tx_bytes,
                tx_mib: crate::units::bytes_to_mib(tx_bytes),
            }
        })
        .collect();
    let cpu_percent = sys.global_cpu_usage();
    let mem_used_bytes = sys.used_memory();
    let mem_total_bytes = sys.total_memory();
    let swap_used_bytes = sys.used_swap();

    SystemSample {
        ts_wall: now_wall(),
        cpu_percent,
        cpu_percent_1dp: crate::units::round1(f64::from(cpu_percent)) as f32,
        load1: Some(load1).filter(|l| l.is_finite()),
        mem_used_bytes,
        mem_used_gib: crate::units::bytes_to_gib(mem_used_bytes),
        mem_total_bytes,
        mem_total_gib: crate::units::bytes_to_gib(mem_total_bytes),
        swap_used_bytes,
        swap_used_gib: crate::units::bytes_to_gib(swap_used_bytes),
        disks,
        networks: nets,
        temp_c: Components::new_with_refreshed_list()
            .list()
            .iter()
            .find(|c| c.label().to_lowercase().contains("cpu"))
            .and_then(|c| c.temperature())
            .filter(|t| t.is_finite()),
    }
}

/// Sample GPU via the probe chain. Never panics.
pub fn sample_gpu() -> GpuSampleOut {
    let out = GpuSampleOut {
        ts_wall: now_wall(),
        source: "sysfs",
        load_percent: None,
        freq_hz: None,
        freq_mhz: None,
    };
    match probe_gpu() {
        GpuProbe::Available(s) => GpuSampleOut {
            load_percent: s.load_percent,
            freq_hz: s.freq_hz,
            freq_mhz: s.freq_hz.map(crate::units::hz_to_mhz),
            ..out
        },
        GpuProbe::PermissionDenied => GpuSampleOut { source: "unsupported(root-gated)", ..out },
        GpuProbe::Unavailable => GpuSampleOut { source: "unsupported", ..out },
    }
}

// ── /diag/process sampling (O47 step ②, R1/R5 + O16 degradation) ─────────

/// Linux `/proc/<pid>/io` probe status (O16 ruling 51=A). Other platforms
/// report `Unavailable`; the probe is the documented platform exception to
/// the no-direct-/proc rule because sysinfo cannot distinguish permission
/// denial from a genuine zero counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoProbeStatus {
    Ok,
    PermissionDenied,
    Unavailable,
}

impl IoProbeStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::PermissionDenied => "unsupported(permission)",
            Self::Unavailable => "unsupported",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcessProbeData {
    pub io_read_bytes: Option<u64>,
    pub io_write_bytes: Option<u64>,
    pub fd_count: Option<u32>,
    pub io_status: IoProbeStatus,
}

impl Default for ProcessProbeData {
    fn default() -> Self {
        Self {
            io_read_bytes: None,
            io_write_bytes: None,
            fd_count: None,
            io_status: IoProbeStatus::Unavailable,
        }
    }
}

/// Injectable process probe (V1/O16 tests replace it with fakes).
pub trait ProcessProbe: Send {
    fn probe(&self, pid: u32) -> ProcessProbeData;
}

/// Production probe: Linux reads `/proc/<pid>/io` + `/proc/<pid>/fd` count;
/// other platforms report `unsupported` (sysinfo lacks a permission reason).
pub struct SystemProcessProbe;

impl ProcessProbe for SystemProcessProbe {
    fn probe(&self, pid: u32) -> ProcessProbeData {
        #[cfg(target_os = "linux")]
        {
            let io = std::fs::read_to_string(format!("/proc/{pid}/io"));
            let (io_status, io_read_bytes, io_write_bytes) = match io {
                Ok(text) => match parse_proc_io(&text) {
                    Some((r, w)) => (IoProbeStatus::Ok, Some(r), Some(w)),
                    None => (IoProbeStatus::Unavailable, None, None),
                },
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                    (IoProbeStatus::PermissionDenied, None, None)
                }
                Err(_) => (IoProbeStatus::Unavailable, None, None),
            };
            let fd_count =
                std::fs::read_dir(format!("/proc/{pid}/fd")).ok().map(|rd| rd.count() as u32);
            ProcessProbeData { io_read_bytes, io_write_bytes, fd_count, io_status }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = pid;
            ProcessProbeData::default()
        }
    }
}

/// Parse the two storage-layer counters from `/proc/<pid>/io` text
/// (read_bytes/write_bytes; V1 unit mapping). Missing either -> None.
fn parse_proc_io(text: &str) -> Option<(u64, u64)> {
    let mut read = None;
    let mut write = None;
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("read_bytes:") {
            read = v.trim().parse::<u64>().ok();
        } else if let Some(v) = line.strip_prefix("write_bytes:") {
            write = v.trim().parse::<u64>().ok();
        }
    }
    Some((read?, write?))
}

/// Per-process sample entry (channel `/diag/process`).
#[derive(Debug, Clone, Serialize)]
pub struct ProcessSample {
    pub ts_wall: f64,
    /// `our` (exe under an instance root) or `external`.
    pub scope: &'static str,
    pub pid: u32,
    pub name: String,
    pub exe: Option<String>,
    pub cpu_percent: f32,
    pub cpu_percent_1dp: f32,
    pub rss_bytes: u64,
    pub rss_mib: f64,
    pub virtual_bytes: u64,
    pub virtual_mib: f64,
    pub threads: Option<u32>,
    pub fd_count: Option<u32>,
    /// Cumulative storage-layer read/write bytes (Linux block-layer, excludes
    /// page cache; null when unsupported/permission — never fake 0).
    pub io_read_bytes_total: Option<u64>,
    pub io_write_bytes_total: Option<u64>,
    pub io_read_bytes_delta: Option<u64>,
    pub io_write_bytes_delta: Option<u64>,
    pub io_read_bytes_per_sec: Option<f64>,
    pub io_write_bytes_per_sec: Option<f64>,
    /// `ok` | `unsupported(permission)` | `unsupported`
    pub io_status: &'static str,
}

/// One `/diag/process` snapshot message: all our media processes + external
/// top-N sorted by CPU+memory (O16: never by unreadable IO).
#[derive(Debug, Clone, Serialize)]
pub struct ProcessSnapshot {
    pub ts_wall: f64,
    pub total_processes: usize,
    pub top_n: usize,
    pub our: Vec<ProcessSample>,
    pub external_top: Vec<ProcessSample>,
}

/// Scope selection: our process exe falls under any instance root (V3);
/// `exe() == None` is conservatively external, never silently dropped.
pub fn is_our_process(exe: Option<&Path>, instance_dirs: &[PathBuf]) -> bool {
    let Some(exe) = exe else { return false };
    instance_dirs.iter().any(|root| exe.starts_with(root))
}

/// Default external top-N size until B0/O2 tunes it.
pub const DEFAULT_EXTERNAL_TOP_N: usize = 5;

pub struct ProcessSampler {
    probe: Box<dyn ProcessProbe>,
    prev_io: HashMap<u32, (u64, u64, Instant)>,
}

impl ProcessSampler {
    pub fn new(probe: Box<dyn ProcessProbe>) -> Self {
        Self { probe, prev_io: HashMap::new() }
    }

    pub fn system() -> Self {
        Self::new(Box::new(SystemProcessProbe))
    }

    /// Sample live processes through sysinfo + the probe.
    pub fn sample(&mut self, sys: &mut System, cfg: &ProcessSampleConfig) -> ProcessSnapshot {
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let mut raw = Vec::new();
        for p in sys.processes().values() {
            let pid = p.pid().as_u32();
            let probe = self.probe.probe(pid);
            raw.push(RawProcess {
                pid,
                name: p.name().to_string_lossy().into_owned(),
                exe: p.exe().map(|e| e.to_path_buf()),
                cpu_percent: p.cpu_usage(),
                rss_bytes: p.memory(),
                virtual_bytes: p.virtual_memory(),
                threads: p.tasks().map(|t| (t.len() + 1) as u32),
                probe,
            });
        }
        self.sample_raw(raw, cfg, Instant::now())
    }

    fn sample_raw(
        &mut self,
        raw: Vec<RawProcess>,
        cfg: &ProcessSampleConfig,
        now: Instant,
    ) -> ProcessSnapshot {
        let ts_wall = now_wall();
        let total_processes = raw.len();
        let mut our = Vec::new();
        let mut external = Vec::new();
        for rp in raw {
            let sample = self.build_sample(rp, cfg, now, ts_wall);
            if sample.scope == "our" {
                our.push(sample);
            } else {
                external.push(sample);
            }
        }
        our.sort_by_key(|p| p.pid);
        external.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.rss_bytes.cmp(&a.rss_bytes))
                .then_with(|| a.pid.cmp(&b.pid))
        });
        let top_n = if cfg.top_n == 0 { DEFAULT_EXTERNAL_TOP_N } else { cfg.top_n };
        external.truncate(top_n);
        ProcessSnapshot { ts_wall, total_processes, top_n, our, external_top: external }
    }

    fn build_sample(
        &mut self,
        rp: RawProcess,
        cfg: &ProcessSampleConfig,
        now: Instant,
        ts_wall: f64,
    ) -> ProcessSample {
        let scope =
            if is_our_process(rp.exe.as_deref(), &cfg.instance_dirs) { "our" } else { "external" };
        let status = rp.probe.io_status;
        let (mut total_r, mut total_w, mut delta_r, mut delta_w, mut rate_r, mut rate_w) =
            (None, None, None, None, None, None);
        if status == IoProbeStatus::Ok
            && let (Some(r), Some(w)) = (rp.probe.io_read_bytes, rp.probe.io_write_bytes)
        {
            total_r = Some(r);
            total_w = Some(w);
            if let Some((pr, pw, pt)) = self.prev_io.get(&rp.pid).copied() {
                let dt = now.duration_since(pt).as_secs_f64();
                if r >= pr {
                    let d = r - pr;
                    delta_r = Some(d);
                    if dt > 0.0 {
                        rate_r = Some(d as f64 / dt);
                    }
                }
                if w >= pw {
                    let d = w - pw;
                    delta_w = Some(d);
                    if dt > 0.0 {
                        rate_w = Some(d as f64 / dt);
                    }
                }
            }
            self.prev_io.insert(rp.pid, (r, w, now));
        } else {
            self.prev_io.remove(&rp.pid);
        }
        ProcessSample {
            ts_wall,
            scope,
            pid: rp.pid,
            name: rp.name,
            exe: rp.exe.map(|e| e.to_string_lossy().into_owned()),
            cpu_percent: rp.cpu_percent,
            cpu_percent_1dp: crate::units::round1(f64::from(rp.cpu_percent)) as f32,
            rss_bytes: rp.rss_bytes,
            rss_mib: crate::units::bytes_to_mib(rp.rss_bytes),
            virtual_bytes: rp.virtual_bytes,
            virtual_mib: crate::units::bytes_to_mib(rp.virtual_bytes),
            threads: rp.threads,
            fd_count: rp.probe.fd_count,
            io_read_bytes_total: total_r,
            io_write_bytes_total: total_w,
            io_read_bytes_delta: delta_r,
            io_write_bytes_delta: delta_w,
            io_read_bytes_per_sec: rate_r,
            io_write_bytes_per_sec: rate_w,
            io_status: status.as_str(),
        }
    }
}

pub struct ProcessSampleConfig {
    pub instance_dirs: Vec<PathBuf>,
    pub top_n: usize,
}

struct RawProcess {
    pid: u32,
    name: String,
    exe: Option<PathBuf>,
    cpu_percent: f32,
    rss_bytes: u64,
    virtual_bytes: u64,
    threads: Option<u32>,
    probe: ProcessProbeData,
}

// ── /diag/media/stream and /diag/rtp samples (O47 step ③) ───────────────

/// `/diag/media/stream` sample derived from streamer `telemetry/stream/<id>`.
#[derive(Debug, Clone, Serialize)]
pub struct MediaSample {
    pub ts_wall: f64,
    pub stream: String,
    pub fps: f64,
    pub fps_1dp: f64,
    /// Video bitrate in bits/s derived from the delta of `bytes_sent`; 0 on
    /// the first observation (no baseline yet).
    pub bps: f64,
    pub bps_mbps: f64,
    pub stalled: bool,
    pub frames_dropped: Option<u64>,
    pub encoder_implementation: Option<String>,
    pub codec: String,
    pub frame_width: u32,
    pub frame_height: u32,
    /// Cumulative counters remain alongside the derived rates.
    pub bytes_sent: u64,
    pub bytes_sent_mib: f64,
    pub frames_encoded: u32,
}

/// `/diag/rtp` sample derived from RTC `get_stats` (sender side today:
/// outbound RTP stats + selected candidate-pair RTT). Fields the sender does
/// not expose (jitter/loss/NACK) stay `null` — never fake zero.
#[derive(Debug, Clone, Serialize)]
pub struct RtpSample {
    pub ts_wall: f64,
    pub stream: String,
    pub ssrc: Option<u32>,
    pub rtt_ms: Option<f64>,
    pub jitter: Option<f64>,
    pub packets_sent: Option<u64>,
    pub packets_lost: Option<u64>,
    pub nack_count: Option<u64>,
    pub frame_width: u32,
    pub frame_height: u32,
    pub fps: f64,
}

fn json_u64(v: &serde_json::Value, k: &str) -> Option<u64> {
    v.get(k).and_then(|x| x.as_u64())
}
fn json_u32(v: &serde_json::Value, k: &str) -> u32 {
    v.get(k).and_then(|x| x.as_u64()).unwrap_or(0) as u32
}
fn json_f64(v: &serde_json::Value, k: &str) -> Option<f64> {
    v.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite())
}

/// Build one `/diag/media/source` payload from `telemetry/video/<source>` JSON:
/// preserve CameraStatus fields and carry the source id + wall timestamp.
pub fn source_sample_payload(source: &str, raw_payload: &[u8], ts_wall: f64) -> serde_json::Value {
    let mut map = match serde_json::from_slice::<serde_json::Value>(raw_payload)
        .ok()
        .and_then(|value| value.as_object().cloned())
    {
        Some(map) => map,
        None => {
            let mut map = serde_json::Map::new();
            map.insert(
                "raw".to_string(),
                serde_json::json!(String::from_utf8_lossy(raw_payload).trim_end()),
            );
            map
        }
    };
    map.insert("source".to_string(), serde_json::json!(source));
    map.entry("ts_wall".to_string()).or_insert_with(|| serde_json::json!(ts_wall));
    serde_json::Value::Object(map)
}

/// Parse one `telemetry/stream/<id>` payload into both samples.
/// `prev_bytes` = previous `(bytes_sent, ts_wall)` for the bitrate delta;
/// returns the updated baseline to store for the next message.
pub fn samples_from_streamer_json(
    stream: &str,
    payload: &[u8],
    ts_wall: f64,
    prev_bytes: Option<(u64, f64)>,
) -> Option<(MediaSample, RtpSample)> {
    let v: serde_json::Value = serde_json::from_slice(payload).ok()?;
    let bytes_sent = json_u64(&v, "bytes_sent").unwrap_or(0);
    let frames_encoded = json_u32(&v, "frames_encoded");
    let frame_width = json_u32(&v, "frame_width");
    let frame_height = json_u32(&v, "frame_height");
    let fps = json_f64(&v, "fps").or_else(|| json_f64(&v, "frames_per_second")).unwrap_or(0.0);
    let codec = v.get("codec").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let encoder_implementation =
        v.get("encoder_implementation").and_then(|x| x.as_str()).map(str::to_string);
    let bps = match prev_bytes {
        Some((prev_b, prev_t)) if ts_wall > prev_t && bytes_sent >= prev_b => {
            (bytes_sent - prev_b) as f64 * 8.0 / (ts_wall - prev_t)
        }
        _ => 0.0,
    };
    let media = MediaSample {
        ts_wall,
        stream: stream.to_string(),
        fps,
        fps_1dp: crate::units::round1(fps),
        bps,
        bps_mbps: crate::units::bps_to_mbps(bps),
        stalled: false,
        frames_dropped: None,
        encoder_implementation: encoder_implementation.clone(),
        codec: codec.clone(),
        frame_width,
        frame_height,
        bytes_sent,
        bytes_sent_mib: crate::units::bytes_to_mib(bytes_sent),
        frames_encoded,
    };
    let ssrc = json_u32(&v, "ssrc");
    let rtp = RtpSample {
        ts_wall,
        stream: stream.to_string(),
        ssrc: (ssrc != 0).then_some(ssrc),
        rtt_ms: json_f64(&v, "rtt_ms"),
        jitter: json_f64(&v, "jitter"),
        packets_sent: json_u64(&v, "packets_sent"),
        packets_lost: json_u64(&v, "packets_lost"),
        nack_count: json_u64(&v, "nack_count"),
        frame_width,
        frame_height,
        fps,
    };
    Some((media, rtp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_system_produces_finite_json() {
        let mut sys = System::new();
        let s = sample_system(&mut sys);
        let json = serde_json::to_string(&s).expect("system sample serializes");
        assert!(json.contains("cpu_percent"));
        assert!(s.ts_wall > 1_700_000_000.0);
        assert!(s.mem_total_bytes > 0);
        assert_eq!(s.cpu_percent_1dp, crate::units::round1(f64::from(s.cpu_percent)) as f32);
        assert_eq!(s.mem_used_gib, crate::units::bytes_to_gib(s.mem_used_bytes));
        assert_eq!(s.mem_total_gib, crate::units::bytes_to_gib(s.mem_total_bytes));
        assert_eq!(s.swap_used_gib, crate::units::bytes_to_gib(s.swap_used_bytes));
        for disk in &s.disks {
            assert_eq!(disk.used_gib, crate::units::bytes_to_gib(disk.used_bytes));
            assert_eq!(disk.total_gib, crate::units::bytes_to_gib(disk.total_bytes));
        }
        for net in &s.networks {
            assert_eq!(net.rx_mib, crate::units::bytes_to_mib(net.rx_bytes));
            assert_eq!(net.tx_mib, crate::units::bytes_to_mib(net.tx_bytes));
        }
    }

    #[test]
    fn sample_gpu_json_has_source() {
        let g = sample_gpu();
        let json = serde_json::to_string(&g).expect("gpu sample serializes");
        assert!(json.contains("source"));
        assert_eq!(g.freq_mhz, g.freq_hz.map(crate::units::hz_to_mhz));
        // On the Jetson dev box: source is "sysfs". On other machines it may
        // legitimately be "unsupported" — assert only the contract.
        assert!(!json.contains("panic"));
    }

    #[test]
    fn proc_io_parser_maps_storage_counters() {
        let text =
            "rchar: 1\nwchar: 2\nread_bytes: 1234\nwrite_bytes: 5678\ncancelled_write_bytes: 9\n";
        assert_eq!(parse_proc_io(text), Some((1234, 5678)));
        assert_eq!(parse_proc_io("rchar: 1\n"), None);
    }

    #[test]
    fn process_scope_uses_instance_root_boundary() {
        let roots = vec![PathBuf::from("/opt/inst")];
        assert!(is_our_process(Some(Path::new("/opt/inst/bin/host-capturer")), &roots));
        assert!(!is_our_process(Some(Path::new("/opt/inst2/bin/x")), &roots));
        assert!(!is_our_process(None, &roots), "missing exe is conservatively external");
    }

    #[test]
    fn process_sampler_splits_scope_degrades_io_and_ranks_by_cpu_mem() {
        let mut sampler = ProcessSampler::system();
        let t0 = Instant::now();
        let raw = vec![
            RawProcess {
                pid: 10,
                name: "host-capturer".into(),
                exe: Some(PathBuf::from("/opt/inst/bin/host-capturer")),
                cpu_percent: 5.0,
                rss_bytes: 100,
                virtual_bytes: 200,
                threads: Some(3),
                probe: ProcessProbeData {
                    io_read_bytes: Some(1000),
                    io_write_bytes: Some(500),
                    fd_count: Some(12),
                    io_status: IoProbeStatus::Ok,
                },
            },
            RawProcess {
                pid: 21,
                name: "other-a".into(),
                exe: Some(PathBuf::from("/usr/bin/other-a")),
                cpu_percent: 50.0,
                rss_bytes: 1000,
                virtual_bytes: 2000,
                threads: None,
                probe: ProcessProbeData {
                    io_status: IoProbeStatus::PermissionDenied,
                    ..Default::default()
                },
            },
            RawProcess {
                pid: 22,
                name: "other-b".into(),
                exe: Some(PathBuf::from("/usr/bin/other-b")),
                cpu_percent: 50.0,
                rss_bytes: 2000,
                virtual_bytes: 3000,
                threads: None,
                probe: ProcessProbeData {
                    io_read_bytes: Some(200),
                    io_write_bytes: Some(100),
                    fd_count: Some(4),
                    io_status: IoProbeStatus::Ok,
                },
            },
            RawProcess {
                pid: 23,
                name: "other-low".into(),
                exe: None,
                cpu_percent: 1.0,
                rss_bytes: 1,
                virtual_bytes: 1,
                threads: None,
                probe: ProcessProbeData {
                    io_status: IoProbeStatus::PermissionDenied,
                    ..Default::default()
                },
            },
        ];
        let cfg = ProcessSampleConfig { instance_dirs: vec![PathBuf::from("/opt/inst")], top_n: 2 };
        let snap = sampler.sample_raw(raw, &cfg, t0);
        assert_eq!(snap.total_processes, 4);
        assert_eq!(snap.our.len(), 1);
        assert_eq!(snap.our[0].pid, 10);
        assert_eq!(snap.our[0].io_status, "ok");
        assert_eq!(snap.our[0].io_read_bytes_total, Some(1000));
        assert_eq!(snap.external_top.len(), 2, "top_n truncation");
        assert_eq!(snap.external_top[0].pid, 22, "same CPU -> higher RSS first");
        assert_eq!(snap.external_top[1].pid, 21);
        // O16: permission-denied IO is null + status, never a fake zero.
        assert_eq!(snap.external_top[1].io_status, "unsupported(permission)");
        assert_eq!(snap.external_top[1].io_read_bytes_total, None);
        assert_eq!(snap.external_top[1].io_write_bytes_total, None);
        assert_eq!(snap.external_top[1].io_read_bytes_delta, None);
        assert!(snap.external_top.iter().all(|p| p.pid != 23), "top-N dropped low consumer");

        // Second tick 1s later: cumulative delta and per-second rate.
        let raw2 = vec![RawProcess {
            pid: 10,
            name: "host-capturer".into(),
            exe: Some(PathBuf::from("/opt/inst/bin/host-capturer")),
            cpu_percent: 6.0,
            rss_bytes: 100,
            virtual_bytes: 200,
            threads: Some(3),
            probe: ProcessProbeData {
                io_read_bytes: Some(1500),
                io_write_bytes: Some(700),
                fd_count: Some(12),
                io_status: IoProbeStatus::Ok,
            },
        }];
        let snap2 = sampler.sample_raw(raw2, &cfg, t0 + std::time::Duration::from_secs(1));
        let p = &snap2.our[0];
        assert_eq!(p.io_read_bytes_delta, Some(500));
        assert_eq!(p.io_write_bytes_delta, Some(200));
        let rate = p.io_read_bytes_per_sec.unwrap();
        assert!((rate - 500.0).abs() < 1.0, "rate = {rate}");
    }

    struct DeniedProbe;
    impl ProcessProbe for DeniedProbe {
        fn probe(&self, _pid: u32) -> ProcessProbeData {
            ProcessProbeData { io_status: IoProbeStatus::PermissionDenied, ..Default::default() }
        }
    }

    #[test]
    fn streamer_telemetry_maps_to_media_and_rtp_samples() {
        let payload = br#"{"bytes_sent":1000,"frames_encoded":30,"frame_width":1280,"frame_height":720,"codec":"h264","fps":30.0,"encoder_implementation":"OpenH264","ssrc":7,"packets_sent":90,"rtt_ms":12.5}"#;
        let (m0, r0) =
            samples_from_streamer_json("s0", payload, 10.0, None).expect("parse telemetry");
        assert_eq!(m0.stream, "s0");
        assert_eq!(m0.fps, 30.0);
        assert_eq!(m0.bps, 0.0, "first observation has no bitrate baseline yet");
        assert!(!m0.stalled);
        assert_eq!(m0.encoder_implementation.as_deref(), Some("OpenH264"));
        assert_eq!(m0.frames_dropped, None);
        assert_eq!(r0.ssrc, Some(7));
        assert_eq!(r0.rtt_ms, Some(12.5));
        assert_eq!(r0.packets_sent, Some(90));
        assert_eq!(r0.jitter, None, "sender-side unavailable field stays null");
        assert_eq!(r0.packets_lost, None);
        assert_eq!(r0.nack_count, None);
        let _ = r0;

        let payload2 = br#"{"bytes_sent":2000,"frames_encoded":60,"frame_width":1280,"frame_height":720,"codec":"h264","fps":30.0}"#;
        let (m1, _) = samples_from_streamer_json("s0", payload2, 12.0, Some((1000, 10.0)))
            .expect("parse telemetry");
        assert!((m1.bps - 4000.0).abs() < 1e-6, "1000 bytes in 2s = 4000 bits/s: {}", m1.bps);

        let payload3 = br#"{"bytes_sent":2001000,"frames_encoded":90,"frame_width":1280,"frame_height":720,"codec":"h264","fps":29.96}"#;
        let (m2, _) = samples_from_streamer_json("s0", payload3, 14.0, Some((1000, 12.0)))
            .expect("parse telemetry");
        assert_eq!(m2.bps_mbps, 8.0, "2 MB over 2s = 8 Mbps");
        assert_eq!(m2.bytes_sent_mib, crate::units::bytes_to_mib(2_001_000));
        assert_eq!(m2.fps_1dp, 30.0);
    }

    #[test]
    fn source_video_status_maps_to_media_source_payload() {
        let payload = br#"{"state":"running","reason":null,"message":"capture frames flowing"}"#;
        let out = source_sample_payload("cam0", payload, 12.5);
        assert_eq!(out["source"], "cam0");
        assert_eq!(out["ts_wall"], 12.5);
        assert_eq!(out["state"], "running");
        assert_eq!(out["reason"], serde_json::Value::Null);
        assert_eq!(out["message"], "capture frames flowing");
        let raw = source_sample_payload("cam1", b"not-json\n", 3.0);
        assert_eq!(raw["source"], "cam1");
        assert_eq!(raw["raw"], "not-json");
    }

    #[test]
    fn live_sample_with_denied_probe_marks_external_io_unsupported() {
        let mut sys = System::new();
        let mut sampler = ProcessSampler::new(Box::new(DeniedProbe));
        let cfg = ProcessSampleConfig { instance_dirs: Vec::new(), top_n: 3 };
        let snap = sampler.sample(&mut sys, &cfg);
        assert!(snap.total_processes > 0);
        for p in snap.our.iter().chain(snap.external_top.iter()) {
            assert_eq!(p.rss_mib, crate::units::bytes_to_mib(p.rss_bytes));
            assert_eq!(p.virtual_mib, crate::units::bytes_to_mib(p.virtual_bytes));
            assert_eq!(p.cpu_percent_1dp, crate::units::round1(f64::from(p.cpu_percent)) as f32);
        }
        assert!(snap.external_top.iter().all(|p| p.io_status == "unsupported(permission)"));
        assert!(snap.external_top.iter().all(|p| p.io_read_bytes_total.is_none()));
    }
}
