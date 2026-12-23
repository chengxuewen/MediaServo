//! Local admin CLI: `admin bootstrap`, `admin token issue`, `admin migrate-devices` (M1/M3).
//!
//! Offline operation takes the same instance lock as the daemon. The legacy
//! 365-day setup token printed at startup is removed; bootstrap only works on
//! an empty account registry and never prints a long-lived secret.

use crate::accounts::AccountRegistry;
use crate::instance_lock;
use crate::session::{self, JwtKeySet, TYP_ADMIN_ONCE};
use std::io::Read;
use std::path::{Path, PathBuf};

pub fn admin_dir(config_path: &Path) -> PathBuf {
    let etc = config_path.parent().unwrap_or(Path::new("."));
    etc.parent().unwrap_or(Path::new(".")).to_path_buf()
}

pub fn socket_path_for_config(config_path: &Path) -> PathBuf {
    admin_dir(config_path).join("run").join("admin.sock")
}

pub fn load_config_at(dir: &Path) -> Result<(PathBuf, mediaservo_common::config::ServerConfig), String> {
    let config_path = dir.join("etc").join("server.yaml");
    let cfg = crate::config::load(&config_path).map_err(|e| format!("config: {e}"))?;
    Ok((config_path, cfg))
}

fn accounts_path(config_path: &Path, cfg: &mediaservo_common::config::ServerConfig) -> PathBuf {
    let etc = config_path.parent().unwrap_or(Path::new("."));
    match cfg.accounts_file.as_deref() {
        Some(p) if Path::new(p).is_absolute() => PathBuf::from(p),
        Some(p) => etc.join(p),
        None => etc.join("accounts.yaml"),
    }
}

pub fn default_instance_dir() -> PathBuf {
    if let Ok(d) = std::env::var("MEDIASERVO_INSTANCE_DIR") {
        return PathBuf::from(d);
    }
    if Path::new("etc/server.yaml").exists() {
        return PathBuf::from(".");
    }
    if Path::new(".server/etc/server.yaml").exists() {
        return PathBuf::from(".server");
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(root) = exe.parent().and_then(|p| p.parent())
            && root.join("etc/server.yaml").exists()
        {
            return root.to_path_buf();
        }
    }
    PathBuf::from(".")
}

pub fn dispatch(args: &mut dyn Iterator<Item = String>) -> i32 {
    let mut rest: Vec<String> = args.collect();
    let mut dir = default_instance_dir();
    if let Some(pos) = rest.iter().position(|a| a == "--dir") {
        if pos + 1 >= rest.len() {
            eprintln!("--dir requires a value");
            return 2;
        }
        dir = PathBuf::from(rest.remove(pos + 1));
        rest.remove(pos);
    }
    let mut args = rest.into_iter();
    let Some(sub) = args.next() else {
        eprintln!("usage: admin bootstrap [--username <name>] | admin token issue --subject <admin> --ttl <secs> | admin break-glass <create|password|credential|token|revoke> --username <name> [--ttl <secs>] | admin migrate-devices [--dry-run]");
        return 2;
    };
    match sub.as_str() {
        "bootstrap" => cmd_bootstrap(&dir, &mut args),
        "break-glass" => cmd_break_glass(&dir, &mut args),
        "migrate-devices" => cmd_migrate_devices(&dir, &mut args),
        "token" => {
            let Some(action) = args.next() else {
                eprintln!("usage: admin token issue --subject <admin> --ttl <secs>");
                return 2;
            };
            if action != "issue" {
                eprintln!("unknown admin token action: {action}");
                return 2;
            }
            cmd_token_issue(&dir, &mut args)
        }
        other => {
            eprintln!("unknown admin subcommand: {other}");
            2
        }
    }
}

