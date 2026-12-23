//! Frame metadata + frame reference + frame stream (latest-slot).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

/// Frame metadata (fixed-length LE encoding, D243).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameMeta {
    pub seq: u64,
    pub width: u32,
    pub height: u32,
    /// Pixel format (0=unknown, 1=I420, 2=NV12, 3=RGBA, 4=JSON payload - not pixels,
    /// e.g. E2 streamer push-status on telemetry/* topics).
    pub format: u8,
    /// Metadata version (for evolution, D243): wire major. Pixel frames carry version=1 (MSF1);
    /// non-pixel/JSON fixtures default to [`Self::WIRE_VERSION`] (0). decode parses the 36B common
    /// prefix for any version; unknown majors are rejected explicitly by consumers.
    pub version: u8,
    pub is_keyframe: bool,
    pub ts_mono_ns: u64,
    pub ts_epoch_ns: u64,
}

impl FrameMeta {
    /// Pixel format markers (D243 enum); this round pixel paths accept I420 only.
    pub const FORMAT_I420: u8 = 1;
    pub const FORMAT_NV12: u8 = 2;
    pub const FORMAT_RGBA: u8 = 3;
    /// JSON payload format marker (E2 stats topic wire format; not pixel data).
    pub const FORMAT_JSON: u8 = 4;

    /// Non-pixel/generic fixture default (wire major 0). Pixel frames use 1 (MSF1).
    pub const WIRE_VERSION: u8 = 0;
    /// Canonical pixel wire major (MSF1 envelope).
    pub const PIXEL_WIRE_VERSION: u8 = 1;
    /// Wire major range known to this SDK: 0 (JSON/legacy fixtures) and 1 (MSF1 pixels).
    pub const WIRE_MAJOR_MIN: u8 = 0;
    pub const WIRE_MAJOR_MAX: u8 = 1;
    /// Highest wire minor this SDK understands within a major; unknown minor is handled by TLV skipping.
    pub const WIRE_MINOR_MAX: u8 = 1;

    /// Fixed encoded byte count:
    /// seq(8) + width(4) + height(4) + format(1) + version(1) + keyframe(1) + reserved(1)
    /// + ts_mono_ns(8) + ts_epoch_ns(8) = 36.
    pub const WIRE_LEN: usize = 36;

    pub fn encode(&self) -> [u8; Self::WIRE_LEN] {
        let mut b = [0u8; Self::WIRE_LEN];
        b[0..8].copy_from_slice(&self.seq.to_le_bytes());
        b[8..12].copy_from_slice(&self.width.to_le_bytes());
        b[12..16].copy_from_slice(&self.height.to_le_bytes());
        b[16] = self.format;
        b[17] = self.version;
        b[18] = u8::from(self.is_keyframe);
        b[19] = 0; // reserved
        b[20..28].copy_from_slice(&self.ts_mono_ns.to_le_bytes());
        b[28..36].copy_from_slice(&self.ts_epoch_ns.to_le_bytes());
        b
    }

    pub fn decode(b: &[u8]) -> Result<Self, crate::LinkError> {
        if b.len() < Self::WIRE_LEN {
            return Err(crate::LinkError::Bus(format!(
                "frame meta too short: {} < {}",
                b.len(),
                Self::WIRE_LEN
            )));
        }
        // The 36B common prefix is frozen for every wire major (PLAN §1.9.4): parse it for any version.
        // The consumer gates on `version` and parses the extension; unknown versions are not dropped here
        // (that would turn a version mismatch into a silent 0-fps stream).
        Ok(Self {
            seq: u64::from_le_bytes(b[0..8].try_into().expect("8 bytes")),
            width: u32::from_le_bytes(b[8..12].try_into().expect("4 bytes")),
            height: u32::from_le_bytes(b[12..16].try_into().expect("4 bytes")),
            format: b[16],
            version: b[17],
            is_keyframe: b[18] != 0,
            ts_mono_ns: u64::from_le_bytes(b[20..28].try_into().expect("8 bytes")),
            ts_epoch_ns: u64::from_le_bytes(b[28..36].try_into().expect("8 bytes")),
        })
    }
}

/// Zero-copy view over an iceoryx2 sample owned by the subscriber.
pub type BusSample = iceoryx2::sample::Sample<iceoryx2::service::ipc_threadsafe::Service, [u8], ()>;

/// Frame reference (metadata + payload). S3: subscriber path holds the SHM Sample
/// directly (zero-copy borrow); `new(meta, Vec)` remains for tests/synthetic callers.
pub struct FrameRef {
    meta: FrameMeta,
    payload: FramePayload,
}

enum FramePayload {
    Owned(Vec<u8>),
    Sample(BusSample),
}

impl FrameRef {
    pub fn new(meta: FrameMeta, payload: Vec<u8>) -> Self {
        Self { meta, payload: FramePayload::Owned(payload) }
    }

    /// S3 zero-copy constructor: the sample contains the 36B meta prefix + payload.
    pub fn from_sample(meta: FrameMeta, sample: BusSample) -> Self {
        Self { meta, payload: FramePayload::Sample(sample) }
    }

    pub fn meta(&self) -> &FrameMeta {
        &self.meta
    }

    pub fn payload(&self) -> &[u8] {
        match &self.payload {
            FramePayload::Owned(v) => v,
            FramePayload::Sample(sample) => &sample[FrameMeta::WIRE_LEN..],
        }
    }
    /// Tight-I420 payload for a v1 (MSF1) frame, zero-copy. Legacy v0 pixel frames are rejected
    /// explicitly — canonical `video/raw/<id>` carries MSF1 v1 only.
    pub fn payload_i420(&self) -> Result<&[u8], crate::LinkError> {
        let raw = match &self.payload {
            FramePayload::Owned(v) => v.as_slice(),
            FramePayload::Sample(sample) => &sample[FrameMeta::WIRE_LEN..],
        };
        match self.meta.version {
            0 => Err(crate::LinkError::Bus(
                "legacy v0 pixel frame rejected; video/raw/<id> requires MSF1 v1 (renew/upgrade publisher)"
                    .into(),
            )),
            1 => crate::frame_v1::packed_i420_payload(self.meta, raw),
            v => Err(crate::LinkError::Bus(format!("unsupported wire major {v}"))),
        }
    }
}

