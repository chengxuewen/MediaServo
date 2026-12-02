//! Bindings version parity gate — port of `scripts/gate-parity.py` (C43③).
//!
//! Verdict rules (migrated verbatim, truth re-anchored by D303):
//! 1. Truth source = `cargo metadata --no-deps --format-version 1` run in the
//!    cwd; the version is the **workspace** version (D303: the four delivery
//!    crates inherit `[workspace.package] version`, so their metadata versions
//!    ARE that value — requiring them to agree also catches a re-added
//!    literal. F12/N1 "bindings align with field, not the workspace" is
//!    superseded). Metadata failure / missing package / disagreeing
//!    versions / unparsable JSON = rc 1.
//! 2. Three hand-copies must carry that version as an EXACT pattern (python
//!    substring `in` test, not a line rule):
//!      - bindings/python/mediaservo/pyproject.toml            `version = "{v}"`
//!      - bindings/python/mediaservo/mediaservo/__init__.py    `__version__ = "{v}"`
//!      - bindings/node/package.json                            `"version": "{v}"`
//!        A missing/unreadable file counts as failing that copy (python open()
//!        traceback = rc 1 too; the message shape stays `{path} != {v}`).
//! 3. Pass face: stdout `bindings parity ok ({v})` rc 0; fail face: the
//!    flagged list joined with newlines on stderr, rc 1.

use std::path::Path;

const COPIES: [(&str, &str); 3] = [
    ("bindings/python/mediaservo/pyproject.toml", "version = \""),
    ("bindings/python/mediaservo/mediaservo/__init__.py", "__version__ = \""),
    ("bindings/node/package.json", "\"version\": \""),
];

/// Rule 2 as a pure function over (root, version) — fixture-testable.
pub fn check_copies(root: &Path, v: &str) -> Vec<String> {
    COPIES
        .iter()
        .filter(|(path, prefix)| {
            let pat = format!("{prefix}{v}\"");
            match std::fs::read_to_string(root.join(path)) {
                Ok(text) => !text.contains(&pat),
                Err(_) => true, // unreadable = stale copy for verdict purposes
            }
        })
        .map(|(path, _)| format!("{path} != {v}"))
        .collect()
}

/// Rule 1: workspace version via cargo metadata, anchored on `root` (the same
/// tree the files come from — cwd must not decide the truth).
pub fn workspace_version(root: &Path) -> Result<String, String> {
    let out = std::process::Command::new("cargo")
        .current_dir(root)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .map_err(|e| format!("cargo metadata failed to run: {e}"))?;
    if !out.status.success() {
        // Keep the last stderr line: a wrong --root / broken workspace is otherwise
        // indistinguishable from "cargo is not installed".
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
        return Err(format!("cargo metadata failed ({last})"));
    }
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata JSON: {e}"))?;
    pick_workspace_version(&json)
}

/// Pure half of rule 1 — fixture-testable.
fn pick_workspace_version(json: &serde_json::Value) -> Result<String, String> {
    const DELIVERY: [&str; 4] = [
        "mediaservo-host",
        "mediaservo-server",
        "mediaservo-field",
        "mediaservo-client",
    ];
    let pkgs = json["packages"]
        .as_array()
        .ok_or_else(|| "cargo metadata: no packages array".to_string())?;
    let mut seen: Vec<(&str, String)> = Vec::new();
    for name in DELIVERY {
        let v = pkgs
            .iter()
            .find(|p| p["name"].as_str() == Some(name))
            .and_then(|p| p["version"].as_str())
            .ok_or_else(|| format!("{name} package not found in cargo metadata"))?;
        seen.push((name, v.to_string()));
    }
    let (first_name, first) = &seen[0];
    if let Some((name, v)) = seen.iter().find(|(_, v)| v != first) {
        return Err(format!(
            "delivery crate versions disagree: {first_name} = {first}, {name} = {v} \
             (D303: all four inherit the workspace version)"
        ));
    }
    Ok(first.clone())
}

/// Face: rc table in lib.rs doc.
pub fn check(root: &Path) -> i32 {
    let v = match workspace_version(root) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FAIL: {e}");
            return 1;
        }
    };
    let bad = check_copies(root, &v);
    if bad.is_empty() {
        println!("bindings parity ok ({v})");
        0
    } else {
        eprintln!("{}", bad.join("\n"));
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(pyproject: &str, init: &str, pkgjson: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("bindings/python/mediaservo/mediaservo")).unwrap();
        std::fs::create_dir_all(dir.path().join("bindings/node")).unwrap();
        std::fs::write(dir.path().join("bindings/python/mediaservo/pyproject.toml"), pyproject)
            .unwrap();
        std::fs::write(dir.path().join("bindings/python/mediaservo/mediaservo/__init__.py"), init)
            .unwrap();
        std::fs::write(dir.path().join("bindings/node/package.json"), pkgjson).unwrap();
        dir
    }

    #[test]
    fn green_when_all_three_carry_the_version() {
        let dir = tree(
            "[project]\nversion = \"1.2.3\"\n",
            "__version__ = \"1.2.3\"\n",
            "{ \"name\": \"x\", \"version\": \"1.2.3\" }\n",
        );
        assert!(check_copies(dir.path(), "1.2.3").is_empty());
    }

    #[test]
    fn planted_drift_flags_exactly_the_stale_copy() {
        let dir = tree(
            "[project]\nversion = \"1.2.3\"\n",
            "__version__ = \"9.9.9\"\n", // planted stale
            "{ \"version\": \"1.2.3\" }\n",
        );
        assert_eq!(
            check_copies(dir.path(), "1.2.3"),
            ["bindings/python/mediaservo/mediaservo/__init__.py != 1.2.3"]
        );
    }

    #[test]
    fn prefix_mismatch_is_stale_too() {
        // `__version__ = "1.2.3"` must appear with the EXACT pattern — a bare
        // `1.2.3` elsewhere does not satisfy it (python substring test pinned)
        let dir = tree("version = 1.2.3\n", "__version__ = '1.2.3'\n", "{ \"version\": 1.2.3 }\n");
        assert_eq!(check_copies(dir.path(), "1.2.3").len(), 3);
    }

    #[test]
    fn missing_file_counts_as_stale() {
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(check_copies(empty.path(), "1.0.0").len(), 3);
    }

    fn meta(versions: &[(&str, &str)]) -> serde_json::Value {
        let pkgs: Vec<serde_json::Value> = versions
            .iter()
            .map(|(n, v)| serde_json::json!({ "name": n, "version": v }))
            .collect();
        serde_json::json!({ "packages": pkgs })
    }

    const ALL_0_1_4: [(&str, &str); 4] = [
        ("mediaservo-host", "0.1.4"),
        ("mediaservo-server", "0.1.4"),
        ("mediaservo-field", "0.1.4"),
        ("mediaservo-client", "0.1.4"),
    ];

    #[test]
    fn workspace_version_is_the_agreed_delivery_version() {
        assert_eq!(pick_workspace_version(&meta(&ALL_0_1_4)).as_deref(), Ok("0.1.4"));
    }

    #[test]
    fn a_re_added_literal_is_loud() {
        let mut v = ALL_0_1_4;
        v[3].1 = "0.1.3";
        let err = pick_workspace_version(&meta(&v)).unwrap_err();
        assert!(err.contains("disagree"), "{err}");
        assert!(err.contains("mediaservo-client = 0.1.3"), "{err}");
    }

    #[test]
    fn missing_delivery_crate_is_an_error() {
        let err = pick_workspace_version(&meta(&ALL_0_1_4[..2])).unwrap_err();
        assert!(err.contains("mediaservo-field"), "{err}");
    }
}
