//! S1 capture frame + packed-I420 pool, wired into the V4L2 conversion path (CC38).
//! S3: the `Owned` compatibility exit is removed; data() always borrows the pooled slot.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Default idle slots per (width, height) bucket (camera-chain §3.2b B1 depth ≈ 6).
pub const DEFAULT_POOL_DEPTH: usize = 6;

/// Frame metadata carried by the S1 capture frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameMeta {
    pub width: u32,
    pub height: u32,
    pub ts_mono_ns: u64,
}

impl FrameMeta {
    pub fn new(width: u32, height: u32, ts_mono_ns: u64) -> Self {
        Self { width, height, ts_mono_ns }
    }

    pub fn i420_len(&self) -> usize {
        self.width as usize * self.height as usize * 3 / 2
    }
}

type FreePool = HashMap<(u32, u32), Vec<Vec<u8>>>;

struct PoolInner {
    free: Mutex<FreePool>,
    depth: usize,
    /// Slot allocations (CC38 allocation counter: steady-state conversion must not grow this).
    allocs: AtomicU64,
}

/// Cheaply cloneable handle to the packed-I420 pool.
#[derive(Clone)]
pub struct FramePool {
    inner: Arc<PoolInner>,
}

impl Default for FramePool {
    fn default() -> Self {
        Self::new()
    }
}

impl FramePool {
    pub fn new() -> Self {
        Self::with_depth(DEFAULT_POOL_DEPTH)
    }

    pub fn with_depth(depth: usize) -> Self {
        Self {
            inner: Arc::new(PoolInner {
                free: Mutex::new(HashMap::new()),
                depth,
                allocs: AtomicU64::new(0),
            }),
        }
    }

    /// Acquire a pooled frame; reuse an idle slot for this (width, height) or allocate one.
    pub fn acquire(&self, meta: FrameMeta) -> Frame {
        let key = (meta.width, meta.height);
        let mut guard = self.inner.free.lock().unwrap_or_else(|e| e.into_inner());
        let buf = match guard.get_mut(&key).and_then(Vec::pop) {
            Some(buf) => buf,
            None => {
                self.inner.allocs.fetch_add(1, Ordering::Relaxed);
                vec![0u8; meta.i420_len()]
            }
        };
        Frame { pool: Some(self.inner.clone()), buf, meta }
    }

    /// Total idle buffers across all size buckets.
    pub fn idle_count(&self) -> usize {
        let guard = self.inner.free.lock().unwrap_or_else(|e| e.into_inner());
        guard.values().map(Vec::len).sum()
    }

    /// Cumulative slot allocations (one per pool-empty acquire); steady-state frames reuse slots.
    pub fn alloc_count(&self) -> u64 {
        self.inner.allocs.load(Ordering::Relaxed)
    }
}

/// Captured frame with `pool`/slot and metadata; Drop returns pooled slots.
pub struct Frame {
    pool: Option<Arc<PoolInner>>,
    buf: Vec<u8>,
    meta: FrameMeta,
}

impl Frame {
    pub fn meta(&self) -> &FrameMeta {
        &self.meta
    }

    /// Pixel bytes: always a zero-copy borrow from the pooled slot.
    pub fn data(&self) -> Cow<'_, [u8]> {
        Cow::Borrowed(&self.buf)
    }

    /// Writable slot view for the conversion step (writes into the pooled buffer).
    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.buf
    }

    pub fn is_pooled(&self) -> bool {
        self.pool.is_some()
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        if let Some(pool) = self.pool.take() {
            let key = (self.meta.width, self.meta.height);
            let mut guard = pool.free.lock().unwrap_or_else(|e| e.into_inner());
            let stack = guard.entry(key).or_default();
            if stack.len() < pool.depth {
                stack.push(std::mem::take(&mut self.buf));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pooled_frame_borrows_and_returns_slot_on_drop() {
        let pool = FramePool::new();
        let meta = FrameMeta::new(4, 4, 123);
        let f = pool.acquire(meta);
        assert!(f.is_pooled());
        let ptr = f.buf.as_ptr();
        assert!(matches!(f.data(), Cow::Borrowed(_)));
        assert_eq!(f.data().len(), meta.i420_len());
        assert_eq!(pool.idle_count(), 0);
        drop(f);
        assert_eq!(pool.idle_count(), 1);
        let f2 = pool.acquire(meta);
        assert_eq!(ptr, f2.buf.as_ptr(), "reacquired slot should reuse the returned buffer");
        assert_eq!(pool.idle_count(), 0);
    }

    #[test]
    fn buckets_are_separated_by_dimensions() {
        let pool = FramePool::new();
        let a = pool.acquire(FrameMeta::new(4, 2, 0));
        let b = pool.acquire(FrameMeta::new(8, 2, 0));
        drop(a);
        drop(b);
        assert_eq!(pool.idle_count(), 2);
        let a2 = pool.acquire(FrameMeta::new(4, 2, 0));
        assert_eq!(a2.data().len(), FrameMeta::new(4, 2, 0).i420_len());
        assert_eq!(pool.idle_count(), 1);
    }

    #[test]
    fn pool_depth_caps_idle_buffers() {
        let pool = FramePool::with_depth(2);
        let fs: Vec<Frame> = (0..3).map(|_| pool.acquire(FrameMeta::new(2, 2, 0))).collect();
        drop(fs);
        assert_eq!(pool.idle_count(), 2);
    }
}
