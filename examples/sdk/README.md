# FrameBus console examples (C / C++)

Two minimal consumers that prove the SDK is usable without ROS or any framework:

| File | Language | API |
|------|----------|-----|
| `c/framebus_stats.c` | C11 | C ABI (`mediaservo/link.h`) |
| `cxx/framebus_stats.cpp` | C++11 | RAII wrapper (`mediaservo/link.hpp`) |
| `common/frame_v1.h` | C99/C++ | FrameMeta v1 extension parser (reference) |
| `cxx/framebus_viewer/` | C++17 | imgui debugging tool (topic list + video tiles); shipped prebuilt only when the build machine has the X11 dev headers |
| `cxx/framebus_top/` | C++17 | TUI dashboard (ANSI + termios, no SDL); shipped as a prebuilt `bin/` tool |

Both subscribe to every shared video topic (or the ones you name), and print one stats line per
topic per interval **from inside the frame callback**:

```text
[bus] wire=1
[stats] topic=video/raw/cam0 wire=1 fmt=I420 1920x1080 fps=30.0 latency_avg_ms=2.46 frames=60 gaps=0 bad=0 planes=3
```

- Canonical pixel topics (`video/raw/<id>`) carry MSF1 v1 only (`wire=1`, `minor=1`); the legacy
  `wire=0` pixel path and `video/raw/v1/<id>` alias are retired. JSON/telemetry topics stay
  `wire.major=0`.
- `latency_avg_ms` uses `ts_epoch_ns` (falls back to `ts_mono_ns`); a publisher that leaves both zero
  reports `0.00`.
- `gaps` counts `seq` jumps (dropped frames), `bad` counts rejected v1 frames (bounds/TLV failure —
  the frame is dropped, the stream keeps running), `planes` is the parsed v1 plane count.

## Build

Against an unpacked SDK (the shipped layout has `include/` + `lib/`; unpack the
release tar with `tar xzf <pkg> -C <prefix> --strip-components=1`):

```bash
cc  -std=c11   -O2 -I include -I examples/sdk/common examples/sdk/c/framebus_stats.c \
    -L lib -lmediaservo_link -o framebus_stats
c++ -std=c++11 -O2 -I include -I examples/sdk/common examples/sdk/cxx/framebus_stats.cpp \
    -L lib -lmediaservo_link -o framebus_stats_cxx
```

Running needs the library on the loader path:

```bash
export LD_LIBRARY_PATH="$PWD/lib:$LD_LIBRARY_PATH"   # macOS: DYLD_LIBRARY_PATH
```

## Get a token

Read-only consumers can use the host's open-topic whitelist (`--caps`), everything else needs a
token. With a host instance directory:

```bash
host token issue --for-ros <instance>          # etc/link/ros-vision.token (Perception preset)
./framebus_stats --token <instance>/etc/link/ros-vision.token --duration 5
./framebus_stats --caps  <instance>/etc/link/caps.json --duration 5
```

`--caps` was written by `host init`; it lists `security.open_subscribe` and the wire versions the
observer may use. Publishing always needs a token.

## Options

```text
--token PATH        MSTK token file (attach_file)
--caps PATH         caps.json read-only observer (attach_local)
--topic TOPIC       subscribe only this topic (repeatable); default = list_topics()
--duration SEC      run seconds (default 5)
--interval-ms MS    stats line period (default 1000)
```

## Zero-credential read-only attach (no token, no caps)

When no `--token`/`--caps` is given and no credential is discovered (env
`MEDIASERVO_LINK_TOKEN`/`MEDIASERVO_LINK_CAPS` → `MEDIASERVO_INSTANCE_DIR` → cwd → exe dir), the
tools fall back to the credential-free entry if at least one `--topic` was given, and print a loud
line:

```text
no token/caps found -> open read-only attach (topics: video/raw/cam0)
  read-only; depends on same-host iceoryx2 SHM access; no peer UID check
```

Boundaries you must know before relying on it:

- **Read-only**: the bus subscribes and never publishes (`publish_allow` empty). This is a
  cooperative guarantee inside the SDK — a process linking iceoryx2 directly can still publish.
