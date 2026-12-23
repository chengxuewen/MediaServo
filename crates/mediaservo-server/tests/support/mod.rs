//! Shared M3 test support: device-identity (Ed25519 v2) WS handshake helpers.
#![allow(dead_code)]

use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};
use futures_util::{SinkExt, StreamExt};
use mediaservo_common::protocol::{PeerRole, SignalingMessage};
use mediaservo_server::devices::DeviceRegistry;
use std::sync::Arc;
use tokio_tungstenite::tungstenite::Message;

pub const DEVICE_ID: &str = "ms-m3-test-device";

pub fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&std::array::from_fn::<u8, 32, _>(|i| i as u8))
}

pub fn vk_b64() -> String {
    base64::engine::general_purpose::STANDARD.encode(signing_key().verifying_key().to_bytes())
}

pub fn device_registry() -> Arc<DeviceRegistry> {
    let yaml = format!("devices:\n  {DEVICE_ID}:\n    public_key: \"ed25519:{}\"\n", vk_b64());
    Arc::new(DeviceRegistry::from_yaml(&yaml).unwrap())
}

pub fn sign_v2(nonce_b64: &str, device_id: &str, room_id: &str, audience: &str) -> String {
    let nonce = base64::engine::general_purpose::STANDARD.decode(nonce_b64).unwrap();
    let mut msg = Vec::new();
    msg.extend_from_slice(b"ms-device-auth-v2\0");
    msg.extend_from_slice(&nonce);
    for part in [device_id, room_id, audience] {
        msg.extend_from_slice(&(part.len() as u16).to_be_bytes());
        msg.extend_from_slice(part.as_bytes());
    }
    base64::engine::general_purpose::STANDARD.encode(signing_key().sign(&msg).to_bytes())
}

pub fn room_join(room: &str, role: PeerRole, protocol: Option<u32>) -> SignalingMessage {
    SignalingMessage::RoomJoin {
        room_id: room.into(),
        peer_role: role,
        stream_id: None,
        device_id: Some(DEVICE_ID.into()),
        device_pubkey: Some(vk_b64()),
        protocol,
        client_version: None,
        resume: None,
        device_name: None,
        device_note: None,
        inventory: None,
        enroll_token: None,
    }
}

/// Device-identity RoomJoin on an already-connected WS: challenge -> v2 answer -> next server frame.
pub async fn device_join_on<S>(ws: &mut S, room: &str, role: PeerRole, protocol: Option<u32>) -> SignalingMessage
where
    S: futures_util::Sink<Message> + futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
    <S as futures_util::Sink<Message>>::Error: std::fmt::Debug,
{
    ws.send(Message::Text(serde_json::to_string(&room_join(room, role, protocol)).unwrap()))
        .await
        .unwrap();
    loop {
        let text = match ws.next().await.unwrap().unwrap() {
            Message::Text(t) => t.to_string(),
            Message::Ping(p) => {
                let _ = ws.send(Message::Pong(p)).await;
                continue;
            }
            _ => continue,
        };
        let msg: SignalingMessage = serde_json::from_str(&text).unwrap();
        match msg {
            SignalingMessage::DeviceAuthChallenge { nonce, auth_version, server_audience, .. } => {
                assert!(auth_version >= 2, "0.2.0 requires auth v2");
                let sig = sign_v2(&nonce, DEVICE_ID, room, &server_audience);
                ws.send(Message::Text(
                    serde_json::to_string(&SignalingMessage::DeviceAuthResponse {
                        room_id: room.into(),
                        sig,
                    })
                    .unwrap(),
                ))
                .await
                .unwrap();
            }
            other => return other,
        }
    }
}