fn cmd_bootstrap(dir: &Path, args: &mut dyn Iterator<Item = String>) -> i32 {
    let mut username = "admin".to_string();
    let mut password_from_stdin = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--username" => {
                let Some(v) = args.next() else { eprintln!("--username requires a value"); return 2 };
                username = v;
            }
            "--password-stdin" => password_from_stdin = true,
            other => {
                eprintln!("unknown bootstrap argument: {other}");
                return 2;
            }
        }
    }
    let (config_path, cfg) = match load_config_at(dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let accounts_path = accounts_path(&config_path, &cfg);
    let _lock = match instance_lock::acquire(&instance_lock::lock_path_for_config(&config_path)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let registry = match AccountRegistry::load(&accounts_path) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("accounts: {e}");
            return 1;
        }
    };
    if !registry.is_empty() {
        eprintln!("bootstrap refused: account registry {} is not empty", accounts_path.display());
        return 1;
    }
    let password = match std::env::var("MEDIASERVO_BOOTSTRAP_PASSWORD") {
        Ok(p) if !p.is_empty() => p,
        _ => {
            let _ = password_from_stdin;
            let mut line = String::new();
            eprint!("password for {username} (read from stdin): ");
            if std::io::stdin().read_line(&mut line).is_err() {
                eprintln!("failed to read password");
                return 1;
            }
            line.trim_end_matches(['\r', '\n']).to_string()
        }
    };
    if let Err(e) = registry.bootstrap_admin(&username, &password) {
        eprintln!("bootstrap failed: {e:?}");
        return 1;
    }
    if let Err(e) = registry.save(&accounts_path) {
        eprintln!("bootstrap save failed: {e}");
        return 1;
    }
    crate::audit::log_event(crate::audit::AuditEvent::AccountCreated {
        username: username.clone(),
        actor: "local-bootstrap".into(),
        role: "admin".into(),
    });
    println!("bootstrapped first admin account '{username}' in {}", accounts_path.display());
    0
}

fn cmd_migrate_devices(dir: &Path, args: &mut dyn Iterator<Item = String>) -> i32 {
    let mut dry_run = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--dry-run" => dry_run = true,
            other => {
                eprintln!("unknown migrate-devices argument: {other}");
                return 2;
            }
        }
    }
    let (config_path, cfg) = match load_config_at(dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let etc = config_path.parent().unwrap_or(Path::new("."));
    let devices_path = match cfg.devices_file.as_deref() {
        Some(p) if Path::new(p).is_absolute() => PathBuf::from(p),
        Some(p) => etc.join(p),
        None => etc.join("devices.yaml"),
    };
    let enrollment_path = etc.join("enrollment.yaml");
    let _lock = match instance_lock::acquire(&instance_lock::lock_path_for_config(&config_path)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let raw = match std::fs::read_to_string(&devices_path) {
        Ok(s) => s,
        Err(e) => {
            if e.kind() == std::io::ErrorKind::NotFound {
                println!("no devices.yaml at {} (nothing to migrate)", devices_path.display());
                return 0;
            }
            eprintln!("read {}: {e}", devices_path.display());
            return 1;
        }
    };
    let mut doc: serde_yaml::Value = match serde_yaml::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("parse {}: {e}", devices_path.display());
            return 1;
        }
    };
    let legacy_ids: Vec<String> = doc
        .get("devices")
        .and_then(|d| d.as_mapping())
        .map(|m| {
            m.iter()
                .filter(|(_, v)| v.get("secret_hash").is_some()) // gate-no-psk-allow: D1.3 legacy migration error handling
                .filter_map(|(k, _)| k.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if legacy_ids.is_empty() {
        println!("no legacy secret_hash devices in {} (idempotent no-op)", devices_path.display()); // gate-no-psk-allow: D1.3 legacy migration error handling
        return 0;
    }
    println!("legacy secret_hash devices to migrate: {}", legacy_ids.len()); // gate-no-psk-allow: D1.3 legacy migration error handling
    for id in &legacy_ids {
        println!("  - {id}");
    }
    if dry_run {
        println!("dry-run: no files written; re-run without --dry-run to stage awaiting entries and issue pre-bound enrollment tokens");
        return 0;
    }
    let registry = match crate::enrollment::EnrollmentRegistry::load(&enrollment_path) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("enrollment registry: {e}");
            return 1;
        }
    };
    let mut issued = Vec::new();
    for id in &legacy_ids {
        match registry.issue(
            1,
            crate::enrollment::PREBOUND_TTL_SECS,
            Some(id),
            Some("migrate-devices"),
        ) {
            Ok(v) => issued.extend(v),
            Err(e) => {
                eprintln!("issue token for {id}: {e:?}");
                return 1;
            }
        }
    }
    if let Err(e) = registry.save(&enrollment_path) {
        eprintln!("save {}: {e}", enrollment_path.display());
        return 1;
    }
    // Rewrite devices.yaml: drop the legacy hash key, mark awaiting (no key until re-enroll).
    if let Some(devices) = doc.get_mut("devices").and_then(|d| d.as_mapping_mut()) {
        for id in &legacy_ids {
            if let Some(entry) = devices.get_mut(serde_yaml::Value::String(id.clone())) {
                if let Some(map) = entry.as_mapping_mut() {
                    map.remove(serde_yaml::Value::String("secret_hash".into())); // gate-no-psk-allow: D1.3 legacy migration error handling
                    map.insert(serde_yaml::Value::String("status".into()), serde_yaml::Value::String("awaiting".into()));
                }
            }
        }
    }
    let out = match serde_yaml::to_string(&doc) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("serialize devices: {e}");
            return 1;
        }
    };
    if let Err(e) = crate::secure_fs::secure_write(&devices_path, out.as_bytes()) {
        eprintln!("write {}: {e}", devices_path.display());
        return 1;
    }
    println!("devices.yaml updated: legacy entries now status=awaiting (old shared secrets no longer accepted)");
    println!("one-time pre-bound enrollment tokens (shown once; TTL 7d):");
    println!("{}", crate::enrollment::EnrollmentRegistry::issued_csv(&issued));
    println!("next: install 0.2.0 on each host, run `mediaservo-host enroll --token-file <file>` (do not pass tokens on argv); then verify in admin Devices");
    0
}

