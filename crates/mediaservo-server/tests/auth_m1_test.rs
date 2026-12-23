//! M1 auth-hardening integration tests: cookie/CSRF/session/logout/WS ticket,
//! API-key revocation, password policy, last-admin protection, legacy query rejection.

use axum::body::Body;
use http::{Method, Request, StatusCode};
use mediaservo_server::accounts::AccountRegistry;
use mediaservo_server::admin::{AdminState, admin_router, login_router};
use mediaservo_server::signaling::SignalingServer;
use std::sync::Arc;
use tokio::sync::broadcast;
use tower::util::ServiceExt;

fn tmp(name: &str) -> String {
    format!("/tmp/ms-m1-{name}-{}.yaml", uuid::Uuid::new_v4())
}

async fn make_state() -> AdminState {
    let dir = tempfile::tempdir().unwrap();
    let accounts_path = dir.path().join("accounts.yaml").to_string_lossy().into_owned();
    let devices_path = tmp("devices");
    let accounts = Arc::new(AccountRegistry::empty());
    accounts
        .create_account("root", "long-enough-password", "admin", &[])
        .unwrap();
    accounts.save(&accounts_path).unwrap();
    #[cfg(feature = "sfu-mediasoup")]
    let signaling = {
        let sfu = Arc::new(
            mediaservo_server::sfu::SfuManager::new_with_port(
                mediaservo_server::sfu::random_udp_port(),
            )
            .await
            .unwrap(),
        );
        let mut s = SignalingServer::new(sfu.clone(), 65536, None);
        s.auth = Some(Arc::new(mediaservo_server::session::AuthRuntime::for_test(Some(
            "m1-test-secret-32-bytes-minimum!",
        ))));
        (s, Some(sfu))
    };
    #[cfg(not(feature = "sfu-mediasoup"))]
    let signaling = {
        let mut s = SignalingServer::new(65536, None);
        s.auth = Some(Arc::new(mediaservo_server::session::AuthRuntime::for_test(Some(
            "m1-test-secret-32-bytes-minimum!",
        ))));
        (s, None::<()>)
    };
    let (signaling, sfu) = signaling;
    let (event_tx, _) = broadcast::channel(256);
    AdminState {
        signaling,
        event_tx,
        admin_jwt_secret: Some("m1-test-secret-32-bytes-minimum!".into()),
        listen_host: "127.0.0.1".into(),
        listen_port: 9800,
        rate_limit: 100,
        room_capacity: 10,
        consumer_limit_per_stream: 50,
        accounts,
        accounts_path,
        room_config: Arc::new(mediaservo_server::room_config::RoomConfigStore::empty_with_path(tmp(
            "rooms",
        ))),
        turn_secret: String::new(),
        turn_uris: String::new(),
        turn_ttl_secs: 3600,
        config_path: tmp("config"),
        device_registry: Arc::new(mediaservo_server::devices::DeviceRegistry::empty()),
        devices_path,
        api_registry: Arc::new(mediaservo_server::apikeys::ApiKeyRegistry::empty()),
        api_keys_path: tmp("apikeys"),
        api_token_ttl_secs: 3600,
        auth: Arc::new(mediaservo_server::session::AuthRuntime::for_test(Some(
            "m1-test-secret-32-bytes-minimum!",
        ))),
        #[cfg(feature = "sfu-mediasoup")]
        sfu_manager: sfu.unwrap(),
    }
}

async fn json_body(res: axum::response::Response) -> serde_json::Value {
    let b = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
    serde_json::from_slice(&b).unwrap_or_default()
}

