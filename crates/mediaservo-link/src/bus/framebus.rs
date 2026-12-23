//! FrameBus (iceoryx2 SHM zero-copy frame bus, latest-frame overwrite semantics).

use std::collections::HashMap;
use std::mem::MaybeUninit;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iceoryx2::port::publisher::Publisher;
use iceoryx2::prelude::*;
use iceoryx2::service::attribute::{AttributeKey, AttributeValue};

/// Per-topic subscriber cap (static config frozen at service creation; iceoryx2 0.9.3 defaults to only 8):
/// after D282 defaults, "N streams sharing one source" is a legal steady state (09-21 incident: 8 streamers
/// sharing one source across many streams hit the 8-slot cap + zombie nodes occupied slots -> deterministic ExceedsMaxSupportedSubscribers,
/// and old services' static config survives restarts = restarting does not help).
/// ponytail: fixed constant; 32 suffices - no known edge-box scenario shares one source across >32 streams. Upgrade path: host.yaml config key.
const MAX_SUBSCRIBERS_PER_TOPIC: usize = 32;

/// Service creation/cleanup race budget for `open_or_create` (iceoryx2 reports
/// `SystemInFlux` while another process is removing/creating the same service).
const TOPIC_OPEN_RETRY_BUDGET: Duration = Duration::from_secs(1);
const TOPIC_OPEN_RETRY_INITIAL_MS: u64 = 5;
const TOPIC_OPEN_RETRY_MAX_MS: u64 = 100;

fn is_transient_topic_open_error(debug: &str) -> bool {
    debug.contains("SystemInFlux")
}
/// Copy `src` into an equally-sized `MaybeUninit<u8>` slice.
/// SAFETY: the caller guarantees the slices have equal length; every destination
/// byte is initialized by the memcpy before any `assume_init`.
fn write_uninit_bytes(dst: &mut [MaybeUninit<u8>], src: &[u8]) {
    debug_assert_eq!(dst.len(), src.len());
    if src.is_empty() {
        return;
    }
    // SAFETY: `MaybeUninit<u8>` is layout-identical to `u8`; dst has src.len()
    // elements and non-overlap holds because src is a separate caller slice.
    unsafe {
        std::ptr::copy_nonoverlapping(src.as_ptr(), dst.as_mut_ptr().cast::<u8>(), src.len());
    }
}

/// Build an iceoryx2 config with explicit optional root/prefix overrides.
/// `prefix` validation is strict (invalid = Err, never silently falls back to the default namespace).
fn config_with_overrides(root: Option<&str>, prefix: Option<&str>) -> Result<Config, String> {
    let mut config = Config::global_config().clone();
    if let Some(root) = root.filter(|r| !r.is_empty()) {
        let root = if root.ends_with('/') { root.to_string() } else { format!("{root}/") };
        if let Err(e) = std::fs::create_dir_all(&root) {
            tracing::warn!("FrameBus root {root} create failed: {e}");
        }
        match Path::new(root.as_bytes()) {
            Ok(path) => config.global.set_root_path(&path),
            Err(e) => return Err(format!("FrameBus root {root} invalid: {e:?}")),
        }
    }
    if let Some(prefix) = prefix.filter(|p| !p.is_empty()) {
        match FileName::new(prefix.as_bytes()) {
            Ok(name) => config.global.prefix = name,
            Err(e) => return Err(format!("FrameBus prefix {prefix:?} invalid: {e:?}")),
        }
    }
    Ok(config)
}

/// Build the iceoryx2 config from env overrides (production: per-instance oxfile [apps.env]).
fn framebus_config() -> Config {
    let root = std::env::var("MEDIASERVO_FRAMEBUS_ROOT").ok();
    let prefix = std::env::var("MEDIASERVO_FRAMEBUS_PREFIX").ok();
    match config_with_overrides(root.as_deref(), prefix.as_deref()) {
        Ok(cfg) => cfg,
        Err(e) => {
            tracing::warn!("{e} -- keeping iceoryx2 default config");
            Config::global_config().clone()
        }
    }
}

/// Raw iceoryx2 dead-node cleanup counters (`CleanupState`, 0.9.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawCleanupState {
    pub cleanups: u64,
    pub failed_cleanups: u64,
}

/// Bounded retry result: try first; one bounded blocking retry only when failed_cleanups > 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanupRetry {
    pub cleanups: u64,
    pub failed_cleanups: u64,
    pub retried: bool,
}

/// Pure bounded-retry driver (test seam for failure injection). `call(false)` = try,
/// `call(true)` = one bounded blocking retry with the supplied timeout.
pub fn cleanup_with_retry<F>(retry_timeout: Duration, mut call: F) -> CleanupRetry
where
    F: FnMut(bool) -> RawCleanupState,
{
    let first = call(false);
    let mut cleanups = first.cleanups;
    let mut failed_cleanups = first.failed_cleanups;
    let mut retried = false;
    if failed_cleanups > 0 && !retry_timeout.is_zero() {
        retried = true;
        let second = call(true);
        cleanups += second.cleanups;
        failed_cleanups = second.failed_cleanups;
    }
    CleanupRetry { cleanups, failed_cleanups, retried }
}

/// Structured dead-node cleanup outcome for config-core logging/assertions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadNodeCleanup {
    pub cleanups: u64,
    pub failed_cleanups: u64,
    pub retried: bool,
    pub root: String,
    pub prefix: String,
}

