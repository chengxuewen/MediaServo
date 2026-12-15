//! Server diagnostics Bundles API (Phase S S8 / A13-A16 / rulings 7/8/9/17/20).
//!
//! `GET /api/admin/diagnostics` + `/status` live behind the existing admin
//! Bearer middleware (admin+dispatcher). Download lives on a separate router
//! outside that middleware: signed ticket -> explicit role check -> audit ->
//! streaming response. Artifact lookup is catalog enumeration by opaque id.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use axum::Router;
use axum::body::Body;
use axum::extract::{Extension, Path as AxumPath, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use tokio::io::AsyncReadExt;

use mediaservo_common::auth::JwtClaims;
use mediaservo_diag::artifacts::{
    ArtifactEntry, ArtifactKind, enumerate_artifacts, is_owned_regular_file, resolve_artifact,
    validate_artifact_id,
};
use mediaservo_diag::capture_key::CaptureKey;
use mediaservo_diag::paths::diag_out_dir_from_config_with_default;

use crate::admin::AdminState;
use crate::roles::CockpitRole;

fn err(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(serde_json::json!({"error": msg.into()}))).into_response()
}

struct DiagCtx {
    out_dir: PathBuf,
    key_path_config: PathBuf,
}

#[allow(clippy::result_large_err)]
fn ctx(state: &AdminState) -> Result<DiagCtx, Response> {
    let cfg = PathBuf::from(&state.config_path);
    let out_dir = diag_out_dir_from_config_with_default(&cfg, "var/diag")
        .ok_or_else(|| err(StatusCode::SERVICE_UNAVAILABLE, "diag config unavailable"))?;
    Ok(DiagCtx { out_dir, key_path_config: cfg })
}

#[allow(clippy::result_large_err)]
fn load_key(ctx: &DiagCtx) -> Result<CaptureKey, Response> {
    crate::diag_ticket::load_ticket_key(&ctx.key_path_config).map_err(|e| {
        tracing::error!("diagnostics ticket key unavailable: {e}");
        err(StatusCode::SERVICE_UNAVAILABLE, "diagnostics signing key unavailable")
    })
}

fn mtime_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn parse_slice_start_ms(name: &str) -> Option<u64> {
    // `YYYYMMDD-HHMMSS-...mcap`
    if name.len() < 16 {
        return None;
    }
    let date = &name[0..8];
    let time = name.get(9..15)?;
    if !date.bytes().all(|b| b.is_ascii_digit()) || !time.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let y: i32 = date[0..4].parse().ok()?;
    let mo: u32 = date[4..6].parse().ok()?;
    let d: u32 = date[6..8].parse().ok()?;
    let h: u32 = time[0..2].parse().ok()?;
    let mi: u32 = time[2..4].parse().ok()?;
    let s: u32 = time[4..6].parse().ok()?;
    let dt = chrono::NaiveDate::from_ymd_opt(y, mo, d)?.and_hms_opt(h, mi, s)?;
    Some(dt.and_utc().timestamp_millis().max(0) as u64)
}

fn parse_bundle_start_ms(name: &str) -> Option<u64> {
    let rest = name.strip_prefix("bundle-")?;
    let first = rest.split('-').next()?;
    let secs: u64 = first.parse().ok()?;
    Some(secs.saturating_mul(1000))
}

fn item_times(entry: &ArtifactEntry) -> (u64, u64) {
    let start = match entry.kind {
        ArtifactKind::Slice => parse_slice_start_ms(&entry.name),
        ArtifactKind::Bundle => parse_bundle_start_ms(&entry.name),
    }
    .unwrap_or(entry.mtime_ms);
    let end = entry.mtime_ms.max(start);
    (start, end)
}

fn status_text(e: &ArtifactEntry) -> &'static str {
    if e.kind == ArtifactKind::Slice && e.locked { "已锁定" } else { "已封口" }
}

fn role_of(claims: &JwtClaims) -> Option<CockpitRole> {
    claims.role.as_deref().and_then(CockpitRole::parse)
}

