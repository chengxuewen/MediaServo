use crate::audit::{self, AuditEvent};
use crate::devices::{self, DeviceRegistry, PendingTable};
use crate::health::{HealthChecker, HealthStatus, ReadinessChecker};
use crate::roles::{AccountIdentity, CockpitRole, SessionIdentity};
use crate::room::RoomManager;
use crate::status::StatusRegistry;
use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use axum::routing::get;
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt}; // the handle_socket WS pump consumes it unconditionally (the stub posture needs it too --
// it was once wrongly gated behind the sfu cfg = the root cause of the --no-default-features lib compile break)
use mediaservo_common::auth::{JwtAuth, SimplePskAuth};
use mediaservo_common::error::CoreError;
use mediaservo_common::floor::{FloorEvent, FloorSignal};
use mediaservo_common::protocol::{PeerRole, SignalingMessage};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::sync::broadcast;
use tokio::sync::watch;

struct RoomChannel {
    tx: broadcast::Sender<String>,
}

impl RoomChannel {
    fn new() -> Self {
        let (tx, _) = broadcast::channel::<String>(4096); // ponytail: 4096 frames ~= 4s at 1k fps
        Self { tx }
    }
}

#[derive(Clone)]
pub struct SignalingServer {
    channels: Arc<dashmap::DashMap<String, RoomChannel>>,
    pub room_manager: RoomManager,
    /// SFU manager for mediasoup transport negotiation.
    #[cfg(feature = "sfu-mediasoup")]
    pub sfu_manager: Arc<crate::sfu::SfuManager>,
    /// Shutdown signal — send `true` to request draining.
    shutdown_tx: watch::Sender<bool>,
    /// Number of currently active WebSocket connections.
    active_connections: Arc<AtomicUsize>,
    /// Admin events channel (triggers second-level list refresh; same source as main.rs AdminState.event_tx).
    admin_events: tokio::sync::broadcast::Sender<String>,
    pub ws_max_message_size: usize,
    /// a1 heartbeat (S0.5): the interval in seconds for server-initiated pings; 0 = off. env MEDIASERVO_WS_PING_SECS.
    pub ws_ping_secs: u64,
    /// a1: `miss` consecutive intervals without a pong -> judged dead (detection budget = interval x (miss+1), about 10-15s --
    /// not a "second-level" promise; RST/TCP errors are immediate). env MEDIASERVO_WS_PONG_MISS.
    pub ws_pong_miss: u32,
    /// a1 companion: the bare-wait cap after connecting but before PSK auth (default 10s; hardening of the previously bare await).
    pub ws_psk_wait_secs: u64,
    /// SB-2 (J3=C two-tier floor config): global limits = design defaults +
    /// MEDIASERVO_FLOOR_{MAX_PEERS,QUEUE_MAX,HOLD_SECS} env (parsed once);
    /// `floor_room_store` adds the rooms.yaml per-room overlay (attached by main).
    pub floor_global: crate::floor::policy::GlobalFloorConfig,
    pub floor_room_store: Option<std::sync::Arc<crate::room_config::RoomConfigStore>>,
    /// SB-3 roster (I3/H3): live WS membership per room -> per-peer identity.
    /// Mirrors connections, NOT the a2 retention window (ghosts are not kept).
    /// Arc-wrapped: SignalingServer is cloned per connection (all state fields
    /// must share across clones, like `channels`). Crate-private: RosterEntry
    /// is pub(crate) — a pub field would leak a private type (private_interfaces).
    pub(crate) roster:
        std::sync::Arc<dashmap::DashMap<String, dashmap::DashMap<String, RosterEntry>>>,
    /// V60: where a granted peer's audio comes from (`synthetic` for the in-room
    /// tone). Server-side metadata only: the reducer never sees it, and entries
    /// whose peer is no longer granted are simply not emitted.
    pub(crate) grant_sources: std::sync::Arc<dashmap::DashMap<(String, String), String>>,
    /// a1 companion: the wait cap when authenticated but not yet joined (default 30s).
    pub ws_join_wait_secs: u64,
    /// a2 (S0.5): the session-retention ticket table, key = (identity_key, room). Attached at the Joined-ack
    /// (Host+Device+n>=3); disconnect = delayed-cleanup credentials; a resume hit = take out and burn.
    pub resume_table:
        Arc<std::sync::Mutex<std::collections::HashMap<(String, String), HeldResume>>>,
    /// a2 monotonic ticket number (the delayed-cleanup identity credential + the cap eviction order).
    resume_seq: Arc<std::sync::atomic::AtomicU64>,
    /// a2 retention window seconds (env MEDIASERVO_WS_RESUME_HOLD_SECS, default 30).
    pub ws_resume_hold_secs: u64,
    /// Pending messages cache — stores SDP offer + ICE candidates per room for late-joiner replay.
    pub pending_messages: Arc<dashmap::DashMap<String, Vec<String>>>,
    /// JWT authenticator (optional; PSK used as fallback).
    pub jwt_auth: Option<JwtAuth>,
    /// Derived fingerprint of jwt_secret for diagnostic credential telemetry.
    pub jwt_key_fingerprint: Option<String>,
    /// PSK shared state (psk-admin-management): injected at main.rs startup (config first + env fallback);
    /// admin API rotation hot-updates through this lock. None = not configured -- keeps the existing "skip PSK verification" semantics.
    pub psk_state: std::sync::Arc<std::sync::RwLock<Option<String>>>,
    /// Vehicle status report registry (E3: the latest StatusReport per room; read by the phase-H admin API).
    pub status_registry: Arc<StatusRegistry>,
    /// G2 device registry (loaded from devices.yaml at startup, read-only; empty = the PSK path).
    pub device_registry: Arc<DeviceRegistry>,
    /// device-enroll: the manual-mode pending-approval table (in memory, not persisted, D-E5; shares the same Arc with admin pending/approve).
    pub pending_devices: Arc<PendingTable>,
    /// device-enroll S7: the ALLOW_DEV_ENROLL gate (main.rs reads the env at startup and injects it, mirroring the psk_state shared-state pattern).
    pub allow_dev_enroll: Arc<AtomicBool>,
    /// device-enroll: the enroll_auto persistence path (injected from the same source as AdminState.devices_path in main.rs).
    pub devices_path: Arc<str>,
    /// G2 connection-level identity binding (D-H11): peer_id -> device_id (established on successful device auth, cleared on disconnect).
    pub device_bindings: Arc<dashmap::DashMap<String, String>>,
    /// G3 room owner vehicle registry (room_id -> device_id; recorded when a device session joins successfully,
    /// cleared when the room empties) -- the cockpit's RoomJoin/emergency stop do tenant isolation + allowlist auth by the owner vehicle.
    room_owners: Arc<dashmap::DashMap<String, String>>,
    /// G3 producer -> owning vehicle device_id (recorded at produce from the session device binding; consume authorization defense-in-depth).
    #[allow(dead_code)]
    producer_owners: Arc<dashmap::DashMap<String, String>>,
    /// F1/T4: the count of DownstreamGone messages this device has received in this session (used at agent disconnect to distinguish
    /// "T4 already cleared per-stream" (normal) from "the registration chain broke" (05:43-style unsolved cases) -- only the latter WARNs).
    #[allow(dead_code)]
    t4_gone_seen: Arc<dashmap::DashMap<String, u32>>,
    /// P2: floor-control master switch (env `MEDIASERVO_FLOOR_ENABLED`, default off).
    pub floor_enabled: bool,
    /// P2: per-connection floor delivery registry (R13).
    pub floor_registry: Arc<crate::floor::ConnRegistry>,
    /// P2: per-room single-writer floor actors.
    pub floor_rooms:
        Arc<dashmap::DashMap<String, Arc<tokio::sync::Mutex<crate::floor::FloorRoom>>>>,
    /// §3.2 rate guard: per-conn fixed one-minute window `(window_start, count)`
    /// (requests over the room's `rate_limit_per_min` are denied RateLimited).
    pub floor_rate: Arc<dashmap::DashMap<String, (std::time::Instant, u32)>>,
    /// v5 on-demand publishing hub (connection/producer/consumer registry + controllers + stats).
    pub on_demand: Arc<crate::on_demand::OnDemandHub>,
    /// M1 hardened auth runtime shared with the admin plane (None in legacy unit tests).
    pub auth: Option<Arc<crate::session::AuthRuntime>>,
    /// Per-session disconnect broadcasters (jti -> watch sender).
    pub session_disconnects: Arc<dashmap::DashMap<String, watch::Sender<bool>>>,
    /// Per-peer disconnect broadcasters (peer_id -> watch sender) for device revocation.
    pub peer_disconnects: Arc<dashmap::DashMap<String, watch::Sender<bool>>>,
    /// M2 enrollment token registry (shared with admin management).
    pub enrollment: Option<Arc<crate::enrollment::EnrollmentRegistry>>,
    pub enrollment_path: Arc<str>,
    /// Stable server audience used in device auth v2 signatures.
    pub server_audience: String,
}

impl SignalingServer {
    /// SB-2 (J3=C): two-tier resolution for one room — global (design+env)
    /// overlaid with the room's rooms.yaml `floor` override when a store is
    /// attached; global-only otherwise (tests / pre-wiring).
    pub fn floor_limits_for(&self, room_id: &str) -> mediaservo_common::floor::FloorLimits {
        let base = self.floor_global.limits;
        match &self.floor_room_store {
            Some(store) => {
                crate::floor::policy::resolve_limits(base, store.get(room_id).and_then(|r| r.floor))
            }
            None => base,
        }
    }

    /// P2: owned handle to a room's floor actor, created on first use.
    /// Guard-free by construction: the DashMap entry guard is dropped before return,
    /// so no caller can hold it across an `.await` (2026-12-01 runtime-stall fix).
    pub fn floor_room(&self, room_id: &str) -> Arc<tokio::sync::Mutex<crate::floor::FloorRoom>> {
        if let Some(existing) = self.floor_room_opt(room_id) {
            return existing;
        }
        let created = Arc::new(tokio::sync::Mutex::new(crate::floor::FloorRoom::new(
            room_id.to_string(),
            mediaservo_common::floor::FloorMode::Exclusive,
            self.floor_limits_for(room_id),
        )));
        Arc::clone(
            self.floor_rooms
                .entry(room_id.to_string())
                .or_insert_with(|| Arc::clone(&created))
                .value(),
        )
    }

    /// P2: the room's floor actor if it already exists (no creation -- the A13 gate must not
    /// designate a room by observing it). Guard-free: the handle is cloned out.
    pub fn floor_room_opt(
        &self,
        room_id: &str,
    ) -> Option<Arc<tokio::sync::Mutex<crate::floor::FloorRoom>>> {
        self.floor_rooms.get(room_id).map(|e| Arc::clone(e.value()))
    }

    /// Cache one SDP/ICE message for late-joiner replay (the join path replays it).
    /// Sync on purpose: the DashMap entry guard must not be held by an async caller.
    pub fn cache_pending_message(&self, room_id: &str, msg: String) {
        let mut msgs = self.pending_messages.entry(room_id.to_string()).or_default();
        msgs.push(msg);
        // ponytail: cap at 64 messages; real ring-buffer if this overflows
        if msgs.len() > 64 {
            msgs.remove(0);
        }
    }

    /// Snapshot of the cached SDP/ICE messages (cloned out; the join path no longer holds
    /// the guard across the WS send -- 2026-12-01 stall fix).
    pub fn pending_messages_snapshot(&self, room_id: &str) -> Vec<String> {
        self.pending_messages.get(room_id).map(|v| v.value().clone()).unwrap_or_default()
    }

    /// Re-bake limits onto already-seeded floor rooms after main attaches the
    /// rooms.yaml store (env-seeded rooms are created before the store exists;
    /// call once, before listening).
    pub fn refresh_floor_limits(&self) {
        let ids: Vec<String> = self.floor_rooms.iter().map(|e| e.key().clone()).collect();
        for id in ids {
            let Some(mode) = self
                .floor_rooms
                .get(&id)
                .and_then(|a| a.value().try_lock().ok().map(|g| g.state().mode()))
            else {
                continue;
            };
            if let Some(mut e) = self.floor_rooms.get_mut(&id) {
                *e.value_mut() = Arc::new(tokio::sync::Mutex::new(crate::floor::FloorRoom::new(
                    id.clone(),
                    mode,
                    self.floor_limits_for(&id),
                )));
            }
        }
    }

    /// W0 (intercom board): every `kind: talk` room declared in rooms.yaml becomes a
    /// floor room at startup, so the group list has groups without an env override.
    /// `MEDIASERVO_FLOOR_ROOMS` still seeds extra rooms (kept for tests/deploy).
    pub fn sync_floor_rooms_from_store(&self) {
        let Some(store) = &self.floor_room_store else {
            return;
        };
        for room in store.list().into_iter().filter(|r| r.kind == "talk") {
            if self.floor_rooms.contains_key(&room.id) {
                continue;
            }
            self.floor_rooms.insert(
                room.id.clone(),
                Arc::new(tokio::sync::Mutex::new(crate::floor::FloorRoom::new(
                    room.id.clone(),
                    mediaservo_common::floor::FloorMode::Exclusive,
                    self.floor_limits_for(&room.id),
                ))),
            );
        }
    }

    #[cfg(feature = "sfu-mediasoup")]
    pub fn new(
        _sfu: Arc<crate::sfu::SfuManager>,
        ws_max_message_size: usize,
        jwt_auth: Option<JwtAuth>,
    ) -> Self {
        let (shutdown_tx, _) = watch::channel(false);
        Self {
            channels: Arc::new(dashmap::DashMap::new()),
            room_manager: RoomManager::new(),
            sfu_manager: _sfu,
            shutdown_tx,
            active_connections: Arc::new(AtomicUsize::new(0)),
            admin_events: {
                let (tx, _) = tokio::sync::broadcast::channel(256);
                tx
            },
            ws_max_message_size,
            ws_ping_secs: hb_env("MEDIASERVO_WS_PING_SECS", 5),
            ws_pong_miss: (hb_env("MEDIASERVO_WS_PONG_MISS", 2) as u32).max(1),
            ws_psk_wait_secs: hb_env("MEDIASERVO_WS_PSK_WAIT_SECS", 10),
            floor_global: crate::floor::policy::GlobalFloorConfig::from_env(),
            floor_room_store: None,
            roster: std::sync::Arc::new(dashmap::DashMap::new()),
            grant_sources: std::sync::Arc::new(dashmap::DashMap::new()),
            ws_join_wait_secs: hb_env("MEDIASERVO_WS_JOIN_WAIT_SECS", 30),
            resume_table: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            resume_seq: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            ws_resume_hold_secs: hb_env("MEDIASERVO_WS_RESUME_HOLD_SECS", 30),
            pending_messages: Arc::new(dashmap::DashMap::new()),
            jwt_auth,
            jwt_key_fingerprint: None,
            psk_state: std::sync::Arc::new(std::sync::RwLock::new(None)),
            status_registry: Arc::new(StatusRegistry::default()),
            device_registry: Arc::new(DeviceRegistry::empty()),
            pending_devices: Arc::new(PendingTable::default()),
            allow_dev_enroll: Arc::new(AtomicBool::new(false)),
            devices_path: Arc::from(""),
            device_bindings: Arc::new(dashmap::DashMap::new()),
            room_owners: Arc::new(dashmap::DashMap::new()),
            producer_owners: Arc::new(dashmap::DashMap::new()),
            t4_gone_seen: Arc::new(dashmap::DashMap::new()),
            floor_enabled: std::env::var("MEDIASERVO_FLOOR_ENABLED")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
            floor_registry: Arc::new(crate::floor::ConnRegistry::default()),
            floor_rooms: Arc::new(seed_floor_rooms()),
            floor_rate: Arc::new(dashmap::DashMap::new()),
            on_demand: Arc::new(crate::on_demand::OnDemandHub::default()),
            auth: None,
            session_disconnects: Arc::new(dashmap::DashMap::new()),
            peer_disconnects: Arc::new(dashmap::DashMap::new()),
            enrollment: None,
            enrollment_path: Arc::from(""),
            server_audience: "mediaservo".into(),
        }
    }

    #[cfg(not(feature = "sfu-mediasoup"))]
    pub fn new(ws_max_message_size: usize, jwt_auth: Option<JwtAuth>) -> Self {
        let (shutdown_tx, _) = watch::channel(false);
        Self {
            channels: Arc::new(dashmap::DashMap::new()),
            room_manager: RoomManager::new(),
            shutdown_tx,
            active_connections: Arc::new(AtomicUsize::new(0)),
            admin_events: {
                let (tx, _) = tokio::sync::broadcast::channel(256);
                tx
            },
            ws_max_message_size,
            ws_ping_secs: hb_env("MEDIASERVO_WS_PING_SECS", 5),
            ws_pong_miss: (hb_env("MEDIASERVO_WS_PONG_MISS", 2) as u32).max(1),
            ws_psk_wait_secs: hb_env("MEDIASERVO_WS_PSK_WAIT_SECS", 10),
            floor_global: crate::floor::policy::GlobalFloorConfig::from_env(),
            floor_room_store: None,
            roster: std::sync::Arc::new(dashmap::DashMap::new()),
            grant_sources: std::sync::Arc::new(dashmap::DashMap::new()),
            ws_join_wait_secs: hb_env("MEDIASERVO_WS_JOIN_WAIT_SECS", 30),
            resume_table: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            resume_seq: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            ws_resume_hold_secs: hb_env("MEDIASERVO_WS_RESUME_HOLD_SECS", 30),
            pending_messages: Arc::new(dashmap::DashMap::new()),
            jwt_auth,
            jwt_key_fingerprint: None,
            psk_state: std::sync::Arc::new(std::sync::RwLock::new(None)),
            status_registry: Arc::new(StatusRegistry::default()),
            device_registry: Arc::new(DeviceRegistry::empty()),
            pending_devices: Arc::new(PendingTable::default()),
            allow_dev_enroll: Arc::new(AtomicBool::new(false)),
            devices_path: Arc::from(""),
            device_bindings: Arc::new(dashmap::DashMap::new()),
            room_owners: Arc::new(dashmap::DashMap::new()),
            producer_owners: Arc::new(dashmap::DashMap::new()),
            t4_gone_seen: Arc::new(dashmap::DashMap::new()),
            floor_enabled: std::env::var("MEDIASERVO_FLOOR_ENABLED")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
            floor_registry: Arc::new(crate::floor::ConnRegistry::default()),
            floor_rooms: Arc::new(seed_floor_rooms()),
            floor_rate: Arc::new(dashmap::DashMap::new()),
            on_demand: Arc::new(crate::on_demand::OnDemandHub::default()),
            auth: None,
            session_disconnects: Arc::new(dashmap::DashMap::new()),
            peer_disconnects: Arc::new(dashmap::DashMap::new()),
            enrollment: None,
            enrollment_path: Arc::from(""),
            server_audience: "mediaservo".into(),
        }
    }

    /// G2 connection-level identity (D-H11): returns the device_id this peer_id is bound to (a session that passed device auth).
    /// G3 uses it for role authorization; no binding = the PSK/JWT path.
    pub fn device_id_of(&self, peer_id: &str) -> Option<String> {
        self.device_bindings.get(peer_id).map(|v| v.clone())
    }

    /// The current device binding count (ops/tests -- the assertion basis for zero residue on join failure).
    pub fn device_binding_count(&self) -> usize {
        self.device_bindings.len()
    }

    /// G3 room owner vehicle (device_id); none = the vehicle is offline or not a vehicle room.
    pub fn room_owner_of(&self, room_id: &str) -> Option<String> {
        self.room_owners.get(room_id).map(|v| v.clone())
    }

    /// test-only: register an owner for the room (the real path = the device RoomJoin branch, inserted at line 1105).
    #[cfg(test)]
    pub(crate) fn set_room_owner_for_test(&self, room_id: &str, device: &str) {
        self.room_owners.insert(room_id.to_string(), device.to_string());
    }

    /// The count of rooms with a registered G3 owner vehicle (ops/tests).
    pub fn room_owner_count(&self) -> usize {
        self.room_owners.len()
    }

    /// Subscribe to the shutdown signal — cloned receivers are given to each
    /// WebSocket handler so they can detect when draining has been requested.
    pub fn subscribe_shutdown(&self) -> watch::Receiver<bool> {
        self.shutdown_tx.subscribe()
    }

    /// Request graceful shutdown: all active connections should close.
    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(true);
        tracing::info!(
            "Shutdown signal broadcast to {} active connections",
            self.active_connections.load(Ordering::Relaxed)
        );
    }

    /// Terminate all WebSocket connections bound to a session jti (logout/revocation).
    pub fn terminate_session(&self, jti: &str) {
        if let Some(tx) = self.session_disconnects.get(jti) {
            let _ = tx.send(true);
        }
    }

    /// Terminate all WebSocket connections bound to a device (revoke/reset-key).
    pub fn terminate_device(&self, device_id: &str) {
        let peers: Vec<String> = self
            .device_bindings
            .iter()
            .filter(|e| e.value() == device_id)
            .map(|e| e.key().clone())
            .collect();
        for peer in peers {
            if let Some(tx) = self.peer_disconnects.get(&peer) {
                let _ = tx.send(true);
            }
        }
    }

    /// Number of currently active WebSocket connections.
    pub fn active_connections(&self) -> usize {
        self.active_connections.load(Ordering::Relaxed)
    }

    /// Admin events channel (stream up/down events -> second-level frontend list refresh).
    pub fn admin_events(&self) -> broadcast::Sender<String> {
        self.admin_events.clone()
    }

    pub(crate) fn get_or_create_channel(&self, room_id: &str) -> broadcast::Sender<String> {
        self.channels.entry(room_id.to_string()).or_insert_with(RoomChannel::new).tx.clone()
    }
    /// E4 cloud config push: pushes the host.toml full text to the room's Host (the vehicle host-agent session).
    /// Delivered via the room broadcast channel (target = the host peer_id; the receiver filters by target).
    /// `actor` = the authenticated admin account behind the REST call (T1b6 k9; None = unknown origin).
    /// Returns Err on failure -- the caller must log it (C15).
    pub fn push_config(
        &self,
        room_id: &str,
        config: &str,
        version: u64,
        actor: Option<String>,
    ) -> Result<(), String> {
        let host_peer = self
            .room_manager
            .list_rooms()
            .iter()
            .find(|r| r.id == room_id)
            .and_then(|r| r.host.clone())
            .ok_or_else(|| format!("push_config: room {room_id} has no host"))?;
        let msg = SignalingMessage::ConfigPush {
            room_id: room_id.to_string(),
            target: host_peer.clone(),
            config: config.to_string(),
            version,
            actor: actor.clone(),
        };
        let text = serde_json::to_string(&msg)
            .map_err(|e| format!("push_config: serialization failed: {e}"))?;
        let tx = self.get_or_create_channel(room_id);
        tx.send(text).map_err(|_| format!("push_config: room {room_id} has no receiver"))?;
        tracing::info!(
            room_id,
            peer = %host_peer,
            version,
            actor = actor.as_deref().unwrap_or("-"),
            "ConfigPush delivered (the agent correlates it via StatusReport.config_version after applying)"
        );
        Ok(())
    }
}

// ── HealthChecker impl ────────────────────────────────────────────────────

impl HealthChecker for SignalingServer {
    fn name(&self) -> &'static str {
        "signaling"
    }

    fn check_health(&self) -> HealthStatus {
        let connections = self.active_connections.load(Ordering::Relaxed);
        let rooms = self.room_manager.active_rooms();
        tracing::debug!("Health: {connections} connections, {rooms} rooms");
        // ponytail: always healthy while alive; add degraded thresholds if needed
        HealthStatus::Healthy
    }
}

impl ReadinessChecker for SignalingServer {
    /// readiness = alive + SFU worker alive. liveness != readiness: `/health` does not degrade when the worker dies
    /// (preventing external restart storms from killing signaling); `/ready` returns 503 for observation + a manual `mediaservo-server restart`
    /// to recover (an automatic watchdog is a separate work item -- frontend-process-split T7/B3).
    fn check_readiness(&self) -> HealthStatus {
        #[cfg(feature = "sfu-mediasoup")]
        {
            if !self.sfu_manager.worker_alive() {
                return HealthStatus::unhealthy(
                    "mediasoup worker process has exited — SFU unusable until this server restarts",
                );
            }
        }
        self.check_health()
    }
}

pub fn signaling_router(server: SignalingServer) -> Router {
    Router::new().route("/ws", get(ws_handler)).with_state(server)
}

#[derive(Debug, Clone)]
struct WsPreauth {
    identity: AccountIdentity,
    jti: Option<String>,
}

fn query_param(uri: &axum::http::Uri, name: &str) -> Option<String> {
    uri.query().and_then(|q| {
        q.split('&').find_map(|kv| {
            let (k, v) = kv.split_once('=')?;
            (k == name).then(|| v.to_string())
        })
    })
}