/// iceoryx2 0.9.3 dead-node cleanup scoped to one instance root/prefix.
/// Failure is not fatal (official semantics: insufficient permission is not an error);
/// bounded retry is applied and `failed_cleanups` is reported to the caller.
pub fn cleanup_dead_nodes_in_scope(
    root: &str,
    prefix: &str,
    retry_timeout: Duration,
) -> Result<DeadNodeCleanup, String> {
    if root.is_empty() {
        return Err("dead-node cleanup requires a non-empty root".to_string());
    }
    let config = config_with_overrides(Some(root), Some(prefix))?;
    let outcome = cleanup_with_retry(retry_timeout, |blocking| {
        let st = if blocking {
            Node::<ipc_threadsafe::Service>::blocking_cleanup_dead_nodes(&config, retry_timeout)
        } else {
            Node::<ipc_threadsafe::Service>::try_cleanup_dead_nodes(&config)
        };
        RawCleanupState { cleanups: st.cleanups, failed_cleanups: st.failed_cleanups }
    });
    let out = DeadNodeCleanup {
        cleanups: outcome.cleanups,
        failed_cleanups: outcome.failed_cleanups,
        retried: outcome.retried,
        root: root.to_string(),
        prefix: prefix.to_string(),
    };
    tracing::info!(
        scope_root = %out.root,
        scope_prefix = %out.prefix,
        cleanups = out.cleanups,
        failed_cleanups = out.failed_cleanups,
        retried = out.retried,
        "FrameBus dead-node cleanup"
    );
    if out.failed_cleanups > 0 {
        tracing::warn!(
            scope_root = %out.root,
            scope_prefix = %out.prefix,
            cleanups = out.cleanups,
            failed_cleanups = out.failed_cleanups,
            retried = out.retried,
            "FrameBus dead-node cleanup incomplete (non-fatal)"
        );
    }
    Ok(out)
}

fn next_topic_open_backoff_ms(current_ms: u64) -> u64 {
    current_ms.saturating_mul(2).min(TOPIC_OPEN_RETRY_MAX_MS)
}

use crate::acl::{NodeAcl, Role};
use crate::caps::Caps;
use crate::catalog;
use crate::error::{LinkError, TopicLive};
use crate::frame::{FrameMeta, FrameRef, FrameStream, StreamInner};
use crate::id::{FrameTopic, NodeId};
use crate::registry::{NodeInfo, Registry};
use crate::token::{CapabilityToken, Ed25519VerifyingKey};

/// Per-process monotonic counter for credential-free bus node ids (link-open-subscribe D2):
/// the registry is process-local, so a fixed id made two buses in one process clobber each
/// other's registration on `close()`.
static LOCAL_NODE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn unique_local_node_id() -> String {
    format!(
        "local-{}-{}",
        std::process::id(),
        LOCAL_NODE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}

/// Per-frame byte cap (1080p I420 ~ 3.1MB, with headroom).
const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

type TopicPublisher = Publisher<ipc_threadsafe::Service, [u8], ()>;

/// Cross-process topic discovery result (E1 topology-monitoring data source, Momus MEDIUM-2 option 1).
///
/// `Service::list` exposes static attributes + connected node counts only; publisher/subscriber
/// counts come from the read-only [`FrameBus::probe_publishers`] path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredTopic {
    pub topic: FrameTopic,
    pub schema: String,
    pub wire_major: u8,
    pub wire_minor: u8,
    pub attributes: Vec<(String, String)>,
    /// Active node instances on the service (0 = no live process connected to this topic).
    pub alive_nodes: usize,
}

fn normalize_wire_versions(versions: &[u8]) -> Vec<u8> {
    if versions.is_empty() {
        return vec![0];
    }
    let mut out = versions.to_vec();
    out.sort_unstable();
    out.dedup();
    out
}

fn attribute_key(key: &str) -> Result<AttributeKey, LinkError> {
    let key: AttributeKey = key
        .try_into()
        .map_err(|e| LinkError::Bus(format!("invalid attribute key {key:?}: {e:?}")))?;
    Ok(key)
}

fn attribute_value(value: &str) -> Result<AttributeValue, LinkError> {
    let value: AttributeValue = value
        .try_into()
        .map_err(|e| LinkError::Bus(format!("invalid attribute value {value:?}: {e:?}")))?;
    Ok(value)
}

/// Build the catalog requirement verifier shared by `open_or_create` and read-only probes.
fn catalog_attribute_verifier(topic: &FrameTopic) -> Result<AttributeVerifier, LinkError> {
    let spec = catalog::spec(topic.as_str()).ok_or_else(|| {
        LinkError::Bus(format!(
            "topic {} is not in the FrameBus catalog (canonical topics only)",
            topic.as_str()
        ))
    })?;
    let mut verifier = AttributeVerifier::new();
    for (key, value) in spec.attributes() {
        let key = attribute_key(key)?;
        let value = attribute_value(&value)?;
        verifier = verifier
            .require(&key, &value)
            .map_err(|e| LinkError::Bus(format!("attribute verifier: {e:?}")))?;
    }
    Ok(verifier)
}

/// Frame bus (one instance per node; register-on-attach, D235).
/// Credential-free read-only open-attach preset (Phase S ruling 21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenPreset {
    /// Legacy host monitoring surface: video/* + telemetry/* + diag/log/*.
    Monitor,
    /// Server-diag restricted surface: telemetry/server/* + diag/log/* only.
    ServerDiag,
}

pub struct FrameBus {
    node: Node<ipc_threadsafe::Service>,
    acl: NodeAcl,
    node_id: NodeId,
    /// Wire majors allowed by the token/caps capability set. Missing claim = `[0]` (v0-only).
    wire_versions: Vec<u8>,
    /// Inner state of created streams (shutdown on close).
    streams: Mutex<Vec<Arc<StreamInner>>>,
    /// Cached publishers (held to keep the max_publishers(1) single-publisher lock + delivery reliability).
    publishers: Mutex<HashMap<String, TopicPublisher>>,
    /// CC38 write-count fixture: one SHM loan write pass per publish call.
    publish_write_passes: std::sync::atomic::AtomicU64,
}

