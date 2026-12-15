//! S7 compliance-evidence isolation guards (Phase S ruling 18=C; `evidence.rs`
//! itself is never modified). Shared canonical path checks + caller-side guard
//! around `evidence.sweep()`.

use std::path::Path;

use mediaservo_diag::paths::{check_diag_evidence_isolation, evidence_dir_path};

/// Validate diag out_dir vs compliance evidence dir at startup (TLS + plain).
pub fn validate_startup_isolation(diag_out_dir: Option<&Path>) -> Result<(), String> {
    let ev = evidence_dir_path();
    if let Some(d) = diag_out_dir {
        check_diag_evidence_isolation(d, &ev)?;
    }
    Ok(())
}

/// Caller-side guard around `evidence.sweep()`: if the roots overlap (or a
/// symlink alias makes them overlap), skip the sweep and return an error.
pub fn guarded_evidence_sweep<T>(
    diag_out_dir: Option<&Path>,
    evidence_dir: &Path,
    sweep: impl FnOnce() -> Vec<T>,
) -> Result<Vec<T>, String> {
    if let Some(d) = diag_out_dir {
        check_diag_evidence_isolation(d, evidence_dir)?;
    }
    Ok(sweep())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_blocks_nested_and_allows_disjoint() {
        let tmp = tempfile::tempdir().unwrap();
        let diag = tmp.path().join("var/diag");
        let ev = tmp.path().join("evidence");
        std::fs::create_dir_all(&diag).unwrap();
        std::fs::create_dir_all(&ev).unwrap();
        let called = std::cell::Cell::new(false);
        let r = guarded_evidence_sweep(Some(&diag), &ev, || {
            called.set(true);
            vec![1u8]
        });
        assert!(r.is_ok() && called.get());
        let called2 = std::cell::Cell::new(false);
        let r = guarded_evidence_sweep(Some(&diag), &tmp.path().join("var"), || {
            called2.set(true);
            vec![1u8]
        });
        assert!(r.is_err());
        assert!(!called2.get(), "sweep must not run when roots overlap");
    }
}
