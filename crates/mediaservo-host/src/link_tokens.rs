//! Host link capability token ACL planning, scanning, renewal and error classification.

use std::io::Write;
use std::path::{Path, PathBuf};

use ed25519_dalek::pkcs8::{DecodePrivateKey, EncodePublicKey};
use mediaservo_link::{
    CapabilityToken, Claims, Ed25519SigningKey, Ed25519VerifyingKey, LinkError, NodeAcl, Role,
    TokenFile,
};

/// Directed topic rewrite used by `token renew` (PLAN framebus-topic-namespace §1.5).
/// Side-aware and longest-prefix-first; anything not named here passes through untouched.
pub fn rewrite_topic_pattern(pattern: &str, publish: bool) -> Option<String> {
    let p = pattern;
    if p == "camera/v1/*" || p == "video/raw/v1/*" {
        return Some("video/raw/*".into());
    }
    if let Some(rest) = p.strip_prefix("camera/v1/") {
        return Some(format!("video/raw/{rest}"));
    }
    if let Some(rest) = p.strip_prefix("video/raw/v1/") {
        return Some(format!("video/raw/{rest}"));
    }
    if p == "video/*" {
        return Some(if publish { "video/proc/*".into() } else { "video/*".into() });
    }
    if let Some(rest) = p.strip_prefix("video/") {
        if p.starts_with("video/raw/") || p.starts_with("video/proc/") {
            return None;
        }
        return Some(if publish { format!("video/proc/{rest}") } else { format!("video/{rest}") });
    }
    if p == "camera/*" {
        return Some("video/raw/*".into());
    }
    if let Some(rest) = p.strip_prefix("camera/") {
        return Some(format!("video/raw/{rest}"));
    }
    if p == "telemetry/camera/*" {
        return Some("telemetry/video/*".into());
    }
    if let Some(rest) = p.strip_prefix("telemetry/camera/") {
        return Some(format!("telemetry/video/{rest}"));
    }
    None
}

/// A set of ACL changes `token renew` would make.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenewalPlan {
    pub publish_changed: bool,
    pub subscribe_changed: bool,
    pub wire_versions_changed: bool,
    pub publish_before: Vec<String>,
    pub publish_after: Vec<String>,
    pub subscribe_before: Vec<String>,
    pub subscribe_after: Vec<String>,
}

impl RenewalPlan {
    pub fn changed(&self) -> bool {
        self.publish_changed || self.subscribe_changed || self.wire_versions_changed
    }
}

