//! Account login -- POST {base}/api/auth/login (hand-written HTTP/1.1, zero new external dependencies).
//!
//! **v1 security constraint**: plaintext http only; the TLS surface is an S4+ decision (avoiding a Cargo-ecosystem TLS-stack conflict surface).
//! **Design tradeoff**: hyper would drag in TLS+http transitive deps; the current hand-written TCP covers the v1 surface.

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::error::ClientError;

/// Connect timeout (hand-written TCP -- the link WS surface is controlled by SignalClient; this is the REST surface).
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
/// Read/write timeout.
const IO_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// B5: hard cap on one HTTP response, counted as **raw bytes** (status line + headers + body).
/// `read_to_end` has no built-in limit; a hostile or broken peer could otherwise stream
/// unbounded memory. 1 MiB is far above any legitimate login/rooms payload.
const MAX_RESPONSE_BYTES: u64 = 1 << 20;
/// The login path -- used only by test asserts; production concatenates it into `http_base` directly.
pub(crate) const LOGIN_PATH: &str = "/api/auth/login";
/// The rooms discovery path (GET /api/rooms -- the server-side p3 W2-A endpoint).
pub(crate) const ROOMS_PATH: &str = "/api/rooms";
/// The `POST /api/auth/exchange` path (accountless-client-auth T2: an API key exchanged for a short JWT).
const EXCHANGE_PATH: &str = "/api/auth/exchange";

/// The login success return (a minimal shape -- server `admin.rs:163` LoginResponse).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginOutcome {
    /// Short-lived Bearer token for `/ws` and the authed REST surface; refresh by logging in again.
    pub jwt: String,
    /// The authenticated account name.
    pub username: String,
    /// The server-assigned role (admin / dispatcher / viewer / operator); the server owns
    /// the permission matrix, the client does no secondary filtering.
    pub role: String,
    /// Token lifetime in seconds, counted from issuance.
    pub expires_in_secs: u64,
}

// -------- wire shapes (private; test asserts go through LoginOutcome) --------

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
struct LoginWire {
    token: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    role: String,
    #[serde(default)]
    expires_in_secs: u64,
}

/// The rooms discovered on the consumption surface (server wire = the two fields `{room_id, kind}`, serde pinned same-source).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomInfo {
    pub room_id: String,
    /// "video" | "audio" (the server derives it from the room-name prefix, unknown prefixes pass through -- the client doesn't type-check).
    pub kind: String,
    /// The owning vehicle room (the stream room's back-reference; room-grouping-semantics T2 additive, old servers default None).
    #[serde(default)]
    pub parent: Option<String>,
    /// The vehicle room's embedded online streams (control rooms only; old servers default None).
    #[serde(default)]
    pub streams: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct RoomsWire {
    rooms: Vec<RoomInfo>,
}

#[derive(Deserialize)]
struct ErrorWire {
    #[serde(default)]
    error: Option<String>,
}

// -------- pure functions (unit tests) --------

/// Build an HTTP/1.1 POST request message.
pub(crate) fn build_request(host: &str, port: u16, path: &str, body: &[u8]) -> Vec<u8> {
    let mut req = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         \r\n",
        body.len()
    )
    .into_bytes();
    req.extend_from_slice(body);
    req
}

/// Same, but the Authorization value is given by the caller (`Psk <secret>` = the PSK discovery path, psk-discover).
pub(crate) fn build_get_request_authed(host: &str, port: u16, path: &str, auth: &str) -> Vec<u8> {
    format!(
        "GET {path} HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Authorization: {auth}\r\n\
         Accept: application/json\r\n\
         Connection: close\r\n\
         \r\n"
    )
    .into_bytes()
}

