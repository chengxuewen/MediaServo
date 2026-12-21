//! Task C4: `host token issue` CLI tests - minimal token issuance (G1 prerequisite; C-phase e2e needs it).
//!
//! Flow: `host init <dir>` (generates etc/link/signing.pem PKCS#8) ->
//! `host token issue --role <R> --node <id> [--topic <T>...] --out <path> [<dir>]
//! -> TokenFile::decode verifies the signature + claims assertions (role/node/ACL correct).
//!
//! Negatives: unknown role exit 2, missing signing.pem exit 1, missing required args exit 2.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use pkcs8::{DecodePrivateKey, EncodePublicKey};

use mediaservo_link::{
    CapabilityToken, Claims, Ed25519SigningKey, Ed25519VerifyingKey, FrameTopic, NodeAcl, NodeId,
    Role, TokenFile,
};

fn host() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mediaservo-host"))
}

/// `host init <dir>` generates etc/host.toml + etc/link/signing.pem.
fn init(dir: &Path) {
    let out = host().arg("init").arg(dir).output().expect("spawn host init");
    assert!(out.status.success(), "host init failed: {}", String::from_utf8_lossy(&out.stderr));
}

fn issue(dir: &Path, args: &[&str]) -> Output {
    let mut cmd = host();
    cmd.arg("token").arg("issue");
    for a in args {
        cmd.arg(a);
    }
    cmd.arg(dir);
    cmd.output().expect("spawn host token issue")
}

fn decode_claims(path: &Path) -> Claims {
    let bytes = std::fs::read(path).expect("read token file");
    let (_vk, token) =
        TokenFile::decode(&bytes).expect("token file decode should pass verification");
    token.verify(&_vk).expect("verify claims")
}

fn write_crafted_token(root: &Path, rel: &str, acl: NodeAcl, ttl: u64) -> PathBuf {
    let pem = std::fs::read(root.join("etc/link/signing.pem")).expect("signing.pem");
    let sk = Ed25519SigningKey::from_pem(&pem);
    let dalek = ed25519_dalek::SigningKey::from_pkcs8_pem(&String::from_utf8_lossy(&pem))
        .expect("pkcs8 key");
    let token =
        CapabilityToken::sign_with_wire_versions(&acl, ttl, &sk, vec![0, 1]).expect("sign token");
    let vk_pem = dalek.verifying_key().to_public_key_pem(pkcs8::LineEnding::LF).expect("vk pem");
    let vk = Ed25519VerifyingKey::from_pem(vk_pem.as_bytes());
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&path, TokenFile::encode(&token, &vk)).expect("write token");
    path
}

fn legacy_pusher_acl(node: &str) -> NodeAcl {
    let mut acl = NodeAcl::for_role(NodeId::new(node), Role::Pusher);
    acl.publish_allow = vec!["camera/cam0".into()];
    acl.subscribe_allow = vec!["camera/cam0".into(), "vision/cam0".into()];
    acl
}

fn snapshot_link_files(root: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let link = root.join("etc/link");
    let mut map = std::collections::BTreeMap::new();
    for e in std::fs::read_dir(&link).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.ends_with(".token") || name == "signing.pem" {
            map.insert(name, std::fs::read(e.path()).unwrap());
        }
    }
    map
}

