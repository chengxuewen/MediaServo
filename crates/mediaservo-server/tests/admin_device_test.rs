//! M3 device admin routes: auth/role gates, legacy shared-secret route retirement (410),
//! reset-key alias and unknown-id handling. Core device lifecycle lives in device_m2_test.

use axum::body::Body;
use http::{Method, Request, StatusCode};
use mediaservo_server::accounts::AccountRegistry;
use mediaservo_server::admin::{AdminState, admin_router, login_router};
use mediaservo_server::enrollment::EnrollmentRegistry;
use mediaservo_server::signaling::SignalingServer;
use std::sync::Arc;
use tokio::sync::broadcast;
use tower::util::ServiceExt;

fn tmp(name: &str) -> String {
    format!("/tmp/ms-m3-admin-dev-{name}-{}.yaml", uuid::Uuid::new_v4())
}

async fn make_state() -> AdminState {
    let accounts = Arc::new(AccountRegistry::empty());
    accounts.create_account("root", "long-enough-password", "admin", &[]).unwrap();
    accounts.create_account("disp", "long-enough-password", "dispatcher", &[]).unwrap();
    let accounts_path = tmp("accounts");
    accounts.save(&accounts_path).unwrap();
    #[cfg(feature = "sfu-mediasoup")]
    let (mut signaling, sfu) = {
        let sfu = Arc::new(
            mediaservo_server::sfu::SfuManager::new_with_port(
                mediaservo_server::sfu::random_udp_port(),
            )
            .await
            .unwrap(),
        );
        (SignalingServer::new(sfu.clone(), 65536, None), sfu)
    };
    #[cfg(not(feature = "sfu-mediasoup"))]
    let (mut signaling, sfu) = (SignalingServer::new(65536, None), ());
    signaling.enrollment = Some(Arc::new(EnrollmentRegistry::empty()));
    signaling.enrollment_path = Arc::from(tmp("enrollment"));
    let (event_tx, _) = broadcast::channel(256);
    AdminState {
        signaling,
        event_tx,
        admin_jwt_secret: Some("m3-test-secret-32-bytes-minimum!".into()),
        listen_host: "127.0.0.1".into(),
        listen_port: 9800,
        rate_limit: 100,
        room_capacity: 10,
        consumer_limit_per_stream: 50,
        accounts,
        accounts_path,
        room_config: Arc::new(mediaservo_server::room_config::RoomConfigStore::empty_with_path(tmp("rooms"))),
        turn_secret: String::new(),
        turn_uris: String::new(),
        turn_ttl_secs: 3600,
        config_path: tmp("config"),
        device_registry: Arc::new(mediaservo_server::devices::DeviceRegistry::empty()),
        devices_path: tmp("devices"),
        api_registry: Arc::new(mediaservo_server::apikeys::ApiKeyRegistry::empty()),
        api_keys_path: tmp("apikeys"),
        api_token_ttl_secs: 3600,
        auth: Arc::new(mediaservo_server::session::AuthRuntime::for_test(Some(
            "m3-test-secret-32-bytes-minimum!",
        ))),
        #[cfg(feature = "sfu-mediasoup")]
        sfu_manager: sfu,
    }
}

async fn login(state: &AdminState, user: &str) -> String {
    let resp = login_router(state.clone())
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"username":"{user}","password":"long-enough-password","client":"sdk"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    v["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn devices_requires_auth_and_dispatcher_read_only() {
    let state = make_state().await;
    let app = admin_router(state.clone());
    let resp = app.clone().oneshot(Request::builder().uri("/api/admin/devices").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    let disp = login(&state, "disp").await;
    let resp = app.clone().oneshot(
        Request::builder().uri("/api/admin/devices").header("authorization", format!("Bearer {disp}")).body(Body::empty()).unwrap(),
    ).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = app.clone().oneshot(
        Request::builder().method(Method::DELETE).uri("/api/admin/devices/ms-x").header("authorization", format!("Bearer {disp}")).body(Body::empty()).unwrap(),
    ).await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn legacy_register_returns_410_and_reset_secret_is_reset_key_alias() {
    let state = make_state().await;
    let app = admin_router(state.clone());
    let admin = login(&state, "root").await;
    // Legacy shared-secret registration route is retired with migration guidance.
    let resp = app.clone().oneshot(
        Request::builder().method(Method::POST).uri("/api/admin/devices")
            .header("authorization", format!("Bearer {admin}"))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"device_id":"ms-old","secret":"whatever"}"#)).unwrap(),
    ).await.unwrap();
    assert_eq!(resp.status(), StatusCode::GONE);
    let b = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    assert!(v["error"].as_str().unwrap().contains("enrollment-tokens"), "{v}");

    // List empty + revoke unknown 404.
    let resp = app.clone().oneshot(
        Request::builder().uri("/api/admin/devices").header("authorization", format!("Bearer {admin}")).body(Body::empty()).unwrap(),
    ).await.unwrap();
    let b = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(v["count"], 0);
    let resp = app.clone().oneshot(
        Request::builder().method(Method::DELETE).uri("/api/admin/devices/ms-nope")
            .header("authorization", format!("Bearer {admin}")).body(Body::empty()).unwrap(),
    ).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // reset-secret is a deprecated alias of reset-key (awaiting + pre-bound enrollment token).
    state.device_registry.enroll_auto("ms-d1", "A6EHv/POEL4dcN0Y50vAmWfk1jCbpQ1fHdyGZBJVMbg=", None).unwrap();
    let resp = app.clone().oneshot(
        Request::builder().method(Method::POST).uri("/api/admin/devices/ms-d1/reset-secret")
            .header("authorization", format!("Bearer {admin}")).body(Body::empty()).unwrap(),
    ).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let b = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(v["status"], "awaiting");
    assert!(v["enroll_token"].as_str().unwrap().contains('.'));
    assert_eq!(state.device_registry.status_of("ms-d1"), "awaiting");
}
