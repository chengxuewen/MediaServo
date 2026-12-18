//! Phase 5 black-box safety/performance tests for the host-diag Foxglove bridge
//! (full lane: spawns real host-diag + WebSocket clients; never imports the
//! bin-private bridge module).
//!
//! Covers: direct host-diag invalid-config status + recording continues; bind
//! failure fail-open; disabled no listener; IPv6 loopback bind when supported;
//! slow unreading client does not stall slice recording and a healthy client
//! still receives live messages.

use std::fs::File;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;

fn host_diag_bin() -> &'static str {
    env!("CARGO_BIN_EXE_host-diag")
}

fn free_loopback_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind probe");
    l.local_addr().expect("probe addr").port()
}

fn spawn_host_diag(config: &Path, log_path: &Path) -> Proc {
    let out = File::create(log_path).expect("create log");
    let err = out.try_clone().expect("clone log");
    let child = Command::new(host_diag_bin())
        .arg("--config")
        .arg(config)
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn()
        .expect("spawn host-diag");
    Proc(Some(child))
}

struct Proc(Option<Child>);

impl Proc {
    fn is_alive(&mut self) -> bool {
        self.0.as_mut().is_some_and(|c| c.try_wait().expect("try_wait").is_none())
    }

    fn terminate(&mut self) -> ExitStatus {
        let mut child = self.0.take().expect("child present");
        unsafe {
            libc::kill(child.id() as i32, libc::SIGTERM);
        }
        child.wait().expect("wait host-diag")
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            unsafe {
                libc::kill(child.id() as i32, libc::SIGTERM);
            }
            let _ = child.wait();
        }
    }
}

fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn wait_for_log(path: &Path, needle: &str, timeout: Duration) -> String {
    let deadline = Instant::now() + timeout;
    loop {
        let text = read_text(path);
        if text.contains(needle) {
            return text;
        }
        if Instant::now() >= deadline {
            panic!("log needle {needle:?} not seen within {timeout:?}; log:\n{text}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn write_config(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).expect("write config");
    path
}

fn bridge_config(
    out_dir: &Path,
    enabled: bool,
    bind_host: &str,
    port: u16,
    slice_secs: u64,
) -> String {
    format!(
        "diag:\n  enabled: true\n  out_dir: {}\n  slice_duration_secs: {slice_secs}\n  slice_size_bytes: 1048576\n  runtime:\n    sample_interval_secs: 1\n  foxglove_bridge:\n    enabled: {enabled}\n    bind_host: \"{bind_host}\"\n    port: {port}\n",
        out_dir.display()
    )
}

fn closed_slices(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().and_then(|e| e.to_str()) == Some("mcap")
                        && p.metadata().map(|m| m.len() > 0).unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

#[test]
fn invalid_bridge_config_keeps_recording_and_marks_failed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let inst = dir.path().join("inst");
    std::fs::create_dir_all(inst.join("etc")).expect("etc dir");
    let port = free_loopback_port();
    let cfg = write_config(
        &inst.join("etc"),
        "host.yaml",
        &bridge_config(&inst.join("run").join("diag"), true, "localhost", port, 1),
    );
    let log = dir.path().join("diag.log");
    let mut proc = spawn_host_diag(&cfg, &log);
    let text =
        wait_for_log(&log, "foxglove_bridge=failed: invalid config", Duration::from_secs(10));
    let events: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    assert!(
        events.iter().any(|v| {
            v["level"] == "ERROR"
                && (v["fields"]["field"] == "diag.foxglove_bridge"
                    || v["fields"]["message"]
                        .as_str()
                        .is_some_and(|m| m.contains("diag.foxglove_bridge")))
        }),
        "field-level ERROR missing: {text}"
    );
    assert!(proc.is_alive(), "host-diag must keep recording after invalid bridge config");
    let out_dir = inst.join("run").join("diag");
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
    assert!(has_recording, "recording must continue with the fallback config");
    let status = proc.terminate();
    assert_eq!(status.code(), Some(0), "SIGTERM shutdown should exit 0");
}

#[test]
fn bind_failure_fails_open_and_recording_continues() {
    let dir = tempfile::tempdir().expect("tempdir");
    let listener = TcpListener::bind("127.0.0.1:0").expect("occupy port");
    let port = listener.local_addr().expect("addr").port();
    let out_dir = dir.path().join("diag");
    let cfg =
        write_config(dir.path(), "host.yaml", &bridge_config(&out_dir, true, "127.0.0.1", port, 1));
    let log = dir.path().join("diag.log");
    let mut proc = spawn_host_diag(&cfg, &log);
    let text = wait_for_log(&log, "foxglove_bridge=failed:", Duration::from_secs(10));
    assert!(text.contains("foxglove bridge start failed"), "log: {text}");
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline && closed_slices(&out_dir).is_empty() {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        !closed_slices(&out_dir).is_empty(),
        "recording must produce slices despite bind failure; log: {}",
        read_text(&log)
    );
    assert!(proc.is_alive(), "fail-open must keep host-diag alive");
    let status = proc.terminate();
    assert_eq!(status.code(), Some(0));
    drop(listener);
}

#[test]
fn disabled_config_binds_no_listener() {
    let dir = tempfile::tempdir().expect("tempdir");
    let port = free_loopback_port();
    let out_dir = dir.path().join("diag");
    let cfg = write_config(
        dir.path(),
        "host.yaml",
        &bridge_config(&out_dir, false, "127.0.0.1", port, 5),
    );
    let log = dir.path().join("diag.log");
    let mut proc = spawn_host_diag(&cfg, &log);
    wait_for_log(&log, "foxglove_bridge=disabled", Duration::from_secs(10));
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    assert!(
        TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err(),
        "disabled bridge must not bind port {port}"
    );
    assert!(proc.is_alive());
    let status = proc.terminate();
    assert_eq!(status.code(), Some(0));
}

#[test]
fn ipv6_loopback_binds_when_supported() {
    let Ok(probe) = TcpListener::bind("[::1]:0") else {
        eprintln!("SKIP: IPv6 loopback unavailable on this host");
        return;
    };
    let port = probe.local_addr().expect("v6 addr").port();
    drop(probe);
    let dir = tempfile::tempdir().expect("tempdir");
    let out_dir = dir.path().join("diag");
    let cfg = write_config(dir.path(), "host.yaml", &bridge_config(&out_dir, true, "::1", port, 5));
    let log = dir.path().join("diag.log");
    let mut proc = spawn_host_diag(&cfg, &log);
    wait_for_log(&log, &format!("foxglove_bridge=ws://[::1]:{port}"), Duration::from_secs(10));
    assert!(
        TcpStream::connect(("::1", port)).is_ok(),
        "IPv6 loopback listener must accept connections"
    );
    let status = proc.terminate();
    assert_eq!(status.code(), Some(0));
}

async fn connect_ws(
    addr: SocketAddr,
) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
    let mut req = format!("ws://{addr}/").into_client_request().expect("request");
    req.headers_mut().insert("Sec-WebSocket-Protocol", HeaderValue::from_static("foxglove.sdk.v1"));
    let (ws, _resp) = tokio_tungstenite::connect_async(req).await.expect("ws connect");
    ws
}

async fn read_advertise(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> Vec<Value> {
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("advertise timeout")
            .expect("stream ended")
            .expect("ws error");
        if let Message::Text(text) = msg {
            let value: Value = serde_json::from_str(text.as_str()).expect("json");
            if value.get("op").and_then(Value::as_str) == Some("advertise") {
                return value["channels"].as_array().expect("channels").clone();
            }
        }
    }
}

#[tokio::test]
async fn slow_unreading_client_does_not_block_slices_or_healthy_client() {
    let dir = tempfile::tempdir().expect("tempdir");
    let port = free_loopback_port();
    let out_dir = dir.path().join("diag");
    let slice_secs = 2u64;
    let cfg = write_config(
        dir.path(),
        "host.yaml",
        &bridge_config(&out_dir, true, "127.0.0.1", port, slice_secs),
    );
    let log = dir.path().join("diag.log");
    let mut proc = spawn_host_diag(&cfg, &log);
    wait_for_log(&log, &format!("foxglove_bridge=ws://127.0.0.1:{port}"), Duration::from_secs(10));
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

    // Slow client: complete handshake, subscribe to everything, then never read.
    let mut slow = connect_ws(addr).await;
    let advertise = read_advertise(&mut slow).await;
    let subs: Vec<Value> = advertise
        .iter()
        .enumerate()
        .map(|(i, ch)| serde_json::json!({"id": i + 1, "channelId": ch["id"]}))
        .collect();
    slow.send(Message::Text(
        serde_json::json!({"op": "subscribe", "subscriptions": subs}).to_string().into(),
    ))
    .await
    .expect("subscribe slow");

    // Wait for >=2 closed slices and measure each close interval (tolerance
    // slice_duration + 4s; expected ~2s per slice).
    let start = Instant::now();
    let mut last_count = closed_slices(&out_dir).len();
    let mut intervals = Vec::new();
    let mut last_mark = start;
    let tolerance = Duration::from_secs(slice_secs + 4);
    while intervals.len() < 2 {
        assert!(
            start.elapsed() < tolerance * 3,
            "slices stalled with slow client; log:\n{}",
            read_text(&log)
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
        let count = closed_slices(&out_dir).len();
        if count > last_count {
            let now = Instant::now();
            let delta = now.duration_since(last_mark);
            assert!(
                delta <= tolerance,
                "slice close interval {delta:?} exceeded tolerance {tolerance:?} (slow client)\nlog:\n{}",
                read_text(&log)
            );
            intervals.push(delta);
            last_mark = now;
            last_count = count;
        }
        assert!(proc.is_alive(), "host-diag crashed under slow client");
    }
    eprintln!("measured slice close intervals with slow client: {intervals:?}");

    // Healthy client still receives fresh /diag/system samples.
    let mut healthy = connect_ws(addr).await;
    let advertise2 = read_advertise(&mut healthy).await;
    let system_id = advertise2
        .iter()
        .find(|c| c["topic"].as_str() == Some("/diag/system"))
        .and_then(|c| c["id"].as_u64())
        .expect("system channel advertised");
    healthy
        .send(Message::Text(
            serde_json::json!({
                "op": "subscribe",
                "subscriptions": [{"id": 1, "channelId": system_id}],
            })
            .to_string()
            .into(),
        ))
        .await
        .expect("subscribe healthy");
    let mut got_system = false;
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        let msg = tokio::time::timeout(Duration::from_secs(3), healthy.next()).await;
        let Ok(Some(Ok(msg))) = msg else { continue };
        if let Message::Binary(bytes) = msg {
            let payload: Value = serde_json::from_slice(&bytes[13..]).expect("system json");
            assert!(payload.get("cpu_percent").is_some(), "unexpected payload: {payload}");
            got_system = true;
            break;
        }
    }
    assert!(got_system, "healthy client received no live system message");
    assert!(proc.is_alive());
    let status = proc.terminate();
    assert_eq!(status.code(), Some(0), "shutdown should exit 0");
    let text = read_text(&log);
    assert!(!text.contains("password=") && !text.contains("token="), "credentials leaked: {text}");
    drop(healthy);
    drop(slow);
}
