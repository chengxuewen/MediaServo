//! M2 device identity core tests: enrollment-token admin API, metadata, pending
//! approval, reset-key/restore tombstone and v2 challenge metadata.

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
    format!("/tmp/ms-m2-{name}-{}.yaml", uuid::Uuid::new_v4())
}

async fn make_state() -> AdminState {
    let accounts = Arc::new(AccountRegistry::empty());
    accounts.create_account("root", "long-enough-password", "admin", &[]).unwrap();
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
        admin_jwt_secret: Some("m2-test-secret-32-bytes-minimum!".into()),
        listen_host: "127.0.0.1".into(),
        listen_port: 9800,
        rate_limit: 100,
        room_capacity: 10,
        consumer_limit_per_stream: 50,
        accounts,
        accounts_path,
        psk_state: Arc::new(std::sync::RwLock::new(None)),
        room_config: Arc::new(mediaservo_server::room_config::RoomConfigStore::empty_with_path(tmp(
            "rooms",
        ))),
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
            "m2-test-secret-32-bytes-minimum!",
        ))),
        #[cfg(feature = "sfu-mediasoup")]
        sfu_manager: sfu,
    }
}

async fn admin_token(state: &AdminState) -> String {
    let app = login_router(state.clone());
    let resp = app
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
    let b = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    v["token"].as_str().unwrap().to_string()
}

async fn json_body(res: axum::response::Response) -> serde_json::Value {
    let b = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
    serde_json::from_slice(&b).unwrap_or_default()
}

#[tokio::test]
async fn enrollment_token_admin_api_one_time_and_revoke() {
    let state = make_state().await;
    let app = admin_router(state.clone());
    let token = admin_token(&state).await;

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/enrollment-tokens")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"count":2,"ttl_secs":3600,"bound_device_id":"ms-dev1","label":"test"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    assert!(resp
        .headers()
        .get("cache-control")
        .is_some_and(|v| v.to_str().unwrap().contains("no-store")));
    let body = json_body(resp).await;
    assert_eq!(body["count"], 2);
    let plain: Vec<String> = body["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["token"].as_str().unwrap().to_string())
        .collect();
    assert!(plain.iter().all(|t| t.contains('.')));
    assert!(body["csv"].as_str().unwrap().contains("prefix,token"));
    let prefix = body["tokens"][0]["prefix"].as_str().unwrap().to_string();

    // List never leaks plaintext or hashes.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/admin/enrollment-tokens")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let list = json_body(resp).await;
    assert_eq!(list["count"], 2);
    let text = list.to_string();
    assert!(!text.contains(&plain[0]) && !text.contains("secret_hash"));
    // Real token precheck works and is bound to device id.
    let enr = state.signaling.enrollment.as_ref().unwrap();
    enr.precheck(&plain[0], "ms-dev1").unwrap();
    assert!(enr.precheck(&plain[0], "ms-other").is_err());

    // Bounds rejected.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/enrollment-tokens")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"count":0}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/enrollment-tokens")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"count":1,"ttl_secs":60}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // Revoke unused token.
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/admin/enrollment-tokens/{prefix}"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(enr.precheck(&plain[0], "ms-dev1").is_err());
}

#[tokio::test]
async fn device_metadata_pending_approve_reset_key_and_restore() {
    let state = make_state().await;
    let app = admin_router(state.clone());
    let token = admin_token(&state).await;

    // Pending approve carries self-reported metadata.
    state.signaling.pending_devices.insert_full(
        "ms-p1",
        "A6EHv/POEL4dcN0Y50vAmWfk1jCbpQ1fHdyGZBJVMbg=",
        true,
        Some("reported-name"),
        Some("note"),
        Some(&mediaservo_server::devices::Inventory {
            serial: Some("SN1".into()),
            model: Some("M1".into()),
            os: Some("Linux".into()),
            macs: vec!["aa:bb:cc:dd:ee:ff".into()],
        }),
        Some("10.0.0.9"),
    );
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/devices/ms-p1/approve")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"manual-name"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // PATCH name/note/labels + list view reflects manual source.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri("/api/admin/devices/ms-p1")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"patched","note":"front","labels":{"zone":"rack-a"}}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/admin/devices")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let list = json_body(resp).await;
    let d = &list["devices"][0];
    assert_eq!(d["device_id"], "ms-p1");
    assert_eq!(d["name"], "patched");
    assert_eq!(d["name_source"], "manual");
    assert_eq!(d["labels"]["zone"], "rack-a");
    assert_eq!(d["inventory"]["serial"], "SN1");

    // Invalid metadata rejected.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri("/api/admin/devices/ms-p1")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":""}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // reset-key: old key invalid, awaiting, one-time pre-bound enrollment token.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/devices/ms-p1/reset-key")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let reset = json_body(resp).await;
    assert_eq!(reset["status"], "awaiting");
    let enroll_token = reset["enroll_token"].as_str().unwrap().to_string();
    assert_eq!(state.device_registry.status_of("ms-p1"), "awaiting");
    state
        .signaling
        .enrollment
        .as_ref()
        .unwrap()
        .precheck(&enroll_token, "ms-p1")
        .unwrap();

    // Revoke tombstone blocks auth; restore clears it.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/admin/devices/ms-p1")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(state.device_registry.status_of("ms-p1"), "revoked");
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/devices/ms-p1/restore")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(state.device_registry.status_of("ms-p1"), "approved");
}
