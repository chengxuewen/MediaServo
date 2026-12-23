//! Hardened auth request authentication + session endpoints (M1; F2/F3/F16).

use crate::admin::{AdminState, ErrorResponse};
use crate::session::{
    self, build_clear_cookie, cookie_value, session_cookie_name, AuthRuntime, TYP_ADMIN_ONCE,
    TYP_SDK, TYP_SESSION,
};
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::Json;
use mediaservo_common::auth::{JwtAuth, JwtClaims};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct AuthPrincipal {
    pub claims: JwtClaims,
    pub csrf: Option<String>,
    pub used_cookie: bool,
    pub auth_mode: String,
}

fn auth_err(status: StatusCode, msg: &str) -> (StatusCode, Json<ErrorResponse>) {
    (status, Json(ErrorResponse { error: msg.to_string() }))
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

fn origin_ok(headers: &HeaderMap, runtime: &AuthRuntime) -> bool {
    let host = header_str(headers, "host").unwrap_or("");
    if let Some(origin) = header_str(headers, "origin") {
        if origin == "null" {
            return false;
        }
        if let Some(rest) = origin.strip_prefix("https://").or_else(|| origin.strip_prefix("http://"))
        {
            return rest == host || runtime.allowed_origins.iter().any(|o| o == origin);
        }
        return runtime.allowed_origins.iter().any(|o| o == origin);
    }
    // Fetch metadata is the browser's same-origin signal when Origin is absent on GET/HEAD.
    matches!(
        header_str(headers, "sec-fetch-site"),
        Some("same-origin") | Some("none")
    )
}

fn session_cookie_from_headers(headers: &HeaderMap, runtime: &AuthRuntime) -> Option<String> {
    let cookie = header_str(headers, "cookie")?;
    let names = [session_cookie_name(runtime.cookie_secure), session::COOKIE_SESSION_HOST, session::COOKIE_SESSION_DEV];
    for n in names {
        if let Some(v) = cookie_value(Some(cookie), n)
            && !v.is_empty()
        {
            return Some(v.to_string());
        }
    }
    None
}

fn extract_bearer(req: &axum::http::Request<Body>) -> Option<String> {
    req.headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
}

fn extract_query_token(req: &axum::http::Request<Body>) -> Option<String> {
    req.uri().query().and_then(|q| {
        q.split('&').find_map(|kv| kv.strip_prefix("token=")).map(|v| v.to_string())
    })
}

/// Authenticate a request via Cookie or Bearer (and explicit legacy query-token compat).
/// Enforces CSRF + Origin/Fetch-Metadata on cookie mutations and live revocation checks.
pub fn authenticate_request(
    req: &axum::http::Request<Body>,
    state: &AdminState,
) -> Result<AuthPrincipal, (StatusCode, Json<ErrorResponse>)> {
    let runtime = &state.auth;
    let bearer = extract_bearer(req);
    let cookie_token = if bearer.is_none() {
        session_cookie_from_headers(req.headers(), runtime)
    } else {
        None
    };
    let mut legacy_query = false;
    let token = if let Some(t) = bearer.clone() {
        t
    } else if let Some(t) = cookie_token.clone() {
        t
    } else if let Some(t) = extract_query_token(req) {
        if !runtime.legacy_query_token_compat {
            tracing::warn!("rejected legacy ?token= query authentication (compat flag is off)");
            return Err(auth_err(StatusCode::UNAUTHORIZED, "missing authorization token"));
        }
        tracing::warn!("accepted legacy ?token= query authentication (migration compat enabled)");
        legacy_query = true;
        t
    } else {
        return Err(auth_err(StatusCode::UNAUTHORIZED, "missing authorization token"));
    };

    let used_cookie = cookie_token.is_some();
    let allowed = if used_cookie { &[TYP_SESSION][..] } else { &[TYP_SDK, TYP_ADMIN_ONCE, TYP_SESSION][..] };
    let mut claims = match runtime.keys.verify_strict(&token, allowed) {
        Ok(c) => c,
        Err(e) => {
            // Test-only compatibility for legacy unit tests; production config sets this false.
            let legacy_ok = runtime.legacy_compat_tokens
                && !used_cookie
                && state.admin_jwt_secret.as_deref().is_some_and(|s| {
                    JwtAuth::new(s).verify(&token).map(|c| c).is_ok()
                });
            if legacy_ok {
                JwtAuth::new(state.admin_jwt_secret.as_deref().unwrap_or(""))
                    .verify(&token)
                    .map_err(|_| auth_err(StatusCode::UNAUTHORIZED, "invalid token"))?
            } else {
                tracing::warn!("auth token rejected: {e}");
                return Err(auth_err(StatusCode::UNAUTHORIZED, "invalid token"));
            }
        }
    };

    if legacy_query {
        crate::audit::log_event(crate::audit::AuditEvent::AuthFailure {
            peer_id: claims.sub.clone(),
            reason: "legacy query token used".into(),
        });
    }

    let mut csrf = None;
    let mut session_record = None;
    if let Some(jti) = claims.jti.as_deref() {
        if runtime.sessions.is_revoked(jti) {
            return Err(auth_err(StatusCode::UNAUTHORIZED, "session revoked"));
        }
        let typ = claims.typ.as_deref().unwrap_or("");
        if typ == TYP_ADMIN_ONCE {
            if !runtime.sessions.consume_admin_once(jti) {
                return Err(auth_err(StatusCode::UNAUTHORIZED, "one-time token rejected"));
            }
        } else if let Some(rec) = runtime.sessions.get_valid(jti) {
            csrf = Some(rec.csrf.clone());
            session_record = Some(rec);
        } else if !runtime.legacy_compat_tokens || used_cookie {
            return Err(auth_err(StatusCode::UNAUTHORIZED, "session expired or revoked"));
        }
    }

    // Live account/key revocation + latest role/vehicles (F3/AU-D3/C13).
    let oidc_session = session_record.as_ref().is_some_and(|r| r.oidc_iss.is_some());
    if let Some(key_id) = claims.sub.strip_prefix("apikey:") {
        match state.api_registry.lookup(key_id) {
            Some(entry) => {
                claims.role = Some(entry.role.as_str().to_string());
                claims.vehicles = Some(entry.vehicles.clone());
            }
            None => return Err(auth_err(StatusCode::UNAUTHORIZED, "api key revoked")),
        }
    } else if claims.typ.as_deref() != Some(TYP_ADMIN_ONCE) {
        if oidc_session {
            // OIDC principals are not in accounts.yaml; role/vehicles were mapped at callback
            // and stored in the local session record.
            if let Some(rec) = &session_record {
                claims.role = Some(rec.role.clone());
                claims.vehicles = rec.vehicles.clone();
            }
        } else {
            match (state.accounts.lookup_identity(&claims.sub), state.accounts.auth_version(&claims.sub)) {
                (Some(identity), Some(ver)) => {
                    if let Some(tok_ver) = claims.auth_version
                        && tok_ver != ver
                    {
                        return Err(auth_err(StatusCode::UNAUTHORIZED, "session invalidated"));
                    }
                    claims.role = Some(identity.role.as_str().to_string());
                    if !identity.vehicles.is_empty() {
                        claims.vehicles = Some(identity.vehicles);
                    }
                }
                _ => {
                    // Account-less legacy tokens (test compat only) keep claims; production rejects.
                    if !runtime.legacy_compat_tokens {
                        return Err(auth_err(StatusCode::UNAUTHORIZED, "account no longer exists"));
                    }
                }
            }
        }
    }

    if used_cookie {
        let rec = session_record
            .as_ref()
            .ok_or_else(|| auth_err(StatusCode::UNAUTHORIZED, "session expired or revoked"))?;
        if let Some(tok_ver) = claims.auth_version
            && rec.auth_version.is_some()
            && rec.auth_version != Some(tok_ver)
        {
            return Err(auth_err(StatusCode::UNAUTHORIZED, "session invalidated"));
        }
        let method = req.method();
        let is_mutation = !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS);
        if is_mutation {
            let provided = header_str(req.headers(), session::CSRF_HEADER).unwrap_or("");
            if provided.is_empty() || provided != rec.csrf {
                return Err(auth_err(StatusCode::FORBIDDEN, "missing or invalid CSRF token"));
            }
            if !origin_ok(req.headers(), runtime) {
                return Err(auth_err(StatusCode::FORBIDDEN, "cross-origin request rejected"));
            }
        }
    }

    let auth_mode = if oidc_session { "oidc" } else { "local" }.to_string();
    Ok(AuthPrincipal { claims, csrf, used_cookie, auth_mode })
}

