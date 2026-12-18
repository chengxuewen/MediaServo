//! MediaServo Field — session SDK.
//!
//! Push/pull session facade over signaling + frame bus (link) + WebRTC (webrtc).
//! Capture/record/playback is NOT here anymore: depend on mediaservo-deck
//! directly (deck re-export severed 2026-12-09, ruling B — zero external users
//! of the re-export existed at severance time).
//!
//! Dependency direction (C21 one-way acyclic): `field → webrtc + link`.
//!
//! The severance must not regress: `scripts/gate-no-deck.sh` (all-gates quick)
//! asserts both the dependency graph and this file carry no mediaservo-deck.
//! It replaced a `compile_fail` doctest, which was a fake guard here — every
//! field doctest dies at LINK time (webrtc-sys needs GLIBCXX_3.4.30), and
//! rustdoc counts a link failure as "compilation failed".

pub mod config;
pub mod error;
pub mod gate;
pub mod session;
pub mod sfu;

pub use config::{PresetBundle, PublishOptions, PullConfig, PushConfig, StreamMode};
pub use error::FieldError;
pub use gate::{FrameSubmit, PublishGate, PublishingState};
pub use mediaservo_common::protocol::PublishMode;

pub use session::{PullSession, PushSession, SessionEvent, SessionEvents};

// ── Composition re-exports ─────────────────────────────────────────────────
// D230's deck re-export surface was severed (2026-12-09, user ruling B):
// field is the signaling + push/pull session SDK; capture/record/playback
// belongs to mediaservo-deck, depended on directly by its consumers. Zero
// external users of the re-export existed at severance time (verified).
pub use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameTopic, LinkError,
    NodeAcl, NodeId, Role, SignalClient,
};