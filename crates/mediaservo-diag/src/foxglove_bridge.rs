//! Live Foxglove WebSocket bridge (unified-logging Phase 5), shared by
//! host-diag and server-diag.
//!
//! Owns one `Arc<foxglove::Context>` shared by the `WebSocketServer` and all
//! profile `RawChannel`s so clients see exactly the topics written to mcap.
//! Disabled by default (`diag.foxglove_bridge.enabled: false`); no listener,
//! context, or channel is constructed when disabled.
//!
//! Publishing follows the mcap slice window: diag processes call [`publish`] at
//! the same point where they write a message into the open slice; gaps between
//! slice windows (warden/rebuild) are not bridged in v1 (P5-8 / O-9).

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use foxglove::{Context, PartialMetadata, RawChannel, Schema};

use crate::channels::channel;
use crate::config::FoxgloveBridgeConfig;
use crate::foxglove_log::{FOXGLOVE_LOG_CHANNEL, FOXGLOVE_LOG_SCHEMA, FOXGLOVE_LOG_SCHEMA_NAME};

pub mod server;

/// Default per-client outgoing queue (SDK drops oldest when saturated).
const BRIDGE_MESSAGE_BACKLOG: usize = 1024;
/// Bound on graceful shutdown wait so process exit never hangs on a client.
const BRIDGE_STOP_TIMEOUT: Duration = Duration::from_secs(2);

const SCHEMA_ENCODING: &str = "jsonschema";
const MESSAGE_ENCODING: &str = "json";

const SYSTEM_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "ts_wall": {"type": "number"},
    "cpu_percent": {"type": "number"},
    "cpu_percent_1dp": {"type": "number"},
    "load1": {"type": ["number", "null"]},
    "mem_used_bytes": {"type": "integer"},
    "mem_used_gib": {"type": "number"},
    "mem_total_bytes": {"type": "integer"},
    "mem_total_gib": {"type": "number"},
    "swap_used_bytes": {"type": "integer"},
    "swap_used_gib": {"type": "number"},
    "disks": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "mount": {"type": "string"},
          "used_bytes": {"type": "integer"},
          "used_gib": {"type": "number"},
          "total_bytes": {"type": "integer"},
          "total_gib": {"type": "number"}
        },
        "additionalProperties": true
      }
    },
    "networks": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "name": {"type": "string"},
          "rx_bytes": {"type": "integer"},
          "rx_mib": {"type": "number"},
          "tx_bytes": {"type": "integer"},
          "tx_mib": {"type": "number"}
        },
        "additionalProperties": true
      }
    },
    "temp_c": {"type": ["number", "null"]}
  },
  "required": [
    "ts_wall", "cpu_percent", "cpu_percent_1dp", "mem_used_bytes",
    "mem_used_gib", "mem_total_bytes", "mem_total_gib", "swap_used_bytes",
    "swap_used_gib", "disks", "networks"
  ],
  "additionalProperties": true
}"#;

const GPU_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "ts_wall": {"type": "number"},
    "source": {"type": "string"},
    "load_percent": {"type": ["integer", "null"]},
    "freq_hz": {"type": ["integer", "null"]},
    "freq_mhz": {"type": ["number", "null"]}
  },
  "required": ["ts_wall", "source"],
  "additionalProperties": true
}"#;

