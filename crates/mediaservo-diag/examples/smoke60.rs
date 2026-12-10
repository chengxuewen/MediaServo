//! 60-second sampler smoke (B1 acceptance gate I, diag-blackbox §1.6.2):
//! start, sample, print to stdout — GPU absence must surface as
//! `unsupported`, never a panic. Run directly: `cargo run -p mediaservo-diag
//! --example smoke60`.

use std::time::{Duration, Instant};

use mediaservo_diag::sampler::{sample_gpu, sample_system};
use sysinfo::System;

fn main() {
    let mut sys = System::new();
    // Prime CPU usage: first refresh returns 0s; one warm-up cycle makes the
    // second sample meaningful (sysinfo needs two points for a rate).
    sys.refresh_cpu_usage();
    std::thread::sleep(Duration::from_millis(200));
    sys.refresh_cpu_usage();

    let start = Instant::now();
    let mut n = 0u64;
    while start.elapsed() < Duration::from_secs(60) {
        let s = sample_system(&mut sys);
        let g = sample_gpu();
        n += 1;
        println!(
            "[{:.1}] cpu={:.1}% mem={}/{}MB gpu={} net_ifs={} disks={}",
            start.elapsed().as_secs_f64(),
            s.cpu_percent,
            s.mem_used_bytes / 1024 / 1024,
            s.mem_total_bytes / 1024 / 1024,
            g.source,
            s.networks.len(),
            s.disks.len(),
        );
        std::thread::sleep(Duration::from_secs(1));
    }
    println!("SMOKE60 OK: {} samples in 60s (avg {:.2}/s)", n, n as f64 / 60.0);
}
