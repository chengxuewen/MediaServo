//! Shared config schemas for all MediaServo components.
//!
//! Each component reads its YAML config file and deserializes into these types.

use serde::{Deserialize, Serialize};

/// Config for mediaservo-host (capture + encode + push — field/vehicle side).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostConfig {
    /// Config schema version for migration compatibility.
    #[serde(default = "default_version")]
    pub version: u8,

    /// Server address (WebSocket signaling + WebRTC ICE).
    pub server: ServerAddress,

    /// Capture source configuration.
    pub capture: CaptureConfig,

    /// Encoding parameters.
    pub encoder: EncoderConfig,

    /// WebRTC configuration.
    pub webrtc: Option<WebRtcPushConfig>,

    /// PSK for signaling auth.
    pub psk: Option<String>,

    /// Room configuration.
    #[serde(default)]
    pub room: RoomConfig,

    /// SFU produce mode (mediasoup). When true, host pushes via SFU instead of P2P.
    #[serde(default)]
    pub sfu_produce: bool,
}

/// Config for mediaservo-server (signaling + relay + monitoring).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    /// Config schema version.
    #[serde(default = "default_version")]
    pub version: u8,

    /// Listen address for HTTP/WS server.
    pub listen: ListenConfig,

    /// Room capacity limit.
    #[serde(default = "default_room_capacity")]
    pub room_capacity: usize,

    /// PSK for signaling auth.
    pub psk: Option<String>,
    /// JWT secret for token-based signaling auth (optional, PSK used as fallback).
    #[serde(default)]
    pub jwt_secret: Option<String>,

    /// JWT secret for admin API authentication (optional).
    #[serde(default)]
    pub admin_jwt_secret: Option<String>,

    /// Auth hardening configuration (M1). Defaults keep legacy single-key configs working.
    #[serde(default)]
    pub auth: AuthConfig,

    /// Keyed JWT signing keys (kid + secret). Empty = derive one legacy key from
    /// admin_jwt_secret/jwt_secret; values are at least 32 bytes in new configs.
    #[serde(default)]
    pub jwt_signing_keys: Vec<JwtSigningKey>,

    /// Stable server audience included in device auth v2 signatures (defaults to listen host:port).
    #[serde(default)]
    pub server_audience: Option<String>,

    /// Rate limit (requests per second per connection).
    #[serde(default = "default_rate_limit")]
    pub rate_limit: u32,

    /// WebSocket max message size in bytes (default: 65536 = 64KB).
    #[serde(default = "default_ws_max_message_size")]
    pub ws_max_message_size: usize,

    /// Limit on Consumer peers per stream (default: 50).
    #[serde(default = "default_consumer_limit_per_stream")]
    pub consumer_limit_per_stream: usize,

    /// TLS configuration (optional). When set, server listens on WSS/HTTPS.
    #[serde(default)]
    pub tls: Option<TlsConfig>,

    /// G2 device registry file (YAML: `devices: {<id>: {secret_hash}}`).
    /// Default = `/opt/mediaservo/etc/devices.yaml`; missing file = empty registry (PSK path unaffected).
    #[serde(default)]
    pub devices_file: Option<String>,

    /// G3 cockpit account file (YAML: `accounts: {<username>: {password_hash, role, vehicles}}`).
    /// Default = `/opt/mediaservo/etc/accounts.yaml`; missing file = no accounts (PSK/device paths only).
    #[serde(default)]
    pub accounts_file: Option<String>,

    /// API-key registry file (accountless-client-auth T1, YAML: `api_keys: {<id>: {secret_hash,
    /// role, vehicles}}`) - credential source for the account-free `POST /api/auth/exchange` short JWT.
    /// Default = `api_keys.yaml` next to server.yaml; missing file = empty registry (exchange always 401,
    /// accounts/PSK/device paths unaffected).
    #[serde(default)]
    pub api_keys_file: Option<String>,

    /// Dev-credentials exemption (PIT-160 root fix, 2026-10-20): config-first equivalent of env
    /// MEDIASERVO_ALLOW_DEV_CREDENTIALS=1. When true, the startup guard accepts the known dev
    /// placeholder accounts (admin123/dispatch123/operator123) in accounts.yaml. Lives in server.yaml
    /// (etc/ is never overwritten by deploy — PIT-160 guard) so it survives tree rebuilds; the env var
    /// remains as an override for container/compose forms (env wins over config).
    #[serde(default)]
    pub allow_dev_credentials: bool,

    /// Device auto-enroll (device-enroll S7 config-first equivalent of env
    /// MEDIASERVO_ALLOW_DEV_ENROLL=1): unknown devices auto-register after pubkey verify
    /// passes (controlled private networks only). Config-first, env override wins (same
    /// precedence as allow_dev_credentials).
    #[serde(default)]
    pub allow_dev_enroll: bool,

    /// TTL in seconds of JWTs minted by exchange (default 43200=12h, aligned with account login TTL; revocation granularity see F10).
    #[serde(default = "default_api_token_ttl")]
    pub api_token_ttl_secs: u64,

    /// SFU config (mediasoup WebRtcServer).
    #[serde(default)]
    pub sfu: SfuConfig,

    /// On-demand publishing reconciliation config (strict keys; defaults/bounds validated at load).
    #[serde(default)]
    pub demand: DemandConfig,

    /// Web static layer (caddy) config. All-None default = current behavior (8080 + instance `web/`).
    #[serde(default)]
    pub web: WebConfig,

    /// TURN short-term credentials (P4-5, coturn `use-auth-secret`). Empty
    /// secret = disabled (the admin ICE endpoint answers empty uris).
    #[serde(default)]
    pub turn: TurnConfig,

    /// Server diagnostic black-box (Phase S). Absent = disabled (existing
    /// server.yaml is never rewritten); the init template writes an enabled
    /// default section for new installs.
    #[serde(default)]
    pub diag: Option<ServerDiagConfig>,
}