/// GET /api/auth/session -- current session metadata + in-memory CSRF token (no-store).
pub async fn session_handler(
    State(state): State<AdminState>,
    req: axum::http::Request<Body>,
) -> Response {
    let principal = match authenticate_request(&req, &state) {
        Ok(p) => p,
        Err(e) => return e.into_response(),
    };
    let exp = principal.claims.exp;
    let mut json = serde_json::json!({
        "schema_version": 1,
        "username": principal.claims.sub,
        "role": principal.claims.role,
        "vehicles": principal.claims.vehicles,
        "auth_mode": principal.auth_mode,
        "expires_at": exp,
        "csrf_token": principal.csrf,
    });
    if principal.used_cookie {
        json["cookie_auth"] = serde_json::json!(true);
    }
    let mut res = Json(json).into_response();
    res.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    res
}

/// POST /api/auth/logout -- server-side revocation first, then clear cookie (F3/F16).
pub async fn logout_handler(
    State(state): State<AdminState>,
    req: axum::http::Request<Body>,
) -> Response {
    let principal = match authenticate_request(&req, &state) {
        Ok(p) => p,
        Err(e) => return e.into_response(),
    };
    let now = session::now_secs();
    if let Some(jti) = principal.claims.jti.as_deref() {
        let _ = state.auth.sessions.revoke(jti, principal.claims.exp as u64);
        state.signaling.terminate_session(jti);
    }
    // Also drop all remaining sessions of this subject on explicit logout? Browser logout is session-scoped;
    // password/role changes revoke all. Keep current session revocation.
    let _ = now;
    crate::audit::log_event(crate::audit::AuditEvent::AuthSuccess {
        peer_id: principal.claims.sub.clone(),
        device_id: None,
    });
    let mut res = Json(serde_json::json!({"logged_out": true})).into_response();
    res.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    let cookie = build_clear_cookie(
        session_cookie_name(state.auth.cookie_secure),
        state.auth.cookie_secure,
    );
    if let Ok(v) = header::HeaderValue::from_str(&cookie) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res
}

