//! Lifecycle templates and pure render functions (frontend-process-split T16 -- single template source M4).
//!
//! **Integration point (follow-up, for the orchestrator)**: the etc/ seeding section of
//! `mediaservo.sh::_ms_build_server` (bash-owned since SR6 batch-beta-2; derived from
//! `config/server.docker.yaml` + copying `config/{accounts,devices}.yaml`) should delegate to
//! `mediaservo-server init <out/server>` (or share this module's constants), eliminating the
//! second copy of template drift. Until delegation lands, this module and the server runtime
//! templates anchor the same schema via comments.
//!
//! This module has **zero process side effects** (no spawn, no state read beyond env); all pure functions are deterministically unit-testable.

use mediaservo_common::path_safe;
use std::path::Path;

use sha2::{Digest, Sha256};
use uuid::Uuid;

use mediaservo_common::brand;

pub use mediaservo_server::app_logs::{
    WEAKNET_APP, discover_server_diag_bin, discover_weaknet_bin, server_diag_product,
    server_product, server_web_app,
};

/// Cluster apps — single registry consumed by status rows, logs targets, oxfile
/// detection, `--no-web` allowlist and post-apply expected sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKind {
    Server,
    Web,
    Weaknet,
    Diag,
}

impl AppKind {
    pub const ALL: [AppKind; 4] = [Self::Server, Self::Web, Self::Weaknet, Self::Diag];

    pub fn name(self) -> String {
        match self {
            Self::Server => server_product(),
            Self::Web => server_web_app(),
            Self::Weaknet => WEAKNET_APP.to_string(),
            Self::Diag => server_diag_product(),
        }
    }

    pub fn log_key(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Web => "web",
            Self::Weaknet => "weaknet",
            Self::Diag => "diag",
        }
    }

    pub fn from_log_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.log_key() == key)
    }
}

/// Apps expected to run for a cluster shape (order = render order); `--no-web`
/// drops only Web.
pub fn expected_apps(no_web: bool, has_wnet: bool, has_diag: bool) -> Vec<String> {
    let mut kinds = vec![AppKind::Server];
    if !no_web {
        kinds.push(AppKind::Web);
    }
    if has_wnet {
        kinds.push(AppKind::Weaknet);
    }
    if has_diag {
        kinds.push(AppKind::Diag);
    }
    kinds.iter().map(|k| k.name()).collect()
}

/// Whether rendered oxfile text contains the entry for `kind`.
pub fn oxfile_has_app(text: &str, kind: AppKind) -> bool {
    text.contains(&format!("name = \"{}\"", kind.name()))
}

/// Port default constants are single-sourced from mediaservo-common::config (T6b 2, same pattern as DEFAULT_SFU_PORT) --
/// the re-export keeps the templates:: path; mod.rs/inspect.rs imports unchanged.
/// For the weaknet DEFAULT_LISTEN hand-copy sync note, see the constant comment on the common side.
pub use mediaservo_common::config::{DEFAULT_WEB_PORT, WEAKNET_SERVE_PORT};

/// Read-order resolution pure function (config-unification P1): yaml (explicit config) > env (fallback) > default (last).
/// None = not configured, the next layer takes effect. Callers read env (this function never touches the process env -- testability).
pub fn resolve_port(yaml: Option<u16>, env: Option<u16>, default: u16) -> u16 {
    yaml.or(env).unwrap_or(default)
}

