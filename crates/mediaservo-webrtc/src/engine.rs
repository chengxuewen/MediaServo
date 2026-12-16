//! RTCEngine — entry point for WebRTC backend selection.

#![allow(unexpected_cfgs)]

// ── Mutual exclusion guard ──
// Only one backend feature may be enabled at a time.
#[cfg(all(feature = "backend-webrtc-rs", feature = "backend-webrtc-sys"))]
compile_error!(
    "More than one WebRTC backend feature is enabled. \
     Enable at most one of: backend-webrtc-rs, backend-webrtc-sys (no feature selects stub)"
);

use crate::factory::RTCPeerConnectionFactory;

/// Reference: webrtc-kit create_factory() pattern. D151.
pub struct RTCEngine;

impl RTCEngine {
    /// Create a RTCPeerConnectionFactory for the selected backend.
    ///
    /// Dispatches to the correct factory constructor based on the
    /// active backend feature flag via compile-time type alias.
    pub fn create_factory() -> RTCPeerConnectionFactory {
        RTCPeerConnectionFactory::new()
    }
}
