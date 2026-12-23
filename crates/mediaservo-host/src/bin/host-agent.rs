//! host-agent: signaling gateway (Task D1, D-H6) -- each host process connects to the local port over WS,
//! the agent aggregates them onto a single WS to the server (one session per vehicle). Protocol semantics: [`mediaservo_host::gateway`].
//!
//! Usage: `host-agent [--port <local port>] [--remote <ws url>] [--psk <psk>] [--room <vehicle room>]`
//! Defaults: port 17980; remote/psk come from `SFU_E2E_WS_URL`/`SFU_E2E_PSK` (default
//! `ws://127.0.0.1:9800/ws` / `mediaservo-dev`, aligned with the streamer/e2e convention); room defaults to
//! `vehicle` (wired in through the host.yaml config since D3).
//!
//! E1-E3 monitoring (topology/data-flow/signaling + status reporting) is driven by [`spawn_status_reporter`]
//! as a single loop (since E3 it replaces the standalone E1/E2 loops; behavior and logs unchanged).
//!
//! T1b3 (k2/k11/EX-3): all three config bells (push-immediate, file-watch, boot) execute through
//! [`mediaservo_host::config_core`] -- the file write is the bell, the core is the executor.

#![deny(clippy::print_stdout, clippy::print_stderr)]

use mediaservo_common::path_safe;
use mediaservo_common::protocol::{CameraState, CameraStatusJson};
use mediaservo_host::config_core::{
    self, ExecuteOpts, Outcome, Topology, WatchAction, file_hash, short12, watch_tick,
};
use mediaservo_host::gateway::{GatewayConfig, GatewayHandle, run_gateway};
use mediaservo_host::init_logging;
use mediaservo_host::monitor::signal::{
    STATUS_INTERVAL, sanitize_apply_error, spawn_status_reporter,
};
use mediaservo_link::{CapabilityToken, Ed25519VerifyingKey};
#[cfg(target_os = "linux")]
use mediaservo_link::{ConsumerPolicy, Ed25519SigningKey, LocalAuthPolicy, LocalAuthServer};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
const USAGE: &str = "Usage: host-agent [--port <local port>] [--remote <ws url>] [--psk <psk>] [--room <room>] [--config <host.yaml>] [--token <token file>]";
fn parse_args() -> Result<(GatewayConfig, Option<String>, Option<String>), String> {
    let mut cfg = GatewayConfig::default();
    let mut config_path: Option<String> = None;
    let mut token_path: Option<String> = None;
    let mut args = path_safe::utf8_args_tail().unwrap_or_else(|e| fail_exit(&e, 2)).into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                cfg.local_port = args
                    .next()
                    .ok_or("--port missing value")?
                    .parse()
                    .map_err(|e| format!("--port invalid: {e}"))?
            }
            "--remote" => cfg.remote_url = args.next().ok_or("--remote missing value")?,
            "--psk" => cfg.psk = args.next().ok_or("--psk missing value")?,
            "--room" => cfg.room = args.next().ok_or("--room missing value")?,
            "--config" => config_path = Some(args.next().ok_or("--config missing value")?),
            "--token" => token_path = Some(args.next().ok_or("--token missing value")?),
            _ => return Err(format!("unknown argument: {arg}\n{USAGE}")),
        }
    }
    // Environment variable defaults (aligned with the field/e2e_sfu external-server convention)
    if cfg.remote_url == "ws://127.0.0.1:9800/ws" {
        cfg.remote_url = std::env::var("SFU_E2E_WS_URL").unwrap_or_else(|_| cfg.remote_url.clone());
    }
    if cfg.psk == "mediaservo-dev" {
        cfg.psk = std::env::var("SFU_E2E_PSK").unwrap_or_else(|_| cfg.psk.clone());
    }
    Ok((cfg, config_path, token_path))
}

#[cfg(target_os = "linux")]
fn uid_for(user: &str) -> Option<u32> {
    let c = std::ffi::CString::new(user).ok()?;
    // SAFETY: valid NUL-terminated user name; NULL result = no such user.
    let pw = unsafe { libc::getpwnam(c.as_ptr()) };
    if pw.is_null() { None } else { Some(unsafe { (*pw).pw_uid }) }
}

