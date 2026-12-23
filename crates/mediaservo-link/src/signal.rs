//! Signaling client (WS to the server, reuses common `SignalingMessage`, PSK auth).
//!
//! Protocol flow (same as host):
//! 1. Connect to `{url}/ws`
//! 2. Send the raw PSK as the first text message
//! 3. Wait for the auth ack (`Error { code: 0 }`).
//! 4. Send `RoomJoin { room_id, peer_role, stream_id }`
//! 5. Wait for `RoomJoined { room_id, peer_id }`
//!
//! Phase B (B1): `connect_with_retry` reconnects with exponential backoff (each retry runs a
//! full connect -> PSK auth redone per connection); `SignalSession::on_disconnect` notifies
//! drops for upper layers to trigger reconnect; an explicit `close()` does not fire it).
//!
//! D2 gateway mode (`SignalClient::new_gateway`): the local wire wraps `LocalEnvelope`
//! (no PSK challenge - the gateway local side is unauthenticated; the vehicle PSK lives on the agent's remote connection).
use base64::Engine as _;
use ed25519_dalek::Signer as _;
use futures_util::{SinkExt, StreamExt};
use mediaservo_common::protocol::{
    PeerRole, SIGNALING_PROTOCOL_VERSION, SignalingMessage, negotiate_protocol,
};
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio::sync::{broadcast, mpsc};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, client_async, connect_async};

use crate::error::LinkError;

type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Local gateway envelope (D2: subprocess <-> host-agent local wire; downstream src is fixed "server").
/// Semantics in mediaservo-host::gateway (D1): RoomJoin interception / response routing / room rewrite.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalEnvelope {
    /// Subprocess ID (e.g. "host-streamer-cam0"); fixed "server" in the downstream direction.
    pub src: String,
    pub msg: SignalingMessage,
}

/// Disconnect-callback slot (shared by session and background task; fires at most once after registration).
type DisconnectSlot = std::sync::Arc<std::sync::Mutex<Option<Box<dyn Fn() + Send + Sync>>>>;

/// Signaling events.
#[derive(Debug, Clone)]
#[non_exhaustive]
// ponytail-era allow (N8 discipline): Message() dominates the enum size; boxing it would add a
// heap allocation per signaling event on the hot path — stack size here is cheaper than churn.
#[allow(clippy::large_enum_variant)]
pub enum SignalEvent {
    /// Connected and joined the room.
    Connected { room_id: String },
    /// A signaling message arrived.
    Message(SignalingMessage),
    /// Connection dropped.
    Disconnected { reason: String },
    /// Error (parse failure etc.).
    Error(String),
}

/// Reconnect config (coding-style retry_with_backoff pattern: base 100ms -> max 30s, ±25% jitter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryConfig {
    /// Max retries after the first attempt (total attempts = max_retries + 1).
    pub max_retries: u32,
    /// Base backoff for the first retry.
    pub base_delay: std::time::Duration,
    /// Backoff ceiling (caps exponential growth).
    pub max_delay: std::time::Duration,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 3,
            base_delay: std::time::Duration::from_millis(100),
            max_delay: std::time::Duration::from_secs(30),
        }
    }
}

/// Signaling client (one per node; connect establishes a session).
#[derive(Debug, Clone)]
pub struct SignalClient {
    url: String,
    psk: String,
    room_id: String,
    role: PeerRole,
    /// D2 local gateway mode: Some(src) = envelope wire (no PSK challenge, trust boundary 127.0.0.1);
    /// None = direct server connection (PSK auth).
    gateway_src: Option<String>,
    /// G4 device credential (D-H11): Some = RoomJoin carries device_id/device_secret (additive),
    /// verified by the server since G2; None = PSK auth path (status quo).
    device: Option<DeviceCredential>,
    /// device-enroll T7: public-key fingerprint identity (Some = Join carries device_pubkey into the
    /// signature chain, taking precedence over device). Passed through by gateway/host-agent assembly.
    identity: Option<DeviceIdentity>,
    /// S2 (client v2): account JWT. Some = carried in the handshake via the `Sec-WebSocket-Protocol`
    /// header (server signaling::ws_handler reads it there, accepting "Bearer <jwt>" and bare <jwt>;
    /// **not a query parameter** - the /ws route has no Query extractor), and the PSK text-frame phase is
    /// skipped (the session is already authenticated once the server verifies the JWT; a PSK frame would pollute the RoomJoin read).
    jwt: Option<String>,
    /// a2 (S0.5): one-shot re-attach ticket from the last session (server RoomJoined.session_nonce).
    /// Some = the next connect's RoomJoin carries resume (only v3 is accepted by the server);
    /// take-and-burn (never reused after consume or failure - replay protection is the server-side burn).
    resume_ticket: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    /// M2: one-time enrollment token sent in RoomJoin (never logged).
    enroll_token: Option<String>,
    /// M2 self-reported display metadata (additive RoomJoin fields).
    device_name: Option<String>,
    device_note: Option<String>,
    inventory: Option<mediaservo_common::protocol::DeviceInventory>,
}

/// Device credential (identity.json format + RoomJoin wire carrier, G4/D-H13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCredential {
    /// Device ID (generated by host init, e.g. `ms-<12 hex>`).
    pub device_id: String,
    /// Device secret (32 random bytes, hex).
    pub device_secret: String,
}

