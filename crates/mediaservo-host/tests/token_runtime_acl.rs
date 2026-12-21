//! Runtime ACL-denied fast-fail tests for host-streamer / host-capturer.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, NodeAcl, NodeId, Role, TokenFile,
};
use pkcs8::{DecodePrivateKey, EncodePublicKey};

fn host_init_bin() -> &'static str {
    env!("CARGO_BIN_EXE_mediaservo-host")
}

fn write_legacy_token(root: &Path, rel: &str, acl: NodeAcl, ttl: u64) {
    let pem = std::fs::read(root.join("etc/link/signing.pem")).expect("signing.pem");
    let sk = Ed25519SigningKey::from_pem(&pem);
    let dalek = ed25519_dalek::SigningKey::from_pkcs8_pem(&String::from_utf8_lossy(&pem))
        .expect("pkcs8 key");
    let token = CapabilityToken::sign_with_wire_versions(&acl, ttl, &sk, vec![0, 1]).unwrap();
    let vk_pem = dalek.verifying_key().to_public_key_pem(pkcs8::LineEnding::LF).unwrap();
    let vk = Ed25519VerifyingKey::from_pem(vk_pem.as_bytes());
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&path, TokenFile::encode(&token, &vk)).unwrap();
}

fn run_with_timeout(mut cmd: Command, timeout: Duration) -> (Option<i32>, String, bool) {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child: Child = cmd.spawn().expect("spawn child");
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().expect("try_wait") {
            let mut out = String::new();
            if let Some(mut s) = child.stdout.take() {
                let _ = s.read_to_string(&mut out);
            }
            if let Some(mut s) = child.stderr.take() {
                let _ = s.read_to_string(&mut out);
            }
            return (status.code(), out, false);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let mut out = String::new();
            if let Some(mut s) = child.stdout.take() {
                let _ = s.read_to_string(&mut out);
            }
            if let Some(mut s) = child.stderr.take() {
                let _ = s.read_to_string(&mut out);
            }
            return (None, out, true);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn stale_token_exits_fast_with_actionable_error() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let init =
        Command::new(host_init_bin()).arg("init").arg(root).output().expect("spawn host init");
    assert!(init.status.success(), "init failed: {}", String::from_utf8_lossy(&init.stderr));
    let cfg_path = root.join("etc/host.yaml");
    std::fs::write(
        &cfg_path,
        "sources:\n  - id: \"cam0\"\n    mode: \"generator\"\nstreams:\n  - id: \"cam0\"\n    source: \"cam0\"\n",
    )
    .unwrap();

    let mut pusher = NodeAcl::for_role(NodeId::new("host-streamer-cam0"), Role::Pusher);
    pusher.publish_allow = vec!["camera/cam0".into()];
    pusher.subscribe_allow = vec!["camera/cam0".into(), "vision/cam0".into()];
    let stream_token = root.join("etc/link/old-stream.token");
    write_legacy_token(root, "etc/link/old-stream.token", pusher, 3600);

    let mut capture = NodeAcl::for_role(NodeId::new("host-capturer-cam0"), Role::Capture);
    capture.publish_allow = vec!["camera/cam0".into()];
    let capture_token = root.join("etc/link/old-cam.token");
    write_legacy_token(root, "etc/link/old-cam.token", capture, 3600);

    let bus_root = root.join("framebus-root");
    std::fs::create_dir_all(&bus_root).unwrap();
    let prefix = format!("acl-test-{}", std::process::id());

    let mut streamer = Command::new(env!("CARGO_BIN_EXE_host-streamer"));
    streamer
        .args([
            "--stream",
            "cam0",
            "--gateway",
            "ws://127.0.0.1:1/ws",
            "--config",
            cfg_path.to_str().unwrap(),
            "--token",
            stream_token.to_str().unwrap(),
            "--publish-mode",
            "always",
        ])
        .env("MEDIASERVO_FRAMEBUS_ROOT", &bus_root)
        .env("MEDIASERVO_FRAMEBUS_PREFIX", &prefix);
    let (code, text, timed_out) = run_with_timeout(streamer, Duration::from_secs(8));
    assert!(!timed_out, "streamer must exit fast on ACL denial, not hang:\n{text}");
    assert_ne!(code, Some(0), "streamer must exit non-zero on ACL denial:\n{text}");
    assert!(text.contains("token renew"), "streamer missing repair hint:\n{text}");

    let mut capturer = Command::new(env!("CARGO_BIN_EXE_host-capturer"));
    capturer
        .args([
            "--camera",
            "cam0",
            "--config",
            cfg_path.to_str().unwrap(),
            "--token",
            capture_token.to_str().unwrap(),
        ])
        .env("MEDIASERVO_FRAMEBUS_ROOT", &bus_root)
        .env("MEDIASERVO_FRAMEBUS_PREFIX", format!("{prefix}-cap"));
    let (code, text, timed_out) = run_with_timeout(capturer, Duration::from_secs(8));
    assert!(!timed_out, "capturer must exit fast on ACL denial, not hang:\n{text}");
    assert_ne!(code, Some(0), "capturer must exit non-zero on ACL denial:\n{text}");
    assert!(text.contains("token renew"), "capturer missing repair hint:\n{text}");
}