fn cmd_token_issue(dir: &Path, args: &mut dyn Iterator<Item = String>) -> i32 {
    let mut subject: Option<String> = None;
    let mut ttl: u64 = 900;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--subject" => {
                let Some(v) = args.next() else { eprintln!("--subject requires a value"); return 2 };
                subject = Some(v);
            }
            "--ttl" => {
                let Some(v) = args.next() else { eprintln!("--ttl requires a value"); return 2 };
                match v.parse::<u64>() {
                    Ok(n) => ttl = n,
                    Err(_) => {
                        eprintln!("--ttl must be seconds");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("unknown token issue argument: {other}");
                return 2;
            }
        }
    }
    let Some(subject) = subject else {
        eprintln!("--subject is required");
        return 2;
    };
    if ttl == 0 || ttl > 24 * 3600 {
        eprintln!("--ttl must be 1..=86400 seconds");
        return 2;
    }
    let (config_path, cfg) = match load_config_at(dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let accounts_path = accounts_path(&config_path, &cfg);
    let _lock = match instance_lock::acquire(&instance_lock::lock_path_for_config(&config_path)) {
        Ok(l) => Some(l),
        Err(e) => {
            // Server is running: use the local controlled Unix socket (SO_PEERCRED checked server-side).
            let sock = socket_path_for_config(&config_path);
            if let Ok(mut stream) = std::os::unix::net::UnixStream::connect(&sock) {
                use std::io::{BufRead, BufReader, Write};
                let req = serde_json::json!({"subject": subject, "ttl": ttl});
                if writeln!(stream, "{}", req).is_err() {
                    eprintln!("local admin socket write failed");
                    return 1;
                }
                let mut line = String::new();
                if BufReader::new(stream).read_line(&mut line).is_err() {
                    eprintln!("local admin socket read failed");
                    return 1;
                }
                let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap_or_default();
                if let Some(tok) = v.get("token").and_then(|x| x.as_str()) {
                    println!("{tok}");
                    return 0;
                }
                eprintln!("{}", v.get("error").and_then(|x| x.as_str()).unwrap_or("token issue failed"));
                return 1;
            }
            eprintln!("{e}");
            return 1;
        }
    };
    let registry = match AccountRegistry::load(&accounts_path) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("accounts: {e}");
            return 1;
        }
    };
    let Some(identity) = registry.lookup_identity(&subject) else {
        eprintln!("token issue refused: subject '{subject}' does not exist");
        return 1;
    };
    if identity.role.as_str() != "admin" {
        eprintln!("token issue refused: subject '{subject}' is not an admin");
        return 1;
    }
    let keys = match JwtKeySet::from_config(&cfg) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("keys: {e}");
            return 1;
        }
    };
    let (claims, token) = match session::issue_session_token(
        &keys,
        &subject,
        "admin",
        Some(identity.vehicles),
        registry.auth_version(&subject),
        TYP_ADMIN_ONCE,
        ttl,
    ) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("token sign failed: {e}");
            return 1;
        }
    };
    // Persist the one-time jti ledger (0600) so the daemon can enforce single use.
    let dir_root = admin_dir(&config_path);
    let ledger_path = dir_root.join("run").join("admin_once_jti.json");
    let mut ledger: std::collections::HashMap<String, u64> = std::fs::read_to_string(&ledger_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if let Some(jti) = &claims.jti {
        ledger.insert(jti.clone(), claims.exp as u64);
    }
    if let Some(parent) = ledger_path.parent() {
        let _ = crate::secure_fs::ensure_private_dir(parent);
    }
    if let Err(e) = serde_json::to_vec_pretty(&ledger)
        .map_err(|e| e.to_string())
        .and_then(|bytes| crate::secure_fs::secure_write(&ledger_path, &bytes).map_err(|e| e.to_string()))
    {
        eprintln!("failed to persist one-time token ledger: {e}");
        return 1;
    }
    println!("{token}");
    0
}


