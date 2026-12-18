//! diag configuration faces (B2-3, plan §1.8: two tiers).
//!
//! Two tiers by the C2=B criterion ("does the change require a writer
//! swap / quota recompute?"):
//! - **Struct tier** (`DiagConfig`, lands in `host.yaml` `diag:` section):
//!   output dir, slice duration/size, quota, floor, lock budget — changes
//!   rebuild the recorder (offline semantics: a controlled stop-window
//!   change; documented known-limitation, plan §1.8.3).
//! - **Runtime tier** (`DiagRuntimeConfig`, nested `diag.runtime` in the main
//!   config; legacy `diag.runtime.yaml` only as compatibility fallback): log
//!   level, sample interval, janitor caps/period, warden params — changes
//!   take effect on the next cycle, seconds-level, no restart, no apply.
//!
//! Both deny unknown keys and validate ranges (C4 landing form:
//! `deny_unknown_fields` + explicit range checks, per the ruled-out
//! schemars path). serde-strict: an unknown key or out-of-range value
//! fails loudly naming the field.

use serde::{Deserialize, Serialize};

pub use mediaservo_common::config::{FoxgloveBridgeConfig, ServerFoxgloveChannelsConfig};

/// Struct-tier config (`host.yaml` `diag:` section).
///
/// Changing any of these rebuilds the recorder (quota/directory/slice
/// shape) — offline semantics, done in a stop window (§1.8.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagConfig {
    /// Is the diag app rendered into the roster? (ruling 23=A; default true —
    /// ruling 2=C "enabled by default"). `false` = the diag `[[apps]]` entry is skipped at
    /// translate time, so the process never starts.
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// Output directory for mcap slices. Default `run/diag`.
    #[serde(default = "default_out_dir")]
    pub out_dir: String,
    /// Slice close by duration (seconds) OR size, whichever first.
    #[serde(default = "default_slice_secs")]
    pub slice_duration_secs: u64,
    /// Slice size cap in bytes.
    #[serde(default = "default_slice_bytes")]
    pub slice_size_bytes: u64,
    /// Total mcap budget (quota trigger).
    #[serde(default = "default_quota_bytes")]
    pub quota_bytes: u64,
    /// Disk floor: eviction ladder priority over every other setting.
    #[serde(default = "default_floor_bytes")]
    pub floor_bytes: u64,
    /// Retention window (seconds).
    #[serde(default = "default_retention_secs")]
    pub retention_secs: u64,
    /// Lock budget: refuse new locks above this total (bytes).
    #[serde(default = "default_lock_budget_bytes")]
    pub lock_budget_bytes: u64,
    /// Trigger engine shape (B3-1, rulings 13/14/15 — numbers are O2
    /// placeholders until B0b measures).
    #[serde(default = "default_trigger")]
    pub trigger: crate::trigger::TriggerConfig,
    /// Optional live Foxglove WebSocket bridge (unified-logging Phase 5);
    /// default disabled (no socket, no bridge construction).
    #[serde(default)]
    pub foxglove_bridge: FoxgloveBridgeConfig,
}

impl Default for DiagConfig {
    fn default() -> Self {
        Self {
            enabled: default_enabled(),
            out_dir: default_out_dir(),
            slice_duration_secs: default_slice_secs(),
            slice_size_bytes: default_slice_bytes(),
            quota_bytes: default_quota_bytes(),
            floor_bytes: default_floor_bytes(),
            retention_secs: default_retention_secs(),
            lock_budget_bytes: default_lock_budget_bytes(),
            trigger: default_trigger(),
            foxglove_bridge: FoxgloveBridgeConfig::default(),
        }
    }
}

fn default_enabled() -> bool {
    true
}

fn default_trigger() -> crate::trigger::TriggerConfig {
    crate::trigger::TriggerConfig::default()
}

fn default_out_dir() -> String {
    "run/diag".into()
}
fn default_slice_secs() -> u64 {
    60
}
fn default_slice_bytes() -> u64 {
    256 * 1024 * 1024
}
fn default_quota_bytes() -> u64 {
    4 * 1024 * 1024 * 1024
}
fn default_floor_bytes() -> u64 {
    2 * 1024 * 1024 * 1024
}
fn default_retention_secs() -> u64 {
    7 * 24 * 3600
}
fn default_lock_budget_bytes() -> u64 {
    1024 * 1024 * 1024
}