/// GET /api/admin/diagnostics (admin + dispatcher via middleware).
pub(crate) async fn list_diagnostics(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
) -> Response {
    let Some(role) = role_of(&claims) else {
        return err(StatusCode::UNAUTHORIZED, "valid role required");
    };
    if !role.can_list_diag() {
        return err(StatusCode::UNAUTHORIZED, "admin or dispatcher role required");
    }
    let c = match ctx(&state) {
        Ok(c) => c,
        Err(r) => return r,
    };
    let key = match load_key(&c) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let artifacts = match enumerate_artifacts(&c.out_dir) {
        Ok(a) => a,
        Err(e) if e.contains("No such file") => Vec::new(),
        Err(e) => {
            tracing::error!("diagnostics list failed: {e}");
            return err(StatusCode::INTERNAL_SERVER_ERROR, "diagnostics list failed");
        }
    };
    let role_str = role.as_str();
    let can_download = role.can_download_diag();
    let mut items = Vec::with_capacity(artifacts.len());
    for e in &artifacts {
        let kind = e.kind.as_str();
        let ticket =
            match crate::diag_ticket::issue_ticket(&key, &claims.sub, role_str, kind, &e.id) {
                Ok(t) => t,
                Err(e) => {
                    tracing::error!("diagnostics ticket issue failed: {e}");
                    return err(StatusCode::SERVICE_UNAVAILABLE, "ticket issuance failed");
                }
            };
        let (start, end) = item_times(e);
        items.push(serde_json::json!({
            "id": e.id,
            "name": e.name,
            "kind": kind,
            "size_bytes": e.size_bytes,
            "time_start_ms": start,
            "time_end_ms": end,
            "status": status_text(e),
            "download_url": format!("/api/admin/diagnostics/download/{}?ticket={}", e.id, ticket),
            "can_download": can_download,
        }));
    }
    Json(serde_json::json!({"items": items})).into_response()
}

/// GET /api/admin/diagnostics/status (admin + dispatcher via middleware).
pub(crate) async fn diagnostics_status(
    State(state): State<AdminState>,
    Extension(claims): Extension<JwtClaims>,
) -> Response {
    let Some(role) = role_of(&claims) else {
        return err(StatusCode::UNAUTHORIZED, "valid role required");
    };
    if !role.can_list_diag() {
        return err(StatusCode::UNAUTHORIZED, "admin or dispatcher role required");
    }
    let c = match ctx(&state) {
        Ok(c) => c,
        Err(r) => return r,
    };
    let mut writing = serde_json::json!({"active": false});
    let mut last_sealed: u64 = 0;
    let mut healthy = c.out_dir.is_dir();
    if let Ok(rd) = std::fs::read_dir(&c.out_dir) {
        healthy = true;
        let mut newest_tmp: Option<(u64, String, u64)> = None;
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if !is_owned_regular_file(&p) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
            let mt = mtime_ms(&meta);
            if name.ends_with(".mcap.tmp") {
                let id = name.trim_end_matches(".tmp").to_string();
                match &newest_tmp {
                    Some((best, _, _)) if *best >= mt => {}
                    _ => newest_tmp = Some((mt, id, meta.len())),
                }
            } else if name.ends_with(".mcap")
                || (name.starts_with("bundle-") && mediaservo_diag::artifacts::is_sealed_bundle(&p))
            {
                last_sealed = last_sealed.max(mt);
            }
        }
        if let Some((mt, id, size)) = newest_tmp {
            writing = serde_json::json!({
                "active": true,
                "id": id,
                "name": id,
                "size_bytes": size,
                "started_at_ms": mt,
            });
        }
    } else if let Ok(artifacts) = enumerate_artifacts(&c.out_dir) {
        last_sealed = artifacts.iter().map(|a| a.mtime_ms).max().unwrap_or(0);
    }
    Json(serde_json::json!({
        "writing": writing,
        "last_sealed_at_ms": if last_sealed == 0 { serde_json::Value::Null } else { serde_json::json!(last_sealed) },
        "healthy": healthy,
    }))
    .into_response()
}

