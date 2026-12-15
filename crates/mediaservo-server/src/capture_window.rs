//! Server-process capture-window control file + direct encrypted capture
//! (Phase S C2=A / ruling 14, H3=A). Polls `<out_dir>/capture-window` once a
//! second, validates owner/regular/0600 via the shared path-safety helper,
//! consumes atomically, auto-closes at deadline, never resumes after restart,
//! and writes raw credentials only to the encrypted capture directory.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mediaservo_diag::capture::{
    CaptureWriter, DEFAULT_CAPTURE_WINDOW_SECS, MAX_CAPTURE_FILE_BYTES, MAX_CAPTURE_WINDOW_SECS,
    sweep_capture_dir,
};
use mediaservo_diag::capture_key::CaptureKey;

struct ActiveCapture {
    writer: CaptureWriter,
    deadline: Instant,
    note: String,
    started_ms: u64,
}

struct CaptureState {
    out_dir: PathBuf,
    capture_dir: PathBuf,
    key: Result<CaptureKey, String>,
    active: Option<ActiveCapture>,
    opened: u64,
    closed: u64,
    rejected: u64,
    failures: u64,
    last_sweep: Instant,
}

static STATE: OnceLock<Mutex<CaptureState>> = OnceLock::new();

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Parse/validate the capture-window JSON schema.
pub fn parse_control_window(raw: &str) -> Result<(u64, String), String> {
    let v: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("invalid json: {e}"))?;
    let obj = v.as_object().ok_or("control must be a JSON object")?;
    if obj.get("v").and_then(|x| x.as_u64()) != Some(1) {
        return Err("capture-window v must be 1".into());
    }
    let dur = match obj.get("duration_secs") {
        Some(x) => x.as_u64().ok_or("duration_secs must be an integer")?,
        None => DEFAULT_CAPTURE_WINDOW_SECS,
    };
    if dur == 0 || dur > MAX_CAPTURE_WINDOW_SECS {
        return Err(format!("duration_secs must be in 1..={MAX_CAPTURE_WINDOW_SECS}"));
    }
    let note = obj.get("note").and_then(|x| x.as_str()).unwrap_or("").to_string();
    Ok((dur, note))
}

fn audit_capture(action: &str, detail: String) {
    crate::audit::log_event(crate::audit::AuditEvent::DiagCaptureWindow {
        action: action.to_string(),
        detail,
    });
}

/// Install global capture state at server startup: load/validate machine key
/// (bad/missing key => capture fail-closed later, auth unaffected), create
/// dir 0700, startup-sweep stale temp files.
pub fn init(config_path: &Path, out_dir: &Path) {
    let inst =
        mediaservo_diag::paths::instance_root(config_path).unwrap_or_else(|| PathBuf::from("."));
    let capture_dir = inst.join("var").join("diag-capture");
    let key_path = inst.join("etc").join("diag-capture.key");
    let key = CaptureKey::load(&key_path);
    if let Err(e) = &key {
        tracing::warn!(path = %key_path.display(), "diag capture key unavailable (capture fail-closed): {e}");
    }
    let _ = std::fs::create_dir_all(&capture_dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&capture_dir, std::fs::Permissions::from_mode(0o700));
    }
    let _ = sweep_capture_dir(&capture_dir, now_secs(), true);
    let _ = STATE.set(Mutex::new(CaptureState {
        out_dir: out_dir.to_path_buf(),
        capture_dir,
        key,
        active: None,
        opened: 0,
        closed: 0,
        rejected: 0,
        failures: 0,
        last_sweep: Instant::now(),
    }));
}

fn close_active(st: &mut CaptureState, reason: &str) {
    if let Some(active) = st.active.take() {
        let duration_ms = now_ms().saturating_sub(active.started_ms);
        match active.writer.seal() {
            Ok(path) => {
                st.closed += 1;
                audit_capture(
                    "close",
                    format!(
                        "path={} reason={reason} note={:?} duration_ms={duration_ms}",
                        path.display(),
                        active.note
                    ),
                );
            }
            Err(e) => {
                st.failures += 1;
                audit_capture("close_failed", format!("reason={reason} error={e}"));
            }
        }
    }
}

