//! Server-diag Foxglove bridge end-to-end/security tests (clean-bus, real
//! server-diag process + real WebSocket client). Covers default whitelist,
//! opt-in sensitive/dynamic channels, disabled no-listener, schema payload
//! validation, and slow-client recording isolation.

use std::collections::BTreeMap;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use ed25519_dalek::pkcs8::{EncodePrivateKey, EncodePublicKey};
use futures_util::{SinkExt, StreamExt};
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameMeta, FrameTopic,
    NodeAcl, NodeId, Role, TokenFile,
};
use serde_json::Value;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;

fn isolated_bus_workdir() -> &'static Path {
    static WORK: OnceLock<tempfile::TempDir> = OnceLock::new();
    WORK.get_or_init(|| {
        let tmp = tempfile::tempdir().expect("isolated bus tempdir");
        let cfg_dir = tmp.path().join("config");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        let iox = tmp.path().join("iox2");
        std::fs::write(
            cfg_dir.join("iceoryx2.toml"),
            format!("[global]\nroot-path = \"{}\"\nprefix = \"iox2srvfox_\"\n", iox.display()),
        )
        .unwrap();
        std::env::set_current_dir(tmp.path()).expect("chdir isolated bus workdir");
        tmp
    })
    .path()
}

fn free_loopback_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind probe");
    l.local_addr().expect("addr").port()
}

fn write_config(root: &Path, slice_secs: u64, bridge_block: &str, channels_block: &str) -> PathBuf {
    std::fs::create_dir_all(root.join("etc")).unwrap();
    let path = root.join("etc/server.yaml");
    let cfg = format!(
        "listen: {{host: 127.0.0.1, port: 19876}}\nroom_capacity: 10\nrate_limit: 100\ndiag:\n  enabled: true\n  out_dir: \"run/diag\"\n  slice_duration_secs: {slice_secs}\n  slice_size_bytes: 1048576\n  quota_bytes: 16777216\n  floor_bytes: 1048576\n  retention_secs: 3600\n  lock_budget_bytes: 1048576\n{bridge_block}{channels_block}  runtime:\n    log_level: info\n    log_debug_ttl: 300\n    sample_interval_secs: 1\n    janitor_max_bytes: 1048576\n    janitor_max_generations: 3\n    janitor_period_secs: 5\n    fsync_interval_secs: 1\n"
    );
    std::fs::write(&path, cfg).unwrap();
    path
}

fn bridge_enabled(port: u16) -> String {
    format!("  foxglove_bridge:\n    enabled: true\n    bind_host: 127.0.0.1\n    port: {port}\n")
}

struct Proc {
    child: std::process::Child,
    log_path: PathBuf,
}

impl Proc {
    fn spawn(config: &Path, root: &Path, log_name: &str) -> Self {
        let work = isolated_bus_workdir();
        std::fs::create_dir_all(root.join("run")).unwrap();
        let log_path = root.join("run").join(log_name);
        let out = std::fs::File::create(&log_path).unwrap();
        let err = out.try_clone().unwrap();
        let child = std::process::Command::new(env!("CARGO_BIN_EXE_server-diag"))
            .args(["run", "--config", config.to_str().unwrap()])
            .current_dir(work)
            .stdout(std::process::Stdio::from(out))
            .stderr(std::process::Stdio::from(err))
            .spawn()
            .expect("spawn server-diag");
        Self { child, log_path }
    }

    fn log(&self) -> String {
        std::fs::read_to_string(&self.log_path).unwrap_or_default()
    }

