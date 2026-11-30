//! `host link consumer add/list/remove` + `host link check` (PLAN §1.10 row #17).
//!
//! Drop-ins live in `etc/link/consumers.d/*.yaml`; add is idempotent, remove deletes the file,
//! check reports unknown users / missing tokens with a non-zero exit.

use std::path::Path;
use std::process::{Command, Output};

fn host() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mediaservo-host"))
}

fn init(dir: &Path) {
    let out = host().arg("init").arg(dir).output().expect("spawn host init");
    assert!(out.status.success(), "host init failed: {}", String::from_utf8_lossy(&out.stderr));
}

fn link(dir: &Path, args: &[&str]) -> Output {
    let mut cmd = host();
    cmd.arg("link");
    for a in args {
        cmd.arg(a);
    }
    cmd.arg(dir).output().expect("spawn host link")
}

fn current_user() -> String {
    std::env::var("USER").unwrap_or_else(|_| "root".to_string())
}

#[test]
fn consumer_add_is_idempotent_and_check_reports_unknown_user() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let user = current_user();

    let first = link(
        dir.path(),
        &[
            "consumer",
            "add",
            "--name",
            "ros-stitch",
            "--user",
            &user,
            "--role",
            "processor",
            "--wire",
            "0,1",
            "--token",
            "agent.token",
        ],
    );
    assert_eq!(first.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&first.stderr));
    assert!(
        dir.path().join("etc/link/consumers.d/ros-stitch.yaml").is_file(),
        "drop-in file must exist"
    );

    let again = link(
        dir.path(),
        &[
            "consumer",
            "add",
            "--name",
            "ros-stitch",
            "--user",
            &user,
            "--role",
            "processor",
            "--wire",
            "0,1",
            "--token",
            "agent.token",
        ],
    );
    let again_out = String::from_utf8_lossy(&again.stdout);
    assert!(again_out.contains("unchanged"), "second add must be a no-op, got: {again_out}");

    let list = link(dir.path(), &["consumer", "list"]);
    let list_out = String::from_utf8_lossy(&list.stdout);
    assert!(list_out.contains("ros-stitch") && list_out.contains("processor"), "list: {list_out}");

    let ok = link(dir.path(), &["check"]);
    assert_eq!(ok.status.code(), Some(0), "check stderr: {}", String::from_utf8_lossy(&ok.stderr));

    let ghost = link(
        dir.path(),
        &[
            "consumer",
            "add",
            "--name",
            "ghost",
            "--user",
            "no-such-user-mediaservo",
            "--role",
            "monitor",
        ],
    );
    assert_eq!(ghost.status.code(), Some(0));
    let bad = link(dir.path(), &["check"]);
    assert_eq!(bad.status.code(), Some(1), "unknown user must fail check");
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("does not exist"),
        "check must name the missing user"
    );

    let removed = link(dir.path(), &["consumer", "remove", "--name", "ros-stitch"]);
    assert_eq!(removed.status.code(), Some(0));
    assert!(
        !dir.path().join("etc/link/consumers.d/ros-stitch.yaml").exists(),
        "remove must delete the drop-in"
    );
}
