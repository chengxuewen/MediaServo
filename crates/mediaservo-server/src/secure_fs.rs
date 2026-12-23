//! Private file/dir helpers for hardening (M1; MA11).
//!
//! All credential/session state files are written atomically with 0600 mode
//! (directory 0700), refuse symlinks, and can be checked at startup.

use std::io::{self, Write};
use std::path::Path;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

/// Error type for permission checks.
pub fn check_private_file(path: &Path) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("{}: symlink refused", path.display()));
    }
    if !meta.is_file() {
        return Err(format!("{}: not a regular file", path.display()));
    }
    #[cfg(unix)]
    {
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(format!(
                "{}: permissions {mode:o} are too open (need 0600)",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Check a private directory (0700; group/other must have no bits).
pub fn check_private_dir(path: &Path) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("{}: symlink refused", path.display()));
    }
    if !meta.is_dir() {
        return Err(format!("{}: not a directory", path.display()));
    }
    #[cfg(unix)]
    {
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(format!(
                "{}: permissions {mode:o} are too open (need 0700)",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Create a directory with 0700 mode when missing.
pub fn ensure_private_dir(path: &Path) -> io::Result<()> {
    if !path.exists() {
        std::fs::create_dir_all(path)?;
        #[cfg(unix)]
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Read a private regular file, refusing symlinks.
pub fn read_private_file(path: &Path) -> io::Result<String> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "refusing non-regular/symlink"));
    }
    std::fs::read_to_string(path)
}

/// Atomically write a file with mode 0600 (temp + fsync + rename, O_NOFOLLOW/create_new).
pub fn secure_write(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Ok(meta) = std::fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "refusing symlink destination"));
    }
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if !parent.exists() {
        ensure_private_dir(parent)?;
    }
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let tmp = parent.join(format!(
        ".{}.tmp-{}",
        file_name.to_string_lossy(),
        std::process::id()
    ));
    let _ = std::fs::remove_file(&tmp);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let res = (|| -> io::Result<()> {
        let mut f = opts.open(&tmp)?;
        f.write_all(content)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)?;
        #[cfg(unix)]
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        Ok(())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secure_write_creates_0600_and_refuses_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("state.yaml");
        secure_write(&p, b"secret: 1\n").unwrap();
        #[cfg(unix)]
        {
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
            assert!(check_private_file(&p).is_ok());
        }
        let link = dir.path().join("link.yaml");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&p, &link).unwrap();
            assert!(read_private_file(&link).is_err());
            assert!(secure_write(&link, b"x").is_err() || std::fs::symlink_metadata(&p).unwrap().file_type().is_symlink());
        }
        // restore original target is untouched on symlink refusal
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "secret: 1\n");
    }

    #[test]
    fn permission_checks_reject_wide_modes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("wide.yaml");
        std::fs::write(&p, b"x").unwrap();
        #[cfg(unix)]
        {
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert!(check_private_file(&p).is_err());
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
            assert!(check_private_file(&p).is_ok());
        }
    }
}
