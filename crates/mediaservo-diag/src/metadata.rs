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

const SENSITIVE_KEYWORDS: &[&str] = &[
    "psk", // gate-no-psk-allow: D1.3 redact retired key in legacy configs
    "password",
    "passwd",
    "secret",
    "api_key",
    "apikey",
    "authorization",
    "private_key",
    "hmac_key",
    "jwt",
];

fn is_sensitive(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k == "token"
        || k.ends_with("_token")
        || k.ends_with("_hash")
        || SENSITIVE_KEYWORDS.iter().any(|kw| k.contains(kw))
}

/// Which config projection/redaction profile to use for a bundle snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotProfile {
    Host,
    Server,
}

/// Safe config snapshot for bundles (ruling 4=A): host uses hardened
/// redaction; server uses an explicit whitelist projection — never copies
/// server.yaml/accounts/devices/api_keys and never emits credential values.
pub fn safe_config_snapshot(raw: &str, profile: SnapshotProfile) -> Result<String, String> {
    match profile {
        SnapshotProfile::Host => redact_yaml_secrets(raw),
        SnapshotProfile::Server => server_safe_snapshot(raw),
    }
}

fn server_safe_snapshot(raw: &str) -> Result<String, String> {
    use mediaservo_common::config::ServerConfig;
    let doc: serde_yaml::Value =
        serde_yaml::from_str(raw).map_err(|e| format!("server config: {e}"))?;
    let static_doc = crate::config::strip_diag_runtime(&doc);
    let cfg: ServerConfig = match serde_yaml::from_value(static_doc.clone()) {
        Ok(cfg) => cfg,
        Err(e) => {
            // A malformed optional bridge subtree must not break slice
            // snapshots for a fail-open direct server-diag start; other static
            // errors still fail through the stripped parse with the original error.
            let stripped = crate::config::strip_foxglove_bridge_subtrees(&static_doc);
            serde_yaml::from_value(stripped).map_err(|_| format!("server config: {e}"))?
        }
    };
    let mut map = serde_yaml::Mapping::new();
    let mut put = |k: &str, v: serde_yaml::Value| {
        map.insert(serde_yaml::Value::String(k.to_string()), v);
    };
    put("version", serde_yaml::Value::from(cfg.version));
    let mut listen = serde_yaml::Mapping::new();
    listen.insert(serde_yaml::Value::from("host"), serde_yaml::Value::from(cfg.listen.host));
    listen.insert(serde_yaml::Value::from("port"), serde_yaml::Value::from(cfg.listen.port));
    put("listen", serde_yaml::Value::Mapping(listen));
    put("room_capacity", serde_yaml::Value::from(cfg.room_capacity));
    put("rate_limit", serde_yaml::Value::from(cfg.rate_limit));
    put("ws_max_message_size", serde_yaml::Value::from(cfg.ws_max_message_size));
    put("consumer_limit_per_stream", serde_yaml::Value::from(cfg.consumer_limit_per_stream));
    put("allow_dev_credentials", serde_yaml::Value::from(cfg.allow_dev_credentials));
    put("api_token_ttl_secs", serde_yaml::Value::from(cfg.api_token_ttl_secs));
    put("sfu", serde_yaml::to_value(&cfg.sfu).map_err(|e| e.to_string())?);
    put("web", serde_yaml::to_value(&cfg.web).map_err(|e| e.to_string())?);
    // TURN: emit uris/ttl only; never the shared secret.
    let mut turn = serde_yaml::Mapping::new();
    turn.insert(serde_yaml::Value::from("uris"), serde_yaml::Value::from(cfg.turn.uris));
    turn.insert(serde_yaml::Value::from("ttl_secs"), serde_yaml::Value::from(cfg.turn.ttl_secs));
    put("turn", serde_yaml::Value::Mapping(turn));
    if let Some(diag) = &cfg.diag {
        put("diag", serde_yaml::to_value(diag).map_err(|e| e.to_string())?);
    }
    // Explicitly omitted: psk/jwt_secret/admin_jwt_secret/turn.secret,
    // devices/accounts/api_keys file paths and registries.
    serde_yaml::to_string(&serde_yaml::Value::Mapping(map)).map_err(|e| e.to_string())
}

fn wire_contract_json(topics: &[String]) -> String {
    let mut entries = serde_json::Map::new();
    for topic in topics {
        if let Some(spec) = mediaservo_link::catalog::spec(topic) {
            entries.insert(
                topic.clone(),
                serde_json::json!({
                    "schema": spec.schema,
                    "wire_major": spec.wire_major,
                    "wire_minor": spec.wire_minor,
                    "class": spec.topic_class,
                }),
            );
        }
    }
    serde_json::Value::Object(entries).to_string()
}

