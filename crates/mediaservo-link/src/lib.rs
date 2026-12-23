//! MediaServo link IPC.
//!
//! Device-side multiprocess local IPC (D235-D243):
//! - [`bus::framebus::FrameBus`] - iceoryx2 SHM zero-copy frame bus (latest-frame overwrite)
//! - [`registry::Registry`] - register-on-attach + discovery + liveness (iceoryx2 built-in)
//! - [`acl::NodeAcl`] - static ACL (role presets + node overrides, D237)
//! - [`token::CapabilityToken`] - Ed25519 capability tokens (ACL signed into the JWT, D238)
//!
//! SignalClient (WS signaling toward the server) split out in Phase 1b.

pub mod acl;
pub mod bridge;
pub mod bus;
pub mod caps;
pub mod catalog;
pub mod error;
pub mod frame;
pub mod frame_v1;
pub mod id;
pub mod local_auth;
pub mod registry;
pub mod signal;
pub mod token;

pub use acl::{NodeAcl, Role};
pub use bus::framebus::{
    CleanupRetry, DeadNodeCleanup, FrameBus, OpenPreset, RawCleanupState,
    cleanup_dead_nodes_in_scope, cleanup_with_retry,
};
pub use caps::Caps;
pub use catalog::{TopicClass, TopicSpec};
pub use error::LinkError;
pub use frame::{FrameMeta, FrameRef, FrameStream};
pub use id::{FrameTopic, NodeId};
#[cfg(target_os = "linux")]
pub use local_auth::{ConsumerPolicy, LocalAuthPolicy, LocalAuthServer, attach_auth};
pub use registry::{NodeInfo, Registry, TopicInfo};
pub use signal::{
    DeviceCredential, DeviceIdentity, LocalEnvelope, RetryConfig, SignalClient, SignalEvent,
    SignalSender, SignalSession,
};
pub use token::{CapabilityToken, Claims, Ed25519SigningKey, Ed25519VerifyingKey, TokenFile};
