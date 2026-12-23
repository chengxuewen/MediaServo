//! Structured audit logging for security-relevant server events.
//!
//! All audit events are emitted as structured JSON via `tracing` so they
//! flow into the same observability pipeline as operational logs.
//!
//! Event types:
//! - `RoomCreate` / `RoomDestroy` — room lifecycle
//! - `PeerJoin` / `PeerLeave` — peer lifecycle within a room
//! - `AuthSuccess` / `AuthFailure` — authentication outcomes
//! - `DeviceOnline` / `DeviceOffline` — device lifecycle
//! - `StreamCreate` / `StreamDestroy` — stream lifecycle
//! - `ConsumerJoin` / `ConsumerLeave` — stream consumer lifecycle

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{
    Arc, OnceLock,
    mpsc::{SyncSender, sync_channel},
};

/// Bounded audit bus bypass counters (ruling 3/A).
#[derive(Debug, Default)]
pub struct AuditBusStats {
    pub queued: AtomicU64,
    pub dropped: AtomicU64,
    pub published: AtomicU64,
    pub publish_failures: AtomicU64,
}

struct AuditBus {
    tx: SyncSender<String>,
    stats: Arc<AuditBusStats>,
}

static AUDIT_BUS: OnceLock<AuditBus> = OnceLock::new();

