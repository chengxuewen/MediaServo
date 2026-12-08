//! P5 static guard: a DashMap guard must never be alive across an `.await`.
//!
//! Root cause of the 2026-12-01 7-8 client stall: `SfuManager` held `DashMap` guards across
//! mediasoup worker RPCs. `parking_lot` shard locks are *thread-level*, so holding one parks the
//! tokio worker itself -- two blocked workers on a 2-CPU container stop the accept loop, and caddy
//! reports `dial tcp ... i/o timeout` while the process is still alive.
//!
//! `clippy::await_holding_lock` does not see DashMap/parking_lot guards, so this file scans the
//! source instead. Rule: **inside an `async fn`, the listed field must not be touched at all** --
//! not even by reference (`let r = &self.rooms;` keeps the shard alive just as well).
//! Sync helpers and accessors own every guard; they return owned clones.
//!
//! Self-verifying: `detector_catches_a_known_violation` proves the matcher still fails on both the
//! direct and the aliased guard shape, and the scan asserts its cut marker plus a minimum number of
//! scanned functions -- a truncated scan cannot silently turn this gate green.

/// (source, cut-at marker for the test modules, receiver, field, source text)
const RULES: &[(&str, &str, &str, &str, &str)] = &[
    ("sfu.rs", "#[cfg(all(test", "self", "rooms", include_str!("../src/sfu.rs")),
    (
        "signaling.rs",
        "\nmod tests {",
        "server",
        "pending_messages",
        include_str!("../src/signaling.rs"),
    ),
    ("signaling.rs", "\nmod tests {", "server", "floor_rooms", include_str!("../src/signaling.rs")),
];

/// Every `async fn` in `src`: (name, byte offset, body).
fn async_bodies(src: &str) -> Vec<(&str, usize, &str)> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(pos) = src[from..].find("async fn ") {
        let start = from + pos;
        let rest = &src[start + "async fn ".len()..];
        let name_end =
            rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
        let name = &rest[..name_end];
        let Some(brace_rel) = src[start..].find('{') else { break };
        let brace = start + brace_rel;
        let mut depth = 0usize;
        let mut end = None;
        for (i, b) in bytes.iter().enumerate().skip(brace) {
            match b {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else { break };
        out.push((name, start, &src[brace..=end]));
        from = end + 1;
    }
    out
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whitespace-insensitive `receiver.field` match (rustfmt splits `self\n.rooms` at 100 cols,
/// which is exactly where the hot spots were). No trailing `.` is required: a **reference**
/// (`let r = &self.rooms;`) keeps the shard lock alive just as well as a chained call, so the
/// bare field mention is the thing to forbid.
fn mentions(body: &str, receiver: &str, field: &str) -> bool {
    let squeezed: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    let needle = format!("{receiver}.{field}");
    let mut from = 0;
    while let Some(i) = squeezed[from..].find(&needle) {
        let at = from + i;
        let prev_is_ident = squeezed[..at].chars().next_back().is_some_and(is_ident);
        // `self.rooms_x` / `self.roomsy` are different identifiers, not this field.
        let next_is_ident = squeezed[at + needle.len()..].chars().next().is_some_and(is_ident);
        if !prev_is_ident && !next_is_ident {
            return true;
        }
        from = at + 1;
    }
    false
}

/// Production source only (the test modules below the marker are full of legitimate guard tests).
fn production_src<'a>(src: &'a str, cut: &str, path: &str) -> &'a str {
    match src.find(cut) {
        Some(i) => &src[..i],
        None => panic!(
            "cut marker {cut:?} not found in {path}; the scanner would cover the test modules"
        ),
    }
}

fn violations_of(prod: &str, receiver: &str, field: &str) -> Vec<(String, usize)> {
    async_bodies(prod)
        .into_iter()
        .filter(|(_, _, body)| mentions(body, receiver, field))
        .map(|(name, start, _)| (name.to_string(), prod[..start].lines().count()))
        .collect()
}

#[test]
fn no_dashmap_guard_in_async_fns() {
    let mut problems = Vec::new();
    let mut scanned = 0usize;
    for (path, cut, receiver, field, src) in RULES {
        let prod = production_src(src, cut, path);
        scanned += async_bodies(prod).len();
        for (fname, line) in violations_of(prod, receiver, field) {
            problems
                .push(format!("{path}:{line}: async fn `{fname}` touches `{receiver}.{field}`"));
        }
    }
    // Coverage floor: a truncated scan (lost cut marker, broken brace walk) must not pass silently.
    assert!(
        scanned >= 10,
        "only {scanned} async fns scanned -- the source scan is truncated, not clean"
    );
    assert!(
        problems.is_empty(),
        "DashMap guard reachable from an async fn (go through a sync accessor instead):\n  {}",
        problems.join("\n  ")
    );
}

/// R3 discipline: a gate that cannot fail is decoration. This proves the matcher still sees both
/// guard shapes -- the chained call (rustfmt line-split form) and the aliased reference.
#[test]
fn detector_catches_a_known_violation() {
    let split = "impl X { pub async fn f(&self) {\n  let g = self\n    .rooms\n    .get(\"r\");\n  g.await;\n} }";
    assert_eq!(
        violations_of(split, "self", "rooms"),
        vec![("f".to_string(), 1)],
        "detector must flag the split-form guard"
    );

    let aliased =
        "impl X { pub async fn h(&self) { let r = &self.rooms; r.get(\"x\"); foo().await; } }";
    assert_eq!(
        violations_of(aliased, "self", "rooms"),
        vec![("h".to_string(), 1)],
        "a borrowed `&self.rooms` keeps the shard alive and must be flagged too"
    );

    let clean = "impl X { pub async fn g(&self) { let h = self.router_handle(\"r\"); h.await; } }";
    assert!(violations_of(clean, "self", "rooms").is_empty());

    let other_field = "impl X { pub async fn k(&self) { let n = self.rooms_x.len(); n.await; } }";
    assert!(
        violations_of(other_field, "self", "rooms").is_empty(),
        "similar names are not this field"
    );
}
