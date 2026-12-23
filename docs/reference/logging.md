# Logging Reference

> Single source of truth for MediaServo process logging: the boundary between
> daemon structured logs and CLI output, initialization entry points, level
> semantics, and the explicit raw-print allowlist.
> Related: `docs/reference/diag-channels.md` §7 (`/diag/log` fields and
> `foxglove.Log` mapping).

## 1. Two Surfaces

MediaServo has two deliberately separate output surfaces:

| Surface | Purpose | Transport |
|---------|---------|-----------|
| **Daemon structured logs** | Runtime events of long-lived processes (`host-*` daemons, `server` daemon, `host-diag`, `server-diag`, diag library) | `tracing` events rendered as JSON by `mediaservo_common::logging::init` |
| **CLI output** | Human/script-facing commands (`mediaservo-host` CLI, server `lifecycle/*` CLI, help/usage, argument errors, command results) | `println!` / `eprintln!` |

Daemon runtime code must not use `println!` / `eprintln!`; it emits `tracing`
events with a real level so the tee → FrameBus → diag mcap → `foxglove.Log`
chain carries `level` and `message`.

## 2. Initialization Matrix

`mediaservo_common::logging::init(LoggingConfig::default())` is the single
public initializer: JSON output (pretty optional), `RUST_LOG` override, file
and line fields. Host roles use the thin wrapper
`mediaservo_host::init_logging(role)`, which also installs the tee takeover.

| Process | Entry point | Ordering |
|---------|-------------|----------|
| host-agent / host-audio / host-capturer / host-controller / host-emergency / host-recorder / host-streamer | `mediaservo_host::init_logging(role)` | Existing per-bin startup order; parse/usage errors remain CLI exceptions |
| host-legacy | `mediaservo_common::logging::init(LoggingConfig::default())` | First thing in `main` |
| host-diag | `mediaservo_common::logging::init(LoggingConfig::default())` | `parse_args → logging::init → load_struct_config → recovery.log_startup → runtime`; never attaches its own `diag/log` bus |
| server daemon | `mediaservo_common::logging::init(...)` | Panic hook installed before init |
| server_diag | `mediaservo_common::logging::init(LoggingConfig::default())` | `parse_args → logging::init → config/recovery/runtime`; may host the optional Foxglove bridge (`diag.foxglove_bridge`), default off |
| `mediaservo-host` CLI, server lifecycle CLI | Not initialized | CLI surface only |

Library code (`mediaservo-diag`) may emit `tracing` events and assumes the
calling process has initialized logging; it never installs a subscriber.

## 3. Level Semantics

| Level | Use for | `foxglove.Log` level |
|-------|---------|----------------------|
| `info` | Lifecycle changes, ready lines, periodic stats, completed maintenance | `2` (INFO) |
| `warn` | Recoverable failures, retries, degraded/fallback behavior | `3` (WARN) |
| `error` | Operation failures, exit-causing failures, unrecoverable conditions | `4` (ERROR) |

`tracing` has no FATAL macro; a fatal condition is `error!` with the word
`FATAL` retained in the message when that context matters. `foxglove.Log`
level `5` (FATAL) is only emitted when an input JSON event explicitly carries
`fatal`/`panic` (open item O-2).

## 4. Plain-Text Fallback

`foxglove_log` converts unstructured lines to `kind="text", level=0`
(UNKNOWN, shown as `[?????]`). That contract is kept only for raw output that
cannot carry a tracing event: CLI usage/argument errors, panic hooks, C++/FFI
or third-party direct writes. Normal daemon runtime logs must carry a level;
plain text is not an acceptable substitute.

## 5. Raw-Print Allowlist

`println!` / `eprintln!` are allowed only in:

- CLI entry points and their argument parsing, help/usage text, and
  `fail_exit` helpers (`mediaservo-host` CLI `host.rs`, server
  `lifecycle/*`, per-daemon `parse_args` usage and pre-init errors).
- Panic hooks and last-resort crash fallbacks (for example the diag tee divert
  loop panic line, which must not depend on tracing flushing).
- Machine/user-facing command output (`--json`, status/doctor/inspect verbs)
  and test/compat fixtures.
- Third-party or FFI/C++ raw stdout/stderr that bypasses Rust logging.
- `mediaservo-weaknet` CLI/panel/watchdog output (deferred, open item O-1)
  and browser `www` console output (out of scope).

Active daemon bin crates carry
`#![deny(clippy::print_stdout, clippy::print_stderr)]` at the crate root and
use narrowly scoped `#[allow(clippy::print_stdout, clippy::print_stderr)]`
attributes on the allowlisted helper functions only.

## 6. Security

Log messages must never interpolate raw credentials (tokens, PSKs, keys,
authorization headers). Logging derived metadata (paths, failure reasons,
fingerprints) is allowed; the existing host/server credential log guards must
stay green.

## 7. Checks

```bash
cargo test -p mediaservo-host --test logging_contract
cargo test -p mediaservo-host --test capturer_framebus --test capture_stats_baseline
cargo test -p mediaservo-host --bin host-diag
cargo test -p mediaservo-diag --lib
bash scripts/check-daemon-logging.selftest.sh
cargo clippy -p mediaservo-host --bin host-diag -- -D warnings
python3 scripts/agents/check_docs_links.py
```

The selftest proves the clippy deny gate fails on seeded `println!` /
`eprintln!` fixtures and passes on a clean fixture; it does not modify the
working tree.

## FrameBus log topics (0.2.0-rc.1)

`diag/log/<role>` topics are catalog JSON (`wire.major=0`, schema `json.diag.log.v1`) and require
matching service attributes; `host-diag`/`server-diag` verify attributes on open-attach and log
explicit `VersionMismatch`/`MissingAttributes` instead of silently waiting. Capturer logs report
`wire=v1/minor=1` and `publish_write_passes == frames`; legacy `publish v0/v1` dual-write messages
are gone.
