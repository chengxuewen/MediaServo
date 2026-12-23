# framebus_viewer — FrameBus debugging tool

Live topic list on the left, one textured tile per checked topic on the right. Built on the
`imgui_shell` SDL3 + Dear ImGui shell (examples-private; the SDK ships the prebuilt binary).

```text
+----------------------+----------------------------------------------+
| refresh   alive: 3   |  video/raw/cam0  wire=1 I420 1920x1080       |
| [x] video/raw/cam0   |  fps=30.0  2.1ms p99=4.8 gaps=0 bytes=3110400|
| [ ] video/proc/s0    |  +----------------------------------------+  |
| [ ] telemetry/…      |  |                texture                 |  |
+----------------------+----------------------------------------------+
```

## Run

```bash
# no arguments: auto-discovers a read-capable token (env MEDIASERVO_LINK_TOKEN,
# MEDIASERVO_INSTANCE_DIR, ./etc/link, ../etc/link, ../../host/etc/link, out/host/etc/link;
# ros-vision.token -> agent.token -> recorder.token -> caps.json)
./mediaservo-framebus-viewer

# explicit credential
./mediaservo-framebus-viewer --token /path/etc/link/ros-vision.token
./mediaservo-framebus-viewer --caps /path/etc/link/caps.json

# subscribe every discovered topic at startup (default: check the first one; click All in the UI)
./mediaservo-framebus-viewer --all

# print the bus topic list and exit (no credential needed; includes wire/schema/attrs)
./mediaservo-framebus-viewer --list-topics

# preselect canonical topics (repeatable), refresh period
./mediaservo-framebus-viewer --topic video/raw/cam0 --refresh-ms 1000

# build capability marker (release packaging requires profile=desktop)
./mediaservo-framebus-viewer --version
```

The left panel has `refresh`, `all`, `none`; newly appearing topics are listed automatically every
`--refresh-ms` and can be ticked without restarting. If no credential is found the tool prints the
searched paths and the `host token issue --for-ros <instance>` hint.

Deployment naming (D4): the SDK package ships `bin/mediaservo-framebus-viewer`; a branded host
tree ships `bin/<brand>-framebus-viewer` (e.g. `msrtc-framebus-viewer`) next to the other host
binaries. A host tree also carries the runtime library the viewer loads
(`lib/libmediaservo_link.so*`) and the third-party licenses — it is **not** an SDK (no headers,
no examples); compiling consumers needs `deploy bindings`.

Headless acceptance (CI / no display):

```bash
SDL_VIDEODRIVER=dummy MSRTC_RUN_SECS=3 ./mediaservo-framebus-viewer --token ... --duration 3
# -> [frame] t=1s topics=1 frames=31 fps=30.5 ...
#    [frame] exit topics=1 frames=90

# deterministic screenshot (fixed 1280x720, live counters hidden) -> PPM + hash baseline
SDL_VIDEODRIVER=dummy ./mediaservo-framebus-viewer --token ... --topic video/raw/cam0 \
  --screenshot-out /tmp/framebus.ppm --duration 3
```

`scripts/e2e-viewer.sh` compares the PPM hash against
`tests/screenshot.sha256` (dummy renderer, no Xvfb/ImageMagick needed); `UPDATE_BASELINE=1` accepts a
new frame after an intentional UI change.

`MSRTC_RUN_SECS` and `--duration` are equivalent (seconds; 0 = run until the window closes).

## Build (from this repo)

```bash
./mediaservo.sh build example framebus_viewer
# artifact: target/examples/bin/mediaservo-framebus-viewer
```

**X11 is required to build it.** The examples band needs the X11 dev group; without it an explicit
`build example framebus_viewer` fails and prints the install command instead of silently producing a
dummy-only binary (that binary dies at runtime with "No available video device").

The other entries degrade instead of failing: `build example` (all), `build bindings`, `deploy
host|bindings` and `package host|sdk-field` skip the viewer with a WARN and continue (rc=0). The
retired `MEDIASERVO_ALLOW_HEADLESS_VIEWER` switch is a no-op warning now — the headless build
profile no longer exists.

The source is reference material: building it needs the repo's SDL3/ImGui `gui-deps` build, which
is not part of the SDK tar. When the build machine has the X11 dev headers the SDK also ships the
prebuilt `bin/mediaservo-framebus-viewer` plus the third-party licenses
(`licenses/SDL3-LICENSE.txt`, `licenses/ImGui-LICENSE.txt`); otherwise the package carries the
console/TUI tools only.

## What it shows

- `wire` = `FrameMeta.version`; canonical pixel frames are MSF1 v1 (`wire=1/minor=1`) and the tile
  decodes the extension/planes/TLV with `examples/sdk/common/frame_v1.h`. Legacy v0 pixel frames are
  rejected by the bus; JSON/telemetry topics stay `wire=0`.
- `fps` is measured on arrival (not publisher timestamps), `latency` uses `ts_epoch_ns` (fallback
  `ts_mono_ns`), `p99` over the last 300 frames, `gaps` from `seq` jumps (latest-only staging drops
  show up here), `bytes` = last payload length.
- `format=4` (JSON) shows a placeholder line; `NV12`/`RGBA` are marked unsupported (no texture path).
- v1 padded plane layouts are marked unsupported; packed I420 (the v0 layout) renders directly.

## No available video device

`SDL_Init(video) failed: No available video device` means the binary was built without the X11
driver (`x11=no` in `--version`) or the session has no `DISPLAY`. The tool exits with code 3 and
prints the fix:

- GUI: build on a machine with the X11 dev headers:
  `./mediaservo.sh build gui-deps && ./mediaservo.sh build example framebus_viewer`
- headless smoke: `SDL_VIDEODRIVER=dummy ./mediaservo-framebus-viewer --token ... --duration 3`

`./mediaservo-framebus-viewer --version` reports `profile=desktop x11=yes|no`; the packaging rows
stage the viewer only when it says `x11=yes` (J1/J4).

## Limits

- The viewer subscribes only to enumerated canonical catalog topic names (`video/raw/<id>` etc.);
  version aliases such as `video/raw/v1/<id>` no longer exist and are never synthesized.
- Service attributes are verified on subscribe; missing/mismatched wire attrs show an explicit
  `MEDIASERVO_LINK_ERR_VERSION_MISMATCH (-10)` error band instead of an empty tile.
- One tile per checked topic; each 1080p I420 frame is ~3.1 MB, so check only what you need.
- Same-UID processes can impersonate each other; isolate with separate users / `security.socket_group`.