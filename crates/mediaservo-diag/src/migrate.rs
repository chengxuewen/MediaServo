//! Shared main-config / legacy `diag.runtime.yaml` migration helper
//! (host-config-unification ruling 3=A). Host and server CLIs both call this
//! module so the dry-run / conflict / backup / atomic-write matrix has one
//! implementation.
//!
//! Matrix:
//! - only legacy exists (main has no `diag.runtime`): dry-run prints the field
//!   diff; `--yes` merges into main and renames legacy to `.legacy.<ts>`
//! - only main has `diag.runtime`: no-op ("no migration needed")
//! - both equal: dry-run reports identical; `--yes` backs up main and renames
//!   legacy to `.legacy.<ts>`
//! - both differ: conflict table; default (dry-run or `--yes`) refuses
//!   non-zero; `--prefer-main` / `--prefer-legacy` select the winner
//! - validation failure of either source (or the merged temp): refuse, write
//!   nothing, keep originals unchanged
//!
//! Merging reserializes the main YAML value tree, so comments/formatting are
//! not preserved in the new main file; the backup keeps the original bytes
//! and the success message states this explicitly.
//!
//! Message lines are returned to the caller (`MigrateReport`) so host/server
//! CLIs print them verbatim and tests can assert content without capturing
//! stdout.

use std::path::{Path, PathBuf};

use crate::config::{DiagRuntimeConfig, extract_diag_runtime_opt};