fn read_bg_password() -> Result<String, String> {
    if let Ok(p) = std::env::var("MEDIASERVO_BREAK_GLASS_PASSWORD")
        && !p.is_empty()
    {
        return Ok(p);
    }
    eprint!("break-glass password (read from stdin): ");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).map_err(|e| format!("failed to read password: {e}"))?;
    let p = line.trim_end_matches(['\r', '\n']).to_string();
    if p.is_empty() {
        return Err("password required".into());
    }
    Ok(p)
}

fn parse_bg_user_ttl(
    args: &mut dyn Iterator<Item = String>,
    default_ttl: u64,
) -> Result<(String, u64), String> {
    let mut username: Option<String> = None;
    let mut ttl = default_ttl;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--username" => {
                let Some(v) = args.next() else { return Err("--username requires a value".into()) };
                username = Some(v);
            }
            "--ttl" => {
                let Some(v) = args.next() else { return Err("--ttl requires a value".into()) };
                ttl = v.parse::<u64>().map_err(|_| "--ttl must be seconds".to_string())?;
            }
            "--password-stdin" => {}
            other => return Err(format!("unknown break-glass argument: {other}")),
        }
    }
    let username = username.ok_or_else(|| "--username is required".to_string())?;
    Ok((username, ttl))
}

fn cmd_break_glass(dir: &Path, args: &mut dyn Iterator<Item = String>) -> i32 {
    let Some(sub) = args.next() else {
        eprintln!("usage: admin break-glass <create|password|credential|token|revoke> --username <name> [--ttl <secs>]");
        return 2;
    };
    match sub.as_str() {
        "create" => bg_create(dir, args),
        "password" => bg_password(dir, args),
        "credential" => bg_credential(dir, args),
        "token" => bg_token(dir, args),
        "revoke" => bg_revoke(dir, args),
        other => {
            eprintln!("unknown break-glass subcommand: {other}");
            2
        }
    }
}

