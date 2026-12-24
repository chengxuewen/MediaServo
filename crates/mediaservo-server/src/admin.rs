//! Admin API module — rooms, peers, stats, events management.
//!
//! Protected by JWT Bearer token auth. All endpoints require admin role.

use crate::accounts::AccountRegistry;
use crate::auth_api;
use crate::devices::{DeviceRegError, DeviceRegistry};
use crate::signaling::SignalingServer;
use axum::Router;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{delete, get};
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use mediaservo_common::auth::{JwtAuth, JwtClaims};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::broadcast;

// ── State ───────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct AdminState {
    pub signaling: SignalingServer,
    pub event_tx: broadcast::Sender<String>,
    pub admin_jwt_secret: Option<String>,
    pub listen_host: String,
    pub listen_port: u16,
    pub rate_limit: u32,
    pub room_capacity: usize,
    pub consumer_limit_per_stream: usize,
    /// G3 cockpit account registry (for login auth; empty = no accounts, login always 401).
    pub accounts: Arc<AccountRegistry>,
    /// Device registry (unified-device-admin hot effect on management endpoints; signaling and admin share the same Arc).
    pub device_registry: std::sync::Arc<DeviceRegistry>,
    /// devices.yaml absolute path (for management write-back, assembled in main.rs).
    pub devices_path: String,
    /// accounts.yaml absolute path (for account write-back, assembled in main.rs).
    pub accounts_path: String,
    /// API-key registry (accountless-client-auth T1: exchange issuance and /api/admin/apikeys
    /// management share the same Arc -- same hot-effect discipline as devices; empty = exchange always 401).
    pub api_registry: Arc<crate::apikeys::ApiKeyRegistry>,
    /// api_keys.yaml absolute path (for management write-back, assembled in main.rs).
    pub api_keys_path: String,
    /// exchange issue TTL in seconds (config api_token_ttl_secs, default 43200).
    pub api_token_ttl_secs: u64,
    /// Hardened auth runtime (key set, sessions, CSRF/WS tickets, rate limits, config flags).
    pub auth: Arc<crate::session::AuthRuntime>,
    /// Managed-room config store (P4-3, O20/RM12-C): rooms.yaml CRUD + the resolve-authority sync.
    pub room_config: std::sync::Arc<crate::room_config::RoomConfigStore>,
    /// TURN short-term credential config (P4-5, ADJ-3=A: the auth_middleware
    /// gate as-is — admin/dispatcher; operator/device gates are condition-
    /// registered for public-voice-deploy / P5-native respectively).
    pub turn_secret: String,
    pub turn_uris: String,
    pub turn_ttl_secs: u64,
    /// Config file absolute path (for PSK rotation write-back, assembled in main.rs).
    pub config_path: String,
    #[cfg(feature = "sfu-mediasoup")]
    pub sfu_manager: Arc<crate::sfu::SfuManager>,
}

// ── Events ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AdminEvent {
    DeviceOnline {
        device_id: String,
        timestamp: String,
    },
    DeviceOffline {
        device_id: String,
        timestamp: String,
    },
    StreamCreate {
        device_id: String,
        stream_id: String,
        timestamp: String,
    },
    StreamDestroy {
        device_id: String,
        stream_id: String,
        timestamp: String,
    },
    ConsumerJoin {
        peer_id: String,
        device_id: String,
        stream_id: String,
        timestamp: String,
    },
    ConsumerLeave {
        peer_id: String,
        device_id: String,
        stream_id: String,
        timestamp: String,
    },
    /// P4-2: floor state changed (one per mutation, final truth after the
    /// reconcile cascade). The console refreshes the room's snapshot on receipt
    /// (push < 1 s acceptance); `summary` is a compact one-line state render.
    FloorChanged {
        room_id: String,
        generation: u64,
        summary: String,
    },
}

macro_rules! event_ts {
    () => {
        Utc::now().to_rfc3339()
    };
}

// ── Response types ──────────────────────────────────────────────────────────

#[derive(Serialize)]
struct StatsResponse {
    active_rooms: usize,
    total_peers: usize,
    active_connections: usize,
}

#[derive(Serialize)]
pub(crate) struct ErrorResponse {
    pub(crate) error: String,
}

// ── Router ──────────────────────────────────────────────────────────────────

pub fn admin_router(state: AdminState) -> Router {
    let router = Router::new()
        .route("/api/admin/rooms", get(list_rooms))
        .route("/api/admin/rooms/{id}", get(get_room).delete(remove_room))
        .route("/api/admin/peers/{id}", delete(kick_peer))
        .route("/api/admin/stats", get(stats))
        .route("/api/admin/status", get(list_status))
        .route("/api/admin/diagnostics", get(crate::diagnostics::list_diagnostics))
        .route("/api/admin/diagnostics/status", get(crate::diagnostics::diagnostics_status))
        .route("/api/admin/config", get(server_config))
        .route("/api/admin/config/push", axum::routing::post(push_config))
        .route("/api/admin/devices", get(list_devices).post(register_device))
        .route(
            "/api/admin/devices/:device_id",
            axum::routing::patch(patch_device).delete(revoke_device),
        )
        .route(
            "/api/admin/devices/:device_id/restore",
            axum::routing::post(restore_device),
        )
        .route(
            "/api/admin/devices/:device_id/reset-key",
            axum::routing::post(reset_device_key),
        )
        .route(
            "/api/admin/devices/:device_id/approve",
            axum::routing::post(approve_device_by_id),
        )
        .route(
            "/api/admin/enrollment-tokens",
            get(list_enrollment_tokens).post(issue_enrollment_tokens),
        )
        .route(
            "/api/admin/enrollment-tokens/:prefix",
            delete(revoke_enrollment_token),
        )
        // device-enroll S5.4: manual-mode pending queue (pending=GET list / approve=POST admit).
        // Role gate = the existing auth_middleware (admin full; dispatcher read-only -- POST denied).
        .route("/api/admin/devices/pending", get(list_pending_devices))
        .route("/api/admin/accounts", get(list_accounts).post(create_account))
        .route(
            "/api/admin/accounts/:username",
            axum::routing::put(update_account).delete(delete_account),
        )
        .route(
            "/api/admin/accounts/:username/sessions",
            get(list_account_sessions).delete(revoke_account_sessions),
        )
        .route(
            "/api/admin/accounts/:username/sessions/:jti",
            axum::routing::delete(revoke_account_session),
        )
        // accountless-client-auth T1: API-key management plane (admin full; dispatcher read-only --
        // POST/DELETE denied by the existing auth_middleware, same discipline as devices).
        .route("/api/admin/apikeys", get(list_api_keys).post(register_api_key))
        .route("/api/admin/apikeys/:key_id", delete(revoke_api_key))
        // T9 evidence retention (K5/K14/7.3): declare (dispatch+admin), list /
        // download (GET), withdraw (admin-only via middleware). Raw audio body
        // -- own 3 MB limit over the 2 MB clip cap.
        .route(
            "/api/admin/evidence",
            get(evidence_list)
                .post(evidence_retain)
                .layer(axum::extract::DefaultBodyLimit::max(3 * 1024 * 1024)),
        )
        .route("/api/admin/evidence/:id", get(evidence_download).delete(evidence_withdraw))
        // SB-5 (B6 face): the in-memory security ring as JSON. Read gate = the
        // auth_middleware default (admin + dispatcher GET), matching floor GET.
        // source marker is honest: core-in-memory, NOT persisted (invariant ③
        // append-only persistence is a registered follow-up).
        .route("/api/admin/audit", get(audit_list))
        // Floor REST (P4-1, archived §3.6): GET = admin + dispatcher;
        // mutations = admin-only (auth_middleware denies non-GET for non-admin).
        // axum 0.7 / matchit 0.7 = :param syntax ({param} is axum 0.8+ and would
        // silently match NOTHING as a literal path).
        .route("/api/admin/floor", get(floor_index))
        .route("/api/admin/floor/:room", get(floor_snapshot))
        .route("/api/admin/floor/:room/force-release", axum::routing::post(floor_force_release))
        .route("/api/admin/floor/:room/mute", axum::routing::post(floor_mute))
        .route("/api/admin/floor/:room/mode", axum::routing::post(floor_mode))
        // Managed-room config CRUD (P4-3, O20/RM12-C). NOT /api/admin/rooms:
        // that collection is the RUNTIME room list (pre-P4). GET = admin +
        // dispatcher; POST/PUT/DELETE = admin-only (auth_middleware).
        .route("/api/admin/managed-rooms", get(managed_rooms_list).post(managed_rooms_create))
        .route(
            "/api/admin/managed-rooms/:id",
            get(managed_rooms_get).put(managed_rooms_update).delete(managed_rooms_remove),
        )
        // TURN short-term credentials (P4-5, ADJ-3=A: admin/dispatcher).
        .route("/api/admin/ice-servers", get(ice_servers))
        .route("/api/admin/events", get(ws_events));
    // H3: SFU management endpoints (exist only in the sfu-mediasoup build -- the native build has no SfuManager).
    #[cfg(feature = "sfu-mediasoup")]
    let router = router
        .route("/api/admin/sfu/rooms", get(sfu_rooms))
        .route("/api/admin/sfu/stats", get(sfu_stats));
    router
        .with_state(state.clone())
        // PIT-103 (G2 side fix): the admin API previously had no auth at all (check_auth dead code) --
        // M6: browser REST uses the Cookie session + CSRF, events WS uses Cookie + Origin;
        // SDK/CLI callers keep Authorization: Bearer (no query token).
        .layer(axum::middleware::from_fn_with_state(state, auth_middleware))
}

// -- Login (G3 account system) ---------------------------------------------------------------
// Separate router: the login endpoint itself cannot be intercepted by the auth middleware (it is the credential issuer).

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    /// Explicit client mode: None/"browser" returns Cookie + CSRF (no body token); "sdk"/"cli" returns Bearer.
    #[serde(default)]
    pub client: Option<String>,
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub username: String,
    pub role: String,
    pub expires_in_secs: u64,
}

/// POST /api/auth/login -- validates username/password (accounts.yaml) -> issues a role JWT.
///
/// I3 review: login is a brute-force surface -- attaches a per-bucket rate limit (GlobalKeyExtractor:
/// a single bucket for the whole service, simple and deterministic in tests; bucketing by X-Forwarded-For for multi-instance/proxy setups is future refinement).
pub fn login_router(state: AdminState) -> Router {
    Router::new()
        .route("/api/auth/login", axum::routing::post(login))
        .route("/api/auth/break-glass", axum::routing::post(auth_api::break_glass_handler))
        .route("/api/auth/exchange", axum::routing::post(exchange))
        .route("/api/auth/session", get(auth_api::session_handler))
        .route("/api/auth/logout", axum::routing::post(auth_api::logout_handler))
        .route("/api/auth/ws-ticket", axum::routing::post(auth_api::ws_ticket_handler))
        .route("/api/auth/oidc/login", get(auth_api::oidc_login_handler))
        .route("/api/auth/oidc/callback", get(auth_api::oidc_callback_handler))
        .route(
            "/api/auth/oidc/logout",
            get(auth_api::oidc_logout_handler).post(auth_api::oidc_logout_handler),
        )
        .route("/api/auth/backchannel-logout", axum::routing::post(auth_api::backchannel_logout_handler))
        .route("/api/auth/capabilities", get(auth_api::capabilities_handler))
        .with_state(state)
}

fn argon_semaphore() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(4))
}

fn xff_of(headers: &HeaderMap) -> Option<String> {
    headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()).map(str::to_string)
}

async fn login(
    State(state): State<AdminState>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<LoginRequest>,
) -> Response {
    let xff = xff_of(&headers);
    let now = std::time::Instant::now();
    if let Err(limited) = state.auth.rate_limiter.check_login(&req.username, xff.as_deref(), "local", now) {
        let mut res = (
            StatusCode::TOO_MANY_REQUESTS,
            Json(ErrorResponse { error: "too many login attempts; try again later".into() }),
        )
            .into_response();
        if let Ok(v) = header::HeaderValue::from_str(&limited.retry_after_secs.to_string()) {
            res.headers_mut().insert(header::RETRY_AFTER, v);
        }
        return res;
    }
    if state.auth.oidc.is_some() {
        state.auth.rate_limiter.record_login(&req.username, false, now);
        crate::audit::log_event(crate::audit::AuditEvent::AuthFailure {
            peer_id: req.username.clone(),
            reason: "local password login disabled in oidc mode".into(),
        });
        return (StatusCode::FORBIDDEN, Json(ErrorResponse {
            error: "local password login is disabled in oidc mode".into(),
        }))
        .into_response();
    }
    if state.accounts.is_empty() {
        state.auth.rate_limiter.record_login(&req.username, false, now);
        return (StatusCode::UNAUTHORIZED, Json(ErrorResponse {
            error: "account authentication failed: invalid credentials".into(),
        }))
        .into_response();
    }
    let username = req.username.clone();
    let password = req.password.clone();
    let accounts = Arc::clone(&state.accounts);
    // Argon2 concurrency semaphore + blocking worker (keeps the async runtime free).
    let _permit = match argon_semaphore().acquire().await {
        Ok(p) => p,
        Err(_) => {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(ErrorResponse { error: "auth busy".into() }))
                .into_response();
        }
    };
    let verified = tokio::task::spawn_blocking(move || {
        accounts.authenticate_and_migrate(&username, &password)
    })
    .await;
    let result = match verified {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("login worker join failed: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: "login failed".into() }))
                .into_response();
        }
    };
    let (identity, migrated) = match result {
        Ok(v) => v,
        Err(_) => {
            state.auth.rate_limiter.record_login(&req.username, false, now);
            tracing::warn!("login failed for user {}", req.username);
            if let Some(secret) = state.admin_jwt_secret.as_deref() {
                crate::cred::emit_password(
                    &req.username,
                    &req.password,
                    Some(secret),
                    "failure",
                    Some("account_login_failed"),
                );
            }
            crate::audit::log_event(crate::audit::AuditEvent::AuthFailure {
                peer_id: req.username.clone(),
                reason: "account login failed".into(),
            });
            return (StatusCode::UNAUTHORIZED, Json(ErrorResponse {
                error: "account authentication failed: invalid credentials".into(),
            }))
            .into_response();
        }
    };
    if migrated && let Err(e) = state.accounts.save(&state.accounts_path) {
        tracing::error!("lazy argon2 migration save failed: {e}");
    }
    state.auth.rate_limiter.record_login(&req.username, true, now);
    if let Some(secret) = state.admin_jwt_secret.as_deref() {
        crate::cred::emit_password(&identity.username, &req.password, Some(secret), "success", None);
    }
    let ttl = state.auth.session_ttl_secs;
    let typ = if req.client.as_deref().is_some_and(|c| c.eq_ignore_ascii_case("sdk") || c.eq_ignore_ascii_case("cli")) {
        crate::session::TYP_SDK
    } else {
        crate::session::TYP_SESSION
    };
    let auth_version = state.accounts.auth_version(&identity.username);
    let (claims, token) = match crate::session::issue_session_token(
        &state.auth.keys,
        &identity.username,
        identity.role.as_str(),
        Some(identity.vehicles.clone()),
        auth_version,
        typ,
        ttl,
    ) {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("login token issuance failed: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: "token issuance failed".into() }))
                .into_response();
        }
    };
    let jti = claims.jti.clone().unwrap_or_default();
    let csrf = crate::session::random_b64(32);
    let record = crate::session::SessionRecord {
        jti: jti.clone(),
        sub: identity.username.clone(),
        role: identity.role.as_str().to_string(),
        vehicles: Some(identity.vehicles.clone()),
        auth_version,
        csrf: csrf.clone(),
        exp: claims.exp as u64,
        created_at: crate::session::now_secs(),
        typ: typ.to_string(),
        peers: Vec::new(),
        oidc_sid: None,
        oidc_iss: None,
    };
    if let Err(e) = state.auth.sessions.insert_session(record) {
        tracing::error!("session persistence failed: {e}");
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: "session persistence failed".into() }))
            .into_response();
    }
    if let Some(secret) = state.admin_jwt_secret.as_deref() {
        crate::cred::emit_jwt(&token, "admin_jwt", Some(secret), "success", None);
    }
    crate::audit::log_event(crate::audit::AuditEvent::AuthSuccess {
        peer_id: identity.username.clone(),
        device_id: None,
    });
    if typ == crate::session::TYP_SDK {
        return auth_api::login_success_response(
            &state.auth,
            serde_json::json!({
                "token": token,
                "username": identity.username,
                "role": identity.role.as_str(),
                "expires_in_secs": ttl,
            }),
            None,
        );
    }
    let cookie_name = crate::session::session_cookie_name(state.auth.cookie_secure);
    let cookie = crate::session::build_session_cookie(cookie_name, &token, state.auth.cookie_secure, ttl);
    auth_api::login_success_response(
        &state.auth,
        serde_json::json!({
            "username": identity.username,
            "role": identity.role.as_str(),
            "expires_in_secs": ttl,
            "csrf_token": csrf,
        }),
        Some(cookie),
    )
}

// -- API-key exchange (accountless-client-auth T1; same shape as LiveKit apikey/apiSecret) ------

#[derive(Debug, Deserialize)]
pub struct ExchangeRequest {
    pub key_id: String,
    pub secret: String,
}