fn cookie_from_headers(headers: &HeaderMap, name: &str) -> Option<String> {
    let cookie = headers.get("cookie")?.to_str().ok()?;
    for part in cookie.split(';') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=')
            && k == name
            && !v.is_empty()
        {
            return Some(v.to_string());
        }
    }
    None
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    uri: axum::http::Uri,
    State(server): State<SignalingServer>,
) -> axum::response::Response {
    // Extract JWT from the sec-websocket-protocol header -- supports both "Bearer <jwt>" and a bare <jwt>
    // PIT-49: browser subprotocols forbid spaces (RFC 6455 token), so only a bare JWT can be passed
    let jwt_header_token = headers
        .get("sec-websocket-protocol")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim().strip_prefix("Bearer ").unwrap_or(v.trim()))
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    let client_protocols: Vec<String> = headers
        .get("sec-websocket-protocol")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').map(|p| p.trim().to_string()).collect())
        .unwrap_or_default();
    let max_size = server.ws_max_message_size;
    let observe_only = uri.query().is_some_and(|q| q.split('&').any(|kv| kv == "observe=1"));

    let query_token = query_param(&uri, "token");
    let mut jwt_token = jwt_header_token;
    let mut preauth: Option<WsPreauth> = None;

    if let Some(tok) = query_token {
        let compat = server.auth.as_ref().is_some_and(|a| a.legacy_query_token_compat);
        if !compat {
            tracing::warn!("WS rejected legacy ?token= query auth (compat flag off)");
            return (axum::http::StatusCode::UNAUTHORIZED, "query token auth disabled").into_response();
        }
        tracing::warn!("WS accepted legacy ?token= query auth (migration compat enabled)");
        jwt_token = Some(tok);
    }

    if let Some(runtime) = &server.auth {
        let ticket = query_param(&uri, "ticket");
        if !observe_only && (ticket.is_some() || preauth.is_none() && jwt_token.is_none()) {
            if let Some(ticket) = ticket {
                let jti = runtime.sessions.consume_ws_ticket(&ticket);
                let Some(jti) = jti else {
                    return (axum::http::StatusCode::UNAUTHORIZED, "invalid or expired ws ticket").into_response();
                };
                let Some(rec) = runtime.sessions.get_valid(&jti) else {
                    return (axum::http::StatusCode::UNAUTHORIZED, "session expired").into_response();
                };
                let Some(role) = CockpitRole::parse(&rec.role) else {
                    return (axum::http::StatusCode::UNAUTHORIZED, "invalid session role").into_response();
                };
                preauth = Some(WsPreauth {
                    identity: AccountIdentity {
                        username: rec.sub.clone(),
                        role,
                        vehicles: rec.vehicles.clone().unwrap_or_default(),
                    },
                    jti: Some(jti),
                });
                jwt_token = None;
            } else {
                // same-origin browser cookie session (HttpOnly) -- strict typ=sess + live registry.
                let cookie_name = crate::session::session_cookie_name(runtime.cookie_secure);
                let raw = cookie_from_headers(&headers, cookie_name)
                    .or_else(|| cookie_from_headers(&headers, crate::session::COOKIE_SESSION_HOST))
                    .or_else(|| cookie_from_headers(&headers, crate::session::COOKIE_SESSION_DEV));
                if let Some(raw) = raw {
                    // Origin check when present (same-origin browser WS).
                    if let Some(origin) = headers.get("origin").and_then(|v| v.to_str().ok()) {
                        let host = headers.get("host").and_then(|v| v.to_str().ok()).unwrap_or("");
                        let origin_host = origin
                            .strip_prefix("https://")
                            .or_else(|| origin.strip_prefix("http://"))
                            .unwrap_or("");
                        if origin_host != host
                            && !runtime.allowed_origins.iter().any(|o| o == origin)
                        {
                            return (axum::http::StatusCode::FORBIDDEN, "cross-origin websocket rejected").into_response();
                        }
                    }
                    match runtime.keys.verify(&raw, crate::session::TYP_SESSION) {
                        Ok(claims) => {
                            let jti = claims.jti.clone();
                            if let Some(jti) = jti.as_deref()
                                && let Some(rec) = runtime.sessions.get_valid(jti)
                            {
                                if let Some(role) = CockpitRole::parse(&rec.role) {
                                    preauth = Some(WsPreauth {
                                        identity: AccountIdentity {
                                            username: rec.sub.clone(),
                                            role,
                                            vehicles: rec.vehicles.clone().unwrap_or_default(),
                                        },
                                        jti: Some(jti.to_string()),
                                    });
                                    jwt_token = None;
                                }
                            }
                        }
                        Err(e) => {
                            tracing::warn!("WS cookie session rejected: {e}");
                            return (axum::http::StatusCode::UNAUTHORIZED, "invalid session cookie").into_response();
                        }
                    }
                }
            }
        }
    }

    ws.max_message_size(max_size)
        .protocols(client_protocols)
        .on_upgrade(move |socket| handle_socket(socket, server, jwt_token, observe_only, preauth))
        .into_response()
}

