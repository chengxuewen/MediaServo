//! T5 host/gateway on-demand streamer & routing contracts.
#![cfg(target_os = "linux")]

#[path = "../../mediaservo-field/tests/support/mod.rs"]
mod support;

use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use mediaservo_common::protocol::{MediaKind, PeerRole, SignalingMessage};
use mediaservo_field::{PublishMode, PublishingState, PushConfig, PushSession};
use mediaservo_host::gateway::{GatewayConfig, LocalEnvelope, run_gateway};
use mediaservo_link::RetryConfig;
use support::*;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;

type WsClient = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;
type WsServer = tokio_tungstenite::WebSocketStream<TcpStream>;
const VEHICLE_ROOM: &str = "vehicle-1";
const VEHICLE_PEER: &str = "veh-peer";

fn env(src: &str, msg: SignalingMessage) -> String {
    serde_json::to_string(&LocalEnvelope { src: src.into(), msg }).unwrap()
}

fn gw_cfg(remote: SocketAddr) -> GatewayConfig {
    GatewayConfig {
        local_port: 0,
        remote_url: format!("ws://{remote}/ws"),
        psk: "test-psk".into(),
        device: None,
        room: VEHICLE_ROOM.into(),
        retry: RetryConfig {
            max_retries: 3,
            base_delay: Duration::from_millis(30),
            max_delay: Duration::from_millis(200),
        },
        device_name: None,
        device_note: None,
    }
}

async fn mock_handshake(listener: &TcpListener) -> WsServer {
    let (stream, _) = listener.accept().await.expect("mock accept");
    let mut ws = tokio_tungstenite::accept_async(stream).await.expect("ws");
    let psk = ws.next().await.unwrap().unwrap();
    assert!(matches!(psk, Message::Text(_)));
    ws.send(Message::Text(
        serde_json::to_string(&SignalingMessage::Error { code: 0, message: String::new() })
            .unwrap(),
    ))
    .await
    .unwrap();
    let join = ws.next().await.unwrap().unwrap();
    match serde_json::from_str::<SignalingMessage>(join.to_text().unwrap()).unwrap() {
        SignalingMessage::RoomJoin { room_id, .. } => assert_eq!(room_id, VEHICLE_ROOM),
        other => panic!("expected RoomJoin got {other:?}"),
    }
    ws.send(Message::Text(
        serde_json::to_string(&SignalingMessage::RoomJoined {
            room_id: VEHICLE_ROOM.into(),
            peer_id: VEHICLE_PEER.into(),
            protocol: Some(5),
            server_version: None,
            session_nonce: None,
        })
        .unwrap(),
    ))
    .await
    .unwrap();
    ws
}

async fn child_join(port: u16, room: &str, protocol: u32) -> WsClient {
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws"))
        .await
        .expect("child connect");
    for _ in 0..100 {
        ws.send(Message::Text(env(
            "child",
            SignalingMessage::RoomJoin {
                device_id: None,
                device_secret: None,
                device_pubkey: None,
                protocol: Some(protocol),
                client_version: None,
                room_id: room.into(),
                peer_role: PeerRole::Host,
                stream_id: None,
                resume: None,
            
                device_name: None,
                device_note: None,
                inventory: None,
                enroll_token: None,
            },
        )))
        .await
        .unwrap();
        if let Some((_, msg)) = read_env(&mut ws).await
            && matches!(msg, SignalingMessage::RoomJoined { .. })
        {
            return ws;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("child join failed");
}

async fn read_env<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    ws: &mut tokio_tungstenite::WebSocketStream<S>,
) -> Option<(String, SignalingMessage)> {
    let msg = match tokio::time::timeout(Duration::from_secs(2), ws.next()).await {
        Ok(Some(Ok(m))) => m,
        _ => return None,
    };
    let text = match msg {
        Message::Text(t) => t.to_string(),
        _ => return None,
    };
    let env: LocalEnvelope = serde_json::from_str(&text).ok()?;
    Some((env.src, env.msg))
}

async fn expect_none<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    ws: &mut tokio_tungstenite::WebSocketStream<S>,
    what: &str,
) {
    if let Some((_, m)) = read_env(ws).await {
        panic!("{what}: unexpected message {m:?}");
    }
}

