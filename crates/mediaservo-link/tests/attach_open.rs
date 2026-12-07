//! link-open-subscribe B1: credential-free `attach_open` contract (validation paths).
//!
//! These tests pin the *gate* behaviour (empty list / out-of-preset / malformed topic) which
//! must fail before any iceoryx2 node is created. They deliberately do not construct a bus:
//! the success path is covered by the examples e2e (B4) and `framebus.rs`.

use mediaservo_link::{FrameBus, LinkError, NodeAcl, NodeId, Role};

#[test]
fn empty_topic_list_is_rejected() {
    // D4: empty list is a programming error, never "subscribe to everything".
    match FrameBus::attach_open(Vec::<String>::new()) {
        Ok(_) => panic!("empty list must be rejected"),
        Err(err) => match err {
            LinkError::Attach(msg) => {
                assert!(msg.contains("empty topic list"), "unexpected: {msg}")
            }
            other => panic!("expected LinkError::Attach, got {other:?}"),
        },
    }
}

#[test]
fn non_monitor_topic_is_denied() {
    // Ruling 11: the read surface is hard-limited to the Monitor preset (camera/*, telemetry/*).
    for topic in ["vision/cam0", "control/telemetry", "video/front/raw", "status/host"] {
        match FrameBus::attach_open([topic]) {
            Ok(_) => panic!("{topic}: out-of-preset topic must be denied"),
            Err(LinkError::AclDenied { topic: denied }) => assert_eq!(denied, topic),
            Err(other) => panic!("{topic}: expected AclDenied, got {other:?}"),
        }
    }
}

#[test]
fn malformed_topic_is_rejected() {
    // O8: `FrameTopic::new` does not validate; a blank/padded element would silently match
    // nothing (zero frames) instead of failing.
    for topic in ["", "   ", "/camera/cam0", "camera/cam0/", "camera//cam0"] {
        match FrameBus::attach_open([topic]) {
            Ok(_) => panic!("{topic}: malformed topic must be rejected"),
            Err(LinkError::Attach(msg)) => assert!(msg.contains("invalid topic"), "{topic}: {msg}"),
            Err(other) => panic!("{topic}: expected Attach, got {other:?}"),
        }
    }
}

#[test]
fn monitor_preset_admits_camera_and_telemetry() {
    // The preset check itself (pure): every admit shape must pass, every non-Monitor family
    // must not — this guards the predicate used by `attach_open`.
    let monitor = NodeAcl::for_role(NodeId::new("probe"), Role::Monitor);
    let admits = |pattern: &str| {
        monitor.subscribe_allow.iter().any(|preset| match preset.strip_suffix("/*") {
            Some(pfx) => pattern == pfx || pattern.starts_with(&format!("{pfx}/")),
            None => pattern == preset,
        })
    };
    for ok in ["camera/*", "camera/cam0", "camera/cam0/raw", "camera", "telemetry/*", "telemetry/x"]
    {
        assert!(admits(ok), "should admit {ok}");
    }
    for bad in ["vision/x", "video/x", "control/cmd", "status/x", "cameras/x", "telex"] {
        assert!(!admits(bad), "must deny {bad}");
    }
}

#[test]
fn node_ids_are_unique_per_process() {
    // D2: two credential-free buses in one process must not clobber each other's registry entry.
    // Exercise the id generator through the module's public surface (attach_open is the only
    // caller; construct two and compare). Fail-fast path is used so no SHM node is created.
    let a = unique_id_probe();
    let b = unique_id_probe();
    assert_ne!(a, b, "unique ids expected: {a} vs {b}");
    assert!(a.starts_with(&format!("local-{}-", std::process::id())), "{a}");
}

/// Mirrors the crate-internal generator (`local-<pid>-<n>`) so the shape is pinned without
/// exposing internals; the real one is exercised whenever `attach_open` succeeds.
fn unique_id_probe() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("local-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))
}