/// POST /api/auth/ws-ticket -- 30s one-time ticket bound to the current session.
pub async fn ws_ticket_handler(
    State(state): State<AdminState>,
    req: axum::http::Request<Body>,
) -> Response {
    let principal = match authenticate_request(&req, &state) {
        Ok(p) => p,
        Err(e) => return e.into_response(),
    };
    if let Some(jti) = principal.claims.jti.as_deref() {
        match state.auth.sessions.issue_ws_ticket(jti) {
            Ok(ticket) => {
                let mut res = Json(serde_json::json!({
                    "ticket": ticket,
                    "expires_in_secs": session::WS_TICKET_TTL_SECS,
                }))
                .into_response();
                res.headers_mut().insert(
                    header::CACHE_CONTROL,
                    header::HeaderValue::from_static("no-store"),
                );
                return res;
            }
            Err(e) => return auth_err(StatusCode::UNAUTHORIZED, e.as_str()).into_response(),
        }
    }
    auth_err(StatusCode::UNAUTHORIZED, "session not active").into_response()
}

fn rate_limit_response(retry_after_secs: u64) -> Response {
    let mut res = (
        StatusCode::TOO_MANY_REQUESTS,
        Json(ErrorResponse { error: "too many requests; try again later".into() }),
    )
        .into_response();
    if let Ok(v) = header::HeaderValue::from_str(&retry_after_secs.to_string()) {
        res.headers_mut().insert(header::RETRY_AFTER, v);
    }
    res
}

