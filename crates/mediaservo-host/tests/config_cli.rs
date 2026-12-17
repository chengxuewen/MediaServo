//! Host `config migrate` / `config validate` CLI tests (host-config-unification
//! Phase 3 / T5). Drives the real binary against temp instances.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_mediaservo-host")
}

fn write_instance(root: &Path, main: &str, legacy: Option<&str>) -> (PathBuf, PathBuf) {
    let etc = root.join("etc");
    std::fs::create_dir_all(&etc).unwrap();
    let main_path = etc.join("host.yaml");
    let legacy_path = etc.join("diag.runtime.yaml");
    std::fs::write(&main_path, main).unwrap();
    if let Some(l) = legacy {
        std::fs::write(&legacy_path, l).unwrap();
    }
    (main_path, legacy_path)
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(bin()).args(args).output().expect("run host cli");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

const MAIN_NO_RUNTIME: &str = "sources: []\nstreams: []\ndiag:\n  enabled: true\n";
const MAIN_RUNTIME_INFO: &str =
    "sources: []\nstreams: []\ndiag:\n  enabled: true\n  runtime:\n    log_level: info\n";
const MAIN_RUNTIME_DEBUG: &str =
    "sources: []\nstreams: []\ndiag:\n  enabled: true\n  runtime:\n    log_level: debug\n";

fn has_file_with_prefix(dir: &Path, prefix: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.file_name().unwrap_or_default().to_string_lossy().starts_with(prefix))
}

#[test]
fn migrate_dry_run_prints_diff_and_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (main_path, legacy_path) =
        write_instance(tmp.path(), MAIN_NO_RUNTIME, Some("log_level: debug\n"));
    let (code, stdout, stderr) =
        run(&["config", "migrate", tmp.path().to_str().unwrap()]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("dry-run"), "{stdout}");
    assert!(stdout.contains("log_level"), "{stdout}");
    assert!(legacy_path.exists(), "dry-run must not rename legacy");
    assert_eq!(std::fs::read_to_string(&main_path).unwrap(), MAIN_NO_RUNTIME);
    assert!(has_file_with_prefix(&tmp.path().join("etc"), "host.yaml.bak-").is_none());
}