async fn upstream_produce(
    ws: &mut WsServer,
    peer: &str,
    room: &str,
) -> (String, Option<PublishMode>) {
    let msg =
        tokio::time::timeout(Duration::from_secs(5), ws.next()).await.unwrap().unwrap().unwrap();
    let m: SignalingMessage = serde_json::from_str(msg.to_text().unwrap()).unwrap();
    match m {
        SignalingMessage::Produce { room_id, peer_id, publish_mode, .. } => {
            assert_eq!(room_id, VEHICLE_ROOM);
            assert_eq!(peer_id, peer);
            (room.to_string(), publish_mode)
        }
        other => panic!("expected Produce got {other:?}"),
    }
}

async fn child_produce(ws: &mut WsClient, room: &str) {
    ws.send(Message::Text(env(
        "streamer",
        SignalingMessage::Produce {
            room_id: room.into(),
            peer_id: "host".into(),
            transport_direction: mediaservo_common::protocol::TransportDirection::Send,
            kind: MediaKind::Video,
            rtp_parameters: serde_json::json!({}),
            transport_id: None,
            label: Some(room.into()),
            publish_mode: Some(PublishMode::OnDemand),
        },
    )))
    .await
    .unwrap();
}

async fn send_downstream(ws: &mut WsServer, msg: SignalingMessage) {
    ws.send(Message::Text(serde_json::to_string(&msg).unwrap())).await.unwrap();
}

// ── Gateway routing tests ────────────────────────────────────────────────────

#[tokio::test]
async fn gateway_multi_stream_isolation() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut ws = mock_handshake(&listener).await;
        upstream_produce(&mut ws, "host", "room-a").await;
        send_downstream(
            &mut ws,
            SignalingMessage::Produced { room_id: VEHICLE_ROOM.into(), producer_id: "p-a".into() },
        )
        .await;
        upstream_produce(&mut ws, "host", "room-b").await;
        send_downstream(
            &mut ws,
            SignalingMessage::Produced { room_id: VEHICLE_ROOM.into(), producer_id: "p-b".into() },
        )
        .await;
        send_downstream(
            &mut ws,
            SignalingMessage::PublishDemand {
                room_id: VEHICLE_ROOM.into(),
                producer_id: "p-a".into(),
                label: None,
                active: true,
                generation: 1,
                reason: None,
            },
        )
        .await;
        tokio::time::sleep(Duration::from_millis(600)).await;
    });
    let (port, _h) = run_gateway(gw_cfg(addr)).await.unwrap();
    let mut a = child_join(port, "room-a", 5).await;
    let mut b = child_join(port, "room-b", 5).await;
    child_produce(&mut a, "room-a").await;
    let (_, m) = read_env(&mut a).await.expect("produced a");
    assert!(matches!(m, SignalingMessage::Produced { producer_id, .. } if producer_id == "p-a"));
    child_produce(&mut b, "room-b").await;
    let (_, m) = read_env(&mut b).await.expect("produced b");
    assert!(matches!(m, SignalingMessage::Produced { producer_id, .. } if producer_id == "p-b"));
    let (_, m) = read_env(&mut a).await.expect("demand a");
    match m {
        SignalingMessage::PublishDemand { producer_id, room_id, active, generation, .. } => {
            assert_eq!(producer_id, "p-a");
            assert_eq!(room_id, "room-a");
            assert!(active);
            assert_eq!(generation, 1);
        }
        other => panic!("expected PublishDemand a, got {other:?}"),
    }
    expect_none(&mut b, "stream B must not receive stream A demand").await;
    server.await.unwrap();
}

