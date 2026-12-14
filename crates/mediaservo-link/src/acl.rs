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
            Role::Capture => (vec!["video/raw/*".into(), "diag/log/*".into()], vec![]),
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
                vec!["video/*".into(), "vision/*".into()],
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
        let ok = self.publish_allow.iter().any(|p| topic.matches(p));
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
        let ok = self.subscribe_allow.iter().any(|p| topic.matches(p));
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
