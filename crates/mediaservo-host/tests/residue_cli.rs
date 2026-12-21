//! `residue list/clean` CLI integration tests with real fixture processes
//! (host-config-unification Phase 5 / T10 + T12).

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_mediaservo-host")
}

fn brand_prefix() -> String {
    mediaservo_common::brand::media_brand().app_prefix.to_string()
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(bin()).args(args).output().expect("run host cli");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn instance(root: &Path) -> PathBuf {
    let inst = root.join("inst");
    std::fs::create_dir_all(inst.join("etc")).unwrap();
    std::fs::write(inst.join("etc").join("host.yaml"), "sources: []\nstreams: []\n").unwrap();
    inst
}
/// `--all-owners` scans the real process table, so tests that spawn foreign-owner
/// fixtures or run global cleanup must not overlap each other.
fn all_owners_test_guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn current_home(inst: &Path) -> String {
    let canonical = inst.canonicalize().unwrap_or_else(|_| inst.to_path_buf());
    canonical.join("run").join("oxmgr").to_string_lossy().into_owned()
}

struct Fixture {
    child: Child,
    _dir: tempfile::TempDir,
    path: PathBuf,
    pid: u32,
}

impl Fixture {
    fn spawn(owner: Option<&str>, tag: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join(format!(
            "{}capturer-residue-{}-{tag}",
            brand_prefix(),
            std::process::id()
        ));
        let sleep_src = ["/bin/sleep", "/usr/bin/sleep"]
            .iter()
            .find(|p| Path::new(p).exists())
            .expect("sleep binary");
        std::fs::copy(sleep_src, &fake).unwrap();
        let mut cmd = Command::new(&fake);
        cmd.arg("60");
        match owner {
            Some(o) => {
                cmd.env("OXMGR_HOME", o);
            }
            None => {
                cmd.env_remove("OXMGR_HOME");
            }
        }
        let mut tries = 0;
        let child = loop {
            match cmd.spawn() {
                Ok(child) => break child,
                Err(e) if e.raw_os_error() == Some(26) && tries < 50 => {
                    // ETXTBSY (ExecutableFileBusy) on freshly copied binaries.
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("spawn fixture: {e}"),
            }
        };
        let pid = child.id();
        // Wait until /proc sees the process with the fixture path and starttime.
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Ok(cmdline) = std::fs::read(format!("/proc/{pid}/cmdline"))
                && cmdline.split(|b| *b == 0).next() == Some(fake.as_os_str().as_encoded_bytes())
                && mediaservo_host::conflict::proc_start_time(pid).is_some()
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Self { child, _dir: dir, path: fake, pid }
    }

    fn is_alive(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }

    fn wait_dead(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if !self.is_alive() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn residue_list_is_read_only() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    let mut fx = Fixture::spawn(Some(&home), "ro");
    let before_entries: Vec<_> = std::fs::read_dir(inst.join("etc"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    let (code, stdout, stderr) = run(&["residue", "list", inst.to_str().unwrap()]);
    fx.kill();
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("CURRENT"), "{stdout}");
    assert!(stdout.contains(&format!("pid={}", fx.pid)), "{stdout}");
    assert!(stdout.contains("owner_state="), "{stdout}");
    let after_entries: Vec<_> = std::fs::read_dir(inst.join("etc"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(before_entries.len(), after_entries.len(), "list must not create files");
}

#[test]
fn residue_list_splits_current_and_unknown_warning_sections() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    let mut cur = Fixture::spawn(Some(&home), "cur");
    let mut unknown = Fixture::spawn(None, "unk");
    let (code, stdout, stderr) = run(&["residue", "list", inst.to_str().unwrap()]);
    cur.kill();
    unknown.kill();
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("CURRENT"), "{stdout}");
    assert!(stdout.contains("UNKNOWN OWNER WARNING"), "{stdout}");
    assert!(stdout.contains("not eligible for default clean"), "{stdout}");
    assert!(stdout.contains(&format!("pid={}", cur.pid)), "{stdout}");
    assert!(stdout.contains(&format!("pid={}", unknown.pid)), "{stdout}");
    assert!(stdout.contains("scope=Current"), "{stdout}");
    assert!(stdout.contains("scope=UnknownOwner"), "{stdout}");
    assert!(stdout.contains("owner_state="), "{stdout}");
}

#[test]
fn residue_list_owner_with_live_process_is_active() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    std::fs::create_dir_all(&home).unwrap();
    let mut fx = Fixture::spawn(Some(&home), "active");
    let (code, stdout, stderr) = run(&["residue", "list", inst.to_str().unwrap()]);
    fx.kill();
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("owner_state=Active"), "{stdout}");
    assert!(stdout.contains(&format!("pid={}", fx.pid)), "{stdout}");
}

#[test]
fn residue_list_shows_owner_state_fields() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    let mut fx = Fixture::spawn(Some(&home), "state");
    let (code, stdout, _) = run(&["residue", "list", inst.to_str().unwrap()]);
    fx.kill();
    assert_eq!(code, 0);
    assert!(stdout.contains("owner_state=Missing"), "{stdout}");
}

#[test]
fn residue_list_unknown_owner_warns_and_excluded_from_clean() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let mut fx = Fixture::spawn(None, "unkonly");
    let (code, stdout, stderr) = run(&["residue", "list", inst.to_str().unwrap()]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(stdout.contains("UNKNOWN OWNER WARNING"), "{stdout}");
    assert!(stdout.contains("not eligible for default clean"), "{stdout}");
    assert!(stdout.contains(&format!("pid={}", fx.pid)), "{stdout}");
    fx.kill();
}

#[test]
fn residue_clean_unknown_owner_not_default_cleaned() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let mut fx = Fixture::spawn(None, "unkclean");
    let (code, stdout, stderr) =
        run(&["residue", "clean", inst.to_str().unwrap(), "--yes"]);
    let alive = fx.is_alive();
    fx.kill();
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(alive, "unknown-owned process must never be default-cleaned");
    assert!(stdout.contains("no residue targets"), "{stdout}");
}

