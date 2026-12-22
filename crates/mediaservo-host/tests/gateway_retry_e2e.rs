//! S6 process-level retry test: audio/emergency survive an unavailable gateway,
//! log retry attempts, and cancel cleanly (exit 0) on SIGTERM.

#![cfg(target_os = "linux")]

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let p = l.local_addr().unwrap().port();
    drop(l);
    p
}

fn send_sigterm(child: &Child) {
    // SAFETY: kill(2) with a valid spawned child pid and SIGTERM.
    unsafe {
        libc::kill(child.id() as i32, libc::SIGTERM);
    }
}

fn wait_exit(child: &mut Child, timeout: Duration) -> Option<i32> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(st) = child.try_wait().unwrap() {
            return Some(st.code().unwrap_or(-1));
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn run_unavailable_then_sigterm(bin: &str, args: &[&str], log_path: &std::path::Path) {
    let log = std::fs::File::create(log_path).unwrap();
    let err = log.try_clone().unwrap();
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err))
        .spawn()
        .expect("spawn child");
    // Gateway port is closed: the old behavior exited 1 immediately; the fixed process must stay alive retrying.
    std::thread::sleep(Duration::from_millis(1200));
    let early = child.try_wait().unwrap();
    assert!(
        early.is_none(),
        "process must still be retrying (not exit 1) while gateway is unavailable: {:?}\nlog:\n{}",
        early,
        std::fs::read_to_string(log_path).unwrap_or_default()
    );
    let text = std::fs::read_to_string(log_path).unwrap_or_default();
    assert!(
        text.contains("retryable") || text.contains("gateway connect failed"),
        "retry should be logged: {text}"
    );
    send_sigterm(&child);
    let code = wait_exit(&mut child, Duration::from_secs(3));
    if code.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let text = std::fs::read_to_string(log_path).unwrap_or_default();
    assert_eq!(code, Some(0), "SIGTERM during retry must exit cleanly 0:\n{text}");
    assert!(
        text.contains("shutdown during signaling connect") || text.contains("exiting cleanly"),
        "clean shutdown should be logged: {text}"
    );
}

#[test]
fn audio_retries_unavailable_gateway_and_sigterm_exits_0() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let room = format!("audio-retry-{}", std::process::id());
    let gateway = format!("ws://127.0.0.1:{port}/ws");
    run_unavailable_then_sigterm(
        env!("CARGO_BIN_EXE_host-audio"),
        &["--gateway", &gateway, "--room", &room],
        &dir.path().join("audio.log"),
    );
}

#[test]
fn emergency_retries_unavailable_gateway_and_sigterm_exits_0() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let gateway = format!("ws://127.0.0.1:{port}/ws");
    let audit = dir.path().join("audit.jsonl");
    run_unavailable_then_sigterm(
        env!("CARGO_BIN_EXE_host-emergency"),
        &["--gateway", &gateway, "--audit", audit.to_str().unwrap()],
        &dir.path().join("emergency.log"),
    );
}

#[test]
fn audio_keeps_retrying_when_gateway_accepts_then_drops_connection() {
    // Delayed listener: port opens after 500ms and accepts then closes (not a full signaling server),
    // proving the initial wait survives the "not ready yet" window and keeps retrying.
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let log_path = dir.path().join("audio.log");
    let log = std::fs::File::create(&log_path).unwrap();
    let err = log.try_clone().unwrap();
    let room = format!("audio-delayed-{}", std::process::id());
    let gateway = format!("ws://127.0.0.1:{port}/ws");
    let mut child = Command::new(env!("CARGO_BIN_EXE_host-audio"))
        .args(["--gateway", &gateway, "--room", &room])
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err))
        .spawn()
        .expect("spawn audio");
    let stop_listener = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let sl = stop_listener.clone();
    let listener = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        let l = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
        l.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !sl.load(std::sync::atomic::Ordering::SeqCst) && Instant::now() < deadline {
            match l.accept() {
                Ok((mut s, _)) => {
                    use std::io::{Read, Write};
                    let _ = s.set_read_timeout(Some(Duration::from_millis(50)));
                    let mut buf = [0u8; 1024];
                    let _ = s.read(&mut buf);
                    let _ = s.write_all(
                        b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n",
                    );
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => break,
            }
        }
    });
    std::thread::sleep(Duration::from_millis(1400));
    assert!(
        child.try_wait().unwrap().is_none(),
        "audio should still be alive across delayed gateway/retries:\n{}",
        std::fs::read_to_string(&log_path).unwrap_or_default()
    );
    send_sigterm(&child);
    let code = wait_exit(&mut child, Duration::from_secs(3));
    if code.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    stop_listener.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = listener.join();
    let text = std::fs::read_to_string(&log_path).unwrap_or_default();
    assert_eq!(code, Some(0), "clean exit expected:\n{text}");
    let attempts = text.matches("gateway connect failed").count();
    assert!(attempts >= 2, "expected multiple retry attempts, got {attempts}:\n{text}");
}
