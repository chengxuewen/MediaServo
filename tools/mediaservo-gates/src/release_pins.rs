//! Release-pin gate — D303: every version pin is either derived from the
//! workspace version or covered here. A pin the gate cannot see is the class
//! that shipped a 0.1.4 artifact set with `TAG=0.1.3` inside.
//!
//! Truth = workspace version (via `parity::workspace_version`, the same cargo
//! metadata face the parity gate uses).
//!
//! Assertions (all must hold):
//! 1. the four delivery crates carry no `version = "…"` literal;
//! 2. `.env.example` has exactly one `TAG=` line, equal to the truth;
//! 3. `docker/server/Dockerfile`'s `ARG MEDIASERVO_VERSION=` default == truth;
//! 4. `scripts/e2e-prod-smoke.sh` derives its default TAG (no literal);
//! 5. the three bindings copies == truth (shared with `parity`, not re-implemented);
//! 6. `docs/reference/openapi.yaml` `info.version` == truth.
//!
//! Pass face: stdout `release pins ok ({v})` rc 0. Fail face: one line per
//! violation on stderr, rc 1.

use std::path::Path;

use crate::parity;

const DELIVERY: [&str; 4] =
    ["mediaservo-host", "mediaservo-server", "mediaservo-field", "mediaservo-client"];

/// Assertion 1 over one Cargo.toml text.
fn carries_version_literal(text: &str) -> bool {
    text.lines().any(|l| l.trim_start().starts_with("version = \""))
}

/// Assertion 2: exactly one `TAG=` line, and it equals `tag`.
fn env_tag_verdict(text: &str, tag: &str) -> Result<(), String> {
    let mut vals = text.lines().filter_map(|l| l.strip_prefix("TAG="));
    let first = vals.next().ok_or("no TAG= line")?;
    if vals.next().is_some() {
        return Err("more than one TAG= line".to_string());
    }
    if first != tag {
        return Err(format!("TAG={first} (expected {tag})"));
    }
    Ok(())
}

/// Assertion 3: exactly one Dockerfile ARG (Docker takes the LAST if repeated, so
/// "first match" would hide a second, overriding line), and its default == `tag`.
fn dockerfile_verdict(text: &str, tag: &str) -> Result<(), String> {
    let lines: Vec<&str> =
        text.lines().filter(|l| l.starts_with("ARG MEDIASERVO_VERSION=")).collect();
    match lines.len() {
        0 => Err("no `ARG MEDIASERVO_VERSION=` line".to_string()),
        1 => {
            let val = lines[0].trim_start_matches("ARG MEDIASERVO_VERSION=").trim();
            if val == tag { Ok(()) } else { Err(format!("default {val} (expected {tag})")) }
        }
        n => Err(format!(
            "{n} `ARG MEDIASERVO_VERSION=` lines — Docker uses the last one; keep exactly one"
        )),
    }
}

/// Assertion 4: every `TAG=` assignment in the e2e script must be derived — the
/// value has to start with `$` (variable/command expansion). A bare literal
/// (`TAG=0.1.3`, `TAG=v0.1.4`, `export TAG="0.1.4"`) is the drift class.
fn e2e_literal_line(text: &str) -> Option<&str> {
    text.lines().find(|l| {
        let t: String =
            l.trim().chars().filter(|c| !matches!(c, '"' | '\'' | ' ' | '\t')).collect();
        let Some(val) = t.strip_prefix("exportTAG=").or_else(|| t.strip_prefix("TAG=")) else {
            return false;
        };
        if !val.starts_with('$') {
            return true; // bare literal: TAG=0.1.3 / TAG=v0.1.4
        }
        // derived, but the fallback default may still be a literal: ${TAG:-0.1.4},
        // ${TAG-0.1.4} or ${TAG:=0.1.4}
        val.split("${TAG")
            .nth(1)
            .and_then(|rest| rest.trim_start_matches([':', '-', '=']).chars().next())
            .is_some_and(|c| c.is_ascii_digit())
    })
}

/// Assertion 6: the first `version:` line inside the top-level `info:` block
/// must equal the workspace version (OpenAPI document metadata is a hand pin).
fn openapi_version_verdict(text: &str, tag: &str) -> Result<(), String> {
    let mut in_info = false;
    for line in text.lines() {
        if line == "info:" {
            in_info = true;
            continue;
        }
        if !in_info {
            continue;
        }
        if !line.starts_with(' ') && !line.trim().is_empty() {
            break;
        }
        if let Some(value) = line.trim().strip_prefix("version:") {
            let value = value.trim();
            if value == tag {
                return Ok(());
            }
            return Err(format!("info.version {value} (expected {tag})"));
        }
    }
    Err("info.version missing".to_string())
}

