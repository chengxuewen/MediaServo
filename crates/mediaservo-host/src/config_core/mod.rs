//! T1″ batch2 — config-core spine (annex §2: one executor, seven steps, flock-serialized).
//!
//! Single serialized executor for host-config activation: in-lock fingerprint re-read,
//! validate + C40 token pre-check, staging render, registry-sourced reverse-order
//! teardown, C25 SHM clear, hard dual-topology verification gate, prepare/commit
//! (pending_apply before activation) and reconcile + ledger. Batch4 routes the CLI/agent
//! verbs through `execute`; this batch ships the callable core only — no bells, no
//! protocol fields.
//!
//! Topology contract: `AgentRun` = the executor IS the agent process (it never stops
//! itself; the declarative apply swaps it last), `CliRun` = a CLI process executes and
//! may stop the agent too.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub use self::ledger::{Ledger, file_hash, short12};
pub use self::static_hash::{static_config_hash, static_config_hash_bytes};
use crate::conflict::{self, SurvivorInfo};
use crate::framebus_ns;
use crate::translate;

/// Bounded retry budget for iceoryx2 dead-node cleanup after the first try pass.
const DEAD_NODE_RETRY_TIMEOUT: Duration = Duration::from_millis(500);

/// Cleanup degradation decision (pure, table-tested): a failed_cleanups count alone never
/// blocks apply; only a retried failure combined with observed child service-open failure or
/// repeated degradation falls back to "AgentRun skips cleanup + CliRun scoped residue clear".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupFallback {
    None,
    FailedNonFatal,
    CliRunScopedOnly,
}

pub fn cleanup_fallback_decision(
    retried: bool,
    failed_cleanups: u64,
    child_service_open_failure: bool,
    repeated_degradation: bool,
) -> CleanupFallback {
    if failed_cleanups == 0 {
        return CleanupFallback::None;
    }
    if retried && (child_service_open_failure || repeated_degradation) {
        return CleanupFallback::CliRunScopedOnly;
    }
    CleanupFallback::FailedNonFatal
}

pub mod ledger;
pub mod static_hash;

use self::ledger::{Flags, LastPush, PendingApply, Running, now_rfc3339};

/// Blocking flock budget for step0 — a queued bell waits for the running core, it does
/// not skip it (annex §3: every trigger queues here).
const LOCK_TIMEOUT: Duration = Duration::from_secs(120);
/// step5 teardown-verification retry budget (annex §2: "Retry-with-timeout ~15s").
const GATE_TIMEOUT: Duration = Duration::from_secs(15);
/// Shared poll step for the lock wait and the verification gate.
const RETRY_STEP: Duration = Duration::from_millis(500);
/// Staging file name (activated only by the step6 rename).
const STAGING_NAME: &str = "oxfile.toml.staging";
/// Which process runs the core (annex §2 step3/step5 dual topology).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topology {
    /// host-agent executes: the agent entry stays in the registry and is swapped by apply.
    AgentRun,
    /// CLI executes: the agent is torn down too; the gate expects a fully empty registry.
    CliRun,
}

/// Who/why this run happened — self-report labels written into the ledger (§9.2:
/// "push" | "local" | "cli" origin, actor when known).
#[derive(Debug, Clone, Copy)]
pub struct ExecuteOpts<'a> {
    pub origin: &'a str,
    pub actor: Option<&'a str>,
}

/// End state of one core run.
#[derive(Debug)]
pub enum Outcome {
    /// Fingerprint already running (verified in-lock), nothing touched.
    NoOp { hash: String },
    /// Fresh cluster live and reconciled; ledger committed.
    Applied { hash: String },
    /// Config refused at a gate — old cluster keeps running untouched.
    Refused { reason: String },
    /// Teardown verification failed (step5): refused to start over corpses, new oxfile
    /// NOT activated; `survivors` are instance-scoped family processes still alive.
    Residue { survivors: Vec<SurvivorInfo> },
}

/// File-watch bell verdict (T1b3 k2): debounce over a 2s sampling loop so half-written
/// edits never reach the core. See [`watch_tick`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchAction {
    /// Sample equals the baseline (or is an io-error None): keep watching.
    Follow,
    /// First sighting of a change: a second equal sample must confirm it.
    Wait,
    /// Confirmed change (two consecutive equal samples != baseline); carries the new
    /// fingerprint, which the bell adopts as baseline before running the core.
    Trigger(String),
}

/// Pure state machine of the file-watch bell: Trigger only when
/// `Some(cur) != baseline && Some(cur) == prev`. The in-lock fingerprint re-read inside
/// `execute` is the correctness net -- this machine is debounce, never authority.
pub fn watch_tick(cur: Option<String>, prev: Option<String>, baseline: &str) -> WatchAction {
    match cur {
        None => WatchAction::Follow,
        Some(h) if h == baseline => WatchAction::Follow,
        Some(h) if prev.as_deref() == Some(h.as_str()) => WatchAction::Trigger(h),
        Some(_) => WatchAction::Wait,
    }
}

/// Run the seven-step core once against `dir` (an initialized instance tree).
/// `force` bypasses only the step1 fingerprint short-circuit — every gate still applies.
/// Err is reserved for operational failures (lock timeout, io, oxmgr unrunnable, ledger
/// unwritable); every config-level rejection is a typed `Outcome`.
pub fn execute(
    dir: &Path,
    topo: Topology,
    force: bool,
    opts: &ExecuteOpts<'_>,
) -> Result<Outcome, String> {
    // k13 grace/debounce only protects the agent's autonomous boot/apply path; an explicit
    // CLI start/apply (CliRun) must recover a dead roster immediately (no debounce stall).
    let policy = match topo {
        Topology::AgentRun => K13Policy::default(),
        Topology::CliRun => K13Policy { grace: Duration::ZERO, required_missing: 1 },
    };
    execute_with_liveness(dir, topo, force, opts, &|dir, bytes, matches| {
        noop_may_skip_with(dir, bytes, matches, policy)
    })
}

