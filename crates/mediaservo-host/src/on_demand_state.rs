//! Frozen ON_DEMAND_STATE stderr line builder (host-streamer observability contract).

/// Build the single-line stderr payload: literal prefix `ON_DEMAND_STATE ` + JSON object.
#[allow(clippy::too_many_arguments)]
pub fn state_line(
    ts_us: i64,
    publish_state: &str,
    state_generation: u64,
    pc_connection_state: &str,
    pc_created_count: u64,
    producer_id: &str,
    frames_encoded: u32,
    keyframes_encoded: u32,
    demand_recv_ts_us: Option<i64>,
    first_idr_ts_us: Option<i64>,
) -> String {
    let line = serde_json::json!({
        "ts_us": ts_us,
        "publish_state": publish_state,
        "state_generation": state_generation,
        "pc_connection_state": pc_connection_state,
        "pc_created_count": pc_created_count,
        "producer_id": producer_id,
        "frames_encoded": frames_encoded,
        "keyframes_encoded": keyframes_encoded,
        "demand_recv_ts_us": demand_recv_ts_us,
        "first_idr_ts_us": first_idr_ts_us,
    });
    format!("ON_DEMAND_STATE {line}")
}
