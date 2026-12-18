//! host-diag — the diag process (B2-1 closure + B2-2 assembly + B2-3 config).
//!
//! Assembles the delivered pieces into the resident process shape:
//! - self-sampled loop (system/gpu, O1=B in-process channels) -> mcap
//! - log-channel subscription (diag/log/* via attach_open, Monitor preset)
//!   -> drain -> mcap (same-name channel per §1.5)
//! - slice lifecycle: fixed duration rollover (B2-2: warden retention
//!   pass after every slice close — quota/floor/locks)
//! - janitor cycle: caps the text logs by external rename
//! - config faces (B2-3): struct tier from `host.yaml`'s `diag:` section
//!   (read once at startup — changes need the stop-window apply), runtime
//!   tier from `diag.runtime` in the same `host.yaml` polled every second
//!   (10=B: changes take effect on the next cycle, effective hash
//!   observable; a legacy sibling `diag.runtime.yaml` is a fallback)
//!
//! B2-4 wires the fd takeover into init_logging (ruling-8 boundary) and
//! the oxfile/roster faces (text paths for janitor/warden).

#![deny(clippy::print_stdout, clippy::print_stderr)]

use mediaservo_common::path_safe;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use mediaservo_diag::config::{DiagConfig, DiagRuntimeConfig, FoxgloveBridgeConfig};
use mediaservo_diag::export::{BUNDLE_RETENTION_SECS, ExportOptions, SnapshotProfile};
use mediaservo_diag::export_worker::{ExportEvent, ExportWorker};
use mediaservo_diag::janitor::JanitorParams;
use mediaservo_diag::metadata::{
    CONFIG_ATTACHMENT_MEDIA_TYPE, CONFIG_ATTACHMENT_NAME, host_metadata, redact_yaml_secrets,
};
use mediaservo_diag::sampler::{DEFAULT_EXTERNAL_TOP_N, ProcessSampleConfig};
use mediaservo_diag::slice::SliceMeta;

mod foxglove_bridge;
mod tasks;
use foxglove_bridge::FoxgloveBridge;
use mediaservo_diag::trigger::{EventQueue, SliceLockOutcome, TriggerEngine};
use mediaservo_diag::warden::WardenParams;
use mediaservo_diag::watch::RuntimeWatch;
use tasks::{
    JanitorCtx, PollCtx, SliceWindowCtx, WardenCtx, poll_slice_window, run_warden, spawn_janitor,
    spawn_slice_window_task,
};

/// Drain poll between log frames (bounded liveness, not config-tier).
const DRAIN_POLL: Duration = Duration::from_millis(50);
/// Fallback log roles when `host.yaml` cannot be parsed (ruling 21=B: the
/// real list comes from `translate::log_roles` — this is roster bases only,
/// so a broken config degrades to "record the singletons" rather than nothing).
const LOG_ROLES: &[&str] = &["agent", "recorder", "controller", "emergency", "audio"];

/// Load the struct-tier config from `config_path`. The `diag:` section is
/// optional (absent = defaults; unknown keys fail loudly), but a bad `diag:`
/// section only falls back the diag config to defaults — the raw document is
/// always returned when the file was readable so the log-role list still
/// comes from the same source (ruling 31=A: split raw read from diag parse).
fn load_struct_config(path: &Path) -> (DiagConfig, String, Option<String>) {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) => {
            tracing::warn!(
                "host-diag: host.yaml: {e} (pass --config <path>) — using diag defaults"
            );
            return (DiagConfig::default(), String::new(), None);
        }
    };
    let parsed = (|| {
        let doc: serde_yaml::Value = serde_yaml::from_str(&raw).map_err(|e| e.to_string())?;
        mediaservo_diag::config::parse_static_diag_config(&doc)
            .map_err(|e| format!("host.yaml {e}"))
    })();
    let (cfg, parsed_err) = match parsed {
        Ok(cfg) => (cfg, None),
        Err(e) => {
            tracing::error!("host-diag: {e} — using diag defaults");
            (DiagConfig::default(), Some(e))
        }
    };
    (cfg, raw, parsed_err)
}