impl FrameBus {
    /// Cross-process publisher enumeration (static, no attach needed - for host-agent topology monitoring).
    ///
    /// Data source: iceoryx2 0.9.3 service-registry enumeration `Service::list(Config::global_config(), ...)`
    /// (official example: iceoryx2 source `src/service/mod.rs` `Service::list` doc example),
    /// filtered to PublishSubscribe mode (FrameBus topic semantics).
    ///
    /// Limit: the 0.9.3 public API does not distinguish publisher/subscriber nodes (`ServiceDynamicDetails::nodes`
    /// lists all connected nodes on the service) -> `alive_nodes > 0` = some live process is connected;
    /// publisher-process liveness is decided by the caller (host monitor) combined with oxmgr.
    pub fn list_topics() -> Result<Vec<DiscoveredTopic>, LinkError> {
        let mut out = Vec::new();
        let config = framebus_config();
        ipc_threadsafe::Service::list(&config, |service| {
            let static_cfg = &service.static_details;
            if matches!(
                static_cfg.messaging_pattern(),
                iceoryx2::service::static_config::messaging_pattern::MessagingPattern::PublishSubscribe(_)
            ) {
                let alive = service
                    .dynamic_details
                    .as_ref()
                    .map(|d| {
                        d.nodes
                            .iter()
                            .filter(|n| matches!(n, NodeState::Alive(_)))
                            .count()
                    })
                    .unwrap_or(0);
                let attributes: Vec<(String, String)> = static_cfg
                    .attributes()
                    .iter()
                    .map(|a| (a.key().to_string(), a.value().to_string()))
                    .collect();
                let attr = |key: &str| {
                    attributes.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
                };
                out.push(DiscoveredTopic {
                    topic: FrameTopic::new(static_cfg.name().as_str()),
                    schema: attr("wire.schema").unwrap_or_default(),
                    wire_major: attr("wire.major").and_then(|v| v.parse().ok()).unwrap_or(0),
                    wire_minor: attr("wire.minor").and_then(|v| v.parse().ok()).unwrap_or(0),
                    attributes,
                    alive_nodes: alive,
                });
            }
            CallbackProgression::Continue
        })
        .map_err(|e| LinkError::Bus(format!("service list: {e:?}")))?;
        Ok(out)
    }

    /// Probe a topic for the denial message: does it exist, and is anyone publishing?
    ///
    /// Uses `open()` (never `open_or_create`), so probing **creates nothing** — a typo
    /// cannot leave a phantom service behind. The builder settings mirror
    /// [`Self::topic_service`] exactly; a mismatch would make our own services look
    /// "incompatible". `Incompatible*` is reported as its own case rather than folded
    /// into "absent" (adjudication 13=A). The probe reuses this bus's own node, so it
    /// allocates no extra resources beyond the port factory it drops immediately.
    pub fn probe_topic_live(&self, topic: &FrameTopic) -> TopicLive {
        let Ok(name) = topic.as_str().try_into() else {
            return TopicLive::Absent;
        };
        let builder = self
            .node
            .service_builder(&name)
            .publish_subscribe::<[u8]>()
            .subscriber_max_buffer_size(2)
            .subscriber_max_borrowed_samples(2)
            .enable_safe_overflow(true)
            .max_publishers(1)
            .max_subscribers(MAX_SUBSCRIBERS_PER_TOPIC);
        let opened = match catalog_attribute_verifier(topic) {
            Ok(verifier) => builder.open_with_attributes(&verifier),
            Err(_) => builder.open(),
        };
        match opened {
            Ok(service) => {
                // `dynamic_config()` comes from the Service trait; count publishers, then
                // drop the factory immediately so no port handle outlives the probe.
                let publishers = service.dynamic_config().number_of_publishers();
                TopicLive::Publishers(publishers)
            }
            Err(e) => {
                let text = format!("{e:?}");
                if text.contains("DoesNotExist") {
                    TopicLive::Absent
                } else if text.contains("Incompatible") {
                    TopicLive::Incompatible(text)
                } else {
                    // Unknown failure (e.g. SystemInFlux during service churn): make no claim,
                    // so callers degrade instead of reporting a false PublisherMissing.
                    TopicLive::Unavailable(text)
                }
            }
        }
    }

    /// Read-only publisher probe (topology contract): same public behaviour as [`Self::probe_topic_live`].
    pub fn probe_publishers(&self, topic: &FrameTopic) -> TopicLive {
        self.probe_topic_live(topic)
    }

