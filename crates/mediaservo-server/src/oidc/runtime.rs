//! OIDC runtime: lazy discovery cache, authorization-code + PKCE login start,
//! callback token exchange + dual-token verification, provider health state.

use std::sync::Arc;

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::Mutex;
use tokio::sync::RwLock;

use super::jwks::JwksCache;
use super::logout::{LogoutClaims, build_end_session_url, verify_logout_token};
use super::provider::{DiscoveryDocument, OidcHttp};
use super::tokens::verify_tokens;
use super::transactions::{
    OidcTransaction, TransactionTable, build_authorization_url, validate_return_to,
};
use super::{OidcConfig, OidcPrincipal, normalize_issuer};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderHealth {
    /// `reachable` | `degraded` | `unreachable`
    pub health: &'static str,
    pub checked_at: u64,
    /// `live` | `stale` | `unknown`
    pub source: &'static str,
}

#[derive(Debug, Clone)]
pub struct OidcLoginResult {
    pub principal: OidcPrincipal,
    pub return_to: Option<String>,
    pub oidc_sid: Option<String>,
    /// Provider ID token kept memory-only for RP-initiated logout hint.
    pub id_token_hint: String,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    id_token: String,
    #[serde(default)]
    token_type: Option<String>,
}

pub struct OidcRuntime {
    pub cfg: OidcConfig,
    pub http: OidcHttp,
    pub jwks_cache: JwksCache,
    pub transactions: TransactionTable,
    discovery: RwLock<Option<DiscoveryDocument>>,
    health: RwLock<ProviderHealth>,
    id_token_hints: Mutex<BTreeMap<String, (String, u64)>>,
}

impl std::fmt::Debug for OidcRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OidcRuntime")
            .field("provider_id", &self.cfg.provider_id)
            .finish()
    }
}

impl OidcRuntime {
    pub fn new(cfg: OidcConfig) -> Result<Self, String> {
        cfg.validate()?;
        let http = OidcHttp::new()?;
        let jwks_cache = JwksCache::new(&cfg);
        Ok(Self {
            cfg,
            http,
            jwks_cache,
            transactions: TransactionTable::default(),
            discovery: RwLock::new(None),
            health: RwLock::new(ProviderHealth {
                health: "unreachable",
                checked_at: 0,
                source: "unknown",
            }),
            id_token_hints: Mutex::new(BTreeMap::new()),
        })
    }

    pub async fn health(&self) -> ProviderHealth {
        self.health.read().await.clone()
    }

    async fn set_health(&self, health: &'static str, checked_at: u64, source: &'static str) {
        *self.health.write().await = ProviderHealth { health, checked_at, source };
    }

    async fn discovery(&self, now: u64) -> Result<DiscoveryDocument, String> {
        if let Some(d) = self.discovery.read().await.clone() {
            return Ok(d);
        }
        match self.http.fetch_discovery(&self.cfg).await {
            Ok(doc) => {
                *self.discovery.write().await = Some(doc.clone());
                self.set_health("reachable", now, "live").await;
                Ok(doc)
            }
            Err(e) => {
                self.set_health("unreachable", now, "live").await;
                Err(format!("oidc provider unreachable: {e}"))
            }
        }
    }

    /// Start a login: fetch discovery (lazy), create one-time transaction and
    /// return it plus the provider authorization redirect URL.
    pub async fn begin_login(
        &self,
        now: u64,
        return_to: Option<&str>,
    ) -> Result<(OidcTransaction, String), String> {
        let return_to = validate_return_to(return_to)?;
        let doc = self.discovery(now).await?;
        let tx = self
            .transactions
            .issue(now, return_to.as_deref())
            .map_err(|e| format!("oidc start: {e}"))?;
        let url = build_authorization_url(&doc.authorization_endpoint, &self.cfg, &tx);
        Ok((tx, url))
    }

