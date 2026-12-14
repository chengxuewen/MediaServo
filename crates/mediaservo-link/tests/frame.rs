//! Task 1: branded ID + FrameMeta tests.

use mediaservo_link::{FrameMeta, FrameTopic};

#[test]
fn topic_wildcard_match() {
    let t = FrameTopic::new("video/raw/front");
    assert!(t.matches("video/raw/*"), "video/raw/* must match video/raw/front");
    assert!(t.matches("video/*"), "video/* must cover both stages");
    assert!(t.matches("video/raw/front"), "exact match must hold");
    assert!(!t.matches("telemetry/*"), "a sibling family must not match");
    assert!(!t.matches("vision/*"), "the analysis family must stay separate from the pixel tree");
    assert!(!t.matches("video/raw"), "a shorter exact string must not match a deeper topic");
    // Stage isolation: the processed-frame family is not the raw family.
    assert!(!FrameTopic::new("video/proc/s0").matches("video/raw/*"));
}

#[test]
fn frame_meta_has_format_and_version_roundtrip() {
    let m = FrameMeta {
        seq: 7,
        width: 1920,
        height: 1080,
        format: 1, // I420
        version: FrameMeta::WIRE_VERSION,
        is_keyframe: true,
        ts_mono_ns: 123,
        ts_epoch_ns: 456,
    };
    let bytes = m.encode();
    assert_eq!(bytes.len(), FrameMeta::WIRE_LEN);
    let d = FrameMeta::decode(&bytes).unwrap();
    assert_eq!(d, m, "roundtrip must be lossless");
    assert_eq!(
        (d.format, d.version),
        (1, FrameMeta::WIRE_VERSION),
        "format/version fields must survive"
    );
    assert!(d.is_keyframe);
}

#[test]
fn frame_meta_decode_rejects_short_buffer() {
    let short = [0u8; 4];
    assert!(FrameMeta::decode(&short).is_err(), "a too-short buffer must error");
}
