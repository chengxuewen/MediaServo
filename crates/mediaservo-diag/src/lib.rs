//! mediaservo-diag — diagnostic black-box shared kernel (diag-blackbox plan).
//!
//! B1 scope (plan §1.6.2): channel definitions, samplers, capability probes
//! (GPU/disk). Output goes to stdout/files only — no mcap writing yet (that is
//! B2-1). `mediaservo-common` stays free of mcap/compression deps (ruling 8=A:
//! common is depended on by 5 crates + node/c bindings).

pub mod bus_sink;
pub mod channels;
pub mod config;
pub mod export;
pub mod gpu;
pub mod janitor;
pub mod logchannel;
pub mod recorder;
pub mod sampler;
pub mod slice;
pub mod tee;
pub mod trigger;
pub mod warden;
pub mod watch;

pub use channels::LogTier;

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
