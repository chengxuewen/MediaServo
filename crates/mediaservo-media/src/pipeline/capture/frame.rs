//! S1 capture frame + packed-I420 pool (built only; not yet wired into capture path).
//!
//! `Frame { pool, slot, meta }` borrows its pixel buffer from a `(width, height)` bucket
//! and returns it on `Drop`. The S1 compatibility exit is `Frame::from_owned` whose
//! `data()` returns `Cow::Owned` (one allocation per call, as recorded in the S1 plan).
//! Format dimension stays I420 until S4.

use std::borrow::Cow;
use std::collections::HashMap;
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

struct PoolInner {
    free: Mutex<HashMap<(u32, u32), Vec<Vec<u8>>>>,
    depth: usize,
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
        Self { inner: Arc::new(PoolInner { free: Mutex::new(HashMap::new()), depth }) }
    }

    /// Acquire a pooled frame; reuse an idle slot for this (width, height) or allocate one.
    pub fn acquire(&self, meta: FrameMeta) -> Frame {
        let key = (meta.width, meta.height);
        let mut guard = self.inner.free.lock().unwrap_or_else(|e| e.into_inner());
        let buf =
            guard.get_mut(&key).and_then(Vec::pop).unwrap_or_else(|| vec![0u8; meta.i420_len()]);
        Frame { pool: Some(self.inner.clone()), storage: Storage::Pooled(buf), meta }
    }

    /// Compatibility constructor: caller-owned Vec (S1 `Owned` exit; removed in S3).
    pub fn from_owned(meta: FrameMeta, data: Vec<u8>) -> Frame {
        Frame { pool: None, storage: Storage::Owned(data), meta }
    }

    /// Total idle buffers across all size buckets.
    pub fn idle_count(&self) -> usize {
        let guard = self.inner.free.lock().unwrap_or_else(|e| e.into_inner());
        guard.values().map(Vec::len).sum()
    }
}

enum Storage {
    Pooled(Vec<u8>),
    Owned(Vec<u8>),
}

/// Captured frame with `pool`/`slot` and metadata; Drop returns pooled slots.
pub struct Frame {
    pool: Option<Arc<PoolInner>>,
    storage: Storage,
    meta: FrameMeta,
}

impl Frame {
    pub fn meta(&self) -> &FrameMeta {
        &self.meta
    }

    /// Pixel bytes. Pooled frames borrow; the S1 Owned compatibility path allocates one copy.
    pub fn data(&self) -> Cow<'_, [u8]> {
        match &self.storage {
            Storage::Pooled(buf) => Cow::Borrowed(buf),
            Storage::Owned(buf) => Cow::Owned(buf.clone()),
        }
    }

    pub fn is_pooled(&self) -> bool {
        matches!(self.storage, Storage::Pooled(_))
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        if let Some(pool) = self.pool.take()
            && let Storage::Pooled(buf) = &mut self.storage
        {
            let key = (self.meta.width, self.meta.height);
            let mut guard = pool.free.lock().unwrap_or_else(|e| e.into_inner());
            let stack = guard.entry(key).or_default();
            if stack.len() < pool.depth {
                stack.push(std::mem::take(buf));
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
        let ptr = match &f.storage {
            Storage::Pooled(buf) => buf.as_ptr(),
            Storage::Owned(_) => unreachable!(),
        };
        assert!(matches!(f.data(), Cow::Borrowed(_)));
        assert_eq!(f.data().len(), meta.i420_len());
        assert_eq!(pool.idle_count(), 0);
        drop(f);
        assert_eq!(pool.idle_count(), 1);
        let f2 = pool.acquire(meta);
        let ptr2 = match &f2.storage {
            Storage::Pooled(buf) => buf.as_ptr(),
            Storage::Owned(_) => unreachable!(),
        };
        assert_eq!(ptr, ptr2, "reacquired slot should reuse the returned buffer");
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
    fn owned_compatibility_path_returns_owned_cow() {
        let meta = FrameMeta::new(4, 2, 9);
        let f = FramePool::from_owned(meta, vec![7u8; meta.i420_len()]);
        assert!(!f.is_pooled());
        assert!(matches!(f.data(), Cow::Owned(_)));
        assert_eq!(f.data().as_ref(), &vec![7u8; meta.i420_len()][..]);
    }

    #[test]
    fn pool_depth_caps_idle_buffers() {
        let pool = FramePool::with_depth(2);
        let fs: Vec<Frame> = (0..3).map(|_| pool.acquire(FrameMeta::new(2, 2, 0))).collect();
        drop(fs);
        assert_eq!(pool.idle_count(), 2);
    }
}
