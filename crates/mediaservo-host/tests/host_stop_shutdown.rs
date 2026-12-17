//! T6: ordered `host stop` + host-diag graceful close end-to-end (isolated oxmgr instance).
#![cfg(target_os = "linux")]

mod diag_common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use diag_common::{apply_oxfile, proc_pid, require_oxmgr, wait_until};

fn host_config(slice_secs: u64) -> String {
    format!(
        "diag:\n  out_dir: run/diag\n  slice_duration_secs: {slice_secs}\n  slice_size_bytes: 1048576\n  runtime:\n    log_level: info\n    sample_interval_secs: 1\n    janitor_max_bytes: 1048576\n    janitor_max_generations: 3\n    janitor_period_secs: 30\n    fsync_interval_secs: 1\n"
    )
}

fn free_inst_root(root: &Path) -> PathBuf {
    // Pick an instance path whose derived oxmgr daemon/API ports are free
    // (hostile local environments may run other oxmgr daemons on some ports).
    (0..200)
        .map(|n| root.join(format!("inst-{n}")))
        .find(|inst| {
            let env = mediaservo_host::translate::oxmgr_env(inst);
            ["OXMGR_DAEMON_ADDR", "OXMGR_API_ADDR"].iter().all(|key| {
                env.iter()
                    .find(|(k, _)| k == key)
                    .is_some_and(|(_, addr)| std::net::TcpListener::bind(addr).is_ok())
            })
        })
        .expect("no free oxmgr daemon port in 200 path hashes")
}

fn setup_instance(root: &Path) -> (PathBuf, PathBuf, String) {
    let inst = free_inst_root(root);
    std::fs::create_dir_all(inst.join("etc")).unwrap();
    std::fs::create_dir_all(inst.join("run")).unwrap();
    let cfg_text = host_config(60);
    let cfg = inst.join("etc/host.yaml");
    std::fs::write(&cfg, &cfg_text).unwrap();
    let app = mediaservo_host::translate::expected_process_names(&cfg_text)
        .unwrap()
        .into_iter()
        .find(|n| n.ends_with("diag"))
        .expect("diag app name");
    let oxfile = inst.join("run/oxfile.toml");
    let log = inst.join("run/oxmgr-diag.log");
    let ns = mediaservo_common::brand::media_brand().namespace;
    std::fs::write(
        &oxfile,
        format!(
            "version = 1\n\n[defaults]\nnamespace = \"{ns}\"\nrestart_policy = \"always\"\n\n[[apps]]\nname = \"{app}\"\ncommand = \"{} --config {}\"\nstop_timeout_secs = 5\n\n[apps.logs]\nstdout = \"{}\"\nstderr = \"{}\"\n",
            env!("CARGO_BIN_EXE_host-diag"),
            cfg.display(),
            log.display(),
            log.with_extension("err.log").display()
        ),
    )
    .unwrap();
    (inst, oxfile, app)
}

fn tmp_files(out_dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(out_dir) else { return Vec::new() };
    rd.flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().unwrap_or_default().to_string_lossy().ends_with(".mcap.tmp"))
        .collect()
}

fn mcap_files(out_dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(out_dir) else { return Vec::new() };
    rd.flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy();
            n.ends_with(".mcap") && !n.ends_with(".tmp")
        })
        .collect()
}

fn copy_host_bin(root: &Path) -> PathBuf {
    // Copy beside no sibling `oxmgr` so `oxmgr_cmd()` resolves PATH (the
    // test/CI-pinned 0.7.0), not a stale target/debug/oxmgr artifact.
    let bin = root.join("mediaservo-host-under-test");
    std::fs::copy(env!("CARGO_BIN_EXE_mediaservo-host"), &bin).expect("copy host bin");
    bin
}

fn run_host_stop(bin: &Path, inst: &Path) -> std::process::Output {
    Command::new(bin).args(["stop", inst.to_str().unwrap()]).output().expect("run host stop")
}