fn bg_create(dir: &Path, args: &mut dyn Iterator<Item = String>) -> i32 {
    let (username, _) = match parse_bg_user_ttl(args, 0) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let (config_path, cfg) = match load_config_at(dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let accounts_path = accounts_path(&config_path, &cfg);
    let _lock = match instance_lock::acquire(&instance_lock::lock_path_for_config(&config_path)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let registry = match AccountRegistry::load(&accounts_path) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("accounts: {e}");
            return 1;
        }
    };
    let password = match read_bg_password() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    if let Err(e) = registry.create_break_glass_account(&username, &password) {
        eprintln!("break-glass create failed: {e:?}");
        return 1;
    }
    if let Err(e) = registry.save(&accounts_path) {
        eprintln!("break-glass save failed: {e}");
        return 1;
    }
    crate::audit::log_event(crate::audit::AuditEvent::AccountCreated {
        username: username.clone(),
        actor: "cli-break-glass".into(),
        role: "admin".into(),
    });
    eprintln!("created break-glass admin '{username}' in {}", accounts_path.display());
    eprintln!("next: `admin break-glass credential --username {username}` (one-time browser credential)");
    0
}

fn bg_password(dir: &Path, args: &mut dyn Iterator<Item = String>) -> i32 {
    let (username, _) = match parse_bg_user_ttl(args, 0) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let (config_path, cfg) = match load_config_at(dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let accounts_path = accounts_path(&config_path, &cfg);
    let _lock = match instance_lock::acquire(&instance_lock::lock_path_for_config(&config_path)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let registry = match AccountRegistry::load(&accounts_path) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("accounts: {e}");
            return 1;
        }
    };
    let password = match read_bg_password() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    if let Err(e) = registry.reset_break_glass_password(&username, &password) {
        eprintln!("break-glass password rotation failed: {e:?}");
        return 1;
    }
    if let Err(e) = registry.save(&accounts_path) {
        eprintln!("break-glass save failed: {e}");
        return 1;
    }
    crate::audit::log_event(crate::audit::AuditEvent::AccountUpdated {
        username: username.clone(),
        actor: "cli-break-glass".into(),
    });
    eprintln!("rotated break-glass password for '{username}'");
    0
}

fn bg_state_path(config_path: &Path) -> PathBuf {
    admin_dir(config_path).join("run").join("break_glass.json")
}

fn bg_credential(dir: &Path, args: &mut dyn Iterator<Item = String>) -> i32 {
    let (username, ttl) = match parse_bg_user_ttl(args, crate::break_glass::BG_DEFAULT_TTL_SECS) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let (config_path, cfg) = match load_config_at(dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let accounts_path = accounts_path(&config_path, &cfg);
    let registry = match AccountRegistry::load(&accounts_path) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("accounts: {e}");
            return 1;
        }
    };
    match registry.lookup_identity(&username) {
        Some(id) if id.role.as_str() == "admin" && registry.is_break_glass(&username) => {}
        _ => {
            eprintln!("credential refused: '{username}' is not a break-glass admin");
            return 1;
        }
    }
    let path = bg_state_path(&config_path);
    let runtime = match crate::break_glass::BreakGlassRuntime::load(Some(path)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("break-glass state: {e}");
            return 1;
        }
    };
    let now = session::now_secs();
    match runtime.issue_credential(&username, ttl, now) {
        Ok(token) => {
            eprintln!(
                "one-time break-glass credential issued for '{username}' (ttl {ttl}s, shown once; use it or lose it)"
            );
            println!("{token}");
            0
        }
        Err(e) => {
            eprintln!("credential issue failed: {e}");
            1
        }
    }
}

fn bg_revoke(dir: &Path, args: &mut dyn Iterator<Item = String>) -> i32 {
    let (username, _) = match parse_bg_user_ttl(args, 0) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let (config_path, _cfg) = match load_config_at(dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let runtime = match crate::break_glass::BreakGlassRuntime::load(Some(bg_state_path(&config_path))) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("break-glass state: {e}");
            return 1;
        }
    };
    match runtime.revoke(&username) {
        Ok(n) => {
            eprintln!("revoked {n} unused break-glass credential(s) for '{username}'");
            0
        }
        Err(e) => {
            eprintln!("revoke failed: {e}");
            1
        }
    }
}

