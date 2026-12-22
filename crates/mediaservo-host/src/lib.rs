//! MediaServo Host library -- shared infrastructure for the multi-process architecture (Phase A skeleton).
//!
//! Currently provides only log initialization and a placeholder process runner; media/signaling
//! features (B/C) migrate here incrementally from host-legacy. The old single-process implementation
//! stays at `src/bin/host-legacy.rs` and is removed once the Phase C migration is done.
/// Unified config executor core (T1″ batch2, annex §2): ledger + flock + validate/token
/// gate + staging + dual-topology teardown gate + prepare/commit.
/// Batch4 routes the CLI/agent verbs through it; this batch ships the callable spine only.
pub mod config_core;
/// Control plane (Task F1): control envelope + actuator interface.
pub mod control;
/// Control plane over SFU-DC (S1): controller transport setup + command loop + bus mirroring.
pub mod controller;
/// Emergency-stop plane (Task F2): e-stop actuator latch + strong audit.
pub mod emergency;
/// Host instance running-state probe (single authoritative entry).
pub mod host_state;
/// Link capability token ACL planning, scanning, renewal and error classification.
pub mod link_tokens;
/// host.yaml -> oxfile.toml translator (Task A2).
pub mod translate;
/// Per-instance FrameBus namespace + safe scoped residue cleanup (host-upgrade-safety).
pub mod framebus_ns;
/// Shared gateway connect retry helper (audio/emergency backoff + shutdown cancellation).
pub mod retry;
/// Read-only upgrade preflight, conflict matrix, compare and health-wait primitives.
pub mod upgrade_guard;

/// S0 camera-chain T0 stage timings + /proc sampling.
pub mod perf_stats;

/// S2 camera failure classification, backoff and telemetry/video status publishing.
pub mod camera_policy;

/// S5 frame-capacity predicate (1080p limit until zero-copy bypass exists).
pub mod camera_capability;

mod tee_install;
pub use crate::tee_install::{TeeHandle, attach_log_bus, start_tee_stats_writer};

/// Initializes the logging system; role is the identifying field of the first log event.
///
/// B2-4 (ruling 8=B): also installs the tee takeover here — the ONE touch
/// of the shared log entry. Business stdout/stderr flow into the tee;
/// write-back to the orchestrator's fds is byte-identical; the mcap
/// publish side stays dark until the process attaches its token (call
/// `TeeHandle::attach_bus` after parsing `--token` — the second stage).
pub fn init_logging(role: &str) -> Option<crate::tee_install::TeeHandle> {
    mediaservo_common::logging::init(mediaservo_common::logging::LoggingConfig::default());
    let tee = crate::tee_install::install_tee(role);
    tracing::info!(role, "host process starting");
    tee
}
/// Device identity identity.json generation/loading (Task G4, D-H13).
pub mod conflict;
/// host-agent signaling gateway (Task D1).
pub mod gateway;
pub mod identity;
/// Frozen ON_DEMAND_STATE stderr line schema.
pub mod on_demand_state;
/// Shared residue classification, owner-state probe and safe termination.
pub mod residue;

/// Topology monitoring (Task E1: declarative expectation vs discovered reality).
pub mod monitor;

/// H2 audio-meeting shared utilities (host-audio process + audio e2e): opus SDP / produce params / tone generation.
pub mod audio;

/// Placeholder runner: prints `<role> placeholder ready`, then blocks waiting for
/// SIGINT (Ctrl-C) or SIGTERM and returns `Ok(())` to exit cleanly once a signal arrives.
///
/// Phase A process shells use this as a placeholder only; real functionality replaces it phase by phase.
pub async fn run_placeholder(role: &str) -> Result<(), Box<dyn std::error::Error>> {
    println!("{role} placeholder ready");
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut sigterm = signal(SignalKind::terminate())?;
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = sigterm.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await?;
    }
    Ok(())
}

#[cfg(test)]
mod credential_log_guard_tests {
    /// Ruling 44=A: host logs may mention credential file paths or failure
    /// reasons, but must never interpolate raw token/PSK/key/Authorization
    /// values (the same derived-only rule as the server side). Lightweight
    /// source guard so a future log line cannot regress this silently.
    ///
    /// shortcut: line-based scan catches single-line log macro calls; a
    /// credential placed on a continuation line of a multi-line macro still
    /// needs the review checklist (CI security checklist).
    #[test]
    fn host_bin_logs_never_interpolate_raw_credentials() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin");
        let bins = [
            "host-agent.rs",
            "host-audio.rs",
            "host-capturer.rs",
            "host-controller.rs",
            "host-emergency.rs",
            "host-recorder.rs",
            "host-streamer.rs",
        ];
        let log_macros = [
            "println!(",
            "eprintln!(",
            "tracing::trace!(",
            "tracing::debug!(",
            "tracing::info!(",
            "tracing::warn!(",
            "tracing::error!(",
        ];
        let forbidden = [
            "psk",
            "token_bytes",
            "verifying_key",
            "hmac_key",
            "password",
            "secret",
            "authorization",
            "bearer",
        ];
        for bin in bins {
            let src = std::fs::read_to_string(dir.join(bin)).unwrap();
            for (lineno, line) in src.lines().enumerate() {
                let is_log = log_macros.iter().any(|m| line.contains(m));
                if !is_log {
                    continue;
                }
                for bad in forbidden {
                    assert!(
                        !line.contains(bad),
                        "{bin}:{} log line may expose raw credential {bad:?}: {line}",
                        lineno + 1
                    );
                }
            }
        }
    }
}
