//! In-process stall watchdog (2026-12-01).
//!
//! A tokio runtime that stops scheduling cannot recover by itself: every worker thread is
//! parked on a `parking_lot` shard lock (DashMap guard held across `.await`), so no task runs,
//! no connection is accepted, and the process is still "alive". Neither the image HEALTHCHECK
//! (which only tags the container unhealthy) nor `restart: unless-stopped` (which reacts to
//! process exit) covers that state -- the container sat dead for 4.7-27 minutes until a human
//! restarted it.
//!
//! The watchdog is a **std thread** (not a tokio task -- it must keep running when the runtime
//! is dead) watching a heartbeat that only a tokio task advances.
//!
//! Acceptance discipline (plan P1): the threshold and the action are injectable, so the test
//! drives a 2-worker runtime into a real stall with 200ms instead of stopping threads with a
//! signal (`kill -STOP` would freeze this thread too, which is why that drill was rejected).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Production threshold. Long enough that a slow worker RPC never trips it, short enough that a
/// real stall is bounded well below the observed 4.7-minute outage.
pub const STALL_THRESHOLD: Duration = Duration::from_secs(20);

/// The heartbeat tick: bounded by the threshold so short test thresholds still work.
fn tick(threshold: Duration) -> Duration {
    (threshold / 4).clamp(Duration::from_millis(20), Duration::from_secs(1))
}

/// Handle for a running watchdog. Dropping it stops the thread (used by tests).
pub struct StallWatchdog {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl StallWatchdog {
    /// Start watching the current tokio runtime. Must be called from inside it (the heartbeat
    /// task is spawned here). `on_stall` runs on the watchdog thread, once.
    pub fn start(threshold: Duration, on_stall: impl FnOnce() + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let heartbeat = Arc::new(AtomicU64::new(0));
        let tick = tick(threshold);

        // Advances only while the runtime can schedule tasks -- that is the whole signal.
        tokio::spawn({
            let heartbeat = Arc::clone(&heartbeat);
            async move {
                loop {
                    heartbeat.fetch_add(1, Ordering::Relaxed);
                    tokio::time::sleep(tick).await;
                }
            }
        });

        let handle = std::thread::Builder::new()
            .name("stall-watchdog".into())
            .spawn({
                let stop = Arc::clone(&stop);
                let heartbeat = Arc::clone(&heartbeat);
                move || {
                    let mut last_seen = heartbeat.load(Ordering::Relaxed);
                    let mut last_change = Instant::now();
                    while !stop.load(Ordering::Relaxed) {
                        std::thread::sleep(tick);
                        let seen = heartbeat.load(Ordering::Relaxed);
                        if seen != last_seen {
                            last_seen = seen;
                            last_change = Instant::now();
                            continue;
                        }
                        let stalled = last_change.elapsed();
                        if stalled >= threshold {
                            // stderr first: tracing needs the runtime to flush.
                            eprintln!(
                                "WATCHDOG: runtime stalled for {}s -- no task scheduled in that window",
                                stalled.as_secs()
                            );
                            on_stall();
                            return;
                        }
                    }
                }
            })
            .expect("failed to spawn the stall watchdog thread");

        Self { stop, handle: Some(handle) }
    }
}

impl Drop for StallWatchdog {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// P1 acceptance: two worker threads occupied by blocking work -> the heartbeat stops ->
    /// the callback fires. This is the injected stall; no signals, no containers.
    #[test]
    fn fires_when_the_runtime_stalls() {
        let (tx, rx) = mpsc::channel();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("runtime");
        rt.block_on(async {
            let _watchdog =
                StallWatchdog::start(Duration::from_millis(200), move || {
                    let _ = tx.send(());
                });
            let mut blockers = Vec::new();
            for _ in 0..2 {
                blockers.push(tokio::spawn(async {
                    std::thread::sleep(Duration::from_millis(1200));
                }));
            }
            for b in blockers {
                b.await.expect("blocker");
            }
        });
        assert!(
            rx.recv_timeout(Duration::from_secs(2)).is_ok(),
            "the watchdog must fire when no task is scheduled"
        );
    }

    /// No false positive on a healthy runtime (a watchdog that always fires is worse than none).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stays_quiet_when_the_runtime_is_healthy() {
        let (tx, rx) = mpsc::channel();
        let _watchdog = StallWatchdog::start(Duration::from_secs(1), move || {
            let _ = tx.send(());
        });
        // Sleep past the threshold: the ticker must keep the watchdog quiet on a healthy runtime.
        tokio::time::sleep(Duration::from_millis(2200)).await;
        assert!(rx.try_recv().is_err(), "healthy runtime must not trip the watchdog");
    }
}