//! Task 2: static ACL permission-matrix tests (D237 + E2 extension).

use mediaservo_link::{FrameTopic, NodeAcl, NodeId, Role};

fn acl(role: Role) -> NodeAcl {
    NodeAcl::for_role(NodeId::new("n0"), role)
}

#[test]
fn capture_pub_raw_not_control_no_sub() {
    let a = acl(Role::Capture);
    assert!(a.can_publish(&FrameTopic::new("video/raw/front")));
    assert!(!a.can_publish(&FrameTopic::new("control/cmd")));
    assert!(!a.can_subscribe(&FrameTopic::new("video/raw/front")), "capture must not subscribe");
}

#[test]
fn only_capture_publishes_camera_state_even_with_old_wildcard() {
    let capture = acl(Role::Capture);
    assert!(capture.can_publish(&FrameTopic::new("telemetry/video/cam0")));
    for role in [Role::Pusher, Role::Recorder, Role::Control, Role::Monitor, Role::Processor] {
        let mut a = NodeAcl::for_role(NodeId::new("old"), role);
        a.publish_allow = vec!["telemetry/*".into(), "diag/log/*".into()];
        assert!(
            !a.can_publish(&FrameTopic::new("telemetry/video/cam0")),
            "role {role:?} must not publish telemetry/video/*"
        );
    }
}

#[test]
fn processor_sub_raw_pub_proc() {
    let a = acl(Role::Processor);
    assert!(a.can_subscribe(&FrameTopic::new("video/raw/front")));
    assert!(a.can_publish(&FrameTopic::new("video/proc/stitched")), "derived topic (D239)");
    assert!(!a.can_publish(&FrameTopic::new("control/cmd")));
}

#[test]
fn pusher_sub_not_pub() {
    let a = acl(Role::Pusher);
    assert!(a.can_subscribe(&FrameTopic::new("video/raw/front")));
    assert!(a.can_subscribe(&FrameTopic::new("video/proc/stitched")));
    // F3: pusher node subscribes vision results (vision/<camera-id>, D-H8 chain)
    assert!(a.can_subscribe(&FrameTopic::new("vision/cam0")));
    // CC27: pusher reads camera state telemetry/video/<id>; S-5/N3=B: not telemetry/stream/*.
    assert!(a.can_subscribe(&FrameTopic::new("telemetry/video/cam0")));
    assert!(!a.can_subscribe(&FrameTopic::new("telemetry/stream/s0")));
    // telemetry/* publish permission (push-status reporting, E2 design)
    assert!(a.can_publish(&FrameTopic::new("telemetry/stream/s0")));
    assert!(a.can_publish(&FrameTopic::new("telemetry/x")));
    // CC25: only Capture may publish telemetry/video/*, even with an old telemetry/* wildcard.
    assert!(!a.can_publish(&FrameTopic::new("telemetry/video/cam0")));
    // no frame publish rights (neither stage)
    assert!(!a.can_publish(&FrameTopic::new("video/raw/front")));
    assert!(!a.can_publish(&FrameTopic::new("video/proc/x")));
    // one-way contract (host.rs build_acl passes explicit --topic for subscriber roles)
    assert!(!a.can_subscribe(&FrameTopic::new("control/cmd")));
}

#[test]
fn recorder_sub_not_pub() {
    let a = acl(Role::Recorder);
    assert!(a.can_subscribe(&FrameTopic::new("video/raw/front")));
    assert!(a.can_subscribe(&FrameTopic::new("video/proc/stitched")));
    // F3: streamer token defaults to Recorder (C2 legacy) -> subscribes vision results (D-H8)
    assert!(a.can_subscribe(&FrameTopic::new("vision/cam0")));
    assert!(!a.can_publish(&FrameTopic::new("video/raw/front")));
    // E2 push-status reporting (streamer token defaults to Recorder, C2 legacy)
    assert!(a.can_publish(&FrameTopic::new("telemetry/stream/s0")));
}