/// Parse `http_base` (http scheme only).
fn parse_http_base(url: &str) -> Result<(String, u16), ClientError> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| ClientError::UnsupportedScheme(url.to_string()))?;
    let (host, port) = match rest.split_once(':') {
        Some((h, p)) => {
            let path_end = p.find('/').unwrap_or(p.len());
            (
                h.to_string(),
                p[..path_end].parse::<u16>().map_err(|e| {
                    ClientError::MalformedResponse(format!("bad port in {url}: {e}"))
                })?,
            )
        }
        None => (rest.to_string(), 80u16),
    };
    if host.is_empty() {
        return Err(ClientError::MalformedResponse(format!("empty host in {url}")));
    }
    Ok((host, port))
}

/// Parse an HTTP response: `("HTTP/1.1 200 OK\r\n...", body_bytes)` -> (status, body).
pub(crate) fn parse_response(raw: &[u8]) -> Result<(u16, &[u8]), ClientError> {
    let header_end = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or_else(|| {
        ClientError::MalformedResponse(format!(
            "no header-body separator ({} bytes: {:?})",
            raw.len(),
            String::from_utf8_lossy(&raw[..raw.len().min(80)]),
        ))
    })?;
    let (status_line, rest) = raw[..header_end]
        .split_at(raw[..header_end].iter().position(|&b| b == b'\r').unwrap_or(header_end));
    let _ = rest; // only need status line
    let code = parse_status_line(status_line)?;
    let body = &raw[header_end + 4..];
    Ok((code, body))
}

fn parse_status_line(line: &[u8]) -> Result<u16, ClientError> {
    // "HTTP/1.1 200 OK"
    let first_space = line
        .iter()
        .position(|&b| b == b' ')
        .ok_or_else(|| ClientError::MalformedResponse("missing space in status line".into()))?;
    let rest = &line[first_space + 1..];
    let code_end =
        rest.iter().position(|&b| b == b' ' || b == b'\r' || b == b'\n').unwrap_or(rest.len());
    let code_str = std::str::from_utf8(&rest[..code_end])
        .map_err(|_| ClientError::MalformedResponse("non-ASCII status code".into()))?;
    code_str
        .parse::<u16>()
        .map_err(|e| ClientError::MalformedResponse(format!("bad status code {code_str}: {e}")))
}

// -------- async entries --------

/// Account/password login, returning [`LoginOutcome`] (the v1 scope = the basic token + role).
pub async fn login(
    http_base: &str,
    username: &str,
    password: &str,
) -> Result<LoginOutcome, ClientError> {
    let body = serde_json::json!({"username": username, "password": password});
    auth_post(http_base, LOGIN_PATH, &body, username, "login").await
}

/// API key -> short JWT exchange (accountless-client-auth T2; server = POST /api/auth/exchange,
/// the same type as LiveKit apikey/apiSecret). The return shape is identical to [`login`] (the same `LoginWire`),
/// and once the jwt is in hand it injects into `ClientConfig::jwt` through the existing /ws gate -- the credential source swaps, the consumption surface unchanged.
/// 401 (unknown key or wrong secret, the server's verbatim same-message anti-enumeration) -> `InvalidCredentials` terminal.
pub async fn exchange(
    http_base: &str,
    key_id: &str,
    secret: &str,
) -> Result<LoginOutcome, ClientError> {
    let body = serde_json::json!({"key_id": key_id, "secret": secret});
    auth_post(http_base, EXCHANGE_PATH, &body, key_id, "exchange").await
}

