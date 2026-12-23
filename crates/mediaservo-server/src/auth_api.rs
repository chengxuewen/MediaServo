//! Hardened auth request authentication + session endpoints (M1; F2/F3/F16).

use crate::admin::{AdminState, ErrorResponse};
use crate::session::{
    self, build_clear_cookie, cookie_value, session_cookie_name, AuthRuntime, TYP_ADMIN_ONCE,
    TYP_SDK, TYP_SESSION,
};
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::Json;
use mediaservo_common::auth::{JwtAuth, JwtClaims};

#[derive(Debug, Clone)]
pub struct AuthPrincipal {
    pub claims: JwtClaims,
    pub csrf: Option<String>,
    pub used_cookie: bool,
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
    if let Some(key_id) = claims.sub.strip_prefix("apikey:") {
        match state.api_registry.lookup(key_id) {
            Some(entry) => {
                claims.role = Some(entry.role.as_str().to_string());
                claims.vehicles = Some(entry.vehicles.clone());
            }
            None => return Err(auth_err(StatusCode::UNAUTHORIZED, "api key revoked")),
        }
    } else if claims.typ.as_deref() != Some(TYP_ADMIN_ONCE) {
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

    Ok(AuthPrincipal { claims, csrf, used_cookie })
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
        "auth_mode": "local",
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
