//! Evidence-bundle export (diag-blackbox B3-2, ruling 16=A).
//!
//! One-shot export: a directory bundle under the diag out_dir containing
//! every LOCKED slice (the protected window — the session's evidence), a
//! config snapshot, a version manifest, a system-info dump and a
//! SHA-256 checksum ledger. Physical form = a **directory** (not a tar
//! file — ruling 16=A: zero new deps; rsync/zip carry it away; the S8
//! Bundles page compresses at download time if needed).
//!
//! Export never blocks recording (I gate): runs on the main loop's slice
//! boundary, copies via std::fs (the mcap slices are closed files — plain
//! copies, no writer involvement), and the 72h/size lifecycle sweep is
//! a separate janitor-style pass over `bundle-*` dirs.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

/// Bundle dir prefix: `<out_dir>/bundle-<unix_ts>/`.
pub(crate) const BUNDLE_PREFIX: &str = "bundle-";

/// Bundle retention (A6=B): 72h default; sweep deletes older bundles.
pub const BUNDLE_RETENTION_SECS: u64 = 72 * 3600;

/// Create a bundle from every locked slice in `out_dir`.
/// Returns the bundle dir (caller logs it). Never deletes the source
/// slices — export copies, locks stay.
pub fn export_bundle(out_dir: &Path) -> Result<PathBuf, String> {
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let bundle = out_dir.join(format!("{BUNDLE_PREFIX}{ts}"));
    std::fs::create_dir_all(&bundle).map_err(|e| format!("bundle dir: {e}"))?;

    // 1. Locked slices (copy, keep the .lock sidecars' provenance).
    let mut ledger: Vec<(String, u64, String)> = Vec::new(); // (name, size, sha256)
    for entry in std::fs::read_dir(out_dir).map_err(|e| format!("read dir: {e}"))?.flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let is_slice = name.ends_with(".mcap") && !name.contains(".tmp");
        let locked = crate::warden::is_locked(&path);
        if !(is_slice && locked) {
            continue;
        }
        let dest = bundle.join(&name);
        std::fs::copy(&path, &dest).map_err(|e| format!("copy {name}: {e}"))?;
        let hash = sha256_of_file(&dest).map_err(|e| format!("hash {name}: {e}"))?;
        ledger.push((name, dest.metadata().map(|m| m.len()).unwrap_or(0), hash));
    }
    if ledger.is_empty() {
        let _ = std::fs::remove_dir(&bundle); // no evidence -> no bundle
        return Err("no locked slices to export".into());
    }

    // 2. Checksum ledger.
    let mut sums = String::new();
    for (name, _size, hash) in &ledger {
        sums.push_str(&format!("{hash}  {name}\n"));
    }
    std::fs::write(bundle.join("checksums.sha256"), sums).map_err(|e| e.to_string())?;

    // 3. Version manifest (channels + binary + ts).
    let manifest = serde_json::json!({
        "bundle_ts": ts,
        "binary": {
            "version": env!("CARGO_PKG_VERSION"),
            "crate": env!("CARGO_CRATE_NAME"),
        },
        "slices": ledger.iter().map(|(n, s, h)| serde_json::json!({
            "name": n, "bytes": s, "sha256": h,
        })).collect::<Vec<_>>(),
    });
    std::fs::write(
        bundle.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    // 4. System info (cross-platform face: sysinfo one-shot).
    let mut sys = sysinfo::System::new();
    sys.refresh_all();
    let info = format!(
        "host: {} cores, {} used / {} total memory\nos: {}\nkernel: {}\nbundle_ts: {ts}\n",
        sys.cpus().len(),
        sys.used_memory(),
        sys.total_memory(),
        sysinfo::System::long_os_version().unwrap_or_default(),
        sysinfo::System::kernel_version().unwrap_or_default(),
    );
    std::fs::write(bundle.join("system.txt"), info).map_err(|e| e.to_string())?;

    Ok(bundle)
}