#[cfg(target_os = "linux")]
fn gid_for(group: &str) -> Option<u32> {
    let c = std::ffi::CString::new(group).ok()?;
    // SAFETY: valid NUL-terminated group name; NULL result = no such group.
    let gr = unsafe { libc::getgrnam(c.as_ptr()) };
    if gr.is_null() { None } else { Some(unsafe { (*gr).gr_gid }) }
}

/// Cross-user access (PLAN §1.9.11 ruling 16): root chowns the socket to the shared group and opens 0660;
/// non-root keeps 0600 (same-uid only) and logs the failure instead of silently widening access.
#[cfg(target_os = "linux")]
fn share_socket(socket: &Path, group: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let gid = gid_for(group).ok_or_else(|| format!("group {group} not found"))?;
    let path = std::ffi::CString::new(socket.to_string_lossy().as_bytes())
        .map_err(|e| format!("socket path: {e}"))?;
    // SAFETY: valid NUL-terminated path; -1 uid = keep owner, gid from getgrnam.
    if unsafe { libc::chown(path.as_ptr(), !0, gid) } != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o660))
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
fn start_local_auth(dir: Option<&Path>, cfg: &str) -> Option<LocalAuthServer> {
    let dir = dir?;
    let sec = match mediaservo_host::translate::security_config_dir(cfg, Some(dir)) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("local auth disabled: {e}");
            return None;
        }
    };
    if sec.consumers.is_empty() {
        return None;
    }
    let key_path = dir.join("etc").join("link").join("signing.pem");
    let key_bytes = match std::fs::read(&key_path) {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!(path = %key_path.display(), "local auth disabled: signing key: {e}");
            return None;
        }
    };
    let mut consumers = Vec::new();
    for c in sec.consumers {
        match uid_for(&c.user) {
            Some(uid) => {
                consumers.push(ConsumerPolicy { uid, role: c.role, wire_versions: c.wire_versions })
            }
            None => {
                tracing::warn!(user = %c.user, name = %c.name, "local auth consumer skipped: user not found")
            }
        }
    }
    if consumers.is_empty() {
        return None;
    }
    let run = dir.join("run");
    if let Err(e) = std::fs::create_dir_all(&run) {
        tracing::warn!(path = %run.display(), "local auth disabled: run dir: {e}");
        return None;
    }
    let socket = run.join("link-auth.sock");
    // Cross-user consumers without a shared group would connect-fail; say so instead of leaving it implicit.
    let cross_user = consumers.iter().any(|c| c.uid != unsafe { libc::geteuid() });
    if cross_user && sec.socket_group.is_none() {
        tracing::warn!(
            "local auth has other-uid consumers but security.socket_group is unset; only same-uid can connect"
        );
    }
    match LocalAuthServer::start(
        &socket,
        LocalAuthPolicy::new(consumers, 3600),
        Ed25519SigningKey::from_pem(&key_bytes),
    ) {
        Ok(server) => {
            if let Some(group) = sec.socket_group.as_deref() {
                match share_socket(&socket, group) {
                    Ok(()) => {
                        tracing::info!(socket = %socket.display(), group, "local auth socket shared via group")
                    }
                    Err(e) => {
                        tracing::warn!(socket = %socket.display(), group, "local auth socket share failed: {e}")
                    }
                }
            }
            tracing::info!(socket = %socket.display(), "local auth endpoint ready");
            Some(server)
        }
        Err(e) => {
            tracing::warn!("local auth disabled: {e}");
            None
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn start_local_auth(_dir: Option<&Path>, _cfg: &str) -> Option<()> {
    None
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let tee: Option<Arc<mediaservo_host::TeeHandle>> = init_logging("agent").map(Arc::new);
    let (mut cfg, config_path, token_path) = match parse_args() {
        Ok(c) => c,
        Err(e) => fail_exit(&e, 2),
    };
    // G4: the instance directory (--config <dir>/etc/host.yaml -> <dir>; basis for oxfile/backup/identity)
    let config_dir = config_path
        .as_deref()
        .map(PathBuf::from)
        .and_then(|p| p.parent().and_then(|etc| etc.parent().map(Path::to_path_buf)));
    // device-enroll T6: device identity = identity.json(device_id) + signing.pem (public key fingerprint).
    // When both are present, the remote Join goes through the signature-verification chain; missing identity.json / missing or corrupt PEM ->
    // warn and fall back to PSK only (behavior = the old version without identity.json).
    if let Some(dir) = &config_dir {
        match mediaservo_host::identity::load_device_identity(dir) {
            Ok(Some(ident)) => {
                tracing::info!(device_id = %ident.device_id, pubkey = %ident.pubkey_b64, "device identity loaded (public key fingerprint admission)");
                cfg.device = Some(ident);
                if let Ok(Some(meta)) = mediaservo_host::identity::load_identity_meta(dir) {
                    cfg.device_name = meta.device_name;
                    cfg.device_note = meta.device_note;
                }
            }
            Ok(None) => {
                tracing::warn!(path = %dir.join(mediaservo_host::identity::IDENTITY_FILE).display(), "device identity missing -- the remote connection uses PSK auth")
            }
            Err(e) => tracing::warn!(
                "{e} -- device identity unavailable, the remote connection uses PSK auth"
            ),
        }
    } else {
        tracing::warn!(
            "--config not provided (the instance directory cannot be derived) -- device identity not loaded, the remote connection uses PSK auth"
        );
    }
    // E1 topology monitoring: the expected state from host.yaml (empty by default -> fixed-process expectations only + a warning)
    let host_toml = match &config_path {
        Some(p) => match std::fs::read_to_string(p) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!(path = %p, "failed to read host.yaml: {e} -- topology expectations are fixed processes only");
                String::new()
            }
        },
        None => {
            tracing::warn!(
                "--config not provided, topology expectations are fixed processes only (capturer/streamer expectations need host.yaml)"
            );
            String::new()
        }
    };
    // E1 review: the grace window starts at process startup (the main entry, including the slow gateway-connect window), not after the monitor task starts
    let _auth_server = start_local_auth(config_dir.as_deref(), &host_toml);
    let monitor_started = std::time::Instant::now();
    let (port, gateway) = run_gateway(cfg).await.map_err(std::io::Error::other)?;
    tracing::info!(port, "host-agent gateway ready");
    // E2 data-flow monitoring token (default -> skipped; enabled once the deployed oxfile issues a Monitor-role token)
    let token: Option<(CapabilityToken, Ed25519VerifyingKey)> = match &token_path {
        Some(p) => match std::fs::read(p) {
            Ok(b) => match mediaservo_link::TokenFile::decode(&b) {
                Ok((vk, tok)) => Some((tok, vk)),
                Err(e) => {
                    tracing::warn!(path = %p, "invalid token: {e} -- data-flow monitoring skipped");
                    None
                }
            },
            Err(e) => {
                tracing::warn!(path = %p, "failed to read token: {e} -- data-flow monitoring skipped");
                None
            }
        },
        None => {
            tracing::warn!(
                "--token not provided, data-flow monitoring skipped (topology monitoring is unaffected)"
            );
            None
        }
    };

    // Blackbox log channel: attached AFTER the boot config pass (host-upgrade-safety T1)
    // so the agent's own FrameBus/log-bus node cannot be torn down by its own boot cleanup.
    // Ruling 19=A: publish tee counters to <diag.out_dir>/tee-agent.stats (stats writer does
    // not touch the bus, safe to start before attach).
    mediaservo_host::start_tee_stats_writer(
        tee.as_deref(),
        config_path.as_deref().map(std::path::Path::new),
    );
    // E1-E3: topology + data-flow + signaling monitoring + StatusReport reporting (single loop, 5s)
    // E4: the config version (= the most recent ConfigPush.version after a successful apply; associated in StatusReport)
    // F1: restore from the etc/host.yaml.bak-<version> backup at startup -- the agent is watched by oxfile
    // and the version must not reset to zero after a restart (contract binding the applied on-disk version to the report).
    let config_version = Arc::new(AtomicU64::new(
        config_dir.as_deref().map(mediaservo_host::translate::recover_config_version).unwrap_or(0),
    ));
    // CC41/CC15: in-memory apply outcome (no persistence) + one-shot stopped roster diff.
    let apply_state = Arc::new(ApplyState::new(config_dir.as_deref()));
    // T1b3 (EX-3): boot config pass BEFORE the bells go live -- pending-commit fast path first,
    // full core only when the ledger disagrees with the on-disk fingerprint. Blocking (subprocess +
    // flock waits) => spawn_blocking even though startup is serial by construction.
    if let Some(dir) = &config_dir {
        let d = dir.clone();
        let state = apply_state.clone();
        if let Err(e) = tokio::task::spawn_blocking(move || boot_config_pass(&d, &state)).await {
            tracing::error!("boot config pass join failed: {e}");
        }
    }
    // T1: attach the log bus only after the boot config pass completed.
    mediaservo_host::attach_log_bus(
        tee.as_deref(),
        token_path.as_deref().map(std::path::Path::new),
        "agent",
    );
    // E4: the cloud config apply loop (polls the gateway every 500ms for a pending ConfigPush; the latest wins over older)
    // T1b3 (k2): plus the agent-owned file-watch bell for local edits (2s sampling, debounce).
    match &config_dir {
        Some(dir) => {
            spawn_config_applier(
                gateway.clone(),
                dir.clone(),
                config_version.clone(),
                apply_state.clone(),
                tee.clone(),
                token_path.as_deref().map(std::path::PathBuf::from),
            );
            spawn_config_watcher(
                dir.clone(),
                apply_state.clone(),
                tee.clone(),
                token_path.as_deref().map(std::path::PathBuf::from),
            );
        }
        None => tracing::warn!(
            "--config not provided (<dir>/etc/host.yaml cannot be derived) -- cloud config push disabled"
        ),
    }
    spawn_status_reporter(
        host_toml,
        monitor_started,
        token,
        gateway,
        STATUS_INTERVAL,
        config_version,
        config_dir,
        apply_state.last_apply_error.clone(),
        apply_state.stopped_events.clone(),
    );
    wait_shutdown().await;
    Ok(())
}