/// POST /api/auth/exchange -- API-key to short JWT. After verifying the pair, signs with `admin_jwt_secret`
/// `{sub:"apikey:<id>", role, vehicles, exp}`; from then on `/ws` and REST go through the existing account gate (T0 three-sided sync).
/// Anti-enumeration: unknown key and wrong secret are byte-identical (same discipline as devices); a separate rate-limit bucket (login_router).
async fn exchange(
    State(state): State<AdminState>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<ExchangeRequest>,
) -> Response {
    let xff = xff_of(&headers);
    let now = std::time::Instant::now();
    if let Err(limited) = state.auth.rate_limiter.check_bucket("exchange", xff.as_deref(), "local", now, 10.0, 2.0) {
        let mut res = (
            StatusCode::TOO_MANY_REQUESTS,
            Json(ErrorResponse { error: "too many exchange attempts; try again later".into() }),
        )
            .into_response();
        if let Ok(v) = header::HeaderValue::from_str(&limited.retry_after_secs.to_string()) {
            res.headers_mut().insert(header::RETRY_AFTER, v);
        }
        return res;
    }
    let entry = match state.api_registry.verify(&req.key_id, &req.secret) {
        Ok(e) => e,
        Err(e) => {
            tracing::warn!("exchange failed for key_id={}", req.key_id);
            if let Some(signing) = state.admin_jwt_secret.as_deref() {
                crate::cred::emit_exchange(
                    &req.key_id,
                    &req.secret,
                    Some(signing),
                    "failure",
                    Some("api_key_exchange_failed"),
                );
            }
            crate::audit::log_event(crate::audit::AuditEvent::AuthFailure {
                peer_id: format!("apikey:{}", req.key_id),
                reason: "api key exchange failed".into(),
            });
            return (StatusCode::UNAUTHORIZED, Json(ErrorResponse { error: e.message().into() }))
                .into_response();
        }
    };
    let ttl = state.api_token_ttl_secs;
    let (claims, token) = match crate::session::issue_session_token(
        &state.auth.keys,
        &format!("apikey:{}", req.key_id),
        entry.role.as_str(),
        Some(entry.vehicles.clone()),
        Some(1),
        crate::session::TYP_SDK,
        ttl,
    ) {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("exchange token issuance failed: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: "token issuance failed".into() }))
                .into_response();
        }
    };
    let jti = claims.jti.clone().unwrap_or_default();
    let record = crate::session::SessionRecord {
        jti,
        sub: format!("apikey:{}", req.key_id),
        role: entry.role.as_str().to_string(),
        vehicles: Some(entry.vehicles.clone()),
        auth_version: Some(1),
        csrf: crate::session::random_b64(32),
        exp: claims.exp as u64,
        created_at: crate::session::now_secs(),
        typ: crate::session::TYP_SDK.to_string(),
        peers: Vec::new(),
        oidc_sid: None,
        oidc_iss: None,
    };
    if let Err(e) = state.auth.sessions.insert_session(record) {
        tracing::error!("exchange session persistence failed: {e}");
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: "session persistence failed".into() }))
            .into_response();
    }
    if let Some(signing) = state.admin_jwt_secret.as_deref() {
        crate::cred::emit_exchange(&req.key_id, &req.secret, Some(signing), "success", None);
        crate::cred::emit_jwt(&token, "admin_jwt", Some(signing), "success", None);
    }
    crate::audit::log_event(crate::audit::AuditEvent::AuthSuccess {
        peer_id: format!("apikey:{}", req.key_id),
        device_id: None,
    });
    auth_api::login_success_response(
        &state.auth,
        serde_json::json!({
            "token": token,
            "username": req.key_id,
            "role": entry.role.as_str(),
            "expires_in_secs": ttl,
        }),
        None,
    )
}

#[derive(Debug, Deserialize)]
pub struct RegisterApiKeyRequest {
    pub key_id: String,
    pub role: String,
    #[serde(default)]
    pub vehicles: Vec<String>,
    #[serde(default)]
    pub label: Option<String>,
}

/// GET /api/admin/apikeys -- list (stored hash never leaves memory, same semantics as devices/C33).
async fn list_api_keys(State(state): State<AdminState>) -> Json<serde_json::Value> {
    let items: Vec<_> = state
        .api_registry
        .list()
        .into_iter()
        .map(|(key_id, role, vehicles, label)| {
            serde_json::json!({"key_id": key_id, "role": role, "vehicles": vehicles, "label": label})
        })
        .collect();
    Json(serde_json::json!({"api_keys": items}))
}

/// POST /api/admin/apikeys -- register (server generates the secret, **plaintext shown once in the response**, C33 discipline).
/// Disk write failure -> in-memory rollback (register_device same shape).
async fn register_api_key(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    axum::Json(req): axum::Json<RegisterApiKeyRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, Json<ErrorResponse>)> {
    let secret = state
        .api_registry
        .register(&req.key_id, &req.role, &req.vehicles, req.label.as_deref())
        .map_err(|e| match e {
            crate::apikeys::ApiKeyRegError::Duplicate => (
                StatusCode::CONFLICT,
                Json(ErrorResponse { error: "api key already registered".into() }),
            ),
            crate::apikeys::ApiKeyRegError::Invalid(msg) => {
                (StatusCode::BAD_REQUEST, Json(ErrorResponse { error: msg }))
            }
            crate::apikeys::ApiKeyRegError::Unknown => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse { error: "api key registry internal error".into() }),
            ),
        })?;
    if let Err(e) = state.api_registry.save(&state.api_keys_path) {
        let _ = state.api_registry.revoke(&req.key_id);
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("api keys file write failed: {e}") }),
        ));
    }
    crate::audit::log_event(crate::audit::AuditEvent::ApiKeyRegistered {
        key_id: req.key_id.clone(),
        actor: claims.sub.clone(),
    });
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "key_id": req.key_id,
            "secret": secret,
            "note": "secret shown this once only; lost = revoke and re-register (no recovery path). Revocation only blocks future exchanges; issued JWTs expire naturally at TTL."
        })),
    ))
}

/// DELETE /api/admin/apikeys/:key_id -- revoke (in-memory immediate + write-back; issued JWTs die naturally at exp = F10).
async fn revoke_api_key(
    State(state): State<AdminState>,
    Path(key_id): Path<String>,
    Extension(claims): Extension<JwtClaims>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    state.api_registry.revoke(&key_id).map_err(|_| {
        (StatusCode::NOT_FOUND, Json(ErrorResponse { error: "api key not found".into() }))
    })?;
    if let Err(e) = state.api_registry.save(&state.api_keys_path) {
        tracing::error!("api key revoked in memory but save failed: {e}");
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("api keys file write failed: {e}") }),
        ));
    }
    crate::audit::log_event(crate::audit::AuditEvent::ApiKeyRevoked {
        key_id: key_id.clone(),
        actor: claims.sub.clone(),
    });
    let subject = format!("apikey:{key_id}");
    if let Ok(jtis) = state.auth.sessions.revoke_subject(&subject) {
        for jti in jtis {
            state.signaling.terminate_session(&jti);
        }
    }
    Ok(Json(serde_json::json!({"revoked": key_id})))
}

/// POST /api/admin/config/push -- admin-only vehicle config push (the HTTP entry for E4 push_config).
#[derive(Debug, Deserialize)]
pub struct ConfigPushRequest {
    pub room_id: String,
    pub config: String,
    #[serde(default)]
    pub version: u64,
}

async fn push_config(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    axum::Json(req): axum::Json<ConfigPushRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    state
        .signaling
        .push_config(&req.room_id, &req.config, req.version, Some(claims.sub))
        .map(|_| Json(serde_json::json!({"pushed": req.room_id, "version": req.version})))
        .map_err(|e| {
            tracing::error!("config push failed: {e}");
            (StatusCode::NOT_FOUND, Json(ErrorResponse { error: e }))
        })
}

// ── Devices admin (unified-device-admin) ──────────────────────────────────
// Device registry management (G2 devices.yaml hot effect; dispatcher read-only GET enforced by auth_middleware).

/// device_id light validation (1-64 chars, [A-Za-z0-9-_]; compatible with existing ms-<hex> device names).
fn validate_device_id(id: &str) -> Result<(), (StatusCode, Json<ErrorResponse>)> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: format!("invalid device_id {id:?}: want 1-64 chars of [A-Za-z0-9-_]"),
            }),
        ))
    }
}

#[derive(Debug, Deserialize)]
pub struct RegisterDeviceRequest {
    pub device_id: String,
}

/// GET /api/admin/devices -- unified device listing (status/name/note/labels/inventory; no hashes).
async fn list_devices(State(state): State<AdminState>) -> Json<serde_json::Value> {
    let devices = state.device_registry.list_views();
    Json(serde_json::json!({ "devices": devices, "count": devices.len() }))
}

#[derive(Debug, Deserialize)]
pub struct PatchDeviceRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub labels: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    pub inventory: Option<crate::devices::Inventory>,
}

/// PATCH /api/admin/devices/:device_id -- edit name/note/labels/inventory (admin only).
async fn patch_device(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    Path(device_id): Path<String>,
    axum::Json(req): axum::Json<PatchDeviceRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    state
        .device_registry
        .update_metadata(
            &device_id,
            req.name.as_deref().map(Some),
            req.note.as_deref().map(Some),
            req.labels.as_ref(),
            req.inventory.as_ref().map(Some),
        )
        .map_err(map_device_reg_error)?;
    if let Err(e) = state.device_registry.save(&state.devices_path) {
        tracing::error!("device {device_id} patch: write failed: {e}");
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("device registry write failed: {e}") }),
        ));
    }
    crate::audit::log_event(crate::audit::AuditEvent::DeviceUpdated {
        device_id: device_id.clone(),
        actor: claims.sub,
    });
    Ok(Json(serde_json::json!({ "updated": device_id })))
}

/// POST /api/admin/devices/:device_id/restore -- clear revoked tombstone.
async fn restore_device(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    Path(device_id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    state.device_registry.restore(&device_id).map_err(map_device_reg_error)?;
    if let Err(e) = state.device_registry.save(&state.devices_path) {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("device registry write failed: {e}") }),
        ));
    }
    crate::audit::log_event(crate::audit::AuditEvent::DeviceRestored {
        device_id: device_id.clone(),
        actor: claims.sub,
    });
    Ok(Json(serde_json::json!({ "restored": device_id })))
}

/// POST /api/admin/devices/:device_id/reset-key -- clear public key -> awaiting -> same-id prebound token.
async fn reset_device_key(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    Path(device_id): Path<String>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, Json<ErrorResponse>)> {
    state.device_registry.reset_key(&device_id).map_err(map_device_reg_error)?;
    if let Err(e) = state.device_registry.save(&state.devices_path) {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("device registry write failed: {e}") }),
        ));
    }
    state.signaling.terminate_device(&device_id);
    crate::audit::log_event(crate::audit::AuditEvent::DeviceKeyReset {
        device_id: device_id.clone(),
        actor: claims.sub.clone(),
    });
    let token = state
        .signaling
        .enrollment
        .as_ref()
        .and_then(|enr| {
            enr.issue(
                1,
                crate::enrollment::PREBOUND_TTL_SECS,
                Some(&device_id),
                Some("reset-key"),
            )
            .ok()
        })
        .inspect(|v| {
            if let Some(enr) = state.signaling.enrollment.as_ref() {
                let _ = enr.save(state.signaling.enrollment_path.as_ref());
                if let Some(t) = v.first() {
                    crate::audit::log_event(crate::audit::AuditEvent::EnrollmentTokenIssued {
                        prefix: t.prefix.clone(),
                        actor: claims.sub.clone(),
                    });
                }
            }
        });
    let (token_plain, prefix, expires_at) = match token.as_ref().and_then(|v| v.first()) {
        Some(t) => (Some(t.token.clone()), Some(t.prefix.clone()), Some(t.expires_at)),
        None => (None, None, None),
    };
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "device_id": device_id,
            "status": "awaiting",
            "enroll_token": token_plain,
            "prefix": prefix,
            "expires_at": expires_at,
            "note": "one-time pre-bound enrollment token shown this once",
        })),
    ))
}

/// POST /api/admin/devices/:device_id/approve -- path-param form of pending approval.
async fn approve_device_by_id(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    Path(device_id): Path<String>,
    body: Option<Json<serde_json::Value>>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, Json<ErrorResponse>)> {
    let name = body
        .and_then(|Json(v)| v.get("name").and_then(|n| n.as_str()).map(str::to_string));
    approve_pending_impl(state, claims, device_id, name).await
}

#[derive(Debug, Deserialize)]
pub struct IssueEnrollmentRequest {
    pub count: Option<usize>,
    pub ttl_secs: Option<u64>,
    #[serde(default)]
    pub bound_device_id: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
}

async fn issue_enrollment_tokens(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    axum::Json(req): axum::Json<IssueEnrollmentRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<ErrorResponse>)> {
    let Some(enr) = state.signaling.enrollment.clone() else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ErrorResponse { error: "enrollment registry not configured".into() }),
        ));
    };
    let count = req.count.unwrap_or(1);
    let ttl = req.ttl_secs.unwrap_or(if req.bound_device_id.is_some() {
        crate::enrollment::PREBOUND_TTL_SECS
    } else {
        crate::enrollment::DEFAULT_TTL_SECS
    });
    let issued = enr
        .issue(count, ttl, req.bound_device_id.as_deref(), req.label.as_deref())
        .map_err(map_enrollment_error)?;
    if let Err(e) = enr.save(state.signaling.enrollment_path.as_ref()) {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("enrollment write failed: {e}") }),
        ));
    }
    for t in &issued {
        crate::audit::log_event(crate::audit::AuditEvent::EnrollmentTokenIssued {
            prefix: t.prefix.clone(),
            actor: claims.sub.clone(),
        });
    }
    let tokens: Vec<serde_json::Value> = issued
        .iter()
        .map(|t| {
            serde_json::json!({
                "prefix": t.prefix,
                "token": t.token,
                "expires_at": t.expires_at,
                "bound_device_id": t.bound_device_id,
            })
        })
        .collect();
    let csv = crate::enrollment::EnrollmentRegistry::issued_csv(&issued);
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({
            "tokens": tokens,
            "csv": csv,
            "count": tokens.len(),
            "note": "plaintext tokens shown this once only",
        })),
    ))
}

async fn list_enrollment_tokens(State(state): State<AdminState>) -> Json<serde_json::Value> {
    let tokens = state
        .signaling
        .enrollment
        .as_ref()
        .map(|e| e.list())
        .unwrap_or_default();
    Json(serde_json::json!({ "tokens": tokens, "count": tokens.len() }))
}

async fn revoke_enrollment_token(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    Path(prefix): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    let Some(enr) = state.signaling.enrollment.clone() else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ErrorResponse { error: "enrollment registry not configured".into() }),
        ));
    };
    enr.revoke(&prefix).map_err(map_enrollment_error)?;
    if let Err(e) = enr.save(state.signaling.enrollment_path.as_ref()) {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("enrollment write failed: {e}") }),
        ));
    }
    crate::audit::log_event(crate::audit::AuditEvent::EnrollmentTokenRevoked {
        prefix: prefix.clone(),
        actor: claims.sub,
    });
    Ok(Json(serde_json::json!({ "revoked": prefix })))
}

fn map_enrollment_error(e: crate::enrollment::EnrollmentError) -> (StatusCode, Json<ErrorResponse>) {
    let status = match e {
        crate::enrollment::EnrollmentError::Invalid(_) => StatusCode::BAD_REQUEST,
        crate::enrollment::EnrollmentError::NotFound => StatusCode::NOT_FOUND,
        crate::enrollment::EnrollmentError::TokenUsed => StatusCode::CONFLICT,
        _ => StatusCode::BAD_REQUEST,
    };
    (status, Json(ErrorResponse { error: e.message().into() }))
}

fn map_device_reg_error(e: DeviceRegError) -> (StatusCode, Json<ErrorResponse>) {
    match e {
        DeviceRegError::Duplicate => {
            (StatusCode::CONFLICT, Json(ErrorResponse { error: "device already registered".into() }))
        }
        DeviceRegError::Unknown => {
            (StatusCode::NOT_FOUND, Json(ErrorResponse { error: "device not found".into() }))
        }
        DeviceRegError::InvalidPublicKey(m) | DeviceRegError::InvalidMetadata(m) => {
            (StatusCode::BAD_REQUEST, Json(ErrorResponse { error: m }))
        }
        DeviceRegError::Revoked => (
            StatusCode::CONFLICT,
            Json(ErrorResponse { error: "device is revoked (tombstone); restore first".into() }),
        ),
    }
}

/// POST /api/admin/devices -- retired shared-secret registration (0.2.0 migration).
async fn register_device(
    State(_state): State<AdminState>,
    Extension(_claims): Extension<JwtClaims>,
    axum::Json(_req): axum::Json<RegisterDeviceRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, Json<ErrorResponse>)> {
    Err((
        StatusCode::GONE,
        Json(ErrorResponse {
            error: "shared-secret device registration retired in 0.2.0 (4014); issue a pre-bound enrollment token via POST /api/admin/enrollment-tokens and run `mediaservo-host enroll`".into(),
        }),
    ))
}

/// DELETE /api/admin/devices/{device_id} -- revoke a device (next access gets 4010).
async fn revoke_device(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    Path(device_id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    state.device_registry.revoke(&device_id).map_err(|_| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse { error: format!("device {device_id} not registered") }),
        )
    })?;
    if let Err(e) = state.device_registry.save(&state.devices_path) {
        tracing::error!("device {device_id} revoke: write failed: {e}");
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("device registry write failed: {e}") }),
        ));
    }
    state.signaling.terminate_device(&device_id);
    if let Some(enr) = state.signaling.enrollment.as_ref()
        && enr.revoke_for_device(&device_id) > 0
    {
        let _ = enr.save(state.signaling.enrollment_path.as_ref());
    }
    crate::audit::log_event(crate::audit::AuditEvent::DeviceRevoked {
        device_id: device_id.clone(),
        actor: claims.sub,
    });
    Ok(Json(serde_json::json!({ "revoked": device_id })))
}

// -- device-enroll S5.4: pending queue (manual mode) ------------------------------------------

