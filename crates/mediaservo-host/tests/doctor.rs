//! Tests for the `host doctor` subcommand (Task A3).
//!
//! Asserts the three checks (oxmgr available / host.yaml parseable / oxfile generatable) and
//! the semantics that exit code = number of failed checks. Environment independence: whether oxmgr is
//! on PATH is probed by the test and the expected exit code follows the probe (holds in CI without oxmgr).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, NodeAcl, NodeId, Role, TokenFile,
};
use pkcs8::{DecodePrivateKey, EncodePublicKey};

fn host_bin() -> &'static str {
    env!("CARGO_BIN_EXE_mediaservo-host")
}

fn init_instance(dir: &Path) {
    let out = Command::new(host_bin()).arg("init").arg(dir).output().unwrap();
    assert!(out.status.success(), "init failed: {}", String::from_utf8_lossy(&out.stderr));
}

fn write_legacy_pusher_token(dir: &Path, rel: &str) {
    let pem = std::fs::read(dir.join("etc/link/signing.pem")).expect("signing.pem");
    let sk = Ed25519SigningKey::from_pem(&pem);
    let dalek = ed25519_dalek::SigningKey::from_pkcs8_pem(&String::from_utf8_lossy(&pem))
        .expect("pkcs8 key");
    let mut acl = NodeAcl::for_role(NodeId::new("host-streamer-legacy"), Role::Pusher);
    acl.publish_allow = vec!["camera/cam0".into()];
    acl.subscribe_allow = vec!["camera/cam0".into(), "vision/cam0".into()];
    let token = CapabilityToken::sign_with_wire_versions(&acl, 3600, &sk, vec![0, 1]).unwrap();
    let vk_pem = dalek.verifying_key().to_public_key_pem(pkcs8::LineEnding::LF).unwrap();
    let vk = Ed25519VerifyingKey::from_pem(vk_pem.as_bytes());
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&path, TokenFile::encode(&token, &vk)).unwrap();
}

