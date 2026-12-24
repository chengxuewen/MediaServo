//! Read-only upgrade preflight, conflict detection, compare and health-wait primitives.
//!
//! All collection helpers are strictly read-only: they read host.yaml / identity.json /
//! oxmgr state.json / log files / /proc / systemd unit files and never write, spawn or kill.
//! Pure decision functions (conflict matrix, compare, sample evaluation) are table-tested.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::translate;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Conflict {
    pub field: String,
    pub other_dir: String,
    pub pid: u32,
    pub unit: String,
    pub self_value: String,
    pub other_value: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct InstanceSummary {
    pub dir: String,
    pub canonical_dir: String,
    pub room: String,
    pub local_port: u16,
    pub bus_root: String,
    pub bus_prefix: String,
    pub device_id: Option<String>,
    pub sources: Vec<String>,
    pub streams: Vec<String>,
    #[serde(skip)]
    pub pids: Vec<u32>,
    #[serde(skip)]
    pub units: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CountPair {
    pub old: usize,
    pub new: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ValuePair<T> {
    pub old: T,
    pub new: T,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct IdentityCompare {
    pub mode: String,
    pub old_device_id: String,
    pub new_device_id: String,
    pub enroll_pending: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CompareReport {
    pub old_dir: String,
    pub sources: CountPair,
    pub streams: CountPair,
    pub room: ValuePair<String>,
    pub local_port: ValuePair<u16>,
    pub identity: IdentityCompare,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UnitInfo {
    pub dir: String,
    pub name: String,
    pub owned_by_dir: bool,
    pub enabled: bool,
    pub active: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HealthSample {
    pub procs_running: usize,
    pub procs_expected: usize,
    pub remote_connected: bool,
    pub frames: BTreeMap<String, u64>,
    pub agent_restarts: u64,
    pub sigsegv: bool,
    pub liveness_recovery: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct WaitReadyReport {
    pub requested: bool,
    pub seconds: u64,
    pub acceptance: bool,
    pub smoke: bool,
    pub ok: bool,
    pub failed_reason: Option<String>,
    pub ready_elapsed_secs: u64,
    pub healthy_secs: u64,
    pub sample: Option<HealthSample>,
}

impl Default for WaitReadyReport {
    fn default() -> Self {
        Self {
            requested: false,
            seconds: 0,
            acceptance: false,
            smoke: false,
            ok: true,
            failed_reason: None,
            ready_elapsed_secs: 0,
            healthy_secs: 0,
            sample: None,
        }
    }
}

/// Mask device_id for output/redaction (`<first6>…<last4>`).
pub fn mask_device_id(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    if chars.len() <= 8 {
        return "…".to_string();
    }
    let prefix: String = chars[..6].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}…{suffix}")
}

/// Replace any secret values (PSK/tokens/keys) in text before emitting diagnostics.
pub fn redact_text(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for s in secrets {
        if s.len() >= 4 {
            out = out.replace(s, "[redacted]");
        }
    }
    out
}

fn read_device_id(dir: &Path) -> Result<Option<String>, String> {
    let p = dir.join("identity.json");
    match std::fs::read_to_string(&p) {
        Ok(text) => {
            let v: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| format!("identity.json parse failed for {}: {e}", dir.display()))?;
            let id = v
                .get("device_id")
                .and_then(|x| x.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            Ok(id)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("read {} failed: {e}", p.display())),
    }
}

/// Read-only summary of an instance directory. Old 0.1.2 configs with missing fields
/// fall back to defaults (room hostname/vehicle, local_port 17980) instead of failing.
pub fn read_instance_summary(dir: &Path) -> Result<InstanceSummary, String> {
    let canonical_dir = dir
        .canonicalize()
        .map_err(|e| format!("cannot access instance dir {}: {e}", dir.display()))?;
    let cfg_path = canonical_dir.join("etc").join("host.yaml");
    let cfg = std::fs::read_to_string(&cfg_path).map_err(|e| {
        format!("read {} failed: {e}", cfg_path.display())
    })?;
    let room = match translate::signaling_room(&cfg) {
        Ok(Some(r)) => r,
        Ok(None) => "vehicle".to_string(),
        Err(_) => translate::system_hostname_room().unwrap_or_else(|| "vehicle".to_string()),
    };
    let local_port = translate::signaling_local_port(&cfg)
        .ok()
        .flatten()
        .unwrap_or(crate::gateway::DEFAULT_LOCAL_PORT);
    let (sources, streams) = match translate::camera_and_stream_ids(&cfg) {
        Ok((s, t)) => (s, t),
        Err(_) => {
            // Old config shape / parse errors: best-effort read-only id extraction is skipped.
            (Vec::new(), Vec::new())
        }
    };
    let ns = crate::framebus_ns::instance_bus_ns(&canonical_dir);
    let device_id = read_device_id(&canonical_dir)?;
    Ok(InstanceSummary {
        dir: dir.to_string_lossy().into_owned(),
        canonical_dir: canonical_dir.to_string_lossy().into_owned(),
        room,
        local_port,
        bus_root: ns.root.to_string_lossy().into_owned(),
        bus_prefix: ns.prefix,
        device_id,
        sources,
        streams,
        pids: Vec::new(),
        units: Vec::new(),
    })
}

/// Pure conflict matrix: same canonical dir never conflicts (self restart); each matching
/// key yields one conflict entry.
pub fn detect_conflicts(mine: &InstanceSummary, others: &[InstanceSummary]) -> Vec<Conflict> {
    let mut out = Vec::new();
    for o in others {
        if o.canonical_dir == mine.canonical_dir {
            continue;
        }
        let pid = o.pids.first().copied().unwrap_or(0);
        let unit = o.units.first().cloned().unwrap_or_default();
        if !mine.bus_prefix.is_empty() && mine.bus_prefix == o.bus_prefix {
            out.push(Conflict {
                field: "framebus".into(),
                other_dir: o.dir.clone(),
                pid,
                unit: unit.clone(),
                self_value: mine.bus_prefix.clone(),
                other_value: o.bus_prefix.clone(),
            });
        }
        if mine.local_port == o.local_port {
            out.push(Conflict {
                field: "local_port".into(),
                other_dir: o.dir.clone(),
                pid,
                unit: unit.clone(),
                self_value: mine.local_port.to_string(),
                other_value: o.local_port.to_string(),
            });
        }
        if mine.room == o.room {
            out.push(Conflict {
                field: "room".into(),
                other_dir: o.dir.clone(),
                pid,
                unit: unit.clone(),
                self_value: mine.room.clone(),
                other_value: o.room.clone(),
            });
        }
        if let (Some(a), Some(b)) = (&mine.device_id, &o.device_id)
            && a == b
        {
            out.push(Conflict {
                field: "identity".into(),
                other_dir: o.dir.clone(),
                pid,
                unit,
                self_value: mask_device_id(a),
                other_value: mask_device_id(b),
            });
        }
    }
    out
}

/// Pure compare report new-vs-old.
pub fn compare_summaries(new: &InstanceSummary, old: &InstanceSummary) -> CompareReport {
    let old_id = old.device_id.clone();
    let new_id = new.device_id.clone();
    let (mode, enroll_pending) = match (&old_id, &new_id) {
        (_, None) => ("missing".to_string(), false),
        (None, Some(_)) => ("new".to_string(), true),
        (Some(a), Some(b)) if a == b => ("reuse".to_string(), false),
        (Some(_), Some(_)) => ("different".to_string(), true),
    };
    CompareReport {
        old_dir: old.dir.clone(),
        sources: CountPair { old: old.sources.len(), new: new.sources.len() },
        streams: CountPair { old: old.streams.len(), new: new.streams.len() },
        room: ValuePair { old: old.room.clone(), new: new.room.clone() },
        local_port: ValuePair { old: old.local_port, new: new.local_port },
        identity: IdentityCompare {
            mode,
            old_device_id: old_id.as_deref().map(mask_device_id).unwrap_or_default(),
            new_device_id: new_id.as_deref().map(mask_device_id).unwrap_or_default(),
            enroll_pending,
        },
    }
}

/// Parse OXMGR_HOME/OXMGR_DATA_DIR from systemd unit Environment= lines (quoted aware).
pub fn unit_env_home(text: &str) -> Option<String> {
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("Environment=") else {
            continue;
        };
        for item in mediaservo_common::path_safe::split_systemd_argv(rest) {
            if let Some((k, v)) = item.split_once('=')
                && (k == "OXMGR_HOME" || k == "OXMGR_DATA_DIR")
            {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Derive the instance dir from an oxmgr home value `<dir>/run/oxmgr`.
pub fn dir_from_oxmgr_home(home: &str) -> Option<PathBuf> {
    let p = PathBuf::from(home);
    p.parent().and_then(Path::parent).map(Path::to_path_buf)
}

/// Derive the instance dir from a unit text (dual key home first, then data dir).
pub fn unit_instance_dir(text: &str) -> Option<PathBuf> {
    unit_env_home(text).as_deref().and_then(dir_from_oxmgr_home)
}

/// Read systemd user units (name, text) from `$HOME/.config/systemd/user` (missing -> empty).
pub fn read_user_units(home: &Path) -> Vec<(String, String)> {
    let dir = home.join(".config/systemd/user");
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".service") {
            continue;
        }
        let text = std::fs::read_to_string(e.path()).unwrap_or_default();
        out.push((name, text));
    }
    out
}

/// Units belonging to `dir`: exact Environment home pin OR unit filename matching current/
/// legacy host autostart naming (same shape as host.rs autostart_unit_names_for).
pub fn units_for_dir(dir: &Path, units: &[(String, String)]) -> Vec<UnitInfo> {
    let home = translate::oxmgr_home(dir).to_string_lossy().into_owned();
    let canonical = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let legacy = format!(
        "{}{}.service",
        mediaservo_common::brand::media_brand().unit_prefix,
        canonical.to_string_lossy().trim_matches('/').replace('/', "-")
    );
    let mut out = Vec::new();
    let user_dir = std::env::var("HOME").map(PathBuf::from).unwrap_or_default();
    for (name, text) in units {
        let pinned = unit_env_home(text).as_deref() == Some(home.as_str());
        let owned = pinned || *name == legacy;
        if !owned {
            continue;
        }
        let wants = user_dir
            .join(".config/systemd/user/default.target.wants")
            .join(name);
        out.push(UnitInfo {
            dir: dir.to_string_lossy().into_owned(),
            name: name.clone(),
            owned_by_dir: true,
            enabled: wants.exists() || wants.is_symlink(),
            active: "unknown".to_string(),
        });
    }
    out
}

/// Live agent pids whose `--config` points at `dir` (same-instance restart detection).
pub fn live_agent_pids_for_dir(dir: &Path) -> Vec<u32> {
    let target = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let mut out = Vec::new();
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/proc") {
            for e in entries.flatten() {
                let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
                    continue;
                };
                if pid == std::process::id() {
                    continue;
                }
                let Ok(raw) = std::fs::read(format!("/proc/{pid}/cmdline")) else { continue };
                let argv = mediaservo_common::path_safe::proc_argv(&raw);
                let Some(first) = argv.first() else { continue };
                if !Path::new(first)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with("-agent"))
                {
                    continue;
                }
                let mut it = argv.iter().skip(1);
                while let Some(a) = it.next() {
                    if a == "--config"
                        && let Some(cfg) = it.next()
                        && let Some(d) = Path::new(cfg).parent().and_then(Path::parent)
                    {
                        let canon = d.canonicalize().unwrap_or_else(|_| d.to_path_buf());
                        if canon == target {
                            out.push(pid);
                        }
                    }
                }
            }
        }
    }
    out.sort_unstable();
    out
}

/// Read-only discovery of other host instances: live agent processes (/proc cmdline
/// `--config <dir>/etc/host.yaml`) + registered systemd user units with oxmgr home pins.
pub fn discover_instances(self_dir: &Path) -> (Vec<InstanceSummary>, Vec<String>) {
    let mut warnings = Vec::new();
    let self_canon = self_dir.canonicalize().unwrap_or_else(|_| self_dir.to_path_buf());
    let mut dir_pids: HashMap<PathBuf, Vec<u32>> = HashMap::new();
    let mut dir_units: HashMap<PathBuf, Vec<String>> = HashMap::new();
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/proc") {
            for e in entries.flatten() {
                let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
                    continue;
                };
                if pid == std::process::id() {
                    continue;
                }
                let Ok(raw) = std::fs::read(format!("/proc/{pid}/cmdline")) else { continue };
                let argv = mediaservo_common::path_safe::proc_argv(&raw);
                let Some(first) = argv.first() else { continue };
                let is_agent = Path::new(first)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with("-agent"));
                if !is_agent {
                    continue;
                }
                let mut dir = None;
                let mut it = argv.iter().skip(1);
                while let Some(a) = it.next() {
                    if a == "--config"
                        && let Some(cfg) = it.next()
                        && let Some(d) = Path::new(cfg).parent().and_then(Path::parent)
                    {
                        dir = Some(d.to_path_buf());
                    }
                }
                if let Some(d) = dir {
                    let canon = d.canonicalize().unwrap_or(d);
                    dir_pids.entry(canon).or_default().push(pid);
                }
            }
        }
    }
    let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_default();
    for (name, text) in read_user_units(&home) {
        if !name.starts_with("oxmgr-") || name.contains("server") {
            continue;
        }
        if let Some(d) = unit_instance_dir(&text) {
            let canon = d.canonicalize().unwrap_or(d);
            dir_units.entry(canon).or_default().push(name);
        }
    }
    let mut all: Vec<PathBuf> = Vec::new();
    for d in dir_pids.keys().chain(dir_units.keys()) {
        if !all.contains(d) {
            all.push(d.clone());
        }
    }
    let (out, unreadable) = collect_instance_summaries(&all, &self_canon, &dir_pids, &dir_units);
    warnings.extend(unreadable);
    (out, warnings)
}