fn backup_dirs(root: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(root.join("etc"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().unwrap_or_default().to_string_lossy().starts_with("link.bak-"))
        .collect()
}

#[test]
fn issue_capture_token_roundtrip() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let tok = dir.path().join("cam0.token");

    let out = issue(
        dir.path(),
        &[
            "--role",
            "capture",
            "--node",
            "cap-1",
            "--topic",
            "video/raw/cam0",
            "--out",
            tok.to_str().expect("utf8"),
        ],
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert!(tok.exists(), "the token file should have been written");

    let claims = decode_claims(&tok);
    assert_eq!(claims.role, Role::Capture);
    assert_eq!(claims.node_id, "cap-1");
    assert_eq!(claims.acl.publish_allow, vec!["video/raw/cam0"]);
    assert!(claims.acl.subscribe_allow.is_empty(), "capture has no subscribe rights");
    assert!(claims.exp > 0, "exp should be filled");
}

#[test]
fn issue_defaults_topics_per_role_matrix() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let tok = dir.path().join("cap.token");

    // no --topic -> ACL matrix default (Capture publishes video/raw/*)
    let out = issue(
        dir.path(),
        &["--role", "capture", "--node", "n", "--out", tok.to_str().expect("utf8")],
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let claims = decode_claims(&tok);
    assert_eq!(claims.acl.publish_allow, vec!["video/raw/*", "telemetry/video/*", "diag/log/*"]);
}

#[test]
fn issue_subscribe_role_puts_topics_in_subscribe_allow() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let tok = dir.path().join("streamer.token");

    // streamer role: pusher (subscribes video/*, publishes telemetry/*)
    let out = issue(
        dir.path(),
        &[
            "--role",
            "pusher",
            "--node",
            "stream-1",
            "--topic",
            "video/raw/cam0",
            "--out",
            tok.to_str().expect("utf8"),
        ],
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let claims = decode_claims(&tok);
    assert_eq!(claims.role, Role::Pusher);
    assert_eq!(
        claims.acl.publish_allow,
        vec!["telemetry/*", "diag/log/*"],
        "pusher publish right: telemetry/* plus its own log channel"
    );
    assert_eq!(claims.acl.subscribe_allow, vec!["video/raw/cam0"]);
}

#[test]
fn issue_recorder_defaults_to_matrix_subscribe() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let tok = dir.path().join("recorder.token");

    let out = issue(
        dir.path(),
        &["--role", "recorder", "--node", "rec-1", "--out", tok.to_str().expect("utf8")],
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let claims = decode_claims(&tok);
    assert_eq!(claims.role, Role::Recorder);
    assert_eq!(claims.acl.subscribe_allow, vec!["video/*", "vision/*"]);
}

#[test]
fn issue_invalid_role_exits_2_with_clear_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let tok = dir.path().join("bad.token");
    let out = issue(
        dir.path(),
        &["--role", "bogus", "--node", "n", "--out", tok.to_str().expect("utf8")],
    );
    assert_eq!(out.status.code(), Some(2), "unknown role should exit 2");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("bogus"), "stderr should name the role, got: {stderr}");
    assert!(!tok.exists(), "no file should be written on failure");
}

#[test]
fn issue_missing_signing_pem_exits_1_with_hint() {
    let dir = tempfile::tempdir().expect("tempdir");
    // no host init -> no signing.pem
    let tok = dir.path().join("t.token");
    let out = issue(
        dir.path(),
        &["--role", "capture", "--node", "n", "--out", tok.to_str().expect("utf8")],
    );
    assert_eq!(out.status.code(), Some(1), "missing signing.pem should exit 1");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("signing.pem"), "stderr should name the file, got: {stderr}");
    assert!(!tok.exists());
}

#[test]
fn issue_missing_required_args_exit_2() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    // missing --role / missing --node / missing --out -> exit 2
    for args in [
        vec!["--node", "n", "--out", "x.token"],
        vec!["--role", "capture", "--out", "x.token"],
        vec!["--role", "capture", "--node", "n"],
    ] {
        let out = issue(dir.path(), &args);
        assert_eq!(out.status.code(), Some(2), "args {args:?} should exit 2");
    }
}

/// C4 review: capability token files must be 0600 (credential protection on par with signing.pem).
#[test]
fn issue_token_file_is_0600() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        init(dir.path());
        let tok = dir.path().join("cam0.token");
        let out = issue(
            dir.path(),
            &[
                "--role",
                "capture",
                "--node",
                "cap-1",
                "--topic",
                "video/raw/cam0",
                "--out",
                tok.to_str().expect("utf8"),
            ],
        );
        assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
        let mode = std::fs::metadata(&tok).expect("metadata").permissions().mode() & 0o777;
        assert_eq!(
            mode, 0o600,
            "the token file must be 0600 (capability credential), got {mode:o}"
        );
    }
}

/// C4 review: empty --node/--topic strings are rejected (exit 2 + explicit error).
#[test]
fn issue_rejects_empty_node_and_topic() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    for args in [
        vec!["--role", "capture", "--node", "", "--out", "x.token"],
        vec!["--role", "pusher", "--node", "n", "--topic", "", "--out", "x.token"],
    ] {
        let out = issue(dir.path(), &args);
        assert_eq!(out.status.code(), Some(2), "args {args:?} with an empty value should exit 2");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.is_empty(), "empty values must error");
    }
}

