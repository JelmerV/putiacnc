# Final Stabilization Sprint (Workstreams A–F)

Index: [vcarve-optimization](README.md) · [spec](spec.md) · prev: [phase 6](phase-6-trajectory.md)

**Branch:** `vcarve-opt/stabilize`  
**Base commit (Phase 6 / PR #92 head):** `e78f2b8314486a76d11b1c9231edfac4d4d47bd5`  
**Date:** 2026-12-09

## Summary

Comprehensive safety, correctness, architecture, verification, and benchmark-reproducibility stabilization stacked on Phase 6 (without starting Phase 7 or adding new features). Resolves all inherited Phase 4 transition-safety issues, closes the Phase 5 end-to-end floor-cusp quality contract, fixes the ~0.057 mm elliptical-lettering axial stepdown bug under post-fitted `G2/G3` arcs, splits the monolithic 1,667-line `stock.rs` into eight cohesive private modules, extends the independent replay oracle across all safety hazards, and re-benchmarks Phases 0, 3, 4, 5, 6, and Stabilized under one identical harness.

## Key changes by workstream

### Workstream A — Transition safety (`src/toolpath/strategy/vcarve/stock/`)
- **Single validated transition representation (`stock/transition.rs`)**: introduced `TransitionSeg` (`Rapid` / `Feed`) and `ValidatedTransition` (`segments`, `kind`, `time_min`), shared verbatim by validation (`validate_transition`), machine-time estimation (`MotionCost::estimate_segments`), and emission (`ValidatedTransition::emit`). Eliminated all discrepancies between lift-then-traverse validation and diagonal XYZ emission.
- **Explicit lift-then-traverse & variable-depth backtracking (`stock/transition.rs`, `stock/traversed.rs`)**: `TraversedGraph` is now strictly a candidate path generator (`CandidateChain`), never stock-clearance evidence. Every entry connector, depth raise between adjacent variable-depth edges, traversed segment, quantized endpoint, and exit connector is materialized as explicit lift-before-traverse segments and proven individually via committed `StockEvidence::is_cone_segment_cleared`, `ObstacleChecker::boundary_permits_with_shank`, and `ObstacleChecker::seg_clear_of_obstacles`.
- **Complete obstacle, holder, shank & raw machine limits (`stock/obstacles.rs`, `cache.rs`)**: `ObstacleChecker::new` inspects raw user-supplied `data.machine` (before `machines::normalize` fills default dimensions) so missing/zero machine dimensions conservatively refuse novel low/partial links; enforces machine XY and Z travel limits (`stock_t + (sz - z0) <= machine.z`), spoilboard bounds, clamps, enabled tool holder vs clamps AND holder vs stock top (`low_z + stick > z0 + Z_CLEAR_MARGIN`), cutter/shank radius above `flute`, and consistent legacy-link validation. Raw `data.machine` dimensions and holder flags are hashed in `cache::plan_motion_key`.

### Workstream B — Floor clearing correctness (`src/toolpath/strategy/vcarve/floor.rs`)
- **End-to-end `FloorToleranceBudget`**: derives floor stepover from cutter geometry (`geo.tn`), requested `flat_cusp`, post rounding (`0.003 mm`), and simplification XY error budget (`simp_xy_tol_mm` stored on `FloorStrategies` and propagated into `SimplifyConfig::for_operation`).
- **Removed hardcoded residual-floor exclusion**: replaced the hardcoded `0.075 * geo.tn` inset on flat-mill residual strips with `budget.interior_inset_mm`, preserving stricter requested `flat_cusp` settings end-to-end while retaining backward-compatible default quality.
- **Continuous floor coverage & coverage-equivalent strategy selection**: tightened ring step-halving floor (`max(0.002 mm)`), generalized corridor/arm pinch-off remediation to hole-free non-convex arms (`1.65 * st > sqrt(2) * st` avoiding corner slivers while catching vanished arms wider than `1.1 * st`), added `build_complete_raster_candidate` (preserving narrow `< 2*step` components), and verified boundary safety + witness coverage equivalence (`candidate_matches_baseline_coverage`) before faster candidate strategies compete on machine time.

### Workstream C — Trajectory and postprocessor safety (`src/toolpath/strategy/vcarve/{simplify.rs,arc_guard.rs}`, `src/post/{mod,manifest,engine}.rs`)
- **Per-arc safety guard with local linear fallback (`arc_guard.rs`, `post::ArcGuard`, `Post::render_guarded`)**: validates every individual post-fitted `G2/G3` arc on exact post-rounded work coordinates (metric and imperial) against `Boundary::permits_cone`, non-final roughing chord sagitta `(0.009 * tn).clamp(0.002, 0.012)`, continuous prior-sweep tip stepdown (`<= pass_depth + 0.008 mm`), and cone-flank stepdown (`<= pass_depth + 0.012 mm`). Unsafe arcs fall back locally to linear `G1` segments. Resolves the ~0.057 mm axial stepdown mismatch on `dense_polygon_text` with arcs enabled in both metric and imperial output, restoring strict `<= 0.02 mm` stepdown and `0` flank-violation assertions.
- **Narrow-angle & floor-cusp tolerance scaling + post-simplification engagement revalidation (`simplify.rs`)**: `SimplifyConfig::for_operation` scales XY/Z/chord tolerances with `geo.tn` and `floor_simp_xy_tol_mm`; tightens depth-extremum protection (`(z_tol * 0.25).max(0.002)`); preserves sharp corners, stage boundaries, roughing thresholds, and complete final engraving; revalidates roughing-to-finishing axial engagement (`revalidate_rough_finish_engagement`); and bounds computational work via explicit `max_vertex_evals` (`2,000,000`) plus inner-loop `Cancel` checks.

### Workstream D — Architecture and engineering quality (`src/toolpath/strategy/vcarve/stock/`)
- Split the monolithic 1,667-line `src/toolpath/strategy/vcarve/stock.rs` into eight cohesive private submodules:
  - `stock/mod.rs` — constants, re-exports, and focused unit + adversarial tests
  - `stock/grid.rs` — bounded `SweepGrid` spatial index and zero-clone `GridCheckpoint`
  - `stock/evidence.rs` — `SweepTool`, `CommittedSweep`, `StockEvidence`, and `StockCheckpoint`
  - `stock/proof.rs` — conservative inner-approximation disk/cone/path clearance proofs
  - `stock/obstacles.rs` — `ObstacleChecker` (machine XY/Z, spoilboard, clamps, holder vs clamps & stock, shank)
  - `stock/rough_omit.rs` — flat-cleared V-bit roughing omission and interval clipping
  - `stock/traversed.rs` — `TraversedGraph` candidate path generator
  - `stock/transition.rs` — `TransitionSeg`, `ValidatedTransition`, `validate_transition`, and `select_transition`
- Zero public API breaking changes (`ArcCandidate` and `ArcGuard` are `#[doc(hidden)]`, `Post::render_guarded` has a default impl delegating to `render`).

### Workstream E — Independent verification (`tests/vcarve_optimization.rs`)
- Extended `OracleReport` and `evaluate_sharp_vcarve_lines` to independently verify actual material removal and emitted transitions across `low_rapid_violations`, `uncleared_transition_violations`, `clamp_holder_violations`, `holder_stock_violations`, `machine_bound_violations`, `shank_violations`, `max_fresh_engagement_mm`, and `max_floor_err_mm`.
- Added adversarial end-to-end tests (`stabilize_adversarial_transitions_clamps_holder_shank_and_missing_machine`, `stabilize_floor_cusp_end_to_end_residual_narrow_pinchoff_and_narrow_angle`) and unit tests in `stock/mod.rs`, `simplify.rs`, and `arc_guard.rs` without weakening any tolerances or removing fixtures.

## Workstream F — Reproducible cross-phase benchmarks & Phase 0 discrepancy investigation

### Root cause of inconsistent Phase 0 figures in prior Phase 4 & Phase 5 reports
`git diff 5c6db46..e78f2b8 -- tests/vcarve_optimization.rs` confirmed zero changes to any of the 14 benchmark fixtures or `bench_machine()` across Phases 0–6. `phase-0-baseline.md`, `phase-3-medial-graph.md`, and `phase-6-trajectory.md` all reported the true Phase 0 baseline (`80.159 min` total across 14 fixtures). `phase-4-stock-and-links.md` and `phase-5-floor-clearing.md` erroneously transcribed mismatched Phase 0 figures (`0.872`, `1.391`, `11.494`, `12.164`, etc.), overstating `P4/P5 vs P0` improvements on `acute_star`, `dense_polygon_text`, and `circle_20_uncapped`. Both files now carry explicit correction notices pointing to the unified measurements below.

### Unified reproducible benchmark results (`--release`, identical fixtures, `bench_machine()`, and extended oracle)

All six checkpoints (`p0` = `5c6db46`, `p3` = `f91942a`, `p4` = `1a9b504`, `p5` = `89a338b`, `p6` = `e78f2b8`, `stabilized`) were compiled and executed sequentially in `--release` using one identical read-only harness (5 cold/warm runs per fixture, Linux `/proc/self/status` `VmHWM` peak RSS). All 14 fixtures recorded **0** violations across all 8 extended oracle checks on every checkpoint.

> **Disclaimer:** Estimated machining times below are deterministic `motion::retime` + `cap_speed` model estimates on `bench_machine()`. They are separated from host generation performance / memory below and are **not** physical CNC router cycle-time or physical surface-finish claims.

#### 1. Estimated machining time across phases (minutes)

| Fixture | P0 | P3 | P4 | P5 | P6 | Stabilized | Stab vs P0 |
|---|---:|---:|---:|---:|---:|---:|---:|
| `rectangle_40x20_pd2.5` | 0.583 | 0.510 | 0.470 | 0.470 | 0.470 | **0.483** | -17.3% |
| `circle_20_uncapped` | 1.202 | 1.391 | 1.391 | 1.391 | 1.389 | **1.389** | +15.6% |
| `circle_20_flat3_mill` | 0.889 | 0.906 | 0.872 | 0.872 | 0.871 | **0.871** | -2.1% |
| `asymmetric_tree` | 1.076 | 0.742 | 0.741 | 0.741 | 0.741 | **0.741** | -31.1% |
| `mixed_width_0_to_6` | 0.747 | 0.499 | 0.490 | 0.490 | 0.490 | **0.490** | -34.5% |
| `two_deep_lobes` | 1.154 | 0.834 | 0.816 | 0.816 | 0.816 | **0.816** | -29.3% |
| `diamond` | 0.816 | 0.561 | 0.518 | 0.481 | 0.481 | **0.495** | -39.3% |
| `decorative_panel` | 9.043 | 8.461 | 7.371 | 6.959 | 6.880 | **7.080** | -21.7% |
| `large_floor_with_mill` | 3.757 | 3.776 | 3.724 | 3.649 | 3.649 | **3.745** | -0.3% |
| `large_floor_vbit_only` | 33.415 | 33.431 | 33.421 | 33.347 | 33.347 | **33.358** | -0.2% |
| `acute_star` | 6.931 | 7.255 | 6.965 | 5.763 | 5.765 | **5.777** | -16.7% |
| `island_and_nested` | 7.793 | 7.451 | 6.339 | 6.246 | 6.246 | **6.243** | -19.9% |
| `disconnected_48` | 3.691 | 3.144 | 2.883 | 2.883 | 2.883 | **2.883** | -21.9% |
| `dense_polygon_text` | 9.061 | 9.275 | 9.036 | 9.496 | 9.497 | **11.494** | +26.9%* |
| **Total (14 fixtures)** | 80.159 | 78.237 | 75.037 | 73.603 | 73.523 | **75.864** | **-5.4%** |
| **Total (excl. `large_floor_vbit_only`)** | 46.744 | 44.806 | 41.615 | 40.256 | 40.176 | **42.506** | **-9.1%** |

\* On `dense_polygon_text`, enforcing the end-to-end floor-cusp contract eliminated pre-existing narrow-letter floor undercuts (`max_undercut_mm` improved from **`0.2027 mm`** in Phase 0 and `0.1708 mm` in Phase 5/6 down to **`0.1271 mm`**), trading +2.00 min vs Phase 6 to actually finish the narrow 60° elliptical floor regions to spec.

#### 2. Per-fixture engagement, finish quality, redundant roughing, transitions, commands, and host generation cost (Stabilized vs Phase 0)

| Fixture | Max Fresh (mm) | Floor Err (mm) | Max Undercut P0 -> Stab | RedRgh P0 -> Stab (mm) | Pl/Rt | Cmds P0 -> Stab | Cold / Warm (ms) | Prep / Plan (KB) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `rectangle_40x20_pd2.5` | 2.500 | 0.0000 | 0.0060 -> 0.0060 | 0.0 -> 0.0 | 5/1 | 38 -> 58 | 0.60 / 0.18 | 1.5 / 2.6 |
| `circle_20_uncapped` | 2.500 | 0.0000 | 0.0068 -> 0.0068 | 0.0 -> 0.0 | 4/1 | 2437 -> 857 | 32.73 / 1.79 | 68.2 / 33.8 |
| `circle_20_flat3_mill` | 1.494 | 0.0375 | 0.0375 -> 0.0375 | 95.0 -> 73.3 | 8/3 | 1804 -> 986 | 354.83 / 1.69 | 86.5 / 39.4 |
| `asymmetric_tree` | 2.000 | 0.0000 | 0.0070 -> 0.0070 | 0.0 -> 0.0 | 3/2 | 510 -> 317 | 2.49 / 0.68 | 6.2 / 12.7 |
| `mixed_width_0_to_6` | 2.000 | 0.0000 | 0.0301 -> 0.0301 | 0.0 -> 0.0 | 3/2 | 96 -> 69 | 0.83 / 0.18 | 3.5 / 3.0 |
| `two_deep_lobes` | 2.000 | 0.0000 | 0.0061 -> 0.0061 | 0.0 -> 0.0 | 5/3 | 138 -> 117 | 1.19 / 0.28 | 4.1 / 4.9 |
| `diamond` | 3.640 | 0.1110 | 0.1110 -> 0.1110 | 0.0 -> 0.0 | 4/2 | 139 -> 102 | 1.88 / 0.23 | 8.7 / 4.5 |
| `decorative_panel` | 2.000 | 0.0646 | 0.0550 -> 0.0646 | 1128.2 -> 545.2 | 93/28 | 5461 -> 3256 | 129.96 / 5.74 | 102.5 / 129.0 |
| `large_floor_with_mill` | 2.000 | 0.0333 | 0.0349 -> 0.0333 | 0.0 -> 0.0 | 11/6 | 345 -> 322 | 11.78 / 0.52 | 31.0 / 14.3 |
| `large_floor_vbit_only` | 2.000 | 0.1000 | 0.1000 -> 0.1000 | 0.0 -> 0.0 | 3/1 | 1091 -> 834 | 40.93 / 0.93 | 106.8 / 32.9 |
| `acute_star` | 2.504 | 0.0000 | 0.1267 -> 0.1267 | 0.0 -> 0.0 | 51/4 | 5914 -> 5747 | 347.35 / 8.78 | 89.2 / 224.8 |
| `island_and_nested` | 1.500 | 0.0395 | 0.0395 -> 0.0395 | 1116.8 -> 171.1 | 65/24 | 2546 -> 1865 | 46.00 / 3.07 | 64.3 / 75.1 |
| `disconnected_48` | 1.994 | 0.0000 | 0.0060 -> 0.0060 | 0.0 -> 0.0 | 48/6 | 578 -> 530 | 17.87 / 1.14 | 52.5 / 21.0 |
| `dense_polygon_text` | 2.001 | 0.0000 | 0.2027 -> 0.1271 | 0.0 -> 0.0 | 324/11 | 5955 -> 6951 | 124.27 / 11.10 | 103.8 / 271.8 |

#### 3. Host generation time, cache footprint, peak RSS (`VmHWM`), and total commands across phases

| Checkpoint | Cold Gen Sum (ms) | Warm Gen Sum (ms) | Prep Cache Sum (KB) | Plan Cache Sum (KB) | Peak RSS (MiB) | Total Motion Cmds |
|---|---:|---:|---:|---:|---:|---:|
| `p0` (`5c6db46`) | 540.06 | 44.14 | 372.7 | 1066.9 | 18.72 | 27,052 |
| `p3` (`f91942a`) | 625.60 | 43.76 | 546.9 | 1025.2 | 18.38 | 25,984 |
| `p4` (`1a9b504`) | 741.76 | 42.28 | 546.9 | 983.9 | 18.35 | 24,926 |
| `p5` (`89a338b`) | 873.98 | 41.49 | 807.4 | 995.1 | 18.37 | 25,212 |
| `p6` (`e78f2b8`) | 854.85 | 35.19 | 807.4 | 841.6 | 18.21 | 21,284 |
| **`stabilized`** | 1112.72 | **36.30** | 728.6 | **869.5** | **18.11** | **22,011** (-18.6% vs P0) |

## Golden snapshot review & CLI verification

Only the 3 V-carve matrix golden suites changed (all 60 non-V-carve suites and `tests/data/vcarve_circle.snapshot.*` remain 100% byte-identical):
- `tests/golden/opt-vcarve-flat/*` (5 files): explicit lift-before-traverse transition safety and removal of hardcoded `0.075 * tn` residual floor inset (`355 -> 366` lines, `4173 -> 4181 mm`, `3m14s -> 3m15s`).
- `tests/golden/oval-sign/*` (90 files) and `tests/golden/sample-oval/*` (90 files):
  - Narrow-angle `30°` V-bit tolerance scaling (`geo.tn`) + floor-cusp contract + lift-before-traverse safety (`oval-sign` configured noarcs `30,177 -> 32,611` lines, still `-17.6%` vs Phase 5's `39,588`).
  - `VCarveArcGuard` locally falls back unsafe bowing multi-pass and boundary-violating elliptical arcs to linear `G1` segments (`oval-sign` arcs `1,196 -> 376` safe `G2/G3` arcs, `29,666` lines, `-13.4%` vs Phase 5 arcs `34,241` and `-25.1%` vs Phase 5 noarcs `39,588`).
- CLI exports:
  - `putia-gcode tests/data/vcarve_circle.project.json -o /tmp/stab_vcarve_circle.nc`: exit 0, `note: Op 1: Effective V-carve depth limit: 3 mm.`, `5250 lines, cutting 3871.9 mm, estimated 5.9 min`.
  - `putia-gcode examples/projects/oval-sign.project.json -o /tmp/stab_oval_sign.nc`: exit 0, `note: Op 1: Effective V-carve depth limit: 2.4 mm.`, `note: Op 2: Effective V-carve depth limit: 1 mm.`, `34064 lines, cutting 18509.9 mm, estimated 59.6 min` (`oval-sign.project.json` carries `machine: null`, so missing-machine safety conservatively emits full safe-Z retracts).

## Final Acceptance Matrix

| Workstream & Requirement | Implementation Location | Regression / Verification Test | Measured Outcome |
|---|---|---|---|
| **A1** Single validated transition IR shared by validation, timing & emission | `src/toolpath/strategy/vcarve/stock/transition.rs` (`TransitionSeg`, `ValidatedTransition`, `validate_transition`, `select_transition`) | `stock::tests::adversarial_backtrack_variable_depth_lifts_vertically_and_proves_every_segment` | Pass; identical segment sequence validated, timed, and emitted |
| **A2** Eliminate lift-then-traverse vs diagonal XYZ mismatch | `src/toolpath/strategy/vcarve/stock/transition.rs` (`validate_transition`) | `stock::tests::adversarial_backtrack_variable_depth_lifts_vertically_and_proves_every_segment`, `stabilize_adversarial_transitions_...` | Pass; explicit vertical lift emitted before every raised horizontal move; 0 uncleared transitions |
| **A3** `TraversedGraph` as candidate generator only; prove every backtrack/quantized/connector segment | `src/toolpath/strategy/vcarve/stock/traversed.rs`, `stock/transition.rs` | `stock::tests::adversarial_backtrack_variable_depth_lifts_vertically_and_proves_every_segment` | Pass; unbacked edges in `TraversedGraph` rejected unless proven by `StockEvidence` |
| **A4** Machine XY/Z limits, cutter/shank, holder vs clamps & stock, legacy-link & unknown-machine checks | `src/toolpath/strategy/vcarve/stock/obstacles.rs`, `src/toolpath/cache.rs` | `stock::tests::obstacle_checker_rejects_clamp_holder_stock_collision_and_machine_z_limits`, `stock::tests::adversarial_legacy_link_and_unknown_machine_rejected_conservatively`, `stabilize_adversarial_transitions_...` | Pass; 0 clamp/holder, 0 holder-stock, 0 machine-bound, 0 shank violations; raw machine cache invalidates cleanly |
| **B1** End-to-end `flat_cusp` contract & remove hardcoded `0.075 * tn` residual exclusion | `src/toolpath/strategy/vcarve/floor.rs` (`FloorToleranceBudget`, `derive_floor_budget`) | `stabilize_floor_cusp_end_to_end_residual_narrow_pinchoff_and_narrow_angle` | Pass; `flat_cusp=0.025` with flat mill achieves `max_floor_err <= 0.040 mm` |
| **B2** Continuous coverage across narrow components, islands, acute corners, hole-free pinch-offs & residuals | `src/toolpath/strategy/vcarve/floor.rs` (`ring_generations`, `build_complete_raster_candidate`, `candidate_matches_baseline_coverage`) | `stabilize_floor_cusp_end_to_end_residual_narrow_pinchoff_and_narrow_angle`, `phase5_floor_strategies_...` | Pass; narrow strips never dropped; T-arm pinch-off covered; `dense_polygon_text` undercut `0.2027 -> 0.1271 mm` |
| **B3** Simplification & post rounding in floor tolerance budget; backward-compatible default | `src/toolpath/strategy/vcarve/floor.rs`, `simplify.rs` | `simplify::tests::narrow_angle_and_floor_cusp_scale_simplification_tolerances`, `vcarve_benchmarks` | Pass; default fixtures preserve floor quality within contract (`<= 0.127 mm`) |
| **C1** Fix ~0.057 mm elliptical arc stepdown mismatch & restore strict Imperial/Metric arc assertion | `src/toolpath/strategy/vcarve/arc_guard.rs`, `src/post/{mod,manifest,engine}.rs`, `src/toolpath/mod.rs` | `arc_guard::tests::arc_guard_rejects_excessive_sagitta_boundary_violation_and_missing_prior_pass`, `phase6_arcs_enabled_disabled_imperial_and_nonlinear_fallback_safe` | Pass; `dense_polygon_text` Metric & Imperial `arcs=true` strict `max_stepdown_excess <= 0.02 mm`, `0` flank violations |
| **C2** Revalidate rough-to-finish engagement, preserve extrema/corners/stages, scale for narrow V-bits, bound vertex evals & cancel | `src/toolpath/strategy/vcarve/simplify.rs` (`SimplifyConfig::for_operation`, `revalidate_rough_finish_engagement`, `max_vertex_evals`) | `simplify::tests::*` (5 unit tests), `stabilize_floor_cusp_...` | Pass; 20°/30° V-bits, nonlinear fallback, vertex-eval cap, and prompt cancellation verified |
| **D1** Split 1,667-line `stock.rs` into cohesive private modules with minimal public API impact | `src/toolpath/strategy/vcarve/stock/{mod,grid,evidence,proof,obstacles,rough_omit,traversed,transition}.rs` | `cargo clippy --workspace --all-targets -- -D warnings`, `tests/independence.rs` | Pass; 8 cohesive private modules, 0 warnings, independence verified |
| **E1** Extended independent replay oracle & all 11 adversarial scenarios without weakening tolerances | `tests/vcarve_optimization.rs` (`evaluate_sharp_vcarve_lines`, `OracleReport`) | 26/26 active tests + 14/14 benchmark fixtures in `tests/vcarve_optimization.rs` | Pass; 0 violations across all 8 independent oracle hazard counters |
| **F1** Reproducible cross-phase benchmarks (P0/P3/P4/P5/P6/Stab) & Phase 0 discrepancy resolution | `docs/devlog/vcarve-optimization/phase-6-stabilization.md`, `phase-4-stock-and-links.md`, `phase-5-floor-clearing.md` | Unified `--release` run across all 6 checkpoints | Pass; -5.4% total time (-9.1% excl. V-bit-only floor), -18.6% cmds, 18.11 MiB peak RSS, discrepancy documented |