/// The POST -> LoginOutcome chain shared by login and exchange (hand-written HTTP/1.1, zero new deps at S2).
async fn auth_post(
    http_base: &str,
    path: &str,
    body: &serde_json::Value,
    who: &str,
    tag: &'static str,
) -> Result<LoginOutcome, ClientError> {
    let (host, port) = parse_http_base(http_base)?;
    let raw = serde_json::to_vec(body)
        .map_err(|e| ClientError::MalformedResponse(format!("body serialize: {e}")))?;
    let req = build_request(&host, port, path, &raw);
    let (status, body_bytes) = request_raw(&host, port, &req, "http login").await?;

    match status {
        200 => {
            let wire: LoginWire = serde_json::from_slice(&body_bytes).map_err(|e| {
                tracing::warn!(body_len = body_bytes.len(), error = %e, "{tag} 200 body parse failed");
                ClientError::MalformedResponse(format!("{tag} body: {e}"))
            })?;
            if wire.token.is_empty() {
                tracing::warn!("{tag} 200 returned empty token");
                return Err(ClientError::MalformedResponse("empty token".into()));
            }
            Ok(LoginOutcome {
                jwt: wire.token,
                username: wire.username,
                role: wire.role,
                expires_in_secs: wire.expires_in_secs,
            })
        }
        401 => {
            let msg = serde_json::from_slice::<ErrorWire>(&body_bytes)
                .ok()
                .and_then(|w| w.error)
                .unwrap_or_else(|| "invalid credentials".into());
            tracing::info!(who = %who, msg = %msg, "{tag} 401");
            Err(ClientError::InvalidCredentials)
        }
        429 => Err(ClientError::Login("rate limited (429)".into())),
        other => {
            let msg = serde_json::from_slice::<ErrorWire>(&body_bytes)
                .ok()
                .and_then(|w| w.error)
                .unwrap_or_default();
            tracing::warn!(status = other, msg = %msg, "{tag} failed");
            Err(ClientError::Login(format!("HTTP {other}: {msg}")))
        }
    }
}

/// One request, one response (Connection: close -> read_to_end terminates at EOF).
/// Shared by login and list_rooms -- one hand-written TCP surface, no second implementation.
async fn request_raw(
    host: &str,
    port: u16,
    req: &[u8],
    what: &'static str,
) -> Result<(u16, Vec<u8>), ClientError> {
    let mut stream = timeout(CONNECT_TIMEOUT, TcpStream::connect((host, port)))
        .await
        .map_err(|_| ClientError::Timeout { what: "tcp connect" })?
        .map_err(|e| {
            tracing::warn!(host = %host, port, error = %e, "tcp connect failed");
            ClientError::Io(e)
        })?;
    stream.set_nodelay(true).ok();

    timeout(IO_TIMEOUT, stream.write_all(req))
        .await
        .map_err(|_| ClientError::Timeout { what })?
        .map_err(|e| {
            tracing::warn!(error = %e, "http write failed");
            ClientError::Io(e)
        })?;
    // no write half-close (S2b field proof: hyper, on a request "whose body isn't fully read when a half-close arrives",
    // silently disconnects = 0 bytes). The response is guaranteed complete by Connection: close before the server closes.

    let mut raw = Vec::with_capacity(4096);
    // B5: read at most LIMIT+1 so "exactly LIMIT" stays legal while "over" is detectable
    // (Take(LIMIT) alone cannot distinguish the boundary from an overflow).
    timeout(IO_TIMEOUT, (&mut stream).take(MAX_RESPONSE_BYTES + 1).read_to_end(&mut raw))
        .await
        .map_err(|_| ClientError::Timeout { what })?
        .map_err(ClientError::Io)?;
    if raw.len() as u64 > MAX_RESPONSE_BYTES {
        tracing::warn!(
            len = raw.len(),
            limit = MAX_RESPONSE_BYTES,
            what,
            "http response over limit"
        );
        return Err(ClientError::MalformedResponse(format!(
            "response exceeds {MAX_RESPONSE_BYTES} bytes (raw: status line + headers + body)"
        )));
    }

    parse_response(&raw).map(|(code, body)| (code, body.to_vec()))
}

/// PSK discovery (psk-discover; the `Authorization: Psk <secret>` branch of the server's /api/rooms).
/// The Legacy-view full list (aligned with the PSK join gate's capability -- the discovery surface for cross-room pulls).
/// 401 (wrong PSK/unconfigured) -> `InvalidCredentials` terminal.
pub async fn list_rooms_psk(http_base: &str, psk: &str) -> Result<Vec<RoomInfo>, ClientError> {
    list_rooms_authed(http_base, &format!("Psk {psk}"), "psk discover").await
}