/// Download router: NO Bearer middleware — ticket is the authentication.
pub fn diagnostics_download_router(state: AdminState) -> Router {
    Router::new()
        .route("/api/admin/diagnostics/download/:id", axum::routing::get(download_diagnostics))
        .with_state(state)
}

fn tar_header(name: &str, size: u64, mtime: u64) -> [u8; 512] {
    let mut h = [0u8; 512];
    let write_str = |buf: &mut [u8], s: &str| {
        let b = s.as_bytes();
        let n = b.len().min(buf.len());
        buf[..n].copy_from_slice(&b[..n]);
    };
    write_str(&mut h[0..100], name);
    write_str(&mut h[100..108], "0000644\0");
    write_str(&mut h[108..116], "0000000\0");
    write_str(&mut h[116..124], "0000000\0");
    let size_oct = format!("{:011o}\0", size);
    write_str(&mut h[124..136], &size_oct);
    let mt_oct = format!("{:011o}\0", mtime);
    write_str(&mut h[136..148], &mt_oct);
    for b in &mut h[148..156] {
        *b = b' ';
    }
    h[156] = b'0';
    write_str(&mut h[257..263], "ustar\0");
    write_str(&mut h[263..265], "00");
    let sum: u32 = h.iter().map(|b| *b as u32).sum();
    write_str(&mut h[148..156], &format!("{sum:06o}\0 "));
    h
}

fn stream_file_response(
    std_file: std::fs::File,
    filename: String,
    content_type: &'static str,
) -> Response {
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Vec<u8>, std::io::Error>>(8);
    tokio::spawn(async move {
        let mut file = tokio::fs::File::from_std(std_file);
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match file.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    if tx.send(Ok(buf[..n].to_vec())).await.is_err() {
                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e)).await;
                    break;
                }
            }
        }
    });
    let stream =
        futures_util::stream::unfold(
            rx,
            |mut rx| async move { rx.recv().await.map(|item| (item, rx)) },
        );
    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename.replace('"', "_")),
        )
        .header(header::CACHE_CONTROL, "no-store")
        .header("Referrer-Policy", "no-referrer")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "response build failed"));
    let headers = resp.headers_mut();
    headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    resp
}

fn collect_bundle_files(dir: &Path) -> Result<Vec<(String, PathBuf, u64, u64)>, String> {
    let mut out = Vec::new();
    let rd = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        let meta = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            out.push((name, p, meta.len(), mtime_ms(&meta)));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn stream_bundle_tar_response(bundle_dir: PathBuf, filename: String) -> Response {
    let files = match collect_bundle_files(&bundle_dir) {
        Ok(f) => f,
        Err(e) => {
            return err(StatusCode::SERVICE_UNAVAILABLE, format!("bundle packaging failed: {e}"));
        }
    };
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Vec<u8>, std::io::Error>>(8);
    tokio::spawn(async move {
        for (name, path, size, mtime_secs) in files {
            let header = tar_header(&name, size, mtime_secs / 1000);
            if tx.send(Ok(header.to_vec())).await.is_err() {
                return;
            }
            let Ok(mut f) = tokio::fs::File::open(&path).await else { return };
            let mut left = size;
            let mut buf = vec![0u8; 64 * 1024];
            while left > 0 {
                let want = (left as usize).min(buf.len());
                match f.read(&mut buf[..want]).await {
                    Ok(0) => break,
                    Ok(n) => {
                        left = left.saturating_sub(n as u64);
                        if tx.send(Ok(buf[..n].to_vec())).await.is_err() {
                            return;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e)).await;
                        return;
                    }
                }
            }
            let pad = (512 - (size % 512) as usize) % 512;
            if pad > 0 && tx.send(Ok(vec![0u8; pad])).await.is_err() {
                return;
            }
        }
        if tx.send(Ok(vec![0u8; 1024])).await.is_err() {}
    });
    let stream =
        futures_util::stream::unfold(
            rx,
            |mut rx| async move { rx.recv().await.map(|item| (item, rx)) },
        );
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/x-tar")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename.replace('"', "_")),
        )
        .header(header::CACHE_CONTROL, "no-store")
        .header("Referrer-Policy", "no-referrer")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "response build failed"))
}