    fn wait_log(&self, needle: &str, timeout: Duration) -> String {
        let deadline = Instant::now() + timeout;
        loop {
            let text = self.log();
            if text.contains(needle) {
                return text;
            }
            if Instant::now() >= deadline {
                panic!("log needle {needle:?} missing; log:\n{text}");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn is_alive(&mut self) -> bool {
        self.child.try_wait().ok().flatten().is_none()
    }

    fn terminate(&mut self) {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status();
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            self.terminate();
        }
    }
}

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

fn attach_bus() -> FrameBus {
    let token_bytes = test_token();
    let (vk, token) = TokenFile::decode(&token_bytes).unwrap();
    FrameBus::attach("", &token, &vk).unwrap()
}

fn publish(bus: &FrameBus, topic: &str, payload: &str, seq: u64) {
    let meta = FrameMeta { seq, format: FrameMeta::FORMAT_JSON, ..Default::default() };
    let _ = bus.publish(&FrameTopic::new(topic.to_string()), payload.as_bytes(), &meta);
}

type Client =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(addr: SocketAddr) -> Client {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let mut req = format!("ws://{addr}/").into_client_request().expect("request");
        req.headers_mut()
            .insert("Sec-WebSocket-Protocol", HeaderValue::from_static("foxglove.sdk.v1"));
        match tokio::time::timeout(
            Duration::from_millis(1500),
            tokio_tungstenite::connect_async(req),
        )
        .await
        {
            Ok(Ok((ws, _resp))) => return ws,
            Ok(Err(e)) if Instant::now() < deadline => {
                let _ = e;
            }
            Ok(Err(e)) => panic!("ws connect: {e:?}"),
            Err(_) if Instant::now() < deadline => {}
            Err(_) => panic!("connect timeout"),
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn read_advertise(ws: &mut Client) -> Vec<Value> {
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("advertise timeout")
            .expect("stream ended")
            .expect("ws error");
        if let Message::Text(text) = msg {
            let value: Value = serde_json::from_str(text.as_str()).expect("json text");
            if value.get("op").and_then(Value::as_str) == Some("advertise") {
                return value["channels"].as_array().expect("channels").clone();
            }
        }
    }
}

fn type_matches(name: &str, value: &Value) -> bool {
    match name {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "number" => value.is_number(),
        "integer" => value.is_i64() || value.is_u64(),
        _ => true,
    }
}

fn check_schema(schema: &Value, payload: &Value) -> Result<(), String> {
    let obj = payload.as_object().ok_or("payload is not an object")?;
    if let Some(required) = schema.get("required").and_then(Value::as_array) {
        for key in required {
            let key = key.as_str().unwrap_or_default();
            if !obj.contains_key(key) {
                return Err(format!("missing required field {key}"));
            }
        }
    }
    if let Some(props) = schema.get("properties").and_then(Value::as_object) {
        for (key, value) in obj {
            let Some(prop_schema) = props.get(key) else {
                if schema.get("additionalProperties") == Some(&Value::Bool(false)) {
                    return Err(format!("unexpected field {key}"));
                }
                continue;
            };
            let ok = match prop_schema.get("type") {
                Some(Value::String(t)) => type_matches(t, value),
                Some(Value::Array(types)) => {
                    types.iter().filter_map(Value::as_str).any(|t| type_matches(t, value))
                }
                _ => true,
            };
            if !ok {
                return Err(format!("field {key} type mismatch"));
            }
            if value.is_object() && prop_schema.get("properties").is_some() {
                check_schema(prop_schema, value)?;
            }
            if let (Some(items), Some(arr)) = (prop_schema.get("items"), value.as_array()) {
                for item in arr {
                    check_schema(items, item)?;
                }
            }
        }
    }
    Ok(())
}

fn topics_of(advertise: &[Value]) -> BTreeMap<String, (u64, String, Value)> {
    advertise
        .iter()
        .map(|c| {
            let topic = c["topic"].as_str().expect("topic").to_string();
            let id = c["id"].as_u64().expect("channel id");
            let schema_name = c["schemaName"].as_str().expect("schemaName").to_string();
            let schema: Value =
                serde_json::from_str(c["schema"].as_str().expect("schema")).expect("schema json");
            (topic, (id, schema_name, schema))
        })
        .collect()
}

async fn subscribe_all(ws: &mut Client, advertise: &[Value]) -> BTreeMap<u64, String> {
    let mut by_id = BTreeMap::new();
    let subs: Vec<Value> = advertise
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let channel_id = c["id"].as_u64().expect("channel id");
            by_id.insert((i + 1) as u64, c["topic"].as_str().unwrap_or_default().to_string());
            serde_json::json!({"id": i + 1, "channelId": channel_id})
        })
        .collect();
    ws.send(Message::Text(
        serde_json::json!({"op": "subscribe", "subscriptions": subs}).to_string().into(),
    ))
    .await
    .expect("send subscribe");
    tokio::time::sleep(Duration::from_millis(150)).await;
    by_id
}

async fn recv_messages(
    ws: &mut Client,
    by_id: &BTreeMap<u64, String>,
    topics: &[&str],
    timeout: Duration,
) -> BTreeMap<String, Vec<u8>> {
    let mut got = BTreeMap::new();
    let deadline = Instant::now() + timeout;
    while got.len() < topics.len() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let msg = tokio::time::timeout(remaining, ws.next())
            .await
            .expect("message timeout")
            .expect("stream ended")
            .expect("ws error");
        let Message::Binary(bytes) = msg else { continue };
        assert_eq!(bytes[0], 1, "binary messageData opcode");
        let sub_id = u32::from_le_bytes(bytes[1..5].try_into().unwrap());
        let topic = by_id
            .get(&(sub_id as u64))
            .unwrap_or_else(|| panic!("unknown subscription id {sub_id}"))
            .clone();
        if topics.contains(&topic.as_str()) {
            got.insert(topic, bytes[13..].to_vec());
        }
    }
    got
}

