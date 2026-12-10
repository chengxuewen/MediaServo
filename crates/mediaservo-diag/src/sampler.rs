//! Resource samplers (diag-blackbox §1.3 data-source matrix, R1/R2/R5).
//!
//! All sampling goes through the `sysinfo` abstraction (plan §1.4: no direct
//! `/proc`/`/sys` reads for system metrics — the GPU probe is the documented
//! exception, platform-specific by nature). Samples serialize as JSON; the
//! first consumer prints to stdout (B1: verify semantics and cost, no mcap).

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sysinfo::{Components, Disks, Networks, System};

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
    /// Load average (1 min) where available.
    pub load1: Option<f64>,
    /// Used memory bytes.
    pub mem_used_bytes: u64,
    /// Total memory bytes.
    pub mem_total_bytes: u64,
    /// Swap used bytes (0 when swap absent).
    pub swap_used_bytes: u64,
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
    pub total_bytes: u64,
}

/// Network interface counters.
#[derive(Debug, Clone, Serialize)]
pub struct NetIf {
    pub name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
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
        .map(|d| DiskCap {
            mount: d.mount_point().to_string_lossy().into_owned(),
            used_bytes: d.total_space().saturating_sub(d.available_space()),
            total_bytes: d.total_space(),
        })
        .collect();
    let nets: Vec<NetIf> = networks
        .iter()
        .map(|(name, n)| NetIf {
            name: name.to_string(),
            rx_bytes: n.total_received(),
            tx_bytes: n.total_transmitted(),
        })
        .collect();

    SystemSample {
        ts_wall: now_wall(),
        cpu_percent: sys.global_cpu_usage(),
        load1: Some(load1).filter(|l| l.is_finite()),
        mem_used_bytes: sys.used_memory(),
        mem_total_bytes: sys.total_memory(),
        swap_used_bytes: sys.used_swap(),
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
    let out =
        GpuSampleOut { ts_wall: now_wall(), source: "sysfs", load_percent: None, freq_hz: None };
    match probe_gpu() {
        GpuProbe::Available(s) => {
            GpuSampleOut { load_percent: s.load_percent, freq_hz: s.freq_hz, ..out }
        }
        GpuProbe::PermissionDenied => GpuSampleOut { source: "unsupported(root-gated)", ..out },
        GpuProbe::Unavailable => GpuSampleOut { source: "unsupported", ..out },
    }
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
    }

    #[test]
    fn sample_gpu_json_has_source() {
        let g = sample_gpu();
        let json = serde_json::to_string(&g).expect("gpu sample serializes");
        assert!(json.contains("source"));
        // On the Jetson dev box: source is "sysfs". On other machines it may
        // legitimately be "unsupported" — assert only the contract.
        assert!(!json.contains("panic"));
    }
}