impl DiagConfig {
    /// Range validation (C4 landing: explicit checks, loud field names).
    /// B0b numbers pending (O2/O11) — bounds are shape guards, not tuned.
    pub fn validate(&self) -> Result<(), String> {
        if self.slice_duration_secs == 0 {
            return Err("diag.slice_duration_secs must be > 0".into());
        }
        if self.slice_size_bytes < 1024 * 1024 {
            return Err("diag.slice_size_bytes must be >= 1 MiB".into());
        }
        if self.quota_bytes < self.slice_size_bytes {
            return Err("diag.quota_bytes must be >= slice_size_bytes".into());
        }
        if self.floor_bytes == 0 {
            return Err("diag.floor_bytes must be > 0".into());
        }
        if self.lock_budget_bytes > self.quota_bytes {
            return Err("diag.lock_budget_bytes must be <= quota_bytes".into());
        }
        self.trigger.validate()?;
        self.foxglove_bridge.validate()?;
        Ok(())
    }
}

/// Runtime-tier config (`diag.runtime`) — C2=B: changes take effect
/// on the next cycle without restarting anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagRuntimeConfig {
    /// Log level filter: one word — `trace`, `debug`, `info`, `warn` or
    /// `error` (case-insensitive). Anything else fails validation.
    #[serde(default = "default_log_level")]
    pub log_level: String,
    /// DEBUG/Trace level time-to-live (seconds, 1..=86400; default 300).
    /// When the effective level admits DEBUG, the filter auto-reverts to
    /// `info` after this many seconds (ruling 49=A — no third override layer).
    #[serde(default = "default_log_debug_ttl")]
    pub log_debug_ttl: u64,
    /// Self-sampled channel period (seconds).
    #[serde(default = "default_sample_interval")]
    pub sample_interval_secs: u64,
    /// Janitor: per-file size cap (bytes).
    #[serde(default = "default_janitor_max_bytes")]
    pub janitor_max_bytes: u64,
    /// Janitor: retained generations per file.
    #[serde(default = "default_janitor_gens")]
    pub janitor_max_generations: u32,
    /// Janitor: cycle period (seconds).
    #[serde(default = "default_janitor_period")]
    pub janitor_period_secs: u64,
    /// Periodic `sync_data()` of the open slice (seconds): default 1, `0`
    /// disables, legal range 0..=3600; applies from the next slice window.
    #[serde(default = "default_fsync_interval")]
    pub fsync_interval_secs: u64,
}

impl Default for DiagRuntimeConfig {
    fn default() -> Self {
        Self {
            log_level: default_log_level(),
            log_debug_ttl: default_log_debug_ttl(),
            sample_interval_secs: default_sample_interval(),
            janitor_max_bytes: default_janitor_max_bytes(),
            janitor_max_generations: default_janitor_gens(),
            janitor_period_secs: default_janitor_period(),
            fsync_interval_secs: default_fsync_interval(),
        }
    }
}

fn default_log_level() -> String {
    "info".into()
}
fn default_log_debug_ttl() -> u64 {
    300
}
fn default_sample_interval() -> u64 {
    1
}
fn default_janitor_max_bytes() -> u64 {
    1024 * 1024
}
fn default_janitor_gens() -> u32 {
    3
}
fn default_janitor_period() -> u64 {
    5
}
fn default_fsync_interval() -> u64 {
    1
}

