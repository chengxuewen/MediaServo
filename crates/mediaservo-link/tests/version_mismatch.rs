//! Version/capability/service-attribute contract tests (S3/S12).

use std::sync::atomic::{AtomicU64, Ordering};

use iceoryx2::prelude::*;
use iceoryx2::service::attribute::{AttributeKey, AttributeValue};
use mediaservo_link::error::TopicLive;
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameMeta, FrameTopic,
    LinkError, NodeAcl, NodeId, Role,
};

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

static SEQ: AtomicU64 = AtomicU64::new(0);

fn test_config() -> Config {
    let mut config = Config::global_config().clone();
    if let Ok(root) = std::env::var("MEDIASERVO_FRAMEBUS_ROOT")
        && !root.is_empty()
    {
        let root = if root.ends_with('/') { root } else { format!("{root}/") };
        let _ = std::fs::create_dir_all(&root);
        config.global.set_root_path(&Path::new(root.as_bytes()).unwrap());
    }
    if let Ok(prefix) = std::env::var("MEDIASERVO_FRAMEBUS_PREFIX")
        && !prefix.is_empty()
    {
        config.global.prefix = FileName::new(prefix.as_bytes()).unwrap();
    }
    config
}

fn unique(prefix: &str) -> String {
    format!("{prefix}-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))
}

fn token_with(role: Role, node_id: &str, wires: Vec<u8>) -> (CapabilityToken, Ed25519VerifyingKey) {
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new(node_id), role);
    (CapabilityToken::sign_with_wire_versions(&acl, 3600, &sk, wires).unwrap(), vk)
}

fn v1_meta(w: u32, h: u32, seq: u64) -> FrameMeta {
    FrameMeta {
        seq,
        width: w,
        height: h,
        format: 1,
        version: 1,
        is_keyframe: true,
        ts_mono_ns: 0,
        ts_epoch_ns: 0,
    }
}

fn v1(meta: &FrameMeta, payload: &[u8]) -> Vec<u8> {
    let ext =
        mediaservo_link::frame_v1::ext_for_packed_i420(meta.width, meta.height, payload.len())
            .expect("packed I420 ext");
    let mut out = ext;
    out.extend_from_slice(payload);
    out
}