/// device-enroll signature-chain per-hop timeout (design §1: challenge unreached/unanswered for 5s = disconnect error).
const DEVICE_AUTH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Runtime device identity (device-enroll T6/T7, public-key fingerprint path): held by the gateway; RoomJoin carries
/// `pubkey_b64`; DeviceAuthChallenge is answered via [`DeviceIdentity::sign_device_auth`].
/// coexists with the secret form [`DeviceCredential`] for one cycle (D-E3).
#[derive(Clone)]
pub struct DeviceIdentity {
    /// Device ID (identity.json `device_id`, the server registry key).
    pub device_id: String,
    /// Ed25519 private key (loaded from `etc/link/signing.pem` PKCS#8; one key two uses, D-E1).
    pub signing: ed25519_dalek::SigningKey,
    /// Standard base64 (no newline) of the 32B verifying key = the RoomJoin.device_pubkey wire value.
    pub pubkey_b64: String,
}

impl DeviceIdentity {
    /// Assemble the public-key fingerprint identity from an instance dir (device-enroll T6 layout, D-H13):
    /// `identity.json` (device_id) + `etc/link/signing.pem` (Ed25519 PKCS#8).
    /// Missing identity.json -> `Ok(None)` (PSK fallback, D-E3 coexistence cycle); identity present but
    /// PEM missing/corrupt -> explicit Err (C15, no silent PSK downgrade).
    /// Shared single source for host-agent assembly and the client SDK (accountless-client-auth T3).
    pub fn load_from_instance_dir(dir: &std::path::Path) -> Result<Option<Self>, String> {
        #[derive(serde::Deserialize)]
        struct IdentityFile {
            device_id: String,
        }
        let id_path = dir.join("identity.json");
        let raw = match std::fs::read(&id_path) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("read failed {}: {e}", id_path.display())),
        };
        let id: IdentityFile = serde_json::from_slice(&raw)
            .map_err(|e| format!("parse failed {}: {e}", id_path.display()))?;
        use ed25519_dalek::pkcs8::DecodePrivateKey as _;
        let pem_path = dir.join("etc").join("link").join("signing.pem");
        let pem = std::fs::read(&pem_path)
            .map_err(|e| format!("read failed {}: {e}", pem_path.display()))?;
        let signing = ed25519_dalek::SigningKey::from_pkcs8_pem(&String::from_utf8_lossy(&pem))
            .map_err(|e| {
                format!("parse failed {} (Ed25519 PKCS#8 PEM): {e}", pem_path.display())
            })?;
        Ok(Some(Self::new(id.device_id, signing)))
    }

    /// Build from the private key and derive the public-key fingerprint.
    pub fn new(device_id: impl Into<String>, signing: ed25519_dalek::SigningKey) -> Self {
        let pubkey_b64 =
            base64::engine::general_purpose::STANDARD.encode(signing.verifying_key().to_bytes());
        Self { device_id: device_id.into(), signing, pubkey_b64 }
    }

    /// Byte contract (design §3): sig = base64( Ed25519::sign( nonce_raw(32B) || device_id || room_id ) ).
    /// Cross-verify anchor = server devices.rs::sig_vector (same constants must produce the same sig).
    pub fn sign_device_auth(&self, nonce_raw: &[u8], room_id: &str) -> String {
        let mut msg = Vec::with_capacity(nonce_raw.len() + self.device_id.len() + room_id.len());
        msg.extend_from_slice(nonce_raw);
        msg.extend_from_slice(self.device_id.as_bytes());
        msg.extend_from_slice(room_id.as_bytes());
        base64::engine::general_purpose::STANDARD.encode(self.signing.sign(&msg).to_bytes())
    }

    /// M2 v2 domain-separated signature: ms-device-auth-v2\0 || nonce32 ||
    /// u16be(len(device_id)) || device_id || u16be(len(room_id)) || room_id ||
    /// u16be(len(server_audience)) || server_audience.
    pub fn sign_device_auth_v2(
        &self,
        nonce_raw: &[u8],
        room_id: &str,
        server_audience: &str,
    ) -> String {
        let mut msg = Vec::with_capacity(
            64 + nonce_raw.len() + self.device_id.len() + room_id.len() + server_audience.len(),
        );
        msg.extend_from_slice(b"ms-device-auth-v2\0");
        msg.extend_from_slice(nonce_raw);
        for part in [self.device_id.as_str(), room_id, server_audience] {
            let len = part.len().min(u16::MAX as usize) as u16;
            msg.extend_from_slice(&len.to_be_bytes());
            msg.extend_from_slice(&part.as_bytes()[..len as usize]);
        }
        base64::engine::general_purpose::STANDARD.encode(self.signing.sign(&msg).to_bytes())
    }
}

impl std::fmt::Debug for DeviceIdentity {
    /// Never log the private key: signing is shown as a placeholder.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceIdentity")
            .field("device_id", &self.device_id)
            .field("pubkey_b64", &self.pubkey_b64)
            .field("signing", &"<redacted>")
            .finish()
    }
}

impl SignalClient {
    pub fn new(url: &str, psk: &str, room_id: &str, role: PeerRole) -> Self {
        Self {
            url: url.trim_end_matches('/').to_string(),
            psk: psk.to_string(),
            room_id: room_id.to_string(),
            role,
            gateway_src: None,
            device: None,
            identity: None,
            jwt: None,
            resume_ticket: std::sync::Arc::new(std::sync::Mutex::new(None)),
            enroll_token: None,
            device_name: None,
            device_note: None,
            inventory: None,
        }
    }

    /// Attach the one-time enrollment token for M2 first-time enrollment.
    pub fn with_enroll_token(mut self, token: Option<String>) -> Self {
        self.enroll_token = token;
        self
    }
    /// Attach self-reported display metadata (additive; never auth input).
    pub fn with_device_meta(
        mut self,
        device_name: Option<String>,
        device_note: Option<String>,
        inventory: Option<mediaservo_common::protocol::DeviceInventory>,
    ) -> Self {
        self.device_name = device_name;
        self.device_note = device_note;
        self.inventory = inventory;
        self
    }