/// Test seam: `execute` with the liveness probe injected. Production callers use
/// [`execute`] (whose probe shells out to oxmgr); deterministic tests can pass a
/// pure closure to exercise the fingerprint/no-op/refusal paths without touching
/// any real process.
#[doc(hidden)]
pub fn execute_with_liveness(
    dir: &Path,
    topo: Topology,
    force: bool,
    opts: &ExecuteOpts<'_>,
    liveness: &dyn Fn(&Path, &[u8], bool) -> bool,
) -> Result<Outcome, String> {
    // ── step0 — per-instance serialization (flock auto-releases on process death) ──
    let _guard = CoreLock::acquire(dir)?;

    // ── step1 — IN-LOCK re-read: the fingerprint check is the correctness boundary,
    // any bell-level pre-check outside is only an optimization and must not be trusted. ──
    let cfg_path = dir.join("etc").join("host.yaml");
    let bytes =
        std::fs::read(&cfg_path).map_err(|e| format!("read {} failed: {e}", cfg_path.display()))?;
    // Static fingerprint: whole-file YAML parse errors refuse without touching the
    // ledger/running or tearing anything down (ruling 6=A).
    let hash = match static_config_hash_bytes(&bytes) {
        Ok(hash) => hash,
        Err(e) => {
            return Ok(Outcome::Refused { reason: format!("host.yaml parse failed: {e}") });
        }
    };
    // Token ACL pre-check runs BEFORE the NoOp short-circuit: stale roster tokens must be
    // refused even when the config fingerprint matches and the old processes are alive.
    let cfg_str = match std::str::from_utf8(&bytes) {
        Ok(s) => s,
        Err(e) => {
            return Ok(Outcome::Refused { reason: format!("host.yaml is not valid utf-8: {e}") });
        }
    };
    let roster = match crate::translate::to_oxfile_in_dir(cfg_str, dir) {
        Ok(r) => r.tokens,
        Err(e) => return Ok(Outcome::Refused { reason: e }),
    };
    match crate::link_tokens::scan_link_tokens(dir, Some(&roster)) {
        Ok(scan) if scan.has_referenced_issues() => {
            let mut details: Vec<String> = Vec::new();
            for s in &scan.stale_referenced {
                details.push(format!("{} ({}/{} stale ACL)", s.file, s.role, s.node_id));
            }
            for inv in &scan.invalid_referenced {
                details.push(format!("{} (invalid: {})", inv.file, inv.error));
            }
            return Ok(Outcome::Refused {
                reason: format!(
                    "token pre-check (ACL): stale link token(s): {} — run `msrtc-host token renew {}`",
                    details.join(", "),
                    dir.display()
                ),
            });
        }
        Ok(_) => {}
        Err(e) => {
            return Ok(Outcome::Refused {
                reason: format!("token pre-check (ACL): scan failed: {e}"),
            });
        }
    }
    let mut led = Ledger::load(dir);
    let pending_mismatch = led.pending_apply.as_ref().is_some_and(|p| p.hash != hash);
    let running_match = led.running.as_ref().is_some_and(|r| r.hash == hash);
    if !should_reconcile(force, running_match, pending_mismatch, false)
        && liveness(dir, &bytes, running_match)
    {
        return Ok(Outcome::NoOp { hash });
    }

    // ── step1 validate gate — parse + D274 enum gates (inside stream_configs) +
    // V5 hmac-key guard (same source of truth as write_oxfile) + C40 token pre-check. ──
    let cfg = String::from_utf8(bytes).map_err(|e| format!("host.yaml is not valid utf-8: {e}"))?;
    if let Err(e) = translate::validate(&cfg) {
        return Ok(Outcome::Refused { reason: e });
    }
    // Static diag config (incl. diag.foxglove_bridge) is validated at apply/start
    // time too: invalid loopback/port config must be refused before any teardown.
    match serde_yaml::from_str::<serde_yaml::Value>(&cfg)
        .map_err(|e| format!("host.yaml parse failed: {e}"))
        .and_then(|doc| mediaservo_diag::config::parse_static_diag_config(&doc))
    {
        Ok(_) => {}
        Err(e) => return Ok(Outcome::Refused { reason: e }),
    }
    if let Some(rel) = translate::control_hmac_key_file(&cfg)? {
        let p = dir.join(rel); // absolute rel passes through join directly
        if !p.exists() {
            return Ok(Outcome::Refused {
                reason: format!(
                    "[control].hmac_key_file points to a missing file: {}",
                    p.display()
                ),
            });
        }
    }
    // Render the roster IN MEMORY first: the token set is exactly what the roster
    // references (the T1-e tri-state drops the recorder slot from the render when
    // explicitly disabled, so its token is only demanded when the slot lives).
    // The renderer hands back the token set it actually referenced — never scraped out of the text
    // again (plan host-path-space-safety, ruling 3: scraping silently stopped checking once quoting landed).
    let rendered = translate::to_oxfile_in_dir(&cfg, dir)?;
    let missing: Vec<String> =
        rendered.tokens.iter().filter(|p| !Path::new(p.as_str()).exists()).cloned().collect();
    if !missing.is_empty() {
        return Ok(Outcome::Refused {
            reason: format!(
                "token pre-check (C40): missing {} — run `token issue --all {}`",
                missing.join(", "),
                dir.display()
            ),
        });
    }

    // ── step2 — staging render (the live oxfile is untouched until the step6 rename) ──
    let staging = dir.join("run").join(STAGING_NAME);
    write_staging(&staging, &rendered.text)?;

    // ── step3 — reverse-order teardown; source = LIVE registry (only the registry
    // contains F11 ghosts — never the old/new roster) minus the executor's own agent. ──
    let env = translate::oxmgr_env(dir);
    let agent = translate::app_name("agent");
    let live = match translate::live_host_apps(&env) {
        Ok(v) => v,
        Err(e) => {
            remove_quiet(&staging);
            return Ok(Outcome::Refused { reason: format!("teardown source unavailable: {e}") });
        }
    };
    let targets: Vec<String> =
        live.iter().filter(|n| !(topo == Topology::AgentRun && **n == agent)).cloned().collect();
    for name in order_teardown(&targets) {
        stop_and_delete(&env, &name);
    }

    // ── step4 — C25 SHM residue clear (instance-scoped; AgentRun never deletes its own root) ──
    match topo {
        Topology::AgentRun => cleanup_agent_run_iceoryx(dir),
        Topology::CliRun => {
            let cleared = framebus_ns::clear_instance_bus_residue(dir);
            for w in &cleared.warnings {
                tracing::warn!(warning = %w, "config-core: C25 scoped cleanup warning");
            }
            tracing::info!(
                root_removed = cleared.root_removed,
                shm_removed = cleared.shm_removed,
                warnings = cleared.warnings.len(),
                "config-core: cleared instance iceoryx2 SHM residue (C25 scoped)"
            );
            println!("config-core: cleared instance iceoryx2 SHM residue (C25 scoped)");
        }
    }

    // ── step5 — teardown-verification gate (hard, dual-topology). Never start over
    // corpses: a dirty gate refuses before the new config is activated. ──
    let home_raw = translate::oxmgr_home(dir).to_string_lossy().into_owned();
    let home = crate::residue::normalize_owner_path(&home_raw).unwrap_or(home_raw);
    if let Err((survivors, registry_note)) = wait_for_clean(dir, &env, topo, &home) {
        remove_quiet(&staging); // content stays observable via the ledger history row
        let detail = format!(
            "refused-residue: survivors=[{}] registry={}",
            survivors
                .iter()
                .map(|s| format!("{}@{}", s.pid, s.owner))
                .collect::<Vec<_>>()
                .join(", "),
            registry_note
        );
        tracing::error!("{detail} — config-core refused to start over corpses");
        led.flags.pending = true;
        led.push_history(&hash, opts.origin, opts.actor, &detail);
        led.save(dir)?;
        return Ok(Outcome::Residue { survivors });
    }

    // ── step6 — prepare/commit: pending_apply BEFORE activation (crash in between =>
    // the boot bell re-reconciles file.hash vs pending instead of re-tearing-down). ──
    led.pending_apply = Some(PendingApply { hash: hash.clone(), at: now_rfc3339() });
    led.save(dir)?;
    let oxfile = dir.join("run").join("oxfile.toml");
    std::fs::rename(&staging, &oxfile).map_err(|e| {
        format!("activate {} -> {} failed: {e}", staging.display(), oxfile.display())
    })?;
    if let Err(e) = translate::oxmgr_apply(dir) {
        // pending_apply stays set — the boot bell owns the repair from here.
        led.flags.error = true;
        led.push_history(&hash, opts.origin, opts.actor, &format!("refused-apply: {e}"));
        led.save(dir)?;
        return Ok(Outcome::Refused { reason: e });
    }

    // ── step7 — reconcile + ledger commit (ghost-free assert, lenient on the batch1
    // falsy-recorder asymmetry). The lock releases on return, AFTER the ledger write. ──
    let roster = translate::oxfile_app_names(&oxfile)?;
    let registry = translate::live_host_apps(&env)?;
    let expected = translate::expected_process_names(&cfg)?;
    let recorder = translate::app_name("recorder");
    if let Some(detail) = reconcile_mismatch(&roster, &registry, &expected, &recorder) {
        led.flags.error = true; // pending_apply kept for boot-bell repair
        led.push_history(&hash, opts.origin, opts.actor, &format!("reconcile-mismatch: {detail}"));
        led.save(dir)?;
        return Ok(Outcome::Refused { reason: detail });
    }
    let running = Running {
        hash: hash.clone(),
        at: now_rfc3339(),
        origin: opts.origin.to_string(),
        actor: opts.actor.map(str::to_string),
    };
    led.running = Some(running.clone());
    led.pending_apply = None;
    led.flags = flags_after_commit(&running, led.last_push.as_ref());
    led.push_history(&hash, opts.origin, opts.actor, "applied");
    led.save(dir)?;
    Ok(Outcome::Applied { hash })
}

/// EX-3 boot fast path: when a previous run left `pending_apply` set (crash between step6
/// activation and step7 reconcile) AND the live registry already reconciles with the
/// activated roster, commit the ledger WITHOUT teardown/re-render/apply (zero churn).
///
/// `Ok(true)` = committed, the caller is done. `Ok(false)` = fast path not trustworthy
/// (no matching pending_apply, roster/expected unreadable, reconcile mismatch, daemon
/// unreachable) -- the caller runs the full [`execute`], which owns the repair and its
/// refusal audits. `Err` is operational only (lock timeout, host.yaml io, ledger save).
pub fn try_commit_pending(dir: &Path) -> Result<bool, String> {
    let _guard = CoreLock::acquire(dir)?;
    let cfg_path = dir.join("etc").join("host.yaml");
    let cfg = std::fs::read_to_string(&cfg_path)
        .map_err(|e| format!("read {} failed: {e}", cfg_path.display()))?;
    let Ok(hash) = static_config_hash(&cfg) else {
        return Ok(false);
    };
    if Ledger::load(dir).pending_apply.as_ref().is_none_or(|p| p.hash != hash) {
        return Ok(false);
    }
    // An unreachable daemon cannot prove the live state: the empty registry then mismatches
    // the non-empty roster below => Ok(false) => the full execute owns the repair.
    let env = translate::oxmgr_env(dir);
    let registry = translate::live_host_apps(&env).unwrap_or_default();
    commit_pending_fast(dir, &hash, &cfg, &registry)
}