    /// Complete a login: consume transaction (one-time + state/cookie match),
    /// validate optional RFC 9207 `iss`, exchange the code at the token endpoint
    /// (confidential client + PKCE verifier), verify ID + access tokens, map claims.
    /// Provider tokens never leave this function / are never written to disk.
    pub async fn complete_login(
        &self,
        now: u64,
        tx_cookie_id: &str,
        state: &str,
        code: &str,
        iss_param: Option<&str>,
    ) -> Result<OidcLoginResult, String> {
        if code.trim().is_empty() {
            return Err("oidc callback: missing code".into());
        }
        let tx = self
            .transactions
            .consume(tx_cookie_id, state, now)
            .map_err(|e| format!("oidc callback: {e}"))?;
        if let Some(iss) = iss_param {
            if normalize_issuer(iss)? != self.cfg.normalized_issuer() {
                return Err("oidc callback: iss parameter mismatch (RFC 9207)".into());
            }
        }
        let doc = self.discovery(now).await?;
        let secret = self
            .cfg
            .resolve_client_secret()
            .map_err(|e| format!("oidc client secret: {e}"))?;
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", self.cfg.redirect_uri.as_str()),
            ("client_id", self.cfg.client_id.as_str()),
            ("client_secret", secret.as_str()),
            ("code_verifier", tx.code_verifier.as_str()),
        ];
        let val = self
            .http
            .post_form_json(
                &doc.token_endpoint,
                &form,
                self.cfg.jwks_cache.timeout_secs,
                self.cfg.jwks_cache.max_bytes,
            )
            .await
            .map_err(|e| format!("oidc token exchange failed: {e}"))?;
        let tr: TokenResponse = serde_json::from_value(val)
            .map_err(|e| format!("oidc token response invalid: {e}"))?;
        if let Some(tt) = &tr.token_type
            && !tt.eq_ignore_ascii_case("bearer")
        {
            return Err("oidc token response: unsupported token_type".into());
        }
        let verified = verify_tokens(
            &self.cfg,
            &self.jwks_cache,
            &self.http,
            &doc.jwks_uri,
            &tr.id_token,
            &tr.access_token,
            &tx.nonce,
            now,
            None,
        )
        .await?;
        let oidc_sid = verified
            .id_claims
            .get("sid")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Ok(OidcLoginResult {
            principal: verified.principal,
            return_to: tx.return_to,
            oidc_sid,
            id_token_hint: tr.id_token,
        })
    }

    /// Remember the provider ID token hint for RP-initiated logout (memory-only, bounded).
    pub fn remember_id_token_hint(&self, jti: &str, token: &str, exp: u64, now: u64) {
        let mut map = self.id_token_hints.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, (_, e)| *e > now);
        if map.len() >= 1024 {
            return;
        }
        map.insert(jti.to_string(), (token.to_string(), exp));
    }

    fn take_id_token_hint(&self, jti: &str, now: u64) -> Option<String> {
        let mut map = self.id_token_hints.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, (_, e)| *e > now);
        map.remove(jti).map(|(t, _)| t)
    }

    /// Verify a back-channel logout token via discovery + JWKS.
    pub async fn backchannel_logout(
        &self,
        now: u64,
        token: &str,
    ) -> Result<LogoutClaims, String> {
        let doc = self.discovery(now).await?;
        verify_logout_token(
            &self.cfg,
            &self.jwks_cache,
            &self.http,
            &doc.jwks_uri,
            token,
            now,
        )
        .await
    }

    /// Build the provider end-session redirect for RP-initiated logout. Returns
    /// `Ok(None)` when no provider endpoint is available (local logout still succeeds).
    pub async fn build_logout_redirect(
        &self,
        jti: &str,
        requested_post_logout_uri: Option<&str>,
        now: u64,
    ) -> Result<Option<String>, String> {
        let hint = self.take_id_token_hint(jti, now);
        let doc = match self.discovery(now).await {
            Ok(d) => d,
            Err(_) => return Ok(None),
        };
        let Some(endpoint) = doc.end_session_endpoint.as_deref() else {
            return Ok(None);
        };
        let state = crate::session::random_b64(16);
        build_end_session_url(
            endpoint,
            &self.cfg,
            hint.as_deref(),
            requested_post_logout_uri,
            &state,
        )
        .map(Some)
    }
}

pub type SharedOidcRuntime = Arc<OidcRuntime>;

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{Algorithm, EncodingKey, Header};
    use serde_json::{Value, json};
    use std::collections::HashMap;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const X: &str = "oFLRwW_mE5iVOV2tlkZf2tBJVdKaBD5v1o4esMFf5rk";
    const Y: &str = "9omHkHMvVxknACiBBA8zQX2w99U3GCodNJIsVEKGDaE";
    const PEM: &str = "-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgx1LNrL6Vg3AUvJAg