    /// Local gateway mode (D2): WS to host-agent, no PSK challenge (the gateway local side is
    /// unauthenticated; the vehicle PSK lives on the agent's remote connection); every message is wrapped in LocalEnvelope {src, msg}.
    pub fn new_gateway(url: &str, src: &str, room_id: &str, role: PeerRole) -> Self {
        Self {
            url: url.trim_end_matches('/').to_string(),
            psk: String::new(),
            room_id: room_id.to_string(),
            role,
            gateway_src: Some(src.to_string()),
            device: None,
            identity: None,
            jwt: None,
            resume_ticket: std::sync::Arc::new(std::sync::Mutex::new(None)),
            enroll_token: None,
            device_name: None,
            device_note: None,
            inventory: None,
        }
    }

    /// Attach device credential (G4): RoomJoin carries device_id/device_secret (additive, coexists with PSK).
    pub fn with_device_credentials(mut self, device: DeviceCredential) -> Self {
        self.device = Some(device);
        self
    }

    /// a2: set the re-attach ticket (gateway refills the last nonce on drop; None = clear, full join).
    pub fn set_resume_ticket(&self, nonce: Option<String>) {
        if let Ok(mut g) = self.resume_ticket.lock() {
            *g = nonce;
        }
    }

    /// a2: take and clear (one-shot).
    fn take_resume_ticket(&self) -> Option<String> {
        self.resume_ticket.lock().ok().and_then(|mut g| g.take())
    }

    /// Attach device identity (device-enroll T7): RoomJoin carries device_pubkey; when the challenge arrives,
    /// sign DeviceAuthResponse with the private key; not approved (manual mode) -> `LinkError::EnrollPending`.
    pub fn with_device_identity(mut self, identity: DeviceIdentity) -> Self {
        self.identity = Some(identity);
        self
    }

    /// S2: attach the account JWT (from the login REST). The handshake sends `Sec-WebSocket-Protocol: <jwt>`,
    /// skipping the PSK text frame during connect (the JWT is the credential; per D273 the auth terminal state is server 4011).
    /// Plain `ws://` only (wss needs a TLS connector, an S4+ decision - same scope as login v1).
    pub fn with_jwt(mut self, token: impl Into<String>) -> Self {
        self.jwt = Some(token.into());
        self
    }

