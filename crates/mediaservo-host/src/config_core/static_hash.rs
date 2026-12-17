//! Static config fingerprint (host-config-unification rulings 1=A / 6=A).
//!
//! `static_config_hash` is the identity of the ACTIVE static config: parse the
//! YAML value tree, strip the `diag.runtime` subtree, canonicalize (recursive
//! key sorting + fixed scalar encoding) and hash. Comments, indentation, key
//! order and CRLF/LF differences do not change it; any static semantic change
//! does. A whole-file YAML syntax error is an error — callers must refuse
//! without touching ledger/running or tearing down.
//!
//! The raw byte hash stays available as `ledger::file_hash` for file-change
//! watching and diagnostics only.

use sha2::{Digest, Sha256};

fn canonical_value(v: &serde_yaml::Value, out: &mut String) {
    match v {
        serde_yaml::Value::Null => out.push_str("null"),
        serde_yaml::Value::Bool(b) => out.push_str(if *b { "bool:true" } else { "bool:false" }),
        serde_yaml::Value::Number(n) => {
            out.push_str("num:");
            out.push_str(&n.to_string());
        }
        serde_yaml::Value::String(s) => {
            out.push_str("str:");
            out.push_str(&serde_json::to_string(s).unwrap_or_default());
        }
        serde_yaml::Value::Sequence(seq) => {
            out.push('[');
            for item in seq {
                canonical_value(item, out);
                out.push(',');
            }
            out.push(']');
        }
        serde_yaml::Value::Mapping(map) => {
            let mut pairs: Vec<(String, String)> = map
                .iter()
                .map(|(k, val)| {
                    let mut ks = String::new();
                    canonical_value(k, &mut ks);
                    let mut vs = String::new();
                    canonical_value(val, &mut vs);
                    (ks, vs)
                })
                .collect();
            pairs.sort_by(|a, b| a.0.cmp(&b.0));
            out.push('{');
            for (k, val) in pairs {
                out.push_str(&k);
                out.push(':');
                out.push_str(&val);
                out.push(',');
            }
            out.push('}');
        }
        serde_yaml::Value::Tagged(t) => {
            out.push_str("tag:");
            out.push_str(&t.tag.to_string());
            out.push('(');
            canonical_value(&t.value, out);
            out.push(')');
        }
    }
}

/// Canonical form of a parsed YAML value tree with `diag.runtime` stripped.
/// For host config identity an empty/null `diag:` (what remains after adding
/// only `diag.runtime` to a config with no active diag section) is equivalent
/// to an absent `diag:` section and is normalized away.
pub fn canonical_static_form(doc: &serde_yaml::Value) -> String {
    let mut stripped = mediaservo_diag::config::strip_diag_runtime(doc);
    let empty_diag = stripped.get("diag").is_some_and(|diag| {
        diag.is_null() || diag.as_mapping().is_some_and(|map| map.is_empty())
    });
    if empty_diag && let Some(root) = stripped.as_mapping_mut() {
        root.remove(serde_yaml::Value::String("diag".to_string()));
    }
    let mut out = String::new();
    canonical_value(&stripped, &mut out);
    out
}

/// Static config fingerprint from raw host.yaml bytes. `Err` covers invalid
/// UTF-8 or a YAML syntax error (the whole document cannot be parsed).
pub fn static_config_hash_bytes(bytes: &[u8]) -> Result<String, String> {
    let raw = std::str::from_utf8(bytes).map_err(|e| format!("not valid utf-8: {e}"))?;
    static_config_hash(raw)
}

/// Static config fingerprint from host.yaml text.
pub fn static_config_hash(raw: &str) -> Result<String, String> {
    let doc: serde_yaml::Value = serde_yaml::from_str(raw).map_err(|e| format!("YAML parse error: {e}"))?;
    let canonical = canonical_static_form(&doc);
    let digest = Sha256::digest(canonical.as_bytes());
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "sources:\n  - id: cam0\nstreams:\n  - id: s0\n    source: cam0\ndiag:\n  quota_bytes: 4294967296\n  runtime:\n    log_level: info\n    sample_interval_secs: 1\n";

    #[test]
    fn runtime_change_keeps_static_hash() {
        let a = static_config_hash(BASE).unwrap();
        let b = static_config_hash(
            "sources:\n  - id: cam0\nstreams:\n  - id: s0\n    source: cam0\ndiag:\n  quota_bytes: 4294967296\n  runtime:\n    log_level: debug\n    sample_interval_secs: 5\n",
        )
        .unwrap();
        assert_eq!(a, b, "runtime-only edit must keep the static identity");
    }

    #[test]
    fn static_change_changes_hash() {
        let a = static_config_hash(BASE).unwrap();
        let b = static_config_hash(&BASE.replace("4294967296", "8589934592")).unwrap();
        assert_ne!(a, b, "static semantic change must change the fingerprint");
    }

    #[test]
    fn comments_key_order_crlf_ignored() {
        let a = static_config_hash(BASE).unwrap();
        let reformatted = "# leading comment\r\nstreams:\r\n  - source: cam0\r\n    id: s0\r\nsources:\r\n  - id: cam0\r\n\r\ndiag:\r\n  quota_bytes: 4294967296\r\n";
        let b = static_config_hash(reformatted).unwrap();
        assert_eq!(a, b, "comments/order/CRLF must not change the static fingerprint");
    }

    #[test]
    fn malformed_yaml_returns_error() {
        assert!(static_config_hash("sources:\n  - id: cam0\n  bad: [unclosed\n").is_err());
        assert!(static_config_hash_bytes(&[0xff, 0xfe]).is_err());
    }

    #[test]
    fn runtime_only_addition_to_config_without_diag_section_keeps_hash() {
        let without_diag = "sources:\n  - id: cam0\nstreams:\n  - id: s0\n    source: cam0\n";
        let with_runtime =
            format!("{without_diag}diag:\n  runtime:\n    log_level: debug\n");
        assert_eq!(
            static_config_hash(without_diag).unwrap(),
            static_config_hash(&with_runtime).unwrap(),
            "adding only diag.runtime must not change the host static identity"
        );
    }

    #[test]
    fn canonical_static_form_is_pinned() {
        let doc: serde_yaml::Value = serde_yaml::from_str(BASE).unwrap();
        let canonical = canonical_static_form(&doc);
        assert_eq!(
            canonical,
            "{str:\"diag\":{str:\"quota_bytes\":num:4294967296,},str:\"sources\":[{str:\"id\":str:\"cam0\",},],str:\"streams\":[{str:\"id\":str:\"s0\",str:\"source\":str:\"cam0\",},],}"
        );
        assert_eq!(
            static_config_hash(BASE).unwrap(),
            "79ec3af0ecad3a50fb5116bfde8f83b760d78f698637fc697f6a154cb0705229"
        );
    }
}