// -- G1: --all standard set / --for-ros / --ttl / validation / audit --

/// G1: `host token issue --all` issues the standard vehicle token set from host.toml (skips existing ones,
/// D-H10 fixed tokens). Template config = cam0 + cam0-stream.
#[test]
fn issue_all_standard_set_with_correct_claims() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let out = issue(dir.path(), &["--all"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));

    // etc/link/<cam>.token: Capture publishes both camera dialects (ruling 27)
    let cam = decode_claims(&dir.path().join("etc/link/cam0.token"));
    assert_eq!(cam.role, Role::Capture);
    assert_eq!(cam.node_id, "host-capturer-cam0");
    assert_eq!(
        cam.acl.publish_allow,
        vec!["video/raw/cam0", "video/raw/v1/cam0", "telemetry/video/*", "diag/log/*"]
    );
    assert!(cam.acl.subscribe_allow.is_empty());
    assert!(
        cam.acl.can_publish(&FrameTopic::new("video/raw/v1/cam0")),
        "ruling 27: the default Capture token must allow the v1 dialect publish"
    );

    // etc/link/<stream>.token: Pusher subscribes both camera dialects + vision/<cam> (F3 vision DC)
    let stream = decode_claims(&dir.path().join("etc/link/cam0-stream.token"));
    assert_eq!(stream.role, Role::Pusher);
    assert_eq!(stream.node_id, "host-streamer-cam0");
    assert_eq!(
        stream.acl.subscribe_allow,
        vec!["video/raw/cam0", "video/raw/v1/cam0", "vision/cam0", "telemetry/video/*"]
    );
    assert_eq!(stream.acl.publish_allow, vec!["telemetry/*", "diag/log/*"]);
    assert!(
        stream.acl.can_subscribe(&FrameTopic::new("video/raw/v1/cam0")),
        "ruling 27: the default Pusher token must allow the v1 dialect subscribe"
    );

    // etc/link/recorder.token: Recorder matrix default (subscribes video/vision + publishes stats)
    let rec = decode_claims(&dir.path().join("etc/link/recorder.token"));
    assert_eq!(rec.role, Role::Recorder);
    assert_eq!(rec.node_id, "host-recorder");
    assert_eq!(rec.acl.subscribe_allow, vec!["video/*", "vision/*"]);
    assert_eq!(rec.acl.publish_allow, vec!["telemetry/*", "diag/log/*"]);

    // etc/link/agent.token: Monitor matrix default (subscribes video/* + telemetry/*, no publish)
    let agent = decode_claims(&dir.path().join("etc/link/agent.token"));
    assert_eq!(agent.role, Role::Monitor);
    assert_eq!(agent.node_id, "host-agent");
    assert_eq!(agent.acl.subscribe_allow, vec!["video/*", "telemetry/*", "diag/log/*"]);
    assert_eq!(agent.acl.publish_allow, vec!["diag/log/*"], "monitor emits its own log channel");

    // the ROS token is not auto-issued (explicit --for-ros)
    assert!(!dir.path().join("etc/link/ros-vision.token").exists());
}

