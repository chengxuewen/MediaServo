//! server-diag — thin server diagnostic process (Phase S ruling 2=A).
//!
//! Reuses the shared `mediaservo-diag` kernel: mcap slices, self-sampled
//! system/gpu/process channels, restricted FrameBus subscriber
//! (`telemetry/server/*` + `diag/log/*`, no `video/*`), per-room memory ring,
//! trigger engine, runtime hot-reload, bounded export worker, TTL sweeps.

#![deny(clippy::print_stdout, clippy::print_stderr)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mediaservo_common::config::{FoxgloveBridgeConfig, ServerConfig, ServerFoxgloveChannelsConfig};
use mediaservo_common::path_safe;
use mediaservo_diag::budget::{resolve_memory_budget_now, validate_ring_budget};
use mediaservo_diag::bus_sink::{
    SeqGapTracker, attach_log_subscriber_scoped, drain_logs_with_poll, mcap_channel_for_topic,
};
use mediaservo_diag::capture::sweep_capture_dir;
use mediaservo_diag::channels::channel;
use mediaservo_diag::export::{BUNDLE_RETENTION_SECS, ExportOptions, SnapshotProfile};
use mediaservo_diag::export_worker::{ExportEvent, ExportWorker};
use mediaservo_diag::foxglove_bridge::FoxgloveBridge;
use mediaservo_diag::foxglove_bridge::server::server_profile;
use mediaservo_diag::fs_warden::{FsWarden, rotated_path};
use mediaservo_diag::janitor::{FsLogStat, JanitorParams, janitor_cycle};
use mediaservo_diag::metadata::{
    CONFIG_ATTACHMENT_MEDIA_TYPE, safe_config_snapshot, server_metadata,
};
use mediaservo_diag::room_ring::{AnomalyTracker, RoomRing};
use mediaservo_diag::sampler::{
    DEFAULT_EXTERNAL_TOP_N, ProcessSampleConfig, ProcessSampler, sample_gpu, sample_system,
};
use mediaservo_diag::shutdown::{
    SHUTDOWN_DRAIN_GRACE, install_signal_handlers, is_shutdown_requested,
};
use mediaservo_diag::slice::{SliceMeta, SliceWriter, periodic_sync_due, periodic_sync_interval};
use mediaservo_diag::trigger::{SliceLockOutcome, TriggerEngine, TriggerSource};
use mediaservo_diag::warden::{
    WardenParams, check_floor_reachable, run_floor_ladder, run_retention_pass,
};
use mediaservo_diag::watch::RuntimeWatch;
use mediaservo_link::OpenPreset;

const SERVER_LOG_ROLES: &[&str] = &["server", "web", "weaknet-serve"];
const SERVER_TELEMETRY: &[&str] = &[
    "telemetry/server/rooms",
    "telemetry/server/sfu",
    "telemetry/server/audit",
    "telemetry/server/cred",
];

/// Pre-init CLI failure surface (argument/usage errors only).
#[allow(clippy::print_stderr)]
fn fail_cli(msg: &str, code: i32) -> ! {
    eprintln!("server-diag: {msg}");
    std::process::exit(code)
}

/// Post-init startup/runtime failure: emit a structured ERROR then exit.
fn fail_runtime(msg: &str, code: i32) -> ! {
    tracing::error!("server-diag: {msg}");
    std::process::exit(code)
}

fn unix_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn wall_ns() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0)
}

fn slice_timestamp(epoch_secs: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp(epoch_secs, 0)
        .map(|dt| dt.format("%Y%m%d-%H%M%S").to_string())
        .unwrap_or_else(|| "19700101-000000".to_string())
}

fn next_slice_path(out_dir: &Path, seq: &mut u64) -> PathBuf {
    loop {
        let name = format!("{}-{:06}.mcap", slice_timestamp(unix_secs()), *seq);
        let p = out_dir.join(&name);
        let mut tmp = p.as_os_str().to_owned();
        tmp.push(".tmp");
        if !p.exists() && !PathBuf::from(tmp).exists() {
            return p;
        }
        *seq += 1;
    }
}