fn bg_token(dir: &Path, args: &mut dyn Iterator<Item = String>) -> i32 {
    let (username, ttl) = match parse_bg_user_ttl(args, crate::break_glass::BG_DEFAULT_TTL_SECS) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    if ttl == 0 || ttl > crate::break_glass::BG_MAX_TTL_SECS {
        eprintln!("--ttl must be 1..={} seconds", crate::break_glass::BG_MAX_TTL_SECS);
        return 2;
    }
    if ttl > crate::break_glass::BG_DEFAULT_TTL_SECS {
        eprintln!(
            "warning: break-glass token ttl {ttl}s exceeds the recommended <= {}s (AU-D17)",
            crate::break_glass::BG_DEFAULT_TTL_SECS
        );
    }
    let (config_path, cfg) = match load_config_at(dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let accounts_path = accounts_path(&config_path, &cfg);
    let registry = match AccountRegistry::load(&accounts_path) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("accounts: {e}");
            return 1;
        }
    };
    match registry.lookup_identity(&username) {
        Some(id) if id.role.as_str() == "admin" && registry.is_break_glass(&username) => {}
        _ => {
            eprintln!("token refused: '{username}' is not a break-glass admin");
            return 1;
        }
    }
    // Server running -> use the same-uid local admin socket (registers one-time jti in-process).
    if let Err(e) = instance_lock::acquire(&instance_lock::lock_path_for_config(&config_path)) {
        let sock = socket_path_for_config(&config_path);
        match std::os::unix::net::UnixStream::connect(&sock) {
            Ok(mut stream) => {
                use std::io::{BufRead, BufReader, Write};
                let req = serde_json::json!({"subject": username, "ttl": ttl});
                if writeln!(stream, "{}", req).is_err() {
                    eprintln!("local admin socket write failed");
                    return 1;
                }
                let mut line = String::new();
                if BufReader::new(stream).read_line(&mut line).is_err() {
                    eprintln!("local admin socket read failed");
                    return 1;
                }
                let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap_or_default();
                if let Some(tok) = v.get("token").and_then(|x| x.as_str()) {
                    println!("{tok}");
                    return 0;
                }
                eprintln!("{}", v.get("error").and_then(|x| x.as_str()).unwrap_or("token issue failed"));
                return 1;
            }
            Err(_) => {
                eprintln!("{e}");
                return 1;
            }
        }
    }
    let keys = match JwtKeySet::from_config(&cfg) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("keys: {e}");
            return 1;
        }
    };
    let (claims, token) = match session::issue_session_token(
        &keys,
        &username,
        "admin",
        Some(registry.lookup_identity(&username).map(|i| i.vehicles).unwrap_or_default()),
        registry.auth_version(&username),
        TYP_ADMIN_ONCE,
        ttl,
    ) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("token sign failed: {e}");
            return 1;
        }
    };
    let ledger_path = admin_dir(&config_path).join("run").join("admin_once_jti.json");
    let mut ledger: std::collections::HashMap<String, u64> = std::fs::read_to_string(&ledger_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if let Some(jti) = &claims.jti {
        ledger.insert(jti.clone(), claims.exp as u64);
    }
    if let Some(parent) = ledger_path.parent() {
        let _ = crate::secure_fs::ensure_private_dir(parent);
    }
    if let Err(e) = serde_json::to_vec_pretty(&ledger)
        .map_err(|e| e.to_string())
        .and_then(|bytes| crate::secure_fs::secure_write(&ledger_path, &bytes).map_err(|e| e.to_string()))
    {
        eprintln!("failed to persist one-time token ledger: {e}");
        return 1;
    }
    println!("{token}");
    0
}

