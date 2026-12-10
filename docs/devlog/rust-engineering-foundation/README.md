# R0 — Engineering foundation

All R0 phases are implemented. The workspace formatting boundary followed the V-carve and staged toolpath integrations in #95 and #98.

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
| R0.3 Formatting boundary | Done | [Formatting boundary](phase-3-formatting.md) |
| R0.4 Verification policy & closeout | Done | [`.github/ci/README.md`](../../../.github/ci/README.md), [phase-2-benchmarks.md §3](phase-2-benchmarks.md#3-r04-verification-policy-and-closeout) |
