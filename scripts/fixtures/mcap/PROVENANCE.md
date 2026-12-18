# MCAP fixture provenance

Small deterministic fixtures for the `local-mcap` MCP selftest. Hashes live in
`SHA256SUMS` and are verified before any selftest assertion runs.

| File | Source / generation |
|---|---|
| `data-2ch.mcap` | Copied from `run/diag/2026-0000.mcap` (47,008 B), written by the Rust `mediaservo-diag` slice writer (2 channels `/diag/system`, `/diag/gpu`; 116 JSON messages; LZ4 chunks; summary present). |
| `log-5ch-zero.mcap` | Copied from `run/diag/2026-log-0000.mcap` (820 B), written by the same Rust writer (5 `/diag/log/*` channels, 0 messages). |
| `recovered.mcap` | Produced by the `diag-slice-crash-resilience` recovery path (`mediaservo-diag::recovery::recover_stale_slice_temps`) run through `target/debug/host-diag --config <tmp>/host.yaml`: `head -c 30000 data-2ch.mcap > crashed-0000.mcap.tmp`, startup log `recovered ... -> crashed-0000.mcap (messages=84, lossy=true)`, then copied here (10,368 B; 84 messages; 42 + 42 per channel). |
| `fixture.json` | Hand-written deterministic input for `write_slice` / `--write-slice` (2 channels, 2 JSON messages, default LZ4/CRC options). |

Damaged and no-summary variants used by the selftest are derived in a temporary
directory from `data-2ch.mcap` or generated with the pinned Python `mcap` writer;
they are never committed.

Note: the committed snapshots above predate the 2026-12-17 single-slice merge
(host-diag now writes self samples, logs, and media/rtp into one `.mcap` and no
longer emits `-log-` siblings); they remain fixed legacy fixtures.
