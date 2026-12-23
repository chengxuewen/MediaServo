//! HTTP security headers + CORS/Origin policy (M1; F18/MA10).

use axum::body::Body;
use axum::http::{HeaderValue, Method, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' ws: wss:; frame-ancestors 'none'; base-uri 'self'; form-action 'self'";

pub async fn security_middleware(
    req: Request<Body>,
    next: axum::middleware::Next,
) -> Response {
    let origin = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()).map(str::to_string);
    // Resolve allowed origins from the request extensions-free global config is not available here;
    // the middleware is mounted with an explicit allowlist layer below.
    let res = next.run(req).await;
    let mut res = res;
    let h = res.headers_mut();
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(
        header::STRICT_TRANSPORT_SECURITY,
        HeaderValue::from_static("max-age=31536000; includeSubDomains"),
    );
    let _ = origin;
    res
}

/// CORS middleware with an exact allowlist (never `*` with credentials).
pub async fn cors_middleware(
    allowed: Vec<String>,
    req: Request<Body>,
    next: axum::middleware::Next,
) -> Response {
    let origin = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()).map(str::to_string);
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if let Some(o) = &origin {
        let same_origin = o
            .strip_prefix("https://")
            .or_else(|| o.strip_prefix("http://"))
            .is_some_and(|oh| oh == host);
        if !same_origin && !allowed.iter().any(|a| a == o) {
            return (StatusCode::FORBIDDEN, "origin not allowed").into_response();
        }
    }
    let is_preflight = req.method() == Method::OPTIONS;
    if is_preflight {
        let mut res = StatusCode::NO_CONTENT.into_response();
        if let Some(o) = &origin {
            if let Ok(v) = HeaderValue::from_str(o) {
                res.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
            }
            res.headers_mut().insert(
                header::ACCESS_CONTROL_ALLOW_CREDENTIALS,
                HeaderValue::from_static("true"),
            );
            res.headers_mut().insert(
                header::ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("GET, POST, PUT, PATCH, DELETE, OPTIONS"),
            );
            res.headers_mut().insert(
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("authorization, content-type, x-csrf-token"),
            );
            res.headers_mut().insert(header::VARY, HeaderValue::from_static("Origin"));
        }
        return res;
    }
    let mut res = next.run(req).await;
    if let Some(o) = &origin {
        if let Ok(v) = HeaderValue::from_str(o) {
            res.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
        }
        res.headers_mut().insert(
            header::ACCESS_CONTROL_ALLOW_CREDENTIALS,
            HeaderValue::from_static("true"),
        );
        res.headers_mut().insert(header::VARY, HeaderValue::from_static("Origin"));
    }
    res
}

/// Production plain-HTTP refusal: loopback/dev is allowed; non-loopback requires TLS or explicit opt-in.
pub fn enforce_transport_policy(
    host: &str,
    tls_enabled: bool,
    allow_insecure_http: bool,
) -> Result<(), String> {
    let loopback = matches!(host, "127.0.0.1" | "::1" | "localhost");
    if tls_enabled || loopback || allow_insecure_http {
        return Ok(());
    }
    if std::env::var("MEDIASERVO_ALLOW_INSECURE_HTTP").as_deref() == Ok("1") {
        tracing::warn!(
            "plain HTTP on non-loopback {host} explicitly allowed via MEDIASERVO_ALLOW_INSECURE_HTTP"
        );
        return Ok(());
    }
    Err(format!(
        "refusing plain HTTP on non-loopback listen host {host}: configure TLS or explicitly set auth.allow_insecure_http / MEDIASERVO_ALLOW_INSECURE_HTTP=1 in dev"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cors_allows_same_origin_and_rejects_cross_origin() {
        use axum::body::Body;
        use axum::http::Request;
        use axum::routing::get;
        use tower::ServiceExt;
        let app = || {
            axum::Router::new()
                .route("/", get(|| async { "ok" }))
                .layer(axum::middleware::from_fn(|req, next| cors_middleware(Vec::new(), req, next)))
        };
        let same = app()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header("host", "localhost:5173")
                    .header("origin", "http://localhost:5173")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(same.status(), StatusCode::OK);
        let cross = app()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header("host", "localhost:5173")
                    .header("origin", "https://evil.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cross.status(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn transport_policy_allows_loopback_and_tls_but_rejects_public_plain() {
        assert!(enforce_transport_policy("127.0.0.1", false, false).is_ok());
        assert!(enforce_transport_policy("0.0.0.0", true, false).is_ok());
        assert!(enforce_transport_policy("0.0.0.0", false, true).is_ok());
        assert!(enforce_transport_policy("0.0.0.0", false, false).is_err());
    }
}