fn cookie_token(resp: &axum::response::Response, name: &str) -> String {
    resp.headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|c| {
            c.split(';')
                .next()
                .and_then(|kv| kv.strip_prefix(&format!("{name}=")))
                .map(str::to_string)
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn browser_cookie_csrf_logout_and_query_token_rejected() {
    let state = make_state().await;
    let login_app = login_router(state.clone());
    let admin_app = admin_router(state.clone());

    // Browser login: cookie only, no body token, no-store, strict cookie flags.
    let resp = login_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"username":"root","password":"long-enough-password"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp.headers().get("cache-control").is_some_and(|v| v.to_str().unwrap().contains("no-store")));
    let set_cookie = resp.headers().get("set-cookie").unwrap().to_str().unwrap().to_string();
    assert!(set_cookie.contains("ms_session_dev="));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Strict"));
    assert!(set_cookie.contains("Path=/"));
    let body = json_body(resp).await;
    assert!(body.get("token").is_none(), "browser login must not return a body token");
    let cookie_val = cookie_token(
        &axum::response::Response::builder().body(Body::empty()).unwrap(),
        "ms_session_dev",
    );
    let _ = cookie_val;
    let jwt = set_cookie
        .split(';')
        .next()
        .unwrap()
        .strip_prefix("ms_session_dev=")
        .unwrap();

    // Session endpoint returns CSRF token.
    let resp = login_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/auth/session")
                .header("cookie", format!("ms_session_dev={jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let sess = json_body(resp).await;
    let csrf = sess["csrf_token"].as_str().unwrap().to_string();
    assert_eq!(sess["username"], "root");
    assert!(!csrf.is_empty());

    // Cookie mutation without CSRF -> 403.
    let payload = r#"{"username":"newuser","password":"long-enough-password","role":"viewer","vehicles":[]}"#;
    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/accounts")
                .header("cookie", format!("ms_session_dev={jwt}"))
                .header("content-type", "application/json")
                .body(Body::from(payload))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // With CSRF but missing Origin/Fetch-Metadata -> 403.
    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/accounts")
                .header("cookie", format!("ms_session_dev={jwt}"))
                .header("x-csrf-token", &csrf)
                .header("content-type", "application/json")
                .body(Body::from(payload))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // With CSRF + same-origin Origin + Host -> succeeds.
    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/accounts")
                .header("host", "localhost:9800")
                .header("origin", "http://localhost:9800")
                .header("cookie", format!("ms_session_dev={jwt}"))
                .header("x-csrf-token", &csrf)
                .header("content-type", "application/json")
                .body(Body::from(payload))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // WS ticket requires CSRF and is issued per session; one-time use is covered by session unit test.
    let resp = login_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/ws-ticket")
                .header("host", "localhost:9800")
                .header("origin", "http://localhost:9800")
                .header("cookie", format!("ms_session_dev={jwt}"))
                .header("x-csrf-token", &csrf)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ticket = json_body(resp).await;
    assert!(!ticket["ticket"].as_str().unwrap_or("").is_empty());

    // Legacy ?token= query is rejected by default.
    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/admin/accounts?token={jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // Logout invalidates session; old cookie is rejected afterwards.
    let resp = login_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/logout")
                .header("host", "localhost:9800")
                .header("origin", "http://localhost:9800")
                .header("cookie", format!("ms_session_dev={jwt}"))
                .header("x-csrf-token", &csrf)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = login_app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/auth/session")
                .header("cookie", format!("ms_session_dev={jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn sdk_login_apikey_exchange_and_immediate_revoke() {
    let state = make_state().await;
    let login_app = login_router(state.clone());
    let admin_app = admin_router(state.clone());

    // SDK login returns Bearer token (typ=sdk) with no cookie.
    let resp = login_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"username":"root","password":"long-enough-password","client":"sdk"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp.headers().get("set-cookie").is_none());
    let body = json_body(resp).await;
    let admin_token = body["token"].as_str().unwrap().to_string();

    // Create an admin API key; secret is >= 256-bit CSPRNG material.
    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/apikeys")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"key_id":"m1key","role":"admin","vehicles":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let key = json_body(resp).await;
    let secret = key["secret"].as_str().unwrap().to_string();
    assert!(secret.len() >= 40, "256-bit base64url secret expected");

    // Exchange -> SDK token works on admin API.
    let resp = login_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/exchange")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&serde_json::json!({"key_id":"m1key","secret":secret}))
                        .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ex = json_body(resp).await;
    let sdk_token = ex["token"].as_str().unwrap().to_string();

    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/admin/accounts")
                .header("authorization", format!("Bearer {sdk_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Revoke key -> previously issued token is immediately rejected.
    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/admin/apikeys/m1key")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = admin_app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/admin/accounts")
                .header("authorization", format!("Bearer {sdk_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn password_policy_and_last_admin_api_protection() {
    let state = make_state().await;
    let login_app = login_router(state.clone());
    let admin_app = admin_router(state.clone());

    let resp = login_app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"username":"root","password":"long-enough-password","client":"sdk"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let body = json_body(resp).await;
    let token = body["token"].as_str().unwrap().to_string();

    // Weak password rejected by API (400).
    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/accounts")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"username":"weak","password":"short","role":"viewer","vehicles":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // Last admin demotion/deletion rejected (409).
    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/admin/accounts/root")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"role":"viewer"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let resp = admin_app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/admin/accounts/root")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn m6_sessions_endpoints_and_self_role_change_rejection() {
    let state = make_state().await;
    let login_app = login_router(state.clone());
    let admin_app = admin_router(state.clone());

    // SDK login for root (Bearer) to call admin APIs.
    let resp = login_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"username":"root","password":"long-enough-password","client":"sdk"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let root_token = json_body(resp).await["token"].as_str().unwrap().to_string();

    // Create a second admin; self role change is still rejected.
    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/accounts")
                .header("authorization", format!("Bearer {root_token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"username":"second","password":"long-enough-password","role":"admin","vehicles":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/admin/accounts/root")
                .header("authorization", format!("Bearer {root_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"role":"viewer"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "self role change must be rejected");

    // Create alice, log her in (SDK bearer => a real local session record), list sessions, revoke one.
    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/accounts")
                .header("authorization", format!("Bearer {root_token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"username":"alice","password":"long-enough-password","role":"viewer","vehicles":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let resp = login_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"username":"alice","password":"long-enough-password","client":"sdk"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let alice_token = json_body(resp).await["token"].as_str().unwrap().to_string();

    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/admin/accounts/alice/sessions")
                .header("authorization", format!("Bearer {root_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let list = json_body(resp).await;
    assert_eq!(list["count"], 1, "{list}");
    let jti = list["sessions"][0]["jti"].as_str().unwrap().to_string();

    let resp = admin_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/admin/accounts/alice/sessions/{jti}"))
                .header("authorization", format!("Bearer {root_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Revoked session token no longer authenticates.
    let resp = login_app
        .oneshot(
            Request::builder()
                .uri("/api/auth/session")
                .header("authorization", format!("Bearer {alice_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // Unknown account sessions list -> 404.
    let resp = admin_app
        .oneshot(
            Request::builder()
                .uri("/api/admin/accounts/nobody/sessions")
                .header("authorization", format!("Bearer {root_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn m6_health_exposes_version() {
    let state = make_state().await;
    let app = mediaservo_server::monitor::monitor_router(state.signaling.clone());
    let resp = app
        .oneshot(Request::builder().uri("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    let v = body["version"].as_str().unwrap_or("");
    assert!(!v.is_empty(), "health must expose version: {body}");
}