/// Install the non-blocking audit bus publisher (telemetry/server/audit).
/// Safe to call once; returns false if already installed.
pub fn install_bus(bus: Arc<mediaservo_link::FrameBus>, topic: &str, capacity: usize) -> bool {
    let cap = capacity.max(1);
    let (tx, rx) = sync_channel::<String>(cap);
    let stats = Arc::new(AuditBusStats::default());
    let stats_thread = Arc::clone(&stats);
    let topic = mediaservo_link::FrameTopic::new(topic.to_string());
    let started = std::time::Instant::now();
    let spawned = std::thread::Builder::new().name("audit-bus-publisher".into()).spawn(move || {
        let mut seq = 0u64;
        while let Ok(first) = rx.recv() {
            let mut batch = vec![first];
            while batch.len() < 64 {
                match rx.try_recv() {
                    Ok(v) => batch.push(v),
                    Err(_) => break,
                }
            }
            for payload in batch {
                let meta = mediaservo_link::FrameMeta {
                    seq,
                    format: mediaservo_link::FrameMeta::FORMAT_JSON,
                    ts_mono_ns: started.elapsed().as_nanos() as u64,
                    ..Default::default()
                };
                seq = seq.wrapping_add(1);
                if bus.publish(&topic, payload.as_bytes(), &meta).is_ok() {
                    stats_thread.published.fetch_add(1, Ordering::Relaxed);
                } else {
                    stats_thread.publish_failures.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    });
    if spawned.is_err() {
        return false;
    }
    AUDIT_BUS.set(AuditBus { tx, stats }).is_ok()
}

pub fn bus_stats() -> Option<&'static AuditBusStats> {
    AUDIT_BUS.get().map(|b| b.stats.as_ref())
}

fn try_enqueue(tx: &SyncSender<String>, stats: &AuditBusStats, payload: String) -> bool {
    match tx.try_send(payload) {
        Ok(()) => {
            stats.queued.fetch_add(1, Ordering::Relaxed);
            true
        }
        Err(_) => {
            stats.dropped.fetch_add(1, Ordering::Relaxed);
            false
        }
    }
}

fn enqueue_audit(payload: String) {
    if let Some(b) = AUDIT_BUS.get() {
        let _ = try_enqueue(&b.tx, &b.stats, payload);
    }
}

/// Audit event variants covering all security-relevant server operations.
/// SB-5: Serialize (tagged `kind`, snake_case) feeds the /api/admin/audit face.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AuditEvent {
    /// S4/a4: cockpit emergency-stop WS audit copy (the DC fast path bypasses the server; this copy is best-effort).
    EstopAudit { room_id: String, seq: u64, cmd: String, sig_present: bool },
    /// A new room was created.
    RoomCreate { room_id: String },
    /// A room was destroyed (last peer left).
    RoomDestroy { room_id: String },
    /// A peer joined a room.
    PeerJoin { peer_id: String, room_id: String, role: String },
    /// A peer left a room.
    PeerLeave { peer_id: String, room_id: String },
    /// Authentication succeeded (PSK/JWT/device). device_id is set only on the device-auth path (G2).
    AuthSuccess { peer_id: String, device_id: Option<String> },
    /// PSK authentication failed.
    AuthFailure { peer_id: String, reason: String },
    /// A device came online.
    DeviceOnline { device_id: String },
    /// A device went offline.
    DeviceOffline { device_id: String },
    /// A media stream was created.
    StreamCreate { stream_id: String, device_id: String },
    /// A media stream was destroyed.
    StreamDestroy { stream_id: String },
    /// A peer started consuming a stream.
    ConsumerJoin { stream_id: String, peer_id: String },
    /// A peer stopped consuming a stream.
    ConsumerLeave { stream_id: String, peer_id: String },
    /// G3 emergency-stop strong audit (D-H11) -- who/when/which vehicle/what command.
    /// when = log timestamp (injected by tracing); vehicle = target vehicle device_id (room owner vehicle).
    EmergencyCommand { username: String, role: String, vehicle: String, command: String },
    /// Admin-plane device registration (unified-device-admin) -- actor = admin account.
    DeviceRegistered { device_id: String, actor: String },
    /// Admin-plane device revocation (unified-device-admin).
    DeviceRevoked { device_id: String, actor: String },
    /// Admin-plane API-key registration (accountless-client-auth T1) -- stores key_id only; the secret never enters the event.
    ApiKeyRegistered { key_id: String, actor: String },
    /// Admin-plane API-key revocation (subsequent exchange gets 401; issued JWTs die naturally at exp).
    ApiKeyRevoked { key_id: String, actor: String },
    /// Admin-plane account creation (unified-device-admin) -- actor = admin account.
    AccountCreated { username: String, actor: String, role: String },
    /// Admin-plane account update (unified-device-admin).
    AccountUpdated { username: String, actor: String },
    /// Admin-plane account deletion (unified-device-admin).
    AccountDeleted { username: String, actor: String },
    /// Admin-plane active session revocation (single session or all sessions of an account).
    AccountSessionsRevoked { username: String, actor: String, detail: String },
    /// G3 authorization denial (C15: every denial must be logged + audited).
    /// action: room_join|consume|produce|config_push|emergency.
    AuthorizationDenied { action: String, peer_id: String, detail: String },
    /// Floor-control mutation (P2): one line per grant/deny/preempt/release/mute/force-release/mode/timeout.
    FloorAction {
        action: String,
        actor: String,
        target: Option<String>,
        room_id: String,
        detail: String,
    },
    /// Admin-plane managed-room config mutation (P4-3, O20/RM12-C): one line per create/update/remove of a rooms.yaml entry.
    RoomConfigChanged { action: String, room_id: String, actor: String, detail: String },
    /// T9 evidence retention (K5/K14/7.3): a clip was declared (explicit consent).
    EvidenceRetain { evidence_id: String, room_id: String, actor: String, size: u64 },
    /// T9: a retained clip was downloaded for review.
    EvidenceDownload { evidence_id: String, actor: String },
    /// T9: consent withdrawn / manual delete (irreversible clear).
    EvidenceWithdraw { evidence_id: String, actor: String },
    /// T9: the retention sweeper purged an expired clip (K14=B).
    EvidencePurge { evidence_id: String, room_id: String },
    /// Phase S: capture-window control open/close/reject audit.
    DiagCaptureWindow { action: String, detail: String },
    /// Phase S: diagnostics/bundle download success audit.
    DiagnosticsDownload { actor: String, jti: String, item: String, artifact_kind: String },
    /// Phase S: diagnostics download denial audit (role denial / invalid ticket with identity).
    DiagnosticsDenied { actor: String, jti: String, item: String, reason: String },
    /// M2 enrollment token lifecycle (plaintext token never recorded).
    EnrollmentTokenIssued { prefix: String, actor: String },
    EnrollmentTokenUsed { prefix: String, device_id: String },
    EnrollmentTokenRevoked { prefix: String, actor: String },
    DeviceUpdated { device_id: String, actor: String },
    DeviceRestored { device_id: String, actor: String },
    DeviceKeyReset { device_id: String, actor: String },
    /// Break-glass login succeeded (M4 / AU-D17): reason + carrier recorded, secret never logged.
    BreakGlassUsed { username: String, carrier: String, reason: String, peer: String },
    /// Break-glass login denied (non-break-glass account, wrong/expired/replayed carrier, bad reason).
    BreakGlassDenied { username: String, reason: String },
    /// Out-of-band break-glass alert delivery failed after retries for one sink.
    BreakGlassAlertFailed { sink: String, detail: String },
}

/// Emit an audit event as a structured `tracing` info-level log.
///
/// The `audit.event` field is used as the JSON key for downstream filtering
/// (e.g., log aggregation, SIEM ingestion).
pub fn log_event(event: AuditEvent) {
    if let Ok(json) = serde_json::to_string(&event) {
        enqueue_audit(json.clone());
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Err(e) = persist_event(ts, &json) {
            tracing::error!(audit.persist_error = %e, "audit persistence failed");
        }
    } else {
        tracing::error!("audit event serialization failed");
    }
    // Bounded ring buffer (ops/tests read recent events; tracing logs remain the main channel)
    {
        let mut ring = recent_sink().lock().unwrap_or_else(|e| e.into_inner());
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        ring.push_back((ts, event.clone()));
        while ring.len() > AUDIT_RING_CAP {
            ring.pop_front();
        }
    }
    match event {
        AuditEvent::DiagnosticsDownload { actor, jti, item, artifact_kind } => {
            tracing::info!(audit.event = "diagnostics_download", actor = %actor, jti = %jti, item = %item, artifact_kind = %artifact_kind, "diagnostics download");
        }
        AuditEvent::DiagnosticsDenied { actor, jti, item, reason } => {
            tracing::warn!(audit.event = "diagnostics_denied", actor = %actor, jti = %jti, item = %item, reason = %reason, "diagnostics download denied");
        }
        AuditEvent::AccountSessionsRevoked { username, actor, detail } => {
            tracing::warn!(audit.event = "account_sessions_revoked", username = %username, actor = %actor, detail = %detail, "Account sessions revoked");
        }
        AuditEvent::EnrollmentTokenIssued { prefix, actor } => {
            tracing::info!(audit.event = "enrollment_token_issued", prefix = %prefix, actor = %actor, "Enrollment token issued");
        }
        AuditEvent::EnrollmentTokenUsed { prefix, device_id } => {
            tracing::info!(audit.event = "enrollment_token_used", prefix = %prefix, device_id = %device_id, "Enrollment token used");
        }
        AuditEvent::EnrollmentTokenRevoked { prefix, actor } => {
            tracing::warn!(audit.event = "enrollment_token_revoked", prefix = %prefix, actor = %actor, "Enrollment token revoked");
        }
        AuditEvent::DeviceUpdated { device_id, actor } => {
            tracing::info!(audit.event = "device_updated", device_id = %device_id, actor = %actor, "Device metadata updated");
        }
        AuditEvent::DeviceRestored { device_id, actor } => {
            tracing::warn!(audit.event = "device_restored", device_id = %device_id, actor = %actor, "Device restored from tombstone");
        }
        AuditEvent::DeviceKeyReset { device_id, actor } => {
            tracing::warn!(audit.event = "device_key_reset", device_id = %device_id, actor = %actor, "Device key reset (awaiting re-enroll)");
        }
        AuditEvent::DiagCaptureWindow { action, detail } => {
            tracing::warn!(audit.event = "diag_capture_window", action = %action, detail = %detail, "diag capture window event");
        }
        AuditEvent::EstopAudit { room_id, seq, cmd, sig_present } => {
            tracing::warn!(
                audit.event = "estop_audit",
                room_id = %room_id,
                seq,
                cmd = %cmd,
                sig_present,
                "WS audit copy: cockpit e-stop"
            );
        }
        AuditEvent::RoomCreate { room_id } => {
            tracing::info!(
                audit.event = "room_create",
                room_id = %room_id,
                "Room created"
            );
        }
        AuditEvent::RoomConfigChanged { action, room_id, actor, detail } => {
            tracing::info!(
                audit.event = "room_config_changed",
                action = %action,
                room_id = %room_id,
                actor = %actor,
                detail = %detail,
                "Managed-room config mutated (rooms.yaml)"
            );
        }
        AuditEvent::EvidenceRetain { evidence_id, room_id, actor, size } => {
            tracing::info!(
                audit.event = "evidence_retain",
                evidence_id = %evidence_id,
                room_id = %room_id,
                actor = %actor,
                size,
                "Evidence clip retained (7d TTL, consent recorded)"
            );
        }
        AuditEvent::EvidenceDownload { evidence_id, actor } => {
            tracing::info!(
                audit.event = "evidence_download",
                evidence_id = %evidence_id,
                actor = %actor,
                "Evidence clip downloaded"
            );
        }
        AuditEvent::EvidenceWithdraw { evidence_id, actor } => {
            tracing::warn!(
                audit.event = "evidence_withdraw",
                evidence_id = %evidence_id,
                actor = %actor,
                "Evidence clip withdrawn (irreversible clear)"
            );
        }
        AuditEvent::EvidencePurge { evidence_id, room_id } => {
            tracing::info!(
                audit.event = "evidence_purge",
                evidence_id = %evidence_id,
                room_id = %room_id,
                "Evidence clip purged by TTL sweeper"
            );
        }
        AuditEvent::RoomDestroy { room_id } => {
            tracing::info!(
                audit.event = "room_destroy",
                room_id = %room_id,
                "Room destroyed"
            );
        }
        AuditEvent::PeerJoin { peer_id, room_id, role } => {
            tracing::info!(
                audit.event = "peer_join",
                peer_id = %peer_id,
                room_id = %room_id,
                role = %role,
                "Peer joined room"
            );
        }
        AuditEvent::PeerLeave { peer_id, room_id } => {
            tracing::info!(
                audit.event = "peer_leave",
                peer_id = %peer_id,
                room_id = %room_id,
                "Peer left room"
            );
        }
        AuditEvent::AuthSuccess { peer_id, device_id } => {
            tracing::info!(
                audit.event = "auth_success",
                peer_id = %peer_id,
                device_id = device_id.as_deref().unwrap_or("-"),
                "Authentication succeeded"
            );
        }
        AuditEvent::AuthFailure { peer_id, reason } => {
            tracing::warn!(
                audit.event = "auth_failure",
                peer_id = %peer_id,
                reason = %reason,
                "Authentication failed"
            );
        }
        AuditEvent::DeviceOnline { device_id } => {
            tracing::info!(
                audit.event = "device_online",
                device_id = %device_id,
                "Device came online"
            );
        }
        AuditEvent::DeviceOffline { device_id } => {
            tracing::info!(
                audit.event = "device_offline",
                device_id = %device_id,
                "Device went offline"
            );
        }
        AuditEvent::StreamCreate { stream_id, device_id } => {
            tracing::info!(
                audit.event = "stream_create",
                stream_id = %stream_id,
                device_id = %device_id,
                "Stream created"
            );
        }
        AuditEvent::StreamDestroy { stream_id } => {
            tracing::info!(
                audit.event = "stream_destroy",
                stream_id = %stream_id,
                "Stream destroyed"
            );
        }
        AuditEvent::ConsumerJoin { stream_id, peer_id } => {
            tracing::info!(
                audit.event = "consumer_join",
                stream_id = %stream_id,
                peer_id = %peer_id,
                "Consumer joined stream"
            );
        }
        AuditEvent::ConsumerLeave { stream_id, peer_id } => {
            tracing::info!(
                audit.event = "consumer_leave",
                stream_id = %stream_id,
                peer_id = %peer_id,
                "Consumer left stream"
            );
        }
        AuditEvent::EmergencyCommand { username, role, vehicle, command } => {
            tracing::info!(
                audit.event = "emergency_command",
                username = %username,
                role = %role,
                vehicle = %vehicle,
                command = %command,
                "Emergency command (strong audit)"
            );
        }
        AuditEvent::AuthorizationDenied { action, peer_id, detail } => {
            tracing::warn!(
                audit.event = "authorization_denied",
                action = %action,
                peer_id = %peer_id,
                detail = %detail,
                "Authorization denied"
            );
        }
        AuditEvent::DeviceRegistered { device_id, actor } => {
            tracing::info!(
                audit.event = "device_registered",
                device_id = %device_id,
                actor = %actor,
                "Device registered by admin"
            );
        }
        AuditEvent::DeviceRevoked { device_id, actor } => {
            tracing::warn!(
                audit.event = "device_revoked",
                device_id = %device_id,
                actor = %actor,
                "Device revoked by admin"
            );
        }
        AuditEvent::ApiKeyRegistered { key_id, actor } => {
            tracing::info!(
                audit.event = "api_key_registered",
                key_id = %key_id,
                actor = %actor,
                "API key registered by admin"
            );
        }
        AuditEvent::ApiKeyRevoked { key_id, actor } => {
            tracing::warn!(
                audit.event = "api_key_revoked",
                key_id = %key_id,
                actor = %actor,
                "API key revoked by admin"
            );
        }
        AuditEvent::AccountCreated { username, actor, role } => {
            tracing::info!(
                audit.event = "account_created",
                username = %username,
                actor = %actor,
                role = %role,
                "Account created by admin"
            );
        }
        AuditEvent::AccountUpdated { username, actor } => {
            tracing::info!(
                audit.event = "account_updated",
                username = %username,
                actor = %actor,
                "Account updated by admin"
            );
        }
        AuditEvent::AccountDeleted { username, actor } => {
            tracing::warn!(
                audit.event = "account_deleted",
                username = %username,
                actor = %actor,
                "Account deleted by admin"
            );
        }
        AuditEvent::BreakGlassUsed { username, carrier, reason, peer } => {
            tracing::warn!(
                audit.event = "break_glass_used",
                username = %username,
                carrier = %carrier,
                reason = %reason,
                peer = %peer,
                "Break-glass login used"
            );
        }
        AuditEvent::BreakGlassDenied { username, reason } => {
            tracing::warn!(
                audit.event = "break_glass_denied",
                username = %username,
                reason = %reason,
                "Break-glass login denied"
            );
        }
        AuditEvent::BreakGlassAlertFailed { sink, detail } => {
            tracing::error!(
                audit.event = "break_glass_alert_failed",
                sink = %sink,
                detail = %detail,
                "Break-glass alert delivery failed"
            );
        }
        AuditEvent::FloorAction { action, actor, target, room_id, detail } => {
            tracing::info!(
                audit.event = "floor_action",
                action = %action,
                actor = %actor,
                target = target.as_deref().unwrap_or("-"),
                room_id = %room_id,
                detail = %detail,
                "Floor action"
            );
        }
    }
}

// -- Bounded audit ring buffer (ops/tests read recent events) --------------------------------
// ponytail: in-memory ring of 256 entries covers recent events; long-term retention goes through the tracing log pipeline (SIEM).

const AUDIT_RING_CAP: usize = 256;

type AuditRing = std::collections::VecDeque<(u64, AuditEvent)>;

fn recent_sink() -> &'static std::sync::Mutex<AuditRing> {
    static RECENT: std::sync::OnceLock<std::sync::Mutex<AuditRing>> = std::sync::OnceLock::new();
    RECENT.get_or_init(|| std::sync::Mutex::new(std::collections::VecDeque::new()))
}

