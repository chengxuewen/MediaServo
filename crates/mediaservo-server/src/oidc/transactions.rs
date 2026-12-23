//! OIDC login transaction table (M4 slice 3): one-time state/nonce/PKCE(S256)
//! bounded in-memory store, TTL 5–10 minutes, restart loses unfinished logins.

use std::collections::BTreeMap;
use std::sync::Mutex;

use base64::Engine as _;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::OidcConfig;
use crate::session::random_b64;

pub const OIDC_TX_TTL_SECS: u64 = 300;
pub const OIDC_TX_MAX_ENTRIES: usize = 1024;
pub const COOKIE_OIDC_TX_HOST: &str = "__Host-ms_oidc_tx";
pub const COOKIE_OIDC_TX_DEV: &str = "ms_oidc_tx_dev";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OidcTransaction {
    /// Browser-bound transaction id (stored in the tx cookie, not in the URL).
    pub id: String,
    pub state: String,
    pub nonce: String,
    pub code_verifier: String,
    pub created_at: u64,
    pub expires_at: u64,
    /// Validated local post-login path (single leading '/', never '//').
    pub return_to: Option<String>,
}

impl OidcTransaction {
    pub fn code_challenge(&self) -> String {
        s256_challenge(&self.code_verifier)
    }
}

pub fn s256_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

/// Validate an optional post-login redirect target: local absolute path only.
pub fn validate_return_to(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if !raw.starts_with('/')
        || raw.starts_with("//")
        || raw.contains('\\')
        || raw.contains('\r')
        || raw.contains('\n')
        || raw.len() > 512
    {
        return Err("invalid return_to (must be a local absolute path)".into());
    }
    Ok(Some(raw.to_string()))
}

pub struct TransactionTable {
    ttl_secs: u64,
    max_entries: usize,
    inner: Mutex<BTreeMap<String, OidcTransaction>>,
}

impl Default for TransactionTable {
    fn default() -> Self {
        Self::new(OIDC_TX_TTL_SECS, OIDC_TX_MAX_ENTRIES)
    }
}

