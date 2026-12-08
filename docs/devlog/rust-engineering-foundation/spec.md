# R0 — Engineering foundation — Design Specification

2026-12-07 · proposed · baseline `0cf87c4de446164f61d2f6f02dd9469cc87f752c` · see the [program specification](../rust-modernization/spec.md) for shared contracts, dependency gates and execution rules.

## Summary and scope

Establish repeatable code-quality and performance baselines before structural changes. Existing CI and extended fuzz are valuable; extend them without adding redundant expensive checks. No feature or algorithm changes, dependency upgrades for their own sake, new architecture layers, or broad lint autofixes.

## R0.0 — Reconcile and inventory (lead)

Inspect main and open PRs, resolve branch/phase status against the program owner map. Record rust toolchain/MSRV (`1.89` declared at baseline; validate actual dependency support), platform constraints, current CI durations, source file/function sizes, existing lint exceptions, architecture tests, benchmarks, golden/reference fixtures and active refactor conflicts. Capture baseline SHA, exact commands, toolchain, hardware, cache state, sample sizes and failures. Do not count test unwraps as production panics. Inventory production `unwrap`, `expect`, `panic`, indexing and unsafe by risk; don't require wholesale removal of provably safe indexing. Record current `to_fixed_exact` precision constraints and test behavior for R4. Output: phase ledger, baseline report and prioritized exceptions inventory.

## R0.1 — Engineering standards (quality lane)

Create `docs/engineering/rust-standards.md` and `docs/engineering/testing-and-performance.md` (or extend equivalent existing guides, never duplicate them). Rules: normal rustfmt, names that express units and semantics, narrow visibility, explicit boundary errors, intentional use of ownership/borrowing, minimal public API, local documented Clippy exemptions, dependency direction, tests for invariants, no speculative frameworks, no changes to independent verifier. File/function size is a review signal, not an arbitrary CI threshold. Keep current performance-aware geometry loops when clearer. Update AGENTS.md with concise enforceable rules and link to guides. Stale comments claiming browser parity as requirement should be corrected when misleading, without removing numerical compatibility behavior. Review toolchain pin strategy; pin CI toolchain or document stable drift while checking supported MSRV separately; coordinate macOS constraints and rebrand. Do not enable all pedantic lints or apply `cargo clippy --fix` globally. Audit dependencies for licensing, vulnerabilities and maintenance; report, don't automatically upgrade (especially Rhai sandbox-sensitive pin).

## R0.2 — Baseline benchmarks (measurement lane)

Reuse existing perf/fuzz harnesses (`gui/src/perf.rs`, existing tests, examples and CI) where possible. Add a deterministic runner or focused benchmarks without new dependencies unless justified. Fixed fixtures/seeds: small CLI project; mixed operations/tool change; TX-35; complex V-carve; large relief; 5k/10k shapes; array/Parts expansion; repeated unchanged generation and single-op edits. Measure cold/warm generation separately; prepare/plan/render/readback durations; move count, output bytes, cache hits/misses, peak RSS (platform method documented), cancellation latency and GUI frame p50/p95. Record machine/OS/CPU, profile, toolchain, fixture hash and 5+ repetitions when affordable; report median and spread. No noisy absolute timing failure on hosted runners initially. Store machine-readable JSON and concise report; large transient artifacts belong in CI, not Git. Baseline current output semantics with existing goldens and note codes. R5 owns later optimization. Baseline benchmarks are independent of rustfmt.

## R0.3 — Formatting boundary (exclusive workspace lane)

Check whether rustfmt would create a large diff. Use standard formatter settings and edition, with minimal config only if required. Coordinate open PRs; defer the global formatting commit until the active overlapping branches land or owners agree to rebase. Once safe, make a standalone formatting-only commit (`cargo fmt --all`), inspect diffs (no changed tokens except formatter transformations such as import ordering/trailing punctuation); no renames or functional fixes in this PR. Add rustfmt CI component and separate cheap fmt check. If global formatting cannot happen immediately, record a dated blocked gate and start only non-overlapping work; do not add a required check guaranteed to fail. Do not format archived skeletons outside the workspace as if they were production code. Preserve `clippy.toml` test allowances. After the formatting gate, keep main consistently formatted.

## R0.4 — Verification policy and closeout

Make benchmark commands and targeted tests discoverable from CI guide. Use existing Linux unit/integration split, Windows smoke and manual macOS; avoid another full suite just for formatting. Record existing golden paths and immutability rules; create a reusable checklist for PR evidence. Test the checks on a deliberate temporary lint/format failure (not committed). Ensure phase ledger and architecture guides are indexed with valid relative links. Review any existing red baseline; isolate or fix in a distinct PR before claiming the gate passed.

| Phase | Gate |
|---|---|
| 0 | Audited baseline/owner ledger; real build/test evidence or explicit blocker |
| 1 + 2 | Reviewed engineering policy, reproducible benchmark report and fixture hashes; independently parallel |
| 3 | Exclusive formatting diff, unchanged goldens, fmt + Clippy + CI green |
| 4 | Updated AGENTS/CI guide, documented thresholds, reviewed closeout |

Acceptance: same project/G-code semantics; no new dependencies without rationale; no fabricated benchmark numbers; baseline artifact includes enough information to rerun. R1/R5 may consume R0.1–2 before R0.3 only in non-overlapping branches. Review source: `src/lib.rs`, `gui/src/main.rs`, `clippy.toml`, `.github/workflows/ci.yml`, `.github/ci/README.md`, `AGENTS.md`, `gui/src/perf.rs`.