mod cli;
pub use cli::{MigrateCliParsed, parse_migrate_cli_args, timestamp_now};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigratePrefer {
    Main,
    Legacy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrateReport {
    pub messages: Vec<String>,
    pub exit_code: i32,
    pub changed: bool,
}

impl MigrateReport {
    fn ok(messages: Vec<String>, changed: bool) -> Self {
        Self { messages, exit_code: 0, changed }
    }
    fn fail(messages: Vec<String>) -> Self {
        Self { messages, exit_code: 1, changed: false }
    }
}

fn unique_path(base: PathBuf) -> PathBuf {
    if !base.exists() {
        return base;
    }
    let base_str = base.to_string_lossy().into_owned();
    let mut n = 1u32;
    loop {
        let candidate = PathBuf::from(format!("{base_str}-{n}"));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

fn backup_path(main_path: &Path, ts: &str) -> PathBuf {
    let name = main_path.file_name().and_then(|s| s.to_str()).unwrap_or("config.yaml");
    unique_path(main_path.with_file_name(format!("{name}.bak-{ts}")))
}

fn legacy_archive_path(legacy_path: &Path, ts: &str) -> PathBuf {
    let name = legacy_path.file_name().and_then(|s| s.to_str()).unwrap_or("diag.runtime.yaml");
    unique_path(legacy_path.with_file_name(format!("{name}.legacy.{ts}")))
}

fn parse_legacy(raw: &str, legacy_path: &Path) -> Result<DiagRuntimeConfig, String> {
    let cfg: DiagRuntimeConfig = serde_yaml::from_str(raw)
        .map_err(|e| format!("{}: invalid legacy runtime: {e}", legacy_path.display()))?;
    cfg.validate().map_err(|e| format!("{}: invalid legacy runtime: {e}", legacy_path.display()))?;
    Ok(cfg)
}

fn diff_lines(main: Option<&DiagRuntimeConfig>, legacy: &DiagRuntimeConfig) -> Vec<String> {
    let legacy_val = serde_yaml::to_value(legacy).unwrap_or(serde_yaml::Value::Null);
    let main_val = main.and_then(|c| serde_yaml::to_value(c).ok());
    let mut out = Vec::new();
    if let Some(map) = legacy_val.as_mapping() {
        for (k, lv) in map {
            let key = k.as_str().unwrap_or_default();
            let lv_s = lv.as_str().map(str::to_string).unwrap_or_else(|| format!("{lv:?}"));
            match main_val.as_ref().and_then(|mv| mv.as_mapping()).and_then(|m| m.get(k)) {
                Some(mv) => {
                    if mv != lv {
                        let mv_s =
                            mv.as_str().map(str::to_string).unwrap_or_else(|| format!("{mv:?}"));
                        out.push(format!("  {key}: main={mv_s} legacy={lv_s}"));
                    }
                }
                None => out.push(format!("  {key}: main=- legacy={lv_s}")),
            }
        }
    }
    out
}

fn all_fields_lines(legacy: &DiagRuntimeConfig) -> Vec<String> {
    let val = serde_yaml::to_value(legacy).unwrap_or(serde_yaml::Value::Null);
    let mut out = Vec::new();
    if let Some(map) = val.as_mapping() {
        for (k, v) in map {
            let key = k.as_str().unwrap_or_default();
            let vs = v.as_str().map(str::to_string).unwrap_or_else(|| format!("{v:?}"));
            out.push(format!("  {key}: {vs}"));
        }
    }
    out
}

fn merged_main_doc(
    main_doc: &serde_yaml::Value,
    runtime: &DiagRuntimeConfig,
) -> Result<serde_yaml::Value, String> {
    let runtime_value = serde_yaml::to_value(runtime)
        .map_err(|e| format!("serialize legacy runtime: {e}"))?;
    let mut doc = match main_doc {
        serde_yaml::Value::Mapping(m) => serde_yaml::Value::Mapping(m.clone()),
        serde_yaml::Value::Null => serde_yaml::Value::Mapping(serde_yaml::Mapping::new()),
        _ => return Err("main config root must be a YAML mapping".to_string()),
    };
    let key = serde_yaml::Value::String("diag".to_string());
    let root = doc.as_mapping_mut().ok_or("main config root must be a YAML mapping")?;
    match root.get_mut(&key) {
        Some(diag) if diag.is_mapping() => {
            let dmap = diag.as_mapping_mut().ok_or("diag must be a mapping")?;
            dmap.insert(serde_yaml::Value::String("runtime".to_string()), runtime_value);
        }
        Some(diag) if diag.is_null() => {
            let mut dmap = serde_yaml::Mapping::new();
            dmap.insert(serde_yaml::Value::String("runtime".to_string()), runtime_value);
            *diag = serde_yaml::Value::Mapping(dmap);
        }
        Some(_) => return Err("main config `diag` must be a mapping".to_string()),
        None => {
            let mut dmap = serde_yaml::Mapping::new();
            dmap.insert(serde_yaml::Value::String("runtime".to_string()), runtime_value);
            root.insert(key, serde_yaml::Value::Mapping(dmap));
        }
    }
    Ok(doc)
}

fn archive_only(
    main_path: &Path,
    legacy_path: &Path,
    ts: &str,
    validate_main: &dyn Fn(&str) -> Result<(), String>,
) -> Result<(PathBuf, PathBuf), String> {
    let main_raw = std::fs::read_to_string(main_path)
        .map_err(|e| format!("read {}: {e}", main_path.display()))?;
    validate_main(&main_raw)?;
    let backup = backup_path(main_path, ts);
    std::fs::copy(main_path, &backup)
        .map_err(|e| format!("backup {} -> {}: {e}", main_path.display(), backup.display()))?;
    let archive = legacy_archive_path(legacy_path, ts);
    if let Err(e) = std::fs::rename(legacy_path, &archive) {
        return Err(format!(
            "rename {} -> {}: {e} (main untouched; backup {})",
            legacy_path.display(),
            archive.display(),
            backup.display()
        ));
    }
    Ok((backup, archive))
}

fn merge_and_archive(
    main_path: &Path,
    legacy_path: &Path,
    main_doc: &serde_yaml::Value,
    runtime: &DiagRuntimeConfig,
    ts: &str,
    validate_main: &dyn Fn(&str) -> Result<(), String>,
) -> Result<(PathBuf, PathBuf), String> {
    let merged = merged_main_doc(main_doc, runtime)?;
    let merged_text =
        serde_yaml::to_string(&merged).map_err(|e| format!("serialize merged config: {e}"))?;
    // Validate the merged text before touching any file: static schema + the
    // merged runtime must be extracted back to the chosen value.
    validate_main(&merged_text)?;
    let back: serde_yaml::Value =
        serde_yaml::from_str(&merged_text).map_err(|e| format!("merged re-parse: {e}"))?;
    let back_rt = extract_diag_runtime_opt(&back)?.ok_or("merged config lost diag.runtime")?;
    if &back_rt != runtime {
        return Err("merged config diag.runtime round-trip mismatch".to_string());
    }
    let tmp = main_path.with_extension(format!("tmp-migrate-{}", std::process::id()));
    std::fs::write(&tmp, &merged_text)
        .map_err(|e| format!("write temp {}: {e}", tmp.display()))?;
    // Validate the temp file content on disk too.
    let tmp_raw = std::fs::read_to_string(&tmp).map_err(|e| format!("read temp: {e}"));
    if let Err(e) = tmp_raw.and_then(|raw| validate_main(&raw)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("temp validation failed: {e}"));
    }
    let backup = backup_path(main_path, ts);
    if let Err(e) = std::fs::copy(main_path, &backup) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("backup {} -> {}: {e}", main_path.display(), backup.display()));
    }
    if let Err(e) = std::fs::rename(&tmp, main_path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("replace {}: {e}", main_path.display()));
    }
    let archive = legacy_archive_path(legacy_path, ts);
    if let Err(e) = std::fs::rename(legacy_path, &archive) {
        // Roll main back from the backup so originals stay unchanged.
        let _ = std::fs::copy(&backup, main_path);
        return Err(format!(
            "rename {} -> {}: {e} (main restored from backup {})",
            legacy_path.display(),
            archive.display(),
            backup.display()
        ));
    }
    Ok((backup, archive))
}

