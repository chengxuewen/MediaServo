//! Graceful-shutdown signal support shared by host-diag and server-diag.
//!
//! The signal handler only flips an atomic flag; recording loops poll it at
//! bounded intervals and finish/close their current slices before exiting.
//! PIT-189: tests must exercise signals in a child process, never in libtest.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::Duration;

/// Bounded drain window after shutdown is requested (lets already-arrived
/// FrameBus frames reach the current log slice before closing it).
pub const SHUTDOWN_DRAIN_GRACE: Duration = Duration::from_millis(250);

/// Stop timeout rendered into every oxfile app; also the bounded wait budget
/// for `host stop`/`server stop` (elapsed >= this window = forced kill).
pub const SHUTDOWN_STOP_TIMEOUT_SECS: u64 = 5;

pub fn stop_timeout() -> Duration {
    Duration::from_secs(SHUTDOWN_STOP_TIMEOUT_SECS)
}

pub fn stop_timeout_exceeded(elapsed: Duration) -> bool {
    elapsed >= stop_timeout()
}

static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);
static SIGNAL_NUMBER: AtomicI32 = AtomicI32::new(0);

#[cfg(unix)]
extern "C" fn handle_signal(sig: libc::c_int) {
    SIGNAL_NUMBER.store(sig, Ordering::SeqCst);
    SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst);
}

/// Install SIGTERM/SIGINT handlers that request graceful shutdown.
/// Returns the error string on failure; callers must not ignore it.
pub fn install_signal_handlers() -> Result<(), String> {
    SHUTDOWN_REQUESTED.store(false, Ordering::SeqCst);
    SIGNAL_NUMBER.store(0, Ordering::SeqCst);
    #[cfg(unix)]
    {
        for sig in [libc::SIGTERM, libc::SIGINT] {
            // SAFETY: handle_signal only writes lock-free atomics (async-signal-safe).
            let prev =
                unsafe { libc::signal(sig, handle_signal as *const () as libc::sighandler_t) };
            if prev == libc::SIG_ERR {
                return Err(format!(
                    "signal({sig}) install failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
        }
    }
    Ok(())
}

/// True once SIGTERM/SIGINT was delivered (or a test requested shutdown).
pub fn is_shutdown_requested() -> bool {
    SHUTDOWN_REQUESTED.load(Ordering::SeqCst)
}

/// Signal number that requested shutdown, if any (logging/diagnostics).
pub fn shutdown_signal() -> Option<i32> {
    let n = SIGNAL_NUMBER.load(Ordering::SeqCst);
    (n != 0).then_some(n)
}

/// Request shutdown programmatically (used by in-process checks; signal tests
/// must still use a child process per PIT-189).
pub fn request_shutdown() {
    SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_timeout_boundary_is_explicit() {
        assert!(!stop_timeout_exceeded(Duration::from_millis(4999)));
        assert!(stop_timeout_exceeded(Duration::from_secs(5)));
        assert!(stop_timeout_exceeded(Duration::from_millis(5100)));
        assert_eq!(stop_timeout(), Duration::from_secs(5));
    }
}
