//! Static ACL (D237: role presets + node overrides; denial audit log).

use crate::error::{LinkError, TopicLive};
use crate::id::{FrameTopic, NodeId};

/// Node role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum Role {
    /// Capture node: publishes camera frames.
    Capture,
    /// Processor node: subscribes camera frames, publishes derived topics (e.g. stitched).
    Processor,
    /// Pusher node: subscribes frames, pushes WebRTC, publishes own telemetry (telemetry/*).
    Pusher,
    /// Cockpit puller (no permission on the local bus).
    Puller,
    /// Recorder node: subscribes frames, records.
    Recorder,
    /// Control node: publishes control commands, subscribes telemetry/status.
    Control,
    /// Perception node: publishes perception results, subscribes camera frames.
    Perception,
    /// Monitor node (host-agent data-plane monitoring, E2): subscribes camera frames + push stats, never publishes.
    Monitor,
    /// Log-only node (2026-12-11): publishes its own diag/log/<role> and
    /// nothing else — no data-plane publish, no subscribe. For processes that
    /// are not bus participants but must still get their logs into the blackbox
    /// (audio, emergency). Least privilege: they cannot read video/telemetry.
    Logger,
    /// Server diag namespace publisher (2026-12-15 Phase S): publishes
    /// telemetry/server/* + diag/log/server, never subscribes.
    Server,
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Wire-stable names: the same spelling `host token issue` mints tokens with.
        let name = match self {
            Self::Capture => "capture",
            Self::Processor => "processor",
            Self::Pusher => "pusher",
            Self::Puller => "puller",
            Self::Recorder => "recorder",
            Self::Control => "control",
            Self::Perception => "perception",
            Self::Monitor => "monitor",
            Self::Logger => "logger",
            Self::Server => "server",
        };
        f.write_str(name)
    }
}

/// Node ACL (static, D237).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NodeAcl {
    pub node_id: NodeId,
    pub role: Role,
    /// Wildcard patterns of publishable topics (e.g. `"video/raw/*"`).
    pub publish_allow: Vec<String>,
    /// Wildcard patterns of subscribable topics.
    pub subscribe_allow: Vec<String>,
}