fn room_replay_topic(room: &str) -> String {
    mediaservo_link::catalog::diag_room(room)
}

fn parse_manual_room(note: &str) -> Option<String> {
    let t = note.trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(t)
        && let Some(room) = v.get("room").and_then(|r| r.as_str())
    {
        return Some(room.to_string());
    }
    Some(t.to_string())
}

struct DiagLoop<'a> {
    cfg: &'a mediaservo_common::config::ServerDiagConfig,
    runtime: &'a mediaservo_diag::config::DiagRuntimeConfig,
    trigger: &'a mut TriggerEngine,
    ring: &'a mut RoomRing,
    anomaly: &'a mut AnomalyTracker,
    gap: &'a mut SeqGapTracker,
    writer: &'a mut SliceWriter,
    bridge: Option<&'a FoxgloveBridge>,
    chans: &'a mut HashMap<String, u16>,
    sys: &'a mut sysinfo::System,
    proc_sampler: &'a mut ProcessSampler,
    proc_cfg: &'a ProcessSampleConfig,
    last_sample: Instant,
    last_seal: Instant,
    last_fsync: Instant,
    size_exceeded: bool,
    janitor_paths: &'a [PathBuf],
    last_janitor: Instant,
    rotated_last: Vec<(PathBuf, u64)>,
    janitor_rotations: u64,
    janitor_failures: u64,
    janitor_degraded: bool,
}

