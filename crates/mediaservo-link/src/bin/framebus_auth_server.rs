//! Minimal local-auth server for the cross-user Docker matrix (PLAN ruling 29).
//!
//! Usage:
//!   framebus_auth_server --socket PATH --signing-key PEM --consumer UID:ROLE[:0,1]...
//!                        [--group NAME] [--ttl SECS]
//!
//! Starts LocalAuthServer, optionally shares the socket with a group (root: chown+0660),
//! prints one ready line, and runs until killed. Test-only; host-agent owns production startup.

use mediaservo_common::path_safe;
use std::path::PathBuf;

use mediaservo_link::{ConsumerPolicy, Ed25519SigningKey, LocalAuthPolicy, LocalAuthServer, Role};

fn parse_role(s: &str) -> Option<Role> {
    Some(match s.to_ascii_lowercase().as_str() {
        "capture" => Role::Capture,
        "processor" => Role::Processor,
        "pusher" => Role::Pusher,
        "puller" => Role::Puller,
        "recorder" => Role::Recorder,
        "control" => Role::Control,
        "perception" => Role::Perception,
        "monitor" => Role::Monitor,
        "logger" => Role::Logger,
        "server" => Role::Server,
        _ => return None,
    })
}

#[cfg(unix)]
fn gid_of(group: &str) -> Option<u32> {
    let c = std::ffi::CString::new(group).ok()?;
    // SAFETY: valid NUL-terminated group name; NULL = no such group.
    let gr = unsafe { libc::getgrnam(c.as_ptr()) };
    if gr.is_null() { None } else { Some(unsafe { (*gr).gr_gid }) }
}

#[cfg(unix)]
fn share_socket(path: &std::path::Path, group: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let gid = gid_of(group).ok_or_else(|| format!("group {group} not found"))?;
    let c = std::ffi::CString::new(path.to_string_lossy().as_bytes())
        .map_err(|e| format!("socket path: {e}"))?;
    // SAFETY: valid NUL-terminated path; -1 uid = keep owner.
    if unsafe { libc::chown(c.as_ptr(), !0, gid) } != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o660))
        .map_err(|e| e.to_string())
}

fn main() {
    let mut socket: Option<PathBuf> = None;
    let mut key: Option<PathBuf> = None;
    let mut group: Option<String> = None;
    let mut ttl: u64 = 300;
    let mut consumers = Vec::new();
    let mut args = path_safe::utf8_args_tail()
        .unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(2)
        })
        .into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--socket" => socket = args.next().map(PathBuf::from),
            "--signing-key" => key = args.next().map(PathBuf::from),
            "--group" => group = args.next(),
            "--ttl" => ttl = args.next().and_then(|v| v.parse().ok()).unwrap_or(300),
            "--consumer" => {
                let Some(spec) = args.next() else {
                    eprintln!("--consumer needs UID:ROLE");
                    std::process::exit(2)
                };
                let mut parts = spec.split(':');
                let uid: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| {
                    eprintln!("bad uid in {spec}");
                    std::process::exit(2)
                });
                let role = parts.next().and_then(parse_role).unwrap_or_else(|| {
                    eprintln!("bad role in {spec}");
                    std::process::exit(2)
                });
                let wires = parts
                    .next()
                    .map(|v| v.split(',').filter_map(|w| w.parse::<u8>().ok()).collect())
                    .unwrap_or_else(|| vec![0, 1]);
                consumers.push(ConsumerPolicy { uid, role, wire_versions: wires });
            }
            "--help" | "-h" => {
                println!(
                    "usage: framebus_auth_server --socket PATH --signing-key PEM --consumer UID:ROLE[:0,1]... [--group NAME] [--ttl SECS]"
                );
                return;
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }
    let (Some(socket), Some(key)) = (socket, key) else {
        eprintln!("--socket and --signing-key are required");
        std::process::exit(2);
    };
    let key_bytes = std::fs::read(&key).unwrap_or_else(|e| {
        eprintln!("read {}: {e}", key.display());
        std::process::exit(1)
    });
    let server = LocalAuthServer::start(
        &socket,
        LocalAuthPolicy::new(consumers, ttl),
        Ed25519SigningKey::from_pem(&key_bytes),
    )
    .unwrap_or_else(|e| {
        eprintln!("local auth start: {e}");
        std::process::exit(1)
    });
    if let Some(group) = group.as_deref()
        && let Err(e) = share_socket(server.socket_path(), group)
    {
        eprintln!("share socket: {e}");
        std::process::exit(1);
    }
    println!("auth server ready socket={}", server.socket_path().display());
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}