impl NodeAcl {
    /// D237 permission-matrix presets.
    pub fn for_role(node_id: NodeId, role: Role) -> Self {
        let (publish_allow, subscribe_allow): (Vec<String>, Vec<String>) = match role {
            // Log-channel publish is a cross-cutting right (2026-12-11): every
            // process must be able to emit its OWN diag/log/<role>, so it is
            // granted per role regardless of the data-plane preset. It is still
            // a wildcard (see the KNOWN LIMITATION note on Role::Pusher).
            Role::Capture => (
                vec!["video/raw/*".into(), "telemetry/video/*".into(), "diag/log/*".into()],
                vec![],
            ),
            Role::Processor => (vec!["video/proc/*".into()], vec!["video/raw/*".into()]),
            Role::Pusher => (
                // diag-blackbox L2 (adjudication 9=B): log channel namespace
                // (rosbag2 /rosout form — never rides telemetry/*).
                // KNOWN LIMITATION (2026-12-11): this is a WILDCARD grant, NOT
                // "own channel only" — a Pusher/Recorder process can publish to
                // ANY diag/log/<role>. The receiver cannot verify the sender
                // (FrameMeta carries no sender identity), so cross-role log
                // spoofing is possible if a business process misbehaves. Kept as
                // a wildcard because tightening needs each process's own channel
                // plumbed into the ACL, and the Role enum does not map to the
                // channel names (node_id is often empty). See PLAN §2.11 V-F4.
                vec!["telemetry/*".into(), "diag/log/*".into()],
                vec!["video/*".into(), "vision/*".into(), "telemetry/video/*".into()],
            ),
            Role::Puller => (vec![], vec![]),
            // E2 push-status reporting: Recorder subscribes frames + publishes telemetry/*
            // F3: subscribe vision results (vision/<camera-id>, D-H8 chain)
            // diag-blackbox L2 (adjudication 9=B): also publishes diag/log/*
            // (wildcard, not own-channel-only — see the KNOWN LIMITATION note on
            // Role::Pusher).
            Role::Recorder => (
                vec!["telemetry/*".into(), "diag/log/*".into()],
                vec!["video/*".into(), "vision/*".into()],
            ),
            Role::Control => (
                // S1 bus mirror: controller publishes cmd+ack topics; consumers (ROS nodes/replay) subscribe cmd.
                // diag/log/* added 2026-12-11 (cross-cutting log right, see Role::Capture).
                vec!["control/cmd".into(), "control/ack".into(), "diag/log/*".into()],
                vec!["control/cmd".into(), "control/telemetry".into(), "status/*".into()],
            ),
            // F3: ROS vision node publishes vision/<camera-id> (D-H7/D-H8, single-source bridge config)
            Role::Perception => {
                (vec!["perception/*".into(), "vision/*".into()], vec!["video/raw/*".into()])
            }
            // diag-blackbox L2 (adjudication 9=B, 2026-12-10): the log channel
            // gets its own namespace (rosbag2 /rosout form) — never rides the
            // telemetry namespace. Business processes publish diag/log/* via the
            // Pusher/Recorder presets (wildcard — see the limitation note there);
            // the diag process subscribes via this Monitor preset.
            Role::Monitor => {
                // Publish side was empty ("never publishes") until 2026-12-11:
                // the agent installs a tee and must emit its own diag/log/agent,
                // so the log-channel right is granted here too (cross-cutting,
                // see Role::Capture). Data-plane publish stays empty.
                (
                    vec!["diag/log/*".into()],
                    vec!["video/*".into(), "telemetry/*".into(), "diag/log/*".into()],
                )
            }
            // Log-only: publish its own log channel, read nothing (least
            // privilege for non-data-plane processes).
            Role::Logger => (vec!["diag/log/*".into()], vec![]),
            // Server diagnostic publisher: only its dedicated namespace + own
            // log topic; zero subscribe rights (server-diag uses the restricted
            // read-only open preset, not a Server token).
            Role::Server => (vec!["telemetry/server/*".into(), "diag/log/server".into()], vec![]),
        };
        Self { node_id, role, publish_allow, subscribe_allow }
    }

    /// Build the denial error for `topic`, carrying role + this node's allowed patterns.
    ///
    /// `live` is left `None` when the caller cannot probe without creating resources
    /// (the `attach_open` path, adjudication 14=A); token-bearing paths fill it via
    /// [`FrameBus::probe_topic_live`].
    pub fn denial(&self, topic: &str, publish: bool, live: Option<TopicLive>) -> LinkError {
        let allowed = if publish { &self.publish_allow } else { &self.subscribe_allow };
        LinkError::AclDenied {
            topic: topic.to_string(),
            role: self.role.to_string(),
            allowed: allowed.clone(),
            live,
        }
    }

    /// Whether publishing this topic is allowed; denials write an audit log (D237 + C15).
    pub fn can_publish(&self, topic: &FrameTopic) -> bool {
        // Role-based negative namespace rule (Phase S ruling 16): independently
        // of a token's embedded ACL (old telemetry/* wildcard tokens stay
        // decodable), no role except Server may publish the server namespace.
        // Other diag/log/* cross-role spoofing remains a documented limitation.
        let t = topic.as_str();
        let server_ns = t.starts_with("telemetry/server/") || t == "diag/log/server";
        // CC25: only Role::Capture may publish the camera state namespace; an old
        // telemetry/* wildcard embedded in a Pusher/Recorder token must not override it.
        let video_state_ns = t.starts_with("telemetry/video/");
        let ok = (self.role == Role::Server || !server_ns)
            && (self.role == Role::Capture || !video_state_ns)
            && self.publish_allow.iter().any(|p| topic.matches(p));
        if !ok {
            tracing::warn!(
                node = %self.node_id.as_str(),
                topic = %topic.as_str(),
                "ACL deny publish"
            );
        }
        ok
    }