fn header_text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

/// GET /api/auth/oidc/login -- start authorization-code + PKCE login.
pub async fn oidc_login_handler(
    State(state): State<AdminState>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let Some(oidc) = state.auth.oidc.clone() else {
        return auth_err(StatusCode::SERVICE_UNAVAILABLE, "oidc is not configured").into_response();
    };
    let xff = header_text(&headers, "x-forwarded-for").map(str::to_string);
    if let Err(limited) = state.auth.rate_limiter.check_login(
        "oidc-login",
        xff.as_deref(),
        "oidc",
        std::time::Instant::now(),
    ) {
        return rate_limit_response(limited.retry_after_secs);
    }
    let now = session::now_secs();
    let return_to = q.get("return_to").map(String::as_str);
    let (tx, url) = match oidc.begin_login(now, return_to).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("oidc login start failed: {e}");
            let status = if e.contains("return_to") {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::SERVICE_UNAVAILABLE
            };
            return auth_err(status, "oidc login unavailable").into_response();
        }
    };
    let mut res = StatusCode::FOUND.into_response();
    if let Ok(loc) = header::HeaderValue::from_str(&url) {
        res.headers_mut().insert(header::LOCATION, loc);
    }
    let cookie = session::build_tx_cookie_proxy(&state.auth, &tx.id);
    if let Ok(v) = header::HeaderValue::from_str(&cookie) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    res.headers_mut()
        .insert(header::REFERRER_POLICY, header::HeaderValue::from_static("no-referrer"));
    res
}

