//! Event triggers and slice protection (diag-blackbox B3-1, rulings 13/14/15).
//!
//! Three trigger sources (host-side of A10=D):
//! - **resource threshold**: the self-sampled CPU crossing the threshold for
//!   `threshold_secs` consecutive samples (cheap counters — the sampler
//!   already runs in this process, zero new wiring);
//! - **external event**: the `/diag/event` bus topic (publishers arrive
//!   with S2; until then the subscription is silent — B2-1 precedent);
//! - **manual**: the `trigger` file in the diag dir (touch = fire,
//!   consumed on read — the file IS the interface, same family as the
//!   `<slice>.lock` sidecar).
//!
//! A trigger opens (or merges into) one **session** (ruling 14): the
//! debounce unit is the session, not the event. Window semantics
//! (ruling 13): lock every slice whose **close time** falls in
//! `[t - pre, t + post]` — the pre-window locks immediately (already
//! closed slices), the post-window locks deferred as each slice closes.
//! Every lock creation checks the lock budget (ruling 12): over budget →
//! refuse the new lock + count, never delete old, never block recording.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::warden::{WardenParams, lock_budget_exceeded, lock_path};

/// Serialized trigger records awaiting an mcap write (engine lives in the
/// main loop; the self-sample thread owns the open writer — the queue
/// bridges them, drained once per sampling tick).
pub type EventQueue = Arc<Mutex<VecDeque<String>>>;

fn new_event_queue() -> EventQueue {
    Arc::new(Mutex::new(VecDeque::new()))
}

/// Drain pending records (writer side; non-blocking).
pub fn take_pending(q: &EventQueue) -> Vec<String> {
    match q.lock() {
        Ok(mut q) => q.drain(..).collect(),
        Err(_) => Vec::new(), // poisoned: drop rather than deadlock the writer
    }
}

/// Wall-clock nanoseconds since epoch (the mcap `log_time` discipline).
pub fn wall_ns() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or_default()
}

/// Where the manual trigger file lives: `<out_dir>/trigger`.
pub(crate) fn trigger_file(out_dir: &Path) -> PathBuf {
    out_dir.join("trigger")
}

/// Outcome of a deferred post-window lock call.
#[derive(Debug, PartialEq, Eq)]
pub enum SliceLockOutcome {
    /// No live session — nothing to do.
    NoSession,
    /// This call closed a finished session (wire: export the bundle).
    SessionEnded,
    /// The slice got locked.
    Locked,
    /// Budget refusal (counted, honest degradation).
    Refused,
}

/// A trigger source (the "request" part of the three-part record).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerSource {
    /// System resource crossed threshold (value = what crossed, e.g. "cpu=92%").
    Resource(String),
    /// External event off the bus (value = event name; S2 publishes later).
    BusEvent(String),
    /// Manual trigger file (value = the note line, may be empty).
    Manual(String),
}

/// A trigger record (three-part discipline, ruling 14: request / result /
/// package path — serialized onto the `/diag/event` mcap channel).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerRecord {
    pub source: TriggerSource,
    /// Wall time (ns since epoch) for the mcap timeline.
    pub ts_ns: u64,
    /// opened / merged / (future: exported).
    pub result: String,
    /// Locks granted by this trigger (pre-window immediate + deferred).
    pub locked_now: usize,
    /// Locks refused for budget by this trigger (honest degradation).
    pub locked_refused: usize,
    /// Package path — "pending" until B3-2's export fills it.
    pub package: String,
}

/// One live trigger session (ruling 14: the debounce unit — continuous
/// faults merge into one session, one lock set, one export package).
#[derive(Debug)]
pub struct TriggerSession {
    /// Sources merged into this session (first = opener).
    pub sources: Vec<TriggerSource>,
    /// Post-window close-time deadline (union on merge, ruling 14).
    pub post_deadline: Instant,
    /// Locks granted during this session.
    pub locked: usize,
    /// Locks refused for budget during this session.
    pub refused: usize,
}

/// Trigger configuration (struct tier — numbers are O2/B0b placeholders
/// until measured; the semantics are fixed by rulings 13/14/15).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TriggerConfig {
    /// Pre-window seconds (slices closed within this before the trigger).
    #[serde(default = "default_pre_window_secs")]
    pub pre_window_secs: u64,
    /// Post-window seconds (slices closing within this after the trigger).
    #[serde(default = "default_post_window_secs")]
    pub post_window_secs: u64,
    /// Resource path: CPU percent crossing this for `threshold_secs`
    /// consecutive samples fires (V4/A10: threshold held for T seconds).
    #[serde(default = "default_cpu_threshold_percent")]
    pub cpu_threshold_percent: f32,
    /// Consecutive seconds the threshold must hold (T of V4).
    #[serde(default = "default_threshold_secs")]
    pub threshold_secs: u64,
}

