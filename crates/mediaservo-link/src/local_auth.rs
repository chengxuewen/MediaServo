//! Local auth service (Linux/Unix first): peer-credential checked, short-lived JWT issuance.
//!
//! Wire: newline-delimited JSON over a Unix socket.
//! Request:  `{"version":1,"role":"Processor","node_id":"ros-stitch"}`
//! Response: `{"token":"<jwt>","exp":...}` or `{"error":"..."}`
//!
//! The client pins the host verifying key (`trusted_vk_path`) and checks the token role; the server checks
//! `SO_PEERCRED` UID against its consumer policy before signing. Token files are not distributed for local nodes.

#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::acl::{NodeAcl, Role};
use crate::bus::framebus::FrameBus;
use crate::error::LinkError;
use crate::id::NodeId;
use crate::token::{CapabilityToken, Ed25519SigningKey, Ed25519VerifyingKey};

pub const AUTH_VERSION: u8 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthRequest {
    pub version: u8,
    pub role: Role,
    pub node_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AuthResponse {
    pub token: String,
    pub exp: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct AuthError {
    error: String,
}

/// One allowed local consumer: peer UID + role + wire majors.
#[derive(Debug, Clone)]
pub struct ConsumerPolicy {
    pub uid: u32,
    pub role: Role,
    pub wire_versions: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct LocalAuthPolicy {
    pub consumers: Vec<ConsumerPolicy>,
    pub ttl_secs: u64,
}

impl LocalAuthPolicy {
    pub fn new(consumers: Vec<ConsumerPolicy>, ttl_secs: u64) -> Self {
        Self { consumers, ttl_secs }
    }

    fn find(&self, uid: u32, role: Role) -> Option<&ConsumerPolicy> {
        self.consumers.iter().find(|c| c.uid == uid && c.role == role)
    }
}

/// Running local auth endpoint; dropping it stops the accept loop and unlinks the socket.
pub struct LocalAuthServer {
    socket_path: PathBuf,
    running: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl LocalAuthServer {
    pub fn start(
        socket_path: impl AsRef<Path>,
        policy: LocalAuthPolicy,
        signing_key: Ed25519SigningKey,
    ) -> Result<Self, LinkError> {
        let socket_path = socket_path.as_ref().to_path_buf();
        if socket_path.exists() {
            let _ = std::fs::remove_file(&socket_path);
        }
        let listener = UnixListener::bind(&socket_path).map_err(|e| {
            LinkError::Attach(format!("local auth bind {}: {e}", socket_path.display()))
        })?;
        listener
            .set_nonblocking(true)
            .map_err(|e| LinkError::Attach(format!("local auth nonblocking: {e}")))?;
        // Owner-only default; the host may widen to its group via config.
        let _ = std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(0o600));

        let running = Arc::new(AtomicBool::new(true));
        let run = Arc::clone(&running);
        let policy = Arc::new(policy);
        let key = Arc::new(signing_key);
        let handle = std::thread::spawn(move || {
            while run.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = handle_connection(stream, &policy, &key);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self { socket_path, running, handle: Some(handle) })
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }
}

impl Drop for LocalAuthServer {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

fn peer_uid(stream: &UnixStream) -> Result<u32, LinkError> {
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    if rc != 0 {
        return Err(LinkError::Attach("local auth: SO_PEERCRED failed".into()));
    }
    Ok(cred.uid)
}

fn handle_connection(
    stream: UnixStream,
    policy: &LocalAuthPolicy,
    key: &Ed25519SigningKey,
) -> Result<(), LinkError> {
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| LinkError::Attach(format!("local auth timeout: {e}")))?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| LinkError::Attach(format!("local auth timeout: {e}")))?;
    let mut reader =
        BufReader::new(stream.try_clone().map_err(|e| LinkError::Attach(e.to_string()))?);
    let mut line = String::new();
    if reader.read_line(&mut line).map_err(|e| LinkError::Attach(e.to_string()))? == 0 {
        return Ok(());
    }
    let reply = match serde_json::from_str::<AuthRequest>(&line) {
        Ok(req) if req.version == AUTH_VERSION => match peer_uid(&stream) {
            Ok(uid) => match policy.find(uid, req.role) {
                Some(c) => {
                    let acl = NodeAcl::for_role(NodeId::new(req.node_id), req.role);
                    match CapabilityToken::sign_with_wire_versions(
                        &acl,
                        policy.ttl_secs,
                        key,
                        c.wire_versions.clone(),
                    ) {
                        Ok(t) => {
                            let now = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs())
                                .unwrap_or(0);
                            let resp = AuthResponse {
                                token: t.as_str().to_string(),
                                exp: now + policy.ttl_secs,
                            };
                            serde_json::to_string(&resp)
                                .unwrap_or_else(|_| r#"{"error":"serialize"}"#.into())
                        }
                        Err(e) => serde_json::to_string(&AuthError { error: e.to_string() })
                            .unwrap_or_else(|_| r#"{"error":"sign"}"#.into()),
                    }
                }
                None => serde_json::to_string(&AuthError { error: "consumer not allowed".into() })
                    .unwrap_or_else(|_| r#"{"error":"denied"}"#.into()),
            },
            Err(e) => serde_json::to_string(&AuthError { error: e.to_string() })
                .unwrap_or_else(|_| r#"{"error":"peer"}"#.into()),
        },
        Ok(_) => serde_json::to_string(&AuthError { error: "unsupported auth version".into() })
            .unwrap_or_else(|_| r#"{"error":"version"}"#.into()),
        Err(e) => serde_json::to_string(&AuthError { error: format!("bad request: {e}") })
            .unwrap_or_else(|_| r#"{"error":"request"}"#.into()),
    };
    let mut out = stream;
    out.write_all(reply.as_bytes())
        .and_then(|_| out.write_all(b"\n"))
        .map_err(|e| LinkError::Attach(format!("local auth write: {e}")))?;
    Ok(())
}

/// Client: request a short-lived token from the local auth endpoint, verify it against the pinned host key,
/// check the role, then attach. The endpoint never supplies the trust anchor.
pub fn attach_auth(
    endpoint: impl AsRef<Path>,
    role: Role,
    trusted_vk_path: impl AsRef<Path>,
) -> Result<FrameBus, LinkError> {
    let endpoint = endpoint.as_ref();
    let vk_bytes = std::fs::read(trusted_vk_path.as_ref()).map_err(|e| {
        LinkError::Attach(format!("trusted vk {}: {e}", trusted_vk_path.as_ref().display()))
    })?;
    let vk = Ed25519VerifyingKey::from_pem(&vk_bytes);
    let mut stream = UnixStream::connect(endpoint).map_err(|e| {
        LinkError::Attach(format!("local auth connect {}: {e}", endpoint.display()))
    })?;
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| LinkError::Attach(format!("local auth timeout: {e}")))?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| LinkError::Attach(format!("local auth timeout: {e}")))?;
    let req = AuthRequest { version: AUTH_VERSION, role, node_id: "local".into() };
    let mut line = serde_json::to_string(&req).map_err(|e| LinkError::Attach(e.to_string()))?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(|e| LinkError::Attach(e.to_string()))?;
    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    reader.read_line(&mut reply).map_err(|e| LinkError::Attach(e.to_string()))?;
    if let Ok(err) = serde_json::from_str::<AuthError>(&reply) {
        return Err(LinkError::Attach(format!("local auth denied: {}", err.error)));
    }
    let resp: AuthResponse = serde_json::from_str(&reply)
        .map_err(|e| LinkError::Attach(format!("local auth reply: {e}")))?;
    let token = CapabilityToken::from_raw(resp.token);
    let claims = token.verify(&vk)?;
    if claims.role != role {
        return Err(LinkError::Attach("local auth: token role mismatch".into()));
    }
    FrameBus::attach("", &token, &vk)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acl::Role;

    const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIObCg8b+Le6kKOI/+pE+4+YhXUlr6X6h7q8p/MjvHmXT\n-----END PRIVATE KEY-----\n";
    const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAgXprEbnahCZoZtLpiUqR0ruqtzEfRXk/Gl/6F6PEm4o=\n-----END PUBLIC KEY-----\n";

    #[test]
    fn issues_token_for_peer_uid_and_rejects_other_role() {
        let dir = std::env::temp_dir();
        let sock = dir.join(format!("ms-auth-{}.sock", std::process::id()));
        let vk_path = dir.join(format!("ms-auth-{}.pub", std::process::id()));
        std::fs::write(&vk_path, PUB_PEM).unwrap();
        let uid = unsafe { libc::geteuid() };
        let policy = LocalAuthPolicy::new(
            vec![ConsumerPolicy { uid, role: Role::Processor, wire_versions: vec![0, 1] }],
            60,
        );
        let server =
            LocalAuthServer::start(&sock, policy, Ed25519SigningKey::from_pem(PRIV_PEM.as_bytes()))
                .expect("start auth");
        let bus = attach_auth(&sock, Role::Processor, &vk_path).expect("attach_auth");
        assert_eq!(bus.wire_major(), 1);
        bus.close().unwrap();
        let err = match attach_auth(&sock, Role::Capture, &vk_path) {
            Ok(_) => panic!("capture role must be denied"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("denied") || err.to_string().contains("not allowed"));
        drop(server);
        std::fs::remove_file(&vk_path).ok();
    }
}
