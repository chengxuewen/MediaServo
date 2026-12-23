//! Out-of-band break-glass alert sinks (webhook / syslog / SMTP) with retry and
//! failure reporting (M4 / AU-D17).

use std::time::Duration;

use hmac::{Hmac, Mac};
use rand_core::{OsRng, RngCore};
use serde::Serialize;
use sha2::Sha256;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpStream, UdpSocket};

const ATTEMPTS: u32 = 3;
const SINK_TIMEOUT_SECS: u64 = 5;

#[derive(Debug, Clone, Default)]
pub struct AlertConfig {
    pub webhook_url: Option<String>,
    pub webhook_secret: Option<String>,
    pub syslog_addr: Option<String>,
    pub smtp_addr: Option<String>,
    pub smtp_from: Option<String>,
    pub smtp_to: Option<String>,
}

impl AlertConfig {
    pub fn from_env() -> Self {
        let get = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        Self {
            webhook_url: get("MEDIASERVO_BREAK_GLASS_WEBHOOK_URL"),
            webhook_secret: get("MEDIASERVO_BREAK_GLASS_WEBHOOK_SECRET"),
            syslog_addr: get("MEDIASERVO_BREAK_GLASS_SYSLOG_ADDR"),
            smtp_addr: get("MEDIASERVO_BREAK_GLASS_SMTP_ADDR"),
            smtp_from: get("MEDIASERVO_BREAK_GLASS_SMTP_FROM"),
            smtp_to: get("MEDIASERVO_BREAK_GLASS_SMTP_TO"),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.webhook_url.is_none()
            && self.syslog_addr.is_none()
            && (self.smtp_addr.is_none() || self.smtp_from.is_none() || self.smtp_to.is_none())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AlertPayload {
    pub event: String,
    pub username: String,
    pub carrier: String,
    pub reason: String,
    pub peer: String,
    pub at: u64,
}

fn jitter_ms(base_ms: u64, attempt: u32) -> u64 {
    let base = base_ms.saturating_mul(1u64 << attempt.min(10));
    // ±25% jitter so a fleet of servers does not retry in lockstep.
    let span = base / 4;
    if span == 0 {
        return base;
    }
    let r = (OsRng.next_u32() as u64) % (span * 2 + 1);
    base.saturating_sub(span).saturating_add(r)
}

/// Dispatch to every configured sink. Each sink retries up to 3 times with
/// exponential backoff + jitter. Returns per-sink outcomes for audit/logging.
pub async fn dispatch(
    cfg: &AlertConfig,
    payload: &AlertPayload,
    base_ms: u64,
) -> Vec<(String, Result<(), String>)> {
    let mut out = Vec::new();
    if cfg.webhook_url.is_some() {
        out.push((
            "webhook".to_string(),
            retry(base_ms, || send_webhook(cfg, payload)).await,
        ));
    }
    if cfg.syslog_addr.is_some() {
        out.push((
            "syslog".to_string(),
            retry(base_ms, || send_syslog(cfg, payload)).await,
        ));
    }
    if cfg.smtp_addr.is_some() && cfg.smtp_from.is_some() && cfg.smtp_to.is_some() {
        out.push((
            "smtp".to_string(),
            retry(base_ms, || send_smtp(cfg, payload)).await,
        ));
    }
    out
}

async fn retry<F, Fut>(base_ms: u64, mut f: F) -> Result<(), String>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let mut last = String::from("no attempt made");
    for attempt in 0..ATTEMPTS {
        match f().await {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = e;
                if attempt + 1 < ATTEMPTS {
                    tokio::time::sleep(Duration::from_millis(jitter_ms(base_ms, attempt))).await;
                }
            }
        }
    }
    Err(last)
}

async fn send_webhook(cfg: &AlertConfig, payload: &AlertPayload) -> Result<(), String> {
    let url = cfg.webhook_url.as_deref().ok_or("webhook url missing")?;
    let body = serde_json::to_string(payload).map_err(|e| format!("alert serialize: {e}"))?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(SINK_TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| format!("webhook client: {e}"))?;
    let mut req = client
        .post(url)
        .header("content-type", "application/json")
        .header("user-agent", "mediaservo-break-glass-alert")
        .body(body.clone());
    if let Some(secret) = cfg.webhook_secret.as_deref() {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
            .map_err(|e| format!("webhook hmac key: {e}"))?;
        mac.update(body.as_bytes());
        let sig: String = mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect();
        req = req.header("x-ms-alert-signature", format!("sha256={sig}"));
    }
    let resp = req.send().await.map_err(|e| format!("webhook send: {e}"))?;
    if resp.status().is_success() {
        Ok(())
    } else {
        Err(format!("webhook status {}", resp.status()))
    }
}

async fn send_syslog(cfg: &AlertConfig, payload: &AlertPayload) -> Result<(), String> {
    let raw = cfg.syslog_addr.as_deref().ok_or("syslog address missing")?;
    let line = format!(
        "<134>1 - msrtc break-glass - {} - event={} username={} carrier={} peer={} reason={}",
        payload.at, payload.event, payload.username, payload.carrier, payload.peer, payload.reason
    );
    let send = async {
        if let Some(addr) = raw.strip_prefix("udp://") {
            let sock = UdpSocket::bind("0.0.0.0:0").await.map_err(|e| format!("syslog udp bind: {e}"))?;
            sock.send_to(line.as_bytes(), addr)
                .await
                .map_err(|e| format!("syslog udp send: {e}"))?;
            Ok(())
        } else if let Some(addr) = raw.strip_prefix("tcp://") {
            let mut stream = TcpStream::connect(addr)
                .await
                .map_err(|e| format!("syslog tcp connect: {e}"))?;
            stream
                .write_all(format!("{line}\n").as_bytes())
                .await
                .map_err(|e| format!("syslog tcp write: {e}"))?;
            Ok(())
        } else {
            Err("syslog address must start with udp:// or tcp://".to_string())
        }
    };
    tokio::time::timeout(Duration::from_secs(SINK_TIMEOUT_SECS), send)
        .await
        .map_err(|_| "syslog timeout".to_string())?
}

async fn smtp_expect(
    r: &mut BufReader<tokio::net::tcp::OwnedReadHalf>,
    ok: &[u8],
) -> Result<(), String> {
    loop {
        let mut line = String::new();
        let n = r.read_line(&mut line).await.map_err(|e| format!("smtp read: {e}"))?;
        if n == 0 {
            return Err("smtp closed connection".into());
        }
        let bytes = line.as_bytes();
        if bytes.len() < 3 || !ok.contains(&bytes[0]) {
            return Err(format!("smtp unexpected reply {}", line.trim()));
        }
        // Multi-line replies use '<code>-'; wait for the final '<code> ' line.
        if bytes.get(3) != Some(&b'-') {
            return Ok(());
        }
    }
}

async fn send_smtp(cfg: &AlertConfig, payload: &AlertPayload) -> Result<(), String> {
    let addr = cfg.smtp_addr.as_deref().ok_or("smtp address missing")?;
    let from = cfg.smtp_from.as_deref().ok_or("smtp from missing")?;
    let to = cfg.smtp_to.as_deref().ok_or("smtp to missing")?;
    let body = serde_json::to_string_pretty(payload).map_err(|e| format!("alert serialize: {e}"))?;
    let session = async {
        let stream = TcpStream::connect(addr).await.map_err(|e| format!("smtp connect: {e}"))?;
        let (rd, mut wr) = stream.into_split();
        let mut r = BufReader::new(rd);
        smtp_expect(&mut r, b"2").await?;
        wr.write_all(b"EHLO msrtc\r\n").await.map_err(|e| format!("smtp ehlo: {e}"))?;
        smtp_expect(&mut r, b"2").await?;
        wr.write_all(format!("MAIL FROM:<{from}>\r\n").as_bytes())
            .await
            .map_err(|e| format!("smtp mail: {e}"))?;
        smtp_expect(&mut r, b"2").await?;
        wr.write_all(format!("RCPT TO:<{to}>\r\n").as_bytes())
            .await
            .map_err(|e| format!("smtp rcpt: {e}"))?;
        smtp_expect(&mut r, b"23").await?;
        wr.write_all(b"DATA\r\n").await.map_err(|e| format!("smtp data: {e}"))?;
        smtp_expect(&mut r, b"3").await?;
        let msg = format!(
            "From: {from}\r\nTo: {to}\r\nSubject: [MediaServo] break-glass login {user}\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{body}\r\n.\r\n",
            user = payload.username
        );
        wr.write_all(msg.as_bytes()).await.map_err(|e| format!("smtp body: {e}"))?;
        smtp_expect(&mut r, b"2").await?;
        let _ = wr.write_all(b"QUIT\r\n").await;
        Ok(())
    };
    tokio::time::timeout(Duration::from_secs(SINK_TIMEOUT_SECS), session)
        .await
        .map_err(|_| "smtp timeout".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    fn payload() -> AlertPayload {
        AlertPayload {
            event: "break_glass_login".into(),
            username: "bg".into(),
            carrier: "credential".into(),
            reason: "idp outage".into(),
            peer: "198.51.100.7".into(),
            at: 123,
        }
    }

    #[tokio::test]
    async fn webhook_delivers_signed_payload() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let _ = sock
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok")
                .await;
            req
        });
        let cfg = AlertConfig {
            webhook_url: Some(format!("http://{addr}/alert")),
            webhook_secret: Some("dev-secret".into()),
            ..Default::default()
        };
        let results = dispatch(&cfg, &payload(), 1).await;
        assert_eq!(results.len(), 1);
        assert!(results[0].1.is_ok(), "{results:?}");
        let req = server.await.unwrap();
        assert!(req.to_ascii_lowercase().contains("x-ms-alert-signature: sha256="), "{req}");
        assert!(req.contains("\"username\":\"bg\""), "{req}");
    }

    #[tokio::test]
    async fn webhook_retries_three_times_and_reports_failure() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let mut n = 0;
            while let Ok((mut sock, _)) = listener.accept().await {
                n += 1;
                let mut buf = vec![0u8; 4096];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\n\r\n")
                    .await;
                if n == 3 {
                    break;
                }
            }
            n
        });
        let cfg = AlertConfig {
            webhook_url: Some(format!("http://{addr}/alert")),
            ..Default::default()
        };
        let results = dispatch(&cfg, &payload(), 1).await;
        assert_eq!(results.len(), 1);
        let err = results[0].1.as_ref().unwrap_err();
        assert!(err.contains("503"), "{err}");
        assert_eq!(server.await.unwrap(), 3);
    }

    #[tokio::test]
    async fn smtp_relay_receives_alert_message() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (rd, mut wr) = stream.into_split();
            let mut r = tokio::io::BufReader::new(rd);
            let mut line = String::new();
            wr.write_all(b"220 mock ESMTP\r\n").await.unwrap();
            let mut saw_from = false;
            let mut saw_to = false;
            loop {
                line.clear();
                if r.read_line(&mut line).await.unwrap_or(0) == 0 {
                    break;
                }
                let up = line.trim().to_ascii_uppercase();
                if up.starts_with("EHLO") {
                    wr.write_all(b"250-mock\r\n250 OK\r\n").await.unwrap();
                } else if up.starts_with("MAIL FROM") {
                    saw_from = true;
                    wr.write_all(b"250 OK\r\n").await.unwrap();
                } else if up.starts_with("RCPT TO") {
                    saw_to = true;
                    wr.write_all(b"250 OK\r\n").await.unwrap();
                } else if up == "DATA" {
                    wr.write_all(b"354 go\r\n").await.unwrap();
                    let mut body = String::new();
                    loop {
                        line.clear();
                        if r.read_line(&mut line).await.unwrap_or(0) == 0 {
                            break;
                        }
                        body.push_str(&line);
                        if line == ".\r\n" {
                            break;
                        }
                    }
                    wr.write_all(b"250 queued\r\n").await.unwrap();
                    wr.flush().await.unwrap();
                    return (saw_from, saw_to, body);
                } else if up.starts_with("QUIT") {
                    let _ = wr.write_all(b"221 bye\r\n").await;
                    break;
                } else {
                    wr.write_all(b"250 OK\r\n").await.unwrap();
                }
            }
            (saw_from, saw_to, String::new())
        });
        let cfg = AlertConfig {
            smtp_addr: Some(addr.to_string()),
            smtp_from: Some("msrtc@example.test".into()),
            smtp_to: Some("oncall@example.test".into()),
            ..Default::default()
        };
        let results = dispatch(&cfg, &payload(), 1).await;
        assert_eq!(results.len(), 1);
        assert!(results[0].1.is_ok(), "{results:?}");
        let (saw_from, saw_to, body) = server.await.unwrap();
        assert!(saw_from && saw_to);
        assert!(body.contains("break_glass_login") && body.contains("username"), "{body}");
    }

    #[tokio::test]
    async fn syslog_udp_delivers_line() {
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = sock.local_addr().unwrap();
        let cfg = AlertConfig { syslog_addr: Some(format!("udp://{addr}")), ..Default::default() };
        let results = dispatch(&cfg, &payload(), 1).await;
        assert!(results[0].1.is_ok(), "{results:?}");
        let mut buf = [0u8; 512];
        let (n, _) = sock.recv_from(&mut buf).await.unwrap();
        let line = String::from_utf8_lossy(&buf[..n]);
        assert!(line.contains("event=break_glass_login") && line.contains("username=bg"), "{line}");
    }
}