/// Send a signaling message to this peer directly (not broadcast).
/// a1 parameter env fallback (the env side of the C35 dual-channel discipline; invalid values revert to defaults).
fn hb_env(key: &str, default: u64) -> u64 {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// a1 detection budget pure function: silence > interval x (miss+1) means dead (the pin-test matrix; never recompute it in the loop).
#[must_use]
pub fn pong_budget_exceeded(
    silent: std::time::Duration,
    interval: std::time::Duration,
    miss: u32,
) -> bool {
    silent > interval * (miss + 1)
}

/// a2: the global retention-ticket cap (the UDP port pool 40000-40100 has only ~100 ports -- retention is a real resource;
/// the per-device cap of 1 is guaranteed naturally by the table key).
const RESUME_GLOBAL_CAP: usize = 32;

/// a2 retention record: the nonce is **not a credential** (authentication is fully re-run, SEC-1); peer_id = the key of the session being taken over.
pub struct HeldResume {
    pub peer_id: String,
    pub nonce: String,
    pub negotiated: u32,
    pub seq: u64,
}

/// a2: the stable session identity key (in v1 only Device participates in attaching; other keys always miss = full join).
fn identity_key(id: &SessionIdentity) -> String {
    match id {
        SessionIdentity::Device(d) => d.clone(),
        SessionIdentity::Account(a) => a.username.clone(),
        SessionIdentity::Legacy => "legacy".into(),
    }
}

/// a2 cap eviction: when over capacity globally, the oldest seq is cleared first (pure function pinned by unit tests).
fn prune_resume(table: &mut std::collections::HashMap<(String, String), HeldResume>, cap: usize) {
    while table.len() > cap {
        match table.iter().min_by_key(|(_, h)| h.seq).map(|(k, _)| k.clone()) {
            Some(k) => {
                table.remove(&k);
            }
            None => break,
        }
    }
}

/// a2 constant-time nonce comparison (even high-entropy tickets leave no timing oracle at the comparison layer).
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b.iter()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// a2: the one-time re-attach ticket (32B CSPRNG base64 -- the same spec as the device challenge nonce).
fn gen_session_nonce() -> String {
    let mut raw = [0u8; 32];
    use rand_core::RngCore as _;
    rand_core::OsRng.fill_bytes(&mut raw);
    base64::engine::general_purpose::STANDARD.encode(raw)
}

fn send_msg(msg: &SignalingMessage) -> Result<String, String> {
    serde_json::to_string(msg).map_err(|e| format!("serialize error: {e}"))
}

/// device-enroll S5.3: the in-flight verify-challenge state (per-connection; the nonce is one-shot per connection, burned on use).
struct PendingAuth {
    /// base64 32B random nonce (the answer verification compares the wire form directly).
    nonce_b64: String,
    device_id: String,
    room_id: String,
    peer_role: PeerRole,
    /// Some = unknown device (verification uses its reported vk; after passing, the policy gate applies); None = a registered public-key form (the registered vk wins).
    offered_vk: Option<String>,
    deadline: tokio::time::Instant,
    server_audience: String,
    device_name: Option<String>,
    device_note: Option<String>,
    inventory: Option<mediaservo_common::protocol::DeviceInventory>,
    enroll_token: Option<String>,
}

/// design S5.2: "5s timeout without an answer = disconnect WARN".
const DEVICE_AUTH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// The deferred-queue cap for non-answer messages within the challenge window (prevents unauthenticated flooding; over the cap = disconnect WARN).
const MAX_DEFERRED_AUTH_MSGS: usize = 16;

/// Per-connection write half (shared like `ws_sender` in handle_socket).
pub(crate) type WsSender = std::sync::Arc<
    tokio::sync::Mutex<
        futures_util::stream::SplitSink<axum::extract::ws::WebSocket, axum::extract::ws::Message>,
    >,
>;

/// SB-3 roster entry (I3): identity captured at join; username/role only exist
/// for account sessions, device id only for device sessions.
///
/// `sender` (accounts only) delivers roster events DIRECTLY -- roster frames
/// never ride the room broadcast channel: strict Rust clients (the 11-19
/// host-legacy build) hard-fail on unknown variants (serde enum without a
/// catch-all) and deployed binaries cannot be updated on our schedule (§7-20).
#[derive(Debug, Clone)]
pub(crate) struct RosterEntry {
    /// `peer_role == consumer` at join: a read-only viewer (the intercom board
    /// opens one such connection per room to stream floor state). Observers are
    /// present in the room but must not be counted as participants, otherwise
    /// every row reads "1 in room" while nobody is actually there (D295).
    pub observer: bool,
    pub username: Option<String>,
    pub role: Option<crate::roles::CockpitRole>,
    pub device_id: Option<String>,
    pub sender: Option<WsSender>,
}

fn roster_entry_for(
    identity: &SessionIdentity,
    sender: Option<WsSender>,
    peer_role: mediaservo_common::protocol::PeerRole,
    observe_only: bool,
) -> RosterEntry {
    // A connection is an OBSERVER only when it says so (`?observe=1` on the WS
    // URL). It used to be inferred from `peer_role == Consumer`, but every web
    // client -- including the channel page's own listening connection -- joins as
    // a consumer, so that rule hid real participants and "N in room" read 0 for
    // web peers (V59 P0 probe). Explicit intent, not role guesswork.
    let observer =
        observe_only && matches!(peer_role, mediaservo_common::protocol::PeerRole::Consumer);
    match identity {
        SessionIdentity::Account(a) => RosterEntry {
            observer,
            username: Some(a.username.clone()),
            role: Some(a.role),
            device_id: None,
            sender,
        },
        SessionIdentity::Device(id) => RosterEntry {
            observer,
            username: None,
            role: None,
            device_id: Some(id.clone()),
            sender: None,
        },
        SessionIdentity::Legacy => {
            RosterEntry { observer, username: None, role: None, device_id: None, sender: None }
        }
    }
}

/// Build the recipient-scoped wire presence: dispatch scope (admin/dispatcher)
/// sees username+role; everyone sees presence and device ids (M#8/H3 pruning,
/// mirroring floor_snapshot D12/D16).
fn peer_presence_for(
    peer_id: &str,
    entry: &RosterEntry,
    dispatch_scope: bool,
) -> mediaservo_common::protocol::PeerPresence {
    mediaservo_common::protocol::PeerPresence {
        peer_id: peer_id.to_string(),
        username: if dispatch_scope { entry.username.clone() } else { None },
        role: if dispatch_scope { entry.role.map(|r| r.as_str().to_string()) } else { None },
        device_id: entry.device_id.clone(),
    }
}

#[cfg(test)]
mod roster_tests {
    use super::*;

    fn account(role: CockpitRole) -> RosterEntry {
        RosterEntry {
            observer: false,
            username: Some("carol".into()),
            role: Some(role),
            device_id: None,
            sender: None,
        }
    }

    #[test]
    fn dispatch_scope_sees_identity_field_scopes_see_presence_only() {
        let e = account(CockpitRole::Operator);
        let full = peer_presence_for("carol-x", &e, true);
        assert_eq!(full.peer_id, "carol-x");
        assert_eq!(full.username.as_deref(), Some("carol"));
        assert_eq!(full.role.as_deref(), Some("operator"));
        let pruned = peer_presence_for("carol-x", &e, false);
        assert_eq!(pruned.username, None);
        assert_eq!(pruned.role, None);
    }

    #[test]
    fn device_id_is_always_visible() {
        let d = RosterEntry {
            observer: false,
            username: None,
            role: None,
            device_id: Some("ms-car1".into()),
            sender: None,
        };
        assert_eq!(peer_presence_for("ms-car1-a", &d, false).device_id.as_deref(), Some("ms-car1"));
        assert_eq!(peer_presence_for("ms-car1-a", &d, true).device_id.as_deref(), Some("ms-car1"));
    }
}

/// B-sec fail-closed decision (web-portal-ui §3h invariant ①): does a VERIFIED
/// JWT map to a capability principal? Returns `(code, reason)` when the token
/// must be rejected: missing role claim = 4013 (the old fail-open legacy
/// admission — the whole G3 matrix was bypassed over WS), unknown role = 4011
/// (garbage value). REST mirrors the same policy via 401 (admin auth_middleware),
/// keeping principal mapping fail-closed on all channels.
fn jwt_rejection(role: Option<&str>) -> Option<(u16, String)> {
    match role {
        None => Some((
            4013,
            "token has no role claim: legacy sessions are not admitted (fail-closed)".to_string(),
        )),
        Some(r) if CockpitRole::parse(r).is_none() => {
            Some((4011, format!("token role {r:?} not recognized")))
        }
        Some(_) => None,
    }
}

#[cfg(test)]
mod jwt_rejection_tests {
    use super::jwt_rejection;

    #[test]
    fn missing_role_rejected_4013() {
        assert_eq!(jwt_rejection(None).map(|(c, _)| c), Some(4013));
    }

    #[test]
    fn unknown_role_rejected_4011() {
        assert_eq!(jwt_rejection(Some("bogus")).map(|(c, _)| c), Some(4011));
    }

    #[test]
    fn all_known_roles_admitted() {
        for role in ["admin", "dispatcher", "operator", "viewer"] {
            assert!(jwt_rejection(Some(role)).is_none(), "role {role} must map");
        }
    }
}

struct SessionPeerGuard {
    runtime: Arc<crate::session::AuthRuntime>,
    jti: String,
    peer_id: String,
}

impl Drop for SessionPeerGuard {
    fn drop(&mut self) {
        self.runtime.sessions.detach_peer(&self.jti, &self.peer_id);
    }
}

async fn wait_session_disconnect(rx: Option<watch::Receiver<bool>>) {
    match rx {
        Some(mut r) => {
            if *r.borrow() {
                return;
            }
            let _ = r.changed().await;
        }
        None => std::future::pending::<()>().await,
    }
}

async fn handle_socket(
    socket: WebSocket,
    server: SignalingServer,
    jwt_token: Option<String>,
    observe_only: bool,
    preauth: Option<WsPreauth>,
) {
    // Track active connection count
    server.active_connections.fetch_add(1, Ordering::Relaxed);

    // Decrement on every exit path
    struct Guard(Arc<AtomicUsize>);
    impl Drop for Guard {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let _guard = Guard(Arc::clone(&server.active_connections));

    // Subscribe to shutdown signal
    let shutdown_rx = server.subscribe_shutdown();

    let (ws_sender, mut receiver) = socket.split();
    let ws_sender = Arc::new(tokio::sync::Mutex::new(ws_sender));

    let mut peer_id = uuid::Uuid::new_v4().to_string();
    tracing::info!("New connection: peer={}", peer_id);
    let (peer_disc_tx, mut peer_disc_rx) = watch::channel(false);
    server.peer_disconnects.insert(peer_id.clone(), peer_disc_tx.clone());
    struct PeerDisconnectGuard {
        server: SignalingServer,
        peer_id: String,
    }
    impl Drop for PeerDisconnectGuard {
        fn drop(&mut self) {
            self.server.peer_disconnects.remove(&self.peer_id);
        }
    }
    let _peer_disconnect_guard = PeerDisconnectGuard { server: server.clone(), peer_id: peer_id.clone() };

    // PSK auth -- shared state (psk-admin-management: main.rs injects the config/env merge; admin rotation hot-updates)
    let psk = server.psk_state.read().unwrap_or_else(|e| e.into_inner()).clone();
    let psk_auth = psk.as_ref().map(|k| SimplePskAuth::new(k.as_bytes()));
    let mut authenticated = psk_auth.is_none();
    tracing::info!("Auth: psk_set={}, authenticated={}", psk.is_some(), authenticated);

    // G3 session identity: the parsed result of the JWT role claim (overwritten to Device after a successful RoomJoin device auth).
    let mut account_identity: Option<AccountIdentity> = None;

    let mut session_jti: Option<String> = None;
    if let Some(pa) = preauth {
        account_identity = Some(pa.identity);
        session_jti = pa.jti;
        peer_id = format!(
            "{}-{}",
            account_identity.as_ref().map(|a| a.username.as_str()).unwrap_or("user"),
            &uuid::Uuid::new_v4().to_string()[..8]
        );
        authenticated = true;
        tracing::info!("WS pre-authenticated session: user={}", peer_id);
    }

    // ── JWT auth (verified whenever a token is presented; PSK is fallback) ──
    if account_identity.is_none()
        && (!authenticated || jwt_token.is_some())
        && let Some(token) = jwt_token.as_deref()
    {
        if let Some(runtime) = &server.auth {
            match runtime.keys.verify_strict(token, &[crate::session::TYP_SESSION, crate::session::TYP_SDK]) {
                Ok(claims) => {
                    let Some(role_str) = claims.role.as_deref() else {
                        let reason = "token has no role claim".to_string();
                        audit::log_event(AuditEvent::AuthFailure { peer_id: peer_id.clone(), reason });
                        let _ = ws_sender.lock().await.send(Message::Text(send_msg(&SignalingMessage::Error { code: 4013, message: "JWT invalid or expired".into() }).unwrap())).await;
                        return;
                    };
                    let Some(role) = CockpitRole::parse(role_str) else {
                        let reason = format!("token role {role_str:?} not recognized");
                        audit::log_event(AuditEvent::AuthFailure { peer_id: peer_id.clone(), reason });
                        let _ = ws_sender.lock().await.send(Message::Text(send_msg(&SignalingMessage::Error { code: 4011, message: "unknown role".into() }).unwrap())).await;
                        return;
                    };
                    let Some(jti) = claims.jti.clone() else {
                        let _ = ws_sender.lock().await.send(Message::Text(send_msg(&SignalingMessage::Error { code: 4013, message: "JWT invalid or expired".into() }).unwrap())).await;
                        return;
                    };
                    if runtime.sessions.get_valid(&jti).is_none() {
                        let _ = ws_sender.lock().await.send(Message::Text(send_msg(&SignalingMessage::Error { code: 4013, message: "session expired or revoked".into() }).unwrap())).await;
                        return;
                    }
                    account_identity = Some(AccountIdentity {
                        username: claims.sub.clone(),
                        role,
                        vehicles: claims.vehicles.clone().unwrap_or_default(),
                    });
                    session_jti = Some(jti);
                    peer_id = format!("{}-{}", claims.sub, &uuid::Uuid::new_v4().to_string()[..8]);
                    authenticated = true;
                    audit::log_event(AuditEvent::AuthSuccess { peer_id: peer_id.clone(), device_id: None });
                }
                Err(e) => {
                    tracing::warn!("WS JWT rejected: {e}");
                    audit::log_event(AuditEvent::AuthFailure { peer_id: peer_id.clone(), reason: format!("jwt rejected: {e}") });
                    let _ = ws_sender.lock().await.send(Message::Text(send_msg(&SignalingMessage::Error { code: 4013, message: "JWT invalid or expired".into() }).unwrap())).await;
                    return;
                }
            }
        } else if let Some(jwt_auth) = &server.jwt_auth {
            let token = token.to_string();
            match jwt_auth.verify(&token) {
            Ok(claims) => {
                crate::cred::emit_jwt_with_fp(
                    &token,
                    "jwt_secret",
                    server.jwt_key_fingerprint.as_deref(),
                    "success",
                    None,
                );
                // G3 role resolution (D-H11): a verified JWT must map to a capability
                // principal. Missing role = legacy (B-sec fail-closed, §3h invariant ①);
                // unknown role = garbage — both reject (see jwt_rejection() below).
                if let Some((code, reason)) = jwt_rejection(claims.role.as_deref()) {
                    tracing::warn!("JWT auth rejected: {reason} -> {code}");
                    audit::log_event(AuditEvent::AuthFailure {
                        peer_id: peer_id.clone(),
                        reason: reason.clone(),
                    });
                    let error = SignalingMessage::Error { code, message: reason };
                    let _ =
                        ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
                    return;
                }
                // Account session: peer_id uses the username + a short random suffix
                // (concurrent cockpits of the same account do not collide).
                let role =
                    CockpitRole::parse(claims.role.as_deref().expect("rejection checked above"))
                        .expect("valid role");
                account_identity = Some(AccountIdentity {
                    username: claims.sub.clone(),
                    role,
                    vehicles: claims.vehicles.clone().unwrap_or_default(),
                });
                peer_id = format!("{}-{}", claims.sub, &uuid::Uuid::new_v4().to_string()[..8]);
                authenticated = true;
                tracing::info!(
                    "JWT account authenticated: user={} role={}",
                    claims.sub,
                    claims.role.as_deref().unwrap_or_default()
                );
                audit::log_event(AuditEvent::AuthSuccess {
                    peer_id: peer_id.clone(),
                    device_id: None,
                });
            }
            Err(e) => {
                crate::cred::emit_jwt_with_fp(
                    &token,
                    "jwt_secret",
                    server.jwt_key_fingerprint.as_deref(),
                    "failure",
                    Some("invalid_or_expired"),
                );
                tracing::warn!(
                    "JWT verification failed: {e} -> 4013 (no longer falls back to PSK)"
                );
                audit::log_event(AuditEvent::AuthFailure {
                    peer_id: peer_id.clone(),
                    reason: "jwt presented but verification failed".into(),
                });
                let error = SignalingMessage::Error {
                    code: 4013,
                    message: "JWT invalid or expired".into(),
                };
                let _ = ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
                return;
            }
        }
        }
    }

    // ── PSK auth (fallback) ───────────────────────────────────────────
    if !authenticated {
        tracing::info!("Auth: waiting for PSK...");
        // a1 companion: pre-auth bare-wait hardening (timeout = disconnect, preventing bare resource squatting -- the live site was previously an unbounded await).
        let psk_frame = match tokio::time::timeout(
            std::time::Duration::from_secs(server.ws_psk_wait_secs),
            receiver.next(),
        )
        .await
        {
            Ok(m) => m,
            Err(_) => {
                tracing::warn!(
                    "a1: pre-auth PSK wait timed out ({}s) -> disconnect",
                    server.ws_psk_wait_secs
                );
                return;
            }
        };
        match psk_frame {
            Some(Ok(Message::Text(text))) => {
                if let Some(ref a) = psk_auth
                    && (a.sign(peer_id.as_bytes()) == a.sign(text.as_bytes())
                        || text == psk.as_deref().unwrap_or(""))
                {
                    authenticated = true;
                    crate::cred::emit_psk(&text, psk.as_deref(), "success", None);
                    tracing::info!("Peer {} authenticated via PSK", peer_id);
                    audit::log_event(AuditEvent::AuthSuccess {
                        peer_id: peer_id.clone(),
                        device_id: None,
                    });
                }
                if !authenticated {
                    crate::cred::emit_psk(&text, psk.as_deref(), "failure", Some("psk_mismatch"));
                    let error = SignalingMessage::Error {
                        code: 4003,
                        message: "PSK authentication failed".into(),
                    };
                    let _ =
                        ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
                    audit::log_event(AuditEvent::AuthFailure {
                        peer_id: peer_id.clone(),
                        reason: "PSK authentication failed".into(),
                    });
                    return;
                }
            }
            _ => {
                let error = SignalingMessage::Error {
                    code: 4003,
                    message: "Authentication required".into(),
                };
                let _ = ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
                audit::log_event(AuditEvent::AuthFailure {
                    peer_id: peer_id.clone(),
                    reason: "Authentication required".into(),
                });
                return;
            }
        }
    }

    // Always send auth ack (or skip if no auth required)
    let ack = SignalingMessage::Error { code: 0, message: "authenticated".into() };
    let _ = ws_sender.lock().await.send(Message::Text(send_msg(&ack).unwrap())).await;
    tracing::info!("Auth ack sent, entering RoomJoin phase");

    // Bind the account session to this WS peer so logout/role-change can terminate it immediately.
    let mut session_disc_rx: Option<watch::Receiver<bool>> = None;
    let _session_peer_guard = if let (Some(runtime), Some(jti)) = (&server.auth, session_jti.clone()) {
        runtime.sessions.attach_peer(&jti, &peer_id);
        let tx = server
            .session_disconnects
            .entry(jti.clone())
            .or_insert_with(|| {
                let (tx, _) = watch::channel(false);
                tx
            })
            .clone();
        session_disc_rx = Some(tx.subscribe());
        Some(SessionPeerGuard { runtime: Arc::clone(runtime), jti, peer_id: peer_id.clone() })
    } else {
        None
    };

    // Phase 2: RoomJoin
    // device-enroll S5.2/S5.3: a Join carrying device_pubkey walks the "challenge -> answer -> verify" state machine;
    // the secret form and the credential-less path are byte-identical (regression isolation, D-E3 coexistence for one cycle).
    let mut pending_auth: Option<PendingAuth> = None;
    // S0: the client dialect claim (assigned only at RoomJoin parsing; None = v1).
    let mut client_protocol_claim: Option<u32> = None;
    // a2: the re-attach ticket claim (assigned at the same place; one-shot -- not recycled after being taken out and failing).
    let mut resume_claim: Option<String> = None;
    let mut deferred: Vec<SignalingMessage> = Vec::new();
    let (room_id, role, device_id, session_identity) = loop {
        // Check for shutdown during RoomJoin
        if *shutdown_rx.borrow() {
            tracing::info!("Shutdown requested during RoomJoin for peer {}", peer_id);
            return;
        }
        if session_disc_rx.as_ref().is_some_and(|r| *r.borrow()) {
            tracing::info!("Session revoked during RoomJoin for peer {}", peer_id);
            return;
        }

        tracing::debug!("RoomJoin: waiting for message...");
        // challenge in flight -> wait for the answer with a deadline (timeout = a uniform 4010 + disconnect, the nonce dies with the connection).
        let msg = match pending_auth.as_ref() {
            Some(pa) => {
                let dur = pa.deadline.saturating_duration_since(tokio::time::Instant::now());
                match tokio::time::timeout(dur, receiver.next()).await {
                    Ok(Some(Ok(m))) => m,
                    // byte-aligned with the old `_ => continue`: Err frames continue; only stream end returns.
                    Ok(Some(Err(_))) => continue,
                    Ok(None) => return,
                    Err(_elapsed) => {
                        tracing::warn!(
                            "Peer {} device auth timeout (device={}, room={}) — closing",
                            peer_id,
                            pa.device_id,
                            pa.room_id
                        );
                        audit::log_event(AuditEvent::AuthFailure {
                            peer_id: peer_id.clone(),
                            reason: format!(
                                "device auth challenge timeout (device={})",
                                pa.device_id
                            ),
                        });
                        let error = SignalingMessage::Error {
                            code: 4010,
                            message: devices::DeviceAuthError::BadSecret.message().into(),
                        };
                        let _ = ws_sender
                            .lock()
                            .await
                            .send(Message::Text(send_msg(&error).unwrap()))
                            .await;
                        return;
                    }
                }
            }
            None => match tokio::time::timeout(
                std::time::Duration::from_secs(server.ws_join_wait_secs),
                receiver.next(),
            )
            .await
            {
                Ok(Some(Ok(m))) => m,
                Ok(Some(Err(_))) => continue,
                Ok(None) => return,
                // a1 companion: authenticated-but-not-joined timeout -> disconnect (prevents slot-squatting DoS).
                Err(_) => {
                    tracing::warn!(
                        "a1: authenticated-but-not-joined timed out ({}s) -> disconnect",
                        server.ws_join_wait_secs
                    );
                    return;
                }
            },
        };
        match msg {
            Message::Text(text) => {
                let text_str = text.to_string();

                // -- challenge in flight (S5.3): only DeviceAuthResponse accepted; the rest deferred, unparseable dropped --
                if let Some(pa) = pending_auth.take() {
                    let resp_sig = match serde_json::from_str::<SignalingMessage>(&text_str) {
                        Ok(SignalingMessage::DeviceAuthResponse { sig, .. }) => Some(sig),
                        Ok(other) => {
                            // non-answer message: restore the challenge state + the deferred queue (cap then disconnect, prevents unauthenticated flooding).
                            pending_auth = Some(pa);
                            if deferred.len() >= MAX_DEFERRED_AUTH_MSGS {
                                tracing::warn!(
                                    "Peer {} challenge-window deferred queue overflow (>{} msgs) — closing (anti-flood)",
                                    peer_id,
                                    MAX_DEFERRED_AUTH_MSGS
                                );
                                return;
                            }
                            deferred.push(other);
                            continue;
                        }
                        Err(_) => {
                            // unparseable garbage: dropped with the same semantics as the old path's `_ => continue`, not queued.
                            pending_auth = Some(pa);
                            continue;
                        }
                    };
                    let Some(sig) = resp_sig else { continue };
                    // the nonce is one-shot per connection: take() burns it; any later message never re-enters verification.
                    // -- S5.3 verification: the registered vk wins (a key change fails verification by itself); unknown uses the reported vk --
                    let registered = server.device_registry.entry_of(&pa.device_id);
                    let check_vk = match &registered {
                        Some(devices::Entry::PublicKey { vk, .. }) => Some(vk.clone()),
                        _ => pa.offered_vk.clone(),
                    };
                    let verified = match &check_vk {
                        Some(vk) => {
                            let v2_ok = devices::verify_signature_v2(
                                vk,
                                &pa.nonce_b64,
                                &pa.device_id,
                                &pa.room_id,
                                &pa.server_audience,
                                &sig,
                            )
                            .is_ok();
                            // Transitional M2 compatibility: old hosts sign v1; M3 removes v1.
                            let v1_ok = !v2_ok
                                && devices::verify_signature(
                                    vk,
                                    &pa.nonce_b64,
                                    &pa.device_id,
                                    &pa.room_id,
                                    &sig,
                                )
                                .is_ok();
                            v2_ok || v1_ok
                        }
                        None => false,
                    };
                    if !verified {
                        // S5.2 verification failure: not entered into pending (prevents garbage-slot DoS) + disconnect WARN.
                        // a uniform 4010 wire message (no "why" is sent -- the anti-enumeration discipline, same as review #1).
                        tracing::warn!(
                            "Peer {} device pubkey verify FAILED (device={}, room={}, registered={}) -- registered = a key change needs a web delete + re-enroll (S8); unknown = refuse to admit",
                            peer_id,
                            pa.device_id,
                            pa.room_id,
                            registered.is_some()
                        );
                        audit::log_event(AuditEvent::AuthFailure {
                            peer_id: peer_id.clone(),
                            reason: format!(
                                "device pubkey verify failed (device={})",
                                pa.device_id
                            ),
                        });
                        let error = SignalingMessage::Error {
                            code: 4010,
                            message: devices::DeviceAuthError::BadSecret.message().into(),
                        };
                        let _ = ws_sender
                            .lock()
                            .await
                            .send(Message::Text(send_msg(&error).unwrap()))
                            .await;
                        return;
                    }
                    audit::log_event(AuditEvent::AuthSuccess {
                        peer_id: peer_id.clone(),
                        device_id: Some(pa.device_id.clone()),
                    });
                    tracing::info!(
                        "Peer {} device pubkey-authenticated as {}",
                        peer_id,
                        pa.device_id
                    );
                    if let Some(token) = pa.enroll_token.as_deref() {
                        let enroll_vk = pa.offered_vk.clone().or_else(|| check_vk.clone()).unwrap_or_default();
                        let Some(enr) = server.enrollment.clone() else {
                            let error = SignalingMessage::Error { code: 4010, message: devices::DeviceAuthError::BadSecret.message().into() };
                            let _ = ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
                            return;
                        };
                        let commit = enr.consume_with(token, &pa.device_id, || {
                            server.device_registry.enroll_auto(&pa.device_id, &enroll_vk, None)
                        });
                        match commit {
                            Ok(()) => {
                                if !server.enrollment_path.is_empty()
                                    && let Err(e) = enr.save(server.enrollment_path.as_ref())
                                {
                                    tracing::error!("enrollment token save failed: {e}");
                                }
                                if !server.devices_path.is_empty()
                                    && let Err(e) = server.device_registry.save(server.devices_path.as_ref())
                                {
                                    tracing::error!("device registry save failed: {e}");
                                }
                                let inv = pa.inventory.as_ref().map(|inv| devices::Inventory {
                                    serial: inv.serial.clone(),
                                    model: inv.model.clone(),
                                    os: inv.os.clone(),
                                    macs: inv.macs.clone(),
                                });
                                let _ = server.device_registry.apply_reported(
                                    &pa.device_id,
                                    pa.device_name.as_deref(),
                                    pa.device_note.as_deref(),
                                    inv.as_ref(),
                                    None,
                                );
                                let _ = server.device_registry.save(server.devices_path.as_ref());
                                audit::log_event(AuditEvent::EnrollmentTokenUsed {
                                    prefix: token.split('.').next().unwrap_or("").to_string(),
                                    device_id: pa.device_id.clone(),
                                });
                                server.pending_devices.remove(&pa.device_id);
                                break (
                                    pa.room_id.clone(),
                                    pa.peer_role.clone(),
                                    Some(pa.device_id.clone()),
                                    SessionIdentity::Device(pa.device_id.clone()),
                                );
                            }
                            Err(Ok(e)) => {
                                tracing::warn!("enrollment token rejected for {}: {e:?}", pa.device_id);
                                audit::log_event(AuditEvent::AuthFailure {
                                    peer_id: peer_id.clone(),
                                    reason: format!("enrollment token rejected: {:?}", e),
                                });
                                let error = SignalingMessage::Error { code: 4010, message: devices::DeviceAuthError::BadSecret.message().into() };
                                let _ = ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
                                return;
                            }
                            Err(Err(e)) => {
                                tracing::warn!("enrollment commit rejected for {}: {e:?}", pa.device_id);
                                let error = SignalingMessage::Error { code: 4010, message: devices::DeviceAuthError::BadSecret.message().into() };
                                let _ = ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
                                return;
                            }
                        }
                    }
                    if matches!(registered, Some(devices::Entry::PublicKey { .. })) && pa.enroll_token.is_none() {
                        let inv = pa.inventory.as_ref().map(|inv| devices::Inventory {
                            serial: inv.serial.clone(),
                            model: inv.model.clone(),
                            os: inv.os.clone(),
                            macs: inv.macs.clone(),
                        });
                        let _ = server.device_registry.apply_reported(
                            &pa.device_id,
                            pa.device_name.as_deref(),
                            pa.device_note.as_deref(),
                            inv.as_ref(),
                            None,
                        );
                        if !server.devices_path.is_empty() {
                            let _ = server.device_registry.save(server.devices_path.as_ref());
                        }
                    }
                    // unknown device (offered_vk present) -> the policy gate (S5.2); registered -> straight into the join funnel (D-E8).
                    if let Some(vk) = pa.offered_vk.as_deref() {
                        if server.allow_dev_enroll.load(Ordering::Relaxed) {
                            match server.device_registry.enroll_auto(&pa.device_id, vk, None) {
                                Ok(()) => {
                                    if let Err(e) =
                                        server.device_registry.save(server.devices_path.as_ref())
                                    {
                                        // recorded in memory (usable by this connection); the disk write-back failure = the device re-reports and
                                        // self-heals after a restart -- no backlash disconnect (aligned with reset-secret's no-rollback-logging semantics, C15).
                                        tracing::error!(
                                            "device {} auto-enroll write failed, memory/disk diverge: {e}",
                                            pa.device_id
                                        );
                                    }
                                    // mode-switch residue: clear any stale pending.
                                    server.pending_devices.remove(&pa.device_id);
                                    tracing::info!(
                                        "Peer {} auto-enrolled device {} (ALLOW_DEV_ENROLL=1)",
                                        peer_id,
                                        pa.device_id
                                    );
                                }
                                Err(devices::DeviceRegError::Duplicate) => {
                                    // race: already admitted while the challenge was in flight (admin approve / another connection won).
                                    // same key -> let it through; different key -> key-change rejection (verification used the reported vk,
                                    // while the registered one corresponds to a different private key).
                                    let same_vk = matches!(
                                        server.device_registry.entry_of(&pa.device_id),
                                        Some(devices::Entry::PublicKey { vk: reg, .. })
                                            if reg == vk
                                    );
                                    if !same_vk {
                                        tracing::warn!(
                                            "Peer {} device {} enroll race: registered vk differs from reported — rejected",
                                            peer_id,
                                            pa.device_id
                                        );
                                        let error = SignalingMessage::Error {
                                            code: 4010,
                                            message: devices::DeviceAuthError::BadSecret
                                                .message()
                                                .into(),
                                        };
                                        let _ = ws_sender
                                            .lock()
                                            .await
                                            .send(Message::Text(send_msg(&error).unwrap()))
                                            .await;
                                        return;
                                    }
                                }
                                Err(e) => {
                                    tracing::warn!(
                                        "Peer {} auto-enroll rejected device={}: {:?}",
                                        peer_id,
                                        pa.device_id,
                                        e
                                    );
                                    let error = SignalingMessage::Error {
                                        code: 4010,
                                        message: devices::DeviceAuthError::BadSecret
                                            .message()
                                            .into(),
                                    };
                                    let _ = ws_sender
                                        .lock()
                                        .await
                                        .send(Message::Text(send_msg(&error).unwrap()))
                                        .await;
                                    return;
                                }
                            }
                        } else {
                            // manual mode: verification passed -> pending{vk, verified=true} + DeviceAuthPending -> disconnect.
                            // the device keeps its existing retry backoff and waits for approval (batch-3 host wiring: this frame = the backoff signal).
                            let inv = pa.inventory.as_ref().map(|inv| devices::Inventory {
                                serial: inv.serial.clone(),
                                model: inv.model.clone(),
                                os: inv.os.clone(),
                                macs: inv.macs.clone(),
                            });
                            server.pending_devices.insert_full(
                                &pa.device_id,
                                vk,
                                true,
                                pa.device_name.as_deref(),
                                pa.device_note.as_deref(),
                                inv.as_ref(),
                                None,
                            );
                            tracing::info!(
                                "Peer {} device {} verify passed, awaiting admin approval (pending, not enrolled)",
                                peer_id,
                                pa.device_id
                            );
                            let pending = SignalingMessage::DeviceAuthPending {
                                device_id: pa.device_id.clone(),
                            };
                            let _ = ws_sender
                                .lock()
                                .await
                                .send(Message::Text(send_msg(&pending).unwrap()))
                                .await;
                            return;
                        }
                    }
                    // let it into the join funnel (side effects reuse the original path's function body; deferred flushed before the relay loop).
                    break (
                        pa.room_id.clone(),
                        pa.peer_role.clone(),
                        Some(pa.device_id.clone()),
                        SessionIdentity::Device(pa.device_id.clone()),
                    );
                }
                if let Ok(SignalingMessage::RoomJoin {
                    room_id,
                    peer_role,
                    device_id,
                    device_secret,
                    device_pubkey,
                    protocol,
                    resume,
                    device_name,
                    device_note,
                    inventory,
                    enroll_token,
                    ..
                }) = serde_json::from_str(&text_str)
                {
                    // S0: record the claim; a too-old dialect -> 4101 (terminal family) disconnect -- below min is an
                    // explicit reject, not a silent downgrade (silence = an old endpoint with new expectations connects and its behavior drifts).
                    client_protocol_claim = protocol;
                    resume_claim = resume;
                    if protocol.unwrap_or(1)
                        < mediaservo_common::protocol::SIGNALING_PROTOCOL_MIN_SUPPORTED
                    {
                        let detail = format!(
                            "protocol_version_unsupported: claim {protocol:?} below min {}",
                            mediaservo_common::protocol::SIGNALING_PROTOCOL_MIN_SUPPORTED
                        );
                        tracing::warn!("RoomJoin denied: {detail} (peer={peer_id})");
                        let error = SignalingMessage::Error { code: 4101, message: detail };
                        let _ = ws_sender
                            .lock()
                            .await
                            .send(Message::Text(send_msg(&error).unwrap()))
                            .await;
                        return;
                    }
                    // -- device-enroll S5.2: pubkey form -> always send the challenge first (verify possession per connection, D-E8) --
                    if device_pubkey.is_some() {
                        if device_secret.is_some() {
                            // both forms present = protocol ambiguity -> a parameter-class rejection (4000).
                            tracing::warn!(
                                "Peer {} RoomJoin carries both device_secret and device_pubkey (device={:?}) — rejected",
                                peer_id,
                                device_id
                            );
                            let error = SignalingMessage::Error {
                                code: 4000,
                                message: "device credentials: exactly one of device_secret / device_pubkey".into(),
                            };
                            let _ = ws_sender
                                .lock()
                                .await
                                .send(Message::Text(send_msg(&error).unwrap()))
                                .await;
                            return;
                        }
                        let Some(did) = device_id.clone() else {
                            tracing::warn!(
                                "Peer {} RoomJoin device_pubkey without device_id — rejected",
                                peer_id
                            );
                            let error = SignalingMessage::Error {
                                code: 4000,
                                message: "device_id is required with device_pubkey".into(),
                            };
                            let _ = ws_sender
                                .lock()
                                .await
                                .send(Message::Text(send_msg(&error).unwrap()))
                                .await;
                            return;
                        };
                        match server.device_registry.entry_of(&did) {
                            // a legacy secret-form device connecting in pubkey form = migration not closed out (design S8):
                            // reject without a challenge (saves an RTT); the wire stays uniform 4010, actionable handling goes to the log only.
                            Some(devices::Entry::Secret(_)) => {
                                tracing::warn!(
                                    "Peer {peer_id} device {did} registered as secret-form, pubkey join rejected — migration: delete device in web, re-enroll with pubkey form (ALLOW_DEV_ENROLL auto-pass / manual one-time approve, design §8)"
                                );
                                audit::log_event(AuditEvent::AuthFailure {
                                    peer_id: peer_id.clone(),
                                    reason: format!(
                                        "pubkey join on secret-form device {did} (migrate via web re-enroll)"
                                    ),
                                });
                                let error = SignalingMessage::Error {
                                    code: 4010,
                                    message: devices::DeviceAuthError::BadSecret.message().into(),
                                };
                                let _ = ws_sender
                                    .lock()
                                    .await
                                    .send(Message::Text(send_msg(&error).unwrap()))
                                    .await;
                                return;
                            }
                            entry => {
                                let mut nonce = [0u8; 32];
                                {
                                    use rand_core::RngCore as _;
                                    rand_core::OsRng.fill_bytes(&mut nonce);
                                }
                                let nonce_b64 =
                                    base64::engine::general_purpose::STANDARD.encode(nonce);
                                let challenge = SignalingMessage::DeviceAuthChallenge {
                                    nonce: nonce_b64.clone(),
                                    auth_version: 2,
                                    server_audience: server.server_audience.clone(),
                                    expires_at_ms: Some((now_ms() as u64).saturating_add(DEVICE_AUTH_TIMEOUT.as_millis() as u64)),
                                    challenge_id: Some(crate::session::random_b64(9)),
                                };
                                if ws_sender
                                    .lock()
                                    .await
                                    .send(Message::Text(send_msg(&challenge).unwrap()))
                                    .await
                                    .is_err()
                                {
                                    return;
                                }
                                pending_auth = Some(PendingAuth {
                                    nonce_b64,
                                    device_id: did,
                                    room_id,
                                    peer_role,
                                    // registered public-key form -> the registered vk wins (a mismatched offered fails by itself); unknown -> verify the reported vk.
                                    offered_vk: if matches!(
                                        entry,
                                        Some(devices::Entry::PublicKey { .. })
                                    ) {
                                        None
                                    } else {
                                        device_pubkey
                                    },
                                    deadline: tokio::time::Instant::now() + DEVICE_AUTH_TIMEOUT,
                                    server_audience: server.server_audience.clone(),
                                    device_name,
                                    device_note,
                                    inventory,
                                    enroll_token,
                                });
                                continue;
                            }
                        }
                    }
                    // -- G2 device auth (D-H11; a single 4010 error-code family guards against device enumeration) --
                    // both missing = the PSK path (keep the original flow); half present/failed = Error 4010 then disconnect.
                    match devices::authenticate(
                        &server.device_registry,
                        device_id.as_deref(),
                        device_secret.as_deref(),
                    ) {
                        None => {
                            // G3: no device credential -> the PSK path; identity = account (JWT) or legacy.
                            let identity = account_identity
                                .map(SessionIdentity::Account)
                                .unwrap_or(SessionIdentity::Legacy);
                            break (room_id, peer_role, None, identity);
                        }
                        Some(Err(auth_err)) => {
                            // review #1: the wire message is unified (anti-enumeration), but logs/audit keep the internal distinction
                            // (Unknown vs BadSecret -- ops can tell them apart, clients cannot probe it).
                            tracing::warn!(
                                "Peer {} device auth failed: {:?} (wire: {})",
                                peer_id,
                                auth_err,
                                auth_err.message()
                            );
                            audit::log_event(AuditEvent::AuthFailure {
                                peer_id: peer_id.clone(),
                                reason: format!(
                                    "device auth failed (device={:?}): {:?}",
                                    device_id, auth_err
                                ),
                            });
                            let error = SignalingMessage::Error {
                                code: 4010,
                                message: auth_err.message().into(),
                            };
                            let _ = ws_sender
                                .lock()
                                .await
                                .send(Message::Text(send_msg(&error).unwrap()))
                                .await;
                            return;
                        }
                        Some(Ok(())) => {
                            // auth passed: record the audit; connection-level identity binds after join succeeds.
                            let device = device_id.unwrap_or_default();
                            audit::log_event(AuditEvent::AuthSuccess {
                                peer_id: peer_id.clone(),
                                device_id: Some(device.clone()),
                            });
                            tracing::info!("Peer {} device-authenticated as {}", peer_id, device);
                            break (
                                room_id,
                                peer_role,
                                Some(device.clone()),
                                SessionIdentity::Device(device),
                            );
                        }
                    }
                }
            }
            Message::Close(_) => return,
            _ => continue,
        }
    };

    // S0: negotiation = min(the client's claim (default v1), server max) -- the I5 capability gate reads only this.
    let negotiated = mediaservo_common::protocol::negotiate_protocol(client_protocol_claim);

    // a2: resume = the re-attach index -- **never a substitute for authentication** (the PSK/JWT/device challenge chain is fully re-run for this
    // connection in the join funnel; D283 revocation takes effect immediately, SEC-1). Protocol gate + constant-time ticket comparison + take-and-burn.
    let mut resumed_from: Option<HeldResume> = None;
    if let Some(n) = resume_claim.clone() {
        if negotiated >= mediaservo_common::protocol::PROTOCOL_MIN_RESUME {
            let key = (identity_key(&session_identity), room_id.clone());
            let hit = server.resume_table.lock().ok().and_then(|mut t| {
                let ok = t.get(&key).is_some_and(|h| {
                    h.negotiated == negotiated && ct_eq(n.as_bytes(), h.nonce.as_bytes())
                });
                ok.then(|| t.remove(&key)).flatten()
            });
            match hit {
                Some(h) => {
                    tracing::info!(
                        "a2: resume hit -> peer={} takes over, the delayed cleanup is voided (the ticket was rotated)",
                        h.peer_id
                    );
                    peer_id = h.peer_id.clone();
                    resumed_from = Some(h);
                }
                None => tracing::warn!(
                    "a2: resume ticket invalid/expired/dialect mismatch -> fall back to full join (room={room_id})"
                ),
            }
        } else {
            tracing::warn!(
                "a2: resume requested but negotiated={negotiated}<3 -> ignored (falls back to full join)"
            );
        }
    }
    // a2: the same (identity, room) has an unconsumed retention ticket yet a full join arrives = takeover -- clear the old peer immediately,
    // otherwise the old member is not removed -> join_room falsely reports RoomFull (the self-healing path of one-shot ticket loss).
    if resumed_from.is_none() {
        let key = (identity_key(&session_identity), room_id.clone());
        let stale =
            server.resume_table.lock().ok().and_then(|mut t| t.remove(&key)).map(|h| h.peer_id);
        if let Some(old_peer) = stale {
            tracing::info!(
                "a2: full join takeover -> clearing the old pending peer={old_peer} immediately"
            );
            let tx_now = server.get_or_create_channel(&room_id);
            disconnect_session(server.clone(), old_peer, room_id.clone(), tx_now).await;
        }
    }

    // -- G3 RoomJoin gate (the D-H11 matrix + tenant isolation) --
    // 1. account sessions cannot join with the Host role (Host = the vehicle slot; prevents an account hijacking the room and blocking the vehicle).
    if role == PeerRole::Host
        && let Some(reason) = session_identity.host_join_denied()
    {
        let detail = format!("{reason} (peer={peer_id})");
        tracing::warn!("RoomJoin denied: {detail}");
        audit::log_event(AuditEvent::AuthorizationDenied {
            action: "room_join".into(),
            peer_id: peer_id.clone(),
            detail: detail.clone(),
        });
        let error = SignalingMessage::Error { code: 4031, message: detail };
        let _ = ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
        return;
    }
    // 2. Remote role = the P2P control-negotiation slot (I1 review): those without the control capability are barred --
    // viewer/dispatcher may pull streams (SFU) but must not take the control slot (also prevents DoS: occupying the single Remote slot
    // so a legitimate operator cannot negotiate control).
    if role == PeerRole::Remote && !session_identity.can_control() {
        let detail = format!(
            "role lacks control capability for remote/P2P negotiation (peer={peer_id}, room={room_id})"
        );
        tracing::warn!("RoomJoin denied: {detail}");
        audit::log_event(AuditEvent::AuthorizationDenied {
            action: "room_join".into(),
            peer_id: peer_id.clone(),
            detail: detail.clone(),
        });
        let error = SignalingMessage::Error { code: 4031, message: detail };
        let _ = ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
        return;
    }
    // 3. matrix + allowlist checks by the room's owner vehicle (vehicle A cannot see vehicle B; accounts only for allowlisted vehicles).
    if let Some(owner) = server.room_owner_of(&room_id)
        && let Some(reason) = session_identity.join_vehicle_room(Some(&owner))
    {
        let detail = format!("{reason} (peer={peer_id}, room={room_id})");
        tracing::warn!("RoomJoin denied: {detail}");
        audit::log_event(AuditEvent::AuthorizationDenied {
            action: "room_join".into(),
            peer_id: peer_id.clone(),
            detail: detail.clone(),
        });
        let error = SignalingMessage::Error { code: 4031, message: detail };
        let _ = ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
        return;
    }

    // Join the room (a2: a resume takeover = membership still within the retention window, not yet deleted, so skip join;
    // bindings/owners are naturally maintained by the old session's retained state)
    if resumed_from.is_some() {
        audit::log_event(AuditEvent::PeerJoin {
            peer_id: peer_id.clone(),
            room_id: room_id.clone(),
            role: format!("{:?}", role),
        });
    } else {
        match server.room_manager.join_room(&room_id, &peer_id, &role) {
            Ok(()) => {
                // G2: a session that passed device auth binds its connection-level identity here (peer_id -> device_id, D-H11).
                // review #2: the binding must happen after join succeeds -- failure paths (4001/4002) leave zero residue;
                // cleanup unbinds on disconnect (see the end of the relay loop).
                if let Some(device) = &device_id {
                    server.device_bindings.insert(peer_id.clone(), device.clone());
                    // G3: a successful vehicle join registers the room's owner vehicle (the deciding basis for tenant isolation/authorization).
                    // Note: what is stored is the device id (= vehicle id). For audio rooms room_id = audio-<vehicle>,
                    // the device id IS the vehicle -- join_vehicle_room compares its allowlist by it, naturally correct.
                    server.room_owners.insert(room_id.clone(), device.clone());
                }
                audit::log_event(AuditEvent::PeerJoin {
                    peer_id: peer_id.clone(),
                    room_id: room_id.clone(),
                    role: format!("{:?}", role),
                });
            }
            Err(CoreError::RoomFull) => {
                let error = SignalingMessage::Error { code: 4002, message: "Room is full".into() };
                let _ = ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
                return;
            }
            Err(e) => {
                tracing::error!("Room join error: {}", e);
                let error = SignalingMessage::Error {
                    code: 4001,
                    message: format!("Failed to join room: {}", e),
                };
                let _ = ws_sender.lock().await.send(Message::Text(send_msg(&error).unwrap())).await;
                return;
            }
        }
    }
    // Send RoomJoined ack
    // a2: vehicle device sessions (Host + Device identity + n>=3) issue a one-shot re-attach ticket and attach the retention record.
    // resume-takeover sessions also go through here = **ticket rotation refresh** (the old ticket was burned at adjudication; no dual-live window).
    let mut session_nonce: Option<String> = None;
    if role == PeerRole::Host
        && matches!(&session_identity, SessionIdentity::Device(_))
        && negotiated >= mediaservo_common::protocol::PROTOCOL_MIN_RESUME
    {
        let n = gen_session_nonce();
        let seq = server.resume_seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if let Ok(mut t) = server.resume_table.lock() {
            t.insert(
                (identity_key(&session_identity), room_id.clone()),
                HeldResume { peer_id: peer_id.clone(), nonce: n.clone(), negotiated, seq },
            );
            prune_resume(&mut t, RESUME_GLOBAL_CAP);
        }
        session_nonce = Some(n);
    }
    let ack = SignalingMessage::RoomJoined {
        room_id: room_id.clone(),
        peer_id: peer_id.clone(),
        protocol: Some(negotiated),
        server_version: Some(env!("CARGO_PKG_VERSION").into()),
        session_nonce,
    };
    let _ = ws_sender.lock().await.send(Message::Text(send_msg(&ack).unwrap())).await;

    // ── Replay cached SDP offer + ICE candidates for late joiners ────────
    // (2026-12-01 stall fix: snapshot the cache first -- the guard must not span the WS send)
    let cached = server.pending_messages_snapshot(&room_id);
    if !cached.is_empty() {
        let sender = Arc::clone(&ws_sender);
        for msg in &cached {
            let _ = sender.lock().await.send(Message::Text(msg.clone())).await;
        }
        tracing::info!("Replayed {} cached messages for room {}", cached.len(), room_id);
    }

    let tx = server.get_or_create_channel(&room_id);

    // SB-3 roster (I3/H3): join-time snapshot (unicast to the joiner, pruned by
    // the JOINER's role — mirrors floor_snapshot D12/D16), then upsert self, then
    // a presence-only broadcast (RoomLeave symmetry; identity never rides the
    // broadcast wire — talk-app §7-17 follow-up for pruned incremental events).
    // The joiner's own rx subscribes AFTER the broadcast — no self-echo.
    {
        let dispatch_scope = matches!(
            &session_identity,
            SessionIdentity::Account(a) if matches!(a.role, CockpitRole::Admin | CockpitRole::Dispatcher)
        );
        let entry = roster_entry_for(
            &session_identity,
            Some(std::sync::Arc::clone(&ws_sender)),
            role.clone(),
            observe_only,
        );
        // Snapshot goes ONLY to account sessions: strict deployed device
        // clients (host-legacy 11-19 build) hard-fail on unknown variants.
        if matches!(&session_identity, SessionIdentity::Account(_)) {
            let peers: Vec<mediaservo_common::protocol::PeerPresence> = server
                .roster
                .get(&room_id)
                .map(|room| {
                    room.iter()
                        .filter(|e| e.key() != &peer_id)
                        .map(|e| peer_presence_for(e.key(), e.value(), dispatch_scope))
                        .collect()
                })
                .unwrap_or_default();
            let snapshot = SignalingMessage::RoomPeers { room_id: room_id.clone(), peers };
            let _ = ws_sender.lock().await.send(Message::Text(send_msg(&snapshot).unwrap())).await;
        }
        server.roster.entry(room_id.clone()).or_default().insert(peer_id.clone(), entry.clone());
        // PeerJoined: direct delivery to ACCOUNT connections only -- never the
        // room broadcast channel (strict old device clients would crash; §7-20).
        let joined = SignalingMessage::PeerJoined {
            room_id: room_id.clone(),
            peer_id: peer_id.clone(),
            device_id: entry.device_id.clone(),
        };
        let wire = serde_json::to_string(&joined).unwrap();
        let targets: Vec<WsSender> = server
            .roster
            .get(&room_id)
            .map(|room| {
                room.iter()
                    .filter(|e| e.key() != &peer_id && e.value().username.is_some())
                    .filter_map(|e| e.value().sender.clone())
                    .collect()
            })
            .unwrap_or_default();
        for sender in targets {
            let wire = wire.clone();
            tokio::spawn(async move {
                let _ = sender.lock().await.send(Message::Text(wire)).await;
            });
        }
    }

    let mut rx = tx.subscribe();

    // §3.5: the sender's role caps floor-request priority (entry-level ExceedsCeiling)
    // and scopes its floor_state snapshots (D12/D16: field scopes never see the queue).
    let floor_role = match &session_identity {
        SessionIdentity::Account(a) => Some(a.role),
        _ => None,
    };
    let floor_priority_bounds = match &session_identity {
        SessionIdentity::Account(a) => a.role.floor_priority_bounds(),
        _ => (0, u8::MAX), // unreachable in the floor branch; a defensive fallback
    };

    // P2: floor registration (dialect 4 + account sessions + a designated talk room; env master switch).
    let floor_conn_id = if server.floor_enabled
        && negotiated >= mediaservo_common::protocol::PROTOCOL_MIN_FLOOR
        && matches!(&session_identity, SessionIdentity::Account(_))
        && floor_room_designated(&server, &room_id)
    {
        let conn_id = format!("floor-{}-{}", peer_id, &uuid::Uuid::new_v4().to_string()[..8]);
        let (floor_tx, mut floor_rx) = tokio::sync::mpsc::channel::<String>(64);
        server.floor_registry.register(crate::floor::ConnEntry {
            conn_id: conn_id.clone(),
            room_id: room_id.clone(),
            peer_id: peer_id.clone(),
            negotiated,
            is_account: true,
            tx: floor_tx,
        });
        let pump = Arc::clone(&ws_sender);
        tokio::spawn(async move {
            while let Some(m) = floor_rx.recv().await {
                if pump.lock().await.send(Message::Text(m)).await.is_err() {
                    break;
                }
            }
        });
        let snapshot = floor_snapshot_msg(&server, &room_id, floor_role).await;
        let _ = ws_sender.lock().await.send(Message::Text(send_msg(&snapshot).unwrap())).await;
        Some(conn_id)
    } else {
        None
    };

    // Phase 3: Message relay
    let relay_peer_id = peer_id.clone();
    let relay_room = room_id.clone();
    let relay_floor_bounds = floor_priority_bounds;
    let relay_floor_role = floor_role;

    // Clone ws_sender for direct responses (SFU + G3 authorization-denial replies) and relay
    let direct_sender = Arc::clone(&ws_sender);
    server.on_demand.register_connection(
        relay_peer_id.clone(),
        Arc::clone(&direct_sender),
        relay_peer_id.clone(),
        relay_room.clone(),
        negotiated,
    );
    let hb_sender = Arc::clone(&ws_sender); // a1: used by the ping task (ws_sender is about to be moved by the pump)
    let relay_sender = ws_sender;

    tracing::info!("Relay spawned: peer={} room={}", relay_peer_id, relay_room);
    let relay_spawn_peer = relay_peer_id.clone();
    let relay_spawn_room = relay_room.clone();
    let floor_cleanup_server = server.clone();
    let floor_cleanup_conn = floor_conn_id.clone();
    let relay_handle = tokio::spawn(async move {
        let reason = loop {
            match rx.recv().await {
                Ok(msg) => {
                    tracing::debug!(
                        "Relay: forwarding to peer {} ({} bytes)",
                        relay_spawn_peer,
                        msg.len()
                    );
                    if relay_sender.lock().await.send(Message::Text(msg)).await.is_err() {
                        break "send-failed";
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!("Relay {}: lagged {} messages", relay_spawn_peer, n);
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                    break "channel-closed";
                }
            }
        };
        tracing::info!(
            "Relay ended: peer={} room={} reason={}",
            relay_spawn_peer,
            relay_spawn_room,
            reason
        );
        if let Some(id) = floor_cleanup_conn {
            // the Leave injection for floor-eligible conns lives in
            // disconnect_session (the teardown funnel every break reason
            // reaches); the relay only unregisters its registry entry.
            floor_cleanup_server.floor_registry.unregister(&id);
        }
    });

    // Forward: this peer's receiver → broadcast
    tracing::info!("Entering forward loop for peer {}", relay_peer_id);

    // Send existing producers to new consumer (late-joiner sync)
    #[cfg(feature = "sfu-mediasoup")]
    {
        tracing::info!("SFU: list_producers for room {}", relay_room);
        if let Some(created) = server.sfu_manager.list_producers(&relay_room) {
            tracing::info!("SFU: found {} producers in room {}", created.len(), relay_room);
            for (producer_id, kind, peer_id, label) in &created {
                // producer-label T1.3: the replay window carries the real label (the sfu producer_labels table)
                let msg = SignalingMessage::NewProducer {
                    room_id: relay_room.clone(),
                    producer_id: producer_id.clone(),
                    peer_id: peer_id.clone(),
                    kind: kind.clone(),
                    label: label.clone(),
                };
                let _ =
                    direct_sender.lock().await.send(Message::Text(send_msg(&msg).unwrap())).await;
            }
        }
    }

    // H1: Send existing data producers to new peer (late-joiner sync, mirror above)
    #[cfg(feature = "sfu-mediasoup")]
    {
        if let Some(created) = server.sfu_manager.list_data_producers(&relay_room) {
            tracing::info!("SFU: found {} data producers in room {}", created.len(), relay_room);
            for (data_producer_id, label, peer_id) in &created {
                let msg = SignalingMessage::NewDataProducer {
                    room_id: relay_room.clone(),
                    data_producer_id: data_producer_id.clone(),
                    peer_id: peer_id.clone(),
                    label: label.clone(),
                    protocol: String::new(),
                };
                let _ =
                    direct_sender.lock().await.send(Message::Text(send_msg(&msg).unwrap())).await;
            }
        }
    }

    // a1 (S0.5): after the session is established the server heartbeats proactively (started after the ack -- zero control-frame noise in the handshake window).
    // pong/ping, either inbound liveness frame, refreshes the silence stamp; over budget -> the hb signal
    // -> the relay loop takes the same break as Close -> the existing cleanup pipeline (never build a second teardown path).
    let last_alive = Arc::new(std::sync::Mutex::new(std::time::Instant::now()));
    let (hb_tx, mut hb_rx) = tokio::sync::mpsc::channel::<()>(1);
    if server.ws_ping_secs > 0 {
        let (ptx, stamp, dead) = (Arc::clone(&hb_sender), Arc::clone(&last_alive), hb_tx.clone());
        let (interval, miss) =
            (std::time::Duration::from_secs(server.ws_ping_secs), server.ws_pong_miss.max(1));
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(interval);
            tick.tick().await; // swallow the t=0 ready tick (the first ping waits one interval after the ack)
            loop {
                tick.tick().await;
                let silent = match stamp.lock() {
                    Ok(g) => g.elapsed(),
                    Err(_) => return,
                };
                if pong_budget_exceeded(silent, interval, miss) {
                    tracing::info!(
                        "a1: inbound liveness silent {silent:?} over budget -> synthesizing a disconnect"
                    );
                    let _ = dead.try_send(());
                    return;
                }
                if ptx.lock().await.send(Message::Ping("mediaservo-hb".into())).await.is_err() {
                    return; // the write side is broken: the main loop's read end finishes the cleanup first
                }
            }
        });
    }

    // device-enroll S5.3: messages deferred during the challenge window are flushed in order (after auth they enter the same pipeline as live messages).
    let mut deferred_iter = deferred.into_iter();
    loop {
        let msg = match deferred_iter.next() {
            Some(d) => Message::Text(send_msg(&d).unwrap_or_default()),
            None => tokio::select! {
                // a1: heartbeat death = the same pipeline as a peer Close (break -> the existing disconnect cleanup).
                _ = hb_rx.recv() => break,
                _ = wait_session_disconnect(session_disc_rx.clone()) => {
                    tracing::info!("Session revoked, disconnecting peer {}", relay_peer_id);
                    break;
                }
                _ = peer_disc_rx.changed() => {
                    tracing::info!("Device revoked, disconnecting peer {}", relay_peer_id);
                    break;
                }
                r = receiver.next() => match r {
                    Some(Ok(m)) => m,
                    _ => break,
                },
            },
        };
        // Check shutdown signal before processing each message
        if *shutdown_rx.borrow() {
            tracing::info!("Shutdown requested, disconnecting peer {}", relay_peer_id);
            // Notify room peers
            let leave_msg = SignalingMessage::RoomLeave {
                room_id: relay_room.clone(),
                peer_id: relay_peer_id.clone(),
            };
            let _ = tx.send(serde_json::to_string(&leave_msg).unwrap());
            break;
        }

        match msg {
            Message::Text(text) => {
                let text_str = text.to_string();

                // O18 media-plane: key-frame request on the caller's OWN consumer
                // (any room; not a floor command — no kind gate, no dispatcher
                // role; ownership is checked inside the SFU manager).
                #[cfg(feature = "sfu-mediasoup")]
                if let Ok(sig) = serde_json::from_str::<SignalingMessage>(&text_str)
                    && let SignalingMessage::RequestKeyFrame { consumer_id } = sig
                {
                    match server
                        .sfu_manager
                        .request_consumer_key_frame(&relay_room, &relay_peer_id, &consumer_id)
                        .await
                    {
                        Ok(()) => tracing::info!(
                            "Consumer {consumer_id}: key frame requested by {relay_peer_id} in {relay_room}"
                        ),
                        Err(e) => {
                            // 4040 media-plane rejection (not in the terminal auth family; classifySfuError = retry)
                            let err = SignalingMessage::Error { code: 4040, message: e };
                            let _ = direct_sender
                                .lock()
                                .await
                                .send(Message::Text(send_msg(&err).unwrap()))
                                .await;
                        }
                    }
                    continue;
                }

                // P2 floor commands: server-owned; never relayed to the room broadcast.
                if let Ok(sig) = serde_json::from_str::<SignalingMessage>(&text_str) {
                    // §3.2/RM6 + §3.5 kind gate: floor commands exist only in designated talk
                    // rooms; a non-talk room gets 4032 + one audit line and zero floor_* (O22).
                    if matches!(
                        sig,
                        SignalingMessage::FloorRequest { .. }
                            | SignalingMessage::FloorRelease
                            | SignalingMessage::FloorResync
                            | SignalingMessage::FloorModeSet { .. }
                            | SignalingMessage::FloorMuteSet { .. }
                            | SignalingMessage::FloorSetPriority { .. }
                    ) && !floor_room_designated(&server, &relay_room)
                    {
                        let detail = format!(
                            "floor command in non-talk room {relay_room} (peer={relay_peer_id})"
                        );
                        audit::log_event(AuditEvent::AuthorizationDenied {
                            action: "floor_command".into(),
                            peer_id: relay_peer_id.clone(),
                            detail,
                        });
                        let err = SignalingMessage::Error {
                            code: 4032,
                            message: "floor commands require a designated talk room".into(),
                        };
                        let _ = direct_sender
                            .lock()
                            .await
                            .send(Message::Text(send_msg(&err).unwrap()))
                            .await;
                        continue;
                    }
                    match sig {
                        SignalingMessage::FloorRequest { priority, preempt, source } => {
                            // V60: remember where this peer's audio comes from. It is
                            // server metadata (the reducer never sees it); entries for
                            // peers that are not granted are simply not emitted.
                            if let Some(src) = source.as_deref() {
                                server.grant_sources.insert(
                                    (relay_room.clone(), relay_peer_id.clone()),
                                    src.to_string(),
                                );
                            }
                            if let Some(conn_id) = floor_conn_id.as_deref() {
                                // §3.2 rate guard + room-level ceiling (the Arc is cloned out
                                // before the await — no DashMap entry guard across locks)
                                let room = server.floor_room_opt(&relay_room);
                                let (rate_cap, room_ceiling) = match room {
                                    Some(room) => {
                                        let g = room.lock().await;
                                        (g.limits().rate_limit_per_min, g.limits().priority_ceiling)
                                    }
                                    None => (u32::MAX, u8::MAX),
                                };
                                let window = server.floor_rate.get(conn_id).map(|w| *w);
                                match floor_rate_check(window, rate_cap, std::time::Instant::now())
                                {
                                    None => {
                                        audit::log_event(AuditEvent::AuthorizationDenied {
                                            action: "floor_request".into(),
                                            peer_id: relay_peer_id.clone(),
                                            detail: format!("rate limit {rate_cap}/min exceeded"),
                                        });
                                        let generation =
                                            floor_current_generation(&server, &relay_room).await;
                                        let denied = SignalingMessage::FloorDenied {
                                            room_id: relay_room.clone(),
                                            reason:
                                                mediaservo_common::floor::DenyReason::RateLimited,
                                            generation,
                                        };
                                        let _ = direct_sender
                                            .lock()
                                            .await
                                            .send(Message::Text(send_msg(&denied).unwrap()))
                                            .await;
                                    }
                                    Some(w) => {
                                        server.floor_rate.insert(conn_id.to_string(), w);
                                        // effective ceiling = the lower of role and room caps (§3.2)
                                        let bounds = (
                                            relay_floor_bounds.0,
                                            relay_floor_bounds.1.min(room_ceiling),
                                        );
                                        match floor_request_priority(priority, bounds) {
                                            Ok(prio) => {
                                                apply_floor_event(
                                                    &server,
                                                    &relay_room,
                                                    conn_id,
                                                    FloorEvent::Request {
                                                        peer: relay_peer_id.clone(),
                                                        priority: prio,
                                                        preempt: preempt.unwrap_or(false),
                                                    },
                                                )
                                                .await;
                                            }
                                            Err(requested) => {
                                                // §3.5: above the sender's ceiling -> private ExceedsCeiling.
                                                let generation =
                                                    floor_current_generation(&server, &relay_room)
                                                        .await;
                                                audit::log_event(AuditEvent::AuthorizationDenied {
                                                    action: "floor_request".into(),
                                                    peer_id: relay_peer_id.clone(),
                                                    detail: format!(
                                                        "request priority {requested} exceeds ceiling {}",
                                                        bounds.1
                                                    ),
                                                });
                                                let denied = SignalingMessage::FloorDenied {
                                                    room_id: relay_room.clone(),
                                                    reason: mediaservo_common::floor::DenyReason::ExceedsCeiling,
                                                    generation,
                                                };
                                                let _ = direct_sender
                                                    .lock()
                                                    .await
                                                    .send(Message::Text(send_msg(&denied).unwrap()))
                                                    .await;
                                            }
                                        }
                                    }
                                }
                            } else {
                                let err = SignalingMessage::Error {
                                    code: 4032,
                                    message: "floor requires dialect 4 and an account session"
                                        .into(),
                                };
                                let _ = direct_sender
                                    .lock()
                                    .await
                                    .send(Message::Text(send_msg(&err).unwrap()))
                                    .await;
                            }
                            continue;
                        }
                        SignalingMessage::FloorRelease => {
                            if let Some(conn_id) = floor_conn_id.as_deref() {
                                apply_floor_event(
                                    &server,
                                    &relay_room,
                                    conn_id,
                                    FloorEvent::Release { peer: relay_peer_id.clone() },
                                )
                                .await;
                            } else {
                                let err = SignalingMessage::Error {
                                    code: 4032,
                                    message: "floor requires dialect 4 and an account session"
                                        .into(),
                                };
                                let _ = direct_sender
                                    .lock()
                                    .await
                                    .send(Message::Text(send_msg(&err).unwrap()))
                                    .await;
                            }
                            continue;
                        }
                        SignalingMessage::FloorResync => {
                            if let Some(conn_id) = floor_conn_id.as_deref() {
                                let msg =
                                    floor_snapshot_msg(&server, &relay_room, relay_floor_role)
                                        .await;
                                let _ = server.floor_registry.deliver(conn_id, &msg);
                            } else {
                                let err = SignalingMessage::Error {
                                    code: 4032,
                                    message: "floor requires dialect 4 and an account session"
                                        .into(),
                                };
                                let _ = direct_sender
                                    .lock()
                                    .await
                                    .send(Message::Text(send_msg(&err).unwrap()))
                                    .await;
                            }
                            continue;
                        }
                        SignalingMessage::FloorQueueClear => {
                            // V59 P5: dispatch-only, like the prototype's Clear action.
                            let dispatch = matches!(
                                relay_floor_role,
                                Some(CockpitRole::Admin | CockpitRole::Dispatcher)
                            );
                            match (floor_conn_id.as_deref(), dispatch) {
                                (Some(conn_id), true) => {
                                    apply_floor_event(
                                        &server,
                                        &relay_room,
                                        conn_id,
                                        FloorEvent::QueueClear { actor: relay_peer_id.clone() },
                                    )
                                    .await;
                                }
                                (Some(_), false) => {
                                    let err = SignalingMessage::Error {
                                        code: 4033,
                                        message: "queue clear needs a dispatch account".into(),
                                    };
                                    let _ = direct_sender
                                        .lock()
                                        .await
                                        .send(Message::Text(send_msg(&err).unwrap()))
                                        .await;
                                }
                                (None, _) => {
                                    let err = SignalingMessage::Error {
                                        code: 4032,
                                        message: "floor requires dialect 4 and an account session"
                                            .into(),
                                    };
                                    let _ = direct_sender
                                        .lock()
                                        .await
                                        .send(Message::Text(send_msg(&err).unwrap()))
                                        .await;
                                }
                            }
                            continue;
                        }
                        SignalingMessage::FloorPriorityPolicy { on } => {
                            // Same dispatch gate as the queue clear: this is a
                            // console policy, not something a field peer sets.
                            let dispatch = matches!(
                                relay_floor_role,
                                Some(CockpitRole::Admin | CockpitRole::Dispatcher)
                            );
                            match (floor_conn_id.as_deref(), dispatch) {
                                (Some(conn_id), true) => {
                                    apply_floor_event(
                                        &server,
                                        &relay_room,
                                        conn_id,
                                        FloorEvent::PriorityPolicySet {
                                            on,
                                            actor: relay_peer_id.clone(),
                                        },
                                    )
                                    .await;
                                }
                                (Some(_), false) => {
                                    let err = SignalingMessage::Error {
                                        code: 4033,
                                        message: "priority policy needs a dispatch account".into(),
                                    };
                                    let _ = direct_sender
                                        .lock()
                                        .await
                                        .send(Message::Text(send_msg(&err).unwrap()))
                                        .await;
                                }
                                (None, _) => {
                                    let err = SignalingMessage::Error {
                                        code: 4032,
                                        message: "floor requires dialect 4 and an account session"
                                            .into(),
                                    };
                                    let _ = direct_sender
                                        .lock()
                                        .await
                                        .send(Message::Text(send_msg(&err).unwrap()))
                                        .await;
                                }
                            }
                            continue;
                        }
                        SignalingMessage::FloorModeSet { mode } => {
                            if let Some(conn_id) = floor_conn_id.as_deref() {
                                if !floor_command_allowed(&relay_floor_role) {
                                    let err = SignalingMessage::Error {
                                        code: 4032,
                                        message: "floor mode_set requires the dispatcher role"
                                            .into(),
                                    };
                                    let _ = direct_sender
                                        .lock()
                                        .await
                                        .send(Message::Text(send_msg(&err).unwrap()))
                                        .await;
                                    continue;
                                }
                                apply_floor_event(
                                    &server,
                                    &relay_room,
                                    conn_id,
                                    FloorEvent::ModeChange { mode, actor: relay_peer_id.clone() },
                                )
                                .await;
                                // dispatcher sees the fresh truth immediately (D12 scope)
                                let snap =
                                    floor_snapshot_msg(&server, &relay_room, relay_floor_role)
                                        .await;
                                let _ = server.floor_registry.deliver(conn_id, &snap);
                            } else {
                                let err = SignalingMessage::Error {
                                    code: 4032,
                                    message: "floor requires dialect 4 and an account session"
                                        .into(),
                                };
                                let _ = direct_sender
                                    .lock()
                                    .await
                                    .send(Message::Text(send_msg(&err).unwrap()))
                                    .await;
                            }
                            continue;
                        }
                        SignalingMessage::FloorMuteSet { target_peer_id, muted } => {
                            if let Some(conn_id) = floor_conn_id.as_deref() {
                                if !floor_command_allowed(&relay_floor_role) {
                                    let err = SignalingMessage::Error {
                                        code: 4032,
                                        message: "floor mute_set requires the dispatcher role"
                                            .into(),
                                    };
                                    let _ = direct_sender
                                        .lock()
                                        .await
                                        .send(Message::Text(send_msg(&err).unwrap()))
                                        .await;
                                    continue;
                                }
                                apply_floor_event(
                                    &server,
                                    &relay_room,
                                    conn_id,
                                    FloorEvent::MuteSet {
                                        actor: relay_peer_id.clone(),
                                        peer: target_peer_id,
                                        on: muted,
                                    },
                                )
                                .await;
                                let snap =
                                    floor_snapshot_msg(&server, &relay_room, relay_floor_role)
                                        .await;
                                let _ = server.floor_registry.deliver(conn_id, &snap);
                            } else {
                                let err = SignalingMessage::Error {
                                    code: 4032,
                                    message: "floor requires dialect 4 and an account session"
                                        .into(),
                                };
                                let _ = direct_sender
                                    .lock()
                                    .await
                                    .send(Message::Text(send_msg(&err).unwrap()))
                                    .await;
                            }
                            continue;
                        }
                        SignalingMessage::FloorSetPriority { target_peer_id, priority } => {
                            if let Some(conn_id) = floor_conn_id.as_deref() {
                                if !floor_command_allowed(&relay_floor_role) {
                                    let err = SignalingMessage::Error {
                                        code: 4032,
                                        message: "floor set_priority requires the dispatcher role"
                                            .into(),
                                    };
                                    let _ = direct_sender
                                        .lock()
                                        .await
                                        .send(Message::Text(send_msg(&err).unwrap()))
                                        .await;
                                    continue;
                                }
                                apply_floor_event(
                                    &server,
                                    &relay_room,
                                    conn_id,
                                    FloorEvent::QueuePrioritySet {
                                        actor: relay_peer_id.clone(),
                                        peer: target_peer_id.clone(),
                                        priority,
                                    },
                                )
                                .await;
                                // O18 follow-ups (role-scoped, D12): the target gets a
                                // private new-position update; the dispatcher gets the
                                // dispatch-scoped snapshot (queue included).
                                let generation =
                                    floor_current_generation(&server, &relay_room).await;
                                let arc = server.floor_room_opt(&relay_room);
                                if let Some(arc) = arc {
                                    let g = arc.lock().await;
                                    if let Some(pos) = g
                                        .state()
                                        .queue()
                                        .iter()
                                        .position(|p| p.peer == target_peer_id)
                                    {
                                        drop(g);
                                        let queued = SignalingMessage::FloorQueued {
                                            room_id: relay_room.clone(),
                                            position: pos as u32,
                                            generation,
                                        };
                                        let _ = server
                                            .floor_registry
                                            .deliver_peer(&target_peer_id, &queued);
                                    }
                                }
                                let snap =
                                    floor_snapshot_msg(&server, &relay_room, relay_floor_role)
                                        .await;
                                let _ = server.floor_registry.deliver(conn_id, &snap);
                            } else {
                                let err = SignalingMessage::Error {
                                    code: 4032,
                                    message: "floor requires dialect 4 and an account session"
                                        .into(),
                                };
                                let _ = direct_sender
                                    .lock()
                                    .await
                                    .send(Message::Text(send_msg(&err).unwrap()))
                                    .await;
                            }
                            continue;
                        }
                        _ => {}
                    }
                }

                // Handle RoomLeave — relay to peers then disconnect (cleanup in disconnect path)
                if let Ok(sig) = serde_json::from_str::<SignalingMessage>(&text_str)
                    && matches!(sig, SignalingMessage::RoomLeave { .. })
                {
                    let _ = tx.send(text_str);
                    break;
                }

                // v4 (E3): the vehicle status report -- the Server consumes and stores it directly (not a relay message,
                // not broadcast to the room; an old Server silently dropping parse failures is tolerable -- the periodic report self-heals)
                // I3 review: identity gate -- only Device sessions or the Host role may report; others are refused + audited (C15).
                if let Ok(sig) = serde_json::from_str::<SignalingMessage>(&text_str) {
                    let is_report = matches!(&sig, SignalingMessage::StatusReport { .. });
                    if is_report {
                        if let Some(error) = status_report_denial(
                            &session_identity,
                            &role,
                            &relay_peer_id,
                            &relay_room,
                        ) {
                            let _ = direct_sender
                                .lock()
                                .await
                                .send(Message::Text(send_msg(&error).unwrap()))
                                .await;
                            continue;
                        }
                        // second-level list refresh: a change in the streams set -> push an admin event (the frontend only uses it as
                        // a refresh trigger; the 5s poll is kept as a fallback).
                        if let SignalingMessage::StatusReport { streams, .. } = &sig {
                            let new_ids: std::collections::BTreeSet<&str> =
                                streams.iter().map(|s| s.id.as_str()).collect();
                            let changed = match server.status_registry.get(&relay_room) {
                                Some(SignalingMessage::StatusReport { streams: old_s, .. }) => {
                                    let old_ids: std::collections::BTreeSet<&str> =
                                        old_s.iter().map(|s| s.id.as_str()).collect();
                                    old_ids != new_ids
                                }
                                _ => !new_ids.is_empty(),
                            };
                            if changed {
                                for s in streams {
                                    let ev = crate::admin::AdminEvent::StreamCreate {
                                        device_id: relay_room.clone(),
                                        stream_id: s.id.clone(),
                                        timestamp: chrono::Utc::now().to_rfc3339(),
                                    };
                                    let _ = server
                                        .admin_events
                                        .send(serde_json::to_string(&ev).unwrap_or_default());
                                }
                                tracing::info!(
                                    "StatusReport streams changed in room {} — admin event pushed",
                                    relay_room
                                );
                            }
                        }
                        server.status_registry.store(&relay_room, sig);
                        tracing::info!("StatusReport stored for room {relay_room}");
                        continue;
                    }
                }

                // -- G3 emergency-stop command (strong-audit forwarding): operator/admin + access to that vehicle -> audit + forward to the vehicle --
                if let Ok(sig) = serde_json::from_str::<SignalingMessage>(&text_str) {
                    if let SignalingMessage::EmergencyCommand { command, .. } = &sig {
                        let owner = server.room_owner_of(&relay_room);
                        match session_identity.can_emergency(owner.as_deref()) {
                            Ok(()) => {
                                // strong audit: who/when (the tracing timestamp)/which vehicle/what command
                                let (username, role) = match &session_identity {
                                    SessionIdentity::Account(a) => {
                                        (a.username.clone(), a.role.as_str().to_string())
                                    }
                                    _ => (relay_peer_id.clone(), "legacy".into()),
                                };
                                audit::log_event(AuditEvent::EmergencyCommand {
                                    username,
                                    role,
                                    vehicle: owner.clone().unwrap_or_default(),
                                    command: command.clone(),
                                });
                                tracing::info!(
                                    "G3: emergency command relayed to room {relay_room}"
                                );
                                let _ = tx.send(text_str.clone());
                            }
                            Err(reason) => {
                                let detail =
                                    format!("{reason} (peer={relay_peer_id}, room={relay_room})");
                                tracing::warn!("Emergency denied: {detail}");
                                audit::log_event(AuditEvent::AuthorizationDenied {
                                    action: "emergency".into(),
                                    peer_id: relay_peer_id.clone(),
                                    detail: detail.clone(),
                                });
                                let error = SignalingMessage::Error { code: 4031, message: detail };
                                let _ = direct_sender
                                    .lock()
                                    .await
                                    .send(Message::Text(send_msg(&error).unwrap()))
                                    .await;
                            }
                        }
                        continue;
                    }
                    // -- G3 ConfigPush: one-way server->client (admin REST); client-inbound is always refused --
                    if let SignalingMessage::ConfigPush { .. } = &sig {
                        let detail =
                            format!("config push is server-initiated only (peer={relay_peer_id})");
                        tracing::warn!("ConfigPush inbound rejected: {detail}");
                        audit::log_event(AuditEvent::AuthorizationDenied {
                            action: "config_push".into(),
                            peer_id: relay_peer_id.clone(),
                            detail,
                        });
                        let error = SignalingMessage::Error {
                            code: 4031,
                            message: "config push is server-initiated only".into(),
                        };
                        let _ = direct_sender
                            .lock()
                            .await
                            .send(Message::Text(send_msg(&error).unwrap()))
                            .await;
                        continue;
                    }
                }

                // Check for SFU transport messages (server-side handling)
                #[cfg(feature = "sfu-mediasoup")]
                {
                    tracing::debug!(
                        "SFU check: parsing message: {}",
                        &text_str[..text_str.len().min(200)]
                    );
                    if let Ok(sig_msg) = serde_json::from_str::<SignalingMessage>(&text_str) {
                        tracing::debug!("SFU check: parsed OK, calling handle_sfu_message");
                        if let Some(response) = handle_sfu_message(
                            &sig_msg,
                            &server,
                            &tx,
                            &relay_peer_id,
                            &session_identity,
                            negotiated,
                        )
                        .await
                        {
                            // Send SFU response directly via WS sender
                            let _ = direct_sender
                                .lock()
                                .await
                                .send(Message::Text(send_msg(&response).unwrap()))
                                .await;
                            tracing::info!("SFU: response sent to peer {}", relay_peer_id);
                            continue; // Handled by SFU, don't relay
                        }
                    } else {
                        tracing::debug!(
                            "SFU check: parse FAILED for: {}",
                            &text_str[..text_str.len().min(100)]
                        );
                    }
                }

                // Try SignalingMessage first, then raw JSON for Frame
                let should_relay = match serde_json::from_str::<SignalingMessage>(&text_str) {
                    Ok(sig_msg) => matches!(
                        sig_msg,
                        SignalingMessage::Sdp { .. }
                            | SignalingMessage::RTCIceCandidate { .. }
                            | SignalingMessage::Frame { .. }
                            | SignalingMessage::EncoderStatus { .. } // v2: web-stream-stats T3
                    ),
                    Err(e) => {
                        // v2 (web-stream-stats double review HIGH): unparseable messages (e.g. unknown old variants) are silently dropped --
                        // C15 requires the error path to log; rate-limited to prevent flooding
                        if let Ok(raw) = serde_json::from_str::<serde_json::Value>(&text_str) {
                            let is_frame =
                                raw.get("type").and_then(|v| v.as_str()) == Some("frame");
                            if !is_frame {
                                tracing::warn!(
                                    "signaling: unparsable message dropped (len={}): {e}",
                                    text_str.len()
                                );
                            }
                            is_frame
                        } else {
                            tracing::warn!(
                                "signaling: non-JSON message dropped (len={})",
                                text_str.len()
                            );
                            false
                        }
                    }
                };
                if should_relay {
                    // ── DeviceStream filter: only relay Frame, skip SDP/ICE from consumers ──
                    // I1 review: P2P rooms (non-DeviceStream) SDP/ICE = the control-negotiation carrier --
                    // accounts without the control capability (viewer/dispatcher) are blocked from relaying even after joining as Consumer
                    // (Consumer only uses SFU media; negotiation is message-driven and needs no SDP relaying).
                    let is_device_room = server.room_manager.is_device_stream(&relay_room);
                    if !is_device_room && !session_identity.can_control() {
                        let is_negotiation = serde_json::from_str::<SignalingMessage>(&text_str)
                            .map(|m| {
                                matches!(
                                    m,
                                    SignalingMessage::Sdp { .. }
                                        | SignalingMessage::RTCIceCandidate { .. }
                                )
                            })
                            .unwrap_or(false);
                        if is_negotiation {
                            let detail = format!(
                                "control negotiation (SDP/ICE) requires control capability (peer={relay_peer_id}, room={relay_room})"
                            );
                            tracing::warn!("SDP relay denied: {detail}");
                            audit::log_event(AuditEvent::AuthorizationDenied {
                                action: "control_negotiation".into(),
                                peer_id: relay_peer_id.clone(),
                                detail,
                            });
                            continue;
                        }
                    }
                    if is_device_room {
                        let is_frame = if let Ok(sig_msg) =
                            serde_json::from_str::<SignalingMessage>(&text_str)
                        {
                            // v2: encoder_status passes through (encoding diagnostics, web-stream-stats T3 Oracle F3)
                            matches!(
                                sig_msg,
                                SignalingMessage::Frame { .. }
                                    | SignalingMessage::EncoderStatus { .. }
                            )
                        } else if let Ok(raw) = serde_json::from_str::<serde_json::Value>(&text_str)
                        {
                            raw.get("type").and_then(|v| v.as_str()) == Some("frame")
                        } else {
                            false
                        };
                        if !is_frame {
                            tracing::debug!("DeviceStream: dropping non-Frame message");
                            continue;
                        }
                    }

                    // Broadcast channel routing: EncoderStatus follows the sub-room declared inside the message (browser consumers are
                    // on the per-stream sub-room channels), everything else goes to the vehicle session channel (relay_room).
                    let out_tx = relay_target_room(&server, &text_str, &relay_room);
                    match out_tx.send(text_str.clone()) {
                        Ok(n) => {
                            tracing::debug!("Forward: broadcast to {} receivers", n);
                            // ── Cache SDP + ICE for late-joiner replay
                            if let Ok(sig_msg) = serde_json::from_str::<SignalingMessage>(&text_str)
                                && matches!(
                                    sig_msg,
                                    SignalingMessage::Sdp { .. }
                                        | SignalingMessage::RTCIceCandidate { .. }
                                )
                            {
                                server.cache_pending_message(&relay_room, text_str);
                            }
                        }
                        Err(tokio::sync::broadcast::error::SendError(_)) => {
                            tracing::debug!("Forward: no receivers, message dropped"); // W5: the stress-window flood (3321 lines/window) drowned real errors -- an empty channel is normal
                        }
                    }
                }
            }
            Message::Close(_) => break,
            // a1: pong/ping either = proof the peer is alive (the client's periodic ping also refreshes, freeing reliance on the
            // auto-pong flushing the split sink).
            Message::Pong(_) | Message::Ping(_) => {
                if let Ok(mut g) = last_alive.lock() {
                    *g = std::time::Instant::now();
                }
            }
            _ => {}
        }
    }

    relay_handle.abort();

    // a2 (S0.5): this (identity, room) still has an unconsumed retention ticket -> cleanup enters the retention window
    // (transport alive = resume can re-attach); a hit re-attach = the entry is burn-on-use, the delayed task idles.
    let hold_key = (identity_key(&session_identity), relay_room.clone());
    let held_seq = server
        .resume_table
        .lock()
        .ok()
        .and_then(|t| t.get(&hold_key).filter(|h| h.peer_id == relay_peer_id).map(|h| h.seq));
    match held_seq {
        Some(seq) => {
            tracing::info!(
                "a2: peer={} entered the retention window ({}s), waiting for a re-attach",
                relay_peer_id,
                server.ws_resume_hold_secs
            );
            let (srv, peer, room, tx, key) = (
                server.clone(),
                relay_peer_id.clone(),
                relay_room.clone(),
                tx.clone(),
                hold_key.clone(),
            );
            let hold = server.ws_resume_hold_secs;
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(hold)).await;
                let expired = srv
                    .resume_table
                    .lock()
                    .map(|mut t| {
                        if t.get(&key).is_some_and(|h| h.seq == seq) {
                            t.remove(&key);
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if expired {
                    tracing::info!(
                        "a2: the retention window expired with no re-attach -> running the delayed cleanup peer={peer}"
                    );
                    disconnect_session(srv, peer, room, tx).await;
                } else {
                    tracing::debug!(
                        "a2: the retention ticket was taken over/replaced -- skipping the delayed cleanup peer={peer}"
                    );
                }
            });
        }
        None => disconnect_session(server, relay_peer_id, relay_room, tx).await,
    }
}

/// a2 teardown body: SFU cross-room cleanup / device unbind / leave / consumer disconnect / router deferred teardown / RoomLeave broadcast.
/// One shared copy for the three call sites (immediate / delayed / takeover) -- preventing multi-site drift.
/// P2: build the role-scoped floor snapshot for a joiner/resync (D12/D16: the
/// dispatch scope adds the pending queue; field scopes — operator/viewer — never
/// see it: the `queue` key is omitted, mirroring the reference wire contract).
/// O18: authorized floor commands (mode_set/mute_set/set_priority) require the
/// dispatcher role (admin inherits; operator/viewer are denied — D12/D16).
fn floor_command_allowed(role: &Option<CockpitRole>) -> bool {
    matches!(role, Some(CockpitRole::Admin) | Some(CockpitRole::Dispatcher))
}

async fn floor_snapshot_msg(
    server: &SignalingServer,
    room_id: &str,
    role: Option<CockpitRole>,
) -> SignalingMessage {
    let room = server.floor_room(room_id);
    let dispatch_scope = matches!(role, Some(CockpitRole::Admin) | Some(CockpitRole::Dispatcher));
    let (snapshot, generation) = {
        let g = room.lock().await;
        let st = g.state();
        // V60: one source per grant, in the same order as `grants` (`mic` when
        // the client did not say otherwise).
        let grant_sources: Vec<String> = st
            .grants()
            .iter()
            .map(|p| {
                server
                    .grant_sources
                    .get(&(room_id.to_string(), p.clone()))
                    .map(|v| v.clone())
                    .unwrap_or_else(|| "mic".to_string())
            })
            .collect();
        let base = serde_json::json!({
            "mode": st.mode(),
            "grants": st.grants(),
            "muted": st.muted(),
            "grant_sources": grant_sources,
        });
        let mut base = base;
        base["priority_policy"] = serde_json::json!(st.priority_policy());
        let snapshot = if dispatch_scope {
            let mut full = base;
            full["queue"] = serde_json::json!(
                st.queue()
                    .iter()
                    .map(|p| serde_json::json!({
                        "peer": p.peer,
                        "priority": p.priority,
                    }))
                    .collect::<Vec<_>>()
            );
            full
        } else {
            base
        };
        (snapshot, st.generation())
    };
    SignalingMessage::FloorState { room_id: room_id.to_string(), snapshot, generation }
}

/// §3.2/RM6: floor exists only in `talk` rooms. Until P4 `rooms.yaml` provides explicit
/// room metadata, `MEDIASERVO_FLOOR_ROOMS` (comma-separated room ids) is the talk
/// designation set — explicit metadata outranks id inference (RM3), so a listed room
/// carries floor state even if its id matches a legacy form. P4 replaces the seeding
/// source; the gate reads the same set.
fn parse_floor_room_list(raw: &str) -> Vec<String> {
    raw.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

fn seed_floor_rooms() -> dashmap::DashMap<String, Arc<tokio::sync::Mutex<crate::floor::FloorRoom>>>
{
    let map = dashmap::DashMap::new();
    if let Ok(raw) = std::env::var("MEDIASERVO_FLOOR_ROOMS") {
        for id in parse_floor_room_list(&raw) {
            map.insert(
                id.clone(),
                Arc::new(tokio::sync::Mutex::new(crate::floor::FloorRoom::new(
                    id,
                    mediaservo_common::floor::FloorMode::Exclusive,
                    // seed-time: env-only resolution (the rooms.yaml store is
                    // attached later by main, which then calls refresh_floor_limits)
                    crate::floor::policy::GlobalFloorConfig::from_env().limits,
                ))),
            );
        }
    }
    map
}

/// The §3.5 kind gate: floor commands are accepted only in designated talk rooms;
/// everything else answers 4032 + one audit line and never carries floor state (O22).
fn floor_room_designated(server: &SignalingServer, room_id: &str) -> bool {
    server.floor_rooms.contains_key(room_id)
}

/// §3.5 entry rule: omitted -> role default; within ceiling -> passthrough;
/// above the sender's ceiling -> Err(requested) (denied ExceedsCeiling, never clamped).
fn floor_request_priority(requested: Option<u8>, bounds: (u8, u8)) -> Result<u8, u8> {
    match requested {
        None => Ok(bounds.0),
        Some(p) if p <= bounds.1 => Ok(p),
        Some(p) => Err(p),
    }
}

/// Current floor generation of a designated room (state creation is allowed here:
/// designated rooms are talk rooms and may carry floor state).
async fn floor_current_generation(server: &SignalingServer, room_id: &str) -> u64 {
    let room = server.floor_room(room_id);
    let g = room.lock().await;
    g.state().generation()
}

/// §3.2 rate guard: fixed one-minute window per connection. Returns the updated
/// window, or None when saturated (deny `RateLimited`, never queue the request).
fn floor_rate_check(
    window: Option<(std::time::Instant, u32)>,
    limit_per_min: u32,
    now: std::time::Instant,
) -> Option<(std::time::Instant, u32)> {
    match window {
        Some((start, count)) if now.duration_since(start) < std::time::Duration::from_secs(60) => {
            if count >= limit_per_min {
                None
            } else {
                Some((start, count + 1))
            }
        }
        _ => Some((now, 1)),
    }
}

/// P2: apply one floor event and deliver its signals (public state broadcast; queue/denial private).
/// Also the timer pipeline's entry (floor/timer.rs fires `Timeout` through here).
#[cfg(feature = "sfu-mediasoup")]
fn floor_room_handle(
    server: &SignalingServer,
    room_id: &str,
) -> Option<std::sync::Arc<tokio::sync::Mutex<crate::floor::FloorRoom>>> {
    server.floor_rooms.get(room_id).map(|e| std::sync::Arc::clone(e.value()))
}

/// Recompute floor peer-level media watchdog state from all producers owned by that peer.
/// Aggregation avoids one dormant on-demand producer suppressing an always producer's watchdog.
#[cfg(feature = "sfu-mediasoup")]
async fn refresh_floor_media_states(server: &SignalingServer, room_id: &str) {
    use mediaservo_common::protocol::PublishMode;
    let Some(room) = floor_room_handle(server, room_id) else {
        return;
    };
    let producers = server.sfu_manager.list_producers(room_id).unwrap_or_default();
    // peer -> (has_always, has_streaming_on_demand, has_activating_on_demand)
    let mut states: std::collections::HashMap<String, (bool, bool, bool)> =
        std::collections::HashMap::new();
    for (producer_id, _kind, _peer, _label) in &producers {
        let owner = server.producer_owners.get(producer_id).map(|v| v.value().clone());
        let od = server.on_demand.producer(producer_id);
        let peer_key = owner
            .as_deref()
            .and_then(|o| o.strip_prefix("session:"))
            .map(str::to_string)
            .or_else(|| od.as_ref().map(|e| e.owner_conn.clone()))
            .unwrap_or_default();
        if peer_key.is_empty() {
            continue;
        }
        let agg = states.entry(peer_key).or_default();
        match od {
            Some(entry) if entry.mode == PublishMode::OnDemand => {
                match entry.observed_state().await {
                    crate::demand::DemandState::Streaming => agg.1 = true,
                    crate::demand::DemandState::Activating => agg.2 = true,
                    crate::demand::DemandState::Dormant | crate::demand::DemandState::Draining => {}
                }
            }
            _ => agg.0 = true,
        }
    }
    if states.is_empty() {
        return;
    }
    let mut g = room.lock().await;
    for (peer, (has_always, streaming, activating)) in states {
        g.media_apply_peer_aggregate(&peer, has_always, streaming, activating);
    }
}

pub(crate) async fn apply_floor_event(
    server: &SignalingServer,
    room_id: &str,
    conn_id: &str,
    event: FloorEvent,
) {
    let room = server.floor_room(room_id);
    // §3.5: one mutation = one audit line with actor and target (captures identity before the event moves).
    let (floor_action, floor_actor) = match &event {
        FloorEvent::Request { peer, .. } => ("request", peer.clone()),
        FloorEvent::Release { peer } => ("release", peer.clone()),
        FloorEvent::ForceRelease { actor, peer } => ("force_release", format!("{actor}->{peer}")),
        FloorEvent::Leave { peer } => ("leave", peer.clone()),
        FloorEvent::MediaDown { peer } => ("media_down", peer.clone()),
        FloorEvent::Timeout => ("timeout", conn_id.to_string()),
        FloorEvent::ModeChange { actor, .. } => ("mode_change", actor.clone()),
        FloorEvent::MuteSet { actor, peer, .. } => ("mute_set", format!("{actor}->{peer}")),
        FloorEvent::QueuePrioritySet { actor, peer, .. } => {
            ("queue_priority_set", format!("{actor}->{peer}"))
        }
        FloorEvent::QueueClear { actor } => ("queue_clear", actor.clone()),
        FloorEvent::PriorityPolicySet { actor, .. } => ("priority_policy", actor.clone()),
    };
    let floor_detail = match &event {
        FloorEvent::Request { peer, .. } => {
            match server.grant_sources.get(&(room_id.to_string(), peer.clone())).map(|v| v.clone())
            {
                Some(source) => format!("{event:?} source={source}"),
                None => format!("{event:?}"),
            }
        }
        _ => format!("{event:?}"),
    };
    audit::log_event(AuditEvent::FloorAction {
        action: floor_action.to_string(),
        actor: floor_actor,
        target: None,
        room_id: room_id.to_string(),
        detail: floor_detail,
    });
    // §3.2/O23 media-first reconcile: the pure decision and the media plane
    // alternate in a bounded cascade. The state borrow is released before every
    // SFU await (orders 1-3); pauses/resumes run without it (order 4); only
    // media-confirmed truth is announced (order 5) — a failed resume rolls the
    // grant back (Release promotes the head), the rolled-back peer gets a
    // private `no_media` denial, and a superseded round's collective signals
    // are replaced by one authoritative state announcement.
    let mut pending: Vec<FloorEvent> = vec![event];
    // SB-4 (spike ③, §0 exception): floor_mode_set used to reply to the sender
    // only — every other member kept a stale mode until they re-joined.

    // Queue contents never ride the broadcast wire, so a queue mutation must
    // announce the base state (grants/mode) instead of relying on signals.

    let mut out_signals: Vec<FloorSignal> = Vec::new();
    #[cfg(feature = "sfu-mediasoup")]
    let mut no_media_peers: Vec<String> = Vec::new();
    #[cfg(not(feature = "sfu-mediasoup"))]
    let no_media_peers: Vec<String> = Vec::new();
    let mut superseded = false;
    let mut rounds = 0usize;
    loop {
        rounds += 1;
        if rounds > 32 {
            tracing::warn!(room_id, "floor reconcile cascade truncated at 32 rounds");
            break;
        }
        let Some(ev) = pending.pop() else {
            break;
        };
        // (1)-(3): pure decision; the borrow lives only inside this block.
        let (round_signals, grants) = {
            let mut g = room.lock().await;
            let signals = g.apply(ev);
            let grants = g.state().grants().to_vec();
            (signals, grants)
        };
        #[cfg(not(feature = "sfu-mediasoup"))]
        let _ = grants;
        #[cfg(feature = "sfu-mediasoup")]
        let mut rolled_back = false;
        #[cfg(not(feature = "sfu-mediasoup"))]
        let rolled_back = false;
        // (4): media plane, no state borrow held.
        #[cfg(feature = "sfu-mediasoup")]
        if server.floor_enabled {
            let granted_owners: Vec<String> =
                grants.iter().map(|p| format!("session:{p}")).collect();
            let producers = server.sfu_manager.list_producers(room_id).unwrap_or_default();
            for (producer_id, _kind, _peer, _label) in &producers {
                let owner = server.producer_owners.get(producer_id).map(|v| v.value().clone());
                let mut granted = owner.as_ref().is_some_and(|o| granted_owners.contains(o));
                if let Some(entry) = server.on_demand.producer(producer_id) {
                    granted = granted || grants.iter().any(|g| g == &entry.owner_conn);
                }
                let result = if granted {
                    server.sfu_manager.resume_producer(room_id, producer_id).await
                } else {
                    server.sfu_manager.pause_producer(room_id, producer_id).await
                };
                match result {
                    Ok(()) if granted => {}
                    Err(e) if granted => {
                        // O23: a failed resume rolls the grant back (the Release
                        // promotes the queue head); this round's collective truth
                        // is superseded by the corrected round.
                        tracing::warn!(
                            "floor reconcile: resume producer {producer_id} failed: {e}"
                        );
                        if let Some(peer) =
                            owner.as_deref().and_then(|o| o.strip_prefix("session:"))
                        {
                            no_media_peers.push(peer.to_string());
                            pending.push(FloorEvent::Release { peer: peer.to_string() });
                            rolled_back = true;
                        }
                    }
                    Err(e) => {
                        // O23: a failed pause closes the producer and is audited.
                        tracing::warn!("floor reconcile: pause producer {producer_id} failed: {e}");
                        let closed = server.sfu_manager.close_producer(room_id, producer_id);
                        server.producer_owners.remove(producer_id);
                        cleanup_producer_hub(
                            server,
                            &server.sfu_manager,
                            producer_id,
                            "pause_fail_close",
                        )
                        .await;
                        audit::log_event(AuditEvent::FloorAction {
                            action: "pause_fail_close".into(),
                            actor: "reconcile".into(),
                            target: Some(producer_id.clone()),
                            room_id: room_id.to_string(),
                            detail: format!("{e}; closed={closed}"),
                        });
                    }
                    Ok(()) => {}
                }
            }
            refresh_floor_media_states(server, room_id).await;
        }
        if rolled_back {
            superseded = true;
        } else {
            out_signals.extend(round_signals);
        }
        if pending.is_empty() {
            break;
        }
    }
    // A cascade with rollbacks supersedes the stale collective signals: one
    // authoritative announcement is synthesized from the final state.
    if superseded {
        out_signals.retain(|s| {
            !matches!(
                s,
                FloorSignal::FloorGranted { .. }
                    | FloorSignal::FloorTaken { .. }
                    | FloorSignal::FloorIdle { .. }
            )
        });
        let final_signal = {
            let g = room.lock().await;
            let st = g.state();
            if st.grants().is_empty() {
                FloorSignal::FloorIdle {
                    generation: st.generation(),
                    reason: Some("no_media".into()),
                }
            } else {
                FloorSignal::FloorGranted {
                    grants: st.grants().to_vec(),
                    generation: st.generation(),
                }
            }
        };
        out_signals.push(final_signal);
    }
    // O23: rolled-back grantees get a private no_media denial (nothing was
    // announced to them); delivered by peer — a cascaded grantee differs from
    // the original actor's connection.
    for peer in &no_media_peers {
        let generation = floor_current_generation(server, room_id).await;
        audit::log_event(AuditEvent::AuthorizationDenied {
            action: "floor_request".into(),
            peer_id: peer.clone(),
            detail: "granted but media resume failed".into(),
        });
        let denied = SignalingMessage::FloorDenied {
            room_id: room_id.to_string(),
            reason: mediaservo_common::floor::DenyReason::NoMedia,
            generation,
        };
        let _ = server.floor_registry.deliver_peer(peer, &denied);
    }
    for signal in out_signals {
        let (msg, private) = match signal {
            FloorSignal::FloorGranted { grants, generation } => (
                SignalingMessage::FloorGranted { room_id: room_id.to_string(), grants, generation },
                false,
            ),
            FloorSignal::FloorTaken { by, generation } => (
                SignalingMessage::FloorTaken { room_id: room_id.to_string(), by, generation },
                false,
            ),
            FloorSignal::FloorDenied { reason, generation } => (
                SignalingMessage::FloorDenied { room_id: room_id.to_string(), reason, generation },
                true,
            ),
            FloorSignal::FloorQueued { position, generation } => (
                SignalingMessage::FloorQueued {
                    room_id: room_id.to_string(),
                    position,
                    generation,
                },
                true,
            ),
            FloorSignal::FloorIdle { generation, reason } => (
                SignalingMessage::FloorIdle { room_id: room_id.to_string(), reason, generation },
                false,
            ),
        };
        if private {
            let _ = server.floor_registry.deliver(conn_id, &msg);
        } else {
            let _ = server.floor_registry.broadcast_room(room_id, &msg);
        }
    }
    // SB-4: one authoritative BASE state announcement per mode change (no queue
    // on the broadcast wire — field scopes never see it; dispatchers refresh
    // their scoped view via resync/join). Granted/Taken/Idle already broadcast
    // above; mute/queue-priority staleness is a registered follow-up.
    // V60: announce the authoritative base state after EVERY mutation. The
    // granted/taken signals carry peer ids only, while `grant_sources` (mic vs
    // synthetic) lives in the base snapshot — without this, the room would see a
    // synthetic holder as "someone transmitting". One extra frame per mutation.
    {
        let msg = floor_snapshot_msg(server, room_id, None).await;
        let _ = server.floor_registry.broadcast_room(room_id, &msg);
    }
    // P4-2: one FloorChanged per mutation on the admin events channel (final
    // truth, after the reconcile cascade; same second-level-refresh discipline
    // as StreamDestroy). REST mutations reach this via the same function, so
    // console refreshes are identical for the wire and the admin API.
    let (floor_generation, floor_summary) = {
        let g = room.lock().await;
        let st = g.state();
        let holder =
            if st.grants().is_empty() { "idle".to_string() } else { st.grants().join("+") };
        (
            st.generation(),
            format!(
                "mode={:?} holder={holder} queue={} muted={}",
                st.mode(),
                st.queue().len(),
                st.muted().len(),
            ),
        )
    };
    let ev = crate::admin::AdminEvent::FloorChanged {
        room_id: room_id.to_string(),
        generation: floor_generation,
        summary: floor_summary,
    };
    let _ = server.admin_events.send(serde_json::to_string(&ev).unwrap_or_default());
}

/// P2: whether a new producer must start paused (floor-enabled room, peer not granted).
/// A13/R6: producers in NON-designated rooms are NEVER floor-gated — view/ctrl/
/// media rooms are untouched by intercom. The unconditional call site (produce)
/// passes non-designated ids here too, so the table miss MUST answer false (the
/// pre-P6 `true` silently blocked every producer in floor-enabled deployments
/// whose room was not in the designation set — caught by the A13 negative).
#[cfg(feature = "sfu-mediasoup")]
async fn floor_producer_paused(server: &SignalingServer, room_id: &str, peer_id: &str) -> bool {
    if !server.floor_enabled {
        return false;
    }
    let Some(arc) = server.floor_room_opt(room_id) else {
        return false; // A13: non-designated rooms are never floor-gated
    };
    let g = arc.lock().await;
    !g.state().is_granted(&peer_id.to_string())
}

async fn disconnect_session(
    server: SignalingServer,
    relay_peer_id: String,
    relay_room: String,
    tx: tokio::sync::broadcast::Sender<String>,
) {
    // Hub connections are registered in every build (including stub/no-SFU); always unregister.
    server.on_demand.unregister_connection(&relay_peer_id);
    // Clean up SFU resources for the disconnecting peer
    #[cfg(feature = "sfu-mediasoup")]
    {
        // v5 on-demand: unified owner cleanup (consumers/producers owned by this connection).
        // Every removal goes through the same close+targeted-notice path; other still-connected
        // owners of consumers attached to this connection's producers receive ConsumerClosed (v5 gated).
        let od_cleanup = server.on_demand.connection_gone(&relay_peer_id, now_ms()).await;
        let consumer_cleanup_count = od_cleanup.consumers.len();
        let producer_cleanup_count = od_cleanup.producers.len();
        for removal in od_cleanup.consumers {
            finish_consumer_removal(&server, &server.sfu_manager, removal, "owner_disconnected")
                .await;
        }
        tracing::debug!(
            "on-demand disconnect cleanup: {} consumers, {} producers",
            consumer_cleanup_count,
            producer_cleanup_count
        );
        // H1 fix: producers register under each stream room's sfu peers (relay_room = the vehicle room != their rooms;
        // a single-room remove_peer cannot reach them -- dead-producer leaks). Remove across rooms and broadcast ProducerClosed per room.
        let binding_dev = server.device_bindings.get(&relay_peer_id).map(|e| e.value().clone());
        let closed_rooms = server.sfu_manager.remove_peer_global(&relay_peer_id);
        // T4 companion: the global cleanup has already broadcast = the owned entities were already surfaced; an empty reverse lookup is no longer an anomaly (prevents constant false alarms).
        let global_announced: usize = closed_rooms.iter().map(|(_, c)| c.len()).sum();
        tracing::info!(
            "SFU: cleaned up peer {} ({} sfu rooms touched)",
            relay_peer_id,
            closed_rooms.len()
        );
        for (room_id, closed) in closed_rooms {
            // T4 refactor: broadcast/owners sync/list events on one unified chain (preventing multi-site drift).
            announce_producers_closed(
                &server,
                &room_id,
                &relay_peer_id,
                binding_dev.as_deref(),
                closed,
            );
        }

        // S4': reclaim the session's own resources (cockpit dps/producers registered under the session:<ws-id> key) --
        // SFU-layer self-reported keys ("consumer") are shared across sessions and cannot be deleted by key; id-targeted reclaim prevents hurting
        // other live cockpits; drag along the orphan consumers bound to dead dps (the sfu second pass).
        let session_key = format!("session:{relay_peer_id}");
        let mine: Vec<String> = server
            .producer_owners
            .iter()
            .filter(|e| e.value() == &session_key)
            .map(|e| e.key().clone())
            .collect();
        if !mine.is_empty() {
            let removed = server.sfu_manager.remove_producers_by_ids(&mine);
            for pid in &mine {
                server.producer_owners.remove(pid);
            }
            for (room_id, closed) in group_closed_by_room(removed) {
                announce_producers_closed(&server, &room_id, &relay_peer_id, None, closed);
            }
            tracing::info!("S4': session {relay_peer_id} reclaimed {} producers", mine.len());
        }
        let t4_seen = server.t4_gone_seen.remove(&relay_peer_id).map(|(_, n)| n).unwrap_or(0);
        // H1 fix (option A): the producers a device holds live under the stream rooms' self-reported peer keys,
        // which session-id cleanup misses -> reverse-lookup producer_owners for all of that device's producers and remove them,
        // broadcasting ProducerClosed per room (web re-subscribes without refresh).
        if let Some(device) = server.device_bindings.get(&relay_peer_id) {
            let device_id = device.value().clone();
            drop(device);
            let owned: Vec<String> = server
                .producer_owners
                .iter()
                .filter(|e| *e.value() == device_id)
                .map(|e| e.key().clone())
                .collect();
            if !owned.is_empty() {
                let removed = server.sfu_manager.remove_producers_by_ids(&owned);
                // T2: the owned-minus-removed set difference = ghost registrations (in the owners table but no SFU entity) -- WARN each.
                let removed_ids: std::collections::HashSet<String> =
                    removed.iter().map(|(_, p, _)| p.clone()).collect();
                for pid in owned.iter().filter(|p| !removed_ids.contains(*p)) {
                    tracing::warn!(
                        "remove_producers_by_ids: missed producer {pid} (device {device_id})"
                    );
                }
                for pid in &owned {
                    server.producer_owners.remove(pid);
                }
                let mut by_room: std::collections::HashMap<
                    String,
                    Vec<(String, mediaservo_common::protocol::MediaKind)>,
                > = std::collections::HashMap::new();
                for (room, pid, kind) in removed {
                    by_room.entry(room).or_default().push((pid, kind));
                }
                for (room, prods) in by_room {
                    announce_producers_closed(
                        &server,
                        &room,
                        &relay_peer_id,
                        Some(&device_id),
                        prods,
                    );
                }
            } else if global_announced == 0 && t4_seen == 0 {
                // T2: the device disconnected with zero registrations and the global cleanup gained nothing = the registration chain broke (05:43-style unsolved cases must not be silent).
                // The normal path where DownstreamGone cleared streams (global_announced>0 or T4 arrived first) -> debug.
                tracing::warn!(
                    "ProducerClosed cleanup: owned empty for device {device_id} (peer {relay_peer_id})"
                );
            } else {
                tracing::debug!(
                    "ProducerClosed cleanup: owned empty, {global_announced} global / {t4_seen} t4 announced (device {device_id})"
                );
            }
        }
    }

    // ── Check if leaving peer is a DeviceStream host (before leave_room removes it)
    let is_device_stream_host = server.room_manager.is_device_stream(&relay_room)
        && server
            .room_manager
            .list_rooms()
            .iter()
            .find(|r| r.id == relay_room)
            .and_then(|r| r.host.as_deref())
            == Some(&relay_peer_id);

    #[allow(unused_variables)]
    let room_removed = server.room_manager.leave_room(&relay_room, &relay_peer_id);
    // SB-3 roster: live-membership bookkeeping (retention ghosts are not kept).
    if let Some(room) = server.roster.get(&relay_room) {
        room.remove(&relay_peer_id);
    }
    if room_removed {
        drop(server.roster.remove(&relay_room));
    }

    // G2: disconnect unbinds the connection-level identity (peer_id -> device_id valid only while the connection lives).
    if let Some(device) = server.device_bindings.remove(&relay_peer_id) {
        tracing::info!("Peer {} disconnected, released device binding {}", relay_peer_id, device.1);
    }
    audit::log_event(AuditEvent::PeerLeave {
        peer_id: relay_peer_id.clone(),
        room_id: relay_room.clone(),
    });

    // §3.2/r3-K3: a hard disconnect injects Leave — the floor releases and the
    // head is promoted immediately (not at max_hold). The disconnect path knows
    // the peer, not the conn id, hence unregister_by_peer; the injected event
    // flows through the standard reconcile pipeline (audit + delivery).
    if let Some(conn_id) = server.floor_registry.unregister_by_peer(&relay_peer_id) {
        apply_floor_event(
            &server,
            &relay_room,
            &conn_id,
            FloorEvent::Leave { peer: relay_peer_id.clone() },
        )
        .await;
    }

    // ── DeviceStream host disconnect: drop all consumers
    if is_device_stream_host {
        tracing::info!("DeviceStream host {} disconnected, disconnecting consumers", relay_peer_id);
        let consumers = server.room_manager.disconnect_consumers(&relay_room);
        for consumer_id in &consumers {
            audit::log_event(AuditEvent::PeerLeave {
                peer_id: consumer_id.clone(),
                room_id: relay_room.clone(),
            });
            tracing::info!("DeviceStream consumer {} removed (host left)", consumer_id);
        }
        if !consumers.is_empty() {
            tracing::info!("Disconnected {} consumers from room {}", consumers.len(), relay_room);
        }
    }

    // PIT-183 (the router dragged-along-teardown root fix): an empty RoomManager != a dead SFU room -- in the multi-stream topology
    // a stream room's WS members are consumers only (the producer's host hangs off the gateway session room).
    // Unconditionally tearing down a Router still carrying live producers => the host's stream goes into a black hole (bytes_sent
    // grows but it is never listed by list_producers again). The true destruction moment = all producers gone: the SFU's built-in
    // peers-empty self-teardown chain + the announce-tail deferred teardown (should_deferred_cleanup).
    #[cfg(feature = "sfu-mediasoup")]
    let sfu_alive = server.sfu_manager.room_has_producers(&relay_room);
    #[cfg(not(feature = "sfu-mediasoup"))]
    let sfu_alive = false; // stub has no SFU state -> the gate short-circuits; behaviorally equal to HEAD
    // If room became empty (and no producers left), also remove it from SFU
    #[cfg(feature = "sfu-mediasoup")]
    if crate::sfu::should_teardown(room_removed, sfu_alive) {
        server.sfu_manager.remove_room(&relay_room);
    }
    // E3: an empty room has no state to report -- clean the status registry (G3: the owner registry syncs; during the retention window
    // the owner staying present is what the device re-produce gate (:537) needs -- strictly better than the old behavior)
    if crate::sfu::should_teardown(room_removed, sfu_alive) {
        server.status_registry.remove(&relay_room);
        server.room_owners.remove(&relay_room);
    } else if room_removed {
        tracing::debug!(
            "PIT-183 guard: {relay_room} WS membership empty but producers alive -- router/registry kept"
        );
    }

    let leave_msg =
        SignalingMessage::RoomLeave { room_id: relay_room.clone(), peer_id: relay_peer_id.clone() };
    let _ = tx.send(serde_json::to_string(&leave_msg).unwrap());

    tracing::info!("Peer {} disconnected from room {}", relay_peer_id, relay_room);
}

/// I3 review: the StatusReport identity gate -- only Device sessions (vehicle side) or the Host role (a PSK vehicle)
/// may report vehicle status; accounts/other sessions are refused (cockpits cannot forge vehicle state). Returns the denial reason (None = allowed).
fn status_report_denial_reason(
    identity: &SessionIdentity,
    role: &PeerRole,
) -> Option<&'static str> {
    if matches!(identity, SessionIdentity::Device(_)) || *role == PeerRole::Host {
        None
    } else {
        Some("status reports require a device session or host role")
    }
}

/// I3 review: the StatusReport gate + audit (C15) -- on refusal returns an Error 4031 response (sent by the caller),
/// and records AuthorizationDenied (who/action/details).
fn status_report_denial(
    identity: &SessionIdentity,
    role: &PeerRole,
    peer_id: &str,
    room: &str,
) -> Option<SignalingMessage> {
    let reason = status_report_denial_reason(identity, role)?;
    let detail = format!("{reason} (peer={peer_id}, room={room})");
    tracing::warn!("StatusReport denied: {detail}");
    audit::log_event(AuditEvent::AuthorizationDenied {
        action: "status_report".into(),
        peer_id: peer_id.to_string(),
        detail: detail.clone(),
    });
    Some(SignalingMessage::Error { code: 4031, message: detail })
}

#[cfg(feature = "sfu-mediasoup")]
fn now_ms() -> i64 {
    mediaservo_common::time::monotonic_us() / 1000
}

/// Apply immediate DemandActions (send PublishDemand, request keyframes, audit).
/// Timer scheduling is driven solely by the controller's next_deadline_ms.
#[cfg(feature = "sfu-mediasoup")]
async fn apply_demand_actions(
    server: &SignalingServer,
    sfu: &Arc<crate::sfu::SfuManager>,
    producer_id: &str,
    actions: Vec<crate::demand::DemandAction>,
) {
    use crate::demand::DemandAction;
    for action in actions {
        match action {
            DemandAction::SendPublishDemand { active, generation, reason } => {
                let Some(producer) = server.on_demand.producer(producer_id) else {
                    continue;
                };
                let msg = SignalingMessage::PublishDemand {
                    room_id: producer.room_id.clone(),
                    producer_id: producer.producer_id.clone(),
                    label: producer.label.clone(),
                    active,
                    generation,
                    reason: Some(reason),
                };
                if !server.on_demand.send_to_conn(&producer.owner_conn, &msg).await {
                    tracing::debug!(
                        "PublishDemand not delivered (owner gone): producer={producer_id} gen={generation} active={active}"
                    );
                }
            }
            DemandAction::RequestKeyFrame { consumer_id } => {
                if let Err(e) = sfu.request_key_frame_any(&consumer_id).await {
                    tracing::warn!("on-demand keyframe request failed for {consumer_id}: {e}");
                }
            }
            DemandAction::ScheduleRetry { .. }
            | DemandAction::ScheduleGrace { .. }
            | DemandAction::CancelRetry
            | DemandAction::CancelGrace => {}
            DemandAction::AuditFailure { generation, reason } => {
                tracing::warn!(
                    "on-demand publish failure: producer={producer_id} generation={generation} reason={reason}"
                );
            }
        }
    }
}

/// Execute DemandController actions and replace the producer's single reconciliation timer.
#[cfg(feature = "sfu-mediasoup")]
async fn run_demand_actions(
    server: &SignalingServer,
    sfu: &Arc<crate::sfu::SfuManager>,
    producer_id: &str,
    actions: Vec<crate::demand::DemandAction>,
) {
    apply_demand_actions(server, sfu, producer_id, actions).await;
    let Some(deadline) = server.on_demand.next_deadline_ms(producer_id).await else {
        server.on_demand.cancel_timer(producer_id);
        return;
    };
    let delay_ms = deadline.saturating_sub(now_ms() as u64).max(1);
    let srv = server.clone();
    let sfu = Arc::clone(sfu);
    let pid = producer_id.to_string();
    let handle = tokio::spawn(async move {
        let mut next_delay = delay_ms;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(next_delay)).await;
            let actions = srv.on_demand.tick_producer(&pid, now_ms()).await;
            if !actions.is_empty() {
                apply_demand_actions(&srv, &sfu, &pid, actions).await;
            }
            match srv.on_demand.next_deadline_ms(&pid).await {
                Some(deadline) => {
                    next_delay = deadline.saturating_sub(now_ms() as u64).max(1);
                }
                None => break,
            }
        }
    });
    server.on_demand.replace_timer(producer_id, handle);
}

