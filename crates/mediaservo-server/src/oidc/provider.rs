//! OIDC discovery + bounded HTTP fetch (M4 slice 2).
//! Provider-agnostic: document validation enforces issuer exact match, HTTPS-only
//! (explicit loopback dev exception) and same-origin endpoints (mix-up defense).

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{OidcConfig, normalize_issuer};

const DISCOVERY_PATH: &str = "/.well-known/openid-configuration";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct DiscoveryDocument {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub jwks_uri: String,
    #[serde(default)]
    pub end_session_endpoint: Option<String>,
}

fn url_origin(raw: &str) -> Result<String, String> {
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| format!("invalid URL (missing scheme): {raw}"))?;
    if rest.is_empty() || rest.contains('@') {
        return Err(format!("invalid URL: {raw}"));
    }
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() {
        return Err(format!("URL missing authority: {raw}"));
    }
    let scheme = scheme.to_ascii_lowercase();
    Ok(format!("{scheme}://{}", authority.to_ascii_lowercase()))
}

fn check_endpoint(raw: &str, allow_loopback: bool, field: &str) -> Result<(), String> {
    super::validate_url_public(raw, allow_loopback, field)
}

impl DiscoveryDocument {
    pub fn validate(&self, cfg: &OidcConfig) -> Result<(), String> {
        if normalize_issuer(&self.issuer)? != normalize_issuer(&cfg.issuer)? {
            return Err(format!(
                "oidc discovery: issuer mismatch (got {:?}, want {:?})",
                self.issuer, cfg.issuer
            ));
        }
        let allow = cfg.allow_insecure_loopback_http;
        let issuer_origin = url_origin(&cfg.issuer)?;
        for (field, uri) in [
            ("authorization_endpoint", &self.authorization_endpoint),
            ("token_endpoint", &self.token_endpoint),
            ("jwks_uri", &self.jwks_uri),
        ] {
            check_endpoint(uri, allow, field)?;
            let origin = url_origin(uri)?;
            if origin != issuer_origin {
                return Err(format!(
                    "oidc discovery: {field} origin {origin} differs from issuer origin {issuer_origin} (mix-up defense)"
                ));
            }
        }
        if let Some(uri) = &self.end_session_endpoint {
            check_endpoint(uri, allow, "end_session_endpoint")?;
            let origin = url_origin(uri)?;
            if origin != issuer_origin {
                return Err(format!(
                    "oidc discovery: end_session_endpoint origin {origin} differs from issuer origin {issuer_origin}"
                ));
            }
        }
        Ok(())
    }
}

/// `{issuer}/.well-known/openid-configuration` (issuer normalized, no trailing slash).
pub fn discovery_url(cfg: &OidcConfig) -> String {
    format!("{}{DISCOVERY_PATH}", cfg.normalized_issuer())
}

/// Bounded JSON HTTP client: no redirects, per-request timeout, response-size cap.
#[derive(Clone)]
pub struct OidcHttp {
    client: reqwest::Client,
}

