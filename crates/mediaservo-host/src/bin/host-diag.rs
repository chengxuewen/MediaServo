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
//!   tier from `diag.runtime.yaml` polled every second (10=B: changes
//!   take effect on the next cycle, effective hash observable)
//!
//! B2-4 wires the fd takeover into init_logging (ruling-8 boundary) and
//! the oxfile/roster faces (text paths for janitor/warden).

use mediaservo_common::path_safe;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mediaservo_diag::bus_sink::{attach_log_subscriber, drain_logs, mcap_log_channel};
use mediaservo_diag::channels::channel;
use mediaservo_diag::config::{DiagConfig, DiagRuntimeConfig};
use mediaservo_diag::export::{BUNDLE_RETENTION_SECS, export_bundle, sweep_bundles};
use mediaservo_diag::janitor::{FsLogStat, JanitorParams, janitor_cycle};
use mediaservo_diag::metadata::{
    CONFIG_ATTACHMENT_MEDIA_TYPE, CONFIG_ATTACHMENT_NAME, host_metadata, redact_yaml_secrets,
};
use mediaservo_diag::recorder::RecordContext;
use mediaservo_diag::sampler::{
    DEFAULT_EXTERNAL_TOP_N, MediaSample, ProcessSampleConfig, samples_from_streamer_json,
};
use mediaservo_diag::slice::{SliceMeta, SliceWriter};
use mediaservo_diag::trigger::{EventQueue, SliceLockOutcome, TriggerEngine};
use mediaservo_diag::warden::{
    WardenFs, WardenParams, check_floor_reachable, run_floor_ladder, run_retention_pass,
};
use mediaservo_diag::watch::RuntimeWatch;
use mediaservo_diag::{free_bytes_of, total_bytes_of};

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
fn load_struct_config(path: &Path) -> (DiagConfig, String) {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) => {
            eprintln!("host-diag: host.yaml: {e} (pass --config <path>) — using diag defaults");
            return (DiagConfig::default(), String::new());
        }
    };
    let parsed = (|| {
        let doc: serde_yaml::Value = serde_yaml::from_str(&raw).map_err(|e| e.to_string())?;
        let diag = doc.get("diag").cloned().unwrap_or(serde_yaml::Value::Null);
        let cfg: DiagConfig =
            serde_yaml::from_value(diag).map_err(|e| format!("host.yaml diag: section: {e}"))?;
        cfg.validate()?;
        Ok::<DiagConfig, String>(cfg)
    })();
    let cfg = match parsed {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("host-diag: {e} — using diag defaults");
            DiagConfig::default()
        }
    };
    (cfg, raw)
}

/// Slice filename timestamp: UTC `YYYYMMDD-HHMMSS` for an epoch-second value
/// (ruling 48=B — injectable time source; production passes the system clock).
fn slice_timestamp(epoch_secs: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp(epoch_secs, 0)
        .map(|dt| dt.format("%Y%m%d-%H%M%S").to_string())
        .unwrap_or_else(|| "19700101-000000".to_string())
}

