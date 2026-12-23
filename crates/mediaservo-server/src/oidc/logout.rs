//! OIDC logout helpers (M4 slice 4): back-channel logout token verification
//! and RP-initiated end-session URL construction.

use std::collections::HashSet;

use jsonwebtoken::{DecodingKey, Validation};
use serde_json::Value;

use super::jwks::{JwksCache, JwkKey};
use super::provider::OidcHttp;
use super::{OidcConfig, normalize_issuer};

pub const BACKCHANNEL_LOGOUT_EVENT: &str = "http://schemas.openid.net/event/backchannel-logout";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogoutClaims {
    pub issuer: String,
    pub subject: Option<String>,
    pub sid: Option<String>,
    pub jti: Option<String>,
    pub exp: u64,
}

fn alg_name(alg: jsonwebtoken::Algorithm) -> Result<&'static str, String> {
    match alg {
        jsonwebtoken::Algorithm::RS256 => Ok("RS256"),
        jsonwebtoken::Algorithm::ES256 => Ok("ES256"),
        other => Err(format!("oidc logout token: algorithm {other:?} is not allowed")),
    }
}

fn aud_contains(claims: &Value, want: &str) -> bool {
    match claims.get("aud") {
        Some(Value::String(s)) => s == want,
        Some(Value::Array(arr)) => arr.iter().any(|v| v.as_str() == Some(want)),
        _ => false,
    }
}

pub(crate) fn verify_logout_token_with_key(
    cfg: &OidcConfig,
    key: &JwkKey,
    token: &str,
    now: u64,
) -> Result<LogoutClaims, String> {
    let header = jsonwebtoken::decode_header(token)
        .map_err(|e| format!("oidc logout token: bad header: {e}"))?;
    let alg = alg_name(header.alg)?;
    if !cfg.access_token.allowed_algs.iter().any(|a| a == alg) {
        return Err(format!("oidc logout token: alg {alg} is not in allowed_algs"));
    }
    if let Some(typ) = header.typ.as_deref()
        && !typ.eq_ignore_ascii_case("logout+jwt")
    {
        return Err("oidc logout token: typ must be logout+jwt".into());
    }
    let kid = header
        .kid
        .as_deref()
        .filter(|k| !k.is_empty())
        .ok_or("oidc logout token: missing kid header")?;
    if key.kid != kid || key.alg != alg {
        return Err("oidc logout token: kid/alg does not match selected JWK".into());
    }
    let (decoding_key, alg_enum) = key.decoding_key()?;
    if alg_enum != header.alg {
        return Err("oidc logout token: JWK alg mismatch".into());
    }
    let mut validation = Validation::new(alg_enum);
    validation.leeway = cfg.clock_skew_secs;
    validation.validate_exp = false;
    validation.validate_nbf = false;
    validation.validate_aud = false;
    validation.required_spec_claims = HashSet::from(["exp".to_string()]);
    let data = jsonwebtoken::decode::<Value>(token, &decoding_key, &validation)
        .map_err(|e| format!("oidc logout token: signature/claims invalid: {e}"))?;
    let claims = data.claims;
    if !claims.is_object() {
        return Err("oidc logout token: payload is not an object".into());
    }
    let iss = claims
        .get("iss")
        .and_then(Value::as_str)
        .ok_or("oidc logout token: missing iss")?;
    if normalize_issuer(iss)? != normalize_issuer(&cfg.issuer)? {
        return Err("oidc logout token: issuer mismatch".into());
    }
    if !aud_contains(&claims, &cfg.client_id) {
        return Err("oidc logout token: aud missing client_id".into());
    }
    let exp = claims
        .get("exp")
        .and_then(Value::as_u64)
        .ok_or("oidc logout token: missing exp")?;
    if now > exp.saturating_add(cfg.clock_skew_secs) {
        return Err("oidc logout token: expired".into());
    }
    let iat = claims
        .get("iat")
        .and_then(Value::as_u64)
        .ok_or("oidc logout token: missing iat")?;
    if iat > now.saturating_add(cfg.clock_skew_secs) {
        return Err("oidc logout token: iat in the future".into());
    }
    if claims.get("nonce").is_some() {
        return Err("oidc logout token: nonce must not be present".into());
    }
    let events = claims
        .get("events")
        .and_then(Value::as_object)
        .ok_or("oidc logout token: missing events")?;
    match events.get(BACKCHANNEL_LOGOUT_EVENT) {
        Some(Value::Object(_)) => {}
        _ => return Err("oidc logout token: backchannel-logout event missing".into()),
    }
    let subject = claims
        .get("sub")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let sid = claims
        .get("sid")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if subject.is_none() && sid.is_none() {
        return Err("oidc logout token: needs sub or sid".into());
    }
    let jti = claims
        .get("jti")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Ok(LogoutClaims {
        issuer: normalize_issuer(iss)?,
        subject,
        sid,
        jti,
        exp,
    })
}

