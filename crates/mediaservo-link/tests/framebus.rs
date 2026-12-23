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

fn meta_v1(width: u32, height: u32, seq: u64) -> FrameMeta {
    FrameMeta {
        seq,
        width,
        height,
        format: 1,
        version: 1,
        is_keyframe: seq == 1,
        ts_mono_ns: seq * 100,
        ts_epoch_ns: seq * 200,
    }
}

fn i420_payload(width: u32, height: u32, fill: u8) -> Vec<u8> {
    vec![fill; (width * height * 3 / 2) as usize]
}

fn msf1_ext(width: u32, height: u32, payload_len: usize) -> Vec<u8> {
    mediaservo_link::frame_v1::ext_for_packed_i420(width, height, payload_len)
        .expect("packed I420 extension")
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
    let meta = meta_v1(4, 2, 1);
    let payload = i420_payload(4, 2, 0x5a);
    let ext = msf1_ext(4, 2, payload.len());
    bus_pub.publish_segments(&topic, &[&ext, &payload], &meta).unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await; // debug: check for a timing issue
    let frame = tokio::time::timeout(std::time::Duration::from_secs(3), stream.recv())
        .await
        .expect("recv timeout")
        .expect("frame");
    assert_eq!(frame.payload_i420().unwrap(), payload.as_slice());
    assert_eq!(frame.meta().seq, 1);
    assert_eq!(frame.meta().width, 4);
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
    let meta = meta_v1(4, 2, 1);
    let payload = i420_payload(4, 2, 0x11);
    let ext = msf1_ext(4, 2, payload.len());
    bus_a.publish_segments(&topic, &[&ext, &payload], &meta).unwrap();
    // node B publishes the same topic -> TopicConflict (D239)
    let (tok_b, vk_b) = token(Role::Capture, "capture-b");
    let bus_b = FrameBus::attach("", &tok_b, &vk_b).unwrap();
    let err = bus_b.publish_segments(&topic, &[&ext, &payload], &meta).unwrap_err();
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
    let meta = meta_v1(4, 2, 1);
    let payload = i420_payload(4, 2, 0x22);
    let ext = msf1_ext(4, 2, payload.len());
    bus.publish_segments(&topic, &[&ext, &payload], &meta).unwrap();
    bus.publish_segments(&topic, &[&ext, &payload], &meta).unwrap(); // republishing from the same node must be allowed
}

#[test]
fn probe_matches_own_service_builder_config() {
    // Review fix: probe used buffer=1 while topic_service used buffer=2, making our own
    // services look Incompatible. Both must share the same builder settings now.
    let (tok, vk) = token(Role::Capture, "capture-probe");
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let topic = FrameTopic::new(format!("video/raw/probe-{}", std::process::id()));
    let meta = meta_v1(4, 2, 1);
    let payload = i420_payload(4, 2, 0x33);
    let ext = msf1_ext(4, 2, payload.len());
    bus.publish_segments(&topic, &[&ext, &payload], &meta).unwrap();
    assert_eq!(bus.probe_topic_live(&topic), TopicLive::Publishers(1));
    assert_eq!(bus.probe_publishers(&topic), TopicLive::Publishers(1));
}