/// Pure Residue log message with the unified CLI hint appended (P5=A). Kept
/// separate so tests can assert hint presence without tracing capture.
fn residue_log_message(
    bell: &str,
    dir: &Path,
    survivors: &[mediaservo_host::conflict::SurvivorInfo],
) -> String {
    let prog = mediaservo_common::brand::media_brand().product.to_string();
    let hint = mediaservo_host::residue::residue_hint(&prog, dir);
    format!(
        "config-core ({bell}): refused-residue -- {} survivor(s) still alive: {survivors:?} | {hint}",
        survivors.len()
    )
}

/// Shared outcome audit for the three config bells (push / local / boot).
/// NoOp carries the "already current" meaning: the in-lock fingerprint re-check inside the core
/// is the correctness boundary, so a bell-level short-circuit is always honest to log.
fn log_core_outcome(bell: &str, dir: &Path, o: &Outcome) {
    match o {
        Outcome::Applied { hash } => {
            tracing::info!(hash = short12(hash), "config-core ({bell}): applied")
        }
        Outcome::NoOp { hash } => {
            tracing::info!(hash = short12(hash), "config-core ({bell}): config already current")
        }
        Outcome::Refused { reason } => tracing::error!("config-core ({bell}): refused -- {reason}"),
        Outcome::Residue { survivors } => {
            tracing::error!("{}", residue_log_message(bell, dir, survivors));
        }
    }
}