    /// Whether subscribing this topic is allowed; denials write an audit log (D237 + C15).
    pub fn can_subscribe(&self, topic: &FrameTopic) -> bool {
        // S-5 / N3=B: streamer (Pusher) reads camera state from telemetry/video/* but must
        // not read telemetry/stream/* even if an old custom telemetry/* pattern remains.
        let pusher_stream_stats =
            self.role == Role::Pusher && topic.as_str().starts_with("telemetry/stream/");
        let ok = !pusher_stream_stats && self.subscribe_allow.iter().any(|p| topic.matches(p));
        if !ok {
            tracing::warn!(
                node = %self.node_id.as_str(),
                topic = %topic.as_str(),
                "ACL deny subscribe"
            );
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> FrameTopic {
        FrameTopic::new(s)
    }

    #[test]
    fn all_roles_round_trip_display_and_serde() {
        let roles = [
            Role::Capture,
            Role::Processor,
            Role::Pusher,
            Role::Puller,
            Role::Recorder,
            Role::Control,
            Role::Perception,
            Role::Monitor,
            Role::Logger,
            Role::Server,
        ];
        for r in roles {
            let name = r.to_string();
            let json = serde_json::to_string(&r).unwrap();
            let back: Role = serde_json::from_str(&json).unwrap();
            assert_eq!(back, r);
            assert_eq!(
                name,
                match r {
                    Role::Capture => "capture",
                    Role::Processor => "processor",
                    Role::Pusher => "pusher",
                    Role::Puller => "puller",
                    Role::Recorder => "recorder",
                    Role::Control => "control",
                    Role::Perception => "perception",
                    Role::Monitor => "monitor",
                    Role::Logger => "logger",
                    Role::Server => "server",
                }
            );
        }
    }

    #[test]
    fn server_acl_is_tightly_scoped() {
        let acl = NodeAcl::for_role(NodeId::new("srv"), Role::Server);
        assert!(acl.can_publish(&t("telemetry/server/rooms")));
        assert!(acl.can_publish(&t("telemetry/server/sfu")));
        assert!(acl.can_publish(&t("diag/log/server")));
        assert!(!acl.can_publish(&t("telemetry/other")));
        assert!(!acl.can_publish(&t("video/raw/cam0")));
        assert!(!acl.can_subscribe(&t("telemetry/server/rooms")));
        assert!(!acl.can_subscribe(&t("diag/log/agent")));
    }

    #[test]
    fn non_server_roles_cannot_publish_server_namespace_even_with_wildcard_token() {
        // Simulate an old telemetry/* + diag/log/* token embedded ACL.
        let old = NodeAcl {
            node_id: NodeId::new("old-pusher"),
            role: Role::Pusher,
            publish_allow: vec!["telemetry/*".into(), "diag/log/*".into()],
            subscribe_allow: vec!["video/*".into()],
        };
        assert!(old.can_publish(&t("telemetry/other")));
        assert!(!old.can_publish(&t("telemetry/server/rooms")));
        assert!(!old.can_publish(&t("diag/log/server")));
        assert!(old.can_publish(&t("diag/log/agent")));
        // Logger/Monitor/Recorder wildcard logs also cannot forge the server log.
        for role in [Role::Logger, Role::Monitor, Role::Recorder, Role::Capture] {
            let a = NodeAcl {
                node_id: NodeId::new("x"),
                role,
                publish_allow: vec!["telemetry/*".into(), "diag/log/*".into()],
                subscribe_allow: vec!["telemetry/server/*".into(), "diag/log/*".into()],
            };
            assert!(!a.can_publish(&t("telemetry/server/sfu")), "{role:?}");
            assert!(!a.can_publish(&t("diag/log/server")), "{role:?}");
        }
    }
}
