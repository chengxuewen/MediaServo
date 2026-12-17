//! Slice-window tasks extracted from `host-diag` main (R4-5, rulings 2=A/3=A):
//! log/telemetry drain, janitor thread, warden retention pass, and the 1s
//! runtime/trigger poll loop.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use mediaservo_diag::bus_sink::{attach_log_subscriber, drain_logs, mcap_log_channel};
use mediaservo_diag::channels::channel;
use mediaservo_diag::fs_warden::{FsWarden, rotated_path};
use mediaservo_diag::janitor::{FsLogStat, JanitorParams, janitor_cycle};
use mediaservo_diag::recorder::sleep_interruptible;
use mediaservo_diag::sampler::{MediaSample, samples_from_streamer_json};
use mediaservo_diag::shutdown::{SHUTDOWN_DRAIN_GRACE, is_shutdown_requested};
use mediaservo_diag::slice::{
    SliceMeta, SliceWriter, periodic_sync_due, periodic_sync_interval,
};
use mediaservo_diag::total_bytes_of;
use mediaservo_diag::trigger::TriggerEngine;
use mediaservo_diag::warden::{
    WardenParams, check_floor_reachable, run_floor_ladder, run_retention_pass,
};
use mediaservo_diag::watch::RuntimeWatch;

use super::{DRAIN_POLL, LevelGate};

/// Everything the log/telemetry drain needs for one slice window (R4-5: a
/// context struct instead of a ten-argument function).
pub(super) struct DrainCtx {
    pub(super) topics: Vec<String>,
    pub(super) log_topics: Vec<String>,
    pub(super) log_path: PathBuf,
    pub(super) meta: SliceMeta,
    pub(super) stream_ids: Vec<String>,
    pub(super) level_threshold: Arc<std::sync::atomic::AtomicU8>,
    pub(super) early_close: Arc<AtomicBool>,
    pub(super) slice_duration: Duration,
    pub(super) slice_max_bytes: u64,
    pub(super) used_seq: u64,
    pub(super) fsync_interval_secs: u64,
}

/// Attach the log/telemetry subscriber and drain it into the log slice.
pub(super) fn spawn_drain_task(ctx: DrainCtx) -> tokio::task::JoinHandle<()> {
    let DrainCtx {
        topics,
        log_topics,
        log_path,
        meta,
        stream_ids,
        level_threshold,
        early_close,
        slice_duration,
        slice_max_bytes,
        used_seq,
        fsync_interval_secs,
    } = ctx;
    tokio::task::spawn(async move {
        let attached = attach_log_subscriber(&topics);
        if let Err(e) = &attached {
            eprintln!("host-diag: log/telemetry subscriber attach failed: {e}");
        }
        if let Ok((bus, streams)) = attached {
            let mut writer = SliceWriter::create(&log_path).expect("slice create");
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
            if let Err(e) = meta.write_into(&mut writer, meta_ts) {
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
            let fsync_interval = periodic_sync_interval(fsync_interval_secs);
            let mut last_fsync = std::time::Instant::now();
            // Ruling 22=A: the log slice closes on size too — a log
            // storm would otherwise grow one slice to the quota.
            let mut close_by_size = false;
            let mut drain_deadline: Option<Instant> = None;
            while slice_start.elapsed() < slice_duration {
                if is_shutdown_requested() {
                    let deadline =
                        *drain_deadline.get_or_insert_with(|| Instant::now() + SHUTDOWN_DRAIN_GRACE);
                    if Instant::now() >= deadline {
                        break;
                    }
                } else if early_close.load(Ordering::Relaxed) {
                    break;
                }
                let streams_v = streams.clone();
                let threshold = level_threshold.load(Ordering::Relaxed);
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
                                && let Err(e) = writer.write_message(rtp_ch, ts_ns, json.as_bytes())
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
                    // CC26 / §1.9.3: keep the tee-injected required fields
                    // (pid/instance_dir/ts_mono_ns) visible at mcap top level;
                    // legal JSON lines are stored as kind=json, plain text as kind=text.
                    let line = String::from_utf8_lossy(&frame.payload).trim_end().to_string();
                    let mut obj = match serde_json::from_str::<serde_json::Value>(&line) {
                        Ok(serde_json::Value::Object(map)) => map,
                        _ => {
                            let mut m = serde_json::Map::new();
                            m.insert("kind".to_string(), serde_json::json!("text"));
                            m.insert("line".to_string(), serde_json::json!(line));
                            m
                        }
                    };
                    obj.entry("topic".to_string())
                        .or_insert_with(|| serde_json::json!(frame.topic));
                    obj.entry("kind".to_string()).or_insert_with(|| serde_json::json!("json"));
                    let payload = serde_json::Value::Object(obj).to_string();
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
                    for id in &stream_ids {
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
                    let now = Instant::now();
                    if periodic_sync_due(fsync_interval, last_fsync, now) {
                        if let Err(e) = writer.sync_data() {
                            eprintln!("host-diag: log slice fsync failed: {e}");
                        }
                        last_fsync = now;
                    }
                    if writer.current_size_bytes() >= slice_max_bytes {
                        early_close.store(true, Ordering::Relaxed);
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
            if let Err(e) = writer.close() {
                eprintln!("host-diag: log slice close failed: {e}");
            }
            drop(bus);
        }
    })
}

/// One slice window's janitor thread (runtime-tier caps/period, 10=B).
pub(super) struct JanitorCtx {
    pub(super) text_paths: Vec<PathBuf>,
    pub(super) params: JanitorParams,
    pub(super) period: Duration,
    pub(super) slice_duration: Duration,
    pub(super) early_close: Arc<AtomicBool>,
}

/// Cap the text logs by external rename until the slice window ends.
pub(super) fn spawn_janitor(ctx: JanitorCtx) -> std::thread::JoinHandle<()> {
    let JanitorCtx { text_paths, params, period, slice_duration, early_close } = ctx;
    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + slice_duration;
        // J1b: remember paths rotated last cycle + their `.1` size right
        // after rotation, to detect a writer that stopped reopening (it
        // keeps growing `.1`; an idle process does not).
        let mut rotated_last: Vec<(PathBuf, u64)> = Vec::new();
        while std::time::Instant::now() < deadline && !early_close.load(Ordering::Relaxed) {
            // T-2 (ruling 2026-12-11): never sleep past the deadline —
            // the main loop joins this thread after the slice, so a
            // period longer than the slice silently stopped recording.
            // Ruling 27=A: the sleep is interruptible on early close.
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if !sleep_interruptible(period.min(remaining), Some(early_close.as_ref())) {
                break;
            }
            // Check BEFORE this cycle's rotations so `.1` is still last
            // cycle's file.
            for (p, size_at_rotation) in &rotated_last {
                let gen1 = rotated_path(p, 1);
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
                let rep = janitor_cycle(p, &params, &FsLogStat);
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
                    let gen1 = rotated_path(p, 1);
                    if let Ok(m) = std::fs::metadata(&gen1) {
                        rotated_last.push((p.clone(), m.len()));
                    }
                }
            }
        }
    })
}

/// Warden retention after a slice close (struct-tier params — quota changes
/// need the stop-window apply).
pub(super) struct WardenCtx {
    pub(super) out_dir: PathBuf,
    pub(super) text_paths: Vec<PathBuf>,
    pub(super) params: WardenParams,
}

/// Floor ladder, then the quota/retention pass, over the diag dir.
pub(super) fn run_warden(ctx: &WardenCtx) {
    let fs = FsWarden { diag_dir: ctx.out_dir.clone(), text_paths: ctx.text_paths.clone() };
    let params = &ctx.params;
    // W2: an unreachable floor would make every run delete all text and
    // all unlocked mcap. Refuse (skip the pass) instead of wiping evidence.
    if let Err(e) = check_floor_reachable(params.floor_bytes, total_bytes_of(&ctx.out_dir)) {
        eprintln!("host-diag: warden retention pass skipped — {e}");
        return;
    }
    // S-1 (2026-12-11 ruling): the floor ladder is the ONLY floor
    // judge (D1=B single executor) and had no production caller —
    // run it before the quota/retention pass.
    let ladder = run_floor_ladder(&fs, params);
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
    let report = run_retention_pass(&fs, params);
    if report.mcap_deleted > 0 {
        println!(
            "host-diag: warden deleted {} slice(s) ({} bytes)",
            report.mcap_deleted, report.mcap_deleted_bytes
        );
    }
}

/// State the 1s poll loop borrows for one slice window.
pub(super) struct PollCtx<'a> {
    pub(super) watch: &'a mut RuntimeWatch,
    pub(super) trigger: &'a mut TriggerEngine,
    pub(super) level_gate: &'a mut LevelGate,
    pub(super) level_threshold: &'a Arc<AtomicU8>,
    pub(super) early_close: &'a Arc<AtomicBool>,
    pub(super) slice_duration: Duration,
}

