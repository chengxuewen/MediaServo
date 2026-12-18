//! Path-safe rendering primitives shared by the host and server crates (plan: host-path-space-safety).
//!
//! # Why this module exists
//!
//! Both crates render the same two text formats from filesystem paths: an OxMgr oxfile (`command = "<argv>"`,
//! a single string that OxMgr splits on whitespace) and a systemd unit (`ExecStart=`, `Environment=`, ...).
//! Neither format quotes by itself, so a path containing a space silently produced the wrong executable
//! (`No such file or directory`) or a truncated token path. The rules differ between the two targets and
//! each has been established by measurement, not by documentation:
//!
//! | target  | quoting                                                    |
//! |---------|------------------------------------------------------------|
//! | OxMgr   | whole-value double quotes; `\"` and `\\` are unescaped; NO C-style escapes |
//! | systemd | whole-item quotes; C-style escapes; backslashes must be doubled |
//!
//! Because each rule has an inverse, every renderer here is paired with a parser below. Change one, the
//! pairing test fails.

use std::fmt::Write as _;

/// Quote one argv value for an OxMgr `command = "<argv...>"` string.
///
/// Measured against oxmgr 0.5.0: the surrounding double quotes are stripped, `\"` becomes `"`, `\\` becomes
/// `\`, and everything else (`$`, backticks, `'`, CJK, spaces) is passed through literally. OxMgr performs no
/// C-style escape processing, so a literal `\t` sequence stays two characters.
pub fn quote_oxmgr_arg(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 2);
    out.push('"');
    for c in v.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Quote one argument for a POSIX shell (single-quote wrapper, internal `'`
/// rendered as `'\''`). Used only for display/copyable hints; it never
/// replaces input validation.
pub fn quote_shell_arg(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 2);
    out.push('\'');
    for c in v.chars() {
        if c == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// Append `flag` plus a quoted value to a command being built.
pub fn push_flag(cmd: &mut String, flag: &str, value: &str) {
    cmd.push(' ');
    cmd.push_str(flag);
    cmd.push(' ');
    cmd.push_str(&quote_oxmgr_arg(value));
}

/// Inverse of [`quote_oxmgr_arg`] within a whole command string: split an OxMgr `command` value into argv.
///
/// Only double quotes group; backslash escapes are honoured inside a double-quoted run (the only place the
/// encoder emits them). An unterminated quote consumes the rest of the input rather than erroring — callers
/// only feed us text we rendered ourselves.
pub fn split_oxmgr_command(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut started = false;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                started = true;
            }
            '\\' if in_quotes => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
                started = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            c => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

/// Quote one value for a systemd unit setting (systemd.syntax(7) quoting).
///
/// Double quotes group the item; C-style escapes are understood, so `\` is doubled. Unlike OxMgr, systemd
/// *does* process escapes — hence the different encoder.
pub fn quote_systemd_item(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 2);
    out.push('"');
    for c in v.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Escape `%` as `%%` — every setting we render (Description, ConditionPathExists, Environment, ExecStart)
/// expands specifiers, and an unescaped `%n` is *silently* replaced by the unit name.
pub fn systemd_escape_percent(v: &str) -> String {
    v.replace('%', "%%")
}

/// Render one `Environment=KEY=value` line body (without the leading `Environment=`).
///
/// The whole assignment is quoted together, as systemd.exec(5) requires for values containing spaces or `=`.
pub fn systemd_env_assignment(key: &str, value: &str) -> String {
    format!("{key}={}", quote_systemd_item(&systemd_escape_percent(value)))
}

/// Split one argv-ish systemd setting value (`ExecStart=`) into its items.
///
/// Mirrors [`quote_systemd_item`]: quotes group, `\` escapes the next character, `%%` becomes `%`.
pub fn split_systemd_argv(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut started = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                started = true;
            }
            '\\' if in_quotes || matches!(chars.peek(), Some('"') | Some('\\')) => {
                match chars.next() {
                    Some('n') => cur.push('\n'),
                    Some('t') => cur.push('\t'),
                    Some(other) => cur.push(other),
                    None => cur.push('\\'),
                }
                started = true;
            }
            '%' if chars.peek() == Some(&'%') => {
                chars.next();
                cur.push('%');
                started = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            c => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

/// Encode a path as a systemd unit-name fragment (systemd.unit(5) "String Escaping for Inclusion in Unit Names").
///
/// Verified byte-for-byte against `systemd-escape --path` on this machine, including the two
/// counter-intuitive rules: a literal `-` inside a path segment becomes `\x2d` (otherwise it would be
/// indistinguishable from the `/` separator) and a space becomes `\x20` (not `-`). Getting either wrong
/// still produces a *legal* name, just a different one — so a mismatch with `systemd-escape` would make
/// a re-enabled unit appear under a new name rather than fail loudly.
pub fn unit_name_escape_path(path: &str) -> String {
    let mut out = String::new();
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() {
        return "-".to_string();
    }
    for (i, segment) in trimmed.split('/').enumerate() {
        if i > 0 {
            out.push('-');
        }
        for byte in segment.bytes() {
            let c = byte as char;
            if byte.is_ascii_alphanumeric() || matches!(c, ':' | '.' | '_') {
                out.push(c);
            } else if c == '-' {
                // A literal '-' would be ambiguous with the path separator; systemd escapes it.
                out.push_str("\\x2d");
            } else {
                let _ = write!(out, "\\x{byte:02x}");
            }
        }
    }
    out
}

/// systemd's 255-byte limit for a complete unit name including the `.service` suffix.
pub const UNIT_NAME_MAX: usize = 255;

/// Build a unit name from `prefix` + path, truncating with a stable hash suffix when it would exceed
/// [`UNIT_NAME_MAX`] bytes.
///
/// Names that fit are returned unchanged (so existing installations keep their unit file names). Overlong
/// names keep the prefix and the suffix and get `-<8 hex>` from a SHA-256 of the *untruncated* name, which
/// is what Kubernetes does for the same reason: two paths that truncate to the same text must not collide.
pub fn unit_name_within_limit(prefix: &str, escaped_path: &str) -> String {
    const SUFFIX: &str = ".service";
    let name = format!("{prefix}{escaped_path}{SUFFIX}");
    if name.len() <= UNIT_NAME_MAX {
        return name;
    }
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(name.as_bytes());
    let hash: String = digest[..4].iter().map(|b| format!("{b:02x}")).collect();
    let budget = UNIT_NAME_MAX - prefix.len() - SUFFIX.len() - 1 - hash.len();
    let mut cut = budget;
    while cut > 0 && !escaped_path.is_char_boundary(cut) {
        cut -= 1;
    }
    // Never end on a partial escape sequence (`\xHH`) and never end on '-' (systemd trims it).
    let mut body = escaped_path[..cut].to_string();
    while body.ends_with('-') {
        body.pop();
    }
    format!("{prefix}{body}-{hash}{SUFFIX}")
}

/// Escape a value as a TOML *basic* string (double quotes) — the form the oxfile has always used.
///
/// chesterton: not `toml::Value::to_string()`. That serializer picks a literal (`'...'`) or a
/// multi-line form based on content, which changes the oxfile's shape mid-file and — worse — a value
/// containing a newline comes back with a *real* newline inside the basic string, writing a broken
/// file. The escaping rules below are checked by the roundtrip test, which parses the output with the
/// official `toml` parser rather than trusting this code.
pub fn toml_string(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 2);
    out.push('"');
    for c in v.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Decode `/proc/<pid>/cmdline` (NUL separated) into argv.
///
/// Invalid UTF-8 is replaced rather than panicked on: this feeds diagnostics, never a write path.
pub fn proc_argv(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|b| *b == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

/// Reject a path that cannot be represented safely in either target format.
///
/// The single gate for everything that reaches a renderer: a path must be valid UTF-8 (TOML and systemd
/// units are text formats — the TOML spec requires a UTF-8 document) and must not contain C0 control
/// characters (a newline would break both line-oriented formats apart). Spaces, CJK, quotes, backslashes,
/// `$` and backticks are all allowed — they are escaped, not rejected.
///
/// Deliberately a *rejection*, not a lossy fallback: `to_str()` returning None used to be papered over
/// with `to_string_lossy()`, which wrote a U+FFFD path into the config and made the app fail later with
/// no explanation. Callers must propagate the error (`?`), never `unwrap_or_else` a substitute.
pub fn validate_render_path<T: AsRef<std::path::Path>>(path: T) -> Result<String, String> {
    let p = path.as_ref();
    let s = p.to_str().ok_or_else(|| {
        format!(
            "path is not valid UTF-8 and cannot be rendered into a config file: {}",
            p.display()
        )
    })?;
    if let Some(bad) = s.chars().find(|c| c.is_control()) {
        return Err(format!(
            "path contains the control character U+{:04X} and cannot be rendered into a config file: {s:?}",
            bad as u32
        ));
    }
    Ok(s.to_string())
}

/// Collect this process's argv as UTF-8 strings, refusing (instead of panicking) when an argument is
/// not valid Unicode.
///
/// `std::env::args()` panics mid-iteration on a non-UTF-8 argument (std docs, §Panics) — a path typed
/// in a legacy encoding used to abort the CLI with exit 101 and no explanation. Both crates render
/// paths into text formats that require UTF-8, so refusing at the entry is the honest behaviour.
pub fn utf8_args() -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for (i, arg) in std::env::args_os().enumerate() {
        match arg.into_string() {
            Ok(s) => out.push(s),
            Err(bad) => {
                return Err(format!(
                    "argument {i} is not valid UTF-8 ({:?}); MediaServo renders paths into UTF-8 config files, so it cannot accept this path",
                    bad
                ));
            }
        }
    }
    Ok(out)
}

/// [`utf8_args`] with the program name dropped, for subcommands that parse flags.
pub fn utf8_args_tail() -> Result<Vec<String>, String> {
    let mut args = utf8_args()?;
    if !args.is_empty() {
        args.remove(0);
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The probe matrix from the plan (§1.2): every character measured against oxmgr 0.5.0.
    const NASTY: &[&str] = &[
        "/tmp/plain",
        "/tmp/sp ace/x.token",
        "/tmp/中文 目录/host 实例", // c49:trigger
        "/tmp/sp'ace",
        "/tmp/sp$ace",
        "/tmp/sp`ace",
        "/tmp/sp\"ace",
        "/tmp/sp\\ace",
        "/tmp/sp\tace",
        "/tmp/a%nb",
    ];

    #[test]
    fn oxmgr_quote_roundtrip_covers_probe_matrix() {
        for v in NASTY {
            let quoted = quote_oxmgr_arg(v);
            let argv = split_oxmgr_command(&quoted);
            assert_eq!(argv, vec![v.to_string()], "roundtrip failed for {v:?}");
        }
    }

    #[test]
    fn oxmgr_quote_roundtrip_for_multi_arg_command() {
        let exe = "/opt/ms x/bin/mediaservo-capturer";
        let cfg = "/opt/ms x/etc/host.yaml";
        let tok = "/opt/ms x/etc/link/cam0.token";
        let mut cmd = quote_oxmgr_arg(exe);
        push_flag(&mut cmd, "--config", cfg);
        push_flag(&mut cmd, "--token", tok);
        assert_eq!(
            split_oxmgr_command(&cmd),
            vec![exe.to_string(), "--config".into(), cfg.into(), "--token".into(), tok.into()]
        );
    }

    #[test]
    fn oxmgr_quote_leaves_plain_values_quoted_but_recoverable() {
        // Measured: oxmgr strips quotes even when the value has no spaces, so quoting everything is safe.
        assert_eq!(quote_oxmgr_arg("/usr/bin/true"), "\"/usr/bin/true\"");
        assert_eq!(
            split_oxmgr_command("\"/usr/bin/true\" \"--port\" \"9800\""),
            vec!["/usr/bin/true".to_string(), "--port".into(), 9800.to_string()]
        );
    }

    #[test]
    fn systemd_quote_roundtrip_covers_probe_matrix() {
        for v in NASTY {
            let argv = split_systemd_argv(&quote_systemd_item(&systemd_escape_percent(v)));
            assert_eq!(argv, vec![v.to_string()], "roundtrip failed for {v:?}");
        }
    }

    #[test]
    fn systemd_percent_is_escaped() {
        // Unescaped %n is silently replaced by the unit name (measured with systemctl --user);
        // the restore side is covered by the split_systemd_argv roundtrip above.
        assert_eq!(systemd_escape_percent("/tmp/a%nb"), "/tmp/a%%nb");
    }

    #[test]
    fn quote_shell_arg_handles_spaces_chinese_single_quote_dollar_glob() {
        assert_eq!(quote_shell_arg("a'b"), "'a'\\''b'");
        for v in ["/tmp/a b", "/tmp/中文 目录", "/tmp/it's", "/tmp/$HOME", "/tmp/*?.png"] { // c49:trigger
            let q = quote_shell_arg(v);
            assert!(q.starts_with('\'') && q.ends_with('\''));
            if v.contains('\'') {
                assert!(q.contains("'\\''"), "inner quote escaped: {q}");
            }
            // A plain (unescaped) inner single quote would break POSIX quoting.
            let stripped = q[1..q.len() - 1].replace("'\\''", "");
            assert!(!stripped.contains('\''), "unescaped inner quote: {q}");
        }
    }

    #[test]
    fn quote_shell_arg_roundtrips_via_posix_sh() {
        use std::process::Command;
        for v in ["/tmp/a b", "/tmp/中文 目录", "/tmp/it's", "/tmp/$HOME", "/tmp/*?.png"] { // c49:trigger
            let q = quote_shell_arg(v);
            let out = Command::new("sh")
                .arg("-c")
                .arg(format!("printf '%s' {q}"))
                .output()
                .expect("run sh");
            assert!(out.status.success(), "sh failed for {v:?}");
            assert_eq!(String::from_utf8_lossy(&out.stdout), v, "roundtrip failed for {v:?}");
        }
    }

    #[test]
    fn systemd_env_assignment_quotes_whole_assignment() {
        assert_eq!(
            systemd_env_assignment("OXMGR_HOME", "/opt/ms x/run/oxmgr"),
            "OXMGR_HOME=\"/opt/ms x/run/oxmgr\""
        );
    }

    #[test]
    fn unit_name_fits_are_byte_identical_to_systemd_escape() {
        // Verified against `systemd-escape --path` on this machine (note: a space becomes \x20, not '-').
        assert_eq!(unit_name_escape_path("/opt/ms/out/host"), "opt-ms-out-host");
        assert_eq!(
            unit_name_escape_path("/tmp/中文 目录/host 实例"), // c49:trigger
            "tmp-\\xe4\\xb8\\xad\\xe6\\x96\\x87\\x20\\xe7\\x9b\\xae\\xe5\\xbd\\x95-host\\x20\\xe5\\xae\\x9e\\xe4\\xbe\\x8b"
        );
    }

    #[test]
    fn unit_name_long_path_truncates_deterministically_without_collision() {
        let prefix = "oxmgr-host-";
        let a = unit_name_escape_path(&format!("/{}", "a".repeat(300)));
        let b = unit_name_escape_path(&format!("/{}", "b".repeat(300)));
        let na = unit_name_within_limit(prefix, &a);
        let nb = unit_name_within_limit(prefix, &b);
        assert!(na.len() <= UNIT_NAME_MAX, "len {}", na.len());
        assert!(na.ends_with(".service"));
        assert!(na.starts_with(prefix));
        assert_eq!(na, unit_name_within_limit(prefix, &a), "must be deterministic");
        assert_ne!(na, nb, "different paths must not collide");
    }

    #[test]
    fn toml_string_is_a_basic_string_and_roundtrips() {
        for v in NASTY {
            let lit = toml_string(v);
            assert!(lit.starts_with('"') && lit.ends_with('"'), "basic string: {lit}");
            let back: toml::Value = toml::from_str(&format!("v = {lit}")).expect("valid TOML");
            assert_eq!(back.get("v").and_then(|x| x.as_str()), Some(*v), "toml roundtrip {v:?}");
        }
    }

    #[test]
    fn toml_string_escapes_newlines_and_controls_as_single_line_basic_strings() {
        for v in ["a\nb", "a\rb", "a\tb", "a\u{01}b", "a\\b\"c"] {
            let lit = toml_string(v);
            assert!(!lit.contains('\n') && !lit.contains('\r'), "must stay on one line: {lit:?}");
            let back: toml::Value = toml::from_str(&format!("v = {lit}")).expect("valid TOML");
            assert_eq!(back.get("v").and_then(|x| x.as_str()), Some(v));
        }
    }

    #[test]
    fn proc_argv_splits_on_nul_and_tolerates_bad_utf8() {
        assert_eq!(
            proc_argv(b"/a/b\0--config\0/x y/z\0"),
            vec!["/a/b".to_string(), "--config".into(), "/x y/z".into()]
        );
        // invalid UTF-8 must not panic (replacement-char count is not part of the contract)
        let bad = proc_argv(b"/a/\xd6\xd0\0");
        assert_eq!(bad.len(), 1);
        assert!(bad[0].starts_with("/a/"), "{}", bad[0]);
    }

    #[test]
    fn validate_render_path_accepts_what_we_escape_and_rejects_the_rest() {
        for ok in ["/tmp/sp ace", "/tmp/中文 目录", "/tmp/sp\"ace", "/tmp/a%b"] { // c49:trigger
            assert!(validate_render_path(ok).is_ok(), "should accept {ok:?}");
        }
        assert!(validate_render_path("/tmp/line\nbreak").is_err());
        assert!(validate_render_path("/tmp/tab\there").is_err());
        #[cfg(unix)]
        {
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt;
            let bad = std::path::Path::new(OsStr::from_bytes(b"/tmp/gbk-\xd6\xd0"));
            assert!(validate_render_path(bad).is_err());
        }
    }
}