/// v5-only downlink notice requires a connected owner that negotiated dialect >= 5.
#[cfg(feature = "sfu-mediasoup")]
fn owner_accepts_v5_notice(negotiated: Option<u32>) -> bool {
    negotiated.is_some_and(|n| n >= mediaservo_common::protocol::PROTOCOL_MIN_ON_DEMAND)
}

/// Unified consumer removal side effects: close the SFU consumer, send targeted
/// ConsumerClosed to the owner connection (drop+debug if gone, never broadcast),
/// and run producer demand actions.
#[cfg(feature = "sfu-mediasoup")]
async fn finish_consumer_removal(
    server: &SignalingServer,
    sfu: &Arc<crate::sfu::SfuManager>,
    removal: crate::on_demand::ConsumerRemoval,
    reason: &str,
) {
    let closed = sfu.close_consumer(&removal.consumer_id);
    let msg = SignalingMessage::ConsumerClosed {
        room_id: removal.room_id.clone(),
        consumer_id: removal.consumer_id.clone(),
        producer_id: removal.producer_id.clone(),
        reason: Some(reason.to_string()),
    };
    let owner_accepts_v5 =
        owner_accepts_v5_notice(server.on_demand.connection_negotiated(&removal.owner_conn));
    if !owner_accepts_v5 {
        tracing::debug!("ConsumerClosed drop: owner gone or negotiated<5 {}", removal.owner_conn);
    } else if !server.on_demand.send_to_conn(&removal.owner_conn, &msg).await {
        tracing::debug!("ConsumerClosed drop: owner gone {}", removal.owner_conn);
    }
    run_demand_actions(server, sfu, &removal.producer_id, removal.producer_actions).await;
    tracing::debug!(
        "remove_consumer: {}{} (producer={})",
        removal.consumer_id,
        if closed { "" } else { " (sfuless)" },
        removal.producer_id
    );
}

