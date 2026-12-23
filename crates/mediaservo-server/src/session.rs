//! Hardened local session, JWT key set, CSRF/WS ticket and revocation store (M1; F2/F3/F16).
//!
//! - `typ/iss/aud/kid/jti` are mandatory on new tokens (legacy setup tokens fail closed).
//! - Browser sessions are identified by jti and can be revoked server-side immediately.
//! - WS tickets are 30s, one-time, bound to a session jti.

use base64::Engine;
use dashmap::DashMap;
use mediaservo_common::auth::JwtClaims;
use mediaservo_common::config::{JwtSigningKey, ServerConfig};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const JWT_ISS: &str = "mediaservo";
pub const JWT_AUD: &str = "mediaservo-api";
pub const TYP_SESSION: &str = "sess";
pub const TYP_SDK: &str = "sdk";
pub const TYP_ADMIN_ONCE: &str = "admin_once";
pub const COOKIE_SESSION_HOST: &str = "__Host-ms_session";
pub const COOKIE_SESSION_DEV: &str = "ms_session_dev";
pub const CSRF_HEADER: &str = "x-csrf-token";
pub const WS_TICKET_TTL_SECS: u64 = 30;

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn random_b64(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    OsRng.fill_bytes(&mut buf);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf)
}

#[derive(Debug, Clone)]
struct KeyEntry {
    kid: String,
    secret: Vec<u8>,
}

/// JWT signing/verification key set (current key first, rotated keys retained).
#[derive(Debug, Clone)]
pub struct JwtKeySet {
    keys: Vec<KeyEntry>,
    current: usize,
}

impl JwtKeySet {
    pub fn from_config(cfg: &ServerConfig) -> Result<Self, String> {
        let mut keys = Vec::new();
        if !cfg.jwt_signing_keys.is_empty() {
            for JwtSigningKey { kid, secret, .. } in &cfg.jwt_signing_keys {
                if kid.is_empty() || kid.len() > 64 {
                    return Err("jwt_signing_keys: kid must be 1-64 chars".into());
                }
                if secret.len() < 32 {
                    return Err(format!("jwt_signing_keys[{kid}]: secret must be >= 32 bytes"));
                }
                if keys.iter().any(|k: &KeyEntry| k.kid == *kid) {
                    return Err(format!("jwt_signing_keys: duplicate kid {kid:?}"));
                }
                keys.push(KeyEntry { kid: kid.clone(), secret: secret.as_bytes().to_vec() });
            }
        } else {
            if let Some(s) = cfg.admin_jwt_secret.as_deref().filter(|s| !s.is_empty()) {
                keys.push(KeyEntry { kid: "legacy-admin".into(), secret: s.as_bytes().to_vec() });
            }
            if let Some(s) = cfg.jwt_secret.as_deref().filter(|s| !s.is_empty())
                && cfg.admin_jwt_secret.as_deref() != Some(s)
            {
                keys.push(KeyEntry { kid: "legacy-jwt".into(), secret: s.as_bytes().to_vec() });
            }
        }
        if keys.is_empty() {
            return Err("no JWT signing key configured (jwt_signing_keys or admin_jwt_secret)".into());
        }
        Ok(Self { keys, current: 0 })
    }

    pub fn with_keys_for_test(kid: &str, secret: &str) -> Self {
        Self {
            keys: vec![KeyEntry { kid: kid.into(), secret: secret.as_bytes().to_vec() }],
            current: 0,
        }
    }

    pub fn current_kid(&self) -> &str {
        &self.keys[self.current].kid
    }