/// Fast-path verdict + commit with the registry list injected (the unit-test seam;
/// [`try_commit_pending`] is its thin live side). Same leniency as step7: reuses
/// `reconcile_mismatch` against pre-existing state only -- never re-renders or applies.
fn commit_pending_fast(
    dir: &Path,
    hash: &str,
    cfg: &str,
    registry: &[String],
) -> Result<bool, String> {
    let mut led = Ledger::load(dir);
    if led.pending_apply.as_ref().is_none_or(|p| p.hash != hash) {
        return Ok(false);
    }
    let oxfile = dir.join("run").join("oxfile.toml");
    let Ok(roster) = translate::oxfile_app_names(&oxfile) else {
        return Ok(false); // missing/corrupt activated roster => the full execute re-renders
    };
    let Ok(expected) = translate::expected_process_names(cfg) else {
        return Ok(false); // malformed cfg => the full execute refuses with its audit
    };
    if let Some(detail) =
        reconcile_mismatch(&roster, registry, &expected, &translate::app_name("recorder"))
    {
        tracing::info!(
            "boot fast path declined: pending apply does not reconcile ({detail}) -- the full execute owns the repair"
        );
        return Ok(false);
    }
    let running = Running {
        hash: hash.to_string(),
        at: now_rfc3339(),
        origin: "boot-commit".to_string(),
        actor: None,
    };
    led.running = Some(running.clone());
    led.pending_apply = None;
    led.flags = flags_after_commit(&running, led.last_push.as_ref());
    led.push_history(hash, "boot-commit", None, "pending-committed");
    led.save(dir)?;
    tracing::info!(
        "config-core: pending apply committed at boot (fast path, zero churn) -- hash {}",
        short12(hash)
    );
    Ok(true)
}

/// T1b5 (k8) lamp truth at a commit point: a successful activation clears pending/error and
/// recomputes `conflict` from the ledger's own facts — the cloud's belief (`last_push`) vs
/// what actually runs. A vehicle that was never pushed stays conflict=false (no belief to
/// diverge from). Pure: every commit path (execute step7, boot fast commit) routes through it.
pub fn flags_after_commit(running: &Running, last_push: Option<&LastPush>) -> Flags {
    Flags {
        pending: false,
        error: false,
        conflict: last_push.is_some_and(|p| p.hash != running.hash),
    }
}

/// T1b5 (k8): record "what the cloud believes it set" — the push bell calls this ONLY after
/// its push-origin run reported Applied/NoOp (a refused push must not move the belief). The
/// hash is re-derived from the just-written etc/host.yaml inside the core lock, and the
/// conflict lamp is re-judged against the running row. Err is operational only (io/lock/save).
pub fn record_push(dir: &Path, actor: Option<&str>) -> Result<(), String> {
    let _guard = CoreLock::acquire(dir)?;
    let cfg_path = dir.join("etc").join("host.yaml");
    let bytes =
        std::fs::read(&cfg_path).map_err(|e| format!("read {} failed: {e}", cfg_path.display()))?;
    let hash =
        static_config_hash_bytes(&bytes).map_err(|e| format!("host.yaml parse failed: {e}"))?;
    let mut led = Ledger::load(dir);
    led.last_push =
        Some(LastPush { hash: hash.clone(), actor: actor.map(str::to_string), at: now_rfc3339() });
    led.flags.conflict = led.running.as_ref().is_some_and(|r| r.hash != hash);
    led.save(dir)
}

/// Actor label (env USER) for the ledger rows written by CLI/wake origins — unset or
/// empty is None: the actor is provenance, never a gate.
pub fn env_actor() -> Option<String> {
    std::env::var("USER").ok().filter(|u| !u.is_empty())
}

/// Reconcile decision (pure, table-tested): `false` = the fingerprint short-circuit --
/// the cluster already runs this exact config. Shared by [`execute`]'s step1 (which
/// passes flags_pending as false, keeping batch2's exact boundary) and the wake/boot
/// gate ([`gate_needs_reconcile`]).
/// EX-4: `force` skips ONLY this short-circuit -- every gate downstream still runs.
fn should_reconcile(
    force: bool,
    running_match: bool,
    pending_mismatch: bool,
    flags_pending: bool,
) -> bool {
    force || !running_match || pending_mismatch || flags_pending
}

/// Wake/boot gate over a loaded ledger (pure, table-tested): NoOp only when the running
/// row equals the file and nothing flags-pending or mismatches. A pending_apply that
/// MATCHES the file is the fast path's business (try_commit_pending has already committed
/// or declined it) -- the gate stays quiet; batch3's boot-gate semantics kept verbatim.
fn gate_needs_reconcile(led: &Ledger, hash: &str) -> bool {
    let running_match = led.running.as_ref().is_some_and(|r| r.hash == hash);
    let pending_mismatch = led.pending_apply.as_ref().is_some_and(|p| p.hash != hash);
    should_reconcile(false, running_match, pending_mismatch, led.flags.pending)
}

/// k13 (F20): the fingerprint short-circuit may only skip when the cluster is PROVEN
/// live -- the pure decision core (table-tested). A matching hash over a half-dead
/// roster must take the full execute path (liveness recovery); a fingerprint mismatch
/// keeps the legacy full-execute semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoOpVerdict {
    NoOp,
    Execute,
}

pub fn noop_verdict(fingerprint_matches: bool, roster_live_ok: bool) -> NoOpVerdict {
    if fingerprint_matches && roster_live_ok { NoOpVerdict::NoOp } else { NoOpVerdict::Execute }
}

/// Expected apps NOT `running` in the registry (missing / errored / stopped all count
/// as dead). The collection step of the k13 liveness check (fixture-tested, no /proc).
fn dead_apps(expected: &[String], registry: &[crate::monitor::topology::OxProcess]) -> Vec<String> {
    expected
        .iter()
        .filter(|n| !registry.iter().any(|p| &p.name == *n && p.status == "running"))
        .cloned()
        .collect()
}

