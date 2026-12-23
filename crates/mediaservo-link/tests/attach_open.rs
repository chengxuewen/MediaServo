//! link-open-subscribe B1: credential-free `attach_open` contract.
//!
//! These tests pin the *gate* behaviour (empty list / out-of-preset / malformed topic) plus the
//! prefix boundaries of the Monitor preset, all through the real `attach_open` entry rather than
//! a duplicated predicate (adjudication C). A successful attach builds a bus, which is fine here.

use mediaservo_link::{FrameBus, LinkError};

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
    // Ruling 11: the read surface is hard-limited to the Monitor preset (video/*, telemetry/*, diag/log/*).
    for topic in ["vision/cam0", "control/telemetry", "status/host"] {
        match FrameBus::attach_open([topic]) {
            Ok(_) => panic!("{topic}: out-of-preset topic must be denied"),
            Err(LinkError::AclDenied { topic: denied, ref allowed, live, .. }) => {
                assert_eq!(denied, topic);
                // Adjudication 14=A: this path has no node yet, so it must not claim liveness.
                assert!(live.is_none(), "{topic}: attach_open must not probe liveness");
                assert!(!allowed.is_empty(), "{topic}: denial must list the allowed patterns");
            }
            Err(other) => panic!("{topic}: expected AclDenied, got {other:?}"),
        }
    }
}

#[test]
fn malformed_topic_is_rejected() {
    // O8: `FrameTopic::new` does not validate; a blank/padded element would silently match
    // nothing (zero frames) instead of failing.
    for topic in ["", "   ", "/video/raw/cam0", "video/raw/cam0/", "video//raw/cam0"] {
        match FrameBus::attach_open([topic]) {
            Ok(_) => panic!("{topic}: malformed topic must be rejected"),
            Err(LinkError::Attach(msg)) => assert!(msg.contains("invalid topic"), "{topic}: {msg}"),
            Err(other) => panic!("{topic}: expected Attach, got {other:?}"),
        }
    }
}

#[test]
fn monitor_preset_boundaries_are_behavioural() {
    // Behavioural replacement for the old predicate-copy test (adjudication C): drive the real
    // entry, so the assertion pins production code rather than a duplicated lambda. The
    // credential-free bus builds its own Monitor ACL, so an admitted topic returns Ok and any
    // non-Monitor family returns AclDenied.
    let allowed = |t: &str| FrameBus::attach_open([t]).is_ok();
    let denied = |t: &str| matches!(FrameBus::attach_open([t]), Err(LinkError::AclDenied { .. }));
    // admit shapes: family itself, subtree, wildcard. `video/*` now covers both stages,
    // and the stage wildcard covers the v1 dialect too (adjudication 3=A).
    for ok in [
        "video/raw/cam0",
        "video/proc/s0",
        "video/*",
        "video/raw/*",
        "telemetry/video/cam0",
        "telemetry/stream/s0",
        "telemetry/*",
        "diag/log/agent",
    ] {
        assert!(allowed(ok), "should admit {ok}");
    }
    for bad_catalog in ["video/cam0", "video/raw/v1/cam0"] {
        match FrameBus::attach_open([bad_catalog]) {
            Err(LinkError::Attach(msg)) => {
                assert!(msg.contains("catalog"), "{bad_catalog}: {msg}");
            }
            Err(other) => panic!("{bad_catalog}: expected Attach, got {other:?}"),
            Ok(_) => panic!("{bad_catalog}: legacy/non-catalog topic must be rejected"),
        }
    }
    // deny: other families and prefix look-alikes that are not family boundaries
    for bad in [
        "video",
        "telemetry",
        "vision/x",
        "control/cmd",
        "status/x",
        "videos/x",
        "telex",
        "videox/y",
        "telemetryx",
    ] {
        assert!(denied(bad), "must deny {bad}");
    }
}

#[test]
fn node_ids_are_unique_per_process() {
    // Real two-bus check (review A3): compares production node ids, so a fixed id would fail
    // here. Both buses subscribe to an admitted topic; each is closed so the registry is clean.
    let a = FrameBus::attach_open(["video/raw/probe"]).expect("first bus");
    let b = FrameBus::attach_open(["video/raw/probe"]).expect("second bus");
    assert_ne!(a.node_id(), b.node_id(), "two credential-free buses must not share a node id");
    let id = a.node_id().as_str().to_string();
    assert!(id.starts_with(&format!("local-{}-", std::process::id())), "unexpected id shape: {id}");
    a.close().expect("close first");
    b.close().expect("close second");
}