    /// Sign claims with the current key. Caller supplies typ/jti/expiry fields.
    pub fn sign(&self, claims: &JwtClaims) -> Result<String, String> {
        let key = &self.keys[self.current];
        let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256);
        header.kid = Some(key.kid.clone());
        header.typ = Some("JWT".into());
        jsonwebtoken::encode(
            &header,
            claims,
            &jsonwebtoken::EncodingKey::from_secret(&key.secret),
        )
        .map_err(|e| format!("JWT sign error: {e}"))
    }

    /// Verify signature + exp, then require the hardening fields and allowed typ.
    pub fn verify_strict(
        &self,
        token: &str,
        allowed_types: &[&str],
    ) -> Result<JwtClaims, String> {
        let header = jsonwebtoken::decode_header(token).map_err(|e| format!("JWT header: {e}"))?;
        if header.alg != jsonwebtoken::Algorithm::HS256 {
            return Err("JWT alg not allowed".into());
        }
        let candidates: Vec<&KeyEntry> = match header.kid.as_deref() {
            Some(kid) => self.keys.iter().filter(|k| k.kid == kid).collect(),
            None => self.keys.iter().collect(),
        };
        if candidates.is_empty() {
            return Err("JWT unknown kid".into());
        }
        let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::HS256);
        validation.validate_exp = true;
        validation.validate_aud = false;
        validation.leeway = 5;
        let mut last_err = String::from("JWT verify failed");
        for key in candidates {
            match jsonwebtoken::decode::<JwtClaims>(
                token,
                &jsonwebtoken::DecodingKey::from_secret(&key.secret),
                &validation,
            ) {
                Ok(data) => {
                    let c = data.claims;
                    if c.iss.as_deref() != Some(JWT_ISS) || c.aud.as_deref() != Some(JWT_AUD) {
                        return Err("JWT iss/aud mismatch".into());
                    }
                    let typ = c.typ.as_deref().unwrap_or("");
                    if !allowed_types.contains(&typ) {
                        return Err("JWT typ not allowed".into());
                    }
                    if c.jti.as_deref().is_none_or(str::is_empty) {
                        return Err("JWT missing jti".into());
                    }
                    return Ok(c);
                }
                Err(e) => last_err = format!("JWT verify: {e}"),
            }
        }
        Err(last_err)
    }

    /// Verify a token with an explicit expected type.
    pub fn verify(&self, token: &str, expected_type: &str) -> Result<JwtClaims, String> {
        self.verify_strict(token, &[expected_type])
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub jti: String,
    pub sub: String,
    pub role: String,
    #[serde(default)]
    pub vehicles: Option<Vec<String>>,
    #[serde(default)]
    pub auth_version: Option<u64>,
    pub csrf: String,
    pub exp: u64,
    pub created_at: u64,
    pub typ: String,
    #[serde(default)]
    pub peers: Vec<String>,
    #[serde(default)]
    pub oidc_sid: Option<String>,
    #[serde(default)]
    pub oidc_iss: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WsTicket {
    pub jti: String,
    pub exp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedState {
    sessions: Vec<SessionRecord>,
    revoked: Vec<(String, u64)>,
    #[serde(default)]
    admin_once: Vec<(String, u64)>,
    #[serde(default)]
    oidc_logout_jti: Vec<(String, u64)>,
}

/// Bounded in-memory session registry + persistent revocation/state file.
#[derive(Debug)]
pub struct SessionStore {
    sessions: DashMap<String, SessionRecord>,
    revoked: DashMap<String, u64>,
    admin_once: DashMap<String, u64>,
    oidc_logout_jti: DashMap<String, u64>,
    ws_tickets: DashMap<String, WsTicket>,
    state_path: Option<PathBuf>,
}

impl SessionStore {
    pub fn new(state_path: Option<PathBuf>) -> Self {
        let store = Self {
            sessions: DashMap::new(),
            revoked: DashMap::new(),
            admin_once: DashMap::new(),
            oidc_logout_jti: DashMap::new(),
            ws_tickets: DashMap::new(),
            state_path,
        };
        let _ = store.load_from_disk();
        store
    }

    pub fn memory() -> Self {
        Self::new(None)
    }

    pub fn load_from_disk(&self) -> Result<(), String> {
        let Some(path) = &self.state_path else { return Ok(()) };
        if !path.exists() {
            return Ok(());
        }
        let text = crate::secure_fs::read_private_file(path).map_err(|e| e.to_string())?;
        let state: PersistedState = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let now = now_secs();
        for s in state.sessions {
            if s.exp > now {
                self.sessions.insert(s.jti.clone(), s);
            }
        }
        for (jti, exp) in state.revoked {
            if exp > now {
                self.revoked.insert(jti, exp);
            }
        }
        for (jti, exp) in state.admin_once {
            if exp > now {
                self.admin_once.insert(jti, exp);
            }
        }
        for (jti, exp) in state.oidc_logout_jti {
            if exp > now {
                self.oidc_logout_jti.insert(jti, exp);
            }
        }
        Ok(())
    }

    pub fn persist(&self) -> Result<(), String> {
        let Some(path) = &self.state_path else { return Ok(()) };
        let now = now_secs();
        self.revoked.retain(|_, exp| *exp > now);
        let sessions: Vec<SessionRecord> =
            self.sessions.iter().map(|e| e.value().clone()).collect();
        let revoked: Vec<(String, u64)> =
            self.revoked.iter().map(|e| (e.key().clone(), *e.value())).collect();
        self.admin_once.retain(|_, exp| *exp > now);
        let admin_once: Vec<(String, u64)> =
            self.admin_once.iter().map(|e| (e.key().clone(), *e.value())).collect();
        self.oidc_logout_jti.retain(|_, exp| *exp > now);
        let oidc_logout_jti: Vec<(String, u64)> =
            self.oidc_logout_jti.iter().map(|e| (e.key().clone(), *e.value())).collect();
        let state = PersistedState { sessions, revoked, admin_once, oidc_logout_jti };
        let json = serde_json::to_vec_pretty(&state).map_err(|e| e.to_string())?;
        crate::secure_fs::secure_write(Path::new(path), &json).map_err(|e| e.to_string())
    }

    pub fn insert_session(&self, record: SessionRecord) -> Result<(), String> {
        self.sessions.insert(record.jti.clone(), record);
        self.persist()
    }

    /// Active (unexpired) sessions for a subject, oldest first (admin session view).
    pub fn list_subject(&self, sub: &str) -> Vec<SessionRecord> {
        let now = now_secs();
        let mut out: Vec<SessionRecord> = self
            .sessions
            .iter()
            .filter(|e| e.value().sub == sub && e.value().exp > now)
            .map(|e| e.value().clone())
            .collect();
        out.sort_by_key(|r| r.created_at);
        out
    }

    pub fn get_valid(&self, jti: &str) -> Option<SessionRecord> {
        let now = now_secs();
        if let Some(exp) = self.revoked.get(jti).map(|v| *v.value())
            && exp <= now
        {
            self.revoked.remove(jti);
        } else if self.revoked.contains_key(jti) {
            return None;
        }
        let rec = self.sessions.get(jti).map(|r| r.value().clone())?;
        if rec.exp <= now {
            self.sessions.remove(jti);
            return None;
        }
        Some(rec)
    }

    pub fn is_revoked(&self, jti: &str) -> bool {
        let now = now_secs();
        if let Some(exp) = self.revoked.get(jti).map(|v| *v.value()) {
            if exp > now {
                return true;
            }
            self.revoked.remove(jti);
        }
        false
    }

    pub fn revoke(&self, jti: &str, exp: u64) -> Result<(), String> {
        self.revoked.insert(jti.to_string(), exp.max(now_secs() + 1));
        self.sessions.remove(jti);
        self.ws_tickets.retain(|_, t| t.jti != jti);
        self.persist()
    }

    pub fn revoke_subject(&self, sub: &str) -> Result<Vec<String>, String> {
        let jtis: Vec<String> = self
            .sessions
            .iter()
            .filter(|e| e.value().sub == sub)
            .map(|e| e.key().clone())
            .collect();
        let now = now_secs();
        for jti in &jtis {
            let exp = self.sessions.get(jti).map(|r| r.value().exp).unwrap_or(now + 3600);
            self.revoked.insert(jti.clone(), exp.max(now + 1));
            self.sessions.remove(jti);
            self.ws_tickets.retain(|_, t| t.jti != *jti);
        }
        self.persist()?;
        Ok(jtis)
    }

    /// Back-channel logout `jti` replay prevention (persistent across restart).
    pub fn consume_oidc_logout_jti(&self, jti: &str, exp: u64) -> bool {
        let now = now_secs();
        self.oidc_logout_jti.retain(|_, e| *e > now);
        if self.oidc_logout_jti.contains_key(jti) {
            return false;
        }
        self.oidc_logout_jti.insert(jti.to_string(), exp.max(now + 1));
        let _ = self.persist();
        true
    }

    /// Terminate local sessions matching OIDC `(iss, sub|sid)`; returns removed records
    /// so the caller can drop active WS/SFU peers.
    pub fn terminate_oidc_sessions(
        &self,
        iss: &str,
        sub: Option<&str>,
        sid: Option<&str>,
    ) -> Result<Vec<SessionRecord>, String> {
        let now = now_secs();
        let matched: Vec<SessionRecord> = self
            .sessions
            .iter()
            .filter(|e| {
                let rec = e.value();
                rec.oidc_iss.as_deref() == Some(iss)
                    && (sub.is_some_and(|s| rec.sub == s)
                        || sid.is_some_and(|s| rec.oidc_sid.as_deref() == Some(s)))
            })
            .map(|e| e.value().clone())
            .collect();
        for rec in &matched {
            self.revoked.insert(rec.jti.clone(), rec.exp.max(now + 1));
            self.sessions.remove(&rec.jti);
            self.ws_tickets.retain(|_, t| t.jti != rec.jti);
        }
        if !matched.is_empty() {
            self.persist()?;
        }
        Ok(matched)
    }

    /// Register a one-time admin token jti (loaded from the CLI ledger or issued by CLI/socket).
    pub fn register_admin_once(&self, jti: &str, exp: u64) {
        self.admin_once.insert(jti.to_string(), exp);
    }

    /// Consume a one-time admin token jti exactly once.
    pub fn consume_admin_once(&self, jti: &str) -> bool {
        let now = now_secs();
        match self.admin_once.remove(jti) {
            Some((_, exp)) if exp > now => {
                let _ = self.persist();
                true
            }
            _ => false,
        }
    }

    pub fn attach_peer(&self, jti: &str, peer_id: &str) {
        if let Some(mut rec) = self.sessions.get_mut(jti)
            && !rec.peers.iter().any(|p| p == peer_id)
        {
            rec.peers.push(peer_id.to_string());
        }
    }

    pub fn detach_peer(&self, jti: &str, peer_id: &str) {
        if let Some(mut rec) = self.sessions.get_mut(jti) {
            rec.peers.retain(|p| p != peer_id);
        }
    }

    pub fn issue_ws_ticket(&self, jti: &str) -> Result<String, String> {
        if self.get_valid(jti).is_none() {
            return Err("session not active".into());
        }
        let ticket = random_b64(32);
        self.ws_tickets.insert(
            ticket.clone(),
            WsTicket { jti: jti.to_string(), exp: now_secs() + WS_TICKET_TTL_SECS },
        );
        Ok(ticket)
    }

    /// One-time consume: DashMap remove ensures exactly one concurrent caller wins.
    pub fn consume_ws_ticket(&self, ticket: &str) -> Option<String> {
        let (_, t) = self.ws_tickets.remove(ticket)?;
        if t.exp <= now_secs() {
            return None;
        }
        self.get_valid(&t.jti).map(|_| t.jti)
    }

    pub fn cleanup_expired(&self) {
        let now = now_secs();
        self.sessions.retain(|_, s| s.exp > now);
        self.revoked.retain(|_, exp| *exp > now);
        self.ws_tickets.retain(|_, t| t.exp > now);
        self.admin_once.retain(|_, exp| *exp > now);
        self.oidc_logout_jti.retain(|_, exp| *exp > now);
    }
}


/// Runtime bundle shared by admin API and signaling WS auth.
#[derive(Debug)]
pub struct AuthRuntime {
    pub keys: JwtKeySet,
    pub sessions: SessionStore,
    pub rate_limiter: crate::rate_limit::RateLimiter,
    pub session_ttl_secs: u64,
    pub oidc_session_ttl_secs: u64,
    pub cookie_secure: bool,
    pub allow_insecure_http: bool,
    pub trusted_proxies: Vec<String>,
    pub allowed_origins: Vec<String>,
    /// Platform OIDC runtime (M4); `None` = local auth mode.
    pub oidc: Option<std::sync::Arc<crate::oidc::runtime::OidcRuntime>>,
    /// Break-glass emergency access state (M4 / AU-D17).
    pub break_glass: std::sync::Arc<crate::break_glass::BreakGlassRuntime>,
    /// Unit/integration-test compatibility only; production `from_config` sets false.
    pub legacy_compat_tokens: bool,
}

impl AuthRuntime {
    pub fn from_config(
        cfg: &mediaservo_common::config::ServerConfig,
        session_state_path: Option<PathBuf>,
    ) -> Result<Self, String> {
        crate::oidc::validate_no_server_conflict(cfg)?;
        if cfg.auth.allowed_origins.iter().any(|o| o.trim() == "*") {
            return Err("auth.allowed_origins must not contain '*'".into());
        }
        let keys = JwtKeySet::from_config(cfg)?;
        let secure = cfg.tls.is_some()
            || std::env::var("MEDIASERVO_SECURE_COOKIES").as_deref() == Ok("1");
        let bg_path = session_state_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.join("break_glass.json")));
        let break_glass = std::sync::Arc::new(crate::break_glass::BreakGlassRuntime::load(bg_path)?);
        Ok(Self {
            keys,
            sessions: SessionStore::new(session_state_path),
            rate_limiter: crate::rate_limit::RateLimiter::new(cfg.auth.trusted_proxies.clone()),
            session_ttl_secs: cfg.auth.session_ttl_secs,
            oidc_session_ttl_secs: cfg.auth.oidc_session_ttl_secs,
            cookie_secure: secure,
            allow_insecure_http: cfg.auth.allow_insecure_http,
            trusted_proxies: cfg.auth.trusted_proxies.clone(),
            allowed_origins: cfg.auth.allowed_origins.clone(),
            oidc: None,
            break_glass,
            legacy_compat_tokens: false,
        })
    }

    pub fn for_test(secret: Option<&str>) -> Self {
        let cfg = mediaservo_common::config::ServerConfig {
            admin_jwt_secret: secret.map(str::to_string),
            ..Default::default()
        };
        Self {
            keys: JwtKeySet::from_config(&cfg).unwrap_or_else(|_| {
                JwtKeySet::with_keys_for_test("legacy-admin", "test-fallback-secret-32-bytes!!")
            }),
            sessions: SessionStore::memory(),
            rate_limiter: crate::rate_limit::RateLimiter::new(Vec::new()),
            session_ttl_secs: 3600,
            oidc_session_ttl_secs: 900,
            cookie_secure: false,
            allow_insecure_http: false,
            trusted_proxies: Vec::new(),
            allowed_origins: Vec::new(),
            oidc: None,
            break_glass: std::sync::Arc::new(crate::break_glass::BreakGlassRuntime::for_test()),
            legacy_compat_tokens: true,
        }
    }
}