/// k13 liveness IO shell: (dead expected apps, expected total). `bytes` is the in-lock
/// host.yaml whose fingerprint already matched the ledger running row.
fn noop_liveness(dir: &Path, bytes: &[u8]) -> Result<(Vec<String>, usize), String> {
    let cfg =
        std::str::from_utf8(bytes).map_err(|e| format!("host.yaml is not valid utf-8: {e}"))?;
    let expected = translate::expected_process_names(cfg)?;
    let env = translate::oxmgr_env(dir);
    let out = translate::oxmgr_cmd_with_env(&env)
        .args(["list", "--json"])
        .output()
        .map_err(|e| format!("oxmgr exec failed: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "oxmgr list failed (exit {}): {}",
            out.status.code().unwrap_or(1),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let registry =
        crate::monitor::topology::parse_oxmgr_json(&String::from_utf8_lossy(&out.stdout))?;
    Ok((dead_apps(&expected, &registry), expected.len()))
}

/// k13 liveness recovery policy (host-upgrade-safety T3): startup grace + consecutive-missing
/// debounce so transient child restarts during gateway connect do not trigger full teardown.
#[derive(Debug, Clone, Copy)]
pub struct K13Policy {
    pub grace: Duration,
    pub required_missing: u32,
}

impl Default for K13Policy {
    fn default() -> Self {
        Self { grace: Duration::from_secs(10), required_missing: 2 }
    }
}

/// Pure k13 verdict with injected age/observation count (table-tested).
pub fn k13_verdict(
    fingerprint_matches: bool,
    dead_count: usize,
    running_age: Option<Duration>,
    consecutive_missing: u32,
    policy: K13Policy,
) -> NoOpVerdict {
    if dead_count == 0 {
        return noop_verdict(fingerprint_matches, true);
    }
    if fingerprint_matches && running_age.is_some_and(|age| age < policy.grace) {
        return NoOpVerdict::NoOp;
    }
    if fingerprint_matches && consecutive_missing < policy.required_missing {
        return NoOpVerdict::NoOp;
    }
    NoOpVerdict::Execute
}

/// Consecutive-missing observation tracker per instance+hash (pure state machine).
#[derive(Default)]
pub struct MissingTracker {
    hash: Option<String>,
    consecutive: u32,
}

impl MissingTracker {
    /// Feed one observation result; returns the consecutive-missing count (0 on live).
    pub fn observe(&mut self, hash: &str, dead: bool) -> u32 {
        if !dead {
            self.hash = None;
            self.consecutive = 0;
            return 0;
        }
        if self.hash.as_deref() == Some(hash) {
            self.consecutive = self.consecutive.saturating_add(1);
        } else {
            self.hash = Some(hash.to_string());
            self.consecutive = 1;
        }
        self.consecutive
    }
}

fn missing_trackers() -> &'static Mutex<HashMap<PathBuf, MissingTracker>> {
    static TRACKERS: OnceLock<Mutex<HashMap<PathBuf, MissingTracker>>> = OnceLock::new();
    TRACKERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn observe_missing(dir: &Path, hash: &str, dead: bool) -> u32 {
    let mut map = missing_trackers().lock().unwrap_or_else(|e| e.into_inner());
    let key = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    map.entry(key).or_default().observe(hash, dead)
}

/// Parse the ledger `Running.at` RFC3339 timestamp into its age at `now`.
pub fn running_age_at(at: &str, now: chrono::DateTime<chrono::Utc>) -> Option<Duration> {
    let then = chrono::DateTime::parse_from_rfc3339(at).ok()?.with_timezone(&chrono::Utc);
    let delta = now.signed_duration_since(then);
    delta.to_std().ok()
}

/// Shared k13 gate: Ok(true) => caller may skip (NoOp); the recovery reason is logged here
/// (C15) and false returned so the caller executes. Dead children inside the startup grace
/// or before the consecutive-missing debounce threshold are tolerated.
/// `fingerprint_matches` is passed through to the pure verdict (both call sites hold
/// the ledger-current precondition; kept explicit for the table tests' sake).
fn noop_may_skip_with(
    dir: &Path,
    bytes: &[u8],
    fingerprint_matches: bool,
    policy: K13Policy,
) -> bool {
    match noop_liveness(dir, bytes) {
        Ok((dead, total)) => {
            let live = dead.is_empty();
            let hash = static_config_hash_bytes(bytes).unwrap_or_default();
            let consecutive = observe_missing(dir, &hash, !live);
            if live {
                return noop_verdict(fingerprint_matches, true) == NoOpVerdict::NoOp;
            }
            let age = Ledger::load(dir)
                .running
                .as_ref()
                .and_then(|r| running_age_at(&r.at, chrono::Utc::now()));
            let verdict =
                k13_verdict(fingerprint_matches, dead.len(), age, consecutive, policy);
            if verdict == NoOpVerdict::NoOp {
                tracing::info!(
                    dead = dead.len(),
                    total,
                    apps = %dead.join(", "),
                    running_age_ms = age.map(|d| d.as_millis() as u64),
                    grace_ms = policy.grace.as_millis() as u64,
                    consecutive_missing = consecutive,
                    required_missing = policy.required_missing,
                    "config-core: k13 liveness recovery suppressed (startup grace / debounce)"
                );
                return true;
            }
            tracing::warn!(
                "config-core: ledger current but {} of {total} expected apps not running ({}) -- executing liveness recovery",
                dead.len(),
                dead.join(", ")
            );
            noop_verdict(fingerprint_matches, false) == NoOpVerdict::NoOp
        }
        Err(e) => {
            tracing::warn!(
                "config-core: ledger current but the registry could not be read ({e}) -- executing liveness recovery"
            );
            false
        }
    }
}

/// T1b4 (k3): the shared wake/boot reconcile entry -- EX-3 fast path first (a pending
/// commit is zero-churn), then the fingerprint gate, then the full [`execute`] with
/// `force=false` when it disagrees. Callers get the honest [`Outcome`]: the NoOp branch
/// never wakes the core (bell short-circuit R10 -- the in-lock re-read stays the
/// correctness boundary inside execute itself).
///
/// Topology choice: `AgentRun` is for the agent's own boot pass (the agent is alive --
/// the gate tolerates the agent-only registry and apply swaps it last), `CliRun` for CLI
/// processes (the gate demands a fully empty registry -- anything alive there is teardown
/// work). host-agent delegates with AgentRun, the CLI startup wake uses the
/// [`startup_reconcile`] wrapper; one call site each, no duplicated boot logic.
pub fn startup_reconcile_with(dir: &Path, topo: Topology, origin: &str) -> Result<Outcome, String> {
    let committed = try_commit_pending(dir)?;
    let cfg_path = dir.join("etc").join("host.yaml");
    let bytes =
        std::fs::read(&cfg_path).map_err(|e| format!("read {} failed: {e}", cfg_path.display()))?;
    let hash = match static_config_hash_bytes(&bytes) {
        Ok(hash) => hash,
        Err(e) => {
            return Ok(Outcome::Refused { reason: format!("host.yaml parse failed: {e}") });
        }
    };
    if committed {
        // the fast path committed the pending row: this config IS live (the boot-commit
        // provenance lives in the ledger history).
        return Ok(Outcome::Applied { hash });
    }
    let led = Ledger::load(dir);
    let wake_match = led.running.as_ref().is_some_and(|r| r.hash == hash);
    let policy = match topo {
        Topology::AgentRun => K13Policy::default(),
        Topology::CliRun => K13Policy { grace: Duration::ZERO, required_missing: 1 },
    };
    if !gate_needs_reconcile(&led, &hash) && noop_may_skip_with(dir, &bytes, wake_match, policy) {
        return Ok(Outcome::NoOp { hash });
    }
    let actor = env_actor();
    execute(dir, topo, false, &ExecuteOpts { origin, actor: actor.as_deref() })
}

/// Thin [`startup_reconcile_with`] wrapper for CLI-side wakes: [`Topology::CliRun`] plus
/// the env-USER actor.
pub fn startup_reconcile(dir: &Path, origin: &str) -> Result<Outcome, String> {
    startup_reconcile_with(dir, Topology::CliRun, origin)
}

/// C25: iceoryx2 SHM residue (SystemInFlux) makes capturer/streamer subscription open
/// fail — must clean after a full stop (start/restart/core step4); hot apply does not
/// (processes running, SHM in use). Scope is strictly the instance namespace derived
/// from the canonical instance dir (never global /tmp/iceoryx2 or /dev/shm/iox2_*).
///
/// AgentRun: the executor agent + FlowMonitor still hold live FrameBus/log-bus nodes,
/// so we only run iceoryx2's dead-node cleanup in the instance root/prefix scope and
/// never remove the active root or leave the global namespace untouched.
fn cleanup_agent_run_iceoryx(dir: &Path) {
    let ns = framebus_ns::instance_bus_ns(dir);
    let root = ns.root.to_string_lossy().into_owned();
    match mediaservo_link::cleanup_dead_nodes_in_scope(&root, &ns.prefix, DEAD_NODE_RETRY_TIMEOUT) {
        Ok(c) => {
            let fallback = cleanup_fallback_decision(c.retried, c.failed_cleanups, false, false);
            tracing::info!(
                scope_root = %root,
                scope_prefix = %ns.prefix,
                cleanups = c.cleanups,
                failed_cleanups = c.failed_cleanups,
                retried = c.retried,
                fallback = ?fallback,
                "config-core: C25 agent dead-node cleanup (instance scope)"
            );
        }
        Err(e) => {
            tracing::warn!(
                scope_root = %root,
                scope_prefix = %ns.prefix,
                "config-core: C25 agent dead-node cleanup unavailable (non-fatal): {e}"
            );
        }
    }
}

/// step0 — per-instance advisory lock. flock auto-releases on process death, so a
/// crashed core never leaves a dead lock (the O_EXCL-with-pid alternative would need
/// stale-liveness heuristics for exactly this case).
struct CoreLock {
    _file: std::fs::File,
}

impl CoreLock {
    fn acquire(dir: &Path) -> Result<CoreLock, String> {
        let run = dir.join("run");
        std::fs::create_dir_all(&run)
            .map_err(|e| format!("create {} failed: {e}", run.display()))?;
        let path = run.join("config-core.lock");
        let file = std::fs::File::create(&path)
            .map_err(|e| format!("create {} failed: {e}", path.display()))?;
        Self::lock_exclusive(file, &path)
    }

    #[cfg(unix)]
    fn lock_exclusive(file: std::fs::File, path: &Path) -> Result<CoreLock, String> {
        use std::os::unix::io::AsRawFd;
        let fd = file.as_raw_fd();
        let deadline = Instant::now() + LOCK_TIMEOUT;
        loop {
            // SAFETY: `fd` is a valid descriptor owned by `file` for the whole loop;
            // flock(2) touches only the kernel lock table (no memory access).
            let rc = unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) };
            if rc == 0 {
                return Ok(CoreLock { _file: file });
            }
            let err = std::io::Error::last_os_error();
            if rc != -1 || err.raw_os_error() != Some(libc::EWOULDBLOCK) {
                return Err(format!("flock({}) failed (rc {rc}): {err}", path.display()));
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "config-core lock {} busy for {}s — another executor holds it",
                    path.display(),
                    LOCK_TIMEOUT.as_secs()
                ));
            }
            std::thread::sleep(RETRY_STEP);
        }
    }

    #[cfg(not(unix))]
    fn lock_exclusive(_file: std::fs::File, _path: &Path) -> Result<CoreLock, String> {
        Err("config-core: advisory locking is only implemented for unix".to_string())
    }
}

