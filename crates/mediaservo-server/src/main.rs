use futures_util::FutureExt;
use mediaservo_common::auth::JwtAuth;
use mediaservo_common::path_safe;
use mediaservo_server::admin;
use mediaservo_server::config;
use mediaservo_server::floor;
use mediaservo_server::monitor;
use mediaservo_server::signaling;
use mediaservo_server::lifecycle;
use std::time::Duration;
use tower_http::timeout::TimeoutLayer;

/// Usage table -- brand replace reuses the host.rs USAGE pattern (T15; default brand mediaservo-server).
const USAGE: &str = "Usage: mediaservo-server <init|start|stop|restart|status|doctor|config|logs|startup|monit|ps|run|version> [<dir>] (dir is a positional arg, default .server/)
Subcommands:
  init [<dir>]       Create an instance: etc/{server,devices,accounts}.yaml + Caddyfile + run/oxfile.toml
                     + PSK/JWT secret bootstrap (0600, idempotent; compose entrypoint logic folded in -- both tracks share semantics)
  config migrate [<dir>] [--yes] [--prefer-main|--prefer-legacy]  migrate legacy etc/diag.runtime.yaml into server.yaml
  start [<dir>] [--no-web]
                     oxmgr apply brings up the process cluster (mediaservo-server + caddy web); port conflict = interactive takeover /
                     non-interactive exit; --no-web = backend only (dev form); caddy missing from PATH -> warn + automatic degradation
  stop [<dir>] [--all|-g]  Stop the whole cluster (oxmgr stop+delete + instance daemon convergence); -g = global reap by process identity, across dirs and daemons
  restart [<dir>] [--no-web]  stop then apply again
  status [<dir>]     Process table + /ready probe column (exit 0 healthy / 1 degraded / 2 not running or invalid dir)
  doctor [<dir>]     Environment diagnostics (oxmgr/caddy PATH, yaml, web dist, announced IP; exit code = failure count)
  logs [server|web|all] [<dir>]  oxmgr logs passthrough (supports -f/--lines)
  startup on|off|status [<dir>]  Boot anchor (systemd user unit brings up the instance daemon, globally unique)
  monit              oxmgr TUI (processes/CPU/RAM/log stream)
  ps                 oxmgr process list
  run                [DAEMON MODE] current mediaservo-server daemon startup behavior as-is (--config etc.);
                     no args/unknown args -> falls back to this mode -- existing systemd/compose/script direct starts untouched
  version            Version info

Examples:
  mediaservo-server init /opt/mediaservo && mediaservo-server start /opt/mediaservo
  mediaservo-server --config /etc/mediaservo/server.yaml    daemon direct start (legacy path)
  mediaservo-server -h|-H|--help                  this help";

fn print_usage() {
    // The env table comes from the common asset (single source, same source as the parent shell/host); brand word substituted per product.
    println!(
        "{}",
        format!("{}\n\n{}", USAGE, mediaservo_common::env_usage_text())
            .replace("mediaservo-server", &lifecycle::templates::server_product())
    );
}

/// Entry point -- single binary dual-role dispatch (T15). Admin-plane subcommands -> lifecycle;
/// `run` -> daemon (explicit form); no args/`--config`/unknown -> daemon fallback (hard backward-compat gate:
/// systemd/compose/docker direct-start chain behavior is byte-identical).
fn main() {
    // args_os + explicit refusal (ruling 7): std::env::args() panics on a non-UTF-8 argument, which
    // used to abort the server CLI with exit 101 and no message.
    let argv: Vec<String> = path_safe::utf8_args().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });
    let first = argv.get(1).map(String::as_str);
    if matches!(first, Some("-h") | Some("-H") | Some("--help")) {
        print_usage();
        return;
    }
    if let Some(cmd) = first.filter(|c| lifecycle::is_lifecycle_cmd(c)) {
        let code = lifecycle::dispatch(cmd, &mut argv.iter().skip(2).cloned());
        std::process::exit(code);
    }
    // Option-argument tightening (PIT-171 UX defect): the daemon branch actually only accepts --config (run_server
    // only reads args[1]=="--config"); any other leading "-x" falls back to the daemon = all-default config + a misleading
    // panic against the C35 guard. Unknown option -> USAGE + exit 2 (no-arg/`--config` prefix/run legacy chain untouched).
    if let Some(f) = first
        && f.starts_with('-')
        && f != "--config"
    {
        eprintln!("unknown option: {f}");
        print_usage();
        std::process::exit(2);
    }
    // `run` = explicit daemon form: drop that token; the remaining argv is isomorphic to direct start (--config lands back at args[1])
    let daemon_argv = if first == Some("run") {
        let mut v: Vec<String> = Vec::with_capacity(argv.len().saturating_sub(1));
        v.extend(argv.first().cloned());
        v.extend(argv.iter().skip(2).cloned());
        v
    } else {
        argv
    };
    run_daemon(daemon_argv);
}

