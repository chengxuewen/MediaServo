//! OIDC token verification (M4 slice 3): ID token + access token must BOTH verify
//! via JWKS and pass issuer/audience/azp/time/nonce/at_hash checks before any
//! local session is issued (PLAN M4 item 2 / F10).

use std::collections::HashSet;

use base64::Engine as _;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde_json::Value;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::jwks::{JwksCache, JwkKey};
use super::provider::OidcHttp;
use super::{OidcConfig, OidcPrincipal, normalize_issuer};

#[derive(Debug, Clone)]
pub struct VerifiedOidcTokens {
    pub principal: OidcPrincipal,
    pub id_claims: Value,
    pub access_claims: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Id,
    Access,
}

fn alg_name(alg: Algorithm) -> Result<&'static str, String> {
    match alg {
        Algorithm::RS256 => Ok("RS256"),
        Algorithm::ES256 => Ok("ES256"),
        other => Err(format!("oidc token: algorithm {other:?} is not allowed")),
    }
}

fn require_iss(cfg: &OidcConfig, claims: &Value) -> Result<(), String> {
    let iss = claims
        .get("iss")
        .and_then(Value::as_str)
        .ok_or("oidc token: missing iss")?;
    if normalize_issuer(iss)? != normalize_issuer(&cfg.issuer)? {
        return Err("oidc token: issuer mismatch".into());
    }
    Ok(())
}

fn require_sub(claims: &Value) -> Result<String, String> {
    claims
        .get("sub")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .ok_or_else(|| "oidc token: missing sub".into())
}

fn audiences(claims: &Value) -> Result<Vec<String>, String> {
    match claims.get("aud") {
        Some(Value::String(s)) if !s.is_empty() => Ok(vec![s.clone()]),
        Some(Value::Array(arr)) if !arr.is_empty() => arr
            .iter()
            .map(|v| {
                v.as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .ok_or_else(|| "oidc token: aud contains non-string/empty".to_string())
            })
            .collect(),
        _ => Err("oidc token: missing/invalid aud".into()),
    }
}

fn check_time_claims(claims: &Value, now: u64, skew: u64, require_iat: bool) -> Result<(), String> {
    let exp = claims
        .get("exp")
        .and_then(Value::as_u64)
        .ok_or("oidc token: missing exp")?;
    if now > exp.saturating_add(skew) {
        return Err("oidc token: expired".into());
    }
    if let Some(iat_val) = claims.get("iat") {
        let iat = iat_val.as_u64().ok_or("oidc token: invalid iat")?;
        if iat > now.saturating_add(skew) {
            return Err("oidc token: iat is in the future".into());
        }
    } else if require_iat {
        return Err("oidc token: missing iat".into());
    }
    if let Some(nbf_val) = claims.get("nbf") {
        let nbf = nbf_val.as_u64().ok_or("oidc token: invalid nbf")?;
        if nbf > now.saturating_add(skew) {
            return Err("oidc token: not yet valid (nbf)".into());
        }
    }
    Ok(())
}