const PROCESS_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "ts_wall": {"type": "number"},
    "total_processes": {"type": "integer"},
    "top_n": {"type": "integer"},
    "our": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "ts_wall": {"type": "number"},
          "scope": {"type": "string"},
          "pid": {"type": "integer"},
          "name": {"type": "string"},
          "exe": {"type": ["string", "null"]},
          "cpu_percent": {"type": "number"},
          "cpu_percent_1dp": {"type": "number"},
          "rss_bytes": {"type": "integer"},
          "rss_mib": {"type": "number"},
          "virtual_bytes": {"type": "integer"},
          "virtual_mib": {"type": "number"},
          "threads": {"type": ["integer", "null"]},
          "fd_count": {"type": ["integer", "null"]},
          "io_read_bytes_total": {"type": ["integer", "null"]},
          "io_write_bytes_total": {"type": ["integer", "null"]},
          "io_read_bytes_delta": {"type": ["integer", "null"]},
          "io_write_bytes_delta": {"type": ["integer", "null"]},
          "io_read_bytes_per_sec": {"type": ["number", "null"]},
          "io_write_bytes_per_sec": {"type": ["number", "null"]},
          "io_status": {"type": "string"}
        },
        "required": ["ts_wall", "scope", "pid", "name", "cpu_percent", "rss_bytes", "virtual_bytes", "io_status"],
        "additionalProperties": true
      }
    },
    "external_top": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "ts_wall": {"type": "number"},
          "scope": {"type": "string"},
          "pid": {"type": "integer"},
          "name": {"type": "string"},
          "exe": {"type": ["string", "null"]},
          "cpu_percent": {"type": "number"},
          "cpu_percent_1dp": {"type": "number"},
          "rss_bytes": {"type": "integer"},
          "rss_mib": {"type": "number"},
          "virtual_bytes": {"type": "integer"},
          "virtual_mib": {"type": "number"},
          "threads": {"type": ["integer", "null"]},
          "fd_count": {"type": ["integer", "null"]},
          "io_read_bytes_total": {"type": ["integer", "null"]},
          "io_write_bytes_total": {"type": ["integer", "null"]},
          "io_read_bytes_delta": {"type": ["integer", "null"]},
          "io_write_bytes_delta": {"type": ["integer", "null"]},
          "io_read_bytes_per_sec": {"type": ["number", "null"]},
          "io_write_bytes_per_sec": {"type": ["number", "null"]},
          "io_status": {"type": "string"}
        },
        "required": ["ts_wall", "scope", "pid", "name", "cpu_percent", "rss_bytes", "virtual_bytes", "io_status"],
        "additionalProperties": true
      }
    }
  },
  "required": ["ts_wall", "total_processes", "top_n", "our", "external_top"],
  "additionalProperties": true
}"#;

const EVENT_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "source": {"type": "object"},
    "ts_ns": {"type": "integer"},
    "result": {"type": "string"},
    "locked_now": {"type": "integer"},
    "locked_refused": {"type": "integer"},
    "package": {"type": "string"}
  },
  "required": ["source", "ts_ns", "result", "locked_now", "locked_refused", "package"],
  "additionalProperties": true
}"#;

const MEDIA_STREAM_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "ts_wall": {"type": "number"},
    "stream": {"type": "string"},
    "fps": {"type": "number"},
    "fps_1dp": {"type": "number"},
    "bps": {"type": "number"},
    "bps_mbps": {"type": "number"},
    "stalled": {"type": "boolean"},
    "frames_dropped": {"type": ["integer", "null"]},
    "encoder_implementation": {"type": ["string", "null"]},
    "codec": {"type": "string"},
    "frame_width": {"type": "integer"},
    "frame_height": {"type": "integer"},
    "bytes_sent": {"type": "integer"},
    "bytes_sent_mib": {"type": "number"},
    "frames_encoded": {"type": "integer"}
  },
  "required": [
    "ts_wall", "stream", "fps", "fps_1dp", "bps", "bps_mbps", "stalled",
    "codec", "frame_width", "frame_height", "bytes_sent", "bytes_sent_mib",
    "frames_encoded"
  ],
  "additionalProperties": true
}"#;

const MEDIA_SOURCE_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "source": {"type": "string"},
    "ts_wall": {"type": "number"},
    "state": {"type": "string"},
    "reason": {"type": ["string", "null"]},
    "message": {"type": ["string", "null"]},
    "raw": {"type": "string"}
  },
  "required": ["source", "ts_wall"],
  "additionalProperties": true
}"#;