/// Auth/session hardening knobs (M1).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AuthConfig {
    pub session_ttl_secs: u64,
    pub oidc_session_ttl_secs: u64,
    /// Explicit migration window only: accept `?token=` on WS/REST with a warning.
    pub legacy_query_token_compat: bool,
    /// Explicit dev allowance for plain HTTP outside loopback. Loopback is always dev-allowed.
    pub allow_insecure_http: bool,
    /// Trusted proxy CIDRs/IPs for X-Forwarded-* (empty = never trust).
    pub trusted_proxies: Vec<String>,
    /// Allowed CORS origins (empty = deny cross-origin).
    pub allowed_origins: Vec<String>,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            session_ttl_secs: 3600,
            oidc_session_ttl_secs: 900,
            legacy_query_token_compat: false,
            allow_insecure_http: false,
            trusted_proxies: Vec::new(),
            allowed_origins: Vec::new(),
        }
    }
}

/// One key in the JWT signing key set. Rotation overlaps old/current keys for at least
/// the longest token TTL + 600s (operator/config responsibility, validated at load).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JwtSigningKey {
    pub kid: String,
    pub secret: String,
    #[serde(default)]
    pub created_at: Option<u64>,
    #[serde(default)]
    pub expires_at: Option<u64>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            version: default_version(),
            listen: ListenConfig { host: default_host(), port: default_port() },
            room_capacity: default_room_capacity(),
            psk: None,
            jwt_secret: None,
            admin_jwt_secret: None,
            auth: AuthConfig::default(),
            jwt_signing_keys: Vec::new(),
            server_audience: None,
            rate_limit: default_rate_limit(),
            ws_max_message_size: default_ws_max_message_size(),
            consumer_limit_per_stream: default_consumer_limit_per_stream(),
            tls: None,
            devices_file: None,
            accounts_file: None,
            api_keys_file: None,
            allow_dev_credentials: false,
            allow_dev_enroll: false,
            api_token_ttl_secs: default_api_token_ttl(),
            sfu: SfuConfig::default(),
            demand: DemandConfig::default(),
            web: WebConfig::default(),
            turn: TurnConfig::default(),
            diag: None,
        }
    }
}

/// Trigger engine shape shared by host and server diag profiles (Phase S
/// ruling 5=A: lives in common so ServerDiagConfig can validate it without a
/// dependency cycle; mediaservo-diag re-exports it).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TriggerConfig {
    /// Pre-window seconds (slices closed within this before the trigger).
    #[serde(default = "default_trigger_pre_window_secs")]
    pub pre_window_secs: u64,
    /// Post-window seconds (slices closing within this after the trigger).
    #[serde(default = "default_trigger_post_window_secs")]
    pub post_window_secs: u64,
    /// Resource path: CPU percent crossing this for `threshold_secs` fires.
    #[serde(default = "default_trigger_cpu_threshold_percent")]
    pub cpu_threshold_percent: f32,
    /// Consecutive seconds the threshold must hold (T).
    #[serde(default = "default_trigger_threshold_secs")]
    pub threshold_secs: u64,
    /// Relative anomaly ratio K (metric / baseline) — TODO(A7) placeholder.
    #[serde(default = "default_trigger_anomaly_ratio")]
    pub anomaly_ratio_threshold: f32,
    /// Relative anomaly sustain seconds T — TODO(A7) placeholder.
    #[serde(default = "default_trigger_anomaly_sustain_secs")]
    pub anomaly_sustain_secs: u64,
}

fn default_trigger_pre_window_secs() -> u64 {
    120
}
fn default_trigger_post_window_secs() -> u64 {
    120
}
fn default_trigger_cpu_threshold_percent() -> f32 {
    90.0
}
fn default_trigger_threshold_secs() -> u64 {
    10
}
fn default_trigger_anomaly_ratio() -> f32 {
    2.0
}
fn default_trigger_anomaly_sustain_secs() -> u64 {
    10
}

impl Default for TriggerConfig {
    fn default() -> Self {
        Self {
            pre_window_secs: 120,
            post_window_secs: 120,
            cpu_threshold_percent: 90.0,
            threshold_secs: 10,
            anomaly_ratio_threshold: 2.0,
            anomaly_sustain_secs: 10,
        }
    }
}

impl TriggerConfig {
    /// Explicit bounds (Phase S ruling 24): startup/config validation calls
    /// this from both host DiagConfig and server ServerDiagConfig.
    pub fn validate(&self) -> Result<(), String> {
        if self.pre_window_secs > 86400 {
            return Err("trigger.pre_window_secs must be in 0..=86400".into());
        }
        if self.post_window_secs > 86400 {
            return Err("trigger.post_window_secs must be in 0..=86400".into());
        }
        if !self.cpu_threshold_percent.is_finite()
            || self.cpu_threshold_percent <= 0.0
            || self.cpu_threshold_percent > 100.0
        {
            return Err("trigger.cpu_threshold_percent must be in (0, 100]".into());
        }
        if self.threshold_secs == 0 || self.threshold_secs > 86400 {
            return Err("trigger.threshold_secs must be in 1..=86400".into());
        }
        if !self.anomaly_ratio_threshold.is_finite()
            || self.anomaly_ratio_threshold <= 1.0
            || self.anomaly_ratio_threshold > 100.0
        {
            return Err("trigger.anomaly_ratio_threshold must be in (1, 100]".into());
        }
        if self.anomaly_sustain_secs == 0 || self.anomaly_sustain_secs > 86400 {
            return Err("trigger.anomaly_sustain_secs must be in 1..=86400".into());
        }
        Ok(())
    }
}

/// Live Foxglove bridge config (`diag.foxglove_bridge` in host.yaml/server.yaml).
///
/// Default disabled and loopback-bound. `bind_host` accepts a numeric IPv4/IPv6
/// literal (loopback such as `127.0.0.1`/`::1`, or a LAN address such as
/// `10.144.0.15` for direct access on a trusted network); hostnames are
/// rejected. The Foxglove WebSocket protocol has no auth/TLS, so non-loopback
/// binds are only appropriate on a trusted network or behind a firewall.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoxgloveBridgeConfig {
    /// `false` (default) = no bridge constructed, no listener bound.
    #[serde(default)]
    pub enabled: bool,
    /// Numeric IPv4/IPv6 bind address (default `127.0.0.1`; IPv6 supported).
    #[serde(default = "default_foxglove_bind_host")]
    pub bind_host: String,
    /// TCP port, 1..=65535 (default 8765).
    #[serde(default = "default_foxglove_port")]
    pub port: u16,
}