#[tokio::test]
async fn gateway_unknown_producer_consumer_demand_dropped() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut ws = mock_handshake(&listener).await;
        send_downstream(
            &mut ws,
            SignalingMessage::PublishDemand {
                room_id: VEHICLE_ROOM.into(),
                producer_id: "unknown-p".into(),
                label: None,
                active: true,
                generation: 1,
                reason: None,
            },
        )
        .await;
        send_downstream(
            &mut ws,
            SignalingMessage::ConsumerClosed {
                room_id: VEHICLE_ROOM.into(),
                consumer_id: "unknown-c".into(),
                producer_id: "unknown-p".into(),
                reason: None,
            },
        )
        .await;
        tokio::time::sleep(Duration::from_millis(500)).await;
    });
    let (port, _h) = run_gateway(gw_cfg(addr)).await.unwrap();
    let mut a = child_join(port, "room-a", 5).await;
    expect_none(&mut a, "unknown producer/consumer demand must drop, never broadcast").await;
    server.await.unwrap();
}

#[tokio::test]
async fn gateway_consumer_closed_targeted_only() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut ws = mock_handshake(&listener).await;
        // two Consume requests -> consumed responses in FIFO order
        for expected_room in ["room-a", "room-b"] {
            let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let m: SignalingMessage = serde_json::from_str(msg.to_text().unwrap()).unwrap();
            match m {
                SignalingMessage::Consume { room_id, .. } => assert_eq!(room_id, VEHICLE_ROOM),
                other => panic!("expected Consume got {other:?}"),
            }
            let cid = if expected_room == "room-a" { "c-a" } else { "c-b" };
            send_downstream(
                &mut ws,
                SignalingMessage::Consumed {
                    room_id: VEHICLE_ROOM.into(),
                    consumer_id: cid.into(),
                    producer_id: "p".into(),
                    kind: MediaKind::Video,
                    rtp_parameters: serde_json::json!({}),
                },
            )
            .await;
        }
        send_downstream(
            &mut ws,
            SignalingMessage::ConsumerClosed {
                room_id: VEHICLE_ROOM.into(),
                consumer_id: "c-a".into(),
                producer_id: "p".into(),
                reason: Some("closed".into()),
            },
        )
        .await;
        tokio::time::sleep(Duration::from_millis(500)).await;
    });
    let (port, _h) = run_gateway(gw_cfg(addr)).await.unwrap();
    let mut a = child_join(port, "room-a", 5).await;
    let mut b = child_join(port, "room-b", 5).await;
    for (ws, room) in [(&mut a, "room-a"), (&mut b, "room-b")] {
        ws.send(Message::Text(env(
            "consumer",
            SignalingMessage::Consume {
                room_id: room.into(),
                peer_id: "consumer".into(),
                producer_id: "p".into(),
                rtp_capabilities: serde_json::json!({}),
                transport_id: None,
            },
        )))
        .await
        .unwrap();
    }
    let (_, m) = read_env(&mut a).await.expect("consumed a");
    assert!(matches!(m, SignalingMessage::Consumed { consumer_id, .. } if consumer_id == "c-a"));
    let (_, m) = read_env(&mut b).await.expect("consumed b");
    assert!(matches!(m, SignalingMessage::Consumed { consumer_id, .. } if consumer_id == "c-b"));
    let (_, m) = read_env(&mut a).await.expect("consumer closed a");
    assert!(
        matches!(m, SignalingMessage::ConsumerClosed { consumer_id, .. } if consumer_id == "c-a")
    );
    expect_none(&mut b, "ConsumerClosed must target only the owner child").await;
    server.await.unwrap();
}