pub fn cookie_value<'a>(cookie_header: Option<&'a str>, name: &str) -> Option<&'a str> {
    let header = cookie_header?;
    header.split(';').find_map(|part| {
        let part = part.trim();
        let (k, v) = part.split_once('=')?;
        (k == name).then_some(v)
    })
}

pub fn build_tx_cookie_proxy(runtime: &AuthRuntime, tx_id: &str) -> String {
    let secure = runtime.cookie_secure;
    crate::oidc::transactions::build_tx_cookie(
        crate::oidc::transactions::oidc_tx_cookie_name(secure),
        tx_id,
        secure,
        crate::oidc::transactions::OIDC_TX_TTL_SECS,
    )
}

pub fn session_cookie_name(secure: bool) -> &'static str {
    if secure { COOKIE_SESSION_HOST } else { COOKIE_SESSION_DEV }
}

pub fn build_session_cookie(
    name: &str,
    value: &str,
    secure: bool,
    max_age: u64,
) -> String {
    if secure {
        format!(
            "{name}={value}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age={max_age}"
        )
    } else {
        format!("{name}={value}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age}")
    }
}

pub fn build_clear_cookie(name: &str, secure: bool) -> String {
    if secure {
        format!("{name}=; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=0")
    } else {
        format!("{name}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0")
    }
}