/// E4: the cloud config apply loop -- polls the gateway for a pending ConfigPush (500ms; the latest wins over older).
/// T1b3 (k2): the push-immediate bell runs the config-core instead of the raw `oxmgr_apply` bypass:
/// `handle_config_push` (validate -> backup -> atomic write) stays the BELL (the write is the fact),
/// the core is the EXECUTOR (teardown gate, staging, ledger). ConfigVersion advances ONLY on
/// Applied/NoOp -- a Refused/Residue keeps the old version in StatusReport so the cloud sees the
/// push did not land (honest reporting; ConfigPush stays one-way: the ack is the heartbeat echo).
/// camera-chain S6 CC41: in-memory apply outcome + old-roster diff (zero persistence).
struct ApplyState {
    last_apply_error: Arc<Mutex<Option<String>>>,
    stopped_events: Arc<Mutex<Vec<CameraStatusJson>>>,
    last_roster: Mutex<Vec<String>>,
}

impl ApplyState {
    fn new(dir: Option<&Path>) -> Self {
        let roster = dir.and_then(|d| read_source_roster(d).ok()).unwrap_or_default();
        Self {
            last_apply_error: Arc::new(Mutex::new(None)),
            stopped_events: Arc::new(Mutex::new(Vec::new())),
            last_roster: Mutex::new(roster),
        }
    }

