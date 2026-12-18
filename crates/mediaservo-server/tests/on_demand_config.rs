//! DemandConfig strict-loading, bounds and server template coverage.

use mediaservo_common::config::DemandConfig;
use mediaservo_server::config_loader::load_static_server_config;

const BASE: &str = "version: 1\nlisten:\n  host: \"127.0.0.1\"\n  port: 9800\n";

fn parse(demand: &str) -> Result<mediaservo_common::config::ServerConfig, String> {
    load_static_server_config(&format!("{BASE}{demand}"))
}

#[test]
fn demand_config_defaults() {
    assert_eq!(
        DemandConfig::default(),
        DemandConfig { grace_ms: 3000, retry_initial_ms: 250, retry_max_ms: 2000 }
    );
    let cfg = parse("").expect("base config");
    assert_eq!(cfg.demand.grace_ms, 3000);
    assert_eq!(cfg.demand.retry_initial_ms, 250);
    assert_eq!(cfg.demand.retry_max_ms, 2000);
    assert!(cfg.demand.validate().is_ok());
}

#[test]
fn demand_config_bounds_accepted() {
    for (yaml, want) in [
        ("demand:\n  grace_ms: 0\n  retry_initial_ms: 50\n  retry_max_ms: 100\n", (0, 50, 100)),
        ("demand:\n  grace_ms: 60000\n  retry_initial_ms: 5000\n  retry_max_ms: 30000\n", (60000, 5000, 30000)),
        ("demand:\n  grace_ms: 1000\n  retry_initial_ms: 100\n  retry_max_ms: 100\n", (1000, 100, 100)),
    ] {
        let cfg = parse(yaml).unwrap_or_else(|e| panic!("bounds should be accepted ({yaml}): {e}"));
        assert_eq!(
            (cfg.demand.grace_ms, cfg.demand.retry_initial_ms, cfg.demand.retry_max_ms),
            want
        );
    }
}

#[test]
fn demand_config_unknown_keys_rejected() {
    let err = parse("demand:\n  grace_ms: 3000\n  unknown_knob: 1\n").unwrap_err();
    assert!(err.contains("unknown_knob"), "diagnostic must name unknown key: {err}");
}

#[test]
fn demand_config_invalid_combination_rejected() {
    let cases = [
        ("demand:\n  grace_ms: 60001\n", "grace_ms"),
        ("demand:\n  retry_initial_ms: 49\n", "retry_initial_ms"),
        ("demand:\n  retry_initial_ms: 5001\n", "retry_initial_ms"),
        ("demand:\n  retry_max_ms: 99\n", "retry_max_ms"),
        ("demand:\n  retry_max_ms: 30001\n", "retry_max_ms"),
        ("demand:\n  retry_initial_ms: 2000\n  retry_max_ms: 1000\n", "retry_max_ms"),
    ];
    for (yaml, field) in cases {
        let err = parse(yaml).unwrap_err();
        assert!(err.contains(field), "expected diagnostic naming {field}, got: {err}");
    }
}

#[test]
fn demand_config_partial_section_uses_defaults() {
    let cfg = parse("demand:\n  grace_ms: 500\n").unwrap();
    assert_eq!(cfg.demand.grace_ms, 500);
    assert_eq!(cfg.demand.retry_initial_ms, 250);
    assert_eq!(cfg.demand.retry_max_ms, 2000);

    let cfg = parse("demand:\n  retry_max_ms: 1500\n").unwrap();
    assert_eq!(cfg.demand.grace_ms, 3000);
    assert_eq!(cfg.demand.retry_initial_ms, 250);
    assert_eq!(cfg.demand.retry_max_ms, 1500);
}

#[test]
fn server_template_demand_config_comments_and_render() {
    let tpl = mediaservo_server::lifecycle::templates::render_server_yaml("test-psk", "test-jwt");
    for needle in [
        "demand:",
        "grace_ms",
        "retry_initial_ms",
        "retry_max_ms",
        "must be >= retry_initial_ms",
        "deny_unknown_fields",
    ] {
        assert!(tpl.contains(needle), "server template missing {needle:?}");
    }
    // Rendered template must parse and inherit the documented defaults.
    let cfg = load_static_server_config(&tpl).expect("rendered server.yaml parses");
    assert_eq!(cfg.demand.grace_ms, 3000);
    assert_eq!(cfg.demand.retry_initial_ms, 250);
    assert_eq!(cfg.demand.retry_max_ms, 2000);
}