/// `token renew` upgrades legacy capability sets to the mixed-consumer `[0, 1]` contract.
pub fn normalize_renew_wire_versions(versions: &[u8]) -> Vec<u8> {
    let mut out = versions.to_vec();
    for major in [0u8, 1u8] {
        if !out.contains(&major) {
            out.push(major);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn put_new_token(path: &Path, data: &[u8]) -> Result<(), String> {
    write_private_pem(path, data).map_err(|e| format!("{}: {e}", path.display()))
}

fn planned_acl(claims: &Claims) -> (NodeAcl, RenewalPlan, u64) {
    let mut acl = claims.acl.clone();
    let publish_before = acl.publish_allow.clone();
    let subscribe_before = acl.subscribe_allow.clone();
    let map = |patterns: &mut Vec<String>, publish: bool| -> bool {
        let mut changed = false;
        for p in patterns.iter_mut() {
            if let Some(next) = rewrite_topic_pattern(p, publish)
                && next != *p
            {
                *p = next;
                changed = true;
            }
        }
        changed
    };
    let mut legacy_changed = false;
    for patterns in [&mut acl.publish_allow, &mut acl.subscribe_allow] {
        for p in patterns.iter_mut() {
            if p == "stats/*" {
                *p = "telemetry/*".to_string();
                legacy_changed = true;
            }
        }
    }
    let pub_rewritten = map(&mut acl.publish_allow, true) || legacy_changed;
    let sub_rewritten = map(&mut acl.subscribe_allow, false);
    // Merge current role defaults only when this token is actually a legacy one (a directed
    // topic rewrite fired). Fresh `host init`/`token issue --all` tokens intentionally carry
    // narrower explicit topics (video/raw/<id> + v1) and must not be reported stale merely
    // because the role wildcard differs.
    let (publish_changed, subscribe_changed) = if pub_rewritten || sub_rewritten {
        let base = NodeAcl::for_role(acl.node_id.clone(), acl.role);
        let merge_into = |dst: &mut Vec<String>, src: &[String]| -> bool {
            let mut changed = false;
            for pat in src {
                if !dst.iter().any(|p| p == pat) {
                    dst.push(pat.clone());
                    changed = true;
                }
            }
            changed
        };
        let pub_merged = merge_into(&mut acl.publish_allow, &base.publish_allow);
        let sub_merged = merge_into(&mut acl.subscribe_allow, &base.subscribe_allow);
        (pub_rewritten || pub_merged, sub_rewritten || sub_merged)
    } else {
        (false, false)
    };
    let wire_versions_changed =
        normalize_renew_wire_versions(&claims.wire_versions) != claims.wire_versions;
    let plan = RenewalPlan {
        publish_changed,
        subscribe_changed,
        wire_versions_changed,
        publish_before,
        publish_after: acl.publish_allow.clone(),
        subscribe_before,
        subscribe_after: acl.subscribe_allow.clone(),
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let ttl = claims.exp.saturating_sub(now);
    (acl, plan, ttl)
}

/// Preview what `token renew` would change for a decoded token, plus its preserved TTL.
pub fn plan_token_renewal(claims: &Claims) -> (RenewalPlan, u64) {
    let (_, plan, ttl) = planned_acl(claims);
    (plan, ttl)
}

/// Write a credential file (private key / capability token) and set 0600 permissions.
pub fn write_private_pem(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    f.write_all(data)
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Capture => "capture",
        Role::Processor => "processor",
        Role::Pusher => "pusher",
        Role::Puller => "puller",
        Role::Recorder => "recorder",
        Role::Control => "control",
        Role::Perception => "perception",
        Role::Monitor => "monitor",
        Role::Logger => "logger",
        Role::Server => "server",
        _ => "unknown",
    }
}

/// One stale token and the renewal changes it needs.
#[derive(Debug, Clone)]
pub struct StaleToken {
    pub file: String,
    pub node_id: String,
    pub role: String,
    pub plan: RenewalPlan,
}

/// One token that failed decode/verify or expiry handling.
#[derive(Debug, Clone)]
pub struct InvalidToken {
    pub file: String,
    pub error: String,
}

/// Classification of the tokens currently on disk.
#[derive(Debug, Clone, Default)]
pub struct TokenScan {
    pub total: usize,
    pub fresh: usize,
    pub stale_referenced: Vec<StaleToken>,
    pub stale_unreferenced: Vec<StaleToken>,
    pub invalid_referenced: Vec<InvalidToken>,
    pub invalid_unreferenced: Vec<InvalidToken>,
}

impl TokenScan {
    pub fn has_referenced_issues(&self) -> bool {
        !self.stale_referenced.is_empty() || !self.invalid_referenced.is_empty()
    }
}

fn path_key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

fn list_token_files(link: &Path) -> Result<Vec<PathBuf>, String> {
    let rd = std::fs::read_dir(link).map_err(|e| format!("cannot read {}: {e}", link.display()))?;
    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "token").unwrap_or(false))
        .collect();
    files.sort();
    Ok(files)
}

/// Resolve the token files referenced by the current host roster.
pub fn roster_token_paths(dir: &Path) -> Result<Vec<String>, String> {
    let cfg_path = dir.join("etc").join("host.yaml");
    let cfg = std::fs::read_to_string(&cfg_path)
        .map_err(|e| format!("read {} failed: {e}", cfg_path.display()))?;
    Ok(crate::translate::to_oxfile_in_dir(&cfg, dir)?.tokens)
}

/// Scan `etc/link/*.token`; classify stale/invalid against the optional roster set.
/// `referenced = None` treats every token as unreferenced (inventory mode).
pub fn scan_link_tokens(dir: &Path, referenced: Option<&[String]>) -> Result<TokenScan, String> {
    let link = dir.join("etc").join("link");
    let files = match list_token_files(&link) {
        Ok(files) => files,
        Err(_) if !link.exists() => return Ok(TokenScan::default()),
        Err(e) => return Err(e),
    };
    let ref_keys: Option<std::collections::HashSet<PathBuf>> = referenced.map(|list| {
        list.iter().map(|s| path_key(Path::new(s))).collect::<std::collections::HashSet<_>>()
    });
    let mut scan = TokenScan::default();
    for path in files {
        scan.total += 1;
        let is_ref = ref_keys.as_ref().is_some_and(|keys| keys.contains(&path_key(&path)));
        let file = path.display().to_string();
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                let inv = InvalidToken { file, error: format!("read failed: {e}") };
                if is_ref {
                    scan.invalid_referenced.push(inv);
                } else {
                    scan.invalid_unreferenced.push(inv);
                }
                continue;
            }
        };
        let claims = match TokenFile::decode(&bytes).and_then(|(vk, token)| token.verify(&vk)) {
            Ok(c) => c,
            Err(e) => {
                let inv = InvalidToken { file, error: e.to_string() };
                if is_ref {
                    scan.invalid_referenced.push(inv);
                } else {
                    scan.invalid_unreferenced.push(inv);
                }
                continue;
            }
        };
        let (plan, ttl) = plan_token_renewal(&claims);
        if ttl == 0 {
            let inv =
                InvalidToken { file, error: "token has no remaining validity (expired)".into() };
            if is_ref {
                scan.invalid_referenced.push(inv);
            } else {
                scan.invalid_unreferenced.push(inv);
            }
            continue;
        }
        if plan.changed() {
            let stale = StaleToken {
                file,
                node_id: claims.node_id.clone(),
                role: role_name(claims.role).into(),
                plan,
            };
            if is_ref {
                scan.stale_referenced.push(stale);
            } else {
                scan.stale_unreferenced.push(stale);
            }
        } else {
            scan.fresh += 1;
        }
    }
    Ok(scan)
}

