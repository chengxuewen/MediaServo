//! mcap Metadata / Attachment snapshot helpers (O47 step ①).
//!
//! Every slice carries the startup/change context in mcap Metadata:
//! `io_semantics` (V5), host-diag version, a topology summary and a
//! redacted `host.yaml` snapshot (attachment). Credentials never land raw
//! in mcap (A3 / ruling 44=A): known secret keys are replaced with a
//! derived SHA-256 fingerprint (first 8 bytes, hex).

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

pub const HOST_METADATA_NAME: &str = "diag.host";
pub const CONFIG_ATTACHMENT_NAME: &str = "host.yaml.snapshot";
pub const CONFIG_ATTACHMENT_MEDIA_TYPE: &str = "application/yaml";

/// V5 io_semantics enum: Linux `/proc/<pid>/io` read_bytes/write_bytes are
/// storage-layer (excludes page cache); Windows reports all I/O; other
/// compile-only platforms report `unsupported`.
pub fn io_semantics() -> &'static str {
    if cfg!(target_os = "linux") {
        "block_layer_excl_page_cache"
    } else if cfg!(target_os = "windows") {
        "all_io"
    } else {
        "unsupported"
    }
}

/// A3 derived credential identifier: SHA-256 first 8 bytes, lowercase hex.
pub fn derived_fingerprint(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

const SENSITIVE_KEYS: &[&str] = &[
    "psk",
    "password",
    "passwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "authorization",
    "private_key",
    "hmac_key",
];

fn is_sensitive(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    SENSITIVE_KEYS.contains(&k.as_str())
}

fn redact_value(v: &mut serde_yaml::Value) {
    match v {
        serde_yaml::Value::Mapping(map) => {
            for (key, val) in map.iter_mut() {
                let key_text = key.as_str().unwrap_or("").to_string();
                if is_sensitive(&key_text) {
                    let raw = match &*val {
                        serde_yaml::Value::String(s) => s.clone(),
                        other => serde_yaml::to_string(other).unwrap_or_default(),
                    };
                    *val = serde_yaml::Value::String(format!(
                        "redacted:sha256:{}",
                        derived_fingerprint(raw.trim())
                    ));
                } else {
                    redact_value(val);
                }
            }
        }
        serde_yaml::Value::Sequence(seq) => {
            for item in seq {
                redact_value(item);
            }
        }
        _ => {}
    }
}

/// Redacted `host.yaml` snapshot: every sensitive key's value is replaced by
/// `redacted:sha256:<fingerprint>`; all other config/topology fields stay
/// verbatim (we record as much as possible, credentials are the only
/// exception). Returns Err when the YAML cannot be parsed.
pub fn redact_yaml_secrets(raw: &str) -> Result<String, String> {
    let mut doc: serde_yaml::Value = serde_yaml::from_str(raw).map_err(|e| e.to_string())?;
    redact_value(&mut doc);
    serde_yaml::to_string(&doc).map_err(|e| e.to_string())
}

/// Build the host metadata map written into every slice:
/// `io_semantics`, `version`, `topology` (source/stream ids), optional
/// `runtime` config snapshot and `config_sha256` (of the redacted snapshot).
pub fn host_metadata(
    version: &str,
    config_raw: &str,
    runtime: Option<&crate::config::DiagRuntimeConfig>,
) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert("io_semantics".to_string(), io_semantics().to_string());
    map.insert("version".to_string(), version.to_string());

    let topology = match serde_yaml::from_str::<serde_yaml::Value>(config_raw) {
        Ok(doc) => {
            let sources: Vec<String> = doc
                .get("sources")
                .and_then(|v| v.as_sequence())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.get("id").and_then(|v| v.as_str()).map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let streams: Vec<serde_json::Value> = doc
                .get("streams")
                .and_then(|v| v.as_sequence())
                .map(|arr| {
                    arr.iter()
                        .map(|s| {
                            serde_json::json!({
                                "id": s.get("id").and_then(|v| v.as_str()),
                                "source": s.get("source").and_then(|v| v.as_str()),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            serde_json::json!({"sources": sources, "streams": streams}).to_string()
        }
        Err(_) => "unavailable".to_string(),
    };
    map.insert("topology".to_string(), topology);

    if let Some(rt) = runtime
        && let Ok(json) = serde_json::to_string(rt)
    {
        map.insert("runtime".to_string(), json);
    }
    if let Ok(snapshot) = redact_yaml_secrets(config_raw) {
        let hash = Sha256::digest(snapshot.as_bytes());
        map.insert("config_sha256".to_string(), hash.iter().map(|b| format!("{b:02x}")).collect());
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_semantics_is_one_of_the_documented_values() {
        let v = io_semantics();
        assert!(
            ["block_layer_excl_page_cache", "all_io", "unsupported"].contains(&v),
            "unexpected io_semantics {v}"
        );
        #[cfg(target_os = "linux")]
        assert_eq!(v, "block_layer_excl_page_cache");
    }

    #[test]
    fn derived_fingerprint_is_16_hex_and_stable() {
        let a = derived_fingerprint("prod-psk");
        assert_eq!(a.len(), 16);
        assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(a, derived_fingerprint("prod-psk"));
        assert_ne!(a, derived_fingerprint("other"));
    }

    #[test]
    fn yaml_snapshot_redacts_secrets_but_keeps_the_rest() {
        let raw = "signaling:\n  psk: \"prod-psk\"\n  server_url: \"ws://x/ws\"\nsources:\n  - id: cam0\n    mode: generator\n";
        let snap = redact_yaml_secrets(raw).unwrap();
        assert!(!snap.contains("prod-psk"), "raw psk leaked into snapshot: {snap}");
        assert!(snap.contains("redacted:sha256:"));
        assert!(snap.contains("ws://x/ws"));
        assert!(snap.contains("cam0"));
        assert!(snap.contains("generator"));
    }

    #[test]
    fn host_metadata_records_topology_and_runtime() {
        let rt = crate::config::DiagRuntimeConfig::default();
        let raw = "sources:\n  - id: cam0\nstreams:\n  - id: s0\n    source: cam0\nsignaling:\n  psk: secret\n";
        let map = host_metadata("0.1.6", raw, Some(&rt));
        assert_eq!(map.get("io_semantics").map(String::as_str), Some(io_semantics()));
        assert_eq!(map.get("version").map(String::as_str), Some("0.1.6"));
        assert!(map.get("topology").unwrap().contains("cam0"));
        assert!(map.get("topology").unwrap().contains("s0"));
        assert!(map.get("runtime").unwrap().contains("\"log_level\":\"info\""));
        assert!(map.contains_key("config_sha256"));
    }
}