fn default_pre_window_secs() -> u64 {
    120
}
fn default_post_window_secs() -> u64 {
    120
}
fn default_cpu_threshold_percent() -> f32 {
    90.0
}
fn default_threshold_secs() -> u64 {
    10
}

impl Default for TriggerConfig {
    fn default() -> Self {
        Self {
            // shortcut: O2 placeholders — windows/numbers get B0b-measured
            // values; the close-time alignment semantics are fixed (ruling 13).
            pre_window_secs: 120,
            post_window_secs: 120,
            cpu_threshold_percent: 90.0,
            threshold_secs: 10,
        }
    }
}

/// The trigger engine (one per host-diag process; the wiring feeds it
/// samples, polls the manual file, and calls `on_slice_closed` on the
/// B2-2 close hook).
pub struct TriggerEngine {
    pub cfg: TriggerConfig,
    out_dir: PathBuf,
    lock_budget_bytes: u64,
    /// Live session (None between sessions).
    pub session: Option<TriggerSession>,
    /// CPU over-threshold streak (consecutive samples, resource path).
    cpu_streak: u64,
    /// Serialized records awaiting the mcap writer.
    pending: EventQueue,
}

impl TriggerEngine {
    pub fn new(cfg: TriggerConfig, out_dir: impl AsRef<Path>, lock_budget_bytes: u64) -> Self {
        Self {
            cfg,
            out_dir: out_dir.as_ref().to_path_buf(),
            lock_budget_bytes,
            session: None,
            cpu_streak: 0,
            pending: new_event_queue(),
        }
    }

    /// Queue handle for the mcap writer side (self-sample thread).
    pub fn pending(&self) -> EventQueue {
        self.pending.clone()
    }

    /// Feed one self-sampled CPU percent (the sampler's 1 Hz face).
    /// Returns a record when the streak crosses `threshold_secs`.
    pub fn feed_cpu(&mut self, cpu_percent: f32) -> Option<TriggerRecord> {
        if cpu_percent >= self.cfg.cpu_threshold_percent {
            self.cpu_streak += 1;
        } else {
            self.cpu_streak = 0;
        }
        if self.cpu_streak >= self.cfg.threshold_secs {
            self.cpu_streak = 0; // re-arm: next crossing is a new streak
            let value = format!("cpu={cpu_percent:.0}%");
            Some(self.fire(TriggerSource::Resource(value)))
        } else {
            None
        }
    }

    /// Poll the manual trigger file (ruling 15: consume-on-read).
    pub fn poll_manual(&mut self) -> Option<TriggerRecord> {
        let p = trigger_file(&self.out_dir);
        match std::fs::read_to_string(&p) {
            Ok(note) => {
                let _ = std::fs::remove_file(&p); // consumed
                Some(self.fire(TriggerSource::Manual(note.trim().to_string())))
            }
            Err(_) => None,
        }
    }

    /// An external event arrived (bus subscription; S2 publishes later).
    pub fn on_bus_event(&mut self, event: String) -> TriggerRecord {
        self.fire(TriggerSource::BusEvent(event))
    }

    /// Fire: open or merge (ruling 14), then lock the pre-window now.
    fn fire(&mut self, source: TriggerSource) -> TriggerRecord {
        let post = Duration::from_secs(self.cfg.post_window_secs);
        let mut session = match self.session.take() {
            Some(mut old) => {
                // Merge: post deadline takes the union; counts keep adding.
                old.post_deadline = old.post_deadline.max(Instant::now() + post);
                old.sources.push(source.clone());
                old
            }
            None => TriggerSession {
                sources: vec![source.clone()],
                post_deadline: Instant::now() + post,
                locked: 0,
                refused: 0,
            },
        };
        let merged = session.sources.len() > 1;
        let mut rec = TriggerRecord {
            source,
            ts_ns: wall_ns(),
            result: if merged { "merged".into() } else { "opened".into() },
            locked_now: 0,
            locked_refused: 0,
            package: "pending".into(),
        };

        // Pre-window: lock every closed slice whose close time (mtime as
        // the close-time proxy — the writer just closed it) is within the
        // pre window. Close-time alignment, ruling 13.
        let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        for (path, name) in closed_slices_in(&self.out_dir) {
            let mtime_secs = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let _ = name; // (kept only for messages below)
            if now_secs.saturating_sub(mtime_secs) > self.cfg.pre_window_secs {
                continue;
            }
            if lock_would_exceed_budget(self.current_locked_bytes(), self.lock_budget_bytes) {
                session.refused += 1;
                rec.locked_refused += 1;
            } else if create_lock(&path) {
                session.locked += 1;
                rec.locked_now += 1;
            }
        }
        self.session = Some(session);
        if let (Ok(json), Ok(mut q)) = (serde_json::to_string(&rec), self.pending.lock()) {
            q.push_back(json);
        }
        rec
    }

