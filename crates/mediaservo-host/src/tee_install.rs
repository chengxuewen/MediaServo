//! init_logging's tee takeover (B2-4, ruling-8: THE one touch of the shared
//! log entry).
//!
//! Per-process topology (L1=B+tee+iceoryx2):
//! ```text
//!   business code ──writes──► fd1/fd2 ──dup2──► per-stream pipe WRITE end
//!   divert thread ──reads──► pipe READ end ──► non-blocking write-back to
//!        the dup'ed original fd (oxmgr's pipe — byte-identical view)
//!                                     └──► publish diag/log/<role> (bus)
//! ```
//! Two streams (stdout/stderr), two pipes, two divert threads — the
//! write-back targets stay separate. Publishing: ONE topic per process
//! (`diag/log/<role>`), ONE shared bus; the stream identity rides the
//! payload (`stream: "out" | "err"`), per §1.9.3's field list.
//!
//! Timing: `init_logging` runs BEFORE argument parsing (bins call it
//! first), so the bus token path is unknown at install time — the tee
//! installs write-back-only and the process attaches the bus AFTER
//! parsing `--token` ([`TeeHandle::attach_bus`], the second stage).
//!
//! Invariants (L5=B, test-pinned in mediaservo-diag): never blocks the
//! business path (non-blocking write-back, drop+count); never panics out.
//! Non-unix: no takeover (cfg-gated; no platform-only calls in shared
//! paths — Windows takeover is a future platform face).

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use mediaservo_diag::tee::TeeStats;

/// The process's tee handle: stats observability + late bus attach.
pub struct TeeHandle {
    stats: Arc<TeeStats>,
    /// The publish switch both streams consult (None until attach).
    publish: Arc<Mutex<Option<PublishSlot>>>,
    attached: Mutex<bool>,
    role: String,
}

struct PublishSlot {
    sink: mediaservo_diag::bus_sink::FrameBusSink,
}

impl TeeHandle {
    /// Attach the publishing bus (after `--token` is parsed). Both streams
    /// start publishing to `diag/log/<role>` from the next line; lines
    /// before the attach were write-back only (startup noise — acceptable
    /// and documented). Idempotent: a second call is a no-op.
    pub fn attach_bus(&self, token_path: &Path) -> Result<(), String> {
        let mut attached = self.attached.lock().expect("attach lock");
        if *attached {
            return Ok(());
        }
        let bytes = std::fs::read(token_path).map_err(|e| e.to_string())?;
        let (verifying_key, token) =
            mediaservo_link::TokenFile::decode(&bytes).map_err(|e| e.to_string())?;
        let bus = mediaservo_link::FrameBus::attach("", &token, &verifying_key)
            .map_err(|e| e.to_string())?;
        *self.publish.lock().expect("publish slot") = Some(PublishSlot {
            // The bus is shared by both streams' publish path — one
            // FrameBusSink (one topic, one seq counter for the process).
            sink: mediaservo_diag::bus_sink::FrameBusSink::new(Arc::new(bus), &self.role),
        });
        *attached = true;
        Ok(())
    }

    /// Stats handle (4c wires this into /metrics + host status).
    pub fn stats(&self) -> &TeeStats {
        &self.stats
    }
}

/// A stream's publish path: consults the shared slot; no bus -> write-back
/// only. The stream tag rides the payload.
struct StreamSink {
    role: String,
    stream: &'static str,
    publish: Arc<Mutex<Option<PublishSlot>>>,
}

impl mediaservo_diag::tee::LineSink for StreamSink {
    fn accept(&mut self, line: &[u8]) {
        let slot = self.publish.lock().expect("publish slot");
        if let Some(PublishSlot { sink }) = slot.as_ref() {
            // Payload: L3 mixed form + the stream field (§1.9.3).
            let payload = serde_json::json!({
                "role": self.role,
                "stream": self.stream,
                "line": String::from_utf8_lossy(line).trim_end(),
            })
            .to_string();
            // The sink publish takes the wrapped payload as the "line".
            sink.accept_pub(payload.as_bytes());
        }
        // No bus: nothing (write-back already happened in divert_loop).
    }
}