fn collect_instance_summaries(
    all: &[PathBuf],
    self_canon: &Path,
    dir_pids: &HashMap<PathBuf, Vec<u32>>,
    dir_units: &HashMap<PathBuf, Vec<String>>,
) -> (Vec<InstanceSummary>, Vec<String>) {
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    for canon in all {
        if canon == self_canon {
            continue;
        }
        // Stale systemd units can outlive a deleted temporary instance; only a
        // present config is a real unreadable-instance warning.
        if !canon.join("etc").join("host.yaml").is_file() {
            continue;
        }
        match read_instance_summary(canon) {
            Ok(mut s) => {
                s.pids = dir_pids.get(canon).cloned().unwrap_or_default();
                s.pids.sort_unstable();
                s.units = dir_units.get(canon).cloned().unwrap_or_default();
                s.units.sort();
                out.push(s);
            }
            Err(e) => warnings.push(format!("other instance {} unreadable: {e}", canon.display())),
        }
    }
    (out, warnings)
}

// ── health collection / wait-ready ─────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SampleVerdict {
    Ready,
    NotReady(String),
    HardFailure(String),
}

/// Pure health sample evaluation.
pub fn evaluate_sample(
    sample: &HealthSample,
    streams: &[String],
    baseline_restarts: u64,
    prev_frames: Option<&BTreeMap<String, u64>>,
) -> SampleVerdict {
    if sample.sigsegv {
        return SampleVerdict::HardFailure("SIGSEGV observed in logs".into());
    }
    if sample.liveness_recovery {
        return SampleVerdict::HardFailure("liveness recovery observed in logs".into());
    }
    if sample.agent_restarts > baseline_restarts {
        return SampleVerdict::HardFailure(format!(
            "agent restart_count increased ({} > {baseline_restarts})",
            sample.agent_restarts
        ));
    }
    if sample.procs_running < sample.procs_expected {
        return SampleVerdict::NotReady(format!(
            "processes running {}/{}",
            sample.procs_running, sample.procs_expected
        ));
    }
    if !sample.remote_connected {
        return SampleVerdict::NotReady("remote_connected=false".into());
    }
    for s in streams {
        let Some(&v) = sample.frames.get(s) else {
            return SampleVerdict::NotReady(format!("frames_encoded missing for stream {s}"));
        };
        if v == 0 {
            return SampleVerdict::NotReady(format!("frames_encoded=0 for stream {s}"));
        }
        if let Some(p) = prev_frames
            && let Some(&pv) = p.get(s)
            && v < pv
        {
            return SampleVerdict::HardFailure(format!(
                "frames_encoded regressed for stream {s} ({v} < {pv})"
            ));
        }
    }
    SampleVerdict::Ready
}

