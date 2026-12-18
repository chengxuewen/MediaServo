//! Server-diag I-layer integration: real server-diag process + real FrameBus
//! publisher -> closed mcap with /diag/system, /diag/sfu, /diag/audit and the
//! aggregated foxglove.Log /diag/log channel.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Process-wide isolated iceoryx2 workdir (PIT-346): temporary project-local
/// `config/iceoryx2.toml` with distinct root-path/prefix, never the live root.
fn isolated_bus_workdir() -> &'static std::path::Path {
    static WORK: OnceLock<tempfile::TempDir> = OnceLock::new();
    WORK.get_or_init(|| {
        let tmp = tempfile::tempdir().expect("isolated bus tempdir");
        let cfg_dir = tmp.path().join("config");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        let iox = tmp.path().join("iox2");
        std::fs::write(
            cfg_dir.join("iceoryx2.toml"),
            format!("[global]\nroot-path = \"{}\"\nprefix = \"iox2srvdiag_\"\n", iox.display()),
        )
        .unwrap();
        std::env::set_current_dir(tmp.path()).expect("chdir isolated bus workdir");
        tmp
    })
    .path()
}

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
    let work = isolated_bus_workdir();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::create_dir_all(root.join("etc")).unwrap();
    std::fs::write(
        root.join("etc/server.yaml"),
        "listen: {host: 127.0.0.1, port: 19876}\nroom_capacity: 10\nrate_limit: 100\ndiag:\n  enabled: true\n  out_dir: \"run/diag\"\n  slice_duration_secs: 2\n  slice_size_bytes: 1048576\n  quota_bytes: 16777216\n  floor_bytes: 1048576\n  retention_secs: 3600\n  lock_budget_bytes: 1048576\n  runtime:\n    log_level: info\n    log_debug_ttl: 300\n    sample_interval_secs: 1\n    janitor_max_bytes: 1048576\n    janitor_max_generations: 3\n    janitor_period_secs: 5\n",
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
        .current_dir(work)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::inherit())
        .spawn()
        .expect("spawn server-diag");

    // publish a few frames after the subscriber has attached; repeat once so
    // a slow subscriber attach cannot race the first frame.
    std::thread::sleep(Duration::from_millis(400));
    let pubs: [(&str, &str); 4] = [
        ("telemetry/server/rooms", r#"{"ts_ms":1,"rooms":[{"id":"r1","peers":1}]}"#),
        ("telemetry/server/sfu", r#"{"ts_ms":1,"streams":[]}"#),
        ("telemetry/server/audit", r#"{"kind":"auth_failure","peer_id":"p1","reason":"test"}"#),
        ("diag/log/server", r#"{"role":"server","stream":"out","line":"hello"}"#),
    ];
    for round in 0..2usize {
        for (i, (topic, payload)) in pubs.iter().enumerate() {
            let meta = FrameMeta {
                seq: (round * pubs.len() + i) as u64,
                format: FrameMeta::FORMAT_JSON,
                ..Default::default()
            };
            let _ = bus.publish(&FrameTopic::new(topic.to_string()), payload.as_bytes(), &meta);
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    let out_dir = root.join("run/diag");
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
    signal_term_and_wait(&mut child);
    let slice = slice.expect("server-diag must close a slice");
    let file = std::fs::File::open(&slice).unwrap();
    let mut topics = std::collections::HashSet::new();
    let mut log_schema = None;
    let mut log_payloads = Vec::new();
    for msg in mcap::io::MessageReader::new(std::io::BufReader::new(file)) {
        let msg = msg.expect("mcap message readable");
        topics.insert(msg.channel.topic.clone());
        if msg.channel.topic == "/diag/log" {
            if let Some(schema) = &msg.channel.schema {
                log_schema = Some((schema.name.clone(), schema.encoding.clone()));
            }
            let value: serde_json::Value = serde_json::from_slice(&msg.data).unwrap();
            log_payloads.push(value);
        }
    }
    assert!(topics.contains("/diag/system"), "topics: {topics:?}");
    assert!(topics.contains("/diag/sfu"), "topics: {topics:?}");
    assert!(topics.contains("/diag/audit"), "topics: {topics:?}");
    assert!(topics.contains("/diag/log"), "topics: {topics:?}");
    assert!(!topics.contains("/diag/log/server"), "topics: {topics:?}");
    assert!(topics.contains("/diag/rooms"), "topics: {topics:?}");
    assert_eq!(log_schema, Some(("foxglove.Log".to_string(), "jsonschema".to_string())));
    let hello = log_payloads
        .iter()
        .find(|value| value["message"] == "hello")
        .expect("server log line recorded");
    assert_eq!(hello["name"], "server");
    assert_eq!(hello["kind"], "text");
    assert_eq!(hello["level"], 0);
    assert_eq!(hello["file"], "");
    assert_eq!(hello["line"], 0);
    assert!(hello["timestamp"]["sec"].is_u64() && hello["timestamp"]["nsec"].is_u64());
}

fn write_server_config(root: &std::path::Path, slice_secs: u64) {
    std::fs::create_dir_all(root.join("etc")).unwrap();
    std::fs::write(
        root.join("etc/server.yaml"),
        format!(
            "listen: {{host: 127.0.0.1, port: 19876}}\nroom_capacity: 10\nrate_limit: 100\ndiag:\n  enabled: true\n  out_dir: \"run/diag\"\n  slice_duration_secs: {slice_secs}\n  slice_size_bytes: 1048576\n  quota_bytes: 16777216\n  floor_bytes: 1048576\n  retention_secs: 3600\n  lock_budget_bytes: 1048576\n  runtime:\n    log_level: info\n    log_debug_ttl: 300\n    sample_interval_secs: 1\n    janitor_max_bytes: 1048576\n    janitor_max_generations: 3\n    janitor_period_secs: 5\n    fsync_interval_secs: 1\n"
        ),
    )
    .unwrap();
}

fn signal_term_and_wait(child: &mut std::process::Child) {
    let _ = std::process::Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Ok(Some(_)) = child.try_wait() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn write_crashed_tmp(path: &std::path::Path) {
    use std::io::Write as _;
    let file =
        std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(path).unwrap();
    let mut w = mcap::WriteOptions::new()
        .chunk_size(Some(4096))
        .compression(Some(mcap::Compression::Lz4))
        .create(std::io::BufWriter::new(file))
        .unwrap();
    let ch = w.add_channel(0, "/diag/system", "json", &Default::default()).unwrap();
    for i in 0..2u64 {
        w.write_to_known_channel(
            &mcap::records::MessageHeader {
                channel_id: ch,
                sequence: i as u32,
                log_time: i + 1,
                publish_time: i + 1,
            },
            b"{}",
        )
        .unwrap();
    }
    w.flush().unwrap();
    let mut inner = w.into_inner();
    inner.flush().unwrap();
}

#[test]
fn server_diag_startup_recovers_and_quarantines_stale_temps() {
    let work = isolated_bus_workdir();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write_server_config(root, 60);
    let out_dir = root.join("run/diag");
    std::fs::create_dir_all(&out_dir).unwrap();
    let good = out_dir.join("stale-000001.mcap.tmp");
    write_crashed_tmp(&good);
    let bad = out_dir.join("broken.mcap.tmp");
    std::fs::write(&bad, b"not an mcap").unwrap();
    let log_path = root.join("run/diag.log");
    let out = std::fs::File::create(&log_path).unwrap();
    let err = out.try_clone().unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_server-diag"))
        .args(["run", "--config", root.join("etc/server.yaml").to_str().unwrap()])
        .current_dir(work)
        .stdout(std::process::Stdio::from(out))
        .stderr(std::process::Stdio::from(err))
        .spawn()
        .expect("spawn server-diag");

    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline
        && !(out_dir.join("stale-000001.mcap").exists()
            && out_dir.join("quarantine/broken.mcap.tmp").exists())
    {
        std::thread::sleep(Duration::from_millis(100));
    }
    signal_term_and_wait(&mut child);
    assert!(!good.exists(), "recovered tmp must be consumed");
    assert!(!bad.exists(), "unrecoverable tmp must move to quarantine");
    assert!(out_dir.join("quarantine/broken.mcap.tmp").exists());
    let recovered = out_dir.join("stale-000001.mcap");
    assert!(
        recovered.exists(),
        "recovered mcap missing; log: {}",
        std::fs::read_to_string(&log_path).unwrap_or_default()
    );
    let file = std::fs::File::open(&recovered).unwrap();
    let count =
        mcap::io::MessageReader::new(std::io::BufReader::new(file)).filter(Result::is_ok).count();
    assert_eq!(count, 2, "recovered slice must preserve messages");
    let log_text = std::fs::read_to_string(&log_path).unwrap_or_default();
    assert!(log_text.contains("startup recovery recovered=1 quarantined=1"), "log: {log_text}");
}

#[test]
fn server_diag_sigterm_closes_current_slice_and_exits_cleanly() {
    let work = isolated_bus_workdir();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write_server_config(root, 60);
    let log_path = root.join("run/diag-term.log");
    std::fs::create_dir_all(root.join("run")).unwrap();
    let out = std::fs::File::create(&log_path).unwrap();
    let err = out.try_clone().unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_server-diag"))
        .args(["run", "--config", root.join("etc/server.yaml").to_str().unwrap()])
        .current_dir(work)
        .stdout(std::process::Stdio::from(out))
        .stderr(std::process::Stdio::from(err))
        .spawn()
        .expect("spawn server-diag");
    let out_dir = root.join("run/diag");
    let deadline = Instant::now() + Duration::from_secs(8);
    let has_tmp = || {
        std::fs::read_dir(&out_dir).ok().is_some_and(|rd| {
            rd.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".mcap.tmp"))
        })
    };
    while Instant::now() < deadline && !has_tmp() {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        has_tmp(),
        "server-diag never opened a slice; log: {}",
        std::fs::read_to_string(&log_path).unwrap_or_default()
    );
    std::thread::sleep(Duration::from_millis(1500));
    let _ = std::process::Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
    let deadline = Instant::now() + Duration::from_secs(2);
    let status = loop {
        if let Ok(Some(s)) = child.try_wait() {
            break Some(s);
        }
        if Instant::now() >= deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(
        status.is_some_and(|s| s.success()),
        "server-diag must exit 0 after SIGTERM: {status:?}; log: {}",
        std::fs::read_to_string(&log_path).unwrap_or_default()
    );
    assert!(!has_tmp(), "SIGTERM must close current .tmp slice");
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&out_dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("mcap"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "closed slice missing");
    let total: usize = files
        .iter()
        .map(|p| {
            let f = std::fs::File::open(p).unwrap();
            mcap::io::MessageReader::new(std::io::BufReader::new(f)).filter(Result::is_ok).count()
        })
        .sum();
    assert!(total > 0, "closed slice must carry readable messages");
    let log_text = std::fs::read_to_string(&log_path).unwrap_or_default();
    assert!(log_text.contains("shutdown requested"), "log: {log_text}");
}

#[test]
fn server_diag_bad_bridge_config_keeps_recording_and_marks_failed() {
    let work = isolated_bus_workdir();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::create_dir_all(root.join("etc")).unwrap();
    let cfg_path = root.join("etc/server.yaml");
    let cfg = format!(
        "listen: {{host: 127.0.0.1, port: 19876}}\nroom_capacity: 10\nrate_limit: 100\ndiag:\n  enabled: true\n  out_dir: \"run/diag\"\n  slice_duration_secs: 1\n  slice_size_bytes: 1048576\n  quota_bytes: 16777216\n  floor_bytes: 1048576\n  retention_secs: 3600\n  lock_budget_bytes: 1048576\n  foxglove_bridge:\n    enabled: true\n    bind_host: [1, 2]\n    port: 8765\n  runtime:\n    log_level: info\n    sample_interval_secs: 1\n    janitor_max_bytes: 1048576\n    janitor_max_generations: 3\n    janitor_period_secs: 5\n    fsync_interval_secs: 1\n"
    );
    std::fs::write(&cfg_path, cfg).unwrap();
    let log_path = root.join("run/diag-bad-bridge.log");
    std::fs::create_dir_all(root.join("run")).unwrap();
    let out = std::fs::File::create(&log_path).unwrap();
    let err = out.try_clone().unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_server-diag"))
        .args(["run", "--config", cfg_path.to_str().unwrap()])
        .current_dir(work)
        .stdout(std::process::Stdio::from(out))
        .stderr(std::process::Stdio::from(err))
        .spawn()
        .expect("spawn server-diag");
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut log_text = String::new();
    while Instant::now() < deadline {
        log_text = std::fs::read_to_string(&log_path).unwrap_or_default();
        if log_text.contains("foxglove_bridge=failed: invalid config") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        log_text.contains("foxglove_bridge=failed: invalid config"),
        "invalid bridge status missing; log: {log_text}"
    );
    let out_dir = root.join("run/diag");
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut has_recording = false;
    while Instant::now() < deadline {
        if let Ok(rd) = std::fs::read_dir(&out_dir)
            && rd.flatten().any(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.ends_with(".mcap") || name.ends_with(".mcap.tmp")
            })
        {
            has_recording = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(has_recording, "recording must continue after bad bridge config; log: {log_text}");
    let status = {
        let _ =
            std::process::Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Ok(Some(s)) = child.try_wait() {
                break Some(s);
            }
            if Instant::now() >= deadline {
                break None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    assert!(status.is_some_and(|s| s.success()), "SIGTERM exit: {status:?}; log: {log_text}");
}

#[test]
fn server_diag_other_static_error_still_refuses_start() {
    let work = isolated_bus_workdir();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::create_dir_all(root.join("etc")).unwrap();
    let cfg_path = root.join("etc/server.yaml");
    std::fs::write(
        &cfg_path,
        "listen: {host: 127.0.0.1, port: 19876}\ndiag:\n  enabled: true\n  out_dir: \"run/diag\"\n  mysterious_key: 1\n",
    )
    .unwrap();
    let log_path = root.join("run/static-error.log");
    std::fs::create_dir_all(root.join("run")).unwrap();
    let out = std::fs::File::create(&log_path).unwrap();
    let err = out.try_clone().unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_server-diag"))
        .args(["run", "--config", cfg_path.to_str().unwrap()])
        .current_dir(work)
        .stdout(std::process::Stdio::from(out))
        .stderr(std::process::Stdio::from(err))
        .spawn()
        .expect("spawn server-diag");
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Ok(Some(s)) = child.try_wait() {
            break Some(s);
        }
        if Instant::now() >= deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.is_some(), "invalid config must refuse to stay running");
    assert!(!status.unwrap().success(), "invalid config must exit non-zero");
    let log_text = std::fs::read_to_string(&log_path).unwrap_or_default();
    assert!(
        log_text.contains("mysterious_key") || log_text.contains("YAML parse error"),
        "log: {log_text}"
    );
}
