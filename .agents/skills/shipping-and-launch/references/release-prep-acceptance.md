# Local Pre-Release Bump and Acceptance Reference

This reference backs the `shipping-and-launch` skill for the local operation:
version bump + corresponding docs + build/deploy/package + automated acceptance
for the locally feasible host, server, SDK, and Docker lanes. It does not
replace the release decision, tag, or rollout rules in `SKILL.md`.

## Entry Point

- Script: `scripts/e2e-release-local.sh`
- pixi task: `pixi run release-accept-local [phase]`
  (parent workspace: `./msrtc.sh pixi release-accept-local [phase]`)
- Phases: `all` (default), `bump`, `build`, `package`, `accept`
- Evidence logs: `<out-root>/release/<workspace-version>/<step>.log` and
  `summary.txt`

The script is deterministic orchestration only. It does not edit version pins
or `CHANGELOG.md`, and it never runs `git tag`, `git push`, or remote publish.

## Source of Truth for a Version Bump

Update these in the true source, then commit before building release artifacts
so packaged `CHANGES.md` and `MANIFEST` carry a clean git anchor:

- `Cargo.toml` `[workspace.package].version`, then refresh `Cargo.lock`
- `CHANGELOG.md`: replace the `Unreleased` heading with `## v<ver> (YYYY-MM-DD) — ...`
- `.env.example` `TAG=<ver>`
- `docker/server/Dockerfile` `ARG MEDIASERVO_VERSION=<ver>`
- `bindings/node/package.json`, `bindings/python/mediaservo/pyproject.toml`,
  `bindings/python/mediaservo/mediaservo/__init__.py`
- `docs/reference/openapi.yaml` `info.version`
- Parent workspace: bump the `3rdparty/MediaServo` gitlink in the same
  closeout commit when the submodule is colocated.

`mediaservo-gates release-pins` validates these pins plus the three bindings
copies. `changelog` and `parity` validate the changelog markers and bindings
version parity.

## Phase Matrix

### `bump` (fast, fail-fast)

- `cargo run -q -p mediaservo-gates -- release-pins`
- `cargo run -q -p mediaservo-gates -- changelog`
- `cargo run -q -p mediaservo-gates -- parity`
- `check-on-demand-docs.sh` and `scripts/agents/check_docs_links.py`
- Submodule and parent working trees clean; parent gitlink equals submodule
  `HEAD` when colocated

A bump failure stops before any expensive build.

### `build` (release profile, fail-fast)

- `deploy host --release`
- `deploy server --release`
- `build:deploy sdk --release`
- `build bindings --release`

The deploy rows pin the system toolchain for release artifacts. If a cached
meson directory causes a compiler/libstdc++ mismatch, clean the stale build
cache and rerun; do not bypass the ABI ceiling gate.

### `package` (fail-fast)

- `package host|server|sdk-field|sdk-client|sdk --release`
- `build image prod`
- `package image`
- Verify expected archives exist, image `SHA256SUMS` passes, and `MANIFEST`
  records `dirty=false` with matching revision metadata.

Oxmgr is required for host/server packaging. The script uses a pinned 0.7.0
binary when available (PATH, cache, or the parent `3rdparty/oxmgr` tarball).

### `accept` (required lanes, no silent SKIP)

Host:
- `cargo test -q -p mediaservo-host --lib`
- `cargo test -q -p mediaservo-host --test translate --test foxglove_config --test foxglove_bridge_security -- --test-threads=1`
- `scripts/e2e-deploy-host.sh`
- `scripts/e2e-brand.sh`
- `scripts/e2e-foxglove-bridge.sh` (needs Python `jsonschema`)

Server:
- `cargo test -q -p mediaservo-server --features sfu-mediasoup -- --test-threads=1`
- `scripts/e2e-server-diag.sh` (needs Python `mcap`)
- `scripts/e2e-foxglove-bridge-server.sh` (needs Python `jsonschema`)

SDK:
- `cargo test -q --workspace --exclude mediaservo-server --lib`
- `scripts/test-cxx.sh` (with `LD_LIBRARY_PATH=$PWD/target/debug`)
- Python binding unittest (`MEDIASERVO_LIB_DIR=$PWD/target/debug`)
- `scripts/e2e-delivery.sh`
- `scripts/e2e-sdk-legs.sh`
- `scripts/e2e-sdk-tree.sh`
- `scripts/e2e-package.sh --sdk-only`

Docker:
- `MEDIASERVO_BRAND=<brand> TAG=<ver> scripts/e2e-prod-smoke.sh`
  (includes down -> up persistence and capture-key restart coverage)

Tooling:
- `scripts/check-daemon-logging.selftest.sh`

Every lane must exit 0 and match its non-empty PASS marker. Missing Python
modules, Docker daemon, oxmgr, or a failing suite is a blocking failure, not a
skip. `scripts/e2e-sdk-examples.sh` remains an optional extended lane because
its embedded capturer test is timing-sensitive under heavy host load and it
clears shared iceoryx2 state.

## Safety and Failure Rules

- Never weaken or bypass a gate to make a phase pass.
- Fix root causes in code, tests, or gates, then rerun affected phases.
- Keep acceptance runs isolated from shared iceoryx2 state; do not blind-wipe
  `/tmp/iceoryx2` while foreign live nodes exist.
- Cross-workspace cleanup guards are mandatory; one workspace's acceptance must
  not stop another workspace's live instances.
- Only after `all` passes may you propose tag/push/publish. Those actions need
  explicit user authorization.
- Rollback: revert the tooling/skill commit like any normal commit; product
  artifacts are not mutated by this workflow.