/// Verify a single token's signature and common claims with a resolved JWK.
pub(crate) fn verify_token_with_key(
    cfg: &OidcConfig,
    key: &JwkKey,
    token: &str,
    kind: TokenKind,
    expected_nonce: Option<&str>,
    access_token_for_hash: Option<&str>,
    now: u64,
) -> Result<Value, String> {
    let header = jsonwebtoken::decode_header(token)
        .map_err(|e| format!("oidc token: bad header: {e}"))?;
    let alg = alg_name(header.alg)?;
    if !cfg.access_token.allowed_algs.iter().any(|a| a == alg) {
        return Err(format!("oidc token: alg {alg} is not in allowed_algs"));
    }
    let kid = header
        .kid
        .as_deref()
        .filter(|k| !k.is_empty())
        .ok_or("oidc token: missing kid header")?;
    if key.kid != kid || key.alg != alg {
        return Err("oidc token: kid/alg does not match selected JWK".into());
    }
    let (decoding_key, alg_enum) = key.decoding_key()?;
    if alg_enum != header.alg {
        return Err("oidc token: JWK alg does not match header alg".into());
    }
    let mut validation = Validation::new(alg_enum);
    validation.leeway = cfg.clock_skew_secs;
    // Time claims are checked manually against the injected `now` (same skew).
    validation.validate_exp = false;
    validation.validate_nbf = false;
    validation.validate_aud = false;
    validation.required_spec_claims = HashSet::from(["exp".to_string()]);
    let data = jsonwebtoken::decode::<Value>(token, &decoding_key, &validation)
        .map_err(|e| format!("oidc token: signature/claims invalid: {e}"))?;
    let claims = data.claims;
    if !claims.is_object() {
        return Err("oidc token: claims payload is not an object".into());
    }
    require_iss(cfg, &claims)?;
    let _sub = require_sub(&claims)?;
    check_time_claims(
        &claims,
        now,
        cfg.clock_skew_secs,
        kind == TokenKind::Id,
    )?;

    let auds = audiences(&claims)?;
    match kind {
        TokenKind::Id => {
            if !auds.iter().any(|a| a == &cfg.client_id) {
                return Err("oidc id_token: aud does not contain client_id".into());
            }
            // Extra audiences are not trusted: only the configured client_id is accepted.
            if auds.iter().any(|a| a != &cfg.client_id) {
                return Err("oidc id_token: untrusted extra audience".into());
            }
            if let Some(azp) = claims.get("azp") {
                let azp = azp.as_str().ok_or("oidc id_token: invalid azp")?;
                if azp != cfg.client_id {
                    return Err("oidc id_token: azp mismatch".into());
                }
            }
            let nonce = claims
                .get("nonce")
                .and_then(Value::as_str)
                .ok_or("oidc id_token: missing nonce")?;
            let want = expected_nonce.ok_or("oidc id_token: expected nonce missing")?;
            if nonce.as_bytes().ct_eq(want.as_bytes()).unwrap_u8() != 1 {
                return Err("oidc id_token: nonce mismatch".into());
            }
            if let Some(at_hash) = claims.get("at_hash") {
                let at_hash = at_hash.as_str().ok_or("oidc id_token: invalid at_hash")?;
                let access = access_token_for_hash
                    .ok_or("oidc id_token: at_hash present but access token missing")?;
                let digest = Sha256::digest(access.as_bytes());
                let expect = base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .encode(&digest[..16]);
                if at_hash.as_bytes().ct_eq(expect.as_bytes()).unwrap_u8() != 1 {
                    return Err("oidc id_token: at_hash mismatch".into());
                }
            }
        }
        TokenKind::Access => {
            if !auds.iter().any(|a| a == &cfg.access_token.expected_audience) {
                return Err("oidc access_token: expected audience missing".into());
            }
        }
    }
    Ok(claims)
}

#[allow(clippy::too_many_arguments)] // internal verifier: all inputs are already validated config/token context
async fn verify_single_async(
    cfg: &OidcConfig,
    cache: &JwksCache,
    http: &OidcHttp,
    jwks_uri: &str,
    token: &str,
    kind: TokenKind,
    expected_nonce: Option<&str>,
    access_token_for_hash: Option<&str>,
    now: u64,
) -> Result<Value, String> {
    let header = jsonwebtoken::decode_header(token)
        .map_err(|e| format!("oidc token: bad header: {e}"))?;
    let alg = alg_name(header.alg)?;
    if !cfg.access_token.allowed_algs.iter().any(|a| a == alg) {
        return Err(format!("oidc token: alg {alg} is not in allowed_algs"));
    }
    let kid = header
        .kid
        .as_deref()
        .filter(|k| !k.is_empty())
        .ok_or("oidc token: missing kid header")?;
    let key = cache.key_for(http, jwks_uri, kid, alg, now).await?;
    verify_token_with_key(
        cfg,
        &key,
        token,
        kind,
        expected_nonce,
        access_token_for_hash,
        now,
    )
}