const RTP_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "ts_wall": {"type": "number"},
    "stream": {"type": "string"},
    "ssrc": {"type": ["integer", "null"]},
    "rtt_ms": {"type": ["number", "null"]},
    "jitter": {"type": ["number", "null"]},
    "packets_sent": {"type": ["integer", "null"]},
    "packets_lost": {"type": ["integer", "null"]},
    "nack_count": {"type": ["integer", "null"]},
    "frame_width": {"type": "integer"},
    "frame_height": {"type": "integer"},
    "fps": {"type": "number"}
  },
  "required": ["ts_wall", "stream", "frame_width", "frame_height", "fps"],
  "additionalProperties": true
}"#;

/// One bridged `/diag/*` topic with schema name and JSON Schema text.
#[derive(Clone, Copy)]
pub struct ChannelSpec {
    pub topic: &'static str,
    pub schema_name: &'static str,
    pub schema: &'static str,
}

/// Dynamic per-topic channel template (e.g. `/diag/room/<room_id>`).
#[derive(Clone, Copy)]
pub struct DynamicChannelSpec {
    pub topic_prefix: &'static str,
    pub schema_name: &'static str,
    pub schema: &'static str,
}

/// Per-process channel profile passed to the bridge at startup.
#[derive(Clone)]
pub struct BridgeProfile {
    pub server_name: &'static str,
    pub channels: Vec<ChannelSpec>,
    pub dynamic_room_replay: Option<DynamicChannelSpec>,
}

/// The eight host bridged `/diag/*` topics with schema name and JSON Schema text.
const HOST_CHANNELS: [ChannelSpec; 8] = [
    ChannelSpec {
        topic: FOXGLOVE_LOG_CHANNEL,
        schema_name: FOXGLOVE_LOG_SCHEMA_NAME,
        schema: FOXGLOVE_LOG_SCHEMA,
    },
    ChannelSpec {
        topic: channel::SYSTEM,
        schema_name: "mediaservo.diag.System",
        schema: SYSTEM_SCHEMA,
    },
    ChannelSpec { topic: channel::GPU, schema_name: "mediaservo.diag.Gpu", schema: GPU_SCHEMA },
    ChannelSpec {
        topic: channel::PROCESS,
        schema_name: "mediaservo.diag.Process",
        schema: PROCESS_SCHEMA,
    },
    ChannelSpec {
        topic: channel::EVENT,
        schema_name: "mediaservo.diag.Event",
        schema: EVENT_SCHEMA,
    },
    ChannelSpec {
        topic: channel::MEDIA_STREAM,
        schema_name: "mediaservo.diag.MediaStream",
        schema: MEDIA_STREAM_SCHEMA,
    },
    ChannelSpec {
        topic: channel::MEDIA_SOURCE,
        schema_name: "mediaservo.diag.MediaSource",
        schema: MEDIA_SOURCE_SCHEMA,
    },
    ChannelSpec { topic: channel::RTP, schema_name: "mediaservo.diag.Rtp", schema: RTP_SCHEMA },
];

/// Host-diag 8-channel profile (unchanged external behavior).
pub fn host_profile() -> BridgeProfile {
    BridgeProfile {
        server_name: "mediaservo-host-diag",
        channels: HOST_CHANNELS.to_vec(),
        dynamic_room_replay: None,
    }
}

// Shared core channels reused by both host and server profiles.
pub(crate) fn shared_core_schemas()
-> (ChannelSpec, ChannelSpec, ChannelSpec, ChannelSpec, ChannelSpec) {
    (HOST_CHANNELS[0], HOST_CHANNELS[1], HOST_CHANNELS[2], HOST_CHANNELS[3], HOST_CHANNELS[4])
}

/// Live bridge handle owned by a diag process for one process lifetime.
pub struct FoxgloveBridge {
    /// Kept alive for the process lifetime: raw channels hold `Weak<Context>`.
    ctx: Arc<Context>,
    channels: Mutex<BTreeMap<String, Arc<RawChannel>>>,
    dynamic_room_replay: Option<DynamicChannelSpec>,
    server: Mutex<Option<foxglove::WebSocketServerHandle>>,
    endpoint: SocketAddr,
}

