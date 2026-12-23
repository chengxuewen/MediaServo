//! Topology monitoring core (Task E1, D-H4: declarative expected + discovered actual).
//!
//! Expected state: host.yaml declarations (N capturers + N streamers + fixed
//! recorder/controller/emergency/audio/agent processes + one `video/raw/<id>` publish topic per source).
//! Actual state: oxmgr list process liveness + FrameBus cross-process publisher enumeration
//! (Momus MEDIUM-2 option ①, `mediaservo_link::FrameBus::list_topics`, iceoryx2 service registry).
//! Mismatch list + grace period suppresses the startup window (D-H14: startup window vs fault).
//!
//! Data consumers: E2 (flow stats) / E3 (signal state + Server reporting) reuse the
//! [`TopologySnapshot`] structure.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mediaservo_link::FrameBus;
use mediaservo_link::FrameTopic;
use mediaservo_link::error::TopicLive;

use crate::translate;

/// Expected process missing from oxmgr or not running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mismatch {
    ProcessMissing {
        name: String,
    },
    /// Expected camera topic has zero active publishers (read-only probe; subscribers do not mask it).
    PublisherMissing {
        topic: String,
    },
    /// The read-only probe bus is unavailable (no token / attach failure); publisher checks are degraded.
    ProbeUnavailable {
        reason: String,
    },
}

/// One process entry from oxmgr list --json (unknown fields ignored).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct OxProcess {
    pub name: String,
    pub status: String,
}

/// Parse `oxmgr list --json` output (superset-tolerant; serde ignores unknown fields).
pub fn parse_oxmgr_json(json: &str) -> Result<Vec<OxProcess>, String> {
    serde_json::from_str(json).map_err(|e| format!("oxmgr list --json parse failed: {e}"))
}

/// Expected-vs-actual diff (pure function, covered by E1 unit tests).
///
/// Process expectation: present in oxmgr with status == "running"; topic expectation: an active
/// connection in FrameBus discovery (the caller already filtered topics with alive_nodes >= 1).
pub fn diff(
    expected_procs: &[String],
    expected_topics: &[FrameTopic],
    actual_procs: &[OxProcess],
    actual_topics: &[FrameTopic],
) -> Vec<Mismatch> {
    let mut out = Vec::new();
    for name in expected_procs {
        let running = actual_procs.iter().any(|p| &p.name == name && p.status == "running");
        if !running {
            out.push(Mismatch::ProcessMissing { name: name.clone() });
        }
    }
    for topic in expected_topics {
        if !actual_topics.iter().any(|t| t == topic) {
            out.push(Mismatch::PublisherMissing { topic: topic.as_str().into() });
        }
    }
    out
}

/// Probe publisher truth per expected topic; topics whose probe is unavailable/incompatible
/// degrade to `ProbeUnavailable` instead of a false `PublisherMissing`.
fn probe_mismatches(
    expected_processes: &[String],
    expected_topics: &[FrameTopic],
    actual_processes: &[OxProcess],
    probe: impl Fn(&FrameTopic) -> TopicLive,
) -> Vec<Mismatch> {
    let mut published = Vec::new();
    let mut checkable = Vec::with_capacity(expected_topics.len());
    let mut unavailable = Vec::new();
    for topic in expected_topics {
        match probe(topic) {
            TopicLive::Publishers(n) => {
                checkable.push(topic.clone());
                if n > 0 {
                    published.push(topic.clone());
                }
            }
            TopicLive::Absent => checkable.push(topic.clone()),
            TopicLive::Incompatible(why) => {
                tracing::warn!(topic = %topic.as_str(), "publisher probe incompatible: {why}");
                unavailable.push(format!("{}: incompatible ({why})", topic.as_str()));
            }
            TopicLive::Unavailable(why) => {
                tracing::warn!(topic = %topic.as_str(), "publisher probe unavailable: {why}");
                unavailable.push(format!("{}: {why}", topic.as_str()));
            }
        }
    }
    let mut out = diff(expected_processes, &checkable, actual_processes, &published);
    for reason in unavailable {
        out.push(Mismatch::ProbeUnavailable { reason });
    }
    out
}

