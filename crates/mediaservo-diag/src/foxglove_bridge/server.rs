//! Server-diag Foxglove bridge profile: default safe whitelist + explicit
//! opt-in for sensitive/dynamic channels. Schemas are inline constants frozen
//! by unit tests and `docs/reference/diag-channels.md` §9.

use super::{BridgeProfile, ChannelSpec, DynamicChannelSpec, shared_core_schemas};
use mediaservo_common::config::ServerFoxgloveChannelsConfig;

pub const ROOMS_CHANNEL: &str = "/diag/rooms";
pub const SFU_CHANNEL: &str = "/diag/sfu";
pub const AUDIT_CHANNEL: &str = "/diag/audit";
pub const CRED_CHANNEL: &str = "/diag/cred";
pub const ROOM_REPLAY_PREFIX: &str = "/diag/room/";

const ROOMS_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "ts_ms": {"type": "integer"},
    "total_rooms": {"type": "integer"},
    "total_peers": {"type": "integer"},
    "rooms": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "id": {"type": "string"},
          "room_type": {"type": "string"},
          "device_id": {"type": ["string", "null"]},
          "stream_id": {"type": ["string", "null"]},
          "host": {"type": "string"},
          "remote": {"type": "string"},
          "peers": {"type": "integer"},
          "consumer_count": {"type": "integer"},
          "consumers": {"type": "array"}
        },
        "additionalProperties": true
      }
    }
  },
  "required": ["ts_ms", "rooms"],
  "additionalProperties": true
}"#;

const SFU_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "ts_ms": {"type": "integer"},
    "streams": {
      "type": "array",
      "items": {"type": "object", "additionalProperties": true}
    }
  },
  "required": ["ts_ms", "streams"],
  "additionalProperties": true
}"#;

const AUDIT_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "kind": {"type": "string"},
    "peer_id": {"type": ["string", "null"]},
    "room_id": {"type": ["string", "null"]},
    "reason": {"type": ["string", "null"]}
  },
  "required": ["kind"],
  "additionalProperties": true
}"#;

const CRED_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "kind": {"type": "string"},
    "fingerprint": {"type": ["string", "null"]},
    "length": {"type": ["integer", "null"]},
    "algorithm": {"type": ["string", "null"]},
    "kid": {"type": ["string", "null"]},
    "jti": {"type": ["string", "null"]},
    "sub": {"type": ["string", "null"]},
    "exp": {"type": ["integer", "null"]},
    "aud": {"type": ["string", "null"]},
    "iss": {"type": ["string", "null"]},
    "role": {"type": ["string", "null"]},
    "key_role": {"type": ["string", "null"]},
    "key_fingerprint": {"type": ["string", "null"]},
    "key_index": {"type": ["integer", "null"]},
    "principal": {"type": ["string", "null"]},
    "result": {"type": ["string", "null"]},
    "failure_reason": {"type": ["string", "null"]}
  },
  "required": ["kind"],
  "additionalProperties": true
}"#;

const ROOM_REPLAY_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "id": {"type": "string"},
    "room_type": {"type": "string"},
    "peer_id": {"type": "string"},
    "peers": {"type": "integer"}
  },
  "additionalProperties": true
}"#;

const ROOMS_SPEC: ChannelSpec = ChannelSpec {
    topic: ROOMS_CHANNEL,
    schema_name: "mediaservo.diag.Rooms",
    schema: ROOMS_SCHEMA,
};
const SFU_SPEC: ChannelSpec =
    ChannelSpec { topic: SFU_CHANNEL, schema_name: "mediaservo.diag.Sfu", schema: SFU_SCHEMA };
const AUDIT_SPEC: ChannelSpec = ChannelSpec {
    topic: AUDIT_CHANNEL,
    schema_name: "mediaservo.diag.Audit",
    schema: AUDIT_SCHEMA,
};
const CRED_SPEC: ChannelSpec =
    ChannelSpec { topic: CRED_CHANNEL, schema_name: "mediaservo.diag.Cred", schema: CRED_SCHEMA };