impl DiagLoop<'_> {
    fn chan(&mut self, topic: &str) -> Result<u16, String> {
        let name = mcap_channel_for_topic(topic);
        if let Some(id) = self.chans.get(&name) {
            return Ok(*id);
        }
        let id = if name == mediaservo_diag::foxglove_log::FOXGLOVE_LOG_CHANNEL {
            self.writer.add_log_channel(&name)
        } else {
            self.writer.add_channel(&name)
        }
        .map_err(|e| e.to_string())?;
        self.chans.insert(name, id);
        Ok(id)
    }

    fn run_janitor_tick(&mut self) {
        if self.last_janitor.elapsed()
            < Duration::from_secs(self.runtime.janitor_period_secs.max(1))
        {
            return;
        }
        self.last_janitor = Instant::now();
        for (p, size_at_rotation) in &self.rotated_last {
            let gen1 = rotated_path(p, 1);
            if let Ok(m) = std::fs::metadata(&gen1)
                && m.len() > *size_at_rotation
            {
                self.janitor_degraded = true;
                tracing::warn!(
                    "server-diag: janitor degraded — {} did not reopen after rotation (.1 grew {} -> {})",
                    p.display(),
                    size_at_rotation,
                    m.len()
                );
            }
        }
        self.rotated_last.clear();
        let params = JanitorParams {
            max_bytes: self.runtime.janitor_max_bytes,
            max_generations: self.runtime.janitor_max_generations,
        };
        for p in self.janitor_paths {
            let rep = janitor_cycle(p, &params, &FsLogStat);
            self.janitor_failures += rep.rename_failures as u64;
            self.janitor_rotations += rep.rotations as u64;
            if rep.rename_failures > 0 {
                tracing::warn!(
                    "server-diag: janitor rename failures on {}: failures={}",
                    p.display(),
                    rep.rename_failures
                );
            }
            if rep.rotations > 0 {
                let gen1 = rotated_path(p, 1);
                if let Ok(m) = std::fs::metadata(&gen1) {
                    self.rotated_last.push((p.clone(), m.len()));
                }
            }
        }
    }

    fn write_self_samples(&mut self) {
        if self.last_sample.elapsed()
            < Duration::from_secs(self.runtime.sample_interval_secs.max(1))
        {
            return;
        }
        self.last_sample = Instant::now();
        self.sys.refresh_cpu_usage();
        let ts = wall_ns();
        let system = sample_system(self.sys);
        let cpu = system.cpu_percent;
        if let Ok(json) = serde_json::to_string(&system) {
            if let Ok(ch) = self.writer.add_channel(channel::SYSTEM) {
                let _ = self.writer.write_message(ch, ts, json.as_bytes());
            }
            if let Some(b) = self.bridge {
                b.publish(channel::SYSTEM, ts, json.as_bytes());
            }
        }
        if let Ok(json) = serde_json::to_string(&sample_gpu()) {
            if let Ok(ch) = self.writer.add_channel(channel::GPU) {
                let _ = self.writer.write_message(ch, ts, json.as_bytes());
            }
            if let Some(b) = self.bridge {
                b.publish(channel::GPU, ts, json.as_bytes());
            }
        }
        let snapshot = self.proc_sampler.sample(self.sys, self.proc_cfg);
        if let Ok(json) = serde_json::to_string(&snapshot) {
            if let Ok(ch) = self.writer.add_channel(channel::PROCESS) {
                let _ = self.writer.write_message(ch, ts, json.as_bytes());
            }
            if let Some(b) = self.bridge {
                b.publish(channel::PROCESS, ts, json.as_bytes());
            }
        }
        if let Some(rec) = self.trigger.feed_cpu(cpu) {
            self.handle_trigger(rec);
        }
    }

    fn handle_trigger(&mut self, rec: mediaservo_diag::trigger::TriggerRecord) {
        let (room, is_manual) = match &rec.source {
            TriggerSource::Manual(note) => (parse_manual_room(note), true),
            _ => (None, false),
        };
        let flush: Vec<(String, Vec<mediaservo_diag::room_ring::RoomRingSample>)> = if is_manual {
            match room {
                Some(r) if r != "all" && self.ring.room_len(&r) > 0 => {
                    vec![(r.clone(), self.ring.flush_room(&r))]
                }
                _ => self.ring.flush_all(),
            }
        } else {
            // external/relative events escalate: flush all tracked rings
            self.ring.flush_all()
        };
        for (rid, samples) in flush {
            let topic = room_replay_topic(&rid);
            let Ok(ch) = self.chan(&topic) else { continue };
            let bridge_topic = mcap_channel_for_topic(&topic);
            for s in samples {
                let ts_ns = s.ts_ms.saturating_mul(1_000_000);
                let bytes = s.payload.as_bytes();
                let _ = self.writer.write_message(ch, ts_ns, bytes);
                if let Some(b) = self.bridge {
                    b.publish(&bridge_topic, ts_ns, bytes);
                }
            }
        }
    }

    fn on_frame(&mut self, frame: mediaservo_diag::bus_sink::LogFrame) {
        self.gap.observe(&frame.topic, frame.meta.seq);
        let ts = wall_ns();
        if frame.topic == "telemetry/server/rooms" {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&frame.payload) {
                let ts_ms = v.get("ts_ms").and_then(|x| x.as_u64()).unwrap_or(ts / 1_000_000);
                let mut counts = Vec::new();
                if let Some(rooms) = v.get("rooms").and_then(|r| r.as_array()) {
                    for room in rooms {
                        if let Some(id) = room.get("id").and_then(|x| x.as_str()) {
                            let peers =
                                room.get("peers").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                            counts.push((id.to_string(), peers));
                            self.ring.push(id, ts_ms, room.to_string());
                        }
                    }
                }
                if let Some((room, ratio)) = self.anomaly.observe(&counts) {
                    let rec =
                        self.trigger.on_bus_event(format!("anomaly:room={room},ratio={ratio:.2}"));
                    self.handle_trigger(rec);
                }
            }
        } else if frame.topic == "telemetry/server/audit"
            && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&frame.payload)
        {
            let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("");
            if matches!(
                kind,
                "auth_failure" | "peer_leave" | "device_offline" | "room_destroy" | "estop_audit"
            ) {
                let rec = self.trigger.on_bus_event(format!("audit:{kind}"));
                self.handle_trigger(rec);
            }
        }
        if let Ok(ch) = self.chan(&frame.topic) {
            if frame.topic.starts_with("diag/log/") {
                let payload = mediaservo_diag::foxglove_log::foxglove_log_payload(
                    &frame.payload,
                    &frame.topic,
                    ts,
                )
                .to_string();
                let _ = self.writer.write_message(ch, ts, payload.as_bytes());
                if let Some(b) = self.bridge {
                    b.publish(
                        mediaservo_diag::foxglove_log::FOXGLOVE_LOG_CHANNEL,
                        ts,
                        payload.as_bytes(),
                    );
                }
            } else {
                let _ = self.writer.write_message(ch, ts, &frame.payload);
                if let Some(b) = self.bridge {
                    b.publish(&mcap_channel_for_topic(&frame.topic), ts, &frame.payload);
                }
            }
        }
    }

    fn drain_shutdown_grace(
        &mut self,
        streams: &[(mediaservo_link::FrameTopic, mediaservo_link::FrameStream)],
        rt: &tokio::runtime::Runtime,
    ) {
        let deadline = Instant::now() + SHUTDOWN_DRAIN_GRACE;
        while Instant::now() < deadline {
            let mut frames = Vec::new();
            rt.block_on(async {
                drain_logs_with_poll(streams.to_vec(), 1, |f| frames.push(f)).await;
            });
            for f in frames {
                self.on_frame(f);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50).min(remaining));
        }
    }

    fn tick(
        &mut self,
        streams: &[(mediaservo_link::FrameTopic, mediaservo_link::FrameStream)],
        rt: &tokio::runtime::Runtime,
    ) {
        let mut frames = Vec::new();
        rt.block_on(async {
            drain_logs_with_poll(streams.to_vec(), 1, |f| frames.push(f)).await;
        });
        for f in frames {
            self.on_frame(f);
        }
        if let Some(rec) = self.trigger.poll_manual() {
            self.handle_trigger(rec);
        }
        self.write_self_samples();
        // Write any engine-queued trigger records (record/result) to /diag/event.
        let pending = mediaservo_diag::trigger::take_pending(&self.trigger.pending());
        if !pending.is_empty() {
            let ts = wall_ns();
            for json in pending {
                if let Ok(ch) = self.writer.add_channel(channel::EVENT) {
                    let _ = self.writer.write_message(ch, ts, json.as_bytes());
                }
                if let Some(b) = self.bridge {
                    b.publish(channel::EVENT, ts, json.as_bytes());
                }
            }
        }
        self.run_janitor_tick();
        if self.last_seal.elapsed() >= Duration::from_secs(1) {
            self.last_seal = Instant::now();
            if self.writer.seal_chunk().is_ok()
                && self.writer.current_size_bytes() >= self.cfg.slice_size_bytes
            {
                self.size_exceeded = true;
            }
            let now = Instant::now();
            let interval = periodic_sync_interval(self.runtime.fsync_interval_secs);
            if periodic_sync_due(interval, self.last_fsync, now) {
                if let Err(e) = self.writer.sync_data() {
                    tracing::error!("server-diag: slice fsync failed: {e}");
                }
                self.last_fsync = now;
            }
        }
    }
}

