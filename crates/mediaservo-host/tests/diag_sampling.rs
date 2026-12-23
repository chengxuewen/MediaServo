//! I-layer test for O47 sampling wiring (steps ①–③), Linux-only:
//! - metadata + attachment written into real slices (io_semantics, topology,
//!   redacted host.yaml snapshot without the raw PSK);
//! - `/diag/process` snapshots from the real process sampler;
//! - `/diag/media/stream` + `/diag/rtp` samples from a real FrameBus telemetry
//!   `telemetry/stream/<id>` publisher;
//! - `/diag/media/source` samples from a real `telemetry/video/<id>` publisher.

#![cfg(target_os = "linux")]

mod diag_common;

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use diag_common::wait_until;
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameMeta, FrameTopic,
    NodeAcl, NodeId, Role,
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

fn closed_slices(dir: &std::path::Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            n.ends_with(".mcap") && !n.ends_with(".tmp")
        })
        .collect();
    v.sort();
    v
}

fn all_messages(dir: &std::path::Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for p in closed_slices(dir) {
        for (topic, data) in diag_common::read_recoverable_messages(&p) {
            out.push((topic, String::from_utf8_lossy(&data).into_owned()));
        }
    }
    out
}

fn publisher_for(role: Role, tag: &str) -> FrameBus {
    let node = format!("itest-sampling-{tag}-{}", std::process::id());
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new(&node), role);
    let token = CapabilityToken::sign(&acl, 3600, &sk).unwrap();
    FrameBus::attach("", &token, &vk).expect("telemetry publisher attach")
}

fn publisher() -> FrameBus {
    publisher_for(Role::Recorder, "stream")
}

fn publish_source_status(bus: &FrameBus, cam_id: &str) {
    let payload = serde_json::json!({
        "state": "running",
        "reason": null,
        "message": "capture frames flowing",
    })
    .to_string();
    bus.publish(
        &FrameTopic::new(mediaservo_link::catalog::telemetry_video(cam_id)),
        payload.as_bytes(),
        &FrameMeta { format: FrameMeta::FORMAT_JSON, ts_mono_ns: 1, ..Default::default() },
    )
    .expect("publish source status");
}

fn publish_telemetry(bus: &FrameBus, stream_id: &str, bytes_sent: u64, frames_encoded: u32) {
    let payload = serde_json::json!({
        "bytes_sent": bytes_sent,
        "frames_encoded": frames_encoded,
        "frame_width": 1280,
        "frame_height": 720,
        "codec": "h264",
        "avg_encode_ms": 3.0,
        "encoder_implementation": "OpenH264",
        "fps": 30.0,
        "ssrc": 7,
        "packets_sent": 90,
        "rtt_ms": 12.5,
    })
    .to_string();
    bus.publish(
        &FrameTopic::new(mediaservo_link::catalog::telemetry_stream(stream_id)),
        payload.as_bytes(),
        &FrameMeta { format: FrameMeta::FORMAT_JSON, ts_mono_ns: 1, ..Default::default() },
    )
    .expect("publish telemetry");
}

fn has_closed_slice_with(dir: &std::path::Path, topic: &str, needle: &str) -> bool {
    all_messages(dir).into_iter().any(|(t, d)| t == topic && d.contains(needle))
}