    /// Connect to the server, PSK-auth, join the room, return the session.
    pub async fn connect(&self) -> Result<SignalSession, LinkError> {
        let ws_stream = match &self.jwt {
            None => {
                connect_async(&self.url)
                    .await
                    .map_err(|e| LinkError::Signal(format!("connect {}: {e}", self.url)))?
                    .0
            }
            Some(token) => {
                // JWT rides the subprotocol header (the server only accepts this channel). The hand-built request exists just to inject it.
                use tokio_tungstenite::tungstenite::client::IntoClientRequest;
                let mut request = self
                    .url
                    .as_str()
                    .into_client_request()
                    .map_err(|e| LinkError::Signal(format!("jwt handshake request: {e}")))?;
                request.headers_mut().insert(
                    "sec-websocket-protocol",
                    token
                        .as_str()
                        .parse()
                        .map_err(|e| LinkError::Signal(format!("jwt header value: {e}")))?,
                );
                let host = request
                    .uri()
                    .host()
                    .ok_or_else(|| LinkError::Signal(format!("no host in url {}", self.url)))?
                    .to_string();
                let port = request.uri().port_u16().unwrap_or(80);
                let tcp = TcpStream::connect((host.as_str(), port))
                    .await
                    .map_err(|e| LinkError::Signal(format!("connect {}: {e}", self.url)))?;
                client_async(request, MaybeTlsStream::Plain(tcp))
                    .await
                    .map_err(|e| LinkError::Signal(format!("connect {}: {e}", self.url)))?
                    .0
            }
        };
        let (mut sender, mut receiver) = ws_stream.split();

        // Phase 1: PSK auth - direct-server mode only; the gateway local side is unauthenticated (D2,
        // trust boundary 127.0.0.1; the vehicle PSK lives on the agent's remote connection)
        if self.gateway_src.is_none() && self.jwt.is_none() {
            sender
                .send(Message::Text(self.psk.clone()))
                .await
                .map_err(|e| LinkError::Signal(format!("send auth: {e}")))?;
            let auth_msg = receiver
                .next()
                .await
                .ok_or_else(|| LinkError::Signal("connection closed during auth".into()))?
                .map_err(|e| LinkError::Signal(format!("auth read: {e}")))?;
            let auth_msg = match auth_msg {
                Message::Text(t) => serde_json::from_str::<SignalingMessage>(&t)
                    .map_err(|e| LinkError::Signal(format!("parse auth response: {e}")))?,
                Message::Close(_) => return Err(LinkError::Signal("closed during auth".into())),
                _ => return Err(LinkError::Signal("unexpected auth response".into())),
            };
            match auth_msg {
                SignalingMessage::Error { code: 0, .. } => {}
                SignalingMessage::Error { code, message } => {
                    return Err(LinkError::Signal(format!("auth denied [{code}]: {message}")));
                }
                _ => return Err(LinkError::Signal("unexpected auth message".into())),
            }
        }
        // For JWT-subprotocol connections the server still sends the auth ack (unconditional line) -
        // this side must consume it, or it leaks into the RoomJoined read window as a join reply (S2b live proof:
        // "room join failed [0]: authenticated").
        if self.gateway_src.is_none() && self.jwt.is_some() {
            let auth_msg = receiver
                .next()
                .await
                .ok_or_else(|| LinkError::Signal("connection closed during auth".into()))?
                .map_err(|e| LinkError::Signal(format!("auth read: {e}")))?;
            match auth_msg {
                Message::Text(t) => match serde_json::from_str::<SignalingMessage>(&t) {
                    Ok(SignalingMessage::Error { code: 0, .. }) => {}
                    Ok(SignalingMessage::Error { code, message }) => {
                        return Err(LinkError::Signal(format!("auth denied [{code}]: {message}")));
                    }
                    Ok(other) => {
                        return Err(LinkError::Signal(format!(
                            "unexpected auth message: {other:?}"
                        )));
                    }
                    Err(e) => return Err(LinkError::Signal(format!("parse auth response: {e}"))),
                },
                Message::Close(_) => return Err(LinkError::Signal("closed during auth".into())),
                _ => return Err(LinkError::Signal("unexpected auth response".into())),
            }
        }

        // Phase 2: join the room (gateway mode wraps LocalEnvelope)
        let join = SignalingMessage::RoomJoin {
            room_id: self.room_id.clone(),
            peer_role: self.role.clone(),
            stream_id: None,
            device_id: self
                .identity
                .as_ref()
                .map(|i| i.device_id.clone())
                .or_else(|| self.device.as_ref().map(|d| d.device_id.clone())),
            device_secret: self.device.as_ref().map(|d| d.device_secret.clone()),
            device_pubkey: self.identity.as_ref().map(|i| i.pubkey_b64.clone()),
            // S0: declare this side's dialect ceiling (server takes min and returns the negotiated value).
            protocol: Some(SIGNALING_PROTOCOL_VERSION),
            client_version: None,
            // a2: with a one-shot ticket, declare resume (server side: negotiated>=3 + full re-auth + nonce check).
            resume: self.take_resume_ticket(),
        
            device_name: self.device_name.clone(),
            device_note: self.device_note.clone(),
            inventory: self.inventory.clone(),
            enroll_token: self.enroll_token.clone(),
        };
        let (join_json, unwrap) = match &self.gateway_src {
            Some(src) => (
                serde_json::to_string(&LocalEnvelope { src: src.clone(), msg: join })
                    .map_err(|e| LinkError::Signal(format!("serialize RoomJoin envelope: {e}")))?,
                true,
            ),
            None => (
                serde_json::to_string(&join)
                    .map_err(|e| LinkError::Signal(format!("serialize RoomJoin: {e}")))?,
                false,
            ),
        };
        sender
            .send(Message::Text(join_json))
            .await
            .map_err(|e| LinkError::Signal(format!("send RoomJoin: {e}")))?;
        let joined = if self.identity.is_some() {
            // device-enroll §1: after a pubkey Join, every hop's reply (challenge/terminal) must be <=5s; silence = disconnect error
            tokio::time::timeout(DEVICE_AUTH_TIMEOUT, read_join_response(&mut receiver, unwrap))
                .await
                .map_err(|_| {
                    LinkError::Signal(
                        "device auth: no server response within 5s after RoomJoin".into(),
                    )
                })??
        } else {
            read_join_response(&mut receiver, unwrap).await?
        };
        let joined = match (&self.identity, &joined) {
            (Some(_), SignalingMessage::DeviceAuthChallenge { .. })
            | (Some(_), SignalingMessage::DeviceAuthPending { .. }) => {
                self.run_device_auth(joined, &mut sender, &mut receiver, unwrap).await?
            }
            _ => joined,
        };
        match joined {
            SignalingMessage::RoomJoined { room_id, peer_id, protocol, session_nonce, .. } => {
                let (events_tx, _) = broadcast::channel(64);
                // a3 (S0.5): two bounded queues - hi (auth/control/everything not whitelisted) backpressures without dropping;
                // lo (closed whitelist {StatusReport}) is best-effort, full = drop + count.
                let (hi_tx, hi_rx) = mpsc::channel(64);
                let (lo_tx, lo_rx) = mpsc::channel(16);
                let dropped = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
                let on_disconnect = DisconnectSlot::default();
                let alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
                let task = tokio::spawn(session_task(
                    receiver,
                    sender,
                    hi_rx,
                    lo_rx,
                    events_tx.clone(),
                    on_disconnect.clone(),
                    alive.clone(),
                    self.gateway_src.clone(),
                ));
                let _ = events_tx.send(SignalEvent::Connected { room_id: room_id.clone() });
                Ok(SignalSession {
                    room_id,
                    peer_id,
                    negotiated: negotiate_protocol(protocol),
                    session_nonce,
                    hi_tx,
                    lo_tx,
                    dropped,
                    events_tx,
                    task,
                    on_disconnect,
                    alive,
                })
            }
            SignalingMessage::Error { code, message } => {
                Err(LinkError::Signal(format!("room join failed [{code}]: {message}")))
            }
            _ => Err(LinkError::Signal("unexpected response to RoomJoin".into())),
        }
    }

