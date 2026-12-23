//! Bounded JWKS cache + key selection (M4 slice 2).
//! Validates kty/use/alg binding, caps TTL/stale/refetch rate, and fails closed on
//! unknown kid/alg or expired cache.

use std::collections::BTreeMap;

use base64::Engine as _;
use jsonwebtoken::{Algorithm, DecodingKey};
use serde_json::Value;
use tokio::sync::Mutex;

use super::OidcConfig;
use super::provider::OidcHttp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JwkMaterial {
    Rsa { n: String, e: String },
    Ec { x: String, y: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JwkKey {
    pub kid: String,
    pub alg: String,
    pub material: JwkMaterial,
}

impl JwkKey {
    pub fn decoding_key(&self) -> Result<(DecodingKey, Algorithm), String> {
        match &self.material {
            JwkMaterial::Rsa { n, e } => {
                let key = DecodingKey::from_rsa_components(n, e)
                    .map_err(|e| format!("jwks: invalid RSA key {kid}: {e}", kid = self.kid))?;
                Ok((key, Algorithm::RS256))
            }
            JwkMaterial::Ec { x, y } => {
                let key = DecodingKey::from_ec_components(x, y)
                    .map_err(|e| format!("jwks: invalid EC key {kid}: {e}", kid = self.kid))?;
                Ok((key, Algorithm::ES256))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JwkSet {
    keys: BTreeMap<String, Vec<JwkKey>>,
}

impl JwkSet {
    pub fn len(&self) -> usize {
        self.keys.values().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn select(&self, kid: &str, alg: &str) -> Result<&JwkKey, String> {
        if let Some(list) = self.keys.get(kid)
            && let Some(key) = list.iter().find(|k| k.alg == alg)
        {
            return Ok(key);
        }
        Err(format!("jwks: unknown kid {kid:?} for alg {alg}"))
    }
}

fn b64url_decode(s: &str, field: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(s)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(s))
        .map_err(|_| format!("jwks: {field} is not valid base64url"))
}

/// Parse a JWKS document. Keys with `use != "sig"` or disallowed `alg` are ignored;
/// malformed keys for an allowed algorithm fail closed; an empty usable set fails.
pub fn parse_jwks(json: &Value, allowed_algs: &[String]) -> Result<JwkSet, String> {
    let arr = json
        .get("keys")
        .and_then(Value::as_array)
        .ok_or("jwks: missing keys array")?;
    let mut keys: BTreeMap<String, Vec<JwkKey>> = BTreeMap::new();
    for item in arr {
        let obj = item.as_object().ok_or("jwks: key entry is not an object")?;
        if let Some(use_) = obj.get("use").and_then(Value::as_str)
            && use_ != "sig"
        {
            continue;
        }
        let kty = obj.get("kty").and_then(Value::as_str).ok_or("jwks: key missing kty")?;
        let crv = obj.get("crv").and_then(Value::as_str);
        let alg_field = obj.get("alg").and_then(Value::as_str);
        let alg = match alg_field {
            Some(a) => a.to_string(),
            None => match (kty, crv) {
                ("RSA", _) => "RS256".to_string(),
                ("EC", Some("P-256")) => "ES256".to_string(),
                _ => continue,
            },
        };
        if !allowed_algs.iter().any(|a| a == &alg) {
            continue;
        }
        let kid = match obj.get("kid").and_then(Value::as_str) {
            Some(k) if !k.is_empty() && k.len() <= 128 => k.to_string(),
            _ => continue,
        };
        let material = match alg.as_str() {
            "RS256" => {
                if kty != "RSA" {
                    return Err(format!(
                        "jwks: key {kid} alg RS256 requires kty RSA, got {kty}"
                    ));
                }
                let n = obj
                    .get("n")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("jwks: RSA key {kid} missing n"))?;
                let e = obj
                    .get("e")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("jwks: RSA key {kid} missing e"))?;
                let nb = b64url_decode(n, "n")?;
                let eb = b64url_decode(e, "e")?;
                if nb.len() < 128 || eb.is_empty() {
                    return Err(format!("jwks: RSA key {kid} parameters too small"));
                }
                JwkMaterial::Rsa { n: n.to_string(), e: e.to_string() }
            }
            "ES256" => {
                if kty != "EC" || crv != Some("P-256") {
                    return Err(format!(
                        "jwks: key {kid} alg ES256 requires kty EC crv P-256"
                    ));
                }
                let x = obj
                    .get("x")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("jwks: EC key {kid} missing x"))?;
                let y = obj
                    .get("y")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("jwks: EC key {kid} missing y"))?;
                if b64url_decode(x, "x")?.len() != 32 || b64url_decode(y, "y")?.len() != 32 {
                    return Err(format!("jwks: EC key {kid} coordinates must be 32 bytes"));
                }
                JwkMaterial::Ec { x: x.to_string(), y: y.to_string() }
            }
            _ => continue,
        };
        let entry = keys.entry(kid.clone()).or_default();
        if entry.iter().any(|k| k.alg == alg) {
            return Err(format!("jwks: duplicate key kid {kid} alg {alg}"));
        }
        entry.push(JwkKey { kid, alg, material });
    }
    if keys.is_empty() {
        return Err("jwks: no usable signing keys".into());
    }
    Ok(JwkSet { keys })
}

struct JwksInner {
    set: Option<JwkSet>,
    fetched_at: u64,
    last_attempt: Option<u64>,
}

pub struct JwksCache {
    ttl_secs: u64,
    max_stale_secs: u64,
    min_refresh_interval_secs: u64,
    timeout_secs: u64,
    max_bytes: u64,
    allowed_algs: Vec<String>,
    inner: Mutex<JwksInner>,
}

impl JwksCache {
    pub fn new(cfg: &OidcConfig) -> Self {
        let j = &cfg.jwks_cache;
        Self {
            ttl_secs: j.ttl_secs,
            max_stale_secs: j.max_stale_secs,
            min_refresh_interval_secs: j.min_refresh_interval_secs,
            timeout_secs: j.timeout_secs,
            max_bytes: j.max_bytes,
            allowed_algs: cfg.access_token.allowed_algs.clone(),
            inner: Mutex::new(JwksInner { set: None, fetched_at: 0, last_attempt: None }),
        }
    }

    async fn fetch(&self, http: &OidcHttp, jwks_uri: &str) -> Result<JwkSet, String> {
        let val = http.get_json(jwks_uri, self.timeout_secs, self.max_bytes).await?;
        parse_jwks(&val, &self.allowed_algs)
    }

    /// Resolve a verification key for `(kid, alg)`, refreshing within the bounded
    /// cache policy: TTL, max-stale fallback, min-refresh throttle, unknown-kid refetch.
    pub async fn key_for(
        &self,
        http: &OidcHttp,
        jwks_uri: &str,
        kid: &str,
        alg: &str,
        now: u64,
    ) -> Result<JwkKey, String> {
        if !self.allowed_algs.iter().any(|a| a == alg) {
            return Err(format!("jwks: algorithm {alg} is not allowed"));
        }
        let mut inner = self.inner.lock().await;
        let fresh = inner.set.is_some() && now.saturating_sub(inner.fetched_at) <= self.ttl_secs;
        let key_missing = inner
            .set
            .as_ref()
            .is_none_or(|s| s.select(kid, alg).is_err());
        let should_refresh = !fresh || key_missing;
        let can_attempt = match inner.last_attempt {
            None => true,
            Some(t) => now.saturating_sub(t) >= self.min_refresh_interval_secs,
        };
        let mut refresh_err: Option<String> = None;
        if should_refresh && can_attempt {
            inner.last_attempt = Some(now);
            match self.fetch(http, jwks_uri).await {
                Ok(set) => {
                    inner.set = Some(set);
                    inner.fetched_at = now;
                }
                Err(e) => refresh_err = Some(e),
            }
        }
        if let Some(set) = &inner.set {
            let age = now.saturating_sub(inner.fetched_at);
            if age <= self.ttl_secs || age <= self.max_stale_secs {
                match set.select(kid, alg) {
                    Ok(k) => return Ok(k.clone()),
                    Err(e) => {
                        return Err(match refresh_err {
                            Some(re) => format!("{e}; refresh failed: {re}"),
                            None => e,
                        });
                    }
                }
            }
        }
        Err(refresh_err.unwrap_or_else(|| {
            if should_refresh {
                "jwks: refresh throttled and no usable cached key".into()
            } else {
                "jwks: no usable key".into()
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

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

    fn rsa_jwks(kid: &str) -> Value {
        let n = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(vec![7u8; 256]);
        let e = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([1u8, 0, 1]);
        serde_json::json!({"keys":[{"kty":"RSA","use":"sig","alg":"RS256","kid":kid,"n":n,"e":e}]})
    }

    fn ec_jwks(kid: &str) -> Value {
        let x = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([9u8; 32]);
        let y = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([11u8; 32]);
        serde_json::json!({"keys":[{"kty":"EC","use":"sig","crv":"P-256","alg":"ES256","kid":kid,"x":x,"y":y}]})
    }

    #[test]
    fn parses_rsa_and_ec_and_selects_by_kid_alg() {
        let algs = vec!["RS256".to_string(), "ES256".to_string()];
        let set = parse_jwks(&rsa_jwks("k1"), &algs).unwrap();
        let k = set.select("k1", "RS256").unwrap();
        assert_eq!(k.kid, "k1");
        assert!(k.decoding_key().is_ok());
        assert!(set.select("k1", "ES256").is_err());
        assert!(set.select("nope", "RS256").is_err());
        let set = parse_jwks(&ec_jwks("k2"), &algs).unwrap();
        let k = set.select("k2", "ES256").unwrap();
        assert!(matches!(k.material, JwkMaterial::Ec { .. }));
        assert!(k.decoding_key().is_ok());
    }

    #[test]
    fn skips_enc_and_disallowed_alg_but_rejects_empty_or_malformed_allowed() {
        let algs = vec!["RS256".to_string()];
        let enc = serde_json::json!({"keys":[{"kty":"RSA","use":"enc","kid":"e1","n":"AQ","e":"AQAB"}]});
        assert!(parse_jwks(&enc, &algs).unwrap_err().contains("no usable"));
        let other = serde_json::json!({"keys":[{"kty":"RSA","use":"sig","alg":"RS512","kid":"k","n":"AQ","e":"AQAB"}]});
        assert!(parse_jwks(&other, &algs).unwrap_err().contains("no usable"));
        let mismatch = serde_json::json!({"keys":[{"kty":"EC","use":"sig","alg":"RS256","kid":"k","n":"AQ","e":"AQAB"}]});
        assert!(parse_jwks(&mismatch, &algs).unwrap_err().contains("kty RSA"));
        let missing = serde_json::json!({"keys":[{"kty":"RSA","alg":"RS256","kid":"k","e":"AQAB"}]});
        assert!(parse_jwks(&missing, &algs).unwrap_err().contains("missing n"));
        assert!(parse_jwks(&serde_json::json!({}), &algs).unwrap_err().contains("keys array"));
    }

    struct ServerState {
        status: std::sync::atomic::AtomicU16,
        body: String,
        hits: std::sync::atomic::AtomicUsize,
    }

    async fn spawn_server(initial: Value) -> (String, Arc<ServerState>, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = Arc::new(ServerState {
            status: std::sync::atomic::AtomicU16::new(200),
            body: serde_json::to_string(&initial).unwrap(),
            hits: std::sync::atomic::AtomicUsize::new(0),
        });
        let st = Arc::clone(&state);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break };
                let st = Arc::clone(&st);
                let body = st.body.clone();
                let status = st.status.load(std::sync::atomic::Ordering::SeqCst);
                st.hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let resp = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });
        (format!("http://{addr}/certs"), state, handle)
    }

    #[tokio::test]
    async fn cache_ttl_unknown_kid_refetch_throttle_and_stale_fallback() {
        let (url, state, handle) = spawn_server(rsa_jwks("k1")).await;
        let c = cfg();
        let cache = JwksCache::new(&c);
        let http = OidcHttp::new().unwrap();

        // first fetch
        let k = cache.key_for(&http, &url, "k1", "RS256", 1000).await.unwrap();
        assert_eq!(k.kid, "k1");
        assert_eq!(state.hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        // within TTL: cached, no fetch
        cache.key_for(&http, &url, "k1", "RS256", 1100).await.unwrap();
        assert_eq!(state.hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        // unknown kid inside min-refresh window: throttled, no fetch
        let err = cache.key_for(&http, &url, "nope", "RS256", 1010).await.unwrap_err();
        assert!(err.contains("unknown kid"), "{err}");
        assert_eq!(state.hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        // disallowed alg rejected before any fetch
        let err = cache.key_for(&http, &url, "k1", "HS256", 1100).await.unwrap_err();
        assert!(err.contains("not allowed"));
        // stale beyond TTL, server now failing -> serve stale within max_stale
        state
            .hits
            .store(0, std::sync::atomic::Ordering::SeqCst);
        state
            .status
            .store(500, std::sync::atomic::Ordering::SeqCst);
        let k = cache.key_for(&http, &url, "k1", "RS256", 2000).await.unwrap();
        assert_eq!(k.kid, "k1");
        assert_eq!(state.hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        // beyond max_stale (1000 + 3600) with failing server -> error
        let err = cache.key_for(&http, &url, "k1", "RS256", 5000).await.unwrap_err();
        assert!(err.contains("HTTP 500"), "{err}");
        handle.abort();
    }
}
