//! Diagnostic bundle export (Phase S rulings 2/4/9/28).
//!
//! Complete directory bundle: locked slices (hardlinked, copy fallback),
//! safe config snapshot, version manifest, system info, and a checksum ledger
//! covering every member. Built in a unique temp directory and atomically
//! sealed by a completion marker + rename; readers only accept sealed bundles.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use crate::artifacts::{
    BUNDLE_COMPLETE_MARKER, BUNDLE_PREFIX, is_owned_regular_file, is_sealed_bundle,
};
pub use crate::metadata::SnapshotProfile;

/// Bundle retention (A6=B): 72h default.
pub const BUNDLE_RETENTION_SECS: u64 = 72 * 3600;
/// Streaming copy/hash buffer size (constant memory).
pub const COPY_BUF_BYTES: usize = 64 * 1024;
/// Default per-member and total size caps (protect against OOM/disk abuse).
pub const DEFAULT_MAX_MEMBER_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const DEFAULT_MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ExportOptions {
    /// Raw config text to project/redact into the bundle (None = config unavailable).
    pub config_raw: Option<String>,
    pub profile: SnapshotProfile,
    pub max_member_bytes: u64,
    pub max_total_bytes: u64,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            config_raw: None,
            profile: SnapshotProfile::Host,
            max_member_bytes: DEFAULT_MAX_MEMBER_BYTES,
            max_total_bytes: DEFAULT_MAX_TOTAL_BYTES,
        }
    }
}

/// Create a bundle from every locked slice in `out_dir` (compatibility entry).
pub fn export_bundle(out_dir: &Path) -> Result<PathBuf, String> {
    let mut opts = ExportOptions::default();
    // Best-effort config discovery next to the diag out_dir (host and server use run/diag).
    for (rel, profile) in [
        ("../etc/server.yaml", SnapshotProfile::Server),
        ("../etc/host.yaml", SnapshotProfile::Host),
    ] {
        if let Ok(raw) = std::fs::read_to_string(out_dir.join(rel)) {
            opts.config_raw = Some(raw);
            opts.profile = profile;
            break;
        }
    }
    export_bundle_with_options(out_dir, &opts)
}

fn unique_temp_dir(out_dir: &Path) -> Result<PathBuf, String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    for attempt in 0..1000u32 {
        let p = out_dir.join(format!(".bundle-tmp-{}-{now}-{attempt}", std::process::id()));
        match std::fs::create_dir(&p) {
            Ok(()) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700));
                }
                return Ok(p);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("bundle temp dir: {e}")),
        }
    }
    Err("bundle temp dir: exhausted attempts".into())
}

/// Create a sealed bundle with explicit options (streaming copy/hash + caps).
pub fn export_bundle_with_options(out_dir: &Path, opts: &ExportOptions) -> Result<PathBuf, String> {
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let temp = unique_temp_dir(out_dir)?;
    let cleanup = |temp: &Path| {
        let _ = std::fs::remove_dir_all(temp);
    };
    match build_bundle(out_dir, &temp, ts, opts) {
        Ok((final_name, _members)) => {
            #[cfg(unix)]
            if let Ok(df) = std::fs::File::open(&temp) {
                let _ = df.sync_all();
            }
            let final_path = out_dir.join(&final_name);
            if let Err(e) = std::fs::rename(&temp, &final_path) {
                cleanup(&temp);
                return Err(format!("seal bundle rename: {e}"));
            }
            Ok(final_path)
        }
        Err(e) => {
            cleanup(&temp);
            Err(e)
        }
    }
}

type LedgerEntry = (String, u64, String);