/// GET /api/auth/oidc/callback -- consume transaction, exchange code, verify tokens,
/// issue local session cookie, redirect to validated return_to.
pub async fn oidc_callback_handler(
    State(state): State<AdminState>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let Some(oidc) = state.auth.oidc.clone() else {
        return auth_err(StatusCode::SERVICE_UNAVAILABLE, "oidc is not configured").into_response();
    };
    let xff = header_text(&headers, "x-forwarded-for").map(str::to_string);
    if let Err(limited) = state.auth.rate_limiter.check_login(
        "oidc-callback",
        xff.as_deref(),
        "oidc",
        std::time::Instant::now(),
    ) {
        return rate_limit_response(limited.retry_after_secs);
    }
    crate::audit::log_event(crate::audit::AuditEvent::AuthFailure {
        peer_id: "oidc".into(),
        reason: "oidc callback attempt".into(),
    });
    let cookie = header_text(&headers, "cookie").unwrap_or("");
    let tx_cookie_name = crate::oidc::transactions::oidc_tx_cookie_name(state.auth.cookie_secure);
    let tx_id = [
        tx_cookie_name,
        crate::oidc::transactions::COOKIE_OIDC_TX_HOST,
        crate::oidc::transactions::COOKIE_OIDC_TX_DEV,
    ]
    .iter()
    .find_map(|n| cookie_value(Some(cookie), n).filter(|v| !v.is_empty()))
    .map(str::to_string);
    let Some(tx_id) = tx_id else {
        return auth_err(StatusCode::BAD_REQUEST, "oidc transaction cookie missing").into_response();
    };
    if let Some(err) = q.get("error") {
        tracing::warn!("oidc provider returned error: {err}");
        return auth_err(StatusCode::BAD_REQUEST, "oidc provider rejected login").into_response();
    }
    let (Some(state_val), Some(code)) = (q.get("state"), q.get("code")) else {
        return auth_err(StatusCode::BAD_REQUEST, "oidc callback missing state/code").into_response();
    };
    let now = session::now_secs();
    let login = match oidc
        .complete_login(now, &tx_id, state_val, code, q.get("iss").map(String::as_str))
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("oidc callback rejected: {e}");
            let mut res = auth_err(StatusCode::BAD_REQUEST, "oidc login failed").into_response();
            let clear = crate::oidc::transactions::clear_tx_cookie(
                tx_cookie_name,
                state.auth.cookie_secure,
            );
            if let Ok(v) = header::HeaderValue::from_str(&clear) {
                res.headers_mut().append(header::SET_COOKIE, v);
            }
            return res;
        }
    };
    let role = login.principal.role.as_str().to_string();
    let vehicles = Some(login.principal.vehicles.clone().unwrap_or_default());
    let ttl = state.auth.oidc_session_ttl_secs;
    let (claims, token) = match session::issue_session_token(
        &state.auth.keys,
        &login.principal.subject,
        &role,
        vehicles.clone(),
        None,
        TYP_SESSION,
        ttl,
    ) {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("oidc session token issuance failed: {e}");
            return auth_err(StatusCode::INTERNAL_SERVER_ERROR, "token issuance failed")
                .into_response();
        }
    };
    let jti = claims.jti.clone().unwrap_or_default();
    let session_jti = jti.clone();
    let csrf = session::random_b64(32);
    let record = session::SessionRecord {
        jti,
        sub: login.principal.subject.clone(),
        role,
        vehicles,
        auth_version: None,
        csrf,
        exp: claims.exp as u64,
        created_at: now,
        typ: TYP_SESSION.to_string(),
        peers: Vec::new(),
        oidc_sid: login.oidc_sid,
        oidc_iss: Some(login.principal.issuer.clone()),
    };
    if let Err(e) = state.auth.sessions.insert_session(record) {
        tracing::error!("oidc session persistence failed: {e}");
        return auth_err(StatusCode::INTERNAL_SERVER_ERROR, "session persistence failed")
            .into_response();
    }
    if let Some(rt) = &state.auth.oidc {
        rt.remember_id_token_hint(&session_jti, &login.id_token_hint, claims.exp as u64, now);
    }
    crate::audit::log_event(crate::audit::AuditEvent::AuthSuccess {
        peer_id: login.principal.subject.clone(),
        device_id: None,
    });
    let cookie_name = session_cookie_name(state.auth.cookie_secure);
    let cookie = session::build_session_cookie(
        cookie_name,
        &token,
        state.auth.cookie_secure,
        ttl,
    );
    let mut res = StatusCode::SEE_OTHER.into_response();
    if let Ok(loc) = header::HeaderValue::from_str(login.return_to.as_deref().unwrap_or("/")) {
        res.headers_mut().insert(header::LOCATION, loc);
    }
    if let Ok(v) = header::HeaderValue::from_str(&cookie) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    let clear = crate::oidc::transactions::clear_tx_cookie(
        tx_cookie_name,
        state.auth.cookie_secure,
    );
    if let Ok(v) = header::HeaderValue::from_str(&clear) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    res.headers_mut()
        .insert(header::REFERRER_POLICY, header::HeaderValue::from_static("no-referrer"));
    res
}

/// GET /api/auth/capabilities -- public, rate-limited auth mode / provider health.
pub async fn capabilities_handler(State(state): State<AdminState>, headers: HeaderMap) -> Response {
    let xff = header_text(&headers, "x-forwarded-for").map(str::to_string);
    if let Err(limited) = state.auth.rate_limiter.check_login(
        "capabilities",
        xff.as_deref(),
        "cap",
        std::time::Instant::now(),
    ) {
        return rate_limit_response(limited.retry_after_secs);
    }
    let now = session::now_secs();
    let (provider_id, auth_mode, health, checked_at, source) = match &state.auth.oidc {
        Some(rt) => {
            let h = rt.health().await;
            (
                Some(rt.cfg.provider_id.clone()),
                "oidc",
                h.health,
                h.checked_at,
                h.source,
            )
        }
        None => (None, "local", "reachable", now, "unknown"),
    };
    let mut res = Json(serde_json::json!({
        "schema_version": 1,
        "provider_id": provider_id,
        "auth_mode": auth_mode,
        "health": health,
        "checked_at": checked_at,
        "source": source,
    }))
    .into_response();
    res.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    res
}