/// `<YYYYMMDD>-<HHMMSS>-<seq:06>.mcap` / `...-log-<seq:06>.mcap`.
fn slice_file_name(timestamp: &str, is_log: bool, seq: u64) -> String {
    if is_log {
        format!("{timestamp}-log-{seq:06}.mcap")
    } else {
        format!("{timestamp}-{seq:06}.mcap")
    }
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
fn allocate_slice_paths(out_dir: &Path, timestamp: &str, mut seq: u64) -> (PathBuf, PathBuf, u64) {
    loop {
        let main = out_dir.join(slice_file_name(timestamp, false, seq));
        let log = out_dir.join(slice_file_name(timestamp, true, seq));
        if !path_taken(&main) && !path_taken(&log) {
            return (main, log, seq);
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

/// Sleep up to `duration`, waking every 50 ms to honor a shared stop flag.
/// Returns false when the stop flag fired (caller should end the loop).
fn sleep_until_or_early(duration: Duration, stop: &AtomicBool) -> bool {
    let deadline = Instant::now() + duration;
    while !stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        std::thread::sleep((deadline - now).min(Duration::from_millis(50)));
    }
    false
}

/// Production WardenFs over the diag dir.
struct FsWarden {
    diag_dir: PathBuf,
    /// Text-log paths to guard (production: the [apps.logs] files —
    /// B2-4 wiring; empty here).
    text_paths: Vec<PathBuf>,
}

impl FsWarden {
    /// W5: is `path` inside a root this warden owns — the diag dir, or a
    /// guarded text-log path or one of its rotated generations? A listing bug
    /// must not become "deleted a system file".
    fn owns(&self, path: &Path) -> bool {
        if path.starts_with(&self.diag_dir) {
            return true;
        }
        self.text_paths.iter().any(|tp| {
            if path == tp.as_path() {
                return true;
            }
            // T-3 (ruling 2026-12-11): a rotated generation is "same directory +
            // <log name>.<digits>" (W5's prefix comparison). The old 1..=6 cap
            // silently refused generation 7+, so the ladder deleted unlocked mcap
            // while the cheapest evidence survived.
            let (Some(dir), Some(tp_dir), Some(name), Some(tp_name)) =
                (path.parent(), tp.parent(), path.file_name(), tp.file_name())
            else {
                return false;
            };
            if dir != tp_dir {
                return false;
            }
            let (name, tp_name) = (name.to_string_lossy(), tp_name.to_string_lossy());
            name.strip_prefix(tp_name.as_ref()).and_then(|rest| rest.strip_prefix('.')).is_some_and(
                |digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()),
            )
        })
    }
}

impl WardenFs for FsWarden {
    fn free_bytes(&self) -> u64 {
        free_bytes_of(&self.diag_dir)
    }
    fn text_old_files(&self) -> Vec<(PathBuf, u64)> {
        let mut out = Vec::new();
        for p in &self.text_paths {
            // N2: scan upward to the first gap (with a safety cap) instead of a
            // hardcoded 1..=6, so generations beyond 6 are not invisible to the
            // floor ladder's step ①.
            let mut g = 1u32;
            while g <= 64 {
                let gen_file = {
                    let mut s = p.as_os_str().to_owned();
                    s.push(format!(".{g}"));
                    PathBuf::from(s)
                };
                match std::fs::metadata(&gen_file) {
                    Ok(m) => out.push((gen_file, m.len())),
                    Err(_) => break, // generations are contiguous — a gap ends the scan
                }
                g += 1;
            }
        }
        out
    }
    fn text_current_files(&self) -> Vec<(PathBuf, u64)> {
        self.text_paths
            .iter()
            .filter_map(|p| std::fs::metadata(p).ok().map(|m| (p.clone(), m.len())))
            .collect()
    }
    fn mcap_slices(&self) -> Vec<(PathBuf, u64, bool)> {
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.diag_dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("mcap")
                    && !p.file_name().unwrap_or_default().to_string_lossy().ends_with(".tmp")
                {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    let locked = mediaservo_diag::warden::is_locked(&p);
                    out.push((p, size, locked));
                }
            }
        }
        out.sort_by_key(|(p, _, _)| {
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
        });
        out
    }
    fn delete(&self, path: &Path) -> std::io::Result<()> {
        // W5: refuse to delete anything outside the roots we own.
        if !self.owns(path) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("refusing to delete outside owned roots: {}", path.display()),
            ));
        }
        std::fs::remove_file(path)
    }
    fn clear_text_current(&self, path: &Path) -> std::io::Result<()> {
        // N1: this step must CLEAR (free space under floor pressure), not cap.
        // janitor_cycle is cap-oriented (`size <= max_bytes` returns early), so
        // a small file freed nothing. Truncate instead: frees immediately and
        // does not depend on the writer's per-line reopen.
        let f = std::fs::OpenOptions::new().write(true).open(path)?;
        f.set_len(0)?;
        Ok(())
    }
}

/// Report a bad-argument condition on stderr and exit with the conventional CLI code.
fn fail_exit(msg: &str, code: i32) -> ! {
    eprintln!("{msg}");
    std::process::exit(code)
}

