//! Shared helpers for the diag I-layer tests (`diag_*.rs`): real oxmgr
//! daemons in isolated `OXMGR_HOME` + ports (same env source as production
//! `translate::oxmgr_env`), plus small polling helpers.
//!
//! Linux-only at runtime; on hosts without oxmgr the tests SKIP unless
//! `DIAG_I_STRICT=1` (the CI `test-diag-e2e` job sets it after installing
//! oxmgr 0.7.0, so a missing prerequisite fails instead of silently skipping).

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

pub fn oxmgr_available() -> bool {
    Command::new("oxmgr")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Returns false when the caller should SKIP (no oxmgr on a non-strict run);
/// panics when DIAG_I_STRICT=1 so the CI gate cannot silently skip.
pub fn require_oxmgr() -> bool {
    if oxmgr_available() {
        return true;
    }
    if std::env::var("DIAG_I_STRICT").as_deref() == Ok("1") {
        panic!("DIAG_I_STRICT=1 but oxmgr is not on PATH");
    }
    eprintln!("SKIP: oxmgr not on PATH (real-oxmgr I-layer test)");
    false
}

pub fn oxmgr(dir: &Path, args: &[&str]) -> Output {
    Command::new("oxmgr")
        .envs(mediaservo_host::translate::oxmgr_env(dir))
        .args(args)
        .output()
        .expect("oxmgr spawn")
}

/// Apply an oxfile under `dir`, asserting success; returns a guard that
/// stops/deletes the listed apps and shuts the isolated daemon down.
pub fn apply_oxfile(dir: &Path, apps: &[&str], oxfile: &Path) -> DaemonGuard {
    let out = oxmgr(dir, &["apply", &oxfile.to_string_lossy()]);
    assert!(
        out.status.success(),
        "oxmgr apply failed: {}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    DaemonGuard { dir: dir.to_path_buf(), apps: apps.iter().map(|s| (*s).to_string()).collect() }
}

pub struct DaemonGuard {
    dir: PathBuf,
    apps: Vec<String>,
}

impl Drop for DaemonGuard {
    fn drop(&mut self) {
        for app in &self.apps {
            let _ = oxmgr(&self.dir, &["stop", app]);
            let _ = oxmgr(&self.dir, &["delete", app]);
        }
        let _ = oxmgr(&self.dir, &["daemon", "stop"]);
    }
}

pub fn wait_until<F: FnMut() -> bool>(timeout: Duration, mut f: F) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if f() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `oxmgr list --json` rows for our isolated daemon.
pub fn list_procs(dir: &Path) -> Vec<serde_json::Value> {
    let out = oxmgr(dir, &["list", "--json"]);
    assert!(out.status.success(), "oxmgr list failed: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice::<serde_json::Value>(&out.stdout)
        .expect("oxmgr list --json should parse")
        .as_array()
        .cloned()
        .expect("oxmgr list should be an array")
}

pub fn proc_pid(dir: &Path, name: &str) -> Option<u64> {
    list_procs(dir).into_iter().find_map(|p| {
        let n = p.get("name").and_then(|v| v.as_str())?;
        let status = p.get("status").and_then(|v| v.as_str()).unwrap_or("");
        (n == name && status == "running")
            .then(|| p.get("pid").and_then(|v| v.as_u64()).unwrap_or(0))
    })
}

/// First closed self-sample slice in `dir` (new date-time + seq naming,
/// excluding the `-log-` sibling).
pub fn first_closed_slice(dir: &Path) -> Option<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            name.ends_with(".mcap")
                && !name.contains("-log-")
                && name
                    .strip_suffix(".mcap")
                    .and_then(|s| s.rsplit('-').next())
                    .is_some_and(|seq| seq.len() == 6 && seq.bytes().all(|b| b.is_ascii_digit()))
        })
        .collect();
    paths.sort();
    paths.into_iter().next()
}

/// Count messages in every `mcap` file matching the predicate (uses the
/// official reader; returns per-file message counts and payloads are optional).
pub fn read_all_messages(path: &Path) -> Vec<(String, Vec<u8>)> {
    let file = std::fs::File::open(path).expect("open mcap");
    let reader = mcap::io::MessageReader::new(std::io::BufReader::new(file));
    let mut out = Vec::new();
    for msg in reader {
        let msg = msg.expect("closed slice message must read back");
        out.push((msg.channel.topic.clone(), msg.data.to_vec()));
    }
    out
}

/// Best-effort read of an unclosed/truncated slice: collect messages until
/// the first incomplete trailing record (crash observation, never a hard gate
/// for closed slices; closed slices still use `read_all_messages`).
pub fn read_recoverable_messages(path: &Path) -> Vec<(String, Vec<u8>)> {
    let file = std::fs::File::open(path).expect("open mcap");
    let reader = mcap::io::MessageReader::new(std::io::BufReader::new(file));
    let mut out = Vec::new();
    for msg in reader {
        match msg {
            Ok(msg) => out.push((msg.channel.topic.clone(), msg.data.to_vec())),
            Err(_) => break,
        }
    }
    out
}

/// Kill a process by pid (SIGKILL on unix).
pub fn sigkill(pid: u64) {
    let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
}

/// Send SIGTERM to a process by pid.
pub fn sigterm(pid: u64) {
    let _ = Command::new("kill").args(["-TERM", &pid.to_string()]).status();
}
