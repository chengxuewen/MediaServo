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

use std::collections::BTreeMap;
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

/// Survivors grouped by normalized owner for `--all-owners` flows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupedOwners {
    pub current: Vec<SurvivorInfo>,
    /// (normalized owner path, processes), sorted by owner path.
    pub foreign: Vec<(String, Vec<SurvivorInfo>)>,
    pub unknown: Vec<SurvivorInfo>,
    /// Foreign-owner paths that fail normalization (cannot be addressed via oxmgr env).
    pub malformed: Vec<SurvivorInfo>,
}

pub fn group_survivors_by_owner(survivors: &[SurvivorInfo], home: &str) -> GroupedOwners {
    let mut grouped = GroupedOwners::default();
    let mut foreign: BTreeMap<String, Vec<SurvivorInfo>> = BTreeMap::new();
    for sv in survivors {
        if sv.pid == std::process::id() {
            continue;
        }
        match classify_survivor(sv, home) {
            SurvivorScope::Current => grouped.current.push(sv.clone()),
            SurvivorScope::UnknownOwner => grouped.unknown.push(sv.clone()),
            SurvivorScope::ForeignOwner(raw) => match normalize_owner_path(&raw) {
                Ok(owner) => foreign.entry(owner).or_default().push(sv.clone()),
                Err(_) => grouped.malformed.push(sv.clone()),
            },
        }
    }
    grouped.foreign = foreign.into_iter().collect();
    grouped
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
        row.get("status")
            .and_then(|s| s.as_str())
            .is_some_and(|s| matches!(s, "running" | "starting" | "restarting"))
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
            result
                .messages
                .push(format!("clean: skipped pid {} — identity changed since scan", sv.pid));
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

#[derive(Debug, Clone)]
pub struct AllOwnersCleanInput<'a> {
    pub home: &'a str,
    pub yes: bool,
    pub force: bool,
    pub allow_live_owner: bool,
    pub survivors: Vec<SurvivorInfo>,
}

fn push_skipped_owner_warnings(grouped: &GroupedOwners, messages: &mut Vec<String>) {
    if !grouped.unknown.is_empty() {
        messages.push(format!(
            "WARN: skipped {} owner-unknown process(es) (not eligible for automatic clean)",
            grouped.unknown.len()
        ));
    }
    for sv in &grouped.malformed {
        messages
            .push(format!("WARN: skipped invalid-owner process pid={} owner={}", sv.pid, sv.owner));
    }
}

fn all_owners_dry_run(
    input: &AllOwnersCleanInput<'_>,
    grouped: &GroupedOwners,
    probe: &dyn Fn(&str) -> OwnerState,
    autostart_unit: &dyn Fn(&str) -> Option<String>,
) -> CleanFlowResult {
    let mut result = CleanFlowResult { exit_code: 1, ..Default::default() };
    for (owner, rows) in &grouped.foreign {
        let state = probe(owner);
        let autostart = autostart_unit(owner);
        let action = match (state, autostart.is_some()) {
            (OwnerState::Missing, false) => "clean-residue",
            (OwnerState::Missing, true) => "remove-systemd+clean-residue",
            (OwnerState::Unknown, _) => "stop-oxmgr-or-allow-live-owner",
            (OwnerState::Active | OwnerState::Idle, true) => {
                "stop-systemd+stop-oxmgr+clean-residue"
            }
            (OwnerState::Active | OwnerState::Idle, false) => "stop-oxmgr+clean-residue",
        };
        let autostart_suffix =
            autostart.as_ref().map(|u| format!(" autostart={u}")).unwrap_or_default();
        result.messages.push(format!(
            "clean: dry-run — owner={owner} owner_state={} processes={} action={action}{autostart_suffix}",
            state.as_str(),
            rows.len()
        ));
        for sv in rows {
            result.messages.push(format!(
                "  pid={} exe={} owner={} owner_state={}",
                sv.pid,
                sv.first_arg,
                sv.owner,
                state.as_str()
            ));
        }
    }
    if input.allow_live_owner {
        result.messages.push(
            "WARN: --allow-live-owner has no effect without --yes (dry-run only)".to_string(),
        );
    }
    result.messages.push("clean: no signal sent (pass --yes to apply)".to_string());
    result
}