/// Frame-stream inner state (background thread delivers via [`Weak`]; auto-stops when the stream is dropped).
pub(crate) struct StreamInner {
    slot: Mutex<Option<FrameRef>>,
    notify: tokio::sync::Notify,
    shutdown: AtomicBool,
}

impl StreamInner {
    /// Deliver the latest frame (replaces the old one).
    pub(crate) fn deliver(&self, frame: FrameRef) {
        *self.slot.lock().expect("frame slot lock") = Some(frame);
        self.notify.notify_waiters();
    }

    /// Shutdown (wakes blocked recv calls to return None).
    pub(crate) fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }
}

/// Frame stream (latest-slot: slow consumers skip to the newest frame, review H5).
///
/// The FrameBus background thread replaces the slot and notifies via [`StreamInner::deliver`] on every frame;
/// consumers take the newest frame after [`Self::recv`] wakes. **Unbounded queues are forbidden** (they reintroduce backlog).
#[derive(Clone)]
pub struct FrameStream {
    inner: Arc<StreamInner>,
}

impl std::fmt::Debug for FrameStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FrameStream").finish()
    }
}

impl FrameStream {
    pub(crate) fn new() -> Self {
        Self {
            inner: Arc::new(StreamInner {
                slot: Mutex::new(None),
                notify: tokio::sync::Notify::new(),
                shutdown: AtomicBool::new(false),
            }),
        }
    }

    /// Weak handle for the background thread (thread auto-exits when the stream is dropped).
    pub(crate) fn weak_inner(&self) -> Weak<StreamInner> {
        Arc::downgrade(&self.inner)
    }

    /// Inner shared state (FrameBus uses it to shutdown on close).
    pub(crate) fn inner(&self) -> Arc<StreamInner> {
        Arc::clone(&self.inner)
    }

    /// Take the latest frame, waiting when none. Slow consumers auto-skip to the newest (no backlog); returns None after shutdown.
    pub async fn recv(&self) -> Option<FrameRef> {
        loop {
            let notified = self.inner.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if let Some(f) = self.inner.slot.lock().expect("frame slot lock").take() {
                return Some(f);
            }
            if self.inner.shutdown.load(Ordering::SeqCst) {
                return None; // shut down with no frame
            }
            notified.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(seq: u64) -> FrameRef {
        FrameRef::new(FrameMeta { seq, ..Default::default() }, vec![seq as u8])
    }

    #[tokio::test]
    async fn latest_slot_skips_to_newest() {
        let s = FrameStream::new();
        s.inner.deliver(frame(1));
        s.inner.deliver(frame(2));
        s.inner.deliver(frame(3));
        let f = s.recv().await.expect("frame");
        assert_eq!(f.meta().seq, 3, "slow consumer should skip to the newest frame");
    }

    #[tokio::test]
    async fn recv_waits_for_delivery() {
        let s = Arc::new(FrameStream::new());
        let s2 = Arc::clone(&s);
        let h = tokio::spawn(async move {
            let f = s2.recv().await.expect("frame");
            f.meta().seq
        });
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        s.inner.deliver(frame(42));
        assert_eq!(h.await.expect("join"), 42);
    }

    #[tokio::test]
    async fn recv_returns_none_after_shutdown() {
        let s = FrameStream::new();
        s.inner().shutdown();
        assert!(s.recv().await.is_none(), "recv should return None after shutdown");
    }

    #[test]
    fn decode_accepts_any_major_and_preserves_version() {
        // The 36B prefix is frozen for all majors; unknown versions are delivered, not dropped.
        let mut b = FrameMeta { seq: 7, width: 4, ..Default::default() }.encode();
        assert_eq!(FrameMeta::decode(&b).unwrap().version, FrameMeta::WIRE_VERSION);
        b[17] = 9;
        let m = FrameMeta::decode(&b).expect("v9 common prefix must parse");
        assert_eq!(m.version, 9);
        assert_eq!(m.seq, 7);
        assert_eq!(m.width, 4);
    }
    #[test]
    fn payload_i420_strips_v1_extension_and_rejects_unknown_major() {
        let payload: Vec<u8> = (0..12u8).collect();
        let ext = crate::frame_v1::ext_for_packed_i420(4, 2, payload.len()).unwrap();
        let mut raw = ext.clone();
        raw.extend_from_slice(&payload);
        let meta_v1 =
            FrameMeta { width: 4, height: 2, format: 1, version: 1, ..Default::default() };
        let frame_v1 = FrameRef::new(meta_v1, raw);
        assert_eq!(frame_v1.payload_i420().unwrap(), payload.as_slice());
        let mut bad_raw = ext;
        bad_raw.extend_from_slice(&payload);
        bad_raw[0] = b'Z';
        assert!(FrameRef::new(meta_v1, bad_raw).payload_i420().is_err());
        let meta_v2 = FrameMeta { version: 2, ..meta_v1 };
        assert!(FrameRef::new(meta_v2, vec![1, 2, 3]).payload_i420().is_err());
        let meta_v0 = FrameMeta { version: 0, ..meta_v1 };
        assert!(
            FrameRef::new(meta_v0, payload.clone()).payload_i420().is_err(),
            "legacy v0 pixel frame must be rejected explicitly"
        );
    }
}