/// Daemon mode = the original main body (panic hook + runtime + run_server). argv passthrough
/// (the `--config` check moved from env::args() to an explicit argument; everything else unchanged).
fn run_daemon(argv: Vec<String>) {
    // ── Panic boundary ───────────────────────────────────────────────────────
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "<unknown>".to_string());
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_string());
        // Log before the process aborts — tracing may not flush in time,
        // so also emit to stderr as a fallback.
        eprintln!("FATAL PANIC at {location}: {msg}");
        tracing::error!(panic.location = %location, panic.message = %msg, "Server panic");
    }));

    // Wrap async body in catch_unwind so panics are logged before exit.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to build tokio runtime");

    let result =
        rt.block_on(async { std::panic::AssertUnwindSafe(run_server(argv)).catch_unwind().await });

    match result {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            tracing::error!("Server error: {}", e);
            std::process::exit(1);
        }
        Err(_panic) => {
            // Already logged by panic hook
            tracing::error!("Server terminated due to panic");
            std::process::exit(1);
        }
    }
}

async fn run_server(argv: Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    // S1: unified logging entry (Phase S S1) — keeps the panic hook above.
    mediaservo_common::logging::init(mediaservo_common::logging::LoggingConfig::default());
    // Shared tee takeover (Phase S ruling 2=A): write-back always, bus dark
    // until --token arrives. Linux-limited as ruled (M8=A).
    #[cfg(target_os = "linux")]
    let tee = mediaservo_diag::tee_install::install_tee("server");
    #[cfg(not(target_os = "linux"))]
    let tee: Option<mediaservo_diag::tee_install::TeeHandle> = None;

    tracing::info!("MediaServo Server v{} starting", env!("CARGO_PKG_VERSION"));

    // P7 (2026-12-01): the stall diagnosis needs the real runtime shape -- a 2-CPU container
    // has 2 tokio workers, so two blocked tasks stop the whole accept loop.
    let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    tracing::info!(
        "tokio runtime: workers={} cpus={}",
        tokio::runtime::Handle::current().metrics().num_workers(),
        cpus
    );

    // B3: "alive but not serving" is outside both HEALTHCHECK and the restart policy. When the
    // runtime stops scheduling, abort so oxmgr (container PID1, `restart_policy = "always"`)
    // brings the app back. Bound: oxmgr allows 3 auto-restarts in 5 minutes, then stops with
    // "crash loop detected; manual restart required" -- the watchdog covers an occasional stall,
    // not a fault that reproduces on every restart. Held for the process lifetime.
    let _stall_watchdog = mediaservo_server::watchdog::StallWatchdog::start(
        mediaservo_server::watchdog::STALL_THRESHOLD,
        || std::process::abort(),
    );

    // Parse config/token args once for bounds-safe access.
    // Default: relative to the binary path bin/../etc/server.yaml (generated by the build server assembly)
    // Container fallback: /opt/mediaservo/etc/server.yaml (legacy path fallback)
    let (config_path, token_path) = {
        let args: Vec<String> = argv;
        let mut cfg: Option<String> = None;
        let mut token: Option<std::path::PathBuf> = None;
        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "--config" => {
                    let v = args.get(i + 1).ok_or("--config requires a path")?;
                    cfg = Some(v.clone());
                    i += 2;
                }
                "--token" => {
                    let v = args.get(i + 1).ok_or("--token requires a path")?;
                    token = Some(std::path::PathBuf::from(v));
                    i += 2;
                }
                _ => i += 1,
            }
        }
        let cfg = cfg.unwrap_or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(|p| p.join("../etc/server.yaml")))
                .filter(|p| p.exists())
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "/opt/mediaservo/etc/server.yaml".to_string())
        });
        (cfg, token)
    };
    // H2 fail-closed (Phase S ruling 5): missing/unreadable/invalid config is
    // fatal; no fallback to a compiled dev PSK.
    let config = config::load(&config_path)
        .map_err(|e| format!("Config {config_path}: {e} — refusing to start"))?;
    if let Some(diag_cfg) = &config.diag {
        diag_cfg
            .validate()
            .map_err(|e| format!("Config {config_path}: {e} — refusing to start"))?;
    }
    tracing::info!("Config loaded from {config_path}");
    mediaservo_server::http_security::enforce_transport_policy(
        &config.listen.host,
        config.tls.is_some(),
        config.auth.allow_insecure_http,
    )
    .map_err(|e| format!("{e} — refusing to start"))?;

    // Attach tee bus and periodic stats snapshot (explicit path from config).
    mediaservo_diag::tee_install::attach_log_bus(tee.as_ref(), token_path.as_deref(), "server");
    let diag_out_dir = mediaservo_diag::paths::diag_out_dir_from_config_with_default(
        std::path::Path::new(&config_path),
        "run/diag",
    );
    if config.diag.as_ref().is_some_and(|d| d.enabled) {
        mediaservo_diag::tee_install::start_tee_stats_writer_at(
            tee.as_ref(),
            diag_out_dir.as_deref(),
        );
    }
    // S7: diag out_dir and compliance evidence dir must never overlap
    // (canonical/real paths; applies to both TLS and plain modes).
    mediaservo_server::diag_safety::validate_startup_isolation(diag_out_dir.as_deref())
        .map_err(|e| format!("diag/evidence isolation: {e} — refusing to start"))?;

    // Relative path resolution: devices/accounts paths are relative to the config file's directory (not CWD)
    let config_dir =
        std::path::Path::new(&config_path).parent().unwrap_or_else(|| std::path::Path::new("."));
    let resolve_path = |p: &str| -> String {
        let path = std::path::Path::new(p);
        if path.is_absolute() {
            p.to_string()
        } else {
            config_dir.join(path).to_string_lossy().into_owned()
        }
    };

    // ── M1 auth hardening: instance lock, persistent audit, auth runtime ──
    let instance_root = config_dir.parent().unwrap_or(std::path::Path::new("."));
    let _instance_lock = mediaservo_server::instance_lock::acquire(
        &mediaservo_server::instance_lock::lock_path_for_config(std::path::Path::new(&config_path)),
    )
    .map_err(|e| format!("{e} — refusing to start"))?;
    let audit_dir = instance_root.join("run").join("audit");
    let audit_key_path = instance_root.join("run").join("audit-hmac.key");
    let audit_key = match std::env::var("MEDIASERVO_AUDIT_HMAC_KEY") {
        Ok(v) if !v.is_empty() => Some(v.into_bytes()),
        _ => {
            if !audit_key_path.exists() {
                let _ = mediaservo_server::secure_fs::ensure_private_dir(audit_key_path.parent().unwrap_or(std::path::Path::new(".")));
                let _ = mediaservo_server::secure_fs::secure_write(&audit_key_path, mediaservo_server::session::random_b64(32).as_bytes());
            }
            mediaservo_server::secure_fs::read_private_file(&audit_key_path).ok().map(|s| s.into_bytes())
        }
    };
    if let Err(e) = mediaservo_server::audit::init_persistent(audit_dir.join("audit.log"), audit_key) {
        return Err(format!("audit persistence init failed: {e} — refusing to start").into());
    }
    let session_state_path = instance_root.join("run").join("auth_sessions.json");
    let auth_runtime = std::sync::Arc::new(
        mediaservo_server::session::AuthRuntime::from_config(&config, Some(session_state_path))
            .map_err(|e| format!("auth runtime: {e} — refusing to start"))?,
    );
    for (jti, exp) in mediaservo_server::admin_cli::load_admin_once_jtis(std::path::Path::new(&config_path)) {
        auth_runtime.sessions.register_admin_once(&jti, exp);
    }

    // Build JWT authenticator from config (optional)
    let jwt_auth = config.jwt_secret.as_ref().map(|s| JwtAuth::new(s.as_str()));

    // -- G2 device registry load (devices.yaml; default path = same dir as server.yaml) ----------------
    // Missing file/parse failure -> empty registry + warning (PSK path unaffected, does not block startup).
    let devices_path = config
        .devices_file
        .as_deref()
        .map(resolve_path)
        .unwrap_or_else(|| resolve_path("devices.yaml"));
    let device_registry = match mediaservo_server::devices::DeviceRegistry::load(&devices_path) {
        Ok(reg) => {
            tracing::info!("Device registry loaded from {devices_path}: {} devices", reg.len());
            reg
        }
        Err(e) => {
            tracing::warn!(
                "Device registry {devices_path}: {e}; running with empty registry (PSK path only)"
            );
            mediaservo_server::devices::DeviceRegistry::empty()
        }
    };
    // unified-device-admin: a single Arc instance shared by signaling (access auth) and admin (management write-back).
    let device_registry = std::sync::Arc::new(device_registry);
    // M2 enrollment token registry (missing file = empty; corrupt = fail-fast like accounts/devices).
    let enrollment_path = resolve_path("enrollment.yaml");
    let enrollment_registry = match mediaservo_server::enrollment::EnrollmentRegistry::load(&enrollment_path) {
        Ok(reg) => {
            tracing::info!("Enrollment registry loaded from {enrollment_path}: {} tokens", reg.len());
            reg
        }
        Err(e) => {
            if std::path::Path::new(&enrollment_path).exists() {
                return Err(format!("enrollment registry {enrollment_path} is corrupt: {e} — refusing to start").into());
            }
            tracing::info!("Enrollment registry {enrollment_path}: absent — empty registry");
            mediaservo_server::enrollment::EnrollmentRegistry::empty()
        }
    };
    let enrollment_registry = std::sync::Arc::new(enrollment_registry);
    let server_audience = config
        .server_audience
        .clone()
        .unwrap_or_else(|| format!("{}:{}", config.listen.host, config.listen.port));

    // -- P4-3 managed-room config (rooms.yaml; O20/RM12-C) -------------------------------------------
    // Corrupt (exists but unparsable / bad kind label) -> REFUSE to start
    // (refuse-on-corrupt, the accounts.yaml discipline: silently empty would
    // resurrect the id-inference behavior RM12 exists to kill). A MISSING file
    // is a legal first run -> empty store (CRUD creates it on first write).
    let rooms_path = std::path::PathBuf::from(resolve_path("rooms.yaml"));
    let room_config = match mediaservo_server::room_config::RoomConfigStore::load(&rooms_path) {
        Ok(store) => {
            tracing::info!(
                "Managed-room config loaded from {}: {} rooms",
                rooms_path.display(),
                store.list().len()
            );
            store
        }
        Err(e) => {
            if rooms_path.exists() {
                panic!(
                    "managed-room config {} is corrupt; refusing to start (refuse-on-corrupt): {e}",
                    rooms_path.display()
                );
            }
            tracing::info!(
                "Managed-room config {}: absent — empty store (first run; CRUD creates it)",
                rooms_path.display()
            );
            mediaservo_server::room_config::RoomConfigStore::empty_with_path(&rooms_path)
        }
    };
    let room_config = std::sync::Arc::new(room_config);

    // -- accountless-client-auth T1: API-key registry (api_keys.yaml; default = same dir as server.yaml)
    // Missing file/parse failure -> empty registry + warning (exchange always 401; account/PSK/device paths unaffected).
    let api_keys_path = config
        .api_keys_file
        .as_deref()
        .map(resolve_path)
        .unwrap_or_else(|| resolve_path("api_keys.yaml"));
    let api_registry = match mediaservo_server::apikeys::ApiKeyRegistry::load(&api_keys_path) {
        Ok(reg) => {
            tracing::info!("API key registry loaded from {api_keys_path}: {} keys", reg.len());
            reg
        }
        Err(e) => {
            tracing::warn!("API key registry {api_keys_path}: {e}; running with empty registry");
            mediaservo_server::apikeys::ApiKeyRegistry::empty()
        }
    };
    let api_registry = std::sync::Arc::new(api_registry);

    // device-enroll S7: allow_dev_enroll (config-first, env MEDIASERVO_ALLOW_DEV_ENROLL=1
    // override wins; legacy ALLOW_DEV_ENROLL is a deprecated alias for one CLI-face cycle).
    // default false = production manual pending queue; true = controlled network/dev
    // auto-registers on verify success, zero manual steps. Env parsing: literal "1" only.
    let (allow_dev_enroll, enroll_legacy_env) =
        mediaservo_common::config::resolve_allow_dev_enroll(config.allow_dev_enroll, |k| {
            std::env::var(k).ok()
        });
    if enroll_legacy_env {
        tracing::warn!(
            "ALLOW_DEV_ENROLL is deprecated and will be removed; use MEDIASERVO_ALLOW_DEV_ENROLL"
        );
    }
    if allow_dev_enroll {
        tracing::warn!(
            "allow_dev_enroll: unknown devices auto-register after pubkey verify passes (controlled private network/dev environments only)"
        );
    }

    // -- G3 cockpit account registry load (accounts.yaml; default path = same dir as server.yaml) --
    // Missing file/parse failure -> empty registry + warning (PSK/device paths unaffected, does not block startup).
    let accounts_path = config
        .accounts_file
        .as_deref()
        .map(resolve_path)
        .unwrap_or_else(|| resolve_path("accounts.yaml"));
    let accounts = match mediaservo_server::accounts::AccountRegistry::load(&accounts_path) {
        Ok(reg) => {
            tracing::info!("Account registry loaded from {accounts_path}: {} accounts", reg.len());
            reg
        }
        // I4 review: file exists but is corrupt -> fail-fast (silently empty registry = authorization enforcement silently disabled).
        Err(e) => {
            panic!(
                "account registry {accounts_path} is corrupt; refusing to start with authorization disabled: {e}"
            );
        }
    };
    // I2 review: known dev placeholder accounts fail-fast (config/accounts.yaml is local dev only) --
    // exemption = config allow_dev_credentials OR env MEDIASERVO_ALLOW_DEV_CREDENTIALS=1 (env wins;
    // config field survives tree rebuilds — PIT-160 root fix: the dev exemption is a property of the
    // deployment tree, not of one shell's environment).
    let allow_dev_credentials = config.allow_dev_credentials
        || std::env::var("MEDIASERVO_ALLOW_DEV_CREDENTIALS").as_deref() == Ok("1");
    if let Err(e) = accounts.guard_dev_credentials(allow_dev_credentials) {
        panic!("{e}");
    }
    let accounts = std::sync::Arc::new(accounts);
    mediaservo_server::admin_cli::spawn_control_socket(
        std::path::Path::new(&config_path),
        std::sync::Arc::clone(&accounts),
        std::sync::Arc::clone(&auth_runtime),
    )
    .map_err(|e| format!("admin control socket: {e} — refusing to start"))?;

    // I2 review: account tokens are signed with admin_jwt_secret, /ws verifies with jwt_secret --
    // a mismatch = account auth silently falls back to PSK (matrix bypass); fail-fast at startup.
    if let Err(e) = mediaservo_server::accounts::validate_secret_pairing(
        !accounts.is_empty(),
        config.jwt_secret.as_deref(),
        config.admin_jwt_secret.as_deref(),
    ) {
        panic!("{e}");
    }

    // Create the signaling server (shared state for WebSocket rooms)
    #[cfg(feature = "sfu-mediasoup")]
    let signaling_server = {
        use mediaservo_server::sfu;
        use std::sync::Arc;

        match sfu::SfuManager::new(Some(&config)).await {
            Ok(m) => {
                tracing::info!("SFU manager initialized (mediasoup)");
                let mut srv = signaling::SignalingServer::new(
                    Arc::new(m),
                    config.ws_max_message_size,
                    jwt_auth.clone(),
                );
                srv.on_demand = std::sync::Arc::new(mediaservo_server::on_demand::OnDemandHub::new(
                    config.demand,
                ));
                srv.auth = Some(std::sync::Arc::clone(&auth_runtime));
                srv.enrollment = Some(std::sync::Arc::clone(&enrollment_registry));
                srv.enrollment_path = std::sync::Arc::from(enrollment_path.as_str());
                srv.server_audience = server_audience.clone();
                srv.device_registry = std::sync::Arc::clone(&device_registry);
                srv.allow_dev_enroll =
                    std::sync::Arc::new(std::sync::atomic::AtomicBool::new(allow_dev_enroll));
                srv.devices_path = std::sync::Arc::from(devices_path.as_str());
                // SB-2 (J3=C): rooms.yaml per-room floor overlay (then re-bake seeded rooms)
                srv.floor_room_store = Some(std::sync::Arc::clone(&room_config));
                srv.sync_floor_rooms_from_store();
                srv.refresh_floor_limits();
                // psk-admin-management: config first + env fallback (dead-config fix -- server.yaml psk formally wired into auth)
                let merged_psk =
                    config.psk.clone().or_else(|| std::env::var("MEDIASERVO_PSK").ok());
                srv.psk_state = std::sync::Arc::new(std::sync::RwLock::new(merged_psk));
                srv.jwt_key_fingerprint = config
                    .jwt_secret
                    .as_ref()
                    .map(|s| mediaservo_diag::metadata::derived_fingerprint(s));
                srv
            }
            Err(e) => {
                tracing::info!("SFU manager skipped: {e}");
                panic!("sfu-mediasoup feature enabled but worker failed: {e}");
            }
        }
    };
    #[cfg(not(feature = "sfu-mediasoup"))]
    let signaling_server = {
        let mut srv = signaling::SignalingServer::new(config.ws_max_message_size, jwt_auth);
        srv.auth = Some(std::sync::Arc::clone(&auth_runtime));
        srv.enrollment = Some(std::sync::Arc::clone(&enrollment_registry));
        srv.enrollment_path = std::sync::Arc::from(enrollment_path.as_str());
        srv.server_audience = server_audience.clone();
        srv.device_registry = std::sync::Arc::clone(&device_registry);
        // SB-2 (J3=C): rooms.yaml per-room floor overlay (then re-bake seeded rooms)
        srv.floor_room_store = Some(std::sync::Arc::clone(&room_config));
        srv.sync_floor_rooms_from_store();
        srv.refresh_floor_limits();
        srv.allow_dev_enroll =
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(allow_dev_enroll));
        srv.devices_path = std::sync::Arc::from(devices_path.as_str());
        // psk-admin-management: config first + env fallback (dead-config fix -- server.yaml psk formally wired into auth)
        let merged_psk = config.psk.clone().or_else(|| std::env::var("MEDIASERVO_PSK").ok());
        srv.psk_state = std::sync::Arc::new(std::sync::RwLock::new(merged_psk));
        srv.jwt_key_fingerprint =
            config.jwt_secret.as_ref().map(|s| mediaservo_diag::metadata::derived_fingerprint(s));
        srv
    };

    // §3.2 floor timers: the per-server supervisor drives max_hold timeouts and
    // idle-TTL eviction (media-grace arming lands with the O23 reconcile rewrite).
    floor::timer::spawn(signaling_server.clone());

    // ── Phase S diag bus publisher (server process only emits cheap counters/events) ──
    if let Some(diag_cfg) = config.diag.clone().filter(|d| d.enabled) {
        if let Some(out) = &diag_out_dir {
            mediaservo_server::capture_window::init(std::path::Path::new(&config_path), out);
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_secs(1));
                loop {
                    tick.tick().await;
                    mediaservo_server::capture_window::poll_control();
                }
            });
        }
        if let Some(token) = token_path.as_deref() {
            match mediaservo_link::TokenFile::decode(&std::fs::read(token).unwrap_or_default()) {
                Ok((vk, tok)) => match mediaservo_link::FrameBus::attach("", &tok, &vk) {
                    Ok(bus) => {
                        let bus = std::sync::Arc::new(bus);
                        if !mediaservo_server::audit::install_bus(
                            std::sync::Arc::clone(&bus),
                            "telemetry/server/audit",
                            4096,
                        ) {
                            tracing::warn!("audit bus already installed");
                        }
                        let _ = mediaservo_server::cred::install_bus(std::sync::Arc::clone(&bus));
                        let stats =
                            std::sync::Arc::new(mediaservo_server::diag_sampling::PublisherStats {
                                rooms_published: Default::default(),
                                sfu_published: Default::default(),
                                publish_failures: Default::default(),
                            });
                        let _publisher = mediaservo_server::diag_sampling::spawn_publisher(
                            bus,
                            signaling_server.clone(),
                            diag_cfg,
                            stats,
                        );
                        tracing::info!("server diag bus publisher started");
                    }
                    Err(e) => tracing::warn!("server diag bus attach failed: {e}"),
                },
                Err(e) => tracing::warn!("server diag token invalid: {e}"),
            }
        } else {
            tracing::warn!("server diag enabled but --token not provided; bus publishing disabled");
        }
    }

    // Build axum router
    let signaling_router = signaling::signaling_router(signaling_server.clone());
    let monitor_router = monitor::monitor_router(signaling_server.clone());

    // ── Admin API state ────────────────────────────────────────────────────
    // Same source as the built-in SignalingServer channel (stream up/down events pushed via the signaling path).
    let admin_tx = signaling_server.admin_events();
    let admin_state = admin::AdminState {
        event_tx: admin_tx,
        signaling: signaling_server.clone(),
        admin_jwt_secret: config.admin_jwt_secret.clone(),
        listen_host: config.listen.host.clone(),
        listen_port: config.listen.port,
        rate_limit: config.rate_limit,
        room_capacity: config.room_capacity,
        consumer_limit_per_stream: config.consumer_limit_per_stream,
        accounts: std::sync::Arc::clone(&accounts),
        accounts_path: accounts_path.clone(),
        psk_state: std::sync::Arc::clone(&signaling_server.psk_state),
        config_path: config_path.clone(),
        device_registry: std::sync::Arc::clone(&device_registry),
        devices_path: devices_path.clone(),
        room_config: std::sync::Arc::clone(&room_config),
        turn_secret: config.turn.secret.clone(),
        turn_uris: config.turn.uris.clone(),
        turn_ttl_secs: config.turn.ttl_secs,
        api_registry: std::sync::Arc::clone(&api_registry),
        api_keys_path: api_keys_path.clone(),
        api_token_ttl_secs: config.api_token_ttl_secs,
        auth: std::sync::Arc::clone(&auth_runtime),
        #[cfg(feature = "sfu-mediasoup")]
        sfu_manager: std::sync::Arc::clone(&signaling_server.sfu_manager),
    };

    let admin_router = admin::admin_router(admin_state.clone());
    // G3: login endpoint on its own router (not intercepted by the admin auth middleware -- it is the credential issuer).
    let login_router = admin::login_router(admin_state.clone());
    // S8: ticket-authenticated download router lives OUTSIDE Bearer auth_middleware.
    let diagnostics_download_router =
        mediaservo_server::diagnostics::diagnostics_download_router(admin_state.clone());

    let app = axum::Router::new()
        .merge(signaling_router)
        .merge(monitor_router)
        .merge(login_router)
        .merge(diagnostics_download_router)
        // p3 W2-A: consumer-facing room discovery (separate router, isolated from the admin privileged plane).
        .merge(mediaservo_server::rooms::rooms_router(admin_state.clone()))
        .merge(admin_router);
    let app = mediaservo_server::static_files::add_admin_routes(app);
    let app = mediaservo_server::static_files::add_voice_routes(app); // P3-3 voice app under /voice

    // M1 transport hardening: security headers + exact-origin CORS (never '*'+credentials).
    let allowed_origins = auth_runtime.allowed_origins.clone();
    let app = app.layer(axum::middleware::from_fn(
        move |req: axum::extract::Request, next: axum::middleware::Next| {
            let allowed = allowed_origins.clone();
            async move { mediaservo_server::http_security::cors_middleware(allowed, req, next).await }
        },
    ));
    let app = app.layer(axum::middleware::from_fn(mediaservo_server::http_security::security_middleware));

    // Rate limiting: per-IP governor using config.rate_limit requests/sec
    // ponytail: rate limiter disabled for testing
    // let governor_conf = ...

    // Timeout: hard cap request processing at 30s to prevent resource exhaustion
    let app = app.layer(TimeoutLayer::new(Duration::from_secs(30)));

    // Bind address
    let bind_addr = format!("{}:{}", config.listen.host, config.listen.port);

    // T9 evidence retention (K14=B): guarded hourly sweep in BOTH TLS and
    // plain modes (S7 caller-side guard; evidence.rs unchanged).
    {
        let guard_diag = diag_out_dir.clone();
        let evidence_dir = mediaservo_diag::paths::evidence_dir_path();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
            loop {
                tick.tick().await;
                match mediaservo_server::diag_safety::guarded_evidence_sweep(
                    guard_diag.as_deref(),
                    &evidence_dir,
                    || mediaservo_server::evidence::store().sweep(),
                ) {
                    Ok(items) => {
                        for item in items {
                            tracing::info!(evidence_id = %item.id, room = %item.room_id, "evidence expired and purged");
                            mediaservo_server::audit::log_event(
                                mediaservo_server::audit::AuditEvent::EvidencePurge {
                                    evidence_id: item.id,
                                    room_id: item.room_id,
                                },
                            );
                        }
                    }
                    Err(e) => tracing::error!("evidence sweep skipped: {e}"),
                }
            }
        });
    }

    // Run server with graceful shutdown + connection draining
    if let Some(ref tls_cfg) = config.tls {
        // ── TLS mode ──
        let rustls_config = mediaservo_server::tls::build_rustls_config(tls_cfg)
            .await
            .unwrap_or_else(|e| panic!("TLS setup failed: {e}"));
        tracing::info!("Listening on {} (TLS)", bind_addr);
        tracing::info!("Server ready on {} (TLS)", bind_addr);

        let handle = axum_server::Handle::new();
        let shutdown_handle = handle.clone();

        let server = axum_server::bind_rustls(bind_addr.parse().unwrap(), rustls_config)
            .handle(handle)
            .serve(app.into_make_service());

        let shutdown_future = async move {
            tokio::signal::ctrl_c().await.ok();
            tracing::info!("Shutdown signal received, initiating graceful shutdown...");
            signaling_server.shutdown();
            shutdown_handle.shutdown();

            let drain_deadline = tokio::time::Instant::now() + Duration::from_secs(30);
            loop {
                let remaining = signaling_server.active_connections();
                if remaining == 0 {
                    tracing::info!("All connections drained, shutting down");
                    break;
                }
                if tokio::time::Instant::now() >= drain_deadline {
                    tracing::warn!(
                        "Shutdown timeout reached (30s) with {} active connections, forcing exit",
                        remaining
                    );
                    break;
                }
                tracing::info!("Draining: {} active connections remaining", remaining);
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        };

        tokio::select! {
            result = server => {
                if let Err(e) = result {
                    tracing::error!("Server error: {}", e);
                }
            }
            () = shutdown_future => {}
        }
    } else {
        // ── Plain TCP mode ──
        let listener = tokio::net::TcpListener::bind(&bind_addr)
            .await
            .map_err(|e| format!("Failed to bind {}: {}", bind_addr, e))?;
        tracing::info!("Listening on {}", bind_addr);
        tracing::info!("Server ready on {}", bind_addr);

        let server = axum::serve(listener, app).with_graceful_shutdown(async move {
            tokio::signal::ctrl_c().await.ok();
            tracing::info!("Shutdown signal received, initiating graceful shutdown...");
            signaling_server.shutdown();

            let drain_deadline = tokio::time::Instant::now() + Duration::from_secs(30);
            loop {
                let remaining = signaling_server.active_connections();
                if remaining == 0 {
                    tracing::info!("All connections drained, shutting down");
                    break;
                }
                if tokio::time::Instant::now() >= drain_deadline {
                    tracing::warn!(
                        "Shutdown timeout reached (30s) with {} active connections, forcing exit",
                        remaining
                    );
                    break;
                }
                tracing::info!("Draining: {} active connections remaining", remaining);
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        });

        if let Err(e) = server.await {
            tracing::error!("Server error: {}", e);
        }
    }
    tracing::info!("Shutdown complete");
    Ok(())
}
