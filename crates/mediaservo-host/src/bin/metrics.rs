//! Prometheus metrics endpoint — delegates to mediaservo_common::metrics::CoreMetrics.
//!
//! Exposes a `/metrics` endpoint returning Prometheus text format.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use mediaservo_common::metrics::CoreMetrics;
use serde::Serialize;
use std::sync::Arc;
use std::sync::RwLock;

pub type SharedMetrics = Arc<RwLock<CoreMetrics>>;

/// Readiness probe source: returns the three check strings at call time.
/// Injected by the embedding process (X1 ruling: injection interfaces, not
/// env switches). `None` = the process cannot report readiness — `/ready`
/// then answers `ready: false` with `unknown` checks instead of pretending.
pub type ReadySource = Arc<dyn Fn() -> ReadyChecks + Send + Sync>;

#[derive(Serialize)]
struct HealthResponse {
    status: String,
}

#[derive(Serialize)]
struct ReadyResponse {
    ready: bool,
    checks: ReadyChecks,
}

#[derive(Serialize, Clone)]
pub struct ReadyChecks {
    /// Camera pipeline health: "ok" | "degraded" (headless) | "unknown".
    pub camera: String,
    /// Encoder backend health: same scale as camera.
    pub encoder: String,
    /// Signaling connection: "connected" | "unknown".
    pub signaling: String,
}

/// Honest default for processes with no readiness wiring yet: not ready,
/// checks unknown — never a hardcoded "ok" (fixes the /ready-always-true gap).
impl Default for ReadyChecks {
    fn default() -> Self {
        Self { camera: "unknown".into(), encoder: "unknown".into(), signaling: "unknown".into() }
    }
}

/// Compute overall readiness: ready only when every check is ok-ish
/// ("ok"/"connected"/"degraded" pass; "unknown"/"failed" do not).
fn is_ready(checks: &ReadyChecks) -> bool {
    [&checks.camera, &checks.encoder, &checks.signaling]
        .iter()
        .all(|c| c.as_str() == "ok" || c.as_str() == "connected" || c.as_str() == "degraded")
}

/// Create axum router with /health, /ready, and /metrics endpoints.
/// `ready`: injection point for live readiness; `None` = honest not-ready.
pub fn metrics_router(metrics: SharedMetrics, ready: Option<ReadySource>) -> Router {
    let ready = ready.unwrap_or_else(|| Arc::new(ReadyChecks::default));
    Router::new()
        .route("/health", get(|| async { Json(HealthResponse { status: "ok".to_string() }) }))
        .route(
            "/ready",
            get(move || async move {
                let checks = ready();
                Json(ReadyResponse { ready: is_ready(&checks), checks })
            }),
        )
        .route(
            "/metrics",
            get(|State(m): State<SharedMetrics>| async move {
                let m = m.read().expect("metrics lock poisoned");
                m.encode()
            }),
        )
        .with_state(metrics)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checks(camera: &str, encoder: &str, signaling: &str) -> ReadyChecks {
        ReadyChecks { camera: camera.into(), encoder: encoder.into(), signaling: signaling.into() }
    }

    #[test]
    fn is_ready_accepts_only_healthy_states() {
        assert!(is_ready(&checks("ok", "ok", "connected")));
        assert!(is_ready(&checks("degraded", "degraded", "connected")));
        assert!(!is_ready(&checks("unknown", "ok", "connected")));
        assert!(!is_ready(&checks("ok", "ok", "unknown")));
        assert!(!is_ready(&checks("failed", "ok", "connected")));
    }

    #[test]
    fn default_checks_are_honestly_unknown() {
        let d = ReadyChecks::default();
        assert_eq!(
            (d.camera.as_str(), d.encoder.as_str(), d.signaling.as_str()),
            ("unknown", "unknown", "unknown")
        );
        assert!(!is_ready(&d));
    }
}