impl Default for FoxgloveBridgeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bind_host: default_foxglove_bind_host(),
            port: default_foxglove_port(),
        }
    }
}

fn default_foxglove_bind_host() -> String {
    "127.0.0.1".into()
}

fn default_foxglove_port() -> u16 {
    8765
}

impl FoxgloveBridgeConfig {
    /// Parse `bind_host` as a numeric IPv4/IPv6 address literal (rejects
    /// hostnames such as `localhost` and malformed values). Non-loopback
    /// addresses are allowed for explicit trusted-network direct access.
    pub fn parse_bind_ip(&self) -> Result<std::net::IpAddr, String> {
        self.bind_host.parse().map_err(|_| {
            format!(
                "diag.foxglove_bridge.bind_host must be a numeric IPv4/IPv6 address (got {:?}; hostnames such as localhost are rejected)",
                self.bind_host
            )
        })
    }

    /// Normalized bind `SocketAddr` (IPv6 displays as `[::1]:port`).
    pub fn socket_addr(&self) -> Result<std::net::SocketAddr, String> {
        Ok(std::net::SocketAddr::new(self.parse_bind_ip()?, self.port))
    }

    /// Validate port and numeric bind address (static config gate).
    pub fn validate(&self) -> Result<(), String> {
        if self.port == 0 {
            return Err("diag.foxglove_bridge.port must be in 1..=65535".into());
        }
        self.parse_bind_ip()?;
        Ok(())
    }
}

/// Server-only opt-in switches for sensitive/dynamic Foxglove bridge channels.
/// Default all false: `/diag/audit`, `/diag/cred` and dynamic
/// `/diag/room/<room_id>` stay unadvertised/unpublished unless explicitly enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ServerFoxgloveChannelsConfig {
    #[serde(default)]
    pub include_audit: bool,
    #[serde(default)]
    pub include_cred: bool,
    #[serde(default)]
    pub include_room_replay: bool,
}

/// Server-specific diagnostic config (`server.yaml` `diag:` section).
/// Defaults follow host placeholders except retention = 72h (A6).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ServerDiagConfig {
    #[serde(default = "default_diag_enabled")]
    pub enabled: bool,
    #[serde(default = "default_server_diag_out_dir")]
    pub out_dir: String,
    #[serde(default = "default_diag_slice_secs")]
    pub slice_duration_secs: u64,
    #[serde(default = "default_diag_slice_bytes")]
    pub slice_size_bytes: u64,
    #[serde(default = "default_diag_quota_bytes")]
    pub quota_bytes: u64,
    #[serde(default = "default_diag_floor_bytes")]
    pub floor_bytes: u64,
    #[serde(default = "default_server_diag_retention_secs")]
    pub retention_secs: u64,
    #[serde(default = "default_diag_lock_budget_bytes")]
    pub lock_budget_bytes: u64,
    /// Per-room memory ring cap (LRU eviction above it) — TODO(A7) budget.
    #[serde(default = "default_server_diag_max_rooms")]
    pub max_rooms_tracked: usize,
    /// Per-room ring window seconds (A5 placeholder 60s).
    #[serde(default = "default_diag_ring_window_secs")]
    pub ring_window_secs: u64,
    #[serde(default = "default_diag_trigger")]
    pub trigger: TriggerConfig,
    /// Optional live Foxglove WebSocket bridge (default disabled).
    #[serde(default)]
    pub foxglove_bridge: FoxgloveBridgeConfig,
    /// Explicit opt-in for sensitive/dynamic server bridge channels (default all false).
    #[serde(default)]
    pub foxglove_bridge_channels: ServerFoxgloveChannelsConfig,
}

fn default_diag_enabled() -> bool {
    true
}
fn default_server_diag_out_dir() -> String {
    "run/diag".into()
}
fn default_diag_slice_secs() -> u64 {
    60
}
fn default_diag_slice_bytes() -> u64 {
    256 * 1024 * 1024
}
fn default_diag_quota_bytes() -> u64 {
    4 * 1024 * 1024 * 1024
}
fn default_diag_floor_bytes() -> u64 {
    2 * 1024 * 1024 * 1024
}
fn default_server_diag_retention_secs() -> u64 {
    72 * 3600
}
fn default_diag_lock_budget_bytes() -> u64 {
    1024 * 1024 * 1024
}
fn default_server_diag_max_rooms() -> usize {
    256
}
fn default_diag_ring_window_secs() -> u64 {
    60
}
fn default_diag_trigger() -> TriggerConfig {
    TriggerConfig::default()
}

impl Default for ServerDiagConfig {
    fn default() -> Self {
        Self {
            enabled: default_diag_enabled(),
            out_dir: default_server_diag_out_dir(),
            slice_duration_secs: default_diag_slice_secs(),
            slice_size_bytes: default_diag_slice_bytes(),
            quota_bytes: default_diag_quota_bytes(),
            floor_bytes: default_diag_floor_bytes(),
            retention_secs: default_server_diag_retention_secs(),
            lock_budget_bytes: default_diag_lock_budget_bytes(),
            max_rooms_tracked: default_server_diag_max_rooms(),
            ring_window_secs: default_diag_ring_window_secs(),
            trigger: default_diag_trigger(),
            foxglove_bridge: FoxgloveBridgeConfig::default(),
            foxglove_bridge_channels: ServerFoxgloveChannelsConfig::default(),
        }
    }
}

impl ServerDiagConfig {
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
        if self.retention_secs == 0 {
            return Err("diag.retention_secs must be > 0".into());
        }
        if self.lock_budget_bytes > self.quota_bytes {
            return Err("diag.lock_budget_bytes must be <= quota_bytes".into());
        }
        if self.max_rooms_tracked == 0 || self.max_rooms_tracked > 1_000_000 {
            return Err("diag.max_rooms_tracked must be in 1..=1000000".into());
        }
        if self.ring_window_secs == 0 || self.ring_window_secs > 3600 {
            return Err("diag.ring_window_secs must be in 1..=3600".into());
        }
        self.trigger.validate()?;
        self.foxglove_bridge.validate()?;
        Ok(())
    }
}