/// Poll runtime config + trigger feeds every second until the slice window
/// ends or the shared early-close signal fires.
pub(super) async fn poll_slice_window(ctx: PollCtx<'_>) {
    let poll_deadline = Instant::now() + ctx.slice_duration;
    let mut next_poll = Instant::now() + Duration::from_secs(1);
    while Instant::now() < poll_deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if is_shutdown_requested() {
            ctx.early_close.store(true, Ordering::Relaxed);
            break;
        }
        if ctx.early_close.load(Ordering::Relaxed) {
            break;
        }
        if Instant::now() < next_poll {
            continue;
        }
        next_poll = Instant::now() + Duration::from_secs(1);
        if ctx.watch.poll_once() {
            println!(
                "host-diag: runtime config reloaded (hash={:#x}, rejected={})",
                ctx.watch.effective_hash(),
                ctx.watch.rejected_reloads
            );
            // Ruling 20=A: a log_level change applies to the running
            // drain task within the current slice (no restart).
            // Ruling 49=A: an accepted reload re-arms the DEBUG TTL.
            let now = Instant::now();
            let effective = ctx.watch.effective();
            ctx.level_gate.set_level(&effective.log_level, effective.log_debug_ttl, now);
            ctx.level_threshold.store(ctx.level_gate.threshold(), Ordering::Relaxed);
        }
        if ctx.level_gate.tick(Instant::now()) {
            ctx.level_threshold.store(ctx.level_gate.threshold(), Ordering::Relaxed);
            println!("host-diag: DEBUG log level TTL expired — filter reverted to info");
        }
        if let Some(rec) = ctx.trigger.feed_cpu(mediaservo_diag::cpu_percent_now()) {
            println!(
                "host-diag: trigger fired ({}), locked={} refused={}",
                rec.result, rec.locked_now, rec.locked_refused
            );
        }
        if let Some(rec) = ctx.trigger.poll_manual() {
            println!(
                "host-diag: trigger fired ({}), locked={} refused={}",
                rec.result, rec.locked_now, rec.locked_refused
            );
        }
    }
}
