//! Host instance running-state probe (single authoritative entry for `doctor --fix`).

use std::path::Path;

/// Query whether this host instance is running.
/// `Ok(true)` = confirmed live, `Ok(false)` = confirmed stopped, `Err` = cannot determine.
pub fn host_instance_running(dir: &Path) -> Result<bool, String> {
    host_instance_running_with(dir, default_probe)
}

/// Injectable seam for tests: the probe returns the confirmed state (or Err if unknown).
pub fn host_instance_running_with<F>(dir: &Path, probe: F) -> Result<bool, String>
where
    F: FnOnce(&Path) -> Result<bool, String>,
{
    probe(dir)
}

fn default_probe(dir: &Path) -> Result<bool, String> {
    let oxmgr = crate::translate::running_host_apps(&crate::translate::oxmgr_env(dir));
    match scan_proc_for_config(dir) {
        Ok(Some(_)) => Ok(true),
        Ok(None) => match oxmgr {
            Ok(apps) => Ok(!apps.is_empty()),
            Err(_) => Ok(false),
        },
        Err(proc_err) => match oxmgr {
            Ok(apps) => Ok(!apps.is_empty()),
            Err(oxmgr_err) => Err(format!(
                "cannot determine running state: oxmgr: {oxmgr_err}; process scan: {proc_err}"
            )),
        },
    }
}

/// Fallback when oxmgr is unavailable/unreachable: look for a live process carrying this
/// instance's `--config <dir>/etc/host.yaml` (all host child processes do).
#[cfg(target_os = "linux")]
fn scan_proc_for_config(dir: &Path) -> Result<Option<u32>, String> {
    let cfg_path = std::fs::canonicalize(dir.join("etc").join("host.yaml"))
        .or_else(|_| std::path::absolute(dir.join("etc").join("host.yaml")))
        .unwrap_or_else(|_| dir.join("etc").join("host.yaml"));
    let cfg_bytes = cfg_path.to_string_lossy().into_owned().into_bytes();
    let rd = std::fs::read_dir("/proc").map_err(|e| format!("read /proc failed: {e}"))?;
    let self_pid = std::process::id();
    for e in rd.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
        if pid == self_pid {
            continue;
        }
        let Ok(cmdline) = std::fs::read(format!("/proc/{pid}/cmdline")) else { continue };
        if cmdline.split(|b| *b == 0).any(|arg| arg == cfg_bytes.as_slice()) {
            return Ok(Some(pid));
        }
    }
    Ok(None)
}

#[cfg(not(target_os = "linux"))]
fn scan_proc_for_config(_dir: &Path) -> Result<Option<u32>, String> {
    Err("process scan unavailable on this platform".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_probe_injection_true_false_err() {
        let dir = Path::new("/tmp/nonexistent-host-state-test");
        assert!(host_instance_running_with(dir, |_| Ok(true)).unwrap());
        assert!(!host_instance_running_with(dir, |_| Ok(false)).unwrap());
        assert!(host_instance_running_with(dir, |_| Err("probe failed".into())).is_err());
    }
}