#[test]
fn issue_all_skips_existing_tokens() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    // pre-issue cam0.token (custom node) -> --all must not overwrite it (D-H10 fixed tokens)
    let tok = dir.path().join("etc/link/cam0.token");
    let out = issue(
        dir.path(),
        &[
            "--role",
            "capture",
            "--node",
            "custom-node",
            "--topic",
            "video/raw/cam0",
            "--out",
            tok.to_str().expect("utf8"),
        ],
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let out = issue(dir.path(), &["--all"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let cam = decode_claims(&tok);
    assert_eq!(cam.node_id, "custom-node", "--all must not overwrite existing tokens");
}

#[test]
fn issue_all_missing_host_toml_exits_1() {
    let dir = tempfile::tempdir().expect("tempdir");
    // no host init -> no host.toml/signing.pem
    let out = issue(dir.path(), &["--all"]);
    assert_eq!(out.status.code(), Some(1), "missing host.toml should exit 1");
}

#[test]
fn issue_for_ros_preset_issues_perception_token() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let out = issue(dir.path(), &["--for-ros"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    // the path matches token_path in ros_bridge.yaml
    let tok = dir.path().join("etc/link/ros-vision.token");
    assert!(tok.exists(), "ros-vision.token should have been written");
    let claims = decode_claims(&tok);
    assert_eq!(claims.role, Role::Perception);
    assert_eq!(claims.node_id, "ros-vision");
    assert_eq!(claims.acl.publish_allow, vec!["perception/*", "vision/*"]);
    assert_eq!(claims.acl.subscribe_allow, vec!["video/raw/*"]);
}

#[test]
fn issue_for_ros_conflicts_with_explicit_args() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let out =
        issue(dir.path(), &["--for-ros", "--role", "capture", "--node", "n", "--out", "x.token"]);
    assert_eq!(out.status.code(), Some(2), "--for-ros conflicts with explicit --role/--node/--out");
}

/// G1 hardening: an explicit --topic must stay within the role's ACL matrix (over-privilege rejected).
#[test]
fn issue_rejects_topic_outside_role_matrix() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    // capture is video/raw/* only - vision/cam0 is over-privilege
    let out = issue(
        dir.path(),
        &["--role", "capture", "--node", "n", "--topic", "vision/cam0", "--out", "x.token"],
    );
    assert_eq!(out.status.code(), Some(2), "capture publishing vision/* must be rejected");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("vision/cam0"),
        "stderr should name the over-privilege topic, got: {stderr}"
    );
    // pusher subscribes video/vision only - telemetry/x is over-privilege
    let out = issue(
        dir.path(),
        &["--role", "pusher", "--node", "n", "--topic", "telemetry/x", "--out", "y.token"],
    );
    assert_eq!(out.status.code(), Some(2), "pusher subscribing telemetry/* must be rejected");
    assert!(!dir.path().join("x.token").exists(), "no file should be written on failure");
}

/// G1: --node charset guard (same rule as host.toml ids: [A-Za-z0-9_-]+, prevents path traversal / malformed claims).
#[test]
fn issue_rejects_node_with_invalid_chars() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let out = issue(dir.path(), &["--role", "capture", "--node", "bad/node", "--out", "x.token"]);
    assert_eq!(out.status.code(), Some(2), "a node containing / must be rejected");
    let out = issue(dir.path(), &["--role", "capture", "--node", "sp ace", "--out", "x.token"]);
    assert_eq!(out.status.code(), Some(2), "a node containing a space must be rejected");
}

/// G1: --ttl <secs> overrides the default 10 years (for testing).
#[test]
fn issue_ttl_override_respected() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let tok = dir.path().join("ttl.token");
    let out = issue(
        dir.path(),
        &[
            "--role",
            "capture",
            "--node",
            "n",
            "--topic",
            "video/raw/cam0",
            "--out",
            tok.to_str().expect("utf8"),
            "--ttl",
            "3600",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let claims = decode_claims(&tok);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock");
    let now = now.as_secs();
    assert!(
        claims.exp > now && claims.exp <= now + 3600 + 60,
        "ttl=3600 should take effect, exp={}",
        claims.exp
    );
}

#[test]
fn issue_ttl_rejects_zero() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let out =
        issue(dir.path(), &["--role", "capture", "--node", "n", "--out", "x.token", "--ttl", "0"]);
    assert_eq!(out.status.code(), Some(2), "ttl=0 must be rejected");
}