fn fake_oxmgr_dir(name: &str, running: bool) -> PathBuf {
    let base = tmp_dir(name);
    let bin = base.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let ns = mediaservo_common::brand::media_brand().namespace;
    let list_json = if running {
        format!(r#"[{{"namespace":"{ns}","name":"msrtc-agent","status":"running","pid":12345}}]"#)
    } else {
        "[]".to_string()
    };
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'oxmgr 0.7.0'; exit 0; fi\nif [ \"$1\" = \"list\" ]; then echo '{list_json}'; exit 0; fi\nexit 0\n"
    );
    let path = bin.join("oxmgr");
    std::fs::write(&path, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin
}

fn run_doctor_path(dir: &Path, extra_args: &[&str], bin_dir: Option<&Path>) -> Output {
    let mut cmd = Command::new(host_bin());
    cmd.arg("doctor");
    for a in extra_args {
        cmd.arg(a);
    }
    cmd.arg(dir);
    if let Some(bin) = bin_dir {
        let old = std::env::var("PATH").unwrap_or_default();
        cmd.env("PATH", format!("{}:{old}", bin.display()));
    }
    cmd.output().unwrap()
}

fn backup_dirs(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir.join("etc"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().unwrap_or_default().to_string_lossy().starts_with("link.bak-"))
        .collect()
}

fn tmp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("host-doctor-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("etc")).unwrap();
    d
}

fn run_doctor(dir: &PathBuf) -> std::process::Output {
    Command::new(host_bin()).arg("doctor").arg(dir).output().unwrap()
}

/// oxmgr presence probe (a successful spawn means executable, regardless of how oxmgr answers the args).
fn oxmgr_present() -> bool {
    Command::new("oxmgr").arg("--version").output().is_ok()
}

#[test]
fn doctor_healthy_dir_checks_pass() {
    // With oxmgr missing (e.g. CI) the all-healthy assertion is meaningless -> skip; config checks stay independent.
    if !oxmgr_present() {
        return;
    }
    let dir = tmp_dir("healthy");
    std::fs::write(dir.join("etc").join("host.yaml"), "{}\n").unwrap();
    let out = run_doctor(&dir);
    assert!(
        out.status.success(),
        "doctor should exit 0, got {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    for needle in ["[ok] oxmgr", "[ok] host.yaml", "[ok] oxfile"] {
        assert!(stdout.contains(needle), "stdout missing {needle}:\n{stdout}");
    }
}

#[test]
fn doctor_broken_config_counts_failures() {
    // Syntactically broken host.yaml: checks 2/3 always fail -> exit code = 2 + (oxmgr missing ? 1 : 0).
    let dir = tmp_dir("broken");
    std::fs::write(dir.join("etc").join("host.yaml"), "[host\nbroken yaml").unwrap();
    let out = run_doctor(&dir);
    let expected = if oxmgr_present() { 2 } else { 3 };
    assert_eq!(
        out.status.code(),
        Some(expected),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // Output must mark each failed check with a reason (this assertion fails on old binaries without the doctor subcommand)
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("[fail] host.yaml"),
        "stdout missing host.yaml failure marker:\n{stdout}"
    );
    assert!(stdout.contains("[fail] oxfile"), "stdout missing oxfile failure marker:\n{stdout}");
}

#[test]
fn doctor_missing_config_counts_both_config_failures() {
    // Empty etc/ (no host.yaml): checks 2/3 both fail, each printing one [fail] marker ->
    // exit code = 2 + (oxmgr missing ? 1 : 0), matching the printed failure count.
    let dir = tmp_dir("missing"); // tmp_dir only creates etc/, writes no host.yaml
    let out = run_doctor(&dir);
    let expected = if oxmgr_present() { 2 } else { 3 };
    assert_eq!(
        out.status.code(),
        Some(expected),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("[fail] failed to read"),
        "stdout missing read-failure marker:\n{stdout}"
    );
    assert!(stdout.contains("[fail] oxfile"), "stdout missing oxfile failure marker:\n{stdout}");
}

#[test]
fn doctor_broken_config_keeps_existing_exit_count() {
    let dir = tmp_dir("broken-token-skip");
    std::fs::write(dir.join("etc").join("host.yaml"), "[host\nbroken yaml").unwrap();
    let out = run_doctor(&dir);
    let expected = if oxmgr_present() { 2 } else { 3 };
    assert_eq!(out.status.code(), Some(expected), "broken-config exit count must not change");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("token ACL check skipped (config/roster unavailable"),
        "roster-unavailable branch must skip without extra fail:\n{stdout}"
    );
}

#[test]
fn doctor_stale_referenced_token_fails() {
    let fresh = tempfile::tempdir().unwrap();
    init_instance(fresh.path());
    let healthy_code = run_doctor_path(fresh.path(), &[], None).status.code().unwrap_or(-1);

    let dir = tempfile::tempdir().unwrap();
    init_instance(dir.path());
    write_legacy_pusher_token(dir.path(), "etc/link/cam0-stream.token");
    let out = run_doctor_path(dir.path(), &[], None);
    assert_eq!(
        out.status.code(),
        Some(healthy_code + 1),
        "stale referenced token must add exactly one failure:\nstdout:{}\nstderr:{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let text =
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("token renew"), "missing repair hint:\n{text}");
}

#[test]
fn doctor_unreferenced_stale_token_warns_only() {
    let fresh = tempfile::tempdir().unwrap();
    init_instance(fresh.path());
    let healthy_code = run_doctor_path(fresh.path(), &[], None).status.code().unwrap_or(-1);

    let dir = tempfile::tempdir().unwrap();
    init_instance(dir.path());
    write_legacy_pusher_token(dir.path(), "etc/link/unreferenced-old.token");
    let out = run_doctor_path(dir.path(), &[], None);
    assert_eq!(
        out.status.code(),
        Some(healthy_code),
        "unreferenced stale token must not fail doctor"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("[warn] unreferenced stale token"), "{stdout}");
}

#[test]
fn doctor_fix_refuses_while_host_running() {
    let dir = tempfile::tempdir().unwrap();
    init_instance(dir.path());
    write_legacy_pusher_token(dir.path(), "etc/link/cam0-stream.token");
    let token_path = dir.path().join("etc/link/cam0-stream.token");
    let before = std::fs::read(&token_path).unwrap();
    let fake = fake_oxmgr_dir("fix-running", true);
    let out = run_doctor_path(dir.path(), &["--fix"], Some(&fake));
    assert!(!out.status.success(), "doctor --fix while running must fail");
    let text =
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("host is running") && text.contains("stop"), "{text}");
    assert_eq!(
        std::fs::read(&token_path).unwrap(),
        before,
        "running refusal must not write tokens"
    );
    assert!(backup_dirs(dir.path()).is_empty(), "running refusal must not create backup");
}

#[test]
fn doctor_fix_repairs_stopped_instance() {
    let dir = tempfile::tempdir().unwrap();
    init_instance(dir.path());
    write_legacy_pusher_token(dir.path(), "etc/link/cam0-stream.token");
    write_legacy_pusher_token(dir.path(), "etc/link/unreferenced-old.token");
    let orphan_path = dir.path().join("etc/link/unreferenced-old.token");
    let orphan_before = std::fs::read(&orphan_path).unwrap();
    let fake = fake_oxmgr_dir("fix-stopped", false);
    let out = run_doctor_path(dir.path(), &["--fix"], Some(&fake));
    assert!(
        out.status.success(),
        "doctor --fix on stopped host must succeed:\nstdout:{}\nstderr:{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let backups = backup_dirs(dir.path());
    assert_eq!(backups.len(), 1, "expected one backup: {backups:?}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&backups[0]).unwrap().permissions().mode() & 0o777, 0o700);
    }
    assert_eq!(
        std::fs::read(&orphan_path).unwrap(),
        orphan_before,
        "doctor --fix must not rewrite unreferenced tokens"
    );
    let bytes = std::fs::read(dir.path().join("etc/link/cam0-stream.token")).unwrap();
    let (_vk, token) = TokenFile::decode(&bytes).unwrap();
    let claims = token.verify(&_vk).unwrap();
    assert!(claims.acl.publish_allow.contains(&"video/raw/cam0".to_string()));
    let again = run_doctor_path(dir.path(), &[], Some(&fake));
    assert!(
        again.status.success(),
        "doctor after fix must pass:\nstdout:{}\nstderr:{}",
        String::from_utf8_lossy(&again.stdout),
        String::from_utf8_lossy(&again.stderr)
    );
    assert!(String::from_utf8_lossy(&again.stdout).contains("[ok] link token ACL fresh"));
}