struct Args {
    config_path: PathBuf,
    runtime_path: PathBuf,
}

/// Parse CLI args before logging initialization (usage/unknown-arg output is a
/// CLI exception; see docs/reference/logging.md §5).
#[allow(clippy::print_stderr)]
fn parse_args() -> Result<Args, String> {
    let mut config_arg: Option<PathBuf> = None;
    let mut runtime_arg: Option<PathBuf> = None;
    let mut args = path_safe::utf8_args_tail()?.into_iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--config" => config_arg = args.next().map(PathBuf::from),
            "--runtime" => runtime_arg = args.next().map(PathBuf::from),
            "run" => {}
            other => eprintln!("server-diag: unknown arg {other:?} ignored"),
        }
    }
    let config_path = config_arg.ok_or("--config <server.yaml> is required")?;
    let runtime_path = runtime_arg.unwrap_or_else(|| {
        config_path.parent().unwrap_or_else(|| Path::new(".")).join("diag.runtime.yaml")
    });
    Ok(Args { config_path, runtime_path })
}

fn parse_server_bridge_config(
    doc: &serde_yaml::Value,
) -> (FoxgloveBridgeConfig, ServerFoxgloveChannelsConfig, Option<String>) {
    let mut invalid = None;
    let bridge = match mediaservo_diag::config::parse_foxglove_bridge_subtree(doc) {
        Ok(Some(cfg)) => cfg,
        Ok(None) => FoxgloveBridgeConfig::default(),
        Err(e) => {
            invalid = Some(e);
            FoxgloveBridgeConfig::default()
        }
    };
    let channels = match mediaservo_diag::config::parse_server_foxglove_channels_subtree(doc) {
        Ok(Some(cfg)) => cfg,
        Ok(None) => ServerFoxgloveChannelsConfig::default(),
        Err(e) => {
            if invalid.is_none() {
                invalid = Some(e);
            }
            ServerFoxgloveChannelsConfig::default()
        }
    };
    (bridge, channels, invalid)
}