#[tokio::test]
async fn publish_segments_scatter_layout_exact() {
    let (tok_pub, vk_pub) = token(Role::Capture, "capture-scatter");
    let bus_pub = FrameBus::attach("", &tok_pub, &vk_pub).unwrap();
    let (tok_sub, vk_sub) = token(Role::Processor, "proc-scatter");
    let bus_sub = FrameBus::attach("", &tok_sub, &vk_sub).unwrap();
    let topic = FrameTopic::new(format!("video/raw/scatter-{}", std::process::id()));
    let stream = bus_sub.subscribe(&topic).unwrap();
    let meta = meta_v1(4, 2, 42);
    let payload = i420_payload(4, 2, 0x44);
    let ext = msf1_ext(4, 2, payload.len());
    let mut segments: Vec<&[u8]> = vec![&ext, &payload[..4], &[], &payload[4..]];
    segments.retain(|s| !s.is_empty());
    bus_pub.publish_segments(&topic, &segments, &meta).unwrap();
    let frame = tokio::time::timeout(std::time::Duration::from_secs(3), stream.recv())
        .await
        .expect("recv timeout")
        .expect("frame");
    assert_eq!(frame.meta(), &meta);
    assert_eq!(frame.payload_i420().unwrap(), payload.as_slice());
}
#[tokio::test]
async fn publish_oversize_is_rejected_without_delivery() {
    let (tok_pub, vk_pub) = token(Role::Capture, "capture-oversize");
    let bus_pub = FrameBus::attach("", &tok_pub, &vk_pub).unwrap();
    let (tok_sub, vk_sub) = token(Role::Processor, "proc-oversize");
    let bus_sub = FrameBus::attach("", &tok_sub, &vk_sub).unwrap();
    let topic = FrameTopic::new(format!("video/raw/oversize-{}", std::process::id()));
    let stream = bus_sub.subscribe(&topic).unwrap();
    let oversized = vec![0u8; 4 * 1024 * 1024];
    let err = bus_pub.publish(&topic, &oversized, &meta_v1(4, 2, 1)).unwrap_err();
    assert!(matches!(err, LinkError::Bus(_)), "oversize must be a bus error: {err:?}");
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(150), stream.recv()).await.is_err(),
        "rejected oversize publish must not deliver a frame"
    );
}
#[tokio::test]
async fn publish_with_payload_uninit_success_and_error_drops_loan() {
    let (tok_pub, vk_pub) = token(Role::Capture, "capture-uninit");
    let bus_pub = FrameBus::attach("", &tok_pub, &vk_pub).unwrap();
    let (tok_sub, vk_sub) = token(Role::Processor, "proc-uninit");
    let bus_sub = FrameBus::attach("", &tok_sub, &vk_sub).unwrap();
    let topic = FrameTopic::new(format!("video/raw/uninit-{}", std::process::id()));
    let stream = bus_sub.subscribe(&topic).unwrap();
    let meta = meta_v1(4, 2, 9);
    let pattern: Vec<u8> = (0..12u8).map(|i| i.wrapping_mul(3)).collect();
    let ext = msf1_ext(4, 2, pattern.len());
    let prefix: &[u8] = &ext;
    // SAFETY: the closure initializes every byte of the loaned payload slice.
    unsafe {
        bus_pub
            .publish_with_payload_uninit(
                &topic,
                &[prefix],
                pattern.len(),
                &meta,
                |dst| -> Result<(), String> {
                    for (slot, &byte) in dst.iter_mut().zip(pattern.iter()) {
                        slot.write(byte);
                    }
                    Ok(())
                },
            )
            .unwrap();
    }
    let frame = tokio::time::timeout(std::time::Duration::from_secs(3), stream.recv())
        .await
        .expect("recv timeout")
        .expect("frame");
    assert_eq!(frame.payload_i420().unwrap(), pattern.as_slice());

    let passes = bus_pub.publish_write_passes();
    // SAFETY: closure deliberately returns Err after partial write; FrameBus must drop the loan.
    let err = unsafe {
        bus_pub.publish_with_payload_uninit(&topic, &[], 8, &meta, |dst| -> Result<(), String> {
            dst[0].write(1);
            Err("conversion failed".to_string())
        })
    }
    .unwrap_err();
    assert!(matches!(err, LinkError::Bus(_)), "fill error must surface as Bus error: {err:?}");
    assert_eq!(bus_pub.publish_write_passes(), passes, "failed fill must not count a send");
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(150), stream.recv()).await.is_err(),
        "errored fill must not deliver a partial frame"
    );
}
#[test]
fn publish_write_passes_match_frame_shape() {
    // CC38/S-9 write-count fixture: one SHM write pass per publish call (single-write v1 invariant).
    let (tok, vk) = token(Role::Capture, "capture-writepass");
    let bus = FrameBus::attach("", &tok, &vk).unwrap();
    let topic = FrameTopic::new(format!("video/raw/writepass-{}", std::process::id()));
    let meta = meta_v1(4, 2, 1);
    let payload = i420_payload(4, 2, 0x55);
    let ext = msf1_ext(4, 2, payload.len());
    bus.publish_segments(&topic, &[&ext, &payload], &meta).unwrap();
    assert_eq!(bus.publish_write_passes(), 1, "one frame = one SHM write pass");
    bus.publish_segments(&topic, &[&ext, &payload], &meta).unwrap();
    assert_eq!(bus.publish_write_passes(), 2, "one SHM write pass per frame (no dual publish)");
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
    let meta = meta_v1(16, 16, 7);
    let payload = i420_payload(16, 16, 9);
    let ext = msf1_ext(16, 16, payload.len());
    bus_pub.publish_segments(&topic, &[&ext, &payload], &meta).unwrap();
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