/// The weaknet serve listen render literal (always loopback -- the D5-2 invariant: IP always 127.0.0.1,
/// port configurable = server.yaml `sfu.weaknet_port`, None defaults to 9810. Semantics in the render_oxfile comment).
pub fn weaknet_listen(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

/// oxfile text -> weaknet serve listen port (the `serve --listen 127.0.0.1:NNNN` line;
/// a pure function isomorphic to parse_web_port -- the start probe and the render share a source; on drift the product wins).
pub fn parse_weaknet_port(oxfile: &str) -> Option<u16> {
    oxfile.lines().find_map(|l| {
        let t = l.trim();
        let rest = t.split("--listen").nth(1)?;
        let rest = rest.trim();
        let rest = rest.strip_prefix("\\\"").or_else(|| rest.strip_prefix('"')).unwrap_or(rest);
        let rest = rest.strip_prefix("127.0.0.1:")?;
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        (!digits.is_empty()).then(|| digits.parse().ok()).flatten()
    })
}

/// oxfile [defaults].namespace (the status/stop filter anchor).
pub fn server_namespace() -> String {
    server_product()
}

/// Instance daemon port derivation base -- host uses 18000..18399 (API +1000 = 19000..19399);
/// server uses the 18500 base to avoid same-machine host instances (API 19500..19899). Derivation rule same source as host
/// (path byte sum % 400, stable across processes -- C32 instance isolation).
pub const DAEMON_PORT_BASE: u32 = 18500;

pub fn instance_daemon_port(home: &Path) -> u16 {
    let sum: u32 = home.to_string_lossy().bytes().map(u32::from).sum();
    DAEMON_PORT_BASE as u16 + (sum % 400) as u16
}

// -- Templates ------------------------------------------------------------------

/// server.yaml instance template (PIT-160: init writes only when missing, never overwrites).
/// Credential placeholders are rendered once at init; rotation goes through the admin API (C33/C35 hot effect).
pub const SERVER_YAML_TEMPLATE: &str = r#"version: 1
# MSRTC server instance config (generated by mediaservo-server init -- never overwritten if present, PIT-160)
# D-2=B: host-agent connects directly to 9800 /ws; keep 0.0.0.0;
#   the "full convergence A" move (Caddy-only entry) requires the admin API to provision the url + a protocol_version handshake -> change to "127.0.0.1".
listen:
  host: "0.0.0.0"
  port: 9800
room_capacity: 50
rate_limit: 100
consumer_limit_per_stream: 50

# WS single-message byte cap (max signaling frame size). Default 65536 = 64KB. Takes effect on restart
# (read into SignalingServer::new when main.rs builds the server; no admin hot-update path).
# ws_max_message_size: 65536

# -- Auth credentials (init bootstrap, file 0600; this file holds secrets, keep it out of VCS) --
# jwt and admin_jwt sharing a value = account token verification pairing (the main.rs fail-fast gate).
jwt_secret: "__JWT__"
admin_jwt_secret: "__JWT__"

# Auth hardening knobs (M1; defaults in code):
# auth:
#   session_ttl_secs: 3600          # local browser/SDK session lifetime
#   oidc_session_ttl_secs: 900      # OIDC local session lifetime
#   legacy_query_token_compat: false
#   allow_insecure_http: false
#   trusted_proxies: []
#   allowed_origins: []
# JWT keyed signing set (current first; old keys retained >= longest TTL+600s):
# jwt_signing_keys:
#   - kid: "k1"
#     secret: "<at least 32 bytes>"

# TLS (optional) -- when configured the server listens with WSS/HTTPS (main.rs:363 bind_rustls).
# Default = the whole section absent = pure HTTP/WS. Effective on restart (read at startup, no hot updates). No serde defaults on sub-keys; once tls is enabled
# both files are required and a missing file fails at startup:
#   cert_path  required  PEM certificate chain path
#   key_path   required  PEM private key path
# tls:
#   cert_path: "/etc/certs/server.crt"
#   key_path: "/etc/certs/server.key"

# Device auth v2 stable audience (defaults to listen host:port; change only with fleet plan):
# server_audience: "mediaservo"

# Registry relative paths resolve relative to this file's directory (main.rs resolve_path).
# Management plane: /api/admin/devices* /api/admin/accounts* hot effect (C33); manual edits + restart forbidden.
devices_file: "devices.yaml"
accounts_file: "accounts.yaml"

# API-key credential path without accounts (accountless-client-auth T1, the source exchanged via POST /api/auth/exchange for a short JWT).
# Default = api_keys.yaml next to this file; missing file = empty registry (exchange always 401; account/PSK/device paths unaffected).
# Effective: the path on restart (main.rs loads it when building the server); table content hot via /api/admin API-key endpoints (C33 discipline).
# api_keys_file: "api_keys.yaml"
# exchange-issued JWT lifetime in seconds. Default 43200 = 12h (aligned with account login TTL; revocation granularity = issued JWTs die naturally at exp, F10).
# Effective: restart (main.rs reads into state.api_token_ttl_secs).
# api_token_ttl_secs: 3600

# SFU advertised address (mediasoup on 0.0.0.0 requires announced -- PIT-44/58/138; C38 triage layer 1).
# Unset = auto-detect the outbound IP (bare metal may omit the whole sfu section); in-container detection unreachable = must configure (PIT-44/58/138).
# Priority: env MEDIASERVO_SFU_ANNOUNCED_IP (comma-separated multi-IP) > here > auto-detect.
# sfu:
#   announced_ips:
#     - "192.168.0.10"

# Web static layer (caddy) -- default 8080 / instance web/; env MEDIASERVO_WEB_PORT fallback (yaml config wins, same shape as C35).
# Effective: one-shot at render time -- after changing the port, delete etc/Caddyfile and re-init (the Caddyfile is a render product and is not auto-regenerated from yaml).
# web:
#   port: 8080              # default 8080 (env MEDIASERVO_WEB_PORT fallback)
#   static_root: "/abs/web"

# SFU/weaknet ports -- default 20000 / 9810 (env MEDIASERVO_SFU_PORT falls back to sfu.port).
# sfu:
#   port: 20000
#   weaknet_port: 9811

# Dev-only exemptions (config-first; env override wins; DEV TREES ONLY).
# allow_dev_credentials: true

# TURN short-term credentials (coturn use-auth-secret); empty secret = disabled.
# turn:
#   secret: ""
#   uris: ""
#   ttl_secs: 3600

# On-demand publishing reconciliation (v5; optional, defaults shown).
# Unknown keys in this section are rejected at startup (deny_unknown_fields).
# grace_ms:        default 3000, range 0..=60000 -- 0 = stop media immediately after last consumer leaves.
# retry_initial_ms: default 250, range 50..=5000 -- initial retry backoff while a consumer exists.
# retry_max_ms:    default 2000, range 100..=30000 -- capped retry backoff; must be >= retry_initial_ms.
# demand:
#   grace_ms: 3000
#   retry_initial_ms: 250
#   retry_max_ms: 2000

# Server diagnostic black-box (Phase S). Absent in an existing server.yaml =
# disabled (file is never rewritten by deploy/init); new installs get this
# enabled default. Static fields here apply on restart; runtime tuning lives
# under diag.runtime in this file and hot-reloads without restart.
diag:
  enabled: true
  out_dir: "run/diag"
  slice_duration_secs: 60
  slice_size_bytes: 268435456
  quota_bytes: 4294967296
  floor_bytes: 2147483648
  retention_secs: 259200
  lock_budget_bytes: 1073741824
  max_rooms_tracked: 256
  ring_window_secs: 60
  trigger:
    pre_window_secs: 120
    post_window_secs: 120
    cpu_threshold_percent: 90.0
    threshold_secs: 10
    anomaly_ratio_threshold: 2.0
    anomaly_sustain_secs: 10
  # Optional live Foxglove WebSocket bridge (default off; no auth/TLS --
  # enable only on trusted networks; bind_host must be numeric IPv4/IPv6).
  # For remote agent reads keep loopback and use an SSH tunnel; never expose.
  foxglove_bridge:
    enabled: false
    bind_host: 127.0.0.1
    port: 8765
  # Explicit opt-in for sensitive/dynamic server channels (default all false).
  foxglove_bridge_channels:
    include_audit: false
    include_cred: false
    include_room_replay: false
  runtime:
    log_level: info
    log_debug_ttl: 300
    sample_interval_secs: 1
    janitor_max_bytes: 1048576
    janitor_max_generations: 3
    janitor_period_secs: 5
    # periodic fsync: default 1s; 0=off; legal 0..=3600; next slice
    fsync_interval_secs: 1
"#;

/// devices.yaml empty-registry template (prod-safe -- no placeholder devices; registration goes through the admin API, C33).
pub const DEVICES_TEMPLATE: &str = r#"# MSRTC G2 device registry (generated by mediaservo-server init -- never overwritten if present, PIT-160)
# Register/revoke/reset: Admin Dashboard /devices or POST /api/admin/devices* (hot effect, C33).
# Manual format: devices: {<device_id>: {public_key: "ed25519:<base64>", status: approved|awaiting|revoked}}
#   Registration: admin API /devices or a pre-bound enrollment token on first join.
devices: {}
"#;

/// accounts.yaml empty account table template (prod-safe -- no dev placeholders, aligned with entrypoint 3 semantics).
pub const ACCOUNTS_TEMPLATE: &str = r#"# MSRTC cockpit account registry (generated by mediaservo-server init -- never overwritten if present, PIT-160)
# Create accounts/roles: Admin Dashboard /accounts or POST /api/admin/accounts* (hot effect, C33),
# or `mediaservo-server admin bootstrap` for the first admin.
# Manual format: accounts: {<user>: {password_hash: "$argon2id$...", role: <admin|dispatcher|operator|viewer>, vehicles: []}}
# Optional break_glass: true marks a dedicated emergency admin (CLI-managed; never set through the web API).
accounts: {}
"#;

/// oidc.yaml.example -- documented OIDC template (M4). Copied/edited to etc/oidc.yaml to enable OIDC;
/// its presence switches the server to OIDC mode (local password login disabled except break-glass).
pub const OIDC_TEMPLATE: &str = r#"# MSRTC platform OIDC config template (M4) -- copy to etc/oidc.yaml to enable OIDC mode.
# etc/oidc.yaml is the ONLY authoritative location: auth.oidc in server.yaml is a startup conflict.
# Dev reference: docker/keycloak/README.md + scripts/e2e-oidc-dev.sh.
schema_version: 1
provider_id: "keycloak-dev"
issuer: "http://127.0.0.1:8080/realms/msrtc"
client_id: "mediaservo-backend"
# Exactly one client-secret source: env var name or 0600 regular file (symlink refused).
client_secret_env: "MEDIASERVO_OIDC_CLIENT_SECRET"
redirect_uri: "http://127.0.0.1:9801/api/auth/oidc/callback"
post_logout_redirect_uris: ["http://127.0.0.1:9801/admin/login"]
scopes: ["openid", "profile"]
clock_skew_secs: 60
# Explicit dev-only opt-in for loopback http issuers/endpoints; production must be https.
allow_insecure_loopback_http: true
access_token:
  format: "jwt"
  expected_audience: "mediaservo-api"
  allowed_algs: ["RS256", "ES256"]
jwks_cache:
  ttl_secs: 300
  max_stale_secs: 3600
  min_refresh_interval_secs: 30
  timeout_secs: 5
  max_bytes: 262144
claims_mapping:
  roles:
    - claim: "ms_roles"
      kind: array
    - claim: "realm_access.roles"
      kind: array
      ignore_values: ["offline_access", "uma_authorization", "default-roles-msrtc"]
  role_values:
    "ms-viewer": "viewer"
    "ms-operator": "operator"
    "ms-admin": "admin"
    "ms-dispatcher": "dispatcher"
  device_scope:
    claim: "ms_device_scope"
    kind: array
    optional: true
    item_pattern: "^[A-Za-z0-9._:-]{1,64}$"
backchannel_logout:
  supported: true
  uri: "/api/auth/backchannel-logout"
"#;

/// web-layer Caddyfile template (same source as deploy/caddy/Caddyfile.native, T4 output).
/// Placeholders are rendered to concrete values at init (the caddy started by oxmgr does not inherit CLI env, so env placeholders must go).
pub const CADDYFILE_TEMPLATE: &str = r#"# MSRTC server instance web layer (generated by mediaservo-server init -- never overwritten if present, PIT-160)
# Static __WEB_ROOT__ + API/WS/probe reverse proxy __BACKEND__ (D-2=B: this proxy serves the browser only; host direct-connect on 9800 unchanged)
# flush_interval -1 = WS long connections are not cut (the T11 gate); SPA fallback + cache headers (T4)
__WEB_ADDR__ {
	@api path /api/* /ws /health /ready /stats /metrics
	handle @api {
		reverse_proxy __BACKEND__ {
			flush_interval -1
		}
	}
	# weaknet panel reverse proxy (D3.1 live-tested shape, Caddy 2.9.1 -- handle_path because `uri replace_prefix` does not exist).
	# Upstream = the __WEAKNET_BACKEND__ render literal (generated form must not eat env [w batch2 F3 2]: the caddy started by oxmgr does not inherit
	# CLI env, so {$VAR} placeholders would be taken as host-name literals). The header_up Host rewrite = the serve Host allowlist pass
	# (the sF1 BLOCKER fix; rebinding defense shifts to the token gate). A bare /weaknet goes through the @wnroot redir preserving the query [wW4].
	@wnroot path /weaknet
	redir @wnroot "/weaknet/?{query}" 308
	handle_path /weaknet/* {
		header Cache-Control "no-store"
		reverse_proxy __WEAKNET_BACKEND__ {
			header_up Host {upstream_hostport}
			flush_interval -1
		}
	}
	# voice app disk SPA (P3-3 posture; container-build-rework B3.2): the
	# non-embedded binary registers no /voice rust-embed route, so the web
	# layer serves the dist from <web root>/voice on disk.
	@voiceroot path /voice
	redir @voiceroot "/voice/?{query}" 308
	handle_path /voice/* {
		root * __WEB_ROOT__/voice
		try_files {path} /index.html
		encode zstd gzip
		file_server
	}
	# monitor app disk SPA (admin-prototype-restyle P3④, D10=B): same-origin
	# /monitor serves the dist from <web root>/monitor (shared JWT/login state).
	@monitorroot path /monitor
	redir @monitorroot "/monitor/?{query}" 308
	handle_path /monitor/* {
		root * __WEB_ROOT__/monitor
		try_files {path} /index.html
		encode zstd gzip
		file_server
	}
	handle {
		root * __WEB_ROOT__
		try_files {path} /index.html
		encode zstd gzip
		file_server
	}
	header {
		X-Content-Type-Options "nosniff"
		X-Frame-Options "DENY"
		Referrer-Policy "strict-origin-when-cross-origin"
	}
	@page path / /index.html
	header @page Cache-Control "no-cache"
	@assets path /assets/*
	header @assets Cache-Control "public, max-age=31536000, immutable"
}
"#;

/// oxfile static template (2~3 processes -- web/weaknet optional, no translation layer, design.md "revised").
/// No watch: a server.yaml change = manual restart (hot-effect items go through the admin API C33 -- psk rotation rewrites
/// server.yaml, and a watch would trigger a restart storm; deliberately omitted here).
pub fn render_oxfile(
    dir_abs: &Path,
    server_bin: &Path,
    caddy_cmd: &str,
    server_env: &[(String, String)],
    weaknet_port: u16,
) -> Result<String, String> {
    // host-path-space-safety ruling 4/5/7: every path that lands in the oxfile passes the single gate
    // (UTF-8, no control characters) and every argv value is quoted — an unquoted path with a space
    // reached OxMgr as two arguments and the app could not start.
    let t = path_safe::toml_string;
    let dir = path_safe::validate_render_path(dir_abs)?;
    let cfg = format!("{dir}/etc/server.yaml");
    let log_dir = format!("{dir}/run/logs");
    let server_bin = path_safe::validate_render_path(server_bin)?;
    let server_app = AppKind::Server.name();
    let web_app = AppKind::Web.name();
    let mut out = format!(
        "# generated by mediaservo-server init -- static template (2~3 entries, weaknet conditional render; topology change = edit this file + restart)\n\
         # note: this file is NOT auto re-rendered after init (manual env edits preserved); delete it and start regenerates\n\
         version = 1\n\n[defaults]\nnamespace = {}\nrestart_policy = \"always\"\ncwd = {}\n",
        t(&server_namespace()),
        t(&dir)
    );
    let mut server_cmd = path_safe::quote_oxmgr_arg(&server_bin) + " run";
    path_safe::push_flag(&mut server_cmd, "--config", &cfg);
    path_safe::push_flag(&mut server_cmd, "--token", &format!("{dir}/etc/link/server.token"));
    out.push_str(&format!(
        "\n[[apps]]\nname = {}\ncommand = {}\nrestart_policy = \"always\"\nstop_timeout_secs = {}\n",
        t(&server_app),
        t(&server_cmd),
        mediaservo_diag::shutdown::SHUTDOWN_STOP_TIMEOUT_SECS
    ));
    if !server_env.is_empty() {
        out.push_str("[apps.env]\n");
        for (k, v) in server_env {
            out.push_str(&format!("{k} = {}\n", t(v)));
        }
    }
    push_logs(&mut out, &server_app, &log_dir);
    // caddy_cmd may itself be a multi-word string ("/pixi/bin/caddy" or "docker run …"), so split it
    // into argv items and re-quote each one (a bare interpolation would lose the boundaries).
    let mut web_cmd = String::new();
    for (i, item) in caddy_cmd.split_whitespace().enumerate() {
        if i > 0 {
            web_cmd.push(' ');
        }
        web_cmd.push_str(&path_safe::quote_oxmgr_arg(item));
    }
    web_cmd.push_str(" run");
    path_safe::push_flag(&mut web_cmd, "--config", &format!("{dir}/etc/Caddyfile"));
    path_safe::push_flag(&mut web_cmd, "--adapter", "caddyfile");
    out.push_str(&format!(
        "\n[[apps]]\nname = {}\ncommand = {}\nrestart_policy = \"always\"\nstop_timeout_secs = {}\n",
        t(&web_app),
        t(&web_cmd),
        mediaservo_diag::shutdown::SHUTDOWN_STOP_TIMEOUT_SECS
    ));
    push_logs(&mut out, &web_app, &log_dir);
    // weaknet-serve third entry (D2) -- **conditional-rendering duty pinned here [M-1]**: the single presence check = scanning
    // {dir}/bin (the fresh-init and .bak re-render paths share this function; Python only copies + WARNs, no rendering leverage).
    // Missing bin -> no entry written -- forestalling the restart_policy=always idle storm on missing files [bF1].
    // Two invariant lines ([sF3/D5-2], same wording as the unit and code comments):
    //   1. always loopback -- the IP is always 127.0.0.1 (port configurable = server.yaml `sfu.weaknet_port`,`
    //      config-unification P1; default 9810);
    //   2. --lan always forbidden -- the Origin gate compares the browser Origin against the listen address; under a reverse proxy it always mismatches
    //      (the "curl works / browser dead" triage black hole); the only external path = the Caddy same-origin reverse proxy + Host rewrite.
    if let Some(wnet) = discover_weaknet_bin(&dir_abs.join("bin")) {
        let wnet_path = path_safe::validate_render_path(&wnet)?;
        let mut wnet_cmd = path_safe::quote_oxmgr_arg(&wnet_path) + " serve";
        path_safe::push_flag(&mut wnet_cmd, "--listen", &weaknet_listen(weaknet_port));
        path_safe::push_flag(&mut wnet_cmd, "--token-file", &format!("{dir}/run/weaknet.token"));
        let wnet_app = AppKind::Weaknet.name();
        out.push_str(&format!(
            "\n[[apps]]\nname = {}\ncommand = {}\nrestart_policy = \"always\"\nstop_timeout_secs = {}\n",
            t(&wnet_app),
            t(&wnet_cmd),
            mediaservo_diag::shutdown::SHUTDOWN_STOP_TIMEOUT_SECS
        ));
        // Single-state contract [bF8/lck-F3]: the oxmgr unit does not inherit CLI env -- WEAKNET_STATEDIR (the first env in weaknet
        // state.rs's resolution chain, not WEAKNET_HOME [BA-5 correction]) is baked to {dir}/run/weaknet,
        // so the cluster and the CLI share one state surface (the panel sees CLI pressure, clear reaches it, teardown tears it all). token-file/
        // statedir absolute forms [mn6] (the OxMgr relative-path trap -- same lesson as push_logs); on re-render the template value wins,
        // carried_env only fills missing keys [lck-F14].
        out.push_str(&format!(
            "[apps.env]\n{WEAKNET_STATEDIR_KEY} = {}\n",
            t(&format!("{dir}/run/weaknet"))
        ));
        push_logs(&mut out, &wnet_app, &log_dir);
    }
    // Server diag entry (Phase S): only when server.yaml `diag.enabled` AND the
    // server-diag binary is discoverable (prevents restart_policy=always idle
    // storm before batch 2 produces the binary).
    if diag_enabled_for_dir(dir_abs)
        && let Some(sdiag) = discover_server_diag_bin(&dir_abs.join("bin"))
    {
        let sdiag_path = path_safe::validate_render_path(&sdiag)?;
        let diag_app = AppKind::Diag.name();
        let mut dcmd = path_safe::quote_oxmgr_arg(&sdiag_path) + " run";
        path_safe::push_flag(&mut dcmd, "--config", &cfg);
        out.push_str(&format!(
            "\n[[apps]]\nname = {}\ncommand = {}\nrestart_policy = \"always\"\nstop_timeout_secs = {}\n",
            t(&diag_app),
            t(&dcmd),
            mediaservo_diag::shutdown::SHUTDOWN_STOP_TIMEOUT_SECS
        ));
        push_logs(&mut out, &diag_app, &log_dir);
    }
    Ok(out)
}

/// Server diag enabled state read from `<dir>/etc/server.yaml`; missing/absent
/// diag section = disabled (ruling 2=B).
fn diag_enabled_for_dir(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("etc").join("server.yaml"))
        .ok()
        .and_then(|c| mediaservo_server::config_loader::load_static_server_config(&c).ok())
        .and_then(|c| c.diag)
        .map(|d| d.enabled)
        .unwrap_or(false)
}

pub fn diag_expected_entry(dir: &Path) -> Option<String> {
    if diag_enabled_for_dir(dir) && discover_server_diag_bin(&dir.join("bin")).is_some() {
        Some(AppKind::Diag.name())
    } else {
        None
    }
}

/// SFU env passthrough key set -- `sfu_env_passthrough()` reads env and renders exactly per this list (drill/multi-instance port isolation).
pub const SFU_ENV_KEYS: [&str; 2] = ["MEDIASERVO_SFU_PORT", "MEDIASERVO_SFU_ANNOUNCED_IP"];

/// The `WEAKNET_STATEDIR` key name -- the render_oxfile baked-value line and this set share the literal (structural drift prevention).
pub const WEAKNET_STATEDIR_KEY: &str = "WEAKNET_STATEDIR";

/// The renderer's full managed-key set = the two SFU passthrough keys + the weaknet statedir baked value -- the **merge exclusion set**: old values of
/// keys in this set are last-render output, not user edits, and are never revived from old/bak files (baked-wins; isomorphic with the Python
/// [lck-F14] "template baked values win, carried only fills gaps" -- the T4 final-cut ruling), and they are not counted in the "merged N entries" count.
pub const MANAGED_ENV_KEYS: [&str; SFU_ENV_KEYS.len() + 1] =
    [SFU_ENV_KEYS[0], SFU_ENV_KEYS[1], WEAKNET_STATEDIR_KEY];

/// Is the text render_oxfile-shaped (an `[[apps]]` entry marker)? No = corrupt/foreign old file -- the caller degrades to pure render + WARN.
pub fn looks_like_oxfile(text: &str) -> bool {
    text.contains("[[apps]]")
}

/// An `[apps.env]` entry -- must belong to its owning `[[apps]]` entry (misplaced = dead variable:
/// WEAKNET_ADMIN_PASS only works under the weaknet entry, the dev three lines under the server entry -- the Python
/// `_reapply_carried_env` per-app contract, same shape).
#[derive(PartialEq, Eq)]
struct EnvEntry {
    app: String,
    key: String,
    value: String,
}

/// Same-format convention line parsing (= the render_oxfile output form): `KEY = "VALUE"` lines inside
/// an `[apps.env]` block table, terminated by the next line starting with `[`; the entry name is the first `name = "..."`
/// line after an `[[apps]]` header. Lines of other shapes (numbers/inline tables/broken lines) are skipped -- tolerant, never errors.
fn parse_env_entries(text: &str) -> Vec<EnvEntry> {
    let mut out = Vec::new();
    let mut app: Option<String> = None;
    let mut in_env = false;
    for line in text.lines() {
        let t = line.trim();
        if t == "[[apps]]" {
            app = None;
            in_env = false;
            continue;
        }
        if t.starts_with('[') {
            in_env = t == "[apps.env]";
            continue;
        }
        if in_env {
            if let Some((key, value)) = parse_quoted_kv(t)
                && let Some(a) = &app
            {
                out.push(EnvEntry { app: a.clone(), key, value });
            }
        } else if app.is_none()
            && let Some((k, v)) = parse_quoted_kv(t)
            && k == "name"
        {
            app = Some(v);
        }
    }
    out
}

/// `KEY = "quoted value"` -> (key, unescaped value); non-double-quoted basic-string shapes -> None.
fn parse_quoted_kv(t: &str) -> Option<(String, String)> {
    let (k, v) = t.split_once('=')?;
    let inner = v.trim().strip_prefix('"')?.strip_suffix('"')?;
    Some((k.trim().to_string(), unescape_toml(inner)))
}

/// Minimal TOML basic-string escaping: only `\` and `"` (the Task 4 step 5 ruling -- no invented full-Unicode escape family).
fn escape_toml(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            _ => o.push(c),
        }
    }
    o
}

/// The inverse of escape_toml: `\\`/`\"` -> literal chars; other backslash sequences kept verbatim as two chars.
/// (The render ground form only produces these two; handwritten files using `\\n`-style escapes are not promised to decode as newlines -- re-escaping adds one more layer,
/// the value semantics are unchanged and the file is not corrupted.)
fn unescape_toml(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() {
                Some(n @ ('\\' | '"')) => o.push(n),
                Some(n) => {
                    o.push('\n');
                    o.push(n);
                }
                None => o.push('\n'),
            },
            _ => o.push(c),
        }
    }
    o
}

/// The manual env (app, key) list participating in the merge: MANAGED_ENV_KEYS (the renderer's full managed set) excluded, (app,key) deduped on first occurrence.
/// write_oxfile diffs this list old vs new to produce the merged / not-merged (new render lacks the entry) counts.
pub fn manual_env_keys(text: &str) -> Vec<(String, String)> {
    let mut seen: Vec<(String, String)> = Vec::new();
    for e in parse_env_entries(text) {
        if MANAGED_ENV_KEYS.contains(&e.key.as_str()) {
            continue;
        }
        if !seen.iter().any(|(a, k)| a == &e.app && k == &e.key) {
            seen.push((e.app.clone(), e.key.clone()));
        }
    }
    seen
}

/// The PIT-160 root-fix core pure function: merge the old (live or .bak) oxfile's manual [apps.env] keys into the new render text.
/// Rules (PLAN S2.4 + final-cut ruling): the renderer's managed keys (MANAGED_ENV_KEYS) do not participate -- old values are last-render
/// leftovers and would revive over the new config (baked-wins); for other keys, conflicts take **the old value first** (a user edit = user intent); missing keys are appended to the owning app entry's env table tail
/// (or a new table is created before [apps.logs] -- the same slot as render); old entries absent from the new render are not merged
/// (the caller's note line reports "additionally N entries"). All other new-render lines are preserved verbatim.
pub fn merge_manual_env(old_text: &str, new_text: &str) -> String {
    let entries: Vec<EnvEntry> = parse_env_entries(old_text)
        .into_iter()
        .filter(|e| !MANAGED_ENV_KEYS.contains(&e.key.as_str()))
        .collect();
    if entries.is_empty() {
        return new_text.to_string();
    }
    let mut lines: Vec<String> = new_text.lines().map(str::to_string).collect();
    let mut done: Vec<(String, String)> = Vec::new();
    for e in entries {
        if done.iter().any(|(a, k)| a == &e.app && k == &e.key) {
            continue; // first occurrence wins for duplicate keys in the same entry (legal TOML would not produce it; guards against double-apply of a mangled hand edit)
        }
        let Some((start, end)) = app_block(&lines, &e.app) else {
            continue; // the new render has no entry for this app (brand-rename shape) -> not merged, counted as lost
        };
        done.push((e.app.clone(), e.key.clone()));
        let line = format!("{} = \"{}\"", e.key, escape_toml(&e.value));
        match env_table(&lines, start, end) {
            Some((header, tail)) => {
                match (header + 1..tail)
                    .find(|&i| line_key(&lines[i]).as_deref() == Some(e.key.as_str()))
                {
                    Some(idx) => lines[idx] = line,
                    None => lines.insert(tail, line),
                }
            }
            None => {
                let anchor =
                    (start..end).find(|&i| lines[i].trim() == "[apps.logs]").unwrap_or(end);
                lines.insert(anchor, "[apps.env]".to_string());
                lines.insert(anchor + 1, line);
            }
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// The [[apps]] block line range [start,end) for a named entry: predicate = the block contains a `name = "<app>"` line (exact for the render ground form).
fn app_block(lines: &[String], app: &str) -> Option<(usize, usize)> {
    let want = format!("name = \"{app}\"");
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim() != "[[apps]]" {
            i += 1;
            continue;
        }
        let start = i;
        let end = (start + 1..lines.len())
            .find(|&j| lines[j].trim() == "[[apps]]")
            .unwrap_or(lines.len());
        if lines[start..end].iter().any(|l| l.trim() == want) {
            return Some((start, end));
        }
        i = end;
    }
    None
}

/// The entry's [apps.env] table: (header index, table end index) -- table end = the first line starting with `[` after the header, else the entry end.
fn env_table(lines: &[String], start: usize, end: usize) -> Option<(usize, usize)> {
    let h = (start..end).find(|&i| lines[i].trim() == "[apps.env]")?;
    let t = (h + 1..end).find(|&i| lines[i].trim().starts_with('[')).unwrap_or(end);
    Some((h, t))
}

/// The key part of a `KEY = ...` line (merge line location; no `=` -> None).
fn line_key(line: &str) -> Option<String> {
    line.split_once('=').map(|(k, _)| k.trim().to_string())
}

/// weaknet guard inputs for the init pre-skip migration hook (the port of Python
/// `_drop_stale_server_oxfile`'s presence+expectation pair [bF3]): `(bin present, expected
/// entry command basename)`. Presence = the **renderer's own discovery** (render_oxfile writes
/// the weaknet-serve entry iff discover_weaknet_bin finds an executable bin -- sharing the source
/// makes guard<->render disagreement, i.e. rotate->re-render->rotate churn, impossible; the
/// Python `.is_file()` check on the brand-derived name agrees with it on every layout deploy
/// produces -- the residue whitelist retires other names). When bin is absent the expected stem
/// falls back to the brand-derived `{bin_prefix}weaknet` (isomorphic with Python
/// `_weaknet_bin_name`, whose default-brand branch is `mediaservo-weaknet`) -- a surviving entry
/// pointing at a different name is still convicted while the bin is gone (Python verbatim).
pub fn weaknet_guard_shape(dir_bin: &Path) -> (bool, String) {
    match discover_weaknet_bin(dir_bin) {
        Some(p) => {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            (true, strip_exe(&name))
        }
        None => (false, format!("{}weaknet", brand::media_brand().bin_prefix)),
    }
}

/// Literal `.exe` removal -- same normalization as the ported Python guard
/// (`Path(...).name.removesuffix(".exe")`, applied on every platform).
fn strip_exe(name: &str) -> String {
    name.strip_suffix(".exe").unwrap_or(name).to_string()
}

/// The command basename of an oxfile entry: first token of `command = "<bin> <args...>"`,
/// dir stripped, literal `.exe` removed (Python guard parity: `cmd.split()` ->
/// `Path(parts[0]).name.removesuffix(".exe")`).
fn decode_toml_command(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn oxfile_command_argv(value: &str) -> Vec<String> {
    path_safe::split_oxmgr_command(&decode_toml_command(value))
}

fn oxfile_cmd_stem(value: &str) -> Option<String> {
    let first = oxfile_command_argv(value).into_iter().next()?;
    let name = Path::new(&first).file_name()?.to_string_lossy().into_owned();
    Some(strip_exe(&name))
}

/// oxfile migration predicate -- the faithful port of the Python guard
/// `_drop_stale_server_oxfile`'s oxfile half [bF3]; the live call site is
/// `lifecycle::migrate_stale_files` (init PRE-skip hook). True = the existing run/oxfile.toml
/// must rotate to .bak so this init re-renders. Stale when
///   (a) a server-entry command basename drifts: any entry whose command stem has the server
///       shape (`mediaservo-server`/`*-server` -- the Python `== "mediaservo-server"` disjunct is
///       subsumed by the suffix test, same set) but differs from expected_server; the shape gate
///       keeps hand-edited web/caddy entries unconvicted;
///   (b) the weaknet-serve entry's command basename drifts from expected_wnet (reachable only
///       when the entry is present -- Python verbatim, conviction independent of bin presence);
///   (c) weaknet bin present AND no weaknet-serve entry at all (post-mn2 form).
/// Bin absent = conditional render with no entry is the correct form -> zero churn (no rename).
/// The old file's [apps.env] re-absorption needs no port here: the rotation makes the following
/// write_oxfile take the .bak as merge source (merge_manual_env, baked-wins) -- that is the Rust
/// equivalent of Python `_reapply_carried_env` (pinned by m3_hand_edited_bak_survives_rotation).
pub fn oxfile_migration_needed(
    text: &str,
    expected_server: &str,
    expected_wnet: &str,
    wnet_present: bool,
) -> bool {
    oxfile_expected_state_mismatch_impl(
        text,
        expected_server,
        expected_wnet,
        wnet_present,
        None,
        false,
        false,
    )
}

/// Full expected-state migration predicate (Phase S ruling 6): also checks
/// the server `--token` flag and whether the server-diag app entry matches the
/// `diag.enabled && binary present` expectation.
pub fn oxfile_expected_state_mismatch(
    text: &str,
    expected_server: &str,
    expected_wnet: &str,
    wnet_present: bool,
    expected_diag: Option<&str>,
    diag_present_in_file: bool,
) -> bool {
    oxfile_expected_state_mismatch_impl(
        text,
        expected_server,
        expected_wnet,
        wnet_present,
        expected_diag,
        diag_present_in_file,
        true,
    )
}

fn oxfile_expected_state_mismatch_impl(
    text: &str,
    expected_server: &str,
    expected_wnet: &str,
    wnet_present: bool,
    expected_diag: Option<&str>,
    diag_present_in_file: bool,
    require_server_token: bool,
) -> bool {
    let mut stale = false;
    let mut cur_app: Option<String> = None;
    let mut in_env = false;
    let mut saw_wnet_entry = false;
    let mut saw_diag_entry = false;
    let mut server_had_token = false;
    let mut server_seen = false;
    for line in text.lines() {
        let t = line.trim();
        if t == "[[apps]]" {
            cur_app = None;
            in_env = false;
            continue;
        }
        if t.starts_with("name") && t.contains('=') && cur_app.is_none() {
            cur_app = t.split('=').nth(1).map(|s| s.trim().trim_matches('"').to_string());
            saw_wnet_entry |= cur_app.as_deref() == Some(WEAKNET_APP);
            if let Some(exp) = expected_diag
                && cur_app.as_deref() == Some(exp)
            {
                saw_diag_entry = true;
            }
            continue;
        }
        if t.starts_with('[') {
            in_env = t == "[apps.env]";
            continue;
        }
        if in_env || cur_app.is_none() || !t.starts_with("command") || !t.contains('=') {
            continue;
        }
        let value = t.split('=').nth(1).unwrap_or_default().trim().trim_matches('"');
        let argv = oxfile_command_argv(value);
        let Some(stem) = oxfile_cmd_stem(value) else {
            continue;
        };
        if stem.ends_with("-server") && stem != expected_server {
            stale = true;
        }
        if stem.ends_with("-server") && stem == expected_server {
            server_seen = true;
            if argv.iter().any(|a| a == "--token") {
                server_had_token = true;
            }
        }
        if cur_app.as_deref() == Some(WEAKNET_APP) && stem != expected_wnet {
            stale = true;
        }
    }
    if require_server_token && server_seen && !server_had_token {
        stale = true;
    }
    match expected_diag {
        Some(exp) => {
            if !saw_diag_entry || !diag_present_in_file || !text.contains(exp) {
                stale = true;
            }
        }
        None => {
            if saw_diag_entry || diag_present_in_file {
                stale = true;
            }
        }
    }
    stale || (wnet_present && !saw_wnet_entry)
}

/// Caddyfile symmetric migration predicate [wF2] (the Python guard's etc/Caddyfile half):
/// true = rotate the existing Caddyfile to .bak so this init re-renders with the weaknet
/// reverse-proxy block. Trigger = bin present AND the block is missing.
/// Block-present anchor = the literal `handle_path /weaknet` -- the functional core of the
/// D3.1 finalized render form (the ticket shorthand `@weaknet` is NOT a template literal --
/// anchoring on it would be forever false -> every init re-migrates without convergence; a
/// lone `@wnroot` redirect is not a reverse proxy and does not count as block-present).
pub fn caddyfile_migration_needed(text: &str, wnet_present: bool) -> bool {
    wnet_present && !text.contains("handle_path /weaknet")
}

/// Absolute log paths (instance run/logs -- the OxMgr pitfall of resolving relative paths against the daemon's cwd; same lesson as host translate).
fn push_logs(out: &mut String, name: &str, log_dir: &str) {
    out.push_str(&format!(
        "[apps.logs]\nstdout = \"{log_dir}/{name}.out.log\"\nstderr = \"{log_dir}/{name}.err.log\"\n"
    ));
}

pub fn render_server_yaml(jwt: &str) -> String {
    SERVER_YAML_TEMPLATE.replace("__JWT__", jwt)
}

/// Render the web Caddyfile. `weaknet_backend` = the panel upstream host:port literal (init passes
/// `weaknet_listen(port)` (config-unification P1 port configurable); the generated form must not eat env [w batch2 F3 2]).
pub fn render_caddyfile(
    web_port: u16,
    backend_port: u16,
    web_root: &Path,
    weaknet_backend: &str,
) -> String {
    CADDYFILE_TEMPLATE
        .replace("__WEB_ADDR__", &format!(":{web_port}"))
        .replace("__BACKEND__", &format!("127.0.0.1:{backend_port}"))
        .replace("__WEAKNET_BACKEND__", weaknet_backend)
        .replace("__WEB_ROOT__", &web_root.to_string_lossy())
}

/// Credential generation (the native equivalent of the compose entrypoint's `openssl rand -hex 32` -- uuid v4 doubled = 64 hex).
pub fn gen_secret() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// admin bootstrap account line (entrypoint 5 semantics folded in: sha256("<user>:<password>")).
pub fn render_admin_account(user: &str, password: &str) -> String {
    let mut h = Sha256::new();
    h.update(format!("{user}:{password}").as_bytes());
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    format!("  {user}:\n    password_hash: \"sha256:{hex}\"\n    role: admin\n")
}

// -- Parsing (consumed by status/doctor; pure functions) ------------------------------------

/// server.yaml text -> listen.port (parse failure None -- the caller decides fallback/error).
pub fn parse_listen_port(yaml: &str) -> Option<u16> {
    mediaservo_server::config_loader::load_static_server_config(yaml).ok().map(|c| c.listen.port)
}

/// Caddyfile text -> site port (the first `:NNNN` line; compatible with both render and hand edits).
pub fn parse_web_port(caddyfile: &str) -> Option<u16> {
    caddyfile.lines().find_map(|l| {
        let t = l.trim();
        let rest = t.strip_prefix(':')?;
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        (!digits.is_empty() && digits.len() <= rest.len()).then(|| digits.parse().ok()).flatten()
    })
}

/// Caddyfile text -> static root path (the `root * <path>` line -- used by the doctor dist check).
///
/// The LAST `root *` line is the catch-all `handle { }` block: app subpath blocks
/// (/voice, /monitor, /talk-lab) are always inserted before it. Taking the first
/// line returned the first app's subdirectory, so the doctor dist check looked at
/// `<web>/voice/index.html` instead of `<web>/index.html` (found in V59 P0).
pub fn parse_web_root(caddyfile: &str) -> Option<String> {
    caddyfile
        .lines()
        .filter_map(|l| {
            let t = l.trim();
            t.strip_prefix("root *").map(|r| r.trim().to_string())
        })
        .next_back()
}

/// Parsed config -> env-first merge (same order as the main.rs fallback: env > yaml, C35 comment anchor).
pub fn effective_announced(present_in_yaml: bool) -> bool {
    present_in_yaml || std::env::var("MEDIASERVO_SFU_ANNOUNCED_IP").is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oxfile_render_deterministic_and_complete() {
        let a = render_oxfile(
            Path::new("/opt/ms"),
            Path::new("/opt/ms/bin/mediaservo-server"),
            "/usr/bin/caddy",
            &[("MEDIASERVO_SFU_PORT".to_string(), "20012".to_string())],
            WEAKNET_SERVE_PORT,
        )
        .expect("render_oxfile");
        let b = render_oxfile(
            Path::new("/opt/ms"),
            Path::new("/opt/ms/bin/mediaservo-server"),
            "/usr/bin/caddy",
            &[("MEDIASERVO_SFU_PORT".to_string(), "20012".to_string())],
            WEAKNET_SERVE_PORT,
        )
        .expect("render_oxfile");
        assert_eq!(a, b, "same input must be byte-identical");
        assert!(a.contains("namespace = \"mediaservo-server\""));
        assert!(a.contains("run --config \\\"/opt/ms/etc/server.yaml\\\""));
        assert!(a.contains("--token \\\"/opt/ms/etc/link/server.token\\\""));
        assert!(a.contains(
            "caddy\\\" run --config \\\"/opt/ms/etc/Caddyfile\\\" --adapter \\\"caddyfile\\\""
        ));
        assert!(a.contains("MEDIASERVO_SFU_PORT = \"20012\""));
        assert!(a.contains("/opt/ms/run/logs/mediaservo-server.out.log"));
        // Different dirs -> different content
        let c = render_oxfile(
            Path::new("/other"),
            Path::new("/opt/ms/bin/mediaservo-server"),
            "caddy",
            &[],
            WEAKNET_SERVE_PORT,
        )
        .expect("render_oxfile");
        assert_ne!(a, c);
    }

    #[test]
    fn parses_listen_port_from_template() {
        let yaml = render_server_yaml("j");
        assert_eq!(parse_listen_port(&yaml), Some(9800));
        let edited = yaml.replace("port: 9800", "port: 9802");
        assert_eq!(parse_listen_port(&edited), Some(9802));
        assert_eq!(parse_listen_port("listen: broken:["), None);
    }

    #[test]
    fn parses_web_port_and_root() {
        let cf = render_caddyfile(8089, 9802, Path::new("/opt/ms/web"), "127.0.0.1:9810");
        assert_eq!(parse_web_port(&cf), Some(8089));
        assert_eq!(parse_web_root(&cf).as_deref(), Some("/opt/ms/web"));
        assert_eq!(parse_web_port("no site here"), None);
    }

    #[test]
    fn secrets_and_admin_account_render() {
        let s = gen_secret();
        assert_eq!(s.len(), 64);
        assert!(s.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(s, gen_secret());
        let line = render_admin_account("admin", "pw");
        assert!(line.contains("role: admin"));
        // the known value of sha256("admin:pw") (echo -n admin:pw | sha256sum)
        assert!(line.contains("8f1e1766352d1c014616beb9dab85f1facd44b87affa68275744274967bf9fec"));
    }

    #[test]
    fn daemon_port_derivation_in_server_range() {
        for i in 0..50u32 {
            let p = instance_daemon_port(Path::new(&format!("/tmp/x{i}/run/oxmgr")));
            assert!((18500..18900).contains(&p), "must avoid host 18000-18399: {p}");
        }
    }

    #[test]
    fn app_registry_single_source_consistency() {
        let names: Vec<String> = AppKind::ALL.iter().map(|k| k.name()).collect();
        for i in 0..names.len() {
            for j in (i + 1)..names.len() {
                assert_ne!(names[i], names[j], "app names must be unique");
            }
        }
        let log_keys: Vec<&str> = AppKind::ALL.iter().map(|k| k.log_key()).collect();
        for i in 0..log_keys.len() {
            for j in (i + 1)..log_keys.len() {
                assert_ne!(log_keys[i], log_keys[j], "log keys must be unique");
            }
        }
        for kind in AppKind::ALL {
            assert_eq!(AppKind::from_log_key(kind.log_key()), Some(kind));
        }
        // expected_apps matches the registry names present in an oxfile
        // (web dropped only under --no-web).
        for no_web in [false, true] {
            for has_wnet in [false, true] {
                for has_diag in [false, true] {
                    let mut ox = format!(
                        "[[apps]]\nname = \"{}\"\n[[apps]]\nname = \"{}\"\n",
                        AppKind::Server.name(),
                        AppKind::Web.name()
                    );
                    if has_wnet {
                        ox.push_str(&format!("[[apps]]\nname = \"{}\"\n", AppKind::Weaknet.name()));
                    }
                    if has_diag {
                        ox.push_str(&format!("[[apps]]\nname = \"{}\"\n", AppKind::Diag.name()));
                    }
                    let mut from_ox: Vec<String> = AppKind::ALL
                        .iter()
                        .filter(|k| oxfile_has_app(&ox, **k))
                        .map(|k| k.name())
                        .collect();
                    if no_web {
                        from_ox.retain(|n| n != &AppKind::Web.name());
                    }
                    assert_eq!(expected_apps(no_web, has_wnet, has_diag), from_ox);
                }
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn rendered_oxfile_apps_match_expected_registry() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        std::fs::write(dir.join("etc/server.yaml"), "listen: {}\ndiag:\n  enabled: true\n")
            .unwrap();
        let wnet_bin = format!("{}-weaknet", server_product().trim_end_matches("-server"));
        touch_exec_bin(dir, &wnet_bin);
        touch_exec_bin(dir, &server_diag_product());
        let srv = Path::new("/x/bin/mediaservo-server");
        let out = render_oxfile(dir, srv, "caddy", &[], WEAKNET_SERVE_PORT).unwrap();
        let from_ox: Vec<String> =
            AppKind::ALL.iter().filter(|k| oxfile_has_app(&out, **k)).map(|k| k.name()).collect();
        assert_eq!(from_ox, expected_apps(false, true, true));
    }

    #[cfg(unix)]
    fn touch_exec_bin(dir: &Path, name: &str) {
        use std::os::unix::fs::PermissionsExt;
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).expect("mkdir bin");
        let p = bin.join(name);
        std::fs::write(&p, b"#!/bin/sh\n").expect("write bin");
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }

    #[cfg(unix)]
    #[test]
    fn oxfile_weaknet_conditional_render_present_absent() {
        let srv = Path::new("/x/bin/mediaservo-server");
        // Absent shape: no bin/ -> no entry (forestalling the restart_policy=always idle storm [bF1])
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let absent =
            render_oxfile(dir, srv, "caddy", &[], WEAKNET_SERVE_PORT).expect("render_oxfile");
        assert!(
            !absent.contains(WEAKNET_APP),
            "missing bin must render unconditionally as no entry"
        );
        assert!(!oxfile_has_app(&absent, AppKind::Weaknet));
        // Present shape: upstream name (default brand mediaservo -> branded == upstream, same string)
        touch_exec_bin(dir, "mediaservo-weaknet");
        let yes = render_oxfile(dir, srv, "caddy", &[], WEAKNET_SERVE_PORT).expect("render_oxfile");
        let d = dir.to_string_lossy().to_string();
        assert!(
            oxfile_has_app(&yes, AppKind::Weaknet),
            "presence check single point = render_oxfile [M-1]"
        );
        assert!(
            yes.contains(&format!(
                "command = \"\\\"{d}/bin/mediaservo-weaknet\\\" serve --listen \\\"{}\\\" --token-file \\\"{d}/run/weaknet.token\\\"\"",
                weaknet_listen(WEAKNET_SERVE_PORT)
            )),
            "fully absolute form [mn6] + token-file"
        );
        assert!(yes.contains(&format!("[apps.env]\nWEAKNET_STATEDIR = \"{d}/run/weaknet\"")));
        assert!(yes.contains(&format!("{d}/run/logs/{WEAKNET_APP}.out.log")));
        assert!(!yes.contains("--lan"), "--lan always forbidden hard gate [sF3]");
        assert!(!yes.contains("{$"), "the generated form must not eat env placeholders");
        // ours[2]: weaknet must be third (server->web->weaknet -- stable inspect ours index [mn10])
        let (i_srv, i_web, i_wn) = (
            yes.find("name = \"mediaservo-server\"").unwrap(),
            yes.find("name = \"mediaservo-web\"").unwrap(),
            yes.find(&format!("name = \"{WEAKNET_APP}\"")).unwrap(),
        );
        assert!(i_srv < i_web && i_web < i_wn, "entry order = ours order");
        // restart_policy matches the server entry
        let blk = &yes[i_wn..];
        assert!(blk.contains("restart_policy = \"always\""));
    }

    #[cfg(unix)]
    #[test]
    fn oxfile_weaknet_non_exec_not_present() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).expect("mkdir");
        std::fs::write(bin.join("mediaservo-weaknet"), b"x").expect("write");
        // 0644 non-executable -> not present
        let out = render_oxfile(
            dir,
            Path::new("/x/bin/mediaservo-server"),
            "caddy",
            &[],
            WEAKNET_SERVE_PORT,
        )
        .expect("render_oxfile");
        assert!(
            !out.contains(WEAKNET_APP),
            "the -x check: a non-executable stale file must not trigger the entry"
        );
    }

    #[test]
    fn caddyfile_weaknet_segment_rendered_literal() {
        let cf = render_caddyfile(
            8080,
            9800,
            Path::new("/opt/ms/web"),
            &weaknet_listen(WEAKNET_SERVE_PORT),
        );
        assert!(cf.contains("@wnroot path /weaknet"));
        assert!(cf.contains("redir @wnroot \"/weaknet/?{query}\" 308"));
        assert!(cf.contains("handle_path /weaknet/*"));
        assert!(cf.contains("header_up Host {upstream_hostport}"));
        assert!(cf.contains("reverse_proxy 127.0.0.1:9810"), "render literal (default port)");
        // the generated form must not eat env placeholders [w batch2 F3 2] (the template comment's dollar-brace text is prose, not an instruction)
        assert!(
            !cf.contains(r"{$MSRTC"),
            "the generated reverse-proxy upstream must be a render literal"
        );
        assert_eq!(weaknet_listen(WEAKNET_SERVE_PORT), "127.0.0.1:9810");
        // Section order: after @api, before the static handle
        let i_api = cf.find("handle @api").unwrap();
        let i_wn = cf.find("handle_path /weaknet").unwrap();
        let i_static = cf.find("root * /opt/ms/web").unwrap();
        assert!(i_api < i_wn && i_wn < i_static, "section order @api -> @weaknet -> static");
    }

    #[test]
    fn templates_parse_as_yaml() {
        serde_yaml::from_str::<serde_yaml::Value>(DEVICES_TEMPLATE).expect("devices yaml");
        crate::accounts::AccountRegistry::from_yaml(ACCOUNTS_TEMPLATE).expect("accounts yaml");
        let oidc = crate::oidc::OidcConfig::from_yaml(OIDC_TEMPLATE).expect("oidc template");
        assert_eq!(oidc.schema_version, 1);
    }

    // ---- config-unification P1: resolve_port / weaknet_listen / parse_weaknet_port ----

    #[test]
    fn resolve_port_priority() {
        // yaml > env > default
        assert_eq!(resolve_port(Some(9090), Some(7070), 8080), 9090);
        assert_eq!(resolve_port(None, Some(7070), 8080), 7070);
        assert_eq!(resolve_port(None, None, 8080), 8080);
    }

    #[test]
    fn weaknet_listen_on_matches_constant() {
        assert_eq!(weaknet_listen(WEAKNET_SERVE_PORT), "127.0.0.1:9810");
        assert_eq!(weaknet_listen(9811), "127.0.0.1:9811");
    }

    #[test]
    fn parse_weaknet_port_from_oxfile() {
        // render -> parse round trip (custom port flows through)
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        touch_exec_bin(dir, "mediaservo-weaknet");
        let out = render_oxfile(dir, Path::new("/x/bin/mediaservo-server"), "caddy", &[], 9811)
            .expect("render_oxfile");
        assert_eq!(parse_weaknet_port(&out), Some(9811));
        // default port
        let out = render_oxfile(
            dir,
            Path::new("/x/bin/mediaservo-server"),
            "caddy",
            &[],
            WEAKNET_SERVE_PORT,
        )
        .expect("render_oxfile");
        assert_eq!(parse_weaknet_port(&out), Some(9810));
        // no weaknet entry -> None
        let tmp2 = tempfile::tempdir().expect("tempdir");
        let none = render_oxfile(tmp2.path(), Path::new("/x/bin/s"), "caddy", &[], 9810)
            .expect("render_oxfile");
        assert_eq!(parse_weaknet_port(&none), None);
        assert_eq!(parse_weaknet_port("garbage"), None);
    }

    // ---- T4 (PIT-160 root fix): the merge_manual_env pure-function group ----

    /// A true render_oxfile ground form (tempdir without bin/ -> the weaknet-conditional-render-absent path, deterministic).
    fn t4_render(dir: &std::path::Path, server_env: &[(&str, &str)]) -> String {
        render_oxfile(
            dir,
            std::path::Path::new("/x/bin/s"),
            "caddy",
            &server_env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>(),
            WEAKNET_SERVE_PORT,
        )
        .expect("render_oxfile")
    }

    /// The server entry's logs-table first two lines -- the manual env table injection anchor (render puts [apps.env] before [apps.logs]).
    fn t4_logs_anchor(dir: &std::path::Path) -> String {
        format!(
            "[apps.logs]\nstdout = \"{}/run/logs/{}.out.log\"",
            dir.to_string_lossy(),
            server_product()
        )
    }

    #[test]
    fn t4a_manual_key_survives_system_key_does_not_resurrect() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let new = t4_render(dir, &[]);
        let anchor = t4_logs_anchor(dir);
        assert!(
            new.contains(&anchor),
            "fixture anchor missing (the render output form has drifted)"
        );
        let old = new.replace(
            &anchor,
            &format!("[apps.env]\nALLOW_X = \"1\"\nMEDIASERVO_SFU_PORT = \"20012\"\n{anchor}"),
        );
        let merged = merge_manual_env(&old, &new);
        assert!(
            merged.contains("ALLOW_X = \"1\""),
            "the manual env key was lost in re-render:\n{merged}"
        );
        assert!(
            !merged.contains("MEDIASERVO_SFU_PORT"),
            "a stale system key revived and crushed the new render"
        );
    }

    #[test]
    fn t4b_conflict_non_system_key_old_value_wins() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let new = t4_render(dir, &[("RUST_LOG", "system=new")]);
        assert!(
            new.contains("RUST_LOG = \"system=new\""),
            "fixture: server_env should render the RUST_LOG line"
        );
        let old = new.replace("RUST_LOG = \"system=new\"", "RUST_LOG = \"user=old\"");
        let merged = merge_manual_env(&old, &new);
        assert!(
            merged.contains("RUST_LOG = \"user=old\""),
            "conflicts take the old manual value first:\n{merged}"
        );
        assert!(
            !merged.contains("system=new"),
            "after the old value wins, the new render value must not linger"
        );
    }

    #[test]
    fn t4c_multiple_manual_keys_render_single_env_table() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let new = t4_render(dir, &[]);
        let anchor = t4_logs_anchor(dir);
        let old = new.replace(
            &anchor,
            &format!("[apps.env]\nALLOW_X = \"1\"\nMEDIASERVO_FLOOR_ROOMS = \"a,b\"\n{anchor}"),
        );
        let merged = merge_manual_env(&old, &new);
        assert_eq!(
            merged.matches("[apps.env]").count(),
            1,
            "multiple manual keys must share one env table:\n{merged}"
        );
        assert!(merged.contains("ALLOW_X = \"1\""), "{merged}");
        assert!(merged.contains("MEDIASERVO_FLOOR_ROOMS = \"a,b\""), "{merged}");
    }

    #[test]
    fn t4d_foreign_old_degrades_to_pure_render() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let new = t4_render(dir, &[]);
        assert!(
            !looks_like_oxfile("!!! foreign @@@ not an oxfile"),
            "foreign text must be judged unrecognized"
        );
        assert!(looks_like_oxfile(&new), "the render's own form must be recognized");
        let merged = merge_manual_env("!!! foreign @@@ not an oxfile", &new);
        assert_eq!(
            merged, new,
            "corrupt/foreign old file -> pure-render fallback, no panic no error"
        );
    }

    #[test]
    fn t4e_toml_escape_roundtrip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let new = t4_render(dir, &[]);
        let anchor = t4_logs_anchor(dir);
        // Old text line: RUST_LOG = "a\"b\\c" (value = a"b\c)
        let old =
            new.replace(&anchor, &format!("[apps.env]\nRUST_LOG = \"a\\\"b\\\\c\"\n{anchor}"));
        assert!(old.contains(r#"RUST_LOG = "a\"b\\c""#), "fixture injection failed");
        let merged = merge_manual_env(&old, &new);
        assert!(
            merged.contains(r#"RUST_LOG = "a\"b\\c""#),
            "escape round-trip mangled the value (unescape/re-escape broke it):\n{merged}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn t4f_baked_statedir_wins_and_never_counted() {
        // Final-cut ruling (baked-wins): WEAKNET_STATEDIR is baked by render_oxfile every round; even if present in the old/bak form
        // it must not revive the old value, and it is not counted in "merged N manual env entries".
        let tmp = tempfile::tempdir().expect("tempdir");
        touch_exec_bin(tmp.path(), "mediaservo-weaknet");
        let new = t4_render(tmp.path(), &[]);
        let baked =
            format!("{WEAKNET_STATEDIR_KEY} = \"{}/run/weaknet\"", tmp.path().to_string_lossy());
        assert!(new.contains(&baked), "fixture: the weaknet entry's baked-value line is present");
        let old = new.replace(&baked, "WEAKNET_STATEDIR = \"/old/tree/run/weaknet\"").replacen(
            "[apps.logs]",
            "[apps.env]\nALLOW_X = \"1\"\n[apps.logs]",
            1,
        );
        assert!(old.contains("/old/tree") && old.contains("ALLOW_X"), "fixture injection failed");
        let merged = merge_manual_env(&old, &new);
        assert!(
            merged.contains(&baked),
            "baked values win; the old statedir must not override the new baked value:\n{merged}"
        );
        assert!(
            !merged.contains("/old/tree/run/weaknet"),
            "the old statedir value does not revive"
        );
        assert!(merged.contains("ALLOW_X = \"1\""), "genuine manual keys still merge");
        let keys = manual_env_keys(&old);
        assert_eq!(keys.len(), 1, "the N tally does not accept baked keys: {keys:?}");
    }

    // ---- bF3 port: init pre-skip stale-migration predicates ----

    fn b_f3_app(name: &str, cmd: &str) -> String {
        format!("[[apps]]\nname = \"{name}\"\ncommand = \"{cmd}\"\n")
    }

    #[test]
    fn b_f3_oxfile_migration_predicate_table() {
        // (healthy baseline) entry command basename == expectation -> no churn
        let healthy =
            b_f3_app("msrtc-server", "/x/bin/msrtc-server run --config /x/etc/server.yaml");
        assert!(!oxfile_migration_needed(&healthy, "msrtc-server", "msrtc-weaknet", false));
        // (a) server-entry basename drift -> rotate (D269 original semantics)
        let drift =
            b_f3_app("msrtc-server", "/x/bin/mediaservo-server run --config /x/etc/server.yaml");
        assert!(
            oxfile_migration_needed(&drift, "msrtc-server", "msrtc-weaknet", false),
            "server basename drift"
        );
        // (b) weaknet entry basename drift -- convicted whether or not the bin is present
        //     (Python runs the entry-present check ungated by wnet_present)
        let wnet_drift =
            b_f3_app(WEAKNET_APP, "/x/bin/old-brand-weaknet serve --listen 127.0.0.1:9810");
        assert!(
            oxfile_migration_needed(&wnet_drift, "msrtc-server", "msrtc-weaknet", true),
            "wnet drift, bin present"
        );
        assert!(
            oxfile_migration_needed(&wnet_drift, "msrtc-server", "msrtc-weaknet", false),
            "wnet drift, bin gone"
        );
        // (c) entry missing AND bin present -> rotate; bin absent -> no entry expected = zero churn
        assert!(
            oxfile_migration_needed(&healthy, "msrtc-server", "msrtc-weaknet", true),
            "entry missing while bin present"
        );
        // web-style first token (caddy) carries no server shape -> unconvicted (hand edits tolerated)
        let web = b_f3_app(
            "msrtc-web",
            "/usr/bin/caddy run --config /x/etc/Caddyfile --adapter caddyfile",
        );
        assert!(
            !oxfile_migration_needed(&web, "msrtc-server", "msrtc-weaknet", false),
            "web entry shape gate"
        );
        // literal .exe normalized on the command stem (parity with the Python removesuffix)
        let win =
            b_f3_app("msrtc-server", "/x/bin/msrtc-server.exe run --config /x/etc/server.yaml");
        assert!(
            !oxfile_migration_needed(&win, "msrtc-server", "msrtc-weaknet", false),
            ".exe normalized"
        );
        // [apps.env] swallows `=` lines (Python env-capture position) -- a command key there is env text
        let in_env = format!("{healthy}[apps.env]\ncommand = \"/bin/evil-server x\"\n");
        assert!(
            !oxfile_migration_needed(&in_env, "msrtc-server", "msrtc-weaknet", false),
            "env-table swallow"
        );
        // multi-entry file: second entry drifts -> convicted (seen-set + per-entry walk)
        let multi = format!(
            "{healthy}{}",
            b_f3_app(WEAKNET_APP, "/x/bin/mediaservo-weaknet serve --listen 127.0.0.1:9810")
        );
        assert!(
            oxfile_migration_needed(&multi, "msrtc-server", "msrtc-weaknet", true),
            "weaknet entry basename drifts even inside a multi-entry file"
        );
    }

    #[cfg(unix)]
    #[test]
    fn b_f3_full_render_is_healthy_and_guard_inputs_agree() {
        // The convergence property: guard inputs = the renderer's own brand/discovery sources,
        // so a freshly rendered tree never re-migrates (rotate->render->rotate is structurally off).
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        touch_exec_bin(dir, "mediaservo-weaknet");
        let (present, expected_wnet) = weaknet_guard_shape(&dir.join("bin"));
        assert!(present);
        assert_eq!(expected_wnet, "mediaservo-weaknet", "default brand derivation");
        let text = render_oxfile(
            dir,
            &dir.join("bin").join(server_product()),
            "caddy",
            &[],
            WEAKNET_SERVE_PORT,
        )
        .expect("render_oxfile");
        assert!(
            !oxfile_migration_needed(&text, &server_product(), &expected_wnet, present),
            "guard must agree with its own render",
        );
        // bin removed again (fresh dir) -> guard shape falls back to the brand-derived expectation
        let tmp2 = tempfile::tempdir().expect("tempdir2");
        let (present2, expected2) = weaknet_guard_shape(&tmp2.path().join("bin"));
        assert!(!present2);
        assert_eq!(expected2, "mediaservo-weaknet");
    }

    #[test]
    fn b_f3_caddyfile_migration_predicate_table() {
        let with_block = render_caddyfile(8080, 9800, Path::new("/x/web"), "127.0.0.1:9810");
        assert!(!caddyfile_migration_needed(&with_block, true), "block present -> no churn");
        let without = "8080 {\n\treverse_proxy 127.0.0.1:9800\n}\n";
        assert!(
            caddyfile_migration_needed(without, true),
            "block missing + bin present -> rotate [wF2]"
        );
        assert!(!caddyfile_migration_needed(without, false), "bin absent -> zero churn");
        // the D3.1 form has no `@weaknet` literal -- anchor must be the handle_path line,
        // a lone redirect must NOT count as block-present (Python comment parity)
        let only_redir =
            "8080 {\n\t@wnroot path /weaknet\n\tredir @wnroot \"/weaknet/?{query}\" 308\n}\n";
        assert!(
            caddyfile_migration_needed(only_redir, true),
            "lone redir is not the reverse-proxy block"
        );
        assert!(!caddyfile_migration_needed(only_redir, false));
    }

    #[cfg(unix)]
    #[test]
    fn m3_hand_edited_bak_survives_rotation_re_render() {
        // M-3 demanded the .bak-not-rendered-from-manual-edits case: the hook rotates a stale
        // oxfile to oxfile.toml.bak; the following init re-render (write_oxfile) takes the .bak as
        // merge source. Composition pinned here at the pure level: predicate says stale, and
        // merge_manual_env(.bak, new) keeps hand-edited non-managed keys while managed baked
        // keys never resurrect (t4a/t4b own the polarity itself -- this test owns the rotation
        // composition, i.e. Python `_reapply_carried_env` needs no second implementation).
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        touch_exec_bin(dir, "mediaservo-weaknet");
        let (present, expected_wnet) = weaknet_guard_shape(&dir.join("bin"));
        // old file: previous-brand server path (shape drift) + a hand-edited key + last
        // render's managed SFU passthrough value
        let old_base = render_oxfile(
            dir,
            &dir.join("bin").join("old-brand-server"),
            "caddy",
            &[("MEDIASERVO_SFU_PORT".to_string(), "20012".to_string())],
            WEAKNET_SERVE_PORT,
        )
        .expect("render_oxfile");
        let anchor = t4_logs_anchor(dir);
        let old = old_base.replacen(&anchor, &format!("[apps.env]\nALLOW_X = \"1\"\n{anchor}"), 1);
        assert!(
            oxfile_migration_needed(&old, &server_product(), &expected_wnet, present),
            "fixture must be stale: old-brand server path vs current expectation",
        );
        // rotation (rename to .bak) makes write_oxfile read exactly this text as merge source
        let new = render_oxfile(
            dir,
            &dir.join("bin").join(server_product()),
            "caddy",
            &[],
            WEAKNET_SERVE_PORT,
        )
        .expect("render_oxfile");
        let merged = merge_manual_env(&old, &new);
        assert!(merged.contains("ALLOW_X = \"1\""), "hand edit survives the rotation merge");
        assert!(
            !merged.contains("MEDIASERVO_SFU_PORT"),
            "managed key never resurrects from the .bak"
        );
        assert!(!merged.contains("old-brand-server"), "drifted path leaves the rendered line");
        assert!(
            merged.contains(&format!("bin/{}", server_product())),
            "current bin path is the render"
        );
    }

    #[test]
    fn sfu_defaults_match_templates() {
        // Constants cross-verified against serde defaults (drift prevention)
        assert_eq!(WEAKNET_SERVE_PORT, 9810);
        assert_eq!(DEFAULT_WEB_PORT, 8080);
        use mediaservo_common::config::{ServerConfig, SfuConfig, WebConfig};
        let cfg: ServerConfig =
            mediaservo_server::config_loader::load_static_server_config("listen: {}")
                .expect("parse");
        assert_eq!(cfg.sfu, SfuConfig::default());
        assert_eq!(cfg.sfu.port, None);
        assert_eq!(cfg.sfu.weaknet_port, None);
        assert_eq!(cfg.web, WebConfig::default());
    }

    /// All real `ServerConfig` parse entrypoints accept a server.yaml with
    /// `diag.runtime`: the shared loader, the file loader used by main,
    /// template/port parsing, diagnostics path resolution, and the
    /// server-diag binary parser path.
    #[test]
    fn server_config_with_diag_runtime_parses_all_entrypoints() {
        let with_runtime = r#"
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
        let dir = tempfile::tempdir().unwrap();
        let etc = dir.path().join("etc");
        std::fs::create_dir_all(&etc).unwrap();
        let path = etc.join("server.yaml");
        std::fs::write(&path, with_runtime).unwrap();

        // config_loader direct
        let cfg = mediaservo_server::config_loader::load_static_server_config(with_runtime)
            .expect("loader");
        assert_eq!(cfg.listen.port, 9800);

        // main entrypoint: config::load(&config_path)
        let loaded = mediaservo_server::config::load(&path).expect("server main config load");
        assert_eq!(loaded.listen.port, 9800);
        assert!(loaded.diag.is_some());

        // templates / lifecycle port parsing
        assert_eq!(parse_listen_port(with_runtime), Some(9800));

        // diagnostics / diag out_dir path resolution
        assert_eq!(
            mediaservo_diag::paths::diag_out_dir_from_config_with_default(&path, "run/diag"),
            Some(dir.path().join("run/diag"))
        );

        // server_diag parses through the same loader
        let sdiag_cfg = mediaservo_server::config_loader::load_static_server_config(with_runtime)
            .expect("server_diag loader");
        assert_eq!(sdiag_cfg.diag.expect("diag").max_rooms_tracked, 128);
    }

    #[test]
    fn new_template_roundtrip() {
        // The template (with the new comment block) parses OK and all new keys are None + round-trip equal
        use mediaservo_common::config::ServerConfig;
        let yaml = render_server_yaml("j");
        let cfg: ServerConfig = mediaservo_server::config_loader::load_static_server_config(&yaml)
            .expect("template must parse");
        assert_eq!(cfg.web.port, None);
        assert_eq!(cfg.web.static_root, None);
        assert_eq!(cfg.sfu.port, None);
        assert_eq!(cfg.sfu.weaknet_port, None);
        // T6a: after parsing the four newly-commented fields, take the serde defaults (commented examples must not be activated)
        assert!(cfg.tls.is_none(), "the tls commented example must not be activated");
        assert!(cfg.api_keys_file.is_none());
        assert_eq!(cfg.ws_max_message_size, 65536);
        assert_eq!(cfg.api_token_ttl_secs, 3600);
        let re: ServerConfig = mediaservo_server::config_loader::load_static_server_config(
            &serde_yaml::to_string(&cfg).unwrap(),
        )
        .expect("roundtrip");
        assert_eq!(re.web, cfg.web);
        assert_eq!(re.sfu, cfg.sfu);
        // The template contains commented example shapes of the new keys (the R5 drift-prevention anchor)
        assert!(yaml.contains("web:"));
        assert!(yaml.contains("weaknet_port:"));
    }

    /// Template coverage derived automatically from `ServerConfig::default()`
    /// serialization (ruling 25): no hand-maintained field array.
    const TEMPLATE_PROSE_ONLY_FIELDS: &[(&str, &str)] = &[];

    /// Key-boundary predicate: after stripping the `#` comment prefix, a line starting with `field:` = that field has a key-shaped example.
    /// Strictly stronger than a bare `contains("field:")` -- defeats the `jwt_secret` subset-of `admin_jwt_secret` prefix false positive
    /// (PLAN used room subset-of room_capacity as the example; same-family prefixes are upgraded to line-start anchoring here).
    fn template_has_key(field: &str) -> bool {
        let want = format!("{field}:");
        SERVER_YAML_TEMPLATE.lines().any(|l| {
            let t = l.trim_start();
            let t = t.strip_prefix('#').unwrap_or(t).trim_start();
            t.starts_with(&want)
        })
    }

    #[test]
    fn server_yaml_template_covers_all_pub_fields() {
        use mediaservo_common::config::ServerConfig;
        let value = serde_yaml::to_value(ServerConfig::default()).expect("serialize default");
        let map = value.as_mapping().expect("mapping");
        let mut missing = Vec::new();
        for key in map.keys() {
            let field = key.as_str().unwrap_or_default();
            if field.is_empty() {
                continue;
            }
            let excepted = TEMPLATE_PROSE_ONLY_FIELDS.iter().any(|(f, _)| *f == field);
            if !excepted && !template_has_key(field) {
                missing.push(field.to_string());
            }
        }
        assert!(
            missing.is_empty(),
            "SERVER_YAML_TEMPLATE missing a field key-shape comment (a new ServerConfig pub field must add a template key in the same commit): {missing:?}"
        );
        assert!(template_has_key("diag"), "new install template must explicitly enable diag");
        assert!(template_has_key("allow_dev_credentials"));
        assert!(template_has_key("turn"));
    }

    #[test]
    fn docker_seed_server_yaml_matches_template_diag_defaults() {
        let seed = include_str!("../../../../config/server.docker.yaml");
        let cfg: mediaservo_common::config::ServerConfig =
            mediaservo_server::config_loader::load_static_server_config(seed)
                .expect("config/server.docker.yaml must parse");
        assert_eq!(cfg.diag, Some(mediaservo_common::config::ServerDiagConfig::default()));
        let tpl = render_server_yaml("j");
        let tcfg: mediaservo_common::config::ServerConfig =
            mediaservo_server::config_loader::load_static_server_config(&tpl)
                .expect("template parses");
        assert_eq!(tcfg.diag, Some(mediaservo_common::config::ServerDiagConfig::default()));
    }

    #[cfg(unix)]
    #[test]
    fn oxfile_renders_diag_only_when_enabled_and_binary_present() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let srv = dir.join("bin").join(server_product());
        let render = || render_oxfile(dir, &srv, "caddy", &[], WEAKNET_SERVE_PORT).unwrap();
        // absent config -> diag disabled
        assert!(!render().contains(&format!("name = \"{}\"", server_diag_product())));
        // enabled but binary missing -> no entry (batch 1 gate)
        std::fs::write(dir.join("etc/server.yaml"), "listen: {}\ndiag:\n  enabled: true\n")
            .unwrap();
        assert!(!render().contains(&format!("name = \"{}\"", server_diag_product())));
        // binary present -> entry rendered with runtime/config wiring
        touch_exec_bin(dir, &server_diag_product());
        let yes = render();
        assert!(yes.contains(&format!("name = \"{}\"", server_diag_product())));
        assert!(yes.contains("--config"));
        assert!(!yes.contains("--runtime"), "runtime lives in the main server.yaml");
        assert!(yes.contains("--token"));
        let apps = yes.matches("[[apps]]").count();
        assert!(apps > 0);
        assert_eq!(
            yes.matches("stop_timeout_secs = 5").count(),
            apps,
            "every app must carry bounded stop timeout: {yes}"
        );
        // migration expected-state detects missing diag entry and missing --token
        let tok = yes.replace("--token", "--no-token");
        assert!(oxfile_expected_state_mismatch(
            &tok,
            &server_product(),
            "mediaservo-weaknet",
            false,
            Some(&server_diag_product()),
            true
        ));
        let dropped =
            yes.replace(&format!("name = \"{}\"", server_diag_product()), "name = \"other\"");
        assert!(oxfile_expected_state_mismatch(
            &dropped,
            &server_product(),
            "mediaservo-weaknet",
            false,
            Some(&server_diag_product()),
            true
        ));
        assert!(!oxfile_expected_state_mismatch(
            &yes,
            &server_product(),
            "mediaservo-weaknet",
            false,
            Some(&server_diag_product()),
            true
        ));
    }

    #[test]
    fn server_template_documents_fsync_interval_and_comment() {
        assert!(SERVER_YAML_TEMPLATE.contains("fsync_interval_secs: 1"));
        assert!(SERVER_YAML_TEMPLATE.contains("default 1s"));
        assert!(SERVER_YAML_TEMPLATE.contains("0=off"));
        assert!(SERVER_YAML_TEMPLATE.contains("0..=3600"));
        let rendered = SERVER_YAML_TEMPLATE
            .replace("__JWT__", "test-jwt-secret");
        let cfg = mediaservo_server::config_loader::load_static_server_config(&rendered)
            .expect("server template parses");
        assert!(cfg.diag.is_some(), "template carries diag section");
    }

    #[test]
    fn server_template_documents_bridge_defaults_and_channel_opt_in() {
        assert!(SERVER_YAML_TEMPLATE.contains("foxglove_bridge:"));
        assert!(SERVER_YAML_TEMPLATE.contains("foxglove_bridge_channels:"));
        assert!(SERVER_YAML_TEMPLATE.contains("include_audit: false"));
        assert!(SERVER_YAML_TEMPLATE.contains("include_cred: false"));
        assert!(SERVER_YAML_TEMPLATE.contains("include_room_replay: false"));
        let rendered = SERVER_YAML_TEMPLATE
            .replace("__JWT__", "test-jwt-secret");
        let cfg = mediaservo_server::config_loader::load_static_server_config(&rendered)
            .expect("server template parses");
        let diag = cfg.diag.expect("diag section");
        assert!(!diag.foxglove_bridge.enabled, "template bridge defaults off");
        assert_eq!(diag.foxglove_bridge.bind_host, "127.0.0.1");
        assert_eq!(diag.foxglove_bridge.port, 8765);
        assert!(!diag.foxglove_bridge_channels.include_audit);
        assert!(!diag.foxglove_bridge_channels.include_cred);
        assert!(!diag.foxglove_bridge_channels.include_room_replay);
    }
}