/// Env-override resolver for `allow_dev_enroll` (dev-credentials-hardening D1):
/// config-first; env wins. The prefixed MEDIASERVO_ALLOW_DEV_ENROLL name is
/// canonical; the unprefixed legacy ALLOW_DEV_ENROLL stays as a compatibility
/// alias for one CLI-face cycle (deprecation window O1) and is reported back so
/// the caller can emit a deprecation WARN. Pure (lookup injected) -> unit-testable.
pub fn resolve_allow_dev_enroll(
    config: bool,
    lookup: impl Fn(&str) -> Option<String>,
) -> (bool, bool) {
    if config {
        return (true, false);
    }
    if lookup("MEDIASERVO_ALLOW_DEV_ENROLL").as_deref() == Some("1") {
        return (true, false);
    }
    if lookup("ALLOW_DEV_ENROLL").as_deref() == Some("1") {
        return (true, true); // legacy name used -> caller warns (deprecated)
    }
    (false, false)
}

/// TURN short-term credential issuance config (P4-5; coturn `use-auth-secret`,
/// draft-uberti-rtcweb-turn-rest). Public deployment profile: run coturn with
/// `use-auth-secret` + the SAME `secret` as server.yaml `turn.secret`, then
/// set `uris` to the coturn listen forms (e.g. `turn:turn.example.com:3478?
/// transport=udp,turns:turn.example.com:5349?transport=tcp`). LAN deployments
/// leave `secret` empty — TURN stays disabled and ICE falls back to host
/// candidates. Rotating the secret invalidates every outstanding credential
/// at once (stateless: coturn recomputes the HMAC per request).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TurnConfig {
    /// coturn shared secret (HMAC-SHA1 key). Empty = TURN disabled.
    #[serde(default)]
    pub secret: String,
    /// TURN URI(s), comma-separated.
    #[serde(default)]
    pub uris: String,
    /// Credential TTL seconds (coturn short-term; dispatch profile 3600).
    #[serde(default = "default_turn_ttl")]
    pub ttl_secs: u64,
}

fn default_turn_ttl() -> u64 {
    3600
}

/// Default listen port of the mediasoup WebRtcServer - single source of the `sfu.port`
/// resolution chain (yaml > env MEDIASERVO_SFU_PORT > this value, D-B 10-12): shared by sfu.rs and the common lib.rs env-usage renderer; do not repeat the literal.
pub const DEFAULT_SFU_PORT: u16 = 20000;

/// Default port of the web(caddy) front end - single source of the `web.port`
/// resolution chain (yaml > env MEDIASERVO_WEB_PORT > this value) (T6b, same pattern as DEFAULT_SFU_PORT):
/// shared by templates.rs init rendering and start/doctor Caddyfile drift detection; do not repeat the literal.
pub const DEFAULT_WEB_PORT: u16 = 8080;

/// Default port of the weaknet-serve panel - single source of the `sfu.weaknet_port` chain (T6b).
/// Cross anchor (zero-new-dependency discipline): the weaknet crate does not depend on common, so the
/// port segment of the `DEFAULT_LISTEN` string literal in crates/mediaservo-weaknet/src/server.rs and this value
/// are **hand-synced** - the cluster startup chain always passes an explicit --listen; the two literals only matter when serve is started by hand.
pub const WEAKNET_SERVE_PORT: u16 = 9810;

/// SFU (mediasoup WebRtcServer) config.
///
/// Hand-written Default (do not revert to derive): an `Option<u16>` field is fine with derive(Default),
/// but the historical lesson is that deriving u16 numeric fields yields 0; hand-writing keeps it centralized,
/// pinned by the test `default_impl_matches_serde_absent`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct SfuConfig {
    /// Announced outbound addresses (reachable IPs across NICs/networks, e.g. `["192.168.2.127", "10.144.0.3"]`).
    /// Priority: env `MEDIASERVO_SFU_ANNOUNCED_IP` > this field > auto-detection (public IP).
    /// mediasoup requires an announced address when binding 0.0.0.0 (PIT-44/58/138 - in-container detection is unreachable).
    #[serde(default)]
    pub announced_ips: Vec<String>,
    /// Listen port of the mediasoup WebRtcServer. None = env `MEDIASERVO_SFU_PORT` fallback -> 20000.
    #[serde(default)]
    pub port: Option<u16>,
    /// weaknet-serve panel port. None = 9810 (`WEAKNET_SERVE_PORT`). Only the port number changes; always loopback.
    #[serde(default)]
    pub weaknet_port: Option<u16>,
}

#[allow(clippy::derivable_impls)] // do not revert to derive - see the struct doc "hand-written Default" decision + pinned test
impl Default for SfuConfig {
    fn default() -> Self {
        Self { announced_ips: Vec::new(), port: None, weaknet_port: None }
    }
}

/// On-demand publishing reconciliation config (`demand:` section of server.yaml).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemandConfig {
    /// Grace period before stopping media after the last consumer leaves (0 = stop immediately), 0..=60000 ms.
    #[serde(default = "default_demand_grace_ms")]
    pub grace_ms: u64,
    /// Initial retry backoff while a sink exists, 50..=5000 ms.
    #[serde(default = "default_demand_retry_initial_ms")]
    pub retry_initial_ms: u64,
    /// Maximum retry backoff, 100..=30000 ms, must be >= retry_initial_ms.
    #[serde(default = "default_demand_retry_max_ms")]
    pub retry_max_ms: u64,
}

fn default_demand_grace_ms() -> u64 {
    3000
}
fn default_demand_retry_initial_ms() -> u64 {
    250
}
fn default_demand_retry_max_ms() -> u64 {
    2000
}

impl Default for DemandConfig {
    fn default() -> Self {
        Self {
            grace_ms: default_demand_grace_ms(),
            retry_initial_ms: default_demand_retry_initial_ms(),
            retry_max_ms: default_demand_retry_max_ms(),
        }
    }
}