/// Producer-close cleanup: drop hub mappings + close consumer bookkeeping.
#[cfg(feature = "sfu-mediasoup")]
async fn cleanup_producer_hub(
    server: &SignalingServer,
    sfu: &Arc<crate::sfu::SfuManager>,
    producer_id: &str,
    reason: &str,
) {
    let removals = server.on_demand.remove_producer(producer_id, now_ms()).await;
    for removal in removals {
        finish_consumer_removal(server, sfu, removal, reason).await;
    }
}

/// Handle SFU transport negotiation and produce/consume messages.
/// Returns the response message to send, or None if not handled.
/// Caller is responsible for sending the response (avoids sender lock contention with relay loop).
#[cfg(feature = "sfu-mediasoup")]
pub(crate) async fn handle_sfu_message(
    msg: &SignalingMessage,
    server: &SignalingServer,
    _broadcast_tx: &tokio::sync::broadcast::Sender<String>,
    peer_id: &str,
    identity: &SessionIdentity,
    // S0: the session's negotiated dialect (the capability-domain gates read this, never the packet version).
    negotiated: u32,
) -> Option<SignalingMessage> {
    let sfu = &server.sfu_manager;
    match msg {
        SignalingMessage::CreateWebRtcTransport { room_id, peer_id: msg_peer_id, direction } => {
            // PIT-65: use the message peer_id (each web page has a unique sfuPeerId), not the session relay_peer_id
            let sfu_peer_id = msg_peer_id.as_str();
            tracing::info!(
                "SFU: creating {} transport for peer {} in room {}",
                serde_json::to_string(direction).unwrap_or_default(),
                sfu_peer_id,
                room_id
            );
            let dir_str = match direction {
                mediaservo_common::protocol::TransportDirection::Send => "send",
                mediaservo_common::protocol::TransportDirection::Recv => "recv",
            };
            match tokio::time::timeout(
                std::time::Duration::from_secs(5),
                sfu.create_webrtc_transport(room_id, sfu_peer_id, dir_str),
            )
            .await
            {
                Ok(Ok(created)) => Some(SignalingMessage::WebRtcTransportCreated {
                    room_id: room_id.clone(),
                    peer_id: peer_id.to_string(),
                    transport_id: created.transport_id,
                    ice_parameters: created.ice_parameters,
                    dtls_parameters: created.dtls_parameters,
                    ice_candidates: Some(created.ice_candidates),
                    sctp_parameters: created.sctp_parameters,
                }),
                Ok(Err(e)) => {
                    tracing::error!("SFU: create transport failed: {e}");
                    Some(SignalingMessage::Error {
                        code: 5000,
                        message: format!("Transport creation failed: {e}"),
                    })
                }
                Err(_) => {
                    tracing::error!("SFU: create transport timed out after 5s");
                    Some(SignalingMessage::Error {
                        code: 5000,
                        message: "Transport creation timed out".into(),
                    })
                }
            }
        }
        SignalingMessage::ConnectWebRtcTransport {
            room_id,
            peer_id: msg_peer_id,
            transport_id,
            dtls_parameters,
        } => {
            // PIT-65: use the message peer_id -- consistent with create/consume
            let sfu_peer_id = msg_peer_id.as_str();
            match sfu
                .connect_transport(room_id, sfu_peer_id, transport_id, dtls_parameters.clone())
                .await
            {
                Ok(()) => {
                    tracing::info!(
                        "SFU: transport {transport_id} connected for peer {sfu_peer_id}"
                    );
                    Some(SignalingMessage::Error { code: 0, message: "transport_connected".into() })
                }
                Err(e) => {
                    tracing::error!("SFU: connect transport failed: {e}");
                    Some(SignalingMessage::Error {
                        code: 5000,
                        message: format!("Connect failed: {e}"),
                    })
                }
            }
        }
        // -- P1 (client-dual-form): the mediasoup-client standard negotiation face --
        // S4/a4: the emergency-stop WS audit copy -- trace only (execution and verify adjudication live in the vehicle actuator = the audit's main site,
        // PLAN S11.6 seat 3). Returns None = no response (copy semantics = no receipt needed, avoiding a reply storm).
        SignalingMessage::ControlAudit { room_id, seq, cmd, sig_present } => {
            audit::log_event(audit::AuditEvent::EstopAudit {
                room_id: room_id.clone(),
                seq: *seq,
                cmd: cmd.clone(),
                sig_present: *sig_present,
            });
            None
        }
        SignalingMessage::GetRouterRtpCapabilities { room_id } => {
            // the input to Device.load() (the C18 official flow); if the room does not exist the Router is lazily created (the same path as create transport).
            match tokio::time::timeout(
                std::time::Duration::from_secs(5),
                sfu.router_rtp_capabilities(room_id),
            )
            .await
            {
                Ok(Ok(capabilities)) => Some(SignalingMessage::RouterRtpCapabilities {
                    room_id: room_id.clone(),
                    capabilities,
                }),
                Ok(Err(e)) => {
                    tracing::error!("SFU: get router rtp capabilities failed: {e}");
                    Some(SignalingMessage::Error {
                        code: 5000,
                        message: format!("GetRouterRtpCapabilities failed: {e}"),
                    })
                }
                Err(_) => {
                    tracing::error!("SFU: get router rtp capabilities timed out after 5s");
                    Some(SignalingMessage::Error {
                        code: 5000,
                        message: "GetRouterRtpCapabilities timed out".into(),
                    })
                }
            }
        }
        SignalingMessage::SetPreferredLayers {
            room_id,
            peer_id: msg_peer_id,
            consumer_id,
            spatial_layer,
            temporal_layer,
        } => {
            // the PIT-65 discipline: use the message peer_id. The ack-on-Error{code:0} precedent (the transport_connected shape).
            let sfu_peer_id = msg_peer_id.as_str();
            match tokio::time::timeout(
                std::time::Duration::from_secs(5),
                sfu.set_preferred_layers(
                    room_id,
                    sfu_peer_id,
                    consumer_id,
                    *spatial_layer,
                    *temporal_layer,
                ),
            )
            .await
            {
                Ok(Ok(())) => {
                    tracing::info!(
                        "SFU: consumer {consumer_id} preferred layers {spatial_layer}/{temporal_layer:?} (peer {sfu_peer_id})"
                    );
                    Some(SignalingMessage::Error {
                        code: 0,
                        message: "preferred_layers_set".into(),
                    })
                }
                Ok(Err(e)) => {
                    tracing::warn!("SFU: set_preferred_layers failed: {e}");
                    Some(SignalingMessage::Error {
                        code: 5000,
                        message: format!("SetPreferredLayers failed: {e}"),
                    })
                }
                Err(_) => {
                    tracing::error!("SFU: set_preferred_layers timed out after 5s");
                    Some(SignalingMessage::Error {
                        code: 5000,
                        message: "SetPreferredLayers timed out".into(),
                    })
                }
            }
        }
        SignalingMessage::Produce {
            room_id,
            peer_id: msg_peer_id,
            transport_direction,
            kind,
            rtp_parameters,
            transport_id,
            label,
            publish_mode,
        } => {
            let _ = publish_mode;
            // PIT-65: use the message peer_id -- consistent with create/connect/consume
            let sfu_peer_id = msg_peer_id.as_str();
            tracing::info!(
                "SFU: Produce received room={} kind={:?} dir={:?} rtp={}",
                room_id,
                kind,
                transport_direction,
                rtp_parameters
            );
            if !matches!(transport_direction, mediaservo_common::protocol::TransportDirection::Send)
            {
                return Some(SignalingMessage::Error {
                    code: 4000,
                    message: "Produce requires send transport".into(),
                });
            }
            // G3 gate: vehicles auto-allowed (their own streams); accounts denied produce (cockpits only consume); legacy allowed.
            if let Err(reason) = identity.can_produce(room_id) {
                let detail = format!("{reason} (peer={peer_id}, room={room_id})");
                tracing::warn!("Produce denied: {detail}");
                audit::log_event(AuditEvent::AuthorizationDenied {
                    action: "produce".into(),
                    peer_id: peer_id.to_string(),
                    detail: detail.clone(),
                });
                return Some(SignalingMessage::Error { code: 4031, message: detail });
            }
            // H2: voice conferences allow only audio producers (full-interconnect opus semantics) -- 4031 + audit (C15).
            // §4c: kind read replaces the prefix test (C29 amendment).
            if mediaservo_common::room::resolve(room_id).is_voice_conference()
                && *kind != mediaservo_common::protocol::MediaKind::Audio
            {
                let detail = format!(
                    "audio rooms allow audio producers only (peer={peer_id}, room={room_id}, kind={kind:?})"
                );
                tracing::warn!("Produce denied: {detail}");
                audit::log_event(AuditEvent::AuthorizationDenied {
                    action: "produce".into(),
                    peer_id: peer_id.to_string(),
                    detail: detail.clone(),
                });
                return Some(SignalingMessage::Error { code: 4031, message: detail });
            }
            let paused = floor_producer_paused(server, room_id, peer_id).await;
            match sfu
                .create_producer(
                    room_id,
                    sfu_peer_id,
                    kind,
                    rtp_parameters.clone(),
                    transport_id.as_deref(),
                    label.clone(),
                    paused,
                )
                .await
            {
                Ok(result) => {
                    // G3: a vehicle producer registers its owning device (consume authorization defense-in-depth).
                    // S4': same for data producers -- when device is absent fall to the session fallback key (reclaimed by id on disconnect).
                    let owner = server
                        .device_id_of(peer_id)
                        .unwrap_or_else(|| format!("session:{peer_id}"));
                    server.producer_owners.insert(result.producer_id.clone(), owner);
                    // v5 on-demand: register producer owner/mode/controller in the hub.
                    let requested_mode =
                        if negotiated >= mediaservo_common::protocol::PROTOCOL_MIN_ON_DEMAND {
                            *publish_mode
                        } else {
                            None
                        };
                    let result_kind = result.kind.clone();
                    let result_pid = result.producer_id.clone();
                    let od_actions = server.on_demand.register_producer(
                        peer_id,
                        room_id,
                        &result_pid,
                        sfu_peer_id,
                        label.clone(),
                        result_kind.clone(),
                        requested_mode,
                        negotiated,
                        now_ms(),
                    );
                    if server.on_demand.claim_sampler() {
                        let srv = server.clone();
                        let sfu_sampler = Arc::clone(sfu);
                        tokio::spawn(async move {
                            let mut ticker =
                                tokio::time::interval(std::time::Duration::from_millis(100));
                            loop {
                                ticker.tick().await;
                                for pid in srv.on_demand.producer_ids() {
                                    if let Ok((_kind, bytes, packets, _score)) =
                                        sfu_sampler.producer_stats(&pid).await
                                    {
                                        srv.on_demand.sample_rtp(&pid, packets, bytes, Some(0));
                                    }
                                }
                            }
                        });
                    }
                    // Broadcast NewProducer to all peers in room
                    // producer-label T1.2: the label passes through from the Produce request (None = the old host form)
                    let broadcast = SignalingMessage::NewProducer {
                        room_id: room_id.clone(),
                        producer_id: result.producer_id.clone(),
                        peer_id: peer_id.to_string(),
                        kind: result_kind,
                        label: label.clone(),
                    };
                    // H1 root-cause fix: the broadcast must go to the produce target room's channel (not the calling session's own
                    // channel -- the agent session room = vehicle, web consumers subscribe to per-stream rooms -> on the old path
                    // web never received new producers -> after a host restart the black screen was only fixable by refreshing).
                    let room_tx = server.get_or_create_channel(room_id);
                    match room_tx.send(serde_json::to_string(&broadcast).unwrap()) {
                        Ok(n) => tracing::info!(
                            "NewProducer broadcast: {} channel receivers in room {}",
                            n,
                            room_id
                        ),
                        Err(_) => tracing::warn!(
                            "NewProducer broadcast: no receivers in room {}",
                            room_id
                        ),
                    }
                    tracing::info!(
                        "SFU: broadcast NewProducer for peer {} in room {}",
                        peer_id,
                        room_id
                    );
                    let produced = SignalingMessage::Produced {
                        room_id: room_id.clone(),
                        producer_id: result.producer_id,
                    };
                    // Produce response must reach the client (and any gateway mapping) BEFORE the
                    // initial gen0 PublishDemand; otherwise the gateway drops the demand as unknown producer.
                    if server.on_demand.send_to_conn(peer_id, &produced).await {
                        run_demand_actions(server, sfu, &result_pid, od_actions).await;
                        None
                    } else {
                        tracing::warn!(
                            "SFU: direct Produced response failed for peer={peer_id}; deferring demand"
                        );
                        Some(produced)
                    }
                }
                Err(e) => {
                    tracing::error!("SFU: Producer creation failed: {e}");
                    Some(SignalingMessage::Error {
                        code: 5000,
                        message: format!("Producer creation failed: {e}"),
                    })
                }
            }
        }
        SignalingMessage::Consume {
            room_id,
            peer_id: msg_peer_id,
            producer_id,
            rtp_capabilities,
            transport_id,
        } => {
            // PIT-65: use the message peer_id (each web page has a unique sfuPeerId), not the session relay_peer_id --
            // otherwise multiple pages sharing admin -> recv_transports overwrite each other -> the consumer attaches to the wrong transport -> black screen
            let sfu_peer_id = msg_peer_id.as_str();
            // G3 gate: accounts may only consume producers of vehicles they are authorized for (RoomJoin already filtered by room owner vehicle --
            // this is defense-in-depth per producer, guarding against other vehicles' streams mixed into the room).
            let producer_owner = server.producer_owners.get(producer_id).map(|v| v.clone());
            if let Err(reason) = identity.can_consume(producer_owner.as_deref()) {
                let detail = format!("{reason} (peer={peer_id}, room={room_id})");
                tracing::warn!("Consume denied: {detail}");
                audit::log_event(AuditEvent::AuthorizationDenied {
                    action: "consume".into(),
                    peer_id: peer_id.to_string(),
                    detail: detail.clone(),
                });
                return Some(SignalingMessage::Error { code: 4031, message: detail });
            }
            match sfu
                .create_consumer(
                    room_id,
                    sfu_peer_id,
                    producer_id,
                    rtp_capabilities.clone(),
                    transport_id.as_deref(),
                )
                .await
            {
                Ok(result) => {
                    let od_actions = server
                        .on_demand
                        .register_consumer(
                            peer_id,
                            room_id,
                            producer_id,
                            sfu_peer_id,
                            &result.consumer_id,
                            result.kind.clone(),
                            now_ms(),
                        )
                        .await;
                    run_demand_actions(server, sfu, producer_id, od_actions).await;
                    Some(SignalingMessage::Consumed {
                        room_id: room_id.clone(),
                        consumer_id: result.consumer_id,
                        producer_id: result.producer_id,
                        kind: result.kind,
                        rtp_parameters: result.rtp_parameters_json,
                    })
                }
                Err(e) => Some(SignalingMessage::Error {
                    code: 5000,
                    message: format!("Consumer creation failed: {e}"),
                }),
            }
        }
        SignalingMessage::CreateDataProducer {
            room_id,
            peer_id: msg_peer_id,
            transport_direction,
            label,
            protocol,
            sctp_stream_parameters,
            transport_id,
        } => {
            // PIT-65: use the message peer_id (each web page has a unique sfuPeerId), consistent with produce/consume
            let sfu_peer_id = msg_peer_id.as_str();
            tracing::info!(
                "SFU: CreateDataProducer room={} label={} dir={:?}",
                room_id,
                label,
                transport_direction
            );
            if !matches!(transport_direction, mediaservo_common::protocol::TransportDirection::Send)
            {
                return Some(SignalingMessage::Error {
                    code: 4000,
                    message: "CreateDataProducer requires send transport".into(),
                });
            }
            // G3 gate: the same matrix as produce -- vehicles auto-allowed (their own DC); accounts denied by default; legacy allowed.
            // P1 fix (the true F8 landing point): after the all-SFU decision (D 2026-08-25, rooms uniformly DeviceStream) the
            // SDP-relay can_control gate is unreachable -- the control DC creation point = this message. Account control exemption:
            // operator/admin (can_control) may create the control DataProducer; viewer/dispatcher get an explicit
            // 4012 + audit (the D273 terminal red card, visible instead of silent).
            if let Err(reason) = identity.can_produce(room_id) {
                // S0 tightening: role present + dialect >= PROTOCOL_MIN_CONTROL_DC to pass (the I5 first user).
                if identity.can_control()
                    && negotiated >= mediaservo_common::protocol::PROTOCOL_MIN_CONTROL_DC
                {
                    tracing::info!(
                        "CreateDataProducer: account control DC passed the role gate (peer={peer_id}, room={room_id}, label={label})"
                    );
                } else {
                    let mut detail =
                        format!("control_denied: {reason} (peer={peer_id}, room={room_id})");
                    if identity.can_control() {
                        // role has permission, dialect below v2 -- distinct wording so troubleshooting old endpoints is unambiguous.
                        detail = format!(
                            "control_denied: requires_protocol>={} negotiated={negotiated} (peer={peer_id}, room={room_id})",
                            mediaservo_common::protocol::PROTOCOL_MIN_CONTROL_DC
                        );
                    }
                    tracing::warn!("CreateDataProducer denied: {detail}");
                    audit::log_event(AuditEvent::AuthorizationDenied {
                        action: "control_dc".into(),
                        peer_id: peer_id.to_string(),
                        detail: detail.clone(),
                    });
                    return Some(SignalingMessage::Error { code: 4012, message: detail });
                }
            }
            match sfu
                .create_data_producer(
                    room_id,
                    sfu_peer_id,
                    label,
                    protocol,
                    sctp_stream_parameters.clone(),
                    transport_id.as_deref(),
                )
                .await
            {
                Ok(result) => {
                    // G3: a vehicle data producer registers its owning device (consume_data authorization defense-in-depth,
                    // the same id space as media producers -- UUIDs are unique, no collision).
                    // S4': device absent (a cockpit account session) falls to the `session:<ws-id>` fallback key --
                    // disconnect cleanup reclaims in the same space (the old version only warned = cockpit dp disconnects were never reclaimed =
                    // the monotonic `found N data producers` leak and the `StreamId reserved` ceiling root cause).
                    let owner = server
                        .device_id_of(peer_id)
                        .unwrap_or_else(|| format!("session:{peer_id}"));
                    server.producer_owners.insert(result.data_producer_id.clone(), owner);
                    // Broadcast NewDataProducer to all peers in room (late-joiner sync)
                    let broadcast = SignalingMessage::NewDataProducer {
                        room_id: room_id.clone(),
                        data_producer_id: result.data_producer_id.clone(),
                        peer_id: peer_id.to_string(),
                        label: label.clone(),
                        protocol: protocol.clone(),
                    };
                    let _ = server
                        .get_or_create_channel(room_id)
                        .send(serde_json::to_string(&broadcast).unwrap());
                    tracing::info!(
                        "SFU: broadcast NewDataProducer (label={}) for peer {} in room {}",
                        label,
                        peer_id,
                        room_id
                    );
                    Some(SignalingMessage::DataProducerCreated {
                        room_id: room_id.clone(),
                        data_producer_id: result.data_producer_id,
                    })
                }
                Err(e) => {
                    tracing::error!("SFU: DataProducer creation failed: {e}");
                    Some(SignalingMessage::Error {
                        code: 5000,
                        message: format!("DataProducer creation failed: {e}"),
                    })
                }
            }
        }
        SignalingMessage::ConsumeData {
            room_id,
            peer_id: msg_peer_id,
            transport_direction,
            data_producer_id,
            transport_id,
        } => {
            let sfu_peer_id = msg_peer_id.as_str();
            tracing::info!(
                "SFU: ConsumeData room={} data_producer={} dir={:?}",
                room_id,
                data_producer_id,
                transport_direction
            );
            if !matches!(transport_direction, mediaservo_common::protocol::TransportDirection::Recv)
            {
                return Some(SignalingMessage::Error {
                    code: 4000,
                    message: "ConsumeData requires recv transport".into(),
                });
            }
            // G3 gate: the same matrix as consume -- accounts may only consume data producers of devices on vehicles they are authorized for.
            let producer_owner = server.producer_owners.get(data_producer_id).map(|v| v.clone());
            if let Err(reason) = identity.can_consume(producer_owner.as_deref()) {
                let detail = format!("{reason} (peer={peer_id}, room={room_id})");
                tracing::warn!("ConsumeData denied: {detail}");
                audit::log_event(AuditEvent::AuthorizationDenied {
                    action: "consume_data".into(),
                    peer_id: peer_id.to_string(),
                    detail: detail.clone(),
                });
                return Some(SignalingMessage::Error { code: 4031, message: detail });
            }
            match sfu
                .create_data_consumer(
                    room_id,
                    sfu_peer_id,
                    data_producer_id,
                    transport_id.as_deref(),
                )
                .await
            {
                Ok(result) => Some(SignalingMessage::DataConsumed {
                    room_id: room_id.clone(),
                    data_consumer_id: result.data_consumer_id,
                    data_producer_id: result.data_producer_id,
                    // S2d: the official contract -- the consumer receives forwarded messages via a negotiated DC (id=stream_id).
                    sctp_stream_parameters: result.sctp_stream_parameters,
                    label: result.label,
                    protocol: result.protocol,
                }),
                Err(e) => {
                    tracing::error!("SFU: DataConsumer creation failed: {e}");
                    Some(SignalingMessage::Error {
                        code: 5000,
                        message: format!("DataConsumer creation failed: {e}"),
                    })
                }
            }
        }
        SignalingMessage::SfuStatsRequest { producer_id, consumer_id } => {
            // H2: G3 gate -- when an account queries producer stats, can_consume is checked against the owning device
            // (the same matrix as consume, defense-in-depth); consumer queries/ownerless producers pass (UUIDs are not enumerable).
            let query_id = producer_id.as_ref().or(consumer_id.as_ref());
            let Some(qid) = query_id else {
                return Some(SignalingMessage::Error {
                    code: 4000,
                    message: "SfuStatsRequest requires producer_id or consumer_id".into(),
                });
            };
            let owner = server.producer_owners.get(qid).map(|v| v.clone());
            if let Err(reason) = identity.can_consume(owner.as_deref()) {
                let detail = format!("{reason} (peer={peer_id})");
                tracing::warn!("SfuStatsRequest denied: {detail}");
                audit::log_event(AuditEvent::AuthorizationDenied {
                    action: "sfu_stats".into(),
                    peer_id: peer_id.to_string(),
                    detail: detail.clone(),
                });
                return Some(SignalingMessage::Error { code: 4031, message: detail });
            }
            #[cfg(feature = "sfu-mediasoup")]
            {
                if let Some(pid) = producer_id {
                    match sfu.producer_stats(pid).await {
                        Ok((kind, bytes, packets, score)) => Some(SignalingMessage::SfuStats {
                            producer_id: Some(pid.to_string()),
                            consumer_id: None,
                            kind: Some(kind),
                            byte_count: bytes,
                            packet_count: packets,
                            score,
                        }),
                        Err(e) => Some(SignalingMessage::Error { code: 5000, message: e }),
                    }
                } else if let Some(cid) = consumer_id {
                    match sfu.consumer_stats(cid).await {
                        Ok((kind, bytes, packets, score)) => Some(SignalingMessage::SfuStats {
                            producer_id: None,
                            consumer_id: Some(cid.to_string()),
                            kind: Some(kind),
                            byte_count: bytes,
                            packet_count: packets,
                            score,
                        }),
                        Err(e) => Some(SignalingMessage::Error { code: 5000, message: e }),
                    }
                } else {
                    None
                }
            }
            #[cfg(not(feature = "sfu-mediasoup"))]
            {
                let _ = sfu;
                Some(SignalingMessage::Error {
                    code: 5000,
                    message: "sfu-mediasoup not enabled".into(),
                })
            }
        }
        // F1/T4: the gateway reports a downstream sub-session's death -- precise (room, peer) cleanup + ProducerClosed broadcast.
        // Identity gate: only device sessions (agents) may report; an old server dropping the unknown variant on parse = additive.
        SignalingMessage::DownstreamGone { peer_id: gone_peer, room_id } => {
            let Some(device) = server.device_id_of(peer_id) else {
                tracing::warn!(
                    "DownstreamGone rejected: session {peer_id} has no device binding (reported key={gone_peer})"
                );
                return None;
            };
            *server.t4_gone_seen.entry(device.clone()).or_insert(0) += 1;
            let closed = sfu.remove_peer_in_room(room_id, gone_peer);
            if closed.is_empty() {
                tracing::info!(
                    "DownstreamGone: {gone_peer} has no SFU entity in room {room_id} (never produced / key drift / already cleaned)"
                );
            } else {
                announce_producers_closed(server, room_id, gone_peer, Some(&device), closed);
            }
            // v5 on-demand: clean producer/consumer mappings for the gone sub-session.
            let pids = server.on_demand.producers_for_publisher(room_id, gone_peer).await;
            for pid in pids {
                cleanup_producer_hub(server, sfu, &pid, "downstream_gone").await;
            }
            None
        }
        // v5 on-demand: host state acknowledgement (owner/generation/mode validated in hub).
        SignalingMessage::PublishState { room_id, producer_id, generation, state, reason } => {
            if negotiated < mediaservo_common::protocol::PROTOCOL_MIN_ON_DEMAND {
                tracing::warn!(
                    "PublishState dropped: negotiated={negotiated} < v5 (peer={peer_id})"
                );
                return None;
            }
            match server
                .on_demand
                .ack_publish_state(
                    peer_id,
                    room_id,
                    producer_id,
                    *generation,
                    *state,
                    reason.clone(),
                    now_ms(),
                )
                .await
            {
                crate::on_demand::AckOutcome::Applied(actions) => {
                    run_demand_actions(server, sfu, producer_id, actions).await;
                    refresh_floor_media_states(server, room_id).await;
                }
                crate::on_demand::AckOutcome::Ignored(why) => {
                    if why == "stale_generation" || why == "always_mode" {
                        tracing::debug!(
                            "PublishState ignored: {why} (producer={producer_id} gen={generation})"
                        );
                    } else {
                        tracing::warn!(
                            "PublishState rejected: {why} (peer={peer_id} producer={producer_id} room={room_id})"
                        );
                    }
                }
            }
            None
        }
        // v5 on-demand: explicit consumer close (owner-validated, idempotent, no error code).
        SignalingMessage::CloseConsumer { room_id, consumer_id } => {
            if negotiated < mediaservo_common::protocol::PROTOCOL_MIN_ON_DEMAND {
                tracing::warn!(
                    "CloseConsumer dropped: negotiated={negotiated} < v5 (peer={peer_id})"
                );
                return None;
            }
            match server.on_demand.close_consumer(peer_id, room_id, consumer_id, now_ms()).await {
                crate::on_demand::CloseConsumerOutcome::Removed(removal) => {
                    finish_consumer_removal(server, sfu, removal, "closed").await;
                }
                crate::on_demand::CloseConsumerOutcome::Ignored(why) => {
                    tracing::warn!(
                        "CloseConsumer ignored: {why} (peer={peer_id} consumer={consumer_id} room={room_id})"
                    );
                }
            }
            None
        }
        // Server->client only: inbound misuse is ignored + debug (never relayed/executed).
        SignalingMessage::PublishDemand { .. } | SignalingMessage::ConsumerClosed { .. } => {
            tracing::debug!("ignoring client-sent server-only v5 message from peer {peer_id}");
            None
        }
        _ => None,
    }
}