/// Inspect the raw YAML's `diag.foxglove_bridge` subtree independently of the
/// full diag-config parse so typed errors (e.g. `bind_host: [1, 2]`) still mark
/// the bridge as `failed: invalid config` instead of looking disabled.
fn bridge_config_error(raw: &str) -> Option<String> {
    let doc: serde_yaml::Value = serde_yaml::from_str(raw).ok()?;
    let bridge = doc.get("diag")?.get("foxglove_bridge")?;
    if bridge.is_null() {
        return None;
    }
    match serde_yaml::from_value::<FoxgloveBridgeConfig>(bridge.clone()) {
        Ok(cfg) => cfg.validate().err().map(|e| format!("host.yaml {e}")),
        Err(e) => Some(format!("host.yaml diag.foxglove_bridge: {e}")),
    }
}

/// Slice filename timestamp: UTC `YYYYMMDD-HHMMSS` for an epoch-second value
/// (ruling 48=B — injectable time source; production passes the system clock).
fn slice_timestamp(epoch_secs: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp(epoch_secs, 0)
        .map(|dt| dt.format("%Y%m%d-%H%M%S").to_string())
        .unwrap_or_else(|| "19700101-000000".to_string())
}

/// `<YYYYMMDD>-<HHMMSS>-<seq:06>.mcap` (one file per slice window).
fn slice_file_name(timestamp: &str, seq: u64) -> String {
    format!("{timestamp}-{seq:06}.mcap")
}

fn unix_now_secs() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(_) => 0,
    }
}

fn path_taken(path: &Path) -> bool {
    if path.exists() {
        return true;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    PathBuf::from(tmp).exists()
}

/// Pick the next free sequence for a (timestamp, day) pair: if the target
/// `.mcap` or `.mcap.tmp` already exists, advance the sequence — never
/// overwrite a landed slice (ruling 48=B).
fn allocate_slice_path(out_dir: &Path, timestamp: &str, mut seq: u64) -> (PathBuf, u64) {
    loop {
        let path = out_dir.join(slice_file_name(timestamp, seq));
        if !path_taken(&path) {
            return (path, seq);
        }
        seq += 1;
    }
}

/// Continue numbering from the highest sequence already on disk for the
/// current day prefix (`YYYYMMDD-`), across restarts (ruling 48=B).
fn next_seq_for_day(out_dir: &Path, day_prefix: &str) -> u64 {
    let mut max_seq: Option<u64> = None;
    let Ok(rd) = std::fs::read_dir(out_dir) else { return 1 };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(stem) = name.strip_suffix(".mcap") else { continue };
        if !stem.starts_with(day_prefix) {
            continue;
        }
        let parts: Vec<&str> = stem.split('-').collect();
        let valid = (parts.len() == 3 || (parts.len() == 4 && parts[2] == "log"))
            && parts[0].len() == 8
            && parts[1].len() == 6
            && parts[0].bytes().all(|b| b.is_ascii_digit())
            && parts[1].bytes().all(|b| b.is_ascii_digit());
        if !valid {
            continue;
        }
        if let Some(seq) = parts.last().and_then(|s| s.parse::<u64>().ok()) {
            max_seq = Some(max_seq.map_or(seq, |m| m.max(seq)));
        }
    }
    max_seq.map_or(1, |m| m.saturating_add(1))
}

/// Debug-level TTL gate (ruling 49=A): when the effective level admits DEBUG
/// (debug/trace), arm a deadline; when it passes, revert the filter to INFO.
/// An accepted hot-reload re-arms the timer from the reload time.
struct LevelGate {
    threshold: u8,
    deadline: Option<Instant>,
}

impl LevelGate {
    fn new(level: &str, ttl_secs: u64, now: Instant) -> Self {
        let mut gate = Self { threshold: 1, deadline: None };
        gate.set_level(level, ttl_secs, now);
        gate
    }

    fn set_level(&mut self, level: &str, ttl_secs: u64, now: Instant) {
        self.threshold = mediaservo_diag::channels::level_threshold(level);
        self.deadline = (self.threshold == 0).then(|| now + Duration::from_secs(ttl_secs));
    }

    /// Returns true exactly when the TTL expires on this tick.
    fn tick(&mut self, now: Instant) -> bool {
        if let Some(deadline) = self.deadline
            && now >= deadline
        {
            self.threshold = 1;
            self.deadline = None;
            return true;
        }
        false
    }

    fn threshold(&self) -> u8 {
        self.threshold
    }
}