impl FoxgloveBridge {
    /// Construct and start the bridge only when enabled; disabled returns
    /// `Ok(None)` without creating a context or binding a port.
    pub async fn from_config(
        config: &FoxgloveBridgeConfig,
        profile: BridgeProfile,
    ) -> Result<Option<Self>, String> {
        if !config.enabled {
            return Ok(None);
        }
        Self::start(config, profile).await.map(Some)
    }

    async fn start(config: &FoxgloveBridgeConfig, profile: BridgeProfile) -> Result<Self, String> {
        let addr = config.socket_addr()?;
        let ctx = Context::new();
        let mut channels = BTreeMap::new();
        for spec in &profile.channels {
            let ch = ctx
                .channel_builder(spec.topic)
                .message_encoding(MESSAGE_ENCODING)
                .schema(Schema::new(
                    spec.schema_name,
                    SCHEMA_ENCODING,
                    spec.schema.as_bytes().to_vec(),
                ))
                .build_raw()
                .map_err(|e| format!("channel {}: {e}", spec.topic))?;
            channels.insert(spec.topic.to_string(), ch);
        }
        let ip = addr.ip();
        // SDK formats `{host}:{port}` itself; IPv6 literals must carry brackets.
        let bind_host = match ip {
            IpAddr::V6(_) => format!("[{ip}]"),
            IpAddr::V4(_) => ip.to_string(),
        };
        let server = ctx
            .websocket_server()
            .name(profile.server_name)
            .bind(bind_host, config.port)
            .message_backlog_size(BRIDGE_MESSAGE_BACKLOG)
            .start()
            .await
            .map_err(|e| format!("bind {addr}: {e}"))?;
        let endpoint = SocketAddr::new(ip, server.port());
        Ok(Self {
            ctx,
            channels: Mutex::new(channels),
            dynamic_room_replay: profile.dynamic_room_replay,
            server: Mutex::new(Some(server)),
            endpoint,
        })
    }

    /// Publish one message with the same payload and `log_time` as mcap.
    /// No-op when the topic is not in the profile or no clients subscribe;
    /// the SDK handles per-client backlog.
    pub fn publish(&self, topic: &str, ts_ns: u64, payload: &[u8]) {
        let Ok(mut channels) = self.channels.lock() else { return };
        if !channels.contains_key(topic) {
            let Some(spec) = self.dynamic_room_replay.as_ref() else { return };
            if !topic.starts_with(spec.topic_prefix) {
                return;
            }
            let ch = match self
                .ctx
                .channel_builder(topic)
                .message_encoding(MESSAGE_ENCODING)
                .schema(Schema::new(
                    spec.schema_name,
                    SCHEMA_ENCODING,
                    spec.schema.as_bytes().to_vec(),
                ))
                .build_raw()
            {
                Ok(ch) => ch,
                Err(e) => {
                    tracing::warn!("foxglove bridge: dynamic channel {topic} failed: {e}");
                    return;
                }
            };
            channels.insert(topic.to_string(), ch);
        }
        if let Some(ch) = channels.get(topic) {
            ch.log_with_meta(payload, PartialMetadata::with_log_time(ts_ns));
        }
    }

    /// Actual bound endpoint (`SocketAddr::Display` brackets IPv6).
    #[cfg(test)]
    fn endpoint(&self) -> SocketAddr {
        self.endpoint
    }

    /// `ws://<endpoint>` URL for startup logs and docs.
    pub fn url(&self) -> String {
        format!("ws://{}", self.endpoint)
    }

