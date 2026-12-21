//! Task C1: host-capturer process tests - capture -> FrameBus publish (I420).
//!
//! - `bad_args_exit_2_with_usage`: missing/bad args -> exit 2 + usage hint on stderr
//! - `capturer_publishes_i420_frames_to_framebus`: real binary + generated token file ->
//!   subscribe `video/raw/cam0` -> assert 3 frames (correct meta, payload = 1280x720 I420) ->
//!   SIGTERM -> exit code 0
//!
//! Prerequisite (C25 revised): `rm -rf /tmp/iceoryx2 /dev/shm/iox2_*` (the iceoryx2 0.9.3 runtime
//! root is /tmp/iceoryx2; leftover services make a second open of the fixed topic video/raw/cam0 stick in SystemInFlux,
//! so a full cleanup is mandatory before re-running).

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::Duration;

use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameTopic, NodeAcl, NodeId,
    Role, TokenFile,
};

// Test Ed25519 keypair (generated with openssl, test-only; same source as link/deck tests).
const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

fn token(role: Role, node_id: &str) -> (CapabilityToken, Ed25519VerifyingKey) {
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new(node_id), role);
    (CapabilityToken::sign(&acl, 3600, &sk).unwrap(), vk)
}

/// Isolated iceoryx2 bus for this test binary: private root + unique prefix so tests never
/// read or wipe a live `/tmp/iceoryx2` bus. Serialized because env vars are process-global.
static BUS_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static BUS_PREFIX_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

struct IsolatedBus {
    _guard: std::sync::MutexGuard<'static, ()>,
    _root_dir: tempfile::TempDir,
    root: std::path::PathBuf,
    prefix: String,
}