/// Result of a successful token renewal (backup created, all writes committed).
#[derive(Debug, Clone)]
pub struct RenewSummary {
    pub backup_dir: PathBuf,
    pub renamed: usize,
    pub unchanged: usize,
    pub failed: usize,
    pub lines: Vec<String>,
}

fn create_backup(link: &Path) -> Result<PathBuf, String> {
    let parent = link.parent().ok_or_else(|| format!("{} has no parent", link.display()))?;
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let mut backup = parent.join(format!("link.bak-{stamp}"));
    let mut n = 1usize;
    while backup.exists() {
        backup = parent.join(format!("link.bak-{stamp}-{n}"));
        n += 1;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut b = std::fs::DirBuilder::new();
        b.mode(0o700);
        b.create(&backup).map_err(|e| format!("create backup {} failed: {e}", backup.display()))?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir(&backup)
        .map_err(|e| format!("create backup {} failed: {e}", backup.display()))?;

    let mut srcs = list_token_files(link)?;
    let pem = link.join("signing.pem");
    if pem.exists() {
        srcs.push(pem);
    }
    for src in srcs {
        let name = src.file_name().unwrap_or_default();
        let dst = backup.join(name);
        let bytes = match std::fs::read(&src) {
            Ok(b) => b,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&backup);
                return Err(format!("backup read {} failed: {e}", src.display()));
            }
        };
        if let Err(e) = write_private_pem(&dst, &bytes) {
            let _ = std::fs::remove_dir_all(&backup);
            return Err(format!("backup write {} failed: {e}", dst.display()));
        }
    }
    Ok(backup)
}

