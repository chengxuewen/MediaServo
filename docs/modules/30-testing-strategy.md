# Testing Strategy

> Status: pre-Phase 3 design | Related decisions: D113 (4-layer), D-TEST-01 | Created per doc-audit M6

## The 4-Layer Test Architecture (D113)

```
Layer 1: Unit         → per-crate #[cfg(test)] + #[test]
Layer 2: Component    → in-crate integration tests, dependencies mocked
Layer 3: Integration  → multi-crate composition, real transport
Layer 4: E2E          → Host→Server→Remote full chain
```

Current test distribution (2026-07-20): 147 workspace tests. Unit: core 58, webrtc 21 (w3c-api). Integration: webrtc-sys loopback 13, host E2E 21, server 37, remote 13, PipelineEngine 11.

### Layer 1: Unit

- Location: `#[cfg(test)] mod tests` inside `crates/*/src/**/*.rs`
- Coverage: pure functions, type conversions, serialization, config parsing
- Framework: `#[test]` + `assert_eq!`, no external dependencies

### Layer 2: Component

- Location: `crates/*/tests/component_*.rs`
- Coverage: integration of modules within a single crate (pipeline chains, signaling state machine, codec wrappers)
- Fixtures:
  - `MockTrackLocal` — mocks a local video track, injecting fixed frames
  - `LoopbackTransport` — in-memory channels simulating RTP send/receive
  - `TestConfig` — inline toml, no filesystem dependency

### Layer 3: Integration

- Location: `crates/mediaservo-server/tests/integration_*.rs` (the server is the coordination point)
- Scenarios:
  - Host registers → Server confirms → Remote discovers the Host list
  - RTP relay loop: Host → Server → Remote → Server → Host
  - Disconnect/reconnect: kill a transport → automatic reconnect + session resume
- Requires: tokio runtime + real WebSocket/QUIC transport (localhost)

### Layer 4: E2E

- Location: `tests/e2e/` (workspace root)
- Scenarios:
  - Remote desktop full chain: Host captures mock frames → Remote renders mock frames
  - Multi-party conference: 1 Server + 3 Hosts pushing + 3 Remotes pulling
  - mediasoup SFU multi-peer: 4+ concurrent producers/consumers
- Infrastructure: docker-compose orchestration, Playwright verifying the Remote GUI

## Coverage Targets (D-TEST-01)

| Crate | Unit | Component | Total |
|-------|------|-----------|-------|
| mediaservo-host | 60% | 80% | 80% |
| mediaservo-client | 50% | 75% | 75% |
| mediaservo-server | 60% | 80% | 80% |
| mediaservo-common (Phase 2) | 70% | 85% | 85% |

Tooling: `cargo tarpaulin --workspace --out xml`

## SDD Traceability

Every SDD acceptance criterion maps to a `#[test]`. Naming: `test_{sdd_id}_{scenario}`. AAA pattern (Arrange/Act/Assert) enforced.

> Implementation complete (Phase 3)

## On-demand publish acceptance

- Quick/Full tiers run through the isolated helper `e2e-on-demand-env.sh`
  (`with --`, `up --print-env`, `down`); test names/counts are frozen in
  `docs/plans/on-demand-publish/acceptance-manifest.tsv` and checked by
  `scripts/check-test-manifest.sh`. Full requires a 120s idle window and a
  600s soak before closure; required lanes never pass via SKIP.

## FrameBus wire evolution (0.2.0-rc.1) test additions

- `crates/mediaservo-link/tests/version_mismatch.rs`: pixel v0-only token/caps rejection vs JSON
  readability, missing/wrong service attributes (`MissingAttributes`/`VersionMismatch`), non-I420/v0
  pixel rejection, subscriber-only `probe_publishers == 0`, list_topics attrs/schema.
- `crates/mediaservo-host/tests/token_migration.rs`: stale v0-only token scan, `host token renew`
  backup + ACL preservation + `[0,1]` upgrade + idempotence.
- Frame envelope unit tests cover `wire_minor` 0/1/2/255, `flags bit0 REQUIRED_EXTENSION`, reserved
  flag rejection, typed session/colorspace/quantization/transfer TLVs, and format=1-only rejection.
- Gates: `scripts/check-frame-meta-layout.sh` (36B + MSF1 constants),
  `scripts/check-topic-catalog.sh --self-test` (seeded legacy alias must fail), and
  `scripts/e2e-framebus-wire-v1.sh --isolated [--negative]` (isolated bus, fresh namespaces).
- Performance: `scripts/bench-multipublish.sh` and `scripts/bench-video-copy.sh --wire v1` assert
  single-write (`publish_write_passes == frames`) and `wire=v1/minor=1`; no dual publish ratio gate.