/// step2 — write the rendered oxfile to staging. Leftovers from crashed runs are swept
/// before every write (activation renames the CURRENT staging only, never a leftover).
fn write_staging(staging: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = staging.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create {} failed: {e}", parent.display()))?;
    }
    let _ = std::fs::remove_file(staging);
    std::fs::write(staging, content).map_err(|e| format!("write {} failed: {e}", staging.display()))
}

fn remove_quiet(p: &Path) {
    let _ = std::fs::remove_file(p);
}

/// step3 order (pure): consumers (streamer/audio/controller/emergency/recorder) first,
/// then producers (capturer), agent, and diag absolutely last (D5: diag keeps
/// recording the last producer logs and closes its current slice last).
pub fn order_teardown(names: &[String]) -> Vec<String> {
    const CONSUMER_BASES: [&str; 5] = ["streamer", "audio", "controller", "emergency", "recorder"];
    let rank = |n: &String| -> u8 {
        if n.ends_with("diag") {
            4
        } else if n.ends_with("agent") {
            3
        } else if CONSUMER_BASES.iter().any(|b| n.contains(b)) {
            0
        } else if n.contains("capturer") {
            1
        } else {
            2
        }
    };
    let mut out = names.to_vec();
    out.sort_by_key(rank); // stable sort keeps caller order within a class
    out
}

/// step3 — per-name `oxmgr stop` + `oxmgr delete`. Failures only WARN here: the hard
/// verdict is step5's gate (refuse only when the state never reaches clean, not per verb).
fn stop_and_delete(env: &[(String, String)], name: &str) {
    for verb in ["stop", "delete"] {
        match translate::oxmgr_cmd_with_env(env).arg(verb).arg(name).output() {
            Ok(out) if out.status.success() => {
                tracing::info!(app = %name, verb, "config-core: teardown {verb} ok");
            }
            Ok(out) => tracing::warn!(
                app = %name, verb,
                "config-core: oxmgr {verb} failed (step5 gate decides): {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
            Err(e) => {
                tracing::warn!(app = %name, verb, "config-core: oxmgr {verb} exec failed: {e}")
            }
        }
    }
}

/// step5 registry predicate (pure, table-tested).
/// ponytail: suffix match on "agent" — if a future app base name could end in "agent",
/// thread the exact `translate::app_name("agent")` through as a parameter.
fn gate_clean(registry: &[String], topo: &Topology) -> bool {
    match topo {
        Topology::CliRun => registry.is_empty(),
        Topology::AgentRun => registry.iter().all(|n| n.ends_with("agent")),
    }
}

/// step5 retry loop (annex: never start over corpses): registry gate + current-owner
/// survivor scan, ~15s budget in 500ms steps. Only `SurvivorScope::Current` survivors
/// block this instance's startup gate (shared classifier in `residue.rs`); foreign or
/// unknown owners never block. An oxmgr list error counts as NOT clean (fail-closed).
fn wait_for_clean(
    dir: &Path,
    env: &[(String, String)],
    topo: Topology,
    home: &str,
) -> Result<(), (Vec<SurvivorInfo>, String)> {
    wait_for_clean_with(home, &topo, GATE_TIMEOUT, || {
        (translate::live_host_apps(env), conflict::stop_survivors(dir))
    })
}

fn wait_for_clean_with(
    home: &str,
    topo: &Topology,
    timeout: Duration,
    mut scan: impl FnMut() -> (Result<Vec<String>, String>, Vec<SurvivorInfo>),
) -> Result<(), (Vec<SurvivorInfo>, String)> {
    let deadline = Instant::now() + timeout;
    loop {
        let (registry, all) = scan();
        let survivors: Vec<SurvivorInfo> = all
            .into_iter()
            .filter(|s| {
                crate::residue::classify_survivor(s, home) == crate::residue::SurvivorScope::Current
            })
            .collect();
        if registry.as_ref().is_ok_and(|r| gate_clean(r, topo)) && survivors.is_empty() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            let note = match registry {
                Ok(r) => format!("{r:?}"),
                Err(e) => format!("list failed: {e}"),
            };
            return Err((survivors, note));
        }
        std::thread::sleep(RETRY_STEP);
    }
}