impl DemandConfig {
    /// Validate bounds and cross-field constraints; returns a startup diagnostic on failure.
    pub fn validate(&self) -> Result<(), String> {
        if self.grace_ms > 60_000 {
            return Err(format!(
                "demand.grace_ms={} out of range (allowed 0..=60000)",
                self.grace_ms
            ));
        }
        if !(50..=5000).contains(&self.retry_initial_ms) {
            return Err(format!(
                "demand.retry_initial_ms={} out of range (allowed 50..=5000)",
                self.retry_initial_ms
            ));
        }
        if !(100..=30_000).contains(&self.retry_max_ms) {
            return Err(format!(
                "demand.retry_max_ms={} out of range (allowed 100..=30000)",
                self.retry_max_ms
            ));
        }
        if self.retry_max_ms < self.retry_initial_ms {
            return Err(format!(
                "demand.retry_max_ms={} must be >= demand.retry_initial_ms={}",
                self.retry_max_ms, self.retry_initial_ms
            ));
        }
        Ok(())
    }
}

/// Web static layer (caddy) config - the `web:` section of server.yaml (single source of the init-rendered Caddyfile).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebConfig {
    /// Public Caddy port. None = env `MEDIASERVO_WEB_PORT` fallback -> 8080.
    /// Option rather than a defaulted value: distinguishes "user wrote 8080" from "serde filled 8080", keeping the env fallback semantics alive.
    #[serde(default)]
    pub port: Option<u16>,
    /// Static site root. None = instance `web/` directory. Relative paths resolve against the instance root.
    #[serde(default)]
    pub static_root: Option<String>,
}

#[allow(clippy::derivable_impls)] // same as SfuConfig - hand-written Default by project decision
impl Default for WebConfig {
    fn default() -> Self {
        Self { port: None, static_root: None }
    }
}

/// Config for mediaservo-client (pull + decode + control — cockpit/operator side).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteConfig {
    /// Config schema version.
    #[serde(default = "default_version")]
    pub version: u8,

    /// Server address.
    pub server: ServerAddress,

    /// PSK for signaling auth.
    pub psk: Option<String>,

    /// Room configuration.
    #[serde(default)]
    pub room: RoomConfig,

    /// Render window configuration (platform-specific, optional).
    pub render: Option<RenderConfig>,
}

// --- Sub-types ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerAddress {
    /// WebSocket signaling URL (e.g., "ws://192.168.1.1:9800/ws").
    pub signaling_url: String,

    /// ICE server addresses (STUN/TURN URIs, optional).
    #[serde(default)]
    pub ice_servers: Vec<String>,
}

/// Room configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomConfig {
    /// Room ID (default: "default").
    #[serde(default = "default_room_id")]
    pub id: String,
}