#[tokio::test]
async fn v0_only_token_rejected_on_pixel_but_allowed_on_json() {
    let (tok, vk) = token_with(Role::Capture, "v0-pixel", vec![0]);
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let topic = FrameTopic::new(mediaservo_link::catalog::video_raw(&unique("vm")));
    let meta = v1_meta(4, 2, 1);
    let payload = vec![0u8; 12];
    let frame = v1(&meta, &payload);
    let err = bus.publish(&topic, &frame, &meta).unwrap_err();
    assert!(
        matches!(err, LinkError::VersionMismatch { required: 1, ref available, .. } if available == &vec![0]),
        "v0-only token must be rejected on pixel publish: {err:?}"
    );

    // JSON/telemetry topic on the same v0-only token is not behind the pixel gate.
    let json_topic = FrameTopic::new(mediaservo_link::catalog::telemetry_video(&unique("vm")));
    let json_meta = FrameMeta {
        seq: 1,
        format: FrameMeta::FORMAT_JSON,
        version: 0,
        ts_epoch_ns: 1,
        ..Default::default()
    };
    bus.publish(&json_topic, br#"{"state":"ok"}"#, &json_meta)
        .expect("JSON/telemetry topic must not be blocked by the pixel version gate");
    bus.close().unwrap();
}

#[tokio::test]
async fn mixed_token_reads_pixel_and_json() {
    let (tok_pub, vk_pub) = token_with(Role::Capture, "mixed-pub", vec![0, 1]);
    let bus_pub = FrameBus::attach("", &tok_pub, &vk_pub).unwrap();
    let (tok_sub, vk_sub) = token_with(Role::Monitor, "mixed-sub", vec![0, 1]);
    let bus_sub = FrameBus::attach("", &tok_sub, &vk_sub).unwrap();

    let topic = FrameTopic::new(mediaservo_link::catalog::video_raw(&unique("vm")));
    let stream = bus_sub.subscribe(&topic).unwrap();
    let meta = v1_meta(4, 2, 7);
    let payload = vec![0x42u8; 12];
    let frame = v1(&meta, &payload);
    bus_pub.publish(&topic, &frame, &meta).unwrap();
    let got = tokio::time::timeout(std::time::Duration::from_secs(3), stream.recv())
        .await
        .expect("recv timeout")
        .expect("frame");
    assert_eq!(got.payload_i420().unwrap(), payload.as_slice());

    let json_topic = FrameTopic::new(mediaservo_link::catalog::telemetry_video(&unique("vm")));
    let json_stream = bus_sub.subscribe(&json_topic).unwrap();
    let json_meta = FrameMeta {
        seq: 2,
        format: FrameMeta::FORMAT_JSON,
        version: 0,
        ts_epoch_ns: 2,
        ..Default::default()
    };
    bus_pub.publish(&json_topic, br#"{"fps":30}"#, &json_meta).unwrap();
    let got_json = tokio::time::timeout(std::time::Duration::from_secs(3), json_stream.recv())
        .await
        .expect("recv json timeout")
        .expect("json frame");
    assert_eq!(got_json.payload(), br#"{"fps":30}"#);
    bus_sub.close().unwrap();
    bus_pub.close().unwrap();
}

#[tokio::test]
async fn local_caps_missing_wire_versions_blocks_pixels_only() {
    let dir = std::env::temp_dir();
    let caps_old = dir.join(format!("ms-caps-old-{}.json", unique("x")));
    let caps_new = dir.join(format!("ms-caps-new-{}.json", unique("x")));
    std::fs::write(&caps_old, r#"{"open_subscribe":["video/raw/*","telemetry/*"]}"#).unwrap();
    std::fs::write(&caps_new, r#"{"wire_versions":[0,1],"open_subscribe":["video/raw/*"]}"#)
        .unwrap();

    let topic = FrameTopic::new(mediaservo_link::catalog::video_raw(&unique("caps")));
    let old_bus = FrameBus::attach_local(caps_old.to_str().unwrap()).unwrap();
    let err = old_bus.subscribe(&topic).unwrap_err();
    assert!(
        matches!(err, LinkError::VersionMismatch { required: 1, ref available, .. } if available == &vec![0]),
        "missing caps field must default to [0]: {err:?}"
    );
    let json_topic = FrameTopic::new(mediaservo_link::catalog::telemetry_video(&unique("caps")));
    old_bus.subscribe(&json_topic).expect("JSON topic remains readable with old caps");
    old_bus.close().unwrap();

    let new_bus = FrameBus::attach_local(caps_new.to_str().unwrap()).unwrap();
    new_bus.subscribe(&topic).expect("caps with [0,1] must read pixels");
    new_bus.close().unwrap();
    let _ = std::fs::remove_file(caps_old);
    let _ = std::fs::remove_file(caps_new);
}

#[tokio::test]
async fn non_i420_and_v0_pixel_publish_rejected() {
    let (tok, vk) = token_with(Role::Capture, "fmt", vec![0, 1]);
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let topic = FrameTopic::new(mediaservo_link::catalog::video_raw(&unique("fmt")));

    let mut nv12 = v1_meta(4, 2, 1);
    nv12.format = FrameMeta::FORMAT_NV12;
    let err = bus.publish(&topic, &[0u8; 68 + 12], &nv12).unwrap_err();
    assert!(matches!(err, LinkError::Bus(_)), "NV12 must be rejected this round: {err:?}");

    let mut rgba = v1_meta(4, 2, 1);
    rgba.format = FrameMeta::FORMAT_RGBA;
    let err = bus.publish(&topic, &[0u8; 68 + 12], &rgba).unwrap_err();
    assert!(matches!(err, LinkError::Bus(_)), "RGBA must be rejected this round: {err:?}");

    let v0 = FrameMeta { version: 0, width: 4, height: 2, format: 1, ..Default::default() };
    let err = bus.publish(&topic, &[0u8; 12], &v0).unwrap_err();
    assert!(matches!(err, LinkError::VersionMismatch { required: 1, .. }), "{err:?}");
    bus.close().unwrap();
}

#[test]
fn subscriber_only_service_probe_reports_zero_publishers() {
    let (tok, vk) = token_with(Role::Processor, "sub-only", vec![0, 1]);
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let topic = FrameTopic::new(mediaservo_link::catalog::video_raw(&unique("subonly")));
    let _stream = bus.subscribe(&topic).unwrap();
    assert_eq!(bus.probe_publishers(&topic), TopicLive::Publishers(0));
    let listed = FrameBus::list_topics().unwrap();
    let found = listed.iter().find(|t| t.topic == topic).expect("subscriber service listed");
    assert_eq!(found.schema, mediaservo_link::catalog::PIXEL_SCHEMA);
    assert_eq!(found.wire_major, 1);
    bus.close().unwrap();
}

#[test]
fn service_missing_or_wrong_attributes_fails_explicitly() {
    // 1) Existing service without attributes -> MissingAttributes.
    let missing_topic = mediaservo_link::catalog::video_raw(&unique("noattr"));
    let node =
        NodeBuilder::new().config(&test_config()).create::<ipc_threadsafe::Service>().unwrap();
    let name = missing_topic.as_str().try_into().unwrap();
    let _service = node
        .service_builder(&name)
        .publish_subscribe::<[u8]>()
        .subscriber_max_buffer_size(2)
        .subscriber_max_borrowed_samples(2)
        .enable_safe_overflow(true)
        .max_publishers(1)
        .max_subscribers(32)
        .create()
        .unwrap();
    let (tok, vk) = token_with(Role::Capture, "attr-missing", vec![0, 1]);
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let meta = v1_meta(4, 2, 1);
    let payload = vec![0u8; 12];
    let frame = v1(&meta, &payload);
    let err = bus.publish(&FrameTopic::new(missing_topic.as_str()), &frame, &meta);
    assert!(matches!(err, Err(LinkError::MissingAttributes { .. })), "missing attrs: {err:?}");
    bus.close().unwrap();
    drop(_service);
    drop(node);

    // 2) Existing service with conflicting wire.major -> VersionMismatch.
    let wrong_topic = mediaservo_link::catalog::video_raw(&unique("wrongattr"));
    let def = |k: &str, v: &str| {
        let k: AttributeKey = k.try_into().unwrap();
        let v: AttributeValue = v.try_into().unwrap();
        (k, v)
    };
    let mut spec = AttributeSpecifier::new();
    let canonical = mediaservo_link::catalog::spec("video/raw/x").unwrap();
    for (k, v) in canonical.attributes() {
        let v = if k == "wire.major" { "0".to_string() } else { v };
        let (key, value) = def(k, &v);
        spec = spec.define(&key, &value).unwrap();
    }
    let node2 =
        NodeBuilder::new().config(&test_config()).create::<ipc_threadsafe::Service>().unwrap();
    let name2 = wrong_topic.as_str().try_into().unwrap();
    let _service2 = node2
        .service_builder(&name2)
        .publish_subscribe::<[u8]>()
        .subscriber_max_buffer_size(2)
        .subscriber_max_borrowed_samples(2)
        .enable_safe_overflow(true)
        .max_publishers(1)
        .max_subscribers(32)
        .create_with_attributes(&spec)
        .unwrap();
    let (tok2, vk2) = token_with(Role::Capture, "attr-wrong", vec![0, 1]);
    let bus2 = FrameBus::attach("", &tok2, &vk2).unwrap();
    let err = bus2.publish(&FrameTopic::new(wrong_topic.as_str()), &frame, &meta);
    assert!(
        matches!(err, Err(LinkError::VersionMismatch { .. })),
        "wrong attrs must report VersionMismatch: {err:?}"
    );
    bus2.close().unwrap();
}
