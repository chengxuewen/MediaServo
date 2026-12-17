use super::MigratePrefer;

/// Parsed `config migrate` CLI flags + remaining positional tokens (the
/// host/server callers feed the positionals to their own dir parser).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrateCliParsed {
    pub positional: Vec<String>,
    pub yes: bool,
    pub prefer: Option<MigratePrefer>,
}

pub fn parse_migrate_cli_args(
    tokens: impl Iterator<Item = String>,
) -> Result<MigrateCliParsed, String> {
    let mut positional = Vec::new();
    let mut yes = false;
    let mut prefer_main = false;
    let mut prefer_legacy = false;
    for t in tokens {
        match t.as_str() {
            "--yes" => yes = true,
            "--prefer-main" => prefer_main = true,
            "--prefer-legacy" => prefer_legacy = true,
            t if t.starts_with("--") => return Err(format!("unknown option: {t}")),
            _ => positional.push(t),
        }
    }
    if prefer_main && prefer_legacy {
        return Err("--prefer-main and --prefer-legacy are mutually exclusive".to_string());
    }
    let prefer = if prefer_main {
        Some(MigratePrefer::Main)
    } else if prefer_legacy {
        Some(MigratePrefer::Legacy)
    } else {
        None
    };
    Ok(MigrateCliParsed { positional, yes, prefer })
}

/// Timestamp label for backup/legacy archive names (seconds since epoch keeps
/// this helper dependency-free; callers/tests may pass any string).
pub fn timestamp_now() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string())
}
