//! Single-active-instance OS lock (M1; AU-D12, MA4).
//!
//! The daemon takes an exclusive flock on the instance run directory for its
//! whole lifetime. A second server or an offline CLI writer refuses to start
//! instead of racing on YAML state.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct InstanceLock {
    file: File,
    path: PathBuf,
}

impl InstanceLock {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        let _ = fs2::FileExt::unlock(&self.file);
    }
}

/// Default lock path for a config file at `<root>/etc/server.yaml`.
pub fn lock_path_for_config(config_path: &Path) -> PathBuf {
    let etc_dir = config_path.parent().unwrap_or(Path::new("."));
    let root = etc_dir.parent().unwrap_or(Path::new("."));
    root.join("run").join("mediaservo-server.lock")
}

/// Acquire an exclusive non-blocking lock; refuse symlinks and ensure dir/file are private.
pub fn acquire(path: &Path) -> Result<InstanceLock, String> {
    if let Some(parent) = path.parent() {
        crate::secure_fs::ensure_private_dir(parent).map_err(|e| e.to_string())?;
    }
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let file = opts.open(path).map_err(|e| format!("open lock {}: {e}", path.display()))?;
    match fs2::FileExt::try_lock_exclusive(&file) {
        Ok(()) => Ok(InstanceLock { file, path: path.to_path_buf() }),
        Err(e) => Err(format!(
            "instance lock {} is already held (another server/CLI writer is active): {e}",
            path.display()
        )),
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_instance_is_refused_and_released_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("run").join("server.lock");
        let first = acquire(&path).expect("first lock");
        assert!(acquire(&path).is_err(), "second instance must be refused");
        drop(first);
        assert!(acquire(&path).is_ok(), "lock released on drop");
    }
}
