//! Task E1: topology monitor e2e - closed loop with real data sources.
//!
//! (1) start/kill an oxmgr process -> the snapshot's actual state changes + the diff shows a mismatch (process level);
//! (2) publish on FrameBus -> collect()'s actual_topics see it (discovered actual, publisher level).
//!
//! Requires: the oxmgr CLI (PATH or ~/.local/bin, daemon auto-spawned) + the iceoryx2 runtime.
//! Prerequisite (C25): `rm -rf /tmp/iceoryx2 /dev/shm/iox2_*`.
//! Skipped when oxmgr is unavailable (the remaining tests run in CI without a daemon).

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use mediaservo_host::monitor::topology::{Mismatch, OxmgrClient, TopologyMonitor, diff};
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameMeta, FrameTopic,
    NodeAcl, NodeId, Role,
};

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

/// Look up oxmgr on PATH, falling back to ~/.local/bin (same logic as find_oxmgr in topology.rs).
fn oxmgr_bin() -> Option<PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let cand = dir.join("oxmgr");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let fallback =
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".local/bin/oxmgr");
    fallback.is_file().then_some(fallback)
}

/// Cleanup guard for oxmgr-managed processes (removed even when an assertion fails).
struct OxCleanup(PathBuf, String);
impl Drop for OxCleanup {
    fn drop(&mut self) {
        let _ = Command::new(&self.0).args(["delete", &self.1]).output();
    }
}

