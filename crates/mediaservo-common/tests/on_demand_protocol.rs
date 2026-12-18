//! v5 on-demand wire contracts: frozen shapes, Option omission, defaults and malformed-input handling.

use mediaservo_common::protocol::{
    MediaKind, PROTOCOL_MIN_ON_DEMAND, PublishMode, PublishStateKind, SIGNALING_PROTOCOL_VERSION,
    SignalingMessage, TransportDirection,
};

#[test]
fn publish_mode_defaults_always() {
    assert_eq!(SIGNALING_PROTOCOL_VERSION, 5);
    assert_eq!(PROTOCOL_MIN_ON_DEMAND, 5);
    assert_eq!(PublishMode::default(), PublishMode::Always);
    let m: PublishMode = serde_json::from_str("\"always\"").unwrap();
    assert_eq!(m, PublishMode::Always);
    let m: PublishMode = serde_json::from_str("\"on_demand\"").unwrap();
    assert_eq!(m, PublishMode::OnDemand);
    assert_eq!(serde_json::to_string(&PublishMode::OnDemand).unwrap(), "\"on_demand\"");
}

#[test]
fn publish_demand_roundtrip() {
    let msg = SignalingMessage::PublishDemand {
        room_id: "r1".into(),
        producer_id: "p1".into(),
        label: Some("fl".into()),
        active: true,
        generation: 7,
        reason: Some("consumer_added".into()),
    };
    let json = serde_json::to_string(&msg).unwrap();
    assert!(json.contains("\"type\":\"publish_demand\""));
    let parsed: SignalingMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), serde_json::to_value(&msg).unwrap());
    // Option fields omitted when None (frozen golden shape)
    let slim = SignalingMessage::PublishDemand {
        room_id: "r1".into(),
        producer_id: "p1".into(),
        label: None,
        active: false,
        generation: 0,
        reason: None,
    };
    let json = serde_json::to_string(&slim).unwrap();
    assert!(!json.contains("label"), "None label must be omitted: {json}");
    assert!(!json.contains("reason"), "None reason must be omitted: {json}");
    let parsed: SignalingMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), serde_json::to_value(&slim).unwrap());
    // missing/null Options accepted
    let with_null = r#"{"type":"publish_demand","room_id":"r1","producer_id":"p1","label":null,"active":false,"generation":0,"reason":null}"#;
    assert_eq!(serde_json::to_value(serde_json::from_str::<SignalingMessage>(with_null).unwrap()).unwrap(), serde_json::to_value(&slim).unwrap());
}

#[test]
fn publish_state_roundtrip() {
    let msg = SignalingMessage::PublishState {
        room_id: "r1".into(),
        producer_id: "p1".into(),
        generation: 3,
        state: PublishStateKind::Streaming,
        reason: None,
    };
    let json = serde_json::to_string(&msg).unwrap();
    assert!(json.contains("\"type\":\"publish_state\""));
    assert!(json.contains("\"state\":\"streaming\""));
    assert!(!json.contains("reason"), "None reason omitted: {json}");
    let parsed: SignalingMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), serde_json::to_value(&msg).unwrap());
    for (wire, kind) in [
        ("dormant", PublishStateKind::Dormant),
        ("streaming", PublishStateKind::Streaming),
        ("failed", PublishStateKind::Failed),
    ] {
        let raw = format!(
            r#"{{"type":"publish_state","room_id":"r1","producer_id":"p1","generation":1,"state":"{wire}"}}"#
        );
        match serde_json::from_str::<SignalingMessage>(&raw).unwrap() {
            SignalingMessage::PublishState { state, .. } => assert_eq!(state, kind),
            other => panic!("unexpected {other:?}"),
        }
    }
}

#[test]
fn close_consumer_roundtrip() {
    let msg = SignalingMessage::CloseConsumer { room_id: "r1".into(), consumer_id: "c1".into() };
    let json = serde_json::to_string(&msg).unwrap();
    assert!(json.contains("\"type\":\"close_consumer\""));
    assert_eq!(serde_json::to_value(serde_json::from_str::<SignalingMessage>(&json).unwrap()).unwrap(), serde_json::to_value(&msg).unwrap());
}