async fn list_rooms_authed(
    http_base: &str,
    auth_value: &str,
    tag: &'static str,
) -> Result<Vec<RoomInfo>, ClientError> {
    let (host, port) = parse_http_base(http_base)?;
    let req = build_get_request_authed(&host, port, ROOMS_PATH, auth_value);
    let (status, body_bytes) = request_raw(&host, port, &req, tag).await?;
    if status != 200 {
        let msg = serde_json::from_slice::<ErrorWire>(&body_bytes)
            .ok()
            .and_then(|w| w.error)
            .unwrap_or_default();
        tracing::warn!(status, msg = %msg, tag);
        return Err(if status == 401 {
            ClientError::InvalidCredentials
        } else {
            ClientError::RestRejected { code: status, message: msg }
        });
    }
    parse_rooms_body(&body_bytes, tag).await
}

/// Consumption-surface room discovery (p3 W2-B): `GET {base}/api/rooms`, the account JWT (issued by login).
///
/// The permission matrix is the server's call (admin/dispatcher full, viewer/operator allowlist),
/// the client does no secondary filtering. Non-2xx (token invalid/expired/role mismatch) -> [`ClientError::RestRejected`]
/// -- not InvalidCredentials: the credential was once valid; this is an authorization-surface rejection.
pub async fn list_rooms(http_base: &str, jwt: &str) -> Result<Vec<RoomInfo>, ClientError> {
    let auth = format!("Bearer {jwt}");
    list_rooms_authed(http_base, &auth, "http list_rooms").await
}