/// F1/T4: the unified ProducerClosed announcement chain -- shared by the close global cleanup / device reverse lookup / DownstreamGone
/// three call sites (preventing branch drift). Duties: broadcast each entry (Ok(n)/Err visible, C15) + owners-table sync
/// + the StreamDestroy list event (when device-owned).
///   S4': the remove_* triple manifest -> grouped by room (the unified broadcast chain's reuse shape).
#[allow(dead_code)]
fn group_closed_by_room(
    list: Vec<(String, String, mediaservo_common::protocol::MediaKind)>,
) -> Vec<(String, Vec<(String, mediaservo_common::protocol::MediaKind)>)> {
    let mut acc: std::collections::HashMap<
        String,
        Vec<(String, mediaservo_common::protocol::MediaKind)>,
    > = std::collections::HashMap::new();
    for (room, id, kind) in list {
        acc.entry(room).or_default().push((id, kind));
    }
    acc.into_iter().collect()
}

#[allow(dead_code)]
fn announce_producers_closed(
    server: &SignalingServer,
    room_id: &str,
    reporter_peer: &str,
    device_id: Option<&str>,
    closed: Vec<(String, mediaservo_common::protocol::MediaKind)>,
) {
    if closed.is_empty() {
        return;
    }
    let tx = server.get_or_create_channel(room_id);
    for (producer_id, kind) in closed {
        let msg = SignalingMessage::ProducerClosed {
            room_id: room_id.to_string(),
            peer_id: reporter_peer.to_string(),
            producer_id: producer_id.clone(),
            kind,
            reason: Some("peer_disconnected".into()),
        };
        match serde_json::to_string(&msg)
            .map_err(|e| format!("serialize: {e}"))
            .and_then(|t| tx.send(t).map_err(|e| format!("send: {e}")))
        {
            Ok(n) => tracing::info!("ProducerClosed broadcast: {n} channel receivers"),
            Err(e) => tracing::warn!("ProducerClosed broadcast failed (room {room_id}): {e}"),
        }
        // owners-table sync (prevents ghost registrations -> the next reverse lookup falsely reporting missed).
        if device_id.is_some() {
            server.producer_owners.remove(&producer_id);
        }
    }
    tracing::info!("SFU: broadcast ProducerClosed for peer {reporter_peer} in room {room_id}");
    if let Some(device) = device_id {
        // second-level list refresh: a stream-offline event (the frontend only uses it as a refresh trigger).
        let ev = crate::admin::AdminEvent::StreamDestroy {
            device_id: device.to_string(),
            stream_id: room_id.to_string(),
            timestamp: chrono::Utc::now().to_rfc3339(),
        };
        let _ = server.admin_events.send(serde_json::to_string(&ev).unwrap_or_default());
    }
    // PIT-183 deferred teardown: the registry/owners kept by the gate while consumers hit zero are reclaimed at this
    // all-producers-gone announcement moment (the RoomManager view has already dispersed the room = when the delayed cleanup takes effect; if K2 timing
    // still has consumers in the room, skip and leave it to its leave path's should_teardown -- double insurance, no leak).
    #[cfg(feature = "sfu-mediasoup")]
    // the deferred teardown only makes sense in the SFU posture (the stub has no producer state,
    // cleanup proceeds normally through the leave-path guard above)
    if crate::sfu::should_deferred_cleanup(
        server.room_manager.get_room(room_id).is_none(),
        server.sfu_manager.room_has_producers(room_id),
    ) {
        server.status_registry.remove(room_id);
        server.room_owners.remove(room_id);
        tracing::info!("PIT-183 deferred cleanup done for room {room_id}");
    }
}

