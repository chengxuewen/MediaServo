//! Single source for per-instance FrameBus namespace + safe scoped residue cleanup.
//!
//! Production hardening (host-upgrade-safety): every instance gets its own iceoryx2
//! root (`<instance>/run/iox2`) and prefix (`iox_<12 hex sha256(instance)>_`). Oxfile
//! rendering, config-core dead-node cleanup and start conflict checks consume the same
//! derivation so they cannot drift. Cleanup never reads env-overridable paths and never
//! shells out / globs — deletion is bounded to the canonical instance root and exact
//! prefix regular files in `/dev/shm`.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub struct InstanceBusNs {
    pub canonical_dir: PathBuf,
    pub root: PathBuf,
    pub prefix: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ResidueClear {
    pub root_removed: bool,
    pub shm_removed: usize,
    pub warnings: Vec<String>,
}

fn absolute_or_canonical(dir: &Path) -> PathBuf {
    dir.canonicalize()
        .or_else(|_| std::path::absolute(dir))
        .unwrap_or_else(|_| dir.to_path_buf())
}

/// Pure instance namespace derivation. Canonicalizes an existing dir (stable from any cwd);
/// non-existent paths fall back to absolute-path form for rendering/tests.
pub fn instance_bus_ns(dir: &Path) -> InstanceBusNs {
    let canonical_dir = absolute_or_canonical(dir);
    let mut hasher = Sha256::new();
    hasher.update(canonical_dir.to_string_lossy().as_bytes());
    let hex = format!("{:x}", hasher.finalize());
    let prefix = format!("iox_{}_", &hex[..12]);
    let root = canonical_dir.join("run").join("iox2");
    InstanceBusNs { canonical_dir, root, prefix }
}

/// Prefix charset guard (dry: [a-z0-9_]+ and fixed generated shape).
pub fn is_valid_prefix(prefix: &str) -> bool {
    prefix.len() >= 8
        && prefix.len() <= 64
        && prefix.starts_with("iox_")
        && prefix.ends_with('_')
        && prefix.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Remove only the canonical instance root, refusing symlink/non-dir escapes.
pub fn remove_instance_root(canonical_dir: &Path) -> Result<(bool, Vec<String>), String> {
    let run_dir = canonical_dir.join("run");
    if let Ok(meta) = std::fs::symlink_metadata(&run_dir)
        && meta.file_type().is_symlink()
    {
        return Ok((false, vec![format!("refusing symlink parent {}", run_dir.display())]));
    }
    let root = run_dir.join("iox2");
    let meta = match std::fs::symlink_metadata(&root) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((false, Vec::new())),
        Err(e) => return Err(format!("stat {} failed: {e}", root.display())),
    };
    if meta.file_type().is_symlink() {
        return Ok((false, vec![format!("refusing symlink root {}", root.display())]));
    }
    if !meta.is_dir() {
        return Ok((false, vec![format!("refusing non-dir root {}", root.display())]));
    }
    let mut warnings = Vec::new();
    remove_tree_no_follow(&root, &mut warnings)?;
    Ok((true, warnings))
}

fn remove_tree_no_follow(dir: &Path, warnings: &mut Vec<String>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("read {} failed: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let ft = entry.file_type().map_err(|e| format!("stat {} failed: {e}", path.display()))?;
        if ft.is_dir() {
            remove_tree_no_follow(&path, warnings)?;
        } else if ft.is_symlink() {
            warnings.push(format!("removed symlink entry without following: {}", path.display()));
            let _ = std::fs::remove_file(&path);
        } else {
            std::fs::remove_file(&path).map_err(|e| format!("remove {} failed: {e}", path.display()))?;
        }
    }
    std::fs::remove_dir(dir).map_err(|e| format!("remove {} failed: {e}", dir.display()))
}

/// Delete exact-prefix regular SHM files in `shm_dir`; symlinks/dirs are skipped with warnings.
pub fn remove_shm_files_for_prefix(prefix: &str, shm_dir: &Path) -> Result<(usize, Vec<String>), String> {
    if !is_valid_prefix(prefix) {
        return Err(format!("invalid FrameBus prefix {prefix:?}"));
    }
    let mut removed = 0;
    let mut warnings = Vec::new();
    let entries = match std::fs::read_dir(shm_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((0, Vec::new())),
        Err(e) => return Err(format!("read {} failed: {e}", shm_dir.display())),
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with(prefix) {
            continue;
        }
        let ft = entry.file_type().map_err(|e| format!("stat {} failed: {e}", entry.path().display()))?;
        if ft.is_file() {
            match std::fs::remove_file(entry.path()) {
                Ok(()) => removed += 1,
                Err(e) => warnings.push(format!("remove {} failed: {e}", entry.path().display())),
            }
        } else {
            warnings.push(format!("skipped non-regular entry {}", entry.path().display()));
        }
    }
    Ok((removed, warnings))
}

