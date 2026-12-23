//! In-memory brute-force protection (M1; F15/F18).
//!
//! Per-IP and per-account buckets, IPv6 `/64` aggregation, bounded LRU-ish
//! eviction, exponential lockout that auto-unlocks (never permanently locks an
//! admin account), and a 429 + Retry-After contract.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_ENTRIES: usize = 4096;
const LOGIN_FREE_FAILURES: u32 = 5;
const BASE_LOCK_SECS: u64 = 30;
const MAX_LOCK_SECS: u64 = 15 * 60;

#[derive(Debug, Clone)]
struct LoginState {
    failures: u32,
    locked_until: Option<Instant>,
    last_seen: Instant,
}

#[derive(Debug, Clone)]
struct Bucket {
    tokens: f64,
    last: Instant,
    capacity: f64,
    refill_per_sec: f64,
    last_seen: Instant,
}

#[derive(Debug)]
struct Inner {
    logins: HashMap<String, LoginState>,
    buckets: HashMap<String, Bucket>,
}

#[derive(Debug)]
pub struct RateLimiter {
    inner: Mutex<Inner>,
    pub trusted_proxies: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limited {
    pub retry_after_secs: u64,
}

impl RateLimiter {
    pub fn new(trusted_proxies: Vec<String>) -> Self {
        Self {
            inner: Mutex::new(Inner { logins: HashMap::new(), buckets: HashMap::new() }),
            trusted_proxies,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Normalize an IP key: IPv6 aggregates to /64 (first 8 bytes).
    pub fn ip_key(raw: &str) -> String {
        let s = raw.trim().trim_matches('"');
        match s.parse::<IpAddr>() {
            Ok(IpAddr::V6(v6)) => {
                let masked = u128::from(v6) & !(u128::MAX >> 64);
                format!("ip:{}", IpAddr::V6(std::net::Ipv6Addr::from(masked)))
            }
            Ok(ip) => format!("ip:{ip}"),
            Err(_) => format!("ip:{s}"),
        }
    }

    fn client_key(&self, xff: Option<&str>, fallback: &str) -> String {
        if !self.trusted_proxies.is_empty()
            && let Some(first) = xff.and_then(|h| h.split(',').next())
        {
            return Self::ip_key(first);
        }
        Self::ip_key(fallback)
    }

    /// Login attempt gate: checks per-IP and per-account pre-locks.
    /// Returns Err(429 retry-after) when locked/limited.
    pub fn check_login(
        &self,
        account: &str,
        xff: Option<&str>,
        peer: &str,
        now: Instant,
    ) -> Result<(), Limited> {
        let ipk = self.client_key(xff, peer);
        let acctk = format!("acct:{}", account.to_ascii_lowercase());
        let mut inner = self.lock();
        // per-IP token bucket: 10 attempts burst, slow refill (Argon2 cost ~hundreds of ms)
        if let Some(limited) = take_bucket(&mut inner, &ipk, now, 10.0, 0.01) {
            return Err(limited);
        }
        for key in [&acctk] {
            if let Some(st) = inner.logins.get(key) {
                if let Some(until) = st.locked_until {
                    if until > now {
                        let retry = until.duration_since(now).as_secs().max(1);
                        return Err(Limited { retry_after_secs: retry });
                    }
                }
            }
        }
        Ok(())
    }

    pub fn record_login(&self, account: &str, success: bool, now: Instant) {
        let acctk = format!("acct:{}", account.to_ascii_lowercase());
        let mut inner = self.lock();
        if success {
            inner.logins.remove(&acctk);
            return;
        }
        let st = inner.logins.entry(acctk).or_insert(LoginState {
            failures: 0,
            locked_until: None,
            last_seen: now,
        });
        st.failures = st.failures.saturating_add(1);
        st.last_seen = now;
        if st.failures > LOGIN_FREE_FAILURES {
            let exp = st.failures - LOGIN_FREE_FAILURES - 1;
            let secs = BASE_LOCK_SECS.saturating_mul(1u64 << exp.min(6)).min(MAX_LOCK_SECS);
            st.locked_until = Some(now + Duration::from_secs(secs));
        }
        evict_logins(&mut inner);
    }

    /// Generic endpoint bucket check (exchange, capabilities, ws-ticket, back-channel...).
    pub fn check_bucket(
        &self,
        name: &str,
        xff: Option<&str>,
        peer: &str,
        now: Instant,
        capacity: f64,
        refill_per_sec: f64,
    ) -> Result<(), Limited> {
        let key = format!("{}:{}", name, self.client_key(xff, peer));
        let mut inner = self.lock();
        if let Some(limited) = take_bucket(&mut inner, &key, now, capacity, refill_per_sec) {
            return Err(limited);
        }
        Ok(())
    }
}

fn take_bucket(
    inner: &mut Inner,
    key: &str,
    now: Instant,
    capacity: f64,
    refill_per_sec: f64,
) -> Option<Limited> {
    let b = inner.buckets.entry(key.to_string()).or_insert(Bucket {
        tokens: capacity,
        last: now,
        capacity,
        refill_per_sec,
        last_seen: now,
    });
    let elapsed = now.saturating_duration_since(b.last).as_secs_f64();
    b.tokens = (b.tokens + elapsed * b.refill_per_sec).min(b.capacity);
    b.last = now;
    b.last_seen = now;
    b.capacity = capacity;
    b.refill_per_sec = refill_per_sec;
    if b.tokens >= 1.0 {
        b.tokens -= 1.0;
        None
    } else {
        let missing = 1.0 - b.tokens;
        let retry = (missing / refill_per_sec).ceil().max(1.0) as u64;
        Some(Limited { retry_after_secs: retry })
    }
}

fn evict_logins(inner: &mut Inner) {
    if inner.logins.len() <= MAX_ENTRIES {
        return;
    }
    let mut entries: Vec<(String, Instant)> = inner
        .logins
        .iter()
        .filter(|(_, v)| v.locked_until.is_none_or(|t| t <= Instant::now()))
        .map(|(k, v)| (k.clone(), v.last_seen))
        .collect();
    entries.sort_by_key(|(_, t)| *t);
    for (k, _) in entries.into_iter().take(inner.logins.len().saturating_sub(MAX_ENTRIES)) {
        inner.logins.remove(&k);
    }
    if inner.buckets.len() > MAX_ENTRIES * 2 {
        let mut b: Vec<(String, Instant)> =
            inner.buckets.iter().map(|(k, v)| (k.clone(), v.last_seen)).collect();
        b.sort_by_key(|(_, t)| *t);
        for (k, _) in b.into_iter().take(inner.buckets.len() - MAX_ENTRIES) {
            inner.buckets.remove(&k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn ipv6_is_aggregated_to_64() {
        assert_eq!(
            RateLimiter::ip_key("2001:db8:abcd:0012:1111:2222:3333:4444"),
            RateLimiter::ip_key("2001:db8:abcd:0012:9999:aaaa:bbbb:cccc")
        );
        assert_ne!(
            RateLimiter::ip_key("2001:db8:abcd:0012::1"),
            RateLimiter::ip_key("2001:db8:abcd:0013::1")
        );
    }

    #[test]
    fn account_lockout_is_exponential_and_auto_unlocks() {
        let rl = RateLimiter::new(vec![]);
        let t0 = Instant::now();
        for i in 0..5 {
            assert!(rl.check_login("alice", None, "1.2.3.4", t0 + Duration::from_millis(i)).is_ok());
            rl.record_login("alice", false, t0 + Duration::from_millis(i));
        }
        // 6th failure locks (so a 7th attempt is rejected)
        rl.record_login("alice", false, t0 + Duration::from_millis(10));
        let limited = rl.check_login("alice", None, "1.2.3.4", t0 + Duration::from_millis(20)).unwrap_err();
        assert!(limited.retry_after_secs >= 1);
        // auto unlock after time passes
        let later = t0 + Duration::from_secs(3600);
        assert!(rl.check_login("alice", None, "1.2.3.4", later).is_ok());
        rl.record_login("alice", true, later);
        assert!(rl.check_login("alice", None, "1.2.3.4", later).is_ok());
    }

    #[test]
    fn ip_bucket_returns_retry_after() {
        let rl = RateLimiter::new(vec![]);
        let t0 = Instant::now();
        for _ in 0..3 {
            assert!(rl.check_bucket("login", None, "9.9.9.9", t0, 3.0, 1.0).is_ok());
        }
        let err = rl.check_bucket("login", None, "9.9.9.9", t0, 3.0, 1.0).unwrap_err();
        assert!(err.retry_after_secs >= 1);
    }

    #[test]
    fn xff_ignored_unless_trusted_proxy_configured() {
        let untrusted = RateLimiter::new(vec![]);
        let t0 = Instant::now();
        // spoofed XFF must not create a separate bucket -> still limited from peer bucket
        assert!(untrusted.check_bucket("login", Some("1.1.1.1"), "8.8.8.8", t0, 1.0, 0.01).is_ok());
        let err = untrusted.check_bucket("login", Some("2.2.2.2"), "8.8.8.8", t0, 1.0, 0.01).unwrap_err();
        assert!(err.retry_after_secs >= 1);
        let trusted = RateLimiter::new(vec!["127.0.0.1".into()]);
        assert!(trusted.check_bucket("login", Some("1.1.1.1"), "127.0.0.1", t0, 1.0, 0.01).is_ok());
        // different forwarded IP has its own bucket
        assert!(trusted.check_bucket("login", Some("2.2.2.2"), "127.0.0.1", t0, 1.0, 0.01).is_ok());
    }
}