#[cfg(unix)]
fn peer_uid(stream: &std::os::unix::net::UnixStream) -> Option<u32> {
    use std::os::unix::io::AsRawFd;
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
    (rc == 0).then_some(cred.uid)
}

/// Spawn the local admin control socket (0600, same-uid SO_PEERCRED checked).
pub fn spawn_control_socket(
    config_path: &Path,
    accounts: std::sync::Arc<AccountRegistry>,
    auth: std::sync::Arc<crate::session::AuthRuntime>,
) -> Result<(), String> {
    let sock = socket_path_for_config(config_path);
    if let Some(parent) = sock.parent() {
        crate::secure_fs::ensure_private_dir(parent).map_err(|e| e.to_string())?;
    }
    if let Ok(meta) = std::fs::symlink_metadata(&sock) {
        if meta.file_type().is_symlink() {
            return Err("admin socket path is a symlink".into());
        }
        let _ = std::fs::remove_file(&sock);
    }
    let listener = std::os::unix::net::UnixListener::bind(&sock)
        .map_err(|e| format!("bind {}: {e}", sock.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    std::thread::Builder::new()
        .name("admin-control-socket".into())
        .spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut stream) = conn else { break };
                if peer_uid(&stream) != Some(unsafe { libc::geteuid() }) {
                    drop(stream);
                    continue;
                }
                use std::io::{BufRead, BufReader, Write};
                let mut line = String::new();
                let resp = match BufReader::new(&stream).read_line(&mut line) {
                    Ok(0) | Err(_) => serde_json::json!({"error": "bad request"}),
                    Ok(_) => match serde_json::from_str::<serde_json::Value>(line.trim()) {
                        Err(_) => serde_json::json!({"error": "invalid JSON"}),
                        Ok(v) => {
                            let subject = v.get("subject").and_then(|x| x.as_str()).unwrap_or("");
                            let ttl = v.get("ttl").and_then(|x| x.as_u64()).unwrap_or(900);
                            if ttl == 0 || ttl > 86400 {
                                serde_json::json!({"error": "ttl must be 1..=86400"})
                            } else {
                                match (accounts.lookup_identity(subject), accounts.auth_version(subject)) {
                                    (Some(identity), Some(ver)) if identity.role.as_str() == "admin" => {
                                        match crate::session::issue_session_token(
                                            &auth.keys,
                                            subject,
                                            "admin",
                                            Some(identity.vehicles),
                                            Some(ver),
                                            crate::session::TYP_ADMIN_ONCE,
                                            ttl,
                                        ) {
                                            Ok((claims, token)) => {
                                                if let Some(jti) = claims.jti.as_deref() {
                                                    auth.sessions.register_admin_once(jti, claims.exp as u64);
                                                }
                                                crate::audit::log_event(crate::audit::AuditEvent::AuthSuccess {
                                                    peer_id: format!("admin-once:{subject}"),
                                                    device_id: None,
                                                });
                                                serde_json::json!({"token": token, "expires_in_secs": ttl})
                                            }
                                            Err(e) => serde_json::json!({"error": e}),
                                        }
                                    }
                                    _ => serde_json::json!({"error": "subject missing or not an admin"}),
                                }
                            }
                        }
                    },
                };
                let _ = writeln!(stream, "{}", resp);
            }
        })
        .map_err(|e| format!("spawn admin socket thread: {e}"))?;
    Ok(())
}

/// Read a token file for CLI use: must be a regular 0600 file, not a symlink.
pub fn read_token_file(path: &Path) -> Result<String, String> {
    crate::secure_fs::check_private_file(path)?;
    let mut s = String::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .read_to_string(&mut s)
        .map_err(|e| e.to_string())?;
    Ok(s.trim().to_string())
}

/// Helper used by tests/main to load persisted one-time jtis.
pub fn load_admin_once_jtis(config_path: &Path) -> std::collections::HashMap<String, u64> {
    let ledger_path = admin_dir(config_path).join("run").join("admin_once_jti.json");
    std::fs::read_to_string(ledger_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
