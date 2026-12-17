//! pidfd-first signal delivery, identity recheck and termination reports.

use std::time::{Duration, Instant};

use crate::conflict::{self, SurvivorInfo};

use super::OWNER_UNKNOWN;

const TERM_TIMEOUT: Duration = Duration::from_secs(5);
const WAIT_STEP: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PidfdError {
    /// ENOSYS / EOPNOTSUPP / opening-stage EPERM: fallback allowed.
    Unsupported(i32),
    /// Process already gone: skip, never fall back to kill.
    Esrch,
    /// Any other error: report and skip, never silently fall back.
    Other(i32),
}

pub(super) fn errno_name(errno: i32) -> String {
    match errno {
        1 => "EPERM".to_string(),
        3 => "ESRCH".to_string(),
        38 => "ENOSYS".to_string(),
        95 => "EOPNOTSUPP".to_string(),
        other => format!("errno {other}"),
    }
}

#[cfg(target_os = "linux")]
fn classify_open_errno(errno: i32) -> PidfdError {
    if errno == libc::ENOSYS || errno == libc::EOPNOTSUPP || errno == libc::EPERM {
        PidfdError::Unsupported(errno)
    } else if errno == libc::ESRCH {
        PidfdError::Esrch
    } else {
        PidfdError::Other(errno)
    }
}

#[cfg(target_os = "linux")]
fn classify_send_errno(errno: i32) -> PidfdError {
    if errno == libc::ENOSYS || errno == libc::EOPNOTSUPP {
        PidfdError::Unsupported(errno)
    } else if errno == libc::ESRCH {
        PidfdError::Esrch
    } else {
        PidfdError::Other(errno)
    }
}

/// Open one pidfd for `pid`; the fd pins the target across TERM -> KILL.
#[cfg(target_os = "linux")]
pub(super) fn pidfd_open_raw(pid: u32) -> Result<i32, PidfdError> {
    // SAFETY: pidfd_open(2) takes a pid and flags, touches no user memory.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0u32) };
    if fd < 0 {
        let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        return Err(classify_open_errno(errno));
    }
    Ok(fd as libc::c_int)
}

#[cfg(not(target_os = "linux"))]
pub(super) fn pidfd_open_raw(_pid: u32) -> Result<i32, PidfdError> {
    Err(PidfdError::Unsupported(libc::ENOSYS))
}

/// Send a signal through an already-open pidfd (same fd for TERM and KILL).
#[cfg(target_os = "linux")]
pub(super) fn pidfd_signal_raw(fd: i32, sig: i32) -> Result<(), PidfdError> {
    // SAFETY: pidfd_send_signal(2) sends sig to the process pinned by fd;
    // info is NULL and flags is 0.
    let rc = unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            fd as libc::c_int,
            sig as libc::c_int,
            std::ptr::null::<libc::siginfo_t>(),
            0u32,
        )
    };
    if rc < 0 {
        let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        Err(classify_send_errno(errno))
    } else {
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
pub(super) fn pidfd_signal_raw(_fd: i32, _sig: i32) -> Result<(), PidfdError> {
    Err(PidfdError::Unsupported(libc::ENOSYS))
}

pub(super) fn pidfd_close_raw(fd: i32) {
    // SAFETY: fd is the valid pidfd opened by pidfd_open_raw.
    unsafe {
        libc::close(fd as libc::c_int);
    }
}

/// Real fallback kill (only reached after identity recheck on Unsupported).
pub(super) fn fallback_kill(pid: u32, sig: i32) -> Result<(), i32> {
    // SAFETY: kill(2) takes a pid and signal number; no memory access.
    let rc = unsafe { libc::kill(pid as libc::pid_t, sig) };
    if rc == 0 { Ok(()) } else { Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(0)) }
}