#[test]
fn residue_clean_without_yes_is_dry_run() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    let mut fx = Fixture::spawn(Some(&home), "dry");
    let (code, stdout, stderr) = run(&["residue", "clean", inst.to_str().unwrap()]);
    let alive = fx.is_alive();
    fx.kill();
    assert_ne!(code, 0, "dry-run with targets exits non-zero: {stdout}\n{stderr}");
    assert!(stdout.contains("dry-run"), "{stdout}");
    assert!(stdout.contains(&format!("pid={}", fx.pid)), "{stdout}");
    assert!(alive, "dry-run must not signal");
}

#[test]
fn residue_clean_current_scope_terminates_fixture() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    let mut fx = Fixture::spawn(Some(&home), "kill");
    let (code, stdout, stderr) =
        run(&["residue", "clean", inst.to_str().unwrap(), "--yes"]);
    let dead = fx.wait_dead(Duration::from_secs(5));
    if !dead {
        fx.kill();
    }
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(dead, "fixture must be terminated: {stdout}\n{stderr}");
    assert!(stdout.contains(&format!("terminated pid {}", fx.pid)), "{stdout}");
}

#[test]
fn residue_clean_owner_filter_only_targets_owner() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let other = tempfile::tempdir().unwrap();
    let owner_a = other.path().join("owner-a/run/oxmgr").to_string_lossy().into_owned();
    let owner_b = other.path().join("owner-b/run/oxmgr").to_string_lossy().into_owned();
    let mut fx_a = Fixture::spawn(Some(&owner_a), "oa");
    let mut fx_b = Fixture::spawn(Some(&owner_b), "ob");
    let (code, stdout, stderr) = run(&[
        "residue",
        "clean",
        inst.to_str().unwrap(),
        "--owner",
        &owner_a,
        "--yes",
    ]);
    let dead_a = fx_a.wait_dead(Duration::from_secs(5));
    let alive_b = fx_b.is_alive();
    if !dead_a {
        fx_a.kill();
    }
    fx_b.kill();
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(dead_a, "owner A fixture must be terminated");
    assert!(alive_b, "owner B fixture must be untouched");
}
#[test]
fn residue_all_owners_list_is_read_only_and_groups_every_owner() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    let other = tempfile::tempdir().unwrap();
    let foreign = other.path().join("owner-a/run/oxmgr").to_string_lossy().into_owned();
    let mut cur = Fixture::spawn(Some(&home), "aocur");
    let mut fx = Fixture::spawn(Some(&foreign), "aofor");
    let mut unk = Fixture::spawn(None, "aounk");
    let (code, stdout, stderr) =
        run(&["residue", "list", inst.to_str().unwrap(), "--all-owners"]);
    let all_alive = cur.is_alive() && fx.is_alive() && unk.is_alive();
    cur.kill();
    fx.kill();
    unk.kill();
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(all_alive, "all-owners list must be read-only");
    assert!(stdout.contains("CURRENT"), "{stdout}");
    assert!(
        stdout.contains(&format!("OWNER {foreign} (owner_state=Missing, processes=1)")),
        "{stdout}"
    );
    assert!(stdout.contains(&format!("pid={}", fx.pid)), "{stdout}");
    assert!(stdout.contains("scope=ForeignOwner"), "{stdout}");
    assert!(stdout.contains("UNKNOWN OWNER WARNING"), "{stdout}");
}
#[test]
fn residue_all_owners_clean_dry_run_does_not_signal() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let other = tempfile::tempdir().unwrap();
    let foreign = other.path().join("owner-a/run/oxmgr").to_string_lossy().into_owned();
    let mut fx = Fixture::spawn(Some(&foreign), "aodry");
    let (code, stdout, stderr) =
        run(&["residue", "clean", inst.to_str().unwrap(), "--all-owners"]);
    let alive = fx.is_alive();
    fx.kill();
    assert_ne!(code, 0, "dry-run with targets nonzero: {stdout}\n{stderr}");
    assert!(alive, "dry-run must not signal");
    assert!(stdout.contains("dry-run"), "{stdout}");
    assert!(stdout.contains(&foreign), "{stdout}");
    assert!(stdout.contains(&format!("pid={}", fx.pid)), "{stdout}");
    assert!(stdout.contains("no signal sent"), "{stdout}");
}
#[test]
fn residue_all_owners_clean_foreign_only_leaves_current_and_unknown_alive() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    let other = tempfile::tempdir().unwrap();
    let foreign_a = other.path().join("owner-a/run/oxmgr").to_string_lossy().into_owned();
    let foreign_b = other.path().join("owner-b/run/oxmgr").to_string_lossy().into_owned();
    let mut cur = Fixture::spawn(Some(&home), "aoycur");
    let mut a = Fixture::spawn(Some(&foreign_a), "aoya");
    let mut b = Fixture::spawn(Some(&foreign_b), "aoyb");
    let mut unk = Fixture::spawn(None, "aoyunk");
    let (code, stdout, stderr) =
        run(&["residue", "clean", inst.to_str().unwrap(), "--all-owners", "--yes"]);
    let dead_a = a.wait_dead(Duration::from_secs(5));
    let dead_b = b.wait_dead(Duration::from_secs(5));
    let cur_alive = cur.is_alive();
    let unk_alive = unk.is_alive();
    if !dead_a {
        a.kill();
    }
    if !dead_b {
        b.kill();
    }
    cur.kill();
    unk.kill();
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(dead_a && dead_b, "foreign owners must be cleaned: {stdout}\n{stderr}");
    assert!(cur_alive, "current owner must be skipped: {stdout}");
    assert!(unk_alive, "unknown owner must never be auto-cleaned: {stdout}");
    assert!(stdout.contains("skipped current owner"), "{stdout}");
    assert!(stdout.contains(&format!("terminated pid {}", a.pid)), "{stdout}");
}
#[test]
fn residue_all_owners_rejects_owner_flag_conflict() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let (code, _, stderr) = run(&[
        "residue",
        "list",
        inst.to_str().unwrap(),
        "--all-owners",
        "--owner",
        "/tmp/owner/run/oxmgr",
    ]);
    assert_ne!(code, 0);
    assert!(stderr.contains("mutually exclusive"), "stderr={stderr}");
}