struct Sources {
    main_doc: serde_yaml::Value,
    main_rt: Option<DiagRuntimeConfig>,
    legacy_rt: Option<DiagRuntimeConfig>,
}

struct MigrateCtx<'a> {
    main_path: &'a Path,
    legacy_path: &'a Path,
    yes: bool,
    prefer: Option<MigratePrefer>,
    ts: &'a str,
    validate_main: &'a dyn Fn(&str) -> Result<(), String>,
}

fn io_failure(path: &Path, err: &std::io::Error, is_main: bool) -> MigrateReport {
    let msg = if is_main {
        format!("migrate: cannot read main config {}: {err}", path.display())
    } else {
        format!("migrate: cannot read {}: {err}", path.display())
    };
    MigrateReport::fail(vec![msg])
}

fn load_sources(ctx: &MigrateCtx<'_>) -> Result<Sources, MigrateReport> {
    let main_raw = std::fs::read_to_string(ctx.main_path)
        .map_err(|e| io_failure(ctx.main_path, &e, true))?;
    let main_doc: serde_yaml::Value = serde_yaml::from_str(&main_raw).map_err(|e| {
        MigrateReport::fail(vec![format!(
            "migrate: {} invalid YAML: {e}",
            ctx.main_path.display()
        )])
    })?;
    (ctx.validate_main)(&main_raw).map_err(|e| {
        MigrateReport::fail(vec![format!(
            "migrate: {} validation failed: {e}",
            ctx.main_path.display()
        )])
    })?;
    let main_rt = extract_diag_runtime_opt(&main_doc).map_err(|e| {
        MigrateReport::fail(vec![format!(
            "migrate: {} diag.runtime invalid: {e}",
            ctx.main_path.display()
        )])
    })?;
    let legacy_rt = if ctx.legacy_path.exists() {
        let raw = std::fs::read_to_string(ctx.legacy_path)
            .map_err(|e| io_failure(ctx.legacy_path, &e, false))?;
        Some(
            parse_legacy(&raw, ctx.legacy_path)
                .map_err(|e| MigrateReport::fail(vec![format!("migrate: {e}")]))?,
        )
    } else {
        None
    };
    Ok(Sources { main_doc, main_rt, legacy_rt })
}

fn finish_archive(
    ctx: &MigrateCtx<'_>,
    mut msgs: Vec<String>,
    success_note: &str,
) -> MigrateReport {
    match archive_only(ctx.main_path, ctx.legacy_path, ctx.ts, ctx.validate_main) {
        Ok((backup, archive)) => {
            msgs.push(format!("migrate: backed up main config -> {}", backup.display()));
            msgs.push(format!("{success_note} -> {}", archive.display()));
            msgs.push("migrate: done".to_string());
            MigrateReport::ok(msgs, true)
        }
        Err(e) => {
            msgs.push(format!("migrate: {e} (originals unchanged)"));
            MigrateReport::fail(msgs)
        }
    }
}

fn finish_merge(
    ctx: &MigrateCtx<'_>,
    mut msgs: Vec<String>,
    main_doc: &serde_yaml::Value,
    legacy: &DiagRuntimeConfig,
    success_note: &str,
) -> MigrateReport {
    let result = merge_and_archive(
        ctx.main_path,
        ctx.legacy_path,
        main_doc,
        legacy,
        ctx.ts,
        ctx.validate_main,
    );
    match result {
        Ok((backup, archive)) => {
            msgs.push(format!("migrate: backed up main config -> {}", backup.display()));
            msgs.push(
                "migrate: note — main config was reserialized; original comments/formatting are preserved in the backup"
                    .to_string(),
            );
            msgs.push(format!("{success_note} -> {}", archive.display()));
            msgs.push("migrate: done".to_string());
            MigrateReport::ok(msgs, true)
        }
        Err(e) => {
            msgs.push(format!("migrate: {e} (originals unchanged)"));
            MigrateReport::fail(msgs)
        }
    }
}

