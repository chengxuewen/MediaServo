//! I-layer test #4 (ruling 46=A): runtime-config hot reload on a real
//! host-diag process with a real FrameBus publisher and real mcap slices:
//! - effective reload: DEBUG lines start entering the slice after switching
//!   `log_level: info` -> `debug` (no restart, same pid);
//! - invalid reload keeps the old value (DEBUG still admitted) and increments
//!   the rejected counter;
//! - next valid reload reports `rejected=1`.
//!
//! Linux-only.

#![cfg(target_os = "linux")]

mod diag_common;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use diag_common::{read_all_messages, wait_until};
use mediaservo_diag::bus_sink::FrameBusSink;
use mediaservo_diag::tee::LineSink;
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, NodeAcl, NodeId, Role,
};

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn write_atomic(path: &Path, content: &str) {
    let tmp = path.with_extension("yaml.tmp");
    std::fs::write(&tmp, content).unwrap();
    std::fs::rename(&tmp, path).unwrap();
}

fn all_slice_text(dir: &Path) -> String {
    let mut text = String::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            if name.ends_with(".mcap") && !name.ends_with(".tmp") {
                for (_topic, data) in read_all_messages(&p) {
                    text.push_str(&String::from_utf8_lossy(&data));
                    text.push('\n');
                }
            }
        }
    }
    text
}

fn publisher() -> FrameBusSink {
    let role = format!("itest-reload-{}", std::process::id());
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new(&role), Role::Pusher);
    let token = CapabilityToken::sign(&acl, 3600, &sk).unwrap();
    let bus = FrameBus::attach("", &token, &vk).expect("publisher attach");
    FrameBusSink::new(Arc::new(bus), "agent")
}

/// Publish the marker repeatedly for a fixed window (used to prove the INFO
/// level gate drops delivered frames even while slices roll over).
fn publish_marker_for(sink: &mut FrameBusSink, marker: &str, window: Duration) {
    let line = format!("{{\"level\":\"DEBUG\",\"marker\":\"{marker}\"}}");
    let deadline = Instant::now() + window;
    while Instant::now() < deadline {
        sink.accept(line.as_bytes());
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Publish repeatedly until the marker shows up in a closed slice. A fixed
/// short burst can land entirely before the next slice's subscriber attaches
/// or right across a slice boundary; retrying spans both without weakening
/// the assertion (the marker still has to be written into a real slice).
fn publish_until_marker(
    sink: &mut FrameBusSink,
    out_dir: &Path,
    marker: &str,
    timeout: Duration,
) -> bool {
    let line = format!("{{\"level\":\"DEBUG\",\"marker\":\"{marker}\"}}");
    let deadline = Instant::now() + timeout;
    loop {
        sink.accept(line.as_bytes());
        if all_slice_text(out_dir).contains(marker) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn wait_reload_logged(log_path: &Path, timeout: Duration) -> bool {
    wait_until(timeout, || {
        std::fs::read_to_string(log_path).unwrap_or_default().contains("runtime config reloaded")
    })
}

#[test]
fn runtime_hot_reload_effective_invalid_kept_and_pid_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let inst = tmp.path().join("inst");
    std::fs::create_dir_all(inst.join("etc")).unwrap();
    let config = inst.join("etc/host.yaml");
    let write_host = |runtime_yaml: &str| {
        let text = format!(
            "sources:\n  - id: cam0\nstreams:\n  - id: s0\n    source: cam0\ndiag:\n  out_dir: run/diag\n  slice_duration_secs: 2\n  slice_size_bytes: 1048576\n  runtime:\n{runtime_yaml}"
        );
        write_atomic(&config, &text);
    };
    write_host(
        "    log_level: info\n    sample_interval_secs: 1\n    janitor_max_bytes: 1048576\n    janitor_max_generations: 3\n    janitor_period_secs: 30\n",
    );

    let log_path = inst.join("run/diag-hot.log");
    std::fs::create_dir_all(inst.join("run")).unwrap();
    let out = std::fs::File::create(&log_path).unwrap();
    let err = out.try_clone().unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_host-diag"))
        .arg("--config")
        .arg(&config)
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn()
        .expect("spawn host-diag");
    let pid = child.id();
    let mut guard = ChildGuard(child);
    let out_dir = inst.join("run/diag");
    assert!(
        wait_until(Duration::from_secs(10), || out_dir.exists()),
        "host-diag never created out_dir"
    );

    let mut sink = publisher();

    // 1) INFO level: DEBUG marker must stay out of the mcap slices.
    publish_marker_for(&mut sink, "dbg-before-reload", Duration::from_millis(2500));
    assert!(
        !all_slice_text(&out_dir).contains("dbg-before-reload"),
        "DEBUG line entered at info level"
    );

    // 2) Hot reload to DEBUG (same pid): marker now enters closed slices.
    write_host(
        "    log_level: debug\n    log_debug_ttl: 300\n    sample_interval_secs: 1\n    janitor_max_bytes: 1048576\n    janitor_max_generations: 3\n    janitor_period_secs: 30\n",
    );
    assert!(
        wait_reload_logged(&log_path, Duration::from_secs(5)),
        "valid reload was not logged; log: {}",
        std::fs::read_to_string(&log_path).unwrap_or_default()
    );
    assert!(guard.0.try_wait().unwrap().is_none(), "process exited on valid reload");
    assert_eq!(guard.0.id(), pid);
    assert!(
        publish_until_marker(&mut sink, &out_dir, "dbg-after-reload", Duration::from_secs(8)),
        "DEBUG line did not enter after hot reload to debug; log: {}",
        std::fs::read_to_string(&log_path).unwrap_or_default()
    );

    // 3) Invalid reload keeps the old (debug) value and counts a rejection.
    write_host(
        "    log_level: nope\n    sample_interval_secs: 1\n    janitor_max_bytes: 1048576\n    janitor_max_generations: 3\n    janitor_period_secs: 30\n",
    );
    std::thread::sleep(Duration::from_millis(1500));
    // Leave the invalid file in place for at least one 1s poll tick so the
    // next accepted reload's rejected counter must observe it.
    std::thread::sleep(Duration::from_millis(1500));
    assert!(guard.0.try_wait().unwrap().is_none(), "process exited on invalid reload");
    assert_eq!(guard.0.id(), pid, "pid must not change on runtime reload");
    assert!(
        publish_until_marker(&mut sink, &out_dir, "dbg-after-invalid", Duration::from_secs(8)),
        "invalid reload must keep the previous debug level"
    );

    // 4) Next valid reload prints a non-zero rejected counter (observable
    // rejected reload count; ruling 2=A counts each rejected content change
    // once, so the invalid file above contributes exactly one rejection).
    write_host(
        "    log_level: info\n    sample_interval_secs: 1\n    janitor_max_bytes: 1048576\n    janitor_max_generations: 3\n    janitor_period_secs: 30\n",
    );
    let saw_rejected = wait_until(Duration::from_secs(5), || {
        last_rejected(&std::fs::read_to_string(&log_path).unwrap_or_default())
            .is_some_and(|n| n > 0)
    });
    let log_text = std::fs::read_to_string(&log_path).unwrap_or_default();
    assert!(saw_rejected, "valid reload after an invalid one must report rejected>0: {log_text}");
    assert!(guard.0.try_wait().unwrap().is_none(), "process exited after reload cycle");
    assert_eq!(guard.0.id(), pid, "pid unchanged across all reloads");
}

fn last_rejected(text: &str) -> Option<u32> {
    let i = text.rfind("rejected=")?;
    let digits: String =
        text[i + "rejected=".len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}