const ROOM_REPLAY_DYNAMIC: DynamicChannelSpec = DynamicChannelSpec {
    topic_prefix: ROOM_REPLAY_PREFIX,
    schema_name: "mediaservo.diag.RoomReplay",
    schema: ROOM_REPLAY_SCHEMA,
};

/// Build the server-diag bridge profile. Defaults expose the seven safe
/// operational channels; sensitive/dynamic channels require explicit opt-in.
pub fn server_profile(channels_cfg: &ServerFoxgloveChannelsConfig) -> BridgeProfile {
    let (log, system, gpu, process, event) = shared_core_schemas();
    let mut channels = vec![log, system, gpu, process, event, ROOMS_SPEC, SFU_SPEC];
    if channels_cfg.include_audit {
        channels.push(AUDIT_SPEC);
    }
    if channels_cfg.include_cred {
        channels.push(CRED_SPEC);
    }
    BridgeProfile {
        server_name: "mediaservo-server-diag",
        channels,
        dynamic_room_replay: channels_cfg.include_room_replay.then_some(ROOM_REPLAY_DYNAMIC),
    }
}

/// Default server bridge topic allowlist (safe operational channels).
pub fn default_safe_topics() -> Vec<&'static str> {
    server_profile(&ServerFoxgloveChannelsConfig::default())
        .channels
        .iter()
        .map(|spec| spec.topic)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn default_profile_exposes_seven_safe_channels_only() {
        let profile = server_profile(&ServerFoxgloveChannelsConfig::default());
        let topics: Vec<&str> = profile.channels.iter().map(|s| s.topic).collect();
        assert_eq!(
            topics,
            vec![
                "/diag/log",
                "/diag/system",
                "/diag/gpu",
                "/diag/process",
                "/diag/event",
                "/diag/rooms",
                "/diag/sfu",
            ]
        );
        assert!(!topics.contains(&"/diag/audit"));
        assert!(!topics.contains(&"/diag/cred"));
        assert!(profile.dynamic_room_replay.is_none());
    }

    #[test]
    fn opt_in_flags_add_sensitive_and_dynamic_channels() {
        let profile = server_profile(&ServerFoxgloveChannelsConfig {
            include_audit: true,
            include_cred: true,
            include_room_replay: true,
        });
        let topics: Vec<&str> = profile.channels.iter().map(|s| s.topic).collect();
        assert!(topics.contains(&"/diag/audit"));
        assert!(topics.contains(&"/diag/cred"));
        let dyn_spec = profile.dynamic_room_replay.expect("room replay enabled");
        assert_eq!(dyn_spec.topic_prefix, "/diag/room/");
        assert_eq!(dyn_spec.schema_name, "mediaservo.diag.RoomReplay");
    }

    #[test]
    fn server_schemas_are_valid_object_jsonschema() {
        for spec in server_profile(&ServerFoxgloveChannelsConfig {
            include_audit: true,
            include_cred: true,
            include_room_replay: true,
        })
        .channels
        {
            let schema: Value = serde_json::from_str(spec.schema)
                .unwrap_or_else(|e| panic!("{} schema JSON: {e}", spec.topic));
            assert_eq!(schema["type"], "object", "{} root type", spec.topic);
            assert!(schema["properties"].is_object(), "{} properties", spec.topic);
            if spec.topic == "/diag/log" {
                assert_eq!(spec.schema_name, "foxglove.Log");
            } else {
                assert!(spec.schema_name.starts_with("mediaservo.diag."));
                assert_eq!(schema["additionalProperties"], true, "{} extra props", spec.topic);
            }
        }
        let replay: Value = serde_json::from_str(ROOM_REPLAY_DYNAMIC.schema).unwrap();
        assert_eq!(replay["type"], "object");
        assert_eq!(replay["additionalProperties"], true);
    }
}
