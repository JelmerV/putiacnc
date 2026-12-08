# R0.2 — Baseline Benchmarks and R0.4 Closeout

[Index](README.md) · [Previous: Reconcile & Inventory](phase-0-reconcile.md) · [Machine-readable JSON](baseline-metrics.json)

Added the zero-dependency `--release` benchmark harness [`examples/bench_baseline.rs`](../../../examples/bench_baseline.rs) and captured repeatable baseline metrics on `main` (`0cf87c4`). No production CAM or GUI behavior changed.

## 1. Measurement environment

- **Baseline commit:** `0cf87c4de446164f61d2f6f02dd9469cc87f752c`
- **Command:** `cargo run --locked --release --example bench_baseline -- --runs 5 --json docs/devlog/rust-engineering-foundation/baseline-metrics.json`
- **Profile:** `release` (`opt-level = 3`, `lto = true`)
- **Toolchain:** `rustc 1.100.1 (20ddd0171 2026-11-25)`
- **Hardware / runtime:** Linux x86_64 (`6.12.118+deb13-rt-amd64`), Intel Core i5-9500 @ 3.00 GHz, 4 Rayon threads (`rustbox` `--cpus 4 --memory 4g`)
- **Peak RSS:** `289,200 KiB` (`~282.4 MiB`, measured via Linux `/proc/self/status` `VmHWM`)

## 2. Core pipeline baseline results

| Fixture | Ops / Loops | Moves / Bytes | Cold median (IQR) | Warm median | Single-op edit | Readback (`verify`+`crosscheck`+`replay`) | Warm cache delta (prep / plan) | G-code SHA-256 (prefix) |
|---|---:|---:|---:|---:|---:|---:|---|---|
| `small-cli` | 1 / 3 | 527 / 12.7 KB | `2.457 ms` (`0.011`) | `0.949 ms` | — | `0.460 ms` | 1h 0m / 1h 0m | `ccbb9365f53e` |
| `mixed-toolchange` | 2 / 2 | 446 / 8.4 KB | `1.289 ms` (`0.011`) | `0.686 ms` | `1.019 ms` | `0.362 ms` | 2h 0m / 2h 0m | `1abd65420584` |
| `tx35-atc` | 2 / 2 | 354 / 5.9 KB | `1.664 ms` (`0.018`) | `1.094 ms` | `1.620 ms` | `0.262 ms` | 2h 0m / 2h 0m | `1cb4ec631367` |
| `complex-vcarve` | 4 / 66 | 39,757 / 914.7 KB | `375.042 ms` (`1.571`) | `68.111 ms` | `72.454 ms` | `33.347 ms` | 4h 0m / 4h 0m | `4327c2b12f93` |
| `large-relief` | 1 / 3 | 7,225 / 111.5 KB | `146.241 ms` (`0.269`) | `10.970 ms` | — | `6.236 ms` | 1h 0m / 1h 0m | `f1a21912d5d6` |
| `array-parts-expand` | 2 / 1 (+5×5 array, 12 instances) | 21,382 / 469.9 KB | `2434.880 ms` (`1.799`) | `33.632 ms` | `2433.205 ms` | `17.307 ms` | 2h 0m / 2h 0m | `7226474c42bf` |
| `grid-5k-shapes` | 1 / 5,000 | 505,000 / 12.48 MB | `1033.415 ms` (`0.750`) | `947.583 ms` | — | — | 1h 0m / 1h 0m | `260639c8844d` |

Key observations for R5 profiling:
- Warm cache achieves `0` prepare misses and `0` plan misses on every fixture, with exact byte-for-byte output equivalence.
- Single-operation edits selectively invalidate only the edited operation's `OpKey` (`complex-vcarve`: 3 hits / 1 miss, `72.454 ms` vs `375.042 ms` cold).
- Expansion overhead (`expand::for_cutting` / `expand::for_display`) is sub-millisecond even on `array-parts-expand` (`0.091 ms` / `0.064 ms`) and `grid-5k-shapes` (`0.118 ms` / `0.029 ms`).
- On `grid-5k-shapes` (505,000 moves, 12.48 MB output), warm generation is still `947.583 ms` because post rendering and event emission scale with total emitted lines rather than geometry preparation.
- **Cooperative cancellation (`large-relief`, 8 ms signal delay, 5 runs):** 5/5 cancelled cleanly, `min = 0.698 ms`, `median = 0.733 ms`, `p95 = 0.749 ms`, `max = 0.766 ms`.

## 3. R0.4 verification policy and closeout

- Standards published in [`docs/engineering/rust-standards.md`](../../engineering/rust-standards.md) and [`docs/engineering/testing-and-performance.md`](../../engineering/testing-and-performance.md), linked from [`AGENTS.md`](../../../AGENTS.md), [`docs/README.md`](../../README.md), and [`.github/ci/README.md`](../../../.github/ci/README.md).
- Deliberate format-check failure verified (`rustfmt --check examples/bench_baseline.rs` exited `1` before formatting, `0` after formatting).
- Deliberate lint-failure verified (temporary uncommitted unused variable in `examples/bench_baseline.rs` failed `cargo clippy --locked --example bench_baseline -- -D warnings` with exit `101`; reverted immediately; full workspace `cargo clippy --locked --workspace --all-targets -- -D warnings` exited `0` in `1m 09s`).
- **R0.3 global formatting boundary:** remains **blocked** (dated 2026-12-08) pending active `vcarve-opt` PRs #82–#85; all newly added/refactored files follow standard `rustfmt`.
