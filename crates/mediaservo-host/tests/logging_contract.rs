//! Unified logging contract (quick, deterministic; no FrameBus or shared bus):
//! - active daemon bins carry the crate-level raw-print deny;
//! - host-legacy initializes through the common logging entry point;
//! - daemon runtime errors are emitted as tracing JSON with the expected level.

use std::process::Command;

fn bin_src(rel: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[test]
fn active_daemon_bins_deny_raw_prints() {
    let daemon_bins = [
        "src/bin/host-agent.rs",
        "src/bin/host-audio.rs",
        "src/bin/host-capturer.rs",
        "src/bin/host-controller.rs",
        "src/bin/host-emergency.rs",
        "src/bin/host-recorder.rs",
        "src/bin/host-streamer.rs",
        "src/bin/host-legacy.rs",
        "src/bin/host-diag/main.rs",
    ];
    for rel in daemon_bins {
        let src = bin_src(rel);
        assert!(
            src.contains("#![deny(clippy::print_stdout, clippy::print_stderr)]"),
            "{rel} must carry the crate-level raw-print deny"
        );
    }
    let server_diag = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../mediaservo-server/src/bin/server_diag.rs");
    let src = std::fs::read_to_string(&server_diag)
        .unwrap_or_else(|e| panic!("read {}: {e}", server_diag.display()));
    assert!(
        src.contains("#![deny(clippy::print_stdout, clippy::print_stderr)]"),
        "server_diag.rs must carry the crate-level raw-print deny"
    );
}

#[test]
fn host_legacy_uses_common_logging_init() {
    let src = bin_src("src/bin/host-legacy.rs");
    assert!(
        src.contains("mediaservo_common::logging::init"),
        "host-legacy must initialize through common logging"
    );
    assert!(
        !src.contains("tracing_subscriber::fmt()"),
        "host-legacy must not install its own subscriber"
    );
}

#[test]
fn host_recorder_runtime_error_is_tracing_json() {
    let dir = tempfile::tempdir().expect("tempdir");
    let missing_cfg = dir.path().join("missing-host.yaml");
    let missing_token = dir.path().join("missing-token");
    let out = Command::new(env!("CARGO_BIN_EXE_host-recorder"))
        .args([
            "--config",
            missing_cfg.to_str().expect("cfg utf8"),
            "--token",
            missing_token.to_str().expect("token utf8"),
        ])
        .output()
        .expect("spawn host-recorder");
    assert_eq!(out.status.code(), Some(1), "missing config must exit 1");
    let combined =
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let events: Vec<serde_json::Value> =
        combined.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    assert!(
        events.iter().any(|v| v["level"] == "INFO"
            && v["fields"]["message"]
                .as_str()
                .is_some_and(|m| m.contains("host process starting"))),
        "startup INFO event missing: {combined}"
    );
    assert!(
        events.iter().any(|v| v["level"] == "ERROR"
            && v["fields"]["message"]
                .as_str()
                .is_some_and(|m| m.contains("recorder: read config") && m.contains("failed"))),
        "config failure ERROR event missing: {combined}"
    );
}