fn build_bundle(
    out_dir: &Path,
    temp: &Path,
    ts: u64,
    opts: &ExportOptions,
) -> Result<(String, Vec<LedgerEntry>), String> {
    let mut ledger: Vec<(String, u64, String)> = Vec::new();
    let mut total_written = 0u64;
    let mut slice_count = 0usize;

    // 1. Locked slices: hardlink (zero extra quota), copy fallback counts cap.
    let mut entries: Vec<_> =
        std::fs::read_dir(out_dir).map_err(|e| format!("read dir: {e}"))?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        if !name.ends_with(".mcap") || name.contains(".tmp") {
            continue;
        }
        if !is_owned_regular_file(&path) || !crate::warden::is_locked(&path) {
            continue;
        }
        let size = std::fs::metadata(&path).map_err(|e| format!("stat {name}: {e}"))?.len();
        if size > opts.max_member_bytes {
            return Err(format!(
                "slice {name} exceeds member size cap ({size} > {})",
                opts.max_member_bytes
            ));
        }
        let dest = temp.join(&name);
        match std::fs::hard_link(&path, &dest) {
            Ok(()) => {}
            Err(_) => {
                let copied = copy_stream_hash(&path, &dest, opts.max_member_bytes)?;
                total_written = total_written.saturating_add(copied.0);
                if total_written > opts.max_total_bytes {
                    return Err(format!(
                        "bundle exceeds total size cap ({} > {})",
                        total_written, opts.max_total_bytes
                    ));
                }
            }
        }
        let hash = sha256_of_file(&dest, opts.max_member_bytes)?;
        let dl =
            std::fs::symlink_metadata(&dest).map_err(|e| format!("stat bundle member: {e}"))?.len();
        ledger.push((name, dl, hash));
        slice_count += 1;
    }
    if slice_count == 0 {
        return Err("no locked slices to export".into());
    }

    // 2. Safe config snapshot (explicit allowlist / hardened redaction).
    let snapshot = match &opts.config_raw {
        Some(raw) => crate::metadata::safe_config_snapshot(raw, opts.profile)?,
        None => "# config snapshot unavailable (no config passed)\n".to_string(),
    };
    write_bounded(temp, "config.snapshot.yaml", snapshot.as_bytes(), &mut total_written, opts)?;

    // 3. Version manifest (channels/binary/ts/slices).
    let manifest = serde_json::json!({
        "bundle_ts": ts,
        "binary": { "version": env!("CARGO_PKG_VERSION"), "crate": env!("CARGO_CRATE_NAME") },
        "slices": ledger.iter().map(|(n, s, h)| serde_json::json!({
            "name": n, "bytes": s, "sha256": h,
        })).collect::<Vec<_>>(),
    });
    let manifest_text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    write_bounded(temp, "manifest.json", manifest_text.as_bytes(), &mut total_written, opts)?;

    // 4. System info.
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
    write_bounded(temp, "system.txt", info.as_bytes(), &mut total_written, opts)?;

    // 5. Checksum ledger covers EVERY member except itself.
    let mut members: Vec<(String, u64, String)> = ledger.clone();
    for name in ["config.snapshot.yaml", "manifest.json", "system.txt"] {
        let p = temp.join(name);
        let size = std::fs::metadata(&p).map_err(|e| format!("stat {name}: {e}"))?.len();
        let hash = sha256_of_file(&p, opts.max_member_bytes)?;
        members.push((name.to_string(), size, hash));
    }
    let mut sums = String::new();
    for (name, _size, hash) in &members {
        sums.push_str(&format!("{hash}  {name}\n"));
    }
    write_bounded(temp, "checksums.sha256", sums.as_bytes(), &mut total_written, opts)?;
    // 6. Completion marker then atomic rename by caller.
    std::fs::write(temp.join(BUNDLE_COMPLETE_MARKER), b"sealed\n").map_err(|e| e.to_string())?;

    // Unique final name (same-second exports get a suffix).
    let mut final_name = format!("{BUNDLE_PREFIX}{ts}");
    let mut n = 1u32;
    while out_dir.join(&final_name).exists() {
        final_name = format!("{BUNDLE_PREFIX}{ts}-{n}");
        n += 1;
    }
    Ok((final_name, members))
}

fn write_bounded(
    dir: &Path,
    name: &str,
    data: &[u8],
    total: &mut u64,
    opts: &ExportOptions,
) -> Result<(), String> {
    if data.len() as u64 > opts.max_member_bytes {
        return Err(format!("member {name} exceeds member size cap"));
    }
    *total = total.saturating_add(data.len() as u64);
    if *total > opts.max_total_bytes {
        return Err(format!("bundle exceeds total size cap ({total} > {})", opts.max_total_bytes));
    }
    std::fs::write(dir.join(name), data).map_err(|e| format!("write {name}: {e}"))
}