    /// Deferred post-window lock — call on EVERY slice close (ruling 13:
    /// the close hook from B2-2; the session owns the window). Returns
    /// `SessionEnded::Ended` when this call CLOSED a finished session
    /// (the wiring then exports the bundle — B3-2's entry point).
    pub fn on_slice_closed(&mut self, slice: &Path) -> SliceLockOutcome {
        let live = match &self.session {
            Some(s) => Instant::now() <= s.post_deadline,
            None => return SliceLockOutcome::NoSession,
        };
        if !live {
            // Post window elapsed: the session's evidence is on disk.
            self.session = None;
            return SliceLockOutcome::SessionEnded;
        }
        if lock_would_exceed_budget(self.current_locked_bytes(), self.lock_budget_bytes) {
            if let Some(s) = self.session.as_mut() {
                s.refused += 1;
            }
            eprintln!("host-diag: lock refused (budget) for {}", slice.display());
            return SliceLockOutcome::Refused;
        }
        if create_lock(slice) {
            if let Some(s) = self.session.as_mut() {
                s.locked += 1;
            }
            SliceLockOutcome::Locked
        } else {
            SliceLockOutcome::Refused
        }
    }

    /// st_size sum of currently locked slices (ruling 12 pricing).
    fn current_locked_bytes(&self) -> u64 {
        let mut total = 0u64;
        for (path, _) in closed_slices_in(&self.out_dir) {
            if lock_path(&path).exists() {
                total += std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            }
        }
        total
    }
}

/// Budget check at creation time (ruling 12): free-standing so a session
/// borrow never fights the fs scan.
fn lock_would_exceed_budget(total_locked_bytes: u64, lock_budget_bytes: u64) -> bool {
    let params = WardenParams {
        floor_bytes: 0,
        quota_bytes: u64::MAX,
        retention_secs: u64::MAX,
        lock_budget_bytes,
    };
    lock_budget_exceeded(total_locked_bytes, &params)
}

/// Closed mcap slices in the dir (`.mcap` name, no `.tmp` — the writer's
/// in-flight file is excluded; both slice families count as evidence).
fn closed_slices_in(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            if name.ends_with(".mcap") && !name.contains(".tmp") {
                out.push((path, name));
            }
        }
    }
    out
}