/// Scoped residue clear (CliRun fallback): canonical instance root + exact-prefix SHM files.
pub fn clear_instance_bus_residue(dir: &Path) -> ResidueClear {
    let mut out = ResidueClear::default();
    let canonical_dir = match dir.canonicalize() {
        Ok(p) if p.is_dir() => p,
        Ok(p) => {
            out.warnings.push(format!("instance path is not a dir: {}", p.display()));
            return out;
        }
        Err(e) => {
            out.warnings.push(format!("instance dir canonicalize failed: {e}"));
            return out;
        }
    };
    let ns = instance_bus_ns(&canonical_dir);
    if !ns.root.starts_with(canonical_dir.join("run")) {
        out.warnings.push(format!("refusing out-of-scope root {}", ns.root.display()));
        return out;
    }
    match remove_instance_root(&canonical_dir) {
        Ok((removed, warnings)) => {
            out.root_removed = removed;
            out.warnings.extend(warnings);
        }
        Err(e) => out.warnings.push(e),
    }
    match remove_shm_files_for_prefix(&ns.prefix, Path::new("/dev/shm")) {
        Ok((removed, warnings)) => {
            out.shm_removed = removed;
            out.warnings.extend(warnings);
        }
        Err(e) => out.warnings.push(e),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespace_is_stable_and_isolated() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let na = instance_bus_ns(a.path());
        let na2 = instance_bus_ns(a.path());
        let nb = instance_bus_ns(b.path());
        assert_eq!(na.prefix, na2.prefix);
        assert_eq!(na.root, na2.root);
        assert_ne!(na.prefix, nb.prefix);
        assert_ne!(na.root, nb.root);
        assert!(is_valid_prefix(&na.prefix), "{}", na.prefix);
        assert!(na.root.ends_with("run/iox2"));
    }

    #[test]
    fn path_with_spaces_still_yields_valid_prefix() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("inst with space");
        std::fs::create_dir_all(&dir).unwrap();
        let ns = instance_bus_ns(&dir);
        assert!(is_valid_prefix(&ns.prefix), "{}", ns.prefix);
    }

    #[test]
    fn scoped_clear_only_removes_own_root_and_prefix_files() {
        let t = tempfile::tempdir().unwrap();
        let mine = t.path().join("inst-mine");
        let sibling = t.path().join("inst-sibling");
        for d in [&mine, &sibling] {
            std::fs::create_dir_all(d.join("etc")).unwrap();
            std::fs::create_dir_all(d.join("run/iox2/nodes/keep")).unwrap();
            std::fs::write(d.join("run/iox2/nodes/keep/data"), "x").unwrap();
            std::fs::write(d.join("etc/host.yaml"), "keep").unwrap();
        }
        let ns = instance_bus_ns(&mine);
        let shm = t.path().join("shm");
        std::fs::create_dir_all(&shm).unwrap();
        std::fs::write(shm.join(format!("{}data", ns.prefix)), "mine").unwrap();
        std::fs::write(shm.join(format!("{}dynamic", ns.prefix)), "mine").unwrap();
        let sibling_ns = instance_bus_ns(&sibling);
        std::fs::write(shm.join(format!("{}data", sibling_ns.prefix)), "sib").unwrap();
        std::fs::write(shm.join("iox2_global.data"), "global").unwrap();

        let (removed, _) = remove_shm_files_for_prefix(&ns.prefix, &shm).unwrap();
        assert_eq!(removed, 2);
        assert!(!shm.join(format!("{}data", ns.prefix)).exists());
        assert!(shm.join(format!("{}data", sibling_ns.prefix)).exists());
        assert!(shm.join("iox2_global.data").exists(), "global default prefixed file untouched");

        let (root_removed, warnings) = remove_instance_root(&mine.canonicalize().unwrap()).unwrap();
        assert!(root_removed, "{warnings:?}");
        assert!(!mine.join("run/iox2").exists());
        assert!(mine.join("etc/host.yaml").exists());
        assert!(sibling.join("run/iox2/nodes/keep/data").exists());
    }

    #[test]
    fn invalid_prefix_and_symlink_root_are_refused() {
        let t = tempfile::tempdir().unwrap();
        let shm = t.path().join("shm");
        std::fs::create_dir_all(&shm).unwrap();
        std::fs::write(shm.join("iox_bad*"), "x").unwrap();
        assert!(remove_shm_files_for_prefix("iox_bad*_", &shm).is_err());
        assert!(remove_shm_files_for_prefix("iox2_", &shm).is_err(), "default/global prefix refused");
        assert!(!is_valid_prefix("iox_bad*_"));
        assert!(!is_valid_prefix("../x"));
        assert!(shm.join("iox_bad*").exists());

        let inst = t.path().join("inst");
        std::fs::create_dir_all(inst.join("run")).unwrap();
        let outside = t.path().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("precious"), "keep").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, inst.join("run/iox2")).unwrap();
        let (removed, warnings) = remove_instance_root(&inst.canonicalize().unwrap()).unwrap();
        assert!(!removed);
        assert!(!warnings.is_empty());
        assert!(outside.join("precious").exists());
    }

    #[test]
    fn symlink_inside_root_is_unlinked_not_followed() {
        let t = tempfile::tempdir().unwrap();
        let inst = t.path().join("inst");
        std::fs::create_dir_all(inst.join("run/iox2")).unwrap();
        let outside = t.path().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("precious"), "keep").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, inst.join("run/iox2/link-out")).unwrap();
        let (removed, _) = remove_instance_root(&inst.canonicalize().unwrap()).unwrap();
        assert!(removed);
        assert!(outside.join("precious").exists());
    }

    #[test]
    fn prefix_is_not_a_glob() {
        let t = tempfile::tempdir().unwrap();
        let shm = t.path().join("shm");
        std::fs::create_dir_all(&shm).unwrap();
        let ns = instance_bus_ns(t.path());
        std::fs::write(shm.join(format!("{}x", ns.prefix)), "mine").unwrap();
        std::fs::write(shm.join("iox_other_12345_x"), "other").unwrap();
        let (removed, _) = remove_shm_files_for_prefix(&ns.prefix, &shm).unwrap();
        assert_eq!(removed, 1);
        assert!(shm.join("iox_other_12345_x").exists());
    }
}
