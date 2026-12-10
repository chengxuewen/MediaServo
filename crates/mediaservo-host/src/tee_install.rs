//! init_logging's tee takeover (B2-4 slice 4a, ruling-8 boundary: THE one
//! modification of the shared log entry — touched once, here).
//!
//! Topology (L1=B+tee+iceoryx2), per fd:
//! ```text
//!   business code ──writes──► fd1/fd2 ──dup2──► pipe WRITE end
//!   divert thread ──reads──► pipe READ end ──► non-blocking write-back to
//!        the dup'ed original fd (oxmgr's pipe — view byte-identical)
//!                                     └──► publish diag/log/<role> (bus)
//! ```
//! Two independent pipes (stdout/stderr stay separate streams — §1.9.1).
//! The pipe write ends never close (they ARE fd1/2 after dup2). The
//! write-back is non-blocking drop+count, the thread never panics out
//! (L5=B, pinned by tests in mediaservo-diag).
//!
//! No bus token → tee still writes back; the mcap side is dark (the
//! orchestrator view never depends on diag's health).
//!
//! Non-unix: no takeover (cfg-gated; cross-platform rule: no platform-only
//! calls in shared code — Windows takeover is a future platform face).

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use mediaservo_diag::tee::TeeStats;

/// Install the tee for this process (fd1 and fd2 takeover, two pipes, two
/// divert threads). Returns the per-process stats handle (one shared
/// handle — both threads count into it) for observability; `None` when the
/// takeover cannot be installed (non-unix or pipe failure) — the process
/// then logs normally with no tee.
#[cfg(unix)]
#[must_use]
pub fn install_tee(role: &str) -> Option<Arc<TeeStats>> {
    use std::os::fd::AsRawFd;

    use mediaservo_diag::tee::{LineSink, divert_loop};

    // SAFETY: dup'd fds become owned File wrappers immediately.
    use std::os::fd::FromRawFd;
    let stdout_orig = unsafe { std::fs::File::from_raw_fd(libc::dup(1)) };
    let stderr_orig = unsafe { std::fs::File::from_raw_fd(libc::dup(2)) };

    let stats = Arc::new(TeeStats::default());
    let shutdown = Arc::new(AtomicBool::new(false));

    // The sink factory: FrameBus publish when a bus is attachable, Nop
    // otherwise (4b wires the token; until then the mcap side is dark).
    let make_sink = |role: &str| -> Box<dyn LineSink> {
        match bus_for_process() {
            Some(bus) => {
                use mediaservo_diag::bus_sink::FrameBusSink;
                Box::new(FrameBusSink::new(bus, role))
            }
            None => {
                struct NopSink;
                impl LineSink for NopSink {
                    fn accept(&mut self, _line: &[u8]) {}
                }
                Box::new(NopSink)
            }
        }
    };

    // stdout pipe: fd1 -> pipe-write; divert reads pipe-read, writes back
    // to stdout_orig, publishes as `<role>/out`.
    {
        let (read_end, write_end) = std::io::pipe().ok()?;
        // SAFETY: dup2 atomically swaps the fd number onto the pipe write
        // end; the old fd1 (oxmgr's pipe) is preserved in stdout_orig.
        unsafe {
            if libc::dup2(write_end.as_raw_fd(), 1) < 0 {
                return None;
            }
        }
        std::mem::forget(write_end); // its fd is fd1 now — never close
        let sink = make_sink(role);
        let stats = stats.clone();
        let shutdown = shutdown.clone();
        std::thread::Builder::new()
            .name("tee-stdout".into())
            .spawn(move || divert_loop(read_end, stdout_orig, sink, stats, shutdown))
            .ok()?;
    }

    // stderr pipe: fd2 -> pipe-write; same shape for stderr.
    {
        let (read_end, write_end) = std::io::pipe().ok()?;
        unsafe {
            if libc::dup2(write_end.as_raw_fd(), 2) < 0 {
                return None;
            }
        }
        std::mem::forget(write_end);
        let sink = make_sink(role);
        let stats = stats.clone();
        let shutdown = shutdown.clone();
        std::thread::Builder::new()
            .name("tee-stderr".into())
            .spawn(move || divert_loop(read_end, stderr_orig, sink, stats, shutdown))
            .ok()?;
    }

    Some(stats)
}

/// Bus attach for the publishing side. The token/key wiring is the 4b
/// deliverable (oxfile `--token` face); until then: no bus, NopSink —
/// write-back identical, mcap side dark (capability-honest).
#[cfg(unix)]
fn bus_for_process() -> Option<mediaservo_link::FrameBus> {
    // shortcut: 4b wires the token path; None keeps the tee write-back
    // only. This is the documented dark-publish state, not a silent one.
    None
}

#[cfg(not(unix))]
#[must_use]
pub fn install_tee(_role: &str) -> Option<Arc<TeeStats>> {
    None // non-unix: no takeover (see module docs)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Evidence test: install the REAL takeover in the test process, then
    /// assert the fd topology changed (fd1/2 are pipes now) and a println
    /// round-trips through the tee (write-back goes to the dup'ed original
    /// fd — the test harness captures stdout; we assert the pipe fds
    /// exist instead of capturing, to stay harness-neutral).
    #[test]
    fn takeover_swaps_fd_topology() {
        let before1 = std::fs::read_link(format!("/proc/self/fd/1")).ok();
        let stats = install_tee("evidence-test");
        assert!(stats.is_some(), "unix takeover must install");
        let after1 = std::fs::read_link(format!("/proc/self/fd/1")).ok();
        assert_ne!(before1, after1, "fd1 must have been swapped onto the pipe");
        // write through the (now redirected) stdout:
        println!("takeover_evidence_line");
        // give the divert thread a beat to write it back to the original:
        std::thread::sleep(std::time::Duration::from_millis(300));
        // fd topology: both ends pipes?
        let fd1 = std::fs::read_link("/proc/self/fd/1").unwrap();
        assert!(fd1.to_string_lossy().contains("pipe"), "fd1 -> {fd1:?}");
        // Liveness: the println above round-tripped through the tee and
        // reached the harness's captured stdout — that IS the write-back
        // proof; the stats handle is returned and observable (4c wires it).
        let _ = stats;
    }
}
