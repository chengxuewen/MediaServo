//! Per-room memory ring (A5, owned by server-diag per Phase S ruling 10/23).
//!
//! Stores a bounded window of recent per-room snapshots (cheap 1Hz room
//! counters) in a fixed-schema deque, with LRU eviction above
//! `max_rooms_tracked`. On escalation the selected room's ring is flushed
//! into the mcap slice. Placeholder sizes are marked TODO(A7).

use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone)]
pub struct RoomRingSample {
    pub ts_ms: u64,
    pub payload: String,
}

#[derive(Debug)]
pub struct RoomRing {
    pub max_rooms: usize,
    pub window_secs: u64,
    tick: u64,
    rooms: HashMap<String, (u64, VecDeque<RoomRingSample>)>,
}

impl RoomRing {
    pub fn new(max_rooms: usize, window_secs: u64) -> Self {
        Self {
            max_rooms: max_rooms.max(1),
            window_secs: window_secs.max(1),
            tick: 0,
            rooms: HashMap::new(),
        }
    }

    pub fn push(&mut self, room_id: &str, ts_ms: u64, payload: String) {
        self.tick = self.tick.wrapping_add(1);
        let window_ms = self.window_secs.saturating_mul(1000);
        if !self.rooms.contains_key(room_id) && self.rooms.len() >= self.max_rooms {
            // Evict least-recently-touched room.
            if let Some(lru) =
                self.rooms.iter().min_by_key(|(_, (tick, _))| *tick).map(|(k, _)| k.clone())
            {
                self.rooms.remove(&lru);
            }
        }
        let entry =
            self.rooms.entry(room_id.to_string()).or_insert_with(|| (self.tick, VecDeque::new()));
        entry.0 = self.tick;
        while let Some(front) = entry.1.front() {
            if ts_ms.saturating_sub(front.ts_ms) >= window_ms {
                entry.1.pop_front();
            } else {
                break;
            }
        }
        entry.1.push_back(RoomRingSample { ts_ms, payload });
    }

    pub fn len(&self) -> usize {
        self.rooms.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rooms.is_empty()
    }

    pub fn room_len(&self, room_id: &str) -> usize {
        self.rooms.get(room_id).map(|(_, q)| q.len()).unwrap_or(0)
    }

    /// Flush one room's ring (on escalation); returns samples oldest-first.
    pub fn flush_room(&mut self, room_id: &str) -> Vec<RoomRingSample> {
        self.rooms.remove(room_id).map(|(_, q)| q.into_iter().collect()).unwrap_or_default()
    }

    pub fn flush_all(&mut self) -> Vec<(String, Vec<RoomRingSample>)> {
        self.rooms.drain().map(|(k, (_, q))| (k, q.into_iter().collect())).collect()
    }
}

/// Relative-anomaly tracker (A10; K/T from TriggerConfig, TODO(A7) values).
pub struct AnomalyTracker {
    pub ratio_k: f32,
    pub sustain_secs: u64,
    streaks: HashMap<String, u64>,
}

impl AnomalyTracker {
    pub fn new(ratio_k: f32, sustain_secs: u64) -> Self {
        Self { ratio_k, sustain_secs: sustain_secs.max(1), streaks: HashMap::new() }
    }

    /// Feed one 1Hz snapshot of (room, peer_count). Returns the room that
    /// crossed baseline*K for `sustain_secs` consecutive samples.
    pub fn observe(&mut self, counts: &[(String, usize)]) -> Option<(String, f32)> {
        if counts.is_empty() {
            self.streaks.clear();
            return None;
        }
        let mean = counts.iter().map(|(_, c)| *c as f64).sum::<f64>() / counts.len() as f64;
        let baseline = mean.max(1.0) as f32;
        let mut fired = None;
        let mut seen = std::collections::HashSet::new();
        for (room, c) in counts {
            seen.insert(room.clone());
            let ratio = *c as f32 / baseline;
            let streak = self.streaks.entry(room.clone()).or_insert(0);
            if ratio >= self.ratio_k && *c > 1 {
                *streak += 1;
                if *streak >= self.sustain_secs && fired.is_none() {
                    fired = Some((room.clone(), ratio));
                    *streak = 0;
                }
            } else {
                *streak = 0;
            }
        }
        self.streaks.retain(|k, _| seen.contains(k));
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_bounds_window_and_lru_and_flushes() {
        let mut r = RoomRing::new(2, 2);
        r.push("a", 1000, "a1".into());
        r.push("b", 1000, "b1".into());
        r.push("a", 2500, "a2".into());
        r.push("a", 4500, "a3".into());
        // 1000ms and 2500ms older than 2000ms window dropped -> only 4500 remains
        assert_eq!(r.room_len("a"), 1);
        // adding c evicts LRU (b)
        r.push("c", 4600, "c1".into());
        assert_eq!(r.len(), 2);
        assert_eq!(r.room_len("b"), 0);
        let a = r.flush_room("a");
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].payload, "a3");
    }

    #[test]
    fn anomaly_requires_ratio_and_sustain() {
        let mut t = AnomalyTracker::new(2.0, 2);
        let snap = vec![("a".to_string(), 10), ("b".to_string(), 1), ("c".to_string(), 1)];
        assert!(t.observe(&snap).is_none()); // first sample
        let fired = t.observe(&snap).expect("second sample fires");
        assert_eq!(fired.0, "a");
    }
}
