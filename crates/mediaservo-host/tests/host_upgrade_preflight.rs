//! Upgrade preflight / smart start / doctor JSON / stop-startup semantics (S8, S11, S12).

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

fn host_bin() -> &'static str {
    env!("CARGO_BIN_EXE_mediaservo-host")
}

fn prog() -> String {
    mediaservo_common::brand::media_brand().product.to_string()
}

static PORT_SEQ: AtomicU32 = AtomicU32::new(0);

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let p = l.local_addr().unwrap().port();
    drop(l);
    p
}

fn write_exec(path: &Path, content: &str) {
    std::fs::write(path, content).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn write_minimal_instance(dir: &Path, room: &str, port: u16, identity: Option<&str>) {
    std::fs::create_dir_all(dir.join("etc")).unwrap();
    std::fs::write(
        dir.join("etc/host.yaml"),
        format!(
            "sources:\n  - id: \"cam0\"\n    mode: \"generator\"\nstreams:\n  - id: \"cam0\"\n    source: \"cam0\"\nsignaling:\n  room: \"{room}\"\n  local_port: {port}\n  server_url: \"ws://127.0.0.1:1/ws\"\n  psk: \"test-psk-secret-value\"\n"
        ),
    )
    .unwrap();
    if let Some(id) = identity {
        std::fs::write(
            dir.join("identity.json"),
            format!("{{\"device_id\": \"{id}\"}}"),
        )
        .unwrap();
    }
}

fn init_instance(dir: &Path) {
    let out = Command::new(host_bin()).arg("init").arg(dir).output().unwrap();
    assert!(out.status.success(), "init failed: {}", String::from_utf8_lossy(&out.stderr));
}

fn append_signaling(dir: &Path, room: &str, port: u16, psk: &str) {
    let p = dir.join("etc/host.yaml");
    let mut s = std::fs::read_to_string(&p).unwrap();
    s.push_str(&format!(
        "\nsignaling:\n  room: \"{room}\"\n  local_port: {port}\n  server_url: \"ws://127.0.0.1:1/ws\"\n  psk: \"{psk}\"\n"
    ));
    std::fs::write(&p, s).unwrap();
}

fn fake_bin(dir: &Path) -> PathBuf {
    let bin = dir.join("fakebin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = dir.join("fakebin.log");
    write_exec(
        &bin.join("oxmgr"),
        &format!(
            "#!/bin/sh\necho \"oxmgr $*\" >> '{}'\nif [ \"$1\" = \"--version\" ]; then echo 'oxmgr 0.7.0'; exit 0; fi\nif [ \"$1\" = \"list\" ]; then echo '[]'; exit 0; fi\nexit 0\n",
            log.display()
        ),
    );
    write_exec(
        &bin.join("systemctl"),
        &format!(
            "#!/bin/sh\necho \"systemctl $*\" >> '{}'\ncase \"$*\" in\n *is-enabled*) echo enabled; exit 0;;\n *is-active*) echo active; exit 0;;\n *) exit 0;;\nesac\n",
            log.display()
        ),
    );
    bin
}

fn run_host(
    args: &[&str],
    path: Option<&std::ffi::OsStr>,
    home: Option<&Path>,
    extra: &[(&str, &str)],
) -> Output {
    let mut c = Command::new(host_bin());
    c.args(args);
    if let Some(p) = path {
        c.env("PATH", p);
    }
    if let Some(h) = home {
        c.env("HOME", h);
    }
    for (k, v) in extra {
        c.env(k, v);
    }
    c.stdin(Stdio::null()).output().unwrap()
}

/// Copy /bin/sh to a unique executable whose basename ends with `-agent`; run with
/// `-c sleep ... x --config <dir>/etc/host.yaml` so /proc cmdline looks like an agent.
fn fake_agent_bin(work: &Path, tag: &str) -> PathBuf {
    let n = PORT_SEQ.fetch_add(1, Ordering::SeqCst);
    let path = work.join(format!("fake-{tag}-{n}-agent"));
    std::fs::copy("/bin/sh", &path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn spawn_fake_agent(agent_bin: &Path, dir: &Path) -> Child {
    let cfg = dir.join("etc/host.yaml");
    let child = Command::new(agent_bin)
        .args(["-c", "sleep 15", "x", "--config", cfg.to_str().unwrap()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut n = 0;
    while mediaservo_host::upgrade_guard::live_agent_pids_for_dir(dir).is_empty() && n < 100 {
        std::thread::sleep(Duration::from_millis(20));
        n += 1;
    }
    assert!(
        !mediaservo_host::upgrade_guard::live_agent_pids_for_dir(dir).is_empty(),
        "fake agent not visible in /proc"
    );
    child
}

fn stop_fake_agent(mut c: Child) {
    let _ = c.kill();
    let _ = c.wait();
}

fn tree_snapshot(root: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, cur: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let Ok(rd) = std::fs::read_dir(cur) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            if p.is_dir() {
                out.push((rel, Vec::new()));
                walk(root, &p, out);
            } else {
                out.push((rel, std::fs::read(&p).unwrap_or_default()));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

#[test]
fn doctor_compare_json_schema_readonly_redaction_and_identity_modes() {
    let t = tempfile::tempdir().unwrap();
    let old = t.path().join("old");
    let new = t.path().join("new");
    init_instance(&old);
    init_instance(&new);
    let room = format!("doc-room-{}", std::process::id());
    let psk = "super-secret-psk-xyz-123";
    append_signaling(&old, &room, 31991, psk);
    append_signaling(&new, &room, 31992, psk);
    // reuse identity mode
    std::fs::copy(old.join("identity.json"), new.join("identity.json")).unwrap();
    let home = t.path().join("home");
    std::fs::create_dir_all(home.join(".config/systemd/user")).unwrap();
    let new_canon = new.canonicalize().unwrap();
    std::fs::write(
        home.join(".config/systemd/user/custom-new.service"),
        format!(
            "[Service]\nEnvironment=OXMGR_HOME={}\nExecStart=/bin/true\n",
            new_canon.join("run/oxmgr").display()
        ),
    )
    .unwrap();
    let fb = fake_bin(t.path());
    let path_env = std::env::join_paths([fb.clone()]).unwrap();

    let before = (tree_snapshot(&new), tree_snapshot(&old));
    let out = run_host(
        &["doctor", new.to_str().unwrap(), "--compare", old.to_str().unwrap(), "--json"],
        Some(&path_env),
        Some(&home),
        &[],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "stdout={stdout} stderr={stderr}");
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("stdout must be one JSON object");
    assert_eq!(v["schema"], 1);
    assert_eq!(v["ok"], true);
    assert_eq!(v["acceptance"], false);
    assert!(v["checks"].as_array().unwrap().iter().all(|c| c["ok"] == true), "{v}");
    assert!(v["conflicts"].as_array().unwrap().is_empty(), "{v}");
    assert_eq!(v["compare"]["identity"]["mode"], "reuse");
    assert_eq!(v["compare"]["identity"]["enroll_pending"], false);
    assert!(v["compare"]["identity"]["old_device_id"].as_str().unwrap().contains('…'));
    assert!(!stdout.contains("super-secret-psk-xyz-123"), "PSK leaked: {stdout}");
    assert!(!stdout.contains("BEGIN PRIVATE KEY"));
    assert!(v["wait_ready"].is_null());
    let units = v["units"].as_array().unwrap();
    assert!(
        units
            .iter()
            .any(|u| u["name"] == "custom-new.service" && u["owned_by_dir"] == true),
        "owned unit should be reported: {units:?}"
    );
    let after = (tree_snapshot(&new), tree_snapshot(&old));
    assert_eq!(before, after, "doctor --compare --json must be strictly read-only");

    // missing identity in compare mode -> check fails / exit 1
    std::fs::remove_file(new.join("identity.json")).unwrap();
    let out = run_host(
        &["doctor", new.to_str().unwrap(), "--compare", old.to_str().unwrap(), "--json"],
        Some(&path_env),
        Some(&home),
        &[],
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", String::from_utf8_lossy(&out.stdout));
    assert_eq!(v["ok"], false);
    assert_eq!(v["compare"]["identity"]["mode"], "missing");
    let id_check = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "identity")
        .unwrap();
    assert_eq!(id_check["ok"], false);

    // different identity -> enroll_pending true, mode different
    std::fs::write(
        new.join("identity.json"),
        "{\"device_id\": \"msrtc-ffffffffffff\"}",
    )
    .unwrap();
    let out = run_host(
        &["doctor", new.to_str().unwrap(), "--compare", old.to_str().unwrap(), "--json"],
        Some(&path_env),
        Some(&home),
        &[],
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    assert_eq!(v["compare"]["identity"]["mode"], "different");
    assert_eq!(v["compare"]["identity"]["enroll_pending"], true);

    // human mode compare missing identity mentions identity missing
    std::fs::remove_file(new.join("identity.json")).unwrap();
    let out = run_host(
        &["doctor", new.to_str().unwrap(), "--compare", old.to_str().unwrap()],
        Some(&path_env),
        Some(&home),
        &[],
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert_ne!(out.status.code(), Some(0));
    assert!(text.contains("identity missing"), "{text}");
}

#[test]
fn doctor_json_wait_ready_smoke_success_and_timeout_failure() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("inst");
    init_instance(&dir);
    let room = format!("wait-room-{}", std::process::id());
    append_signaling(&dir, &room, free_port(), "test-psk-secret-value");
    let cfg = std::fs::read_to_string(dir.join("etc/host.yaml")).unwrap();
    let expected = mediaservo_host::translate::expected_process_names(&cfg).unwrap();
    std::fs::create_dir_all(dir.join("run/oxmgr")).unwrap();
    std::fs::create_dir_all(dir.join("run/logs")).unwrap();
    let agent_app = format!("{}{}", mediaservo_common::brand::media_brand().app_prefix, "agent");
    let procs: Vec<serde_json::Value> = expected
        .iter()
        .map(|n| serde_json::json!({"name": n, "status": "running", "restart_count": 0}))
        .collect();
    std::fs::write(
        dir.join("run/oxmgr/state.json"),
        serde_json::json!({"processes": procs}).to_string(),
    )
    .unwrap();
    let write_logs = |frames: u64| {
        let ts = chrono::Utc::now().to_rfc3339();
        let line1 = serde_json::json!({
            "timestamp": ts,
            "fields": {"message": "publish status", "stream": "cam0", "frames_encoded": frames, "connected": true}
        });
        let line2 = serde_json::json!({
            "timestamp": ts,
            "fields": {"message": "signaling snapshot", "remote_connected": true}
        });
        // cover all configured stream ids
        let cfg = std::fs::read_to_string(dir.join("etc/host.yaml")).unwrap();
        let streams: Vec<String> = mediaservo_host::translate::stream_configs(&cfg)
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect();
        let mut text = String::new();
        for s in streams {
            text.push_str(&serde_json::json!({
                "timestamp": ts,
                "fields": {"message": "publish status", "stream": s, "frames_encoded": frames, "connected": true}
            }).to_string());
            text.push('\n');
        }
        text.push_str(&line2.to_string());
        text.push('\n');
        let _ = line1;
        std::fs::write(dir.join("run/logs").join(format!("{agent_app}.out.log")), text).unwrap();
    };
    write_logs(10);
    let fb = fake_bin(t.path());
    let path_env = std::env::join_paths([fb.clone()]).unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let d = dir.clone();
    let stop2 = stop.clone();
    let th = std::thread::spawn(move || {
        let mut f = 10u64;
        let cfg = std::fs::read_to_string(d.join("etc/host.yaml")).unwrap();
        let streams: Vec<String> = mediaservo_host::translate::stream_configs(&cfg)
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect();
        let agent_app = format!("{}{}", mediaservo_common::brand::media_brand().app_prefix, "agent");
        while !stop2.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(120));
            f += 3;
            let ts = chrono::Utc::now().to_rfc3339();
            let mut text = String::new();
            for s in &streams {
                text.push_str(&serde_json::json!({
                    "timestamp": ts,
                    "fields": {"message": "publish status", "stream": s, "frames_encoded": f, "connected": true}
                }).to_string());
                text.push('\n');
            }
            text.push_str(&serde_json::json!({
                "timestamp": ts,
                "fields": {"message": "signaling snapshot", "remote_connected": true}
            }).to_string());
            text.push('\n');
            let _ = std::fs::write(
                d.join("run/logs").join(format!("{agent_app}.out.log")),
                text,
            );
        }
    });
    let out = run_host(
        &["doctor", dir.to_str().unwrap(), "--wait-ready", "1", "--json"],
        Some(&path_env),
        None,
        &[],
    );
    stop.store(true, Ordering::SeqCst);
    let _ = th.join();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid json");
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    assert_eq!(v["ok"], true);
    let wr = &v["wait_ready"];
    assert_eq!(wr["requested"], true);
    assert_eq!(wr["seconds"], 1);
    assert_eq!(wr["ok"], true);
    assert_eq!(wr["acceptance"], false);
    assert_eq!(wr["smoke"], true);
    assert!(wr["sample"]["remote_connected"] == true);
    assert!(wr["sample"]["frames"]["cam0"].as_u64().unwrap() > 0);

    // timeout failure: remove processes so roster is missing
    std::fs::write(
        dir.join("run/oxmgr/state.json"),
        serde_json::json!({"processes": []}).to_string(),
    )
    .unwrap();
    let out = run_host(
        &["doctor", dir.to_str().unwrap(), "--wait-ready", "1", "--json"],
        Some(&path_env),
        None,
        &[],
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid json on failure");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(v["ok"], false);
    assert_eq!(v["wait_ready"]["ok"], false);
    assert!(v["wait_ready"]["failed_reason"].as_str().unwrap().contains("timeout"));
    assert_eq!(v["wait_ready"]["acceptance"], false);
    assert_eq!(v["wait_ready"]["smoke"], true);

    // SIGSEGV appended during wait window -> immediate failure JSON, exit 1
    let procs: Vec<serde_json::Value> = expected
        .iter()
        .map(|n| serde_json::json!({"name": n, "status": "running", "restart_count": 0}))
        .collect();
    std::fs::write(
        dir.join("run/oxmgr/state.json"),
        serde_json::json!({"processes": procs}).to_string(),
    )
    .unwrap();
    write_logs(50);
    let d2 = dir.clone();
    let agent_err = dir.join("run/logs").join(format!("{agent_app}.err.log"));
    let th2 = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        let _ = std::fs::write(&agent_err, "msrtc-agent: signal: 11 (SIGSEGV)\n");
        let _ = d2;
    });
    let out = run_host(
        &["doctor", dir.to_str().unwrap(), "--wait-ready", "3", "--json"],
        Some(&path_env),
        None,
        &[],
    );
    let _ = th2.join();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid json on sigsegv");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(v["wait_ready"]["ok"], false);
    assert!(
        v["wait_ready"]["failed_reason"].as_str().unwrap().contains("SIGSEGV"),
        "{v}"
    );
}

#[test]
fn start_preflight_conflict_isolated_same_dir_unknown_occupant() {
    let t = tempfile::tempdir().unwrap();
    let room = format!("start-room-{}", std::process::id());
    let port = free_port();
    let old = t.path().join("old");
    let new = t.path().join("new");
    let iso = t.path().join("iso");
    write_minimal_instance(&old, &room, port, Some("msrtc-111122223333"));
    write_minimal_instance(&new, &room, port, Some("msrtc-111122223333"));
    write_minimal_instance(&iso, &format!("{room}-iso"), free_port(), Some("msrtc-444455556666"));
    let old_cfg_before = std::fs::read(old.join("etc/host.yaml")).unwrap();
    let agent = fake_agent_bin(t.path(), "old");
    let child = spawn_fake_agent(&agent, &old);
    let fb = fake_bin(t.path());
    let path_env = std::env::join_paths([fb.clone()]).unwrap();

    // non-interactive conflict refused, old dir untouched, new dir untouched
    let out = run_host(&["start", new.to_str().unwrap()], Some(&path_env), None, &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "stderr={stderr}");
    assert!(stderr.contains("preflight found conflicting"), "{stderr}");
    assert!(stderr.contains("field=room"), "{stderr}");
    assert!(stderr.contains("field=local_port"), "{stderr}");
    assert!(stderr.contains(&old.display().to_string()), "{stderr}");
    assert!(!new.join("run/oxfile.toml").exists());
    assert_eq!(std::fs::read(old.join("etc/host.yaml")).unwrap(), old_cfg_before);

    // isolated instance not refused (proceeds to core and fails only on missing tokens)
    let out = run_host(&["start", iso.to_str().unwrap()], Some(&path_env), None, &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "stderr={stderr}");
    assert!(!stderr.contains("conflict field="), "isolated must not conflict: {stderr}");

    // same-dir idempotent: fake agent pointing at the same dir must not be a conflict
    let same = t.path().join("same");
    write_minimal_instance(&same, &format!("{room}-same"), free_port(), Some("msrtc-777788889999"));
    let agent2 = fake_agent_bin(t.path(), "same");
    let child2 = spawn_fake_agent(&agent2, &same);
    let out = run_host(&["start", same.to_str().unwrap()], Some(&path_env), None, &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("conflict field="), "same-dir must be idempotent: {stderr}");
    stop_fake_agent(child);
    stop_fake_agent(child2);

    // unknown port occupant refused even with --take-over
    let listen = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let lport = listen.local_addr().unwrap().port();
    let unknown = t.path().join("unknown");
    write_minimal_instance(&unknown, &format!("{room}-unk"), lport, Some("msrtc-aaaabbbbcccc"));
    let out = run_host(
        &["start", unknown.to_str().unwrap(), "--take-over"],
        Some(&path_env),
        None,
        &[],
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "stderr={stderr}");
    assert!(stderr.contains("other_dir=<unknown>"), "{stderr}");
    assert!(stderr.contains("refusing takeover"), "{stderr}");
    drop(listen);
}

fn make_old_host_script(old: &Path, fake_agent: &Path, log: &Path) -> PathBuf {
    let bin = old.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script_path = bin.join(prog());
    let stop_pid = old.join("agent.pid");
    let http_pid = old.join("http.pid");
    let restarted_pid = old.join("restarted-agent.pid");
    let old_port = {
        // read local_port from host.yaml via lib
        let cfg = std::fs::read_to_string(old.join("etc/host.yaml")).unwrap();
        mediaservo_host::translate::signaling_local_port(&cfg).unwrap().unwrap()
    };
    let script = format!(
        r#"#!/bin/bash
echo "$*" >> '{log}'
if [ "$1" = "stop" ]; then
  if [ -f '{stop_pid}' ]; then read -r p < '{stop_pid}'; kill -9 "$p" 2>/dev/null || true; rm -f '{stop_pid}'; fi
  exit 0
fi
if [ "$1" = "start" ]; then
  if [ -f '{fail_marker}' ]; then exit 1; fi
  /usr/bin/setsid /usr/bin/python3 -m http.server {old_port} --bind 127.0.0.1 >/dev/null 2>&1 < /dev/null &
  echo $! > '{http_pid}'
  /usr/bin/setsid '{fake_agent}' -c "/bin/sleep 15" x --config '{old_cfg}' >/dev/null 2>&1 < /dev/null &
  echo $! > '{restarted_pid}'
  /bin/sleep 0.3
  exit 0
fi
exit 0
"#,
        log = log.display(),
        stop_pid = stop_pid.display(),
        http_pid = http_pid.display(),
        restarted_pid = restarted_pid.display(),
        fail_marker = old.join("fail-start").display(),
        old_port = old_port,
        fake_agent = fake_agent.display(),
        old_cfg = old.join("etc/host.yaml").display(),
    );
    write_exec(&script_path, &script);
    script_path
}

fn cleanup_pidfile(p: &Path) {
    if let Ok(s) = std::fs::read_to_string(p)
        && let Ok(pid) = s.trim().parse::<u32>()
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
}

#[test]
fn start_takeover_rollback_restores_old_and_reports_rollback_failure() {
    let t = tempfile::tempdir().unwrap();
    let room = format!("takeover-room-{}", std::process::id());
    let port = free_port();
    let old = t.path().join("old");
    let new = t.path().join("new");
    write_minimal_instance(&old, &room, port, Some("msrtc-111122223333"));
    write_minimal_instance(&new, &room, port, Some("msrtc-444455556666"));
    let old_cfg_before = std::fs::read(old.join("etc/host.yaml")).unwrap();
    let agent = fake_agent_bin(t.path(), "old");
    let old_script_log = t.path().join("old-host.log");
    let fake_for_script = fake_agent_bin(t.path(), "restored");
    make_old_host_script(&old, &fake_for_script, &old_script_log);
    let mut child = spawn_fake_agent(&agent, &old);
    std::fs::write(old.join("agent.pid"), child.id().to_string()).unwrap();
    let fb = fake_bin(t.path());
    let path_env = std::env::join_paths([fb.clone()]).unwrap();

    // new start fails (missing tokens) -> auto rollback restores old via its own start
    let out = run_host(
        &["start", new.to_str().unwrap(), "--take-over"],
        Some(&path_env),
        None,
        &[],
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_ne!(out.status.code(), Some(0), "{combined}");
    assert!(combined.contains("rolling back"), "{combined}");
    assert!(combined.contains("rollback: restored old instance"), "{combined}");
    let calls = std::fs::read_to_string(&old_script_log).unwrap_or_default();
    assert!(calls.contains("stop"), "old stop not called: {calls}");
    assert!(calls.contains("start"), "old start not called: {calls}");
    assert_eq!(
        std::fs::read(old.join("etc/host.yaml")).unwrap(),
        old_cfg_before,
        "old config must stay unchanged"
    );
    let old_pids = mediaservo_host::upgrade_guard::live_agent_pids_for_dir(&old);
    assert!(!old_pids.is_empty(), "old fake agent should be running after rollback");
    let _ = child.wait();
    cleanup_pidfile(&old.join("http.pid"));
    cleanup_pidfile(&old.join("restarted-agent.pid"));

    // rollback failure path: old start exits nonzero -> both states + manual commands, nonzero
    let room2 = format!("{room}-b");
    let old2 = t.path().join("old2");
    let new2 = t.path().join("new2");
    let p2 = free_port();
    write_minimal_instance(&old2, &room2, p2, Some("msrtc-111122223333"));
    write_minimal_instance(&new2, &room2, p2, Some("msrtc-444455556666"));
    std::fs::write(old2.join("fail-start"), "1").unwrap();
    let log2 = t.path().join("old2-host.log");
    let fake2 = fake_agent_bin(t.path(), "restored2");
    make_old_host_script(&old2, &fake2, &log2);
    let agent2 = fake_agent_bin(t.path(), "old2");
    let mut child2 = spawn_fake_agent(&agent2, &old2);
    std::fs::write(old2.join("agent.pid"), child2.id().to_string()).unwrap();
    let out = run_host(
        &["start", new2.to_str().unwrap(), "--take-over"],
        Some(&path_env),
        None,
        &[],
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_ne!(out.status.code(), Some(0), "{combined}");
    assert!(combined.contains("rollback: FAILED"), "{combined}");
    assert!(combined.contains("both states"), "{combined}");
    assert!(combined.contains("manual commands"), "{combined}");
    let _ = child2.wait();
    cleanup_pidfile(&old2.join("http.pid"));
    cleanup_pidfile(&old2.join("restarted-agent.pid"));
}

#[test]
fn stop_disable_autostart_and_startup_pure_registration() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path().join("home");
    let dir = t.path().join("inst");
    std::fs::create_dir_all(home.join(".config/systemd/user")).unwrap();
    write_minimal_instance(&dir, &format!("s12-{}", std::process::id()), free_port(), None);
    let canonical = dir.canonicalize().unwrap();
    let home_pin = canonical.join("run/oxmgr").to_string_lossy().into_owned();
    let ours = home.join(".config/systemd/user/custom-ours.service");
    let foreign = home.join(".config/systemd/user/custom-foreign.service");
    std::fs::write(
        &ours,
        format!("[Service]\nEnvironment=OXMGR_HOME={home_pin}\nExecStart=/bin/true\n"),
    )
    .unwrap();
    std::fs::write(
        &foreign,
        "[Service]\nEnvironment=OXMGR_HOME=/opt/foreign/run/oxmgr\nExecStart=/bin/true\n",
    )
    .unwrap();
    let fb = fake_bin(t.path());
    let path_env = std::env::join_paths([fb.clone()]).unwrap();

    // default stop must not touch units
    let out = run_host(&["stop", dir.to_str().unwrap()], Some(&path_env), Some(&home), &[]);
    assert!(out.status.code() != Some(2));
    assert!(ours.exists(), "default stop touched unit file");
    assert!(foreign.exists());
    let log = std::fs::read_to_string(t.path().join("fakebin.log")).unwrap_or_default();
    assert!(!log.contains("systemctl --user disable"), "default stop disabled unit: {log}");

    // explicit --disable-autostart unregisters only this dir's unit; foreign stays
    let out = run_host(
        &["stop", dir.to_str().unwrap(), "--disable-autostart"],
        Some(&path_env),
        Some(&home),
        &[],
    );
    assert!(out.status.code() != Some(2));
    assert!(!ours.exists(), "owned unit should be unregistered");
    assert!(foreign.exists(), "foreign unit must not be removed");
    let log = std::fs::read_to_string(t.path().join("fakebin.log")).unwrap_or_default();
    assert!(log.contains("systemctl --user disable custom-ours.service"), "{log}");
    assert!(!log.contains("disable custom-foreign.service"), "{log}");
    assert!(std::fs::read_to_string(&foreign).unwrap().contains("/opt/foreign/run/oxmgr"));

    // startup on -> pure registration: unit file written + systemctl enable, no process start
    let out = run_host(&["startup", "on", dir.to_str().unwrap()], Some(&path_env), Some(&home), &[]);
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(0), "{combined}");
    let created = std::fs::read_dir(home.join(".config/systemd/user"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.starts_with(&mediaservo_common::brand::media_brand().unit_prefix))
        .expect("startup on should create the unit file");
    let log = std::fs::read_to_string(t.path().join("fakebin.log")).unwrap_or_default();
    assert!(log.contains("enable"), "startup on should enable unit: {log}");
    assert!(!log.contains("oxmgr apply") && !log.contains("start "), "startup on must not start processes: {log}");

    // startup status healthy via fake systemctl -> exit 0
    let out = run_host(&["startup", "status", dir.to_str().unwrap()], Some(&path_env), Some(&home), &[]);
    let status_out = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(0), "{status_out}");

    // startup off removes unit + disables, foreign remains
    let out = run_host(&["startup", "off", dir.to_str().unwrap()], Some(&path_env), Some(&home), &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!home.join(".config/systemd/user").join(&created).exists());
    assert!(foreign.exists());

    // no-systemd degrade: unit file recreated, PATH without systemctl -> off removes file but exits 1 with explicit degrade
    let unit2 = home.join(".config/systemd/user").join(&created);
    std::fs::write(&unit2, format!("[Service]\nEnvironment=OXMGR_HOME={home_pin}\n")).unwrap();
    let emptybin = t.path().join("emptybin");
    std::fs::create_dir_all(&emptybin).unwrap();
    let out = run_host(
        &["startup", "off", dir.to_str().unwrap()],
        Some(emptybin.as_os_str()),
        Some(&home),
        &[],
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(1), "{combined}");
    assert!(combined.contains("systemd user services unavailable") && combined.contains("degraded"), "{combined}");
    assert!(!unit2.exists(), "unit file should still be removed on degrade");
}