pub fn issue_session_token(
    keys: &JwtKeySet,
    sub: &str,
    role: &str,
    vehicles: Option<Vec<String>>,
    auth_version: Option<u64>,
    typ: &str,
    ttl_secs: u64,
) -> Result<(JwtClaims, String), String> {
    let now = now_secs();
    let claims = JwtClaims {
        sub: sub.to_string(),
        iat: now as usize,
        exp: (now + ttl_secs) as usize,
        role: Some(role.to_string()),
        vehicles,
        typ: Some(typ.to_string()),
        iss: Some(JWT_ISS.to_string()),
        aud: Some(JWT_AUD.to_string()),
        jti: Some(random_b64(18)),
        auth_version,
    };
    let token = keys.sign(&claims)?;
    Ok((claims, token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_verify_rejects_missing_typ_iss_jti() {
        let keys = JwtKeySet::with_keys_for_test("k1", "0123456789abcdef0123456789abcdef");
        let now = now_secs();
        let legacy = JwtClaims {
            sub: "admin".into(),
            iat: now as usize,
            exp: (now + 3600) as usize,
            role: Some("admin".into()),
            ..Default::default()
        };
        let token = keys.sign(&legacy).unwrap();
        assert!(keys.verify(&token, TYP_SESSION).is_err());
    }

    #[test]
    fn token_roundtrip_and_revocation() {
        let keys = JwtKeySet::with_keys_for_test("k1", "0123456789abcdef0123456789abcdef");
        let store = SessionStore::memory();
        let (claims, token) =
            issue_session_token(&keys, "alice", "admin", None, Some(1), TYP_SESSION, 60).unwrap();
        let parsed = keys.verify(&token, TYP_SESSION).unwrap();
        assert_eq!(parsed.jti, claims.jti);
        let jti = claims.jti.clone().unwrap();
        store
            .insert_session(SessionRecord {
                jti: jti.clone(),
                sub: "alice".into(),
                role: "admin".into(),
                vehicles: None,
                auth_version: Some(1),
                csrf: random_b64(32),
                exp: claims.exp as u64,
                created_at: now_secs(),
                typ: TYP_SESSION.into(),
                peers: Vec::new(),
                oidc_sid: None,
                oidc_iss: None,
            })
            .unwrap();
        assert!(store.get_valid(&jti).is_some());
        store.revoke(&jti, claims.exp as u64).unwrap();
        assert!(store.get_valid(&jti).is_none());
    }

    #[test]
    fn ws_ticket_is_one_time_and_short_lived() {
        let store = SessionStore::memory();
        let rec = SessionRecord {
            jti: "j1".into(),
            sub: "alice".into(),
            role: "admin".into(),
            vehicles: None,
            auth_version: Some(1),
            csrf: "c".into(),
            exp: now_secs() + 60,
            created_at: now_secs(),
            typ: TYP_SESSION.into(),
            peers: Vec::new(),
            oidc_sid: None,
            oidc_iss: None,
        };
        store.insert_session(rec).unwrap();
        let ticket = store.issue_ws_ticket("j1").unwrap();
        assert_eq!(store.consume_ws_ticket(&ticket).as_deref(), Some("j1"));
        assert_eq!(store.consume_ws_ticket(&ticket), None);
    }

    #[test]
    fn oidc_backchannel_terminates_by_sid_or_sub_and_persists_jti() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sessions.json");
        let store = SessionStore::new(Some(path.clone()));
        let mk = |jti: &str, sub: &str, sid: Option<&str>, iss: &str| SessionRecord {
            jti: jti.into(),
            sub: sub.into(),
            role: "admin".into(),
            vehicles: None,
            auth_version: None,
            csrf: "c".into(),
            exp: now_secs() + 600,
            created_at: now_secs(),
            typ: TYP_SESSION.into(),
            peers: Vec::new(),
            oidc_sid: sid.map(str::to_string),
            oidc_iss: Some(iss.into()),
        };
        store.insert_session(mk("j-oidc1", "sub-1", Some("sid-1"), "https://idp")).unwrap();
        store.insert_session(mk("j-oidc2", "sub-1", Some("sid-2"), "https://idp")).unwrap();
        store.insert_session(mk("j-oidc3", "sub-2", Some("sid-1"), "https://idp")).unwrap();
        // local session (no oidc_iss) is never touched by oidc termination
        let mut local = mk("j-local2", "sub-1", Some("sid-1"), "https://idp");
        local.oidc_iss = None;
        store.insert_session(local).unwrap();
        let recs = store
            .terminate_oidc_sessions("https://idp", Some("sub-1"), Some("sid-1"))
            .unwrap();
        let mut ids: Vec<String> = recs.iter().map(|r| r.jti.clone()).collect();
        ids.sort();
        assert_eq!(ids, vec!["j-oidc1", "j-oidc2", "j-oidc3"]);
        assert!(store.get_valid("j-oidc1").is_none());
        assert!(store.get_valid("j-local2").is_some());
        assert!(store.consume_oidc_logout_jti("lj-1", now_secs() + 60));
        assert!(!store.consume_oidc_logout_jti("lj-1", now_secs() + 60));
        // replay ledger survives restart
        let reloaded = SessionStore::new(Some(path));
        assert!(!reloaded.consume_oidc_logout_jti("lj-1", now_secs() + 60));
    }
}