/// The broadcast channel for relay messages: `EncoderStatus` routes by the stream sub-room declared inside the message
/// (browser consumers are on `vehicle_test`-style sub-room channels, while device session channels are on the vehicle room),
/// other relay messages keep the session room.
fn relay_target_room(
    server: &SignalingServer,
    text: &str,
    fallback_room: &str,
) -> tokio::sync::broadcast::Sender<String> {
    match serde_json::from_str::<SignalingMessage>(text) {
        Ok(SignalingMessage::EncoderStatus { room_id, .. }) => {
            server.get_or_create_channel(&room_id)
        }
        _ => server.get_or_create_channel(fallback_room),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mediaservo_common::protocol::PeerRole;

    /// Test server constructor: under the sfu-mediasoup feature a live SfuManager is required (the G2 side fix of the
    /// `--tests --benches` compile break -- a legacy leftover where the two-arg constructor does not exist with the feature on).
    async fn new_test_server() -> SignalingServer {
        #[cfg(feature = "sfu-mediasoup")]
        {
            let sfu = std::sync::Arc::new(
                crate::sfu::SfuManager::new_with_port(crate::sfu::random_udp_port()).await.unwrap(),
            );
            SignalingServer::new(sfu, 1 << 20, None)
        }
        #[cfg(not(feature = "sfu-mediasoup"))]
        {
            SignalingServer::new(1 << 20, None)
        }
    }

    #[test]
    #[cfg(feature = "sfu-mediasoup")]
    fn consumer_closed_notice_requires_negotiated_v5() {
        assert!(!owner_accepts_v5_notice(None), "disconnected/gone owner must not receive notice");
        assert!(!owner_accepts_v5_notice(Some(4)), "v4 owner must not receive v5 ConsumerClosed");
        assert!(owner_accepts_v5_notice(Some(5)));
        assert!(owner_accepts_v5_notice(Some(9)));
    }

    /// A13 (acceptance port, P6-2): producers in NON-designated rooms are
    /// NEVER floor-gated, even with floor enabled. The pre-P6 code answered
    /// `true` for rooms missing from the designation table — silently blocking
    /// every producer in floor-enabled deployments whose room was not seeded
    /// (caught by this negative; O26/P0 never saw it because their rooms were
    /// all designated).
    #[tokio::test]
    async fn producer_pause_never_gates_non_designated_rooms() {
        let server = new_test_server().await;
        let mut server = server;
        server.floor_enabled = true;
        server.floor_rooms.insert(
            "talk-gate".to_string(),
            std::sync::Arc::new(tokio::sync::Mutex::new(crate::floor::FloorRoom::new(
                "talk-gate",
                mediaservo_common::floor::FloorMode::Exclusive,
                mediaservo_common::floor::FloorLimits::default(),
            ))),
        );
        // designated + non-granted peer = paused (R6 gating works where it should)
        #[cfg(feature = "sfu-mediasoup")]
        assert!(floor_producer_paused(&server, "talk-gate", "peer-1").await);
        // non-designated rooms: NEVER gated, regardless of the id shape
        #[cfg(feature = "sfu-mediasoup")]
        {
            assert!(!floor_producer_paused(&server, "fleet1", "peer-1").await);
            assert!(!floor_producer_paused(&server, "audio-legacy", "peer-1").await);
            assert!(!floor_producer_paused(&server, "meet-ops", "peer-1").await);
        }
    }

    #[test]
    fn resume_prune_and_ct_eq() {
        use std::collections::HashMap;
        let mut t: HashMap<(String, String), HeldResume> = HashMap::new();
        for i in 0..35u64 {
            t.insert(
                (format!("dev{i}"), "r".into()),
                HeldResume { peer_id: format!("p{i}"), nonce: "n".into(), negotiated: 3, seq: i },
            );
            prune_resume(&mut t, RESUME_GLOBAL_CAP);
            assert!(t.len() <= RESUME_GLOBAL_CAP);
        }
        // the oldest 0..2 evicted, the newest must be present
        assert!(!t.contains_key(&("dev0".to_string(), "r".to_string())));
        assert!(t.contains_key(&("dev34".to_string(), "r".to_string())));
        assert!(ct_eq(b"abc123", b"abc123"));
        assert!(!ct_eq(b"abc123", b"abc124"));
        assert!(!ct_eq(b"abc", b"abc123"));
    }

    #[test]
    fn pong_budget_matrix() {
        use std::time::Duration;
        let i = Duration::from_secs(5);
        assert!(
            !pong_budget_exceeded(Duration::from_secs(10), i, 2),
            "a 2-silence window is within budget"
        );
        assert!(
            !pong_budget_exceeded(Duration::from_secs(15), i, 2),
            "=15s sits exactly on the budget line (strictly >)"
        );
        assert!(
            pong_budget_exceeded(Duration::from_secs(16), i, 2),
            "16s over budget = synthesize a disconnect"
        );
        assert!(
            pong_budget_exceeded(Duration::from_secs(3), Duration::from_secs(1), 1),
            "1s x 2 budget 3s <"
        );
    }

    #[tokio::test]
    async fn relay_target_room_routes_encoder_status_to_subroom() {
        let server = new_test_server().await;
        let msg = serde_json::to_string(&SignalingMessage::EncoderStatus {
            room_id: "vehicle_test".into(),
            peer_id: "host-1".into(),
            codec: "video/H264".into(),
            encoder_backend: "software".into(),
            encoder_implementation: Some("OpenH264".into()),
            frames_per_second: 30.0,
            frame_width: 1280,
            frame_height: 720,
            avg_encode_ms: Some(3.0),
        })
        .unwrap();
        let mut sub_rx = server.get_or_create_channel("vehicle_test").subscribe();
        let mut whole_rx = server.get_or_create_channel("vehicle").subscribe();
        relay_target_room(&server, &msg, "vehicle").send("es".into()).unwrap();
        assert_eq!(
            sub_rx.try_recv().unwrap(),
            "es",
            "EncoderStatus should land on the sub-room channel declared in the message"
        );
        assert!(whole_rx.try_recv().is_err(), "it must not land on the vehicle channel");
        let sdp = serde_json::to_string(&SignalingMessage::Sdp {
            room_id: "whatever".into(),
            target: None,
            sdp: "s".into(),
        })
        .unwrap();
        relay_target_room(&server, &sdp, "vehicle").send("sdp".into()).unwrap();
        assert_eq!(
            whole_rx.try_recv().unwrap(),
            "sdp",
            "non-EncoderStatus keeps the fallback room"
        );
    }

    #[tokio::test]
    async fn push_config_delivers_to_room_host() {
        let server = new_test_server().await;
        server.room_manager.join_room("vehicle-1", "veh-peer", &PeerRole::Host).expect("join host");
        // room channel subscriber (the receiving end simulating a vehicle session's connection)
        let tx = server.get_or_create_channel("vehicle-1");
        let mut rx = tx.subscribe();

        server
            .push_config("vehicle-1", "[[cameras]]\nid = \"cam0\"\n", 7, Some("ops-admin".into()))
            .expect("push");
        let text = rx.try_recv().expect("the channel should hold a ConfigPush");
        match serde_json::from_str::<SignalingMessage>(&text).expect("parse") {
            SignalingMessage::ConfigPush { room_id, target, config, version, actor } => {
                assert_eq!(room_id, "vehicle-1");
                assert_eq!(target, "veh-peer", "target should be the room's host peer");
                assert!(config.contains("cam0"));
                assert_eq!(version, 7);
                assert_eq!(
                    actor.as_deref(),
                    Some("ops-admin"),
                    "the admin actor rides the push (T1b6)"
                );
            }
            other => panic!("expected ConfigPush, got {other:?}"),
        }
    }

    /// I3 review: the StatusReport gate -- Device sessions or the Host role pass; accounts/Legacy non-Host are refused + audited.
    #[test]
    fn status_report_gate_allows_device_and_host_only() {
        use crate::roles::{AccountIdentity, CockpitRole, SessionIdentity};
        let device = SessionIdentity::Device("ms-car1".into());
        let account = SessionIdentity::Account(AccountIdentity {
            username: "u".into(),
            role: CockpitRole::Viewer,
            vehicles: vec![],
        });
        // allowed: device sessions (vehicle side, any role); legacy + the Host role (a PSK vehicle)
        assert_eq!(status_report_denial_reason(&device, &PeerRole::Host), None);
        assert_eq!(status_report_denial_reason(&device, &PeerRole::Remote), None);
        assert_eq!(status_report_denial_reason(&SessionIdentity::Legacy, &PeerRole::Host), None);
        // refused: accounts (cockpits; the Host role is already blocked by the RoomJoin gate -- unreachable); legacy non-Host
        assert!(
            status_report_denial_reason(&account, &PeerRole::Remote).is_some(),
            "accounts are barred from reporting vehicle status (prevents forgery)"
        );
        assert!(status_report_denial_reason(&account, &PeerRole::Consumer).is_some());
        assert!(status_report_denial_reason(&SessionIdentity::Legacy, &PeerRole::Remote).is_some());
    }

    /// I3 review: the refusal path must return 4031 + audit AuthorizationDenied(status_report).
    #[test]
    fn status_report_denial_audits_and_returns_4031() {
        use crate::roles::{AccountIdentity, CockpitRole, SessionIdentity};
        let account = SessionIdentity::Account(AccountIdentity {
            username: "carol".into(),
            role: CockpitRole::Viewer,
            vehicles: vec![],
        });
        let before = audit::recent().len();
        let resp = status_report_denial(&account, &PeerRole::Remote, "peer-x", "vehicle-1")
            .expect("refusal must return an Error response");
        match resp {
            SignalingMessage::Error { code, message } => {
                assert_eq!(code, 4031);
                assert!(message.contains("status reports require"), "{message}");
            }
            other => panic!("expected Error, got {other:?}"),
        }
        let after = audit::recent();
        assert!(
            after.iter().skip(before).any(|e| matches!(
                e,
                AuditEvent::AuthorizationDenied { action, peer_id, .. }
                    if action == "status_report" && peer_id == "peer-x"
            )),
            "refusal must audit AuthorizationDenied(status_report): {after:?}"
        );
        // the allow path: no response, no audit
        let device = SessionIdentity::Device("ms-car1".into());
        assert!(status_report_denial(&device, &PeerRole::Remote, "p", "r").is_none());
    }

    #[tokio::test]
    #[cfg(feature = "sfu-mediasoup")] // handle_sfu_message exists only in the SFU posture (paying down the on-record stub --tests E0425 case)
    async fn push_config_errors_when_room_has_no_host() {
        let server = new_test_server().await;
        let err = server.push_config("empty-room", "cfg", 1, None).unwrap_err();
        assert!(err.contains("has no host"), "a host-less room must error: {err}");
    }

    /// F1/T4: the DownstreamGone identity gate -- a session with no device binding (browser/anonymous) reporting must be refused.
    #[tokio::test]
    #[cfg(feature = "sfu-mediasoup")] // handle_sfu_message exists only in the SFU posture (paying down the on-record stub --tests E0425 case)
    async fn downstream_gone_rejected_without_device_binding() {
        let server = new_test_server().await;
        let (tx, _rx) = tokio::sync::broadcast::channel::<String>(4);
        let resp = handle_sfu_message(
            &SignalingMessage::DownstreamGone {
                peer_id: "host".into(),
                room_id: "vehicle_test1".into(),
            },
            &server,
            &tx,
            "browser-session-1",
            &SessionIdentity::Legacy,
            1,
        )
        .await;
        assert!(resp.is_none());
    }

    /// F1/T4: a device session reporting an unknown room = an idempotent no-op (no panic, no response) -- replay/race safe.
    #[tokio::test]
    #[cfg(feature = "sfu-mediasoup")] // handle_sfu_message exists only in the SFU posture (paying down the on-record stub --tests E0425 case)
    async fn downstream_gone_idempotent_on_unknown_room() {
        let server = new_test_server().await;
        server.device_bindings.insert("agent-1".into(), "dev-x".into());
        let (tx, _rx) = tokio::sync::broadcast::channel::<String>(4);
        for room in ["nope", "also_nope"] {
            let resp = handle_sfu_message(
                &SignalingMessage::DownstreamGone { peer_id: "host".into(), room_id: room.into() },
                &server,
                &tx,
                "agent-1",
                &SessionIdentity::Device("dev-x".into()),
                1,
            )
            .await;
            assert!(resp.is_none(), "unknown room {room} should be silently idempotent");
        }
    }

    /// P2: a granted floor request is delivered through the per-conn registry.
    #[tokio::test]
    async fn floor_request_grants_via_registry() {
        let server = new_test_server().await;
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        server.floor_registry.register(crate::floor::ConnEntry {
            conn_id: "c1".into(),
            room_id: "audio-p0".into(),
            peer_id: "p1".into(),
            negotiated: 4,
            is_account: true,
            tx,
        });
        apply_floor_event(
            &server,
            "audio-p0",
            "c1",
            FloorEvent::Request { peer: "p1".into(), priority: 0, preempt: false },
        )
        .await;
        let msg = rx.try_recv().expect("grant delivered");
        assert!(msg.contains("\"type\":\"floor_granted\""), "wire: {msg}");
        assert!(msg.contains("p1"));
    }

    /// §3.5: the designation set is the talk registry — undesignated rooms fail the gate (default OFF).
    #[tokio::test]
    async fn floor_gate_denies_undesignated_rooms() {
        let server = new_test_server().await;
        assert!(!floor_room_designated(&server, "fleet1"));
        assert!(!floor_room_designated(&server, "audio-p0"));
        server.floor_rooms.insert(
            "talk-car1".to_string(),
            Arc::new(tokio::sync::Mutex::new(crate::floor::FloorRoom::new(
                "talk-car1".to_string(),
                mediaservo_common::floor::FloorMode::Exclusive,
                mediaservo_common::floor::FloorLimits::default(),
            ))),
        );
        assert!(floor_room_designated(&server, "talk-car1"));
    }

    #[test]
    fn floor_room_list_parses_trims_and_drops_empties() {
        assert_eq!(
            parse_floor_room_list("a, b ,,c"),
            vec!["a".to_string(), "b".to_string(), "c".to_string()]
        );
        assert!(parse_floor_room_list("").is_empty());
        assert!(parse_floor_room_list(" , ").is_empty());
    }

    /// §3.5 entry rule: omitted -> role default; within ceiling -> passthrough; above -> Err.
    #[test]
    fn floor_request_priority_entry_rules() {
        assert_eq!(floor_request_priority(None, (100, 100)), Ok(100));
        assert_eq!(floor_request_priority(Some(50), (50, 50)), Ok(50));
        assert_eq!(floor_request_priority(Some(10), (50, 50)), Ok(10));
        assert_eq!(floor_request_priority(Some(51), (50, 50)), Err(51));
    }

    /// §3.2 rate guard: fresh window, accumulating window, saturated window, expired window.
    #[test]
    fn floor_rate_check_windows() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        assert_eq!(floor_rate_check(None, 30, now), Some((now, 1)));
        assert_eq!(floor_rate_check(Some((now, 1)), 30, now), Some((now, 2)));
        assert_eq!(floor_rate_check(Some((now, 30)), 30, now), None, "saturated");
        let old = now - Duration::from_secs(61);
        assert_eq!(
            floor_rate_check(Some((old, u32::MAX)), 30, now),
            Some((now, 1)),
            "window expired -> fresh budget"
        );
    }

    /// D12/D16: the dispatch scope carries the pending queue; field scopes never
    /// see it (the `queue` key is omitted from the snapshot payload entirely).
    #[tokio::test]
    async fn floor_snapshot_scopes_queue_by_role() {
        let server = new_test_server().await;
        apply_floor_event(
            &server,
            "talk-car1",
            "timer",
            FloorEvent::Request { peer: "a".into(), priority: 0, preempt: false },
        )
        .await;
        apply_floor_event(
            &server,
            "talk-car1",
            "timer",
            FloorEvent::Request { peer: "b".into(), priority: 0, preempt: false },
        )
        .await;
        let dispatch =
            floor_snapshot_msg(&server, "talk-car1", Some(CockpitRole::Dispatcher)).await;
        let field = floor_snapshot_msg(&server, "talk-car1", Some(CockpitRole::Viewer)).await;
        let d = serde_json::to_value(&dispatch).unwrap();
        assert_eq!(
            d["snapshot"]["queue"].as_array().map(Vec::len),
            Some(1),
            "dispatch sees the queue: {d}"
        );
        let f = serde_json::to_value(&field).unwrap();
        assert!(f["snapshot"].get("queue").is_none(), "field must not see the queue: {f}");
        assert_eq!(f["snapshot"]["mode"], d["snapshot"]["mode"], "mode is common");
    }
}
