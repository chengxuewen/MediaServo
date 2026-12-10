//! mediaservo-diag — diagnostic black-box shared kernel (diag-blackbox plan).
//!
//! B1 scope (plan §1.6.2): channel definitions, samplers, capability probes
//! (GPU/disk). Output goes to stdout/files only — no mcap writing yet (that is
//! B2-1). `mediaservo-common` stays free of mcap/compression deps (ruling 8=A:
//! common is depended on by 5 crates + node/c bindings).

pub mod bus_sink;
pub mod channels;
pub mod config;
pub mod gpu;
pub mod janitor;
pub mod logchannel;
pub mod recorder;
pub mod sampler;
pub mod slice;
pub mod tee;
pub mod warden;
pub mod watch;

pub use channels::LogTier;