impl DiagRuntimeConfig {
    /// Range validation — invalid runtime config keeps the OLD values and
    /// WARNs naming the field (C3 hard rule from the OTel lesson).
    pub fn validate(&self) -> Result<(), String> {
        if self.sample_interval_secs == 0 || self.sample_interval_secs > 3600 {
            return Err("diag.runtime sample_interval_secs must be in 1..=3600".into());
        }
        if self.janitor_max_bytes < 64 * 1024 {
            return Err("diag.runtime janitor_max_bytes must be >= 64 KiB".into());
        }
        if self.janitor_max_generations == 0 || self.janitor_max_generations > 32 {
            return Err("diag.runtime janitor_max_generations must be in 1..=32".into());
        }
        if self.janitor_period_secs == 0 || self.janitor_period_secs > 3600 {
            return Err("diag.runtime janitor_period_secs must be in 1..=3600".into());
        }
        if !crate::channels::is_valid_log_level(&self.log_level) {
            return Err("diag.runtime log_level must be one of trace/debug/info/warn/error".into());
        }
        if self.log_debug_ttl == 0 || self.log_debug_ttl > 86400 {
            return Err("diag.runtime log_debug_ttl must be in 1..=86400".into());
        }
        if self.fsync_interval_secs > 3600 {
            return Err("diag.runtime fsync_interval_secs must be in 0..=3600".into());
        }
        Ok(())
    }
}

/// Extract the `diag.runtime` subtree from a parsed main-config YAML value.
/// `Ok(None)` means the main config carries no `diag.runtime` (legacy fallback
/// or defaults apply); a present but invalid subtree is an error naming the
/// field.
pub fn extract_diag_runtime_opt(
    doc: &serde_yaml::Value,
) -> Result<Option<DiagRuntimeConfig>, String> {
    let Some(diag) = doc.get("diag") else { return Ok(None) };
    if diag.is_null() {
        return Ok(None);
    }
    let Some(runtime) = diag.get("runtime") else { return Ok(None) };
    if runtime.is_null() {
        return Ok(None);
    }
    let cfg: DiagRuntimeConfig =
        serde_yaml::from_value(runtime.clone()).map_err(|e| format!("diag.runtime: {e}"))?;
    cfg.validate()?;
    Ok(Some(cfg))
}

/// Extract the runtime config from a main-config YAML value, falling back to
/// defaults when the subtree is absent.
pub fn extract_diag_runtime(doc: &serde_yaml::Value) -> Result<DiagRuntimeConfig, String> {
    Ok(extract_diag_runtime_opt(doc)?.unwrap_or_default())
}

/// Return a copy of the main-config value tree with `diag.runtime` removed, so
/// the static structs (`DiagConfig` / `ServerConfig`) can be deserialized
/// without seeing the runtime-only key. The input is never mutated.
pub fn strip_diag_runtime(doc: &serde_yaml::Value) -> serde_yaml::Value {
    let mut out = doc.clone();
    if let Some(diag) = out.get_mut("diag")
        && let Some(map) = diag.as_mapping_mut()
    {
        map.remove(serde_yaml::Value::String("runtime".to_string()));
    }
    out
}

/// Parse and validate only the `diag.foxglove_bridge` subtree from a raw main
/// config value (host.yaml/server.yaml). `Ok(None)` means absent/null; a
/// typed/schema/range error is returned with a field-level message. Shared by
/// host-diag and server-diag so fail-open status classification stays uniform.
pub fn parse_foxglove_bridge_subtree(
    doc: &serde_yaml::Value,
) -> Result<Option<FoxgloveBridgeConfig>, String> {
    let Some(diag) = doc.get("diag") else { return Ok(None) };
    if diag.is_null() {
        return Ok(None);
    }
    let Some(bridge) = diag.get("foxglove_bridge") else { return Ok(None) };
    if bridge.is_null() {
        return Ok(None);
    }
    let cfg: FoxgloveBridgeConfig =
        serde_yaml::from_value(bridge.clone()).map_err(|e| format!("diag.foxglove_bridge: {e}"))?;
    cfg.validate().map_err(|e| format!("diag.foxglove_bridge: {e}"))?;
    Ok(Some(cfg))
}

/// Parse and validate the server-only `diag.foxglove_bridge_channels` subtree.
pub fn parse_server_foxglove_channels_subtree(
    doc: &serde_yaml::Value,
) -> Result<Option<ServerFoxgloveChannelsConfig>, String> {
    let Some(diag) = doc.get("diag") else { return Ok(None) };
    if diag.is_null() {
        return Ok(None);
    }
    let Some(channels) = diag.get("foxglove_bridge_channels") else { return Ok(None) };
    if channels.is_null() {
        return Ok(None);
    }
    let cfg: ServerFoxgloveChannelsConfig = serde_yaml::from_value(channels.clone())
        .map_err(|e| format!("diag.foxglove_bridge_channels: {e}"))?;
    Ok(Some(cfg))
}

