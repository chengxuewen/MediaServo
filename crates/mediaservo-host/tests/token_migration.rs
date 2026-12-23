//! T19/S12 token migration contract: old v0-only tokens are detected, backed up and renewed
//! to the mixed-consumer `[0,1]` capability set while their ACL is preserved.

use std::process::Command;

use mediaservo_link::{
    CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, NodeAcl, NodeId, Role, TokenFile,
};

const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

fn host() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mediaservo-host"))
}

#[test]
fn renew_upgrades_v0_only_token_and_preserves_acl() {
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("etc/link");
    std::fs::create_dir_all(&link).unwrap();
    std::fs::write(link.join("signing.pem"), PRIV_PEM.as_bytes()).unwrap();

    let sk = Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes());
    let vk = Ed25519VerifyingKey::from_pem(PUB_PEM.as_bytes());
    let mut acl = NodeAcl::for_role(NodeId::new("legacy-pusher"), Role::Pusher);
    acl.subscribe_allow = vec!["camera/cam0".into(), "vision/cam0".into()];
    let tok = CapabilityToken::sign_with_wire_versions(&acl, 3600, &sk, vec![0]).unwrap();
    let token_path = link.join("legacy.token");
    std::fs::write(&token_path, TokenFile::encode(&tok, &vk)).unwrap();
    let before = std::fs::read(&token_path).unwrap();

    // Scan classifies the old token as stale because wire_versions lacks 1.
    let scan = mediaservo_host::link_tokens::scan_link_tokens(dir.path(), None).unwrap();
    assert_eq!(scan.stale_unreferenced.len(), 1, "{scan:?}");
    assert!(scan.stale_unreferenced[0].plan.wire_versions_changed);

    let out = host().arg("token").arg("renew").arg(dir.path()).output().expect("spawn renew");
    assert!(out.status.success(), "renew failed: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("legacy.token"), "{stdout}");
    assert!(stdout.contains("wire_versions"), "{stdout}");

    let (_, token) = TokenFile::decode(&std::fs::read(&token_path).unwrap()).unwrap();
    let claims = token.verify(&vk).unwrap();
    assert_eq!(claims.wire_versions, vec![0, 1], "renew must add pixel capability 1");
    assert!(
        claims.acl.subscribe_allow.iter().any(|p| p == "video/raw/cam0")
            && claims.acl.subscribe_allow.iter().any(|p| p == "vision/cam0"),
        "renew still rewrites legacy camera/* to canonical video/raw/* and preserves ACL: {:?}",
        claims.acl.subscribe_allow
    );
    assert!(
        !claims.acl.subscribe_allow.iter().any(|p| p.starts_with("camera/")),
        "legacy camera/* must be gone: {:?}",
        claims.acl.subscribe_allow
    );
    assert!(
        std::fs::read_dir(dir.path().join("etc"))
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().starts_with("link.bak-")),
        "renew must create a backup before writing"
    );
    let backup = std::fs::read_dir(dir.path().join("etc"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.file_name().unwrap().to_string_lossy().starts_with("link.bak-"))
        .unwrap();
    assert_eq!(
        std::fs::read(backup.join("legacy.token")).unwrap(),
        before,
        "backup must preserve the original token bytes"
    );

    // Second renew is idempotent.
    let again = host().arg("token").arg("renew").arg(dir.path()).output().expect("spawn renew");
    assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
    let again_out = String::from_utf8_lossy(&again.stdout);
    assert!(again_out.contains("0 renamed"), "idempotent renew: {again_out}");
    let scan2 = mediaservo_host::link_tokens::scan_link_tokens(dir.path(), None).unwrap();
    assert!(scan2.stale_unreferenced.is_empty(), "{scan2:?}");
    assert_eq!(scan2.fresh, 1);
}
