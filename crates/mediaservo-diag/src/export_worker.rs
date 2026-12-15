//! Bounded export worker (Phase S ruling 28/A): the diag main loop only does
//! a non-blocking `try_send`; a single worker thread serially executes
//! `export_bundle` / `sweep_bundles`, writes back result events and counters.
//! Recording/logging never wait on export; no partial bundle is ever sealed.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::export::{ExportOptions, export_bundle_with_options, sweep_bundles};

#[derive(Debug, Default)]
pub struct ExportWorkerStats {
    pub submitted: AtomicU64,
    pub completed: AtomicU64,
    pub failed: AtomicU64,
    pub dropped: AtomicU64,
    pub swept: AtomicU64,
    pub queue_depth: AtomicU64,
}

#[derive(Debug, Clone)]
pub enum ExportEvent {
    Exported { path: PathBuf, ts_ms: u64 },
    Failed { error: String, ts_ms: u64 },
    Swept { removed: usize, ts_ms: u64 },
}

enum Job {
    Export { out_dir: PathBuf, opts: ExportOptions },
    Sweep { out_dir: PathBuf, retention_secs: u64 },
}

/// Cloneable handle for the main loop; worker thread owns the receiver.
#[derive(Clone)]
pub struct ExportWorker {
    tx: SyncSender<Job>,
    stats: Arc<ExportWorkerStats>,
    events: Arc<Mutex<Receiver<ExportEvent>>>,
}

impl ExportWorker {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        let (tx, rx) = sync_channel::<Job>(cap);
        let stats = Arc::new(ExportWorkerStats::default());
        let (ev_tx, ev_rx) = channel::<ExportEvent>();
        let stats_thread = Arc::clone(&stats);
        std::thread::Builder::new()
            .name("diag-export-worker".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    stats_thread.queue_depth.fetch_sub(1, Ordering::Relaxed);
                    let now_ms = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0);
                    match job {
                        Job::Export { out_dir, opts } => {
                            match export_bundle_with_options(&out_dir, &opts) {
                                Ok(path) => {
                                    stats_thread.completed.fetch_add(1, Ordering::Relaxed);
                                    let _ =
                                        ev_tx.send(ExportEvent::Exported { path, ts_ms: now_ms });
                                }
                                Err(error) => {
                                    stats_thread.failed.fetch_add(1, Ordering::Relaxed);
                                    let _ =
                                        ev_tx.send(ExportEvent::Failed { error, ts_ms: now_ms });
                                }
                            }
                        }
                        Job::Sweep { out_dir, retention_secs } => {
                            let removed = sweep_bundles(&out_dir, retention_secs);
                            stats_thread.swept.fetch_add(removed as u64, Ordering::Relaxed);
                            let _ = ev_tx.send(ExportEvent::Swept { removed, ts_ms: now_ms });
                        }
                    }
                }
            })
            .expect("spawn export worker thread");
        Self { tx, stats, events: Arc::new(Mutex::new(ev_rx)) }
    }

    /// Non-blocking enqueue; full queue drops the job and counts it.
    pub fn try_export(&self, out_dir: impl Into<PathBuf>, opts: ExportOptions) -> bool {
        self.enqueue(Job::Export { out_dir: out_dir.into(), opts })
    }

    pub fn try_sweep(&self, out_dir: impl Into<PathBuf>, retention_secs: u64) -> bool {
        self.enqueue(Job::Sweep { out_dir: out_dir.into(), retention_secs })
    }

    fn enqueue(&self, job: Job) -> bool {
        self.stats.submitted.fetch_add(1, Ordering::Relaxed);
        match self.tx.try_send(job) {
            Ok(()) => {
                self.stats.queue_depth.fetch_add(1, Ordering::Relaxed);
                true
            }
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                self.stats.dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }

    pub fn stats(&self) -> Arc<ExportWorkerStats> {
        Arc::clone(&self.stats)
    }

    pub fn try_recv_event(&self) -> Option<ExportEvent> {
        self.events.lock().ok().and_then(|rx| rx.try_recv().ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn tmp() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn wait_event(w: &ExportWorker, timeout: Duration) -> ExportEvent {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if let Some(ev) = w.try_recv_event() {
                return ev;
            }
            assert!(std::time::Instant::now() < deadline, "worker event timeout");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn worker_exports_and_counts_failure_without_partial_seal() {
        let d = tmp();
        let root = d.path().join("out");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.mcap"), b"abc").unwrap();
        std::fs::write(crate::warden::lock_path(&root.join("a.mcap")), b"locked_at=1").unwrap();
        let w = ExportWorker::new(8);
        assert!(w.try_export(&root, ExportOptions::default()));
        match wait_event(&w, Duration::from_secs(5)) {
            ExportEvent::Exported { path, .. } => {
                assert!(crate::artifacts::is_sealed_bundle(&path))
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(w.stats().completed.load(Ordering::Relaxed), 1);
        // second export with no locked slices -> Failed, never a partial bundle
        let empty = d.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(w.try_export(&empty, ExportOptions::default()));
        match wait_event(&w, Duration::from_secs(5)) {
            ExportEvent::Failed { .. } => {}
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(w.stats().failed.load(Ordering::Relaxed), 1);
        assert!(!std::fs::read_dir(&empty).unwrap().flatten().any(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.starts_with(crate::artifacts::BUNDLE_PREFIX) || n.starts_with(".bundle-tmp-")
        }));
    }

    #[test]
    fn worker_sweep_job_is_serialized_and_counted() {
        let d = tmp();
        let root = d.path();
        let old = root.join(format!("{}1", crate::artifacts::BUNDLE_PREFIX));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join(crate::artifacts::BUNDLE_COMPLETE_MARKER), b"ok").unwrap();
        std::process::Command::new("touch")
            .arg("-d")
            .arg("@1730000000")
            .arg(&old)
            .status()
            .unwrap();
        let w = ExportWorker::new(4);
        assert!(w.try_sweep(root, 72 * 3600));
        match wait_event(&w, Duration::from_secs(5)) {
            ExportEvent::Swept { removed, .. } => assert_eq!(removed, 1),
            other => panic!("unexpected {other:?}"),
        }
        assert!(!old.exists());
    }
}