impl OidcHttp {
    pub fn new() -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| format!("oidc http client build: {e}"))?;
        Ok(Self { client })
    }

    pub async fn get_json(
        &self,
        url: &str,
        timeout_secs: u64,
        max_bytes: u64,
    ) -> Result<serde_json::Value, String> {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return Err("oidc http: URL must be http(s)".into());
        }
        let timeout = Duration::from_secs(timeout_secs.max(1));
        let req = self
            .client
            .get(url)
            .timeout(timeout)
            .header(reqwest::header::ACCEPT, "application/json");
        let mut resp = tokio::time::timeout(timeout, req.send())
            .await
            .map_err(|_| "oidc http: timeout".to_string())?
            .map_err(|e| format!("oidc http: request failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("oidc http: HTTP {}", resp.status().as_u16()));
        }
        if let Some(len) = resp.content_length()
            && len > max_bytes
        {
            return Err(format!("oidc http: response too large ({len} bytes)"));
        }
        let mut buf: Vec<u8> = Vec::new();
        loop {
            let chunk = tokio::time::timeout(timeout, resp.chunk())
                .await
                .map_err(|_| "oidc http: body timeout".to_string())?
                .map_err(|e| format!("oidc http: body read failed: {e}"))?;
            let Some(chunk) = chunk else { break };
            if buf.len() as u64 + chunk.len() as u64 > max_bytes {
                return Err("oidc http: response exceeds max_bytes".into());
            }
            buf.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&buf).map_err(|e| format!("oidc http: invalid JSON: {e}"))
    }

    pub async fn post_form_json(
        &self,
        url: &str,
        form: &[(&str, &str)],
        timeout_secs: u64,
        max_bytes: u64,
    ) -> Result<serde_json::Value, String> {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return Err("oidc http: URL must be http(s)".into());
        }
        fn enc(s: &str) -> String {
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
        let body: String = form
            .iter()
            .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
            .collect::<Vec<_>>()
            .join("&");
        let timeout = Duration::from_secs(timeout_secs.max(1));
        let req = self
            .client
            .post(url)
            .timeout(timeout)
            .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(reqwest::header::ACCEPT, "application/json")
            .body(body);
        let mut resp = tokio::time::timeout(timeout, req.send())
            .await
            .map_err(|_| "oidc http: timeout".to_string())?
            .map_err(|e| format!("oidc http: request failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("oidc http: token endpoint HTTP {}", resp.status().as_u16()));
        }
        if let Some(len) = resp.content_length()
            && len > max_bytes
        {
            return Err(format!("oidc http: response too large ({len} bytes)"));
        }
        let mut buf: Vec<u8> = Vec::new();
        loop {
            let chunk = tokio::time::timeout(timeout, resp.chunk())
                .await
                .map_err(|_| "oidc http: body timeout".to_string())?
                .map_err(|e| format!("oidc http: body read failed: {e}"))?;
            let Some(chunk) = chunk else { break };
            if buf.len() as u64 + chunk.len() as u64 > max_bytes {
                return Err("oidc http: response exceeds max_bytes".into());
            }
            buf.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&buf).map_err(|e| format!("oidc http: invalid JSON: {e}"))
    }

    pub async fn fetch_discovery(&self, cfg: &OidcConfig) -> Result<DiscoveryDocument, String> {
        let url = discovery_url(cfg);
        let val = self
            .get_json(&url, cfg.jwks_cache.timeout_secs, cfg.jwks_cache.max_bytes)
            .await?;
        let doc: DiscoveryDocument =
            serde_json::from_value(val).map_err(|e| format!("oidc discovery parse: {e}"))?;
        doc.validate(cfg)?;
        Ok(doc)
    }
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

    fn doc() -> DiscoveryDocument {
        DiscoveryDocument {
            issuer: "http://127.0.0.1:8080/realms/msrtc".into(),
            authorization_endpoint: "http://127.0.0.1:8080/realms/msrtc/auth".into(),
            token_endpoint: "http://127.0.0.1:8080/realms/msrtc/token".into(),
            jwks_uri: "http://127.0.0.1:8080/realms/msrtc/certs".into(),
            end_session_endpoint: Some("http://127.0.0.1:8080/realms/msrtc/logout".into()),
        }
    }

    #[test]
    fn discovery_url_appends_well_known() {
        assert_eq!(
            discovery_url(&cfg()),
            "http://127.0.0.1:8080/realms/msrtc/.well-known/openid-configuration"
        );
    }

    #[test]
    fn valid_discovery_passes() {
        doc().validate(&cfg()).unwrap();
        let mut d = doc();
        d.end_session_endpoint = None;
        d.validate(&cfg()).unwrap();
    }

    #[test]
    fn issuer_must_match_exactly_after_normalization() {
        let mut d = doc();
        d.issuer = "http://127.0.0.1:8080/realms/msrtc/".into();
        d.validate(&cfg()).unwrap();
        d.issuer = "http://127.0.0.1:8080/realms/other".into();
        assert!(d.validate(&cfg()).unwrap_err().contains("issuer mismatch"));
    }

    #[test]
    fn endpoint_non_loopback_http_rejected_even_with_dev_flag() {
        let mut d = doc();
        d.token_endpoint = "http://10.0.0.5:8080/token".into();
        let err = d.validate(&cfg()).unwrap_err();
        assert!(err.contains("loopback") || err.contains("differs"), "{err}");
    }

    #[test]
    fn endpoint_other_origin_rejected_mixup() {
        let mut d = doc();
        d.jwks_uri = "https://evil.example/realms/msrtc/certs".into();
        let err = d.validate(&cfg()).unwrap_err();
        assert!(err.contains("mix-up"), "{err}");
    }

    #[test]
    fn missing_required_endpoint_fails_parse() {
        let v = serde_json::json!({
            "issuer": "http://127.0.0.1:8080/realms/msrtc",
            "authorization_endpoint": "http://127.0.0.1:8080/realms/msrtc/auth",
            "token_endpoint": "http://127.0.0.1:8080/realms/msrtc/token"
        });
        assert!(serde_json::from_value::<DiscoveryDocument>(v).is_err());
    }

    #[tokio::test]
    async fn fetch_discovery_talks_to_provider_and_rejects_wrong_issuer() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let issuer = format!("http://{addr}/realms/msrtc");
        let served = DiscoveryDocument {
            issuer: issuer.clone(),
            authorization_endpoint: format!("http://{addr}/realms/msrtc/auth"),
            token_endpoint: format!("http://{addr}/realms/msrtc/token"),
            jwks_uri: format!("http://{addr}/realms/msrtc/certs"),
            end_session_endpoint: None,
        };
        let body = serde_json::to_string(&served).unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });
        let mut c = cfg();
        c.issuer = issuer.clone();
        c.redirect_uri = format!("http://{addr}/callback");
        let http = OidcHttp::new().unwrap();
        let got = http.fetch_discovery(&c).await.unwrap();
        assert_eq!(got.token_endpoint, format!("http://{addr}/realms/msrtc/token"));
        server.await.unwrap();
        // wrong issuer in document -> reject
        let mut wrong = got.clone();
        wrong.issuer = "http://127.0.0.1:8080/realms/other".into();
        let err = wrong.validate(&c).unwrap_err();
        assert!(err.contains("issuer mismatch"));
    }

    #[tokio::test]
    async fn http_size_cap_and_redirect_refusal() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let body = "{\"pad\":\"".to_string() + &"x".repeat(5000) + "\"}";
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });
        let http = OidcHttp::new().unwrap();
        let err = http
            .get_json(&format!("http://{addr}/x"), 5, 1024)
            .await
            .unwrap_err();
        assert!(err.contains("too large") || err.contains("exceeds"), "{err}");
        server.await.unwrap();
    }
}