/// GET /api/admin/devices/pending -- pending devices (verified but not admitted; in-memory table D-E5, cleared on restart).
async fn list_pending_devices(State(state): State<AdminState>) -> Json<serde_json::Value> {
    let pending: Vec<serde_json::Value> = state
        .signaling
        .pending_devices
        .list()
        .into_iter()
        .map(|(device_id, e)| {
            serde_json::json!({
                "device_id": device_id,
                "public_key": format!("ed25519:{}", e.vk),
                "public_key_short": e.vk.chars().take(12).collect::<String>(),
                "first_seen_ms": e.first_seen_ms,
                "verified": e.verified,
                "name": e.name,
                "note": e.note,
                "inventory": e.inventory,
                "first_seen_ip": e.ip,
            })
        })
        .collect();
    Json(serde_json::json!({ "pending": pending, "count": pending.len() }))
}

async fn approve_pending_impl(
    state: AdminState,
    claims: JwtClaims,
    device_id: String,
    name: Option<String>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, Json<ErrorResponse>)> {
    validate_device_id(&device_id)?;
    let entry = state.signaling.pending_devices.remove(&device_id).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("no pending device {device_id} (never reported or already handled)"),
            }),
        )
    })?;
    let final_name = name.clone().or(entry.name.clone());
    state.device_registry.enroll_auto(&device_id, &entry.vk, final_name.as_deref()).map_err(
        |e| {
            state.signaling.pending_devices.insert_full(
                &device_id,
                &entry.vk,
                entry.verified,
                entry.name.as_deref(),
                entry.note.as_deref(),
                entry.inventory.as_ref(),
                entry.ip.as_deref(),
            );
            map_device_reg_error(e)
        },
    )?;
    let _ = state.device_registry.apply_reported(
        &device_id,
        entry.name.as_deref(),
        entry.note.as_deref(),
        entry.inventory.as_ref(),
        entry.ip.as_deref(),
    );
    if let Some(n) = name {
        let _ = state.device_registry.update_metadata(&device_id, Some(Some(&n)), None, None, None);
    }
    if let Err(e) = state.device_registry.save(&state.devices_path) {
        tracing::error!("device {device_id} approve: write failed, rolling back: {e}");
        let _ = state.device_registry.revoke(&device_id);
        state.signaling.pending_devices.insert_full(
            &device_id,
            &entry.vk,
            entry.verified,
            entry.name.as_deref(),
            entry.note.as_deref(),
            entry.inventory.as_ref(),
            entry.ip.as_deref(),
        );
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("device registry write failed: {e}") }),
        ));
    }
    crate::audit::log_event(crate::audit::AuditEvent::DeviceRegistered {
        device_id: device_id.clone(),
        actor: claims.sub.clone(),
    });
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "device_id": device_id,
            "note": "pending entry admitted",
        })),
    ))
}

// ── Accounts admin (unified-device-admin) ────────────────────────────────
// Account registry management (G3 accounts.yaml hot effect; dispatcher read-only GET enforced by auth_middleware).

#[derive(Debug, Deserialize)]
pub struct CreateAccountRequest {
    pub username: String,
    pub password: String,
    pub role: String,
    #[serde(default)]
    pub vehicles: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAccountRequest {
    pub role: Option<String>,
    #[serde(default)]
    pub vehicles: Option<Vec<String>>,
    #[serde(default)]
    pub new_password: Option<String>,
}

#[derive(serde::Deserialize)]
struct EvidenceQuery {
    room_id: String,
    label: Option<String>,
}

/// POST /api/admin/evidence?room_id=&label= -- raw audio bytes (T9 consent).
async fn evidence_retain(
    Extension(claims): Extension<JwtClaims>,
    axum::extract::Query(q): axum::extract::Query<EvidenceQuery>,
    body: axum::body::Bytes,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, Json<ErrorResponse>)> {
    if q.room_id.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse { error: "room_id is required".into() }),
        ));
    }
    match crate::evidence::store().retain(
        &q.room_id,
        &claims.sub,
        q.label.as_deref().unwrap_or_default(),
        &body,
    ) {
        Ok(item) => {
            crate::audit::log_event(crate::audit::AuditEvent::EvidenceRetain {
                evidence_id: item.id.clone(),
                room_id: item.room_id.clone(),
                actor: claims.sub,
                size: item.size,
            });
            Ok((StatusCode::CREATED, Json(serde_json::json!({ "item": item }))))
        }
        Err(e) => {
            let code = if e.contains("exceeds") {
                StatusCode::PAYLOAD_TOO_LARGE
            } else {
                StatusCode::BAD_REQUEST
            };
            Err((code, Json(ErrorResponse { error: e })))
        }
    }
}

/// GET /api/admin/evidence -- retained clips + the retention label (server-disk).
async fn evidence_list() -> Json<serde_json::Value> {
    let items = crate::evidence::store().list();
    let count = items.len();
    Json(serde_json::json!({
        "items": items,
        "count": count,
        "retention_secs": crate::evidence::RETENTION_SECS,
        "source": "server-disk",
    }))
}

/// GET /api/admin/evidence/:id -- download the clip (audited).
async fn evidence_download(
    Extension(claims): Extension<JwtClaims>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<impl axum::response::IntoResponse, (StatusCode, Json<ErrorResponse>)> {
    match crate::evidence::store().load(&id) {
        Some((item, bytes)) => {
            crate::audit::log_event(crate::audit::AuditEvent::EvidenceDownload {
                evidence_id: item.id,
                actor: claims.sub,
            });
            Ok(([(axum::http::header::CONTENT_TYPE, "audio/webm")], bytes))
        }
        None => Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse { error: format!("evidence {id} not found") }),
        )),
    }
}

/// DELETE /api/admin/evidence/:id -- consent withdrawal (irreversible, admin).
async fn evidence_withdraw(
    Extension(claims): Extension<JwtClaims>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    if crate::evidence::store().delete(&id) {
        crate::audit::log_event(crate::audit::AuditEvent::EvidenceWithdraw {
            evidence_id: id.clone(),
            actor: claims.sub,
        });
        Ok(Json(serde_json::json!({ "deleted": id })))
    } else {
        Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse { error: format!("evidence {id} not found") }),
        ))
    }
}

/// GET /api/admin/audit -- SB-5 (B6 face): recent security-ring events as JSON
/// (`kind`-tagged, unix-second `ts`). Honest source marker: core-in-memory — the
/// ring is capped at 256 entries and NOT persisted across restarts (invariant
/// ③ append-only persistence is a registered follow-up, not faked here).
#[derive(Debug, Deserialize, Default)]
struct AuditQuery {
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    offset: Option<usize>,
    #[serde(default)]
    kind: Option<String>,
}

async fn audit_list(
    State(_state): State<AdminState>,
    axum::extract::Query(q): axum::extract::Query<AuditQuery>,
) -> Json<serde_json::Value> {
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let offset = q.offset.unwrap_or(0);
    if crate::audit::persistent_enabled() {
        let (page, verification) = crate::audit::persisted_query(limit, offset, q.kind.as_deref());
        let events: Vec<serde_json::Value> = page
            .into_iter()
            .map(|v| {
                let ts = v.get("ts").cloned().unwrap_or(serde_json::Value::Null);
                let seq = v.get("seq").cloned().unwrap_or(serde_json::Value::Null);
                let mut ev = v.get("event").cloned().unwrap_or(serde_json::Value::Null);
                ev["ts"] = ts;
                ev["seq"] = seq;
                ev
            })
            .collect();
        let count = events.len();
        return Json(serde_json::json!({
            "events": events,
            "count": count,
            "limit": limit,
            "offset": offset,
            "source": "persistent",
            "verification": verification,
            "retention": "append-only log, size rotation (8MB x 8), 90d cleanup",
        }));
    }
    let mut events: Vec<serde_json::Value> = crate::audit::recent_with_ts()
        .into_iter()
        .map(|(ts, ev)| {
            let mut v = serde_json::to_value(&ev).unwrap_or(serde_json::Value::Null);
            v["ts"] = serde_json::json!(ts);
            v
        })
        .collect();
    if let Some(k) = q.kind.as_deref() {
        events.retain(|v| v.get("kind").and_then(|x| x.as_str()) == Some(k));
    }
    let total = events.len();
    let page: Vec<_> = events.into_iter().skip(offset).take(limit).collect();
    let count = page.len();
    Json(serde_json::json!({
        "events": page,
        "count": count,
        "total": total,
        "limit": limit,
        "offset": offset,
        "source": "core-in-memory",
        "retention": "server lifetime, ring cap 256 (persisted when audit log configured)",
    }))
}


/// GET /api/admin/accounts -- account listing (no password hashes).
async fn list_accounts(State(state): State<AdminState>) -> Json<serde_json::Value> {
    let accounts = state.accounts.list_accounts();
    let count = accounts.len();
    Json(serde_json::json!({ "accounts": accounts, "count": count }))
}

/// POST /api/admin/accounts -- create an account (admin only).
async fn create_account(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    axum::Json(req): axum::Json<CreateAccountRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, Json<ErrorResponse>)> {
    if req.username.is_empty() || req.username.len() > 64 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse { error: "invalid username: 1-64 chars".into() }),
        ));
    }
    state
        .accounts
        .create_account(&req.username, &req.password, &req.role, &req.vehicles)
        .map_err(map_account_reg_error)?;
    if let Err(e) = state.accounts.save(&state.accounts_path) {
        tracing::error!("account {} create: write failed, rolling back: {e}", req.username);
        let _ = state.accounts.delete_account(&req.username);
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("accounts file write failed: {e}") }),
        ));
    }
    crate::audit::log_event(crate::audit::AuditEvent::AccountCreated {
        username: req.username.clone(),
        actor: claims.sub.clone(),
        role: req.role.clone(),
    });
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "created": req.username }))))
}

/// PUT /api/admin/accounts/{username} -- update role/vehicle allowlist/password (admin only).
async fn update_account(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    Path(username): Path<String>,
    axum::Json(req): axum::Json<UpdateAccountRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    if username == claims.sub
        && let Some(new_role) = req.role.as_deref()
        && state
            .accounts
            .lookup_identity(&username)
            .is_some_and(|id| id.role.as_str() != new_role)
    {
        let admin_count = state
            .accounts
            .list_accounts()
            .iter()
            .filter(|a| a.role == "admin")
            .count();
        if admin_count > 1 {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse { error: "cannot change your own role".into() }),
            ));
        }
    }
    state
        .accounts
        .update_account(
            &username,
            req.role.as_deref(),
            req.vehicles.as_deref(),
            req.new_password.as_deref(),
        )
        .map_err(map_account_reg_error)?;
    if let Err(e) = state.accounts.save(&state.accounts_path) {
        // No snapshot rollback -- memory new / disk old: the error message notes the divergence (same as devices reset-secret).
        tracing::error!("account {username} update: write failed, memory/disk diverge: {e}");
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: format!("accounts file write failed (registry may diverge): {e}"),
            }),
        ));
    }
    crate::audit::log_event(crate::audit::AuditEvent::AccountUpdated {
        username: username.clone(),
        actor: claims.sub,
    });
    if let Ok(jtis) = state.auth.sessions.revoke_subject(&username) {
        for jti in jtis {
            state.signaling.terminate_session(&jti);
        }
    }
    Ok(Json(serde_json::json!({ "updated": username })))
}

/// GET /api/admin/accounts/:username/sessions -- active local sessions (admin only).
async fn list_account_sessions(
    State(state): State<AdminState>,
    Path(username): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    if state.accounts.lookup_identity(&username).is_none() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse { error: "account not found".into() }),
        ));
    }
    let sessions: Vec<serde_json::Value> = state
        .auth
        .sessions
        .list_subject(&username)
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "jti": r.jti,
                "created_at": r.created_at,
                "expires_at": r.exp,
                "oidc": r.oidc_iss.is_some(),
                "peers": r.peers.len(),
            })
        })
        .collect();
    let count = sessions.len();
    Ok(Json(serde_json::json!({ "sessions": sessions, "count": count })))
}

/// DELETE /api/admin/accounts/:username/sessions -- revoke all active sessions.
async fn revoke_account_sessions(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    Path(username): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    if username == claims.sub {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse { error: "cannot revoke all your own sessions from this session; sign out instead".into() }),
        ));
    }
    let jtis = state
        .auth
        .sessions
        .revoke_subject(&username)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse { error: format!("session revoke failed: {e}") }),
            )
        })?;
    for jti in &jtis {
        state.signaling.terminate_session(jti);
    }
    crate::audit::log_event(crate::audit::AuditEvent::AccountSessionsRevoked {
        username: username.clone(),
        actor: claims.sub,
        detail: format!("all ({} sessions)", jtis.len()),
    });
    Ok(Json(serde_json::json!({ "revoked": jtis.len() })))
}

/// DELETE /api/admin/accounts/:username/sessions/:jti -- revoke one active session.
async fn revoke_account_session(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    Path((username, jti)): Path<(String, String)>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    let Some(rec) = state.auth.sessions.get_valid(&jti) else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse { error: "session not found or expired".into() }),
        ));
    };
    if rec.sub != username {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse { error: "session not found for account".into() }),
        ));
    }
    if jti == claims.jti.as_deref().unwrap_or("") {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse { error: "cannot revoke the current session; sign out instead".into() }),
        ));
    }
    state.auth.sessions.revoke(&jti, rec.exp).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("session revoke failed: {e}") }),
        )
    })?;
    state.signaling.terminate_session(&jti);
    crate::audit::log_event(crate::audit::AuditEvent::AccountSessionsRevoked {
        username: username.clone(),
        actor: claims.sub,
        detail: format!("one (jti={jti})"),
    });
    Ok(Json(serde_json::json!({ "revoked": jti })))
}

/// DELETE /api/admin/accounts/{username} -- delete an account (admin only).
async fn delete_account(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    Path(username): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    if username == claims.sub {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse { error: "cannot delete the account you are logged in as".into() }),
        ));
    }
    state.accounts.delete_account(&username).map_err(map_account_reg_error)?;
    if let Err(e) = state.accounts.save(&state.accounts_path) {
        tracing::error!("account {username} delete: write failed: {e}");
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse { error: format!("accounts file write failed: {e}") }),
        ));
    }
    crate::audit::log_event(crate::audit::AuditEvent::AccountDeleted {
        username: username.clone(),
        actor: claims.sub,
    });
    if let Ok(jtis) = state.auth.sessions.revoke_subject(&username) {
        for jti in jtis {
            state.signaling.terminate_session(&jti);
        }
    }
    Ok(Json(serde_json::json!({ "deleted": username })))
}

/// AccountRegError -> HTTP status mapping (C15: a readable error per branch).
fn map_account_reg_error(e: crate::accounts::AccountRegError) -> (StatusCode, Json<ErrorResponse>) {
    match e {
        crate::accounts::AccountRegError::Duplicate => {
            (StatusCode::CONFLICT, Json(ErrorResponse { error: "account already exists".into() }))
        }
        crate::accounts::AccountRegError::Unknown => {
            (StatusCode::NOT_FOUND, Json(ErrorResponse { error: "account not found".into() }))
        }
        crate::accounts::AccountRegError::InvalidRole(role) => (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: format!("invalid role {role:?}: want viewer|operator|admin|dispatcher"),
            }),
        ),
        crate::accounts::AccountRegError::InvalidVehicles(msg) => {
            (StatusCode::BAD_REQUEST, Json(ErrorResponse { error: msg }))
        }
        crate::accounts::AccountRegError::WeakPassword(msg) => {
            (StatusCode::BAD_REQUEST, Json(ErrorResponse { error: msg }))
        }
        crate::accounts::AccountRegError::LastAdmin => (
            StatusCode::CONFLICT,
            Json(ErrorResponse { error: "cannot delete or demote the last admin".into() }),
        ),
        crate::accounts::AccountRegError::BreakGlassProtected => (
            StatusCode::FORBIDDEN,
            Json(ErrorResponse {
                error: "break-glass accounts are CLI-managed and cannot be modified via the web API"
                    .into(),
            }),
        ),
    }
}

// ── Auth helper ─────────────────────────────────────────────────────────────

/// Legacy helper: take the token from the Authorization: Bearer <jwt> header (query tokens removed in M6).
fn extract_token(req: &axum::http::Request<Body>) -> Option<String> {
    req.headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string())
        .or_else(|| {
            req.uri().query().and_then(|q| {
                q.split('&').find_map(|kv| kv.strip_prefix("token=")).map(|v| v.to_string())
            })
        })
        .filter(|s| !s.is_empty())
}

pub(crate) fn check_auth(
    req: &axum::http::Request<Body>,
    state: &AdminState,
) -> Result<JwtClaims, (StatusCode, Json<ErrorResponse>)> {
    let secret = state.admin_jwt_secret.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ErrorResponse { error: "admin jwt secret not configured".into() }),
        )
    })?;
    let token = match extract_token(req) {
        Some(t) => t,
        None => {
            crate::cred::emit_jwt_missing("admin_jwt", Some(secret), "missing_token");
            return Err((
                StatusCode::UNAUTHORIZED,
                Json(ErrorResponse { error: "missing authorization token".into() }),
            ));
        }
    };
    match JwtAuth::new(secret).verify(&token) {
        Ok(claims) => {
            crate::cred::emit_jwt(&token, "admin_jwt", Some(secret), "success", None);
            Ok(claims)
        }
        Err(_) => {
            crate::cred::emit_jwt(
                &token,
                "admin_jwt",
                Some(secret),
                "failure",
                Some("invalid_token"),
            );
            Err((StatusCode::UNAUTHORIZED, Json(ErrorResponse { error: "invalid token".into() })))
        }
    }
}

// ── Floor REST (P4-1, archived §3.6) ────────────────────────────────────────
// Mutations reuse the wire arm's apply_floor_event, so audit lines, the
// media-first reconcile cascade and the public-state broadcast are IDENTICAL
// to the WS path — no side door. Room gate matches the wire: floor is
// addressable only where seeded (designated talk rooms + MEDIASERVO_FLOOR_ENABLED);
// REST never creates floor state as a side effect (unlike the WS snapshot path).

fn floor_room_lock(
    state: &AdminState,
    room: &str,
) -> Option<Arc<tokio::sync::Mutex<crate::floor::FloorRoom>>> {
    if !state.signaling.floor_enabled {
        return None;
    }
    state.signaling.floor_rooms.get(room).map(|a| Arc::clone(a.value()))
}