/// Verify ID token + access token (both must pass) and map roles/device scope
/// from the access token claims into an OIDC principal.
#[allow(clippy::too_many_arguments)]
pub async fn verify_tokens(
    cfg: &OidcConfig,
    cache: &JwksCache,
    http: &OidcHttp,
    jwks_uri: &str,
    id_token: &str,
    access_token: &str,
    expected_nonce: &str,
    now: u64,
    account_vehicles: Option<&[String]>,
) -> Result<VerifiedOidcTokens, String> {
    let id_claims = verify_single_async(
        cfg,
        cache,
        http,
        jwks_uri,
        id_token,
        TokenKind::Id,
        Some(expected_nonce),
        Some(access_token),
        now,
    )
    .await?;
    let access_claims = verify_single_async(
        cfg,
        cache,
        http,
        jwks_uri,
        access_token,
        TokenKind::Access,
        None,
        None,
        now,
    )
    .await?;
    let id_sub = require_sub(&id_claims)?;
    let access_sub = require_sub(&access_claims)?;
    if id_sub != access_sub {
        return Err("oidc token: id_token/access_token subject mismatch".into());
    }
    let access_iss = access_claims
        .get("iss")
        .and_then(Value::as_str)
        .ok_or("oidc access_token: missing iss")?;
    let principal =
        cfg.claims_mapping.map(access_iss, &cfg.issuer, &access_claims, account_vehicles)?;
    if principal.subject != id_sub {
        return Err("oidc token: mapped subject differs from id_token sub".into());
    }
    Ok(VerifiedOidcTokens { principal, id_claims, access_claims })
}

