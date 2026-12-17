//! Shared instance-root / path resolution (Phase S M7=A / ruling 22).
//!
//! Host and server config files live under `<instance>/etc/<name>.yaml` (or
//! flat non-etc layouts); relative paths resolve against the instance root,
//! never the process cwd. `default_out_dir` is a caller parameter (host and
//! server both default to `run/diag`) so both share one implementation.

use std::path::{Component, Path, PathBuf};

/// Instance root for a config path. A parent directory named `etc` means
/// `<inst>/etc/<cfg>` -> `<inst>`; any other layout resolves against the
/// config file's own directory. Empty/unresolvable -> None.
pub fn instance_root(config: &Path) -> Option<PathBuf> {
    if config.as_os_str().is_empty() {
        return None;
    }
    let abs = if config.is_absolute() {
        config.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(config)
    };
    let parent = abs.parent()?;
    if parent.file_name().and_then(|n| n.to_str()) == Some("etc") {
        parent.parent().map(Path::to_path_buf)
    } else {
        Some(parent.to_path_buf())
    }
}

/// Resolve a path value against the instance root (absolute unchanged).
pub fn resolve_instance_path(config: &Path, value: &str) -> Option<PathBuf> {
    let path = PathBuf::from(value);
    if path.is_absolute() {
        return Some(path);
    }
    Some(instance_root(config)?.join(path))
}

/// Server encrypted-capture output directory under the instance root.
pub fn capture_dir(instance_root: &Path) -> PathBuf {
    instance_root.join("run").join("diag-capture")
}

/// Resolve `diag.out_dir` from a config path with a caller-supplied default
/// (`run/diag` for host and server). Missing section/key uses the default;
/// unreadable/invalid config returns None (callers choose fail-safe behavior).
pub fn diag_out_dir_from_config_with_default(
    config: &Path,
    default_out_dir: &str,
) -> Option<PathBuf> {
    let raw = std::fs::read_to_string(config).ok()?;
    let doc: serde_yaml::Value = serde_yaml::from_str(&raw).ok()?;
    let out = doc
        .get("diag")
        .and_then(|d| d.get("out_dir"))
        .and_then(|v| v.as_str())
        .unwrap_or(default_out_dir);
    resolve_instance_path(config, out)
}

/// Host-compatible default (`run/diag`) wrapper.
pub fn diag_out_dir_from_config(config: &Path) -> Option<PathBuf> {
    diag_out_dir_from_config_with_default(config, "run/diag")
}

/// Canonical comparison path: resolve symlinks on the deepest existing
/// ancestor and append the remaining components. Used for mutual-exclusion
/// checks (diag out_dir vs compliance evidence dir).
pub fn resolve_for_compare(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map(|c| c.join(path)).unwrap_or_else(|_| path.to_path_buf())
    };
    // Walk left-to-right so `..` is applied to the real path already resolved
    // (including symlink targets), while missing components remain a lexical tail.
    let mut out = PathBuf::new();
    for comp in abs.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(name) => {
                let candidate = out.join(name);
                out = std::fs::canonicalize(&candidate).unwrap_or(candidate);
            }
        }
    }
    out
}

/// True when `a` equals or is nested under `b` (canonical/real path aware).
pub fn path_is_within(a: &Path, b: &Path) -> bool {
    let a = resolve_for_compare(a);
    let b = resolve_for_compare(b);
    a == b || a.starts_with(&b)
}

/// Mutual non-nesting check for two directories (equality counts as conflict).
pub fn paths_nested(a: &Path, b: &Path) -> bool {
    path_is_within(a, b) || path_is_within(b, a)
}