fn main() {
    // Args: host-diag [--config <host.yaml>] [--runtime <diag.runtime.yaml>]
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

    let config_path =
        config_arg.as_deref().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("host.yaml"));
    let (struct_cfg, config_raw) = load_struct_config(&config_path);
    // Ruling 21=B: the subscribe list comes from the same renderer the oxfile
    // uses; an unreadable config falls back to the roster-only set rather than
    // silently recording nothing.
    let log_roles: Vec<String> =
        mediaservo_host::translate::log_roles(&config_raw).unwrap_or_else(|e| {
            eprintln!("host-diag: log roles from config failed ({e}) — roster bases only");
            LOG_ROLES.iter().map(|r| (*r).to_string()).collect()
        });
    let runtime_path =
        runtime_arg.map(PathBuf::from).unwrap_or_else(|| PathBuf::from("diag.runtime.yaml"));
    let mut watch = RuntimeWatch::load(&runtime_path).unwrap_or_else(|e| {
        eprintln!("host-diag: {e} — using runtime defaults");
        let mut w = RuntimeWatch::load(Path::new("/nonexistent-never")).unwrap();
        let _ = &mut w;
        w
    });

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
    let stream_ids: Vec<String> = mediaservo_host::translate::stream_configs(&config_raw)
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.id)
        .collect();
    std::fs::create_dir_all(&out_dir).expect("create diag out dir");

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
    println!(
        "host-diag: out={} slice={}s quota={}B floor={}B runtime_watch={}",
        out_dir.display(),
        struct_cfg.slice_duration_secs,
        struct_cfg.quota_bytes,
        struct_cfg.floor_bytes,
        runtime_path.display()
    );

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
            let rt_cfg = watch.effective().clone();

            let now = Instant::now();
            if level_gate.tick(now) {
                println!("host-diag: DEBUG log level TTL expired — filter reverted to info");
            }
            let timestamp = slice_timestamp(unix_now_secs());
            let (slice_path, log_path, used_seq) =
                allocate_slice_paths(&out_dir, &timestamp, slice_seq);
            slice_seq = used_seq;
            let slice_meta = build_slice_meta(&config_raw, &rt_cfg);
            let early_close = Arc::new(AtomicBool::new(false));
            let rec_path = slice_path.clone();
            let sample_interval = Duration::from_secs(rt_cfg.sample_interval_secs);
            let event_q_clone = event_q.clone();
            let early_rec = early_close.clone();
            let rec_ctx = RecordContext {
                meta: Some(slice_meta.clone()),
                process_cfg: Some(ProcessSampleConfig {
                    instance_dirs: instance_dirs.clone(),
                    top_n: DEFAULT_EXTERNAL_TOP_N,
                }),
            };
            let rec = std::thread::spawn(move || {
                mediaservo_diag::recorder::record_with_events(
                    &rec_path,
                    sample_interval,
                    slice_duration,
                    DRAIN_POLL.max(Duration::from_secs(1)),
                    Some(event_q_clone),
                    slice_max_bytes,
                    Some(early_rec.as_ref()),
                    Some(rec_ctx),
                )
            });

            // Log + telemetry channels: attach + drain for the same slice window.
            let log_topics: Vec<String> =
                log_roles.iter().map(|r| format!("diag/log/{r}")).collect();
            let mut topics = log_topics.clone();
            topics.extend(stream_ids.iter().map(|id| format!("telemetry/stream/{id}")));
            // Ruling 20=A: the runtime `log_level` gates what enters the mcap.
            // Shared atomic so a hot reload (polled every 1s by the outer
            // loop) and TTL expiry apply without waiting for the next slice.
            let level_threshold = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(
                level_gate.threshold(),
            ));
            let level_threshold_task = level_threshold.clone();
            let early_drain = early_close.clone();
            let log_path_task = log_path.clone();
            let log_meta = slice_meta.clone();
            let stream_ids_task = stream_ids.clone();
            let drain_task = tokio::task::spawn(async move {
                let attached = attach_log_subscriber(&topics);
                if let Err(e) = &attached {
                    eprintln!("host-diag: log/telemetry subscriber attach failed: {e}");
                }
                if let Ok((bus, streams)) = attached {
                    let mut writer = SliceWriter::create(&log_path_task).expect("slice create");
                    let chs: Vec<(String, u16)> = log_topics
                        .iter()
                        .map(|t| {
                            let role = t.trim_start_matches("diag/log/");
                            (t.clone(), writer.add_channel(&mcap_log_channel(role)).unwrap())
                        })
                        .collect();
                    let media_ch = writer.add_channel(channel::MEDIA).unwrap();
                    let rtp_ch = writer.add_channel(channel::RTP).unwrap();
                    let meta_ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos() as u64)
                        .unwrap_or_default();
                    if let Err(e) = log_meta.write_into(&mut writer, meta_ts) {
                        eprintln!("host-diag: log slice metadata write failed: {e}");
                    }
                    let mut prev_bytes: std::collections::HashMap<String, (u64, f64)> =
                        std::collections::HashMap::new();
                    let mut last_media: std::collections::HashMap<String, (MediaSample, Instant)> =
                        std::collections::HashMap::new();
                    let mut last_stall_emit: std::collections::HashMap<String, Instant> =
                        std::collections::HashMap::new();
                    let slice_start = std::time::Instant::now();
                    let mut last_size_check = std::time::Instant::now();
                    // Ruling 22=A: the log slice closes on size too — a log
                    // storm would otherwise grow one slice to the quota.
                    let mut close_by_size = false;
                    while slice_start.elapsed() < slice_duration
                        && !early_drain.load(Ordering::Relaxed)
                    {
                        let streams_v = streams.clone();
                        let threshold = level_threshold_task.load(Ordering::Relaxed);
                        drain_logs(streams_v, |frame| {
                            if let Some(stream) = frame.topic.strip_prefix("telemetry/stream/") {
                                let ts_wall = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_secs_f64())
                                    .unwrap_or_default();
                                let prev = prev_bytes.get(stream).copied();
                                if let Some((media, rtp)) =
                                    samples_from_streamer_json(stream, &frame.payload, ts_wall, prev)
                                {
                                    prev_bytes.insert(stream.to_string(), (media.bytes_sent, ts_wall));
                                    let ts_ns = (ts_wall * 1e9) as u64;
                                    if let Ok(json) = serde_json::to_string(&media)
                                        && let Err(e) =
                                            writer.write_message(media_ch, ts_ns, json.as_bytes())
                                    {
                                        eprintln!("host-diag: media sample write failed: {e}");
                                    }
                                    if let Ok(json) = serde_json::to_string(&rtp)
                                        && let Err(e) =
                                            writer.write_message(rtp_ch, ts_ns, json.as_bytes())
                                    {
                                        eprintln!("host-diag: rtp sample write failed: {e}");
                                    }
                                    last_media.insert(stream.to_string(), (media, Instant::now()));
                                }
                                return;
                            }
                            // Ruling 20=A: level gate — only what the runtime
                            // `log_level` admits enters the mcap.
                            let tier = mediaservo_diag::channels::payload_tier(&frame.payload);
                            if !mediaservo_diag::channels::admits_threshold(threshold, tier) {
                                return;
                            }
                            let ts = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_nanos() as u64)
                                .unwrap_or_default();
                            let payload = serde_json::json!({
                                "topic": frame.topic,
                                "line": String::from_utf8_lossy(&frame.payload).trim_end(),
                            })
                            .to_string();
                            let ch = chs
                                .iter()
                                .find(|(t, _)| *t == frame.topic)
                                .map(|(_, id)| *id)
                                .expect("channel exists for drained topic");
                            writer.write_message(ch, ts, payload.as_bytes()).ok();
                        })
                        .await;
                        tokio::time::sleep(DRAIN_POLL).await;
                        if last_size_check.elapsed() >= Duration::from_secs(1) {
                            last_size_check = std::time::Instant::now();
                            // O47 step ③: stalled media samples when a stream's
                            // telemetry has been silent > 6s (3x the 2s period).
                            let wall_now = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs_f64())
                                .unwrap_or_default();
                            let loop_now = Instant::now();
                            for id in &stream_ids_task {
                                let stale = match last_media.get(id) {
                                    Some((_, t)) => t.elapsed() > Duration::from_secs(6),
                                    None => slice_start.elapsed() > Duration::from_secs(6),
                                };
                                let should_emit = stale
                                    && last_stall_emit
                                        .get(id)
                                        .map(|t| t.elapsed() >= Duration::from_secs(2))
                                        .unwrap_or(true);
                                if should_emit {
                                    let mut media = match last_media.get(id) {
                                        Some((m, _)) => m.clone(),
                                        None => MediaSample {
                                            ts_wall: wall_now,
                                            stream: id.clone(),
                                            fps: 0.0,
                                            bps: 0.0,
                                            stalled: true,
                                            frames_dropped: None,
                                            encoder_implementation: None,
                                            codec: String::new(),
                                            frame_width: 0,
                                            frame_height: 0,
                                            bytes_sent: 0,
                                            frames_encoded: 0,
                                        },
                                    };
                                    media.ts_wall = wall_now;
                                    media.stalled = true;
                                    media.fps = 0.0;
                                    media.bps = 0.0;
                                    if let Ok(json) = serde_json::to_string(&media) {
                                        let _ = writer.write_message(
                                            media_ch,
                                            (wall_now * 1e9) as u64,
                                            json.as_bytes(),
                                        );
                                    }
                                    last_stall_emit.insert(id.clone(), loop_now);
                                }
                            }
                            // Ruling 28=A: seal the open chunk before stat so
                            // the size check sees flushed bytes and maintains
                            // the 1s flush contract; seal failures stay visible.
                            if let Err(e) = writer.seal_chunk() {
                                eprintln!("host-diag: log slice seal failed: {e}");
                            }
                            if writer.current_size_bytes() >= slice_max_bytes {
                                early_drain.store(true, Ordering::Relaxed);
                                close_by_size = true;
                                break;
                            }
                        }
                    }
                    if close_by_size {
                        println!(
                            "host-diag: log slice {used_seq:04} closed by size ({}B >= {slice_max_bytes}B)",
                            writer.current_size_bytes()
                        );
                    }
                    writer.close().expect("log slice close");
                    drop(bus);
                }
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
            let janitor = std::thread::spawn(move || {
                let text_paths = janitor_paths;
                let deadline = std::time::Instant::now() + slice_duration;
                // J1b: remember paths rotated last cycle + their `.1` size right
                // after rotation, to detect a writer that stopped reopening (it
                // keeps growing `.1`; an idle process does not).
                let mut rotated_last: Vec<(PathBuf, u64)> = Vec::new();
                while std::time::Instant::now() < deadline
                    && !early_janitor.load(Ordering::Relaxed)
                {
                    // T-2 (ruling 2026-12-11): never sleep past the deadline —
                    // the main loop joins this thread after the slice, so a
                    // period longer than the slice silently stopped recording.
                    // Ruling 27=A: the sleep is interruptible on early close.
                    let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                    if !sleep_until_or_early(janitor_period.min(remaining), &early_janitor) {
                        break;
                    }
                    // Check BEFORE this cycle's rotations so `.1` is still last
                    // cycle's file.
                    for (p, size_at_rotation) in &rotated_last {
                        let gen1 = {
                            let mut s = p.as_os_str().to_owned();
                            s.push(".1");
                            PathBuf::from(s)
                        };
                        if let Ok(m) = std::fs::metadata(&gen1)
                            && m.len() > *size_at_rotation
                        {
                            eprintln!(
                                    "host-diag: janitor degraded — {} did not reopen after rotation (.1 grew {} -> {}); text capping bypassed",
                                    p.display(),
                                    size_at_rotation,
                                    m.len()
                                );
                        }
                    }
                    rotated_last.clear();
                    for p in &text_paths {
                        // J1: read the report instead of discarding it, so
                        // rename failures are visible rather than silent.
                        let rep = janitor_cycle(p, &janitor_params, &FsLogStat);
                        if rep.rename_failures > 0 {
                            eprintln!(
                                "host-diag: janitor rename failures on {}: rotations={} trimmed={} failures={}",
                                p.display(),
                                rep.rotations,
                                rep.trimmed,
                                rep.rename_failures
                            );
                        }
                        if rep.rotations > 0 {
                            let gen1 = {
                                let mut s = p.as_os_str().to_owned();
                                s.push(".1");
                                PathBuf::from(s)
                            };
                            if let Ok(m) = std::fs::metadata(&gen1) {
                                rotated_last.push((p.clone(), m.len()));
                            }
                        }
                    }
                }
            });

            // Runtime watch + trigger feeds: poll every second; config
            // changes apply NEXT cycle; trigger sources (cpu streak /
            // manual file) feed the engine (B3-1 rulings 13/14/15).
            let poll_deadline = std::time::Instant::now() + slice_duration;
            // One lightweight cpu probe (refresh-only) shared across polls.

            while std::time::Instant::now() < poll_deadline {
                tokio::time::sleep(Duration::from_secs(1)).await;
                if early_close.load(Ordering::Relaxed) {
                    break;
                }
                if watch.poll_once() {
                    println!(
                        "host-diag: runtime config reloaded (hash={:#x}, rejected={})",
                        watch.effective_hash(),
                        watch.rejected_reloads
                    );
                    // Ruling 20=A: a log_level change applies to the running
                    // drain task within the current slice (no restart).
                    // Ruling 49=A: an accepted reload re-arms the DEBUG TTL.
                    let now = Instant::now();
                    let effective = watch.effective();
                    level_gate.set_level(
                        &effective.log_level,
                        effective.log_debug_ttl,
                        now,
                    );
                    level_threshold.store(level_gate.threshold(), Ordering::Relaxed);
                }
                if level_gate.tick(Instant::now()) {
                    level_threshold.store(level_gate.threshold(), Ordering::Relaxed);
                    println!("host-diag: DEBUG log level TTL expired — filter reverted to info");
                }
                if let Some(rec) = trigger.feed_cpu(mediaservo_diag::cpu_percent_now()) {
                    println!(
                        "host-diag: trigger fired ({}), locked={} refused={}",
                        rec.result, rec.locked_now, rec.locked_refused
                    );
                }
                if let Some(rec) = trigger.poll_manual() {
                    println!(
                        "host-diag: trigger fired ({}), locked={} refused={}",
                        rec.result, rec.locked_now, rec.locked_refused
                    );
                }
            }

            let rec = rec.join().expect("self-sample thread");
            let _ = drain_task.await;
            let _ = janitor.join();

            // B3-1 deferred post-window lock: the close hook is the B2-2
            // retention hook's slot — session live + in window -> lock.
            // B3-2: a finished session exports its bundle here (the
            // session's evidence is fully on disk by now).
            let mut session_ended = false;
            for p in [&slice_path, &log_path] {
                if trigger.on_slice_closed(p) == SliceLockOutcome::SessionEnded {
                    session_ended = true;
                }
            }

            match rec {
                Ok((written, _bytes)) => {
                    println!("host-diag: slice {used_seq} closed, {written} self-sampled messages")
                }
                Err(e) => eprintln!("host-diag: self-sample failed: {e:?}"),
            }

            // Warden retention after every slice close (struct-tier
            // params — quota changes need the stop-window apply).
            let fs = FsWarden { diag_dir: out_dir.clone(), text_paths: text_paths.clone() };
            let params = WardenParams {
                floor_bytes: struct_cfg.floor_bytes,
                quota_bytes: struct_cfg.quota_bytes,
                retention_secs: struct_cfg.retention_secs,
                lock_budget_bytes: struct_cfg.lock_budget_bytes,
            };
            // W2: an unreachable floor would make every run delete all text and
            // all unlocked mcap. Refuse (skip the pass) instead of wiping evidence.
            if let Err(e) = check_floor_reachable(
                params.floor_bytes,
                total_bytes_of(&out_dir),
            ) {
                eprintln!("host-diag: warden retention pass skipped — {e}");
            } else {
                // S-1 (2026-12-11 ruling): the floor ladder is the ONLY floor
                // judge (D1=B single executor) and had no production caller —
                // run it before the quota/retention pass.
                let ladder = run_floor_ladder(&fs, &params);
                if ladder.text_old_deleted + ladder.text_current_cleared + ladder.mcap_deleted > 0 {
                    println!(
                        "host-diag: floor ladder evicted {} text-old, cleared {} text-current, deleted {} slice(s) ({} bytes)",
                        ladder.text_old_deleted,
                        ladder.text_current_cleared,
                        ladder.mcap_deleted,
                        ladder.mcap_deleted_bytes
                    );
                }
                if ladder.floor_exhausted {
                    eprintln!(
                        "host-diag: free space still below floor {}B after the ladder — degraded",
                        params.floor_bytes
                    );
                }
                let report = run_retention_pass(&fs, &params);
                if report.mcap_deleted > 0 {
                    println!(
                        "host-diag: warden deleted {} slice(s) ({} bytes)",
                        report.mcap_deleted, report.mcap_deleted_bytes
                    );
                }
            }
            // B3-2: finished session -> export the bundle (copy-only,
            // closed slices; recording never blocks), then lifecycle
            // sweep (72h, A6=B).
            if session_ended {
                match export_bundle(&out_dir) {
                    Ok(bundle) => println!("host-diag: bundle exported: {}", bundle.display()),
                    Err(e) => eprintln!("host-diag: bundle export: {e}"),
                }
            }
            let swept = sweep_bundles(&out_dir, BUNDLE_RETENTION_SECS);
            if swept > 0 {
                println!("host-diag: swept {swept} old bundle(s)");
            }
            slice_seq += 1;
        }
    });
}