    /// Register-on-attach (D235): verify token (fail-closed) -> load ACL -> iceoryx2 node -> `Registry::register`.
    pub fn attach(
        endpoint: &str,
        token: &CapabilityToken,
        verifying_key: &Ed25519VerifyingKey,
    ) -> Result<Self, LinkError> {
        let _ = endpoint; // Phase 1 reservation (iceoryx2 uses the global config, no explicit endpoint)
        let claims = token.verify(verifying_key).map_err(|e| LinkError::Attach(e.to_string()))?;
        let acl = claims.acl.clone();
        let node_id = NodeId::new(claims.node_id.clone());
        let wire_versions = normalize_wire_versions(&claims.wire_versions);
        let config = framebus_config();
        let node = NodeBuilder::new()
            .config(&config)
            .create::<ipc_threadsafe::Service>()
            .map_err(|e| LinkError::Attach(format!("create iceoryx2 node: {e:?}")))?;
        Registry::register(&NodeInfo::from_claims(&claims))
            .map_err(|e| LinkError::Attach(e.to_string()))?;
        Ok(Self {
            node,
            acl,
            node_id,
            wire_versions,
            streams: Mutex::new(Vec::new()),
            publishers: Mutex::new(HashMap::new()),
            publish_write_passes: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// Local no-token read-only attach (PLAN §1.9.11): read `caps.json`, subscribe only to `open_subscribe`,
    /// never publish. The file is a policy input, not a hard ACL (a direct iceoryx2 process can bypass it).
    pub fn attach_local(caps_path: &str) -> Result<Self, LinkError> {
        let caps = Caps::from_file(caps_path)?;
        let wire_versions = normalize_wire_versions(&caps.wire_versions);
        let acl = NodeAcl {
            node_id: NodeId::new("local-observer"),
            role: Role::Monitor,
            publish_allow: Vec::new(),
            subscribe_allow: caps.open_subscribe,
        };
        Self::attach_with_acl(acl, wire_versions)
    }

    /// Shared tail for credential-free attaches (link-open-subscribe B1): iceoryx2 node +
    /// registry. The node id is taken from `acl.node_id` alone — a second `node_id` parameter
    /// would let the registry entry and the ACL audit log disagree. `wire_versions` stays a
    /// caller input because it is derived differently per entry (caps vs capability ceiling).
    /// `publishes` stays empty: credential-free buses never publish, and switching to
    /// `acl.publish_allow.clone()` would alter registry data for future callers.
    fn attach_with_acl(acl: NodeAcl, wire_versions: Vec<u8>) -> Result<Self, LinkError> {
        let config = framebus_config();
        let node = NodeBuilder::new()
            .config(&config)
            .create::<ipc_threadsafe::Service>()
            .map_err(|e| LinkError::Attach(format!("create iceoryx2 node: {e:?}")))?;
        Registry::register(&NodeInfo {
            id: acl.node_id.clone(),
            role: acl.role,
            publishes: Vec::new(),
            subscribes: acl.subscribe_allow.clone(),
        })
        .map_err(|e| LinkError::Attach(e.to_string()))?;
        Ok(Self {
            node,
            node_id: acl.node_id.clone(),
            acl,
            wire_versions,
            streams: Mutex::new(Vec::new()),
            publishers: Mutex::new(HashMap::new()),
            publish_write_passes: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// Credential-free read-only attach (link-open-subscribe): no token, no caps, no socket.
    /// Every topic must fall inside the `Role::Monitor` preset (`video/*` / `telemetry/*` / `diag/log/*`) —
    /// SHM has no permission layer, so this SDK-level gate is the only authorization boundary
    /// and an out-of-preset topic fails loudly (`AclDenied`) instead of silently widening the
    /// read surface. `wire_major` reports the capability ceiling (`WIRE_MAJOR_MAX`); the
    /// per-frame negotiated version is `meta.version`.
    ///
    /// Boundaries (README/docs): read-only; depends on same-host iceoryx2 SHM access; there is
    /// **no peer UID check** (unlike `attach_auth`); a wildcard is prefix semantics (`video/raw/*`
    /// reads the whole `video/raw/` subtree).
    pub fn attach_open<I, S>(topics: I) -> Result<Self, LinkError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self::attach_open_scoped(OpenPreset::Monitor, topics)
    }

    /// Credential-free read-only attach with an explicit preset (Phase S
    /// ruling 21): `Monitor` keeps the legacy attach_open semantics;
    /// `ServerDiag` allows only `telemetry/server/*` + `diag/log/*` (no video).
    pub fn attach_open_scoped<I, S>(preset: OpenPreset, topics: I) -> Result<Self, LinkError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let subscribe_allow: Vec<String> = topics.into_iter().map(Into::into).collect();
        // D4: an empty list is a programming error (never "subscribe to everything").
        if subscribe_allow.is_empty() {
            return Err(LinkError::Attach(
                "attach_open: empty topic list (pass at least one topic)".to_string(),
            ));
        }
        // O8: per-element validity — `FrameTopic::new` does not validate, so an empty/blank
        // element would silently match nothing (zero frames) instead of failing.
        for topic in &subscribe_allow {
            let t = topic.trim();
            if t.is_empty() || t.starts_with('/') || t.ends_with('/') || t.contains("//") {
                return Err(LinkError::Attach(format!(
                    "attach_open: invalid topic '{topic}' (empty or malformed)"
                )));
            }
        }
        let node_id = NodeId::new(unique_local_node_id());
        let preset_acl = match preset {
            OpenPreset::Monitor => NodeAcl::for_role(node_id.clone(), Role::Monitor),
            OpenPreset::ServerDiag => NodeAcl {
                node_id: node_id.clone(),
                role: Role::Monitor,
                publish_allow: Vec::new(),
                subscribe_allow: vec!["telemetry/server/*".into(), "diag/log/*".into()],
            },
        };
        // Ruling 11 (+ review A1): hard-limit to the selected preset. A bare family name is
        // rejected on purpose: `FrameTopic::matches("video/*")` requires the `video/` prefix, so
        // admitting bare `video` here would attach fine and then deny every subscribe (silent
        // zero frames).
        for pattern in &subscribe_allow {
            let allowed = preset_acl.subscribe_allow.iter().any(|allowed_pat| {
                match allowed_pat.strip_suffix("/*") {
                    Some(pfx) => pattern.starts_with(&format!("{pfx}/")),
                    None => pattern == allowed_pat,
                }
            });
            if !allowed {
                // Name-family mismatch, not an existence question: no node exists yet, so
                // no probe (adjudication 14=A — denial paths must not create resources).
                return Err(preset_acl.denial(pattern, false, None));
            }
            if !pattern.contains('*') && catalog::spec(pattern).is_none() {
                return Err(LinkError::Attach(format!(
                    "attach_open: topic '{pattern}' is not in the FrameBus catalog"
                )));
            }
        }
        let acl =
            NodeAcl { node_id, role: Role::Monitor, publish_allow: Vec::new(), subscribe_allow };
        Self::attach_with_acl(acl, vec![0, FrameMeta::WIRE_MAJOR_MAX])
    }

    /// Unified topic-service builder (pub/sub + probe must share config, review C1):
    /// buffer_size=2 / borrowed_samples=2 + enable_safe_overflow(true) -> zero-copy `FrameRef`
    /// can hold one Sample while receiving the next; max_publishers(1) -> single-publisher
    /// backstop (D239, enforced cross-process by iceoryx2); max_subscribers -> see
    /// [`MAX_SUBSCRIBERS_PER_TOPIC`] (root fix for the 09-21 cap incident).
    fn topic_service(
        &self,
        topic: &FrameTopic,
    ) -> Result<
        iceoryx2::service::port_factory::publish_subscribe::PortFactory<
            ipc_threadsafe::Service,
            [u8],
            (),
        >,
        LinkError,
    > {
        let name = topic
            .as_str()
            .try_into()
            .map_err(|_| LinkError::Bus(format!("invalid topic name: {}", topic.as_str())))?;
        // open_or_create may hit transient SystemInFlux (service being created/destroyed concurrently);
        // retry with bounded exponential backoff so fast restart / sequential tests survive cleanup.
        let deadline = Instant::now() + TOPIC_OPEN_RETRY_BUDGET;
        let mut backoff_ms = TOPIC_OPEN_RETRY_INITIAL_MS;
        let spec = catalog::spec(topic.as_str()).ok_or_else(|| {
            LinkError::Bus(format!(
                "topic {} is not in the FrameBus catalog (canonical topics only)",
                topic.as_str()
            ))
        })?;
        let verifier = catalog_attribute_verifier(topic)?;
        loop {
            match self
                .node
                .service_builder(&name)
                .publish_subscribe::<[u8]>()
                .subscriber_max_buffer_size(2)
                .subscriber_max_borrowed_samples(2)
                .enable_safe_overflow(true)
                .max_publishers(1)
                .max_subscribers(MAX_SUBSCRIBERS_PER_TOPIC)
                .open_or_create_with_attributes(&verifier)
            {
                Ok(service) => return Ok(service),
                Err(e) => {
                    let msg = format!("{e:?}");
                    if msg.contains("IncompatibleAttributes") {
                        return Err(self.classify_attribute_error(topic, &spec));
                    }
                    if !is_transient_topic_open_error(&msg) {
                        return Err(LinkError::Bus(format!("open topic service: {msg}")));
                    }
                    let now = Instant::now();
                    if now >= deadline {
                        return Err(LinkError::Bus(format!(
                            "open topic service failed after retries ({:?}): {msg}",
                            TOPIC_OPEN_RETRY_BUDGET
                        )));
                    }
                    let sleep_for = Duration::from_millis(backoff_ms)
                        .min(deadline.saturating_duration_since(now));
                    std::thread::sleep(sleep_for);
                    backoff_ms = next_topic_open_backoff_ms(backoff_ms);
                }
            }
        }
    }

    fn classify_attribute_error(&self, topic: &FrameTopic, spec: &catalog::TopicSpec) -> LinkError {
        let expected = spec.attributes();
        let existing = topic
            .as_str()
            .try_into()
            .ok()
            .and_then(|name| {
                self.node
                    .service_builder(&name)
                    .publish_subscribe::<[u8]>()
                    .subscriber_max_buffer_size(2)
                    .subscriber_max_borrowed_samples(2)
                    .enable_safe_overflow(true)
                    .max_publishers(1)
                    .max_subscribers(MAX_SUBSCRIBERS_PER_TOPIC)
                    .open()
                    .ok()
            })
            .map(|service| {
                service
                    .attributes()
                    .iter()
                    .map(|a| (a.key().to_string(), a.value().to_string()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let missing: Vec<String> = expected
            .iter()
            .filter(|(k, _)| !existing.iter().any(|(ek, _)| ek == k))
            .map(|(k, _)| (*k).to_string())
            .collect();
        if !missing.is_empty() {
            return LinkError::MissingAttributes { topic: topic.as_str().to_string(), missing };
        }
        let actual_major = existing
            .iter()
            .find(|(k, _)| k == "wire.major")
            .and_then(|(_, v)| v.parse::<u8>().ok());
        LinkError::VersionMismatch {
            topic: topic.as_str().to_string(),
            required: spec.wire_major,
            available: actual_major.into_iter().collect(),
            schema: spec.schema.to_string(),
        }
    }

    fn check_topic_capability(&self, topic: &FrameTopic) -> Result<catalog::TopicSpec, LinkError> {
        let spec = catalog::spec(topic.as_str()).ok_or_else(|| {
            LinkError::Bus(format!(
                "topic {} is not in the FrameBus catalog (canonical topics only)",
                topic.as_str()
            ))
        })?;
        if spec.is_pixel() && !self.wire_versions.contains(&spec.wire_major) {
            return Err(LinkError::VersionMismatch {
                topic: topic.as_str().to_string(),
                required: spec.wire_major,
                available: self.wire_versions.clone(),
                schema: spec.schema.to_string(),
            });
        }
        Ok(spec)
    }

    /// Negotiated wire major: max allowed major (min with SDK max); missing claim = 0.
    pub fn wire_major(&self) -> u8 {
        normalize_wire_versions(&self.wire_versions)
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
            .min(FrameMeta::WIRE_MAJOR_MAX)
    }

    /// Wire capability set allowed by this bus's token/caps.
    pub fn wire_versions(&self) -> &[u8] {
        &self.wire_versions
    }

    /// Publish one frame: ACL check -> single-publisher check -> cached publisher -> loan into SHM -> send -> record active publisher.
    pub fn publish(
        &self,
        topic: &FrameTopic,
        payload: &[u8],
        meta: &FrameMeta,
    ) -> Result<(), LinkError> {
        self.publish_inner(topic, &[payload], meta)
    }

    fn publish_inner(
        &self,
        topic: &FrameTopic,
        segments: &[&[u8]],
        meta: &FrameMeta,
    ) -> Result<(), LinkError> {
        self.publish_loaned(topic, segments, 0, meta, |_| Ok(()))
    }
    fn publish_loaned<F>(
        &self,
        topic: &FrameTopic,
        prefix_segments: &[&[u8]],
        payload_len: usize,
        meta: &FrameMeta,
        fill_payload: F,
    ) -> Result<(), LinkError>
    where
        F: FnOnce(&mut [MaybeUninit<u8>]) -> Result<(), String>,
    {
        if !self.acl.can_publish(topic) {
            let live = self.probe_topic_live(topic);
            return Err(self.acl.denial(topic.as_str(), true, Some(live)));
        }
        let spec = self.check_topic_capability(topic)?;
        if spec.is_pixel() {
            if meta.version != spec.wire_major {
                return Err(LinkError::VersionMismatch {
                    topic: topic.as_str().to_string(),
                    required: spec.wire_major,
                    available: vec![meta.version],
                    schema: spec.schema.to_string(),
                });
            }
            if meta.format != FrameMeta::FORMAT_I420 {
                return Err(LinkError::Bus(format!(
                    "pixel topic {} only accepts I420 format=1 (got format={})",
                    topic.as_str(),
                    meta.format
                )));
            }
        }
        // D239 single publisher: another node already publishes this topic -> conflict (process-local fast check)
        if let Some(existing) =
            Registry::topic_publisher(topic).map_err(|e| LinkError::Bus(e.to_string()))?
            && existing != self.node_id
        {
            return Err(LinkError::TopicConflict { topic: topic.as_str().into() });
        }
        let prefix_len = prefix_segments
            .iter()
            .try_fold(0usize, |acc, s| acc.checked_add(s.len()))
            .ok_or_else(|| LinkError::Bus("frame size overflow".into()))?;
        let total_len = FrameMeta::WIRE_LEN
            .checked_add(prefix_len)
            .and_then(|n| n.checked_add(payload_len))
            .ok_or_else(|| LinkError::Bus("frame size overflow".into()))?;
        if total_len > MAX_FRAME_BYTES {
            return Err(LinkError::Bus(format!(
                "frame too large: {total_len} > {MAX_FRAME_BYTES}"
            )));
        }
        // Get or create the cached publisher (holding it keeps the max_publishers(1) lock; cross-process conflicts fail here)
        let mut publishers = self
            .publishers
            .lock()
            .map_err(|_| LinkError::Bus("publishers lock poisoned".into()))?;
        if !publishers.contains_key(topic.as_str()) {
            let service = self.topic_service(topic)?;
            let publisher = service
                .publisher_builder()
                .initial_max_slice_len(MAX_FRAME_BYTES)
                .max_loaned_samples(2)
                .allocation_strategy(AllocationStrategy::Static)
                .create()
                .map_err(|e| {
                    tracing::warn!(topic = %topic.as_str(), "publisher create failed: {e:?}");
                    // iceoryx2 max_publishers(1) backstop: a publisher already exists (cross-process)
                    LinkError::TopicConflict { topic: topic.as_str().into() }
                })?;
            publishers.insert(topic.as_str().to_string(), publisher);
        }
        let publisher = publishers.get(topic.as_str()).expect("just inserted");
        let meta_bytes = meta.encode();
        let mut sample = publisher
            .loan_slice_uninit(total_len)
            .map_err(|e| LinkError::Bus(format!("loan: {e:?}")))?;
        {
            let dst = sample.payload_mut();
            if dst.len() != total_len {
                return Err(LinkError::Bus(format!(
                    "loan length mismatch: {} != {total_len}",
                    dst.len()
                )));
            }
            let mut offset = 0usize;
            write_uninit_bytes(&mut dst[offset..offset + FrameMeta::WIRE_LEN], &meta_bytes);
            offset += FrameMeta::WIRE_LEN;
            for seg in prefix_segments {
                if !seg.is_empty() {
                    write_uninit_bytes(&mut dst[offset..offset + seg.len()], seg);
                    offset += seg.len();
                }
            }
            if offset + payload_len != total_len {
                return Err(LinkError::Bus(format!(
                    "scatter length mismatch: {offset}+{payload_len} != {total_len}"
                )));
            }
            if payload_len > 0 {
                fill_payload(&mut dst[offset..offset + payload_len])
                    .map_err(|e| LinkError::Bus(format!("publish fill failed: {e}")))?;
            }
        }
        // SAFETY: meta + prefix segments were written above; fill_payload initialized the
        // remaining payload_len bytes (or returned Err, in which case we never reach here).
        let sample = unsafe { sample.assume_init() };
        sample.send().map_err(|e| LinkError::Bus(format!("send: {e:?}")))?;
        self.publish_write_passes.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Registry::mark_publisher(topic, &self.node_id)
            .map_err(|e| LinkError::Bus(e.to_string()))?;
        Ok(())
    }
    /// S3 zero-copy multi-segment publish (meta + segments written directly into the SHM loan).
    /// The v1 dialect uses three segments (meta + MSF1 ext + packed payload).
    pub fn publish_segments(
        &self,
        topic: &FrameTopic,
        segments: &[&[u8]],
        meta: &FrameMeta,
    ) -> Result<(), LinkError> {
        self.publish_inner(topic, segments, meta)
    }
    /// Direct-fill publish for zero-copy conversion (T5): meta and prefix segments are written
    /// by FrameBus, then `fill_payload` writes the payload bytes directly into the SHM loan.
    ///
    /// # Safety
    /// `fill_payload` MUST initialize every byte of the slice passed to it before returning
    /// `Ok`. Returning `Err` leaves the sample unpublished and dropped (partial writes are safe).
    pub unsafe fn publish_with_payload_uninit<E: std::fmt::Display>(
        &self,
        topic: &FrameTopic,
        prefix_segments: &[&[u8]],
        payload_len: usize,
        meta: &FrameMeta,
        fill_payload: impl FnOnce(&mut [MaybeUninit<u8>]) -> Result<(), E>,
    ) -> Result<(), LinkError> {
        self.publish_loaned(topic, prefix_segments, payload_len, meta, |dst| {
            fill_payload(dst).map_err(|e| e.to_string())
        })
    }
    /// CC38 write-count fixture: total SHM write passes performed by this bus.
    pub fn publish_write_passes(&self) -> u64 {
        self.publish_write_passes.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Subscribe a topic: ACL check -> subscriber (buffer_size=1) -> background thread delivers into the latest-slot.
    pub fn subscribe(&self, topic: &FrameTopic) -> Result<FrameStream, LinkError> {
        if !self.acl.can_subscribe(topic) {
            let live = self.probe_topic_live(topic);
            return Err(self.acl.denial(topic.as_str(), false, Some(live)));
        }
        let spec = self.check_topic_capability(topic)?;
        let service = self.topic_service(topic)?;
        let subscriber = service
            .subscriber_builder()
            .buffer_size(2)
            .create()
            .map_err(|e| LinkError::Bus(format!("subscriber create: {e:?}")))?;
        // Ordering-independence is load-bearing (the capturer may start later than its
        // consumers, D-H14), so "nobody is publishing yet" is a warning, never an error.
        if let TopicLive::Publishers(0) = self.probe_topic_live(topic) {
            tracing::warn!(
                topic = %topic.as_str(),
                "subscribed but no publisher is active yet (waiting for the producer)"
            );
        }
        let stream = FrameStream::new();
        let weak = stream.weak_inner();
        let topic_for_thread = topic.clone();
        // Background thread: receive() -> parse meta+payload -> deliver into latest-slot (exits when the stream is dropped)
        // PortFactory(service) moves into the thread so the subscriber borrow stays valid there
        std::thread::spawn(move || {
            // C5 crash recovery: iceoryx2 0.9.3 auto-reconnects when the publisher restarts (proven: at restart
            // seq resets to zero and later frames run on); but the publisher list changes once per restart, and if
            // that connection setup is swallowed by the degradation handler (transient failure) it never retries -> subscriber goes permanently stale.
            // Backstop here: silence longer than REBUILD_IDLE -> rebuild the subscriber (FrameStream handle unchanged,
            // D241); on rebuild failure keep the old handle and retry after cooldown.
            const REBUILD_IDLE: std::time::Duration = std::time::Duration::from_secs(5);
            const REBUILD_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(30);
            let mut subscriber = subscriber;
            let mut last_frame = std::time::Instant::now();
            let mut last_rebuild = std::time::Instant::now() - REBUILD_COOLDOWN;
            // Rebuild returns true on success. On failure keep the old subscriber (may be transient) and retry after cooldown.
            let try_rebuild = |sub: &mut iceoryx2::port::subscriber::Subscriber<
                ipc_threadsafe::Service,
                [u8],
                (),
            >,
                               last_frame: &mut std::time::Instant,
                               last_rebuild: &mut std::time::Instant|
             -> bool {
                match service.subscriber_builder().buffer_size(2).create() {
                    Ok(new_sub) => {
                        *sub = new_sub;
                        *last_rebuild = std::time::Instant::now();
                        *last_frame = std::time::Instant::now();
                        tracing::warn!(topic = %topic_for_thread.as_str(), "subscriber rebuilt (publisher restart / transient connect failure self-healed)");
                        true
                    }
                    Err(e) => {
                        tracing::warn!(topic = %topic_for_thread.as_str(), "subscriber rebuild failed, keeping old handle, retry after cooldown: {e:?}");
                        false
                    }
                }
            };
            while let Some(inner) = weak.upgrade() {
                match subscriber.receive() {
                    Ok(Some(sample)) => {
                        last_frame = std::time::Instant::now();
                        let decoded = {
                            let data: &[u8] = &sample;
                            if data.len() >= FrameMeta::WIRE_LEN {
                                Some(FrameMeta::decode(&data[..FrameMeta::WIRE_LEN]))
                            } else {
                                None
                            }
                        };
                        match decoded {
                            // S3: keep the iceoryx2 Sample alive inside FrameRef (zero-copy borrow;
                            // payload() skips the 36B meta prefix).
                            Some(Ok(meta)) => {
                                let frame = FrameRef::from_sample(meta, sample);
                                if spec.is_pixel()
                                    && let Err(e) = frame.payload_i420()
                                {
                                    static PIXEL_WARNED: std::sync::atomic::AtomicBool =
                                        std::sync::atomic::AtomicBool::new(false);
                                    if !PIXEL_WARNED
                                        .swap(true, std::sync::atomic::Ordering::Relaxed)
                                    {
                                        tracing::warn!(
                                            topic = %topic_for_thread.as_str(),
                                            "FrameBus rejected non-v1/invalid pixel frame: {e}"
                                        );
                                    }
                                    continue;
                                }
                                inner.deliver(frame);
                            }
                            // N4: rejected frames must speak up (C15); once per subscriber thread to avoid hot-path flooding
                            Some(Err(e)) => {
                                static VERSION_WARNED: std::sync::atomic::AtomicBool =
                                    std::sync::atomic::AtomicBool::new(false);
                                if !VERSION_WARNED.swap(true, std::sync::atomic::Ordering::Relaxed)
                                {
                                    tracing::warn!("FrameBus meta rejected frame: {e}");
                                }
                            }
                            None => {}
                        }
                    }
                    Ok(None) => {
                        // Publisher silent for a long time: the connection may be dead without a rebuild trigger (see above) -> rebuild
                        if last_frame.elapsed() > REBUILD_IDLE
                            && last_rebuild.elapsed() > REBUILD_COOLDOWN
                        {
                            try_rebuild(&mut subscriber, &mut last_frame, &mut last_rebuild);
                        }
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                    Err(e) => {
                        // Connection-layer errors: no rebuild during cooldown (avoids a hot loop) and no log spam; a failed rebuild
                        // terminates (old behavior, stream stops delivering). After a successful rebuild receive may keep returning Err (transient/
                        // persistent) -> yield at least 1ms per error to prevent a 100% CPU spin.
                        if last_rebuild.elapsed() > REBUILD_COOLDOWN {
                            tracing::warn!(topic = %topic_for_thread.as_str(), "subscribe receive error: {e:?}");
                            if !try_rebuild(&mut subscriber, &mut last_frame, &mut last_rebuild) {
                                break;
                            }
                        }
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                }
            }
        });
        self.streams
            .lock()
            .map_err(|_| LinkError::Bus("streams lock poisoned".into()))?
            .push(stream.inner());
        Ok(stream)
    }

    /// This node's ID.
    pub fn node_id(&self) -> &NodeId {
        &self.node_id
    }

    /// Close: shutdown all streams (recv returns None) + unregister the node (releases publishers and the single-publisher lock).
    pub fn close(self) -> Result<(), LinkError> {
        let streams =
            self.streams.lock().map_err(|_| LinkError::Bus("streams lock poisoned".into()))?;
        for s in streams.iter() {
            s.shutdown();
        }
        Registry::unregister(&self.node_id).map_err(|e| LinkError::Bus(e.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod topic_open_retry_tests {
    use super::*;

    #[test]
    fn retry_policy_only_retries_system_in_flux_with_capped_backoff() {
        assert!(is_transient_topic_open_error("SystemInFlux"));
        assert!(!is_transient_topic_open_error("IncompatibleTypes"));
        assert!(!is_transient_topic_open_error("AclDenied"));
        let mut backoff = TOPIC_OPEN_RETRY_INITIAL_MS;
        for expected in [10, 20, 40, 80, 100, 100] {
            backoff = next_topic_open_backoff_ms(backoff);
            assert_eq!(backoff, expected);
        }
        assert!(TOPIC_OPEN_RETRY_BUDGET >= Duration::from_millis(500));
    }
}

#[cfg(test)]
mod dead_node_cleanup_tests {
    use super::*;

    #[test]
    fn retry_runs_once_only_on_failure_and_is_bounded() {
        let mut calls = Vec::new();
        let out = cleanup_with_retry(Duration::from_millis(10), |blocking| {
            calls.push(blocking);
            if blocking {
                RawCleanupState { cleanups: 1, failed_cleanups: 0 }
            } else {
                RawCleanupState { cleanups: 0, failed_cleanups: 2 }
            }
        });
        assert_eq!(calls, vec![false, true]);
        assert!(out.retried);
        assert_eq!(out.failed_cleanups, 0);
        assert_eq!(out.cleanups, 1);

        let mut calls = 0;
        let out = cleanup_with_retry(Duration::from_millis(10), |_| {
            calls += 1;
            RawCleanupState { cleanups: 3, failed_cleanups: 0 }
        });
        assert_eq!(calls, 1, "no retry when first pass has no failures");
        assert!(!out.retried);
        assert_eq!(out.cleanups, 3);

        // Failure that persists after the single bounded retry is reported, not retried forever.
        let mut calls = 0;
        let out = cleanup_with_retry(Duration::from_millis(10), |_blocking| {
            calls += 1;
            RawCleanupState { cleanups: 0, failed_cleanups: 1 }
        });
        assert_eq!(calls, 2);
        assert!(out.retried);
        assert_eq!(out.failed_cleanups, 1);

        let mut calls = 0;
        let out = cleanup_with_retry(Duration::ZERO, |_| {
            calls += 1;
            RawCleanupState { cleanups: 0, failed_cleanups: 1 }
        });
        assert_eq!(calls, 1, "zero timeout disables the blocking retry");
        assert!(!out.retried);
        assert_eq!(out.failed_cleanups, 1);
    }

    #[test]
    fn invalid_scope_fails_closed_without_fallback() {
        assert!(
            cleanup_dead_nodes_in_scope("", "iox_0123456789ab_", Duration::from_millis(1)).is_err()
        );
        assert!(
            cleanup_dead_nodes_in_scope("/tmp/x", "bad prefix*", Duration::from_millis(1)).is_err()
        );
    }

    #[test]
    fn active_node_in_scope_is_preserved_by_dead_node_cleanup() {
        let root = std::env::temp_dir().join(format!(
            "msrtc-cleanup-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let prefix = "iox_abcdef012345_";
        let cfg = config_with_overrides(Some(&root.to_string_lossy()), Some(prefix)).unwrap();
        let node = NodeBuilder::new().config(&cfg).create::<ipc_threadsafe::Service>().unwrap();
        let id = format!("{:?}", node.id());
        let out =
            cleanup_dead_nodes_in_scope(&root.to_string_lossy(), prefix, Duration::from_millis(10))
                .unwrap();
        assert_eq!(out.prefix, prefix);
        assert_eq!(out.failed_cleanups, 0, "{out:?}");
        assert_eq!(out.cleanups, 0, "all nodes in scope are alive: {out:?}");
        assert_eq!(format!("{:?}", node.id()), id, "active node still usable");
        drop(node);
        let _ = std::fs::remove_dir_all(&root);
    }
}
