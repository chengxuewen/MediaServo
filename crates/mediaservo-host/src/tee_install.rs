//! Host compatibility wrapper for the shared tee takeover (moved to
//! `mediaservo-diag` in Phase S ruling 2=A). Behavior and host-facing API are
//! unchanged; only the stats writer resolves the host config's `diag.out_dir`
//! here and passes an explicit path into the shared module.

use std::path::Path;

pub use mediaservo_diag::tee_install::{TeeHandle, attach_log_bus, install_tee};

/// Start the periodic tee-stats writer using the host config's `diag.out_dir`
/// (host default `run/diag`, resolved by the shared resolver).
pub fn start_tee_stats_writer(tee: Option<&TeeHandle>, config: Option<&Path>) {
    let out_dir = config.and_then(mediaservo_diag::paths::diag_out_dir_from_config);
    mediaservo_diag::tee_install::start_tee_stats_writer_at(tee, out_dir.as_deref());
}