/// Per-slice metadata/attachment snapshot (O47 step ①): version, topology,
/// io_semantics, runtime config + redacted host.yaml snapshot.
fn build_slice_meta(config_raw: &str, runtime: &DiagRuntimeConfig) -> SliceMeta {
    let metadata = host_metadata(env!("CARGO_PKG_VERSION"), config_raw, Some(runtime));
    let attachment = redact_yaml_secrets(config_raw).ok().map(|snapshot| {
        (
            CONFIG_ATTACHMENT_NAME.to_string(),
            CONFIG_ATTACHMENT_MEDIA_TYPE.to_string(),
            snapshot.into_bytes(),
        )
    });
    SliceMeta { metadata, attachment }
}

/// Report a bad-argument condition on stderr and exit with the conventional CLI code.
#[allow(clippy::print_stderr)]
fn fail_exit(msg: &str, code: i32) -> ! {
    eprintln!("{msg}");
    std::process::exit(code)
}

/// Parse CLI args (`host-diag [--config <host.yaml>] [--runtime <legacy diag.runtime.yaml>]`).
/// Runs before logging initialization; usage/unknown-arg output stays a CLI exception.
#[allow(clippy::print_stderr)]
fn parse_args() -> (Option<String>, Option<String>) {
    let mut config_arg = None;
    let mut runtime_arg = None;
    let mut args = path_safe::utf8_args_tail().unwrap_or_else(|e| fail_exit(&e, 2)).into_iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--config" => config_arg = args.next(),
            "--runtime" => runtime_arg = args.next(),
            _ => eprintln!("host-diag: unknown arg {a:?} ignored"),
        }
    }
    (config_arg, runtime_arg)
}