fn percent_decode_query(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let h = std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|s| u8::from_str_radix(s, 16).ok());
                if let Some(b) = h {
                    out.push(b);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn query_param_uri(uri: &axum::http::Uri, name: &str) -> Option<String> {
    let q = uri.query()?;
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == name).then(|| percent_decode_query(v))
    })
}

fn clear_session_cookie_header(state: &AdminState) -> Option<header::HeaderValue> {
    let c = build_clear_cookie(session_cookie_name(state.auth.cookie_secure), state.auth.cookie_secure);
    header::HeaderValue::from_str(&c).ok()
}

/// GET/POST /api/auth/oidc/logout -- local session revoke + optional RP-initiated
/// end-session redirect (provider end_session_endpoint + id_token_hint + allowlisted
/// post_logout_redirect_uri + state). Provider down still completes local logout.
pub async fn oidc_logout_handler(
    State(state): State<AdminState>,
    req: axum::http::Request<Body>,
) -> Response {
    let principal = match authenticate_request(&req, &state) {
        Ok(p) => p,
        Err(e) => return e.into_response(),
    };
    let now = session::now_secs();
    let jti = principal.claims.jti.clone().unwrap_or_default();
    if !jti.is_empty() {
        let _ = state.auth.sessions.revoke(&jti, principal.claims.exp as u64);
        state.signaling.terminate_session(&jti);
    }
    let requested_uri = query_param_uri(req.uri(), "post_logout_redirect_uri");
    if let Some(rt) = &state.auth.oidc {
        match rt
            .build_logout_redirect(&jti, requested_uri.as_deref(), now)
            .await
        {
            Ok(Some(url)) => {
                let mut res = StatusCode::SEE_OTHER.into_response();
                if let Ok(loc) = header::HeaderValue::from_str(&url) {
                    res.headers_mut().insert(header::LOCATION, loc);
                }
                if let Some(v) = clear_session_cookie_header(&state) {
                    res.headers_mut().append(header::SET_COOKIE, v);
                }
                res.headers_mut().insert(
                    header::CACHE_CONTROL,
                    header::HeaderValue::from_static("no-store"),
                );
                res.headers_mut().insert(
                    header::REFERRER_POLICY,
                    header::HeaderValue::from_static("no-referrer"),
                );
                return res;
            }
            Ok(None) => {}
            Err(e) => {
                tracing::warn!("oidc logout redirect rejected: {e}");
                return auth_err(StatusCode::BAD_REQUEST, "invalid post_logout_redirect_uri")
                    .into_response();
            }
        }
    }
    let mut res = Json(serde_json::json!({"logged_out": true})).into_response();
    res.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    if let Some(v) = clear_session_cookie_header(&state) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res
}