    /// Signature reply chain (device-enroll §4 revision): challenge -> sign DeviceAuthResponse -> (re)read;
    /// terminal states (RoomJoined/Error) pass through to the caller's match; DeviceAuthPending -> typed EnrollPending.
    /// Caller guarantees identity = Some; 5s per-hop timeout = disconnect error (§1).
    async fn run_device_auth(
        &self,
        first: SignalingMessage,
        sender: &mut futures_util::stream::SplitSink<WsStream, Message>,
        receiver: &mut futures_util::stream::SplitStream<WsStream>,
        unwrap: bool,
    ) -> Result<SignalingMessage, LinkError> {
        let identity = self
            .identity
            .as_ref()
            .ok_or_else(|| LinkError::Signal("device auth without identity (internal)".into()))?;
        let mut msg = first;
        loop {
            msg = match msg {
                SignalingMessage::DeviceAuthChallenge { nonce, auth_version, server_audience, .. } => {
                    let nonce_raw = base64::engine::general_purpose::STANDARD
                        .decode(&nonce)
                        .map_err(|e| LinkError::Signal(format!("challenge nonce base64: {e}")))?;
                    if nonce_raw.len() != 32 {
                        return Err(LinkError::Signal(format!(
                            "challenge nonce must be 32 bytes, got {}",
                            nonce_raw.len()
                        )));
                    }
                    let sig = if auth_version >= 2 {
                        identity.sign_device_auth_v2(&nonce_raw, &self.room_id, &server_audience)
                    } else {
                        identity.sign_device_auth(&nonce_raw, &self.room_id)
                    };
                    let resp = SignalingMessage::DeviceAuthResponse {
                        room_id: self.room_id.clone(),
                        sig,
                    };
                    let json = match &self.gateway_src {
                        Some(src) => {
                            serde_json::to_string(&LocalEnvelope { src: src.clone(), msg: resp })
                        }
                        None => serde_json::to_string(&resp),
                    }
                    .map_err(|e| LinkError::Signal(format!("serialize DeviceAuthResponse: {e}")))?;
                    sender
                        .send(Message::Text(json))
                        .await
                        .map_err(|e| LinkError::Signal(format!("send DeviceAuthResponse: {e}")))?;
                    tokio::time::timeout(DEVICE_AUTH_TIMEOUT, read_join_response(receiver, unwrap))
                        .await
                        .map_err(|_| {
                            LinkError::Signal(
                            "device auth: no server response within 5s after DeviceAuthResponse"
                                .into(),
                        )
                        })??
                }
                SignalingMessage::DeviceAuthPending { device_id } => {
                    return Err(LinkError::EnrollPending { device_id });
                }
                other => return Ok(other),
            };
        }
    }

    /// Connect with automatic retries (exponential backoff + ±25% jitter).
    ///
    /// Every retry runs a full `connect()` (WS connect -> PSK auth -> join room),
    /// so auth is redone automatically on reconnect (PSK challenge is per connection, no extra state).
    pub async fn connect_with_retry(&self, cfg: RetryConfig) -> Result<SignalSession, LinkError> {
        let mut attempt = 0u32;
        loop {
            match self.connect().await {
                Ok(session) => return Ok(session),
                Err(e) if attempt < cfg.max_retries => {
                    let backoff = cfg
                        .base_delay
                        .saturating_mul(2u32.saturating_pow(attempt))
                        .min(cfg.max_delay);
                    let sleep = jittered(backoff);
                    tracing::warn!(
                        "signal connect failed (attempt {}) to {}, retry in {:?}: {e}",
                        attempt + 1,
                        self.url,
                        sleep
                    );
                    tokio::time::sleep(sleep).await;
                    attempt += 1;
                }
                Err(e @ LinkError::EnrollPending { .. }) => return Err(e),
                Err(e) => {
                    return Err(LinkError::Signal(format!(
                        "connect after {} retries: {e}",
                        cfg.max_retries
                    )));
                }
            }
        }
    }
}

/// Signaling session: send pushes messages, events receives them.
pub struct SignalSession {
    room_id: String,
    /// peer_id from RoomJoined (used by the D1 gateway to synthesize subprocess replies).
    peer_id: String,
    /// S0: negotiated dialect version (server RoomJoined.protocol; default = v1).
    negotiated: u32,
    /// a2: one-shot re-attach ticket (server issues when negotiated>=3; the server-side burn guarantees one use).
    session_nonce: Option<String>,
    /// a3: high-priority bounded queue (auth/control/everything not whitelisted).
    hi_tx: mpsc::Sender<SignalingMessage>,
    /// a3: low-priority best-effort queue (closed whitelist {StatusReport}) - full means dropped, counted.
    lo_tx: mpsc::Sender<SignalingMessage>,
    dropped: std::sync::Arc<std::sync::atomic::AtomicU64>,
    events_tx: broadcast::Sender<SignalEvent>,
    task: tokio::task::JoinHandle<()>,
    on_disconnect: DisconnectSlot,
    /// Non-lossy liveness flag: true while `session_task` runs, false once it exits (every
    /// break path). Lets an upper layer that lost events to a broadcast overflow re-check the
    /// real link state instead of guessing from the (possibly truncated) event stream.
    alive: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl std::fmt::Debug for SignalSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignalSession")
            .field("room_id", &self.room_id)
            .field("peer_id", &self.peer_id)
            .finish()
    }
}

/// Cloneable send-only handle to an active signaling session (used by SDK gate pumps).
#[derive(Clone)]
pub struct SignalSender {
    hi_tx: mpsc::Sender<SignalingMessage>,
    lo_tx: mpsc::Sender<SignalingMessage>,
    dropped: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

async fn send_queued(
    hi_tx: &mpsc::Sender<SignalingMessage>,
    lo_tx: &mpsc::Sender<SignalingMessage>,
    dropped: &std::sync::atomic::AtomicU64,
    msg: SignalingMessage,
) -> Result<(), LinkError> {
    if is_low_priority(&msg) {
        if lo_tx.try_send(msg).is_err() {
            let n = dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if n == 1 || n.is_multiple_of(64) {
                tracing::warn!("a3: low-priority queue full, StatusReport dropped (cumulative {n})");
            }
        }
        return Ok(());
    }
    hi_tx.send(msg).await.map_err(|_| LinkError::Signal("session closed".into()))
}

impl SignalSender {
    pub async fn send(&self, msg: SignalingMessage) -> Result<(), LinkError> {
        send_queued(&self.hi_tx, &self.lo_tx, &self.dropped, msg).await
    }
}

impl SignalSession {
    /// Cloneable send-only handle (background tasks).
    pub fn sender(&self) -> SignalSender {
        SignalSender {
            hi_tx: self.hi_tx.clone(),
            lo_tx: self.lo_tx.clone(),
            dropped: std::sync::Arc::clone(&self.dropped),
        }
    }