/// oxmgr CLI wrapper (process-level actual-state data source).
pub struct OxmgrClient {
    bin: PathBuf,
}

impl OxmgrClient {
    /// Default construction: find oxmgr on PATH, fall back to `~/.local/bin/oxmgr` (dev-machine convention).
    pub fn new() -> Self {
        Self::with_bin(find_oxmgr())
    }

    /// Explicit oxmgr path (test injection).
    pub fn with_bin(bin: PathBuf) -> Self {
        Self { bin }
    }

    /// `oxmgr list --json` → process list. Returns Err on failure (caller logs, C15).
    pub fn list(&self) -> Result<Vec<OxProcess>, String> {
        let out = Command::new(&self.bin).args(["list", "--json"]).output().map_err(|e| {
            format!(
                "oxmgr list exec failed ({}): {e} — use the package bin/oxmgr or put oxmgr on PATH",
                self.bin.display()
            )
        })?;
        if !out.status.success() {
            return Err(format!(
                "oxmgr list non-zero exit: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        parse_oxmgr_json(&String::from_utf8_lossy(&out.stdout))
    }
}

impl Default for OxmgrClient {
    fn default() -> Self {
        Self::new()
    }
}

/// Topology monitor: periodic collection (host-agent 5s loop) + snapshot.
pub struct TopologyMonitor {
    host_toml: String,
    grace: Duration,
    started: Instant,
    oxmgr: OxmgrClient,
    /// Read-only probe bus (agent token). `None` degrades publisher checks to ProbeUnavailable.
    probe_bus: Option<Arc<FrameBus>>,
}

/// One topology snapshot (data basis for E2/E3).
#[derive(Debug, Clone)]
pub struct TopologySnapshot {
    /// Expected process names (host.yaml declarations, incl. fixed processes and instances).
    pub expected_processes: Vec<String>,
    /// Actual processes (oxmgr list, incl. status).
    pub actual_processes: Vec<OxProcess>,
    /// Actual active topics (FrameBus discovery, alive_nodes >= 1).
    pub actual_topics: Vec<FrameTopic>,
    /// Mismatch list (raw; the caller suppresses reporting during the grace window).
    pub mismatches: Vec<Mismatch>,
    /// Whether the startup window is still in effect (D-H14).
    pub grace_active: bool,
}

/// Default startup window (D-H14: suppress missing reports for N seconds after process start).
pub const DEFAULT_GRACE: Duration = Duration::from_secs(15);

impl TopologyMonitor {
    /// Default grace 15s, start = now.
    pub fn new(host_toml: String) -> Self {
        Self::new_at(host_toml, DEFAULT_GRACE, Instant::now())
    }

    /// Explicit grace (short window injected by tests), start = now.
    pub fn new_with_grace(host_toml: String, grace: Duration) -> Self {
        Self::new_at(host_toml, grace, Instant::now())
    }

    /// Explicit grace + start point (E1 review: host-agent starts at main entry, covering the slow gateway connect window).
    pub fn new_at(host_toml: String, grace: Duration, started: Instant) -> Self {
        Self { host_toml, grace, started, oxmgr: OxmgrClient::new(), probe_bus: None }
    }

    /// For tests: inject the oxmgr client (no daemon dependency).
    pub fn new_for_test(host_toml: String, grace: Duration) -> Self {
        Self {
            host_toml,
            grace,
            started: Instant::now(),
            oxmgr: OxmgrClient::with_bin(PathBuf::from("/nonexistent/oxmgr")),
            probe_bus: None,
        }
    }

    /// Attach the read-only probe bus used for publisher-count checks.
    pub fn with_probe_bus(mut self, probe_bus: Option<Arc<FrameBus>>) -> Self {
        self.probe_bus = probe_bus;
        self
    }

    /// Whether the startup window is still in effect.
    pub fn grace_active(&self) -> bool {
        self.started.elapsed() < self.grace
    }

    /// Collect one topology snapshot: expected (host.yaml) + actual (oxmgr + FrameBus discovery) → diff.
    pub fn collect(&self) -> TopologySnapshot {
        let expected_processes =
            translate::expected_process_names(&self.host_toml).unwrap_or_else(|e| {
                tracing::warn!("host.yaml expected-process parse failed: {e}");
                Vec::new()
            });
        let expected_topics: Vec<FrameTopic> = translate::camera_configs(&self.host_toml)
            .unwrap_or_else(|e| {
                tracing::warn!("host.yaml camera parse failed: {e}");
                Vec::new()
            })
            .into_iter()
            .map(|src| FrameTopic::new(mediaservo_link::catalog::video_raw(&src.id)))
            .collect();

        let actual_processes = self.oxmgr.list().unwrap_or_else(|e| {
            tracing::warn!("oxmgr list failed: {e}");
            Vec::new()
        });
        // Discovered actual (for logs): only topics with active connections (alive_nodes >= 1) count.
        let actual_topics: Vec<FrameTopic> = FrameBus::list_topics()
            .unwrap_or_else(|e| {
                tracing::warn!("FrameBus discovery failed: {e}");
                Vec::new()
            })
            .into_iter()
            .filter(|t| t.alive_nodes >= 1)
            .map(|t| t.topic)
            .collect();

        // Publisher truth comes from the read-only probe (subscribers do not mask a missing publisher).
        let mismatches = match &self.probe_bus {
            Some(probe) => probe_mismatches(
                &expected_processes,
                &expected_topics,
                &actual_processes,
                |topic| probe.probe_publishers(topic),
            ),
            None => {
                let mut m = diff(&expected_processes, &[], &actual_processes, &[]);
                if !expected_topics.is_empty() {
                    m.push(Mismatch::ProbeUnavailable {
                        reason: "no token/probe bus attached".to_string(),
                    });
                }
                m
            }
        };
        TopologySnapshot {
            expected_processes,
            actual_processes,
            actual_topics,
            mismatches,
            grace_active: self.grace_active(),
        }
    }
}

/// Pure oxmgr resolution priority: instance `bin/oxmgr` (sibling of the running host
/// binary) → PATH → `~/.local/bin/oxmgr`. Missing everywhere returns an explicit
/// migration hint instead of silently pointing at a nonexistent legacy path.
pub fn find_oxmgr_in(
    exe_dir: Option<&std::path::Path>,
    path_env: Option<&std::ffi::OsStr>,
    home: Option<&std::path::Path>,
) -> Result<PathBuf, String> {
    if let Some(dir) = exe_dir {
        let cand = dir.join("oxmgr");
        if cand.is_file() {
            return Ok(cand);
        }
    }
    if let Some(paths) = path_env {
        for dir in std::env::split_paths(paths) {
            let cand = dir.join("oxmgr");
            if cand.is_file() {
                return Ok(cand);
            }
        }
    }
    if let Some(h) = home {
        let cand = h.join(".local/bin/oxmgr");
        if cand.is_file() {
            return Ok(cand);
        }
    }
    Err("oxmgr not found: use the package bin/oxmgr (sibling of the host binary) or put oxmgr on PATH (legacy ~/.local/bin/oxmgr supported)".to_string())
}

/// Find oxmgr for the monitor. Missing -> logs the migration hint (C15) and keeps the
/// legacy fallback path so callers still surface an explicit exec error per tick.
fn find_oxmgr() -> PathBuf {
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let path_env = std::env::var_os("PATH");
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match find_oxmgr_in(exe_dir.as_deref(), path_env.as_deref(), home.as_deref()) {
        Ok(p) => p,
        Err(hint) => {
            tracing::warn!("{hint}");
            home.unwrap_or_default().join(".local/bin/oxmgr")
        }
    }
}

#[cfg(test)]
mod probe_mismatch_tests {
    use super::*;

    #[test]
    fn unavailable_or_incompatible_probe_degrades_without_false_publisher_missing() {
        let topics = vec![FrameTopic::new("video/raw/cam0"), FrameTopic::new("video/raw/cam1")];
        let out = probe_mismatches(&[], &topics, &[], |topic| {
            if topic.as_str() == "video/raw/cam0" {
                TopicLive::Unavailable("SystemInFlux".to_string())
            } else {
                TopicLive::Incompatible("wire.major differs".to_string())
            }
        });
        assert!(!out.iter().any(|m| matches!(m, Mismatch::PublisherMissing { .. })), "{out:?}");
        assert_eq!(
            out.iter().filter(|m| matches!(m, Mismatch::ProbeUnavailable { .. })).count(),
            2,
            "{out:?}"
        );
    }

    #[test]
    fn absent_or_zero_publishers_still_reports_publisher_missing() {
        let topics = vec![FrameTopic::new("video/raw/cam0"), FrameTopic::new("video/raw/cam1")];
        let out = probe_mismatches(&[], &topics, &[], |topic| {
            if topic.as_str() == "video/raw/cam0" {
                TopicLive::Absent
            } else {
                TopicLive::Publishers(0)
            }
        });
        assert_eq!(
            out.iter().filter(|m| matches!(m, Mismatch::PublisherMissing { .. })).count(),
            2,
            "{out:?}"
        );
    }
}

#[cfg(test)]
mod oxmgr_resolution_tests {
    use super::*;

    fn fake_oxmgr(dir: &std::path::Path) {
        std::fs::create_dir_all(dir).unwrap();
        let p = dir.join("oxmgr");
        std::fs::write(&p, "#!/bin/sh\nexit 0\n").unwrap();
    }

    #[test]
    fn priority_instance_bin_then_path_then_home() {
        let t = tempfile::tempdir().unwrap();
        let inst_bin = t.path().join("inst/bin");
        let path_dir = t.path().join("pathbin");
        let home = t.path().join("home");
        let home_bin = home.join(".local/bin");
        fake_oxmgr(&inst_bin);
        fake_oxmgr(&path_dir);
        fake_oxmgr(&home_bin);
        let path_env = std::env::join_paths([&path_dir]).unwrap();
        // 1. instance bin/oxmgr wins over PATH and HOME
        let got = find_oxmgr_in(Some(&inst_bin), Some(path_env.as_os_str()), Some(&home)).unwrap();
        assert_eq!(got, inst_bin.join("oxmgr"));
        // 2. without instance bin -> PATH
        let got = find_oxmgr_in(Some(t.path()), Some(path_env.as_os_str()), Some(&home)).unwrap();
        assert_eq!(got, path_dir.join("oxmgr"));
        // 3. without PATH hit -> ~/.local/bin/oxmgr
        let empty_path = std::env::join_paths([t.path().join("empty")]).unwrap();
        let got = find_oxmgr_in(Some(t.path()), Some(empty_path.as_os_str()), Some(&home)).unwrap();
        assert_eq!(got, home_bin.join("oxmgr"));
        // 4. nowhere -> explicit migration hint (not a silent legacy path)
        let err = find_oxmgr_in(Some(t.path()), Some(empty_path.as_os_str()), Some(t.path()))
            .unwrap_err();
        assert!(err.contains("bin/oxmgr") && err.contains("PATH"), "{err}");
    }

    #[test]
    fn deployed_instance_uses_its_own_bin_and_reports_actual_procs() {
        let t = tempfile::tempdir().unwrap();
        let inst_bin = t.path().join("inst/bin");
        fake_oxmgr(&inst_bin);
        let bin = find_oxmgr_in(Some(&inst_bin), None, None).unwrap();
        assert_eq!(bin, inst_bin.join("oxmgr"));
        // With an explicit client pointing at the instance binary, list() parses real output (fixture echo).
        let script = inst_bin.join("oxmgr");
        std::fs::write(
            &script,
            "#!/bin/sh\necho '[{\"name\":\"msrtc-agent\",\"status\":\"running\"}]'\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let client = OxmgrClient::with_bin(bin);
        let procs = client.list().unwrap();
        assert_eq!(procs.len(), 1);
        assert_eq!(procs[0].status, "running");
    }
}