/// G1: every issuance writes an audit line (etc/link/issuance.jsonl JSONL, D-H10 audit discipline).
#[test]
fn issue_writes_audit_entry() {
    let dir = tempfile::tempdir().expect("tempdir");
    init(dir.path());
    let tok = dir.path().join("audit.token");
    let out = issue(
        dir.path(),
        &[
            "--role",
            "pusher",
            "--node",
            "audit-1",
            "--topic",
            "video/raw/cam0",
            "--out",
            tok.to_str().expect("utf8"),
        ],
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let log = std::fs::read_to_string(dir.path().join("etc/link/issuance.jsonl"))
        .expect("issuance.jsonl should exist");
    let line = log.lines().last().expect("at least one audit line");
    let v: serde_json::Value = serde_json::from_str(line).expect("the audit line should parse");
    assert_eq!(v["role"], "pusher");
    assert_eq!(v["node"], "audit-1");
    assert_eq!(v["topics"], serde_json::json!(["video/raw/cam0"]));
    assert_eq!(v["out"], serde_json::json!(tok.to_string_lossy()));
    assert!(v["ts"].as_u64().unwrap() > 0, "ts should be filled");
    assert_eq!(v["ttl"], serde_json::json!(10 * 365 * 24 * 3600), "the default ttl = 10 years");
}

/// Ruling 35 migration: `token renew` re-signs an existing token against the current
/// matrix — a pre-rename `stats/*` grant becomes `telemetry/*` — and is idempotent.
#[test]
fn renew_rewrites_legacy_stats_grants_and_is_idempotent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    init(root);

    // Craft a legacy pusher token (the grant surface before the rename).
    let pem = std::fs::read(root.join("etc/link/signing.pem")).expect("signing.pem");
    let sk = Ed25519SigningKey::from_pem(&pem);
    let dalek = ed25519_dalek::SigningKey::from_pkcs8_pem(&String::from_utf8_lossy(&pem))
        .expect("pkcs8 key");
    let mut acl = NodeAcl::for_role(NodeId::new("host-streamer-s0"), Role::Pusher);
    acl.publish_allow = vec!["stats/*".to_string()];
    let token = CapabilityToken::sign_with_wire_versions(&acl, 3600, &sk, vec![0, 1])
        .expect("sign legacy token");
    let vk_pem = dalek.verifying_key().to_public_key_pem(pkcs8::LineEnding::LF).expect("vk pem");
    let vk = Ed25519VerifyingKey::from_pem(vk_pem.as_bytes());
    let path = root.join("etc/link/s0-stream.token");
    std::fs::write(&path, TokenFile::encode(&token, &vk)).expect("write legacy token");

    let out = host().arg("token").arg("renew").arg(root).output().expect("spawn token renew");
    assert!(out.status.success(), "renew failed: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("s0-stream.token"), "renew output: {stdout}");
    assert!(stdout.contains("patterns rewritten"), "renew output: {stdout}");

    let claims = decode_claims(&path);
    assert!(
        claims.acl.publish_allow.contains(&"telemetry/*".to_string()),
        "grant not migrated: {:?}",
        claims.acl.publish_allow
    );
    assert!(!claims.acl.publish_allow.iter().any(|p| p == "stats/*"), "legacy grant survived");
    assert_eq!(claims.node_id, "host-streamer-s0", "node id must survive");
    assert_eq!(claims.role, Role::Pusher, "role must survive");

    // Idempotent: nothing left to migrate, and no extra grant appears.
    let again = host().arg("token").arg("renew").arg(root).output().expect("spawn renew again");
    assert!(again.status.success());
    assert!(String::from_utf8_lossy(&again.stdout).contains("0 renamed"));
    assert_eq!(decode_claims(&path).acl.publish_allow, vec!["telemetry/*", "diag/log/*"]);
}

/// CC25: renewing an old Capture token adds the current role defaults (telemetry/video/*)
/// while preserving custom topics; the old telemetry/camera/* state grant is rewritten.
#[test]
fn renew_merges_current_role_defaults_and_preserves_custom_topics() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    init(root);
    let pem = std::fs::read(root.join("etc/link/signing.pem")).expect("signing.pem");
    let sk = Ed25519SigningKey::from_pem(&pem);
    let dalek = ed25519_dalek::SigningKey::from_pkcs8_pem(&String::from_utf8_lossy(&pem))
        .expect("pkcs8 key");
    let mut acl = NodeAcl::for_role(NodeId::new("host-capturer-cam0"), Role::Capture);
    acl.publish_allow = vec![
        "video/raw/cam0".to_string(),
        "telemetry/camera/*".to_string(),
        "custom/keep".to_string(),
    ];
    let token = CapabilityToken::sign_with_wire_versions(&acl, 3600, &sk, vec![0, 1])
        .expect("sign old token");
    let vk_pem = dalek.verifying_key().to_public_key_pem(pkcs8::LineEnding::LF).expect("vk pem");
    let vk = Ed25519VerifyingKey::from_pem(vk_pem.as_bytes());
    let path = root.join("etc/link/cam0.token");
    std::fs::write(&path, TokenFile::encode(&token, &vk)).expect("write old token");

    let out = host().arg("token").arg("renew").arg(root).output().expect("spawn token renew");
    assert!(out.status.success(), "renew failed: {}", String::from_utf8_lossy(&out.stderr));
    let claims = decode_claims(&path);
    assert!(claims.acl.publish_allow.contains(&"telemetry/video/*".to_string()));
    assert!(claims.acl.publish_allow.contains(&"custom/keep".to_string()));
    assert!(!claims.acl.publish_allow.iter().any(|p| p == "telemetry/camera/*"));
    assert!(claims.acl.can_publish(&FrameTopic::new("telemetry/video/cam0")));
}