/// Streaming copy with a fixed buffer; returns (bytes_copied, sha256_hex).
/// Rejects a source larger than `max_member_bytes` before copying.
pub fn copy_stream_hash(
    src: &Path,
    dst: &Path,
    max_member_bytes: u64,
) -> Result<(u64, String), String> {
    let meta = std::fs::symlink_metadata(src).map_err(|e| format!("stat src: {e}"))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("source is not a regular file".into());
    }
    if meta.len() > max_member_bytes {
        return Err(format!(
            "source exceeds member size cap ({} > {max_member_bytes})",
            meta.len()
        ));
    }
    let mut input = crate::artifacts::open_artifact_file_checked(src)?;
    let mut output = std::fs::File::create(dst).map_err(|e| format!("create dst: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; COPY_BUF_BYTES];
    let mut copied = 0u64;
    loop {
        let n = input.read(&mut buf).map_err(|e| format!("read src: {e}"))?;
        if n == 0 {
            break;
        }
        copied += n as u64;
        if copied > max_member_bytes {
            return Err(format!(
                "source grew past member size cap ({copied} > {max_member_bytes})"
            ));
        }
        hasher.update(&buf[..n]);
        output.write_all(&buf[..n]).map_err(|e| format!("write dst: {e}"))?;
    }
    output.sync_all().map_err(|e| format!("sync dst: {e}"))?;
    Ok((copied, hex(&hasher.finalize())))
}

/// Streaming SHA-256 of a file with a fixed buffer + size cap.
pub fn sha256_of_file(path: &Path, max_member_bytes: u64) -> Result<String, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("stat: {e}"))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("hash target is not a regular file".into());
    }
    if meta.len() > max_member_bytes {
        return Err(format!("file exceeds member size cap ({} > {max_member_bytes})", meta.len()));
    }
    let mut f = crate::artifacts::open_artifact_file_checked(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; COPY_BUF_BYTES];
    let mut seen = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        seen += n as u64;
        if seen > max_member_bytes {
            return Err(format!("file grew past member size cap ({seen} > {max_member_bytes})"));
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

/// SHA-256 via sha2 (FIPS vectors pinned in tests).
#[cfg(test)]
fn sha256(data: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(data);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Lifecycle sweep (A6=B): delete SEALED bundle dirs older than retention and
/// stale temp dirs. Returns count removed. Control files are never touched.
pub fn sweep_bundles(out_dir: &Path, retention_secs: u64) -> usize {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut removed = 0;
    if let Ok(rd) = std::fs::read_dir(out_dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            if name.starts_with(".bundle-tmp-") {
                if std::fs::remove_dir_all(&path).is_ok() {
                    removed += 1;
                }
                continue;
            }
            if !is_sealed_bundle(&path) {
                continue;
            }
            let age = std::fs::symlink_metadata(&path)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(label: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("diag-bundle-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn lock(dir: &Path, name: &str, data: &[u8]) {
        let p = dir.join(name);
        std::fs::write(&p, data).unwrap();
        std::fs::write(crate::warden::lock_path(&p), b"locked_at=1").unwrap();
    }

    #[test]
    fn sha256_matches_fips_vectors() {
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
    fn export_complete_bundle_sealed_with_all_members_in_ledger() {
        let dir = tmp_dir("export");
        lock(&dir, "a.mcap", b"AAAA");
        lock(&dir, "b.mcap", b"BBBBBB");
        std::fs::write(dir.join("c.mcap"), b"CC").unwrap(); // unlocked
        let opts = ExportOptions {
            config_raw: Some("listen: {host: 127.0.0.1}\npsk: \"super-secret\"\n".into()), // gate-no-psk-allow: D1.3 legacy migration/redaction tolerance
            profile: SnapshotProfile::Host,
            ..Default::default()
        };
        let bundle = export_bundle_with_options(&dir, &opts).expect("export");
        assert!(is_sealed_bundle(&bundle));
        assert!(!bundle.join("c.mcap").exists());
        // hardlink shares inode with source locked slice (same filesystem)
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(
                std::fs::metadata(bundle.join("a.mcap")).unwrap().ino(),
                std::fs::metadata(dir.join("a.mcap")).unwrap().ino()
            );
        }
        let sums = std::fs::read_to_string(bundle.join("checksums.sha256")).unwrap();
        for member in ["a.mcap", "b.mcap", "config.snapshot.yaml", "manifest.json", "system.txt"] {
            assert!(sums.lines().any(|l| l.ends_with(&format!("  {member}"))), "missing {member}");
            assert!(bundle.join(member).exists(), "member {member}");
        }
        assert!(
            !std::fs::read_to_string(bundle.join("config.snapshot.yaml"))
                .unwrap()
                .contains("super-secret")
        );
        // no temp leftovers
        assert!(
            !std::fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .any(|e| { e.file_name().to_string_lossy().starts_with(".bundle-tmp-") })
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn export_without_locked_slices_errors_cleanly() {
        let dir = tmp_dir("empty");
        std::fs::write(dir.join("a.mcap"), b"AA").unwrap();
        assert!(export_bundle(&dir).is_err());
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.starts_with(BUNDLE_PREFIX) || n.starts_with(".bundle-tmp-")
        }));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn streaming_hash_matches_and_cap_rejects() {
        let dir = tmp_dir("stream");
        let p = dir.join("x.bin");
        let data = vec![0xABu8; COPY_BUF_BYTES * 3 + 17];
        std::fs::write(&p, &data).unwrap();
        let expect = hex(&sha256(&data));
        assert_eq!(sha256_of_file(&p, u64::MAX).unwrap(), expect);
        assert!(sha256_of_file(&p, 10).is_err());
        let dst = dir.join("copy.bin");
        let (n, h) = copy_stream_hash(&p, &dst, u64::MAX).unwrap();
        assert_eq!(n as usize, data.len());
        assert_eq!(h, expect);
        assert!(copy_stream_hash(&p, &dir.join("copy2.bin"), 10).is_err());
        assert!(!dir.join("copy2.bin").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn sweep_removes_old_sealed_bundles_and_temp_dirs_only() {
        let dir = tmp_dir("sweep");
        let old = dir.join(format!("{BUNDLE_PREFIX}1"));
        let temp = dir.join(".bundle-tmp-stale");
        let control = dir.join("trigger");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join(BUNDLE_COMPLETE_MARKER), b"ok").unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::write(&control, b"note").unwrap();
        std::process::Command::new("touch")
            .arg("-d")
            .arg("@1730000000")
            .arg(&old)
            .status()
            .unwrap();
        assert_eq!(sweep_bundles(&dir, 72 * 3600), 2);
        assert!(!old.exists() && !temp.exists());
        assert!(control.exists());
        std::fs::remove_dir_all(&dir).ok();
    }
}
