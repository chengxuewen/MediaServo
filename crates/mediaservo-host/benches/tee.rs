//! MediaServo Host tee benchmarks — stdlib-only, CI-friendly (Z1 ruling form).
//!
//! Run with: `cargo bench -p mediaservo-host`
//!
//! These benchmarks measure the B0b gate numbers (diag-blackbox plan §1.6.1):
//! - per-line cost of the tee shim core: read a log line from a pipe, write
//!   it back (non-blocking, bounded), serialize one mcap-style JSON payload
//! - the pipe write-back path the tee thread uses in business processes
//!
//! NOTE (B1): this is the *shim cost baseline* — the real tee (fd takeover +
//! iceoryx2 publish) lands in B2-1; numbers from this file are the floor the
//! B2-1 implementation must not regress beyond.
//!
//! ponytail: stdlib-only timing loop (no criterion) — same form as
//! mediaservo-server/benches/bench.rs; add criterion if numbers become noisy.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Minimal benchmark loop (same as server bench): run `closure` enough times
/// to total `target`, print iterations/s. Returns it/s for regression math.
fn run_bench(name: &str, target: Duration, mut closure: impl FnMut()) -> f64 {
    let start = Instant::now();
    let mut count = 0u64;
    while start.elapsed() < target {
        closure();
        count += 1;
    }
    let elapsed = start.elapsed().as_secs_f64();
    let per_sec = count as f64 / elapsed;
    println!("{:<45} {:>12.0} it/s  ({} iterations in {:.3}s)", name, per_sec, count, elapsed);
    per_sec
}

/// One typical tracing JSON log line (~170 B; §1.9.2 says tracing lines are
/// "hundreds of bytes"; 4 KB is the single-line cap, not the typical case).
fn typical_log_line() -> String {
    // clippy useless_format: literal has no placeholders — .to_string() form.
    "{\"timestamp\":\"2026-12-10T11:30:52.123Z\",\"level\":\"INFO\",\"target\":\"mediaservo_host::pipeline\",\"message\":\"pipeline frame stats\",\"span\":{\"camera\":\"cam0\"},\"fps\":30,\"dropped\":0}".to_string()
}

fn main() {
    println!("=== MediaServo Host tee Benchmarks (B0b baseline) ===\n");

    let line = typical_log_line();
    // 171 B on the nose — §1.9.2's "hundreds of bytes" typical case.
    assert!(line.len() > 150 && line.len() < 1024, "sample line must be typical-size");

    // 1. Baseline: one serde_json::to_string of a sample record (the mcap
    //    payload encode cost per line, JSON ruling 5=A).
    #[derive(serde::Serialize)]
    struct LogRecord<'a> {
        kind: &'a str,
        line: &'a str,
    }
    let record = LogRecord { kind: "json", line: line.as_str() };
    run_bench("tee payload encode (serde_json to_string)", Duration::from_millis(200), || {
        let _ = serde_json::to_string(&record).unwrap();
    });

    // 2. Baseline: pipe write per line (the fd 1/2 write-back path cost,
    //    measured through a real OS pipe, no iceoryx2 yet). cat's stdout goes
    //    to null — this bench measures the write side only; the read side and
    //    the bounded-buffer drop path are the B2-1 tee implementation's job
    //    (L5 ruling: non-blocking write + bounded buffer).
    {
        let mut child = Command::new("/bin/cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("bench needs /bin/cat for the pipe round-trip");
        let mut child_stdin = child.stdin.take().expect("child stdin");
        run_bench("tee line write-back (pipe write)", Duration::from_millis(200), || {
            child_stdin.write_all(line.as_bytes()).expect("pipe write");
            child_stdin.flush().expect("pipe flush");
        });
        drop(child_stdin);
        let _ = child.wait();
    }

    // 3. Baseline: log-line JSON parse (L3: JSON lines get parsed into
    //    structured fields; cost must be visible before B2-1 commits to it).
    run_bench("tee line parse (serde_json from_str)", Duration::from_millis(200), || {
        let _ = serde_json::from_str::<serde_json::Value>(&line).unwrap();
    });

    println!("\n=== Benchmarks complete ===");
}