fn main() {
    let (config_arg, runtime_arg) = parse_args();
    mediaservo_common::logging::init(mediaservo_common::logging::LoggingConfig::default());
    if let Err(e) = mediaservo_diag::shutdown::install_signal_handlers() {
        tracing::error!("host-diag: {e}");
        std::process::exit(1);
    }
    let config_path =
        config_arg.as_deref().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("host.yaml"));
    let (struct_cfg, config_raw, config_err) = load_struct_config(&config_path);
    // Ruling 21=B: the subscribe list comes from the same renderer the oxfile
    // uses; an unreadable config falls back to the roster-only set rather than
    // silently recording nothing.
    let log_roles: Vec<String> =
        mediaservo_host::translate::log_roles(&config_raw).unwrap_or_else(|e| {
            tracing::warn!("host-diag: log roles from config failed ({e}) — roster bases only");
            LOG_ROLES.iter().map(|r| (*r).to_string()).collect()
        });
    // Main config `diag.runtime` is the source of truth; `--runtime` (or the
    // sibling etc/diag.runtime.yaml default) is the legacy compatibility
    // fallback. Invalid runtime at startup => defaults + WARN + continue.
    let legacy_path = runtime_arg.map(PathBuf::from).unwrap_or_else(|| {
        config_path.parent().unwrap_or_else(|| Path::new(".")).join("diag.runtime.yaml")
    });
    let mut watch = RuntimeWatch::load_main(&config_path, Some(&legacy_path));

    // Ruling 40=A: resolve out_dir from the config file's instance root, never
    // from the process cwd (shared resolver with tee/status/translate).
    let out_dir =
        mediaservo_host::translate::resolve_instance_path(&config_path, &struct_cfg.out_dir)
            .unwrap_or_else(|| PathBuf::from(&struct_cfg.out_dir));
    let instance_dirs: Vec<PathBuf> =
        mediaservo_host::translate::instance_root(&config_path).into_iter().collect();
    let log_dir = instance_dirs
        .first()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("run")
        .join("logs")
        .to_string_lossy()
        .into_owned();
    let (source_ids, stream_ids) =
        mediaservo_host::translate::camera_and_stream_ids(&config_raw).unwrap_or_default();
    std::fs::create_dir_all(&out_dir).expect("create diag out dir");
    let recovery = mediaservo_diag::recovery::recover_stale_slice_temps(&out_dir);
    recovery.log_startup("host-diag");

    // B3-1 trigger engine: three sources, session debounce, window locks
    // (rulings 13/14/15). The struct-tier lock budget prices the locks.
    let mut trigger =
        TriggerEngine::new(struct_cfg.trigger.clone(), &out_dir, struct_cfg.lock_budget_bytes);
    let event_q: EventQueue = trigger.pending();

    let rt =
        tokio::runtime::Builder::new_current_thread().enable_all().build().expect("diag runtime");

    let slice_duration = Duration::from_secs(struct_cfg.slice_duration_secs);
    // Ruling 22=A: the size half of "close by duration OR size, whichever first".
    let slice_max_bytes = struct_cfg.slice_size_bytes;

    // Phase 5 live Foxglove bridge (default off, Adjudication 3=B):
    // - invalid static bridge config keeps recording but marks the bridge failed;
    // - bind/start failure is fail-open (ERROR, recording continues);
    // - disabled constructs no context and binds no port.
    let mut bridge_status = String::from("disabled");
    let mut bridge: Option<Arc<FoxgloveBridge>> = None;
    let bridge_invalid = bridge_config_error(&config_raw).or_else(|| {
        config_err.as_deref().filter(|e| e.contains("foxglove_bridge")).map(str::to_string)
    });
    if let Some(e) = &bridge_invalid {
        tracing::error!(
            field = "diag.foxglove_bridge",
            "host-diag: invalid diag.foxglove_bridge config: {e} — recording continues, bridge disabled"
        );
        bridge_status = "failed: invalid config".to_string();
    } else {
        match rt.block_on(FoxgloveBridge::from_config(&struct_cfg.foxglove_bridge)) {
            Ok(Some(b)) => {
                bridge_status = b.url();
                bridge = Some(Arc::new(b));
            }
            Ok(None) => {}
            Err(e) => {
                tracing::error!(
                    "host-diag: foxglove bridge start failed: {e} — recording continues"
                );
                bridge_status = format!("failed: {e}");
            }
        }
    }
    tracing::info!(
        "host-diag: out={} slice={}s quota={}B floor={}B runtime_watch={} runtime_source={} foxglove_bridge={}",
        out_dir.display(),
        struct_cfg.slice_duration_secs,
        struct_cfg.quota_bytes,
        struct_cfg.floor_bytes,
        config_path.display(),
        watch.source().as_str(),
        bridge_status
    );

    let export_worker = ExportWorker::new(4);
    let bridge_for_loop = bridge.clone();
    rt.block_on(async move {
        // Slice sequence continues from today's existing files: never
        // overwrite a landed slice (a restart after a crash must append, not
        // truncate history — rulings 47/48).
        let day_prefix = format!("{}-", &slice_timestamp(unix_now_secs())[..8]);
        let mut slice_seq = next_seq_for_day(&out_dir, &day_prefix);
        // Ruling 49=A: debug/trace log_level carries a TTL that survives slice
        // boundaries; hot reloads re-arm it.
        let mut level_gate = LevelGate::new(
            &watch.effective().log_level,
            watch.effective().log_debug_ttl,
            Instant::now(),
        );
        loop {
            if mediaservo_diag::shutdown::is_shutdown_requested() {
                tracing::info!("host-diag: shutdown requested — exiting before next slice");
                break;
            }
            let rt_cfg = watch.effective().clone();

            let now = Instant::now();
            if level_gate.tick(now) {
                tracing::info!("host-diag: DEBUG log level TTL expired — filter reverted to info");
            }
            let timestamp = slice_timestamp(unix_now_secs());
            let (slice_path, used_seq) = allocate_slice_path(&out_dir, &timestamp, slice_seq);
            slice_seq = used_seq;
            let slice_meta = build_slice_meta(&config_raw, &rt_cfg);
            let early_close = Arc::new(AtomicBool::new(false));
            let sample_interval = Duration::from_secs(rt_cfg.sample_interval_secs);

            // One writer/task per slice: self-sampled system/gpu/process/event
            // plus log/telemetry frames share the same MCAP file.
            let log_topics: Vec<String> =
                log_roles.iter().map(|r| format!("diag/log/{r}")).collect();
            let mut topics = log_topics.clone();
            topics.extend(stream_ids.iter().map(|id| format!("telemetry/stream/{id}")));
            topics.extend(source_ids.iter().map(|id| format!("telemetry/video/{id}")));
            // Ruling 20=A: the runtime `log_level` gates what enters the mcap.
            // Shared atomic so a hot reload (polled every 1s by the outer
            // loop) and TTL expiry apply without waiting for the next slice.
            let level_threshold =
                std::sync::Arc::new(std::sync::atomic::AtomicU8::new(level_gate.threshold()));
            let slice_task = spawn_slice_window_task(SliceWindowCtx {
                topics,
                slice_path: slice_path.clone(),
                meta: slice_meta,
                stream_ids: stream_ids.clone(),
                level_threshold: level_threshold.clone(),
                early_close: early_close.clone(),
                slice_duration,
                slice_max_bytes,
                used_seq,
                fsync_interval_secs: rt_cfg.fsync_interval_secs,
                sample_interval,
                process_cfg: ProcessSampleConfig {
                    instance_dirs: instance_dirs.clone(),
                    top_n: DEFAULT_EXTERNAL_TOP_N,
                },
                events: event_q.clone(),
                bridge: bridge_for_loop.clone(),
            });

            // Janitor: runtime-tier caps, runtime-tier period (10=B: both
            // hot-reload next-cycle). Text paths remain B2-4 wiring.
            let janitor_params = JanitorParams {
                max_bytes: rt_cfg.janitor_max_bytes,
                max_generations: rt_cfg.janitor_max_generations,
            };
            let janitor_period = Duration::from_secs(rt_cfg.janitor_period_secs);
            // N3: derive the guarded text-log set from the oxfile renderer's own
            // derivation (single source, plan L2) instead of leaving it empty —
            // an empty list meant runtime text-log capping never ran. Ruling
            // 40=A: log_dir comes from the config's instance root, not cwd.
            let text_paths = mediaservo_host::translate::app_log_paths(&log_dir);
            let janitor_paths = text_paths.clone();
            let early_janitor = early_close.clone();
            let janitor = spawn_janitor(JanitorCtx {
                text_paths: janitor_paths,
                params: janitor_params,
                period: janitor_period,
                slice_duration,
                early_close: early_janitor,
            });

            poll_slice_window(PollCtx {
                watch: &mut watch,
                trigger: &mut trigger,
                level_gate: &mut level_gate,
                level_threshold: &level_threshold,
                early_close: &early_close,
                slice_duration,
            })
            .await;

            let slice_result = slice_task.await;
            let _ = janitor.join();
            let shutdown_requested = mediaservo_diag::shutdown::is_shutdown_requested();

            // B3-1 deferred post-window lock: the close hook is the B2-2
            // retention hook's slot — session live + in window -> lock.
            // B3-2: a finished session exports its bundle here (the
            // session's evidence is fully on disk by now).
            let session_ended =
                trigger.on_slice_closed(&slice_path) == SliceLockOutcome::SessionEnded;

            match slice_result {
                Ok(Ok(written)) => {
                    tracing::info!(
                        "host-diag: slice {used_seq} closed, {written} self-sampled messages"
                    )
                }
                Ok(Err(e)) => tracing::error!("host-diag: slice task failed: {e}"),
                Err(e) => tracing::error!("host-diag: slice task join failed: {e}"),
            }
            if shutdown_requested {
                tracing::info!("host-diag: shutdown requested — slice {used_seq} closed; exiting");
                break;
            }

            // Warden retention after every slice close (struct-tier
            // params — quota changes need the stop-window apply).
            let params = WardenParams {
                floor_bytes: struct_cfg.floor_bytes,
                quota_bytes: struct_cfg.quota_bytes,
                retention_secs: struct_cfg.retention_secs,
                lock_budget_bytes: struct_cfg.lock_budget_bytes,
            };
            run_warden(&WardenCtx {
                out_dir: out_dir.clone(),
                text_paths: text_paths.clone(),
                params,
            });

            // B3-2 + Phase S ruling 28: enqueue export/sweep on the bounded
            // worker; the recording loop never waits on bundle I/O.
            if session_ended {
                let opts = ExportOptions {
                    config_raw: Some(config_raw.clone()),
                    profile: SnapshotProfile::Host,
                    ..Default::default()
                };
                if !export_worker.try_export(&out_dir, opts) {
                    tracing::warn!("host-diag: bundle export queue full — job dropped");
                }
            }
            let _ = export_worker.try_sweep(&out_dir, BUNDLE_RETENTION_SECS);
            while let Some(ev) = export_worker.try_recv_event() {
                match ev {
                    ExportEvent::Exported { path, .. } => {
                        tracing::info!("host-diag: bundle exported: {}", path.display())
                    }
                    ExportEvent::Failed { error, .. } => {
                        tracing::error!("host-diag: bundle export: {error}")
                    }
                    ExportEvent::Swept { removed, .. } if removed > 0 => {
                        tracing::info!("host-diag: swept {removed} old bundle(s)")
                    }
                    ExportEvent::Swept { .. } => {}
                }
            }
            slice_seq += 1;
        }
    });
    if let Some(b) = &bridge {
        rt.block_on(b.stop());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    use mediaservo_diag::recorder::sleep_interruptible;

    /// Ruling 31=A: a bad `diag:` section falls back only the diag config;
    /// the raw config stays available so log_roles still sees capturer/streamer.
    #[test]
    fn startup_invalid_runtime_defaults_and_warns() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("host.yaml");
        std::fs::write(&main, "diag:\n  runtime:\n    sample_interval_secs: 0\n").unwrap();
        let w = RuntimeWatch::load_main(&main, None);
        assert_eq!(w.effective(), &DiagRuntimeConfig::default());
        let warning = w.last_warning().unwrap_or_default();
        assert!(warning.contains("invalid at startup"), "{warning}");
        assert!(warning.contains("sample_interval_secs"), "{warning}");
    }

    #[test]
    fn invalid_diag_section_keeps_raw_for_log_roles() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("host.yaml");
        std::fs::write(
            &path,
            "sources:\n  - id: cam0\nstreams:\n  - id: s0\n    source: cam0\ndiag:\n  slice_size_bytes: not-a-number\n",
        )
        .unwrap();
        let (cfg, raw, err) = load_struct_config(&path);
        assert_eq!(cfg, DiagConfig::default(), "bad diag section -> diag defaults");
        assert!(err.is_some(), "parse error is preserved for bridge status");
        assert!(!raw.is_empty(), "raw config must survive diag-section failure");
        let roles = mediaservo_host::translate::log_roles(&raw).unwrap();
        assert!(roles.iter().any(|r| r == "capturer-cam0"), "roles: {roles:?}");
        assert!(roles.iter().any(|r| r == "streamer-s0"), "roles: {roles:?}");
    }

    /// Ruling 48=B: date-time + sequence names, with time injectable (fixed
    /// epoch here) and today's existing files continuing the sequence.
    #[test]
    fn slice_names_use_injectable_datetime_and_daily_sequence() {
        assert_eq!(slice_timestamp(1_700_000_000), "20231114-221320");
        assert_eq!(slice_timestamp(0), "19700101-000000");
        assert_eq!(slice_file_name("20231114-221320", 1), "20231114-221320-000001.mcap");

        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("20231114-221320-000001.mcap"), b"a").unwrap();
        // Legacy `-log-` files still advance the daily sequence after the merge.
        std::fs::write(dir.path().join("20231114-221320-log-000001.mcap"), b"b").unwrap();
        std::fs::write(dir.path().join("20231114-225959-000007.mcap"), b"c").unwrap();
        std::fs::write(dir.path().join("20231115-000000-000099.mcap"), b"d").unwrap();
        std::fs::write(dir.path().join("20231114-bad-000002.mcap"), b"e").unwrap();
        assert_eq!(next_seq_for_day(dir.path(), "20231114-"), 8, "max today seq + 1");

        // Same second/sequence collision advances instead of overwriting; a
        // .tmp leftover also counts as taken.
        std::fs::write(dir.path().join("20231114-221320-000009.mcap.tmp"), b"t").unwrap();
        let (main, seq) = allocate_slice_path(dir.path(), "20231114-221320", 9);
        assert_eq!(seq, 10);
        assert!(main.ends_with("20231114-221320-000010.mcap"));
    }

    /// Ruling 49=A: debug/trace level expires to info after the TTL; info has
    /// no deadline; an accepted reload re-arms the timer.
    #[test]
    fn debug_level_ttl_expires_and_reloads_rearm() {
        let now = Instant::now();
        let mut gate = LevelGate::new("info", 300, now);
        assert_eq!(gate.threshold(), 1);
        assert!(!gate.tick(now + Duration::from_secs(10_000)));

        let mut gate = LevelGate::new("debug", 300, now);
        assert_eq!(gate.threshold(), 0);
        assert!(!gate.tick(now + Duration::from_secs(299)));
        assert_eq!(gate.threshold(), 0);
        assert!(gate.tick(now + Duration::from_secs(300)), "TTL must expire at 300s");
        assert_eq!(gate.threshold(), 1);
        assert!(!gate.tick(now + Duration::from_secs(600)), "expires exactly once");

        // reload debug at t=200s resets the deadline to t=500s
        let mut gate = LevelGate::new("debug", 300, now);
        gate.set_level("debug", 300, now + Duration::from_secs(200));
        assert!(!gate.tick(now + Duration::from_secs(301)), "old deadline must be cleared");
        assert!(gate.tick(now + Duration::from_secs(500)));
        // switching back to info disarms
        let mut gate = LevelGate::new("debug", 300, now);
        gate.set_level("info", 300, now);
        assert!(!gate.tick(now + Duration::from_secs(1000)));
        assert_eq!(gate.threshold(), 1);
    }

    /// Ruling 27=A: janitor/recorder sleeps honor the early-close flag.
    #[test]
    fn interruptible_sleep_stops_on_signal() {
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        assert!(sleep_interruptible(Duration::from_millis(50), Some(&stop)));
        assert!(started.elapsed() >= Duration::from_millis(40));

        let stop = Arc::new(AtomicBool::new(false));
        let setter = stop.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            setter.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        assert!(!sleep_interruptible(Duration::from_secs(10), Some(&stop)));
        t.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(3), "must wake promptly");
    }

    #[test]
    fn recovery_log_startup_emits_tracing_json_levels() {
        use mediaservo_diag::recovery::{
            QuarantinedSlice, RecoveredSlice, RecoveryFailure, RecoveryReport,
        };
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct Cap(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Cap {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Cap {
            type Writer = Cap;
            fn make_writer(&'a self) -> Cap {
                self.clone()
            }
        }

        let report = RecoveryReport {
            recovered: vec![RecoveredSlice {
                source: PathBuf::from("a.mcap.tmp"),
                output: PathBuf::from("a.mcap"),
                messages: 2,
                metadata: 1,
                attachments: 0,
                lossy: false,
            }],
            quarantined: vec![QuarantinedSlice {
                source: PathBuf::from("b.mcap.tmp"),
                destination: PathBuf::from("quarantine/b.mcap.tmp"),
                bytes: 5,
            }],
            failed: vec![RecoveryFailure {
                source: PathBuf::from("c.mcap.tmp"),
                error: "boom".to_string(),
            }],
        };
        let buf = Arc::new(Mutex::new(Vec::new()));
        let sub = tracing_subscriber::fmt()
            .json()
            .with_writer(Cap(buf.clone()))
            .with_ansi(false)
            .finish();
        tracing::subscriber::with_default(sub, || report.log_startup("host-diag"));
        let out = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
        let events: Vec<serde_json::Value> =
            out.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        assert!(
            events.iter().any(|v| v["level"] == "INFO"
                && v["fields"]["message"].as_str().is_some_and(
                    |m| m.contains("startup recovery recovered=1 quarantined=1 failed=1")
                )),
            "summary INFO event missing: {out}"
        );
        assert!(
            events.iter().any(|v| v["level"] == "WARN"
                && v["fields"]["message"].as_str().is_some_and(|m| m.contains("quarantined"))),
            "quarantine WARN event missing: {out}"
        );
        assert!(
            events.iter().any(|v| v["level"] == "ERROR"
                && v["fields"]["message"].as_str().is_some_and(|m| m.contains("recovery failed"))),
            "failure ERROR event missing: {out}"
        );
    }

    #[test]
    fn typed_bridge_config_error_is_detected() {
        let bad_type = "diag:\n  foxglove_bridge:\n    enabled: true\n    bind_host: [1, 2]\n";
        let err = bridge_config_error(bad_type).expect("typed bridge error must be detected");
        assert!(err.contains("foxglove_bridge"), "{err}");
        let bad_port = "diag:\n  foxglove_bridge:\n    enabled: true\n    port: 0\n";
        let err = bridge_config_error(bad_port).expect("invalid bridge port must be detected");
        assert!(err.contains("port"), "{err}");
        let lan = "diag:\n  foxglove_bridge:\n    enabled: true\n    bind_host: 10.144.0.15\n";
        assert!(bridge_config_error(lan).is_none(), "trusted LAN IP is accepted");
    }
}
