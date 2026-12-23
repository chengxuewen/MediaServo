//! MediaServo basic integration tests (M3): room manager + signal serialization.
//! Legacy PSK/secret-form WS suites were retired with the 0.2.0 auth flip; their
//! replacements live in auth_m1_test, device_m2_test, device_enroll_test and rooms tests.

use mediaservo_common::protocol::{PeerRole, SignalingMessage};

#[test]
fn test_room_manager_signaling_flow() {
    use mediaservo_server::room::RoomManager;
    let rm = RoomManager::new();

    // Host joins
    rm.join_room("room-1", "host-1", &PeerRole::Host).unwrap();
    assert_eq!(rm.active_rooms(), 1);
    assert_eq!(rm.get_peer_count(), 1);

    // Remote joins
    rm.join_room("room-1", "remote-1", &PeerRole::Remote).unwrap();
    assert_eq!(rm.active_rooms(), 1);
    assert_eq!(rm.get_peer_count(), 2);

    // RoomFull for second Host
    assert!(rm.join_room("room-1", "host-2", &PeerRole::Host).is_err());

    // All-SFU (2026-08-25): multiple Remotes (cockpit consumers) can coexist
    rm.join_room("room-1", "remote-2", &PeerRole::Remote).unwrap();
    assert_eq!(rm.get_peer_count(), 3);

    // Leave host
    rm.leave_room("room-1", "host-1");
    assert_eq!(rm.get_peer_count(), 2);

    // Leave remotes → room removed
    rm.leave_room("room-1", "remote-1");
    assert_eq!(rm.get_peer_count(), 1);
    rm.leave_room("room-1", "remote-2");
    assert_eq!(rm.active_rooms(), 0);
    assert_eq!(rm.get_peer_count(), 0);
}

#[test]
fn test_sdp_frame_ice_serialization() {
    // SDP round-trip
    let sdp = SignalingMessage::Sdp {
        room_id: "r1".into(),
        target: None,
        sdp: "v=0\r\no=- 0 0 IN IP4 127.0.0.1\r\ns=-".into(),
    };
    let json = serde_json::to_string(&sdp).unwrap();
    let back: SignalingMessage = serde_json::from_str(&json).unwrap();
    assert!(matches!(back, SignalingMessage::Sdp { .. }));

    // Frame round-trip
    let frame = SignalingMessage::Frame {
        room_id: "r1".into(),
        codec: "h264".into(),
        sequence: 42,
        is_keyframe: true,
        data_base64: "SGVsbG8=".into(),
    };
    let json = serde_json::to_string(&frame).unwrap();
    let back: SignalingMessage = serde_json::from_str(&json).unwrap();
    match back {
        SignalingMessage::Frame { codec, sequence, is_keyframe, .. } => {
            assert_eq!(codec, "h264");
            assert_eq!(sequence, 42);
            assert!(is_keyframe);
        }
        _ => panic!("expected Frame"),
    }

    // ICE round-trip
    let ice = SignalingMessage::RTCIceCandidate {
        room_id: "r1".into(),
        target: None,
        candidate: "candidate:1 1 UDP 2130706431 10.0.0.1 8000 typ host".into(),
        sdp_mid: Some("0".into()),
        sdp_mline_index: Some(0),
    };
    let json = serde_json::to_string(&ice).unwrap();
    let back: SignalingMessage = serde_json::from_str(&json).unwrap();
    assert!(matches!(back, SignalingMessage::RTCIceCandidate { .. }));

    // Error round-trip
    let err = SignalingMessage::Error { code: 4002, message: "Room is full".into() };
    let json = serde_json::to_string(&err).unwrap();
    let back: SignalingMessage = serde_json::from_str(&json).unwrap();
    match back {
        SignalingMessage::Error { code, message } => {
            assert_eq!(code, 4002);
            assert_eq!(message, "Room is full");
        }
        _ => panic!("expected Error"),
    }

    // RoomJoin/RoomJoined/RoomLeave
    let join: SignalingMessage =
        serde_json::from_str(r#"{"type":"room_join","room_id":"abc","peer_role":"host"}"#).unwrap();
    assert!(matches!(join, SignalingMessage::RoomJoin { .. }));

    let joined: SignalingMessage =
        serde_json::from_str(r#"{"type":"room_joined","room_id":"abc","peer_id":"p1"}"#).unwrap();
    assert!(matches!(joined, SignalingMessage::RoomJoined { .. }));

    let leave: SignalingMessage =
        serde_json::from_str(r#"{"type":"room_leave","room_id":"abc","peer_id":"p1"}"#).unwrap();
    assert!(matches!(leave, SignalingMessage::RoomLeave { .. }));
}