/// step7 reconcile (pure): registry == roster (set-wise), expected ⊆ roster, and
/// roster\expected may only carry the falsy-recorder slot (batch1 asymmetry kept lenient).
fn reconcile_mismatch(
    roster: &[String],
    registry: &[String],
    expected: &[String],
    recorder: &str,
) -> Option<String> {
    let missing: Vec<&String> = roster.iter().filter(|n| !registry.contains(n)).collect();
    let extra: Vec<&String> = registry.iter().filter(|n| !roster.contains(n)).collect();
    if !missing.is_empty() || !extra.is_empty() {
        return Some(format!("registry != roster: missing={missing:?} extra={extra:?}"));
    }
    let unregistered: Vec<&String> = expected.iter().filter(|n| !roster.contains(n)).collect();
    if !unregistered.is_empty() {
        return Some(format!("expected apps not in roster: {unregistered:?}"));
    }
    if let Some(bad) = roster.iter().find(|n| !expected.contains(n) && n.as_str() != recorder) {
        return Some(format!(
            "roster carries unexpected app {bad} (only the falsy recorder slot may exceed expected)"
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn gate_clean_cli_requires_a_fully_empty_registry() {
        assert!(gate_clean(&[], &Topology::CliRun));
        assert!(!gate_clean(&s(&["host-agent"]), &Topology::CliRun));
    }

    #[test]
    fn gate_clean_agent_run_tolerates_only_the_agent_entry() {
        assert!(gate_clean(&s(&["host-agent"]), &Topology::AgentRun));
        assert!(gate_clean(&[], &Topology::AgentRun)); // agent dead => still passes (never stricter than needed)
        assert!(!gate_clean(&s(&["host-agent", "host-streamer-t1"]), &Topology::AgentRun));
        assert!(!gate_clean(&s(&["host-recorder"]), &Topology::AgentRun));
    }

    #[test]
    fn order_teardown_consumers_then_producers_agent_then_diag_last() {
        let names = s(&[
            "host-capturer-cam0",
            "msrtc-agent",
            "msrtc-streamer-t1",
            "msrtc-audio",
            "msrtc-controller",
            "host-diag",
        ]);
        let out = order_teardown(&names);
        assert_eq!(out.last().unwrap(), "host-diag", "diag must be absolutely last");
        let idx = |n: &str| out.iter().position(|x| x == n).unwrap();
        assert!(idx("msrtc-streamer-t1") < idx("host-capturer-cam0"));
        assert!(idx("msrtc-audio") < idx("host-capturer-cam0"));
        assert!(idx("msrtc-controller") < idx("msrtc-agent"));
        assert!(idx("msrtc-agent") < idx("host-diag"));
    }

    fn survivor(pid: u32, first_arg: &str, owner: &str) -> SurvivorInfo {
        SurvivorInfo {
            pid,
            first_arg: first_arg.to_string(),
            owner: owner.to_string(),
            start_time: 0,
        }
    }

    #[test]
    fn wait_for_clean_ignores_foreign_and_unknown_survivors() {
        let home = "/opt/host/run/oxmgr";
        let foreign = survivor(1, "/home/shared/bin/msrtc-capturer", "/tmp/old/run/oxmgr");
        let unknown = survivor(2, "/home/shared/bin/msrtc-capturer", "owner unknown");
        let result = wait_for_clean_with(home, &Topology::CliRun, Duration::from_millis(0), || {
            (Ok(vec![]), vec![foreign.clone(), unknown.clone()])
        });
        assert!(result.is_ok(), "foreign/unknown survivors must not block: {result:?}");
    }

    #[test]
    fn wait_for_clean_blocks_on_current_survivor() {
        let home = "/opt/host/run/oxmgr";
        let current = survivor(3, "/home/shared/bin/msrtc-capturer", home);
        let foreign = survivor(1, "/home/shared/bin/msrtc-capturer", "/tmp/old/run/oxmgr");
        let result = wait_for_clean_with(home, &Topology::CliRun, Duration::from_millis(0), || {
            (Ok(vec![]), vec![foreign.clone(), current.clone()])
        });
        let (survivors, _) = result.expect_err("current survivor must block");
        assert_eq!(survivors.len(), 1);
        assert_eq!(survivors[0].pid, 3);
    }

    #[test]
    fn reconcile_mismatch_survives_the_recorder_falsy_asymmetry() {
        let roster = s(&["host-agent", "host-recorder", "host-streamer-t1"]);
        let expected = s(&["host-agent", "host-streamer-t1"]);
        // recorder slot present but not expected ([record] falsy): lenient pass
        assert!(reconcile_mismatch(&roster, &roster, &expected, "host-recorder").is_none());
        // any other roster surplus => mismatch
        let roster2 = s(&["host-agent", "host-mystery"]);
        assert!(reconcile_mismatch(&roster2, &roster2, &expected, "host-recorder").is_some());
        // registry drift vs roster => mismatch
        assert!(
            reconcile_mismatch(&roster, &s(&["host-agent"]), &expected, "host-recorder").is_some()
        );
        // expected not covered by the roster => mismatch
        assert!(
            reconcile_mismatch(
                &s(&["host-agent"]),
                &s(&["host-agent"]),
                &expected,
                "host-recorder"
            )
            .is_some()
        );
    }

    #[test]
    fn write_staging_sweeps_crash_leftovers_before_writing() {
        let dir = tempfile::tempdir().unwrap();
        let staging = dir.path().join("run").join(STAGING_NAME);
        write_staging(&staging, "fresh").unwrap();
        assert_eq!(std::fs::read_to_string(&staging).unwrap(), "fresh");
        std::fs::write(&staging, "stale leftover").unwrap();
        write_staging(&staging, "fresh2").unwrap();
        assert_eq!(std::fs::read_to_string(&staging).unwrap(), "fresh2");
    }

    #[test]
    fn watch_tick_follows_while_quiet() {
        assert_eq!(watch_tick(Some("h".into()), None, "h"), WatchAction::Follow);
        assert_eq!(watch_tick(Some("h".into()), Some("h".into()), "h"), WatchAction::Follow);
        assert_eq!(watch_tick(None, Some("x".into()), "h"), WatchAction::Follow);
        assert_eq!(watch_tick(None, None, "h"), WatchAction::Follow);
    }

    #[test]
    fn watch_tick_waits_on_first_sighting_of_a_change() {
        assert_eq!(watch_tick(Some("x".into()), None, "h"), WatchAction::Wait);
        assert_eq!(watch_tick(Some("x".into()), Some("y".into()), "h"), WatchAction::Wait);
    }

    #[test]
    fn watch_tick_triggers_on_two_equal_non_baseline_samples() {
        assert_eq!(
            watch_tick(Some("x".into()), Some("x".into()), "h"),
            WatchAction::Trigger("x".into())
        );
    }

    #[test]
    fn watch_tick_baseline_equal_never_triggers_even_with_equal_prev() {
        assert_eq!(watch_tick(Some("h".into()), Some("h".into()), "h"), WatchAction::Follow);
    }

    #[test]
    fn watch_tick_first_sample_never_triggers() {
        assert_eq!(watch_tick(Some("x".into()), None, "h"), WatchAction::Wait);
    }

    fn seed_fast_tree(dir: &Path, cfg: &str, pending: bool) -> String {
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        std::fs::create_dir_all(dir.join("run")).unwrap();
        std::fs::write(dir.join("etc").join("host.yaml"), cfg).unwrap();
        let hash = static_config_hash(cfg).unwrap();
        let mut led = Ledger::default();
        if pending {
            led.pending_apply = Some(PendingApply { hash: hash.clone(), at: now_rfc3339() });
            led.flags.pending = true;
        }
        led.save(dir).unwrap();
        hash
    }

    #[test]
    fn try_commit_pending_fast_path_commits_with_matching_registry() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let cfg = "{}\n";
        let hash = seed_fast_tree(dir, cfg, true);
        let expected = translate::expected_process_names(cfg).unwrap();
        let roster_toml: String =
            expected.iter().map(|n| format!("[[apps]]\nname = \"{n}\"\n")).collect();
        std::fs::write(dir.join("run").join("oxfile.toml"), roster_toml).unwrap();
        assert!(commit_pending_fast(dir, &hash, cfg, &expected).unwrap());
        let led = Ledger::load(dir);
        assert_eq!(led.running.as_ref().unwrap().hash, hash);
        assert_eq!(led.running.as_ref().unwrap().origin, "boot-commit");
        assert!(led.pending_apply.is_none());
        assert!(!led.flags.pending && !led.flags.error);
        assert_eq!(led.history.last().unwrap().result, "pending-committed");
    }

    #[test]
    fn try_commit_pending_declines_without_matching_pending_apply() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let cfg = "{}\n";
        let hash = seed_fast_tree(dir, cfg, false); // no pending_apply at all
        assert!(!commit_pending_fast(dir, &hash, cfg, &[]).unwrap());
        seed_fast_tree(dir, cfg, true);
        // pending_apply present but the fingerprint differs (site edited after the crash)
        assert!(!commit_pending_fast(dir, "stale-hash", cfg, &[]).unwrap());
    }

    #[test]
    fn try_commit_pending_declines_on_reconcile_mismatch_and_keeps_ledger() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let cfg = "{}\n";
        let hash = seed_fast_tree(dir, cfg, true);
        std::fs::write(dir.join("run").join("oxfile.toml"), "[[apps]]\nname = \"x\"\n").unwrap();
        // empty injected registry vs roster ["x"] => mismatch => decline, leave the ledger
        // exactly as the crashed core wrote it (the full execute owns the repair)
        assert!(!commit_pending_fast(dir, &hash, cfg, &[]).unwrap());
        let led = Ledger::load(dir);
        assert!(led.pending_apply.is_some());
        assert!(led.running.is_none());
    }

    #[test]
    fn should_reconcile_table() {
        // the single quiet cell: fingerprint equals the ledger row, nothing pending
        assert!(!should_reconcile(false, true, false, false));
        // EX-4: force skips ONLY the short-circuit -- fingerprint-equal still executes
        assert!(should_reconcile(true, true, false, false));
        assert!(should_reconcile(false, false, false, false)); // never applied (no running row)
        assert!(should_reconcile(false, true, true, false)); // pending_apply edited after a crash
        assert!(should_reconcile(false, true, false, true)); // refused-residue bell flag retries
    }

    #[test]
    fn flags_after_commit_table() {
        let running = Running {
            hash: "same".to_string(),
            at: now_rfc3339(),
            origin: "push".to_string(),
            actor: None,
        };
        // never pushed: no cloud belief to diverge from; lamps off after a commit
        let f = flags_after_commit(&running, None);
        assert!(!f.pending && !f.error && !f.conflict);
        // belief equals what runs -> consistent
        let pushed = LastPush { hash: "same".to_string(), actor: None, at: now_rfc3339() };
        assert!(!flags_after_commit(&running, Some(&pushed)).conflict);
        // site moved after the landed push (local edit applied) -> conflict lamp
        let stale = LastPush { hash: "other".to_string(), actor: None, at: now_rfc3339() };
        assert!(flags_after_commit(&running, Some(&stale)).conflict);
    }

    #[test]
    fn record_push_sets_belief_and_recomputes_conflict() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        std::fs::write(dir.join("etc").join("host.yaml"), "a: 1\n").unwrap();
        let push_hash = static_config_hash("a: 1\n").unwrap();
        let row = |h: String| Running {
            hash: h,
            at: now_rfc3339(),
            origin: "cli".to_string(),
            actor: None,
        };
        // pushed content differs from what runs -> conflict lit, actor recorded
        let led = Ledger { running: Some(row("other".to_string())), ..Ledger::default() };
        led.save(dir).unwrap();
        record_push(dir, Some("ops")).unwrap();
        let got = Ledger::load(dir);
        assert_eq!(got.last_push.as_ref().unwrap().hash, push_hash);
        assert_eq!(got.last_push.as_ref().unwrap().actor.as_deref(), Some("ops"));
        assert!(got.flags.conflict);
        // pushed content equals the running row -> lamp clear, belief updated in place
        let mut led = Ledger::load(dir);
        led.running = Some(row(push_hash.clone()));
        led.save(dir).unwrap();
        record_push(dir, None).unwrap();
        let got = Ledger::load(dir);
        assert!(!got.flags.conflict);
        assert!(got.last_push.as_ref().unwrap().actor.is_none());
        // absent host.yaml: operational Err, never a half-written belief
        let empty = tempfile::tempdir().unwrap();
        assert!(record_push(empty.path(), None).is_err());
    }

    #[test]
    fn noop_verdict_table_k13() {
        use NoOpVerdict::*;
        // fingerprint match + live roster = the only NoOp
        assert_eq!(noop_verdict(true, true), NoOp);
        // fingerprint match but a missing app
        assert_eq!(noop_verdict(true, false), Execute);
        // fingerprint match but an errored row (same bool, same verdict)
        assert_eq!(noop_verdict(true, false), Execute);
        // fingerprint mismatch executes regardless of the roster
        assert_eq!(noop_verdict(false, true), Execute);
        assert_eq!(noop_verdict(false, false), Execute);
    }

    #[test]
    fn dead_apps_fixture_k13() {
        use crate::monitor::topology::OxProcess;
        let expected = vec!["a".into(), "b".into(), "c".into()];
        let registry = vec![
            OxProcess { name: "a".into(), status: "running".into() },
            OxProcess { name: "b".into(), status: "errored".into() },
            // "c" missing entirely
            OxProcess { name: "other".into(), status: "running".into() },
        ];
        let dead = dead_apps(&expected, &registry);
        assert_eq!(dead, vec!["b".to_string(), "c".to_string()]);
        assert!(dead_apps(&expected, &[]).len() == 3);
        assert!(dead_apps(&[], &registry).is_empty());
    }

    #[test]
    fn runtime_only_edit_is_noop_without_teardown() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        let v1 = "diag:\n  runtime:\n    log_level: info\n";
        let hash = static_config_hash(v1).unwrap();
        std::fs::write(dir.join("etc").join("host.yaml"), v1).unwrap();
        let led = Ledger {
            running: Some(Running {
                hash: hash.clone(),
                at: now_rfc3339(),
                origin: "cli".into(),
                actor: None,
            }),
            ..Ledger::default()
        };
        led.save(dir).unwrap();
        let ledger_before = std::fs::read(Ledger::path(dir)).unwrap();

        let v2 = "diag:\n  runtime:\n    log_level: debug\n";
        std::fs::write(dir.join("etc").join("host.yaml"), v2).unwrap();
        assert_ne!(file_hash(v1.as_bytes()), file_hash(v2.as_bytes()), "raw changed");
        assert_eq!(static_config_hash(v2).unwrap(), hash, "static unchanged");

        let probed = std::cell::Cell::new(false);
        let outcome = execute_with_liveness(
            dir,
            Topology::CliRun,
            false,
            &ExecuteOpts { origin: "local", actor: None },
            &|_, _, _| {
                probed.set(true);
                true
            },
        )
        .unwrap();
        assert!(matches!(outcome, Outcome::NoOp { .. }), "{outcome:?}");
        assert!(probed.get());
        assert!(!dir.join("run/oxfile.toml").exists(), "no apply/teardown happened");
        assert_eq!(std::fs::read(Ledger::path(dir)).unwrap(), ledger_before);
    }

    #[test]
    fn static_edit_changes_fingerprint_requires_apply() {
        let a = static_config_hash("diag:\n  quota_bytes: 4294967296\n").unwrap();
        let b = static_config_hash("diag:\n  quota_bytes: 8589934592\n").unwrap();
        assert_ne!(a, b);
        assert!(should_reconcile(false, false, false, false), "changed static => apply");
    }

    #[test]
    fn parse_error_refuses_without_state_change() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        std::fs::write(dir.join("etc").join("host.yaml"), "diag: [unclosed\n").unwrap();
        let led = Ledger {
            running: Some(Running {
                hash: "old".into(),
                at: now_rfc3339(),
                origin: "cli".into(),
                actor: None,
            }),
            ..Ledger::default()
        };
        led.save(dir).unwrap();
        let ledger_before = std::fs::read(Ledger::path(dir)).unwrap();

        let outcome =
            execute(dir, Topology::CliRun, false, &ExecuteOpts { origin: "cli", actor: None })
                .unwrap();
        assert!(
            matches!(&outcome, Outcome::Refused { reason } if reason.contains("parse failed")),
            "{outcome:?}"
        );
        assert_eq!(std::fs::read(Ledger::path(dir)).unwrap(), ledger_before);
        assert!(!dir.join("run/oxfile.toml").exists());
        assert!(
            !dir.join("run/oxfile.toml.staging").exists(),
            "parse failure must not leave staging"
        );
    }

    #[test]
    fn old_raw_ledger_hash_reconciles_once() {
        let cfg = "diag:\n  runtime:\n    log_level: info\n";
        let raw_hash = file_hash(cfg.as_bytes());
        let static_h = static_config_hash(cfg).unwrap();
        assert_ne!(raw_hash, static_h, "old raw ledger hash differs from static");
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        std::fs::write(dir.join("etc").join("host.yaml"), cfg).unwrap();
        let led = Ledger {
            running: Some(Running {
                hash: raw_hash,
                at: now_rfc3339(),
                origin: "cli".into(),
                actor: None,
            }),
            ..Ledger::default()
        };
        led.save(dir).unwrap();
        assert!(
            gate_needs_reconcile(&Ledger::load(dir), &static_h),
            "old raw ledger forces one controlled reconcile"
        );
        // After the controlled rebuild writes the static fingerprint, the gate is quiet.
        let mut led = Ledger::load(dir);
        led.running.as_mut().unwrap().hash = static_h.clone();
        led.save(dir).unwrap();
        assert!(!gate_needs_reconcile(&Ledger::load(dir), &static_h));
        assert!(!try_commit_pending(dir).unwrap(), "no pending_apply => no fast-path churn");
        let ledger_before = std::fs::read(Ledger::path(dir)).unwrap();
        let outcome = execute_with_liveness(
            dir,
            Topology::CliRun,
            false,
            &ExecuteOpts { origin: "cli", actor: None },
            &|_, _, _| true,
        )
        .unwrap();
        assert!(matches!(outcome, Outcome::NoOp { .. }), "{outcome:?}");
        assert_eq!(std::fs::read(Ledger::path(dir)).unwrap(), ledger_before);
    }

    #[test]
    fn gate_needs_reconcile_keeps_batch3_boot_semantics() {
        let mut led = Ledger::default();
        let hash = "a".repeat(64);
        assert!(gate_needs_reconcile(&led, &hash)); // fresh tree: no ledger row at all
        let row = |h: String| Running {
            hash: h,
            at: now_rfc3339(),
            origin: "cli".to_string(),
            actor: None,
        };
        led.running = Some(row("b".to_string()));
        assert!(gate_needs_reconcile(&led, &hash)); // fingerprint drift
        led.running = Some(row(hash.clone()));
        assert!(!gate_needs_reconcile(&led, &hash)); // the quiet cell
        led.flags.pending = true;
        assert!(gate_needs_reconcile(&led, &hash)); // residue flag (batch3's boot condition)
        led.flags.pending = false;
        led.pending_apply = Some(PendingApply { hash: hash.clone(), at: now_rfc3339() });
        assert!(!gate_needs_reconcile(&led, &hash)); // matching pending = fast path's business
        led.pending_apply = Some(PendingApply { hash: "stale".to_string(), at: now_rfc3339() });
        assert!(gate_needs_reconcile(&led, &hash)); // mismatch => execute's in-lock check fires
    }

    #[test]
    fn token_stale_refused_before_noop() {
        use ed25519_dalek::pkcs8::{EncodePrivateKey, EncodePublicKey};
        use mediaservo_link::{
            CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey, NodeAcl, NodeId, Role,
            TokenFile,
        };
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir_all(dir.join("etc/link")).unwrap();
        let cfg = "sources:\n  - id: \"cam0\"\n    mode: \"generator\"\nstreams:\n  - id: \"cam0\"\n    source: \"cam0\"\n";
        std::fs::write(dir.join("etc/host.yaml"), cfg).unwrap();
        let signing = ed25519_dalek::SigningKey::generate(&mut rand_core::OsRng);
        let pem = signing.to_pkcs8_pem(pkcs8::LineEnding::LF).unwrap();
        std::fs::write(dir.join("etc/link/signing.pem"), pem.as_bytes()).unwrap();
        let token_sk = Ed25519SigningKey::from_pem(pem.as_bytes());
        let vk_pem = signing.verifying_key().to_public_key_pem(pkcs8::LineEnding::LF).unwrap();
        let vk = Ed25519VerifyingKey::from_pem(vk_pem.as_bytes());
        let roster = crate::link_tokens::roster_token_paths(dir).unwrap();
        assert!(!roster.is_empty(), "roster must contain tokens");
        let token_path = std::path::PathBuf::from(
            roster
                .iter()
                .find(|p| p.ends_with("cam0-stream.token"))
                .cloned()
                .unwrap_or_else(|| roster[0].clone()),
        );
        let mut acl = NodeAcl::for_role(NodeId::new("host-streamer-cam0"), Role::Pusher);
        acl.publish_allow = vec!["camera/cam0".into()];
        acl.subscribe_allow = vec!["camera/cam0".into()];
        let tok =
            CapabilityToken::sign_with_wire_versions(&acl, 3600, &token_sk, vec![0, 1]).unwrap();
        std::fs::write(&token_path, TokenFile::encode(&tok, &vk)).unwrap();
        let hash = static_config_hash(cfg).unwrap();
        let led = Ledger {
            running: Some(Running { hash, at: now_rfc3339(), origin: "cli".into(), actor: None }),
            ..Ledger::default()
        };
        led.save(dir).unwrap();
        let opts = ExecuteOpts { origin: "local", actor: None };
        let out =
            execute_with_liveness(dir, Topology::CliRun, false, &opts, &|_, _, _| true).unwrap();
        match &out {
            Outcome::Refused { reason } => {
                assert!(reason.contains("token pre-check (ACL)"), "reason={reason}");
                assert!(reason.contains("token renew"), "reason={reason}");
            }
            other => panic!("expected Refused before NoOp, got {other:?}"),
        }
        crate::link_tokens::renew_link_tokens(dir, Some(&roster)).unwrap();
        let after =
            execute_with_liveness(dir, Topology::CliRun, false, &opts, &|_, _, _| true).unwrap();
        assert!(matches!(after, Outcome::NoOp { .. }), "fresh tokens should NoOp: {after:?}");
    }

    #[test]
    fn cleanup_fallback_decision_table() {
        assert_eq!(cleanup_fallback_decision(false, 0, false, false), CleanupFallback::None);
        // failed_cleanups alone never blocks/falls back
        assert_eq!(
            cleanup_fallback_decision(false, 3, false, false),
            CleanupFallback::FailedNonFatal
        );
        assert_eq!(
            cleanup_fallback_decision(true, 2, false, false),
            CleanupFallback::FailedNonFatal
        );
        // only retried failure + observed child open failure / repeated degradation triggers fallback
        assert_eq!(
            cleanup_fallback_decision(true, 2, true, false),
            CleanupFallback::CliRunScopedOnly
        );
        assert_eq!(
            cleanup_fallback_decision(true, 2, false, true),
            CleanupFallback::CliRunScopedOnly
        );
        assert_eq!(
            cleanup_fallback_decision(false, 2, true, true),
            CleanupFallback::FailedNonFatal
        );
    }

    #[test]
    fn agent_run_dead_node_cleanup_preserves_instance_root_and_neighbors() {
        let t = tempfile::tempdir().unwrap();
        let mine = t.path().join("instance-a");
        let sibling = t.path().join("instance-b");
        for d in [&mine, &sibling] {
            std::fs::create_dir_all(d.join("run/iox2")).unwrap();
            std::fs::write(d.join("run/iox2/sentinel"), "keep").unwrap();
        }
        cleanup_agent_run_iceoryx(&mine);
        assert!(mine.join("run/iox2/sentinel").exists(), "active root sentinel preserved");
        assert!(sibling.join("run/iox2/sentinel").exists(), "sibling untouched");
        assert!(
            !std::path::Path::new("/tmp/iceoryx2_deleted_by_test").exists(),
            "sanity: global path never created"
        );
    }

    #[test]
    fn cli_run_scoped_residue_clear_keeps_siblings_and_etc() {
        let t = tempfile::tempdir().unwrap();
        let mine = t.path().join("instance-a");
        let sibling = t.path().join("instance-b");
        for d in [&mine, &sibling] {
            std::fs::create_dir_all(d.join("run/iox2/nodes/n")).unwrap();
            std::fs::write(d.join("run/iox2/nodes/n/data"), "x").unwrap();
            std::fs::create_dir_all(d.join("etc")).unwrap();
            std::fs::write(d.join("etc/host.yaml"), "keep").unwrap();
        }
        let cleared = crate::framebus_ns::clear_instance_bus_residue(&mine);
        assert!(cleared.root_removed);
        assert!(!mine.join("run/iox2").exists());
        assert!(mine.join("etc/host.yaml").exists());
        assert!(sibling.join("run/iox2/nodes/n/data").exists(), "sibling instance untouched");
    }

    #[test]
    fn k13_grace_debounce_table() {
        use NoOpVerdict::*;
        let p = K13Policy { grace: Duration::from_secs(10), required_missing: 2 };
        // healthy roster is always NoOp when fingerprint matches
        assert_eq!(k13_verdict(true, 0, Some(Duration::from_secs(99)), 0, p), NoOp);
        // dead inside startup grace is suppressed even on first sighting
        assert_eq!(k13_verdict(true, 2, Some(Duration::from_secs(3)), 1, p), NoOp);
        // dead after grace with first observation is still debounced
        assert_eq!(k13_verdict(true, 2, Some(Duration::from_secs(11)), 1, p), NoOp);
        // dead after grace on second consecutive observation triggers recovery
        assert_eq!(k13_verdict(true, 2, Some(Duration::from_secs(11)), 2, p), Execute);
        // live again resets tracker; missing without ledger age needs debounce
        assert_eq!(k13_verdict(true, 2, None, 1, p), NoOp);
        assert_eq!(k13_verdict(true, 2, None, 2, p), Execute);
        // fingerprint mismatch always executes (never suppressed)
        assert_eq!(k13_verdict(false, 2, Some(Duration::from_millis(1)), 1, p), Execute);
    }

    #[test]
    fn missing_tracker_counts_consecutively_and_resets() {
        let mut t = MissingTracker::default();
        assert_eq!(t.observe("h1", false), 0);
        assert_eq!(t.observe("h1", true), 1);
        assert_eq!(t.observe("h1", true), 2);
        // live reset
        assert_eq!(t.observe("h1", false), 0);
        assert_eq!(t.observe("h1", true), 1, "re-armed after live");
        // different config hash resets count
        assert_eq!(t.observe("h2", true), 1);
    }

    #[test]
    fn running_age_parses_rfc3339() {
        let now = chrono::Utc::now();
        let at = (now - chrono::Duration::seconds(12)).to_rfc3339();
        let age = running_age_at(&at, now).unwrap();
        assert!(age >= Duration::from_secs(11) && age <= Duration::from_secs(13), "{age:?}");
        assert!(running_age_at("not-a-date", now).is_none());
        let future = (now + chrono::Duration::seconds(5)).to_rfc3339();
        assert!(running_age_at(&future, now).is_none());
    }
}
