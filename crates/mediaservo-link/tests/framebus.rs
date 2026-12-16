//! Task 5: FrameBus single-process tests (roundtrip / ACL negatives / single publisher).

use mediaservo_link::error::TopicLive;
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameMeta, FrameTopic,
    LinkError, NodeAcl, NodeId, Role,
};

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

fn token(role: Role, node_id: &str) -> (CapabilityToken, Ed25519VerifyingKey) {
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new(node_id), role);
    (CapabilityToken::sign(&acl, 3600, &sk).unwrap(), vk)
}

#[tokio::test]
async fn pubsub_roundtrip() {
    // publisher: Capture (pub video/raw/*); subscriber: Processor (sub video/raw/*) - asymmetric roles (D237)
    let (tok_pub, vk_pub) = token(Role::Capture, "capture-fb0");
    let bus_pub = FrameBus::attach("", &tok_pub, &vk_pub).unwrap();
    let (tok_sub, vk_sub) = token(Role::Processor, "proc-fb0");
    let bus_sub = FrameBus::attach("", &tok_sub, &vk_sub).unwrap();
    let topic = FrameTopic::new(format!("video/raw/fb0-{}", std::process::id())); // unique name, avoids cross-run residue
    let stream = bus_sub.subscribe(&topic).unwrap();
    let meta = FrameMeta {
        seq: 1,
        width: 640,
        height: 480,
        format: 1, // I420
        version: FrameMeta::WIRE_VERSION,
        is_keyframe: true,
        ts_mono_ns: 100,
        ts_epoch_ns: 200,
    };
    bus_pub.publish(&topic, &[1u8, 2, 3], &meta).unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await; // debug: check for a timing issue
    let frame = tokio::time::timeout(std::time::Duration::from_secs(3), stream.recv())
        .await
        .expect("recv timeout")
        .expect("frame");
    assert_eq!(frame.payload(), &[1u8, 2, 3]);
    assert_eq!(frame.meta().seq, 1);
    assert_eq!(frame.meta().width, 640);
    assert!(frame.meta().is_keyframe);
}

#[tokio::test]
async fn acl_deny_publish() {
    let (tok, vk) = token(Role::Capture, "capture-fb1");
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let topic = FrameTopic::new("control/cmd");
    let err = bus.publish(&topic, &[1], &FrameMeta::default()).unwrap_err();
    assert!(
        matches!(err, LinkError::AclDenied { .. }),
        "capture must not publish control/cmd, got: {err:?}"
    );
}

#[tokio::test]
async fn acl_deny_subscribe() {
    let (tok, vk) = token(Role::Capture, "capture-fb2");
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let topic = FrameTopic::new("video/raw/fb2");
    let err = bus.subscribe(&topic).unwrap_err();
    assert!(matches!(err, LinkError::AclDenied { .. }), "capture must not subscribe, got: {err:?}");
}

#[tokio::test]
async fn single_publisher_conflict() {
    // node A publishes video/raw/fb3
    let (tok_a, vk_a) = token(Role::Capture, "capture-a");
    let bus_a = FrameBus::attach("", &tok_a, &vk_a).unwrap();
    let topic = FrameTopic::new("video/raw/fb3");
    bus_a.publish(&topic, &[1], &FrameMeta::default()).unwrap();
    // node B publishes the same topic -> TopicConflict (D239)
    let (tok_b, vk_b) = token(Role::Capture, "capture-b");
    let bus_b = FrameBus::attach("", &tok_b, &vk_b).unwrap();
    let err = bus_b.publish(&topic, &[2], &FrameMeta::default()).unwrap_err();
    assert!(
        matches!(err, LinkError::TopicConflict { .. }),
        "the second publisher must conflict, got: {err:?}"
    );
}

#[tokio::test]
async fn same_node_republish_allowed() {
    let (tok, vk) = token(Role::Capture, "capture-same");
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let topic = FrameTopic::new("video/raw/fb4");
    bus.publish(&topic, &[1], &FrameMeta::default()).unwrap();
    bus.publish(&topic, &[2], &FrameMeta::default()).unwrap(); // republishing from the same node must be allowed
}

#[test]
fn probe_matches_own_service_builder_config() {
    // Review fix: probe used buffer=1 while topic_service used buffer=2, making our own
    // services look Incompatible. Both must share the same builder settings now.
    let (tok, vk) = token(Role::Capture, "capture-probe");
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let topic = FrameTopic::new(format!("video/raw/probe-{}", std::process::id()));
    bus.publish(&topic, &[1, 2, 3], &FrameMeta::default()).unwrap();
    assert_eq!(bus.probe_topic_live(&topic), TopicLive::Publishers(1));
}

#[test]
fn publish_write_passes_match_frame_shape() {
    // CC38/S-9 write-count fixture: one SHM write pass per publish call.
    // legacy_v0 on = v0 publish + v1 publish_segments = 2 passes/frame;
    // legacy_v0 off (v1 only) = 1 pass/frame.
    let (tok, vk) = token(Role::Capture, "capture-writepass");
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let topic = FrameTopic::new(format!("video/raw/writepass-{}", std::process::id()));
    let meta = FrameMeta::default();
    bus.publish(&topic, &[1, 2, 3], &meta).unwrap();
    bus.publish_segments(&topic, &[&[4, 5], &[6, 7]], &meta).unwrap();
    assert_eq!(bus.publish_write_passes(), 2, "v0+v1 frame = two SHM write passes");
    bus.publish_segments(&topic, &[&[8, 9], &[10, 11]], &meta).unwrap();
    assert_eq!(bus.publish_write_passes(), 3, "v1-only frame = one SHM write pass per frame");
}

#[tokio::test]
async fn many_subscribers_share_single_source_topic() {
    // regression pin (09-21 cap incident): 8+ streams sharing one source = legal under D282 defaults;
    // with iceoryx2's default max_subscribers=8, the 9th subscription always explodes with ExceedsMaxSupportedSubscribers.
    // after raising to 32: 10 subscribers coexist + publish connectivity pinned.
    let (tok_pub, vk_pub) = token(Role::Capture, "capture-fbcap");
    let bus_pub = FrameBus::attach("", &tok_pub, &vk_pub).unwrap();
    let topic = FrameTopic::new(format!("video/raw/fbcap-{}", std::process::id()));
    let mut subs = Vec::new();
    for i in 0..10 {
        let (tok, vk) = token(Role::Processor, &format!("proc-fbcap-{i}"));
        let bus = FrameBus::attach("", &tok, &vk).unwrap();
        let stream = bus.subscribe(&topic).unwrap();
        subs.push((bus, stream));
    }
    let meta = FrameMeta {
        seq: 7,
        width: 16,
        height: 16,
        format: 1,
        version: FrameMeta::WIRE_VERSION,
        is_keyframe: true,
        ts_mono_ns: 1,
        ts_epoch_ns: 2,
    };
    bus_pub.publish(&topic, &[9u8; 4], &meta).unwrap();
    // latest-slot overwrite semantics: everyone must receive the frame
    for (i, (_, stream)) in subs.iter().enumerate() {
        let frame = tokio::time::timeout(std::time::Duration::from_secs(3), stream.recv())
            .await
            .unwrap_or_else(|_| {
                panic!("subscriber #{i} got no frame (capacity/connectivity anomaly)")
            })
            .unwrap_or_else(|| panic!("subscriber #{i} stream closed"));
        assert_eq!(frame.meta().seq, 7);
    }
}
