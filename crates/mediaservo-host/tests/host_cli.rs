//! Tests for the `host -h` / `--help` CLI and subcommand help contract (S13).

use std::process::Command;

fn host_bin() -> &'static str {
    env!("CARGO_BIN_EXE_mediaservo-host")
}

fn prog() -> String {
    mediaservo_common::brand::media_brand().product.to_string()
}

#[test]
fn host_no_args_prints_usage_exits_0() {
    let out = Command::new(host_bin()).output().unwrap();
    assert!(out.status.success(), "host (no args) should exit 0, got {:?}", out.status.code());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains(&format!("Usage: {}", prog())),
        "stdout should contain usage: {stdout}"
    );
}

#[test]
fn host_help_flag_exits_0_and_documents_smart_cli() {
    for flag in ["-h", "--help"] {
        let out = Command::new(host_bin()).arg(flag).output().unwrap();
        assert!(out.status.success(), "host {flag} should exit 0, got {:?}", out.status.code());
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains(&format!("Usage: {}", prog())),
            "host {flag} stdout should contain usage: {stdout}"
        );
        for needle in [
            "--take-over",
            "--wait-ready",
            "--disable-autostart",
            "--compare",
            "--json",
            "acceptance",
            "smoke",
            "read-only",
            "manual upgrade model",
            "no online upgrade",
            "no upgrade script",
            "Exit codes",
        ] {
            assert!(
                stdout.contains(needle),
                "host {flag} help missing {needle:?}: {stdout}"
            );
        }
        assert!(
            !stdout.contains("host-upgrade.sh"),
            "help must not imply an upgrade script exists: {stdout}"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.is_empty(), "host {flag} stderr should be empty: {stderr}");
    }
}

#[test]
fn host_unknown_subcommand_exits_2() {
    for cmd in ["does-not-exist-xyz", "foobar"] {
        let out = Command::new(host_bin()).arg(cmd).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "host {cmd} should exit 2, got {:?}",
            out.status.code()
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("unknown subcommand"),
            "host {cmd} stderr should contain 'unknown subcommand': {stderr}"
        );
    }
}

#[test]
fn subcommand_help_contracts() {
    let cases: [(&str, &[&str]); 4] = [
        (
            "start",
            &[
                "Usage:",
                "--take-over",
                "--wait-ready",
                "preflight",
                "read-only",
                "automatically stop new",
                "1..=3600",
                "acceptance",
                "smoke",
                "Exit codes",
            ],
        ),
        (
            "doctor",
            &[
                "Usage:",
                "--fix",
                "--compare",
                "--wait-ready",
                "--json",
                "mutually exclusive",
                "read-only",
                "redacted",
                "Exit codes",
            ],
        ),
        (
            "stop",
            &["Usage:", "--disable-autostart", "never touches systemd", "Exit codes"],
        ),
        (
            "startup",
            &["Usage:", "REGISTRATION only", "systemd", "legacy 0.1.2", "Exit codes"],
        ),
    ];
    for (sub, needles) in cases {
        for flag in ["-h", "--help"] {
            let out = Command::new(host_bin()).args([sub, flag]).output().unwrap();
            assert!(
                out.status.success(),
                "{sub} {flag} should exit 0, got {:?} stderr={}",
                out.status.code(),
                String::from_utf8_lossy(&out.stderr)
            );
            let stdout = String::from_utf8_lossy(&out.stdout);
            for needle in needles {
                assert!(
                    stdout.contains(needle),
                    "{sub} {flag} help missing {needle:?}: {stdout}"
                );
            }
            assert!(
                !stdout.contains("host-upgrade.sh"),
                "{sub} help must not mention upgrade script: {stdout}"
            );
        }
    }
}

#[test]
fn invalid_flags_exit_2() {
    for args in [
        vec!["start", "--bogus"],
        vec!["doctor", "--bogus"],
        vec!["doctor", "--wait-ready", "0"],
        vec!["doctor", "--wait-ready", "abc"],
        vec!["doctor", "--fix", "--json"],
        vec!["doctor", "--fix", "--compare", "/tmp/old"],
        vec!["doctor", "--fix", "--wait-ready", "300"],
        vec!["start", "--wait-ready", "0"],
        vec!["start", "--wait-ready", "abc"],
        vec!["stop", "--bogus"],
        vec!["startup", "--bogus"],
    ] {
        let out = Command::new(host_bin()).args(&args).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "args {args:?} should exit 2, stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
