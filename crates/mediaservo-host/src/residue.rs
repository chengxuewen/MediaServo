//! Shared residue classification, `residue` CLI support and safe process
//! termination (host-config-unification Phase 5 / P1-P6 / Q1-Q4 / R1-R3).
//!
//! Ownership is decided ONLY by the normalized OXMGR_HOME owner:
//! - `owner` readable and normalized equal to normalized `home` => Current
//! - `owner` readable but normalization fails or differs => ForeignOwner(raw)
//! - `owner` unreadable/empty/"owner unknown" => UnknownOwner
//!
//! Family-name/path-prefix fallbacks are deliberately gone: a foreign instance
//! sharing this instance's `bin/` path is NOT current-instance residue.

use std::path::Path;

use crate::conflict::{self, SurvivorInfo};
use mediaservo_common::path_safe;

pub(crate) const OWNER_UNKNOWN: &str = "owner unknown";

/// Lexical owner-path normalization (Q4/R3): strip trailing separators, fold
/// `.` / `..`, require a non-empty absolute non-root path. Symlinks are NOT
/// resolved (explicitly out of scope; a symlink alias stays a distinct owner).
pub fn normalize_owner_path(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Err("owner path is empty".to_string());
    }
    if !raw.starts_with('/') {
        return Err(format!("owner path must be absolute: {raw}"));
    }
    let mut parts: Vec<&str> = Vec::new();
    for comp in raw.split('/') {
        match comp {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(format!("owner path escapes root: {raw}"));
                }
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return Err(format!("owner path must not be root: {raw}"));
    }
    Ok(format!("/{}", parts.join("/")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SurvivorScope {
    Current,
    ForeignOwner(String),
    UnknownOwner,
}

pub fn classify_survivor(s: &SurvivorInfo, home: &str) -> SurvivorScope {
    let raw_owner = s.owner.as_str();
    if raw_owner.is_empty() || raw_owner == OWNER_UNKNOWN {
        return SurvivorScope::UnknownOwner;
    }
    let (Ok(owner_norm), Ok(home_norm)) =
        (normalize_owner_path(raw_owner), normalize_owner_path(home))
    else {
        return SurvivorScope::ForeignOwner(raw_owner.to_string());
    };
    if owner_norm == home_norm {
        SurvivorScope::Current
    } else {
        SurvivorScope::ForeignOwner(raw_owner.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerState {
    Missing,
    Idle,
    Active,
    Unknown,
}

impl OwnerState {
    pub fn as_str(self) -> &'static str {
        match self {
            OwnerState::Missing => "Missing",
            OwnerState::Idle => "Idle",
            OwnerState::Active => "Active",
            OwnerState::Unknown => "Unknown",
        }
    }
    /// Active/Unknown block cleaning unless explicitly overridden.
    pub fn is_blocking(self) -> bool {
        matches!(self, OwnerState::Active | OwnerState::Unknown)
    }
}

/// OXMGR_* env derived from a normalized owner home path (shared derivation
/// with translate::oxmgr_env_for_home).
fn owner_oxmgr_env(normalized_owner_home: &str) -> Vec<(String, String)> {
    crate::translate::oxmgr_env_for_home(Path::new(normalized_owner_home))
}

fn owner_has_live_family_process(normalized_owner_home: &str) -> bool {
    conflict::stop_survivors(Path::new("."))
        .iter()
        .any(|s| classify_survivor(s, normalized_owner_home) == SurvivorScope::Current)
}

/// Probe an owner's liveness: Missing (dir absent), Idle (oxmgr reachable and
/// no live family process), Active (active oxmgr app or live gateway/agent/
/// family process), Unknown (probe failed/permission/daemon unreachable;
/// conservatively treated as Active).
pub fn probe_owner_state(normalized_owner_home: &str) -> OwnerState {
    match std::fs::metadata(normalized_owner_home) {
        Ok(meta) => {
            if !meta.is_dir() {
                return OwnerState::Unknown;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return OwnerState::Missing,
        Err(_) => return OwnerState::Unknown,
    }
    if owner_has_live_family_process(normalized_owner_home) {
        return OwnerState::Active;
    }
    let env = owner_oxmgr_env(normalized_owner_home);
    let mut cmd = crate::translate::oxmgr_cmd();
    for (k, v) in &env {
        cmd.env(k, v);
    }
    let out = match cmd.args(["list", "--json"]).output() {
        Ok(out) if out.status.success() => out,
        _ => return OwnerState::Unknown,
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return OwnerState::Unknown;
    };
    let Some(rows) = v.as_array() else { return OwnerState::Unknown };
    let active = rows.iter().any(|row| {
        row.get("status").and_then(|s| s.as_str()).is_some_and(|s| {
            matches!(s, "running" | "starting" | "restarting")
        })
    });
    if active { OwnerState::Active } else { OwnerState::Idle }
}

/// Normalize once (CLI entry) then run the owner-state probe with the
/// normalized path (deterministic seam for tests).
#[cfg(test)]
fn probe_owner_state_from_arg(
    raw_owner: &str,
    probe: &dyn Fn(&str) -> OwnerState,
) -> Result<OwnerState, String> {
    let normalized = normalize_owner_path(raw_owner)?;
    Ok(probe(&normalized))
}

mod signal;
use signal::TerminateReport;
pub use signal::terminate_real;

/// Select residue targets belonging to one owner path (normalized match).
pub fn select_targets(
    survivors: &[SurvivorInfo],
    owner_home: &str,
    scope_owner: Option<&str>,
) -> Vec<SurvivorInfo> {
    let effective = scope_owner.unwrap_or(owner_home);
    survivors
        .iter()
        .filter(|s| {
            s.pid != std::process::id() && classify_survivor(s, effective) == SurvivorScope::Current
        })
        .cloned()
        .collect()
}

#[derive(Debug, Clone)]
pub struct CleanFlowInput<'a> {
    pub home: &'a str,
    pub scope_owner: Option<&'a str>,
    pub yes: bool,
    pub force: bool,
    pub allow_live_owner: bool,
    pub owner_state: OwnerState,
    pub survivors: Vec<SurvivorInfo>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanFlowResult {
    pub exit_code: i32,
    pub messages: Vec<String>,
    pub terminated: Vec<u32>,
}

/// Pure `residue clean` flow (dry-run / Active-Unknown guard / termination /
/// rescan), with terminate + rescan injected so every path is testable
/// deterministically.
pub fn run_clean_flow(
    input: CleanFlowInput<'_>,
    terminate: &mut dyn FnMut(&SurvivorInfo) -> TerminateReport,
    rescan: &dyn Fn() -> Vec<SurvivorInfo>,
) -> CleanFlowResult {
    let effective = input.scope_owner.unwrap_or(input.home);
    let targets = select_targets(&input.survivors, input.home, input.scope_owner);
    let mut result = CleanFlowResult::default();
    if targets.is_empty() {
        if input.owner_state.is_blocking() {
            result.messages.push(format!(
                "WARN: owner {effective} state is {}; no residue targets to clean",
                input.owner_state.as_str()
            ));
        }
        result.messages.push("clean: no residue targets".to_string());
        return result;
    }
    if let Some(refusal) = live_guard_refusal(&input, effective) {
        return refusal;
    }
    if input.yes && input.owner_state.is_blocking() && input.allow_live_owner {
        result.messages.push(format!(
            "WARN: --allow-live-owner set: owner {effective} state is {}; proceeding to terminate live processes",
            input.owner_state.as_str()
        ));
    }
    if input.allow_live_owner && !input.yes {
        result.messages.push(
            "WARN: --allow-live-owner has no effect without --yes (dry-run only)".to_string(),
        );
    }
    if !input.yes {
        return dry_run_report(&input, effective, &targets, result);
    }
    terminate_targets(&input, &targets, terminate, rescan, result)
}

fn live_guard_refusal(input: &CleanFlowInput<'_>, effective: &str) -> Option<CleanFlowResult> {
    if !(input.yes && input.owner_state.is_blocking()) {
        return None;
    }
    if input.allow_live_owner {
        return None;
    }
    let stop_hint = if input.scope_owner.is_some() {
        "stop the external instance first"
    } else {
        "stop the current instance first with `msrtc-host stop`"
    };
    let message = format!(
        "clean: refused — owner {effective} state is {} ; {stop_hint}; re-run with --allow-live-owner --yes (external owner also needs --owner <OXMGR_HOME>) for an explicit override",
        input.owner_state.as_str()
    );
    Some(CleanFlowResult { exit_code: 1, messages: vec![message], terminated: Vec::new() })
}

fn dry_run_report(
    input: &CleanFlowInput<'_>,
    effective: &str,
    targets: &[SurvivorInfo],
    mut result: CleanFlowResult,
) -> CleanFlowResult {
    result.messages.push(format!(
        "clean: dry-run — would clean {} process(es) (owner={effective} owner_state={})",
        targets.len(),
        input.owner_state.as_str()
    ));
    for sv in targets {
        result.messages.push(format!(
            "  pid={} exe={} owner={} owner_state={}",
            sv.pid,
            sv.first_arg,
            sv.owner,
            input.owner_state.as_str()
        ));
    }
    result.messages.push("clean: no signal sent (pass --yes to apply)".to_string());
    result.exit_code = 1;
    result
}

fn terminate_targets(
    input: &CleanFlowInput<'_>,
    targets: &[SurvivorInfo],
    terminate: &mut dyn FnMut(&SurvivorInfo) -> TerminateReport,
    rescan: &dyn Fn() -> Vec<SurvivorInfo>,
    mut result: CleanFlowResult,
) -> CleanFlowResult {
    let mut failed = false;
    for sv in targets {
        let report = terminate(sv);
        result.messages.extend(report.warnings.iter().cloned());
        if let Some(e) = &report.error {
            result.messages.push(format!("clean: {e}"));
            failed = true;
        }
        if report.skipped_identity_changed {
            result.messages.push(format!(
                "clean: skipped pid {} — identity changed since scan",
                sv.pid
            ));
            continue;
        }
        if report.exited {
            result.terminated.push(sv.pid);
            result.messages.push(format!("clean: terminated pid {}", sv.pid));
        } else {
            result.messages.push(format!(
                "clean: pid {} still alive after {}",
                sv.pid,
                if input.force { "TERM+KILL" } else { "TERM (no --force)" }
            ));
            failed = true;
        }
    }
    let remaining = select_targets(&rescan(), input.home, input.scope_owner);
    if !remaining.is_empty() {
        failed = true;
        for sv in &remaining {
            result.messages.push(format!(
                "clean: STILL ALIVE pid={} exe={} owner={}",
                sv.pid, sv.first_arg, sv.owner
            ));
        }
    }
    result.exit_code = i32::from(failed);
    result
}

/// Format `residue list` output. Default (no `--owner`) prints the CURRENT
/// block plus a separate read-only UNKNOWN OWNER WARNING block; `--owner`
/// prints that owner's matching survivors and owner state.
fn survivor_row(sv: &SurvivorInfo, state: &str, scope: &str) -> String {
    format!(
        "  pid={} exe={} owner={} owner_state={state} scope={scope}",
        sv.pid, sv.first_arg, sv.owner
    )
}

fn push_section(
    lines: &mut Vec<String>,
    header: String,
    rows: impl IntoIterator<Item = String>,
) {
    lines.push(header);
    let mut any = false;
    for row in rows {
        any = true;
        lines.push(row);
    }
    if !any {
        lines.push("  (none)".to_string());
    }
}

pub fn format_residue_list(
    survivors: &[SurvivorInfo],
    home: &str,
    scope_owner: Option<&str>,
    owner_state: OwnerState,
) -> Vec<String> {
    let mut lines = Vec::new();
    let state = owner_state.as_str();
    if let Some(owner) = scope_owner {
        push_section(
            &mut lines,
            format!("OWNER {owner} (owner_state={state})"),
            survivors
                .iter()
                .filter(|s| classify_survivor(s, owner) == SurvivorScope::Current)
                .map(|sv| survivor_row(sv, state, "Current")),
        );
        return lines;
    }
    push_section(
        &mut lines,
        format!("CURRENT (owner={home} owner_state={state})"),
        survivors
            .iter()
            .filter(|s| classify_survivor(s, home) == SurvivorScope::Current)
            .map(|sv| survivor_row(sv, state, "Current")),
    );
    push_section(
        &mut lines,
        "UNKNOWN OWNER WARNING (not eligible for default clean)".to_string(),
        survivors
            .iter()
            .filter(|s| classify_survivor(s, home) == SurvivorScope::UnknownOwner)
            .map(|sv| survivor_row(sv, "unknown", "UnknownOwner")),
    );
    lines
}

/// Unified failure hint (P5=A): shell-quoted directory, copy-pasteable.
pub fn residue_hint(prog: &str, dir: &Path) -> String {
    let quoted = path_safe::quote_shell_arg(&dir.to_string_lossy());
    format!(
        "hint: inspect with `{prog} residue list {quoted}`; clean current-instance residue with `{prog} residue clean {quoted} --yes`; for another stale instance use `--owner <OXMGR_HOME>`"
    )
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod signal_tests;