fn read_state_processes(dir: &Path) -> Option<Vec<(String, String, u64)>> {
    let path = dir.join("run").join("oxmgr").join("state.json");
    let text = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let procs = v.get("processes")?.as_array()?;
    let mut out = Vec::new();
    for p in procs {
        let name = p.get("name")?.as_str()?.to_string();
        let status = p.get("status").and_then(|s| s.as_str()).unwrap_or("unknown").to_string();
        let restarts = p.get("restart_count").and_then(|r| r.as_u64()).unwrap_or(0);
        out.push((name, status, restarts));
    }
    Some(out)
}

fn agent_restart_count(dir: &Path, agent_app: &str) -> u64 {
    read_state_processes(dir)
        .unwrap_or_default()
        .into_iter()
        .find(|(n, _, _)| n == agent_app)
        .map(|(_, _, r)| r)
        .unwrap_or(0)
}

fn collect_log_files(dir: &Path) -> Vec<PathBuf> {
    let log_dir = dir.join("run").join("logs");
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&log_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("log") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn read_tail(path: &Path, max_bytes: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(max_bytes);
    let _ = f.seek(SeekFrom::Start(start));
    let mut buf = Vec::with_capacity((len - start) as usize);
    let _ = f.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

fn parse_json_line(line: &str) -> Option<serde_json::Value> {
    let t = line.trim();
    if !t.starts_with('{') {
        return None;
    }
    serde_json::from_str::<serde_json::Value>(t).ok()
}

/// Latest signaling snapshot: (remote_connected, fresh_within_15s).
fn parse_latest_signaling(agent_log: &str, now: chrono::DateTime<chrono::Utc>) -> (bool, bool) {
    let mut latest: Option<(bool, Option<String>)> = None;
    for line in agent_log.lines() {
        let Some(v) = parse_json_line(line) else { continue };
        let fields = v.get("fields");
        let msg = fields.and_then(|f| f.get("message")).and_then(|m| m.as_str()).unwrap_or("");
        if msg != "signaling snapshot" {
            continue;
        }
        let connected = fields
            .and_then(|f| f.get("remote_connected"))
            .and_then(|b| b.as_bool())
            .unwrap_or(false);
        let ts = v.get("timestamp").and_then(|t| t.as_str()).map(str::to_string);
        latest = Some((connected, ts));
    }
    match latest {
        None => (false, false),
        Some((conn, ts)) => {
            let fresh = ts
                .as_deref()
                .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
                .map(|t| {
                    let age = now.signed_duration_since(t.with_timezone(&chrono::Utc));
                    age.num_seconds() <= 15 && age.num_seconds() >= -5
                })
                .unwrap_or(false);
            (conn, fresh)
        }
    }
}

fn parse_frames_from_agent_log(text: &str) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let Some(v) = parse_json_line(line) else { continue };
        let fields = v.get("fields");
        let msg = fields.and_then(|f| f.get("message")).and_then(|m| m.as_str()).unwrap_or("");
        if msg != "publish status" {
            continue;
        }
        if let (Some(stream), Some(frames)) = (
            fields.and_then(|f| f.get("stream")).and_then(|s| s.as_str()),
            fields.and_then(|f| f.get("frames_encoded")).and_then(|n| n.as_u64()),
        ) {
            out.insert(stream.to_string(), frames);
        }
    }
    out
}