uooO1qlDx4QVL2GsNlhwpwCB7ayhRANCAASgUtHBb+YTmJU5Xa2WRl/a0ElV0poE
Pm/Wjh6wwV/mufaJh5BzL1cZJwAogQQPM0F9sPfVNxgqHTSSLFRChg2h
-----END PRIVATE KEY-----";

    struct MockState {
        responses: HashMap<String, (u16, String)>,
        seen_bodies: Vec<String>,
    }

    async fn spawn_mock(
        responses: HashMap<String, (u16, String)>,
    ) -> (String, Arc<Mutex<MockState>>, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = Arc::new(Mutex::new(MockState { responses, seen_bodies: Vec::new() }));
        let st = Arc::clone(&state);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break };
                let st = Arc::clone(&st);
                tokio::spawn(async move {
                    let mut buf = Vec::<u8>::new();
                    let mut tmp = [0u8; 4096];
                    let header_end;
                    loop {
                        let n = sock.read(&mut tmp).await.unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = pos + 4;
                            break;
                        }
                    }
                    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                    let mut lines = head.lines();
                    let reqline = lines.next().unwrap_or("");
                    let path = reqline.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let content_len: usize = lines
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    while buf.len() < header_end + content_len {
                        let n = sock.read(&mut tmp).await.unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                    }
                    let body = String::from_utf8_lossy(&buf[header_end..]).to_string();
                    let (status, resp_body) = {
                        let mut g = st.lock().unwrap();
                        g.seen_bodies.push(format!("{path} {body}"));
                        g.responses.get(&path).cloned().unwrap_or((404, "{}".to_string()))
                    };
                    let resp = format!(
                        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        resp_body.len(),
                        resp_body
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });
        (format!("http://{addr}"), state, handle)
    }

    fn sign(claims: Value, kid: &str) -> String {
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some(kid.to_string());
        jsonwebtoken::encode(
            &header,
            &claims,
            &EncodingKey::from_ec_pem(PEM.as_bytes()).unwrap(),
        )
        .unwrap()
    }

    fn jwks() -> Value {
        json!({"keys":[{"kty":"EC","use":"sig","crv":"P-256","alg":"ES256","kid":"k1","x":X,"y":Y}]})
    }

    #[tokio::test]
    async fn login_exchange_verifies_both_tokens_and_maps_principal() {
        // config with client_secret_file (0600) to avoid env races
        let dir = tempfile::tempdir().unwrap();
        let secret_path = dir.path().join("secret");
        std::fs::write(&secret_path, "top-secret\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&secret_path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        // first server needed to know addr; pre-bind with placeholder discovery later updated
        let (base, state, handle) = spawn_mock(HashMap::new()).await;
        let issuer = format!("{base}/realms/msrtc");
        let discovery = json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{base}/realms/msrtc/auth"),
            "token_endpoint": format!("{base}/realms/msrtc/token"),
            "jwks_uri": format!("{base}/realms/msrtc/certs"),
            "end_session_endpoint": format!("{base}/realms/msrtc/logout"),
        });
        {
            let mut g = state.lock().unwrap();
            g.responses.insert(
                "/realms/msrtc/.well-known/openid-configuration".into(),
                (200, discovery.to_string()),
            );
            g.responses.insert("/realms/msrtc/certs".into(), (200, jwks().to_string()));
        }
        let yaml = format!(
            r#"
schema_version: 1
provider_id: "keycloak-dev"
issuer: "{issuer}"
client_id: "mediaservo-backend"
client_secret_file: "{}"
redirect_uri: "{base}/api/auth/oidc/callback"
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
"#,
            secret_path.display()
        );
        let cfg = OidcConfig::from_yaml(&yaml).unwrap();
        let rt = OidcRuntime::new(cfg).unwrap();
        let now = crate::session::now_secs();
        let (tx, url) = rt.begin_login(now, Some("/devices")).await.unwrap();
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains(&format!("state={}", tx.state)));
        assert_eq!(rt.health().await.health, "reachable");

        // dynamic token response bound to tx.nonce
        let access = sign(
            json!({
                "iss": issuer, "sub":"u-1", "aud":"mediaservo-api",
                "exp": now + 600, "iat": now,
                "ms_roles":["ms-admin"], "ms_device_scope":["v1"]
            }),
            "k1",
        );
        let id = sign(
            json!({
                "iss": issuer, "sub":"u-1", "aud":"mediaservo-backend",
                "exp": now + 600, "iat": now, "nonce": tx.nonce, "sid":"sid-9"
            }),
            "k1",
        );
        let token_resp = json!({
            "access_token": access, "id_token": id, "token_type":"Bearer", "expires_in": 300
        });
        state.lock().unwrap().responses.insert(
            "/realms/msrtc/token".into(),
            (200, token_resp.to_string()),
        );

        let res = rt
            .complete_login(now + 1, &tx.id, &tx.state, "auth-code-1", Some(&issuer))
            .await
            .unwrap();
        assert_eq!(res.principal.role, crate::roles::CockpitRole::Admin);
        assert_eq!(res.principal.subject, "u-1");
        assert_eq!(res.principal.vehicles, Some(vec!["v1".to_string()]));
        assert_eq!(res.return_to.as_deref(), Some("/devices"));
        assert_eq!(res.oidc_sid.as_deref(), Some("sid-9"));
        let jti = "local-jti-1";
        rt.remember_id_token_hint(jti, &res.id_token_hint, now + 900, now);
        let logout_url = rt
            .build_logout_redirect(jti, None, now)
            .await
            .unwrap()
            .expect("redirect");
        assert!(logout_url.contains("id_token_hint="), "{logout_url}");
        assert!(logout_url.contains("state="), "{logout_url}");
        // hint is one-shot
        assert!(rt.build_logout_redirect(jti, None, now).await.unwrap().unwrap().contains("state="));
        let bodies = state.lock().unwrap().seen_bodies.clone();
        let token_call = bodies.iter().find(|b| b.starts_with("/realms/msrtc/token ")).unwrap();
        assert!(token_call.contains("grant_type=authorization_code"));
        assert!(token_call.contains("code=auth-code-1"));
        assert!(token_call.contains("client_secret=top-secret"));
        assert!(token_call.contains("code_verifier="));
        assert!(token_call.contains("redirect_uri="));
        handle.abort();
    }

    #[tokio::test]
    async fn replay_wrong_state_and_iss_mismatch_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s");
        std::fs::write(&path, "sec").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let (base, state, handle) = spawn_mock(HashMap::new()).await;
        let issuer = format!("{base}/realms/msrtc");
        let discovery = json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{base}/realms/msrtc/auth"),
            "token_endpoint": format!("{base}/realms/msrtc/token"),
            "jwks_uri": format!("{base}/realms/msrtc/certs"),
        });
        state.lock().unwrap().responses.insert(
            "/realms/msrtc/.well-known/openid-configuration".into(),
            (200, discovery.to_string()),
        );
        let yaml = format!(
            r#"
schema_version: 1
provider_id: "keycloak-dev"
issuer: "{issuer}"
client_id: "mediaservo-backend"
client_secret_file: "{}"
redirect_uri: "{base}/api/auth/oidc/callback"
scopes: ["openid"]
allow_insecure_loopback_http: true
access_token:
  format: "jwt"
  expected_audience: "mediaservo-api"
  allowed_algs: ["ES256"]
claims_mapping:
  roles:
    - {{ claim: "ms_roles", kind: array }}
  role_values:
    "ms-viewer": "viewer"
  device_scope:
    claim: "ms_device_scope"
    kind: array
    optional: true
    item_pattern: "^[A-Za-z0-9._:-]{{1,64}}$"
"#,
            path.display()
        );
        let cfg = OidcConfig::from_yaml(&yaml).unwrap();
        let rt = OidcRuntime::new(cfg).unwrap();
        let now = crate::session::now_secs();
        let (tx, _) = rt.begin_login(now, None).await.unwrap();
        // wrong state
        assert!(rt.complete_login(now, &tx.id, "wrong", "c", None).await.unwrap_err().contains("state mismatch"));
        // transaction consumed on failed attempt -> replay fails
        assert!(rt.complete_login(now, &tx.id, &tx.state, "c", None).await.unwrap_err().contains("not found"));
        // iss mismatch (fresh tx)
        let (tx2, _) = rt.begin_login(now, None).await.unwrap();
        let err = rt
            .complete_login(now, &tx2.id, &tx2.state, "c", Some("https://evil.example/realms/x"))
            .await
            .unwrap_err();
        assert!(err.contains("iss parameter mismatch"), "{err}");
        handle.abort();
    }

    #[tokio::test]
    async fn unreachable_provider_reports_health_and_blocks_login() {
        let yaml = r#"
schema_version: 1
provider_id: "keycloak-dev"
issuer: "http://127.0.0.1:1/realms/msrtc"
client_id: "mediaservo-backend"
client_secret_env: "MEDIASERVO_OIDC_CLIENT_SECRET"
redirect_uri: "http://127.0.0.1:9801/api/auth/oidc/callback"
scopes: ["openid"]
allow_insecure_loopback_http: true
access_token:
  format: "jwt"
  expected_audience: "mediaservo-api"
  allowed_algs: ["RS256"]
claims_mapping:
  roles:
    - { claim: "ms_roles", kind: array }
  role_values:
    "ms-admin": "admin"
  device_scope:
    claim: "ms_device_scope"
    kind: array
    optional: true
    item_pattern: "^[A-Za-z0-9._:-]{1,64}$"
"#;
        let rt = OidcRuntime::new(OidcConfig::from_yaml(yaml).unwrap()).unwrap();
        assert_eq!(rt.health().await.source, "unknown");
        let err = rt.begin_login(crate::session::now_secs(), None).await.unwrap_err();
        assert!(err.contains("unreachable"), "{err}");
        let h = rt.health().await;
        assert_eq!(h.health, "unreachable");
        assert_eq!(h.source, "live");
    }
}
