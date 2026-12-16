//! Shared path-safety + artifact catalog (Phase S ruling 17 / R3=A).
//!
//! One place decides which names in `out_dir` are diagnosable artifacts
//! (sealed slices + complete bundles), resolves an opaque item id by catalog
//! enumeration (never path concatenation), and validates control files
//! (regular, owner == current uid, no symlink, fd attributes re-checked).

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Bundle directory prefix (`<out_dir>/bundle-<ts>`).
pub const BUNDLE_PREFIX: &str = "bundle-";
/// Completion marker inside a sealed bundle directory.
pub const BUNDLE_COMPLETE_MARKER: &str = ".complete";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactKind {
    Slice,
    Bundle,
}

impl ArtifactKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Slice => "slice",
            Self::Bundle => "bundle",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactEntry {
    pub id: String,
    pub name: String,
    pub kind: ArtifactKind,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub mtime_ms: u64,
    pub locked: bool,
}

/// Reject anything that is not a single opaque catalog id: no separators,
/// no traversal or absolute path, no NUL/control chars, bounded length.
pub fn validate_artifact_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 255 {
        return Err("artifact id must be 1..=255 bytes".into());
    }
    if id == "." || id == ".." || id.contains("..") {
        return Err("artifact id must not contain path traversal".into());
    }
    if Path::new(id).is_absolute() || id.contains('/') || id.contains('\\') {
        return Err("artifact id must not be an absolute path or contain separators".into());
    }
    if id.chars().any(|c| c == '\0' || c.is_control()) {
        return Err("artifact id contains control characters".into());
    }
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        return Err("artifact id contains unsupported characters".into());
    }
    Ok(())
}

#[cfg(unix)]
fn metadata_owner(meta: &std::fs::Metadata) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    Some(meta.uid())
}

#[cfg(not(unix))]
fn metadata_owner(_meta: &std::fs::Metadata) -> Option<u32> {
    None
}

#[cfg(unix)]
fn current_euid() -> Option<u32> {
    // SAFETY: geteuid has no preconditions and no side effects.
    Some(unsafe { libc::geteuid() })
}

#[cfg(not(unix))]
fn current_euid() -> Option<u32> {
    None
}

/// Is `path` a regular file owned by the current effective uid (and not a
/// symlink)? Uses lstat semantics (`symlink_metadata`).
pub fn is_owned_regular_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_file() || meta.file_type().is_symlink() {
        return false;
    }
    match (metadata_owner(&meta), current_euid()) {
        (Some(owner), Some(uid)) => owner == uid,
        _ => true,
    }
}

/// Remove leftover in-progress slice temps (`*.mcap.tmp`) from a crashed or
/// restarted process. Only owned regular files are removed; symlinks, foreign
/// owners, and unrelated files are left untouched.
pub fn cleanup_stale_slice_temps(out_dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(out_dir) else { return 0 };
    let mut removed = 0;
    for entry in rd.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".mcap.tmp")
            && is_owned_regular_file(&path)
            && std::fs::remove_file(&path).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn is_owned_dir(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_dir() || meta.file_type().is_symlink() {
        return false;
    }
    match (metadata_owner(&meta), current_euid()) {
        (Some(owner), Some(uid)) => owner == uid,
        _ => true,
    }
}

