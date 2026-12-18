//! T6 real-process on-demand acceptance (host-agent gateway + capturer + host-streamer + PullSession):
//! parses real `ON_DEMAND_STATE` stderr JSON and real `/api/admin/sfu/stats` HTTP fields, verifies
//! the gen0 initial snapshot dormant ack through the gateway, first non-black frame, and idle zero-RTP
//! over `ON_DEMAND_LIVE_IDLE_SECS` (120s Full / 600s soak).
#![cfg(target_os = "linux")]

#[path = "../../mediaservo-field/tests/support/mod.rs"]
mod support;

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

use mediaservo_field::{PullConfig, PullSession};
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, NodeAcl, NodeId, Role, TokenFile,
};
use support::*;

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

struct KillOnDrop(Vec<u32>);
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        for pid in &self.0 {
            unsafe {
                libc::kill(*pid as i32, libc::SIGKILL);
            }
        }
    }
}

fn token(role: Role, node_id: &str) -> (CapabilityToken, Ed25519VerifyingKey) {
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new(node_id), role);
    (CapabilityToken::sign(&acl, 3600, &sk).unwrap(), vk)
}

fn read_log(file: &tempfile::NamedTempFile) -> String {
    let mut out = String::new();
    file.reopen().expect("reopen log").read_to_string(&mut out).expect("read log");
    out
}

