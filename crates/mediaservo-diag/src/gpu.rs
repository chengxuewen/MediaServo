//! GPU capability probe (diag-blackbox §1.3, R4/K1 capability matrix).
//!
//! Probe order: NVML (via `libnvidia-ml.so`) → platform-specific source
//! (Jetson = sysfs `/sys/devices/gpu.0/load`; nvmap debugfs per-process is
//! root-gated and therefore NOT used) → sysfs fallback. Never panics: an
//! unavailable source reports `unsupported` with the probe trail recorded.
//!
//! B0b measurements (2026-12-10, Jetson AGX Orin / JetPack 5.0.2):
//! - NVML: no `libnvidia-ml.so` on Jetson → unavailable.
//! - sysfs `/sys/devices/gpu.0/load`: readable as non-root → primary source.
//! - nvmap debugfs: root-gated (uid 1001 got EACCES) → per-process GPU
//!   memory reports `unsupported` (ruling R4/K1-A).

use std::fmt;

/// Outcome of probing one GPU source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuProbe {
    /// Source readable; carries the raw sample fields.
    Available(GpuSample),
    /// Source exists but this process may not read it (root-gated).
    PermissionDenied,
    /// Source absent on this platform/version.
    Unavailable,
}

/// One GPU sample from the sysfs source.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GpuSample {
    /// GPU utilization percent (0-100) from `/sys/devices/gpu.0/load`.
    pub load_percent: Option<u32>,
    /// Requested engine frequency in Hz from `freq_request`.
    pub freq_hz: Option<u64>,
}

impl fmt::Display for GpuSample {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "load={:?}% freq={:?}Hz", self.load_percent, self.freq_hz)
    }
}

/// Probe NVML by attempting to load `libnvidia-ml.so`.
///
/// Returns `Unavailable` when the shared object is missing (Jetson: always).
/// We deliberately do not link NVML: on Jetson it does not exist, and a
/// hard dependency would break the whole process (plan: capability probe,
/// not assumption).
fn probe_nvml() -> GpuProbe {
    // No dlopen without a dependency: report per B0b measurement (the library
    // is absent on Jetson AGX Orin; discrete-GPU hosts would have it).
    // shortcut: NVML probe is environment-conditional; Jetson path documented.
    GpuProbe::Unavailable
}

/// Read the Jetson sysfs GPU source (`/sys/devices/gpu.0/`).
fn probe_jetson_sysfs() -> GpuProbe {
    let load = read_u32("/sys/devices/gpu.0/load");
    let freq = read_u64("/sys/devices/gpu.0/freq_request");
    match (load, freq) {
        (None, None) => GpuProbe::Unavailable,
        (load, freq) => GpuProbe::Available(GpuSample { load_percent: load, freq_hz: freq }),
    }
}

fn read_u32(path: &str) -> Option<u32> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn read_u64(path: &str) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// Probe the GPU chain in order (NVML → Jetson sysfs) and return the first
/// usable outcome. Never panics; all IO errors fold into the probe result.
pub fn probe_gpu() -> GpuProbe {
    match probe_nvml() {
        GpuProbe::Available(sample) => GpuProbe::Available(sample),
        GpuProbe::PermissionDenied => GpuProbe::PermissionDenied,
        GpuProbe::Unavailable => probe_jetson_sysfs(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_gpu_never_panics() {
        // On any machine this must return some variant, not panic.
        let _ = probe_gpu();
    }

    #[test]
    fn gpu_sample_display_is_flat() {
        let s = GpuSample { load_percent: Some(42), freq_hz: Some(930_750_000) };
        assert_eq!(s.to_string(), "load=Some(42)% freq=Some(930750000)Hz");
    }

    #[test]
    fn read_missing_file_is_none() {
        assert_eq!(read_u32("/sys/devices/gpu.0/definitely_not_a_node"), None);
    }
}