#[test]
fn legacy_camera_token_rewrites_to_video_raw() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    init(root);
    let path = write_crafted_token(
        root,
        "etc/link/legacy-stream.token",
        legacy_pusher_acl("host-streamer-legacy"),
        3600,
    );
    let claims = decode_claims(&path);
    let (plan, ttl) = mediaservo_host::link_tokens::plan_token_renewal(&claims);
    assert!(plan.publish_changed && plan.subscribe_changed, "{plan:?}");
    assert!(plan.publish_after.contains(&"video/raw/cam0".to_string()));
    assert!(plan.subscribe_after.contains(&"video/raw/cam0".to_string()));
    assert!(plan.subscribe_after.contains(&"vision/cam0".to_string()));
    assert!(ttl > 0);
    let out = host().arg("token").arg("renew").arg(root).output().expect("spawn renew");
    assert!(out.status.success(), "renew failed: {}", String::from_utf8_lossy(&out.stderr));
    let claims = decode_claims(&path);
    assert!(claims.acl.publish_allow.contains(&"video/raw/cam0".to_string()));
    assert!(claims.acl.subscribe_allow.contains(&"video/raw/cam0".to_string()));
}

#[test]
fn fresh_token_renew_is_unchanged() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    init(root);
    let scan = mediaservo_host::link_tokens::scan_link_tokens(root, Some(&[])).unwrap();
    assert!(scan.stale_unreferenced.is_empty(), "{scan:?}");
    assert!(scan.invalid_unreferenced.is_empty(), "{scan:?}");
    assert!(scan.fresh > 0, "{scan:?}");
    let out = host().arg("token").arg("renew").arg(root).output().expect("spawn renew");
    assert!(out.status.success(), "renew failed: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("0 renamed"), "renew should be idempotent: {stdout}");
}

#[test]
fn renew_preserves_remaining_ttl() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    init(root);
    let mut acl = NodeAcl::for_role(NodeId::new("host-capturer-cam0"), Role::Capture);
    acl.publish_allow = vec!["camera/cam0".into()];
    let path = write_crafted_token(root, "etc/link/cam0.token", acl, 3600);
    let before = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let out = host().arg("token").arg("renew").arg(root).output().expect("spawn renew");
    assert!(out.status.success(), "renew failed: {}", String::from_utf8_lossy(&out.stderr));
    let claims = decode_claims(&path);
    let after = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    assert!(
        claims.exp <= before + 3600 + 60,
        "renew must not extend short token to default 10y: exp={} now={}",
        claims.exp,
        after
    );
    assert!(
        claims.exp > after + 3000,
        "remaining TTL should be preserved: exp={} now={}",
        claims.exp,
        after
    );
}

#[test]
fn renew_backup_is_private_and_content_matches() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    init(root);
    let _ = write_crafted_token(
        root,
        "etc/link/legacy-stream.token",
        legacy_pusher_acl("host-streamer-legacy"),
        3600,
    );
    let before = snapshot_link_files(root);
    let out = host().arg("token").arg("renew").arg(root).output().expect("spawn renew");
    assert!(out.status.success(), "renew failed: {}", String::from_utf8_lossy(&out.stderr));
    let backups = backup_dirs(root);
    assert_eq!(backups.len(), 1, "one backup dir expected: {backups:?}");
    let backup = &backups[0];
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(backup).unwrap().permissions().mode() & 0o777, 0o700);
        for e in std::fs::read_dir(backup).unwrap().flatten() {
            let mode = e.metadata().unwrap().permissions().mode() & 0o777;
            assert_eq!(
                mode & 0o077,
                0,
                "backup file must be private: {:?} mode={mode:o}",
                e.path()
            );
        }
    }
    for (name, bytes) in &before {
        let got = std::fs::read(backup.join(name)).expect("backup file present");
        assert_eq!(&got, bytes, "backup content mismatch for {name}");
    }
}