fn wait_for(log: &tempfile::NamedTempFile, needle: &str, secs: u64) {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    while std::time::Instant::now() < deadline {
        if read_log(log).contains(needle) {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    panic!("needle {needle:?} not seen, log:\n{}", read_log(log));
}

fn latest_state(log: &tempfile::NamedTempFile) -> Option<serde_json::Value> {
    read_log(log)
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix("ON_DEMAND_STATE "))
        .and_then(|j| serde_json::from_str(j).ok())
}

fn wait_state_field(
    log: &tempfile::NamedTempFile,
    field: &str,
    expected: &str,
    secs: u64,
) -> serde_json::Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(v) = latest_state(log)
            && v.get(field).and_then(|x| x.as_str()) == Some(expected)
            && v.get("producer_id").and_then(|x| x.as_str()).is_some_and(|s| !s.is_empty())
        {
            return v;
        }
        if std::time::Instant::now() >= deadline {
            panic!("state {field}={expected} not reached; latest={:?}", latest_state(log));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn free_local_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind probe");
    l.local_addr().expect("probe addr").port()
}

fn ws_port() -> u16 {
    ws_url()
        .trim_start_matches("ws://")
        .trim_end_matches("/ws")
        .split(':')
        .nth(1)
        .unwrap_or("9800")
        .parse::<u16>()
        .unwrap_or(9800)
}

fn http_request(
    port: u16,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&str>,
) -> serde_json::Value {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("http connect");
    let body = body.unwrap_or("");
    let mut req =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    if !body.is_empty() {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    req.push_str("\r\n");
    req.push_str(body);
    stream.write_all(req.as_bytes()).expect("http write");
    let mut buf = String::new();
    stream.read_to_string(&mut buf).expect("http read");
    let body = buf.split("\r\n\r\n").nth(1).unwrap_or("{}");
    serde_json::from_str(body).unwrap_or_else(|e| panic!("http json parse ({path}): {e}: {body}"))
}

fn admin_login() -> String {
    let v = http_request(
        ws_port(),
        "POST",
        "/api/auth/login",
        None,
        Some(r#"{"username":"admin","password":"admin123"}"#),
    );
    v.get("token").and_then(|t| t.as_str()).expect("login token").to_string()
}

fn admin_stats(producer_id: &str, token: &str) -> serde_json::Value {
    http_request(
        ws_port(),
        "GET",
        &format!("/api/admin/sfu/stats?producer_id={producer_id}"),
        Some(token),
        None,
    )
}

async fn fetch_stats(producer_id: &str, token: &str) -> serde_json::Value {
    let pid = producer_id.to_string();
    let tok = token.to_string();
    tokio::task::spawn_blocking(move || admin_stats(&pid, &tok)).await.expect("stats task")
}

async fn wait_consume_recv_us(producer_id: &str, token: &str, previous: i64) -> i64 {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let v = fetch_stats(producer_id, token).await;
        let cur = v.get("consume_recv_us").and_then(|x| x.as_i64()).unwrap_or(0);
        if cur > previous {
            return cur;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("consume_recv_us did not advance past {previous}: {v}");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let idx = (((sorted.len() as f64 - 1.0) * p).round() as usize).min(sorted.len() - 1);
    sorted[idx]
}

async fn wait_keyframe_stats(pull: &PullSession, what: &str) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some((decoded, keyframes)) = receiver_decoded_counts(pull)
            && decoded >= 1
            && keyframes >= 1
        {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("{what}: W3C stats did not show keyFramesDecoded>=1");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn recovery_round(
    room: &str,
    producer_id: &str,
    admin_token: &str,
    str_log: &tempfile::NamedTempFile,
    prev_consume_us: i64,
    label: &str,
) -> (f64, f64, i64) {
    let (mut pull, _events, cfg): (PullSession, _, PullConfig) = pull_connect(room).await;
    let mut frames = tokio::time::timeout(CONNECT_TIMEOUT, pull.subscribe(&cfg, producer_id))
        .await
        .expect("subscribe timeout")
        .expect("subscribe");
    let consume_recv_us = wait_consume_recv_us(producer_id, admin_token, prev_consume_us).await;
    let frame = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Some(f) = frames.recv().await {
                return f;
            }
        }
    })
    .await
    .expect("first frame timeout");
    let latency_us = frame.ts_us.saturating_sub(consume_recv_us);
    let first_frame_ms = latency_us as f64 / 1000.0;
    assert!(
        latency_us > 0 && latency_us <= 1_000_000,
        "{label}: first frame latency {first_frame_ms:.1}ms (ts_us={}, consume_recv_us={consume_recv_us}) must be within 1000ms",
        frame.ts_us
    );
    assert!(
        luma_non_black(&frame.data, frame.width, frame.height),
        "{label}: first frame must be non-black"
    );
    wait_keyframe_stats(&pull, label).await;

    let host_deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let (host_demand_us, host_idr_us) = loop {
        if let Some(v) = latest_state(str_log)
            && v.get("publish_state").and_then(|x| x.as_str()) == Some("streaming")
        {
            assert_eq!(v["producer_id"], producer_id, "{label}: producer_id changed");
            assert_eq!(v["pc_created_count"], 1, "{label}: PC recreated");
            if let (Some(d), Some(i)) = (
                v.get("demand_recv_ts_us").and_then(|x| x.as_i64()),
                v.get("first_idr_ts_us").and_then(|x| x.as_i64()),
            ) && i >= d
            {
                break (d, i);
            }
        }
        if tokio::time::Instant::now() >= host_deadline {
            panic!(
                "{label}: host did not report streaming with demand_recv_ts_us/first_idr_ts_us: {:?}",
                latest_state(str_log)
            );
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let host_cmd_to_idr_ms = (host_idr_us - host_demand_us) as f64 / 1000.0;

    let sustain_start = tokio::time::Instant::now();
    let mut last_ts = frame.ts_us;
    let mut count = 1u32;
    while sustain_start.elapsed() < Duration::from_secs(2) {
        let next = tokio::time::timeout(Duration::from_secs(5), frames.recv())
            .await
            .expect("sustained frame timeout")
            .expect("frame channel closed");
        assert!(next.ts_us >= last_ts, "{label}: timestamps must be monotonic");
        last_ts = next.ts_us;
        count += 1;
    }
    assert!(count >= 10, "{label}: expected sustained frames for 2s, got {count}");
    pull.close().await.expect("close pull");

    wait_state_field(str_log, "publish_state", "dormant", 15);
    let dormant_deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let v = fetch_stats(producer_id, admin_token).await;
        if v.get("demand_observed_state").and_then(|x| x.as_str()) == Some("dormant")
            && v.get("dormant_ack_ts_us").and_then(|x| x.as_i64()).is_some()
        {
            break;
        }
        if tokio::time::Instant::now() >= dormant_deadline {
            panic!("{label}: did not return to dormant: {v}");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    (first_frame_ms, host_cmd_to_idr_ms, consume_recv_us)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_streamer_on_demand_live_stats_and_idle() {
    let idle_secs: u64 =
        std::env::var("ON_DEMAND_LIVE_IDLE_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(10);
    let url = ws_url();
    let room = "vehicle";
    let dir = tempfile::tempdir().expect("tempdir");
    let pid = std::process::id();
    let stream_id = format!("s{pid}-live");
    let cfg_path = dir.path().join("host.yaml");
    std::fs::write(
        &cfg_path,
        format!(
            "sources:\n  - id: \"cam0\"\n    mode: \"generator\"\n    fps: 30\nstreams:\n  - id: \"{stream_id}\"\n    source: \"cam0\"\n    codec: \"vp8\"\n    publish_mode: \"on_demand\"\n"
        ),
    )
    .expect("write host.yaml");
    let (cap_tok, cap_vk) = token(Role::Capture, &format!("capture-{pid}-live"));
    let cap_path = dir.path().join("cam0.token");
    std::fs::write(&cap_path, TokenFile::encode(&cap_tok, &cap_vk)).unwrap();
    let (str_tok, str_vk) = token(Role::Recorder, &format!("streamer-{pid}-live"));
    let str_path = dir.path().join("streamer.token");
    std::fs::write(&str_path, TokenFile::encode(&str_tok, &str_vk)).unwrap();

    let gw_port = free_local_port();
    let agent_log = tempfile::NamedTempFile::new().unwrap();
    let mut agent = Command::new(env!("CARGO_BIN_EXE_host-agent"))
        .args(["--port", &gw_port.to_string(), "--remote", &url, "--room", room])
        .stdout(Stdio::from(agent_log.reopen().unwrap()))
        .stderr(Stdio::from(agent_log.reopen().unwrap()))
        .spawn()
        .expect("spawn host-agent");
    let mut guard = KillOnDrop(vec![agent.id()]);
    wait_for(&agent_log, "agent joined the vehicle room", 20);

    let cap_log = tempfile::NamedTempFile::new().unwrap();
    let capturer = Command::new(env!("CARGO_BIN_EXE_host-capturer"))
        .args([
            "--camera",
            "cam0",
            "--config",
            cfg_path.to_str().unwrap(),
            "--token",
            cap_path.to_str().unwrap(),
        ])
        .stdout(Stdio::from(cap_log.reopen().unwrap()))
        .stderr(Stdio::from(cap_log.reopen().unwrap()))
        .spawn()
        .expect("spawn host-capturer");
    guard.0.push(capturer.id());
    let mut capturer = capturer;
    wait_for(&cap_log, "capturer ready", 20);

    let str_log = tempfile::NamedTempFile::new().unwrap();
    let mut streamer = Command::new(env!("CARGO_BIN_EXE_host-streamer"))
        .args([
            "--stream",
            &stream_id,
            "--config",
            cfg_path.to_str().unwrap(),
            "--token",
            str_path.to_str().unwrap(),
            "--gateway",
            &format!("ws://127.0.0.1:{gw_port}/ws"),
            "--publish-mode",
            "on_demand",
        ])
        .stdout(Stdio::from(str_log.reopen().unwrap()))
        .stderr(Stdio::from(str_log.reopen().unwrap()))
        .spawn()
        .expect("spawn host-streamer");
    guard.0.push(streamer.id());
    wait_for(&str_log, "streamer ready", 20);
    let initial = wait_state_field(&str_log, "publish_state", "dormant", 15);
    let producer_id = initial
        .get("producer_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .expect("ON_DEMAND_STATE must carry real producer_id")
        .to_string();
    assert_eq!(initial["pc_created_count"], 1, "one warm PeerConnection");

    // Real admin stats: gen0 initial snapshot must cross the gateway and produce a dormant ack.
    let admin_token = tokio::task::spawn_blocking(admin_login).await.expect("admin login task");
    let stats = tokio::task::spawn_blocking({
        let pid = producer_id.clone();
        let token = admin_token.clone();
        move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            loop {
                let v = admin_stats(&pid, &token);
                if v.get("dormant_ack_ts_us").and_then(|x| x.as_i64()).is_some() {
                    return v;
                }
                if std::time::Instant::now() >= deadline {
                    panic!("dormant_ack_ts_us never became non-null: {v}");
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    })
    .await
    .expect("stats task");
    assert_eq!(stats["producer_exists"], true);
    assert!(
        matches!(stats["transport_state"].as_str(), Some("connected" | "unknown")),
        "transport_state must be frozen enum: {}",
        stats["transport_state"]
    );
    assert_eq!(stats["demand_observed_state"], "dormant");

    // Three open/close/grace recovery rounds: first-frame latency <=1000ms, non-black,
    // keyframe via W3C stats, 2s sustained monotonic frames, host segment, same PC/producer.
    let mut prev_consume_us = 0i64;
    let mut latencies = Vec::new();
    for round in 0..3 {
        let label = format!("round{round}");
        let (first_ms, host_ms, consumed) =
            recovery_round(room, &producer_id, &admin_token, &str_log, prev_consume_us, &label)
                .await;
        prev_consume_us = consumed;
        latencies.push(first_ms);
        println!(
            "ON_DEMAND_METRIC {label} first_frame_ms={first_ms:.1} host_cmd_to_idr_ms={host_ms:.1}"
        );
    }
    let active_stats = fetch_stats(&producer_id, &admin_token).await;
    assert!(
        active_stats["rtp_packets_total"].as_u64().unwrap_or(0) > 0
            && active_stats["rtp_bytes_total"].as_u64().unwrap_or(0) > 0,
        "active RTP positive control failed: {active_stats}"
    );
    let mut sorted = latencies.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p50 = percentile(&sorted, 0.50);
    let p95 = percentile(&sorted, 0.95);
    println!("ON_DEMAND_METRIC first_frame_p50_ms={p50:.1} p95_ms={p95:.1}");

    // Idle zero-RTP sampling after a dormant ack; PC/producer stay warm.
    let idle_producer = producer_id.clone();
    let idle_token = admin_token.clone();
    let (idle_start, idle_after) = tokio::task::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let v = admin_stats(&idle_producer, &idle_token);
            if v.get("demand_observed_state").and_then(|x| x.as_str()) == Some("dormant")
                && v.get("dormant_ack_ts_us").and_then(|x| x.as_i64()).is_some()
            {
                break;
            }
            if std::time::Instant::now() >= deadline {
                panic!("did not return to dormant: {v}");
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        std::thread::sleep(Duration::from_secs(2));
        let start = admin_stats(&idle_producer, &idle_token);
        let deadline = std::time::Instant::now() + Duration::from_secs(idle_secs);
        while std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_secs(1));
            let now = admin_stats(&idle_producer, &idle_token);
            assert_eq!(
                (
                    now["rtp_packets_total"].as_u64(),
                    now["rtp_bytes_total"].as_u64(),
                    now["producer_exists"].as_bool(),
                    now["demand_observed_state"].as_str()
                ),
                (
                    start["rtp_packets_total"].as_u64(),
                    start["rtp_bytes_total"].as_u64(),
                    Some(true),
                    Some("dormant")
                ),
                "idle on-demand host must have zero RTP growth and stay warm"
            );
        }
        (start, admin_stats(&idle_producer, &idle_token))
    })
    .await
    .expect("idle sampling");
    assert_eq!(
        (idle_start["rtp_packets_total"].as_u64(), idle_start["rtp_bytes_total"].as_u64()),
        (idle_after["rtp_packets_total"].as_u64(), idle_after["rtp_bytes_total"].as_u64()),
        "idle delta must be zero after {idle_secs}s"
    );
    let latest = wait_state_field(&str_log, "publish_state", "dormant", 5);
    assert_eq!(latest["pc_created_count"], 1, "PC must not be recreated while idle");
    assert_eq!(latest["producer_id"], producer_id, "producer stays warm while idle");

    // Resume after idle: full recovery assertions again with the same producer/PC.
    let (after_ms, after_host_ms, _) =
        recovery_round(room, &producer_id, &admin_token, &str_log, prev_consume_us, "after_idle")
            .await;
    println!(
        "ON_DEMAND_METRIC after_idle first_frame_ms={after_ms:.1} host_cmd_to_idr_ms={after_host_ms:.1}"
    );
    let final_state = wait_state_field(&str_log, "publish_state", "dormant", 15);
    assert_eq!(final_state["pc_created_count"], 1);
    assert_eq!(final_state["producer_id"], producer_id);

    unsafe { libc::kill(streamer.id() as i32, libc::SIGTERM) };
    let _ = streamer.wait();
    unsafe { libc::kill(capturer.id() as i32, libc::SIGTERM) };
    let _ = capturer.wait();
    unsafe { libc::kill(agent.id() as i32, libc::SIGTERM) };
    let _ = agent.wait();
    guard.0.clear();
}