- **Same-host SHM only**: the effective boundary is OS/uid/namespace plus `/dev/shm` reachability;
  the underlying SHM IPC provides no permission model of its own, so the SDK ACL is the only layer.
- **No peer UID check**: unlike `attach_auth`, this entry does not verify who the peer is.
- **Wildcards are prefix semantics**: `video/raw/*` reads the whole `video/raw/` subtree. The entry is
  hard-limited to the Monitor preset (`video/*`, `telemetry/*`, `diag/log/*`); anything else fails with
  `MEDIASERVO_LINK_ERR_ACL_DENIED` and a wildcard therefore means "the whole family". Exact topics
  must be in the catalog; legacy names such as `video/raw/v1/<id>` are rejected.
- **Service attributes are verified**: open-attach checks catalog `wire.major`/`wire.schema`; missing
  or mismatched attributes fail with `MEDIASERVO_LINK_ERR_VERSION_MISMATCH (-10)` instead of a silent
  zero-frame stream.
- `mediaservo_link_list_topics` needs no credential at all, so "enumerate + read without any
  credential" is one combined capability — treat the whole host as trusted, not just the tool.

## Viewer (debugging tool)

`bin/mediaservo-framebus-viewer` (included in the SDK tar only when the build machine has the X11
dev headers; otherwise build it yourself with `build example framebus_viewer`) shows every shared
video topic as a live tile: topic list + checkboxes on the left, textured tiles with
`wire / fmt / size / fps / latency / gaps` overlays on the right. Headless smoke:

```bash
SDL_VIDEODRIVER=dummy MSRTC_RUN_SECS=3 ./bin/mediaservo-framebus-viewer --token <token> --duration 3
```

Source + limits: `cxx/framebus_viewer/README.md` (needs the repo's SDL3/ImGui build; the SDK tar
ships only the binary + `licenses/`). A branded host tree ships `bin/<brand>-framebus-viewer`
plus its runtime library `lib/libmediaservo_link.so*`; that host tree is not an SDK — use
`deploy bindings` when a consumer needs headers/toolchains.

## CLI / TUI tools (no X11)

Two prebuilt tools share the C ABI and run on a headless box:

```bash
# T0 — script-friendly line output (same format as the examples)
./bin/mediaservo-framebus-stats --token <token> --duration 5

# T1 — full-screen dashboard; space toggles a row, a/n all/none, r resets, j/k move, q quits
./bin/mediaservo-framebus-top --token <token>
```

No credential flags = the same auto-discovery as the viewer (env → instance dir → cwd → the
executable's dir; the pick is printed as `using <path>`), and no `--topic` = every topic the token
may read. Topics the token's ACL does not grant are skipped with one summary line, because a
shared bus enumerates other consumers' topics too.

`framebus-top` needs a terminal: with a pipe or `--duration N` it prints the same `[stats]` lines as
`framebus-stats`, so CI and log capture work unchanged. The branded host tree ships
`bin/<brand>-framebus-{stats,top}` next to the viewer.

## MSF1 v1 envelope

The extension parser validates every length/offset before reading; malformed frames are rejected as
a whole. Unknown TLV tags are skipped; reserved flag bits and unknown required minors are rejected
(`UnsupportedFlags`/`UnsupportedMinor`). `flags bit0 = REQUIRED_EXTENSION`; this round only
`format=1` (I420) is accepted (NV12/RGBA are rejected).

Reference producer for local testing (Rust, from the source tree):

```bash
cargo run -p mediaservo-link --bin framebus_pub_loop -- video/raw/sdk 3110400 30 1
```

`--token`/`--caps` paths also expose the new `MEDIASERVO_LINK_ERR_VERSION_MISMATCH (-10)` code; the
older `list_topics` callback remains, and `mediaservo_link_list_topics_info` returns schema/version/
attributes details (`framebus-stats --list-topics` equivalent in viewer shows them).

## Notes

- Same-UID processes can impersonate each other; isolation needs separate OS users, a shared
  `security.socket_group`, or ACLs (see the SDK docs on local auth).
- `token` expiry only gates new attaches; a process that already attached keeps running until it
  reconnects (PLAN ruling 18).
- The C++ wrapper catches callback exceptions; three consecutive ones stop that stream and are
  counted in `Stream::callback_errors()`.