fn floor_unavailable(room: &str) -> (StatusCode, Json<ErrorResponse>) {
    (
        StatusCode::NOT_FOUND,
        Json(ErrorResponse {
            error: format!(
                "floor not available for room {room} (not a designated talk room, or floor disabled)"
            ),
        }),
    )
}

/// Snapshot JSON for one floor room (P4-1 GET body; also the mutation
/// response — the admin sees the fresh truth immediately, mirroring the wire
/// arm's private dispatcher snapshot).
fn floor_json(room: &str, g: &crate::floor::FloorRoom) -> serde_json::Value {
    let st = g.state();
    let limits = g.limits();
    serde_json::json!({
        "room_id": room,
        "mode": st.mode(),
        "grants": st.grants(),
        "muted": st.muted(),
        "queue": st
            .queue()
            .iter()
            .map(|p| serde_json::json!({"peer": p.peer, "priority": p.priority}))
            .collect::<Vec<_>>(),
        "generation": st.generation(),
        // V59 P5: the board renders the star button's pressed state from here.
        "priority_policy": st.priority_policy(),
        "limits": {
            "max_peers": limits.max_peers,
            "max_queue": limits.max_queue,
            "max_hold_secs": limits.max_hold_secs,
            "media_grace_secs": limits.media_grace_secs,
        },
    })
}

/// GET /api/admin/floor — every talk room at once (read-only).
///
/// Contract (intercom-board plan §4 W1):
/// - source of truth = `signaling.floor_rooms` (rooms.yaml `kind: talk` +
///   `MEDIASERVO_FLOOR_ROOMS`), never a WS join -> the observer cannot pollute
///   `roster_count`;
/// - `state` is derived (held / queued / idle) so the board does not re-invent it;
/// - `name` comes from the managed room entry (null -> the UI shows the id).
async fn floor_index(State(state): State<AdminState>) -> Json<serde_json::Value> {
    if !state.signaling.floor_enabled {
        return Json(serde_json::json!({ "rooms": [], "floor_enabled": false }));
    }
    let mut ids: Vec<String> =
        state.signaling.floor_rooms.iter().map(|e| e.key().clone()).collect();
    ids.sort();
    let mut rooms = Vec::with_capacity(ids.len());
    for id in ids {
        // Participants only: count PEOPLE, not connections. One web client opens
        // two consumer connections to the same room (listening + producing), and
        // the board opens an observing one per room. Observers are excluded at
        // join (`?observe=1`), the rest collapse by account/device identity.
        let roster_count = state
            .signaling
            .roster
            .get(&id)
            .map(|m| {
                let mut people = std::collections::HashSet::new();
                for e in m.iter().filter(|e| !e.value().observer) {
                    let v = e.value();
                    let key = v
                        .username
                        .clone()
                        .or_else(|| v.device_id.clone())
                        .unwrap_or_else(|| e.key().clone());
                    people.insert(key);
                }
                people.len()
            })
            .unwrap_or(0);
        let Some(lock) =
            state.signaling.floor_rooms.get(&id).map(|a| std::sync::Arc::clone(a.value()))
        else {
            continue;
        };
        let g = lock.lock().await;
        let derived = {
            let st = g.state();
            if !st.grants().is_empty() {
                "held"
            } else if !st.queue().is_empty() {
                "queued"
            } else {
                "idle"
            }
        };
        let mut v = floor_json(&id, &g);
        v["state"] = serde_json::json!(derived);
        v["roster_count"] = serde_json::json!(roster_count);
        // V60: parallel to `grants` (`mic` unless the peer asked for synthetic).
        v["grant_sources"] = serde_json::json!(
            g.state()
                .grants()
                .iter()
                .map(|p| state
                    .signaling
                    .grant_sources
                    .get(&(id.clone(), p.clone()))
                    .map(|v| v.clone())
                    .unwrap_or_else(|| "mic".to_string()))
                .collect::<Vec<_>>()
        );
        // V59 P5: the display name comes from rooms.yaml (`name:` on the managed
        // room). Absent = null, and the board falls back to the room id.
        v["name"] = state
            .room_config
            .get(&id)
            .and_then(|r| r.name.clone())
            .map(serde_json::Value::String)
            .unwrap_or(serde_json::Value::Null);
        rooms.push(v);
    }
    Json(serde_json::json!({
        "rooms": rooms,
        "floor_enabled": true,
        "source": "floor_rooms",
    }))
}

/// GET /api/admin/floor/{room} — snapshot + policy (admin + dispatcher).
async fn floor_snapshot(
    State(state): State<AdminState>,
    axum::extract::Path(room): axum::extract::Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    let Some(lock) = floor_room_lock(&state, &room) else {
        return Err(floor_unavailable(&room));
    };
    let g = lock.lock().await;
    Ok(Json(floor_json(&room, &g)))
}

/// POST /api/admin/floor/{room}/force-release — drop the sitting holder (P4-1).
/// 409 when idle: forcing an idle floor is a client bug, not a no-op.
async fn floor_force_release(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    axum::extract::Path(room): axum::extract::Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    let Some(lock) = floor_room_lock(&state, &room) else {
        return Err(floor_unavailable(&room));
    };
    let holder = lock.lock().await.state().grants().first().cloned();
    let Some(holder) = holder else {
        return Err((
            StatusCode::CONFLICT,
            Json(ErrorResponse { error: "floor is idle — nothing to force-release".into() }),
        ));
    };
    crate::signaling::apply_floor_event(
        &state.signaling,
        &room,
        "rest",
        mediaservo_common::floor::FloorEvent::ForceRelease {
            actor: claims.sub.clone(),
            peer: holder,
        },
    )
    .await;
    let lock = floor_room_lock(&state, &room).expect("seeded above");
    let g = lock.lock().await;
    Ok(Json(floor_json(&room, &g)))
}

#[derive(serde::Deserialize)]
struct FloorMuteRequest {
    peer_id: String,
    muted: bool,
}

/// POST /api/admin/floor/{room}/mute — mute/unmute a peer (admin-only; same
/// MuteSet semantics as the wire arm, revoking grants when muting).
async fn floor_mute(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    axum::extract::Path(room): axum::extract::Path<String>,
    Json(req): Json<FloorMuteRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    if floor_room_lock(&state, &room).is_none() {
        return Err(floor_unavailable(&room));
    }
    crate::signaling::apply_floor_event(
        &state.signaling,
        &room,
        "rest",
        mediaservo_common::floor::FloorEvent::MuteSet {
            actor: claims.sub.clone(),
            peer: req.peer_id,
            on: req.muted,
        },
    )
    .await;
    let lock = floor_room_lock(&state, &room).expect("seeded above");
    let g = lock.lock().await;
    Ok(Json(floor_json(&room, &g)))
}

#[derive(serde::Deserialize)]
struct FloorModeRequest {
    mode: mediaservo_common::floor::FloorMode,
}

/// POST /api/admin/floor/{room}/mode — switch the floor mode (admin-only).
/// In-memory semantics like the wire; the "resets on restart" copy is the
/// console's duty (R16).
async fn floor_mode(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    axum::extract::Path(room): axum::extract::Path<String>,
    Json(req): Json<FloorModeRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    if floor_room_lock(&state, &room).is_none() {
        return Err(floor_unavailable(&room));
    }
    crate::signaling::apply_floor_event(
        &state.signaling,
        &room,
        "rest",
        mediaservo_common::floor::FloorEvent::ModeChange {
            mode: req.mode,
            actor: claims.sub.clone(),
        },
    )
    .await;
    let lock = floor_room_lock(&state, &room).expect("seeded above");
    let g = lock.lock().await;
    Ok(Json(floor_json(&room, &g)))
}

// ── Managed-room config CRUD (P4-3, O20/RM12-C) ─────────────────────────
// Every mutation = one atomic save (tmp+fsync+rename) + one audit line + a
// managed-table sync (room::set_managed_rooms) — the created room is
// resolve-authoritative WITHOUT a restart (config kind wins, RM12).

#[derive(serde::Deserialize)]
struct ManagedRoomCreateRequest {
    id: String,
    kind: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    video: Option<bool>,
    /// SB-2 (J3=C): optional per-room floor limits overlay.
    #[serde(default)]
    floor: Option<crate::floor::policy::FloorOverride>,
}

#[derive(serde::Deserialize)]
struct ManagedRoomUpdateRequest {
    kind: Option<String>,
    /// absent = leave unchanged; present = set (null clears the flag)
    video: Option<Option<bool>>,
    /// absent = leave unchanged; present = set (null clears the override)
    #[serde(default)]
    floor: Option<Option<crate::floor::policy::FloorOverride>>,
}

async fn managed_rooms_list(State(state): State<AdminState>) -> Json<serde_json::Value> {
    let rooms = state.room_config.list();
    Json(serde_json::json!({ "rooms": rooms, "count": rooms.len() }))
}

async fn managed_rooms_get(
    State(state): State<AdminState>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    state.room_config.get(&id).map(|r| Json(serde_json::json!(r))).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse { error: format!("managed room {id} not found") }),
        )
    })
}

async fn managed_rooms_create(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    Json(req): Json<ManagedRoomCreateRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, Json<ErrorResponse>)> {
    let id = req.id.trim().to_string();
    if id.is_empty() || id.len() > 128 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse { error: "managed room id must be 1..=128 chars".into() }),
        ));
    }
    let entry = crate::room_config::ManagedRoom {
        id: id.clone(),
        kind: req.kind,
        name: req.name,
        video: req.video,
        floor: req.floor,
    };
    state
        .room_config
        .create(entry)
        .map_err(|e| (StatusCode::CONFLICT, Json(ErrorResponse { error: e.to_string() })))?;
    crate::audit::log_event(crate::audit::AuditEvent::RoomConfigChanged {
        action: "create".into(),
        room_id: id.clone(),
        actor: claims.sub,
        detail: "managed room created".into(),
    });
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "room_id": id }))))
}

async fn managed_rooms_update(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<ManagedRoomUpdateRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    // bad kind label = 400 (the store's other Err shape is 404 not-found)
    if let Some(k) = &req.kind
        && mediaservo_common::room::RoomKind::parse(k).is_err()
    {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse { error: format!("unknown room kind '{k}'") }),
        ));
    }
    let entry = state
        .room_config
        .update(&id, req.kind, req.video, req.floor)
        .map_err(|e| (StatusCode::NOT_FOUND, Json(ErrorResponse { error: e.to_string() })))?;
    crate::audit::log_event(crate::audit::AuditEvent::RoomConfigChanged {
        action: "update".into(),
        room_id: id,
        actor: claims.sub,
        detail: format!("kind={} video={:?}", entry.kind, entry.video),
    });
    Ok(Json(serde_json::json!(entry)))
}

async fn managed_rooms_remove(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    let entry = state
        .room_config
        .remove(&id)
        .map_err(|e| (StatusCode::NOT_FOUND, Json(ErrorResponse { error: e.to_string() })))?;
    crate::audit::log_event(crate::audit::AuditEvent::RoomConfigChanged {
        action: "remove".into(),
        room_id: id.clone(),
        actor: claims.sub,
        detail: format!("kind={} removed", entry.kind),
    });
    Ok(Json(serde_json::json!({ "removed": true, "room_id": id })))
}

/// GET /api/admin/ice-servers — coturn short-term credentials (P4-5, ADJ-3=A:
/// the auth_middleware gate as-is, admin/dispatcher). Empty secret = TURN
/// disabled: the response carries empty uris and callers skip TURN entirely
/// (LAN deployments). The credential is stateless HMAC — coturn validates it
/// against the same secret on the relay request.
async fn ice_servers(State(state): State<AdminState>) -> Json<serde_json::Value> {
    let uris: Vec<String> = state
        .turn_uris
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Json(
        crate::turn::issue(&state.turn_secret, state.turn_ttl_secs, now, &uris)
            .unwrap_or_else(|| serde_json::json!({ "uris": [] })),
    )
}

/// Dispatcher operational read allowlist (C7/AU-D5): everything else admin-only.
fn dispatcher_allowed(method: &axum::http::Method, path: &str) -> bool {
    if method == axum::http::Method::POST && path == "/api/admin/evidence" {
        return true;
    }
    if method != axum::http::Method::GET {
        return false;
    }
    let exact = [
        "/api/admin/rooms",
        "/api/admin/devices",
        "/api/admin/stats",
        "/api/admin/status",
        "/api/admin/diagnostics",
        "/api/admin/diagnostics/status",
        "/api/admin/floor",
        "/api/admin/managed-rooms",
        "/api/admin/ice-servers",
        "/api/admin/events",
        "/api/admin/sfu/rooms",
        "/api/admin/sfu/stats",
    ];
    if exact.contains(&path) {
        return true;
    }
    path.starts_with("/api/admin/rooms/")
        || path.starts_with("/api/admin/floor/")
        || path.starts_with("/api/admin/managed-rooms/")
}

/// Admin API all-route auth middleware: Cookie/Bearer + CSRF/Origin + live revocation + RBAC.
#[allow(clippy::result_large_err)] // axum middleware signature: Err must be the response value
async fn auth_middleware(
    State(state): State<AdminState>,
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response, Response> {
    let principal = auth_api::authenticate_request(&req, &state).map_err(|e| e.into_response())?;
    let claims = principal.claims;
    let role = claims.role.as_deref().unwrap_or("");
    let is_admin = role == "admin";
    if !is_admin && role != "dispatcher" {
        crate::audit::log_event(crate::audit::AuditEvent::AuthorizationDenied {
            action: "admin_api".into(),
            peer_id: claims.sub.clone(),
            detail: format!("role {role:?} not allowed on admin API (path={})", req.uri().path()),
        });
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(ErrorResponse { error: "admin or dispatcher role required".into() }),
        )
            .into_response());
    }
    if !is_admin {
        let method = req.method().clone();
        let path = req.uri().path().to_string();
        if !dispatcher_allowed(&method, &path) {
            let detail = "dispatcher role is not allowed on this endpoint";
            tracing::warn!("admin API denied: {detail} (path={path})");
            crate::audit::log_event(crate::audit::AuditEvent::AuthorizationDenied {
                action: "admin_api".into(),
                peer_id: claims.sub.clone(),
                detail: format!("{detail} (path={path})"),
            });
            return Err((StatusCode::FORBIDDEN, Json(ErrorResponse { error: detail.into() }))
                .into_response());
        }
    }
    req.extensions_mut().insert(claims);
    Ok(next.run(req).await)
}

// ── Handlers ────────────────────────────────────────────────────────────────

async fn list_rooms(State(state): State<AdminState>) -> Json<serde_json::Value> {
    let devices = state.signaling.room_manager.list_devices(&state.signaling.status_registry);
    let rooms = state.signaling.room_manager.list_rooms();
    Json(serde_json::json!({
        "devices": devices,
        "rooms": rooms,
    }))
}

async fn get_room(
    State(state): State<AdminState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    match state.signaling.room_manager.get_room(&id) {
        Some(room) => Ok(Json(serde_json::json!(room))),
        None => Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse { error: format!("room {} not found", id) }),
        )),
    }
}

async fn remove_room(
    State(state): State<AdminState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    let removed = state.signaling.room_manager.remove_room(&id);
    if removed {
        let _ = state.event_tx.send(
            serde_json::to_string(&AdminEvent::DeviceOffline {
                device_id: id.clone(),
                timestamp: event_ts!(),
            })
            .unwrap_or_default(),
        );
        Ok(Json(serde_json::json!({"removed": id})))
    } else {
        Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse { error: format!("room {} not found", id) }),
        ))
    }
}

async fn kick_peer(
    State(state): State<AdminState>,
    Path(peer_id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    // Search all rooms for the peer and kick them
    let rooms = state.signaling.room_manager.list_rooms();
    let mut found = false;
    let mut room_ids = Vec::new();

    for room in &rooms {
        if room.host.as_deref() == Some(&peer_id)
            || room.remote.as_deref() == Some(&peer_id)
            || room.consumers.iter().any(|c| c.peer_id == peer_id)
        {
            room_ids.push(room.id.clone());
            found = true;
        }
    }

    if found {
        for rid in &room_ids {
            state.signaling.room_manager.leave_room(rid, &peer_id);
        }
        let _ = state.event_tx.send(
            serde_json::to_string(&AdminEvent::ConsumerLeave {
                peer_id: peer_id.clone(),
                device_id: String::new(),
                stream_id: String::new(),
                timestamp: event_ts!(),
            })
            .unwrap_or_default(),
        );
        Ok(Json(serde_json::json!({"kicked": peer_id, "from_rooms": room_ids})))
    } else {
        Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse { error: format!("peer {} not found in any room", peer_id) }),
        ))
    }
}

async fn stats(State(state): State<AdminState>) -> Json<StatsResponse> {
    let active_rooms = state.signaling.room_manager.active_rooms();
    let total_peers = state.signaling.room_manager.get_peer_count();
    let active_connections = state.signaling.active_connections();

    Json(StatsResponse { active_rooms, total_peers, active_connections })
}

/// H3: multi-vehicle monitoring view data source -- full StatusRegistry snapshot (latest StatusReport per room).
async fn list_status(State(state): State<AdminState>) -> Json<serde_json::Value> {
    let vehicles = state
        .signaling
        .status_registry
        .list()
        .into_iter()
        .map(|(room_id, report)| serde_json::json!({ "room_id": room_id, "report": report }))
        .collect::<Vec<_>>();
    Json(serde_json::json!({ "vehicles": vehicles }))
}

/// H3: audio conference panel data source -- SFU room list summary (participants/producers/consumers + ids).
#[cfg(feature = "sfu-mediasoup")]
async fn sfu_rooms(State(state): State<AdminState>) -> Json<serde_json::Value> {
    let rooms = state.sfu_manager.list_rooms();
    Json(serde_json::json!({ "rooms": rooms }))
}

