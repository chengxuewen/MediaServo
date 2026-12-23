//! Multiproc-test child: attaches, publishes one 1080p I420 frame to the given topic.
//!
//! Usage: framebus_pub <topic>

use mediaservo_common::path_safe;
use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, FrameBus, FrameMeta, FrameTopic,
    NodeAcl, NodeId, Role,
};

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

fn main() {
    // A non-UTF-8 argument is an error, not "fall back to the default topic" (that would publish to
    // the wrong topic silently).
    let topic = path_safe::utf8_args_tail()
        .unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(2)
        })
        .into_iter()
        .next()
        .unwrap_or_else(|| "video/raw/mp".to_string());
    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let acl = NodeAcl::for_role(NodeId::new("capture-mp"), Role::Capture);
    let tok = CapabilityToken::sign(&acl, 3600, &sk).expect("sign token");
    let bus = FrameBus::attach("", &tok, &vk).expect("attach");
    // 1080p I420 = 1920*1080*3/2 = 3_110_400 bytes
    let frame = vec![0xABu8; 3_110_400];
    let ext = mediaservo_link::frame_v1::ext_for_packed_i420(1920, 1080, frame.len())
        .expect("1080p MSF1 extension");
    let topic_name = topic.clone();
    let meta = FrameMeta {
        seq: 7,
        width: 1920,
        height: 1080,
        format: 1,  // I420
        version: 1, // canonical MSF1 pixel wire major
        is_keyframe: true,
        ts_mono_ns: 0,
        ts_epoch_ns: 0,
    };
    let topic = FrameTopic::new(topic);
    bus.publish_segments(&topic, &[&ext, &frame], &meta).expect("publish");
    println!("published 3110400 bytes to {topic_name}");
}
