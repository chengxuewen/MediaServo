//! Runtime memory budget resolver (Phase S ruling 23/A) shared by server-diag.
//!
//! Priority: `MEM_LIMIT` env (units parsed) -> cgroup v2 `memory.max` ->
//! default 512 MiB. The budget is a derived runtime value, not a `server.yaml`
//! key. Ring allocation gets a placeholder ratio of the budget (TODO(A7)).

pub const DEFAULT_MEMORY_BUDGET_BYTES: u64 = 512 * 1024 * 1024;
/// TODO(A7): placeholder ratio after measured ring/field sizes.
pub const RING_BUDGET_RATIO_PERCENT: u64 = 25;

/// Parse a human memory size: plain bytes or suffix k/m/g (case-insensitive,
/// optional trailing b, e.g. "512m", "1G", "1048576"). Reject zero/overflow.
pub fn parse_mem_limit(raw: &str) -> Option<u64> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    let (digits, mult) =
        if let Some(v) = s.strip_suffix('b') { (v, 1u64) } else { (s.as_str(), 1u64) };
    let (num, mult) = match digits.as_bytes().last().copied() {
        Some(b'k') => (&digits[..digits.len() - 1], 1024u64),
        Some(b'm') => (&digits[..digits.len() - 1], 1024 * 1024),
        Some(b'g') => (&digits[..digits.len() - 1], 1024 * 1024 * 1024),
        _ => (digits, mult),
    };
    let n: u64 = num.trim().parse().ok()?;
    if n == 0 {
        return None;
    }
    n.checked_mul(mult)
}

/// Resolve the budget from injected sources (pure/testable).
pub fn resolve_memory_budget(
    env_mem_limit: Option<&str>,
    cgroup_max: Option<&str>,
) -> (u64, &'static str) {
    if let Some(raw) = env_mem_limit
        && let Some(v) = parse_mem_limit(raw)
        && v >= 16 * 1024 * 1024
    {
        return (v, "env_MEM_LIMIT");
    }
    if let Some(raw) = cgroup_max {
        let t = raw.trim();
        if t != "max"
            && let Ok(v) = t.parse::<u64>()
            && v >= 16 * 1024 * 1024
        {
            return (v, "cgroup_v2_memory_max");
        }
    }
    (DEFAULT_MEMORY_BUDGET_BYTES, "default_512MiB")
}

/// Production resolver: env MEM_LIMIT, then `/sys/fs/cgroup/memory.max`.
pub fn resolve_memory_budget_now() -> (u64, &'static str) {
    let env = std::env::var("MEM_LIMIT").ok();
    let cg = std::fs::read_to_string("/sys/fs/cgroup/memory.max").ok();
    resolve_memory_budget(env.as_deref(), cg.as_deref())
}

pub fn ring_budget_bytes(total_budget: u64) -> u64 {
    total_budget / 100 * RING_BUDGET_RATIO_PERCENT
}

/// Conservative fixed-schema estimate per ring sample (bytes).
pub const RING_SAMPLE_ESTIMATE_BYTES: u64 = 4096;

/// Ring hard budget check at startup: max_rooms * window_secs * per-sample estimate.
pub fn estimated_ring_bytes(max_rooms_tracked: usize, ring_window_secs: u64) -> u64 {
    (max_rooms_tracked as u64)
        .saturating_mul(ring_window_secs)
        .saturating_mul(RING_SAMPLE_ESTIMATE_BYTES)
}

pub fn validate_ring_budget(
    max_rooms_tracked: usize,
    ring_window_secs: u64,
    total_budget: u64,
) -> Result<u64, String> {
    let ring = estimated_ring_bytes(max_rooms_tracked, ring_window_secs);
    let allowed = ring_budget_bytes(total_budget);
    if ring > allowed {
        return Err(format!(
            "diag ring budget exceeded: ring_bytes={ring} > allowance={allowed} (total budget={total_budget})"
        ));
    }
    Ok(ring)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mem_limit_units_and_rejects_invalid() {
        assert_eq!(parse_mem_limit("512m"), Some(512 * 1024 * 1024));
        assert_eq!(parse_mem_limit("1G"), Some(1024 * 1024 * 1024));
        assert_eq!(parse_mem_limit("1048576"), Some(1048576));
        assert_eq!(parse_mem_limit("1mb"), Some(1024 * 1024));
        for bad in ["", "0", "abc", "-1", "512x"] {
            assert_eq!(parse_mem_limit(bad), None, "{bad}");
        }
    }

    #[test]
    fn budget_priority_env_cgroup_default() {
        assert_eq!(resolve_memory_budget(Some("1g"), Some("268435456")).1, "env_MEM_LIMIT");
        assert_eq!(resolve_memory_budget(Some("bad"), Some("268435456")).1, "cgroup_v2_memory_max");
        assert_eq!(resolve_memory_budget(None, Some("max")).0, DEFAULT_MEMORY_BUDGET_BYTES);
    }

    #[test]
    fn ring_budget_validation() {
        let total = 512 * 1024 * 1024;
        assert!(validate_ring_budget(256, 60, total).is_ok());
        assert!(validate_ring_budget(100_000, 3600, total).is_err());
    }
}
