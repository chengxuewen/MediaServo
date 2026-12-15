//! Server-diag I-layer integration: real server-diag process + real FrameBus
//! publisher -> closed mcap with /diag/system, /diag/sfu, /diag/audit and
//! /diag/log/server channels.

use std::time::{Duration, Instant};

use ed25519_dalek::pkcs8::{EncodePrivateKey, EncodePublicKey};
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameMeta, FrameTopic,
    NodeAcl, NodeId, Role, TokenFile,
};

fn test_token() -> Vec<u8> {
    let mut csprng = rand_core::OsRng;
    let signing = ed25519_dalek::SigningKey::generate(&mut csprng);
    let pem = signing.to_pkcs8_pem(pkcs8::LineEnding::LF).unwrap();
    let pub_pem = signing.verifying_key().to_public_key_pem(pkcs8::LineEnding::LF).unwrap();
    let acl = NodeAcl::for_role(NodeId::new("server"), Role::Server);
    let token = CapabilityToken::sign_with_wire_versions(
        &acl,
        3600,
        &Ed25519SigningKey::from_pem(pem.as_bytes()),
        vec![0, 1],
    )
    .unwrap();
    TokenFile::encode(&token, &Ed25519VerifyingKey::from_pem(pub_pem.as_bytes()))
}

#[test]
fn server_diag_records_bus_topics_into_readable_slice() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::create_dir_all(root.join("etc")).unwrap();
    std::fs::write(
        root.join("etc/server.yaml"),
        "listen: {host: 127.0.0.1, port: 19876}\nroom_capacity: 10\nrate_limit: 100\ndiag:\n  enabled: true\n  out_dir: \"var/diag\"\n  slice_duration_secs: 2\n  slice_size_bytes: 1048576\n  quota_bytes: 16777216\n  floor_bytes: 1048576\n  retention_secs: 3600\n  lock_budget_bytes: 1048576\n",
    )
    .unwrap();
    std::fs::write(
        root.join("etc/diag.runtime.yaml"),
        mediaservo_diag::config::runtime_yaml_template(),
    )
    .unwrap();
    let token_bytes = test_token();
    let (vk, token) = TokenFile::decode(&token_bytes).unwrap();
    let bus = FrameBus::attach("", &token, &vk).unwrap();
    let bin = env!("CARGO_BIN_EXE_server-diag");
    let mut child = std::process::Command::new(bin)
        .arg("run")
        .arg("--config")
        .arg(root.join("etc/server.yaml"))
        .arg("--runtime")
        .arg(root.join("etc/diag.runtime.yaml"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::inherit())
        .spawn()
        .expect("spawn server-diag");

    // publish a few frames after the subscriber has attached
    std::thread::sleep(Duration::from_millis(400));
    let pubs: [(&str, &str); 4] = [
        ("telemetry/server/rooms", r#"{"ts_ms":1,"rooms":[{"id":"r1","peers":1}]}"#),
        ("telemetry/server/sfu", r#"{"ts_ms":1,"streams":[]}"#),
        ("telemetry/server/audit", r#"{"kind":"auth_failure","peer_id":"p1","reason":"test"}"#),
        ("diag/log/server", r#"{"role":"server","stream":"out","line":"hello"}"#),
    ];
    for (i, (topic, payload)) in pubs.iter().enumerate() {
        let meta =
            FrameMeta { seq: i as u64, format: FrameMeta::FORMAT_JSON, ..Default::default() };
        let _ = bus.publish(&FrameTopic::new(topic.to_string()), payload.as_bytes(), &meta);
        std::thread::sleep(Duration::from_millis(80));
    }

    let out_dir = root.join("var/diag");
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut slice = None;
    while Instant::now() < deadline {
        if let Ok(rd) = std::fs::read_dir(&out_dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) == Some("mcap") {
                    slice = Some(p);
                    break;
                }
            }
        }
        if slice.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    let slice = slice.expect("server-diag must close a slice");
    let file = std::fs::File::open(&slice).unwrap();
    let mut topics = std::collections::HashSet::new();
    for msg in mcap::io::MessageReader::new(std::io::BufReader::new(file)) {
        let msg = msg.expect("mcap message readable");
        topics.insert(msg.channel.topic.clone());
    }
    assert!(topics.contains("/diag/system"), "topics: {topics:?}");
    assert!(topics.contains("/diag/sfu"), "topics: {topics:?}");
    assert!(topics.contains("/diag/audit"), "topics: {topics:?}");
    assert!(topics.contains("/diag/log/server"), "topics: {topics:?}");
    assert!(topics.contains("/diag/rooms"), "topics: {topics:?}");
}