/// H3: SfuStats REST query (mirrors the WS signaling SfuStatsRequest -- the management-plane path of the H2 protocol).
/// Query params: ?producer_id=X or ?consumer_id=X (either).
#[cfg(feature = "sfu-mediasoup")]
/// H2: SfuStats REST query (mirrors the WS signaling SfuStatsRequest -- the management-plane path of the H2 protocol).
/// Query params: `?producer_id=X` or `?consumer_id=X` = single entry (with transport observation enrichment);
/// **both absent = list mode** (optional `?room=<id>` filter) -- weaknet-harness T1 cut A/B:
/// the old "no query -> 400" semantics was re-judged (pinned test re-judged with it); 400 is kept only for dual-id ambiguity.
#[cfg(feature = "sfu-mediasoup")]
async fn sfu_stats(
    State(state): State<AdminState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    let producer_id = params.get("producer_id").cloned();
    let consumer_id = params.get("consumer_id").cloned();
    if producer_id.is_some() && consumer_id.is_some() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "producer_id and consumer_id are mutually exclusive".into(),
            }),
        ));
    }
    let base = if let Some(pid) = producer_id {
        let (kind, bytes, packets, score) =
            state.sfu_manager.producer_stats(&pid).await.map_err(|e| {
                tracing::error!("admin sfu_stats producer failed: {e}");
                (StatusCode::NOT_FOUND, Json(ErrorResponse { error: e }))
            })?;
        (
            pid.clone(),
            serde_json::json!({
                "producer_id": pid, "consumer_id": None::<String>,
                "kind": kind, "byte_count": bytes, "packet_count": packets, "score": score,
            }),
        )
    } else if let Some(cid) = consumer_id {
        let (kind, bytes, packets, score) =
            state.sfu_manager.consumer_stats(&cid).await.map_err(|e| {
                tracing::error!("admin sfu_stats consumer failed: {e}");
                (StatusCode::NOT_FOUND, Json(ErrorResponse { error: e }))
            })?;
        (
            cid.clone(),
            serde_json::json!({
                "producer_id": None::<String>, "consumer_id": cid,
                "kind": kind, "byte_count": bytes, "packet_count": packets, "score": score,
            }),
        )
    } else {
        // List mode (cut A): transport-level observation rows for all streams, optional room filter.
        let room = params.get("room").cloned();
        let streams = state
            .sfu_manager
            .list_stream_stats(room.as_deref(), &|r: &str| state.signaling.room_owner_of(r))
            .await;
        tracing::info!("admin sfu_stats: list mode room={room:?} → {} entries", streams.len());
        return Ok(Json(serde_json::json!({ "streams": streams })));
    };
    let (qid, mut result) = base;
    // v5 on-demand: frozen producer observability fields (also for always producers).
    if let Some(pid) = result.get("producer_id").and_then(|v| v.as_str()).map(str::to_string) {
        let hub = &state.signaling.on_demand;
        let exists = state.sfu_manager.producer_exists(&pid);
        let transport_state = state.sfu_manager.producer_transport_state(&pid);
        let (packets, bytes) = hub.rtp_totals(&pid);
        let consume_recv_us = hub.consume_recv_us(&pid);
        let observed = hub
            .observed_state(&pid)
            .await
            .map(|s| s.as_str().to_string())
            .unwrap_or_else(|| "dormant".to_string());
        let dormant_ack_ts_us = hub.dormant_ack_ts_us(&pid);
        if let Some(obj) = result.as_object_mut() {
            obj.insert("producer_exists".to_string(), serde_json::json!(exists));
            obj.insert("transport_state".to_string(), serde_json::json!(transport_state));
            obj.insert("rtp_packets_total".to_string(), serde_json::json!(packets));
            obj.insert("rtp_bytes_total".to_string(), serde_json::json!(bytes));
            obj.insert("consume_recv_us".to_string(), serde_json::json!(consume_recv_us));
            obj.insert("demand_observed_state".to_string(), serde_json::json!(observed));
            obj.insert("dormant_ack_ts_us".to_string(), serde_json::json!(dormant_ack_ts_us));
        }
    }
    // Cut B: per-ID mode goes through the list observation surface and gains the transport fields (not found -> keep the base fields, no downgrade).
    const T_FIELDS: [&str; 8] = [
        "transport_id",
        "local_port",
        "remote_ip",
        "remote_port",
        "rtp_packet_loss_sent",
        "rtp_packet_loss_received",
        "available_outgoing_bitrate",
        "available_incoming_bitrate",
    ];
    // B2 (2026-12-01): single-stream lookup does 2 worker RPCs (transport + stream) instead of
    // walking the whole observation table on every admin query.
    match state
        .sfu_manager
        .stream_stat_by_id(&qid, &|r: &str| state.signaling.room_owner_of(r))
        .await
    {
        Some(row) => {
            if let Some(obj) = result.as_object_mut() {
                for k in T_FIELDS {
                    if let Some(val) = row.get(k) {
                        obj.insert(k.to_string(), val.clone());
                    }
                }
            }
        }
        None => {
            tracing::debug!("admin sfu_stats: {qid} has no transport observation row (race/closed)")
        }
    }
    // C15: response-path logging (successful queries also leave a trace, visible to ops).
    tracing::info!(
        "admin sfu_stats: {qid} → {} bytes / {} packets",
        result["byte_count"],
        result["packet_count"]
    );
    Ok(Json(result))
}

#[derive(Serialize)]
struct ServerConfigResponse {
    listen_host: String,
    listen_port: u16,
    rate_limit: u32,
    room_capacity: usize,
    consumer_limit_per_stream: usize,
    session_ttl_secs: u64,
    oidc_session_ttl_secs: u64,
    auth_mode: &'static str,
    provider_id: Option<String>,
    tls_enabled: bool,
    allow_insecure_http: bool,
}

async fn server_config(State(state): State<AdminState>) -> Json<ServerConfigResponse> {
    let (auth_mode, provider_id) = match &state.auth.oidc {
        Some(oidc) => ("oidc", Some(oidc.cfg.provider_id.clone())),
        None => ("local", None),
    };
    Json(ServerConfigResponse {
        listen_host: state.listen_host.clone(),
        listen_port: state.listen_port,
        rate_limit: state.rate_limit,
        room_capacity: state.room_capacity,
        consumer_limit_per_stream: state.consumer_limit_per_stream,
        session_ttl_secs: state.auth.session_ttl_secs,
        oidc_session_ttl_secs: state.auth.oidc_session_ttl_secs,
        auth_mode,
        provider_id,
        tls_enabled: state.auth.cookie_secure,
        allow_insecure_http: state.auth.allow_insecure_http,
    })
}

async fn ws_events(
    ws: WebSocketUpgrade,
    State(state): State<AdminState>,
    headers: HeaderMap,
) -> Response {
    if headers.contains_key("origin") && !auth_api::origin_ok(&headers, &state.auth) {
        return (StatusCode::FORBIDDEN, "cross-origin websocket rejected").into_response();
    }
    ws.on_upgrade(move |socket| handle_ws_events(socket, state)).into_response()
}

#[cfg(feature = "sfu-mediasoup")]
use mediaservo_common::protocol::{SignalingMessage, TransportDirection};

