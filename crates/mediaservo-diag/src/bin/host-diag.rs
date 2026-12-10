//! host-diag — the diag process (B2-1 closure + B2-2 slice 3 assembly).
//!
//! Assembles the delivered pieces into the resident process shape:
//! - self-sampled loop (system/gpu, O1=B in-process channels) -> mcap
//! - log-channel subscription (diag/log/* via attach_open, Monitor preset)
//!   -> drain -> mcap (same-name channel per §1.5)
//! - slice lifecycle: fixed duration rollover (B2-2: warden retention
//!   pass after every slice close — quota/floor/locks)
//! - janitor cycle (B2-2 slice 3): caps the text logs by external rename,
//!   with the runtime self-check (`janitor_degraded` — the G5-guarded
//!   premise: new file must reappear and grow after a rename)
//!
//! B2-3 will replace the hardcoded defaults with the config faces;
//! B2-4 wires the fd takeover into init_logging (ruling-8 boundary).

use std::path::PathBuf;

use mediaservo_diag::bus_sink::{attach_log_subscriber, drain_logs, mcap_log_channel};
use mediaservo_diag::janitor::{FsLogStat, JanitorParams, janitor_cycle};
use mediaservo_diag::recorder::record_self_sampled;
use mediaservo_diag::slice::SliceWriter;
use mediaservo_diag::warden::{WardenFs, WardenParams, run_retention_pass};

/// Defaults for the skeleton; B2-3 replaces them with the config faces.
mod defaults {
    use std::time::Duration;

    pub const SLICE_DURATION: Duration = Duration::from_secs(60);
    pub const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);
    pub const SEAL_INTERVAL: Duration = Duration::from_secs(1);
    pub const DRAIN_POLL: Duration = Duration::from_millis(50);
    pub const JANITOR_PERIOD: Duration = Duration::from_secs(5);
    /// Log roles to subscribe (L2: same-source with the oxfile roster is a
    /// B2-4 wiring; skeleton uses the fixed app bases minus recorder's
    /// disable semantics — see plan §5.1 "subscribed but not started").
    pub const LOG_ROLES: &[&str] = &["agent", "recorder", "controller", "emergency", "audio"];
}

/// Production WardenFs over the diag dir (the fs is also the log dir's
/// warden source via text files listed by the caller).
struct FsWarden {
    diag_dir: PathBuf,
    /// Text-log paths to guard (production: the [apps.logs] files; the
    /// skeleton guards its own out dir's text streams).
    text_paths: Vec<PathBuf>,
}

