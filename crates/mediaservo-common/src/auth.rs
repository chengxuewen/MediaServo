//! JWT HS256 authentication claims and helpers.
//!
//! Legacy PSK authentication was retired in 0.2.0 (M3); signaling
//! authentication is device identity (Ed25519 v2) or account JWT.

use crate::error::CoreError;
use serde::{Deserialize, Serialize};

// ── JWT Authentication ──────────────────────────────────────────────────────

/// JWT claims for signaling authentication.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JwtClaims {
    /// Subject (peer identifier).
    pub sub: String,
    /// Issued at (Unix timestamp in seconds).
    pub iat: usize,
    /// Expiration time (Unix timestamp in seconds).
    pub exp: usize,

    /// Role of the subject (e.g., "admin", "user").
    #[serde(default)]
    pub role: Option<String>,

    /// G3 vehicle x cockpit authorization allowlist: vehicle device_id list this account may access (viewer/operator only;
    /// admin/dispatcher ignore it = any vehicle). additive - old tokens default to empty.
    #[serde(default)]
    pub vehicles: Option<Vec<String>>,

    /// Hardening fields (M1): token type (`sess` | `sdk` | `admin_once`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typ: Option<String>,
    /// Issuer constant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iss: Option<String>,
    /// Audience constant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aud: Option<String>,
    /// Unique token id (session/revocation key).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jti: Option<String>,
    /// Auth version of the account/key at issuance (live revocation check).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_version: Option<u64>,
}

/// JWT authenticator using HS256.
#[derive(Clone)]
pub struct JwtAuth {
    secret: String,
}

impl JwtAuth {
    /// Create from a secret string (at least 256-bit entropy recommended).
    pub fn new(secret: impl Into<String>) -> Self {
        Self { secret: secret.into() }
    }

    /// Create a signed JWT token for the given subject.
    pub fn sign(&self, sub: &str, ttl_secs: u64) -> Result<String, CoreError> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| CoreError::Unknown(format!("clock error: {e}")))?
            .as_secs() as usize;
        let claims = JwtClaims {
            sub: sub.to_string(),
            role: None,
            vehicles: None,
            iat: now,
            exp: now + ttl_secs as usize,
            ..Default::default()
        };
        let token = jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret(self.secret.as_bytes()),
        )
        .map_err(|e| CoreError::Unknown(format!("JWT sign error: {e}")))?;
        Ok(token)
    }

    /// Verify a JWT token and return the validated claims.
    pub fn verify(&self, token: &str) -> Result<JwtClaims, CoreError> {
        let token_data = jsonwebtoken::decode::<JwtClaims>(
            token,
            &jsonwebtoken::DecodingKey::from_secret(self.secret.as_bytes()),
            &jsonwebtoken::Validation::default(),
        )
        .map_err(|e| CoreError::Unknown(format!("JWT verify error: {e}")))?;
        Ok(token_data.claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── JWT tests ────────────────────────────────────────────────────────

    #[test]
    fn jwt_sign_and_verify() {
        let auth = JwtAuth::new("my-jwt-secret-256-bit-minimum-key");
        let token = auth.sign("peer-42", 3600).unwrap();
        let claims = auth.verify(&token).unwrap();
        assert_eq!(claims.sub, "peer-42");
        assert!(claims.exp > claims.iat);
    }

    #[test]
    fn jwt_verify_wrong_secret() {
        let auth1 = JwtAuth::new("secret-one");
        let auth2 = JwtAuth::new("secret-two");
        let token = auth1.sign("peer-1", 3600).unwrap();
        let result = auth2.verify(&token);
        assert!(result.is_err(), "verification with wrong secret should fail");
    }

    #[test]
    fn jwt_verify_expired() {
        let auth = JwtAuth::new("secret");
        // ponytail: use direct claims construction for deterministic expiry test
        let now =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
                as usize;
        let claims = JwtClaims {
            sub: "peer-1".into(),
            iat: now - 7200,
            exp: now - 3600, // expired 1 hour ago
            role: None,
            vehicles: None,
            ..Default::default()
        };
        let token = jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret(auth.secret.as_bytes()),
        )
        .unwrap();
        let result = auth.verify(&token);
        assert!(result.is_err(), "expired token should fail verification");
    }

    #[test]
    fn jwt_verify_tampered() {
        let auth = JwtAuth::new("secret");
        let mut token = auth.sign("peer-1", 3600).unwrap();
        // Tamper with the payload by appending garbage
        token.push('x');
        let result = auth.verify(&token);
        assert!(result.is_err(), "tampered token should fail verification");
    }

    #[test]
    fn jwt_claims_vehicles_roundtrip() {
        // G3: account token carries the vehicle allowlist (serde additive, defaults to None)
        let auth = JwtAuth::new("my-jwt-secret-256-bit-minimum-key");
        let now =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
                as usize;
        let claims = JwtClaims {
            sub: "carol".into(),
            iat: now,
            exp: now + 3600,
            role: Some("operator".into()),
            vehicles: Some(vec!["ms-car1".into()]),
            ..Default::default()
        };
        let token = jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret(auth.secret.as_bytes()),
        )
        .unwrap();
        let parsed = auth.verify(&token).unwrap();
        assert_eq!(parsed.role.as_deref(), Some("operator"));
        assert_eq!(parsed.vehicles.as_deref(), Some(&["ms-car1".to_string()][..]));
        // Old token (no vehicles field) defaults to None
        let legacy = JwtClaims {
            sub: "old".into(),
            iat: now,
            exp: now + 3600,
            role: Some("admin".into()),
            vehicles: None,
            ..Default::default()
        };
        let json = serde_json::to_string(&legacy).unwrap();
        let parsed_legacy: JwtClaims = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed_legacy.vehicles, None);
    }
}