#[tokio::test]
async fn gateway_old_child_protocol_below5_no_v5_downstream() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut ws = mock_handshake(&listener).await;
        let (_room_old, mode_old) = upstream_produce(&mut ws, "host", "room-old").await;
        assert_eq!(
            mode_old, None,
            "old child (protocol 4) Produce.publish_mode must be stripped before upstream"
        );
        send_downstream(
            &mut ws,
            SignalingMessage::Produced {
                room_id: VEHICLE_ROOM.into(),
                producer_id: "p-old".into(),
            },
        )
        .await;
        let (_room_new, mode_new) = upstream_produce(&mut ws, "host", "room-new").await;
        assert_eq!(
            mode_new,
            Some(PublishMode::OnDemand),
            "new child (protocol 5) publish_mode must pass through"
        );
        send_downstream(
            &mut ws,
            SignalingMessage::Produced {
                room_id: VEHICLE_ROOM.into(),
                producer_id: "p-new".into(),
            },
        )
        .await;
        for pid in ["p-old", "p-new"] {
            send_downstream(
                &mut ws,
                SignalingMessage::PublishDemand {
                    room_id: VEHICLE_ROOM.into(),
                    producer_id: pid.into(),
                    label: None,
                    active: true,
                    generation: 1,
                    reason: None,
                },
            )
            .await;
        }
        // Old child must not be able to push v5-only messages upstream either.
        let deadline = tokio::time::Instant::now() + Duration::from_millis(800);
        loop {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() {
                break;
            }
            match tokio::time::timeout(left, ws.next()).await {
                Ok(Some(Ok(Message::Text(t)))) => {
                    if let Ok(m) = serde_json::from_str::<SignalingMessage>(&t) {
                        assert!(
                            !matches!(
                                m,
                                SignalingMessage::PublishState { .. }
                                    | SignalingMessage::CloseConsumer { .. }
                            ),
                            "old child v5 upstream message must be dropped by gateway: {m:?}"
                        );
                    }
                }
                Ok(Some(Ok(_))) => {}
                _ => break,
            }
        }
    });
    let (port, _h) = run_gateway(gw_cfg(addr)).await.unwrap();
    let mut old = child_join(port, "room-old", 4).await;
    let mut new = child_join(port, "room-new", 5).await;
    child_produce(&mut old, "room-old").await;
    let _ = read_env(&mut old).await.unwrap();
    child_produce(&mut new, "room-new").await;
    let _ = read_env(&mut new).await.unwrap();
    old.send(Message::Text(env(
        "streamer",
        SignalingMessage::PublishState {
            room_id: "room-old".into(),
            producer_id: "p-old".into(),
            generation: 1,
            state: mediaservo_common::protocol::PublishStateKind::Dormant,
            reason: None,
        },
    )))
    .await
    .unwrap();
    old.send(Message::Text(env(
        "streamer",
        SignalingMessage::CloseConsumer { room_id: "room-old".into(), consumer_id: "c-old".into() },
    )))
    .await
    .unwrap();
    expect_none(&mut old, "old child (protocol 4) must not receive v5 PublishDemand").await;
    let (_, m) = read_env(&mut new).await.expect("new child demand");
    assert!(
        matches!(m, SignalingMessage::PublishDemand { producer_id, .. } if producer_id == "p-new")
    );
    server.await.unwrap();
}

