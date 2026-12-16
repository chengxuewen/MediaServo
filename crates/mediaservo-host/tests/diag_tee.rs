//! I-layer test #1 (ruling 46=A): tee write-back is byte-identical when no
//! line is dropped (sha256 over a real process's stderr file), and a broken
//! write-back target never blocks business logging (EPIPE-class fault).
//!
//! The child mode re-executes this same test binary with `--exact
//! tee_child_probe`, so the process under test runs the real
//! `mediaservo_host::init_logging` fd takeover instead of a mock.

#![cfg(target_os = "linux")]

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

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

fn payload() -> Vec<u8> {
    let mut p = Vec::new();
    for i in 0..200 {
        let line = format!("line-{i:04}-{}\n", "x".repeat(180));
        p.extend_from_slice(line.as_bytes());
    }
    p
}

fn wait_timeout(child: &mut std::process::Child, timeout: Duration) -> std::process::ExitStatus {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().expect("try_wait") {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("tee child did not finish within {timeout:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn spawn_child(mode: &str, stdout: Stdio, stderr: Stdio) -> std::process::Child {
    Command::new(std::env::current_exe().expect("current test exe"))
        .args(["--exact", "tee_child_probe", "--nocapture"])
        .env("DIAG_TEE_CHILD", "1")
        .env("DIAG_TEE_MODE", mode)
        .stdout(stdout)
        .stderr(stderr)
        .spawn()
        .expect("spawn tee child")
}

#[test]
fn tee_real_process_byte_identity_sha256() {
    if std::env::var_os("DIAG_TEE_CHILD").is_some() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let out_path = dir.path().join("stdout.log");
    let err_path = dir.path().join("stderr.log");
    let out_file = std::fs::File::create(&out_path).unwrap();
    let err_file = std::fs::File::create(&err_path).unwrap();

    let mut child = spawn_child("bytes", Stdio::from(out_file), Stdio::from(err_file));
    let status = wait_timeout(&mut child, Duration::from_secs(10));
    assert!(status.success(), "tee child failed: {status:?}");

    let got = std::fs::read(&err_path).expect("read stderr log");
    let expected = payload();
    assert_eq!(got.len(), expected.len(), "stderr byte count differs");
    assert_eq!(
        format!("{:x}", Sha256::digest(&got)),
        format!("{:x}", Sha256::digest(&expected)),
        "tee write-back must be byte-identical when nothing is dropped"
    );
    // stdout keeps the process's own tracing line through the same tee path.
    let out = std::fs::read_to_string(&out_path).expect("read stdout log");
    assert!(out.contains("host process starting"), "stdout write-back lost the log line: {out}");
}

/// S-4 / CC26: shared tee layer injects pid/instance_dir/ts_mono_ns into every log payload.
#[tokio::test]
async fn tee_bus_payload_carries_pid_instance_dir_and_ts_mono_ns() {
    if std::env::var_os("DIAG_TEE_CHILD").is_some() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let link_dir = dir.path().join("etc").join("link");
    std::fs::create_dir_all(&link_dir).unwrap();
    let token_path = link_dir.join("monitor.token");
    let (mon_tok, mon_vk) = token(Role::Monitor, &format!("monitor-fields-{}", std::process::id()));
    let (child_tok, child_vk) =
        token(Role::Monitor, &format!("tee-child-fields-{}", std::process::id()));
    std::fs::write(&token_path, TokenFile::encode(&child_tok, &child_vk)).unwrap();
    let role = format!("itest-tee-{}", std::process::id());
    let bus = FrameBus::attach("", &mon_tok, &mon_vk).expect("monitor attach");
    let topic = FrameTopic::new(format!("diag/log/{role}"));
    let stream = bus.subscribe(&topic).expect("subscribe diag/log/<role>");

    let mut child = Command::new(std::env::current_exe().expect("current test exe"))
        .args(["--exact", "tee_child_probe", "--nocapture"])
        .env("DIAG_TEE_CHILD", "1")
        .env("DIAG_TEE_MODE", "fields")
        .env("DIAG_TEE_ROLE", &role)
        .env("DIAG_TEE_TOKEN", &token_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn tee child");

    let frame = tokio::time::timeout(Duration::from_secs(10), stream.recv())
        .await
        .expect("tee log frame timeout")
        .expect("tee log frame");
    let root = std::path::absolute(dir.path()).unwrap();
    let payload: serde_json::Value =
        serde_json::from_slice(frame.payload()).expect("tee payload JSON");
    assert_eq!(payload["pid"], child.id(), "pid field must match the emitting process");
    assert_eq!(payload["instance_dir"], root.to_string_lossy().as_ref());
    assert!(payload["ts_mono_ns"].as_u64().is_some(), "ts_mono_ns must be numeric");
    assert_eq!(payload["role"], role.as_str());
    assert!(
        payload["line"].as_str().is_some_and(|l| l.contains("fields-probe-line")),
        "line missing: {payload}"
    );
    let status = wait_timeout(&mut child, Duration::from_secs(10));
    assert!(status.success(), "tee child failed: {status:?}");
}

#[test]
fn tee_fault_writeback_keeps_business_logging_fast() {
    if std::env::var_os("DIAG_TEE_CHILD").is_some() {
        return;
    }
    let mut child = spawn_child("fault", Stdio::null(), Stdio::piped());
    // Close the original stderr pipe immediately: tee write-back gets EPIPE
    // and must drop+count while the business writes stay non-blocking.
    drop(child.stderr.take());
    let status = wait_timeout(&mut child, Duration::from_secs(10));
    assert!(status.success(), "fault child failed (latency/drop assertions): {status:?}");
}

/// Child mode entry. Without DIAG_TEE_CHILD=1 this is a no-op so a normal
/// `cargo test` parent run passes this test immediately.
#[test]
fn tee_child_probe() {
    if std::env::var_os("DIAG_TEE_CHILD").is_none() {
        return;
    }
    let mode = std::env::var("DIAG_TEE_MODE").unwrap_or_default();
    let role = std::env::var("DIAG_TEE_ROLE").unwrap_or_else(|_| "itest-tee".into());
    let tee = mediaservo_host::init_logging(&role).expect("tee must install on unix");
    match mode.as_str() {
        "fields" => {
            if let Ok(tok) = std::env::var("DIAG_TEE_TOKEN") {
                mediaservo_host::attach_log_bus(
                    Some(&tee),
                    Some(std::path::Path::new(&tok)),
                    &role,
                );
            }
            std::io::stderr().write_all(b"fields-probe-line\n").expect("write fields probe line");
            std::io::stderr().flush().ok();
            let waited = wait_until_cond(Duration::from_secs(5), || {
                tee.stats().lines.load(std::sync::atomic::Ordering::Relaxed) >= 1
            });
            assert!(waited, "tee did not divert the fields probe line");
            std::thread::sleep(Duration::from_millis(200));
        }
        "bytes" => {
            let data = payload();
            let expected_lines = data.iter().filter(|b| **b == b'\n').count() as u64;
            std::io::stderr().write_all(&data).expect("write stderr payload");
            std::io::stderr().flush().ok();
            let waited = wait_until_cond(Duration::from_secs(5), || {
                tee.stats().lines.load(std::sync::atomic::Ordering::Relaxed) >= expected_lines
            });
            assert!(waited, "tee did not divert all payload lines");
            assert_eq!(
                tee.stats().dropped_bytes.load(std::sync::atomic::Ordering::Relaxed),
                0,
                "healthy tee must not drop bytes"
            );
            // Give the write-back side a brief moment to finish its last write.
            std::thread::sleep(Duration::from_millis(100));
        }
        "fault" => {
            let started = Instant::now();
            let line = format!("{}\n", "y".repeat(120));
            for _ in 0..2000 {
                std::io::stderr().write_all(line.as_bytes()).expect("business stderr write");
            }
            let elapsed = started.elapsed();
            let waited = wait_until_cond(Duration::from_secs(5), || {
                tee.stats().dropped_bytes.load(std::sync::atomic::Ordering::Relaxed) > 0
            });
            assert!(waited, "EPIPE write-back failure was not counted as dropped bytes");
            assert!(
                elapsed < Duration::from_secs(3),
                "business logging must stay fast under tee write-back failure (took {elapsed:?})"
            );
        }
        other => panic!("unknown DIAG_TEE_MODE {other:?}"),
    }
}

fn wait_until_cond<F: FnMut() -> bool>(timeout: Duration, mut f: F) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if f() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
