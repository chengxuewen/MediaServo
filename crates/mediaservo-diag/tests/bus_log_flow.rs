//! Integration tests for the FrameBus log transport (B2-1 slice 1d-ii):
//! tee -> FrameBusSink publish -> attach_log_subscriber/drain_logs -> mcap.
//! The full closed loop over a real iceoryx2 SHM bus, in one test.
//!
//! Token form follows tests/framebus.rs (sign with the test key, attach
//! with the verifying key). Publisher: Pusher preset (carries the
//! diag/log/* publish right, ACL 7714b0a4). Subscriber: attach_open
//! (Monitor preset, read-only).

use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, NodeAcl, NodeId, Role,
};

use mediaservo_diag::bus_sink::{FrameBusSink, attach_log_subscriber, drain_logs};
use mediaservo_diag::foxglove_log::{FOXGLOVE_LOG_CHANNEL, foxglove_log_payload};
use mediaservo_diag::slice::SliceWriter;
use mediaservo_diag::tee::LineSink;

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

fn bus_for(role: Role, node_id: &str) -> FrameBus {
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new(node_id), role);
    let token = CapabilityToken::sign(&acl, 3600, &sk).unwrap();
    FrameBus::attach("", &token, &vk).unwrap()
}

#[tokio::test]
async fn log_lines_flow_bus_to_mcap_closed_loop() {
    // Unique role per run so cross-run residue (registry) cannot collide.
    let role = format!("itest-{}", std::process::id());

    // 1) Publisher side: a Pusher bus carrying the FrameBusSink.
    let bus_pub = bus_for(Role::Pusher, &format!("pub-{role}"));
    let mut sink = FrameBusSink::new(std::sync::Arc::new(bus_pub), &role);

    // 2) Subscriber side: attach_open (Monitor) on the diag/log namespace.
    //    Bus topics keep per-role isolation; MCAP aggregates all roles into
    //    the single `/diag/log` foxglove.Log channel.
    let bus_topic = format!("diag/log/{role}");
    let (bus_sub, streams) = attach_log_subscriber(std::slice::from_ref(&bus_topic)).unwrap();
    let streams_v = streams.clone();

    // 3) Publish + drain interleaved — the diag process's real rhythm: the
    //    bus slot is buffer=1 with latest-overwrite (safe overflow), so
    //    lines must be drained between publishes or earlier ones are
    //    dropped BY DESIGN (slow consumer keeps only the newest). This is
    //    the L2/L5 trade-off in the plan: bursty logs can lose lines to the
    //    black box; the orchestrator's file copy remains the complete
    //    fallback (dual-track ruling 3).
    let mut received: Vec<String> = Vec::new();
    let lines: [&[u8]; 3] = [
        b"{\"level\":\"INFO\",\"target\":\"host::x\",\"message\":\"a\"}\n",
        b"plain text line\n",
        b"{\"level\":\"WARN\",\"target\":\"host::y\",\"message\":\"b\"}\n",
    ];
    for line in lines {
        sink.accept(line);
        // settle (background delivery thread) then drain this line.
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        drain_logs(streams_v.clone(), |frame| {
            let text = std::str::from_utf8(&frame.payload).map(|s| s.trim_end()).unwrap_or("");
            received.push(text.to_string());
        })
        .await;
    }

    // 4) Write the drained lines into an mcap slice as foxglove.Log records
    //    on the single aggregated `/diag/log` channel.
    let dir = std::env::temp_dir().join(format!("diag-bus-{role}"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("log-slice.mcap");
    let mut writer = SliceWriter::create(&path).unwrap();
    let ch = writer.add_log_channel(FOXGLOVE_LOG_CHANNEL).unwrap();
    for line in &received {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or_default();
        let payload = foxglove_log_payload(line.as_bytes(), &bus_topic, ts);
        writer.write_message(ch, ts, payload.to_string().as_bytes()).unwrap();
    }
    writer.close().unwrap();
    drop(bus_sub);

    // 5) Closed slice reads back with foxglove.Log records in order.
    let file = std::fs::File::open(&path).unwrap();
    let reader = mcap::io::MessageReader::new(std::io::BufReader::new(file));
    let mut payloads = Vec::new();
    for msg in reader {
        let msg = msg.unwrap();
        assert_eq!(msg.channel.topic, FOXGLOVE_LOG_CHANNEL);
        let schema = msg.channel.schema.as_ref().expect("foxglove.Log schema");
        assert_eq!(schema.name, "foxglove.Log");
        assert_eq!(schema.encoding, "jsonschema");
        let value: serde_json::Value = serde_json::from_slice(&msg.data).unwrap();
        payloads.push(value);
    }
    assert_eq!(payloads.len(), 3, "expected 3 log records, got {payloads:?}");
    let messages: Vec<&str> =
        payloads.iter().map(|value| value["message"].as_str().unwrap()).collect();
    assert_eq!(messages, vec!["a", "plain text line", "b"]);
    assert_eq!(payloads[0]["level"], 2);
    assert_eq!(payloads[1]["level"], 0);
    assert_eq!(payloads[1]["kind"], "text");
    assert_eq!(payloads[2]["level"], 3);
    assert_eq!(payloads[0]["name"], role);

    std::fs::remove_dir_all(&dir).ok();
}