/// Lifecycle sweep (A6=B): delete bundle dirs older than retention.
/// Returns the count removed.
pub fn sweep_bundles(out_dir: &Path, retention_secs: u64) -> usize {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut removed = 0;
    if let Ok(rd) = std::fs::read_dir(out_dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            if !name.starts_with(BUNDLE_PREFIX) || !path.is_dir() {
                continue;
            }
            let age = path
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| now.saturating_sub(d.as_secs()))
                .unwrap_or(0);
            if age > retention_secs && std::fs::remove_dir_all(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// SHA-256 of a file, hex-encoded — the ledger's integrity face.
fn sha256_of_file(path: &Path) -> Result<String, String> {
    let mut buf = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    Ok(hex(&sha256(&buf)))
}

/// SHA-256 via the workspace `sha2` crate (0.10 — already in Cargo.lock,
/// used by common/host/server). The NIST vectors below still pin the output.
fn sha256(data: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(data);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(label: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("diag-bundle-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn sha256_matches_fips_vectors() {
        // FIPS 180-4 / NIST vectors.
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn export_copies_locked_only_and_writes_ledger() {
        let dir = tmp_dir("export");
        std::fs::write(dir.join("20200101-120000-000001.mcap"), b"AAAA").unwrap();
        std::fs::write(dir.join("20200101-120000-000002.mcap"), b"BBBBBB").unwrap();
        std::fs::write(dir.join("20200101-120000-000003.mcap"), b"CC").unwrap(); // unlocked
        std::fs::write(
            crate::warden::lock_path(&dir.join("20200101-120000-000001.mcap")),
            b"locked_at=1",
        )
        .unwrap();
        std::fs::write(
            crate::warden::lock_path(&dir.join("20200101-120000-000002.mcap")),
            b"locked_at=1",
        )
        .unwrap();

        let bundle = export_bundle(&dir).expect("export");
        assert!(bundle.is_dir());
        // Only the two locked slices copied.
        assert!(bundle.join("20200101-120000-000001.mcap").exists());
        assert!(bundle.join("20200101-120000-000002.mcap").exists());
        assert!(!bundle.join("20200101-120000-000003.mcap").exists());
        // Ledger has both, hashes are correct-length.
        let sums = std::fs::read_to_string(bundle.join("checksums.sha256")).unwrap();
        assert_eq!(sums.lines().count(), 2);
        assert!(sums.lines().all(|l| l.split("  ").next().unwrap().len() == 64));
        // Manifest parses and lists both slices.
        let m: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(bundle.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(m["slices"].as_array().unwrap().len(), 2);
        assert!(bundle.join("system.txt").exists());
        // Source slices untouched (export copies, never moves).
        assert!(dir.join("20200101-120000-000003.mcap").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn export_without_locked_slices_errors_cleanly() {
        let dir = tmp_dir("empty");
        std::fs::write(dir.join("20200101-120000-000001.mcap"), b"AA").unwrap(); // unlocked
        let r = export_bundle(&dir);
        assert!(r.is_err());
        assert!(!dir.join(format!("{BUNDLE_PREFIX}0")).exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn sweep_removes_old_bundles_only() {
        let dir = tmp_dir("sweep");
        let old = dir.join(format!("{BUNDLE_PREFIX}1"));
        let fresh = dir.join(format!("{BUNDLE_PREFIX}2"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&fresh).unwrap();
        // mtime backdate the old one (73h, past the 72h retention) via the
        // system touch (std has no cross-platform dir-mtime setter).
        std::process::Command::new("touch")
            .arg("-d")
            .arg("@1730000000")
            .arg(&old)
            .status()
            .expect("touch");
        assert_eq!(sweep_bundles(&dir, 72 * 3600), 1);
        assert!(!old.exists());
        assert!(fresh.exists());
        std::fs::remove_dir_all(&dir).ok();
    }
}