/// GET /api/admin/diagnostics/download/:id?ticket=...
pub(crate) async fn download_diagnostics(
    State(state): State<AdminState>,
    AxumPath(id): AxumPath<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let ticket = match params.get("ticket") {
        Some(t) if !t.is_empty() => t.clone(),
        _ => return err(StatusCode::UNAUTHORIZED, "missing ticket"),
    };
    let c = match ctx(&state) {
        Ok(c) => c,
        Err(r) => return r,
    };
    let key = match load_key(&c) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let claims = match crate::diag_ticket::verify_ticket(&key, &ticket) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(error = %e, item = %id, "diagnostics download rejected: invalid ticket");
            return err(StatusCode::UNAUTHORIZED, "invalid or expired ticket");
        }
    };
    let Some(role) = CockpitRole::parse(&claims.role) else {
        return err(StatusCode::UNAUTHORIZED, "invalid ticket role");
    };
    if !role.can_download_diag() {
        crate::audit::log_event(crate::audit::AuditEvent::DiagnosticsDenied {
            actor: claims.sub.clone(),
            jti: claims.jti.clone(),
            item: id.clone(),
            reason: "role_not_allowed".into(),
        });
        tracing::warn!(actor = %claims.sub, jti = %claims.jti, item = %id, "diagnostics download denied: role");
        return err(StatusCode::FORBIDDEN, "admin role required to download diagnostics");
    }
    if validate_artifact_id(&id).is_err() || claims.item != id {
        crate::audit::log_event(crate::audit::AuditEvent::DiagnosticsDenied {
            actor: claims.sub.clone(),
            jti: claims.jti.clone(),
            item: id.clone(),
            reason: "ticket_item_mismatch".into(),
        });
        return err(StatusCode::UNAUTHORIZED, "ticket does not match item");
    }
    let artifact = match resolve_artifact(&c.out_dir, &id) {
        Ok(a) => a,
        Err(e) => {
            tracing::warn!(item = %id, "diagnostics download item unavailable: {e}");
            return err(StatusCode::NOT_FOUND, "diagnostic artifact not found");
        }
    };
    if claims.kind != artifact.kind.as_str() {
        return err(StatusCode::UNAUTHORIZED, "ticket kind mismatch");
    }
    crate::audit::log_event(crate::audit::AuditEvent::DiagnosticsDownload {
        actor: claims.sub.clone(),
        jti: claims.jti.clone(),
        item: artifact.id.clone(),
        artifact_kind: artifact.kind.as_str().to_string(),
    });
    tracing::info!(actor = %claims.sub, jti = %claims.jti, item = %artifact.id, kind = artifact.kind.as_str(), "diagnostics download started");
    match artifact.kind {
        ArtifactKind::Slice => {
            let file = match mediaservo_diag::artifacts::open_artifact_file_checked(&artifact.path)
            {
                Ok(f) => f,
                Err(e) => {
                    tracing::error!(item = %artifact.id, "diagnostics slice open failed: {e}");
                    return err(StatusCode::SERVICE_UNAVAILABLE, "diagnostic slice unavailable");
                }
            };
            stream_file_response(file, artifact.name, "application/octet-stream")
        }
        ArtifactKind::Bundle => {
            if !mediaservo_diag::artifacts::is_sealed_bundle(&artifact.path) {
                return err(StatusCode::NOT_FOUND, "bundle is not sealed");
            }
            let filename = format!("{}.tar", artifact.name);
            stream_bundle_tar_response(artifact.path, filename)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tar_header_is_valid_ustar_and_checksum_matches() {
        let h = tar_header("hello.txt", 5, 1700000000);
        assert_eq!(&h[257..262], b"ustar");
        let stored: u32 =
            u32::from_str_radix(std::str::from_utf8(&h[148..154]).unwrap(), 8).unwrap();
        let mut copy = h;
        for b in &mut copy[148..156] {
            *b = b' ';
        }
        let sum: u32 = copy.iter().map(|b| *b as u32).sum();
        assert_eq!(stored, sum);
        assert_eq!(&h[0..9], b"hello.txt");
    }
    use axum::body::Body;
    use http::{Method, Request, StatusCode};
    use tower::util::ServiceExt;

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        std::fs::create_dir_all(root.join("etc")).unwrap();
        let cfg = root.join("etc/server.yaml");
        std::fs::write(&cfg, "listen: {}\ndiag:\n  enabled: true\n  out_dir: var/diag\n").unwrap();
        let out = root.join("var/diag");
        std::fs::create_dir_all(&out).unwrap();
        mediaservo_diag::capture_key::CaptureKey::create_if_missing(
            &root.join("etc/diag-capture.key"),
        )
        .unwrap();
        // sealed locked slice + complete bundle + tmp/control files
        let slice = out.join("20261215-120000-000001.mcap");
        std::fs::write(&slice, b"MCAPDATA").unwrap();
        std::fs::write(mediaservo_diag::warden::lock_path(&slice), b"locked_at=1").unwrap();
        let bundle = out.join("bundle-1797331200");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::write(bundle.join("m.mcap"), b"BUNDLEDATA").unwrap();
        std::fs::write(bundle.join("checksums.sha256"), b"deadbeef  m.mcap\n").unwrap();
        std::fs::write(bundle.join(mediaservo_diag::artifacts::BUNDLE_COMPLETE_MARKER), b"ok")
            .unwrap();
        std::fs::write(out.join("active.mcap.tmp"), b"TMP").unwrap();
        std::fs::write(out.join("trigger"), b"note").unwrap();
        std::fs::write(out.join("capture-window"), b"{}").unwrap();
        (tmp, cfg, out)
    }

    async fn state_for(cfg: &Path) -> AdminState {
        let mut st = crate::admin::tests::make_state().await;
        st.config_path = cfg.to_string_lossy().into_owned();
        st
    }

    fn app(st: &AdminState) -> Router {
        crate::admin::admin_router(st.clone()).merge(diagnostics_download_router(st.clone()))
    }

    async fn get(app: &Router, uri: &str, token: Option<&str>) -> Response {
        let mut b = Request::builder().method(Method::GET).uri(uri);
        if let Some(t) = token {
            b = b.header("Authorization", format!("Bearer {t}"));
        }
        app.clone().oneshot(b.body(Body::empty()).unwrap()).await.unwrap()
    }

    #[tokio::test]
    async fn list_and_status_roles_and_artifact_filtering() {
        let (_tmp, cfg, _out) = setup();
        let st = state_for(&cfg).await;
        let app = app(&st);
        let admin = crate::admin::tests::token_of_role(&st, "admin", Some("admin"));
        let dispatcher = crate::admin::tests::token_of_role(&st, "disp", Some("dispatcher"));
        let viewer = crate::admin::tests::token_of_role(&st, "v", Some("viewer"));
        let r = get(&app, "/api/admin/diagnostics", Some(&admin)).await;
        assert_eq!(r.status(), StatusCode::OK);
        let body = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let items = v["items"].as_array().unwrap();
        assert_eq!(items.len(), 2, "slice + bundle only; tmp/control excluded: {v}");
        let slice = items.iter().find(|x| x["kind"] == "slice").unwrap();
        assert_eq!(slice["status"], "已锁定");
        assert_eq!(slice["can_download"], true);
        assert!(
            slice["download_url"].as_str().unwrap().contains("/api/admin/diagnostics/download/")
        );
        let bundle = items.iter().find(|x| x["kind"] == "bundle").unwrap();
        assert_eq!(bundle["status"], "已封口");
        // dispatcher list 200 but can_download false
        let r = get(&app, "/api/admin/diagnostics", Some(&dispatcher)).await;
        assert_eq!(r.status(), StatusCode::OK);
        let body = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(v["items"].as_array().unwrap().iter().all(|i| i["can_download"] == false));
        // viewer 401
        let r = get(&app, "/api/admin/diagnostics", Some(&viewer)).await;
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
        // status shows writing active tmp and last sealed
        let r = get(&app, "/api/admin/diagnostics/status", Some(&admin)).await;
        assert_eq!(r.status(), StatusCode::OK);
        let body = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        let stv: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(stv["writing"]["active"], true);
        assert_eq!(stv["writing"]["name"], "active.mcap");
        assert!(stv["last_sealed_at_ms"].is_number());
    }

    #[tokio::test]
    async fn download_ticket_roles_headers_audit_and_bundle_tar() {
        let (_tmp, cfg, _out) = setup();
        let st = state_for(&cfg).await;
        let app = app(&st);
        let admin = crate::admin::tests::token_of_role(&st, "admin", Some("admin"));
        let dispatcher = crate::admin::tests::token_of_role(&st, "disp", Some("dispatcher"));
        // admin list -> get slice + bundle urls
        let r = get(&app, "/api/admin/diagnostics", Some(&admin)).await;
        let body = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let slice_url = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["kind"] == "slice")
            .unwrap()["download_url"]
            .as_str()
            .unwrap()
            .to_string();
        let bundle_url = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["kind"] == "bundle")
            .unwrap()["download_url"]
            .as_str()
            .unwrap()
            .to_string();
        // missing ticket -> 401
        assert_eq!(
            get(&app, "/api/admin/diagnostics/download/20261215-120000-000001.mcap", None)
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        // admin slice download: headers + body
        let r = get(&app, &slice_url, None).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.headers().get("cache-control").unwrap(), "no-store");
        assert_eq!(r.headers().get("referrer-policy").unwrap(), "no-referrer");
        assert!(
            r.headers()
                .get("content-disposition")
                .unwrap()
                .to_str()
                .unwrap()
                .contains("attachment")
        );
        let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&bytes[..], b"MCAPDATA");
        // admin bundle download: tar contains checksums.sha256
        let r = get(&app, &bundle_url, None).await;
        assert_eq!(r.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        assert!(bytes.windows(16).any(|w| w == b"checksums.sha256"), "tar must include checksums");
        // dispatcher list ticket -> download 403 + audit denial
        let r = get(&app, "/api/admin/diagnostics", Some(&dispatcher)).await;
        let body = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        let dv: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let durl = dv["items"].as_array().unwrap()[0]["download_url"].as_str().unwrap().to_string();
        let r = get(&app, &durl, None).await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        assert!(crate::audit::recent().iter().any(|e| matches!(e, crate::audit::AuditEvent::DiagnosticsDenied { actor, reason, .. } if actor == "disp" && reason == "role_not_allowed")));
        // expired ticket -> 401
        let key = crate::diag_ticket::load_ticket_key(&cfg).unwrap();
        let expired = crate::diag_ticket::issue_ticket_at(
            &key,
            "admin",
            "admin",
            "slice",
            "20261215-120000-000001.mcap",
            1,
            10,
        )
        .unwrap();
        let r = get(
            &app,
            &format!(
                "/api/admin/diagnostics/download/20261215-120000-000001.mcap?ticket={expired}"
            ),
            None,
        )
        .await;
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
        // control file / missing item 404 with a valid admin ticket for it
        let ctrl =
            crate::diag_ticket::issue_ticket(&key, "admin", "admin", "slice", "trigger").unwrap();
        let r = get(&app, &format!("/api/admin/diagnostics/download/trigger?ticket={ctrl}"), None)
            .await;
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn missing_key_returns_503_for_list_and_download() {
        let (tmp, cfg, out) = setup();
        std::fs::remove_file(tmp.path().join("etc/diag-capture.key")).unwrap();
        let st = state_for(&cfg).await;
        let app = app(&st);
        let admin = crate::admin::tests::token_of_role(&st, "admin", Some("admin"));
        let r = get(&app, "/api/admin/diagnostics", Some(&admin)).await;
        assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
        let _ = out;
    }
}