// keep the runtime-tier type referenced even when defaults are used
// (the watch field's type parameter is the reference).
#[allow(dead_code)]
fn _type_anchor(_: &DiagRuntimeConfig) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn warden(diag: &str, texts: &[&str]) -> FsWarden {
        FsWarden {
            diag_dir: PathBuf::from(diag),
            text_paths: texts.iter().map(PathBuf::from).collect(),
        }
    }

    #[test]
    fn owns_the_diag_dir_and_any_rotation_beyond_six() {
        let w = warden("/d", &["/l/host-agent.out.log"]);
        assert!(w.owns(Path::new("/d/20200101-120000-000001.mcap")), "diag dir is owned");
        assert!(w.owns(Path::new("/l/host-agent.out.log")), "the live file is owned");
        assert!(w.owns(Path::new("/l/host-agent.out.log.1")), "generation 1");
        // T-3 regression: the old 1..=6 cap refused these, so the ladder
        // deleted unlocked mcap while the cheapest evidence survived.
        assert!(w.owns(Path::new("/l/host-agent.out.log.7")), "generation 7 must be owned");
        assert!(w.owns(Path::new("/l/host-agent.out.log.42")), "any digit count");
    }

    #[test]
    fn refuses_paths_that_only_look_like_rotations() {
        let w = warden("/d", &["/l/host-agent.out.log"]);
        // reverse assertions: ownership is a name shape, not a loose prefix
        assert!(!w.owns(Path::new("/l/host-agent.out.log.bak")), ".bak is not a generation");
        assert!(!w.owns(Path::new("/l/host-agent.out.log.1.tmp")), "suffix after digits");
        assert!(!w.owns(Path::new("/l/host-agent.out.logs.1")), "name must match exactly");
        assert!(!w.owns(Path::new("/l/host-agent.out.log.")), "empty generation");
        assert!(!w.owns(Path::new("/l/host-agent.out.log.x1")), "non-digit generation");
        assert!(!w.owns(Path::new("/other/host-agent.out.log.1")), "different directory");
        assert!(!w.owns(Path::new("/etc/passwd")), "unrelated file");
    }

    /// Ruling 31=A: a bad `diag:` section falls back only the diag config;
    /// the raw config stays available so log_roles still sees capturer/streamer.
    #[test]
    fn invalid_diag_section_keeps_raw_for_log_roles() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("host.yaml");
        std::fs::write(
            &path,
            "sources:\n  - id: cam0\nstreams:\n  - id: s0\n    source: cam0\ndiag:\n  slice_size_bytes: not-a-number\n",
        )
        .unwrap();
        let (cfg, raw) = load_struct_config(&path);
        assert_eq!(cfg, DiagConfig::default(), "bad diag section -> diag defaults");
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
        assert_eq!(slice_file_name("20231114-221320", false, 1), "20231114-221320-000001.mcap");
        assert_eq!(slice_file_name("20231114-221320", true, 1), "20231114-221320-log-000001.mcap");

        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("20231114-221320-000001.mcap"), b"a").unwrap();
        std::fs::write(dir.path().join("20231114-221320-log-000001.mcap"), b"b").unwrap();
        std::fs::write(dir.path().join("20231114-225959-000007.mcap"), b"c").unwrap();
        std::fs::write(dir.path().join("20231115-000000-000099.mcap"), b"d").unwrap();
        std::fs::write(dir.path().join("20231114-bad-000002.mcap"), b"e").unwrap();
        assert_eq!(next_seq_for_day(dir.path(), "20231114-"), 8, "max today seq + 1");

        // Same second/sequence collision advances instead of overwriting; a
        // .tmp leftover also counts as taken.
        std::fs::write(dir.path().join("20231114-221320-000009.mcap.tmp"), b"t").unwrap();
        let (main, log, seq) = allocate_slice_paths(dir.path(), "20231114-221320", 9);
        assert_eq!(seq, 10);
        assert!(main.ends_with("20231114-221320-000010.mcap"));
        assert!(log.ends_with("20231114-221320-log-000010.mcap"));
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
        assert!(sleep_until_or_early(Duration::from_millis(50), &stop));
        assert!(started.elapsed() >= Duration::from_millis(40));

        let stop = Arc::new(AtomicBool::new(false));
        let setter = stop.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            setter.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        assert!(!sleep_until_or_early(Duration::from_secs(10), &stop));
        t.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(3), "must wake promptly");
    }
}