#[test]
fn oxmgr_process_lifecycle_reflected_in_snapshot() {
    let Some(bin) = oxmgr_bin() else {
        eprintln!("oxmgr unavailable, skipping");
        return;
    };
    let name = format!("e1-topo-{}", std::process::id());

    let out = Command::new(&bin)
        .args(["start", "--name", &name, "sleep 300"])
        .output()
        .expect("oxmgr start executes");
    assert!(out.status.success(), "oxmgr start failed: {}", String::from_utf8_lossy(&out.stderr));
    let _guard = OxCleanup(bin.clone(), name.clone());

    // Wait until registered as running (small window between oxmgr registration and process spawn)
    let ox = OxmgrClient::with_bin(bin.clone());
    let mut procs = vec![];
    for _ in 0..50 {
        procs = ox.list().unwrap_or_default();
        if procs.iter().any(|p| p.name == name && p.status == "running") {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        procs.iter().any(|p| p.name == name && p.status == "running"),
        "should be running after start: {procs:#?}"
    );

    // Snapshot: actual state contains the process -> no mismatch
    let monitor = TopologyMonitor::new_with_grace(String::new(), Duration::ZERO);
    let snap = monitor.collect();
    assert!(snap.actual_processes.iter().any(|p| p.name == name && p.status == "running"));
    assert!(diff(std::slice::from_ref(&name), &[], &snap.actual_processes, &[]).is_empty());

    // Kill -> actual state misses it -> mismatch appears (grace=0 takes effect immediately)
    let out = Command::new(&bin).args(["stop", &name]).output().expect("oxmgr stop executes");
    assert!(out.status.success(), "oxmgr stop failed: {}", String::from_utf8_lossy(&out.stderr));
    for _ in 0..50 {
        procs = ox.list().unwrap_or_default();
        if !procs.iter().any(|p| p.name == name && p.status == "running") {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let snap = monitor.collect();
    assert!(
        diff(std::slice::from_ref(&name), &[], &snap.actual_processes, &[])
            .contains(&Mismatch::ProcessMissing { name: name.clone() }),
        "after stop the process should be reported missing: {snap:#?}"
    );
}

#[tokio::test]
async fn publisher_discovery_visible_in_snapshot() {
    // Real publisher -> collect()'s actual_topics should show it (discovered-actual closed loop)
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new("capture-e1e2"), Role::Capture);
    let tok = CapabilityToken::sign(&acl, 3600, &sk).unwrap();
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let topic = FrameTopic::new(format!("video/raw/e1e2/{}/raw", std::process::id()));
    let payload = vec![1u8; 12];
    let ext = mediaservo_link::frame_v1::ext_for_packed_i420(4, 2, payload.len()).unwrap();
    let meta =
        FrameMeta { seq: 1, width: 4, height: 2, format: 1, version: 1, ..Default::default() };
    bus.publish_segments(&topic, &[&ext, &payload], &meta).unwrap();

    let monitor = TopologyMonitor::new_with_grace(String::new(), Duration::ZERO);
    let snap = monitor.collect();
    assert!(
        snap.actual_topics.iter().any(|t| t == &topic),
        "the publisher topic should appear in the snapshot's actual_topics: {snap:#?}"
    );
    bus.close().unwrap();
}

fn token_for(role: Role, node: &str) -> (CapabilityToken, Ed25519VerifyingKey) {
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new(node), role);
    (CapabilityToken::sign(&acl, 3600, &sk).unwrap(), vk)
}

#[tokio::test]
async fn probe_reports_publisher_truth_and_degrades_without_bus() {
    let pid = std::process::id();
    let cam = format!("probe{pid}");
    let host_toml = format!("sources:\n  - id: \"{cam}\"\n    mode: \"generator\"\n    fps: 30\n");
    let topic = FrameTopic::new(mediaservo_link::catalog::video_raw(&cam));

    // Subscriber-only service must not mask a missing publisher.
    let (sub_tok, sub_vk) = token_for(Role::Processor, &format!("sub-{pid}"));
    let sub_bus = FrameBus::attach("", &sub_tok, &sub_vk).unwrap();
    let _sub_stream = sub_bus.subscribe(&topic).unwrap();

    let (probe_tok, probe_vk) = token_for(Role::Monitor, &format!("probe-{pid}"));
    let probe_bus = std::sync::Arc::new(FrameBus::attach("", &probe_tok, &probe_vk).unwrap());
    let monitor = TopologyMonitor::new_with_grace(host_toml.clone(), Duration::ZERO)
        .with_probe_bus(Some(probe_bus.clone()));
    let snap = monitor.collect();
    assert!(
        snap.mismatches.contains(&Mismatch::PublisherMissing { topic: topic.as_str().into() }),
        "subscriber-only must report PublisherMissing: {snap:#?}"
    );
    assert!(
        !snap.mismatches.iter().any(|m| matches!(m, Mismatch::ProbeUnavailable { .. })),
        "probe bus was attached: {snap:#?}"
    );

    // A real publisher makes the probe report Publishers(1).
    let (pub_tok, pub_vk) = token_for(Role::Capture, &format!("pub-{pid}"));
    let pub_bus = FrameBus::attach("", &pub_tok, &pub_vk).unwrap();
    let payload = vec![0x11u8; 12];
    let ext = mediaservo_link::frame_v1::ext_for_packed_i420(4, 2, payload.len()).unwrap();
    let meta =
        FrameMeta { seq: 1, width: 4, height: 2, format: 1, version: 1, ..Default::default() };
    pub_bus.publish_segments(&topic, &[&ext, &payload], &meta).unwrap();
    let snap2 = monitor.collect();
    assert!(
        !snap2
            .mismatches
            .iter()
            .any(|m| matches!(m, Mismatch::PublisherMissing { topic: t } if t == topic.as_str())),
        "publisher present: {snap2:#?}"
    );

    // Without a probe bus: degrade to ProbeUnavailable, never a false PublisherMissing.
    let degraded = TopologyMonitor::new_with_grace(host_toml, Duration::ZERO);
    let snap3 = degraded.collect();
    assert!(
        snap3.mismatches.iter().any(|m| matches!(m, Mismatch::ProbeUnavailable { .. })),
        "expected ProbeUnavailable: {snap3:#?}"
    );
    assert!(
        !snap3.mismatches.iter().any(|m| matches!(m, Mismatch::PublisherMissing { .. })),
        "degraded probe must not report PublisherMissing: {snap3:#?}"
    );
    pub_bus.close().unwrap();
    sub_bus.close().unwrap();
    drop(monitor);
    if let Ok(bus) = std::sync::Arc::try_unwrap(probe_bus) {
        let _ = bus.close();
    }
}