#[tokio::test]
async fn server_bridge_default_whitelist_and_schema_payloads() {
    let root = tempfile::tempdir().unwrap();
    let port = free_loopback_port();
    let cfg = write_config(root.path(), 1, &bridge_enabled(port), "");
    let mut proc = Proc::spawn(&cfg, root.path(), "diag-default.log");
    proc.wait_log(&format!("foxglove_bridge=ws://127.0.0.1:{port}"), Duration::from_secs(10));
    let _bus = attach_bus();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut ws = connect(addr).await;
    let advertise = read_advertise(&mut ws).await;
    let topics = topics_of(&advertise);
    let mut names: Vec<&str> = topics.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec![
            "/diag/event",
            "/diag/gpu",
            "/diag/log",
            "/diag/process",
            "/diag/rooms",
            "/diag/sfu",
            "/diag/system",
        ],
        "default server bridge whitelist must be exactly the seven safe channels"
    );
    assert_eq!(topics["/diag/log"].1, "foxglove.Log");
    assert_eq!(topics["/diag/rooms"].1, "mediaservo.diag.Rooms");
    assert_eq!(topics["/diag/sfu"].1, "mediaservo.diag.Sfu");
    for (topic, (_, _, schema)) in &topics {
        let has_props = schema["properties"].is_object();
        assert!(has_props, "{topic} schema has properties");
        if topic != "/diag/log" {
            assert_eq!(schema["additionalProperties"], true, "{topic} extra props");
        }
    }

    let by_id = subscribe_all(&mut ws, &advertise).await;
    let rooms = serde_json::json!({
        "ts_ms": 1,
        "total_rooms": 1,
        "total_peers": 1,
        "rooms": [{"id":"r1","room_type":"stream","host":"h","remote":"r","peers":1,"consumer_count":0,"consumers":[]}]
    })
    .to_string();
    let sfu = serde_json::json!({"ts_ms": 1, "streams": []}).to_string();
    let log = r#"{"role":"server","stream":"out","line":"hello"}"#;
    publish(&_bus, "telemetry/server/rooms", &rooms, 1);
    publish(&_bus, "telemetry/server/sfu", &sfu, 2);
    publish(&_bus, "telemetry/server/audit", r#"{"kind":"auth_failure"}"#, 3);
    publish(&_bus, "telemetry/server/cred", r#"{"kind":"derived"}"#, 4);
    publish(&_bus, "diag/log/server", log, 5);

    let got = recv_messages(
        &mut ws,
        &by_id,
        &["/diag/rooms", "/diag/sfu", "/diag/log"],
        Duration::from_secs(8),
    )
    .await;
    for topic in ["/diag/rooms", "/diag/sfu", "/diag/log"] {
        let payload: Value =
            serde_json::from_slice(got.get(topic).expect("message")).expect("payload json");
        let schema = &topics[topic].2;
        check_schema(schema, &payload).unwrap_or_else(|e| panic!("{topic}: {e}"));
    }
    let log_payload: Value = serde_json::from_slice(&got["/diag/log"]).unwrap();
    assert_eq!(log_payload["name"], "server");
    drop(ws);
    assert!(proc.is_alive(), "server-diag alive; log: {}", proc.log());
    proc.terminate();
}

#[tokio::test]
async fn server_bridge_opt_in_sensitive_and_dynamic_room_replay() {
    let root = tempfile::tempdir().unwrap();
    let port = free_loopback_port();
    let channels = "  foxglove_bridge_channels:\n    include_audit: true\n    include_cred: true\n    include_room_replay: true\n";
    let cfg = write_config(root.path(), 1, &bridge_enabled(port), channels);
    let mut proc = Proc::spawn(&cfg, root.path(), "diag-optin.log");
    proc.wait_log(&format!("foxglove_bridge=ws://127.0.0.1:{port}"), Duration::from_secs(10));
    let _bus = attach_bus();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut ws = connect(addr).await;
    let advertise = read_advertise(&mut ws).await;
    let topics = topics_of(&advertise);
    assert!(topics.contains_key("/diag/audit"), "audit opt-in advertised");
    assert!(topics.contains_key("/diag/cred"), "cred opt-in advertised");
    assert!(!topics.contains_key("/diag/room/r1"), "dynamic room not yet created");

    let by_id = subscribe_all(&mut ws, &advertise).await;
    publish(&_bus, "telemetry/server/audit", r#"{"kind":"auth_failure","peer_id":"p1"}"#, 10);
    publish(&_bus, "telemetry/server/cred", r#"{"kind":"derived"}"#, 11);
    let got =
        recv_messages(&mut ws, &by_id, &["/diag/audit", "/diag/cred"], Duration::from_secs(8))
            .await;
    for topic in ["/diag/audit", "/diag/cred"] {
        let payload: Value = serde_json::from_slice(got.get(topic).expect("message")).unwrap();
        check_schema(&topics[topic].2, &payload).unwrap_or_else(|e| panic!("{topic}: {e}"));
    }

    // Room replay: publish a room snapshot into the ring, then fire the manual
    // trigger targeting r1; the bridge creates /diag/room/r1 dynamically.
    let rooms = serde_json::json!({
        "ts_ms": 1000,
        "total_rooms": 1,
        "total_peers": 2,
        "rooms": [{"id":"r1","room_type":"stream","host":"h","remote":"r","peers":2,"consumer_count":0,"consumers":[]}]
    })
    .to_string();
    publish(&_bus, "telemetry/server/rooms", &rooms, 12);
    tokio::time::sleep(Duration::from_millis(300)).await;
    std::fs::create_dir_all(root.path().join("run/diag")).unwrap();
    std::fs::write(root.path().join("run/diag/trigger"), r#"{"room":"r1"}"#).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut dynamic_seen = false;
    while Instant::now() < deadline {
        let mut ws2 = connect(addr).await;
        let adv2 = read_advertise(&mut ws2).await;
        if adv2.iter().any(|c| c["topic"] == "/diag/room/r1") {
            dynamic_seen = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        dynamic_seen,
        "dynamic /diag/room/r1 must be advertised after opt-in replay; log: {}",
        proc.log()
    );
    drop(ws);
    proc.terminate();
}

#[tokio::test]
async fn server_bridge_disabled_binds_no_listener() {
    let root = tempfile::tempdir().unwrap();
    let port = free_loopback_port();
    let disabled = format!(
        "  foxglove_bridge:\n    enabled: false\n    bind_host: 127.0.0.1\n    port: {port}\n"
    );
    let cfg = write_config(root.path(), 5, &disabled, "");
    let mut proc = Proc::spawn(&cfg, root.path(), "diag-disabled.log");
    proc.wait_log("foxglove_bridge=disabled", Duration::from_secs(10));
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    assert!(
        TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err(),
        "disabled bridge must not bind port {port}"
    );
    assert!(proc.is_alive());
    proc.terminate();
}

#[tokio::test]
async fn server_bridge_slow_client_does_not_block_recording() {
    let root = tempfile::tempdir().unwrap();
    let port = free_loopback_port();
    let cfg = write_config(root.path(), 1, &bridge_enabled(port), "");
    let mut proc = Proc::spawn(&cfg, root.path(), "diag-slow.log");
    proc.wait_log(&format!("foxglove_bridge=ws://127.0.0.1:{port}"), Duration::from_secs(10));
    let _bus = attach_bus();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut slow = connect(addr).await;
    let adv = read_advertise(&mut slow).await;
    let rooms_id = adv
        .iter()
        .find(|c| c["topic"] == "/diag/rooms")
        .and_then(|c| c["id"].as_u64())
        .expect("rooms channel");
    slow.send(Message::Text(
        serde_json::json!({"op":"subscribe","subscriptions":[{"id":1,"channelId":rooms_id}]})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let payload =
        serde_json::json!({"ts_ms":1,"total_rooms":0,"total_peers":0,"rooms":[]}).to_string();
    let started = Instant::now();
    for i in 0..1500u64 {
        publish(&_bus, "telemetry/server/rooms", &payload, i);
    }
    assert!(started.elapsed() < Duration::from_secs(5), "publish burst stalled");
    // Recording must still close slices while the slow client never reads.
    let out_dir = root.path().join("run/diag");
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut slice_seen = false;
    while Instant::now() < deadline {
        if let Ok(rd) = std::fs::read_dir(&out_dir)
            && rd.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".mcap"))
        {
            slice_seen = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(slice_seen, "recording stalled under slow client; log: {}", proc.log());
    assert!(proc.is_alive());
    drop(slow);
    proc.terminate();
}
