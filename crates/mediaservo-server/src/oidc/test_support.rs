//! Test-only mock OIDC provider (local HTTP server + ES256 test key).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub const X: &str = "oFLRwW_mE5iVOV2tlkZf2tBJVdKaBD5v1o4esMFf5rk";
pub const Y: &str = "9omHkHMvVxknACiBBA8zQX2w99U3GCodNJIsVEKGDaE";
pub const PEM: &str = "-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgx1LNrL6Vg3AUvJAg
uooO1qlDx4QVL2GsNlhwpwCB7ayhRANCAASgUtHBb+YTmJU5Xa2WRl/a0ElV0poE
Pm/Wjh6wwV/mufaJh5BzL1cZJwAogQQPM0F9sPfVNxgqHTSSLFRChg2h
-----END PRIVATE KEY-----";

pub struct MockState {
    pub responses: HashMap<String, (u16, String)>,
    pub seen_bodies: Vec<String>,
}

pub async fn spawn_mock(
    responses: HashMap<String, (u16, String)>,
) -> (String, Arc<Mutex<MockState>>, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let state = Arc::new(Mutex::new(MockState { responses, seen_bodies: Vec::new() }));
    let st = Arc::clone(&state);
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else { break };
            let st = Arc::clone(&st);
            tokio::spawn(async move {
                let mut buf = Vec::<u8>::new();
                let mut tmp = [0u8; 4096];
                let header_end;
                loop {
                    let n = sock.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = pos + 4;
                        break;
                    }
                }
                let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let mut lines = head.lines();
                let reqline = lines.next().unwrap_or("");
                let path = reqline.split_whitespace().nth(1).unwrap_or("/").to_string();
                let content_len: usize = lines
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                while buf.len() < header_end + content_len {
                    let n = sock.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                let body = String::from_utf8_lossy(&buf[header_end..]).to_string();
                let (status, resp_body) = {
                    let mut g = st.lock().unwrap();
                    g.seen_bodies.push(format!("{path} {body}"));
                    g.responses.get(&path).cloned().unwrap_or((404, "{}".to_string()))
                };
                let resp = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });
    (format!("http://{addr}"), state, handle)
}

pub fn ec_jwks() -> Value {
    json!({"keys":[{"kty":"EC","use":"sig","crv":"P-256","alg":"ES256","kid":"k1","x":X,"y":Y}]})
}

pub fn sign_es256(claims: Value, kid: &str) -> String {
    sign_es256_with_typ(claims, kid, Some("JWT"))
}

pub fn sign_es256_with_typ(claims: Value, kid: &str, typ: Option<&str>) -> String {
    let mut header = Header::new(Algorithm::ES256);
    header.kid = Some(kid.to_string());
    header.typ = typ.map(str::to_string);
    jsonwebtoken::encode(
        &header,
        &claims,
        &EncodingKey::from_ec_pem(PEM.as_bytes()).unwrap(),
    )
    .unwrap()
}
