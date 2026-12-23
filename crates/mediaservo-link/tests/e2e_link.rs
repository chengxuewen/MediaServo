//! Task 6: e2e capture -> stitch -> push + ACL negatives + single publisher (D236/D239/D235).

use std::time::Duration;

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
async fn e2e_capture_stitch_push() {
    let suffix = std::process::id();
    let cam_topic = FrameTopic::new(format!("video/raw/e2e-{suffix}"));
    let stitched_topic = FrameTopic::new(format!("video/proc/e2e-{suffix}"));

    // capture node: Capture publishes raw frames (video/raw/*)
    let (tok_cap, vk_cap) = token(Role::Capture, "e2e-capture");
    let capture_bus = FrameBus::attach("", &tok_cap, &vk_cap).unwrap();

    // stitch node: Processor subscribes raw frames -> stitches -> publishes the processed stream (video/proc/*)
    let (tok_proc, vk_proc) = token(Role::Processor, "e2e-processor");
    let proc_bus = FrameBus::attach("", &tok_proc, &vk_proc).unwrap();
    let cam_stream = proc_bus.subscribe(&cam_topic).unwrap();

    // push node: Pusher subscribes the stitched stream
    let (tok_push, vk_push) = token(Role::Pusher, "e2e-pusher");
    let push_bus = FrameBus::attach("", &tok_push, &vk_push).unwrap();
    let stitched_sub = push_bus.subscribe(&stitched_topic).unwrap();

    // capture publishes raw frames (v1 MSF1)
    let cam_meta = FrameMeta {
        seq: 1,
        width: 4,
        height: 2,
        format: 1,
        version: 1,
        is_keyframe: true,
        ts_mono_ns: 0,
        ts_epoch_ns: 0,
    };
    let cam_payload = vec![0xCCu8; 12];
    let cam_ext = mediaservo_link::frame_v1::ext_for_packed_i420(4, 2, cam_payload.len()).unwrap();
    capture_bus.publish_segments(&cam_topic, &[&cam_ext, &cam_payload], &cam_meta).unwrap();

    // stitch node receives camera frames -> "stitch" (plain relay here, placeholder logic) -> publishes the stitched stream
    let cam_frame = tokio::time::timeout(Duration::from_secs(3), cam_stream.recv())
        .await
        .expect("recv cam timeout")
        .expect("cam frame");
    assert_eq!(cam_frame.meta().width, 4);
    let stitch_meta = FrameMeta {
        seq: 2,
        width: 8, // stitched width (placeholder)
        height: 2,
        format: 1,
        version: 1,
        is_keyframe: true,
        ts_mono_ns: 0,
        ts_epoch_ns: 0,
    };
    let stitch_payload = vec![0xDDu8; 24];
    let stitch_ext =
        mediaservo_link::frame_v1::ext_for_packed_i420(8, 2, stitch_payload.len()).unwrap();
    proc_bus
        .publish_segments(&stitched_topic, &[&stitch_ext, &stitch_payload], &stitch_meta)
        .unwrap();

    // push node receives the stitched frame
    let stitched = tokio::time::timeout(Duration::from_secs(3), stitched_sub.recv())
        .await
        .expect("recv stitched timeout")
        .expect("stitched frame");
    assert_eq!(stitched.meta().width, 8, "stitched frame should carry the stitched width");
    assert_eq!(stitched.meta().seq, 2);
    assert_eq!(stitched.payload_i420().unwrap(), stitch_payload.as_slice());
}

#[tokio::test]
async fn e2e_acl_negative() {
    let (tok_proc, vk_proc) = token(Role::Processor, "e2e-proc-neg");
    let proc_bus = FrameBus::attach("", &tok_proc, &vk_proc).unwrap();
    let err =
        proc_bus.publish(&FrameTopic::new("control/cmd"), &[1], &FrameMeta::default()).unwrap_err();
    assert!(matches!(err, LinkError::AclDenied { .. }), "processor must not publish control/cmd");
}

#[tokio::test]
async fn e2e_single_publisher_conflict() {
    let suffix = std::process::id();
    let topic = FrameTopic::new(format!("video/proc/e2e-conflict-{suffix}"));
    let (tok_a, vk_a) = token(Role::Processor, "e2e-proc-a");
    let bus_a = FrameBus::attach("", &tok_a, &vk_a).unwrap();
    let meta =
        FrameMeta { seq: 1, width: 4, height: 2, format: 1, version: 1, ..Default::default() };
    let payload = vec![1u8; 12];
    let ext = mediaservo_link::frame_v1::ext_for_packed_i420(4, 2, payload.len()).unwrap();
    bus_a.publish_segments(&topic, &[&ext, &payload], &meta).unwrap();
    let (tok_b, vk_b) = token(Role::Processor, "e2e-proc-b");
    let bus_b = FrameBus::attach("", &tok_b, &vk_b).unwrap();
    let err = bus_b.publish_segments(&topic, &[&ext, &payload], &meta).unwrap_err();
    assert!(matches!(err, LinkError::TopicConflict { .. }), "the second publisher must conflict");
}