pub fn check(root: &Path) -> i32 {
    let v = match parity::workspace_version(root) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FAIL: {e}");
            return 1;
        }
    };
    let bad = audit(root, &v);
    if bad.is_empty() {
        println!("release pins ok ({v})");
        0
    } else {
        eprintln!("{}", bad.join("\n"));
        1
    }
}

/// The five assertions, collecting one line per violation (fixture-testable).
fn audit(root: &Path, v: &str) -> Vec<String> {
    let mut bad = Vec::new();

    for c in DELIVERY {
        let rel = format!("crates/{c}/Cargo.toml");
        match std::fs::read_to_string(root.join(&rel)) {
            Ok(text) if carries_version_literal(&text) => {
                bad.push(format!(
                    "{rel}: carries a version literal — use version.workspace = true"
                ));
            }
            Ok(_) => {}
            Err(_) => bad.push(format!("{rel}: unreadable")),
        }
    }

    let mut file = |rel: &str, verdict: &dyn Fn(&str) -> Vec<String>| match std::fs::read_to_string(
        root.join(rel),
    ) {
        Ok(text) => bad.extend(verdict(&text).into_iter().map(|e| format!("{rel}: {e}"))),
        Err(_) => bad.push(format!("{rel}: unreadable")),
    };
    file(".env.example", &|t| env_tag_verdict(t, v).err().into_iter().collect());
    file("docker/server/Dockerfile", &|t| dockerfile_verdict(t, v).err().into_iter().collect());
    file("scripts/e2e-prod-smoke.sh", &|t| {
        e2e_literal_line(t)
            .map(|line| format!("hardcoded default `{}`", line.trim()))
            .into_iter()
            .collect()
    });
    file("docs/reference/openapi.yaml", &|t| {
        openapi_version_verdict(t, v).err().into_iter().collect()
    });

    bad.extend(parity::check_copies(root, v));
    bad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_literal_is_caught() {
        assert!(carries_version_literal("[package]\nversion = \"0.1.4\"\n"));
        assert!(carries_version_literal("[package]\n  version = \"0.1.4\"\n"));
        assert!(!carries_version_literal("[package]\nversion.workspace = true\n"));
    }

    #[test]
    fn env_tag_must_be_single_and_exact() {
        assert_eq!(env_tag_verdict("TAG=0.1.4\n", "0.1.4"), Ok(()));
        assert!(env_tag_verdict("TAG=0.1.3\n", "0.1.4").is_err());
        assert!(env_tag_verdict("TAG=0.1.4\nTAG=0.1.4\n", "0.1.4").is_err());
        assert!(env_tag_verdict("WEB_PORT=8080\n", "0.1.4").is_err());
    }

    #[test]
    fn dockerfile_default_must_match_and_stay_unique() {
        assert_eq!(dockerfile_verdict("ARG MEDIASERVO_VERSION=0.1.4\n", "0.1.4"), Ok(()));
        assert!(dockerfile_verdict("ARG MEDIASERVO_VERSION=0.1.3\n", "0.1.4").is_err());
        assert!(dockerfile_verdict("ARG GIT_REV=x\n", "0.1.4").is_err());
        // a second ARG overrides the first at build time — must not pass silently
        assert!(
            dockerfile_verdict(
                "ARG MEDIASERVO_VERSION=0.1.4\nARG MEDIASERVO_VERSION=0.1.3\n",
                "0.1.4"
            )
            .is_err()
        );
    }

    fn tree(tag: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for c in DELIVERY {
            let p = d.path().join(format!("crates/{c}/Cargo.toml"));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "[package]\nname = \"x\"\nversion.workspace = true\n").unwrap();
        }
        std::fs::create_dir_all(d.path().join("docker/server")).unwrap();
        std::fs::create_dir_all(d.path().join("scripts")).unwrap();
        std::fs::create_dir_all(d.path().join("docs/reference")).unwrap();
        std::fs::create_dir_all(d.path().join("bindings/python/mediaservo/mediaservo")).unwrap();
        std::fs::create_dir_all(d.path().join("bindings/node")).unwrap();
        std::fs::write(
            d.path().join("docs/reference/openapi.yaml"),
            format!("openapi: 3.0.3\ninfo:\n  title: Map\n  version: {tag}\nservers: []\n"),
        )
        .unwrap();
        std::fs::write(d.path().join(".env.example"), format!("TAG={tag}\n")).unwrap();
        std::fs::write(
            d.path().join("docker/server/Dockerfile"),
            format!("ARG MEDIASERVO_VERSION={tag}\n"),
        )
        .unwrap();
        std::fs::write(d.path().join("scripts/e2e-prod-smoke.sh"), "TAG=\"${TAG:-$(x)}\"\n")
            .unwrap();
        std::fs::write(
            d.path().join("bindings/python/mediaservo/pyproject.toml"),
            format!("version = \"{tag}\"\n"),
        )
        .unwrap();
        std::fs::write(
            d.path().join("bindings/python/mediaservo/mediaservo/__init__.py"),
            format!("__version__ = \"{tag}\"\n"),
        )
        .unwrap();
        std::fs::write(
            d.path().join("bindings/node/package.json"),
            format!("\"version\": \"{tag}\"\n"),
        )
        .unwrap();
        d
    }

    #[test]
    fn audit_is_clean_on_a_unified_tree() {
        assert!(audit(tree("0.1.4").path(), "0.1.4").is_empty());
    }

    #[test]
    fn audit_names_every_drifted_pin() {
        let d = tree("0.1.4");
        std::fs::write(d.path().join(".env.example"), "TAG=0.1.3\n").unwrap();
        std::fs::write(d.path().join("docker/server/Dockerfile"), "ARG MEDIASERVO_VERSION=0.1.3\n")
            .unwrap();
        std::fs::write(d.path().join("scripts/e2e-prod-smoke.sh"), "TAG=0.1.3\n").unwrap();
        std::fs::write(
            d.path().join("crates/mediaservo-client/Cargo.toml"),
            "[package]\nversion = \"0.1.4\"\n",
        )
        .unwrap();
        std::fs::write(d.path().join("bindings/node/package.json"), "\"version\": \"0.1.3\"\n")
            .unwrap();
        let bad = audit(d.path(), "0.1.4");
        assert_eq!(bad.len(), 5, "expected exactly five violations: {bad:?}");
        for path in [
            ".env.example:",
            "docker/server/Dockerfile:",
            "scripts/e2e-prod-smoke.sh:",
            "crates/mediaservo-client/Cargo.toml:",
            "bindings/node/package.json !=",
        ] {
            assert!(bad.iter().any(|m| m.starts_with(path)), "missing {path} in {bad:?}");
        }
    }

    #[test]
    fn openapi_info_version_must_match_workspace() {
        let ok = "openapi: 3.0.3\ninfo:\n  title: Map\n  version: 0.1.7\nservers:\n  version: 9\n";
        assert_eq!(openapi_version_verdict(ok, "0.1.7"), Ok(()));
        assert!(openapi_version_verdict(ok, "0.1.6").is_err());
        assert!(openapi_version_verdict("openapi: 3.0.3\ninfo:\n  title: Map\n", "0.1.7").is_err());
        // version outside info must not satisfy the assertion
        assert!(
            openapi_version_verdict("info:\n  title: Map\nservers:\n  version: 0.1.7\n", "0.1.7")
                .is_err()
        );
    }

    #[test]
    fn audit_names_openapi_drift() {
        let d = tree("0.1.7");
        std::fs::write(
            d.path().join("docs/reference/openapi.yaml"),
            "openapi: 3.0.3\ninfo:\n  title: Map\n  version: 0.1.6\n",
        )
        .unwrap();
        let bad = audit(d.path(), "0.1.7");
        assert!(
            bad.iter().any(|m| m.starts_with("docs/reference/openapi.yaml:")),
            "missing openapi drift in {bad:?}"
        );
    }

    #[test]
    fn e2e_hardcoded_default_is_caught_but_derivation_passes() {
        for hard in [
            "TAG=\"${TAG:-0.1.4}\"\n",
            "TAG=${TAG:-0.1.4}\n",
            "TAG=\"${TAG:=0.1.4}\"\n",
            "  TAG='${TAG:-0.1.4}'\n",
            "TAG=\"${TAG-0.1.4}\"\n",
            "TAG=0.1.3\n",
            "TAG=\"0.1.4\"\n",
            "export TAG=0.1.4\n",
            "TAG=v0.1.4\n",
        ] {
            assert!(e2e_literal_line(hard).is_some(), "must be caught: {hard}");
        }
        for ok in [
            "TAG=\"${TAG:-$(sed -n 's/x/y/p' Cargo.toml)}\"\n",
            "TAG=\"$TAG\"\n",
            "TAG=$TAG\n",
            "# TAG=0.1.4 is the historical default\n",
        ] {
            assert!(e2e_literal_line(ok).is_none(), "must pass: {ok}");
        }
    }
}