#[test]
fn residue_owner_match_normalizes_trailing_slash_and_dot_segments() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let other = tempfile::tempdir().unwrap();
    let owner = other.path().join("owned/run/oxmgr");
    let owner_str = owner.to_string_lossy().into_owned();
    let alias = other.path().join("alias");
    std::os::unix::fs::symlink(&owner, &alias).unwrap();
    // Survivor carries a trailing-slash raw owner; CLI --owner uses dot segments.
    let raw_env = format!("{owner_str}/");
    let mut fx = Fixture::spawn(Some(&raw_env), "norm");
    let dotted = format!("{owner_str}/./sub/../");
    let (code, stdout, stderr) = run(&[
        "residue",
        "list",
        inst.to_str().unwrap(),
        "--owner",
        &dotted,
    ]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains(&format!("pid={}", fx.pid)), "{stdout}");
    assert!(stdout.contains("owner_state=Missing"), "{stdout}");

    // Symlink alias is NOT auto-resolved: must not match.
    let (code2, stdout2, stderr2) = run(&[
        "residue",
        "list",
        inst.to_str().unwrap(),
        "--owner",
        alias.to_str().unwrap(),
    ]);
    fx.kill();
    assert_eq!(code2, 0, "stdout={stdout2}\nstderr={stderr2}");
    assert!(
        !stdout2.contains(&format!("pid={}", fx.pid)),
        "symlink alias must not match: {stdout2}"
    );
}

#[test]
fn residue_owner_rejects_relative_or_root() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let dir_s = inst.to_str().unwrap();
    for bad in ["relative/path", "/", ""] {
        let (code, _, stderr) =
            run(&["residue", "list", dir_s, "--owner", bad]);
        assert_ne!(code, 0, "owner {bad:?} must be rejected");
        assert!(stderr.contains("invalid --owner"), "stderr={stderr}");
    }
}