    /// Apply success clears last_apply_error; apply failure records the redacted/truncated reason.
    fn note(&self, dir: &Path, result: &Result<Outcome, String>) {
        match result {
            Ok(Outcome::Applied { .. }) | Ok(Outcome::NoOp { .. }) => {
                *self.last_apply_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
                match read_source_roster(dir) {
                    Ok(new_roster) => {
                        let old =
                            self.last_roster.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        let removed = removed_sources(&old, &new_roster);
                        if !removed.is_empty() {
                            self.stopped_events
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .extend(removed);
                        }
                        *self.last_roster.lock().unwrap_or_else(|e| e.into_inner()) = new_roster;
                    }
                    Err(e) => tracing::warn!("apply roster diff skipped: {e}"),
                }
            }
            Ok(Outcome::Refused { reason }) => self.note_failure(dir, reason),
            Ok(Outcome::Residue { survivors }) => {
                let detail =
                    format!("refused-residue: {} survivor(s) still alive", survivors.len());
                self.note_failure(dir, &detail);
            }
            Err(e) => self.note_failure(dir, e),
        }
    }

    fn note_failure(&self, dir: &Path, raw: &str) {
        let clean = sanitize_apply_error(dir, raw);
        *self.last_apply_error.lock().unwrap_or_else(|e| e.into_inner()) = Some(clean);
    }
}

fn read_source_roster(dir: &Path) -> Result<Vec<String>, String> {
    let cfg = std::fs::read_to_string(dir.join("etc").join("host.yaml"))
        .map_err(|e| format!("read host.yaml failed: {e}"))?;
    Ok(mediaservo_host::translate::camera_configs(&cfg)?.into_iter().map(|c| c.id).collect())
}

fn removed_sources(old: &[String], new: &[String]) -> Vec<CameraStatusJson> {
    old.iter()
        .filter(|id| !new.contains(id))
        .map(|id| CameraStatusJson {
            id: id.clone(),
            state: CameraState::Stopped,
            reason: None,
            message: Some("removed from config".into()),
        })
        .collect()
}

/// Re-attach the tee log bus after a successful AgentRun apply (replaceable slot).
/// Refused/Residue/Err outcomes keep the existing bus untouched.
fn reattach_after_apply(
    outcome: &Result<Outcome, String>,
    tee: Option<&Arc<mediaservo_host::TeeHandle>>,
    token_path: Option<&Path>,
) {
    let applied = matches!(outcome, Ok(Outcome::Applied { .. }));
    if applied && let Some(tee) = tee
        && let Some(token) = token_path
        && let Err(e) = tee.attach_bus(token)
    {
        tracing::warn!(path = %token.display(), "tee bus re-attach after apply failed: {e}");
    }
}