/// Server slice metadata map (io_semantics/version/topology/wire_contract/runtime/config_sha256).
pub fn server_metadata(
    version: &str,
    config_raw: &str,
    runtime: Option<&crate::config::DiagRuntimeConfig>,
) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert("io_semantics".to_string(), io_semantics().to_string());
    map.insert("version".to_string(), version.to_string());
    map.insert("topology".to_string(), "{\"profile\":\"server\"}".to_string());
    let server_topics: Vec<String> = ["rooms", "sfu", "audit", "cred"]
        .into_iter()
        .map(mediaservo_link::catalog::telemetry_server)
        .chain(std::iter::once(mediaservo_link::catalog::DIAG_LOG_SERVER.to_string()))
        .collect();
    map.insert("wire_contract".to_string(), wire_contract_json(&server_topics));
    if let Some(rt) = runtime
        && let Ok(json) = serde_json::to_string(rt)
    {
        map.insert("runtime".to_string(), json);
    }
    if let Ok(snapshot) = server_safe_snapshot(config_raw) {
        let hash = Sha256::digest(snapshot.as_bytes());
        map.insert("config_sha256".to_string(), hash.iter().map(|b| format!("{b:02x}")).collect());
    }
    map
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

    let mut host_topics: Vec<String> = Vec::new();
    if let Ok(doc) = serde_yaml::from_str::<serde_yaml::Value>(config_raw) {
        if let Some(arr) = doc.get("sources").and_then(|v| v.as_sequence()) {
            for s in arr {
                if let Some(id) = s.get("id").and_then(|v| v.as_str()) {
                    host_topics.push(mediaservo_link::catalog::video_raw(id));
                    host_topics.push(mediaservo_link::catalog::telemetry_video(id));
                }
            }
        }
        if let Some(arr) = doc.get("streams").and_then(|v| v.as_sequence()) {
            for s in arr {
                if let Some(id) = s.get("id").and_then(|v| v.as_str()) {
                    host_topics.push(mediaservo_link::catalog::telemetry_stream(id));
                }
            }
        }
    }
    map.insert("wire_contract".to_string(), wire_contract_json(&host_topics));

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
        let raw = "signaling:\n  psk: \"prod-psk\"\n  server_url: \"ws://x/ws\"\nsources:\n  - id: cam0\n    mode: generator\n"; // gate-no-psk-allow: D1.3 legacy key redaction test
        let snap = redact_yaml_secrets(raw).unwrap();
        assert!(!snap.contains("prod-psk"), "raw psk leaked into snapshot: {snap}");
        assert!(snap.contains("redacted:sha256:"));
        assert!(snap.contains("ws://x/ws"));
        assert!(snap.contains("cam0"));
        assert!(snap.contains("generator"));
    }

    #[test]
    fn hardened_redaction_covers_jwt_admin_turn_hash_keys() {
        let raw = "jwt_secret: LEAKJWT1\nadmin_jwt_secret: LEAKADMIN2\nturn:\n  secret: LEAKTURN3\naccounts:\n  u:\n    password_hash: LEAKPASS4\n    secret_hash: LEAKHASH5\n  custom_token: LEAKTOKEN6\nkeep: visible\n";
        let snap = redact_yaml_secrets(raw).unwrap();
        for leak in ["LEAKJWT1", "LEAKADMIN2", "LEAKTURN3", "LEAKPASS4", "LEAKHASH5", "LEAKTOKEN6"]
        {
            assert!(!snap.contains(leak), "leaked {leak}: {snap}");
        }
        assert!(snap.contains("visible"));
    }

    #[test]
    fn server_snapshot_is_allowlist_projection_without_secrets() {
        let raw = "listen: {host: 127.0.0.1, port: 9801}\npsk: ppp\njwt_secret: jjj\nadmin_jwt_secret: aaa\nturn: {secret: ttt, uris: \"turn:x\", ttl_secs: 60}\naccounts_file: accounts.yaml\ndevices_file: devices.yaml\napi_keys_file: api_keys.yaml\nallow_dev_credentials: true\ndiag: {enabled: true, out_dir: run/diag}\n"; // gate-no-psk-allow: D1.3 legacy migration/redaction tolerance
        let snap = safe_config_snapshot(raw, SnapshotProfile::Server).unwrap();
        for leak in ["ppp", "jjj", "aaa", "ttt", "accounts.yaml", "devices.yaml", "api_keys.yaml"] {
            assert!(!snap.contains(leak), "leaked {leak}: {snap}");
        }
        assert!(snap.contains("127.0.0.1"));
        assert!(snap.contains("turn:x"));
        assert!(snap.contains("run/diag"));
    }

    #[test]
    fn server_safe_snapshot_accepts_diag_runtime() {
        let raw = "version: 1\nlisten:\n  host: 127.0.0.1\n  port: 9800\ndiag:\n  enabled: true\n  runtime:\n    log_level: debug\n";
        let snap = safe_config_snapshot(raw, SnapshotProfile::Server).expect("snapshot");
        assert!(snap.contains("listen"), "{snap}");
        assert!(!snap.contains("psk"), "{snap}"); // gate-no-psk-allow: D1.3 legacy migration/redaction tolerance
    }

    #[test]
    fn host_metadata_records_topology_and_runtime() {
        let rt = crate::config::DiagRuntimeConfig::default();
        let raw = "sources:\n  - id: cam0\nstreams:\n  - id: s0\n    source: cam0\nsignaling:\n  psk: secret\n"; // gate-no-psk-allow: D1.3 legacy migration/redaction tolerance
        let map = host_metadata("0.1.6", raw, Some(&rt));
        assert_eq!(map.get("io_semantics").map(String::as_str), Some(io_semantics()));
        assert_eq!(map.get("version").map(String::as_str), Some("0.1.6"));
        assert!(map.get("topology").unwrap().contains("cam0"));
        assert!(map.get("topology").unwrap().contains("s0"));
        assert!(map.get("runtime").unwrap().contains("\"log_level\":\"info\""));
        assert!(map.contains_key("config_sha256"));
    }
}