/// POST /api/auth/backchannel-logout -- OIDC back-channel logout receiver.
/// Validates logout token (JWKS, iss/aud/exp/iat/events/typ/no-nonce), persistent
/// jti replay check, terminates matching local OIDC sessions + active WS/SFU peers.
pub async fn backchannel_logout_handler(
    State(state): State<AdminState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let Some(rt) = state.auth.oidc.clone() else {
        return auth_err(StatusCode::NOT_FOUND, "oidc is not configured").into_response();
    };
    if body.len() > 8192 {
        return auth_err(StatusCode::PAYLOAD_TOO_LARGE, "logout token request too large")
            .into_response();
    }
    let ct = header_text(&headers, "content-type").unwrap_or("");
    if !ct.starts_with("application/x-www-form-urlencoded") {
        return auth_err(StatusCode::UNSUPPORTED_MEDIA_TYPE, "expected form-urlencoded")
            .into_response();
    }
    let xff = header_text(&headers, "x-forwarded-for").map(str::to_string);
    if let Err(limited) = state.auth.rate_limiter.check_login(
        "oidc-backchannel",
        xff.as_deref(),
        "oidc",
        std::time::Instant::now(),
    ) {
        return rate_limit_response(limited.retry_after_secs);
    }
    let form = String::from_utf8_lossy(&body);
    let token = form.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == "logout_token").then(|| percent_decode_query(v))
    });
    let Some(token) = token.filter(|t| !t.is_empty()) else {
        return auth_err(StatusCode::BAD_REQUEST, "missing logout_token").into_response();
    };
    let now = session::now_secs();
    let claims = match rt.backchannel_logout(now, &token).await {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("backchannel logout rejected: {e}");
            crate::audit::log_event(crate::audit::AuditEvent::AuthFailure {
                peer_id: "oidc-backchannel".into(),
                reason: "invalid logout token".into(),
            });
            return auth_err(StatusCode::BAD_REQUEST, "invalid logout_token").into_response();
        }
    };
    if let Some(jti) = claims.jti.as_deref()
        && !state.auth.sessions.consume_oidc_logout_jti(jti, claims.exp)
    {
        return auth_err(StatusCode::BAD_REQUEST, "replayed logout token").into_response();
    }
    match state.auth.sessions.terminate_oidc_sessions(
        &claims.issuer,
        claims.subject.as_deref(),
        claims.sid.as_deref(),
    ) {
        Ok(recs) => {
            for rec in recs {
                state.signaling.terminate_session(&rec.jti);
            }
        }
        Err(e) => {
            tracing::error!("backchannel logout session termination failed: {e}");
            return auth_err(StatusCode::INTERNAL_SERVER_ERROR, "logout processing failed")
                .into_response();
        }
    }
    let mut res = StatusCode::OK.into_response();
    res.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    res
}

/// POST /api/auth/break-glass -- dedicated emergency admin path (M4 / AU-D17 / F5).
///
/// Only accounts marked `break_glass: true` are eligible; ordinary local admins are
/// always rejected (including in OIDC mode). Carriers: one-time browser credential,
/// short-lived one-time CLI token, or env token with explicit expiry. Independent rate
/// limit bucket, mandatory reason, audit + out-of-band alert.
#[derive(Debug, serde::Deserialize)]
pub struct BreakGlassRequest {
    pub username: String,
    pub reason: String,
    #[serde(default)]
    pub carrier: Option<String>,
    pub secret: String,
}

fn break_glass_error(status: StatusCode, msg: &str) -> Response {
    auth_err(status, msg).into_response()
}

fn issue_break_glass_session(state: &AdminState, identity: &crate::roles::AccountIdentity) -> Response {
    let ttl = crate::break_glass::BG_SESSION_TTL_SECS;
    let auth_version = state.accounts.auth_version(&identity.username);
    let (claims, token) = match session::issue_session_token(
        &state.auth.keys,
        &identity.username,
        identity.role.as_str(),
        Some(identity.vehicles.clone()),
        auth_version,
        TYP_SESSION,
        ttl,
    ) {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("break-glass token issuance failed: {e}");
            return break_glass_error(StatusCode::INTERNAL_SERVER_ERROR, "token issuance failed");
        }
    };
    let jti = claims.jti.clone().unwrap_or_default();
    let csrf = session::random_b64(32);
    let record = session::SessionRecord {
        jti,
        sub: identity.username.clone(),
        role: identity.role.as_str().to_string(),
        vehicles: Some(identity.vehicles.clone()),
        auth_version,
        csrf: csrf.clone(),
        exp: claims.exp as u64,
        created_at: session::now_secs(),
        typ: TYP_SESSION.to_string(),
        peers: Vec::new(),
        oidc_sid: None,
        oidc_iss: None,
    };
    if let Err(e) = state.auth.sessions.insert_session(record) {
        tracing::error!("break-glass session persistence failed: {e}");
        return break_glass_error(StatusCode::INTERNAL_SERVER_ERROR, "session persistence failed");
    }
    let cookie_name = session_cookie_name(state.auth.cookie_secure);
    let cookie = session::build_session_cookie(cookie_name, &token, state.auth.cookie_secure, ttl);
    login_success_response(
        &state.auth,
        serde_json::json!({
            "username": identity.username,
            "role": identity.role.as_str(),
            "expires_in_secs": ttl,
            "csrf_token": csrf,
            "break_glass": true,
        }),
        Some(cookie),
    )
}

