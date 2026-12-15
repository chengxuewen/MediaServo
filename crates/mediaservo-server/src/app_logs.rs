//! Single-source server app names + text-log path derivation (Phase S ruling 12).
//! Renderer (`render_oxfile`), janitor and warden all derive the guarded
//! `.out.log`/`.err.log` set from the same discovery functions.

use std::path::{Path, PathBuf};

use mediaservo_common::brand;

pub fn server_product() -> String {
    format!("{}server", brand::media_brand().bin_prefix)
}
pub fn server_web_app() -> String {
    format!("{}web", brand::media_brand().bin_prefix)
}
pub fn server_diag_product() -> String {
    format!("{}server-diag", brand::media_brand().bin_prefix)
}
pub const WEAKNET_APP: &str = "weaknet-serve";

pub fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

pub fn discover_weaknet_bin(dir_bin: &Path) -> Option<PathBuf> {
    let exe = std::env::consts::EXE_SUFFIX;
    let branded = format!("{}weaknet{exe}", brand::media_brand().bin_prefix);
    let upstream = format!("mediaservo-weaknet{exe}");
    [branded.as_str(), upstream.as_str()]
        .into_iter()
        .map(|n| dir_bin.join(n))
        .find(|p| p.is_file() && is_executable(p))
}

pub fn discover_server_diag_bin(dir_bin: &Path) -> Option<PathBuf> {
    let exe = std::env::consts::EXE_SUFFIX;
    let branded = format!("{}{exe}", server_diag_product());
    let cargo = format!("server-diag{exe}");
    [branded.as_str(), cargo.as_str()]
        .into_iter()
        .map(|n| dir_bin.join(n))
        .find(|p| p.is_file() && is_executable(p))
}

/// App log file base names for the current instance layout: always server +
/// web; weaknet and server-diag conditionally when their binaries are present.
pub fn app_log_names(instance_dir: &Path, diag_present: bool) -> Vec<String> {
    let bin = instance_dir.join("bin");
    let mut names = vec![server_product(), server_web_app()];
    if discover_weaknet_bin(&bin).is_some() {
        names.push(WEAKNET_APP.to_string());
    }
    if diag_present && discover_server_diag_bin(&bin).is_some() {
        names.push(server_diag_product());
    }
    names
}

/// Guarded text-log paths (both `.out.log` and `.err.log` for every app).
pub fn app_log_paths(instance_dir: &Path, log_dir: &str, diag_present: bool) -> Vec<PathBuf> {
    app_log_names(instance_dir, diag_present)
        .into_iter()
        .flat_map(|name| {
            [
                PathBuf::from(format!("{log_dir}/{name}.out.log")),
                PathBuf::from(format!("{log_dir}/{name}.err.log")),
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn app_logs_cover_conditional_apps_out_and_err() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for n in [server_product(), "mediaservo-weaknet".to_string(), server_diag_product()] {
            let p = bin.join(n);
            std::fs::write(&p, b"#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let log_dir = root.join("run/logs").to_string_lossy().into_owned();
        let paths = app_log_paths(root, &log_dir, true);
        // server + web + weaknet + server-diag, each .out.log + .err.log = 8
        assert_eq!(paths.len(), 8, "{paths:?}");
        let names: Vec<String> =
            paths.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        for app in
            [server_product(), server_web_app(), "weaknet-serve".to_string(), server_diag_product()]
        {
            assert!(names.contains(&format!("{app}.out.log")), "missing out {app}");
            assert!(names.contains(&format!("{app}.err.log")), "missing err {app}");
        }
    }
}
