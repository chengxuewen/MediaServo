//! I-layer tests #5 and #6 (ruling 46=A), Linux-only:
//! - #6: real oxmgr supervises host-diag; SIGKILL -> oxmgr restarts it with a
//!   new pid and slices keep landing on disk;
//! - #5: SIGKILL leaves closed slices 100% readable, a torn `.tmp` neighbor
//!   does not contaminate closed slices, a restarted process continues with a
//!   new sequence without overwriting history, and the sealed chunk data of an
//!   in-flight slice is readable up to the last flush before the kill.

#![cfg(target_os = "linux")]

mod diag_common;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use diag_common::{
    apply_oxfile, first_closed_slice, proc_pid, read_all_messages, read_recoverable_messages,
    require_oxmgr, sigkill, sigterm, wait_until,
};

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn setup(root: &Path, slice_secs: u64) -> (PathBuf, PathBuf) {
    let inst = root.join("inst");
    std::fs::create_dir_all(inst.join("etc")).unwrap();
    std::fs::create_dir_all(inst.join("run")).unwrap();
    let config = inst.join("etc/host.yaml");
    std::fs::write(
        &config,
        format!(
            "diag:\n  out_dir: run/diag\n  slice_duration_secs: {slice_secs}\n  slice_size_bytes: 1048576\n  runtime:\n    log_level: info\n    sample_interval_secs: 1\n    janitor_max_bytes: 1048576\n    janitor_max_generations: 3\n    janitor_period_secs: 30\n"
        ),
    )
    .unwrap();
    (inst, config)
}

fn spawn_diag(config: &Path, log: &Path) -> ChildGuard {
    let out = std::fs::File::create(log).unwrap();
    let err = out.try_clone().unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_host-diag"))
        .arg("--config")
        .arg(config)
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn()
        .expect("spawn host-diag");
    ChildGuard(child)
}

fn closed_slices(out_dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(out_dir) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            n.ends_with(".mcap") && !n.ends_with(".tmp") && !n.contains("-log-")
        })
        .collect();
    v.sort();
    v
}

fn tmp_slices(out_dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(out_dir) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().unwrap_or_default().to_string_lossy().ends_with(".mcap.tmp"))
        .collect();
    v.sort();
    v
}

#[test]
fn diag_killed_is_restarted_by_oxmgr_with_new_pid() {
    if !require_oxmgr() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (inst, config) = setup(tmp.path(), 2);
    let app = "host-diag-itest";
    let oxfile = inst.join("run/oxfile.toml");
    let log_path = inst.join("run/oxmgr-diag.log");
    std::fs::write(
        &oxfile,
        format!(
            "version = 1\n\n[defaults]\nnamespace = \"diag-restart-itest\"\nrestart_policy = \"always\"\n\n[[apps]]\nname = \"{app}\"\ncommand = \"{} --config {}\"\n\n[apps.logs]\nstdout = \"{}\"\nstderr = \"{}\"\n",
            env!("CARGO_BIN_EXE_host-diag"),
            config.display(),
            log_path.display(),
            log_path.with_extension("err.log").display()
        ),
    )
    .unwrap();
    let _daemon = apply_oxfile(&inst, &[app], &oxfile);

    let pid1 = wait_pid(&inst, app, 15).expect("oxmgr never reported host-diag running");
    sigkill(pid1);
    let pid2 = wait_until(Duration::from_secs(20), || {
        proc_pid(&inst, app).is_some_and(|p| p != 0 && p != pid1)
    });
    let pid2_val = wait_pid(&inst, app, 5);
    assert!(pid2, "oxmgr did not restart host-diag after SIGKILL (pid1={pid1}, now={pid2_val:?})");
    assert_ne!(pid2_val, Some(pid1));

    let out_dir = inst.join("run/diag");
    assert!(
        wait_until(Duration::from_secs(12), || first_closed_slice(&out_dir).is_some()),
        "restarted host-diag did not close a slice; log: {}",
        std::fs::read_to_string(&log_path).unwrap_or_default()
    );
    let slice = first_closed_slice(&out_dir).unwrap();
    let msgs = read_all_messages(&slice);
    assert!(!msgs.is_empty(), "slice written after restart has no messages");
}

