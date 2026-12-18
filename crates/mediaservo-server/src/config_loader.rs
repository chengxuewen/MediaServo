//! Two-stage server config loading (host-config-unification ruling 2=A).
//!
//! The main `server.yaml` carries the static `ServerConfig` fields plus an
//! optional `diag.runtime` subtree. Static structs never see `runtime`: the
//! YAML value tree is parsed, `diag.runtime` is stripped, and only then is
//! `ServerConfig` deserialized (its nested `ServerDiagConfig` keeps
//! `deny_unknown_fields`, so static unknown keys still fail loudly).

use mediaservo_common::config::ServerConfig;

/// Load the static `ServerConfig` view from main config YAML text.
pub fn load_static_server_config(raw: &str) -> Result<ServerConfig, String> {
    let doc: serde_yaml::Value =
        serde_yaml::from_str(raw).map_err(|e| format!("YAML parse error: {e}"))?;
    let static_doc = mediaservo_diag::config::strip_diag_runtime(&doc);
    let cfg: ServerConfig =
        serde_yaml::from_value(static_doc).map_err(|e| format!("YAML parse error: {e}"))?;
    cfg.demand.validate().map_err(|e| format!("Config validation error: {e}"))?;
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WITH_RUNTIME: &str = r#"
version: 1
listen:
  host: "127.0.0.1"
  port: 9800
diag:
  enabled: true
  out_dir: "run/diag"
  max_rooms_tracked: 128
  runtime:
    log_level: debug
    sample_interval_secs: 4
"#;

    #[test]
    fn server_static_loader_extracts_runtime_and_parses_config() {
        let cfg = load_static_server_config(WITH_RUNTIME).expect("static parse");
        assert_eq!(cfg.listen.port, 9800);
        let diag = cfg.diag.expect("diag section");
        assert!(diag.enabled);
        assert_eq!(diag.out_dir, "run/diag");
        assert_eq!(diag.max_rooms_tracked, 128);

        let doc: serde_yaml::Value = serde_yaml::from_str(WITH_RUNTIME).unwrap();
        let rt = mediaservo_diag::config::extract_diag_runtime(&doc).expect("runtime extract");
        assert_eq!(rt.log_level, "debug");
        assert_eq!(rt.sample_interval_secs, 4);
    }

    #[test]
    fn server_static_loader_still_denies_static_unknown_key() {
        let raw = "version: 1\nlisten:\n  host: 127.0.0.1\n  port: 9800\ndiag:\n  enabled: true\n  runtime:\n    log_level: debug\n  mysterious_key: 1\n";
        let err = load_static_server_config(raw).unwrap_err();
        assert!(err.contains("mysterious_key"), "error names field: {err}");
    }

}