/// A 200 body -> the RoomInfo list (parsed by the shared RoomsWire).
async fn parse_rooms_body(body: &[u8], tag: &'static str) -> Result<Vec<RoomInfo>, ClientError> {
    serde_json::from_slice::<RoomsWire>(body).map(|w| w.rooms).map_err(|e| {
        tracing::warn!(body_len = body.len(), error = %e, "{tag} 200 body parse failed");
        ClientError::MalformedResponse(format!("rooms body: {e}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_request_content_length_and_method() {
        let req = build_request("host", 9800, LOGIN_PATH, b"{\"x\":1}");
        let s = String::from_utf8(req).unwrap();
        println!("REQBYTES {:?}", s);
        assert!(s.starts_with("POST /api/auth/login HTTP/1.1\r\n"));
        assert!(s.contains("Content-Length: 7\r\n"));
        assert!(s.contains("Connection: close\r\n"));
        assert!(s.ends_with("{\"x\":1}"));
    }

    #[test]
    fn parse_status_line_200() {
        assert_eq!(parse_status_line(b"HTTP/1.1 200 OK").unwrap(), 200);
        assert_eq!(parse_status_line(b"HTTP/1.1 401 Unauthorized").unwrap(), 401);
        assert_eq!(parse_status_line(b"HTTP/1.1 429 ").unwrap(), 429);
    }

    #[test]
    fn parse_status_line_bad() {
        assert!(parse_status_line(b"NOPE").is_err());
        assert!(parse_status_line(b"HTTP/1.1 XXX").is_err());
    }

    #[test]
    fn parse_http_base_rejects_non_http() {
        assert!(matches!(parse_http_base("https://host"), Err(ClientError::UnsupportedScheme(_))));
    }

    #[test]
    fn parse_http_base_extracts_port() {
        assert_eq!(parse_http_base("http://10.0.0.2:9800").unwrap(), ("10.0.0.2".into(), 9800));
    }

    #[test]
    fn parse_http_base_default_port() {
        assert_eq!(parse_http_base("http://host").unwrap(), ("host".into(), 80));
    }

    #[test]
    fn parse_response_roundtrip() {
        let body = br#"{"token":"abc"}"#;
        let mut resp = b"HTTP/1.1 200 OK\r\nContent-Length: ".to_vec();
        resp.extend_from_slice(body.len().to_string().as_bytes());
        resp.extend_from_slice(b"\r\n\r\n");
        resp.extend_from_slice(body);
        let (code, body_bytes) = parse_response(&resp).unwrap();
        assert_eq!(code, 200);
        assert_eq!(body_bytes, body);
    }

    #[test]
    fn build_get_request_shape() {
        let req =
            String::from_utf8(build_get_request_authed("h", 9800, "/api/rooms", "Bearer jwt-1"))
                .unwrap();
        assert!(req.starts_with("GET /api/rooms HTTP/1.1\r\n"));
        assert!(req.contains("Authorization: Bearer jwt-1\r\n"));
        assert!(req.contains("Connection: close\r\n"));
        assert!(!req.contains("Content-Length"));
        assert!(req.ends_with("\r\n\r\n"));
        // the psk-discover variant (scheme=Psk)
        let psk_req =
            String::from_utf8(build_get_request_authed("h", 9800, "/api/rooms", "Psk sekrit"))
                .unwrap();
        assert!(psk_req.contains("Authorization: Psk sekrit\r\n"));
    }

    #[test]
    fn rooms_wire_parses_server_shape() {
        // server wire pin (the same-source shape in the rooms.rs integration test): exactly two fields, extra fields ignored without blowing up.
        let w: RoomsWire = serde_json::from_str(
            r#"{"rooms":[{"room_id":"vehicle_t1","kind":"video"},{"room_id":"audio-c1","kind":"audio"}]}"#,
        )
        .unwrap();
        assert_eq!(
            w.rooms,
            vec![
                RoomInfo {
                    room_id: "vehicle_t1".into(),
                    kind: "video".into(),
                    parent: None,
                    streams: None
                },
                RoomInfo {
                    room_id: "audio-c1".into(),
                    kind: "audio".into(),
                    parent: None,
                    streams: None
                },
            ]
        );
    }

    #[test]
    fn parse_response_missing_separator() {
        assert!(parse_response(b"HTTP/1.1 200 OK\r\nNoSeparator").is_err());
    }
}

/// B5: the raw-response cap -- exactly LIMIT is legal, LIMIT+1 is refused with `MalformedResponse`.
#[cfg(test)]
mod limit_tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn serve(body_len: usize) -> (String, u16) {
        let headers =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.expect("accept");
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await;
            sock.write_all(headers.as_bytes()).await.expect("headers");
            let chunk = vec![b'x'; 64 * 1024];
            let mut left = body_len;
            while left > 0 {
                let n = left.min(chunk.len());
                sock.write_all(&chunk[..n]).await.expect("body");
                left -= n;
            }
            let _ = sock.shutdown().await;
        });
        (addr.ip().to_string(), addr.port())
    }

    fn header_len(body_len: usize) -> usize {
        format!("HTTP/1.1 200 OK\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n").len()
    }

    #[tokio::test]
    async fn raw_response_exactly_at_limit_is_accepted() {
        // Body is sized so that headers + body == MAX_RESPONSE_BYTES exactly (both numbers have
        // the same digit count, so header_len(body) == header_len(LIMIT)).
        let body = MAX_RESPONSE_BYTES as usize - header_len(MAX_RESPONSE_BYTES as usize);
        assert_eq!(header_len(body) + body, MAX_RESPONSE_BYTES as usize);
        let (host, port) = serve(body).await;
        let out =
            request_raw(&host, port, b"GET / HTTP/1.1\r\nHost: x\r\n\r\n", "limit-test").await;
        assert!(out.is_ok(), "exactly-at-limit must pass: {out:?}");
    }

    #[tokio::test]
    async fn raw_response_over_limit_is_refused() {
        let body = MAX_RESPONSE_BYTES as usize - header_len(0) + 1;
        let (host, port) = serve(body).await;
        let err = request_raw(&host, port, b"GET / HTTP/1.1\r\nHost: x\r\n\r\n", "limit-test")
            .await
            .expect_err("over-limit must be refused");
        assert!(
            matches!(&err, ClientError::MalformedResponse(m) if m.contains("exceeds")),
            "{err:?}"
        );
    }
}