impl IsolatedBus {
    fn new() -> Self {
        let guard = BUS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root_dir = tempfile::tempdir().expect("bus tempdir");
        let root = root_dir.path().join("iox2");
        std::fs::create_dir_all(&root).expect("create isolated bus root");
        let prefix = format!(
            "vtest{}-{}",
            std::process::id(),
            BUS_PREFIX_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        // SAFETY: serialized by BUS_ENV_LOCK; restored in Drop before the guard releases.
        unsafe {
            std::env::set_var("MEDIASERVO_FRAMEBUS_ROOT", &root);
            std::env::set_var("MEDIASERVO_FRAMEBUS_PREFIX", &prefix);
        }
        Self { _guard: guard, _root_dir: root_dir, root, prefix }
    }

    fn apply(&self, cmd: &mut Command) {
        cmd.env("MEDIASERVO_FRAMEBUS_ROOT", &self.root)
            .env("MEDIASERVO_FRAMEBUS_PREFIX", &self.prefix);
    }
}

impl Drop for IsolatedBus {
    fn drop(&mut self) {
        // SAFETY: serialized by BUS_ENV_LOCK held until after this Drop returns.
        unsafe {
            std::env::remove_var("MEDIASERVO_FRAMEBUS_ROOT");
            std::env::remove_var("MEDIASERVO_FRAMEBUS_PREFIX");
        }
    }
}

#[test]
fn bad_args_exit_2_with_usage() {
    for args in [
        vec![],                   // all missing
        vec!["--camera"],         // missing value
        vec!["--camera", "cam0"], // missing config/token
        vec!["--bogus", "x"],     // unknown arg
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_host-capturer"))
            .args(&args)
            .output()
            .expect("spawn host-capturer");
        assert_eq!(out.status.code(), Some(2), "args {args:?} should exit 2");
        assert!(
            !out.stderr.is_empty(),
            "args {args:?} stderr should show usage, got: {:?}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// mode dispatch (S2 ④): unsupported startup config stays alive in blocked state and
/// reports a clear error; SIGTERM stops it cleanly. Generator is covered by the publish test.
#[test]
fn unsupported_modes_blocked_not_exit_with_clear_error() {
    for (mode, needle) in
        [("camera", "camera"), ("desktop", "desktop"), ("subscriber", "subscriber")]
    {
        let dir = tempfile::tempdir().expect("tempdir");
        let cfg_path = dir.path().join("host.yaml");
        std::fs::write(
            &cfg_path,
            format!("sources:\n  - id: \"cam0\"\n    mode: \"{mode}\"\n    fps: 30\n"),
        )
        .expect("write host.yaml");
        let tok_path = dir.path().join("cam0.token");
        std::fs::write(&tok_path, b"garbage").expect("write token");
        let log = tempfile::NamedTempFile::new().expect("log file");
        let mut child = Command::new(env!("CARGO_BIN_EXE_host-capturer"))
            .args([
                "--camera",
                "cam0",
                "--config",
                cfg_path.to_str().expect("cfg utf8"),
                "--token",
                tok_path.to_str().expect("token utf8"),
            ])
            .stdout(Stdio::from(log.as_file().try_clone().expect("clone log")))
            .stderr(Stdio::from(log.as_file().try_clone().expect("clone log")))
            .spawn()
            .expect("spawn host-capturer");
        std::thread::sleep(Duration::from_millis(350));
        assert!(
            child.try_wait().expect("try_wait").is_none(),
            "mode={mode} bad startup must stay alive in blocked state"
        );
        let mut out = String::new();
        log.reopen().expect("reopen log").read_to_string(&mut out).expect("read log");
        assert!(out.contains("unsupported"), "mode={mode} should report unsupported, got: {out}");
        assert!(out.contains(needle), "mode={mode} error should contain {needle}, got: {out}");
        unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
        let status = child.wait().expect("wait child");
        assert_eq!(status.code(), Some(0), "mode={mode} SIGTERM should exit 0");
    }
}

#[tokio::test]
async fn capturer_publishes_i420_frames_to_framebus() {
    let bus_env = IsolatedBus::new();
    let id = format!("cam0{}", std::process::id());
    let dir = tempfile::tempdir().expect("tempdir");
    let cfg_path = dir.path().join("host.yaml");
    std::fs::write(
        &cfg_path,
        format!("sources:\n  - id: \"{id}\"\n    mode: \"generator\"\n    width: 640\n    height: 480\n    fps: 30\n"),
    )
    .expect("write host.yaml");

    // Generate the capturer token file (Role::Capture -> may publish video/raw/*)
    let (tok, vk) = token(Role::Capture, "capture-cam0");
    let tok_path = dir.path().join("cam0.token");
    std::fs::write(&tok_path, TokenFile::encode(&tok, &vk)).expect("write token file");

    // Subscriber side (Recorder role -> may subscribe video/*): attach + subscribe first, then start the capturer
    let (sub_tok, sub_vk) = token(Role::Recorder, "test-recorder");
    let bus = FrameBus::attach("", &sub_tok, &sub_vk).expect("subscriber attach");
    let topic = FrameTopic::new(format!("video/raw/{id}"));
    let stream = bus.subscribe(&topic).expect("subscribe video/raw/cam0");
    // Window multi-publish (PLAN §1.9.5): the same capturer also publishes the v1 dialect topic.
    let v1_topic = FrameTopic::new(format!("video/raw/v1/{id}"));
    let v1_stream = bus.subscribe(&v1_topic).expect("subscribe video/raw/v1/cam0");

    let log = tempfile::NamedTempFile::new().expect("log file");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_host-capturer"));
    cmd.args([
        "--camera",
        &id,
        "--config",
        cfg_path.to_str().expect("cfg path utf8"),
        "--token",
        tok_path.to_str().expect("token path utf8"),
    ])
    .stdout(Stdio::from(log.reopen().expect("reopen log")))
    .stderr(Stdio::from(log.reopen().expect("reopen log")));
    bus_env.apply(&mut cmd);
    let mut child = cmd.spawn().expect("spawn host-capturer");

    // Receive 3 frames, assert meta + payload
    let mut last_seq: Option<u64> = None;
    let mut ts_positive = false;
    for _ in 0..3 {
        let frame = tokio::time::timeout(Duration::from_secs(10), stream.recv())
            .await
            .expect("recv timeout - capturer published no frames")
            .expect("frame");
        let m = frame.meta();
        assert_eq!(m.width, 640, "width should be consumed from config (width: 640)");
        assert_eq!(m.height, 480, "height should be consumed from config (height: 480)");
        assert_eq!(m.format, 1, "format should be I420(1)");
        // Ruling 4/6 (topic-as-dialect): video/raw/<id> carries the frozen v0 prefix; v1 frames ride
        // video/raw/v1/<id> once window multi-publish lands. This test consumes the v0 topic.
        assert_eq!(m.version, 0, "video/raw/<id> is the v0 dialect topic");
        assert_eq!(
            frame.payload().len(),
            640 * 480 * 3 / 2,
            "payload should be the compact I420 size"
        );
        if let Some(prev) = last_seq {
            assert!(m.seq > prev, "seq should strictly increase: {prev} -> {}", m.seq);
        }
        last_seq = Some(m.seq);
        ts_positive |= m.ts_mono_ns > 0;
    }
    assert!(ts_positive, "ts_mono_ns should be non-zero (C17 monotonic clock)");

    // v1 dialect: prefix(version=1) + MSF1 extension + packed I420; the stream delivers the
    // extension + payload after the 36B prefix, so reattach the meta to parse.
    for _ in 0..2 {
        let frame = tokio::time::timeout(Duration::from_secs(10), v1_stream.recv())
            .await
            .expect("v1 recv timeout - capturer published no v1 frames")
            .expect("v1 frame");
        let m = frame.meta();
        assert_eq!(m.version, 1, "video/raw/v1/<id> must carry wire major 1");
        assert_eq!((m.width, m.height, m.format), (640, 480, 1));
        let mut full = m.encode().to_vec();
        full.extend_from_slice(frame.payload());
        let ext =
            mediaservo_link::frame_v1::FrameExtV1::parse(&full).expect("v1 extension must parse");
        assert_eq!(ext.planes.len(), 3, "packed I420 advertises 3 planes");
        assert_eq!(ext.payload.len(), 640 * 480 * 3 / 2);
    }

    // ready line (evidence startup completed)
    let mut out = String::new();
    log.reopen().expect("reopen log").read_to_string(&mut out).expect("read log");
    let ready_line = out
        .lines()
        .find(|line| line.contains("capturer ready"))
        .unwrap_or_else(|| panic!("stdout missing the ready line, got: {out:?}"));
    let ready: serde_json::Value =
        serde_json::from_str(ready_line).expect("ready line must be structured tracing JSON");
    let ready_msg = ready["fields"]["message"].as_str().unwrap_or_default();
    assert_eq!(ready["level"], "INFO", "ready line must carry INFO level: {ready}");
    assert!(
        ready_msg.contains("source=generator"),
        "the ready line should identify the generator source, got: {ready}"
    );

    // SIGTERM -> graceful exit (exit code 0)
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    let status = child.wait().expect("wait host-capturer");
    assert_eq!(status.code(), Some(0), "expected graceful exit 0, got {status:?}");
}

/// S2 CC27 / S-5: capturer publishes CameraStatus JSON on telemetry/video/<id>;
/// a Monitor token can read it (Pusher default token cannot read telemetry/stream/*).
#[tokio::test]
async fn capturer_publishes_camera_status_on_telemetry_video() {
    let bus_env = IsolatedBus::new();
    let id = format!("s2stat{}", std::process::id());
    let dir = tempfile::tempdir().expect("tempdir");
    let cfg_path = dir.path().join("host.yaml");
    std::fs::write(
        &cfg_path,
        format!(
            "sources:\n  - id: \"{id}\"\n    mode: \"generator\"\n    width: 320\n    height: 240\n    fps: 30\n"
        ),
    )
    .expect("write host.yaml");
    let (tok, vk) = token(Role::Capture, "capture-s2stat");
    let tok_path = dir.path().join("cam.token");
    std::fs::write(&tok_path, TokenFile::encode(&tok, &vk)).expect("write token file");

    let (mon_tok, mon_vk) = token(Role::Monitor, "monitor-s2stat");
    let bus = FrameBus::attach("", &mon_tok, &mon_vk).expect("monitor attach");
    let topic = FrameTopic::new(format!("telemetry/video/{id}"));
    let stream = bus.subscribe(&topic).expect("subscribe telemetry/video/<id>");

    let log = tempfile::NamedTempFile::new().expect("log file");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_host-capturer"));
    cmd.args([
        "--camera",
        &id,
        "--config",
        cfg_path.to_str().expect("cfg path utf8"),
        "--token",
        tok_path.to_str().expect("token path utf8"),
    ])
    .stdout(Stdio::from(log.as_file().try_clone().expect("clone log")))
    .stderr(Stdio::from(log.as_file().try_clone().expect("clone log")));
    bus_env.apply(&mut cmd);
    let mut child = cmd.spawn().expect("spawn host-capturer");

    let status = tokio::time::timeout(Duration::from_secs(10), stream.recv())
        .await
        .expect("status recv timeout")
        .expect("status frame");
    let parsed: serde_json::Value =
        serde_json::from_slice(status.payload()).expect("status payload JSON");
    assert_eq!(parsed["state"], "running");

    let (push_tok, push_vk) = token(Role::Pusher, "pusher-s2stat");
    let push_bus = FrameBus::attach("", &push_tok, &push_vk).expect("pusher attach");
    assert!(
        push_bus.subscribe(&FrameTopic::new("telemetry/stream/s0")).is_err(),
        "Pusher must not read telemetry/stream/*"
    );
    assert!(
        push_bus.subscribe(&FrameTopic::new(format!("telemetry/video/{id}"))).is_ok(),
        "Pusher can read telemetry/video/<id>"
    );

    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    let status = child.wait().expect("wait host-capturer");
    assert_eq!(status.code(), Some(0), "expected graceful exit 0");
}

/// PLAN §1.10 row #6: `wire.legacy_v0: false` publishes the v1 dialect only; the v0 topic stays silent.
#[tokio::test]
async fn v1_only_window_skips_v0_topic() {
    let bus_env = IsolatedBus::new();
    let id = format!("camv1{}", std::process::id());
    let dir = tempfile::tempdir().expect("tempdir");
    let cfg_path = dir.path().join("host.yaml");
    std::fs::write(
        &cfg_path,
        format!("sources:\n  - id: \"{id}\"\n    mode: \"generator\"\n    width: 640\n    height: 480\n    fps: 30\nwire:\n  legacy_v0: false\n"),
    )
    .expect("write host.yaml");

    let (tok, vk) = token(Role::Capture, "capture-camv1");
    let tok_path = dir.path().join("camv1.token");
    std::fs::write(&tok_path, TokenFile::encode(&tok, &vk)).expect("write token file");

    let (sub_tok, sub_vk) = token(Role::Recorder, "test-recorder-v1only");
    let bus = FrameBus::attach("", &sub_tok, &sub_vk).expect("subscriber attach");
    let v0_stream =
        bus.subscribe(&FrameTopic::new(format!("video/raw/{id}"))).expect("subscribe v0");
    let v1_stream =
        bus.subscribe(&FrameTopic::new(format!("video/raw/v1/{id}"))).expect("subscribe v1");

    let log = tempfile::NamedTempFile::new().expect("log file");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_host-capturer"));
    cmd.args([
        "--camera",
        &id,
        "--config",
        cfg_path.to_str().expect("cfg path utf8"),
        "--token",
        tok_path.to_str().expect("token path utf8"),
    ])
    .stdout(Stdio::from(log.reopen().expect("reopen log")))
    .stderr(Stdio::from(log.reopen().expect("reopen log")));
    bus_env.apply(&mut cmd);
    let mut child = cmd.spawn().expect("spawn host-capturer");

    let frame = tokio::time::timeout(Duration::from_secs(10), v1_stream.recv())
        .await
        .expect("v1 recv timeout - v1-only mode published nothing")
        .expect("v1 frame");
    assert_eq!(frame.meta().version, 1, "v1-only mode must still publish the v1 dialect");

    assert!(
        tokio::time::timeout(Duration::from_millis(800), v0_stream.recv()).await.is_err(),
        "legacy_v0=false must leave video/raw/<id> silent"
    );

    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    let status = child.wait().expect("wait host-capturer");
    assert_eq!(status.code(), Some(0), "expected graceful exit 0, got {status:?}");
}
