# R0 — Engineering foundation

Status: **phases R0.0, R0.1, R0.2, and R0.4 implemented** on branch `modernization/r0-foundation`; **R0.3 (global workspace formatting) blocked** (dated 2026-12-08) pending active `vcarve-opt` PRs #82–#85. *(2026-12-09: that stack is replaced by one V-carve integration PR on current `main`; R0.3 can run once it lands.)*

- [Design specification](spec.md)
- [Kickoff prompt](prompts/kickoff.md)
- [Modernization program](../rust-modernization/spec.md)
- [Program phase ledger](../rust-modernization/phase-ledger.md)

## Phase records

| Phase | Status | Evidence |
|---|---|---|
| R0.0 Reconcile & inventory | Done | [phase-0-reconcile.md](phase-0-reconcile.md) |
| R0.1 Engineering standards | Done | [rust-standards.md](../../engineering/rust-standards.md), [testing-and-performance.md](../../engineering/testing-and-performance.md), [`AGENTS.md`](../../../AGENTS.md) |
| R0.2 Baseline benchmarks | Done | [phase-2-benchmarks.md](phase-2-benchmarks.md), [baseline-metrics.json](baseline-metrics.json), [`examples/bench_baseline.rs`](../../../examples/bench_baseline.rs) |
| R0.3 Formatting boundary | Blocked (2026-12-08); unblocked when the V-carve integration PR lands | 6,678 `rustfmt` hunks overlap active PRs #82–#85 (`vcarve-opt/phase-0..3`); see [phase-0-reconcile.md §6](phase-0-reconcile.md#6-r03-formatting-boundary-decision--blocked-2026-12-08) |
| R0.4 Verification policy & closeout | Done | [`.github/ci/README.md`](../../../.github/ci/README.md), [phase-2-benchmarks.md §3](phase-2-benchmarks.md#3-r04-verification-policy-and-closeout) |