/// Recent audit events (bounded ring, newest at the tail; used by tests and ops queries).
pub fn recent() -> Vec<AuditEvent> {
    recent_with_ts().into_iter().map(|(_, ev)| ev).collect()
}

/// SB-5 (B6 face): recent events with their unix-second timestamps.
pub fn recent_with_ts() -> Vec<(u64, AuditEvent)> {
    recent_sink().lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
}

/// Clear the ring buffer (test isolation -- each test asserts on new events).
pub fn clear_recent() {
    recent_sink().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

// -- Persistent append-only audit log (M1; MA9) ---------------------------------------------
//
// JSON-lines file 0600 + directory 0700, monotonic seq + cross-rotation SHA-256 hash chain,
// optional HMAC checkpoint outside the rotating files, rotation cap + retention.

use sha2::{Digest, Sha256};

const AUDIT_ROTATE_BYTES: u64 = 8 * 1024 * 1024;
const AUDIT_KEEP_ROTATED: usize = 7;

#[derive(Debug)]
struct PersistentAudit {
    path: std::path::PathBuf,
    checkpoint_path: Option<std::path::PathBuf>,
    key: Option<Vec<u8>>,
    seq: u64,
    prev_hash: String,
    since_checkpoint: u32,
    checkpoint_error: Option<String>,
    max_bytes: u64,
}

static PERSISTENT: OnceLock<std::sync::Mutex<Option<PersistentAudit>>> = OnceLock::new();

fn persistent_cell() -> &'static std::sync::Mutex<Option<PersistentAudit>> {
    PERSISTENT.get_or_init(|| std::sync::Mutex::new(None))
}