/// Create the `<slice>.lock` sidecar (idempotent; content carries the lock
/// time — B3-2's export reads it back as evidence provenance).
fn create_lock(slice: &Path) -> bool {
    let lp = lock_path(slice);
    if lp.exists() {
        return true; // already locked (merge case)
    }
    let content = format!("locked_at={}\n", wall_ns());
    std::fs::write(&lp, content).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(label: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("diag-trig-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A freshly created slice reads as "just closed" (mtime = now), which
    /// is exactly what the close-time alignment needs.
    fn seed_closed_slice(dir: &Path, name: &str, bytes: usize) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, vec![b'a'; bytes]).unwrap();
        p
    }

    #[test]
    fn manual_trigger_fires_consumes_and_locks_pre_window() {
        let dir = tmp_dir("manual");
        let a = seed_closed_slice(&dir, "20200101-120000-000001.mcap", 100);
        let b = seed_closed_slice(&dir, "20200101-120000-000002.mcap", 100);
        std::fs::write(trigger_file(&dir), "e2e note").unwrap();
        let mut eng = TriggerEngine::new(TriggerConfig::default(), &dir, u64::MAX);
        let rec = eng.poll_manual().expect("trigger file must fire");
        assert!(matches!(rec.source, TriggerSource::Manual(ref n) if n == "e2e note"));
        assert!(!trigger_file(&dir).exists(), "consumed on read (ruling 15)");
        assert_eq!(rec.locked_now, 2, "both fresh slices are in the pre window");
        assert!(lock_path(&a).exists() && lock_path(&b).exists());
        assert!(eng.session.is_some(), "post window live");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn old_slices_outside_pre_window_are_not_locked() {
        let dir = tmp_dir("old");
        // Two-minute-old mtime (default pre window is 120s, boundary excluded).
        let old = dir.join("20200101-120000-000001.mcap");
        std::fs::write(&old, vec![b'a'; 100]).unwrap();
        let two_min_ago = SystemTime::now() - Duration::from_secs(121);
        let f = std::fs::File::options().append(true).open(&old).unwrap();
        f.set_modified(two_min_ago).unwrap();
        std::fs::write(trigger_file(&dir), "").unwrap();
        let mut eng = TriggerEngine::new(TriggerConfig::default(), &dir, u64::MAX);
        let rec = eng.poll_manual().expect("fire");
        assert_eq!(rec.locked_now, 0, "121s-old slice is outside the 120s pre window");
        assert!(!lock_path(&old).exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn deferred_post_window_lock_and_session_close() {
        let dir = tmp_dir("post");
        std::fs::write(trigger_file(&dir), "").unwrap();
        let mut eng = TriggerEngine::new(
            TriggerConfig { post_window_secs: 1, ..Default::default() },
            &dir,
            u64::MAX,
        );
        let _ = eng.poll_manual().expect("fire");
        // A new slice closing while the session is live gets locked.
        let c = seed_closed_slice(&dir, "20200101-120000-000003.mcap", 100);
        assert_eq!(eng.on_slice_closed(&c), SliceLockOutcome::Locked);
        assert!(lock_path(&c).exists());
        // After the post deadline the session closes and stops locking.
        std::thread::sleep(Duration::from_millis(1100));
        let d = seed_closed_slice(&dir, "20200101-120000-000004.mcap", 100);
        assert_eq!(eng.on_slice_closed(&d), SliceLockOutcome::SessionEnded);
        assert!(!lock_path(&d).exists());
        assert!(eng.session.is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resource_streak_fires_after_threshold_secs() {
        let dir = tmp_dir("res");
        let mut eng = TriggerEngine::new(
            TriggerConfig { threshold_secs: 3, ..Default::default() },
            &dir,
            u64::MAX,
        );
        // streak >= threshold_secs fires ON the third consecutive
        // over-threshold sample (1 Hz sampling -> held for T seconds).
        assert!(eng.feed_cpu(95.0).is_none());
        assert!(eng.feed_cpu(95.0).is_none());
        let rec = eng.feed_cpu(95.0).expect("third consecutive over-threshold sample fires");
        assert!(matches!(rec.source, TriggerSource::Resource(ref v) if v.starts_with("cpu=")));
        // Re-armed after firing: a fresh streak needs threshold_secs again
        // (one sample alone must not fire).
        assert!(eng.feed_cpu(95.0).is_none(), "re-armed streak starts over");
        // Below-threshold resets the streak.
        assert!(eng.feed_cpu(10.0).is_none());
        assert!(eng.feed_cpu(95.0).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn budget_refusal_is_counted_not_silenced() {
        let dir = tmp_dir("budget");
        let _a = seed_closed_slice(&dir, "20200101-120000-000001.mcap", 100);
        let _b = seed_closed_slice(&dir, "20200101-120000-000002.mcap", 100);
        std::fs::write(trigger_file(&dir), "").unwrap();
        // Budget of 1 byte: the first 100-byte lock fits (checked BEFORE
        // creation, total=0 at check time), the second is refused.
        let mut eng = TriggerEngine::new(TriggerConfig::default(), &dir, 1);
        let rec = eng.poll_manual().expect("fire");
        assert_eq!(rec.locked_now, 1);
        assert_eq!(rec.locked_refused, 1, "over-budget locks are refused and counted");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bus_event_merges_and_extends_deadline() {
        let dir = tmp_dir("merge");
        let mut eng = TriggerEngine::new(
            TriggerConfig { post_window_secs: 1, ..Default::default() },
            &dir,
            u64::MAX,
        );
        let r1 = eng.on_bus_event("peer_lost".into());
        assert_eq!(r1.result, "opened");
        // Fire a second event just before the first deadline would lapse.
        std::thread::sleep(Duration::from_millis(600));
        let r2 = eng.on_bus_event("reconnect".into());
        assert_eq!(r2.result, "merged", "continuous faults merge into one session");
        // Union deadline: ~1s from the merge, so a slice at +1.2s (after the
        // original deadline but within the union) still locks.
        std::thread::sleep(Duration::from_millis(600));
        let c = seed_closed_slice(&dir, "20200101-120000-000001.mcap", 10);
        assert_eq!(
            eng.on_slice_closed(&c),
            SliceLockOutcome::Locked,
            "union deadline still covers this close"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn record_serializes_onto_event_channel() {
        let rec = TriggerRecord {
            source: TriggerSource::BusEvent("peer_lost".into()),
            ts_ns: 1,
            result: "opened".into(),
            locked_now: 2,
            locked_refused: 0,
            package: "pending".into(),
        };
        let json = serde_json::to_string(&rec).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["source"]["BusEvent"], "peer_lost");
        assert_eq!(v["result"], "opened");
    }
}