impl TransactionTable {
    pub fn new(ttl_secs: u64, max_entries: usize) -> Self {
        let ttl_secs = ttl_secs.clamp(300, 600);
        Self {
            ttl_secs,
            max_entries,
            inner: Mutex::new(BTreeMap::new()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, OidcTransaction>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn purge_locked(map: &mut BTreeMap<String, OidcTransaction>, now: u64) {
        map.retain(|_, tx| tx.expires_at > now);
    }

    pub fn len(&self, now: u64) -> usize {
        let mut map = self.lock();
        Self::purge_locked(&mut map, now);
        map.len()
    }

    pub fn is_empty(&self, now: u64) -> bool {
        self.len(now) == 0
    }

    /// Create a bounded one-time login transaction.
    pub fn issue(&self, now: u64, return_to: Option<&str>) -> Result<OidcTransaction, String> {
        let return_to = validate_return_to(return_to)?;
        let mut map = self.lock();
        Self::purge_locked(&mut map, now);
        if map.len() >= self.max_entries {
            return Err("oidc transaction table is full; retry later".into());
        }
        let tx = OidcTransaction {
            id: random_b64(32),
            state: random_b64(32),
            nonce: random_b64(32),
            code_verifier: random_b64(48),
            created_at: now,
            expires_at: now.saturating_add(self.ttl_secs),
            return_to,
        };
        map.insert(tx.id.clone(), tx.clone());
        Ok(tx)
    }

    /// One-time consume: the entry is removed on any callback attempt; state is
    /// compared constant-time and expiry is enforced.
    pub fn consume(&self, id: &str, state: &str, now: u64) -> Result<OidcTransaction, String> {
        let mut map = self.lock();
        Self::purge_locked(&mut map, now);
        let tx = map
            .remove(id)
            .ok_or_else(|| "oidc transaction not found or already consumed".to_string())?;
        if tx.expires_at <= now {
            return Err("oidc transaction expired".into());
        }
        if tx.state.as_bytes().ct_eq(state.as_bytes()).unwrap_u8() != 1 {
            return Err("oidc transaction state mismatch".into());
        }
        Ok(tx)
    }
}

pub(super) fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Build the authorization-code redirect URL with PKCE S256 + state/nonce.
pub fn build_authorization_url(
    authorization_endpoint: &str,
    cfg: &OidcConfig,
    tx: &OidcTransaction,
) -> String {
    let scope = cfg.scopes.join(" ");
    let params = [
        ("response_type", "code".to_string()),
        ("client_id", cfg.client_id.clone()),
        ("redirect_uri", cfg.redirect_uri.clone()),
        ("scope", scope),
        ("state", tx.state.clone()),
        ("nonce", tx.nonce.clone()),
        ("code_challenge", tx.code_challenge()),
        ("code_challenge_method", "S256".to_string()),
    ];
    let query: Vec<String> = params
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect();
    let sep = if authorization_endpoint.contains('?') { '&' } else { '?' };
    format!("{authorization_endpoint}{sep}{}", query.join("&"))
}

pub fn oidc_tx_cookie_name(secure: bool) -> &'static str {
    if secure { COOKIE_OIDC_TX_HOST } else { COOKIE_OIDC_TX_DEV }
}

pub fn build_tx_cookie(name: &str, value: &str, secure: bool, max_age: u64) -> String {
    let mut c = format!(
        "{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}"
    );
    if secure {
        c.push_str("; Secure");
    }
    c
}

pub fn clear_tx_cookie(name: &str, secure: bool) -> String {
    build_tx_cookie(name, "", secure, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"
schema_version: 1
provider_id: "keycloak-dev"
issuer: "http://127.0.0.1:8080/realms/msrtc"
client_id: "mediaservo-backend"
client_secret_env: "MEDIASERVO_OIDC_CLIENT_SECRET"
redirect_uri: "http://127.0.0.1:9801/api/auth/oidc/callback"
scopes: ["openid", "profile"]
allow_insecure_loopback_http: true
access_token:
  format: "jwt"
  expected_audience: "mediaservo-api"
  allowed_algs: ["RS256", "ES256"]
claims_mapping:
  roles:
    - { claim: "ms_roles", kind: array }
  role_values:
    "ms-viewer": "viewer"
    "ms-admin": "admin"
  device_scope:
    claim: "ms_device_scope"
    kind: array
    optional: true
    item_pattern: "^[A-Za-z0-9._:-]{1,64}$"
"#;

    fn cfg() -> OidcConfig {
        OidcConfig::from_yaml(VALID).unwrap()
    }

    #[test]
    fn pkce_s256_matches_rfc7636_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r-wW1r6c2bJk";
        assert_eq!(s256_challenge(verifier), "byYnUkdWcMV88jj-YRCyXiJW4axSWEThSZVpKiTs_dc");
    }

    #[test]
    fn issue_consume_once_and_replay_rejected() {
        let t = TransactionTable::new(300, 8);
        let tx = t.issue(1000, Some("/devices")).unwrap();
        assert_eq!(tx.expires_at, 1300);
        assert_eq!(tx.return_to.as_deref(), Some("/devices"));
        assert_eq!(t.len(1000), 1);
        let got = t.consume(&tx.id, &tx.state, 1001).unwrap();
        assert_eq!(got.nonce, tx.nonce);
        assert!(t.consume(&tx.id, &tx.state, 1002).unwrap_err().contains("not found"));
        assert!(t.is_empty(1002));
    }

    #[test]
    fn state_mismatch_expiry_and_unbounded_cap_fail_closed() {
        let t = TransactionTable::new(300, 2);
        let tx = t.issue(1000, None).unwrap();
        assert!(t.consume(&tx.id, "wrong-state", 1001).unwrap_err().contains("state mismatch"));
        // consumed even on mismatch -> replay fails
        assert!(t.consume(&tx.id, &tx.state, 1001).is_err());
        let tx = t.issue(1000, None).unwrap();
        assert!(t.consume(&tx.id, &tx.state, 1300).is_err());
        let _a = t.issue(2000, None).unwrap();
        let _b = t.issue(2000, None).unwrap();
        assert!(t.issue(2000, None).unwrap_err().contains("full"));
        // expired entries purged -> capacity available again
        let _c = t.issue(2400, None).unwrap();
        assert_eq!(t.len(2400), 1);
    }

    #[test]
    fn return_to_whitelist_rejects_external_and_control_chars() {
        assert_eq!(validate_return_to(Some("/admin/devices")).unwrap().as_deref(), Some("/admin/devices"));
        assert_eq!(validate_return_to(Some("")).unwrap(), None);
        for bad in ["https://evil.example/x", "//evil.example", "/a\\b", "/a\r\nb"] {
            assert!(validate_return_to(Some(bad)).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn authorization_url_contains_required_pkce_state_nonce_params() {
        let t = TransactionTable::new(300, 8);
        let tx = t.issue(1000, None).unwrap();
        let url = build_authorization_url("https://idp.example/authorize", &cfg(), &tx);
        assert!(url.starts_with("https://idp.example/authorize?"));
        assert!(url.contains("response_type=code"));
        assert!(url.contains("client_id=mediaservo-backend"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A9801%2Fapi%2Fauth%2Foidc%2Fcallback"));
        assert!(url.contains("scope=openid%20profile"));
        assert!(url.contains(&format!("state={}", tx.state)));
        assert!(url.contains(&format!("nonce={}", tx.nonce)));
        assert!(url.contains(&format!("code_challenge={}", tx.code_challenge())));
        assert!(url.contains("code_challenge_method=S256"));
    }

    #[test]
    fn cookie_attributes_host_secure_lax_httponly_path() {
        let secure = build_tx_cookie(oidc_tx_cookie_name(true), "abc", true, 300);
        assert!(secure.starts_with("__Host-ms_oidc_tx=abc;"));
        assert!(secure.contains("Path=/"));
        assert!(secure.contains("HttpOnly"));
        assert!(secure.contains("SameSite=Lax"));
        assert!(secure.contains("Secure"));
        assert!(secure.contains("Max-Age=300"));
        let dev = build_tx_cookie(oidc_tx_cookie_name(false), "abc", false, 300);
        assert!(dev.starts_with("ms_oidc_tx_dev=abc;"));
        assert!(!dev.contains("Secure"));
        assert!(clear_tx_cookie(oidc_tx_cookie_name(true), true).contains("Max-Age=0"));
    }
}