// ── Streamer / host observability tests ──────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn streamer_on_demand_idle_zero_rtp_keeps_pc() {
    let _ = init_tracing();
    let mut h = push_on_demand("host-streamer-idle").await;
    let (pull, _frames) = {
        let (mut p, _e, cfg) = pull_connect(&h.cfg.room).await;
        let f = tokio::time::timeout(CONNECT_TIMEOUT, p.subscribe(&cfg, &h.producer_id))
            .await
            .unwrap()
            .unwrap();
        (p, f)
    };
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_state(&h.gate, PublishingState::Streaming, Duration::from_secs(10)).await);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    pull.close().await.unwrap();
    assert!(wait_state(&h.gate, PublishingState::Dormant, Duration::from_secs(10)).await);
    tokio::time::sleep(Duration::from_millis(800)).await;
    let (b1, p1) = query_stats(&h.session, &mut h.events, &h.producer_id).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    let (b2, p2) = query_stats(&h.session, &mut h.events, &h.producer_id).await;
    assert_eq!((b1, p1), (b2, p2), "streamer idle must produce zero new RTP");
    assert!(h.session.peer_connection().is_some());
    h.session.close().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn streamer_on_demand_pull_resumes_first_frame() {
    let _ = init_tracing();
    let h = push_on_demand("host-streamer-resume").await;
    let t0 = std::time::Instant::now();
    let (mut p, _e, cfg) = pull_connect(&h.cfg.room).await;
    let mut frames = tokio::time::timeout(CONNECT_TIMEOUT, p.subscribe(&cfg, &h.producer_id))
        .await
        .unwrap()
        .unwrap();
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_state(&h.gate, PublishingState::Streaming, Duration::from_secs(10)).await);
    let f = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Some(f) = frames.recv().await {
                return f;
            }
        }
    })
    .await
    .expect("first frame timeout");
    eprintln!("ON_DEMAND_METRIC first_frame_ms={:.1}", t0.elapsed().as_secs_f64() * 1000.0);
    assert!(luma_non_black(&f.data, f.width, f.height));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    p.close().await.unwrap();
    h.session.close().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn streamer_on_demand_grace_stops_and_rejoin_no_recreate() {
    let _ = init_tracing();
    let h = push_on_demand("host-streamer-grace").await;
    let original = h.producer_id.clone();
    let (mut p1, _e, cfg) = pull_connect(&h.cfg.room).await;
    let _f1 = tokio::time::timeout(CONNECT_TIMEOUT, p1.subscribe(&cfg, &h.producer_id))
        .await
        .unwrap()
        .unwrap();
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    assert!(wait_state(&h.gate, PublishingState::Streaming, Duration::from_secs(10)).await);
    p1.close().await.unwrap();
    assert!(wait_state(&h.gate, PublishingState::Dormant, Duration::from_secs(10)).await);
    let (mut p2, _e2, cfg2) = pull_connect(&h.cfg.room).await;
    let _f2 = tokio::time::timeout(CONNECT_TIMEOUT, p2.subscribe(&cfg2, &h.producer_id))
        .await
        .unwrap()
        .unwrap();
    assert!(wait_state(&h.gate, PublishingState::Streaming, Duration::from_secs(10)).await);
    assert_eq!(h.gate.producer_id(), original);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    p2.close().await.unwrap();
    h.session.close().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn streamer_always_mode_regression() {
    let _ = init_tracing();
    let mut h = push_always("host-streamer-always").await;
    let (stop, pump) = spawn_frame_pump(h.gate.clone(), 640, 360);
    let mut ok = false;
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let (b, p) = query_stats(&h.session, &mut h.events, &h.producer_id).await;
        if b > 0 && p > 0 {
            ok = true;
            break;
        }
    }
    assert!(ok, "always mode must continuously send without consumers");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = pump.await;
    h.session.close().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn config_push_publish_mode_restarts_and_reproduces() {
    // Changing publish_mode changes the rendered oxfile command (oxmgr Recreate) and a fresh
    // producer re-declares the mode with a new producer_id.
    let a = "sources:\n  - id: \"cam0\"\nstreams:\n  - id: \"s0\"\n    source: \"cam0\"\n    publish_mode: \"always\"\n";
    let b = "sources:\n  - id: \"cam0\"\nstreams:\n  - id: \"s0\"\n    source: \"cam0\"\n    publish_mode: \"on_demand\"\n";
    let ox_a = mediaservo_host::translate::to_oxfile(a).unwrap();
    let ox_b = mediaservo_host::translate::to_oxfile(b).unwrap();
    assert_ne!(ox_a, ox_b, "publish_mode change must alter the rendered command");
    assert!(ox_a.contains("--publish-mode") && ox_a.contains("always"));
    assert!(ox_b.contains("--publish-mode") && ox_b.contains("on_demand"));
    assert!(mediaservo_host::translate::stream_configs(a).unwrap()[0].publish_mode == "always");
    assert!(mediaservo_host::translate::stream_configs(b).unwrap()[0].publish_mode == "on_demand");

    let h1 = push_always("host-configpush-a").await;
    let pid1 = h1.producer_id.clone();
    h1.session.close().await.unwrap();
    let h2 = push_on_demand("host-configpush-b").await;
    let pid2 = h2.producer_id.clone();
    assert_ne!(pid1, pid2, "mode change restarts and produces a fresh producer");
    assert_eq!(h2.gate.state(), PublishingState::Dormant);
    h2.session.close().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn old_server_negotiated4_fallback_always_streaming() {
    let _ = init_tracing();
    // Minimal in-process v4 WS stub: PSK auth ack + RoomJoin -> RoomJoined protocol=4.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let stub = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        let _psk = ws.next().await.unwrap().unwrap();
        ws.send(Message::Text(
            serde_json::to_string(&SignalingMessage::Error {
                code: 0,
                message: "authenticated".into(),
            })
            .unwrap(),
        ))
        .await
        .unwrap();
        let join = ws.next().await.unwrap().unwrap();
        let room = match serde_json::from_str::<SignalingMessage>(join.to_text().unwrap()).unwrap()
        {
            SignalingMessage::RoomJoin { room_id, .. } => room_id,
            other => panic!("expected RoomJoin got {other:?}"),
        };
        ws.send(Message::Text(
            serde_json::to_string(&SignalingMessage::RoomJoined {
                room_id: room,
                peer_id: "old-peer".into(),
                protocol: Some(4),
                server_version: None,
                session_nonce: None,
            })
            .unwrap(),
        ))
        .await
        .unwrap();
        // Old server has no v5 demand flow: no PublishState(dormant) may be emitted.
        while let Ok(Some(Ok(m))) =
            tokio::time::timeout(Duration::from_millis(600), ws.next()).await
        {
            if let Message::Text(t) = m
                && let Ok(SignalingMessage::PublishState { .. }) =
                    serde_json::from_str::<SignalingMessage>(&t)
            {
                panic!("old server fallback must not send v5 PublishState");
            }
        }
    });
    let cfg = PushConfig::new(format!("ws://{addr}/ws"), "mediaservo-dev", "old-room");
    let (mut session, _events) = PushSession::connect(cfg).await.expect("connect to v4 stub");
    session.set_publish_mode(PublishMode::OnDemand).expect("set mode");
    assert_eq!(session.publish_mode(), PublishMode::Always, "negotiated<5 falls back to always");
    assert_eq!(session.publishing_state(), PublishingState::Streaming);
    assert!(session.publish_gate().is_active());
    session.close().await.expect("close");
    stub.await.unwrap();
}