    /// Subscribe to signaling events (returns a new receiver).
    pub fn events(&self) -> broadcast::Receiver<SignalEvent> {
        self.events_tx.subscribe()
    }

    /// Non-lossy liveness query (B3): true while the WS session task is running. Unlike a
    /// broadcast event, this cannot be dropped by an overflow -- a supervisor that lost events
    /// to `Lagged` uses it to decide whether the loss hid a disconnect.
    pub fn is_alive(&self) -> bool {
        self.alive.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Register a disconnect callback: fires once when the WS drops (peer Close / network error), letting upper layers reconnect.
    /// Note: an explicit `close()` does not fire it.
    pub fn on_disconnect(&self, cb: Box<dyn Fn() + Send + Sync>) {
        if let Ok(mut slot) = self.on_disconnect.lock() {
            *slot = Some(cb);
        }
    }

    /// Send one signaling message (JSON-serialized, written to the WS).
    /// a3 routing: whitelist (StatusReport) -> lo try_send (full = drop + count, keeps freshness under congestion);
    /// everything else -> hi await backpressure (auth/control/terminal never dropped).
    pub async fn send(&self, msg: SignalingMessage) -> Result<(), LinkError> {
        send_queued(&self.hi_tx, &self.lo_tx, &self.dropped, msg).await
    }

    /// Current room ID.
    pub fn room_id(&self) -> &str {
        &self.room_id
    }

    /// Current session peer_id (assigned by the server at RoomJoined; D1 gateway synthesizes subprocess replies).
    pub fn peer_id(&self) -> &str {
        &self.peer_id
    }

    /// S0 dialect negotiation result (min(client claim, server max); 1 = legacy peer/server).
    #[must_use]
    pub fn negotiated_protocol(&self) -> u32 {
        self.negotiated
    }

    /// a2: re-attach ticket issued by the last session (None = v3 not negotiated; consumer: the B3 resume link).
    #[must_use]
    pub fn session_nonce(&self) -> Option<&str> {
        self.session_nonce.as_deref()
    }

    /// a3: cumulative low-priority drops (SLA measurement surface; StatusReport passthrough wired when needed).
    #[must_use]
    pub fn dropped_low(&self) -> u64 {
        self.dropped.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Close the session: stop the send channels and await background-task exit.
    pub async fn close(self) -> Result<(), LinkError> {
        drop((self.hi_tx, self.lo_tx)); // both channels closed -> writer exits; a single None is not misjudged
        let _ = self.task.await;
        Ok(())
    }
}

/// First RoomJoin response: one WS frame read + (envelope) JSON parse (moved verbatim from connect's original path).
async fn read_join_response(
    receiver: &mut futures_util::stream::SplitStream<WsStream>,
    unwrap: bool,
) -> Result<SignalingMessage, LinkError> {
    let joined = receiver
        .next()
        .await
        .ok_or_else(|| LinkError::Signal("connection closed during room join".into()))?
        .map_err(|e| LinkError::Signal(format!("RoomJoin read: {e}")))?;
    match joined {
        Message::Text(t) => {
            if unwrap {
                let env: LocalEnvelope = serde_json::from_str(&t)
                    .map_err(|e| LinkError::Signal(format!("parse envelope response: {e}")))?;
                Ok(env.msg)
            } else {
                serde_json::from_str::<SignalingMessage>(&t)
                    .map_err(|e| LinkError::Signal(format!("parse RoomJoined: {e}")))
            }
        }
        Message::Close(_) => Err(LinkError::Signal("closed during room join".into())),
        _ => Err(LinkError::Signal("unexpected RoomJoined response".into())),
    }
}

/// a3 (S0.5): closed drop whitelist - v1 only {StatusReport} (high-frequency, one drop is harmless, the next overwrites).
/// New entries must be listed explicitly with a reviewed "droppable" justification.
#[must_use]
fn is_low_priority(msg: &SignalingMessage) -> bool {
    matches!(msg, SignalingMessage::StatusReport { .. })
}

/// R14 (forward compatibility): parse one inbound frame. An unknown variant
/// (a newer server dialect) is logged at debug level and ignored; malformed
/// frames still surface as errors. This must land before the dialect bump so a
/// rebuilt client claiming v4 does not error on every future message.
fn parse_incoming(text: &str, gateway: bool) -> Result<Option<SignalingMessage>, String> {
    let parsed = if gateway {
        serde_json::from_str::<LocalEnvelope>(text)
            .map(|env| env.msg)
            .map_err(|e| format!("parse envelope: {e}"))
    } else {
        serde_json::from_str::<SignalingMessage>(text).map_err(|e| format!("parse message: {e}"))
    };
    match parsed {
        Ok(msg) => Ok(Some(msg)),
        Err(e) if e.contains("unknown variant") => {
            tracing::debug!(error = %e, "ignoring unknown signaling variant (forward compatibility)");
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Background task: WS read -> events; dual upstream queues (hi dequeued first / lo best-effort) -> WS write.
/// D2 gateway mode: with gateway_src = Some(src), both directions wrap the LocalEnvelope envelope.
#[allow(clippy::too_many_arguments)] // a private task entry: the split WS halves + queues are the minimal borrowed set, bundling would just move the noise
async fn session_task(
    mut ws_rx: futures_util::stream::SplitStream<WsStream>,
    mut ws_tx: futures_util::stream::SplitSink<WsStream, Message>,
    mut hi_rx: mpsc::Receiver<SignalingMessage>,
    mut lo_rx: mpsc::Receiver<SignalingMessage>,
    events_tx: broadcast::Sender<SignalEvent>,
    on_disconnect: DisconnectSlot,
    alive: std::sync::Arc<std::sync::atomic::AtomicBool>,
    gateway_src: Option<String>,
) {
    // a1 client side: periodic ping (under a split sink, auto pong needs a write poll to flush it -
    // two-way ping is the honest no-false-kill solution) + 15s inbound silence kills (budget aligned with
    // the server's interval*(miss+1); wording discipline: not a "seconds-level" promise). The gateway local loopback skips heartbeats (drops show instantly).
    let mut hb = tokio::time::interval(std::time::Duration::from_secs(5));
    hb.tick().await; // swallow interval's t=0 ready tick (pinging right after connect = pointless frame)
    let mut last_rx = std::time::Instant::now();
    loop {
        // biased: read first (starving reads = false liveness death + pong never flushed); hi before lo (app-layer HoL antidote,
        // boundaries in PLAN §11.2 a3 - kernel/TCP belongs to the e-stop dual path, dead links to this heartbeat).
        let outbound = tokio::select! {
            biased;
            ws = ws_rx.next() => {
                last_rx = std::time::Instant::now();
                match ws {
                    Some(Ok(Message::Text(text))) => {
                        match parse_incoming(&text, gateway_src.is_some()) {
                            Ok(Some(m)) => { let _ = events_tx.send(SignalEvent::Message(m)); }
                            Ok(None) => {} // R14: unknown variant ignored (debug-logged)
                            Err(e) => { let _ = events_tx.send(SignalEvent::Error(e)); }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        let _ = events_tx.send(SignalEvent::Disconnected { reason: "connection closed".into() });
                        fire_disconnect(&on_disconnect);
                        break;
                    }
                    Some(Ok(_)) => {} // ignore non-text (incl. inbound pong - tokio-tungstenite already answered it)
                    Some(Err(e)) => {
                        let _ = events_tx.send(SignalEvent::Error(e.to_string()));
                        // S6/K1 root fix: a read error = dead connection (same fact as the Close/None arms) -
                        // emitting only Error without Disconnected left RST-style drops (bare peer kill)
                        // permanently silent downstream (client supervisor never saw dead, caught live by drills e/f).
                        let _ = events_tx.send(SignalEvent::Disconnected {
                            reason: format!("ws read error: {e}"),
                        });
                        fire_disconnect(&on_disconnect);
                        break;
                    }
                }
                continue;
            }
            m = hi_rx.recv() => m,
            m = lo_rx.recv() => m,
            _ = hb.tick() => {
                if gateway_src.is_some() {
                    continue; // local loopback mode: no heartbeat
                }
                if last_rx.elapsed() > std::time::Duration::from_secs(15) {
                    tracing::warn!("a1: 15s inbound silence -> declaring dead, proactive disconnect into the existing reconnect");
                    let _ = events_tx.send(SignalEvent::Disconnected {
                        reason: "heartbeat silent >15s".into(),
                    });
                    fire_disconnect(&on_disconnect);
                    break;
                }
                if ws_tx.send(Message::Ping("mediaservo-hb".into())).await.is_err() {
                    fire_disconnect(&on_disconnect);
                    break;
                }
                continue;
            }
        };
        let Some(m) = outbound else { break }; // both senders gone = session closed on purpose, no disconnect callback
        let json = match &gateway_src {
            Some(src) => serde_json::to_string(&LocalEnvelope { src: src.clone(), msg: m })
                .map_err(|e| format!("serialize envelope: {e}")),
            None => serde_json::to_string(&m).map_err(|e| format!("serialize: {e}")),
        };
        let json = match json {
            Ok(j) => j,
            Err(e) => {
                let _ = events_tx.send(SignalEvent::Error(e));
                continue;
            }
        };
        if ws_tx.send(Message::Text(json)).await.is_err() {
            fire_disconnect(&on_disconnect);
            break;
        }
    }
    // B3: any exit path (peer close / read error / heartbeat silence / send failure / deliberate
    // close) flips the non-lossy flag before the task ends, so `is_alive()` never answers stale.
    alive.store(false, std::sync::atomic::Ordering::Release);
}

/// Fire the disconnect callback once (after take, guaranteed single fire; user code runs outside the lock to avoid poisoning).
fn fire_disconnect(slot: &DisconnectSlot) {
    let cb = match slot.lock() {
        Ok(mut g) => g.take(),
        Err(poisoned) => poisoned.into_inner().take(),
    };
    if let Some(cb) = cb {
        cb();
    }
}

/// Exponential backoff x ±25% jitter (xorshift32 seeded from the clock, avoiding an RNG dependency).
fn jittered(backoff: std::time::Duration) -> std::time::Duration {
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u32)
        .unwrap_or(0x9e37_79b9);
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    let jitter = (seed as f64 / u32::MAX as f64) * 0.5 - 0.25;
    std::time::Duration::from_secs_f64(backoff.as_secs_f64() * (1.0 + jitter))
}

#[cfg(test)]
mod tests {

    // -- T3 loader pin (accountless-client-auth: single instance-dir assembly) --
    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir()
            .join(format!("ms-link-ident-{tag}-{nanos}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir temp");
        dir
    }

    #[test]
    fn identity_dir_missing_file_is_none_psk_fallback() {
        let dir = temp_dir("missing");
        assert!(matches!(DeviceIdentity::load_from_instance_dir(&dir), Ok(None)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn identity_dir_loads_and_derives_pubkey_fingerprint() {
        use ed25519_dalek::pkcs8::EncodePrivateKey;
        use pkcs8::LineEnding;
        let dir = temp_dir("load");
        std::fs::write(dir.join("identity.json"), r#"{"device_id":"ms-test-01"}"#).unwrap();
        let link = dir.join("etc").join("link");
        std::fs::create_dir_all(&link).unwrap();
        let sk = ed25519_dalek::SigningKey::from_bytes(&[7u8; 32]);
        let pem = sk.to_pkcs8_pem(LineEnding::LF).expect("pem encode");
        std::fs::write(link.join("signing.pem"), pem.as_bytes()).unwrap();
        let ident = DeviceIdentity::load_from_instance_dir(&dir).expect("load ok").expect("Some");
        assert_eq!(ident.device_id, "ms-test-01");
        assert_eq!(
            ident.pubkey_b64,
            base64::engine::general_purpose::STANDARD.encode(sk.verifying_key().to_bytes()),
            "fingerprint must derive from the same private key"
        );
        // corrupt PEM -> explicit Err (no silent PSK downgrade, C15).
        std::fs::write(link.join("signing.pem"), b"-----BEGIN PRIVATE KEY-----\nbroken\n").unwrap();
        let err = DeviceIdentity::load_from_instance_dir(&dir).expect_err("corrupt pem must err");
        assert!(err.contains("parse failed") && err.contains("signing.pem"), "{err}");
        std::fs::remove_dir_all(&dir).ok();
    }

    use super::*;

    /// Bare TCP mock: read the handshake headers -> assert the subprotocol -> finish 101 (echo the subprotocol, same shape as the server ws_handler)
    /// -> delayed close. A jwt-form connect should pass the handshake and report closed at the RoomJoin read (= proof the handshake passed),
    /// and go straight to join (the PSK frame phase was skipped - otherwise behavior before mock close differs).
    async fn jwt_handshake_mock() -> std::net::SocketAddr {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut byte = [0u8; 1];
            while !buf.ends_with(b"\r\n\r\n") {
                if tokio::io::AsyncReadExt::read(&mut sock, &mut byte).await.unwrap_or(0) == 0 {
                    return;
                }
                buf.push(byte[0]);
            }
            let raw = String::from_utf8_lossy(&buf).to_string();
            let text = raw.to_lowercase();
            // the key is case-sensitive (base64) - extract from the raw text, never the to_lowercase'd copy.
            let key = raw
                .lines()
                .find_map(|l| {
                    let (name, v) = l.split_once(':')?;
                    (name.eq_ignore_ascii_case("sec-websocket-key")).then(|| v.trim().to_string())
                })
                .expect("mock: handshake missing key");
            assert!(
                text.contains("sec-websocket-protocol: jwt.tok.en"),
                "handshake must carry the subprotocol header, got:\n{text}"
            );
            let accept =
                tokio_tungstenite::tungstenite::handshake::derive_accept_key(key.as_bytes());
            let resp = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: jwt.tok.en\r\n\r\n"
            );
            let _ = tokio::io::AsyncWriteExt::write_all(&mut sock, resp.as_bytes()).await;
            // the real server unconditionally sends the auth ack first even for JWT connections (S2b lesson) - the mock adds it:
            // one unmasked text frame (FIN|opcode1, len<126, no extended length); consuming it hands the read to RoomJoin.
            let payload = br#"{"type":"error","code":0,"message":"authenticated"}"#;
            let mut frame = vec![0x81u8, payload.len() as u8];
            frame.extend_from_slice(payload);
            let _ = tokio::io::AsyncWriteExt::write_all(&mut sock, &frame).await;
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        });
        addr
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn jwt_connect_sends_subprotocol_and_skips_psk() {
        let addr = jwt_handshake_mock().await;
        let client = SignalClient::new(
            &format!("ws://{addr}/ws"),
            "unused-psk",
            "test-room",
            PeerRole::Consumer,
        )
        .with_jwt("jwt.tok.en");
        let err = client.connect().await.expect_err(
            "mock closes after handshake -> the join read must fail (proof the handshake passed)",
        );
        // must die at the RoomJoin read - the handshake passed and the PSK frame phase was skipped (not the "auth denied/
        // unexpected auth response" paths).
        let text = err.to_string();
        assert!(
            text.contains("RoomJoin"),
            "expected a RoomJoin-phase error (= PSK phase skipped), got: {err}"
        );
    }

    #[test]
    fn with_jwt_is_additive_builder() {
        let c = SignalClient::new("ws://h/ws", "psk", "r", PeerRole::Consumer);
        assert!(c.jwt.is_none());
        let c = c.with_jwt("tok");
        assert_eq!(c.jwt.as_deref(), Some("tok"));
    }

    #[test]
    fn unknown_variant_is_ignored_not_an_error() {
        let parsed = parse_incoming(r#"{"type":"future_floor_variant","generation":1}"#, false);
        assert!(matches!(parsed, Ok(None)));
    }

    #[test]
    fn unknown_variant_in_gateway_envelope_is_ignored() {
        let parsed =
            parse_incoming(r#"{"src":"server","msg":{"type":"future_floor_variant"}}"#, true);
        assert!(matches!(parsed, Ok(None)));
    }

    #[test]
    fn malformed_frame_still_errors() {
        assert!(parse_incoming("{not json", false).is_err());
    }

    #[test]
    fn known_variant_still_parses() {
        let parsed = parse_incoming(r#"{"type":"room_leave","room_id":"r","peer_id":"p"}"#, false);
        assert!(matches!(parsed, Ok(Some(SignalingMessage::RoomLeave { .. }))));
    }
}