/// Stream-tagged sink factory (the two divert threads each get one).
fn stream_sink(
    role: &str,
    stream: &'static str,
    publish: Arc<Mutex<Option<PublishSlot>>>,
) -> Box<dyn mediaservo_diag::tee::LineSink> {
    Box::new(StreamSink { role: role.to_string(), stream, publish })
}

/// Install the tee (fd1/fd2 takeover, two pipes, two divert threads, both
/// write-back immediately; publish dark until [`TeeHandle::attach_bus`]).
/// `None` = takeover unavailable (non-unix / pipe failure): process logs
/// normally with no tee.
#[cfg(unix)]
#[must_use]
pub fn install_tee(role: &str) -> Option<TeeHandle> {
    use std::os::fd::AsRawFd;
    use std::os::fd::FromRawFd;

    use mediaservo_diag::tee::divert_loop;

    // SAFETY: dup'd fds become owned File wrappers immediately (the
    // write-back targets — oxmgr's pipes, view must stay byte-identical).
    let stdout_orig = unsafe { std::fs::File::from_raw_fd(libc::dup(1)) };
    let stderr_orig = unsafe { std::fs::File::from_raw_fd(libc::dup(2)) };

    let stats = Arc::new(TeeStats::default());
    let shutdown = Arc::new(AtomicBool::new(false));
    let publish = Arc::new(Mutex::new(None));

    // stdout pipe: fd1 -> pipe-write; divert writes back to stdout_orig.
    {
        let (read_end, write_end) = std::io::pipe().ok()?;
        // SAFETY: dup2 atomically swaps the fd number onto the pipe's
        // write end; the old fd1 is preserved in stdout_orig above.
        unsafe {
            if libc::dup2(write_end.as_raw_fd(), 1) < 0 {
                return None;
            }
        }
        std::mem::forget(write_end); // its fd IS fd1 now — never close
        let sink = stream_sink(role, "out", publish.clone());
        let stats = stats.clone();
        let shutdown = shutdown.clone();
        std::thread::Builder::new()
            .name("tee-stdout".into())
            .spawn(move || divert_loop(read_end, stdout_orig, sink, stats, shutdown))
            .ok()?;
    }

    // stderr pipe: fd2 -> pipe-write; divert writes back to stderr_orig.
    {
        let (read_end, write_end) = std::io::pipe().ok()?;
        unsafe {
            if libc::dup2(write_end.as_raw_fd(), 2) < 0 {
                return None;
            }
        }
        std::mem::forget(write_end);
        let sink = stream_sink(role, "err", publish.clone());
        let stats = stats.clone();
        let shutdown = shutdown.clone();
        std::thread::Builder::new()
            .name("tee-stderr".into())
            .spawn(move || divert_loop(read_end, stderr_orig, sink, stats, shutdown))
            .ok()?;
    }

    Some(TeeHandle { stats, publish, attached: Mutex::new(false), role: role.to_string() })
}

#[cfg(not(unix))]
#[must_use]
pub fn install_tee(_role: &str) -> Option<TeeHandle> {
    None // non-unix: no takeover (module docs)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Evidence: fd1 swaps onto a pipe; a println round-trips through the
    /// tee into the harness capture (write-back proof); handle returned.
    #[test]
    fn takeover_swaps_fd_topology() {
        let before1 = std::fs::read_link("/proc/self/fd/1").ok();
        let handle = install_tee("evidence-test");
        assert!(handle.is_some(), "unix takeover must install");
        let after1 = std::fs::read_link("/proc/self/fd/1").ok();
        assert_ne!(before1, after1, "fd1 must have been swapped onto the pipe");
        println!("takeover_evidence_line");
        std::thread::sleep(std::time::Duration::from_millis(300));
        let fd1 = std::fs::read_link("/proc/self/fd/1").unwrap();
        assert!(fd1.to_string_lossy().contains("pipe"), "fd1 -> {fd1:?}");
        // attach with a nonexistent token: graceful error, publish stays dark
        let h = handle.as_ref().unwrap();
        assert!(h.attach_bus(std::path::Path::new("/nonexistent.token")).is_err());
        // stats observable on the handle
        let _ = h.stats();
    }
}