fn handle_identical(ctx: &MigrateCtx<'_>) -> MigrateReport {
    if !ctx.yes {
        return MigrateReport::ok(
            vec![format!(
                "migrate: main and legacy diag.runtime are identical; --yes will back up {} and rename {} to .legacy.{}",
                ctx.main_path.display(),
                ctx.legacy_path.display(),
                ctx.ts
            )],
            false,
        );
    }
    finish_archive(ctx, Vec::new(), "migrate: archived legacy runtime")
}

fn handle_conflict(
    ctx: &MigrateCtx<'_>,
    main_doc: &serde_yaml::Value,
    main_rt: &DiagRuntimeConfig,
    legacy_rt: &DiagRuntimeConfig,
) -> MigrateReport {
    let mut msgs = vec![format!(
        "migrate: conflict between {} diag.runtime and {}",
        ctx.main_path.display(),
        ctx.legacy_path.display()
    )];
    msgs.extend(diff_lines(Some(main_rt), legacy_rt));
    match ctx.prefer {
        None => {
            msgs.push(
                "migrate: refused — resolve with --prefer-main or --prefer-legacy".to_string(),
            );
            MigrateReport::fail(msgs)
        }
        Some(MigratePrefer::Main) if !ctx.yes => {
            msgs.push(format!(
                "migrate: would keep main diag.runtime and rename legacy to .legacy.{}; pass --yes to apply",
                ctx.ts
            ));
            MigrateReport::ok(msgs, false)
        }
        Some(MigratePrefer::Main) => finish_archive(
            ctx,
            msgs,
            "migrate: kept main diag.runtime; archived legacy runtime",
        ),
        Some(MigratePrefer::Legacy) if !ctx.yes => {
            msgs.push(format!(
                "migrate: would replace main diag.runtime with legacy values and rename legacy to .legacy.{}; pass --yes to apply",
                ctx.ts
            ));
            MigrateReport::ok(msgs, false)
        }
        Some(MigratePrefer::Legacy) => finish_merge(
            ctx,
            msgs,
            main_doc,
            legacy_rt,
            "migrate: merged legacy diag.runtime into main; archived legacy",
        ),
    }
}

fn handle_legacy_only(
    ctx: &MigrateCtx<'_>,
    main_doc: &serde_yaml::Value,
    legacy_rt: &DiagRuntimeConfig,
) -> MigrateReport {
    let mut msgs = vec![format!(
        "migrate: {} has no diag.runtime; legacy {} will be merged",
        ctx.main_path.display(),
        ctx.legacy_path.display()
    )];
    msgs.extend(all_fields_lines(legacy_rt));
    if !ctx.yes {
        msgs.push(format!(
            "migrate: dry-run — pass --yes to merge into main (backup + legacy rename to .legacy.{})",
            ctx.ts
        ));
        return MigrateReport::ok(msgs, false);
    }
    finish_merge(
        ctx,
        msgs,
        main_doc,
        legacy_rt,
        "migrate: merged legacy diag.runtime into main; archived legacy",
    )
}

/// Run the migration matrix. `validate_main` is the caller's static schema
/// validator (host: translate::validate; server: config_loader + diag
/// validate); YAML parse and runtime validation are done here.
pub fn migrate_config(
    main_path: &Path,
    legacy_path: &Path,
    yes: bool,
    prefer: Option<MigratePrefer>,
    ts: &str,
    validate_main: &dyn Fn(&str) -> Result<(), String>,
) -> MigrateReport {
    let ctx = MigrateCtx { main_path, legacy_path, yes, prefer, ts, validate_main };
    let sources = match load_sources(&ctx) {
        Ok(sources) => sources,
        Err(report) => return report,
    };
    match (sources.main_rt, sources.legacy_rt) {
        (Some(_), None) => MigrateReport::ok(
            vec![format!(
                "migrate: no migration needed — {} already has diag.runtime",
                ctx.main_path.display()
            )],
            false,
        ),
        (None, None) => MigrateReport::ok(
            vec![format!(
                "migrate: no migration needed — {} has no diag.runtime and {} is absent",
                ctx.main_path.display(),
                ctx.legacy_path.display()
            )],
            false,
        ),
        (Some(m), Some(l)) if m == l => handle_identical(&ctx),
        (Some(m), Some(l)) => handle_conflict(&ctx, &sources.main_doc, &m, &l),
        (None, Some(l)) => handle_legacy_only(&ctx, &sources.main_doc, &l),
    }
}

#[cfg(test)]
mod tests;