/// Remove the optional bridge subtrees from a cloned config value so a tolerant
/// direct-start reader can strictly deserialize the rest of the config.
pub fn strip_foxglove_bridge_subtrees(doc: &serde_yaml::Value) -> serde_yaml::Value {
    let mut out = doc.clone();
    if let Some(diag) = out.get_mut("diag")
        && let Some(map) = diag.as_mapping_mut()
    {
        map.remove(serde_yaml::Value::String("foxglove_bridge".to_string()));
        map.remove(serde_yaml::Value::String("foxglove_bridge_channels".to_string()));
    }
    out
}

/// Two-stage static parse of the host `diag:` section: strip `runtime`, then
/// deserialize `DiagConfig` (static unknown keys are still denied).
pub fn parse_static_diag_config(doc: &serde_yaml::Value) -> Result<DiagConfig, String> {
    let static_doc = strip_diag_runtime(doc);
    let diag = static_doc.get("diag").cloned().unwrap_or(serde_yaml::Value::Null);
    if diag.is_null() {
        return Ok(DiagConfig::default());
    }
    let cfg: DiagConfig =
        serde_yaml::from_value(diag).map_err(|e| format!("diag: section: {e}"))?;
    cfg.validate()?;
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_diag_runtime_from_main_value() {
        let doc: serde_yaml::Value = serde_yaml::from_str(
            "version: 1\ndiag:\n  enabled: true\n  runtime:\n    log_level: debug\n    sample_interval_secs: 7\n",
        )
        .unwrap();
        let rt = extract_diag_runtime(&doc).expect("extract");
        assert_eq!(rt.log_level, "debug");
        assert_eq!(rt.sample_interval_secs, 7);
    }

    #[test]
    fn strips_diag_runtime_before_static_parse() {
        let doc: serde_yaml::Value = serde_yaml::from_str(
            "version: 1\ndiag:\n  enabled: true\n  quota_bytes: 4294967296\n  runtime:\n    log_level: debug\n",
        )
        .unwrap();
        let static_doc = strip_diag_runtime(&doc);
        assert!(static_doc.get("diag").unwrap().get("runtime").is_none());
        assert!(doc.get("diag").unwrap().get("runtime").is_some(), "input untouched");
        let cfg: DiagConfig = serde_yaml::from_value(static_doc.get("diag").unwrap().clone())
            .expect("static parse after strip");
        assert!(cfg.enabled);
        assert_eq!(cfg.quota_bytes, 4 * 1024 * 1024 * 1024);
        let parsed = parse_static_diag_config(&doc).expect("two-stage parse");
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn static_unknown_field_still_denied() {
        let doc: serde_yaml::Value = serde_yaml::from_str(
            "diag:\n  enabled: true\n  runtime:\n    log_level: debug\n  bogus_static: 1\n",
        )
        .unwrap();
        let err = parse_static_diag_config(&doc).expect_err("static unknown key must fail");
        assert!(err.contains("bogus_static"), "error names field: {err}");
    }

    #[test]
    fn runtime_extract_absent_returns_defaults() {
        let doc: serde_yaml::Value =
            serde_yaml::from_str("version: 1\ndiag:\n  enabled: false\n").unwrap();
        assert!(extract_diag_runtime_opt(&doc).unwrap().is_none());
        assert_eq!(extract_diag_runtime(&doc).unwrap(), DiagRuntimeConfig::default());
    }

    #[test]
    fn runtime_extract_invalid_names_field() {
        let doc: serde_yaml::Value =
            serde_yaml::from_str("diag:\n  runtime:\n    sample_interval_secs: 0\n").unwrap();
        let err = extract_diag_runtime(&doc).unwrap_err();
        assert!(err.contains("sample_interval_secs"), "range error names field: {err}");

        let doc: serde_yaml::Value =
            serde_yaml::from_str("diag:\n  runtime:\n    bogus_runtime: 1\n").unwrap();
        let err = extract_diag_runtime(&doc).unwrap_err();
        assert!(err.contains("bogus_runtime"), "unknown key names field: {err}");
    }

    #[test]
    fn struct_config_defaults_validate() {
        let c = DiagConfig::default();
        assert!(c.validate().is_ok());
    }

    #[test]
    fn struct_config_unknown_key_is_denied_and_named() {
        let yaml = "out_dir: /d\nquota_bytes: 100\nslice_size_bytes: 1\nunknown_key: 1\n";
        let r: Result<DiagConfig, _> = serde_yaml::from_str(yaml);
        let err = r.expect_err("unknown key must fail");
        assert!(err.to_string().contains("unknown_key"), "error must name the field: {err}");
    }

    #[test]
    fn struct_config_range_checks_name_their_field() {
        let c = DiagConfig { quota_bytes: 1, ..Default::default() };
        let e = c.validate().unwrap_err();
        assert!(e.contains("quota_bytes"));
    }

    #[test]
    fn runtime_defaults_validate() {
        assert!(DiagRuntimeConfig::default().validate().is_ok());
    }

    #[test]
    fn runtime_unknown_key_denied() {
        let yaml = "log_level: debug\nnope: 1\n";
        let r: Result<DiagRuntimeConfig, _> = serde_yaml::from_str(yaml);
        assert!(r.is_err());
    }

    #[test]
    fn runtime_range_check_names_field() {
        let c = DiagRuntimeConfig { sample_interval_secs: 0, ..Default::default() };
        let e = c.validate().unwrap_err();
        assert!(e.contains("sample_interval_secs"));
    }

    #[test]
    fn runtime_log_level_accepts_only_single_level_words() {
        for word in ["trace", "DEBUG", "Info", "warn", "error", " debug "] {
            let c = DiagRuntimeConfig { log_level: word.into(), ..Default::default() };
            assert!(c.validate().is_ok(), "{word:?} must validate");
        }
        for bad in ["", "verbose", "info,debug", "debug,warn", "warn2"] {
            let c = DiagRuntimeConfig { log_level: bad.into(), ..Default::default() };
            let e = c.validate().unwrap_err();
            assert!(e.contains("log_level"), "error must name log_level: {e}");
        }
    }

    #[test]
    fn runtime_log_debug_ttl_defaults_and_range() {
        assert_eq!(DiagRuntimeConfig::default().log_debug_ttl, 300);
        for bad in [0, 86401] {
            let c = DiagRuntimeConfig { log_debug_ttl: bad, ..Default::default() };
            let e = c.validate().unwrap_err();
            assert!(e.contains("log_debug_ttl"), "error must name log_debug_ttl: {e}");
        }
        let c = DiagRuntimeConfig { log_debug_ttl: 1, ..Default::default() };
        assert!(c.validate().is_ok());
        let c = DiagRuntimeConfig { log_debug_ttl: 86400, ..Default::default() };
        assert!(c.validate().is_ok());
    }

    #[test]
    fn runtime_fsync_interval_defaults_zero_and_range() {
        assert_eq!(DiagRuntimeConfig::default().fsync_interval_secs, 1);
        let doc: serde_yaml::Value =
            serde_yaml::from_str("diag:\n  runtime:\n    fsync_interval_secs: 2\n").unwrap();
        assert_eq!(extract_diag_runtime(&doc).unwrap().fsync_interval_secs, 2);
        let doc: serde_yaml::Value =
            serde_yaml::from_str("diag:\n  runtime:\n    log_level: info\n").unwrap();
        assert_eq!(extract_diag_runtime(&doc).unwrap().fsync_interval_secs, 1);
        let c = DiagRuntimeConfig { fsync_interval_secs: 0, ..Default::default() };
        assert!(c.validate().is_ok(), "0 disables periodic fsync");
        let c = DiagRuntimeConfig { fsync_interval_secs: 3600, ..Default::default() };
        assert!(c.validate().is_ok());
        let c = DiagRuntimeConfig { fsync_interval_secs: 3601, ..Default::default() };
        let e = c.validate().unwrap_err();
        assert!(e.contains("fsync_interval_secs"), "error names field: {e}");
    }

    #[test]
    fn foxglove_bridge_defaults_disabled_and_validates_numeric_bind() {
        let c = FoxgloveBridgeConfig::default();
        assert!(!c.enabled, "bridge must default to disabled");
        assert_eq!(c.bind_host, "127.0.0.1");
        assert_eq!(c.port, 8765);
        assert!(c.validate().is_ok());
        assert_eq!(c.socket_addr().unwrap().to_string(), "127.0.0.1:8765");

        let missing = DiagConfig::default();
        assert!(!missing.foxglove_bridge.enabled, "absent field stays disabled");

        let doc: serde_yaml::Value = serde_yaml::from_str(
            "diag:\n  foxglove_bridge:\n    enabled: true\n    bind_host: \"::1\"\n    port: 9000\n",
        )
        .unwrap();
        let parsed = parse_static_diag_config(&doc).unwrap();
        assert!(parsed.foxglove_bridge.enabled);
        assert_eq!(
            parsed.foxglove_bridge.socket_addr().unwrap().to_string(),
            "[::1]:9000",
            "IPv6 is normalized with brackets by SocketAddr"
        );

        let lan =
            FoxgloveBridgeConfig { enabled: true, bind_host: "10.144.0.15".into(), port: 8765 };
        assert!(lan.validate().is_ok(), "trusted-LAN numeric bind is accepted");
        assert_eq!(lan.socket_addr().unwrap().to_string(), "10.144.0.15:8765");
        for host in ["0.0.0.0", "::"] {
            let wildcard = FoxgloveBridgeConfig {
                enabled: true,
                bind_host: host.into(),
                ..Default::default()
            };
            assert!(wildcard.validate().is_ok(), "{host} numeric bind is accepted");
        }
    }

    #[test]
    fn foxglove_bridge_rejects_invalid_port_and_hostnames() {
        let bad_port = FoxgloveBridgeConfig { port: 0, ..Default::default() };
        let e = bad_port.validate().unwrap_err();
        assert!(e.contains("port"), "error names port: {e}");

        for host in ["localhost", "example.com", "127.0.0.1:8765", "", "not-an-ip"] {
            let c = FoxgloveBridgeConfig {
                enabled: true,
                bind_host: host.into(),
                ..Default::default()
            };
            let e = c.validate().expect_err(host);
            assert!(e.contains("bind_host"), "error names bind_host for {host}: {e}");
        }
        let unknown: Result<FoxgloveBridgeConfig, _> =
            serde_yaml::from_str("enabled: false\nbogus: 1\n");
        let e = unknown.expect_err("unknown key must fail");
        assert!(e.to_string().contains("bogus"), "error names unknown key: {e}");
    }

    #[test]
    fn bridge_subtree_helpers_classify_typed_errors_and_strip_only_bridge() {
        let bad_type: serde_yaml::Value = serde_yaml::from_str(
            "diag:\n  foxglove_bridge:\n    enabled: true\n    bind_host: [1, 2]\n",
        )
        .unwrap();
        let e = parse_foxglove_bridge_subtree(&bad_type).expect_err("typed error");
        assert!(e.contains("foxglove_bridge"), "{e}");
        assert!(e.contains("invalid type") || e.contains("bind_host"), "{e}");

        let bad_port: serde_yaml::Value =
            serde_yaml::from_str("diag:\n  foxglove_bridge:\n    enabled: true\n    port: 0\n")
                .unwrap();
        let e = parse_foxglove_bridge_subtree(&bad_port).expect_err("port 0");
        assert!(e.contains("port"), "{e}");

        let lan: serde_yaml::Value = serde_yaml::from_str(
            "diag:\n  foxglove_bridge:\n    enabled: true\n    bind_host: 10.144.0.15\n  foxglove_bridge_channels:\n    include_audit: true\n",
        )
        .unwrap();
        let bridge = parse_foxglove_bridge_subtree(&lan).unwrap().expect("bridge present");
        assert!(bridge.enabled);
        assert_eq!(bridge.socket_addr().unwrap().to_string(), "10.144.0.15:8765");
        let channels = parse_server_foxglove_channels_subtree(&lan).unwrap().expect("channels");
        assert!(channels.include_audit && !channels.include_cred);

        let unknown: serde_yaml::Value =
            serde_yaml::from_str("diag:\n  foxglove_bridge_channels:\n    bogus: true\n").unwrap();
        let e = parse_server_foxglove_channels_subtree(&unknown).expect_err("unknown");
        assert!(e.contains("bogus"), "{e}");

        let stripped = strip_foxglove_bridge_subtrees(&lan);
        let diag = stripped.get("diag").unwrap();
        assert!(diag.get("foxglove_bridge").is_none());
        assert!(diag.get("foxglove_bridge_channels").is_none());
        assert!(parse_foxglove_bridge_subtree(&stripped).unwrap().is_none());
    }
}

/// Unique conversion from the server-specific config to the shared kernel
/// config (Phase S ruling 5=A / 22). Default values are asserted in tests.
impl From<&mediaservo_common::config::ServerDiagConfig> for DiagConfig {
    fn from(s: &mediaservo_common::config::ServerDiagConfig) -> Self {
        Self {
            enabled: s.enabled,
            out_dir: s.out_dir.clone(),
            slice_duration_secs: s.slice_duration_secs,
            slice_size_bytes: s.slice_size_bytes,
            quota_bytes: s.quota_bytes,
            floor_bytes: s.floor_bytes,
            retention_secs: s.retention_secs,
            lock_budget_bytes: s.lock_budget_bytes,
            trigger: s.trigger.clone(),
            foxglove_bridge: s.foxglove_bridge.clone(),
        }
    }
}

#[cfg(test)]
mod server_conversion_tests {
    use super::*;
    #[test]
    fn server_default_conversion_matches_diag_defaults_except_retention() {
        let s = mediaservo_common::config::ServerDiagConfig::default();
        let d = DiagConfig::from(&s);
        let host = DiagConfig::default();
        assert_eq!(d.enabled, host.enabled);
        assert_eq!(d.slice_duration_secs, host.slice_duration_secs);
        assert_eq!(d.slice_size_bytes, host.slice_size_bytes);
        assert_eq!(d.quota_bytes, host.quota_bytes);
        assert_eq!(d.floor_bytes, host.floor_bytes);
        assert_eq!(d.lock_budget_bytes, host.lock_budget_bytes);
        assert_eq!(d.retention_secs, 259200);
        assert_eq!(d.trigger, host.trigger);
        assert_eq!(d.out_dir, "run/diag");
        assert!(!d.foxglove_bridge.enabled, "server side bridge stays default-off");
    }

    #[test]
    fn server_enabled_bridge_config_converts_through() {
        let mut s = mediaservo_common::config::ServerDiagConfig::default();
        s.foxglove_bridge.enabled = true;
        s.foxglove_bridge.bind_host = "10.144.0.15".into();
        s.foxglove_bridge.port = 9001;
        let d = DiagConfig::from(&s);
        assert!(d.foxglove_bridge.enabled);
        assert_eq!(d.foxglove_bridge.bind_host, "10.144.0.15");
        assert_eq!(d.foxglove_bridge.port, 9001);
    }
}

/// Valid, loadable legacy `diag.runtime.yaml` sample with comments (kept for
/// compatibility/migration tests; new installs no longer generate it). Kept
/// in sync with defaults.
pub fn runtime_yaml_template() -> String {
    let d = DiagRuntimeConfig::default();
    format!(
        "# MediaServo diag runtime config (hot-reloaded by 1s polling; invalid reload keeps previous values)\n\
# log_level: trace|debug|info|warn|error (single word)\n\
log_level: {}\n\
# effective when log_level admits DEBUG; auto-reverts to info after TTL\n\
log_debug_ttl: {}\n\
# self-sampled channel period (seconds)\n\
sample_interval_secs: {}\n\
# text-log janitor external-rename cap (bytes) / retained generations / cycle secs\n\
janitor_max_bytes: {}\n\
janitor_max_generations: {}\n\
janitor_period_secs: {}\n\
# periodic sync_data of the open slice: default 1s, 0 = disabled, range 0..=3600 (next slice)\n\
fsync_interval_secs: {}\n",
        d.log_level,
        d.log_debug_ttl,
        d.sample_interval_secs,
        d.janitor_max_bytes,
        d.janitor_max_generations,
        d.janitor_period_secs,
        d.fsync_interval_secs
    )
}
