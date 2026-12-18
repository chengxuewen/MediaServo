//! Foxglove Log panel payload and schema support.
//!
//! The single `/diag/log` MCAP channel carries JSON messages with the official
//! `foxglove.Log` JSON Schema (`jsonschema`); role/topic identity rides in
//! `name`/`role` fields. Schemaless JSON channels are not recognized by
//! Foxglove's Log panel, and the panel selects one topic per panel.

use serde_json::{Map, Value, json};

/// Single MCAP channel carrying all host/server log records.
pub const FOXGLOVE_LOG_CHANNEL: &str = "/diag/log";
/// Official Foxglove Log schema name required by the Log panel.
pub const FOXGLOVE_LOG_SCHEMA_NAME: &str = "foxglove.Log";
/// MCAP schema encoding for JSON Schema schemas.
pub const FOXGLOVE_LOG_SCHEMA_ENCODING: &str = "jsonschema";
/// Official schema from foxglove/foxglove-sdk `schemas/jsonschema/Log.json`.
pub const FOXGLOVE_LOG_SCHEMA: &str = include_str!("../assets/foxglove.Log.json");

/// Map a tracing level word to `foxglove.LogLevel`.
pub fn level_enum(level: &str) -> u8 {
    match level.trim().to_ascii_lowercase().as_str() {
        "trace" | "debug" => 1,
        "info" => 2,
        "warn" | "warning" => 3,
        "error" => 4,
        "fatal" | "panic" => 5,
        _ => 0,
    }
}

fn level_from_value(value: &Value) -> u8 {
    match value {
        Value::String(s) => level_enum(s),
        Value::Number(n) => n.as_u64().filter(|v| *v <= 5).map(|v| v as u8).unwrap_or(0),
        _ => 0,
    }
}