pub async fn break_glass_handler(
    State(state): State<AdminState>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<BreakGlassRequest>,
) -> Response {
    let xff = header_str(&headers, "x-forwarded-for").map(str::to_string);
    if let Err(limited) = state.auth.rate_limiter.check_bucket(
        "break-glass",
        xff.as_deref(),
        "break-glass",
        std::time::Instant::now(),
        3.0,
        0.05,
    ) {
        return rate_limit_response(limited.retry_after_secs);
    }
    let username = req.username.trim().to_string();
    let reason = req.reason.trim().to_string();
    if username.is_empty()
        || username.len() > 64
        || req.secret.is_empty()
        || req.secret.len() > 4096
        || !(4..=200).contains(&reason.len())
        || req.carrier.as_deref().is_some_and(|c| !matches!(c, "credential" | "token"))
    {
        return break_glass_error(
            StatusCode::BAD_REQUEST,
            "break-glass requires username, secret, carrier credential|token, and a 4-200 char reason",
        );
    }
    let Some(identity) = state.accounts.lookup_identity(&username) else {
        crate::audit::log_event(crate::audit::AuditEvent::BreakGlassDenied {
            username,
            reason: "account not eligible".into(),
        });
        return break_glass_error(StatusCode::FORBIDDEN, "break-glass access denied");
    };
    if identity.role.as_str() != "admin" || !state.accounts.is_break_glass(&username) {
        crate::audit::log_event(crate::audit::AuditEvent::BreakGlassDenied {
            username,
            reason: "not a break-glass admin".into(),
        });
        return break_glass_error(StatusCode::FORBIDDEN, "break-glass access denied");
    }

    let now = session::now_secs();
    let want_token = req.carrier.as_deref() == Some("token");
    let want_credential = req.carrier.as_deref() == Some("credential");
    let mut carrier_used: Option<&'static str> = None;
    if !want_credential && state.auth.break_glass.env_token_valid(&req.secret, now) {
        carrier_used = Some("env_token");
    } else if !want_credential
        && (want_token || req.secret.matches('.').count() == 2)
        && let Ok(claims) = state.auth.keys.verify_strict(&req.secret, &[TYP_ADMIN_ONCE])
        && claims.sub == username
        && let Some(jti) = claims.jti.as_deref()
        && state.auth.sessions.consume_admin_once(jti)
    {
        carrier_used = Some("cli_token");
    }
    if carrier_used.is_none()
        && !want_token
        && state.auth.break_glass.consume_credential(&username, &req.secret, now)
    {
        carrier_used = Some("credential");
    }
    let Some(carrier) = carrier_used else {
        crate::audit::log_event(crate::audit::AuditEvent::BreakGlassDenied {
            username,
            reason: "invalid, expired, or replayed break-glass carrier".into(),
        });
        return break_glass_error(StatusCode::UNAUTHORIZED, "break-glass authentication failed");
    };

    let peer = xff
        .as_deref()
        .and_then(|v| v.split(',').next())
        .unwrap_or("unknown")
        .trim()
        .to_string();
    crate::audit::log_event(crate::audit::AuditEvent::BreakGlassUsed {
        username: username.clone(),
        carrier: carrier.to_string(),
        reason: reason.clone(),
        peer: peer.clone(),
    });
    state.auth.break_glass.record_or_spawn_alert(crate::break_glass::alert_payload(
        &username, carrier, &reason, &peer, now,
    ));
    issue_break_glass_session(&state, &identity)
}

/// Build a no-store login/session response with optional cookie.
pub fn login_success_response(
    runtime: &AuthRuntime,
    body: serde_json::Value,
    cookie: Option<String>,
) -> Response {
    let mut res = Json(body).into_response();
    res.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    res.headers_mut().insert(header::PRAGMA, header::HeaderValue::from_static("no-cache"));
    if let Some(cookie) = cookie
        && let Ok(v) = header::HeaderValue::from_str(&cookie)
    {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    let _ = runtime;
    res
}