pub async fn verify_logout_token(
    cfg: &OidcConfig,
    cache: &JwksCache,
    http: &OidcHttp,
    jwks_uri: &str,
    token: &str,
    now: u64,
) -> Result<LogoutClaims, String> {
    let header = jsonwebtoken::decode_header(token)
        .map_err(|e| format!("oidc logout token: bad header: {e}"))?;
    let alg = alg_name(header.alg)?;
    if !cfg.access_token.allowed_algs.iter().any(|a| a == alg) {
        return Err(format!("oidc logout token: alg {alg} is not in allowed_algs"));
    }
    let kid = header
        .kid
        .as_deref()
        .filter(|k| !k.is_empty())
        .ok_or("oidc logout token: missing kid header")?;
    let key = cache.key_for(http, jwks_uri, kid, alg, now).await?;
    verify_logout_token_with_key(cfg, &key, token, now)
}

/// Build RP-initiated logout URL; requested post-logout URI must exactly match
/// the configured allowlist (provider `end_session_endpoint` is required).
pub fn build_end_session_url(
    end_session_endpoint: &str,
    cfg: &OidcConfig,
    id_token_hint: Option<&str>,
    post_logout_redirect_uri: Option<&str>,
    state: &str,
) -> Result<String, String> {
    if let Some(uri) = post_logout_redirect_uri
        && !cfg.post_logout_redirect_uris.iter().any(|u| u == uri)
    {
        return Err("oidc logout: post_logout_redirect_uri is not allowlisted".into());
    }
    let mut params: Vec<(&str, String)> = Vec::new();
    if let Some(hint) = id_token_hint {
        params.push(("id_token_hint", hint.to_string()));
    }
    if let Some(uri) = post_logout_redirect_uri {
        params.push(("post_logout_redirect_uri", uri.to_string()));
    }
    if !state.is_empty() {
        params.push(("state", state.to_string()));
    }
    let query = params
        .iter()
        .map(|(k, v)| format!("{}={}", super::transactions::percent_encode(k), super::transactions::percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    if query.is_empty() {
        Ok(end_session_endpoint.to_string())
    } else {
        let sep = if end_session_endpoint.contains('?') { '&' } else { '?' };
        Ok(format!("{end_session_endpoint}{sep}{query}"))
    }
}

pub(crate) fn decoding_key_for_test(key: &JwkKey) -> Result<(DecodingKey, jsonwebtoken::Algorithm), String> {
    key.decoding_key()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oidc::jwks::parse_jwks;
    use base64::Engine as _;
    use jsonwebtoken::{Algorithm, EncodingKey, Header};
    use serde_json::json;

    const X: &str = "oFLRwW_mE5iVOV2tlkZf2tBJVdKaBD5v1o4esMFf5rk";
    const Y: &str = "9omHkHMvVxknACiBBA8zQX2w99U3GCodNJIsVEKGDaE";
    const PEM: &str = "-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgx1LNrL6Vg3AUvJAg
uooO1qlDx4QVL2GsNlhwpwCB7ayhRANCAASgUtHBb+YTmJU5Xa2WRl/a0ElV0poE
Pm/Wjh6wwV/mufaJh5BzL1cZJwAogQQPM0F9sPfVNxgqHTSSLFRChg2h
-----END PRIVATE KEY-----";

    fn cfg() -> OidcConfig {
        OidcConfig::from_yaml(r#"
schema_version: 1
provider_id: "keycloak-dev"
issuer: "https://idp.example/realms/msrtc"
client_id: "mediaservo-backend"
client_secret_env: "MEDIASERVO_OIDC_CLIENT_SECRET"
redirect_uri: "https://ms.example/api/auth/oidc/callback"
post_logout_redirect_uris: ["https://ms.example/admin/login"]
scopes: ["openid"]
clock_skew_secs: 60
access_token:
  format: "jwt"
  expected_audience: "mediaservo-api"
  allowed_algs: ["ES256"]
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
"#).unwrap()
    }

    fn key() -> JwkKey {
        let algs = vec!["ES256".to_string()];
        parse_jwks(&json!({"keys":[{"kty":"EC","use":"sig","crv":"P-256","alg":"ES256","kid":"k1","x":X,"y":Y}]}), &algs)
            .unwrap()
            .select("k1", "ES256")
            .unwrap()
            .clone()
    }

    fn sign(claims: Value, typ: Option<&str>) -> String {
        let mut h = Header::new(Algorithm::ES256);
        h.kid = Some("k1".into());
        h.typ = typ.map(str::to_string);
        jsonwebtoken::encode(&h, &claims, &EncodingKey::from_ec_pem(PEM.as_bytes()).unwrap()).unwrap()
    }

    fn good(now: u64) -> Value {
        json!({
            "iss":"https://idp.example/realms/msrtc",
            "aud":"mediaservo-backend",
            "iat": now,
            "exp": now + 300,
            "jti":"logout-1",
            "sid":"sid-1",
            "events":{"http://schemas.openid.net/event/backchannel-logout":{}}
        })
    }

    #[test]
    fn valid_logout_token_and_typ_rules() {
        let now = 1_000_000;
        let c = cfg();
        let k = key();
        for typ in [None, Some("logout+jwt")] {
            let token = sign(good(now), typ);
            let lc = verify_logout_token_with_key(&c, &k, &token, now).unwrap();
            assert_eq!(lc.sid.as_deref(), Some("sid-1"));
            assert_eq!(lc.jti.as_deref(), Some("logout-1"));
        }
        let bad_typ = sign(good(now), Some("JWT"));
        assert!(verify_logout_token_with_key(&c, &k, &bad_typ, now)
            .unwrap_err()
            .contains("typ must be logout+jwt"));
    }

    #[test]
    fn logout_token_negative_cases() {
        let now = 1_000_000;
        let c = cfg();
        let k = key();
        let check = |claims: Value| verify_logout_token_with_key(&c, &k, &sign(claims, Some("logout+jwt")), now);
        // nonce present
        let mut cl = good(now);
        cl["nonce"] = json!("n");
        assert!(check(cl).unwrap_err().contains("nonce must not be present"));
        // missing events
        let mut cl = good(now);
        cl.as_object_mut().unwrap().remove("events");
        assert!(check(cl).unwrap_err().contains("events"));
        // wrong event key
        let mut cl = good(now);
        cl["events"] = json!({"other":{}});
        assert!(check(cl).unwrap_err().contains("event missing"));
        // no sub and no sid
        let mut cl = good(now);
        cl.as_object_mut().unwrap().remove("sid");
        assert!(check(cl).unwrap_err().contains("needs sub or sid"));
        // aud mismatch
        let mut cl = good(now);
        cl["aud"] = json!("other");
        assert!(check(cl).unwrap_err().contains("aud missing client_id"));
        // iss mismatch
        let mut cl = good(now);
        cl["iss"] = json!("https://evil.example/realms/msrtc");
        assert!(check(cl).unwrap_err().contains("issuer mismatch"));
        // expired / future iat
        let mut cl = good(now);
        cl["exp"] = json!(now - 3600);
        assert!(check(cl).unwrap_err().contains("expired"));
        let mut cl = good(now);
        cl["iat"] = json!(now + 3600);
        assert!(check(cl).unwrap_err().contains("future"));
        // missing iat
        let mut cl = good(now);
        cl.as_object_mut().unwrap().remove("iat");
        assert!(check(cl).unwrap_err().contains("missing iat"));
        // sub-only accepted
        let mut cl = good(now);
        cl.as_object_mut().unwrap().remove("sid");
        cl["sub"] = json!("u-1");
        assert_eq!(check(cl).unwrap().subject.as_deref(), Some("u-1"));
    }

    #[test]
    fn end_session_url_requires_allowlisted_redirect_and_encodes_params() {
        let c = cfg();
        let url = build_end_session_url(
            "https://idp.example/realms/msrtc/logout",
            &c,
            Some("a.b.c"),
            Some("https://ms.example/admin/login"),
            "st-1",
        )
        .unwrap();
        assert!(url.contains("id_token_hint=a.b.c"));
        assert!(url.contains("post_logout_redirect_uri=https%3A%2F%2Fms.example%2Fadmin%2Flogin"));
        assert!(url.contains("state=st-1"));
        let err = build_end_session_url(
            "https://idp.example/logout",
            &c,
            None,
            Some("https://evil.example/"),
            "s",
        )
        .unwrap_err();
        assert!(err.contains("not allowlisted"));
        let no_redirect = build_end_session_url("https://idp.example/logout", &c, Some("h"), None, "").unwrap();
        assert_eq!(no_redirect, "https://idp.example/logout?id_token_hint=h");
    }

    #[allow(dead_code)]
    fn _b64(s: &str) -> String {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(s.as_bytes())
    }
}
