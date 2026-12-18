//! S0 T0-5 manual benchmarks (`#[ignore]`): synthetic source + real V4L2 device.
//!
//! Run (from 3rdparty/MediaServo):
//!   S0_BENCH_SECS=60 cargo test -p mediaservo-host --test capture_stats_baseline \
//!       s0_generator_baseline -- --ignored --nocapture
//!   S0_V4L2_DEVICE=/dev/video0 S0_BENCH_SECS=60 cargo test -p mediaservo-host \
//!       --test capture_stats_baseline s0_v4l2_device_baseline -- --ignored --nocapture
//!
//! These are evidence-producing, not CI gates: the test asserts that a periodic
//! `capture stats: ...` line with the five stage fields was emitted.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::Duration;

use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameTopic, NodeAcl, NodeId,
    Role, TokenFile,
};

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

fn token(role: Role, node_id: &str) -> (CapabilityToken, Ed25519VerifyingKey) {
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new(node_id), role);
    (CapabilityToken::sign(&acl, 3600, &sk).unwrap(), vk)
}

fn bench_secs() -> u64 {
    std::env::var("S0_BENCH_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(60)
}

fn log_message(line: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    value.get("fields")?.get("message")?.as_str().map(str::to_string)
}

fn assert_stats_line(out: &str) {
    let line = out
        .lines()
        .filter_map(log_message)
        .find(|l| l.starts_with("capture stats: "))
        .unwrap_or_else(|| panic!("no capture stats line emitted; output:\n{out}"));
    for field in [
        "capture_wait_ms=",
        "convert_ms=",
        "publish_ms=",
        "subscribe_wait_ms=",
        "encode_entry_ms=",
        "drops=",
        "reconnects=",
        "cpu_pct=",
        "write_bytes=",
        "wire=legacy_v0:",
        "WIRE_VERSION:",
        "diag_enabled=",
    ] {
        assert!(line.contains(field), "stats line missing {field}: {line}");
    }
    assert!(line.contains("frames="), "missing frame count: {line}");
}

#[tokio::test]
#[ignore = "S0 manual benchmark: 60s synthetic 1080p30 baseline"]
async fn s0_generator_baseline() {
    let secs = bench_secs();
    let src_id = format!("s0bench{}", std::process::id());
    let dir = tempfile::tempdir().expect("tempdir");
    let cfg_path = dir.path().join("host.yaml");
    std::fs::write(
        &cfg_path,
        format!(
            "sources:\n  - id: \"{src_id}\"\n    mode: \"generator\"\n    width: 1920\n    height: 1080\n    fps: 30\n"
        ),
    )
    .expect("write host.yaml");
    let (tok, vk) = token(Role::Capture, "capture-cam0");
    let tok_path = dir.path().join("cam0.token");
    std::fs::write(&tok_path, TokenFile::encode(&tok, &vk)).expect("write token file");

    let (sub_tok, sub_vk) = token(Role::Recorder, "s0-bench-recorder");
    let bus = FrameBus::attach("", &sub_tok, &sub_vk).expect("subscriber attach");
    let topic_name = format!("video/raw/{src_id}");
    let stream = bus
        .subscribe(&FrameTopic::new(&topic_name))
        .unwrap_or_else(|e| panic!("subscribe {topic_name}: {e}"));

    let log = tempfile::NamedTempFile::new().expect("log file");
    let mut child = Command::new(env!("CARGO_BIN_EXE_host-capturer"))
        .args([
            "--camera",
            &src_id,
            "--config",
            cfg_path.to_str().expect("cfg path utf8"),
            "--token",
            tok_path.to_str().expect("token path utf8"),
        ])
        .stdout(Stdio::from(log.as_file().try_clone().expect("clone log fd")))
        .stderr(Stdio::from(log.as_file().try_clone().expect("clone log fd")))
        .spawn()
        .expect("spawn host-capturer");

    let deadline = std::time::Instant::now() + Duration::from_secs(secs + 2);
    let mut frames = 0u64;
    while std::time::Instant::now() < deadline {
        if let Ok(Some(_frame)) = tokio::time::timeout(Duration::from_secs(2), stream.recv()).await
        {
            frames += 1;
        }
    }
    assert!(frames > 0, "generator produced no frames");

    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    let status = child.wait().expect("wait child");
    assert_eq!(status.code(), Some(0), "capturer graceful exit expected");

    let mut out = String::new();
    log.reopen().expect("reopen log").read_to_string(&mut out).expect("read log");
    assert_stats_line(&out);
    for line in out
        .lines()
        .filter_map(log_message)
        .filter(|l| l.starts_with("capture stats:") || l.starts_with("capturer ready"))
    {
        println!("{line}");
    }
}

#[tokio::test]
#[ignore = "S0 manual benchmark: real V4L2 device (set S0_V4L2_DEVICE)"]
async fn s0_v4l2_device_baseline() {
    let Some(device) = std::env::var("S0_V4L2_DEVICE").ok().filter(|s| !s.is_empty()) else {
        panic!("set S0_V4L2_DEVICE=/dev/videoN for the real-device S0 benchmark");
    };
    let secs = bench_secs();
    let src_id = format!("s0v4l2{}", std::process::id());
    let dir = tempfile::tempdir().expect("tempdir");
    let cfg_path = dir.path().join("host.yaml");
    std::fs::write(
        &cfg_path,
        format!(
            "sources:\n  - id: \"{src_id}\"\n    mode: \"camera\"\n    input: \"{device}\"\n    width: 1920\n    height: 1080\n    fps: 30\n    reconnect_ms: 500\n"
        ),
    )
    .expect("write host.yaml");
    let (tok, vk) = token(Role::Capture, "capture-cam0");
    let tok_path = dir.path().join("cam0.token");
    std::fs::write(&tok_path, TokenFile::encode(&tok, &vk)).expect("write token file");

    let log = tempfile::NamedTempFile::new().expect("log file");
    let mut child = Command::new(env!("CARGO_BIN_EXE_host-capturer"))
        .args([
            "--camera",
            &src_id,
            "--config",
            cfg_path.to_str().expect("cfg path utf8"),
            "--token",
            tok_path.to_str().expect("token path utf8"),
        ])
        .stdout(Stdio::from(log.as_file().try_clone().expect("clone log fd")))
        .stderr(Stdio::from(log.as_file().try_clone().expect("clone log fd")))
        .spawn()
        .expect("spawn host-capturer");

    tokio::time::sleep(Duration::from_secs(secs)).await;
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    let status = child.wait().expect("wait child");
    assert_eq!(status.code(), Some(0), "capturer graceful exit expected");

    let mut out = String::new();
    log.reopen().expect("reopen log").read_to_string(&mut out).expect("read log");
    assert_stats_line(&out);
}
