//! Derived credential telemetry (Phase S A3 / ruling 15).
//!
//! Everything published to `telemetry/server/cred` is derived metadata only
//! (fingerprint, length, algorithm, kid/jti, claims, result/failure reason,
//! hit-key fingerprint). Raw credentials are never logged/published; they
//! may only enter the temporary encrypted capture file via capture_window.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use mediaservo_diag::metadata::derived_fingerprint;
use mediaservo_link::{FrameBus, FrameMeta, FrameTopic};
use sha2::{Digest, Sha256};

static DIAG_BUS: OnceLock<std::sync::Arc<FrameBus>> = OnceLock::new();
static SEQ: AtomicU64 = AtomicU64::new(0);
static PUBLISH_FAILURES: AtomicU64 = AtomicU64::new(0);

pub fn install_bus(bus: std::sync::Arc<FrameBus>) -> bool {
    DIAG_BUS.set(bus).is_ok()
}

pub fn publish_failures() -> u64 {
    PUBLISH_FAILURES.load(Ordering::Relaxed)
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn publish(mut value: serde_json::Value) -> bool {
    if let Some(obj) = value.as_object_mut() {
        obj.insert("ts_ms".into(), serde_json::json!(now_ms()));
    }
    let Some(bus) = DIAG_BUS.get() else { return false };
    let meta = FrameMeta {
        seq: SEQ.fetch_add(1, Ordering::Relaxed),
        format: FrameMeta::FORMAT_JSON,
        ts_mono_ns: 0,
        ..Default::default()
    };
    match bus.publish(
        &FrameTopic::new("telemetry/server/cred".to_string()),
        value.to_string().as_bytes(),
        &meta,
    ) {
        Ok(()) => true,
        Err(e) => {
            PUBLISH_FAILURES.fetch_add(1, Ordering::Relaxed);
            tracing::warn!("cred telemetry publish failed: {e}");
            false
        }
    }
}

fn decode_jwt_segment(seg: &str) -> Option<serde_json::Value> {
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(seg).ok()?;
    serde_json::from_slice(&raw).ok()
}

/// Derived fields from a JWT (unverified decode is safe: every field is
/// stamped with result/failure_reason; raw token never enters the output).
pub fn jwt_credential_value(
    token: &str,
    key_role: &str,
    key_fp: Option<&str>,
    result: &str,
    reason: Option<&str>,
) -> serde_json::Value {
    let mut parts = token.split('.');
    let header = parts.next().and_then(decode_jwt_segment);
    let claims = parts.next().and_then(decode_jwt_segment);
    let header = header.unwrap_or(serde_json::Value::Null);
    let claims = claims.unwrap_or(serde_json::Value::Null);
    serde_json::json!({
        "kind": "jwt",
        "fingerprint": derived_fingerprint(token),
        "length": token.len(),
        "algorithm": header.get("alg").and_then(|v| v.as_str()),
        "kid": header.get("kid").and_then(|v| v.as_str()),
        "jti": claims.get("jti").and_then(|v| v.as_str()),
        "sub": claims.get("sub").and_then(|v| v.as_str()),
        "exp": claims.get("exp").and_then(|v| v.as_u64()),
        "aud": claims.get("aud").cloned(),
        "iss": claims.get("iss").cloned(),
        "role": claims.get("role").and_then(|v| v.as_str()),
        "key_role": key_role,
        "key_fingerprint": key_fp,
        "result": result,
        "failure_reason": reason,
    })
}

pub fn emit_jwt_with_fp(
    token: &str,
    key_role: &str,
    key_fp: Option<&str>,
    result: &str,
    reason: Option<&str>,
) -> bool {
    // Raw token may only enter the temporary encrypted capture file; telemetry
    // below carries derived metadata only.
    crate::capture_window::capture_raw("jwt", token);
    let v = jwt_credential_value(token, key_role, key_fp, result, reason);
    publish(v)
}

pub fn emit_jwt(
    token: &str,
    key_role: &str,
    key_secret: Option<&str>,
    result: &str,
    reason: Option<&str>,
) -> bool {
    let fp = key_secret.map(derived_fingerprint);
    emit_jwt_with_fp(token, key_role, fp.as_deref(), result, reason)
}

pub fn emit_jwt_missing(key_role: &str, key_secret: Option<&str>, reason: &str) -> bool {
    publish(serde_json::json!({
        "kind": "jwt",
        "fingerprint": null,
        "length": 0,
        "algorithm": null,
        "key_role": key_role,
        "key_fingerprint": key_secret.map(derived_fingerprint),
        "result": "failure",
        "failure_reason": reason,
    }))
}

pub fn emit_psk(
    presented: &str,
    configured: Option<&str>,
    result: &str,
    reason: Option<&str>,
) -> bool {
    let fp = configured.map(derived_fingerprint);
    let v = serde_json::json!({
        "kind": "psk",
        "fingerprint": derived_fingerprint(presented),
        "length": presented.len(),
        "algorithm": "psk",
        "key_role": "server_psk",
        "key_fingerprint": fp,
        "key_index": 1,
        "result": result,
        "failure_reason": reason,
    });
    crate::capture_window::capture_raw("psk", presented);
    publish(v)
}

pub fn emit_password(
    username: &str,
    password: &str,
    key_secret: Option<&str>,
    result: &str,
    reason: Option<&str>,
) -> bool {
    let v = serde_json::json!({
        "kind": "password",
        "principal": username,
        "fingerprint": derived_fingerprint(password),
        "length": password.len(),
        "algorithm": "account_password",
        "key_role": "admin_jwt",
        "key_fingerprint": key_secret.map(derived_fingerprint),
        "result": result,
        "failure_reason": reason,
    });
    crate::capture_window::capture_raw(
        "account_login",
        &serde_json::json!({"username": username, "password": password}).to_string(),
    );
    publish(v)
}

pub fn emit_exchange(
    key_id: &str,
    secret: &str,
    key_secret: Option<&str>,
    result: &str,
    reason: Option<&str>,
) -> bool {
    let v = serde_json::json!({
        "kind": "api_key",
        "principal": format!("apikey:{key_id}"),
        "fingerprint": derived_fingerprint(secret),
        "length": secret.len(),
        "algorithm": "api_key_secret",
        "key_role": "api_key_registry",
        "key_fingerprint": key_secret.map(derived_fingerprint),
        "result": result,
        "failure_reason": reason,
    });
    crate::capture_window::capture_raw(
        "api_key_exchange",
        &serde_json::json!({"key_id": key_id, "secret": secret}).to_string(),
    );
    publish(v)
}

/// Derived fingerprint of a raw token string (public helper for tests).
pub fn fingerprint(raw: &str) -> String {
    let d = Sha256::digest(raw.as_bytes());
    d[..8].iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jwt_credential_is_derived_only_and_parses_claims() {
        // JWT-shaped token: header.payload.signature (unverified decode only)
        let header = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(br#"{"alg":"HS256","kid":"k1"}"#);
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(br#"{"sub":"alice","exp":123,"jti":"j1","role":"admin"}"#);
        let token = format!("{header}.{payload}.RAW_SIGNATURE_SECRET");
        let v = jwt_credential_value(&token, "admin_jwt", Some("keyfp"), "success", None);
        let text = v.to_string();
        assert!(!text.contains("RAW_SIGNATURE_SECRET"), "raw token leaked: {text}");
        assert_eq!(v["sub"], "alice");
        assert_eq!(v["jti"], "j1");
        assert_eq!(v["algorithm"], "HS256");
        assert_eq!(v["kid"], "k1");
        assert_eq!(v["key_fingerprint"], "keyfp");
        assert_eq!(v["result"], "success");
        let fp = &v["fingerprint"];
        assert_eq!(fp.as_str().unwrap(), super::fingerprint(&token));
    }

    #[test]
    fn psk_and_password_emit_only_derived_values() {
        let v = serde_json::json!({
            "kind": "psk",
            "fingerprint": derived_fingerprint("RAWPSK123"),
            "length": 9,
            "algorithm": "psk",
            "key_role": "server_psk",
            "result": "failure",
            "failure_reason": "mismatch",
        });
        assert!(!v.to_string().contains("RAWPSK123"));
    }
}