#[test]
fn metadata_process_media_rtp_samples_land_in_real_slices() {
    let tmp = tempfile::tempdir().unwrap();
    let inst = tmp.path().join("inst");
    std::fs::create_dir_all(inst.join("etc")).unwrap();
    std::fs::create_dir_all(inst.join("run")).unwrap();
    let config = inst.join("etc/host.yaml");
    let pid = std::process::id();
    let cam_id = format!("cam{pid}");
    let stream_id = format!("s{pid}");
    std::fs::write(
        &config,
        format!("sources:\n  - id: {cam_id}\nstreams:\n  - id: {stream_id}\n    source: {cam_id}\nsignaling:\n  psk: \"topsecret-psk\"\n  server_url: \"ws://example/ws\"\ndiag:\n  out_dir: run/diag\n  slice_duration_secs: 4\n  slice_size_bytes: 1048576\n  runtime:\n    log_level: info\n    sample_interval_secs: 4\n    janitor_max_bytes: 1048576\n    janitor_max_generations: 3\n    janitor_period_secs: 30\n"),
    )
    .unwrap();

    // Isolated FrameBus namespace so stale global services (old wire attrs) cannot affect this test.
    let bus_root = inst.join("iox2");
    std::fs::create_dir_all(&bus_root).unwrap();
    let bus_prefix = format!("diagtest{}", std::process::id());
    // SAFETY: this test binary has a single test; the child inherits the environment.
    unsafe {
        std::env::set_var("MEDIASERVO_FRAMEBUS_ROOT", &bus_root);
        std::env::set_var("MEDIASERVO_FRAMEBUS_PREFIX", &bus_prefix);
    }

    let log_path = inst.join("run/diag-sampling.log");
    let out = std::fs::File::create(&log_path).unwrap();
    let err = out.try_clone().unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_host-diag"))
        .arg("--config")
        .arg(&config)
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn()
        .expect("spawn host-diag");
    let _guard = ChildGuard(child);
    let out_dir = inst.join("run/diag");
    assert!(wait_until(Duration::from_secs(10), || out_dir.exists()));

    let bus = publisher();
    let source_bus = publisher_for(Role::Capture, "source");
    // Give host-diag time to attach, then deliver two telemetry samples inside the same 2s slice
    // so the bitrate delta is computed.
    std::thread::sleep(Duration::from_millis(1200));
    publish_source_status(&source_bus, &cam_id);
    for i in 1..=10u64 {
        publish_telemetry(&bus, &stream_id, 500 * i, 15 * i as u32);
        std::thread::sleep(Duration::from_millis(150));
    }

    assert!(
        wait_until(Duration::from_secs(12), || has_closed_slice_with(
            &out_dir,
            "/diag/media/stream",
            &stream_id
        )),
        "no closed slice with /diag/media/stream sample; log: {}",
        std::fs::read_to_string(&log_path).unwrap_or_default()
    );
    assert!(
        wait_until(Duration::from_secs(12), || has_closed_slice_with(
            &out_dir,
            "/diag/media/source",
            &cam_id
        )),
        "no closed slice with /diag/media/source sample; log: {}",
        std::fs::read_to_string(&log_path).unwrap_or_default()
    );
    assert!(
        wait_until(Duration::from_secs(6), || {
            has_closed_slice_with(&out_dir, "/diag/process", "external_top")
        }),
        "no closed slice with /diag/process snapshot; log: {}",
        std::fs::read_to_string(&log_path).unwrap_or_default()
    );

    // ③ media/stream + media/source + rtp content
    let msgs = all_messages(&out_dir);
    let media: Vec<serde_json::Value> = msgs
        .iter()
        .filter(|(t, _)| t == "/diag/media/stream")
        .filter_map(|(_, d)| serde_json::from_str(d).ok())
        .collect();
    assert!(
        media.iter().any(|m| m["stream"] == stream_id.as_str()),
        "media sample missing stream: {media:?}"
    );
    assert!(media.iter().any(|m| m["fps"].as_f64() == Some(30.0)));
    assert!(
        media.iter().any(|m| m["bps"].as_f64().unwrap_or(0.0) > 0.0),
        "bitrate delta should become >0 on the second telemetry sample: {media:?}"
    );
    assert!(
        media.iter().all(|m| m["fps_1dp"].is_number()
            && m["bps_mbps"].is_number()
            && m["bytes_sent_mib"].is_number()),
        "numeric display companions missing on /diag/media/stream: {media:?}"
    );
    let source: Vec<serde_json::Value> = msgs
        .iter()
        .filter(|(t, _)| t == "/diag/media/source")
        .filter_map(|(_, d)| serde_json::from_str(d).ok())
        .collect();
    assert!(
        source.iter().any(|m| m["source"] == cam_id.as_str() && m["state"] == "running"),
        "media source sample missing {cam_id}/running: {source:?}"
    );
    assert!(source.iter().any(|m| m["ts_wall"].is_number()));
    assert!(
        msgs.iter().all(|(t, _)| t != "/diag/media"),
        "legacy /diag/media channel must not be written"
    );

    // One slice per window: self-sampled system/gpu/process and log/media
    // telemetry must share the same MCAP file (no `-log-` sibling).
    assert!(
        closed_slices(&out_dir).iter().all(|p| !p.to_string_lossy().contains("-log-")),
        "host-diag must not emit a separate -log- mcap"
    );
    let unified = closed_slices(&out_dir).iter().any(|p| {
        let topics: std::collections::HashSet<String> =
            diag_common::read_recoverable_messages(p).into_iter().map(|(t, _)| t).collect();
        topics.contains("/diag/system") && topics.contains("/diag/media/stream")
    });
    assert!(unified, "system and media/stream samples must share one slice");
    let rtp: Vec<serde_json::Value> = msgs
        .iter()
        .filter(|(t, _)| t == "/diag/rtp")
        .filter_map(|(_, d)| serde_json::from_str(d).ok())
        .collect();
    assert!(rtp.iter().any(|r| r["stream"] == stream_id.as_str()), "rtp sample missing: {rtp:?}");
    assert!(rtp.iter().any(|r| r["rtt_ms"].as_f64() == Some(12.5)));
    assert!(rtp.iter().any(|r| r["ssrc"].as_u64() == Some(7)));
    assert!(rtp.iter().any(|r| r["packets_sent"].as_u64() == Some(90)));

    // ② process snapshots in self-sampled slices
    let proc: Vec<serde_json::Value> = msgs
        .iter()
        .filter(|(t, _)| t == "/diag/process")
        .filter_map(|(_, d)| serde_json::from_str(d).ok())
        .collect();
    assert!(!proc.is_empty(), "no /diag/process snapshot in closed slices");
    assert!(proc[0]["external_top"].as_array().is_some(), "external_top missing: {}", proc[0]);
    if let Some(entry) = proc[0]["external_top"].as_array().and_then(|items| items.first()) {
        assert!(
            entry["rss_mib"].is_number()
                && entry["virtual_mib"].is_number()
                && entry["cpu_percent_1dp"].is_number(),
            "numeric display companions missing on /diag/process item: {entry}"
        );
    }
    let system: Vec<serde_json::Value> = msgs
        .iter()
        .filter(|(t, _)| t == "/diag/system")
        .filter_map(|(_, d)| serde_json::from_str(d).ok())
        .collect();
    assert!(
        system.iter().any(|s| s["cpu_percent_1dp"].is_number()
            && s["mem_used_gib"].is_number()
            && s["mem_total_gib"].is_number()
            && s["swap_used_gib"].is_number()),
        "numeric display companions missing on /diag/system: {system:?}"
    );

    // ① metadata + redacted attachment in every closed slice
    let mut saw_metadata = false;
    for p in closed_slices(&out_dir) {
        let bytes = std::fs::read(&p).unwrap();
        let Some(summary) = mcap::read::Summary::read(&bytes).unwrap() else { continue };
        if let Some(md_index) = summary.metadata_indexes.first() {
            let md = mcap::read::metadata(&bytes, md_index).unwrap();
            if md.name == mediaservo_diag::metadata::HOST_METADATA_NAME {
                saw_metadata = true;
                assert_eq!(
                    md.metadata.get("io_semantics").map(String::as_str),
                    Some(mediaservo_diag::metadata::io_semantics())
                );
                assert!(md.metadata.get("topology").unwrap().contains(&stream_id));
                let wire = md.metadata.get("wire_contract").expect("wire_contract metadata");
                assert!(wire.contains("video.msf1.packed"), "wire_contract: {wire}");
                assert!(
                    summary.attachment_indexes.iter().any(|ai| {
                        let att = mcap::read::attachment(&bytes, ai).unwrap();
                        let text = String::from_utf8_lossy(&att.data);
                        att.name == mediaservo_diag::metadata::CONFIG_ATTACHMENT_NAME
                            && text.contains("redacted:sha256:")
                            && text.contains(&cam_id)
                            && !text.contains("topsecret-psk")
                    }),
                    "redacted host.yaml attachment missing/leaked in {}",
                    p.display()
                );
            }
        }
    }
    assert!(saw_metadata, "no slice carried diag.host metadata");
}