/// Owner-level lifecycle cleanup: foreign owners are stopped through their
/// oxmgr env (missing owners just get residue cleanup), then survivors are
/// terminated with the existing pidfd/identity checks. The current owner is
/// always skipped here; use plain `residue clean` for current-instance residue.
pub fn run_all_owners_clean_flow(
    input: AllOwnersCleanInput<'_>,
    probe: &dyn Fn(&str) -> OwnerState,
    autostart_unit: &dyn Fn(&str) -> Option<String>,
    stop_owner: &mut dyn FnMut(&str) -> Result<Vec<String>, String>,
    terminate: &mut dyn FnMut(&SurvivorInfo) -> TerminateReport,
    rescan: &dyn Fn() -> Vec<SurvivorInfo>,
) -> CleanFlowResult {
    let grouped = group_survivors_by_owner(&input.survivors, input.home);
    let mut result = CleanFlowResult::default();
    if !grouped.current.is_empty() {
        result.messages.push(format!(
            "clean: skipped current owner {} ({} process(es)) — use plain `residue clean` for current-instance residue",
            input.home,
            grouped.current.len()
        ));
    }
    push_skipped_owner_warnings(&grouped, &mut result.messages);
    if grouped.foreign.is_empty() {
        result.messages.push("clean: no residue targets".to_string());
        return result;
    }
    if !input.yes {
        let mut dry = all_owners_dry_run(&input, &grouped, probe, autostart_unit);
        result.messages.append(&mut dry.messages);
        dry.messages = result.messages;
        return dry;
    }
    let mut failed = false;
    for (owner, rows) in &grouped.foreign {
        let state = probe(owner);
        let autostart = autostart_unit(owner);
        result.messages.push(format!(
            "clean: owner {owner} (owner_state={}, processes={}{})",
            state.as_str(),
            rows.len(),
            autostart.as_ref().map(|u| format!(", autostart={u}")).unwrap_or_default()
        ));
        let mut flow_state = state;
        let mut flow_allow = false;
        let mut flow_survivors = input.survivors.clone();
        if state != OwnerState::Missing || autostart.is_some() {
            match stop_owner(owner) {
                Ok(lines) => {
                    result.messages.extend(lines);
                    flow_state = OwnerState::Idle;
                    flow_survivors = rescan();
                }
                Err(e) => {
                    result.messages.push(format!("WARN: owner {owner} stop failed: {e}"));
                    if input.allow_live_owner {
                        result.messages.push(format!(
                            "WARN: --allow-live-owner set: proceeding to terminate survivor processes of owner {owner} after stop failure"
                        ));
                        flow_allow = true;
                    } else {
                        result.messages.push(format!(
                            "clean: refused — owner {owner} could not be stopped by oxmgr; stop it manually or re-run with --allow-live-owner --yes"
                        ));
                        failed = true;
                        continue;
                    }
                }
            }
        }
        let owner_targets =
            select_targets(&flow_survivors, input.home, Some(owner.as_str()));
        if owner_targets.is_empty() {
            result.messages.push(format!(
                "clean: owner {owner} cleaned (0 survivor processes remain)"
            ));
            continue;
        }
        let flow_input = CleanFlowInput {
            home: input.home,
            scope_owner: Some(owner.as_str()),
            yes: true,
            force: input.force,
            allow_live_owner: flow_allow,
            owner_state: flow_state,
            survivors: flow_survivors,
        };
        let sub = run_clean_flow(flow_input, terminate, rescan);
        result.messages.extend(sub.messages);
        result.terminated.extend(sub.terminated);
        if sub.exit_code != 0 {
            failed = true;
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

fn push_section(lines: &mut Vec<String>, header: String, rows: impl IntoIterator<Item = String>) {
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

/// Read-only `residue list --all-owners`: current + every known foreign owner + warnings.
pub fn format_all_owners_list(
    survivors: &[SurvivorInfo],
    home: &str,
    probe: &dyn Fn(&str) -> OwnerState,
) -> Vec<String> {
    let grouped = group_survivors_by_owner(survivors, home);
    let mut lines = Vec::new();
    let current_state = probe(home);
    push_section(
        &mut lines,
        format!("CURRENT (owner={home} owner_state={})", current_state.as_str()),
        grouped.current.iter().map(|sv| survivor_row(sv, current_state.as_str(), "Current")),
    );
    for (owner, rows) in &grouped.foreign {
        let state = probe(owner);
        push_section(
            &mut lines,
            format!("OWNER {owner} (owner_state={}, processes={})", state.as_str(), rows.len()),
            rows.iter().map(|sv| survivor_row(sv, state.as_str(), "ForeignOwner")),
        );
    }
    if !grouped.malformed.is_empty() {
        push_section(
            &mut lines,
            "INVALID OWNER WARNING (not eligible for automatic clean)".to_string(),
            grouped.malformed.iter().map(|sv| survivor_row(sv, "invalid", "InvalidOwner")),
        );
    }
    push_section(
        &mut lines,
        "UNKNOWN OWNER WARNING (not eligible for default clean)".to_string(),
        grouped.unknown.iter().map(|sv| survivor_row(sv, "unknown", "UnknownOwner")),
    );
    lines
}
/// Unified failure hint (P5=A): shell-quoted directory, copy-pasteable.
pub fn residue_hint(prog: &str, dir: &Path) -> String {
    let quoted = path_safe::quote_shell_arg(&dir.to_string_lossy());
    format!(
        "hint: inspect with `{prog} residue list {quoted} [--all-owners]`; clean current-instance residue with `{prog} residue clean {quoted} --yes`; for all foreign owners use `--all-owners --yes`; for one stale instance use `--owner <OXMGR_HOME>`"
    )
}

#[cfg(test)]
mod signal_tests;
#[cfg(test)]
mod tests;
