//! Phase 5 Foxglove bridge config surface (quick, deterministic; no FrameBus):
//! template/init default-off, loopback-only validation, and host validate/apply
//! hard rejection of invalid static bridge configs.

use std::process::Command;

fn host_bin() -> &'static str {
    env!("CARGO_BIN_EXE_mediaservo-host")
}

fn init_instance(dir: &std::path::Path) {
    let out = Command::new(host_bin())
        .args(["init", dir.to_str().expect("dir utf8")])
        .output()
        .expect("spawn host init");
    assert!(
        out.status.success(),
        "host init failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn host_init_template_defaults_bridge_disabled() {
    let dir = tempfile::tempdir().expect("tempdir");
    init_instance(dir.path());
    let cfg_path = dir.path().join("etc").join("host.yaml");
    let raw = std::fs::read_to_string(&cfg_path).expect("read generated host.yaml");
    assert!(raw.contains("foxglove_bridge:"), "template must document the bridge block");
    assert!(raw.contains("enabled: false"), "template example must be disabled");
    let doc: serde_yaml::Value = serde_yaml::from_str(&raw).expect("template yaml");
    let diag = mediaservo_diag::config::parse_static_diag_config(&doc)
        .expect("template static diag config");
    assert!(!diag.foxglove_bridge.enabled, "host init must default bridge off");
    assert_eq!(diag.foxglove_bridge.bind_host, "127.0.0.1");
    assert_eq!(diag.foxglove_bridge.port, 8765);

    let out = Command::new(host_bin())
        .args(["config", "validate", dir.path().to_str().expect("dir utf8")])
        .output()
        .expect("spawn host config validate");
    assert!(out.status.success(), "generated config must validate: {:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("diag.static: ok"), "stdout: {stdout}");
    assert!(stdout.contains("config validate: ok"), "stdout: {stdout}");
}

fn write_invalid_bridge_instance(dir: &std::path::Path, bind_host: &str, port: u16) {
    init_instance(dir);
    let cfg_path = dir.join("etc").join("host.yaml");
    let mut raw = std::fs::read_to_string(&cfg_path).expect("read host.yaml");
    raw.push_str(&format!(
        "\ndiag:\n  enabled: true\n  foxglove_bridge:\n    enabled: true\n    bind_host: \"{bind_host}\"\n    port: {port}\n"
    ));
    std::fs::write(&cfg_path, raw).expect("write invalid host.yaml");
}

#[test]
fn host_validate_and_apply_reject_invalid_bridge_config() {
    for (bind_host, port) in [("localhost", 8765u16), ("example.com", 8765), ("127.0.0.1", 0)] {
        let dir = tempfile::tempdir().expect("tempdir");
        write_invalid_bridge_instance(dir.path(), bind_host, port);
        let dir_arg = dir.path().to_str().expect("dir utf8");

        let out = Command::new(host_bin())
            .args(["config", "validate", dir_arg])
            .output()
            .expect("spawn host config validate");
        assert_eq!(out.status.code(), Some(1), "config validate must fail for {bind_host}:{port}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("diag.static: FAIL"), "stdout: {stdout}");
        assert!(
            stdout.contains("bind_host") || stdout.contains("port"),
            "error must name the offending field: {stdout}"
        );

        let out =
            Command::new(host_bin()).args(["apply", dir_arg]).output().expect("spawn host apply");
        assert!(!out.status.success(), "host apply must reject {bind_host}:{port}");
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            combined.contains("bind_host") || combined.contains("port"),
            "apply refusal must name the field: {combined}"
        );
        assert!(
            !dir.path().join("run").join("oxfile.toml").exists(),
            "rejected apply must not render a live oxfile"
        );
    }
}

#[test]
fn host_validate_accepts_numeric_ipv4_ipv6_and_lan_bind() {
    for bind_host in ["127.0.0.1", "::1", "10.144.0.15"] {
        let dir = tempfile::tempdir().expect("tempdir");
        init_instance(dir.path());
        let cfg_path = dir.path().join("etc").join("host.yaml");
        let mut raw = std::fs::read_to_string(&cfg_path).expect("read host.yaml");
        raw.push_str(&format!(
            "\ndiag:\n  enabled: true\n  foxglove_bridge:\n    enabled: true\n    bind_host: \"{bind_host}\"\n    port: 8765\n"
        ));
        std::fs::write(&cfg_path, raw).expect("write host.yaml");
        let out = Command::new(host_bin())
            .args(["config", "validate", dir.path().to_str().expect("dir utf8")])
            .output()
            .expect("spawn host config validate");
        assert!(out.status.success(), "{bind_host} must validate: {:?}", out);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("config validate: ok"), "stdout: {stdout}");
    }
}