fn spawn_config_applier(
    handle: GatewayHandle,
    dir: PathBuf,
    config_version: Arc<AtomicU64>,
    state: Arc<ApplyState>,
    tee: Option<Arc<mediaservo_host::TeeHandle>>,
    token_path: Option<PathBuf>,
) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        loop {
            tick.tick().await;
            let Some(push) = handle.take_config_push() else { continue };
            let v = match mediaservo_host::translate::handle_config_push(
                &dir,
                config_version.load(Ordering::Relaxed),
                &push,
            ) {
                Ok(v) => v,
                Err(reason) => {
                    state.note_failure(&dir, &reason);
                    let version = match &push {
                        mediaservo_common::protocol::SignalingMessage::ConfigPush {
                            version,
                            ..
                        } => *version,
                        _ => 0,
                    };
                    tracing::warn!(version, "ConfigPush rejected: {reason}");
                    continue;
                }
            };
            let dir2 = dir.clone();
            let res = tokio::task::spawn_blocking(move || {
                config_core::execute(
                    &dir2,
                    Topology::AgentRun,
                    false,
                    &ExecuteOpts { origin: "push", actor: None },
                )
            })
            .await;
            let outcome = match res {
                Ok(r) => r,
                Err(e) => Err(format!("join failed: {e}")),
            };
            state.note(&dir, &outcome);
            match &outcome {
                Ok(o) => {
                    if matches!(o, Outcome::Applied { .. } | Outcome::NoOp { .. }) {
                        config_version.store(v, Ordering::Relaxed);
                        // T1b5 (k8): the cloud belief lands only when the push went live;
                        // refused pushes keep the previous last_push (honest conflict lamp).
                        if let Err(e) = config_core::record_push(&dir, None) {
                            tracing::error!("config-core (push): last_push record failed: {e}");
                        }
                    }
                    log_core_outcome("push", &dir, o);
                }
                Err(e) => tracing::error!(version = v, "config-core (push) failed: {e}"),
            }
            reattach_after_apply(&outcome, tee.as_ref(), token_path.as_deref());
        }
    });
}

/// T1b3 (k2): the file-watch bell -- local edits to etc/host.yaml are picked up without the
/// cloud (2s sampling, [`watch_tick`] debounce: two equal samples differing from the baseline).
/// On trigger the same AgentRun core executes (origin="local"); the core's flock serializes it
/// against the push bell. This is the agent side of "edit the file on the vehicle, then apply": with the
/// vendor oxmgr watch retired (T1b7), this bell is the sole local-edit path — the core owns every change
/// class (content and roster) via fingerprint-gated teardown+fresh.
/// Pure file-watch sample step: feed one raw hash sample through the debounce
/// machine and update prev/baseline. `Some(raw_hash)` means a change was
/// confirmed and the caller should run config-core (whose static fingerprint
/// decides NoOp vs real apply). Extracted for deterministic tests (no 2s sleep).
fn process_watch_sample(
    sample: Option<String>,
    prev: &mut Option<String>,
    baseline: &mut String,
) -> Option<String> {
    let next = sample.clone();
    let action = watch_tick(sample, prev.take(), baseline);
    *prev = next;
    match action {
        WatchAction::Trigger(hash) => {
            *baseline = hash.clone();
            Some(hash)
        }
        _ => None,
    }
}

fn spawn_config_watcher(
    dir: PathBuf,
    state: Arc<ApplyState>,
    tee: Option<Arc<mediaservo_host::TeeHandle>>,
    token_path: Option<PathBuf>,
) {
    tokio::spawn(async move {
        let cfg_path = dir.join("etc").join("host.yaml");
        let mut baseline = std::fs::read(&cfg_path).map(|b| file_hash(&b)).unwrap_or_default();
        let mut prev: Option<String> = None;
        let mut io_warned = false;
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        loop {
            tick.tick().await;
            let cur = match std::fs::read(&cfg_path) {
                Ok(b) => Some(file_hash(&b)),
                Err(e) => {
                    if !io_warned {
                        tracing::warn!(path = %cfg_path.display(), "file-watch bell: host.yaml unreadable: {e} (warned once, keeps polling)");
                        io_warned = true;
                    }
                    None
                }
            };
            if let Some(trigger_hash) = process_watch_sample(cur, &mut prev, &mut baseline) {
                tracing::info!(
                    hash = short12(&trigger_hash),
                    "file-watch bell: local host.yaml change confirmed"
                );
                let d = dir.clone();
                let res = tokio::task::spawn_blocking(move || {
                    config_core::execute(
                        &d,
                        Topology::AgentRun,
                        false,
                        &ExecuteOpts { origin: "local", actor: None },
                    )
                })
                .await;
                let outcome = match res {
                    Ok(r) => r,
                    Err(e) => Err(format!("join failed: {e}")),
                };
                state.note(&dir, &outcome);
                match &outcome {
                    Ok(o) => log_core_outcome("local", &dir, o),
                    Err(e) => tracing::error!("config-core (local) failed: {e}"),
                }
                reattach_after_apply(&outcome, tee.as_ref(), token_path.as_deref());
            }
        }
    });
}