fn parse_frames_from_streamer_log(text: &str) -> Option<u64> {
    let mut latest = None;
    for line in text.lines() {
        if let Some(idx) = line.find("frames_encoded=") {
            let rest = &line[idx + "frames_encoded=".len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u64>() {
                latest = Some(n);
            }
        }
    }
    latest
}

/// Baseline byte offsets of run/logs/*.log for incremental fault-marker scanning.
struct LogBaseline {
    sizes: BTreeMap<PathBuf, u64>,
}

impl LogBaseline {
    fn capture(dir: &Path) -> Self {
        let mut sizes = BTreeMap::new();
        for p in collect_log_files(dir) {
            let len = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            sizes.insert(p, len);
        }
        Self { sizes }
    }

    /// Read bytes appended since the last call; returns (all_new_text, saw_sigsegv, saw_liveness).
    fn new_content_markers(&mut self, dir: &Path) -> (String, bool, bool) {
        use std::io::{Read, Seek, SeekFrom};
        let mut text = String::new();
        for p in collect_log_files(dir) {
            let len = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            let prev = *self.sizes.get(&p).unwrap_or(&0);
            let start = if len < prev { 0 } else { prev };
            self.sizes.insert(p.clone(), len);
            if len <= start {
                continue;
            }
            let Ok(mut f) = std::fs::File::open(&p) else { continue };
            let _ = f.seek(SeekFrom::Start(start));
            let mut buf = Vec::new();
            let _ = f.read_to_end(&mut buf);
            text.push_str(&String::from_utf8_lossy(&buf));
            text.push('\n');
        }
        let sigsegv = text.contains("SIGSEGV")
            || text.contains("Segmentation fault")
            || text.contains("signal: 11");
        let liveness = text.contains("liveness recovery");
        (text, sigsegv, liveness)
    }
}

fn collect_health_sample(
    dir: &Path,
    expected: &[String],
    streams: &[String],
    baseline_restarts: u64,
    new_content: &str,
) -> HealthSample {
    let procs = read_state_processes(dir).unwrap_or_default();
    let procs_running = expected
        .iter()
        .filter(|name| {
            procs.iter().any(|(n, status, _)| n == *name && status == "running")
        })
        .count();
    let procs_expected = expected.len();
    let agent_app = crate::translate::app_name("agent");
    let agent_restarts = procs
        .iter()
        .find(|(n, _, _)| *n == agent_app)
        .map(|(_, _, r)| *r)
        .unwrap_or(0);
    let agent_log_path =
        dir.join("run").join("logs").join(format!("{agent_app}.out.log"));
    let agent_log = read_tail(&agent_log_path, 512 * 1024);
    let now = chrono::Utc::now();
    let (connected, fresh) = parse_latest_signaling(&agent_log, now);
    let remote_connected = connected && fresh;
    let mut frames = parse_frames_from_agent_log(&agent_log);
    let streamer_prefix = crate::translate::app_name("streamer");
    for s in streams {
        if frames.contains_key(s) {
            continue;
        }
        let p = dir
            .join("run")
            .join("logs")
            .join(format!("{streamer_prefix}-{s}.out.log"));
        if let Some(v) = parse_frames_from_streamer_log(&read_tail(&p, 256 * 1024)) {
            frames.insert(s.clone(), v);
        }
    }
    let _ = baseline_restarts;
    let sigsegv = new_content.contains("SIGSEGV")
        || new_content.contains("Segmentation fault")
        || new_content.contains("signal: 11");
    let liveness_recovery = new_content.contains("liveness recovery");
    HealthSample {
        procs_running,
        procs_expected,
        remote_connected,
        frames,
        agent_restarts,
        sigsegv,
        liveness_recovery,
    }
}

/// Bounded health observation. `seconds` is the required continuous healthy duration;
/// readiness must be reached within `seconds` from start (total <= 2*seconds).
pub fn wait_ready(dir: &Path, cfg: &str, seconds: u64, poll: Duration) -> WaitReadyReport {
    let mut report = WaitReadyReport {
        requested: true,
        seconds,
        acceptance: seconds >= 300,
        smoke: seconds < 300,
        ok: false,
        ..WaitReadyReport::default()
    };
    let expected = match translate::expected_process_names(cfg) {
        Ok(e) => e,
        Err(e) => {
            report.failed_reason = Some(format!("expected process parse failed: {e}"));
            return report;
        }
    };
    let streams: Vec<String> = translate::stream_configs(cfg)
        .map(|v| v.into_iter().map(|s| s.id).collect())
        .unwrap_or_default();
    let baseline_restarts = agent_restart_count(dir, &crate::translate::app_name("agent"));
    let mut logs = LogBaseline::capture(dir);
    let start = Instant::now();
    let mut ready_at: Option<Instant> = None;
    let mut first_frames: Option<BTreeMap<String, u64>> = None;
    let mut prev_frames: Option<BTreeMap<String, u64>> = None;
    let poll = if poll.is_zero() { Duration::from_millis(100) } else { poll };
    loop {
        let (_new_text, _, _) = logs.new_content_markers(dir);
        let sample = collect_health_sample(dir, &expected, &streams, baseline_restarts, &_new_text);
        report.sample = Some(sample.clone());
        match evaluate_sample(&sample, &streams, baseline_restarts, prev_frames.as_ref()) {
            SampleVerdict::HardFailure(reason) => {
                report.failed_reason = Some(reason);
                return report;
            }
            SampleVerdict::NotReady(reason) => {
                if ready_at.is_some() {
                    report.failed_reason = Some(format!("unhealthy after ready: {reason}"));
                    report.healthy_secs = ready_at
                        .map(|t| t.elapsed().as_secs())
                        .unwrap_or(0);
                    return report;
                }
                if start.elapsed() >= Duration::from_secs(seconds) {
                    report.failed_reason =
                        Some(format!("readiness timeout after {seconds}s: {reason}"));
                    return report;
                }
                std::thread::sleep(poll.min(
                    Duration::from_secs(seconds).saturating_sub(start.elapsed()),
                ));
            }
            SampleVerdict::Ready => {
                if ready_at.is_none() {
                    ready_at = Some(Instant::now());
                    first_frames = Some(sample.frames.clone());
                    report.ready_elapsed_secs = start.elapsed().as_secs();
                }
                prev_frames = Some(sample.frames.clone());
                let healthy = ready_at.map(|t| t.elapsed()).unwrap_or_default();
                report.healthy_secs = healthy.as_secs();
                if healthy >= Duration::from_secs(seconds) {
                    if let Some(first) = first_frames.as_ref() {
                        for s in &streams {
                            let f = first.get(s).copied().unwrap_or(0);
                            let l = sample.frames.get(s).copied().unwrap_or(0);
                            if l <= f {
                                report.failed_reason =
                                    Some(format!("frames_encoded not growing for stream {s} ({f} -> {l})"));
                                return report;
                            }
                        }
                    }
                    report.ok = true;
                    return report;
                }
                let remaining = Duration::from_secs(seconds).saturating_sub(healthy);
                std::thread::sleep(poll.min(remaining));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    fn summary(name: &str, room: &str, port: u16, prefix: &str, dev: Option<&str>) -> InstanceSummary {
        InstanceSummary {
            dir: format!("/opt/{name}"),
            canonical_dir: format!("/opt/{name}"),
            room: room.into(),
            local_port: port,
            bus_root: format!("/opt/{name}/run/iox2"),
            bus_prefix: prefix.into(),
            device_id: dev.map(str::to_string),
            sources: vec!["cam0".into()],
            streams: vec!["cam0".into()],
            pids: vec![100],
            units: vec![format!("oxmgr-msrtc-{name}.service")],
        }
    }

    #[test]
    fn conflict_matrix_hits_each_field_and_ignores_self() {
        let mine = summary("a", "room1", 17980, "iox_aaaaaaaaaaaa_", Some("msrtc-111122223333"));
        let other_same = summary("b", "room1", 17980, "iox_aaaaaaaaaaaa_", Some("msrtc-111122223333"));
        let c = detect_conflicts(&mine, &[other_same]);
        let fields: Vec<&str> = c.iter().map(|x| x.field.as_str()).collect();
        for f in ["framebus", "local_port", "room", "identity"] {
            assert!(fields.contains(&f), "missing {f}: {fields:?}");
        }
        assert!(c.iter().all(|x| x.other_dir == "/opt/b" && x.pid == 100));
        let isolated = summary("c", "other-room", 19000, "iox_bbbbbbbbbbbb_", Some("msrtc-999988887777"));
        assert!(detect_conflicts(&mine, &[isolated]).is_empty());
        // exact same canonical dir = self restart, never conflict
        let same_dir = mine.clone();
        assert!(detect_conflicts(&mine, &[same_dir]).is_empty());
    }

    #[test]
    fn compare_reports_identity_modes_and_masks() {
        let old = summary("old", "r", 17980, "p1", Some("msrtc-aaaabbbbcccc"));
        let new_reuse = summary("new", "r", 17980, "p2", Some("msrtc-aaaabbbbcccc"));
        let r = compare_summaries(&new_reuse, &old);
        assert_eq!(r.identity.mode, "reuse");
        assert!(!r.identity.enroll_pending);
        assert!(r.identity.old_device_id.contains('…'));
        assert!(!r.identity.old_device_id.contains("aaaabbbbcccc"));
        let new_diff = summary("new", "r", 17980, "p2", Some("msrtc-ddddeeeeffff"));
        let r = compare_summaries(&new_diff, &old);
        assert_eq!(r.identity.mode, "different");
        assert!(r.identity.enroll_pending);
        let missing = summary("new", "r", 17980, "p2", None);
        let r = compare_summaries(&missing, &old);
        assert_eq!(r.identity.mode, "missing");
        let fresh = summary("new", "r", 17980, "p2", Some("msrtc-ddddeeeeffff"));
        let old_none = summary("old", "r", 17980, "p1", None);
        let r = compare_summaries(&fresh, &old_none);
        assert_eq!(r.identity.mode, "new");
        assert!(r.identity.enroll_pending);
    }

    #[test]
    fn redaction_strips_psk_and_secrets() {
        let text = "error: psk super-secret-psk rejected token abcdef123456";
        let out = redact_text(text, &["super-secret-psk".into(), "abcdef123456".into()]);
        assert!(!out.contains("super-secret-psk"));
        assert!(!out.contains("abcdef123456"));
        assert!(out.contains("[redacted]"));
    }

    #[test]
    fn sample_evaluation_verdicts() {
        let mut s = HealthSample {
            procs_running: 9,
            procs_expected: 9,
            remote_connected: true,
            frames: BTreeMap::from([("cam0".to_string(), 10)]),
            agent_restarts: 0,
            sigsegv: false,
            liveness_recovery: false,
        };
        let streams = vec!["cam0".to_string()];
        assert_eq!(evaluate_sample(&s, &streams, 0, None), SampleVerdict::Ready);
        s.remote_connected = false;
        assert!(matches!(evaluate_sample(&s, &streams, 0, None), SampleVerdict::NotReady(_)));
        s.remote_connected = true;
        s.procs_running = 8;
        assert!(matches!(evaluate_sample(&s, &streams, 0, None), SampleVerdict::NotReady(_)));
        s.procs_running = 9;
        s.sigsegv = true;
        assert!(matches!(evaluate_sample(&s, &streams, 0, None), SampleVerdict::HardFailure(_)));
        s.sigsegv = false;
        s.liveness_recovery = true;
        assert!(matches!(evaluate_sample(&s, &streams, 0, None), SampleVerdict::HardFailure(_)));
        s.liveness_recovery = false;
        s.agent_restarts = 2;
        assert!(matches!(evaluate_sample(&s, &streams, 1, None), SampleVerdict::HardFailure(_)));
        s.agent_restarts = 0;
        s.frames.remove("cam0");
        assert!(matches!(evaluate_sample(&s, &streams, 0, None), SampleVerdict::NotReady(_)));
        let prev = BTreeMap::from([("cam0".to_string(), 20)]);
        s.frames.insert("cam0".into(), 10);
        assert!(matches!(
            evaluate_sample(&s, &streams, 0, Some(&prev)),
            SampleVerdict::HardFailure(_)
        ));
    }

    fn write_fixture(dir: &Path, cfg: &str, procs: &[(String, &str)], restarts: u64) {
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        std::fs::write(dir.join("etc/host.yaml"), cfg).unwrap();
        std::fs::create_dir_all(dir.join("run/oxmgr")).unwrap();
        std::fs::create_dir_all(dir.join("run/logs")).unwrap();
        let processes: Vec<serde_json::Value> = procs
            .iter()
            .map(|(n, _)| {
                let r = if n.ends_with("-agent") { restarts } else { 0 };
                serde_json::json!({"name": n, "status": "running", "restart_count": r})
            })
            .collect();
        std::fs::write(
            dir.join("run/oxmgr/state.json"),
            serde_json::json!({"processes": processes}).to_string(),
        )
        .unwrap();
    }

    fn write_agent_logs(dir: &Path, frames: u64, remote: bool, fresh_ts: bool) {
        let ts = if fresh_ts {
            chrono::Utc::now().to_rfc3339()
        } else {
            (chrono::Utc::now() - chrono::Duration::seconds(60)).to_rfc3339()
        };
        let log = dir.join("run/logs").join(format!(
            "{}.out.log",
            crate::translate::app_name("agent")
        ));
        let line1 = serde_json::json!({
            "timestamp": ts,
            "fields": {"message": "publish status", "stream": "cam0", "frames_encoded": frames, "connected": remote}
        });
        let line2 = serde_json::json!({
            "timestamp": ts,
            "fields": {"message": "signaling snapshot", "remote_connected": remote}
        });
        std::fs::write(log, format!("{line1}\n{line2}\n")).unwrap();
    }

    #[test]
    fn wait_ready_success_with_growing_frames() {
        let t = std::env::temp_dir().join(format!(
            "msrtc-waitok-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let cfg = "sources:\n  - id: \"cam0\"\n    mode: \"generator\"\nstreams:\n  - id: \"cam0\"\n    source: \"cam0\"\n";
        let expected = translate::expected_process_names(cfg).unwrap();
        let procs: Vec<(String, &str)> =
            expected.iter().map(|n| (n.clone(), "running")).collect();
        write_fixture(&t, cfg, &procs, 0);
        write_agent_logs(&t, 10, true, true);
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d = t.clone();
        let stop2 = stop.clone();
        let th = std::thread::spawn(move || {
            let mut f = 10u64;
            while !stop2.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(120));
                f += 5;
                write_agent_logs(&d, f, true, true);
            }
        });
        let rep = wait_ready(&t, cfg, 1, Duration::from_millis(80));
        stop.store(true, Ordering::SeqCst);
        let _ = th.join();
        let _ = std::fs::remove_dir_all(&t);
        assert!(rep.ok, "{rep:?}");
        assert!(!rep.acceptance && rep.smoke, "short window labeled smoke: {rep:?}");
        assert_eq!(rep.seconds, 1);
    }

    #[test]
    fn wait_ready_timeout_when_process_missing() {
        let t = std::env::temp_dir().join(format!(
            "msrtc-waittimeout-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let cfg = "sources:\n  - id: \"cam0\"\n    mode: \"generator\"\nstreams:\n  - id: \"cam0\"\n    source: \"cam0\"\n";
        write_fixture(&t, cfg, &[], 0);
        write_agent_logs(&t, 10, true, true);
        let rep = wait_ready(&t, cfg, 1, Duration::from_millis(60));
        let _ = std::fs::remove_dir_all(&t);
        assert!(!rep.ok);
        assert!(rep.failed_reason.unwrap_or_default().contains("timeout"));
    }

    #[test]
    fn wait_ready_hard_fails_on_sigsegv_and_stalled_frames() {
        let t = std::env::temp_dir().join(format!(
            "msrtc-waitfail-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let cfg = "sources:\n  - id: \"cam0\"\n    mode: \"generator\"\nstreams:\n  - id: \"cam0\"\n    source: \"cam0\"\n";
        let expected = translate::expected_process_names(cfg).unwrap();
        let procs: Vec<(String, &str)> =
            expected.iter().map(|n| (n.clone(), "running")).collect();
        write_fixture(&t, cfg, &procs, 0);
        write_agent_logs(&t, 10, true, true);
        // frames stalled: readiness reached immediately, final growth check fails after 1s
        let rep = wait_ready(&t, cfg, 1, Duration::from_millis(100));
        assert!(!rep.ok, "{rep:?}");
        assert!(
            rep.failed_reason.as_deref().unwrap_or_default().contains("not growing"),
            "{rep:?}"
        );
        // SIGSEGV appended after baseline -> immediate hard failure
        let d = t.clone();
        let th = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            let err = d.join("run/logs").join(format!("{}.err.log", crate::translate::app_name("agent")));
            std::fs::write(err, "msrtc-agent: signal: 11 (SIGSEGV)\n").unwrap();
        });
        let rep = wait_ready(&t, cfg, 1, Duration::from_millis(60));
        let _ = th.join();
        let _ = std::fs::remove_dir_all(&t);
        assert!(!rep.ok);
        assert!(rep.failed_reason.as_deref().unwrap_or_default().contains("SIGSEGV"), "{rep:?}");
    }

    #[test]
    fn legacy_0_1_2_config_summary_falls_back_to_defaults() {
        let t = std::env::temp_dir().join(format!(
            "msrtc-legacy-summary-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(t.join("etc")).unwrap();
        // old 0.1.2-style keys: cameras alias, stream.camera alias, no signaling section, no identity
        std::fs::write(
            t.join("etc/host.yaml"),
            "cameras:\n  - id: \"cam0\"\n    source: \"stub\"\n    fps: 30\nstreams:\n  - id: \"s0\"\n    camera: \"cam0\"\n",
        )
        .unwrap();
        let s = read_instance_summary(&t).expect("legacy config must remain readable");
        assert_eq!(s.local_port, crate::gateway::DEFAULT_LOCAL_PORT);
        assert!(!s.room.is_empty());
        assert_eq!(s.device_id, None, "old dir without identity.json falls back to PSK mode");
        assert_eq!(s.sources, vec!["cam0".to_string()]);
        assert_eq!(s.streams, vec!["s0".to_string()]);
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn stale_other_instance_missing_config_produces_no_warning() {
        let t = std::env::temp_dir().join(format!(
            "msrtc-stale-instance-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let missing = t.join("deleted-instance");
        let self_dir = t.join("self");
        std::fs::create_dir_all(&self_dir).unwrap();
        let (out, warnings) = collect_instance_summaries(
            std::slice::from_ref(&missing),
            &self_dir,
            &HashMap::new(),
            &HashMap::new(),
        );
        assert!(out.is_empty(), "{out:?}");
        assert!(
            !warnings.iter().any(|w| w.contains(&missing.display().to_string())),
            "{warnings:?}"
        );
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn unit_ownership_parses_env_pins() {
        let text = "[Service]\nEnvironment=OXMGR_HOME=\"/opt/host a/run/oxmgr\"\nExecStart=/bin/true\n";
        assert_eq!(unit_env_home(text).as_deref(), Some("/opt/host a/run/oxmgr"));
        assert_eq!(unit_instance_dir(text), Some(PathBuf::from("/opt/host a")));
        let legacy = "[Service]\nEnvironment=OXMGR_DATA_DIR=/opt/old/run/oxmgr\n";
        assert_eq!(unit_instance_dir(legacy), Some(PathBuf::from("/opt/old")));
        assert_eq!(unit_env_home("Environment=FOO=bar\n"), None);
    }
}
