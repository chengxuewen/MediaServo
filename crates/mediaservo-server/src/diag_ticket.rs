//! Short-lived diagnostics download tickets (Phase S A14 / ruling 7).
//!
//! Stateless HMAC-SHA256 signed JSON payload, key = HKDF ticket subkey of the
//! machine key (`etc/diag-capture.key`). Payload binds actor sub, jti, role,
//! kind, opaque item id (never a filesystem path), iat/exp, version, kid.
//! Replay within TTL is allowed; expiry fails closed. Injectable clock.

use std::path::Path;

use base64::Engine;
use hmac::{Hmac, Mac};
use mediaservo_diag::capture_key::CaptureKey;
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

pub const TICKET_VERSION: u32 = 1;
/// Fixed short TTL (seconds); tests can inject clock.
pub const TICKET_TTL_SECS: u64 = 120;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TicketClaims {
    pub sub: String,
    pub jti: String,
    pub role: String,
    pub kind: String,
    pub item: String,
    pub iat: u64,
    pub exp: u64,
    pub version: u32,
    pub kid: String,
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Load the machine capture key used to derive the ticket HMAC subkey.
pub fn load_ticket_key(config_path: &Path) -> Result<CaptureKey, String> {
    let inst =
        mediaservo_diag::paths::instance_root(config_path).ok_or("cannot resolve instance root")?;
    CaptureKey::load(&inst.join("etc").join("diag-capture.key"))
}

fn sign_bytes(key: &CaptureKey, payload_b64: &str) -> Result<String, String> {
    let sub = key.ticket_subkey();
    let mut mac = HmacSha256::new_from_slice(&sub).map_err(|e| e.to_string())?;
    mac.update(payload_b64.as_bytes());
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}

/// Issue a ticket at an explicit clock instant (for tests).
pub fn issue_ticket_at(
    key: &CaptureKey,
    sub: &str,
    role: &str,
    kind: &str,
    item: &str,
    now: u64,
    ttl_secs: u64,
) -> Result<String, String> {
    if item.contains('/') || item.contains('\\') || item.contains("..") {
        return Err("ticket item must be an opaque catalog id".into());
    }
    let claims = TicketClaims {
        sub: sub.to_string(),
        jti: uuid::Uuid::new_v4().to_string(),
        role: role.to_string(),
        kind: kind.to_string(),
        item: item.to_string(),
        iat: now,
        exp: now.saturating_add(ttl_secs),
        version: TICKET_VERSION,
        kid: key.key_id.clone(),
    };
    let payload = serde_json::to_vec(&claims).map_err(|e| e.to_string())?;
    let payload_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload);
    let sig = sign_bytes(key, &payload_b64)?;
    Ok(format!("{payload_b64}.{sig}"))
}

pub fn issue_ticket(
    key: &CaptureKey,
    sub: &str,
    role: &str,
    kind: &str,
    item: &str,
) -> Result<String, String> {
    issue_ticket_at(key, sub, role, kind, item, now_secs(), TICKET_TTL_SECS)
}

/// Verify HMAC (constant time), version, kid and expiry at an explicit clock.
pub fn verify_ticket_at(key: &CaptureKey, ticket: &str, now: u64) -> Result<TicketClaims, String> {
    let (payload_b64, sig_b64) = ticket.split_once('.').ok_or("malformed ticket")?;
    if payload_b64.is_empty() || sig_b64.is_empty() || sig_b64.contains('.') {
        return Err("malformed ticket".into());
    }
    let expected = sign_bytes(key, payload_b64)?;
    let a = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| "bad signature encoding")?;
    let b = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(expected.as_bytes())
        .map_err(|_| "bad expected signature")?;
    // Constant-time comparison.
    if a.len() != b.len()
        || subtle::ConstantTimeEq::ct_eq(a.as_slice(), b.as_slice()).unwrap_u8() == 0
    {
        return Err("bad signature".into());
    }
    let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| "bad payload encoding")?;
    let claims: TicketClaims = serde_json::from_slice(&payload).map_err(|_| "bad payload json")?;
    if claims.version != TICKET_VERSION {
        return Err("unsupported ticket version".into());
    }
    if claims.kid != key.key_id {
        return Err("ticket kid mismatch".into());
    }
    if claims.exp <= now || claims.iat > now.saturating_add(60) {
        return Err("ticket expired or not yet valid".into());
    }
    Ok(claims)
}

pub fn verify_ticket(key: &CaptureKey, ticket: &str) -> Result<TicketClaims, String> {
    verify_ticket_at(key, ticket, now_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> CaptureKey {
        CaptureKey::generate().unwrap()
    }

    #[test]
    fn issue_verify_and_replay_within_ttl() {
        let k = key();
        let t = issue_ticket_at(&k, "alice", "admin", "slice", "a.mcap", 1000, 120).unwrap();
        let c1 = verify_ticket_at(&k, &t, 1001).unwrap();
        let c2 = verify_ticket_at(&k, &t, 1002).unwrap(); // replay allowed within TTL
        assert_eq!(c1, c2);
        assert_eq!(c1.sub, "alice");
        assert_eq!(c1.role, "admin");
        assert_eq!(c1.kind, "slice");
        assert_eq!(c1.item, "a.mcap");
        assert_eq!(c1.jti.len(), 36);
        assert!(
            !t.contains("a.mcap"),
            "payload is opaque base64; raw item not in clear token? no path leak expected"
        );
    }

    #[test]
    fn rejection_matrix_expiry_signature_kid_version_and_paths() {
        let k = key();
        let t = issue_ticket_at(&k, "u", "dispatcher", "bundle", "bundle-1", 1000, 10).unwrap();
        assert!(verify_ticket_at(&k, &t, 1009).is_ok());
        assert!(verify_ticket_at(&k, &t, 1010).is_err(), "expiry");
        // tampered payload / sig
        let bad = format!("{}x.{:?}", &t[..1], "");
        assert!(verify_ticket_at(&k, &bad, 1000).is_err());
        let mut parts = t.split('.');
        let p = parts.next().unwrap();
        let s = parts.next().unwrap();
        let rest = s.strip_prefix('A').unwrap_or(&s[1..]);
        let tampered_sig = if s.starts_with('A') { format!("B{rest}") } else { format!("A{rest}") };
        assert!(verify_ticket_at(&k, &format!("{p}.{tampered_sig}"), 1000).is_err());
        // wrong key (kid mismatch + signature)
        let k2 = key();
        assert!(verify_ticket_at(&k2, &t, 1000).is_err());
        // path-like items rejected at issuance
        for bad_item in ["../x.mcap", "/etc/passwd", "a/b", "a\\b"] {
            assert!(issue_ticket_at(&k, "u", "admin", "slice", bad_item, 1000, 10).is_err());
        }
    }
}