    /// Gracefully stop the WebSocket server and release the listener.
    pub async fn stop(&self) {
        let handle = self.server.lock().ok().and_then(|mut guard| guard.take());
        if let Some(server) = handle {
            let shutdown = server.stop();
            let _ = tokio::time::timeout(BRIDGE_STOP_TIMEOUT, shutdown.wait()).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use serde_json::Value;
    use tokio::net::TcpStream;
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::http::HeaderValue;

    fn free_loopback_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind port probe");
        listener.local_addr().expect("probe addr").port()
    }

    fn enabled_config(port: u16) -> FoxgloveBridgeConfig {
        FoxgloveBridgeConfig { enabled: true, bind_host: "127.0.0.1".into(), port }
    }

    type Client = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

    async fn connect(addr: SocketAddr) -> Client {
        let mut req = format!("ws://{addr}/").into_client_request().expect("client request");
        req.headers_mut()
            .insert("Sec-WebSocket-Protocol", HeaderValue::from_static("foxglove.sdk.v1"));
        let (ws, _resp) =
            tokio::time::timeout(Duration::from_secs(5), tokio_tungstenite::connect_async(req))
                .await
                .expect("connect timeout")
                .expect("websocket connect");
        ws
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
                    return value["channels"].as_array().expect("advertise channels array").clone();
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

    fn sample_payloads() -> Vec<(&'static str, Vec<u8>)> {
        use crate::sampler::{GpuSampleOut, MediaSample, ProcessSnapshot, RtpSample, SystemSample};
        use crate::trigger::{TriggerRecord, TriggerSource};

        let system = SystemSample {
            ts_wall: 1.0,
            cpu_percent: 12.5,
            cpu_percent_1dp: 12.5,
            load1: None,
            mem_used_bytes: 1024,
            mem_used_gib: 0.0,
            mem_total_bytes: 2048,
            mem_total_gib: 0.0,
            swap_used_bytes: 0,
            swap_used_gib: 0.0,
            disks: vec![],
            networks: vec![],
            temp_c: None,
        };
        let gpu = GpuSampleOut {
            ts_wall: 1.0,
            source: "unsupported",
            load_percent: None,
            freq_hz: None,
            freq_mhz: None,
        };
        let process = ProcessSnapshot {
            ts_wall: 1.0,
            total_processes: 1,
            top_n: 5,
            our: vec![],
            external_top: vec![],
        };
        let media = MediaSample {
            ts_wall: 1.0,
            stream: "s0".into(),
            fps: 30.0,
            fps_1dp: 30.0,
            bps: 1000.0,
            bps_mbps: 0.001,
            stalled: false,
            frames_dropped: None,
            encoder_implementation: None,
            codec: "h264".into(),
            frame_width: 640,
            frame_height: 480,
            bytes_sent: 10,
            bytes_sent_mib: 0.0,
            frames_encoded: 1,
        };
        let rtp = RtpSample {
            ts_wall: 1.0,
            stream: "s0".into(),
            ssrc: None,
            rtt_ms: None,
            jitter: None,
            packets_sent: None,
            packets_lost: None,
            nack_count: None,
            frame_width: 640,
            frame_height: 480,
            fps: 30.0,
        };
        let source = crate::sampler::source_sample_payload(
            "cam0",
            br#"{"state":"running","reason":null,"message":null}"#,
            1.0,
        );
        let event = TriggerRecord {
            source: TriggerSource::Manual("note".into()),
            ts_ns: 123,
            result: "opened".into(),
            locked_now: 0,
            locked_refused: 0,
            package: "pending".into(),
        };
        let log = crate::foxglove_log::foxglove_log_payload(
            br#"{"role":"agent","stream":"out","line":"{\"level\":\"INFO\",\"fields\":{\"message\":\"hello\"}}"}"#,
            "diag/log/agent",
            1_700_000_000_000_000_000,
        );
        vec![
            (channel::SYSTEM, serde_json::to_vec(&system).unwrap()),
            (channel::GPU, serde_json::to_vec(&gpu).unwrap()),
            (channel::PROCESS, serde_json::to_vec(&process).unwrap()),
            (channel::EVENT, serde_json::to_vec(&event).unwrap()),
            (channel::MEDIA_STREAM, serde_json::to_vec(&media).unwrap()),
            (channel::MEDIA_SOURCE, serde_json::to_vec(&source).unwrap()),
            (channel::RTP, serde_json::to_vec(&rtp).unwrap()),
            (FOXGLOVE_LOG_CHANNEL, serde_json::to_vec(&log).unwrap()),
        ]
    }

    #[test]
    fn schemas_are_valid_json_with_object_root_and_extra_properties() {
        for spec in &host_profile().channels {
            let schema: Value = serde_json::from_str(spec.schema)
                .unwrap_or_else(|e| panic!("{} schema JSON: {e}", spec.topic));
            assert_eq!(schema["type"], "object", "{} root type", spec.topic);
            assert!(schema["properties"].is_object(), "{} properties", spec.topic);
            if spec.topic == FOXGLOVE_LOG_CHANNEL {
                assert_eq!(spec.schema_name, FOXGLOVE_LOG_SCHEMA_NAME);
                assert_eq!(spec.schema_name, "foxglove.Log");
                assert_eq!(schema["title"], "foxglove.Log");
            } else {
                assert!(spec.schema_name.starts_with("mediaservo.diag."));
                assert_eq!(
                    schema["additionalProperties"], true,
                    "{} tolerates derived fields",
                    spec.topic
                );
            }
        }
    }

    #[tokio::test]
    async fn starts_with_eight_channels_on_one_context_and_advertises_them() {
        let port = free_loopback_port();
        let bridge = FoxgloveBridge::start(&enabled_config(port), host_profile())
            .await
            .expect("bridge start");
        assert_eq!(bridge.channels.lock().unwrap().len(), 8);
        for spec in &host_profile().channels {
            let from_ctx = bridge
                .ctx
                .get_channel_by_topic(spec.topic)
                .unwrap_or_else(|| panic!("{} visible on shared context", spec.topic));
            let channels = bridge.channels.lock().unwrap();
            let from_map = channels.get(spec.topic).expect("channel map");
            assert!(Arc::ptr_eq(&from_ctx, from_map), "{} uses same Context channel", spec.topic);
            assert_eq!(from_map.message_encoding(), "json");
            let schema = from_map.schema().expect("schema present");
            assert_eq!(schema.name, spec.schema_name);
            assert_eq!(schema.encoding, "jsonschema");
        }

        let mut ws = connect(bridge.endpoint()).await;
        let channels = read_advertise(&mut ws).await;
        assert_eq!(channels.len(), 8, "advertise must list all eight topics");
        for spec in &host_profile().channels {
            let row = channels
                .iter()
                .find(|c| c["topic"].as_str() == Some(spec.topic))
                .unwrap_or_else(|| panic!("advertise missing {}", spec.topic));
            assert_eq!(row["schemaName"].as_str(), Some(spec.schema_name));
            assert_eq!(row["schemaEncoding"].as_str(), Some("jsonschema"));
            assert_eq!(row["encoding"].as_str(), Some("json"));
            let schema: Value =
                serde_json::from_str(row["schema"].as_str().expect("advertised schema string"))
                    .expect("advertised schema JSON");
            assert_eq!(schema["type"], "object");
        }
        drop(ws);
        bridge.stop().await;
    }

    #[tokio::test]
    async fn publishes_payloads_with_matching_ts_and_schema_payloads() {
        let port = free_loopback_port();
        let bridge = FoxgloveBridge::start(&enabled_config(port), host_profile())
            .await
            .expect("bridge start");
        let mut ws = connect(bridge.endpoint()).await;
        let advertise = read_advertise(&mut ws).await;
        let topic_by_id: BTreeMap<u64, (String, Value)> = advertise
            .iter()
            .map(|c| {
                let id = c["id"].as_u64().expect("channel id");
                let topic = c["topic"].as_str().expect("topic").to_string();
                let schema: Value = serde_json::from_str(c["schema"].as_str().expect("schema"))
                    .expect("schema json");
                (id, (topic, schema))
            })
            .collect();
        let id_by_topic: BTreeMap<String, u64> =
            topic_by_id.iter().map(|(id, (topic, _))| (topic.clone(), *id)).collect();
        let subscriptions: Vec<Value> = id_by_topic
            .iter()
            .enumerate()
            .map(|(i, (_, channel_id))| serde_json::json!({"id": i + 1, "channelId": channel_id}))
            .collect();
        let subscribe = serde_json::json!({"op": "subscribe", "subscriptions": subscriptions});
        ws.send(Message::Text(subscribe.to_string())).await.expect("send subscribe");
        tokio::time::sleep(Duration::from_millis(150)).await;

        let payloads = sample_payloads();
        let base_ts = 1_700_000_123_456_789_000u64;
        for (i, (topic, bytes)) in payloads.iter().enumerate() {
            bridge.publish(topic, base_ts + i as u64, bytes);
        }

        let mut received: BTreeMap<String, (u64, Value)> = BTreeMap::new();
        while received.len() < 8 {
            let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
                .await
                .expect("message timeout")
                .expect("stream ended")
                .expect("ws error");
            let Message::Binary(bytes) = msg else { continue };
            assert_eq!(bytes[0], 1, "binary messageData opcode");
            let sub_id = u32::from_le_bytes(bytes[1..5].try_into().unwrap());
            let log_time = u64::from_le_bytes(bytes[5..13].try_into().unwrap());
            // subscription ids 1..=8 were assigned in BTreeMap key order.
            let ordered: Vec<&String> = id_by_topic.keys().collect();
            let topic = ordered[(sub_id as usize) - 1].clone();
            let payload: Value = serde_json::from_slice(&bytes[13..]).expect("payload json");
            received.insert(topic, (log_time, payload));
        }
        for (i, (topic, expected)) in payloads.iter().enumerate() {
            let (log_time, payload) =
                received.get(*topic).unwrap_or_else(|| panic!("no message for {topic}"));
            assert_eq!(*log_time, base_ts + i as u64, "timestamp for {topic}");
            assert_eq!(
                serde_json::from_slice::<Value>(expected).unwrap(),
                *payload,
                "payload for {topic}"
            );
            let (_, schema) =
                topic_by_id.values().find(|(t, _)| t == *topic).expect("schema for topic");
            check_schema(schema, payload).unwrap_or_else(|e| panic!("{topic}: {e}"));
        }
        drop(ws);
        bridge.stop().await;
    }

    #[tokio::test]
    async fn disabled_does_not_bind_or_construct() {
        let port = free_loopback_port();
        let cfg = FoxgloveBridgeConfig { enabled: false, port, ..Default::default() };
        assert!(
            FoxgloveBridge::from_config(&cfg, host_profile()).await.expect("disabled ok").is_none()
        );
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(300), TcpStream::connect(addr))
                .await
                .map(|r| r.is_err())
                .unwrap_or(true),
            "disabled bridge must not listen"
        );
    }