fn run(args: Args) -> Result<(), String> {
    let Args { config_path, runtime_path } = args;
    let config_raw = std::fs::read_to_string(&config_path)
        .map_err(|e| format!("config {}: {e} — refusing to start", config_path.display()))?;
    let doc: serde_yaml::Value = serde_yaml::from_str(&config_raw).map_err(|e| {
        format!("config {} parse: YAML parse error: {e} — refusing to start", config_path.display())
    })?;
    let (bridge_config, channels_config, bridge_invalid) = parse_server_bridge_config(&doc);
    let strict_doc = mediaservo_diag::config::strip_foxglove_bridge_subtrees(&doc);
    let server_cfg: ServerConfig =
        mediaservo_server::config_loader::load_static_server_config_value(&strict_doc).map_err(
            |e| format!("config {} parse: {e} — refusing to start", config_path.display()),
        )?;
    let diag_cfg = server_cfg
        .diag
        .clone()
        .ok_or("server.yaml has no diag: section (disabled) — refusing to start")?;
    diag_cfg.validate().map_err(|e| format!("config invalid: {e}"))?;
    if !diag_cfg.enabled {
        return Err("diag.enabled=false — refusing to start".into());
    }
    let (runtime_budget, budget_source) = resolve_memory_budget_now();
    let ring_bytes = validate_ring_budget(
        diag_cfg.max_rooms_tracked,
        diag_cfg.ring_window_secs,
        runtime_budget,
    )?;
    // Main server.yaml `diag.runtime` is the source of truth; an explicit
    // --runtime (or the sibling diag.runtime.yaml default) is the legacy
    // compatibility fallback. Invalid runtime at startup => defaults + WARN +
    // continue (ruling 5=A); static server.yaml errors still refuse to start.
    let mut watch = RuntimeWatch::load_main(&config_path, Some(&runtime_path));
    let out_dir = mediaservo_diag::paths::resolve_instance_path(&config_path, &diag_cfg.out_dir)
        .ok_or("cannot resolve diag.out_dir")?;
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("create {}: {e}", out_dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&out_dir, std::fs::Permissions::from_mode(0o700));
    }
    let instance_root =
        mediaservo_diag::paths::instance_root(&config_path).unwrap_or_else(|| PathBuf::from("."));
    let log_dir_path = instance_root.join("run/logs");
    let log_dir = log_dir_path.to_string_lossy().into_owned();
    let janitor_paths = mediaservo_server::app_logs::app_log_paths(&instance_root, &log_dir, true);
    let capture_dir = mediaservo_diag::paths::capture_dir(&instance_root);
    let effective_floor = match check_floor_reachable(
        diag_cfg.floor_bytes,
        mediaservo_diag::total_bytes_of(&out_dir),
    ) {
        Ok(()) => diag_cfg.floor_bytes,
        Err(e) => {
            tracing::warn!("server-diag: floor degraded to 0 — {e}");
            0
        }
    };
    install_signal_handlers()?;
    let recovery = mediaservo_diag::recovery::recover_stale_slice_temps(&out_dir);
    recovery.log_startup("server-diag");
    let safe_snapshot = safe_config_snapshot(&config_raw, SnapshotProfile::Server)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;

    let mut bridge_status = String::from("disabled");
    let mut bridge: Option<Arc<FoxgloveBridge>> = None;
    if let Some(e) = &bridge_invalid {
        tracing::error!(
            field = "diag.foxglove_bridge",
            "server-diag: invalid diag.foxglove_bridge config: {e} — recording continues, bridge disabled"
        );
        bridge_status = "failed: invalid config".to_string();
    } else {
        match rt
            .block_on(FoxgloveBridge::from_config(&bridge_config, server_profile(&channels_config)))
        {
            Ok(Some(b)) => {
                bridge_status = b.url();
                bridge = Some(Arc::new(b));
            }
            Ok(None) => {}
            Err(e) => {
                tracing::error!(
                    "server-diag: foxglove bridge start failed: {e} — recording continues"
                );
                bridge_status = format!("failed: {e}");
            }
        }
    }
    tracing::info!(
        "server-diag: out={} slice={}s quota={}B floor={}B budget={}B({}) ring_est={}B runtime_source={} foxglove_bridge={}",
        out_dir.display(),
        diag_cfg.slice_duration_secs,
        diag_cfg.quota_bytes,
        diag_cfg.floor_bytes,
        runtime_budget,
        budget_source,
        ring_bytes,
        watch.source().as_str(),
        bridge_status,
    );

    let mut trigger =
        TriggerEngine::new(diag_cfg.trigger.clone(), &out_dir, diag_cfg.lock_budget_bytes);
    let mut ring = RoomRing::new(diag_cfg.max_rooms_tracked, diag_cfg.ring_window_secs);
    let mut anomaly = AnomalyTracker::new(
        diag_cfg.trigger.anomaly_ratio_threshold,
        diag_cfg.trigger.anomaly_sustain_secs,
    );
    let mut gap = SeqGapTracker::default();
    let export_worker = ExportWorker::new(8);
    let proc_cfg = ProcessSampleConfig {
        instance_dirs: vec![instance_root.clone()],
        top_n: DEFAULT_EXTERNAL_TOP_N,
    };
    let mut proc_sampler = ProcessSampler::system();
    let mut sys = sysinfo::System::new();
    sys.refresh_all();

    let mut topics: Vec<String> =
        SERVER_LOG_ROLES.iter().map(|r| mediaservo_link::catalog::diag_log(r)).collect();
    topics.extend(SERVER_TELEMETRY.iter().map(|t| t.to_string()));
    let attached = attach_log_subscriber_scoped(OpenPreset::ServerDiag, &topics)
        .map_err(|e| format!("bus attach: {e}"))?;
    let (_bus, streams) = attached;
    tracing::info!("server-diag: subscribed {} restricted topics", topics.len());

    let mut seq = 1u64;
    loop {
        if is_shutdown_requested() {
            tracing::info!("server-diag: shutdown requested — exiting before next slice");
            if let Some(b) = &bridge {
                rt.block_on(b.stop());
            }
            return Ok(());
        }
        let slice_start = Instant::now();
        let rt_cfg = watch.effective().clone();
        let slice_path = next_slice_path(&out_dir, &mut seq);
        seq += 1;
        let metadata = server_metadata(env!("CARGO_PKG_VERSION"), &config_raw, Some(&rt_cfg));
        let meta = SliceMeta {
            metadata,
            attachment: Some((
                "server.yaml.snapshot".to_string(),
                CONFIG_ATTACHMENT_MEDIA_TYPE.to_string(),
                safe_snapshot.clone().into_bytes(),
            )),
        };
        let mut writer = SliceWriter::create(&slice_path).map_err(|e| e.to_string())?;
        meta.write_into(&mut writer, wall_ns()).map_err(|e| e.to_string())?;
        let mut chans = HashMap::new();
        let mut loop_ctx = DiagLoop {
            cfg: &diag_cfg,
            runtime: &rt_cfg,
            trigger: &mut trigger,
            ring: &mut ring,
            anomaly: &mut anomaly,
            gap: &mut gap,
            writer: &mut writer,
            bridge: bridge.as_deref(),
            chans: &mut chans,
            sys: &mut sys,
            proc_sampler: &mut proc_sampler,
            proc_cfg: &proc_cfg,
            last_sample: Instant::now() - Duration::from_secs(10),
            last_seal: Instant::now(),
            last_fsync: Instant::now(),
            size_exceeded: false,
            janitor_paths: &janitor_paths,
            last_janitor: Instant::now() - Duration::from_secs(10),
            rotated_last: Vec::new(),
            janitor_rotations: 0,
            janitor_failures: 0,
            janitor_degraded: false,
        };
        while slice_start.elapsed() < Duration::from_secs(diag_cfg.slice_duration_secs)
            && !loop_ctx.size_exceeded
            && !is_shutdown_requested()
        {
            watch.poll_once();
            loop_ctx.tick(&streams, &rt);
            std::thread::sleep(Duration::from_millis(50));
        }
        let shutdown_requested = is_shutdown_requested();
        if shutdown_requested {
            loop_ctx.drain_shutdown_grace(&streams, &rt);
        }
        let jan_stats =
            (loop_ctx.janitor_rotations, loop_ctx.janitor_failures, loop_ctx.janitor_degraded);
        drop(loop_ctx);
        writer.close().map_err(|e| e.to_string())?;
        if shutdown_requested {
            if let Some(b) = &bridge {
                rt.block_on(b.stop());
            }
            tracing::info!("server-diag: shutdown requested — slice closed; exiting");
            return Ok(());
        }
        // Warden retention/floor pass over all diag artifacts + text logs.
        let fs_warden = FsWarden { diag_dir: out_dir.clone(), text_paths: janitor_paths.clone() };
        let wparams = WardenParams {
            floor_bytes: effective_floor,
            quota_bytes: diag_cfg.quota_bytes,
            retention_secs: diag_cfg.retention_secs,
            lock_budget_bytes: diag_cfg.lock_budget_bytes,
        };
        let ladder = run_floor_ladder(&fs_warden, &wparams);
        if ladder.text_old_deleted + ladder.text_current_cleared + ladder.mcap_deleted > 0 {
            tracing::info!(
                "server-diag: floor ladder text-old={} text-current={} mcap={}",
                ladder.text_old_deleted,
                ladder.text_current_cleared,
                ladder.mcap_deleted
            );
        }
        if ladder.floor_exhausted {
            tracing::warn!(
                "server-diag: free space still below floor {}B — degraded",
                wparams.floor_bytes
            );
        }
        let wrep = run_retention_pass(&fs_warden, &wparams);
        if wrep.mcap_deleted + wrep.bundles_deleted > 0 {
            tracing::info!(
                "server-diag: warden deleted {} slice(s) {} bundle(s)",
                wrep.mcap_deleted,
                wrep.bundles_deleted
            );
        }
        if jan_stats.2 {
            tracing::warn!("server-diag: janitor degraded (text capping bypassed)");
        }
        if jan_stats.0 > 0 || jan_stats.1 > 0 {
            tracing::info!(
                "server-diag: janitor rotations={} failures={}",
                jan_stats.0,
                jan_stats.1
            );
        }
        let ended = matches!(trigger.on_slice_closed(&slice_path), SliceLockOutcome::SessionEnded);
        if ended {
            let opts = ExportOptions {
                config_raw: Some(config_raw.clone()),
                profile: SnapshotProfile::Server,
                ..Default::default()
            };
            if !export_worker.try_export(&out_dir, opts) {
                tracing::warn!("server-diag: export queue full — job dropped");
            }
        }
        let _ = export_worker.try_sweep(&out_dir, BUNDLE_RETENTION_SECS);
        // Server-diag owns only the 24h TTL cleanup of sealed capture files
        // (never reads raw capture content; active temp files are skipped).
        let _ = sweep_capture_dir(
            &capture_dir,
            mediaservo_diag::trigger::wall_ns() / 1_000_000_000,
            false,
        );
        while let Some(ev) = export_worker.try_recv_event() {
            match ev {
                ExportEvent::Exported { path, .. } => {
                    tracing::info!("server-diag: bundle {}", path.display())
                }
                ExportEvent::Failed { error, .. } => {
                    tracing::error!("server-diag: bundle failed: {error}")
                }
                ExportEvent::Swept { removed, .. } if removed > 0 => {
                    tracing::info!("server-diag: swept {removed} bundle(s)")
                }
                _ => {}
            }
        }
        tracing::info!("server-diag: slice closed {} (gap={})", slice_path.display(), gap.gaps);
        if slice_start.elapsed() < Duration::from_millis(50) {
            rt.block_on(async { tokio::time::sleep(Duration::from_millis(50)).await });
        }
    }
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => fail_cli(&e, 1),
    };
    mediaservo_common::logging::init(mediaservo_common::logging::LoggingConfig::default());
    if let Err(e) = run(args) {
        fail_runtime(&e, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_replay_topic_maps_to_diag_room_channel() {
        let topic = room_replay_topic("r1");
        assert_eq!(topic, "diag/room/r1");
        assert_eq!(mediaservo_diag::bus_sink::mcap_channel_for_topic(&topic), "/diag/room/r1");
    }

    #[test]
    fn recovery_log_startup_emits_tracing_json_levels() {
        use mediaservo_diag::recovery::{RecoveredSlice, RecoveryReport};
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
                messages: 1,
                metadata: 0,
                attachments: 0,
                lossy: false,
            }],
            ..Default::default()
        };
        let buf = Arc::new(Mutex::new(Vec::new()));
        let sub = tracing_subscriber::fmt()
            .json()
            .with_writer(Cap(buf.clone()))
            .with_ansi(false)
            .finish();
        tracing::subscriber::with_default(sub, || report.log_startup("server-diag"));
        let out = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
        let events: Vec<serde_json::Value> =
            out.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        assert!(
            events.iter().any(|v| v["level"] == "INFO"
                && v["fields"]["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("server-diag: startup recovery recovered=1"))),
            "server-diag recovery INFO event missing: {out}"
        );
    }

    #[test]
    fn startup_invalid_runtime_defaults_and_warns() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("server.yaml");
        std::fs::write(&main, "diag:\n  enabled: true\n  runtime:\n    sample_interval_secs: 0\n")
            .unwrap();
        let w = RuntimeWatch::load_main(&main, None);
        assert_eq!(w.effective(), &mediaservo_diag::config::DiagRuntimeConfig::default());
        let warning = w.last_warning().unwrap_or_default();
        assert!(warning.contains("invalid at startup"), "{warning}");
        assert!(warning.contains("sample_interval_secs"), "{warning}");
    }
}