/// Identity snapshot recheck: same starttime, same first cmdline arg, same
/// owner (raw environ representation). Guards against PID reuse.
pub(super) fn survivor_identity_matches(s: &SurvivorInfo) -> bool {
    if s.pid == std::process::id() {
        return false;
    }
    let Some(now_start) = conflict::proc_start_time(s.pid) else {
        return false;
    };
    if now_start != s.start_time {
        return false;
    }
    let Ok(cmd) = std::fs::read(format!("/proc/{}/cmdline", s.pid)) else {
        return false;
    };
    let first = cmd.split(|b| *b == 0).next().unwrap_or_default();
    if first != s.first_arg.as_bytes() {
        return false;
    }
    let owner = std::fs::read(format!("/proc/{}/environ", s.pid))
        .ok()
        .and_then(|env| conflict::parse_oxmgr_home(&env))
        .unwrap_or_else(|| OWNER_UNKNOWN.to_string());
    owner == s.owner
}

fn proc_alive_with_start(pid: u32, expected_start: u64) -> bool {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let Some((_, rest)) = stat.rsplit_once(')') else { return false };
    let mut parts = rest.split_whitespace();
    let state = parts.next().unwrap_or("");
    // After consuming field 3 (state), starttime (field 22) is the 19th
    // remaining token (index 18).
    let start = parts.nth(18).and_then(|s| s.parse::<u64>().ok());
    if state == "Z" || state == "X" {
        return false; // zombie/dead: exited even if not reaped yet
    }
    start == Some(expected_start)
}

fn wait_process_exit(pid: u32, expected_start: u64, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if !proc_alive_with_start(pid, expected_start) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(WAIT_STEP);
    }
}

/// Injected signal operations used by `terminate_survivor` (deterministic unit
/// tests need no real processes). `pidfd_open` returns one fd; `pidfd_signal`
/// must be called with that same fd for both TERM and KILL, and `pidfd_close`
/// closes it exactly once.
pub(super) struct TerminateOps<'a> {
    pub pidfd_open: &'a dyn Fn(u32) -> Result<i32, PidfdError>,
    pub pidfd_signal: &'a dyn Fn(i32, i32) -> Result<(), PidfdError>,
    pub pidfd_close: &'a dyn Fn(i32),
    pub fallback_kill: &'a dyn Fn(u32, i32) -> Result<(), i32>,
    pub identity_matches: &'a dyn Fn(&SurvivorInfo) -> bool,
    pub wait_exit: &'a dyn Fn(&SurvivorInfo, Duration) -> bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TerminateReport {
    pub signaled_term: bool,
    pub signaled_kill: bool,
    pub exited: bool,
    pub skipped_identity_changed: bool,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

pub(super) const PIDFD_FALLBACK_WARN: &str = "WARN: pidfd unavailable; using identity-recheck fallback";

enum SendResult {
    Sent,
    Gone,
    Skipped,
    Failed,
}

enum SignalChannel {
    Pidfd(i32),
    Fallback,
}

fn warn_fallback(report: &mut TerminateReport) {
    if !report.warnings.iter().any(|w| w == PIDFD_FALLBACK_WARN) {
        report.warnings.push(PIDFD_FALLBACK_WARN.to_string());
    }
}

fn fallback_send(
    sv: &SurvivorInfo,
    sig: i32,
    ops: &TerminateOps<'_>,
    report: &mut TerminateReport,
) -> SendResult {
    if !(ops.identity_matches)(sv) {
        report.skipped_identity_changed = true;
        return SendResult::Skipped;
    }
    match (ops.fallback_kill)(sv.pid, sig) {
        Ok(()) => SendResult::Sent,
        Err(e) if e == libc::ESRCH => SendResult::Gone,
        Err(e) => {
            report.error = Some(format!(
                "fallback kill pid {} failed: {} ({})",
                sv.pid,
                errno_name(e),
                e
            ));
            SendResult::Failed
        }
    }
}