#[test]
fn renew_failure_rolls_back_all_tokens() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    init(root);
    let _ = write_crafted_token(
        root,
        "etc/link/legacy-stream.token",
        legacy_pusher_acl("host-streamer-legacy"),
        3600,
    );
    let before = snapshot_link_files(root);
    let mut attempts = 0usize;
    let result =
        mediaservo_host::link_tokens::renew_link_tokens_with_writer(root, None, |path, data| {
            attempts += 1;
            if attempts == 2 {
                Err(format!("injected write failure at {}", path.display()))
            } else {
                mediaservo_host::link_tokens::write_private_pem(path, data)
                    .map_err(|e| format!("{}: {e}", path.display()))
            }
        });
    assert!(result.is_err(), "injected failure must fail the renew");
    let after = snapshot_link_files(root);
    for (name, bytes) in &before {
        assert_eq!(after.get(name), Some(bytes), "token {name} must be restored after rollback");
    }
    assert_eq!(backup_dirs(root).len(), 1, "backup retained for manual recovery");

    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let etc = root.join("etc");
        if std::fs::metadata(&etc).unwrap().uid() != 0 {
            let perms = std::fs::metadata(&etc).unwrap().permissions();
            let orig = perms.mode() & 0o777;
            std::fs::set_permissions(&etc, std::fs::Permissions::from_mode(0o500)).unwrap();
            let res = mediaservo_host::link_tokens::renew_link_tokens(root, None);
            std::fs::set_permissions(&etc, std::fs::Permissions::from_mode(orig)).unwrap();
            assert!(res.is_err(), "backup creation failure must fail renew");
            let after = snapshot_link_files(root);
            for (name, bytes) in &before {
                assert_eq!(
                    after.get(name),
                    Some(bytes),
                    "token {name} unchanged on backup failure"
                );
            }
        }
    }
}

#[test]
fn scan_classifies_referenced_vs_unreferenced_stale() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    init(root);
    let referenced = write_crafted_token(
        root,
        "etc/link/ref-old-stream.token",
        legacy_pusher_acl("host-streamer-ref"),
        3600,
    );
    let _unreferenced = write_crafted_token(
        root,
        "etc/link/unref-old-stream.token",
        legacy_pusher_acl("host-streamer-unref"),
        3600,
    );
    let roster = vec![referenced.to_string_lossy().to_string()];
    let scan = mediaservo_host::link_tokens::scan_link_tokens(root, Some(&roster)).unwrap();
    assert_eq!(scan.stale_referenced.len(), 1, "{scan:?}");
    assert!(scan.stale_referenced[0].file.ends_with("ref-old-stream.token"));
    assert_eq!(scan.stale_unreferenced.len(), 1, "{scan:?}");
    assert!(scan.stale_unreferenced[0].file.ends_with("unref-old-stream.token"));
}

#[test]
fn link_check_flags_referenced_stale_and_passes_after_renew() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    init(root);
    let _ = write_crafted_token(
        root,
        "etc/link/cam0-stream.token",
        legacy_pusher_acl("host-streamer-cam0"),
        3600,
    );
    let stale = host().arg("link").arg("check").arg(root).output().expect("spawn link check");
    assert!(!stale.status.success(), "stale referenced token must fail link check");
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&stale.stdout),
        String::from_utf8_lossy(&stale.stderr)
    );
    assert!(out.contains("token renew"), "missing repair hint: {out}");
    let renew = host().arg("token").arg("renew").arg(root).output().expect("spawn renew");
    assert!(renew.status.success(), "renew failed: {}", String::from_utf8_lossy(&renew.stderr));
    let ok = host().arg("link").arg("check").arg(root).output().expect("spawn link check");
    assert!(
        ok.status.success(),
        "fresh tokens should pass link check: {}{}",
        String::from_utf8_lossy(&ok.stdout),
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(String::from_utf8_lossy(&ok.stdout).contains("OK: link tokens fresh"));

    // Unreferenced stale token is only WARN, not a failure.
    let _ = write_crafted_token(
        root,
        "etc/link/unref-old-stream.token",
        legacy_pusher_acl("host-streamer-unref"),
        3600,
    );
    let warn = host().arg("link").arg("check").arg(root).output().expect("spawn link check");
    assert!(
        warn.status.success(),
        "unreferenced stale token must not fail link check: {}{}",
        String::from_utf8_lossy(&warn.stdout),
        String::from_utf8_lossy(&warn.stderr)
    );
    assert!(String::from_utf8_lossy(&warn.stdout).contains("WARN: unreferenced stale token"));
}
