//! Shared monotonic clock helper: Linux CLOCK_MONOTONIC microseconds, comparable across
//! processes on the same host (used by acceptance timing assertions).

/// Current CLOCK_MONOTONIC timestamp in microseconds.
pub fn monotonic_us() -> i64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: valid pointer to a stack timespec; CLOCK_MONOTONIC is always supported on Linux.
    let rc = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    if rc != 0 {
        return 0;
    }
    ts.tv_sec.saturating_mul(1_000_000).saturating_add(ts.tv_nsec / 1_000)
}