/// Open an artifact file with symlink refusal + post-open fd metadata check
/// (TOCTOU hardening: path metadata and opened fd must be the same inode).
pub fn open_artifact_file_checked(path: &Path) -> Result<File, String> {
    let pre = std::fs::symlink_metadata(path).map_err(|e| format!("stat: {e}"))?;
    if pre.file_type().is_symlink() || !pre.file_type().is_file() {
        return Err("artifact is not a regular file".into());
    }
    if let (Some(owner), Some(uid)) = (metadata_owner(&pre), current_euid())
        && owner != uid
    {
        return Err("artifact owner mismatch".into());
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let file = opts.open(path).map_err(|e| format!("open: {e}"))?;
    let fd_meta = file.metadata().map_err(|e| format!("fd stat: {e}"))?;
    if !fd_meta.is_file() {
        return Err("opened artifact is not a regular file".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if pre.dev() != fd_meta.dev() || pre.ino() != fd_meta.ino() {
            return Err("artifact changed between stat and open".into());
        }
        if let Some(uid) = current_euid()
            && fd_meta.uid() != uid
        {
            return Err("opened artifact owner mismatch".into());
        }
    }
    Ok(file)
}

/// Read a control file (`trigger`, `capture-window`) after validating it is a
/// regular non-symlink file owned by the current uid. `require_private`
/// additionally enforces no group/other permission bits (0600 contract).
pub fn read_control_file(path: &Path, require_private: bool) -> Result<String, String> {
    let pre = std::fs::symlink_metadata(path).map_err(|e| format!("stat: {e}"))?;
    if pre.file_type().is_symlink() || !pre.file_type().is_file() {
        return Err("control file is not a regular file (symlink/dir rejected)".into());
    }
    if let (Some(owner), Some(uid)) = (metadata_owner(&pre), current_euid())
        && owner != uid
    {
        return Err("control file owner mismatch".into());
    }
    #[cfg(unix)]
    if require_private {
        use std::os::unix::fs::PermissionsExt;
        if pre.permissions().mode() & 0o077 != 0 {
            return Err("control file must be 0600 (group/other bits set)".into());
        }
    }
    let mut file = open_artifact_file_checked(path)?;
    let mut s = String::new();
    use std::io::Read;
    file.read_to_string(&mut s).map_err(|e| format!("read: {e}"))?;
    Ok(s)
}

/// Remove a consumed control file (ignoring already-gone).
pub fn consume_control_file(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("remove control file: {e}")),
    }
}

/// A bundle directory is complete/sealed only if it is a real directory (not
/// a symlink) owned by the current uid and carries the completion marker.
pub fn is_sealed_bundle(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !name.starts_with(BUNDLE_PREFIX) || !is_owned_dir(path) {
        return false;
    }
    is_owned_regular_file(&path.join(BUNDLE_COMPLETE_MARKER))
}

fn mtime_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn dir_size(path: &Path) -> Option<u64> {
    let mut total = 0u64;
    for entry in std::fs::read_dir(path).ok()?.flatten() {
        let p = entry.path();
        let meta = std::fs::symlink_metadata(&p).ok()?;
        if meta.file_type().is_symlink() {
            return None;
        }
        if meta.is_dir() {
            total += dir_size(&p)?;
        } else if meta.is_file() {
            total += meta.len();
        }
    }
    Some(total)
}

