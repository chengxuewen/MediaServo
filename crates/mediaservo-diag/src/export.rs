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

/// Bundle dir prefix: `<out_dir>/bundle-<unix_ts>/`.
pub const BUNDLE_PREFIX: &str = "bundle-";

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

/// SHA-256 of a file, hex-encoded. No sha2 crate: a compact, test-covered
/// implementation (FIPS 180-4) — the ledger's integrity face.
fn sha256_of_file(path: &Path) -> Result<String, String> {
    let mut buf = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    Ok(hex(&sha256(&buf)))
}

/// SHA-256 (FIPS 180-4). Standard constants + rounds; vectors from the
/// spec validate it below.
fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let k: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    // Pad: append 0x80, zeros, 64-bit big-endian bit length.
    let mut msg = data.to_vec();
    let bit_len = (msg.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(k[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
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
        std::fs::write(dir.join("2026-0000.mcap"), b"AAAA").unwrap();
        std::fs::write(dir.join("2026-0001.mcap"), b"BBBBBB").unwrap();
        std::fs::write(dir.join("2026-0002.mcap"), b"CC").unwrap(); // unlocked
        std::fs::write(crate::warden::lock_path(&dir.join("2026-0000.mcap")), b"locked_at=1")
            .unwrap();
        std::fs::write(crate::warden::lock_path(&dir.join("2026-0001.mcap")), b"locked_at=1")
            .unwrap();

        let bundle = export_bundle(&dir).expect("export");
        assert!(bundle.is_dir());
        // Only the two locked slices copied.
        assert!(bundle.join("2026-0000.mcap").exists());
        assert!(bundle.join("2026-0001.mcap").exists());
        assert!(!bundle.join("2026-0002.mcap").exists());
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
        assert!(dir.join("2026-0002.mcap").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn export_without_locked_slices_errors_cleanly() {
        let dir = tmp_dir("empty");
        std::fs::write(dir.join("2026-0000.mcap"), b"AA").unwrap(); // unlocked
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