#[test]
fn migrate_yes_merges_and_archives_legacy() {
    let tmp = tempfile::tempdir().unwrap();
    let (main_path, legacy_path) =
        write_instance(tmp.path(), MAIN_NO_RUNTIME, Some("log_level: debug\n"));
    let (code, stdout, stderr) =
        run(&["config", "migrate", tmp.path().to_str().unwrap(), "--yes"]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(!legacy_path.exists(), "legacy renamed");
    let etc = tmp.path().join("etc");
    assert!(has_file_with_prefix(&etc, "host.yaml.bak-").is_some(), "backup created");
    assert!(
        has_file_with_prefix(&etc, "diag.runtime.yaml.legacy.").is_some(),
        "legacy archive named .legacy.<timestamp>"
    );
    let text = std::fs::read_to_string(&main_path).unwrap();
    let doc: serde_yaml::Value = serde_yaml::from_str(&text).unwrap();
    let rt = mediaservo_diag::config::extract_diag_runtime(&doc).unwrap();
    assert_eq!(rt.log_level, "debug");
    assert!(doc.get("diag").unwrap().get("enabled").is_some());
}

#[test]
fn migrate_conflict_refused_by_default_and_prefer_flags_work() {
    let tmp = tempfile::tempdir().unwrap();
    let (main_path, legacy_path) =
        write_instance(tmp.path(), MAIN_RUNTIME_INFO, Some("log_level: debug\n"));
    let (code, stdout, _) = run(&["config", "migrate", tmp.path().to_str().unwrap()]);
    assert_ne!(code, 0, "conflict dry-run exits non-zero");
    assert!(stdout.contains("conflict"), "{stdout}");
    assert!(stdout.contains("log_level"), "{stdout}");
    let (code, stdout, _) =
        run(&["config", "migrate", tmp.path().to_str().unwrap(), "--yes"]);
    assert_ne!(code, 0, "conflict --yes refused by default: {stdout}");
    assert!(legacy_path.exists());
    assert_eq!(std::fs::read_to_string(&main_path).unwrap(), MAIN_RUNTIME_INFO);

    // prefer-main keeps main runtime and archives legacy
    let (code, stdout, stderr) = run(&[
        "config",
        "migrate",
        tmp.path().to_str().unwrap(),
        "--yes",
        "--prefer-main",
    ]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(!legacy_path.exists());
    let doc: serde_yaml::Value =
        serde_yaml::from_str(&std::fs::read_to_string(&main_path).unwrap()).unwrap();
    assert_eq!(
        mediaservo_diag::config::extract_diag_runtime(&doc).unwrap().log_level,
        "info"
    );

    // fresh tree for prefer-legacy
    let tmp2 = tempfile::tempdir().unwrap();
    let (main2, legacy2) =
        write_instance(tmp2.path(), MAIN_RUNTIME_INFO, Some("log_level: debug\n"));
    let (code, stdout, stderr) = run(&[
        "config",
        "migrate",
        tmp2.path().to_str().unwrap(),
        "--yes",
        "--prefer-legacy",
    ]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(!legacy2.exists());
    let doc: serde_yaml::Value =
        serde_yaml::from_str(&std::fs::read_to_string(&main2).unwrap()).unwrap();
    assert_eq!(
        mediaservo_diag::config::extract_diag_runtime(&doc).unwrap().log_level,
        "debug"
    );
}

#[test]
fn migrate_identical_both_yes_backs_up_and_archives() {
    let tmp = tempfile::tempdir().unwrap();
    let (main_path, legacy_path) =
        write_instance(tmp.path(), MAIN_RUNTIME_DEBUG, Some("log_level: debug\n"));
    let (code, stdout, stderr) =
        run(&["config", "migrate", tmp.path().to_str().unwrap(), "--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(!legacy_path.exists());
    let etc = tmp.path().join("etc");
    assert!(has_file_with_prefix(&etc, "host.yaml.bak-").is_some());
    assert!(has_file_with_prefix(&etc, "diag.runtime.yaml.legacy.").is_some());
    assert_eq!(std::fs::read_to_string(&main_path).unwrap(), MAIN_RUNTIME_DEBUG);
}

#[test]
fn migrate_validation_failure_leaves_files_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let bad_main = "sources: []\nstreams: []\ndiag:\n  bogus_static: 1\n";
    let (main_path, legacy_path) =
        write_instance(tmp.path(), bad_main, Some("log_level: debug\n"));
    let before_main = std::fs::read(&main_path).unwrap();
    let before_legacy = std::fs::read(&legacy_path).unwrap();
    let (code, stdout, _) =
        run(&["config", "migrate", tmp.path().to_str().unwrap(), "--yes"]);
    assert_ne!(code, 0, "invalid main must refuse: {stdout}");
    assert_eq!(std::fs::read(&main_path).unwrap(), before_main);
    assert_eq!(std::fs::read(&legacy_path).unwrap(), before_legacy);
    assert!(has_file_with_prefix(&tmp.path().join("etc"), "host.yaml.bak-").is_none());

    // Invalid legacy runtime also refuses without writing.
    let tmp2 = tempfile::tempdir().unwrap();
    let (m2, l2) = write_instance(
        tmp2.path(),
        MAIN_NO_RUNTIME,
        Some("sample_interval_secs: 0\n"),
    );
    let (code, stdout, _) =
        run(&["config", "migrate", tmp2.path().to_str().unwrap(), "--yes"]);
    assert_ne!(code, 0, "{stdout}");
    assert!(l2.exists());
    assert_eq!(std::fs::read_to_string(&m2).unwrap(), MAIN_NO_RUNTIME);
}

#[test]
fn migrate_noop_when_main_only() {
    let tmp = tempfile::tempdir().unwrap();
    let (main_path, _) = write_instance(tmp.path(), MAIN_RUNTIME_INFO, None);
    let (code, stdout, stderr) =
        run(&["config", "migrate", tmp.path().to_str().unwrap(), "--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert_eq!(std::fs::read_to_string(&main_path).unwrap(), MAIN_RUNTIME_INFO);
    assert!(has_file_with_prefix(&tmp.path().join("etc"), "host.yaml.bak-").is_none());
}

#[cfg(unix)]
#[test]
fn migrate_temp_write_failure_rolls_back_originals() {
    use std::os::unix::fs::PermissionsExt;
    // Root bypasses DAC permissions; skip the permission-failure assertion there.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (main_path, legacy_path) =
        write_instance(tmp.path(), MAIN_NO_RUNTIME, Some("log_level: debug\n"));
    let before_main = std::fs::read(&main_path).unwrap();
    let before_legacy = std::fs::read(&legacy_path).unwrap();
    let etc = tmp.path().join("etc");
    let orig_mode = std::fs::metadata(&etc).unwrap().permissions().mode();
    std::fs::set_permissions(&etc, std::fs::Permissions::from_mode(0o555)).unwrap();
    let (code, stdout, stderr) =
        run(&["config", "migrate", tmp.path().to_str().unwrap(), "--yes"]);
    std::fs::set_permissions(&etc, std::fs::Permissions::from_mode(orig_mode & 0o777)).unwrap();
    assert_ne!(code, 0, "write must fail on read-only dir: {stdout}\n{stderr}");
    assert_eq!(std::fs::read(&main_path).unwrap(), before_main);
    assert_eq!(std::fs::read(&legacy_path).unwrap(), before_legacy);
}

#[test]
fn validate_reports_static_and_runtime_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let (main_path, legacy_path) =
        write_instance(tmp.path(), MAIN_RUNTIME_INFO, None);
    let (code, stdout, stderr) =
        run(&["config", "validate", tmp.path().to_str().unwrap()]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(stdout.contains("static: ok"), "{stdout}");
    assert!(stdout.contains("diag.static: ok"), "{stdout}");
    assert!(stdout.contains("diag.runtime: ok (source=file)"), "{stdout}");
    assert!(stdout.contains("legacy runtime: absent"), "{stdout}");

    // conflicting legacy: main still wins, conflict warning printed
    std::fs::write(&legacy_path, "log_level: debug\n").unwrap();
    let (code, stdout, _) = run(&["config", "validate", tmp.path().to_str().unwrap()]);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("diag.runtime: ok (source=file)"), "{stdout}");
    assert!(stdout.contains("conflict"), "{stdout}");
    assert!(stdout.contains("legacy runtime: present"), "{stdout}");

    // invalid runtime fails validation
    std::fs::write(
        &main_path,
        "sources: []\nstreams: []\ndiag:\n  enabled: true\n  runtime:\n    sample_interval_secs: 0\n",
    )
    .unwrap();
    std::fs::remove_file(&legacy_path).unwrap();
    let (code, stdout, _) = run(&["config", "validate", tmp.path().to_str().unwrap()]);
    assert_ne!(code, 0, "{stdout}");
    assert!(stdout.contains("diag.runtime: FAIL"), "{stdout}");
}