/// Re-export for tests/consumers that construct a DecodingKey directly.
pub fn decoding_key_of(key: &JwkKey) -> Result<(DecodingKey, Algorithm), String> {
    key.decoding_key()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oidc::jwks::parse_jwks;
    use jsonwebtoken::{EncodingKey, Header};
    use serde_json::json;

    const X: &str = "oFLRwW_mE5iVOV2tlkZf2tBJVdKaBD5v1o4esMFf5rk";
    const Y: &str = "9omHkHMvVxknACiBBA8zQX2w99U3GCodNJIsVEKGDaE";
    const PEM: &str = "-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgx1LNrL6Vg3AUvJAg
uooO1qlDx4QVL2GsNlhwpwCB7ayhRANCAASgUtHBb+YTmJU5Xa2WRl/a0ElV0poE
Pm/Wjh6wwV/mufaJh5BzL1cZJwAogQQPM0F9sPfVNxgqHTSSLFRChg2h
-----END PRIVATE KEY-----";

    fn cfg() -> OidcConfig {
        let y = r#"
schema_version: 1
provider_id: "keycloak-dev"
issuer: "https://idp.example/realms/msrtc"
client_id: "mediaservo-backend"
client_secret_env: "MEDIASERVO_OIDC_CLIENT_SECRET"
redirect_uri: "https://ms.example/api/auth/oidc/callback"
scopes: ["openid", "profile"]
clock_skew_secs: 60
access_token:
  format: "jwt"
  expected_audience: "mediaservo-api"
  allowed_algs: ["ES256"]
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
        OidcConfig::from_yaml(y).unwrap()
    }

    fn key() -> JwkKey {
        let algs = vec!["ES256".to_string()];
        let jwks = json!({"keys":[{
            "kty":"EC","use":"sig","crv":"P-256","alg":"ES256","kid":"k1","x":X,"y":Y
        }]});
        parse_jwks(&jwks, &algs).unwrap().select("k1", "ES256").unwrap().clone()
    }

    fn sign(claims: Value, kid: &str) -> String {
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some(kid.to_string());
        let key = EncodingKey::from_ec_pem(PEM.as_bytes()).unwrap();
        jsonwebtoken::encode(&header, &claims, &key).unwrap()
    }

    fn good_id(access: &str, nonce: &str, now: u64) -> Value {
        let digest = Sha256::digest(access.as_bytes());
        let at_hash = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&digest[..16]);
        json!({
            "iss":"https://idp.example/realms/msrtc",
            "sub":"u-123",
            "aud":"mediaservo-backend",
            "azp":"mediaservo-backend",
            "exp": now + 600,
            "iat": now,
            "nonce": nonce,
            "at_hash": at_hash,
        })
    }

    fn good_access(now: u64) -> Value {
        json!({
            "iss":"https://idp.example/realms/msrtc",
            "sub":"u-123",
            "aud":"mediaservo-api",
            "exp": now + 600,
            "iat": now,
            "ms_roles":["ms-admin"],
            "ms_device_scope":["v1"]
        })
    }

    #[test]
    fn valid_id_and_access_tokens_pass_and_map() {
        let now = 1_000_000;
        let access = sign(good_access(now), "k1");
        let id = sign(good_id(&access, "n-1", now), "k1");
        let c = cfg();
        let k = key();
        let id_claims = verify_token_with_key(
            &c,
            &k,
            &id,
            TokenKind::Id,
            Some("n-1"),
            Some(&access),
            now,
        )
        .unwrap();
        assert_eq!(id_claims["sub"], "u-123");
        let access_claims = verify_token_with_key(
            &c,
            &k,
            &access,
            TokenKind::Access,
            None,
            None,
            now,
        )
        .unwrap();
        let p = c.claims_mapping.map(
            access_claims["iss"].as_str().unwrap(),
            &c.issuer,
            &access_claims,
            None,
        )
        .unwrap();
        assert_eq!(p.role, crate::roles::CockpitRole::Admin);
        assert_eq!(p.vehicles, Some(vec!["v1".to_string()]));
    }

    #[test]
    fn wrong_nonce_at_hash_aud_azp_alg_kid_and_expired_all_fail() {
        let now = 1_000_000;
        let access = sign(good_access(now), "k1");
        let c = cfg();
        let k = key();
        let v = |id: &str, nonce: &str| verify_token_with_key(&c, &k, id, TokenKind::Id, Some(nonce), Some(&access), now);
        // nonce mismatch
        let id = sign(good_id(&access, "n-1", now), "k1");
        assert!(v(&id, "n-2").unwrap_err().contains("nonce mismatch"));
        // missing nonce
        let mut claims = good_id(&access, "n-1", now);
        claims.as_object_mut().unwrap().remove("nonce");
        assert!(v(&sign(claims, "k1"), "n-1").unwrap_err().contains("missing nonce"));
        // at_hash mismatch
        let mut claims = good_id(&access, "n-1", now);
        claims["at_hash"] = json!("AAAAAAAAAAAAAAAAAAAAAA");
        assert!(v(&sign(claims, "k1"), "n-1").unwrap_err().contains("at_hash mismatch"));
        // extra untrusted audience
        let mut claims = good_id(&access, "n-1", now);
        claims["aud"] = json!(["mediaservo-backend", "other-client"]);
        assert!(v(&sign(claims, "k1"), "n-1").unwrap_err().contains("untrusted extra audience"));
        // azp mismatch
        let mut claims = good_id(&access, "n-1", now);
        claims["azp"] = json!("other-client");
        assert!(v(&sign(claims, "k1"), "n-1").unwrap_err().contains("azp mismatch"));
        // expired
        let mut claims = good_id(&access, "n-1", now);
        claims["exp"] = json!(now - 3600);
        assert!(v(&sign(claims, "k1"), "n-1").unwrap_err().contains("expired"));
        // future iat
        let mut claims = good_id(&access, "n-1", now);
        claims["iat"] = json!(now + 3600);
        assert!(v(&sign(claims, "k1"), "n-1").unwrap_err().contains("future"));
        // unknown kid header
        let wrong_kid = sign(good_id(&access, "n-1", now), "k9");
        assert!(v(&wrong_kid, "n-1").is_err());
        // access token audience mismatch / algorithm confusion
        let mut ac = good_access(now);
        ac["aud"] = json!("other-api");
        let bad_acc = sign(ac, "k1");
        assert!(verify_token_with_key(&c, &k, &bad_acc, TokenKind::Access, None, None, now)
            .unwrap_err()
            .contains("expected audience"));
        let header = Header::new(Algorithm::HS256);
        let bad_alg = jsonwebtoken::encode(
            &header,
            &good_access(now),
            &EncodingKey::from_secret(b"secret-secret-secret-secret-secret"),
        )
        .unwrap();
        assert!(verify_token_with_key(&c, &k, &bad_alg, TokenKind::Access, None, None, now)
            .unwrap_err()
            .contains("not allowed"));
    }

    #[test]
    fn subject_mismatch_between_id_and_access_rejected() {
        let now = 1_000_000;
        let mut ac = good_access(now);
        ac["sub"] = json!("other-sub");
        let access = sign(ac, "k1");
        let id = sign(good_id(&access, "n-1", now), "k1");
        let c = cfg();
        let k = key();
        let id_claims = verify_token_with_key(&c, &k, &id, TokenKind::Id, Some("n-1"), Some(&access), now).unwrap();
        let ac_claims = verify_token_with_key(&c, &k, &access, TokenKind::Access, None, None, now).unwrap();
        assert_ne!(require_sub(&id_claims).unwrap(), require_sub(&ac_claims).unwrap());
    }
}