async fn handle_ws_events(socket: WebSocket, state: AdminState) {
    let (mut ws_sender, mut ws_receiver) = socket.split();
    let mut rx = state.event_tx.subscribe();

    // SFU routing for admin WS (create transports, consume)
    #[cfg(feature = "sfu-mediasoup")]
    let sfu = std::sync::Arc::clone(&state.sfu_manager);

    loop {
        tokio::select! {
            event = rx.recv() => {
                match event {
                    Ok(msg) => {
                        if ws_sender.send(Message::Text(msg)).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        tracing::warn!("Admin WS: lagged behind by {} events", n);
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = ws_receiver.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        // Try to parse and route SFU messages
                        #[cfg(feature = "sfu-mediasoup")]
                        {
                            if let Ok(sig) = serde_json::from_str::<SignalingMessage>(&text) {
                                handle_admin_sfu(&sig, &sfu, &mut ws_sender).await;
                                continue;
                            }
                        }
                        // Non-SFU message on admin WS — ignore
                        let _ = text;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
        }
    }
}

/// Handle SFU messages from admin WebSocket — call SfuManager directly.
#[cfg(feature = "sfu-mediasoup")]
async fn handle_admin_sfu(
    msg: &SignalingMessage,
    sfu: &crate::sfu::SfuManager,
    ws_sender: &mut futures_util::stream::SplitSink<WebSocket, Message>,
) -> bool {
    match msg {
        SignalingMessage::CreateWebRtcTransport { room_id, peer_id, direction } => {
            let dir_str = match direction {
                TransportDirection::Send => "send",
                TransportDirection::Recv => "recv",
            };
            tracing::info!(
                "Admin SFU: creating {} transport for peer {} in room {}",
                dir_str,
                peer_id,
                room_id
            );
            match sfu.create_webrtc_transport(room_id, peer_id, dir_str).await {
                Ok(created) => {
                    let response = SignalingMessage::WebRtcTransportCreated {
                        room_id: room_id.clone(),
                        peer_id: peer_id.clone(),
                        transport_id: created.transport_id,
                        ice_parameters: created.ice_parameters,
                        dtls_parameters: created.dtls_parameters,
                        ice_candidates: Some(created.ice_candidates),
                        sctp_parameters: created.sctp_parameters,
                    };
                    let _ = ws_sender
                        .send(Message::Text(serde_json::to_string(&response).unwrap()))
                        .await;
                }
                Err(e) => {
                    let error = SignalingMessage::Error {
                        code: 5000,
                        message: format!("Transport creation failed: {e}"),
                    };
                    let _ =
                        ws_sender.send(Message::Text(serde_json::to_string(&error).unwrap())).await;
                }
            }
            true
        }
        SignalingMessage::ConnectWebRtcTransport {
            room_id,
            peer_id,
            transport_id,
            dtls_parameters,
        } => {
            match sfu
                .connect_transport(room_id, peer_id, transport_id, dtls_parameters.clone())
                .await
            {
                Ok(()) => {
                    tracing::info!(
                        "Admin SFU: transport {transport_id} connected for peer {peer_id}"
                    );
                    let response =
                        SignalingMessage::Error { code: 0, message: "transport_connected".into() };
                    let _ = ws_sender
                        .send(Message::Text(serde_json::to_string(&response).unwrap()))
                        .await;
                }
                Err(e) => {
                    tracing::error!("Admin SFU: connect transport failed: {e}");
                    let response = SignalingMessage::Error {
                        code: 5000,
                        message: format!("Connect failed: {e}"),
                    };
                    let _ = ws_sender
                        .send(Message::Text(serde_json::to_string(&response).unwrap()))
                        .await;
                }
            }
            true
        }
        SignalingMessage::Consume {
            room_id,
            peer_id,
            producer_id,
            rtp_capabilities,
            transport_id,
        } => {
            // PIT-65: use the message peer_id (unique per connection), not a hardcoded admin -- multi-connection isolation
            match sfu
                .create_consumer(
                    room_id,
                    peer_id,
                    producer_id,
                    rtp_capabilities.clone(),
                    transport_id.as_deref(),
                )
                .await
            {
                Ok(result) => {
                    let response = SignalingMessage::Consumed {
                        room_id: room_id.clone(),
                        consumer_id: result.consumer_id,
                        producer_id: result.producer_id,
                        kind: result.kind,
                        rtp_parameters: result.rtp_parameters_json,
                    };
                    let _ = ws_sender
                        .send(Message::Text(serde_json::to_string(&response).unwrap()))
                        .await;
                }
                Err(e) => {
                    let error = SignalingMessage::Error {
                        code: 5000,
                        message: format!("Consumer creation failed: {e}"),
                    };
                    let _ =
                        ws_sender.send(Message::Text(serde_json::to_string(&error).unwrap())).await;
                }
            }
            true
        }
        _ => false,
    }
}
// ── Bootstrap ───────────────────────────────────────────────────────────────

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
#[allow(unused_mut)]
pub(crate) mod tests {
    use super::*;
    use axum::body::Body;
    use http::{Method, Request, StatusCode};
    use tower::util::ServiceExt;

    #[cfg(feature = "sfu-mediasoup")]
    pub(crate) async fn make_state() -> AdminState {
        let sfu = Arc::new(
            crate::sfu::SfuManager::new_with_port(crate::sfu::random_udp_port()).await.unwrap(),
        );
        let signaling = crate::signaling::SignalingServer::new(sfu.clone(), 65536, None);
        let (event_tx, _) = broadcast::channel(256);
        AdminState {
            signaling,
            event_tx,
            admin_jwt_secret: Some("test-admin-secret-32-byte-min".into()),
            listen_host: "0.0.0.0".into(),
            listen_port: 9800,
            rate_limit: 100,
            room_capacity: 10,
            consumer_limit_per_stream: 50,
            accounts: Arc::new(AccountRegistry::empty()),
            accounts_path: "/tmp/mediaservo-test-accounts.yaml".into(),
            config_path: "/tmp/mediaservo-test-server.yaml".into(),
            device_registry: Arc::new(DeviceRegistry::empty()),
            devices_path: "/tmp/mediaservo-test-devices.yaml".into(),
            api_registry: Arc::new(crate::apikeys::ApiKeyRegistry::empty()),
            api_keys_path: format!("/tmp/ms-apikeys-{}.yaml", uuid::Uuid::new_v4()),
            api_token_ttl_secs: 3600,
            room_config: std::sync::Arc::new(crate::room_config::RoomConfigStore::empty_with_path(
                format!("/tmp/ms-rooms-test-{}.yaml", uuid::Uuid::new_v4()),
            )),
            turn_secret: String::new(),
            turn_uris: String::new(),
            turn_ttl_secs: 3600,
            sfu_manager: sfu,
            auth: std::sync::Arc::new(mediaservo_server::session::AuthRuntime::for_test(Some("test-admin-secret-32-byte-min"))),
        }
    }
    #[cfg(not(feature = "sfu-mediasoup"))]
    pub(crate) async fn make_state() -> AdminState {
        let signaling = crate::signaling::SignalingServer::new(65536, None);
        let (event_tx, _) = broadcast::channel(256);
        AdminState {
            signaling,
            event_tx,
            admin_jwt_secret: Some("test-admin-secret-32-byte-min".into()),
            listen_host: "0.0.0.0".into(),
            listen_port: 9800,
            rate_limit: 100,
            room_capacity: 10,
            consumer_limit_per_stream: 50,
            accounts: Arc::new(AccountRegistry::empty()),
            accounts_path: "/tmp/mediaservo-test-accounts.yaml".into(),
            config_path: "/tmp/mediaservo-test-server.yaml".into(),
            device_registry: Arc::new(DeviceRegistry::empty()),
            devices_path: "/tmp/mediaservo-test-devices.yaml".into(),
            api_registry: Arc::new(crate::apikeys::ApiKeyRegistry::empty()),
            api_keys_path: format!("/tmp/ms-apikeys-{}.yaml", uuid::Uuid::new_v4()),
            api_token_ttl_secs: 3600,
            room_config: std::sync::Arc::new(crate::room_config::RoomConfigStore::empty_with_path(
                format!("/tmp/ms-rooms-test-{}.yaml", uuid::Uuid::new_v4()),
            )),
            turn_secret: String::new(),
            turn_uris: String::new(),
            turn_ttl_secs: 3600,
            auth: std::sync::Arc::new(mediaservo_server::session::AuthRuntime::for_test(Some("test-admin-secret-32-byte-min"))),
        }
    }

    /// Shared by rooms and other cross-module integration tests: a valid JWT with any sub/role.
    #[cfg(test)]
    pub(crate) fn token_of_role(state: &AdminState, user: &str, role: Option<&str>) -> String {
        let now =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
                as usize;
        let claims = JwtClaims {
            sub: user.into(),
            iat: now,
            exp: now + 3600,
            role: role.map(str::to_string),
            vehicles: None,
        
            ..Default::default()};
        jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret(
                state.admin_jwt_secret.as_deref().unwrap().as_bytes(),
            ),
        )
        .unwrap()
    }

    pub(crate) fn admin_token(state: &AdminState) -> String {
        let _jwt = JwtAuth::new(state.admin_jwt_secret.as_deref().unwrap());
        // ponytail: manually encode with role since sign() doesn't accept role
        let now =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
                as usize;
        let claims = JwtClaims {
            sub: "admin".into(),
            iat: now,
            exp: now + 3600,
            role: Some("admin".into()),
            vehicles: None,
        
            ..Default::default()};
        jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret(
                state.admin_jwt_secret.as_deref().unwrap().as_bytes(),
            ),
        )
        .unwrap()
    }

    // ── Floor REST (P4-1) ─────────────────────────────────────────────────

    fn seed_floor_room(state: &AdminState, room: &str) {
        state.signaling.floor_rooms.insert(
            room.to_string(),
            Arc::new(tokio::sync::Mutex::new(crate::floor::FloorRoom::new(
                room,
                mediaservo_common::floor::FloorMode::Exclusive,
                mediaservo_common::floor::FloorLimits::default(),
            ))),
        );
    }

    #[tokio::test]
    async fn evidence_retain_list_download_delete_roundtrip() {
        let mut state = make_state().await;
        let token = admin_token(&state);
        let app = admin_router(state);
        let hdr = |m: Method, uri: &str| {
            Request::builder()
                .method(m)
                .uri(uri)
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::from(vec![1u8, 2, 3, 4]))
                .unwrap()
        };
        // declare (consent recorded) -- unique room keeps parallel tests independent
        let resp = app
            .clone()
            .oneshot(hdr(Method::POST, "/api/admin/evidence?room_id=ev-test&label=spurt"))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);
        let body = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let id = v["item"]["id"].as_str().unwrap().to_string();
        assert_eq!(
            v["item"]["retain_until"].as_u64().unwrap() - v["item"]["ts"].as_u64().unwrap(),
            7 * 24 * 3600
        );
        // list shows it with the honest source mark
        let resp = app.clone().oneshot(hdr(Method::GET, "/api/admin/evidence")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["source"], "server-disk");
        assert!(v["items"].as_array().unwrap().iter().any(|i| i["id"] == id.as_str()));
        // download returns the raw bytes
        let resp = app
            .clone()
            .oneshot(hdr(Method::GET, &format!("/api/admin/evidence/{id}")))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        assert_eq!(&body[..], &[1u8, 2, 3, 4]);
        // withdraw (irreversible clear)
        let resp = app
            .clone()
            .oneshot(hdr(Method::DELETE, &format!("/api/admin/evidence/{id}")))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let resp =
            app.oneshot(hdr(Method::GET, &format!("/api/admin/evidence/{id}"))).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn audit_list_returns_recent_events() {
        let mut state = make_state().await;
        let token = admin_token(&state);
        let app = admin_router(state);
        crate::audit::log_event(crate::audit::AuditEvent::AuthFailure {
            peer_id: "p-x".into(),
            reason: "probe".into(),
        });
        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/audit")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["source"], "core-in-memory");
        assert!(v["events"].as_array().unwrap().iter().any(|e| {
            e["kind"] == "auth_failure" && e["reason"] == "probe" && e["ts"].is_u64()
        }));
    }

    #[tokio::test]
    async fn floor_rest_404_when_room_not_designated() {
        let mut state = make_state().await;
        state.signaling.floor_enabled = true;
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/floor/not-designated")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn floor_index_lists_every_seeded_room_with_derived_state() {
        let mut state = make_state().await;
        state.signaling.floor_enabled = true;
        seed_floor_room(&state, "talk-beta");
        seed_floor_room(&state, "talk-alpha");
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/floor")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let rooms = v["rooms"].as_array().unwrap();
        assert_eq!(rooms.len(), 2, "one row per seeded room");
        assert_eq!(rooms[0]["room_id"], "talk-alpha", "sorted by room id");
        assert_eq!(rooms[1]["room_id"], "talk-beta");
        for r in rooms {
            assert_eq!(r["state"], "idle");
            assert_eq!(r["roster_count"], 0);
            assert!(
                r["name"].is_null(),
                "no managed-room entry -> null, the board falls back to the id"
            );
            assert!(r["queue"].as_array().unwrap().is_empty());
        }
        assert_eq!(v["floor_enabled"], true);
    }

    #[tokio::test]
    async fn floor_index_reports_roster_count_without_joining() {
        let mut state = make_state().await;
        state.signaling.floor_enabled = true;
        seed_floor_room(&state, "talk-alpha");
        let inner = dashmap::DashMap::new();
        for peer in ["p1", "p2"] {
            inner.insert(
                peer.to_string(),
                crate::signaling::RosterEntry {
                    observer: false,
                    username: Some(peer.into()),
                    role: None,
                    device_id: None,
                    sender: None,
                },
            );
        }
        state.signaling.roster.insert("talk-alpha".to_string(), inner);
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/floor")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["rooms"][0]["roster_count"], 2);
    }

    #[tokio::test]
    async fn floor_index_does_not_count_consumer_observers() {
        let mut state = make_state().await;
        state.signaling.floor_enabled = true;
        seed_floor_room(&state, "talk-alpha");
        let inner = dashmap::DashMap::new();
        // One real participant plus the board's own read-only viewer connection:
        // the aggregate must report 1, not 2 (D295 observer rule).
        inner.insert(
            "p1".to_string(),
            crate::signaling::RosterEntry {
                observer: false,
                username: Some("field.03".into()),
                role: None,
                device_id: None,
                sender: None,
            },
        );
        inner.insert(
            "viewer".to_string(),
            crate::signaling::RosterEntry {
                observer: true,
                username: Some("admin".into()),
                role: None,
                device_id: None,
                sender: None,
            },
        );
        state.signaling.roster.insert("talk-alpha".to_string(), inner);
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/floor")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            v["rooms"][0]["roster_count"], 1,
            "the board's own consumer connection must not inflate the count"
        );
    }

    #[tokio::test]
    async fn floor_index_counts_people_not_connections() {
        // V59 (A6): one web client opens TWO connections to a room (a listening
        // consumer plus a producing one). Both are participants -- only the board's
        // explicit `?observe=1` connection is an observer -- and they must collapse
        // to one person, otherwise "N in room" reads 2 for a single human.
        let mut state = make_state().await;
        state.signaling.floor_enabled = true;
        seed_floor_room(&state, "talk-alpha");
        let inner = dashmap::DashMap::new();
        for peer in ["listen-1", "produce-1"] {
            inner.insert(
                peer.to_string(),
                crate::signaling::RosterEntry {
                    observer: false,
                    username: Some("dispatch.a".into()),
                    role: None,
                    device_id: None,
                    sender: None,
                },
            );
        }
        state.signaling.roster.insert("talk-alpha".to_string(), inner);
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/floor")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            v["rooms"][0]["roster_count"], 1,
            "two connections from one account are one person"
        );
    }

    #[tokio::test]
    async fn floor_index_uses_the_managed_room_display_name() {
        // V59 P5: the aggregate used to hardcode `name: null`; the display name now
        // comes from the managed room entry (rooms.yaml `name:`), falling back to
        // null so the board keeps showing the room id.
        let mut state = make_state().await;
        state.signaling.floor_enabled = true;
        seed_floor_room(&state, "talk-named");

        let dir = std::env::temp_dir().join(format!("msrv-v59-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rooms.yaml");
        std::fs::write(&path, "rooms: []\n").unwrap();
        state.room_config = std::sync::Arc::new(
            crate::room_config::RoomConfigStore::load(&path).expect("temp rooms file"),
        );
        state
            .room_config
            .create(crate::room_config::ManagedRoom {
                id: "talk-named".into(),
                kind: "talk".into(),
                name: Some("Alpha · Gate crew".into()),
                video: None,
                floor: None,
            })
            .expect("create managed room");

        let token = admin_token(&state);
        let app = admin_router(state);
        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/floor")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["rooms"][0]["name"], "Alpha · Gate crew");
    }

    #[tokio::test]
    async fn floor_rest_disabled_gate_404s_even_when_seeded() {
        let mut state = make_state().await;
        state.signaling.floor_enabled = false; // the MEDIASERVO_FLOOR_ENABLED gate
        seed_floor_room(&state, "talk-rest");
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/floor/talk-rest")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn floor_rest_get_snapshot_empty_room() {
        let mut state = make_state().await;
        state.signaling.floor_enabled = true;
        seed_floor_room(&state, "talk-rest");
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/floor/talk-rest")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["mode"], "exclusive");
        assert_eq!(v["grants"], serde_json::json!([]));
        assert!(v["generation"].is_u64());
        // SB-2 (J3=C): dispatch design defaults — hybrid cap 2 / queue 8 / hold 30 s
        assert_eq!(v["limits"]["max_peers"], serde_json::json!(2));
        assert_eq!(v["limits"]["max_queue"], serde_json::json!(8));
        assert_eq!(v["limits"]["max_hold_secs"], serde_json::json!(30));
    }

    #[tokio::test]
    async fn floor_rest_force_release_lifecycle() {
        let mut state = make_state().await;
        state.signaling.floor_enabled = true;
        seed_floor_room(&state, "talk-rest");
        let token = admin_token(&state);

        // seat a holder directly through the reducer (no WS session needed);
        // clone the Arc inside this block so the DashMap Ref cannot outlive it
        // (borrow checker: Ref + .await + later `state` move never overlap)
        // -- BEFORE admin_router(state), which moves the state.
        let room = {
            let entry = state.signaling.floor_rooms.get("talk-rest").unwrap();
            Arc::clone(entry.value())
        };
        room.lock().await.apply(mediaservo_common::floor::FloorEvent::Request {
            peer: "op-1".into(),
            priority: 0,
            preempt: false,
        });

        let app = admin_router(state);

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/floor/talk-rest/force-release")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["grants"], serde_json::json!([]), "holder dropped");

        // forcing an idle floor is a client bug: fail loud (409), not a no-op
        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/floor/talk-rest/force-release")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn floor_rest_mute_and_mode_mutations() {
        let mut state = make_state().await;
        state.signaling.floor_enabled = true;
        seed_floor_room(&state, "talk-rest");
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/floor/talk-rest/mute")
                    .header("Authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from("{\"peer_id\":\"p9\",\"muted\":true}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["muted"], serde_json::json!(["p9"]));

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/floor/talk-rest/mode")
                    .header("Authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from("{\"mode\":\"open\"}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["mode"], "open");
    }

    #[tokio::test]
    async fn floor_rest_dispatcher_reads_but_cannot_mutate() {
        let mut state = make_state().await;
        state.signaling.floor_enabled = true;
        seed_floor_room(&state, "talk-rest");
        let dtoken = token_of_role(&state, "disp1", Some("dispatcher"));
        let app = admin_router(state);

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/floor/talk-rest")
                    .header("Authorization", format!("Bearer {dtoken}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "dispatcher may read");

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/floor/talk-rest/force-release")
                    .header("Authorization", format!("Bearer {dtoken}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "dispatcher is read-only");
    }

    #[tokio::test]
    async fn floor_rest_floorchanged_push_within_1s() {
        let mut state = make_state().await;
        state.signaling.floor_enabled = true;
        seed_floor_room(&state, "talk-rest");
        let token = admin_token(&state);
        // the console consumes the same channel as AdminState.event_tx (main.rs
        // wires them from signaling.admin_events()); subscribe there directly.
        let mut rx = state.signaling.admin_events().subscribe();
        let app = admin_router(state);

        let started = std::time::Instant::now();
        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/floor/talk-rest/mode")
                    .header("Authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from("{\"mode\":\"open\"}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let raw = tokio::time::timeout(std::time::Duration::from_secs(1), rx.recv())
            .await
            .expect("FloorChanged within 1s (acceptance)")
            .expect("channel open");
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["type"], "floor_changed");
        assert_eq!(v["room_id"], "talk-rest");
        assert!(v["generation"].is_u64());
        assert!(v["summary"].as_str().unwrap().contains("holder=idle"));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn managed_rooms_crud_lifecycle_and_live_resolve() {
        // SB-2: serialize against room_config tests — set_managed_rooms is a
        // process-global REPLACE and parallel stores race the live-resolve asserts.
        let _rooms_guard =
            crate::room_config::ROOM_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = make_state().await;
        let token = admin_token(&state);
        let app = admin_router(state);

        // POST create (201) — id deliberately lacks the talk- prefix so the
        // live-resolve assertion can distinguish table truth from inference
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/managed-rooms")
                    .header("Authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from("{\"id\":\"ops-crud\",\"kind\":\"talk\"}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);

        // resolve authority synced WITHOUT a restart (config kind wins RM12):
        assert_eq!(
            mediaservo_common::room::resolve("ops-crud").kind,
            mediaservo_common::room::RoomKind::Talk,
        );

        // duplicate id -> 409
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/managed-rooms")
                    .header("Authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from("{\"id\":\"ops-crud\",\"kind\":\"view\"}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);

        // PUT update (kind + video) -> 200 with the fresh entry
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::PUT)
                    .uri("/api/admin/managed-rooms/ops-crud")
                    .header("Authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from("{\"kind\":\"meet\",\"video\":false}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["kind"], "meet");
        assert_eq!(v["video"], serde_json::json!(false));

        // PUT unknown id -> 404
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::PUT)
                    .uri("/api/admin/managed-rooms/nope")
                    .header("Authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from("{\"kind\":\"view\"}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        // GET one -> 200
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/managed-rooms/ops-crud")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        // DELETE -> 200, then 404; resolve falls back to inference (ops-crud
        // has no prefix → meet)
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri("/api/admin/managed-rooms/ops-crud")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            mediaservo_common::room::resolve("ops-crud").kind,
            mediaservo_common::room::RoomKind::Meet,
            "removal re-syncs the table: inference restored"
        );
        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri("/api/admin/managed-rooms/ops-crud")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        mediaservo_common::room::clear_managed_rooms();
    }

    #[tokio::test]
    async fn ice_servers_disabled_then_enabled_shape() {
        let mut state = make_state().await;
        let token = admin_token(&state);
        let app = admin_router(state);

        // disabled (empty secret, the LAN default): empty uris, no credential
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/ice-servers")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v, serde_json::json!({ "uris": [] }), "disabled = empty uris");

        // enabled: real shape — username = expiry decimal, credential = base64
        let mut state2 = make_state().await;
        state2.turn_secret = "turn-secret-0123456789".into();
        state2.turn_uris = "turn:turn.example.com:3478?transport=udp".into();
        state2.turn_ttl_secs = 3600;
        let token2 = admin_token(&state2);
        let app2 = admin_router(state2);
        let response = app2
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/ice-servers")
                    .header("Authorization", format!("Bearer {token2}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["uris"][0], "turn:turn.example.com:3478?transport=udp");
        let username = v["username"].as_str().unwrap().parse::<u64>().unwrap();
        let now =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        assert!((username > now) && (username - now) <= 3601, "expiry = now + ttl");
        assert_eq!(v["credential"].as_str().unwrap().len(), 28, "base64(SHA1) = 28 chars");
        assert_eq!(v["ttl"], serde_json::json!(3600));
    }

    #[tokio::test]
    async fn stats_returns_200() {
        let state = super::tests::make_state().await;
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/stats")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    #[ignore = "auth temporarily disabled"]
    async fn stats_returns_401_without_token() {
        let state = super::tests::make_state().await;
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/stats")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    #[ignore = "auth temporarily disabled"]
    async fn stats_returns_401_with_invalid_token() {
        let state = super::tests::make_state().await;
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/stats")
                    .header("Authorization", "Bearer invalid-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    #[ignore = "auth temporarily disabled"]
    async fn stats_returns_503_without_secret() {
        let state = super::tests::make_state().await;
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/stats")
                    .header("Authorization", "Bearer whatever")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn list_rooms_returns_devices_and_rooms() {
        let state = super::tests::make_state().await;
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/rooms")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn get_room_returns_404_for_missing() {
        let state = super::tests::make_state().await;
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/rooms/nonexistent")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn remove_room_returns_404_for_missing() {
        let state = super::tests::make_state().await;
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri("/api/admin/rooms/nonexistent")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn kick_peer_returns_404_for_missing() {
        let state = super::tests::make_state().await;
        let token = admin_token(&state);
        let app = admin_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri("/api/admin/peers/nonexistent")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn admin_event_serialization() {
        let ev = AdminEvent::DeviceOnline {
            device_id: "dev-1".into(),
            timestamp: "2024-01-01T00:00:00Z".into(),
        };
        let json = serde_json::to_string(&ev).unwrap();
        assert!(json.contains(r#""type":"device_online""#));
        assert!(json.contains("dev-1"));
    }

    
}

// -- G3 tests: account login + role-based admin auth + config-push gate ------------------------

#[cfg(test)]
mod g3_tests {
    use super::*;
    use crate::accounts::hash_password;
    use axum::body::Body;
    use http::{Method, Request, StatusCode};
    use mediaservo_common::protocol::PeerRole;
    use tower::util::ServiceExt;

    fn accounts_yaml() -> String {
        let hash = hash_password("carol", "s3cret");
        format!(
            "accounts:\n  carol:\n    password_hash: \"{hash}\"\n    role: operator\n    vehicles: [\"ms-car1\"]\n  adm:\n    password_hash: \"{}\"\n    role: admin\n",
            hash_password("adm", "adm-secret")
        )
    }

    async fn make_state_with_accounts() -> AdminState {
        let mut s = super::tests::make_state().await;
        s.accounts = Arc::new(AccountRegistry::from_yaml(&accounts_yaml()).unwrap());
        s
    }

    fn operator_token(secret: &str) -> String {
        role_token(secret, "operator", Some(vec!["ms-car1".into()]))
    }

    fn dispatcher_token(secret: &str) -> String {
        role_token(secret, "dispatcher", None)
    }

    fn role_token(secret: &str, role: &str, vehicles: Option<Vec<String>>) -> String {
        let now =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
                as usize;
        let claims = mediaservo_common::auth::JwtClaims {
            sub: "u".into(),
            iat: now,
            exp: now + 3600,
            role: Some(role.into()),
            vehicles,
        
            ..Default::default()};
        jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret(secret.as_bytes()),
        )
        .unwrap()
    }

    fn login_request(body: &str) -> Request<Body> {
        Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    #[tokio::test]
    async fn login_success_issues_role_token_with_vehicles() {
        let state = make_state_with_accounts().await;
        let app = login_router(state.clone());

        let resp = app
            .oneshot(login_request(r#"{"username":"carol","password":"s3cret"}"#))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(resp.headers().get("cache-control").is_some_and(|v| v.to_str().unwrap().contains("no-store")));
        let cookie = resp
            .headers()
            .get("set-cookie")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        assert!(cookie.contains("ms_session_dev="), "expected dev session cookie: {cookie}");
        let token = cookie
            .split(';')
            .next()
            .and_then(|kv| kv.strip_prefix("ms_session_dev="))
            .unwrap();
        let body = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["username"], "carol");
        assert_eq!(json["role"], "operator");
        assert!(json.get("token").is_none(), "browser login must not return body token");
        let claims = state.auth.keys.verify(token, crate::session::TYP_SESSION).unwrap();
        assert_eq!(claims.sub, "carol");
        assert_eq!(claims.role.as_deref(), Some("operator"));
        assert_eq!(claims.vehicles.as_deref(), Some(&["ms-car1".to_string()][..]));
    }

    #[tokio::test]
    async fn login_wrong_password_and_unknown_user_identical_401() {
        let state = make_state_with_accounts().await;
        let app = login_router(state);

        let wrong = app
            .clone()
            .oneshot(login_request(r#"{"username":"carol","password":"wrong"}"#))
            .await
            .unwrap();
        let unknown = app
            .clone()
            .oneshot(login_request(r#"{"username":"nobody","password":"s3cret"}"#))
            .await
            .unwrap();
        assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(unknown.status(), StatusCode::UNAUTHORIZED);
        let wb = axum::body::to_bytes(wrong.into_body(), 1 << 20).await.unwrap();
        let ub = axum::body::to_bytes(unknown.into_body(), 1 << 20).await.unwrap();
        assert_eq!(
            wb, ub,
            "unknown-user and wrong-password responses must be byte-identical (anti-enumeration)"
        );
        assert!(String::from_utf8_lossy(&wb).contains("invalid credentials"));
    }

    #[tokio::test]
    async fn login_is_rate_limited() {
        // I3 review: burst beyond the burst limit -> 429 (GlobalKeyExtractor single bucket, test determinism)
        let state = make_state_with_accounts().await;
        let app = login_router(state);
        let mut statuses = Vec::new();
        for _ in 0..12 {
            let resp = app
                .clone()
                .oneshot(login_request(r#"{"username":"carol","password":"s3cret"}"#))
                .await
                .unwrap();
            statuses.push(resp.status());
        }
        let limited = statuses.iter().filter(|s| **s == StatusCode::TOO_MANY_REQUESTS).count();
        assert!(
            limited >= 2,
            "after the IP bucket is exhausted must be rate-limited (429), got: {statuses:?}"
        );
        // The first requests must not be 429 (the limiter exists but does not over-block normal logins)
        assert!(
            statuses[..10]
                .iter()
                .all(|s| *s != StatusCode::TOO_MANY_REQUESTS),
            "requests within the burst must not be rate-limited: {statuses:?}"
        );
    }

    #[tokio::test]
    async fn login_without_secret_503_and_without_accounts_401() {
        let mut state = super::tests::make_state().await; // no accounts
        let app = login_router(state.clone());
        let resp = app
            .oneshot(login_request(r#"{"username":"carol","password":"s3cret"}"#))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "empty registry always 401");

        state.accounts = Arc::new(AccountRegistry::from_yaml(&accounts_yaml()).unwrap());
        state.admin_jwt_secret = None;
        let app = login_router(state);
        let resp = app
            .oneshot(login_request(r#"{"username":"carol","password":"s3cret"}"#))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "runtime key set remains authoritative");
    }

    #[tokio::test]
    async fn config_push_admin_ok_operator_denied() {
        let state = make_state_with_accounts().await;
        state
            .signaling
            .room_manager
            .join_room("vehicle-1", "veh-peer", &PeerRole::Host)
            .expect("join host");
        // Room channel subscriber (the receiving end of an equivalent real vehicle WS connection -- push needs a receiver).
        let _rx = state.signaling.get_or_create_channel("vehicle-1").subscribe();
        let app = admin_router(state);
        let secret = "test-admin-secret-32-byte-min";

        // admin role (account adm) -> 200
        let admin_claims = mediaservo_common::auth::JwtClaims {
            sub: "adm".into(),
            iat: 1,
            exp: 9999999999,
            role: Some("admin".into()),
            vehicles: None,
        
            ..Default::default()};
        let admin_tok = jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &admin_claims,
            &jsonwebtoken::EncodingKey::from_secret(secret.as_bytes()),
        )
        .unwrap();
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/config/push")
                    .header("content-type", "application/json")
                    .header("Authorization", format!("Bearer {admin_tok}"))
                    .body(Body::from(
                        r#"{"room_id":"vehicle-1","config":"[[cameras]]\nid=\"cam0\"\n","version":3}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "admin config push must pass");

        // operator role -> 401 (middleware decides by role)
        let op_tok = operator_token(secret);
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/config/push")
                    .header("content-type", "application/json")
                    .header("Authorization", format!("Bearer {op_tok}"))
                    .body(Body::from(r#"{"room_id":"vehicle-1","config":"evil","version":4}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "operator config push must be denied");
    }

    #[tokio::test]
    async fn config_push_admin_no_host_404() {
        let state = make_state_with_accounts().await;
        let app = admin_router(state);
        let claims = mediaservo_common::auth::JwtClaims {
            sub: "adm".into(),
            iat: 1,
            exp: 9999999999,
            role: Some("admin".into()),
            vehicles: None,
        
            ..Default::default()};
        let admin_tok = jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret("test-admin-secret-32-byte-min".as_bytes()),
        )
        .unwrap();
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/config/push")
                    .header("content-type", "application/json")
                    .header("Authorization", format!("Bearer {admin_tok}"))
                    .body(Body::from(r#"{"room_id":"nope","config":"x"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    // -- H3: dispatcher read-only + new endpoints ---------------------------------------------

    #[tokio::test]
    async fn dispatcher_can_read_status() {
        let state = super::tests::make_state().await;
        let secret = state.admin_jwt_secret.clone().unwrap();
        let app = admin_router(state);
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/status")
                    .header("Authorization", format!("Bearer {}", dispatcher_token(&secret)))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "dispatcher can read the status view");
    }

    #[tokio::test]
    async fn dispatcher_readonly_write_denied() {
        let state = super::tests::make_state().await;
        let secret = state.admin_jwt_secret.clone().unwrap();
        let app = admin_router(state);
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri("/api/admin/rooms/ms-car1")
                    .header("Authorization", format!("Bearer {}", dispatcher_token(&secret)))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "dispatcher is denied write operations"
        );
    }

    #[tokio::test]
    async fn dispatcher_config_denied() {
        let state = super::tests::make_state().await;
        let secret = state.admin_jwt_secret.clone().unwrap();
        let app = admin_router(state);
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/config")
                    .header("Authorization", format!("Bearer {}", dispatcher_token(&secret)))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "config is admin-only");
    }

    #[tokio::test]
    async fn admin_can_delete_room() {
        let state = super::tests::make_state().await;
        let secret = state.admin_jwt_secret.clone().unwrap();
        let app = admin_router(state);
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri("/api/admin/rooms/ms-car1")
                    .header(
                        "Authorization",
                        format!("Bearer {}", role_token(&secret, "admin", None)),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::NOT_FOUND,
            "admin is not blocked by read-only (room missing -> 404, not 401)"
        );
    }

    #[tokio::test]
    async fn status_endpoint_returns_stored_reports() {
        let state = super::tests::make_state().await;
        use mediaservo_common::protocol::SignalStatusJson;
        let report = mediaservo_common::protocol::SignalingMessage::StatusReport {
            room_id: "ms-car1".into(),
            topics: vec![],
            streams: vec![],
            processes: vec![],
            signal: SignalStatusJson {
                remote_connected: true,
                remote_since_secs: Some(42),
                remote_peer_id: "p".into(),
                children: vec![],
                agent_uptime_secs: 7,
            },
            ts: 1000,
            config_version: 0,
            config_running: None,
            config_file: None,
            config_last_push: None,
            config_flags: None,
            last_apply_error: Some("<instance>/etc/host.yaml: bad".into()),
            stopped: vec![mediaservo_common::protocol::CameraStatusJson {
                id: "cam9".into(),
                state: mediaservo_common::protocol::CameraState::Stopped,
                reason: None,
                message: Some("removed from config".into()),
            }],
        };
        state.signaling.status_registry.store("ms-car1", report);
        let secret = state.admin_jwt_secret.clone().unwrap();
        let app = admin_router(state);
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/status")
                    .header(
                        "Authorization",
                        format!("Bearer {}", role_token(&secret, "admin", None)),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["vehicles"][0]["room_id"], "ms-car1");
        assert_eq!(json["vehicles"][0]["report"]["ts"], 1000);
        assert_eq!(
            json["vehicles"][0]["report"]["last_apply_error"],
            "<instance>/etc/host.yaml: bad"
        );
        assert_eq!(json["vehicles"][0]["report"]["stopped"][0]["id"], "cam9");
        assert_eq!(json["vehicles"][0]["report"]["stopped"][0]["state"], "stopped");
    }

    #[cfg(feature = "sfu-mediasoup")]
    #[tokio::test]
    async fn sfu_rooms_returns_empty_list() {
        let state = super::tests::make_state().await;
        let secret = state.admin_jwt_secret.clone().unwrap();
        let app = admin_router(state);
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/sfu/rooms")
                    .header("Authorization", format!("Bearer {}", dispatcher_token(&secret)))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "dispatcher can read the SFU room list");
        let body = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["rooms"], serde_json::json!([]));
    }

    #[cfg(feature = "sfu-mediasoup")]
    #[tokio::test]
    async fn sfu_stats_no_query_returns_list() {
        let state = super::tests::make_state().await;
        let secret = state.admin_jwt_secret.clone().unwrap();
        let app = admin_router(state);
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/sfu/stats")
                    .header("Authorization", format!("Bearer {}", dispatcher_token(&secret)))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        // weaknet-harness T1 re-judgment (Momus N1): no query = list mode 200;
        // the old 400 semantics moved to "dual-id ambiguity" (see sfu_stats_both_ids_ambiguous).
        assert_eq!(resp.status(), StatusCode::OK, "no query -> list mode 200");
        let body = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            json["streams"],
            serde_json::json!([]),
            "list mode on an empty manager = empty streams array"
        );
    }

    #[cfg(feature = "sfu-mediasoup")]
    #[tokio::test]
    async fn sfu_stats_both_ids_ambiguous() {
        let state = super::tests::make_state().await;
        let secret = state.admin_jwt_secret.clone().unwrap();
        let app = admin_router(state);
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/admin/sfu/stats?producer_id=a&consumer_id=b")
                    .header("Authorization", format!("Bearer {}", dispatcher_token(&secret)))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::BAD_REQUEST,
            "both ids given = ambiguous -> 400 (after the list-mode re-judgment, 400 keeps only this meaning)"
        );
    }


}

// -- accountless-client-auth T1: API-key management plane + exchange end-to-end pin -------------

#[cfg(test)]
mod apikey_tests {
    use super::tests::{admin_token, make_state};
    use super::*;
    use crate::apikeys;
    use axum::body::Body;
    use http::{Method, Request, StatusCode};
    use tower::util::ServiceExt;

    async fn json_body(resp: http::Response<Body>) -> serde_json::Value {
        let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn apikey_crud_exchange_and_revoke_flow() {
        let state = make_state().await;

        // 1) Register on the management plane -> 201 + one-time plaintext secret
        let admin = admin_token(&state);
        let app = admin_router(state.clone());
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/apikeys")
                    .header("Authorization", format!("Bearer {admin}"))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&serde_json::json!({
                            "key_id": "ci-1", "role": "viewer", "vehicles": ["vehicle_a"]
                        }))
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);
        let body = json_body(resp).await;
        let secret = body["secret"].as_str().expect("secret one-time plaintext").to_string();

        // 2) List contains no hash/secret (C33 semantics)
        let app = admin_router(state.clone());
        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/admin/apikeys")
                    .header("Authorization", format!("Bearer {admin}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let list = json_body(resp).await;
        let text = list.to_string();
        assert!(
            !text.contains("secret_hash") && !text.contains(&secret), // gate-no-psk-allow: D1.3 devices API must not expose legacy hash field
            "list leaks secrets: {text}"
        );

        // 3) exchange success -> token claims shape (F5 sub prefix / role / vehicles / TTL)
        let app = login_router(state.clone());
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/auth/exchange")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(
                            &serde_json::json!({"key_id": "ci-1", "secret": secret}),
                        )
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let ex = json_body(resp).await;
        assert_eq!(ex["role"], "viewer");
        assert_eq!(ex["expires_in_secs"], 3600);
        let claims = state
            .auth
            .keys
            .verify(ex["token"].as_str().unwrap(), crate::session::TYP_SDK)
            .unwrap();
        assert_eq!(claims.sub, "apikey:ci-1");
        assert_eq!(claims.vehicles.as_deref().unwrap(), ["vehicle_a"]);

        // 4) Anti-enumeration: wrong secret and unknown key are byte-identical
        let mut msgs: Vec<String> = Vec::new();
        for (kid, sec) in [("ci-1", "typo"), ("nope", &secret)] {
            let app = login_router(state.clone());
            let resp = app
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/api/auth/exchange")
                        .header("content-type", "application/json")
                        .body(Body::from(
                            serde_json::to_vec(&serde_json::json!({"key_id": kid, "secret": sec}))
                                .unwrap(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{kid}");
            let b = json_body(resp).await;
            msgs.push(b["error"].as_str().unwrap().to_string());
        }
        assert_eq!(msgs[0], msgs[1], "exchange anti-enumeration broken");

        // 5) Revoke -> subsequent exchange immediately 401 (F10: blocks new issues; issued JWTs die naturally at exp)
        let app = admin_router(state.clone());
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri("/api/admin/apikeys/ci-1")
                    .header("Authorization", format!("Bearer {admin}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let app = login_router(state);
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/auth/exchange")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(
                            &serde_json::json!({"key_id": "ci-1", "secret": secret}),
                        )
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "exchange after revocation must be denied"
        );
    }

    #[tokio::test]
    async fn register_rejects_illegal_role_with_400() {
        let state = make_state().await;
        let admin = admin_token(&state);
        let app = admin_router(state);
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/admin/apikeys")
                    .header("Authorization", format!("Bearer {admin}"))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(
                            &serde_json::json!({"key_id": "k", "role": "superuser"}),
                        )
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::BAD_REQUEST,
            "out-of-matrix role caught at deploy time"
        );
    }

    #[tokio::test]
    async fn exchange_issue_path_uses_apikeys_module_directly() {
        // Pure-function chain: register -> verify -> issue_api_token sub-prefix pin (a second layer of insurance decoupled from the handler)
        let reg = apikeys::ApiKeyRegistry::empty();
        let secret = reg.register("ci-2", "operator", &[], None).unwrap();
        let entry = reg.verify("ci-2", &secret).unwrap();
        let tok =
            apikeys::issue_api_token("s3cret-min-32-bytes-for-test!!", "ci-2", &entry, 60).unwrap();
        let claims: mediaservo_common::auth::JwtClaims = jsonwebtoken::decode(
            &tok,
            &jsonwebtoken::DecodingKey::from_secret(b"s3cret-min-32-bytes-for-test!!"),
            &jsonwebtoken::Validation::default(),
        )
        .unwrap()
        .claims;
        assert_eq!(claims.sub, "apikey:ci-2");
        assert_eq!(claims.role.as_deref(), Some("operator"));
    }
}

#[cfg(test)]
mod oidc_handler_tests {
    use super::*;
    use crate::oidc::OidcConfig;
    use crate::oidc::runtime::OidcRuntime;
    use crate::oidc::test_support::{MockState, ec_jwks, sign_es256, sign_es256_with_typ, spawn_mock};
    use crate::session::{AuthRuntime, TYP_SESSION};
    use axum::body::Body;
    use base64::Engine as _;
    use http::{Method, Request, StatusCode};
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use tower::util::ServiceExt;

    struct Fixture {
        state: AdminState,
        mock: Arc<Mutex<MockState>>,
        base: String,
        issuer: String,
        _dir: tempfile::TempDir,
        handle: tokio::task::JoinHandle<()>,
    }

    fn oidc_state(mut state: AdminState, rt: Arc<OidcRuntime>) -> AdminState {
        let cfg = mediaservo_common::config::ServerConfig {
            admin_jwt_secret: Some("test-admin-secret-32-byte-min".into()),
            ..Default::default()
        };
        let mut auth = AuthRuntime::from_config(&cfg, None).unwrap();
        auth.cookie_secure = true;
        auth.legacy_compat_tokens = false;
        auth.oidc = Some(rt);
        state.auth = Arc::new(auth);
        state
    }

    fn header_text<'a>(resp: &'a axum::response::Response, name: &str) -> Option<&'a str> {
        resp.headers().get(name).and_then(|v| v.to_str().ok())
    }

    fn set_cookie_for(resp: &axum::response::Response, name: &str) -> Option<String> {
        resp.headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find_map(|raw| {
                let first = raw.split(';').next()?;
                let (k, val) = first.split_once('=')?;
                (k == name).then(|| val.to_string())
            })
    }

    fn all_set_cookie(resp: &axum::response::Response) -> String {
        resp.headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .collect::<Vec<_>>()
            .join(" || ")
    }

    fn query_val(url: &str, key: &str) -> Option<String> {
        let q = url.split_once('?')?.1;
        q.split('&').find_map(|kv| {
            let (k, v) = kv.split_once('=')?;
            (k == key).then(|| v.to_string())
        })
    }

    async fn json_body(resp: axum::response::Response) -> Value {
        let b = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        serde_json::from_slice(&b).unwrap()
    }

    async fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let secret_path = dir.path().join("secret");
        std::fs::write(&secret_path, "top-secret\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&secret_path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let (base, mock, handle) = spawn_mock(HashMap::new()).await;
        let issuer = format!("{base}/realms/msrtc");
        let discovery = json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{base}/realms/msrtc/auth"),
            "token_endpoint": format!("{base}/realms/msrtc/token"),
            "jwks_uri": format!("{base}/realms/msrtc/certs"),
            "end_session_endpoint": format!("{base}/realms/msrtc/logout"),
        });
        {
            let mut g = mock.lock().unwrap();
            g.responses.insert(
                "/realms/msrtc/.well-known/openid-configuration".into(),
                (200, discovery.to_string()),
            );
            g.responses.insert("/realms/msrtc/certs".into(), (200, ec_jwks().to_string()));
        }
        let yaml = format!(
            r#"
schema_version: 1
provider_id: "keycloak-dev"
issuer: "{issuer}"
client_id: "mediaservo-backend"
client_secret_file: "{}"
redirect_uri: "{base}/api/auth/oidc/callback"
post_logout_redirect_uris: ["{base}/admin/login"]
scopes: ["openid", "profile"]
allow_insecure_loopback_http: true
access_token:
  format: "jwt"
  expected_audience: "mediaservo-api"
  allowed_algs: ["ES256"]
claims_mapping:
  roles:
    - {{ claim: "ms_roles", kind: array }}
  role_values:
    "ms-admin": "admin"
  device_scope:
    claim: "ms_device_scope"
    kind: array
    optional: true
    item_pattern: "^[A-Za-z0-9._:-]{{1,64}}$"
backchannel_logout: {{ supported: true, uri: "/api/auth/backchannel-logout" }}
"#,
            secret_path.display()
        );
        let cfg = OidcConfig::from_yaml(&yaml).unwrap();
        let rt = Arc::new(OidcRuntime::new(cfg).unwrap());
        let state = oidc_state(super::tests::make_state().await, rt);
        Fixture { state, mock, base, issuer, _dir: dir, handle }
    }

    async fn run_login_flow(app: &Router, mock: &Arc<Mutex<MockState>>, issuer: &str, sid: &str) -> String {
        let now = crate::session::now_secs();
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/oidc/login?return_to=%2Fdevices")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FOUND);
        let loc = header_text(&resp, "location").unwrap().to_string();
        let state_val = query_val(&loc, "state").unwrap();
        let nonce = query_val(&loc, "nonce").unwrap();
        assert!(loc.contains("code_challenge_method=S256"), "{loc}");
        let sc = all_set_cookie(&resp);
        assert!(sc.contains("__Host-ms_oidc_tx="), "{sc}");
        assert!(
            sc.contains("HttpOnly") && sc.contains("Secure") && sc.contains("SameSite=Lax") && sc.contains("Path=/"),
            "{sc}"
        );
        let tx_id = set_cookie_for(&resp, "__Host-ms_oidc_tx").expect("tx cookie");

        let access = sign_es256(
            json!({
                "iss": issuer, "sub":"u-1", "aud":"mediaservo-api",
                "exp": now + 600, "iat": now,
                "ms_roles":["ms-admin"], "ms_device_scope":["v1"]
            }),
            "k1",
        );
        let digest = Sha256::digest(access.as_bytes());
        let at_hash = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&digest[..16]);
        let id = sign_es256(
            json!({
                "iss": issuer, "sub":"u-1", "aud":"mediaservo-backend",
                "exp": now + 600, "iat": now, "nonce": nonce, "sid": sid, "at_hash": at_hash
            }),
            "k1",
        );
        let token_resp = json!({"access_token": access, "id_token": id, "token_type":"Bearer"});
        mock.lock().unwrap().responses.insert(
            "/realms/msrtc/token".into(),
            (200, token_resp.to_string()),
        );
        let cb = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/auth/oidc/callback?code=code-1&state={state_val}"))
                    .header("cookie", format!("__Host-ms_oidc_tx={tx_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cb.status(), StatusCode::SEE_OTHER);
        assert_eq!(header_text(&cb, "location"), Some("/devices"));
        let cb_cookies = all_set_cookie(&cb);
        assert!(cb_cookies.contains("__Host-ms_session="), "{cb_cookies}");
        assert!(cb_cookies.contains("Max-Age=0"), "tx cookie must clear: {cb_cookies}");
        set_cookie_for(&cb, "__Host-ms_session").expect("session cookie")
    }

    #[tokio::test]
    async fn oidc_http_login_callback_backchannel_and_capabilities() {
        let fx = fixture().await;
        let app = login_router(fx.state.clone());
        let session_token = run_login_flow(&app, &fx.mock, &fx.issuer, "sid-9").await;
        let claims = fx.state.auth.keys.verify(&session_token, TYP_SESSION).unwrap();
        assert_eq!(claims.sub, "u-1");
        assert_eq!(claims.role.as_deref(), Some("admin"));
        assert_eq!(claims.vehicles.as_deref(), Some(&["v1".to_string()][..]));
        let jti = claims.jti.clone().unwrap();
        let rec = fx.state.auth.sessions.get_valid(&jti).expect("session record");
        assert_eq!(rec.oidc_sid.as_deref(), Some("sid-9"));
        assert_eq!(rec.oidc_iss.as_deref(), Some(fx.issuer.as_str()));

        // callback replay / missing cookie -> 400
        let replay = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/oidc/callback?code=c&state=x")
                    .header("cookie", "__Host-ms_oidc_tx=consumed-or-bogus")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(replay.status(), StatusCode::BAD_REQUEST);
        let no_cookie = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/oidc/callback?code=c&state=x")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(no_cookie.status(), StatusCode::BAD_REQUEST);

        // back-channel logout: 200 terminates session, replay 400, size/type gates
        let now = crate::session::now_secs();
        let logout_tok = sign_es256_with_typ(
            json!({
                "iss": fx.issuer, "aud": "mediaservo-backend",
                "iat": now, "exp": now + 300, "jti":"lj-1", "sid":"sid-9",
                "events":{"http://schemas.openid.net/event/backchannel-logout":{}}
            }),
            "k1",
            Some("logout+jwt"),
        );
        let bc_req = |body: String, ct: &str| {
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/backchannel-logout")
                .header("content-type", ct)
                .body(Body::from(body))
                .unwrap()
        };
        let resp = app
            .clone()
            .oneshot(bc_req(format!("logout_token={logout_tok}"), "application/x-www-form-urlencoded"))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(fx.state.auth.sessions.get_valid(&jti).is_none(), "session must be terminated");
        let replay = app
            .clone()
            .oneshot(bc_req(format!("logout_token={logout_tok}"), "application/x-www-form-urlencoded"))
            .await
            .unwrap();
        assert_eq!(replay.status(), StatusCode::BAD_REQUEST);
        let bad_ct = app
            .clone()
            .oneshot(bc_req("logout_token=x".into(), "application/json"))
            .await
            .unwrap();
        assert_eq!(bad_ct.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
        let too_big = app
            .clone()
            .oneshot(bc_req("x".repeat(9000), "application/x-www-form-urlencoded"))
            .await
            .unwrap();
        assert_eq!(too_big.status(), StatusCode::PAYLOAD_TOO_LARGE);

        // capabilities schema
        let cap = app
            .clone()
            .oneshot(Request::builder().uri("/api/auth/capabilities").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(cap.status(), StatusCode::OK);
        let body = json_body(cap).await;
        assert_eq!(body["schema_version"], 1);
        assert_eq!(body["provider_id"], "keycloak-dev");
        assert_eq!(body["auth_mode"], "oidc");
        assert_eq!(body["health"], "reachable");
        assert_eq!(body["source"], "live");
        fx.handle.abort();
    }

    #[tokio::test]
    async fn oidc_logout_redirect_local_login_disabled_and_apikey_exchange_kept() {
        let fx = fixture().await;
        let app = login_router(fx.state.clone());

        // unallowlisted post_logout_redirect_uri -> 400
        let s1 = run_login_flow(&app, &fx.mock, &fx.issuer, "sid-1").await;
        let c1 = fx.state.auth.keys.verify(&s1, TYP_SESSION).unwrap();
        let bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/oidc/logout?post_logout_redirect_uri=https%3A%2F%2Fevil.example%2F")
                    .header("cookie", format!("__Host-ms_session={s1}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
        assert!(fx.state.auth.sessions.get_valid(&c1.jti.clone().unwrap()).is_none());

        // successful RP logout redirect with id_token_hint + state + cookie clear
        let s2 = run_login_flow(&app, &fx.mock, &fx.issuer, "sid-2").await;
        let c2 = fx.state.auth.keys.verify(&s2, TYP_SESSION).unwrap();
        let ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/oidc/logout")
                    .header("cookie", format!("__Host-ms_session={s2}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok.status(), StatusCode::SEE_OTHER);
        let loc = header_text(&ok, "location").unwrap();
        assert!(loc.starts_with(&format!("{}/realms/msrtc/logout?", fx.base)), "{loc}");
        assert!(loc.contains("id_token_hint="), "{loc}");
        assert!(loc.contains("state="), "{loc}");
        assert!(all_set_cookie(&ok).contains("Max-Age=0"));
        assert!(fx.state.auth.sessions.get_valid(&c2.jti.clone().unwrap()).is_none());

        // local password login disabled in OIDC mode
        let login = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"username":"admin","password":"admin123"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(login.status(), StatusCode::FORBIDDEN);
        let lb = json_body(login).await;
        assert!(lb["error"].as_str().unwrap().contains("disabled in oidc mode"), "{lb}");

        // API-key exchange remains available in OIDC mode
        let secret = fx.state.api_registry.register("okey", "admin", &[], None).unwrap();
        let ex = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/auth/exchange")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&json!({"key_id":"okey","secret":secret})).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ex.status(), StatusCode::OK);
        let eb = json_body(ex).await;
        assert!(eb["token"].as_str().is_some_and(|t| !t.is_empty()), "{eb}");
        fx.handle.abort();
    }

    #[tokio::test]
    async fn oidc_session_cookie_admin_post_requires_csrf_and_same_origin() {
        let fx = fixture().await;
        let login_app = login_router(fx.state.clone());
        let session_token = run_login_flow(&login_app, &fx.mock, &fx.issuer, "sid-csrf").await;
        let tmp = tempfile::tempdir().unwrap();
        let mut state = fx.state.clone();
        state.accounts_path = tmp.path().join("accounts.yaml").to_string_lossy().into_owned();
        let admin_app = admin_router(state.clone());
        let post = |csrf: Option<&str>, origin: &str| {
            let mut b = Request::builder()
                .method(Method::POST)
                .uri("/api/admin/accounts")
                .header("content-type", "application/json")
                .header("host", "127.0.0.1:9801")
                .header("origin", origin)
                .header("cookie", format!("__Host-ms_session={session_token}"));
            if let Some(t) = csrf {
                b = b.header("x-csrf-token", t);
            }
            b.body(Body::from(
                r#"{"username":"csrf-user","password":"long-enough-password","role":"viewer","vehicles":[]}"#,
            ))
            .unwrap()
        };
        // cookie-authenticated mutation without CSRF -> 403
        let no_csrf = admin_app.clone().oneshot(post(None, "http://127.0.0.1:9801")).await.unwrap();
        assert_eq!(no_csrf.status(), StatusCode::FORBIDDEN);
        // session metadata supplies the CSRF token for the OIDC session
        let sess = login_app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/session")
                    .header("cookie", format!("__Host-ms_session={session_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sess.status(), StatusCode::OK);
        let sb = json_body(sess).await;
        assert_eq!(sb["auth_mode"], "oidc");
        let csrf = sb["csrf_token"].as_str().unwrap().to_string();
        // wrong Origin with a valid CSRF token -> still 403
        let bad_origin = admin_app
            .clone()
            .oneshot(post(Some(&csrf), "https://evil.example"))
            .await
            .unwrap();
        assert_eq!(bad_origin.status(), StatusCode::FORBIDDEN);
        // valid OIDC cookie + CSRF + same-origin -> admin mutation succeeds
        let ok = admin_app.clone().oneshot(post(Some(&csrf), "http://127.0.0.1:9801")).await.unwrap();
        assert_eq!(ok.status(), StatusCode::CREATED);
        fx.handle.abort();
    }

    #[tokio::test]
    async fn oidc_session_survives_provider_outage_and_break_glass_reachable() {
        let fx = fixture().await;
        let login_app = login_router(fx.state.clone());
        let session_token = run_login_flow(&login_app, &fx.mock, &fx.issuer, "sid-outage").await;
        // Provider goes away: existing local OIDC session stays valid until its local exp.
        fx.handle.abort();
        let sess = login_app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/session")
                    .header("cookie", format!("__Host-ms_session={session_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sess.status(), StatusCode::OK);
        assert_eq!(json_body(sess).await["auth_mode"], "oidc");
        // Break-glass path remains reachable while the provider is down.
        fx.state
            .accounts
            .create_break_glass_account("bg-outage", "long-enough-password")
            .unwrap();
        let cred = fx
            .state
            .auth
            .break_glass
            .issue_credential("bg-outage", 60, crate::session::now_secs())
            .unwrap();
        let bg = login_app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/auth/break-glass")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "username": "bg-outage",
                            "reason": "idp outage drill",
                            "carrier": "credential",
                            "secret": cred,
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bg.status(), StatusCode::OK);
        assert_eq!(json_body(bg).await["break_glass"], true);
    }

    #[tokio::test]
    async fn oidc_local_audit_is_source_of_truth_without_proxy() {
        crate::audit::clear_recent();
        let fx = fixture().await;
        let app = login_router(fx.state.clone());
        let _session = run_login_flow(&app, &fx.mock, &fx.issuer, "sid-audit").await;
        // Forged back-channel logout: local failure audit + no session termination.
        let bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/auth/backchannel-logout")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from("logout_token=not-a-jwt"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
        let events = crate::audit::recent();
        let success = events.iter().find(|e| {
            matches!(
                e,
                crate::audit::AuditEvent::AuthSuccess { peer_id, .. } if peer_id == "u-1"
            )
        });
        let success = success.expect("OIDC callback local auth_success audit");
        let json = serde_json::to_string(success).unwrap();
        assert!(!json.contains("eyJ"), "audit event must not contain JWTs: {json}");
        assert!(
            events.iter().any(|e| matches!(
                e,
                crate::audit::AuditEvent::AuthFailure { peer_id, reason }
                    if peer_id == "oidc-backchannel" && reason.contains("invalid logout token")
            )),
            "forged back-channel failure must be audited locally: {events:?}"
        );
        fx.handle.abort();
    }
}

#[cfg(test)]
mod break_glass_handler_tests {
    use super::*;
    use crate::accounts::{AccountRegError, AccountRegistry};
    use crate::session::{self, TYP_ADMIN_ONCE};
    use axum::body::Body;
    use http::{Method, Request, StatusCode};
    use serde_json::json;
    use std::sync::Arc;
    use tower::util::ServiceExt;

    fn bg_req(username: &str, reason: &str, carrier: Option<&str>, secret: &str) -> Request<Body> {
        let mut body = json!({"username": username, "reason": reason, "secret": secret});
        if let Some(c) = carrier {
            body["carrier"] = json!(c);
        }
        Request::builder()
            .method(Method::POST)
            .uri("/api/auth/break-glass")
            .header("content-type", "application/json")
            .header("x-forwarded-for", "198.51.100.7")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    async fn json_body(resp: axum::response::Response) -> serde_json::Value {
        let b = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        serde_json::from_slice(&b).unwrap_or_default()
    }

    async fn bg_state() -> (AdminState, tempfile::TempDir) {
        let mut state = crate::admin::tests::make_state().await;
        let dir = tempfile::tempdir().unwrap();
        state.accounts_path = dir.path().join("accounts.yaml").to_string_lossy().into_owned();
        state.accounts = Arc::new(AccountRegistry::empty());
        state.accounts.create_account("root", "long-enough-password", "admin", &[]).unwrap();
        state.accounts.create_break_glass_account("bg", "long-enough-password").unwrap();
        state.accounts.save(&state.accounts_path).unwrap();
        (state, dir)
    }

    #[tokio::test]
    async fn break_glass_credential_carrier_rejects_ordinary_admin_and_rate_limits() {
        let (state, _dir) = bg_state().await;
        let app = login_router(state.clone());

        // ordinary local admin is rejected on the break-glass path
        let denied = app
            .clone()
            .oneshot(bg_req("root", "emergency drill", None, "whatever"))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);

        // carrier 1: pre-provisioned one-time browser credential
        let now = session::now_secs();
        let cred = state.auth.break_glass.issue_credential("bg", 60, now).unwrap();
        let ok = app
            .clone()
            .oneshot(bg_req("bg", "idp outage drill", Some("credential"), &cred))
            .await
            .unwrap();
        assert_eq!(ok.status(), StatusCode::OK);
        let cookie = ok
            .headers()
            .get("set-cookie")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        assert!(cookie.contains("ms_session_dev="), "{cookie}");
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"), "{cookie}");
        let body = json_body(ok).await;
        assert_eq!(body["break_glass"], true);
        assert_eq!(body["username"], "bg");
        assert_eq!(body["role"], "admin");
        assert!(body["csrf_token"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(body["expires_in_secs"], 900);
        let alerts = state.auth.break_glass.captured_alerts();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].carrier, "credential");
        assert_eq!(alerts[0].reason, "idp outage drill");
        assert_eq!(alerts[0].peer, "198.51.100.7");

        // credential is single use
        let replay = app
            .clone()
            .oneshot(bg_req("bg", "idp outage drill", Some("credential"), &cred))
            .await
            .unwrap();
        assert_eq!(replay.status(), StatusCode::UNAUTHORIZED);

        // dedicated break-glass bucket (3 burst): the next request is 429 + Retry-After
        let limited = app
            .clone()
            .oneshot(bg_req("bg", "idp outage drill", Some("credential"), &cred))
            .await
            .unwrap();
        assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!(limited.headers().get("retry-after").is_some());
    }

    #[tokio::test]
    async fn break_glass_token_carrier_is_one_time_and_account_is_cli_protected() {
        let (state, _dir) = bg_state().await;
        let app = login_router(state.clone());
        let (claims, token) = session::issue_session_token(
            &state.auth.keys,
            "bg",
            "admin",
            None,
            state.accounts.auth_version("bg"),
            TYP_ADMIN_ONCE,
            300,
        )
        .unwrap();
        state
            .auth
            .sessions
            .register_admin_once(claims.jti.as_deref().unwrap(), claims.exp as u64);
        let tok = app
            .clone()
            .oneshot(bg_req("bg", "idp outage token", Some("token"), &token))
            .await
            .unwrap();
        assert_eq!(tok.status(), StatusCode::OK);
        let alerts = state.auth.break_glass.captured_alerts();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].carrier, "cli_token");
        let tok_replay = app
            .clone()
            .oneshot(bg_req("bg", "idp outage token", Some("token"), &token))
            .await
            .unwrap();
        assert_eq!(tok_replay.status(), StatusCode::UNAUTHORIZED);
        let bad = app
            .clone()
            .oneshot(bg_req("bg", "x", Some("token"), "anything"))
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
        // break-glass accounts are CLI-managed and protected from the web API
        assert!(matches!(state.accounts.delete_account("bg"), Err(AccountRegError::BreakGlassProtected)));
        assert!(matches!(
            state.accounts.update_account("bg", Some("viewer"), None, None),
            Err(AccountRegError::BreakGlassProtected)
        ));
    }
}