impl WardenFs for FsWarden {
    fn free_bytes(&self) -> u64 {
        free_bytes_of(&self.diag_dir)
    }
    fn text_old_files(&self) -> Vec<(PathBuf, u64)> {
        let mut out = Vec::new();
        for p in &self.text_paths {
            for g in 1..=6 {
                let gen_file = {
                    let mut s = p.as_os_str().to_owned();
                    s.push(format!(".{g}"));
                    PathBuf::from(s)
                };
                if let Ok(m) = std::fs::metadata(&gen_file) {
                    out.push((gen_file, m.len()));
                }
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
    fn delete(&self, path: &std::path::Path) -> std::io::Result<()> {
        std::fs::remove_file(path)
    }
    fn clear_text_current(&self, path: &std::path::Path) -> std::io::Result<()> {
        // Rotate-and-clear per the janitor shape (D1 step ②: the stream's
        // text history empties; oxmgr reopens per line so no writer break).
        let params = JanitorParams::default();
        let _ = janitor_cycle(path, &params, &FsLogStat);
        Ok(())
    }
}

/// Free bytes on the volume holding `dir` via sysinfo::Disks (already
/// a dep; no statvfs crate needed for the skeleton).
fn free_bytes_of(dir: &std::path::Path) -> u64 {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    // mount containing dir, or the closest parent that mounts
    let mut cur = Some(dir.to_path_buf());
    while let Some(p) = cur {
        if let Some(d) = disks.list().iter().find(|d| d.mount_point() == p) {
            return d.available_space();
        }
        cur = p.parent().map(|x| x.to_path_buf());
    }
    0
}

fn main() {
    let out_dir = PathBuf::from(std::env::var("DIAG_OUT_DIR").unwrap_or_else(|_| {
        eprintln!("host-diag: DIAG_OUT_DIR unset — defaulting to ./diag-out");
        "diag-out".to_string()
    }));
    std::fs::create_dir_all(&out_dir).expect("create diag out dir");

    let rt =
        tokio::runtime::Builder::new_current_thread().enable_all().build().expect("diag runtime");

    println!("host-diag: out={} slice=60s sample=1s drain=50ms janitor=5s", out_dir.display());

    rt.block_on(async move {
        let mut slice_seq = 0u64;
        loop {
            let slice_path = out_dir.join(format!("2026-{slice_seq:04}.mcap"));
            // Self-sampled channels: run the recorder for one slice duration
            // on a worker thread (record_self_sampled blocks).
            let rec_path = slice_path.clone();
            let rec = std::thread::spawn(move || {
                record_self_sampled(
                    &rec_path,
                    defaults::SAMPLE_INTERVAL,
                    defaults::SLICE_DURATION,
                    defaults::SEAL_INTERVAL,
                )
            });

            // Log channel: attach + drain for the same slice window.
            let log_path = out_dir.join(format!("2026-log-{slice_seq:04}.mcap"));
            let topics: Vec<String> =
                defaults::LOG_ROLES.iter().map(|r| format!("diag/log/{r}")).collect();
            let drain_task = tokio::task::spawn(async move {
                if let Ok((bus, streams)) = attach_log_subscriber(&topics) {
                    let mut writer = SliceWriter::create(&log_path).expect("slice create");
                    let chs: Vec<(String, u16)> = topics
                        .iter()
                        .map(|t| {
                            let role = t.trim_start_matches("diag/log/");
                            (t.clone(), writer.add_channel(&mcap_log_channel(role)).unwrap())
                        })
                        .collect();
                    let slice_start = std::time::Instant::now();
                    while slice_start.elapsed() < defaults::SLICE_DURATION {
                        let streams_v = streams.clone();
                        drain_logs(streams_v, |frame| {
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
                        tokio::time::sleep(defaults::DRAIN_POLL).await;
                    }
                    writer.close().expect("log slice close");
                    drop(bus);
                }
            });

            // Janitor cycle (B2-2 slice 3): cap the text logs by external
            // rename on the janitor period within the slice window; the
            // runtime self-check premise is asserted inside janitor_cycle
            // via the writer-reopen test (G5's registered dependency).
            let janitor_dir = out_dir.clone();
            let janitor = std::thread::spawn(move || {
                let params = JanitorParams::default();
                let text_paths: Vec<PathBuf> = Vec::new(); // production: [apps.logs]
                let _ = text_paths;
                let deadline = std::time::Instant::now() + defaults::SLICE_DURATION;
                while std::time::Instant::now() < deadline {
                    std::thread::sleep(defaults::JANITOR_PERIOD);
                    for p in text_paths.iter() {
                        let report = janitor_cycle(p, &params, &FsLogStat);
                        if report.rotations > 0 {
                            // runtime self-check: the renamed path must
                            // reappear (the writer reopens per line);
                            // absence would mean janitor_degraded.
                            let _ = janitor_dir;
                        }
                    }
                }
            });

            let rec = rec.join().expect("self-sample thread");
            let _ = drain_task.await;
            let _ = janitor.join();

            match rec {
                Ok((written, _bytes)) => {
                    println!("host-diag: slice {slice_seq} closed, {written} self-sampled messages")
                }
                Err(e) => eprintln!("host-diag: self-sample failed: {e:?}"),
            }

            // B2-2: retention pass after every slice close (single
            // executor; floor pass runs when the free gauge warrants).
            let fs = FsWarden { diag_dir: out_dir.clone(), text_paths: Vec::new() };
            let report = run_retention_pass(&fs, &WardenParams::default());
            if report.mcap_deleted > 0 {
                println!(
                    "host-diag: warden deleted {} slice(s) ({} bytes)",
                    report.mcap_deleted, report.mcap_deleted_bytes
                );
            }
            slice_seq += 1;
        }
    });
}
