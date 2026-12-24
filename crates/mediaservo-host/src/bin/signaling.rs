//! WebSocket signaling client — connects to mediaservo-server /ws endpoint.
//!
//! # Protocol flow
//! 1. Connect to `{server_url}/ws`
//! 2. Send raw PSK as first text message
//! 3. Wait for auth acknowledgment (`Error { code: 0 }`)
//! 4. Send `RoomJoin { room_id, peer_role: Host }`
//! 5. Wait for `RoomJoined { room_id, peer_id }`
//! 6. Return split sender/receiver for SDP/ICE relay

#![allow(dead_code, clippy::redundant_guards)] // legacy mod-form stub (used via host-legacy mod declaration; standalone bin surface = known dead)
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use mediaservo_common::error::CoreError;
use mediaservo_common::protocol::{PeerRole, SignalingMessage};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

/// Sender half of the signaling WebSocket (for sending SDP/ICE messages).
pub type WsSender = SplitSink<WebSocketStream<MaybeTlsStream<TcpStream>>, Message>;

/// Receiver half of the signaling WebSocket (for receiving relayed messages).
pub type WsReceiver = SplitStream<WebSocketStream<MaybeTlsStream<TcpStream>>>;

/// WebSocket signaling client that connects to the mediaservo-server /ws endpoint.
pub struct SignalingClient {
    server_url: String,
    identity: mediaservo_link::DeviceIdentity,
    room_id: String,
}

impl SignalingClient {
    /// Create a new signaling client.
    ///
    /// # Arguments
    /// * `server_url` — base server URL (e.g., `ws://192.168.1.1:9800`)
    /// * `identity` — Ed25519 device identity (v2 challenge signing)
    /// * `room_id` — room identifier to join
    pub fn new(server_url: &str, identity: mediaservo_link::DeviceIdentity, room_id: &str) -> Self {
        Self {
            server_url: server_url.trim_end_matches('/').to_string(),
            identity,
            room_id: room_id.to_string(),
        }
    }

    /// Connect to the server, authenticate with PSK, and join the room.
    ///
    /// Returns the split sender/receiver on success. The caller is responsible
    /// for sending SDP/ICE messages through the sender and reading relayed
    /// messages from the receiver.
    pub async fn connect(&self) -> Result<(WsSender, WsReceiver), CoreError> {
        let url = self.server_url.clone();
        tracing::info!("Signaling: connecting to {url}");
        let (ws_stream, _resp) = connect_async(&url)
            .await
            .map_err(|e| CoreError::WebSocketDisconnect(format!("connect to {}: {}", url, e)))?;

        let (mut sender, mut receiver) = ws_stream.split();

        // Device identity v2: send RoomJoin first, answer the challenge, await RoomJoined.
        let join_msg = SignalingMessage::RoomJoin {
            device_id: Some(self.identity.device_id.clone()),
            device_pubkey: Some(self.identity.pubkey_b64.clone()),
            room_id: self.room_id.clone(),
            peer_role: PeerRole::Host,
            stream_id: None,
            protocol: Some(mediaservo_common::protocol::SIGNALING_PROTOCOL_VERSION),
            client_version: None,
            resume: None,
            device_name: None,
            device_note: None,
            inventory: None,
            enroll_token: None,
        };
        let join_json = serde_json::to_string(&join_msg)
            .map_err(|e| CoreError::ConfigParse(format!("serialize RoomJoin: {}", e)))?;
        sender
            .send(Message::Text(join_json))
            .await
            .map_err(|e| CoreError::WebSocketDisconnect(format!("send RoomJoin: {}", e)))?;
        let mut sent_response = false;
        loop {
            let text = match receiver.next().await {
                Some(Ok(Message::Text(t))) => t,
                Some(Ok(Message::Close(_))) | None => {
                    return Err(CoreError::WebSocketDisconnect("closed during device auth/join".into()));
                }
                Some(Err(e)) => {
                    return Err(CoreError::WebSocketDisconnect(format!("auth/join read error: {e}")));
                }
                _ => continue,
            };
            let msg: SignalingMessage = serde_json::from_str(&text)
                .map_err(|e| CoreError::ConfigParse(format!("parse join response: {e}")))?;
            match msg {
                SignalingMessage::DeviceAuthChallenge { nonce, auth_version, server_audience, .. } => {
                    if sent_response || auth_version < 2 {
                        return Err(CoreError::Unknown(format!(
                            "unsupported device auth challenge (v{auth_version})"
                        )));
                    }
                    use base64::Engine as _;
                    let nonce_raw = base64::engine::general_purpose::STANDARD
                        .decode(&nonce)
                        .map_err(|e| CoreError::ConfigParse(format!("challenge nonce: {e}")))?;
                    let sig = self.identity.sign_device_auth_v2(&nonce_raw, &self.room_id, &server_audience);
                    let resp = SignalingMessage::DeviceAuthResponse { room_id: self.room_id.clone(), sig };
                    let json = serde_json::to_string(&resp)
                        .map_err(|e| CoreError::ConfigParse(format!("serialize auth response: {e}")))?;
                    sender
                        .send(Message::Text(json))
                        .await
                        .map_err(|e| CoreError::WebSocketDisconnect(format!("send DeviceAuthResponse: {e}")))?;
                    sent_response = true;
                }
                SignalingMessage::RoomJoined { .. } => {
                    tracing::info!("Joined room '{}'", self.room_id);
                    break;
                }
                SignalingMessage::DeviceAuthPending { device_id } => {
                    return Err(CoreError::Unknown(format!(
                        "device {device_id} awaiting admin approval (not enrolled)"
                    )));
                }
                SignalingMessage::Error { code: 0, .. } => continue,
                SignalingMessage::Error { code, message } => {
                    return Err(CoreError::Unknown(format!("room join failed [{code}]: {message}")));
                }
                _ => return Err(CoreError::Unknown("unexpected response to RoomJoin".into())),
            }
        }

        tracing::info!(
            "Signaling client ready — connected to {}, room={}",
            self.server_url,
            self.room_id
        );
        Ok((sender, receiver))
    }
}