/// Compliance evidence directory (same source as evidence.rs: env
/// MEDIASERVO_EVIDENCE_DIR else <temp>/mediaservo-evidence).
pub fn evidence_dir_path() -> PathBuf {
    std::env::var("MEDIASERVO_EVIDENCE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("mediaservo-evidence"))
}

/// Mutual non-nesting guard between diag out_dir and compliance evidence dir
/// (canonical/real-path aware; equality counts as conflict).
pub fn check_diag_evidence_isolation(
    diag_out_dir: &Path,
    evidence_dir: &Path,
) -> Result<(), String> {
    if paths_nested(diag_out_dir, evidence_dir) {
        return Err(format!(
            "diag out_dir {} and evidence dir {} must not overlap (canonical paths)",
            resolve_for_compare(diag_out_dir).display(),
            resolve_for_compare(evidence_dir).display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn resolves_etc_and_flat_and_default_argument() {
        let tmp = tempfile::tempdir().unwrap();
        let inst = tmp.path();
        std::fs::create_dir_all(inst.join("etc")).unwrap();
        let etc_cfg = inst.join("etc/server.yaml");
        std::fs::write(&etc_cfg, "diag:\n  out_dir: custom/diag\n").unwrap();
        assert_eq!(instance_root(&etc_cfg), Some(inst.to_path_buf()));
        assert_eq!(
            diag_out_dir_from_config_with_default(&etc_cfg, "run/diag"),
            Some(inst.join("custom/diag"))
        );
        std::fs::write(&etc_cfg, "{}\n").unwrap();
        assert_eq!(
            diag_out_dir_from_config_with_default(&etc_cfg, "custom/default"),
            Some(inst.join("custom/default"))
        );
        assert_eq!(
            diag_out_dir_from_config_with_default(&etc_cfg, "run/diag"),
            Some(inst.join("run/diag"))
        );
        std::fs::write(&etc_cfg, "diag:\n  out_dir: /abs/diag\n").unwrap();
        assert_eq!(
            diag_out_dir_from_config_with_default(&etc_cfg, "run/diag"),
            Some(PathBuf::from("/abs/diag"))
        );
        let flat = inst.join("flat");
        std::fs::create_dir_all(&flat).unwrap();
        let flat_cfg = flat.join("host.yaml");
        std::fs::write(&flat_cfg, "diag:\n  out_dir: x\n").unwrap();
        assert_eq!(
            diag_out_dir_from_config_with_default(&flat_cfg, "run/diag"),
            Some(flat.join("x"))
        );
        assert_eq!(diag_out_dir_from_config(&inst.join("missing.yaml")), None);
        assert_eq!(capture_dir(inst), inst.join("run/diag-capture"));
    }

    #[test]
    fn nested_check_resolves_symlink_aliases() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real");
        std::fs::create_dir_all(real.join("diag")).unwrap();
        std::fs::create_dir_all(real.join("evidence")).unwrap();
        let alias = tmp.path().join("alias");
        symlink(&real, &alias).unwrap();
        assert!(!paths_nested(&alias.join("diag"), &real.join("evidence")));
        assert!(paths_nested(&alias.join("diag"), &real.join("diag")));
        assert!(path_is_within(&alias.join("diag/child"), &real.join("diag")));
    }
    #[test]
    fn evidence_isolation_rejects_nested_and_symlink_alias() {
        let tmp = tempfile::tempdir().unwrap();
        let diag = tmp.path().join("diag");
        let ev = tmp.path().join("evidence");
        std::fs::create_dir_all(&diag).unwrap();
        std::fs::create_dir_all(&ev).unwrap();
        assert!(check_diag_evidence_isolation(&diag, &ev).is_ok());
        assert!(check_diag_evidence_isolation(&diag.join("sub"), &diag).is_err());
        let alias = tmp.path().join("alias");
        symlink(&diag, &alias).unwrap();
        assert!(check_diag_evidence_isolation(&alias.join("child"), &diag).is_err());
    }

    #[test]
    fn dotdot_resolves_missing_intermediate_and_symlink_parent() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        std::fs::create_dir_all(base.join("run/evidence")).unwrap();
        let diag = base.join("run/diag/../evidence");
        let ev = base.join("run/evidence");
        // `run/diag` does not exist yet; `..` must still resolve to the real evidence dir.
        assert_eq!(resolve_for_compare(&diag), resolve_for_compare(&ev));
        assert!(paths_nested(&diag, &ev));
        assert!(check_diag_evidence_isolation(&diag, &ev).is_err());

        // POSIX: `alias` -> `real/sub`, so `alias/../evidence` is `real/evidence`.
        let real = base.join("real");
        std::fs::create_dir_all(real.join("sub")).unwrap();
        let alias = base.join("alias");
        symlink(real.join("sub"), &alias).unwrap();
        assert_eq!(
            resolve_for_compare(&alias.join("../evidence")),
            resolve_for_compare(&real.join("evidence"))
        );
    }
}