/// T1b3 (EX-3) / T1b4: the boot config pass -- now a thin logging shell over
/// [`config_core::startup_reconcile_with`] with `Topology::AgentRun` (the agent is alive:
/// the gate tolerates the agent-only registry, and the declarative apply swaps it last).
/// Fast path, fingerprint gate and the full core all live on the shared side -- the same
/// decision table the CLI startup wake uses, zero duplication.
fn boot_config_pass(dir: &Path, state: &ApplyState) {
    let outcome = config_core::startup_reconcile_with(dir, Topology::AgentRun, "boot");
    state.note(dir, &outcome);
    match outcome {
        Ok(o) => log_core_outcome("boot", dir, &o),
        Err(e) => tracing::warn!("config-core (boot) unavailable: {e}"),
    }
}

/// Wait for SIGINT/SIGTERM (the unix main path; other platforms only get ctrl_c).
async fn wait_shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut sigterm = signal(SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = sigterm.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await.expect("ctrl_c handler");
    }
}

/// Report a bad-argument condition on stderr and exit with the conventional CLI code.
#[allow(clippy::print_stderr)]
fn fail_exit(msg: &str, code: i32) -> ! {
    eprintln!("{msg}");
    std::process::exit(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_cfg(dir: &Path, ids: &[&str]) {
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        let sources = ids
            .iter()
            .map(|id| format!("  - id: \"{id}\"\n    mode: \"generator\"\n"))
            .collect::<String>();
        std::fs::write(
            dir.join("etc").join("host.yaml"),
            format!("sources:\n{sources}streams: []\n"),
        )
        .unwrap();
    }

    #[test]
    fn apply_state_reports_removed_source_once_and_clears_error() {
        let dir = tempfile::tempdir().unwrap();
        write_cfg(dir.path(), &["cam0", "cam1"]);
        let state = ApplyState::new(Some(dir.path()));
        assert!(state.stopped_events.lock().unwrap().is_empty());

        // Apply fails with an instance-root path -> redacted error, no roster event yet.
        state.note(
            dir.path(),
            &Ok(Outcome::Refused {
                reason: format!("{} etc/host.yaml: bad format", dir.path().display()),
            }),
        );
        let err = state.last_apply_error.lock().unwrap().clone().unwrap();
        assert!(err.contains("<instance>"), "{err}");
        assert!(!err.contains(&dir.path().display().to_string()));

        // Successful apply removing cam1 -> exactly one stopped event + error cleared.
        write_cfg(dir.path(), &["cam0"]);
        state.note(dir.path(), &Ok(Outcome::Applied { hash: "h".into() }));
        assert_eq!(*state.last_apply_error.lock().unwrap(), None);
        let events = state.stopped_events.lock().unwrap().clone();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].id, "cam1");
        assert_eq!(events[0].state, CameraState::Stopped);

        // Reporter drains once; a later NoOp apply must not re-emit stopped.
        state.stopped_events.lock().unwrap().clear();
        state.note(dir.path(), &Ok(Outcome::NoOp { hash: "h".into() }));
        assert!(state.stopped_events.lock().unwrap().is_empty());
    }

    #[test]
    fn file_watch_bell_runtime_edit_noop_without_teardown() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_cfg(root, &["cam0"]);
        let cfg_path = root.join("etc").join("host.yaml");
        std::fs::write(
            &cfg_path,
            "sources:\n  - id: \"cam0\"\n    mode: \"generator\"\nstreams: []\ndiag:\n  out_dir: run/diag\n  runtime:\n    log_level: info\n",
        )
        .unwrap();
        let v1 = std::fs::read(&cfg_path).unwrap();
        let raw1 = file_hash(&v1);
        let static1 = mediaservo_host::config_core::static_config_hash_bytes(&v1).unwrap();
        let mut led = mediaservo_host::config_core::Ledger::default();
        led.running = Some(mediaservo_host::config_core::ledger::Running {
            hash: static1.clone(),
            at: "t".into(),
            origin: "cli".into(),
            actor: None,
        });
        led.save(root).unwrap();
        let ledger_before = std::fs::read(mediaservo_host::config_core::Ledger::path(root)).unwrap();
        let state = ApplyState::new(Some(root));

        // Runtime-only edit changes raw bytes (file-watch bell sees it) but not the static hash.
        std::fs::write(
            &cfg_path,
            "sources:\n  - id: \"cam0\"\n    mode: \"generator\"\nstreams: []\ndiag:\n  out_dir: run/diag\n  runtime:\n    log_level: debug\n",
        )
        .unwrap();
        let v2 = std::fs::read(&cfg_path).unwrap();
        let raw2 = file_hash(&v2);
        assert_ne!(raw1, raw2, "raw watcher must observe the edit");
        assert_eq!(
            mediaservo_host::config_core::static_config_hash_bytes(&v2).unwrap(),
            static1,
            "static fingerprint unchanged"
        );

        let mut prev = None;
        let mut baseline = raw1;
        assert!(
            process_watch_sample(Some(raw2.clone()), &mut prev, &mut baseline).is_none(),
            "first sighting only arms the debounce"
        );
        let triggered = process_watch_sample(Some(raw2.clone()), &mut prev, &mut baseline);
        assert_eq!(triggered.as_deref(), Some(raw2.as_str()));
        assert_eq!(baseline, raw2);

        let outcome = mediaservo_host::config_core::execute_with_liveness(
            root,
            Topology::AgentRun,
            false,
            &ExecuteOpts { origin: "local", actor: None },
            &|_, _, _| true,
        );
        state.note(root, &outcome);
        assert!(matches!(outcome, Ok(Outcome::NoOp { .. })), "{outcome:?}");
        assert!(state.last_apply_error.lock().unwrap().is_none());
        assert!(!root.join("run/oxfile.toml").exists(), "no teardown/apply");
        assert_eq!(
            std::fs::read(mediaservo_host::config_core::Ledger::path(root)).unwrap(),
            ledger_before
        );
    }

    #[test]
    fn host_agent_residue_log_contains_hint_and_apply_error_excludes_hint() {
        let dir = tempfile::tempdir().unwrap();
        write_cfg(dir.path(), &["cam0"]);
        let state = ApplyState::new(Some(dir.path()));
        let survivors = vec![mediaservo_host::conflict::SurvivorInfo {
            pid: 77,
            first_arg: "/opt/host/bin/msrtc-capturer".into(),
            owner: "/tmp/old/run/oxmgr".into(),
            start_time: 1,
        }];
        let log = residue_log_message("local", dir.path(), &survivors);
        assert!(log.contains("hint:"), "{log}");
        assert!(log.contains("residue list"), "{log}");
        assert!(log.contains("residue clean"), "{log}");
        assert!(!log.contains("cam0"), "no credential/roster noise");

        state.note(dir.path(), &Ok(Outcome::Residue { survivors }));
        let err = state.last_apply_error.lock().unwrap().clone().unwrap();
        assert!(err.contains("refused-residue"), "{err}");
        assert!(!err.contains("hint:"), "state error must stay short: {err}");
        assert!(!err.contains("residue list"), "{err}");
        assert!(!err.contains("residue clean"), "{err}");
    }

    #[test]
    fn removed_sources_returns_only_old_ids_missing_from_new() {
        let old = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        let new = vec!["b".to_string(), "d".to_string()];
        let removed: Vec<String> = removed_sources(&old, &new).into_iter().map(|e| e.id).collect();
        assert_eq!(removed, vec!["a".to_string(), "c".to_string()]);
    }
}
