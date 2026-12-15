//! I-layer test #2 (ruling 46=A): janitor rotation against a real oxmgr
//! writer (rename -> oxmgr recreates + keeps appending) and the degradation
//! path when a writer holds a persistent fd (no reopen -> `.1` keeps growing).
//!
//! Linux-only.

#![cfg(target_os = "linux")]

mod diag_common;

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use diag_common::{apply_oxfile, require_oxmgr, wait_until};

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn write_instance(root: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let inst = root.join("inst");
    std::fs::create_dir_all(inst.join("etc")).unwrap();
    std::fs::create_dir_all(inst.join("run/logs")).unwrap();
    let config = inst.join("etc/host.yaml");
    let runtime = inst.join("etc/diag.runtime.yaml");
    std::fs::write(
        &config,
        "diag:\n  out_dir: run/diag\n  slice_duration_secs: 6\n  slice_size_bytes: 1048576\n",
    )
    .unwrap();
    std::fs::write(
        &runtime,
        "log_level: info\nsample_interval_secs: 1\njanitor_max_bytes: 65536\njanitor_max_generations: 3\njanitor_period_secs: 1\n",
    )
    .unwrap();
    (config, runtime)
}

fn spawn_host_diag(
    config: &std::path::Path,
    runtime: &std::path::Path,
    log: &std::path::Path,
) -> ChildGuard {
    let out = std::fs::File::create(log).unwrap();
    let err = out.try_clone().unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_host-diag"))
        .arg("--config")
        .arg(config)
        .arg("--runtime")
        .arg(runtime)
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn()
        .expect("spawn host-diag");
    ChildGuard(child)
}

#[test]
fn janitor_rotates_oxmgr_log_and_oxmgr_reopens_new_file() {
    if !require_oxmgr() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (config, runtime) = write_instance(tmp.path());
    let inst = tmp.path().join("inst");
    let log_path = inst.join("run/logs/host-agent.out.log");
    let err_path = inst.join("run/logs/host-agent.err.log");

    let script = inst.join("writer.sh");
    std::fs::write(
        &script,
        "#!/bin/sh\nline=$(head -c 900 /dev/zero | tr '\\0' x)\ni=0\nwhile true; do\n  i=$((i+1))\n  echo \"$i $line\"\n  sleep 0.02\ndone\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let oxfile = inst.join("run/oxfile.toml");
    std::fs::create_dir_all(oxfile.parent().unwrap()).unwrap();
    std::fs::write(
        &oxfile,
        format!(
            "version = 1\n\n[defaults]\nnamespace = \"diag-janitor-itest\"\nrestart_policy = \"always\"\n\n[[apps]]\nname = \"writer\"\ncommand = \"{}\"\n\n[apps.logs]\nstdout = \"{}\"\nstderr = \"{}\"\n",
            script.display(),
            log_path.display(),
            err_path.display()
        ),
    )
    .unwrap();
    let _daemon = apply_oxfile(&inst, &["writer"], &oxfile);
    assert!(
        wait_until(Duration::from_secs(15), || {
            std::fs::metadata(&log_path).map(|m| m.len() > 2000).unwrap_or(false)
        }),
        "oxmgr writer never produced log bytes"
    );

    let diag_log = inst.join("run/diag-selftest.log");
    let _diag = spawn_host_diag(&config, &runtime, &diag_log);

    let gen1 = inst.join("run/logs/host-agent.out.log.1");
    assert!(
        wait_until(Duration::from_secs(15), || gen1.exists()),
        "janitor never rotated the oxmgr-managed log; diag output: {}",
        std::fs::read_to_string(&diag_log).unwrap_or_default()
    );
    // Real oxmgr reopens per line: after rotation the live path must be
    // recreated and keep growing (not a pointer to the already-renamed .1).
    assert!(
        wait_until(Duration::from_secs(10), || {
            std::fs::metadata(&log_path).map(|m| m.len() > 100).unwrap_or(false)
        }),
        "oxmgr did not recreate/grow the live log after janitor rename"
    );
    let text = std::fs::read_to_string(&diag_log).unwrap_or_default();
    assert!(!text.contains("janitor degraded"), "healthy oxmgr reopen must not degrade: {text}");
}

#[test]
fn janitor_degrades_when_writer_keeps_old_fd_open() {
    let tmp = tempfile::tempdir().unwrap();
    let (config, runtime) = write_instance(tmp.path());
    let inst = tmp.path().join("inst");
    let log_path = inst.join("run/logs/host-agent.out.log");
    // Seed over the 64 KiB cap: first janitor cycle rotates immediately.
    let seed = "z".repeat(80_000) + "\n";
    std::fs::write(&log_path, seed).unwrap();

    // A writer holding fd3 open across rename: writes keep landing in .1.
    let writer = Command::new("bash")
        .arg("-c")
        .arg(format!(
            "exec 3>>'{}'; line=$(head -c 900 /dev/zero | tr '\\0' x); i=0; while true; do i=$((i+1)); echo \"$i $line\" >&3; sleep 0.02; done",
            log_path.display()
        ))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn persistent-fd writer");
    let _writer = ChildGuard(writer);

    let diag_log = inst.join("run/diag-selftest.log");
    let _diag = spawn_host_diag(&config, &runtime, &diag_log);

    let saw = wait_until(Duration::from_secs(15), || {
        std::fs::read_to_string(&diag_log).map(|s| s.contains("janitor degraded")).unwrap_or(false)
    });
    let text = std::fs::read_to_string(&diag_log).unwrap_or_default();
    assert!(saw, "persistent-fd writer must trigger degraded warning; output: {text}");
}