/// Enumerate downloadable artifacts in `out_dir`: sealed `.mcap` slices
/// (lock sidecar marks `locked`) and complete `bundle-*` directories.
/// `.mcap.tmp`, control files, symlinks and foreign-owned entries are excluded.
pub fn enumerate_artifacts(out_dir: &Path) -> Result<Vec<ArtifactEntry>, String> {
    let rd = std::fs::read_dir(out_dir).map_err(|e| format!("read {}: {e}", out_dir.display()))?;
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        if name.ends_with(".mcap") && !name.contains(".tmp") {
            if validate_artifact_id(&name).is_err() || !is_owned_regular_file(&path) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            let locked = crate::warden::is_locked(&path)
                && is_owned_regular_file(&crate::warden::lock_path(&path));
            out.push(ArtifactEntry {
                id: name.clone(),
                name,
                kind: ArtifactKind::Slice,
                path,
                size_bytes: meta.len(),
                mtime_ms: mtime_ms(&meta),
                locked,
            });
        } else if name.starts_with(BUNDLE_PREFIX) && is_sealed_bundle(&path) {
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            let Some(size_bytes) = dir_size(&path) else { continue };
            out.push(ArtifactEntry {
                id: name.clone(),
                name,
                kind: ArtifactKind::Bundle,
                path,
                size_bytes,
                mtime_ms: mtime_ms(&meta),
                locked: false,
            });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// Resolve an opaque item id strictly by enumerating the artifact catalog
/// (no path joins, no traversal, no symlinks).
pub fn resolve_artifact(out_dir: &Path, id: &str) -> Result<ArtifactEntry, String> {
    validate_artifact_id(id)?;
    let items = enumerate_artifacts(out_dir)?;
    items
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("artifact id not found in catalog: {id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn id_validation_rejects_paths_traversal_and_nul() {
        for good in ["20200101-120000-000001.mcap", "bundle-123", "a_b-c.d"] {
            assert!(validate_artifact_id(good).is_ok(), "{good}");
        }
        for bad in ["", ".", "..", "../x", "/etc/passwd", "a/b", "a\\b", "x\0y", "x\n"] {
            assert!(validate_artifact_id(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn catalog_lists_sealed_slices_and_bundles_only() {
        let d = tmp();
        let root = d.path();
        std::fs::write(root.join("a.mcap"), b"abc").unwrap();
        std::fs::write(root.join("b.mcap.tmp"), b"tmp").unwrap();
        std::fs::write(root.join("trigger"), b"x").unwrap();
        std::fs::write(crate::warden::lock_path(&root.join("a.mcap")), b"locked_at=1").unwrap();
        let bundle = root.join("bundle-1");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::write(bundle.join("m.mcap"), b"12345").unwrap();
        // incomplete bundle (no marker) must not be listed
        assert!(!is_sealed_bundle(&bundle));
        std::fs::write(bundle.join(BUNDLE_COMPLETE_MARKER), b"ok").unwrap();
        let items = enumerate_artifacts(root).unwrap();
        assert_eq!(items.len(), 2);
        let a = items.iter().find(|e| e.id == "a.mcap").unwrap();
        assert_eq!(a.kind, ArtifactKind::Slice);
        assert!(a.locked);
        let b = items.iter().find(|e| e.id == "bundle-1").unwrap();
        assert_eq!(b.kind, ArtifactKind::Bundle);
        assert_eq!(b.size_bytes, 5 + 2);
        // opaques lookup: paths/traversal rejected
        assert!(resolve_artifact(root, "../a.mcap").is_err());
        assert!(resolve_artifact(root, "b.mcap.tmp").is_err());
        assert!(resolve_artifact(root, "trigger").is_err());
        assert_eq!(resolve_artifact(root, "a.mcap").unwrap().id, "a.mcap");
    }

    #[test]
    fn control_file_validation_rejects_symlink_and_bad_mode() {
        let d = tmp();
        let p = d.path().join("trigger");
        std::fs::write(&p, "note").unwrap();
        assert_eq!(read_control_file(&p, false).unwrap(), "note");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert!(read_control_file(&p, true).is_err());
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
            assert!(read_control_file(&p, true).unwrap() == "note");
            let link = d.path().join("link");
            std::os::unix::fs::symlink(&p, &link).unwrap();
            assert!(read_control_file(&link, false).is_err());
        }
    }

    #[test]
    fn cleanup_stale_slice_temps_removes_only_owned_regular_temps() {
        let d = tmp();
        let root = d.path();
        std::fs::write(root.join("keep.mcap"), b"sealed").unwrap();
        std::fs::write(root.join("stale.mcap.tmp"), b"partial").unwrap();
        std::fs::write(root.join("unrelated.tmp"), b"keep").unwrap();
        #[cfg(unix)]
        let link = root.join("link.mcap.tmp");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("keep.mcap"), &link).unwrap();
        }
        assert_eq!(cleanup_stale_slice_temps(root), 1);
        assert!(!root.join("stale.mcap.tmp").exists());
        assert!(root.join("keep.mcap").exists());
        assert!(root.join("unrelated.tmp").exists());
        #[cfg(unix)]
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(cleanup_stale_slice_temps(&root.join("missing")), 0);
    }
}