    #[tokio::test]
    async fn stop_releases_listener_port() {
        let port = free_loopback_port();
        let bridge = FoxgloveBridge::start(&enabled_config(port), host_profile())
            .await
            .expect("bridge start");
        let addr = bridge.endpoint();
        assert!(TcpStream::connect(addr).await.is_ok(), "listener up before stop");
        bridge.stop().await;
        let mut released = false;
        for _ in 0..20 {
            if TcpStream::connect(addr).await.is_err() {
                released = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(released, "listener port must be released after stop");
        // Publishing after stop is a harmless no-op (no clients/sinks left).
        bridge.publish(FOXGLOVE_LOG_CHANNEL, 1, b"{}");
    }

    #[tokio::test]
    async fn bridge_emits_nothing_without_a_publish_call() {
        let port = free_loopback_port();
        let bridge = FoxgloveBridge::start(&enabled_config(port), host_profile())
            .await
            .expect("bridge start");
        let mut ws = connect(bridge.endpoint()).await;
        let advertise = read_advertise(&mut ws).await;
        let system_id = advertise
            .iter()
            .find(|c| c["topic"].as_str() == Some(channel::SYSTEM))
            .and_then(|c| c["id"].as_u64())
            .expect("system channel id");
        ws.send(Message::Text(
            serde_json::json!({
                "op": "subscribe",
                "subscriptions": [{"id": 1, "channelId": system_id}],
            })
            .to_string(),
        ))
        .await
        .expect("subscribe");
        tokio::time::sleep(Duration::from_millis(150)).await;
        // Slice-window gaps: host-diag stops calling publish between windows;
        // the bridge itself must not synthesize or queue messages.
        let quiet = tokio::time::timeout(Duration::from_millis(300), ws.next()).await;
        assert!(quiet.is_err(), "bridge emitted unsolicited message: {quiet:?}");
        drop(ws);
        bridge.stop().await;
    }

    #[tokio::test]
    async fn slow_unreading_client_drops_oldest_without_blocking_publishers() {
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct Cap(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Cap {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Cap {
            type Writer = Cap;
            fn make_writer(&'a self) -> Cap {
                self.clone()
            }
        }

        let port = free_loopback_port();
        let bridge = FoxgloveBridge::start(&enabled_config(port), host_profile())
            .await
            .expect("bridge start");
        let mut slow = connect(bridge.endpoint()).await;
        let advertise = read_advertise(&mut slow).await;
        let system_id = advertise
            .iter()
            .find(|c| c["topic"].as_str() == Some(channel::SYSTEM))
            .and_then(|c| c["id"].as_u64())
            .expect("system channel id");
        slow.send(Message::Text(
            serde_json::json!({
                "op": "subscribe",
                "subscriptions": [{"id": 1, "channelId": system_id}],
            })
            .to_string(),
        ))
        .await
        .expect("slow subscribe");
        tokio::time::sleep(Duration::from_millis(150)).await;

        // 2000-message burst with a client that never reads: publish must stay
        // non-blocking and the SDK must drop oldest messages with a visible log.
        let payload = vec![b'x'; 4096];
        let buf = Arc::new(Mutex::new(Vec::new()));
        let sub = tracing_subscriber::fmt().with_writer(Cap(buf.clone())).with_ansi(false).finish();
        let started = std::time::Instant::now();
        tracing::subscriber::with_default(sub, || {
            for i in 0..2000u64 {
                bridge.publish(channel::SYSTEM, 1_700_000_000_000_000_000 + i, &payload);
            }
        });
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(2), "publish burst blocked: {elapsed:?}");
        let observed = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
        assert!(
            observed.contains("outbox for client") && observed.contains("full"),
            "SDK backlog drop must be observable: {observed}"
        );

        // A healthy client still connects and receives new messages.
        let mut healthy = connect(bridge.endpoint()).await;
        let adv2 = read_advertise(&mut healthy).await;
        let sys2 = adv2
            .iter()
            .find(|c| c["topic"].as_str() == Some(channel::SYSTEM))
            .and_then(|c| c["id"].as_u64())
            .expect("system id");
        healthy
            .send(Message::Text(
                serde_json::json!({
                    "op": "subscribe",
                    "subscriptions": [{"id": 7, "channelId": sys2}],
                })
                .to_string(),
            ))
            .await
            .expect("healthy subscribe");
        tokio::time::sleep(Duration::from_millis(150)).await;
        let fresh_ts = 1_800_000_000_000_000_000u64;
        bridge.publish(channel::SYSTEM, fresh_ts, br#"{"fresh":true}"#);
        let mut got = false;
        while !got {
            let msg = tokio::time::timeout(Duration::from_secs(5), healthy.next())
                .await
                .expect("healthy client timeout")
                .expect("healthy stream ended")
                .expect("healthy ws error");
            if let Message::Binary(bytes) = msg {
                let log_time = u64::from_le_bytes(bytes[5..13].try_into().unwrap());
                if log_time == fresh_ts {
                    got = true;
                }
            }
        }
        drop(healthy);
        drop(slow);
        bridge.stop().await;
    }
}