#[test]
fn consumer_closed_roundtrip() {
    let msg = SignalingMessage::ConsumerClosed {
        room_id: "r1".into(),
        consumer_id: "c1".into(),
        producer_id: "p1".into(),
        reason: Some("closed".into()),
    };
    let json = serde_json::to_string(&msg).unwrap();
    assert!(json.contains("\"type\":\"consumer_closed\""));
    assert_eq!(serde_json::to_value(serde_json::from_str::<SignalingMessage>(&json).unwrap()).unwrap(), serde_json::to_value(&msg).unwrap());
    let no_reason = SignalingMessage::ConsumerClosed {
        room_id: "r1".into(),
        consumer_id: "c1".into(),
        producer_id: "p1".into(),
        reason: None,
    };
    let json = serde_json::to_string(&no_reason).unwrap();
    assert!(!json.contains("reason"));
}

#[test]
fn produce_publish_mode_optional_omitted() {
    let msg = SignalingMessage::Produce {
        room_id: "r1".into(),
        peer_id: "host".into(),
        transport_direction: TransportDirection::Send,
        kind: MediaKind::Video,
        rtp_parameters: serde_json::json!({"codecs": []}),
        transport_id: Some("t1".into()),
        label: None,
        publish_mode: Some(PublishMode::OnDemand),
    };
    let json = serde_json::to_string(&msg).unwrap();
    assert!(json.contains("\"publish_mode\":\"on_demand\""), "{json}");
    assert_eq!(serde_json::to_value(serde_json::from_str::<SignalingMessage>(&json).unwrap()).unwrap(), serde_json::to_value(&msg).unwrap());

    let always = SignalingMessage::Produce {
        room_id: "r1".into(),
        peer_id: "host".into(),
        transport_direction: TransportDirection::Send,
        kind: MediaKind::Video,
        rtp_parameters: serde_json::json!({}),
        transport_id: None,
        label: None,
        publish_mode: None,
    };
    let json = serde_json::to_string(&always).unwrap();
    assert!(!json.contains("publish_mode"), "None publish_mode omitted: {json}");
    // Legacy producer JSON without publish_mode parses as None (Always).
    let legacy = r#"{"type":"produce","room_id":"r1","peer_id":"host","transport_direction":"send","kind":"video","rtp_parameters":{}}"#;
    match serde_json::from_str::<SignalingMessage>(legacy).unwrap() {
        SignalingMessage::Produce { publish_mode, .. } => assert_eq!(publish_mode, None),
        other => panic!("unexpected {other:?}"),
    }
    // Old/new unknown extra fields are tolerated.
    let extra = r#"{"type":"produce","room_id":"r1","peer_id":"host","transport_direction":"send","kind":"video","rtp_parameters":{},"future_field":123}"#;
    assert!(serde_json::from_str::<SignalingMessage>(extra).is_ok());
}

#[test]
fn unknown_variant_and_malformed_payload_dropped() {
    // Unknown future variant: parse error (callers drop + warn without closing the WS).
    let unknown = r#"{"type":"future_message_v9","x":1}"#;
    assert!(serde_json::from_str::<SignalingMessage>(unknown).is_err());
    // Unknown state value (closed enum) rejected.
    let bad_state =
        r#"{"type":"publish_state","room_id":"r1","producer_id":"p1","generation":1,"state":"resuming"}"#;
    assert!(serde_json::from_str::<SignalingMessage>(bad_state).is_err());
    // Malformed field type rejected.
    let bad_type =
        r#"{"type":"publish_demand","room_id":"r1","producer_id":"p1","active":"yes","generation":1}"#;
    assert!(serde_json::from_str::<SignalingMessage>(bad_type).is_err());
    // Malformed JSON rejected.
    assert!(serde_json::from_str::<SignalingMessage>("{not json").is_err());
}
