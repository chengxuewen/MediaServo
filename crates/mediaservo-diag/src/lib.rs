//! mediaservo-diag — diagnostic black-box shared kernel (diag-blackbox plan).
//!
//! B1 scope (plan §1.6.2): channel definitions, samplers, capability probes
//! (GPU/disk). Output goes to stdout/files only — no mcap writing yet (that is
//! B2-1). `mediaservo-common` stays free of mcap/compression deps (ruling 8=A:
//! common is depended on by 5 crates + node/c bindings).

pub mod artifacts;
pub mod budget;
pub mod bus_sink;
pub mod capture;
pub mod capture_key;
pub mod channels;
pub mod config;
pub mod export;
pub mod export_worker;
#[cfg(feature = "foxglove-bridge")]
pub mod foxglove_bridge;
pub mod foxglove_log;
pub mod fs_warden;
pub mod gpu;
pub mod janitor;
pub mod metadata;
pub mod migrate;
pub mod paths;
pub mod recorder;
pub mod recovery;
pub mod room_ring;
pub mod sampler;
pub mod shutdown;
pub mod slice;
pub mod tee;
pub mod tee_install;
pub mod trigger;
pub mod units;
pub mod warden;
pub mod watch;

pub use channels::LogTier;

/// Current global CPU percent (one cheap probe; the caller keeps its own
/// `sysinfo::System` when polling — this is for the once-per-batch faces).
pub fn cpu_percent_now() -> f32 {
    let mut sys = sysinfo::System::new();
    sys.refresh_cpu_usage();
    // Second read: the usage rate needs two points (0 is the honest first
    // answer, not a fake number).
    std::thread::sleep(std::time::Duration::from_millis(200));
    sys.refresh_cpu_usage();
    sys.global_cpu_usage()
}

/// Free bytes on the volume holding `dir` (sysinfo::Disks mount lookup;
/// 0 when unresolvable — the caller decides honesty semantics).
pub fn free_bytes_of(dir: &std::path::Path) -> u64 {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut cur = Some(dir.to_path_buf());
    while let Some(p) = cur {
        if let Some(d) = disks.list().iter().find(|d| d.mount_point() == p) {
            return d.available_space();
        }
        cur = p.parent().map(|x| x.to_path_buf());
    }
    0
}

/// Total bytes on the volume holding `dir` (same mount lookup as
/// `free_bytes_of`; 0 when unresolvable — the caller decides honesty
/// semantics). Used to sanity-check that a disk floor is reachable.
pub fn total_bytes_of(dir: &std::path::Path) -> u64 {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut cur = Some(dir.to_path_buf());
    while let Some(p) = cur {
        if let Some(d) = disks.list().iter().find(|d| d.mount_point() == p) {
            return d.total_space();
        }
        cur = p.parent().map(|x| x.to_path_buf());
    }
    0
}
