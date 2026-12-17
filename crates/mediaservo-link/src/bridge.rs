//! ROS node bridge config generation (Task B3).
//!
//! `host init` exports the source/stream lists + token path as `ros_bridge.yaml`; ROS
//! nodes (stitch/vision) subscribe FrameBus topics from this file - one source of
//! truth, no hand-written topic names/token paths on the ROS side (D-H7/D-H14 enh. 2).

/// Generate ros_bridge.yaml text (hand-built, fixed structure, no yaml dependency).
///
/// Fixed topic naming: `video/raw/<source-id>`, `vision/<source-id>` (mirrors source id),
/// `stream/<stream-id>`. `token_path` written verbatim (caller ensures the absolute path).
pub fn ros_bridge(cameras: &[String], streams: &[String], token_path: &str) -> String {
    ros_bridge_with_caps(cameras, streams, token_path, None)
}

/// Same as [`ros_bridge`], plus the optional `caps_path` used by `attach_local`.
pub fn ros_bridge_with_caps(
    cameras: &[String],
    streams: &[String],
    token_path: &str,
    caps_path: Option<&str>,
) -> String {
    let mut out = String::from(
        "# generated from host.yaml — do not edit (host init single source of truth for ROS node config)\n",
    );
    out.push_str(&format!("token_path: {token_path}\n"));
    if let Some(caps) = caps_path {
        out.push_str(&format!("caps_path: {caps}\n"));
    }
    out.push_str("topics:\n");
    push_section(&mut out, "raw", cameras.iter().map(|id| format!("video/raw/{id}")));
    // Window multi-publish (PLAN §1.9.5): new nodes pick the v1 dialect, old nodes keep the base name.
    push_section(&mut out, "raw_v1", cameras.iter().map(|id| format!("video/raw/v1/{id}")));
    push_section(&mut out, "vision", cameras.iter().map(|id| format!("vision/{id}")));
    push_section(&mut out, "stream", streams.iter().map(|id| format!("stream/{id}")));
    out
}

fn push_section(out: &mut String, name: &str, topics: impl Iterator<Item = String>) {
    out.push_str(&format!("  {name}:\n"));
    for topic in topics {
        out.push_str(&format!("    - {topic}\n"));
    }
}