#[test]
fn control_pub_cmd_sub_telemetry_status() {
    let a = acl(Role::Control);
    assert!(a.can_publish(&FrameTopic::new("control/cmd")));
    assert!(!a.can_publish(&FrameTopic::new("video/raw/front")));
    assert!(a.can_subscribe(&FrameTopic::new("control/telemetry")));
    assert!(a.can_subscribe(&FrameTopic::new("status/x")));
    assert!(!a.can_subscribe(&FrameTopic::new("video/raw/front")));
}

#[test]
fn perception_pub_perception_sub_raw() {
    let a = acl(Role::Perception);
    assert!(a.can_publish(&FrameTopic::new("perception/objects")));
    // F3: ROS vision node publishes vision/<camera-id> (D-H7/D-H8, single-source bridge config)
    assert!(a.can_publish(&FrameTopic::new("vision/cam0")));
    assert!(a.can_subscribe(&FrameTopic::new("video/raw/front")));
    assert!(!a.can_publish(&FrameTopic::new("video/proc/x")));
}

#[test]
fn puller_no_perm() {
    let a = acl(Role::Puller);
    assert!(!a.can_publish(&FrameTopic::new("video/raw/x")));
    assert!(!a.can_subscribe(&FrameTopic::new("video/raw/x")));
}

#[test]
fn monitor_sub_frames_and_stats_data_plane_no_pub() {
    let a = acl(Role::Monitor);
    assert!(a.can_subscribe(&FrameTopic::new("video/raw/front")));
    assert!(a.can_subscribe(&FrameTopic::new("telemetry/stream/s0")));
    assert!(!a.can_subscribe(&FrameTopic::new("control/cmd")));
    assert!(!a.can_publish(&FrameTopic::new("video/raw/front")));
    assert!(!a.can_publish(&FrameTopic::new("telemetry/stream/s0")));
}

// diag-blackbox L2 (adjudication 9=B, 2026-12-10) + the 2026-12-11 cross-cutting
// log right: the log channel has its own namespace (never rides telemetry/*),
// and every process that installs a tee must be able to emit its OWN
// diag/log/<role> — so the publish right is granted per role regardless of the
// data-plane preset. It is still a wildcard (see the KNOWN LIMITATION note in
// acl.rs). Data-plane ACLs are unchanged.
#[test]
fn diag_log_namespace_permissions() {
    // Every tee-bearing role can publish the log namespace.
    for role in [Role::Pusher, Role::Recorder, Role::Capture, Role::Control, Role::Monitor] {
        let a = NodeAcl::for_role(NodeId::new("n0"), role);
        assert!(a.can_publish(&FrameTopic::new("diag/log/streamer")));
        assert!(a.can_publish(&FrameTopic::new("diag/log/capturer")));
        // ...but not the sibling diag namespaces.
        assert!(!a.can_publish(&FrameTopic::new("diag/system")));
        assert!(!a.can_publish(&FrameTopic::new("diag/event")));
    }
    // Monitor (the diag process attach) subscribes the log namespace and, since
    // 2026-12-11, may also publish its own log channel — but its DATA-PLANE
    // publish stays empty (read-only observer for video/telemetry).
    let m = NodeAcl::for_role(NodeId::new("diag"), Role::Monitor);
    assert!(m.can_subscribe(&FrameTopic::new("diag/log/agent")));
    assert!(m.can_subscribe(&FrameTopic::new("diag/log/capturer-cam0")));
    assert!(m.can_publish(&FrameTopic::new("diag/log/agent")));
    assert!(!m.can_publish(&FrameTopic::new("video/raw/front")));
    assert!(!m.can_publish(&FrameTopic::new("telemetry/stream/s0")));
    // Roles without a tee still do not get the log namespace.
    let p = NodeAcl::for_role(NodeId::new("pc"), Role::Processor);
    assert!(!p.can_publish(&FrameTopic::new("diag/log/agent")));
    assert!(!p.can_subscribe(&FrameTopic::new("diag/log/agent")));
}
