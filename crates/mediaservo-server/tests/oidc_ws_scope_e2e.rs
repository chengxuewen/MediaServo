//! P4: WS OIDC session scope trimming integration.
//!
//! A live OIDC-mapped session record (role=viewer, vehicles=[v1]) must reach the
//! WebSocket layer with exactly those claims: the ticket and same-origin cookie
//! auth paths both read role/vehicles from the session record, so a v2 room and
//! the Remote control slot are denied (4031), while v1 consumer join succeeds.

use futures_util::{SinkExt, StreamExt};
use mediaservo_common::protocol::PeerRole;
use mediaservo_server::session::{
    AuthRuntime, SessionRecord, TYP_SESSION, build_session_cookie, issue_session_token, now_secs,
    session_cookie_name,
};
use mediaservo_server::signaling::{SignalingServer, signaling_router};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

type WsStream =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn spawn_server(auth: Arc<AuthRuntime>) -> String {
    #[cfg(feature = "sfu-mediasoup")]
    let mut server = {
        let sfu = Arc::new(
            mediaservo_server::sfu::SfuManager::new_with_port(
                mediaservo_server::sfu::random_udp_port(),
            )
            .await
            .unwrap(),
        );
        SignalingServer::new(sfu, 65536, None)
    };
    #[cfg(not(feature = "sfu-mediasoup"))]
    let mut server = SignalingServer::new(65536, None);
    server.auth = Some(auth);
    server.ws_join_wait_secs = 10;
    server.set_room_owner_for_test("room-v1", "v1");
    server.set_room_owner_for_test("room-v2", "v2");
    let app = signaling_router(server);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("ws://{addr}/ws")
}

async fn connect_ticket(url: &str, ticket: &str) -> WsStream {
    tokio_tungstenite::connect_async(format!("{url}?ticket={ticket}")).await.unwrap().0
}

async fn connect_cookie(url: &str, cookie: &str) -> WsStream {
    let mut req =
        tokio_tungstenite::tungstenite::client::IntoClientRequest::into_client_request(url)
            .unwrap();
    req.headers_mut().insert("cookie", cookie.parse().unwrap());
    tokio_tungstenite::connect_async(req).await.unwrap().0
}

/// Send room_join and return the first terminal frame (room_joined or error).
async fn join(ws: &mut WsStream, room: &str, role: PeerRole) -> serde_json::Value {
    let role = serde_json::to_string(&role).unwrap();
    ws.send(Message::Text(format!(
        r#"{{"type":"room_join","room_id":"{room}","peer_role":{role},"protocol":4}}"#
    )))
    .await
    .unwrap();
    loop {
        match ws.next().await.unwrap().unwrap() {
            Message::Text(t) if t.contains("room_joined") || t.contains("\"code\":4031") => {
                return serde_json::from_str(&t).unwrap();
            }
            Message::Ping(p) => {
                let _ = ws.send(Message::Pong(p)).await;
            }
            _ => continue,
        }
    }
}

fn oidc_viewer_session(auth: &AuthRuntime) -> (String, String) {
    let now = now_secs();
    let (claims, token) = issue_session_token(
        &auth.keys,
        "oidc-viewer",
        "viewer",
        Some(vec!["v1".into()]),
        None,
        TYP_SESSION,
        900,
    )
    .unwrap();
    let jti = claims.jti.clone().unwrap();
    auth.sessions
        .insert_session(SessionRecord {
            jti: jti.clone(),
            sub: "oidc-viewer".into(),
            role: "viewer".into(),
            vehicles: Some(vec!["v1".into()]),
            auth_version: None,
            csrf: "test-csrf".into(),
            exp: claims.exp as u64,
            created_at: now,
            typ: TYP_SESSION.into(),
            peers: vec![],
            oidc_sid: Some("sid-1".into()),
            oidc_iss: Some("https://idp.example/realms/test".into()),
        })
        .unwrap();
    let set_cookie = build_session_cookie(session_cookie_name(false), &token, false, 900);
    let cookie = set_cookie.split(';').next().unwrap().to_string();
    (jti, cookie)
}

#[tokio::test]
async fn oidc_session_scope_trims_ws_ticket_and_cookie() {
    let auth = Arc::new(AuthRuntime::for_test(Some("test-secret-min-32-bytes!!!")));
    let (jti, cookie) = oidc_viewer_session(&auth);
    let url = spawn_server(auth.clone()).await;

    // Ticket auth: allowed vehicle room succeeds.
    let ticket = auth.sessions.issue_ws_ticket(&jti).unwrap();
    let mut ws = connect_ticket(&url, &ticket).await;
    let joined = join(&mut ws, "room-v1", PeerRole::Consumer).await;
    assert_eq!(joined["type"], "room_joined", "v1 room must be allowed: {joined}");
    drop(ws);

    // Ticket auth: v2 room is denied from the session record vehicles=[v1].
    let ticket = auth.sessions.issue_ws_ticket(&jti).unwrap();
    let mut ws = connect_ticket(&url, &ticket).await;
    let denied = join(&mut ws, "room-v2", PeerRole::Consumer).await;
    assert_eq!(denied["code"], 4031, "v2 room must be denied: {denied}");
    let msg = denied["message"].as_str().unwrap_or_default();
    assert!(msg.contains("no access to vehicle v2"), "scope denial expected: {msg}");
    drop(ws);

    // Ticket auth: viewer role has no control capability -> Remote slot denied.
    let ticket = auth.sessions.issue_ws_ticket(&jti).unwrap();
    let mut ws = connect_ticket(&url, &ticket).await;
    let denied = join(&mut ws, "room-v1", PeerRole::Remote).await;
    assert_eq!(denied["code"], 4031, "viewer Remote join must be denied: {denied}");
    let msg = denied["message"].as_str().unwrap_or_default();
    assert!(msg.contains("role lacks control capability"), "role denial expected: {msg}");
    drop(ws);

    // Same-origin cookie auth path: same session scope trimming applies.
    let mut ws = connect_cookie(&url, &cookie).await;
    let denied = join(&mut ws, "room-v2", PeerRole::Consumer).await;
    assert_eq!(denied["code"], 4031, "cookie v2 room must be denied: {denied}");
    let msg = denied["message"].as_str().unwrap_or_default();
    assert!(msg.contains("no access to vehicle v2"), "cookie scope denial expected: {msg}");
}