#[test]
fn host_stop_closes_diag_tmp_and_exits_zero() {
    if !require_oxmgr() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let host_bin = copy_host_bin(tmp.path());
    let (inst, oxfile, app) = setup_instance(tmp.path());
    let _guard = apply_oxfile(&inst, &[&app], &oxfile);
    let out_dir = inst.join("run/diag");
    assert!(
        wait_until(Duration::from_secs(10), || !tmp_files(&out_dir).is_empty()),
        "host-diag never opened a slice"
    );
    std::thread::sleep(Duration::from_millis(1500));
    let out = run_host_stop(&host_bin, &inst);
    assert!(
        out.status.success(),
        "host stop must succeed: code={:?}\nstdout={}\nstderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        tmp_files(&out_dir).is_empty(),
        "graceful stop must leave no .mcap.tmp: {:?}",
        tmp_files(&out_dir)
    );
    let slices = mcap_files(&out_dir);
    assert!(!slices.is_empty(), "closed slice missing after stop");
    let total: usize = slices
        .iter()
        .map(|p| {
            let f = std::fs::File::open(p).unwrap();
            mcap::io::MessageReader::new(std::io::BufReader::new(f)).filter(Result::is_ok).count()
        })
        .sum();
    assert!(total > 0, "closed slice must carry readable messages");
}

#[test]
fn host_stop_marks_forced_kill_nonzero() {
    if !require_oxmgr() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let host_bin = copy_host_bin(tmp.path());
    let inst = free_inst_root(tmp.path());
    std::fs::create_dir_all(inst.join("etc")).unwrap();
    std::fs::create_dir_all(inst.join("run")).unwrap();
    std::fs::write(inst.join("etc/host.yaml"), "{}\n").unwrap();
    let app = "msrtc-slow-stop";
    let ns = mediaservo_common::brand::media_brand().namespace;
    let oxfile = inst.join("run/oxfile.toml");
    let log = inst.join("run/oxmgr-slow.log");
    std::fs::write(
        &oxfile,
        format!(
            "version = 1\n\n[defaults]\nnamespace = \"{ns}\"\nrestart_policy = \"always\"\n\n[[apps]]\nname = \"{app}\"\ncommand = \"sh -c 'trap \\\"\\\" TERM; sleep 60'\"\nstop_timeout_secs = 5\n\n[apps.logs]\nstdout = \"{}\"\nstderr = \"{}\"\n",
            log.display(),
            log.with_extension("err.log").display()
        ),
    )
    .unwrap();
    let _guard = apply_oxfile(&inst, &[app], &oxfile);
    assert!(
        wait_until(Duration::from_secs(5), || proc_pid(&inst, app).is_some_and(|p| p != 0)),
        "slow app did not start"
    );
    let out = run_host_stop(&host_bin, &inst);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "forced kill must exit non-zero: {stderr}");
    assert!(
        stderr.contains("exceeded 5s stop timeout"),
        "missing forced-kill diagnostic: {stderr}"
    );
}

#[test]
fn host_stop_reports_residual_tmp_nonzero_and_startup_recovery_consumes_it() {
    if !require_oxmgr() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let host_bin = copy_host_bin(tmp.path());
    let (inst, oxfile, app) = setup_instance(tmp.path());
    let _guard = apply_oxfile(&inst, &[&app], &oxfile);
    let out_dir = inst.join("run/diag");
    assert!(
        wait_until(Duration::from_secs(10), || !tmp_files(&out_dir).is_empty()),
        "host-diag never opened a slice"
    );
    std::thread::sleep(Duration::from_millis(1200));
    let fake = out_dir.join("manual-residue.mcap.tmp");
    std::fs::write(&fake, b"not an mcap").unwrap();
    let out = run_host_stop(&host_bin, &inst);
    assert!(
        !out.status.success(),
        "residual .mcap.tmp must make host stop exit non-zero: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("graceful diag shutdown incomplete"),
        "missing residual error: {stderr}"
    );
    assert!(!stderr.contains("query failed"), "daemon query failed instead of stop: {stderr}");
    assert!(fake.exists(), "host stop must not delete the residual itself");

    // T2: next host-diag startup consumes the residual (quarantine for garbage).
    let mut child = Command::new(env!("CARGO_BIN_EXE_host-diag"))
        .args(["--config", inst.join("etc/host.yaml").to_str().unwrap()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn host-diag");
    let consumed = wait_until(Duration::from_secs(8), || {
        !fake.exists() && out_dir.join("quarantine/manual-residue.mcap.tmp").exists()
    });
    let _ = child.kill();
    let _ = child.wait();
    assert!(consumed, "startup recovery did not quarantine the residual .tmp");
}