fn send_signal_checked(
    sv: &SurvivorInfo,
    sig: i32,
    channel: &mut SignalChannel,
    ops: &TerminateOps<'_>,
    report: &mut TerminateReport,
) -> SendResult {
    match channel {
        SignalChannel::Pidfd(fd) => match (ops.pidfd_signal)(*fd, sig) {
            Ok(()) => SendResult::Sent,
            Err(PidfdError::Esrch) => SendResult::Gone,
            Err(PidfdError::Unsupported(_)) => {
                (ops.pidfd_close)(*fd);
                *channel = SignalChannel::Fallback;
                warn_fallback(report);
                fallback_send(sv, sig, ops, report)
            }
            Err(PidfdError::Other(e)) => {
                report.error = Some(format!(
                    "pidfd signal pid {} failed: {} ({})",
                    sv.pid,
                    errno_name(e),
                    e
                ));
                SendResult::Failed
            }
        },
        SignalChannel::Fallback => fallback_send(sv, sig, ops, report),
    }
}

fn terminate_with_channel(
    sv: &SurvivorInfo,
    force: bool,
    timeout: Duration,
    channel: &mut SignalChannel,
    ops: &TerminateOps<'_>,
    report: &mut TerminateReport,
) {
    match send_signal_checked(sv, libc::SIGTERM, channel, ops, report) {
        SendResult::Sent => report.signaled_term = true,
        SendResult::Gone | SendResult::Skipped => {
            report.exited = true;
            return;
        }
        SendResult::Failed => return,
    }
    if (ops.wait_exit)(sv, timeout) {
        report.exited = true;
        return;
    }
    if !force {
        return;
    }
    match send_signal_checked(sv, libc::SIGKILL, channel, ops, report) {
        SendResult::Sent => report.signaled_kill = true,
        SendResult::Gone | SendResult::Skipped => {
            report.exited = true;
            return;
        }
        SendResult::Failed => return,
    }
    if (ops.wait_exit)(sv, timeout) {
        report.exited = true;
    }
}

/// Terminate one survivor with identity checks, one pidfd reused for TERM and
/// optional `--force` KILL, and Unsupported-only fallback (WARN).
pub(super) fn terminate_survivor(
    sv: &SurvivorInfo,
    force: bool,
    timeout: Duration,
    ops: &TerminateOps<'_>,
) -> TerminateReport {
    let mut report = TerminateReport::default();
    if sv.pid == std::process::id() {
        report.error = Some("refusing to signal self pid".to_string());
        return report;
    }
    if !(ops.identity_matches)(sv) {
        report.skipped_identity_changed = true;
        return report;
    }
    let mut channel = match (ops.pidfd_open)(sv.pid) {
        Ok(fd) => {
            // P4: recheck identity after pidfd_open before signaling; the fd
            // pins this exact process for both TERM and the optional KILL.
            if !(ops.identity_matches)(sv) {
                (ops.pidfd_close)(fd);
                report.skipped_identity_changed = true;
                return report;
            }
            SignalChannel::Pidfd(fd)
        }
        Err(PidfdError::Esrch) => {
            report.exited = true;
            return report;
        }
        Err(PidfdError::Unsupported(_)) => {
            warn_fallback(&mut report);
            SignalChannel::Fallback
        }
        Err(PidfdError::Other(e)) => {
            report.error = Some(format!(
                "pidfd open pid {} failed: {} ({})",
                sv.pid,
                errno_name(e),
                e
            ));
            return report;
        }
    };
    terminate_with_channel(sv, force, timeout, &mut channel, ops, &mut report);
    if let SignalChannel::Pidfd(fd) = channel {
        (ops.pidfd_close)(fd);
    }
    report
}

pub fn terminate_real(sv: &SurvivorInfo, force: bool) -> TerminateReport {
    let ops = TerminateOps {
        pidfd_open: &pidfd_open_raw,
        pidfd_signal: &pidfd_signal_raw,
        pidfd_close: &pidfd_close_raw,
        fallback_kill: &fallback_kill,
        identity_matches: &survivor_identity_matches,
        wait_exit: &|s, timeout| wait_process_exit(s.pid, s.start_time, timeout),
    };
    terminate_survivor(sv, force, TERM_TIMEOUT, &ops)
}