fn hash_line(prev: &str, event_json: &str) -> String {
    let mut h = Sha256::new();
    h.update(prev.as_bytes());
    h.update(b"|");
    h.update(event_json.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn hmac_hex(key: &[u8], msg: &str) -> String {
    use hmac::{Hmac, Mac};
    type HmacSha256 = Hmac<Sha256>;
    let mut mac = HmacSha256::new_from_slice(key).expect("hmac accepts any key length");
    mac.update(msg.as_bytes());
    mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect()
}

fn read_lines_sorted(path: &std::path::Path) -> Vec<String> {
    let mut files = Vec::new();
    for i in (1..=AUDIT_KEEP_ROTATED).rev() {
        let p = std::path::PathBuf::from(format!("{}.{i}", path.display()));
        if p.exists() {
            files.push(p);
        }
    }
    if path.exists() {
        files.push(path.to_path_buf());
    }
    let mut out = Vec::new();
    for f in files {
        if let Ok(text) = std::fs::read_to_string(&f) {
            for line in text.lines() {
                if !line.trim().is_empty() {
                    out.push(line.to_string());
                }
            }
        }
    }
    out
}

fn verify_persisted(path: &std::path::Path) -> Result<(u64, String, Vec<serde_json::Value>), String> {
    let lines = read_lines_sorted(path);
    let mut prev = "genesis".to_string();
    let mut seq = 0u64;
    let mut events = Vec::with_capacity(lines.len());
    for line in lines {
        let v: serde_json::Value =
            serde_json::from_str(&line).map_err(|e| format!("malformed audit line: {e}"))?;
        let line_seq = v.get("seq").and_then(|x| x.as_u64()).unwrap_or(0);
        let line_prev = v.get("prev_hash").and_then(|x| x.as_str()).unwrap_or("");
        let line_hash = v.get("hash").and_then(|x| x.as_str()).unwrap_or("");
        let event_json = v
            .get("event")
            .map(serde_json::to_string)
            .transpose()
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        if line_seq != seq + 1 {
            return Err(format!("audit seq gap: expected {}, got {line_seq}", seq + 1));
        }
        if line_prev != prev {
            return Err(format!("audit hash chain broken at seq {line_seq}"));
        }
        if hash_line(&prev, &event_json) != line_hash {
            return Err(format!("audit line hash mismatch at seq {line_seq}"));
        }
        prev = line_hash.to_string();
        seq = line_seq;
        events.push(v);
    }
    Ok((seq, prev, events))
}

fn write_checkpoint(a: &PersistentAudit) -> Result<(), String> {
    let Some(path) = &a.checkpoint_path else { return Ok(()) };
    let mut obj = serde_json::json!({
        "schema_version": 1,
        "seq": a.seq,
        "hash": a.prev_hash,
    });
    if let Some(key) = &a.key {
        let msg = format!("{}:{}", a.seq, a.prev_hash);
        obj["hmac"] = serde_json::json!(hmac_hex(key, &msg));
    }
    crate::secure_fs::secure_write(path, serde_json::to_vec(&obj).map_err(|e| e.to_string())?.as_slice())
        .map_err(|e| e.to_string())
}

/// Initialize the persistent audit sink. Called once at server startup; tests may call
/// `init_persistent_for_test` with a temp dir without touching global startup code.
pub fn init_persistent(path: impl AsRef<std::path::Path>, key: Option<Vec<u8>>) -> Result<(), String> {
    let path = path.as_ref().to_path_buf();
    if let Some(parent) = path.parent() {
        crate::secure_fs::ensure_private_dir(parent).map_err(|e| e.to_string())?;
    }
    let checkpoint_path = Some(std::path::PathBuf::from(format!("{}.checkpoint", path.display())));
    let mut checkpoint_error = None;
    let (mut seq, mut prev_hash) = match verify_persisted(&path) {
        Ok((seq, hash, _)) => (seq, hash),
        Err(e) => {
            checkpoint_error = Some(format!("audit verification on open: {e}"));
            (0, "genesis".to_string())
        }
    };
    if let Some(cp) = &checkpoint_path
        && cp.exists()
    {
        match std::fs::read_to_string(cp)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        {
            Some(v) => {
                let cp_seq = v.get("seq").and_then(|x| x.as_u64()).unwrap_or(0);
                if cp_seq > 0 && cp_seq > seq {
                    checkpoint_error = Some(format!(
                        "audit checkpoint ahead of log: checkpoint seq {cp_seq} vs log seq {seq}"
                    ));
                }
                if let Some(key) = &key
                    && let Some(expected) = v.get("hmac").and_then(|x| x.as_str())
                {
                    let msg = format!("{cp_seq}:{}", v.get("hash").and_then(|x| x.as_str()).unwrap_or(""));
                    if hmac_hex(key, &msg) != expected {
                        checkpoint_error = Some("audit checkpoint HMAC mismatch".into());
                    }
                }
            }
            None => checkpoint_error = Some("audit checkpoint unreadable".into()),
        }
    }
    if seq == 0 && prev_hash == "genesis" && path.exists()
        && let Ok((s, h, _)) = verify_persisted(&path)
    {
        seq = s;
        prev_hash = h;
    }
    let auditor = PersistentAudit {
        path,
        checkpoint_path,
        key,
        seq,
        prev_hash,
        since_checkpoint: 0,
        checkpoint_error,
        max_bytes: AUDIT_ROTATE_BYTES,
    };
    *persistent_cell().lock().unwrap_or_else(|e| e.into_inner()) = Some(auditor);
    Ok(())
}

pub fn disable_persistent() {
    *persistent_cell().lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn persist_event(ts: u64, event_json: &str) -> Result<(), String> {
    let mut guard = persistent_cell().lock().unwrap_or_else(|e| e.into_inner());
    let Some(a) = guard.as_mut() else { return Ok(()) };
    // rotate by size (rename current to .1, shift up to keep cap)
    if let Ok(meta) = std::fs::metadata(&a.path)
        && meta.len() >= a.max_bytes
    {
        for i in (1..AUDIT_KEEP_ROTATED).rev() {
            let from = std::path::PathBuf::from(format!("{}.{i}", a.path.display()));
            let to = std::path::PathBuf::from(format!("{}.{}", a.path.display(), i + 1));
            if from.exists() {
                let _ = std::fs::rename(from, to);
            }
        }
        let _ = std::fs::rename(&a.path, std::path::PathBuf::from(format!("{}.1", a.path.display())));
    }
    let seq = a.seq + 1;
    let event_val: serde_json::Value =
        serde_json::from_str(event_json).map_err(|e| e.to_string())?;
    let canonical = serde_json::to_string(&event_val).map_err(|e| e.to_string())?;
    let hash = hash_line(&a.prev_hash, &canonical);
    let line = serde_json::json!({
        "seq": seq,
        "ts": ts,
        "prev_hash": a.prev_hash,
        "hash": hash,
        "event": event_val,
    });
    let mut line_bytes = serde_json::to_vec(&line).map_err(|e| e.to_string())?;
    line_bytes.push(b'\n');
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let mut f = opts.open(&a.path).map_err(|e| format!("open audit log: {e}"))?;
    use std::io::Write;
    f.write_all(&line_bytes).map_err(|e| format!("write audit log: {e}"))?;
    f.sync_all().map_err(|e| format!("sync audit log: {e}"))?;
    a.seq = seq;
    a.prev_hash = hash;
    a.since_checkpoint += 1;
    if a.since_checkpoint >= 16 {
        write_checkpoint(a)?;
        a.since_checkpoint = 0;
    }
    Ok(())
}

/// Query persistent audit events (oldest first), with hash-chain verification status.
/// Returns `(events, verification)` where verification is `verified` / `checkpoint unavailable` / error.
pub fn persisted_query(limit: usize, offset: usize, kind: Option<&str>) -> (Vec<serde_json::Value>, String) {
    let guard = persistent_cell().lock().unwrap_or_else(|e| e.into_inner());
    let Some(a) = guard.as_ref() else {
        return (Vec::new(), "not_configured".into());
    };
    let verification = if let Some(err) = &a.checkpoint_error {
        format!("error: {err}")
    } else {
        match verify_persisted(&a.path) {
            Ok((seq, hash, events)) => {
                let _ = hash;
                if let Some(cp) = &a.checkpoint_path {
                    if cp.exists() {
                        let cpv = std::fs::read_to_string(cp)
                            .ok()
                            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
                        let ok = cpv.map(|v| {
                            let cp_seq = v.get("seq").and_then(|x| x.as_u64()).unwrap_or(0);
                            let cp_hash = v.get("hash").and_then(|x| x.as_str()).unwrap_or("");
                            if cp_seq > seq { return false; }
                            events.iter().find(|e| e.get("seq").and_then(|x| x.as_u64()) == Some(cp_seq))
                                .map(|e| e.get("hash").and_then(|x| x.as_str()) == Some(cp_hash))
                                .unwrap_or(cp_seq == 0)
                        }).unwrap_or(false);
                        if ok { "verified".into() } else { "error: checkpoint mismatch".into() }
                    } else {
                        "checkpoint unavailable (log chain verified)".into()
                    }
                } else {
                    "log chain verified (no checkpoint configured)".into()
                }
            }
            Err(e) => format!("error: {e}"),
        }
    };
    let (_, _, mut events) = match verify_persisted(&a.path) {
        Ok(v) => v,
        Err(_) => {
            // still return raw parseable events for display; verification reports the error
            let mut out = Vec::new();
            for line in read_lines_sorted(&a.path) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                    out.push(v);
                }
            }
            (0, String::new(), out)
        }
    };
    if let Some(k) = kind {
        events.retain(|v| v.get("event").and_then(|e| e.get("kind")).and_then(|k| k.as_str()) == Some(k));
    }
    let len = events.len();
    let page = events.into_iter().skip(offset).take(limit).collect::<Vec<_>>();
    let _ = len;
    (page, verification)
}

pub fn persistent_enabled() -> bool {
    persistent_cell().lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Note: the ring buffer is process-global and shared -- parallel tests write to it (login audits etc.).
    // Mechanical assertions use white-box access (lock the deque directly, race-free throughout); log_event assertions use
    // presence filtering (events within the 256 window never get evicted); exact-position assertions are forbidden (parallel races).

    #[test]
    fn recent_ring_records_and_bounds() {
        // White-box: exclusive deque access while holding the lock -- deterministic verification of cap + evict-oldest + keep-newest.
        let mut ring = recent_sink().lock().unwrap_or_else(|e| e.into_inner());
        ring.clear();
        for i in 0..300 {
            ring.push_back((
                i as u64,
                AuditEvent::AuthorizationDenied {
                    action: "test".into(),
                    peer_id: format!("p{i}"),
                    detail: "d".into(),
                },
            ));
            if ring.len() > AUDIT_RING_CAP {
                ring.pop_front();
            }
        }
        assert_eq!(ring.len(), AUDIT_RING_CAP, "ring must be capped");
        assert_eq!(
            ring[0].1,
            AuditEvent::AuthorizationDenied {
                action: "test".into(),
                peer_id: "p44".into(),
                detail: "d".into(),
            },
            "oldest event evicted (300 - 256 = 44)"
        );
        assert_eq!(
            ring.back().map(|e| &e.1),
            Some(&AuditEvent::AuthorizationDenied {
                action: "test".into(),
                peer_id: "p299".into(),
                detail: "d".into(),
            }),
            "newest event kept"
        );
        ring.clear();
    }

    #[test]
    fn persistent_audit_chain_checkpoint_and_tamper() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audit.log");
        init_persistent(&path, Some(b"test-audit-key".to_vec())).unwrap();
        for i in 0..20 {
            log_event(AuditEvent::AuthorizationDenied {
                action: format!("m1-{i}"),
                peer_id: "p".into(),
                detail: "d".into(),
            });
        }
        disable_persistent();
        let (seq, _, events) = verify_persisted(&path).expect("valid chain");
        assert!(seq >= 20, "seq {seq}");
        assert!(events.len() >= 20);
        let mut raw = std::fs::read_to_string(&path).unwrap();
        raw.push_str("{\"seq\":999,\"prev_hash\":\"bad\",\"hash\":\"bad\",\"event\":{}}\n");
        let tampered = dir.path().join("tampered.log");
        std::fs::write(&tampered, raw).unwrap();
        assert!(verify_persisted(&tampered).is_err());
        let cp = std::path::PathBuf::from(format!("{}.checkpoint", path.display()));
        assert!(cp.exists(), "checkpoint written every 16 events");
    }

    #[test]
    fn log_event_appends_to_ring() {
        // log_event's push path (presence assertions -- parallel writes never evict in-window events).
        clear_recent();
        log_event(AuditEvent::AuthorizationDenied {
            action: "log-event-path".into(),
            peer_id: "p".into(),
            detail: "d".into(),
        });
        assert!(
            recent().iter().any(|e| matches!(
                e,
                AuditEvent::AuthorizationDenied { action, peer_id, .. }
                    if action == "log-event-path" && peer_id == "p"
            )),
            "log_event must write into the ring buffer"
        );
    }

    #[test]
    fn emergency_command_event_carries_who_vehicle_command() {
        clear_recent();
        log_event(AuditEvent::EmergencyCommand {
            username: "carol".into(),
            role: "operator".into(),
            vehicle: "ms-car1".into(),
            command: "e-stop".into(),
        });
        assert!(
            recent().iter().any(|e| matches!(
                e,
                AuditEvent::EmergencyCommand {
                    username,
                    role,
                    vehicle,
                    command
                } if username == "carol"
                    && role == "operator"
                    && vehicle == "ms-car1"
                    && command == "e-stop"
            )),
            "emergency-stop audit event must contain who/role/vehicle/command"
        );
    }
}

#[cfg(test)]
mod bus_bypass_tests {
    use super::*;

    #[test]
    fn bounded_queue_drops_and_counts_without_blocking() {
        let (tx, _rx) = sync_channel::<String>(1);
        let stats = AuditBusStats::default();
        assert!(try_enqueue(&tx, &stats, "a".into()));
        // queue full: second push returns immediately + counts drop
        assert!(!try_enqueue(&tx, &stats, "b".into()));
        assert_eq!(stats.queued.load(Ordering::Relaxed), 1);
        assert_eq!(stats.dropped.load(Ordering::Relaxed), 1);
    }
}