fn restore_originals(originals: &[(PathBuf, Vec<u8>)]) -> Result<(), String> {
    let mut first_err = None;
    for (path, bytes) in originals {
        if let Err(e) = write_private_pem(path, bytes)
            && first_err.is_none()
        {
            first_err = Some(format!("{}: {e}", path.display()));
        }
    }
    match first_err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Renew selected tokens with an injectable writer (tests use a failing writer to verify rollback).
pub fn renew_link_tokens_with_writer<F>(
    dir: &Path,
    only_referenced: Option<&[String]>,
    mut writer: F,
) -> Result<RenewSummary, String>
where
    F: FnMut(&Path, &[u8]) -> Result<(), String>,
{
    let link = dir.join("etc").join("link");
    let pem_path = link.join("signing.pem");
    let pem = std::fs::read(&pem_path).map_err(|e| {
        format!("failed to read {}: {e} — run host init <dir> first", pem_path.display())
    })?;
    let dalek = ed25519_dalek::SigningKey::from_pkcs8_pem(&String::from_utf8_lossy(&pem))
        .map_err(|e| format!("{} is not a valid Ed25519 private key: {e}", pem_path.display()))?;
    let signing = Ed25519SigningKey::from_pem(&pem);
    let vk_pem = dalek
        .verifying_key()
        .to_public_key_pem(pkcs8::LineEnding::LF)
        .map_err(|e| format!("failed to export the verifying key: {e}"))?;
    let vk = Ed25519VerifyingKey::from_pem(vk_pem.as_bytes());

    let mut files = list_token_files(&link)?;
    if let Some(roster) = only_referenced {
        let keys: std::collections::HashSet<PathBuf> =
            roster.iter().map(|s| path_key(Path::new(s))).collect();
        files.retain(|p| keys.contains(&path_key(p)));
    }
    if files.is_empty() {
        return Err(format!("no matching *.token under {}", link.display()));
    }

    struct Prepared {
        path: PathBuf,
        name: String,
        new_bytes: Vec<u8>,
        role: String,
        node_id: String,
        changed: bool,
        publish_changed: bool,
        subscribe_changed: bool,
        wire_changed: bool,
    }
    let mut prepared: Vec<Prepared> = Vec::new();
    let mut originals: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for path in files {
        let old_bytes = std::fs::read(&path)
            .map_err(|e| format!("{}: {e} (no files modified)", path.display()))?;
        let claims = TokenFile::decode(&old_bytes)
            .and_then(|(vk_in, token)| token.verify(&vk_in))
            .map_err(|e| format!("{}: {e} (no files modified)", path.display()))?;
        let (acl_after, plan, ttl) = planned_acl(&claims);
        if ttl == 0 {
            return Err(format!(
                "{}: token is expired / has no remaining validity (no files modified)",
                path.display()
            ));
        }
        let wire = normalize_renew_wire_versions(&claims.wire_versions);
        let token = CapabilityToken::sign_with_wire_versions(&acl_after, ttl, &signing, wire)
            .map_err(|e| format!("{}: signing failed: {e} (no files modified)", path.display()))?;
        let new_bytes = TokenFile::encode(&token, &vk);
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        originals.push((path.clone(), old_bytes));
        prepared.push(Prepared {
            path,
            name,
            new_bytes,
            role: role_name(acl_after.role).into(),
            node_id: acl_after.node_id.as_str().to_string(),
            changed: plan.changed(),
            publish_changed: plan.publish_changed,
            subscribe_changed: plan.subscribe_changed,
            wire_changed: plan.wire_versions_changed,
        });
    }

    // Backup all token files + signing key before any write; backup failure leaves all token files untouched.
    let backup_dir = create_backup(&link)?;

    for item in &prepared {
        if let Err(e) = writer(&item.path, &item.new_bytes) {
            let rollback = restore_originals(&originals);
            let suffix = match rollback {
                Ok(()) => format!(
                    "all {} token file(s) restored from backup {}",
                    originals.len(),
                    backup_dir.display()
                ),
                Err(re) => format!(
                    "ROLLBACK FAILED ({re}); restore manually from backup {}",
                    backup_dir.display()
                ),
            };
            return Err(format!("write {} failed: {e}; {suffix}", item.path.display()));
        }
    }

    let mut lines = Vec::new();
    let mut renamed = 0usize;
    let mut unchanged = 0usize;
    for item in &prepared {
        if item.changed {
            renamed += 1;
            let mut what: Vec<&str> = Vec::new();
            if item.publish_changed {
                what.push("publish");
            }
            if item.subscribe_changed {
                what.push("subscribe");
            }
            if item.wire_changed {
                what.push("wire_versions");
            }
            lines.push(format!(
                "renewed {}: {}/{} — patterns rewritten to the current tree ({})",
                item.name,
                item.role,
                item.node_id,
                what.join("+")
            ));
        } else {
            unchanged += 1;
            lines
                .push(format!("renewed {}: {}/{} — unchanged", item.name, item.role, item.node_id));
        }
    }
    Ok(RenewSummary { backup_dir, renamed, unchanged, failed: 0, lines })
}

/// Renew selected tokens (production writer = 0600 atomic per-file write; rollback on write failure).
pub fn renew_link_tokens(
    dir: &Path,
    only_referenced: Option<&[String]>,
) -> Result<RenewSummary, String> {
    renew_link_tokens_with_writer(dir, only_referenced, put_new_token)
}

/// Classify a FrameBus link error: true = permanent (do not spin/retry), false = transient SystemInFlux.
pub fn is_fatal_link_open_error(err: &LinkError) -> bool {
    match err {
        LinkError::AclDenied { .. } | LinkError::TopicConflict { .. } | LinkError::Token(_) => true,
        LinkError::Bus(msg) => !msg.contains("SystemInFlux"),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::rewrite_topic_pattern as rewrite;
    use super::*;

    #[test]
    fn raw_frames_move_to_the_raw_stage() {
        assert_eq!(rewrite("camera/*", true).unwrap(), "video/raw/*");
        assert_eq!(rewrite("camera/cam0", true).unwrap(), "video/raw/cam0");
        assert_eq!(rewrite("camera/cam0", false).unwrap(), "video/raw/cam0");
    }

    #[test]
    fn legacy_dialect_patterns_collapse_to_canonical_raw() {
        assert_eq!(rewrite("camera/v1/cam0", true).unwrap(), "video/raw/cam0");
        assert_eq!(rewrite("camera/v1/*", true).unwrap(), "video/raw/*");
        assert_eq!(rewrite("video/raw/v1/cam0", true).unwrap(), "video/raw/cam0");
        assert_eq!(rewrite("video/raw/v1/*", false).unwrap(), "video/raw/*");
    }

    #[test]
    fn publisher_and_subscriber_disagree_on_video() {
        assert_eq!(rewrite("video/*", true).unwrap(), "video/proc/*");
        assert_eq!(rewrite("video/*", false).unwrap(), "video/*");
        assert_eq!(rewrite("video/stitched", true).unwrap(), "video/proc/stitched");
        assert_eq!(rewrite("video/stitched", false).unwrap(), "video/stitched");
    }

    #[test]
    fn non_pixel_patterns_pass_through_untouched() {
        for p in
            ["diag/log/*", "telemetry/*", "control/cmd", "status/*", "perception/*", "vision/*"]
        {
            assert_eq!(rewrite(p, true), None, "{p} must not be rewritten (publish)");
            assert_eq!(rewrite(p, false), None, "{p} must not be rewritten (subscribe)");
        }
    }

    #[test]
    fn already_migrated_patterns_are_idempotent() {
        assert_eq!(rewrite("video/raw/*", true), None);
        assert_eq!(rewrite("video/proc/*", true), None);
        assert_eq!(rewrite("video/raw/cam0", false), None);
    }

    #[test]
    fn acl_denied_is_fatal_system_in_flux_is_transient() {
        let acl_denied = LinkError::AclDenied {
            topic: "video/raw/cam0".into(),
            role: "pusher".into(),
            allowed: vec!["camera/cam0".into()],
            live: None,
        };
        assert!(is_fatal_link_open_error(&acl_denied));
        assert!(!is_fatal_link_open_error(&LinkError::Bus("SystemInFlux".into())));
        assert!(is_fatal_link_open_error(&LinkError::Bus("IncompatibleTypes".into())));
        assert!(is_fatal_link_open_error(&LinkError::VersionMismatch {
            topic: "video/raw/cam0".into(),
            required: 1,
            available: vec![0],
            schema: "video.msf1.packed".into(),
        }));
        assert!(is_fatal_link_open_error(&LinkError::MissingAttributes {
            topic: "video/raw/cam0".into(),
            missing: vec!["wire.major".into()],
        }));
    }
}