fn wait_pid(inst: &Path, app: &str, secs: u64) -> Option<u64> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if let Some(pid) = proc_pid(inst, app)
            && pid != 0
        {
            return Some(pid);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

#[test]
fn sigkill_closed_slice_intact_bad_tmp_isolated_and_restart_continues() {
    let tmp = tempfile::tempdir().unwrap();
    let (inst, config) = setup(tmp.path(), 2);
    let out_dir = inst.join("run/diag");
    let log = inst.join("run/diag-crash.log");
    let mut guard = spawn_diag(&config, &log);

    assert!(
        wait_until(Duration::from_secs(12), || first_closed_slice(&out_dir).is_some()),
        "no closed slice before kill; log: {}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
    let first = first_closed_slice(&out_dir).unwrap();
    assert!(
        wait_until(Duration::from_secs(8), || !tmp_slices(&out_dir).is_empty()),
        "second slice never opened"
    );

    sigkill(guard.0.id() as u64);
    let _ = guard.0.wait();
    let first_before = read_all_messages(&first);
    assert!(!first_before.is_empty(), "closed slice must have readable messages before kill");

    // Torn in-flight slice: append garbage. Neighbor closed slice must stay readable.
    let tmp_slice = tmp_slices(&out_dir).into_iter().next().expect("in-flight .tmp");
    let mut f = std::fs::OpenOptions::new().append(true).open(&tmp_slice).unwrap();
    use std::io::Write as _;
    let garbage: Vec<u8> = [0xdeu8, 0xad, 0xbe, 0xef].repeat(8);
    f.write_all(&garbage).unwrap();
    drop(f);
    let first_after = read_all_messages(&first);
    assert_eq!(
        first_after.len(),
        first_before.len(),
        "corrupt neighbor changed closed slice readback"
    );

    // Restart: must not overwrite the old closed slice, must allocate a new
    // sequence and close a readable slice; startup recovery consumes old .tmp.
    let old_tmps = tmp_slices(&out_dir);
    let recovered_candidates: Vec<PathBuf> =
        old_tmps.iter().map(|p| p.with_extension("")).collect();
    let log2 = inst.join("run/diag-crash2.log");
    let _guard2 = spawn_diag(&config, &log2);
    let is_fresh_slice = |p: &Path| {
        p != first
            && !recovered_candidates.contains(&p.to_path_buf())
            && !read_all_messages(p).is_empty()
    };
    let progressed = wait_until(Duration::from_secs(15), || {
        closed_slices(&out_dir).iter().any(|p| is_fresh_slice(p))
    });
    assert!(
        progressed,
        "restart never produced a new readable closed slice; log: {}",
        std::fs::read_to_string(&log2).unwrap_or_default()
    );
    let new_slice = closed_slices(&out_dir).into_iter().find(|p| is_fresh_slice(p)).unwrap();
    assert_ne!(new_slice, first, "restart must not overwrite history");
    let new_msgs = read_all_messages(&new_slice);
    assert!(!new_msgs.is_empty(), "new slice after restart must be readable with messages");
    assert_eq!(read_all_messages(&first).len(), first_before.len());
    assert!(!tmp_slice.exists(), "startup recovery must consume the old .tmp");
    let quarantine = out_dir.join("quarantine").join(tmp_slice.file_name().unwrap());
    let recovered = tmp_slice.with_extension("");
    assert!(
        quarantine.exists() || recovered.exists(),
        "old tmp must be quarantined or recovered (tmp={}, q={}, r={})",
        tmp_slice.display(),
        quarantine.display(),
        recovered.display()
    );
}

#[test]
fn restart_recovers_sealed_tmp_into_readable_mcap() {
    let tmp = tempfile::tempdir().unwrap();
    let (inst, config) = setup(tmp.path(), 60);
    let out_dir = inst.join("run/diag");
    let log = inst.join("run/diag-rec.log");
    let mut guard = spawn_diag(&config, &log);
    assert!(
        wait_until(Duration::from_secs(8), || !tmp_slices(&out_dir).is_empty()),
        "open slice never appeared; log: {}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
    std::thread::sleep(Duration::from_millis(3500));
    sigkill(guard.0.id() as u64);
    let _ = guard.0.wait();
    let old_tmps = tmp_slices(&out_dir);
    assert!(!old_tmps.is_empty(), "SIGKILL must leave stale .tmp slices");
    let self_tmp = old_tmps
        .iter()
        .find(|p| !p.to_string_lossy().contains("-log-"))
        .expect("self-sample .tmp");
    let expected_self = self_tmp.with_extension("");

    let log2 = inst.join("run/diag-recover.log");
    let _guard2 = spawn_diag(&config, &log2);
    assert!(
        wait_until(Duration::from_secs(12), || old_tmps.iter().all(|p| !p.exists())),
        "startup recovery did not consume stale .tmp; log: {}",
        std::fs::read_to_string(&log2).unwrap_or_default()
    );
    let log_text = std::fs::read_to_string(&log2).unwrap_or_default();
    assert!(log_text.contains("startup recovery recovered="), "summary missing: {log_text}");
    let recovered_path = if expected_self.exists() {
        expected_self.clone()
    } else {
        let alt = self_tmp.with_file_name(format!(
            "{}.recovered.1.mcap",
            self_tmp.file_name().unwrap().to_string_lossy().trim_end_matches(".mcap.tmp")
        ));
        verify_or_find_recovered(&out_dir, &self_tmp, alt)
    };
    let msgs = read_all_messages(&recovered_path);
    assert!(!msgs.is_empty(), "recovered slice must carry readable messages: {}", recovered_path.display());
}

fn verify_or_find_recovered(out_dir: &Path, old_tmp: &Path, alt: PathBuf) -> PathBuf {
    if alt.exists() {
        return alt;
    }
    // Recovery may choose another sequence if .recovered.1 existed; enumerate.
    let stem = old_tmp.file_name().unwrap().to_string_lossy().trim_end_matches(".mcap.tmp").to_string();
    if let Ok(rd) = std::fs::read_dir(out_dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with(&format!("{stem}.recovered.")) && name.ends_with(".mcap") {
                return e.path();
            }
        }
    }
    let q = out_dir.join("quarantine").join(old_tmp.file_name().unwrap());
    panic!(
        "stale tmp neither recovered ({}) nor quarantined ({})",
        alt.display(),
        q.display()
    );
}

#[test]
fn sigterm_host_diag_closes_current_slice_and_exits_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    let (inst, config) = setup(tmp.path(), 60);
    let out_dir = inst.join("run/diag");
    let log = inst.join("run/diag-term.log");
    let mut guard = spawn_diag(&config, &log);
    assert!(
        wait_until(Duration::from_secs(8), || !tmp_slices(&out_dir).is_empty()),
        "open slice never appeared; log: {}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
    std::thread::sleep(Duration::from_millis(1500));
    sigterm(guard.0.id() as u64);
    let status = wait_child_exit(&mut guard.0, Duration::from_secs(2));
    assert!(status.is_some_and(|s| s.success()), "host-diag must exit 0 after SIGTERM: {status:?}; log: {}",
        std::fs::read_to_string(&log).unwrap_or_default());
    assert!(
        tmp_slices(&out_dir).is_empty(),
        "graceful SIGTERM must close all .tmp slices: {:?}",
        tmp_slices(&out_dir)
    );
    let slices = closed_slices(&out_dir);
    assert!(!slices.is_empty(), "closed slices must exist after SIGTERM");
    let total: usize = slices.iter().map(|p| read_all_messages(p).len()).sum();
    assert!(total > 0, "closed slice(s) must carry readable messages");
    let log_text = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(log_text.contains("shutdown requested"), "missing shutdown log: {log_text}");
}

fn wait_child_exit(child: &mut Child, timeout: Duration) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) => {}
            Err(_) => return None,
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn sigkill_keeps_sealed_chunk_data_in_open_tmp() {
    let tmp = tempfile::tempdir().unwrap();
    let (inst, config) = setup(tmp.path(), 60);
    let out_dir = inst.join("run/diag");
    let log = inst.join("run/diag-seal.log");
    let mut guard = spawn_diag(&config, &log);

    assert!(
        wait_until(Duration::from_secs(8), || !tmp_slices(&out_dir).is_empty()),
        "open slice never appeared; log: {}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
    // Recorder seals every 1s: after ~3.5s the open .tmp has flushed chunks.
    std::thread::sleep(Duration::from_millis(3500));
    sigkill(guard.0.id() as u64);
    let _ = guard.0.wait();

    let tmp_slice = tmp_slices(&out_dir).into_iter().next().expect("open .tmp");
    let msgs = read_recoverable_messages(&tmp_slice);
    assert!(
        !msgs.is_empty(),
        "sealed chunk data before SIGKILL must be recoverable from the open .tmp (got 0 messages)"
    );
}