#[tokio::test]
async fn host_stderr_json_schema_and_fields_valid() {
    let line = mediaservo_host::on_demand_state::state_line(
        123_456,
        "dormant",
        0,
        "connected",
        1,
        "prod-1",
        10,
        2,
        Some(100_000),
        None,
    );
    let json_part = line.strip_prefix("ON_DEMAND_STATE ").expect("literal prefix");
    let v: serde_json::Value = serde_json::from_str(json_part).expect("valid single-line JSON");
    for key in [
        "ts_us",
        "publish_state",
        "state_generation",
        "pc_connection_state",
        "pc_created_count",
        "producer_id",
        "frames_encoded",
        "keyframes_encoded",
        "demand_recv_ts_us",
        "first_idr_ts_us",
    ] {
        assert!(v.get(key).is_some(), "missing schema field {key}");
    }
    assert_eq!(v["ts_us"], 123_456);
    assert_eq!(v["publish_state"], "dormant");
    assert_eq!(v["state_generation"], 0);
    assert_eq!(v["pc_connection_state"], "connected");
    assert_eq!(v["pc_created_count"], 1);
    assert_eq!(v["producer_id"], "prod-1");
    assert_eq!(v["frames_encoded"], 10);
    assert_eq!(v["keyframes_encoded"], 2);
    assert_eq!(v["demand_recv_ts_us"], 100_000);
    assert!(v["first_idr_ts_us"].is_null());
    // valid states subset
    for st in ["dormant", "resuming", "streaming", "failed"] {
        let l = mediaservo_host::on_demand_state::state_line(
            1,
            st,
            1,
            "connected",
            1,
            "p",
            0,
            0,
            None,
            None,
        );
        assert!(l.starts_with("ON_DEMAND_STATE {"), "bad line: {l}");
    }
}