fn digits(raw: &str, start: usize, len: usize) -> Option<u64> {
    let slice = raw.get(start..start + len)?;
    if !slice.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    slice.parse().ok()
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Parse UTC RFC3339 timestamps with a `Z`/`z` suffix only; numeric offsets
/// (e.g. `+00:00`) are not supported and fall back to the wall clock.
fn parse_rfc3339_utc_ns(raw: &str) -> Option<(u64, u64)> {
    let bytes = raw.as_bytes();
    if bytes.len() < 20
        || bytes.get(10) != Some(&b'T')
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
    {
        return None;
    }
    let year = digits(raw, 0, 4)? as i64;
    let month = digits(raw, 5, 2)? as i64;
    let day = digits(raw, 8, 2)? as i64;
    let hour = digits(raw, 11, 2)?;
    let minute = digits(raw, 14, 2)?;
    let second = digits(raw, 17, 2)?;
    if !(1..=12).contains(&month)
        || day < 1
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut idx = 19;
    let mut nsec = 0u64;
    if bytes.get(idx) == Some(&b'.') {
        idx += 1;
        let frac_start = idx;
        while bytes.get(idx).is_some_and(u8::is_ascii_digit) {
            idx += 1;
        }
        let frac = raw.get(frac_start..idx)?;
        if frac.is_empty() {
            return None;
        }
        let take = frac.len().min(9);
        let mut value = 0u64;
        for &b in &frac.as_bytes()[..take] {
            value = value * 10 + u64::from(b - b'0');
        }
        nsec = value * 10u64.pow((9 - take) as u32);
    }
    if !matches!(bytes.get(idx), Some(b'Z' | b'z')) || idx + 1 != bytes.len() {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let secs =
        days.checked_mul(86_400)? + i64::try_from(hour * 3600 + minute * 60 + second).ok()?;
    if secs < 0 {
        return None;
    }
    Some((secs as u64, nsec))
}

fn split_wall_ns(wall_ns: u64) -> (u64, u64) {
    (wall_ns / 1_000_000_000, wall_ns % 1_000_000_000)
}

fn role_from_topic(topic: &str) -> Option<String> {
    let rest = topic.trim_start_matches('/').strip_prefix("diag/log/")?;
    (!rest.is_empty()).then(|| rest.to_string())
}

fn extract_envelope(payload: &[u8]) -> (Map<String, Value>, String) {
    match serde_json::from_slice::<Value>(payload).ok() {
        Some(Value::Object(mut map)) if matches!(map.get("line"), Some(Value::String(_))) => {
            let raw = map
                .remove("line")
                .and_then(|value| match value {
                    Value::String(text) => Some(text),
                    _ => None,
                })
                .unwrap_or_default();
            (map, raw)
        }
        _ => (
            Map::new(),
            String::from_utf8_lossy(payload).trim_end_matches(['\r', '\n']).to_string(),
        ),
    }
}

fn resolve_name(
    base: &Map<String, Value>,
    inner: Option<&Map<String, Value>>,
    topic: &str,
) -> String {
    let name = base
        .get("role")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| role_from_topic(topic))
        .unwrap_or_default();
    if !name.is_empty() {
        return name;
    }
    inner.and_then(|map| map.get("target")).and_then(Value::as_str).unwrap_or(topic).to_string()
}

fn resolve_message(inner: Option<&Map<String, Value>>, raw_line: &str) -> String {
    inner
        .and_then(|map| map.get("fields"))
        .and_then(Value::as_object)
        .and_then(|fields| fields.get("message"))
        .and_then(Value::as_str)
        .or_else(|| inner.and_then(|map| map.get("message")).and_then(Value::as_str))
        .map(str::to_string)
        .unwrap_or_else(|| raw_line.to_string())
}

fn resolve_file_line(inner: Option<&Map<String, Value>>) -> (String, u64) {
    let file = inner
        .and_then(|map| map.get("filename").or_else(|| map.get("file")))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let line = inner
        .and_then(|map| map.get("line_number").or_else(|| map.get("line")))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    (file, line)
}

fn resolve_timestamp(inner: Option<&Map<String, Value>>, wall_ns: u64) -> Value {
    let (sec, nsec) = inner
        .and_then(|map| map.get("timestamp"))
        .and_then(Value::as_str)
        .and_then(parse_rfc3339_utc_ns)
        .unwrap_or_else(|| split_wall_ns(wall_ns));
    json!({"sec": sec, "nsec": nsec})
}

/// Convert a drained `/diag/log/<role>` frame (tee envelope or raw line)
/// into a `foxglove.Log` JSON object while keeping diagnostic extras.
pub fn foxglove_log_payload(payload: &[u8], topic: &str, wall_ns: u64) -> Value {
    let (base, raw_line) = extract_envelope(payload);
    let parsed_line = serde_json::from_str::<Value>(&raw_line).ok();
    let kind = if parsed_line.is_some() { "json" } else { "text" };
    let inner = parsed_line.as_ref().and_then(Value::as_object);
    let level = inner.and_then(|map| map.get("level")).map(level_from_value).unwrap_or(0);
    let (file, line_number) = resolve_file_line(inner);

    let mut out = Map::new();
    out.insert("timestamp".to_string(), resolve_timestamp(inner, wall_ns));
    out.insert("level".to_string(), json!(level));
    out.insert("message".to_string(), json!(resolve_message(inner, &raw_line)));
    out.insert("name".to_string(), json!(resolve_name(&base, inner, topic)));
    out.insert("file".to_string(), json!(file));
    out.insert("line".to_string(), json!(line_number));
    out.insert("kind".to_string(), json!(kind));
    out.insert("raw_line".to_string(), json!(raw_line));
    if !topic.is_empty() {
        out.insert("topic".to_string(), json!(topic));
    }
    if let Some(inner) = inner {
        for key in ["target", "fields", "trace_id"] {
            if let Some(value) = inner.get(key) {
                out.insert(key.to_string(), value.clone());
            }
        }
    }
    for (key, value) in base {
        if !out.contains_key(&key) {
            out.insert(key, value);
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(line: &str) -> Vec<u8> {
        json!({
            "role": "streamer-generator",
            "stream": "out",
            "pid": 42,
            "instance_dir": "/tmp/host",
            "ts_mono_ns": 7,
            "line": line,
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn maps_tracing_json_to_foxglove_log() {
        let raw = r#"{"timestamp":"2026-12-17T10:01:22.245379Z","level":"INFO","fields":{"message":"streamer stats","bytes_sent":12},"target":"host_streamer","filename":"crates/mediaservo-host/src/bin/host-streamer.rs","line_number":469}"#;
        let out = foxglove_log_payload(
            &envelope(raw),
            "diag/log/streamer-generator",
            1_797_500_000_000_000_000,
        );
        assert_eq!(out["timestamp"], json!({"sec": 1_797_501_682, "nsec": 245_379_000}));
        assert_eq!(out["level"], 2);
        assert_eq!(out["message"], "streamer stats");
        assert_eq!(out["name"], "streamer-generator");
        assert_eq!(out["file"], "crates/mediaservo-host/src/bin/host-streamer.rs");
        assert_eq!(out["line"], 469);
        assert_eq!(out["kind"], "json");
        assert_eq!(out["raw_line"], raw);
        assert_eq!(out["role"], "streamer-generator");
        assert_eq!(out["pid"], 42);
        assert_eq!(out["fields"]["bytes_sent"], 12);
        assert_eq!(out["target"], "host_streamer");
    }

    #[test]
    fn maps_plain_text_without_faking_level() {
        let out =
            foxglove_log_payload(&envelope("plain text line"), "diag/log/agent", 1_000_000_123);
        assert_eq!(out["timestamp"], json!({"sec": 1, "nsec": 123}));
        assert_eq!(out["level"], 0);
        assert_eq!(out["message"], "plain text line");
        assert_eq!(out["name"], "streamer-generator");
        assert_eq!(out["file"], "");
        assert_eq!(out["line"], 0);
        assert_eq!(out["kind"], "text");
        assert_eq!(out["raw_line"], "plain text line");
    }

    #[test]
    fn maps_warn_to_warning_and_bad_timestamp_falls_back_to_wall() {
        let raw = r#"{"level":"WARN","fields":{"message":"careful"}}"#;
        let out = foxglove_log_payload(&envelope(raw), "diag/log/agent", 5_000_000_009);
        assert_eq!(out["level"], 3);
        assert_eq!(out["timestamp"], json!({"sec": 5, "nsec": 9}));
    }

    #[test]
    fn level_mapping_and_schema_asset_are_valid() {
        assert_eq!(level_enum("TRACE"), 1);
        assert_eq!(level_enum("debug"), 1);
        assert_eq!(level_enum("WARNING"), 3);
        assert_eq!(level_enum("error"), 4);
        assert_eq!(level_enum("unknown"), 0);
        let schema: Value = serde_json::from_str(FOXGLOVE_LOG_SCHEMA).unwrap();
        assert_eq!(schema["title"], "foxglove.Log");
        assert_eq!(parse_rfc3339_utc_ns("2026-12-17T10:01:22Z"), Some((1_797_501_682, 0)));
        assert!(parse_rfc3339_utc_ns("not-a-time").is_none());
    }

    #[test]
    fn rfc3339_rejects_invalid_calendar_dates_and_offsets() {
        assert!(parse_rfc3339_utc_ns("2024-02-29T00:00:00Z").is_some());
        assert!(parse_rfc3339_utc_ns("2023-02-29T00:00:00Z").is_none());
        assert!(parse_rfc3339_utc_ns("2026-02-31T00:00:00Z").is_none());
        assert!(parse_rfc3339_utc_ns("2026-04-31T00:00:00Z").is_none());
        assert!(parse_rfc3339_utc_ns("2026-12-17T10:01:22+00:00").is_none());
    }
}