impl Default for RoomConfig {
    fn default() -> Self {
        Self { id: default_room_id() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListenConfig {
    /// Bind host.
    #[serde(default = "default_host")]
    pub host: String,

    /// HTTP/WS port.
    #[serde(default = "default_port")]
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureConfig {
    /// Capture source type: "screen", "camera", or "test_pattern".
    pub source: String,

    /// Resolution in format "WIDTHxHEIGHT" (e.g., "1280x720").
    #[serde(default = "default_resolution")]
    pub resolution: String,

    /// Frame rate.
    #[serde(default = "default_framerate")]
    pub framerate: u32,

    /// Device path (e.g., /dev/video0 for V4L2). Optional.
    pub device: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncoderConfig {
    /// Encoder backend: "nvenc", "videotoolbox", "vaapi", or "software".
    #[serde(default = "default_encoder")]
    pub backend: String,

    /// Target bitrate in kbps - only affects the GStreamer capture/encode pipeline (pipeline.rs);
    /// the SFU main path (test_pattern -> WebRtcTrackSink -> libwebrtc encoder) does not run GStreamer encoding,
    /// so it has zero effect on the WebRTC encoder - use min/max_bitrate_kbps to control WebRTC encode bitrate.
    #[serde(default = "default_bitrate")]
    pub bitrate_kbps: u32,

    /// Keyframe interval in **seconds** (PIT-76: periodic request_key_frame trigger;
    /// semantics changed from GOP frame count to seconds; 0 treated as 1 as a guard).
    #[serde(default = "default_gop")]
    pub keyframe_interval: u32,

    /// Encode codec preference (v2, encoder-backend-codec-config): "auto"/"vp8"/"h264"/"vp9"/"av1".
    /// auto = router decides (current state); explicit value = only the target codec is declared when building the remote offer
    /// (libwebrtc actual encode = negotiated intersection = offer codec, the three agree).
    #[serde(default = "default_codec")]
    pub codec: String,
    /// Max bitrate (kbps) - v2 (encoder-bitrate): libwebrtc hard ceiling, None = unlimited
    pub max_bitrate_kbps: Option<u32>,
    /// Min bitrate (kbps) - v2 (encoder-bitrate): best-effort floor on constrained links, None = unlimited
    pub min_bitrate_kbps: Option<u32>,
}

impl EncoderConfig {
    /// Bitrate range validation (encoder-bitrate): when both are set, 0 < min < max is required,
    /// otherwise libwebrtc disables both (video_stream_encoder.cc:444 min>=max -> neither is applied).
    pub fn validate_bitrate(&self) -> Result<(), String> {
        if let (Some(min), Some(max)) = (self.min_bitrate_kbps, self.max_bitrate_kbps) {
            if min == 0 {
                return Err("encoder.min_bitrate_kbps must be > 0".into());
            }
            if min >= max {
                return Err(format!(
                    "encoder.min_bitrate_kbps({min}) must be < max_bitrate_kbps({max}), otherwise libwebrtc disables both"
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebRtcPushConfig {
    /// ICE connection timeout in seconds.
    #[serde(default = "default_ice_timeout")]
    pub ice_timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderConfig {
    /// Render backend: "auto" (platform default) or explicit like "gtk", "metal", etc.
    #[serde(default = "default_render_backend")]
    pub backend: String,
}
/// TLS configuration for native rustls.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TlsConfig {
    /// Path to PEM-encoded certificate chain file.
    pub cert_path: String,

    /// Path to PEM-encoded private key file.
    pub key_path: String,
}

// --- Defaults ---

fn default_version() -> u8 {
    1
}
fn default_host() -> String {
    "0.0.0.0".into()
}
fn default_port() -> u16 {
    9800
}
fn default_resolution() -> String {
    "1280x720".into()
}
fn default_framerate() -> u32 {
    30
}
fn default_encoder() -> String {
    "auto".into()
}
fn default_bitrate() -> u32 {
    2000
}
fn default_codec() -> String {
    "auto".to_string()
}
fn default_gop() -> u32 {
    // PIT-76: semantics changed from frames to seconds (periodic keyframe trigger interval)
    2
}
fn default_room_capacity() -> usize {
    10
}
#[allow(dead_code)]
fn default_rate_limit() -> u32 {
    100
}
fn default_ws_max_message_size() -> usize {
    65536
}
fn default_api_token_ttl() -> u64 {
    3600
}

fn default_consumer_limit_per_stream() -> usize {
    50
}
fn default_room_id() -> String {
    "default".to_string()
}
fn default_ice_timeout() -> u64 {
    30
}
fn default_render_backend() -> String {
    "auto".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_config_roundtrip() {
        let yaml = r#"
server:
  signaling_url: "ws://server:9800/ws"
  ice_servers: ["stun:stun.example.com:3478"]
capture:
  source: "camera"
  resolution: "1920x1080"
  framerate: 60
  device: "/dev/video0"
encoder:
  backend: "nvenc"
  bitrate_kbps: 4000
  keyframe_interval: 2
psk: "secret123"
webrtc:
  ice_timeout_secs: 45
"#;
        let parsed: HostConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(parsed.version, 1);
        assert_eq!(parsed.server.signaling_url, "ws://server:9800/ws");
        assert_eq!(parsed.server.ice_servers, vec!["stun:stun.example.com:3478"]);
        assert_eq!(parsed.capture.source, "camera");
        assert_eq!(parsed.capture.resolution, "1920x1080");
        assert_eq!(parsed.capture.framerate, 60);
        assert_eq!(parsed.capture.device.as_deref(), Some("/dev/video0"));
        assert_eq!(parsed.encoder.backend, "nvenc");
        assert_eq!(parsed.encoder.bitrate_kbps, 4000);
        assert_eq!(parsed.encoder.keyframe_interval, 2); // PIT-76: seconds
        assert_eq!(parsed.psk.as_deref(), Some("secret123"));
        assert_eq!(parsed.webrtc.as_ref().unwrap().ice_timeout_secs, 45);

        // serialize → parse round-trip
        let re_serialized = serde_yaml::to_string(&parsed).unwrap();
        let re_parsed: HostConfig = serde_yaml::from_str(&re_serialized).unwrap();
        assert_eq!(re_parsed.server.signaling_url, parsed.server.signaling_url);
        assert_eq!(re_parsed.capture.framerate, parsed.capture.framerate);
    }

    #[test]
    fn server_config_roundtrip() {
        let yaml = r#"
listen:
  host: "127.0.0.1"
  port: 8080
room_capacity: 50
rate_limit: 200
psk: "server-psk"
jwt_secret: "jwt-secret-256bit-min"
"#;
        let parsed: ServerConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(parsed.version, 1);
        assert_eq!(parsed.listen.host, "127.0.0.1");
        assert_eq!(parsed.listen.port, 8080);
        assert_eq!(parsed.room_capacity, 50);
        assert_eq!(parsed.rate_limit, 200);
        assert_eq!(parsed.psk.as_deref(), Some("server-psk"));
        assert_eq!(parsed.jwt_secret.as_deref(), Some("jwt-secret-256bit-min"));
        // PIT-160 root fix: dev-exemption fields default false (production-safe);
        // absent keys parse clean on old configs (additive, serde default).
        assert!(!parsed.allow_dev_credentials);
        assert!(!parsed.allow_dev_enroll);

        let re_serialized = serde_yaml::to_string(&parsed).unwrap();
        let re_parsed: ServerConfig = serde_yaml::from_str(&re_serialized).unwrap();
        assert_eq!(re_parsed.listen.port, parsed.listen.port);
        assert_eq!(re_parsed.room_capacity, parsed.room_capacity);
    }

    #[test]
    fn resolve_allow_dev_enroll_aliases() {
        let none = |_: &str| None;
        let new = |k: &str| (k == "MEDIASERVO_ALLOW_DEV_ENROLL").then(|| "1".to_string());
        let old = |k: &str| (k == "ALLOW_DEV_ENROLL").then(|| "1".to_string());
        assert_eq!(resolve_allow_dev_enroll(false, none), (false, false));
        assert_eq!(resolve_allow_dev_enroll(true, none), (true, false));
        assert_eq!(resolve_allow_dev_enroll(false, new), (true, false));
        // Legacy alias still enables AND reports legacy=true so the caller warns.
        assert_eq!(resolve_allow_dev_enroll(false, old), (true, true));
        // Config short-circuits — no legacy WARN when config is already on.
        assert_eq!(resolve_allow_dev_enroll(true, old), (true, false));
    }

    #[test]
    fn server_config_dev_exemption_fields() {
        // config-first form of MEDIASERVO_ALLOW_DEV_CREDENTIALS / MEDIASERVO_ALLOW_DEV_ENROLL envs —
        // survives tree rebuilds (etc/ never overwritten by deploy), env still overrides.
        let yaml = r#"
listen:
  host: "127.0.0.1"
  port: 9800
allow_dev_credentials: true
allow_dev_enroll: true
"#;
        let parsed: ServerConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(parsed.allow_dev_credentials);
        assert!(parsed.allow_dev_enroll);

        let re_serialized = serde_yaml::to_string(&parsed).unwrap();
        let re_parsed: ServerConfig = serde_yaml::from_str(&re_serialized).unwrap();
        assert!(re_parsed.allow_dev_credentials && re_parsed.allow_dev_enroll);
    }

    #[test]
    fn remote_config_roundtrip() {
        let yaml = r#"
server:
  signaling_url: "ws://remote:9800/ws"
psk: "remote-psk"
render:
  backend: "metal"
"#;
        let parsed: RemoteConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(parsed.version, 1);
        assert_eq!(parsed.server.signaling_url, "ws://remote:9800/ws");
        assert_eq!(parsed.psk.as_deref(), Some("remote-psk"));
        assert_eq!(parsed.render.as_ref().unwrap().backend, "metal");

        let re_serialized = serde_yaml::to_string(&parsed).unwrap();
        let re_parsed: RemoteConfig = serde_yaml::from_str(&re_serialized).unwrap();
        assert_eq!(re_parsed.server.signaling_url, parsed.server.signaling_url);
    }

    #[test]
    fn version_default() {
        let yaml = r#"
server:
  signaling_url: "ws://host:9800/ws"
capture:
  source: "screen"
encoder:
  backend: "auto"
"#;
        let parsed: HostConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(parsed.version, 1);
    }

    #[test]
    fn optional_psk_field() {
        let with_psk = r#"
server:
  signaling_url: "ws://host:9800/ws"
capture:
  source: "screen"
encoder:
  backend: "auto"
psk: "my-psk"
"#;
        let parsed: HostConfig = serde_yaml::from_str(with_psk).unwrap();
        assert_eq!(parsed.psk.as_deref(), Some("my-psk"));

        let without_psk = r#"
server:
  signaling_url: "ws://host:9800/ws"
capture:
  source: "screen"
encoder:
  backend: "auto"
"#;
        let parsed: HostConfig = serde_yaml::from_str(without_psk).unwrap();
        assert_eq!(parsed.psk, None);
    }

    #[test]
    fn capture_config_defaults() {
        let yaml = r#"
source: "test_pattern"
"#;
        let parsed: CaptureConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(parsed.source, "test_pattern");
        assert_eq!(parsed.resolution, "1280x720");
        assert_eq!(parsed.framerate, 30);
        assert_eq!(parsed.device, None);
    }

    #[test]
    fn encoder_config_defaults() {
        let yaml = r#"
backend: "software"
"#;
        let parsed: EncoderConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(parsed.backend, "software");
        assert_eq!(parsed.bitrate_kbps, 2000);
        assert_eq!(parsed.keyframe_interval, 2); // PIT-76: seconds
    }

    #[test]
    fn listen_config_defaults() {
        let yaml = r#"
host: "192.168.1.1"
"#;
        let parsed: ListenConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(parsed.host, "192.168.1.1");
        assert_eq!(parsed.port, 9800);
    }

    #[test]
    fn server_config_defaults() {
        let yaml = "listen: {}";
        let parsed: ServerConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(parsed.version, 1);
        assert_eq!(parsed.listen.host, "0.0.0.0");
        assert_eq!(parsed.listen.port, 9800);
        assert_eq!(parsed.room_capacity, 10);
        assert_eq!(parsed.rate_limit, 100);
        assert_eq!(parsed.psk, None);
        assert_eq!(parsed.ws_max_message_size, 65536);
        assert_eq!(parsed.jwt_secret, None);
        assert_eq!(parsed.admin_jwt_secret, None);
        assert!(parsed.tls.is_none());
        assert_eq!(parsed.consumer_limit_per_stream, 50);
    }

    #[test]
    fn server_config_with_tls() {
        let yaml = r#"
listen:
  port: 443
tls:
  cert_path: "/etc/certs/server.crt"
  key_path: "/etc/certs/server.key"
"#;
        let parsed: ServerConfig = serde_yaml::from_str(yaml).unwrap();
        let tls = parsed.tls.unwrap();
        assert_eq!(tls.cert_path, "/etc/certs/server.crt");
        assert_eq!(tls.key_path, "/etc/certs/server.key");
        assert_eq!(tls.key_path, "/etc/certs/server.key");
    }

    #[test]
    fn consumer_limit_default_and_override() {
        // Default
        let yaml = "listen: {}";
        let parsed: ServerConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(parsed.consumer_limit_per_stream, 50);

        // Override
        let yaml = r#"
listen: {}
consumer_limit_per_stream: 100
"#;
        let parsed: ServerConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(parsed.consumer_limit_per_stream, 100);
    }

    #[test]
    fn encoder_bitrate_validate() {
        // default (no min/max) -> Ok
        let cfg = EncoderConfig {
            backend: "auto".into(),
            bitrate_kbps: 2000,
            keyframe_interval: 2,
            codec: "h264".into(),
            max_bitrate_kbps: None,
            min_bitrate_kbps: None,
        };
        assert!(cfg.validate_bitrate().is_ok());

        // only max set -> Ok
        let cfg = EncoderConfig { max_bitrate_kbps: Some(4000), ..cfg.clone() };
        assert!(cfg.validate_bitrate().is_ok());

        // min < max → OK
        let cfg = EncoderConfig {
            min_bitrate_kbps: Some(500),
            max_bitrate_kbps: Some(4000),
            ..cfg.clone()
        };
        assert!(cfg.validate_bitrate().is_ok());

        // min >= max -> Err (guard against double-disabling)
        let cfg = EncoderConfig {
            min_bitrate_kbps: Some(4000),
            max_bitrate_kbps: Some(4000),
            ..cfg.clone()
        };
        assert!(cfg.validate_bitrate().is_err());

        // min == 0 → Err
        let cfg = EncoderConfig {
            min_bitrate_kbps: Some(0),
            max_bitrate_kbps: Some(4000),
            ..cfg.clone()
        };
        assert!(cfg.validate_bitrate().is_err());
    }

    // ---- config-unification P1: web/sfu port keys (additive, zero change to old yaml) ----

    #[test]
    fn server_config_old_yaml_backward_compat() {
        // full pre-1.1 legacy yaml (including the old sfu shape) -> new keys all None = env/default fallback survives
        let yaml = r#"
version: 1
listen: {host: "0.0.0.0", port: 9800}
room_capacity: 50
psk: "old-psk"
jwt_secret: "old-jwt"
admin_jwt_secret: "old-jwt"
rate_limit: 100
consumer_limit_per_stream: 50
devices_file: "devices.yaml"
accounts_file: "accounts.yaml"
sfu:
  announced_ips: ["192.168.2.127"]
"#;
        let cfg: ServerConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(cfg.web.port, None);
        assert_eq!(cfg.web.static_root, None);
        assert_eq!(cfg.sfu.port, None);
        assert_eq!(cfg.sfu.weaknet_port, None);
        assert_eq!(
            cfg.sfu.announced_ips,
            ["192.168.2.127"].iter().map(|s| s.to_string()).collect::<Vec<String>>()
        );
        // roundtrip fully equal
        let re: ServerConfig = serde_yaml::from_str(&serde_yaml::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(re.sfu.weaknet_port, None);
        assert_eq!(re.sfu.port, None);
        assert_eq!(re.web, cfg.web);
    }

    #[test]
    fn web_config_full_partial_absent() {
        // full
        let full: WebConfig = serde_yaml::from_str("{port: 9000, static_root: /var/www}").unwrap();
        assert_eq!(full.port, Some(9000));
        assert_eq!(full.static_root.as_deref(), Some("/var/www"));
        // empty
        let empty: WebConfig = serde_yaml::from_str("{}").unwrap();
        assert_eq!(empty, WebConfig::default());
        // absent -> ServerConfig-level default
        let parsed: ServerConfig = serde_yaml::from_str("listen: {}").unwrap();
        assert_eq!(parsed.web, WebConfig::default());
    }

    #[test]
    fn sfu_config_port_keys() {
        // both port keys parsed together
        let sfu: SfuConfig = serde_yaml::from_str("{port: 21000, weaknet_port: 9811}").unwrap();
        assert_eq!(sfu.port, Some(21000));
        assert_eq!(sfu.weaknet_port, Some(9811));
        // announced_ips present alone -> both ports still None (per-field defaults do not leak)
        let sfu: SfuConfig = serde_yaml::from_str("{announced_ips: [x]}").unwrap();
        assert_eq!(sfu.port, None);
        assert_eq!(sfu.weaknet_port, None);
    }

    #[test]
    fn default_impl_matches_serde_absent() {
        // guard against a future revert to derive(Default) reintroducing the port=0 regression
        let parsed: SfuConfig = serde_yaml::from_str("{}").unwrap();
        assert_eq!(parsed, SfuConfig::default());
        assert_eq!(parsed.port, None);
        assert_eq!(parsed.weaknet_port, None);
        let parsed: WebConfig = serde_yaml::from_str("{}").unwrap();
        assert_eq!(parsed, WebConfig::default());
    }

    #[test]
    fn server_diag_defaults_and_validation() {
        let d = ServerDiagConfig::default();
        assert!(d.validate().is_ok());
        assert_eq!(d.retention_secs, 259200);
        assert_eq!(d.out_dir, "run/diag");
        assert_eq!(d.trigger, TriggerConfig::default());
        let mut bad = d.clone();
        bad.trigger.cpu_threshold_percent = 150.0;
        assert!(bad.validate().unwrap_err().contains("cpu_threshold_percent"));
        let mut bad = d.clone();
        bad.max_rooms_tracked = 0;
        assert!(bad.validate().unwrap_err().contains("max_rooms_tracked"));
    }

    #[test]
    fn server_diag_foxglove_bridge_config_and_channels_parse_strictly() {
        let d = ServerDiagConfig::default();
        assert!(!d.foxglove_bridge.enabled, "server bridge defaults off");
        assert_eq!(d.foxglove_bridge.bind_host, "127.0.0.1");
        assert_eq!(d.foxglove_bridge.port, 8765);
        assert!(!d.foxglove_bridge_channels.include_audit);
        assert!(!d.foxglove_bridge_channels.include_cred);
        assert!(!d.foxglove_bridge_channels.include_room_replay);

        let parsed: ServerDiagConfig = serde_yaml::from_str(
            "foxglove_bridge:\n  enabled: true\n  bind_host: \"::1\"\n  port: 9000\nfoxglove_bridge_channels:\n  include_audit: true\n  include_cred: false\n  include_room_replay: true\n",
        )
        .unwrap();
        assert!(parsed.foxglove_bridge.enabled);
        assert_eq!(parsed.foxglove_bridge.socket_addr().unwrap().to_string(), "[::1]:9000");
        assert!(parsed.foxglove_bridge_channels.include_audit);
        assert!(!parsed.foxglove_bridge_channels.include_cred);
        assert!(parsed.foxglove_bridge_channels.include_room_replay);

        let unknown_channels: Result<ServerDiagConfig, _> =
            serde_yaml::from_str("foxglove_bridge_channels:\n  bogus: true\n");
        let e = unknown_channels.expect_err("unknown channel key must fail");
        assert!(e.to_string().contains("bogus"), "error names unknown key: {e}");

        let unknown_bridge: Result<ServerDiagConfig, _> =
            serde_yaml::from_str("foxglove_bridge:\n  bogus: 1\n");
        let e = unknown_bridge.expect_err("unknown bridge key must fail");
        assert!(e.to_string().contains("bogus"), "error names unknown key: {e}");

        let mut bad_port = parsed.clone();
        bad_port.foxglove_bridge.port = 0;
        assert!(bad_port.validate().unwrap_err().contains("port"));
        let mut bad_host = parsed;
        bad_host.foxglove_bridge.bind_host = "localhost".into();
        assert!(bad_host.validate().unwrap_err().contains("bind_host"));
    }

    #[test]
    fn server_config_default_serializes_all_fields_including_diag() {
        let v = serde_yaml::to_value(ServerConfig::default()).unwrap();
        let map = v.as_mapping().unwrap();
        for key in ["diag", "allow_dev_credentials", "allow_dev_enroll", "turn"] {
            assert!(map.contains_key(serde_yaml::Value::String(key.to_string())), "missing {key}");
        }
        let absent: ServerConfig = serde_yaml::from_str("listen: {}\n").unwrap();
        assert!(absent.diag.is_none(), "missing diag section = disabled");
        let explicit: ServerConfig = serde_yaml::from_str("listen: {}\ndiag: {}\n").unwrap();
        assert!(explicit.diag.unwrap().enabled);
    }
}
