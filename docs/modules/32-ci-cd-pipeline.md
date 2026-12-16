# CI/CD Pipeline — Continuous Integration/Deployment

> Status: current implementation notes (updated 2026-12-16) | Related decisions: D-CI-01, D112, D280, D303 | Created per doc-audit M8

## Current GitHub Actions Workflows

There is no single three-stage workflow. CI is split across two workflow files:

- `.github/workflows/ci.yml` — test/build/validation jobs for pushes and pull requests to `main`
- `.github/workflows/docker.yml` — compose config validation and toolchain image sanity build (also `push`/`pull_request` to `main`; PR path filter: docker/compose/manifest/crates changes)

### `ci.yml` job map

Triggers: `push` to `main` and `pull_request` to `main`. Environment sets `RUSTFLAGS: "-D warnings"`.

| Job | What it runs |
|-----|--------------|
| `fmt` | `cargo fmt --all --check` plus repo gates via `cargo run -p mediaservo-gates -- ...`: changelog scope markers, bindings version parity, version uniformity, release pins, changelog currency, Python retirement closure |
| `check` | `cargo check --workspace` |
| `clippy` | `cargo clippy --workspace -- -D warnings` |
| `test` | `cargo test --workspace` |
| `v1-fuzz` | deterministic Frame v1 extension fuzz tests |
| `test-server-stub` | `cargo test -p mediaservo-server --no-default-features --all-targets` |
| `test-delivery` | delivery smoke, SDK console examples, SDK tree, link compat matrix, cross-user auth matrix |
| `test-diag-e2e` | diag I-layer tests and strict diag e2e (`scripts/e2e-diag.sh`) |
| `test-cxx` | C ABI cdylibs, C++ header tests, ABI drift/client gates |
| `test-gui` | GUI examples + viewer Xvfb smoke, viewer UI layout, FrameBus debug tools |
| `test-gui-x11` | X11 compile-path gate and headless viewer core tests |
| `test-gstreamer` | GStreamer test suite via pixi |
| `test-mediasoup` | `cargo test -p mediaservo-server --features sfu-mediasoup` |
| `test-weaknet` | weak-network tests and tooling |
| `benchmark` | benchmark job |
| `openapi-validate` | OpenAPI specification validation |

There is no `cargo deny`, `cargo tarpaulin`, or Codecov upload in the current workflows.

### `docker.yml` job map

- Validates `docker-compose.yml` with dummy environment values (`TAG`, `MEDIASERVO_SFU_ANNOUNCED_IP`, `MEDIASERVO_ADMIN_PASSWORD`) and rejects a `build:` block in the production compose (`PIT-32` guard).
- Builds the toolchain image (`docker/builder/Dockerfile`) as a PR sanity check (`push: false`).
- The production tree-packaged image is built through the parent shell (`build image prod`), not by this submodule workflow; registry publishing is a deferred later batch.

## Local gate chain

The authoritative local gate runner is `scripts/all-gates.sh` (quick by default, `--full` for the full suite); `CONSTRAINTS.md` carries the generated gate list. `ci.yml` mirrors the CI-facing subset for the hosted runner.

## Packaging artifacts

Release packaging is driven by `mediaservo.sh package` (see `README.md`); the main host/SDK artifacts are `mediaservo-host-<ver>.tar.gz` and `mediaservo-sdk-<ver>.tar.gz` (plus the per-leg SDK output layout), not three per-crate tarballs for host/client/server.

## Trigger Rules (current)

| Trigger | ci.yml | docker.yml |
|---------|--------|------------|
| PR → main | runs all ci jobs | runs compose/toolchain checks (path-filtered) |
| push → main | runs all ci jobs | runs compose/toolchain checks |
| tag `v*` | not configured | not configured |

## Not present today

Cross-compile release matrix, multi-arch registry publish, tag-triggered GitHub Release automation, coverage collection (tarpaulin/Codecov), and `cargo deny` remain future work rather than current pipeline behavior.

> See `.github/workflows/ci.yml`, `.github/workflows/docker.yml`, and `scripts/all-gates.sh` for the executable source of truth.