/// Poll `<out_dir>/capture-window` + auto-close + periodic TTL sweep.
pub fn poll_control() {
    let Some(lock) = STATE.get() else { return };
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    let expired = st.active.as_ref().is_some_and(|a| Instant::now() >= a.deadline);
    if expired {
        close_active(&mut st, "duration_elapsed");
    }
    if st.last_sweep.elapsed() >= Duration::from_secs(60) {
        st.last_sweep = Instant::now();
        let _ = sweep_capture_dir(&st.capture_dir, now_secs(), false);
    }
    let p = st.out_dir.join("capture-window");
    let existed = std::fs::symlink_metadata(&p).is_ok();
    if !existed {
        return;
    }
    let parsed = mediaservo_diag::artifacts::read_control_file(&p, true)
        .map_err(|e| e.to_string())
        .and_then(|raw| parse_control_window(&raw));
    // consume regardless of validity (atomic single-shot control)
    let _ = mediaservo_diag::artifacts::consume_control_file(&p);
    let (dur, note) = match parsed {
        Ok(v) => v,
        Err(e) => {
            st.rejected += 1;
            tracing::warn!(path = %p.display(), "capture-window rejected: {e}");
            audit_capture("rejected_open", format!("reason=invalid_control error={e}"));
            return;
        }
    };
    if st.active.is_some() {
        st.rejected += 1;
        tracing::warn!("capture-window rejected: capture already active");
        audit_capture("rejected_open", "reason=already_active".into());
        return;
    }
    let key_res = st.key.clone();
    let key = match key_res {
        Ok(k) => k,
        Err(e) => {
            st.rejected += 1;
            tracing::warn!("capture-window rejected: capture key unavailable: {e}");
            audit_capture("rejected_open", format!("reason=key_unavailable error={e}"));
            return;
        }
    };
    match CaptureWriter::create(&st.capture_dir, &key, MAX_CAPTURE_FILE_BYTES) {
        Ok(writer) => {
            st.opened += 1;
            let started_ms = now_ms();
            audit_capture(
                "open",
                format!("duration_secs={dur} note={:?} key_id={}", note, writer.key_id()),
            );
            st.active = Some(ActiveCapture {
                writer,
                deadline: Instant::now() + Duration::from_secs(dur),
                note,
                started_ms,
            });
        }
        Err(e) => {
            st.failures += 1;
            tracing::warn!("capture-window open failed: {e}");
            audit_capture("rejected_open", format!("reason=writer_error error={e}"));
        }
    }
}

/// Write one raw credential record to the active encrypted capture file.
/// Never returns an error to auth callers (best-effort; failures counted).
pub fn capture_raw(kind: &str, raw: &str) {
    let Some(lock) = STATE.get() else { return };
    let Ok(mut st) = lock.lock() else { return };
    let record = serde_json::json!({
        "ts_ms": now_ms(),
        "kind": kind,
        "data": raw,
    })
    .to_string();
    let mut failed = false;
    if let Some(active) = st.active.as_mut()
        && let Err(e) = active.writer.append(record.as_bytes())
    {
        st.failures += 1;
        tracing::warn!("capture append failed: {e}");
        failed = true;
    }
    if failed {
        close_active(&mut st, "write_failed_or_cap");
    }
}

pub fn stats() -> Option<(u64, u64, u64, u64)> {
    let lock = STATE.get()?;
    let st = lock.lock().ok()?;
    Some((st.opened, st.closed, st.rejected, st.failures))
}

/// Test-only/ops reset between tests in same process.
#[cfg(test)]
pub fn reset_for_test(config_path: &Path, out_dir: &Path) {
    let inst =
        mediaservo_diag::paths::instance_root(config_path).unwrap_or_else(|| PathBuf::from("."));
    let capture_dir = inst.join("var").join("diag-capture");
    let key = CaptureKey::load(&inst.join("etc").join("diag-capture.key"));
    let _ = STATE.set(Mutex::new(CaptureState {
        out_dir: out_dir.to_path_buf(),
        capture_dir,
        key,
        active: None,
        opened: 0,
        closed: 0,
        rejected: 0,
        failures: 0,
        last_sweep: Instant::now(),
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_schema_validation() {
        assert_eq!(
            parse_control_window(r#"{"v":1,"duration_secs":30,"note":"x"}"#).unwrap(),
            (30, "x".into())
        );
        assert_eq!(parse_control_window(r#"{"v":1}"#).unwrap().0, DEFAULT_CAPTURE_WINDOW_SECS);
        for bad in [
            r#"{"v":2,"duration_secs":30}"#,
            r#"{"v":1,"duration_secs":0}"#,
            r#"{"v":1,"duration_secs":99999}"#,
            r#"not json"#,
            r#"[]"#,
        ] {
            assert!(parse_control_window(bad).is_err(), "{bad}");
        }
    }
}