#[test]
fn residue_clean_no_targets_exits_zero() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let (code, stdout, stderr) =
        run(&["residue", "clean", inst.to_str().unwrap(), "--yes"]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("no residue targets"), "{stdout}");
}

#[test]
fn residue_clean_no_targets_unknown_owner_warns_and_exits_zero() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    // Existing non-directory owner path => probe reports Unknown, no targets.
    std::fs::create_dir_all(inst.join("run")).unwrap();
    std::fs::write(&home, "not a directory").unwrap();
    let (code, stdout, stderr) =
        run(&["residue", "clean", inst.to_str().unwrap(), "--yes"]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("WARN") && stdout.contains("Unknown"), "{stdout}");
    assert!(stdout.contains("no residue targets"), "{stdout}");
}

#[test]
fn residue_cli_current_unknown_state_refuses_and_allow_live_owner_overrides() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    // Owner path exists but is not a directory => probe reports Unknown
    // deterministically (independent of any oxmgr binary on the machine).
    std::fs::create_dir_all(inst.join("run")).unwrap();
    std::fs::write(&home, "not a directory").unwrap();
    let mut fx = Fixture::spawn(Some(&home), "unkstate");
    let (code, stdout, stderr) =
        run(&["residue", "clean", inst.to_str().unwrap(), "--yes"]);
    let alive = fx.is_alive();
    assert_ne!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("refused") && stdout.contains("Unknown"), "{stdout}");
    assert!(alive, "unknown owner state must refuse default clean");

    let (code2, stdout2, stderr2) = run(&[
        "residue",
        "clean",
        inst.to_str().unwrap(),
        "--yes",
        "--allow-live-owner",
    ]);
    let dead = fx.wait_dead(Duration::from_secs(5));
    if !dead {
        fx.kill();
    }
    assert_eq!(code2, 0, "stdout={stdout2}\nstderr={stderr2}");
    assert!(stdout2.contains("WARN"), "{stdout2}");
    assert!(dead, "explicit override must terminate fixture");
}

#[test]
fn residue_clean_owner_missing_or_idle_allowed_cli() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    let mut fx = Fixture::spawn(Some(&home), "missingok");
    let (code, stdout, stderr) =
        run(&["residue", "clean", inst.to_str().unwrap(), "--yes"]);
    let dead = fx.wait_dead(Duration::from_secs(5));
    if !dead {
        fx.kill();
    }
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(dead);
}

#[test]
fn foreign_owner_with_shared_bin_path_is_not_current_residue() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    let other = tempfile::tempdir().unwrap();
    let bin_dir = other.path().join("out/host/bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let fake = bin_dir.join(format!(
        "{}capturer-shared-{}",
        brand_prefix(),
        std::process::id()
    ));
    std::fs::copy("/bin/sleep", &fake).unwrap();
    let foreign_home = other.path().join("foreign/run/oxmgr");
    let mut tries = 0;
    let mut child = loop {
        let res = Command::new(&fake)
            .arg("60")
            .env("OXMGR_HOME", &foreign_home)
            .spawn();
        match res {
            Ok(child) => break child,
            Err(e) if e.raw_os_error() == Some(26) && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("spawn shared-path fixture: {e}"),
        }
    };
    let pid = child.id();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if mediaservo_host::conflict::proc_start_time(pid).is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Foreign owner + shared bin path: not CURRENT and not UNKNOWN in default list.
    let (code, stdout, stderr) = run(&["residue", "list", inst.to_str().unwrap()]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(!stdout.contains(&format!("pid={pid}")), "must not be listed as current: {stdout}");
    // Default clean only targets the current home, so foreign fixture remains alive.
    let (code2, stdout2, stderr2) =
        run(&["residue", "clean", inst.to_str().unwrap(), "--yes"]);
    let alive = child.try_wait().unwrap().is_none();
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(code2, 0, "{stdout2}\n{stderr2}");
    assert!(alive, "foreign-owner shared-path process must not be default-cleaned");
    let _ = home;
}

#[test]
fn residue_clean_allow_live_owner_dry_run_warns_and_does_not_signal() {
    let _guard = all_owners_test_guard();
    let tmp = tempfile::tempdir().unwrap();
    let inst = instance(tmp.path());
    let home = current_home(&inst);
    std::fs::create_dir_all(&home).unwrap();
    let mut fx = Fixture::spawn(Some(&home), "drywarn");
    let (code, stdout, stderr) =
        run(&["residue", "clean", inst.to_str().unwrap(), "--allow-live-owner"]);
    let alive = fx.is_alive();
    fx.kill();
    assert_ne!(code, 0, "dry-run with targets nonzero: {stdout}\n{stderr}");
    assert!(alive, "no --yes means no signal");
    assert!(stdout.contains("--yes"), "{stdout}");
    let _ = fx.path;
}
