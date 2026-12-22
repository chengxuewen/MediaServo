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

## Version Numbering and RC Candidates

The only accepted version forms are standard three-part SemVer:

- Formal release: `X.Y.Z` (for example `0.1.7`)
- Release candidate: `X.Y.Z-rc.N` (lowercase `rc`, dot-separated numeric `N >= 1`,
  no leading zeros anywhere; `rc2`, `RC2`, `rc.02`, `-weak.1`, `-alpha.1`,
  `-pre`, and fourth numeric segments are rejected)

Candidate bump workflow:

1. Commit one bump to the next unpublished core candidate (for example
   `0.1.8-rc.1`). The candidate core must not already have a released
   `## v<core>` heading in `CHANGELOG.md`; `scripts/e2e-version-rc.sh` enforces
   this monotonicity rule. `0.1.7-rc.N` is rejected after `v0.1.7` was released
   and is only a parser/order/package test fixture.
2. **Packaging requires an RC version**: every `package` verb (host, server,
   sdk-field, sdk-client, sdk, image) refuses a formal `X.Y.Z`, invalid
   version, or RC whose core is already released. The version bump + pins +
   CHANGELOG heading must be committed before packaging (`package -h` and
   `package image -h` document this). For a final release, commit the formal
   `X.Y.Z` bump after the RC line closes; packaging still needs an RC candidate.
3. `Cargo.toml` `[workspace.package].version` remains the single source (C43).
   The full candidate string flows to binaries, logs, diag, `server_version`,
   version contracts, package names, manifests, and image tags.
4. `.pc` `Version`, CMake Config `PACKAGE_VERSION`, and ABI `SOVERSION` use the
   numeric core (`X.Y.Z`); `.so` filenames stay `libmediaservo_*.so.X.Y.Z`.
5. Build provenance (`source_commit`, `source_dirty`, `generated_at`) stays in
   manifest metadata; `+g<sha>` never enters the version string, image tag, or
   package name.

CHANGELOG headings:

- Every externally published RC gets its own heading:
  `## vX.Y.Z-rc.N (YYYY-MM-DD) — <summary>` (for example
  `## v0.1.8-rc.1 (YYYY-MM-DD) — ...`).
- The final release gets a cumulative heading:
  `## vX.Y.Z (YYYY-MM-DD) — <summary>`.
- Keep historical RC headings; do not delete them.

Git tags:

- After local acceptance passes, create one annotated tag in the **parent
  workspace repo**: `git tag -a vX.Y.Z[-rc.N] -m "..."` (for example
  `git tag -a v0.1.8-rc.1 -m "MediaServo 0.1.8-rc.1"`).
- Do not tag the `3rdparty/MediaServo` submodule.
- `scripts/e2e-release-local.sh` never creates tags automatically; an optional
  read-only check may verify the tag exists and points at parent `HEAD`.
- `v0.1.7-rc.2` is a fixture only and must never be published as a real tag.

## Source of Truth for a Version Bump

Update these in the true source in the same bump commit, then commit before
building release artifacts so packaged `CHANGES.md` and `MANIFEST` carry a
clean git anchor. `mediaservo.sh` warns when `Cargo.toml` has uncommitted
version changes; commit the bump first.

- `Cargo.toml` `[workspace.package].version`, then refresh `Cargo.lock`
- `CHANGELOG.md`: add the RC heading or replace `Unreleased` with the final
  heading (see CHANGELOG rules above)
- `.env.example` `TAG=<ver>`
- `docker/server/Dockerfile` `ARG MEDIASERVO_VERSION=<ver>`
- `bindings/node/package.json`, `bindings/python/mediaservo/pyproject.toml`,
  `bindings/python/mediaservo/mediaservo/__init__.py`
- `docs/reference/openapi.yaml` `info.version`
- Parent workspace: bump the `3rdparty/MediaServo` gitlink in the same
  closeout commit when the submodule is colocated.

All pins above carry the full version string, including `-rc.N`.
`mediaservo-gates release-pins` validates these pins plus the three bindings
copies. `changelog` and `parity` validate the changelog markers and bindings
version parity. `scripts/e2e-version-rc.sh` validates version syntax, ordering,
monotonicity, deploy-probe shape, CMake parser, `.pc` numeric core, and
workspace version uniformity; it runs in the quick gates and CI.

## Phase Matrix

### `bump` (fast, fail-fast)

- `cargo run -q -p mediaservo-gates -- release-pins`
- `cargo run -q -p mediaservo-gates -- changelog`
- `cargo run -q -p mediaservo-gates -- parity`
- `bash scripts/e2e-version-rc.sh`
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

- Requires RC workspace version `X.Y.Z-rc.N` (unpublished core); non-RC
  versions are refused before any packaging work.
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

Package e2e gate tier: `scripts/e2e-package.sh` runs only in the full
`scripts/all-gates.sh --full` lane (and needs oxmgr/Docker for host/image legs),
not in CI or the quick gate. CI/quick cover the RC parser/monotonicity,
delivery smoke (`.pc`/ConfigVersion numeric core), and deploy-profile contract;
run the full package e2e (or at least `--sdk-only`) before a real release.
Python wheel metadata follows PEP 440 normalization (`0.1.7-rc.2` ->
`0.1.7rc2`), while npm `package.json` and the wheel's embedded `__version__`
keep the formal workspace string; `e2e-package.sh` asserts both.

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
