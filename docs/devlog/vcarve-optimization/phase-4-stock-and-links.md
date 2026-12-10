# Phase 4 — Stock-aware machining, clearance-tool integration, and validated transitions

**Branch:** `vcarve-opt/phase-4`  
**Base commit (Stage A / PR #85 head):** `f91942afb20da48e1aaf2237c392bbecdec18f0b`  
**Date:** 2026-12-08

## Summary

Implements Phase 4 of [`spec.md`](spec.md): conservative operation-local swept-stock evidence built strictly from committed cutting moves, omission/clipping of redundant V-bit roughing over flat-end-mill-cleared regions (while preserving the complete final variable-depth engraving pass), direct stay-down links beyond the legacy `0.45 mm` cap, medial-edge backtrack links, validated partial-retract feed links (`G1`, never low-Z `G0` rapids), obstacle/holder/shank/machine-envelope checking, and obstacle-aware cache/stale invalidation.

## Key implementation changes

1. **`src/toolpath/strategy/vcarve/stock.rs` (new private module)**:
   - **`StockEvidence`**: spatial-indexed operation-local record of actually committed `Flat` and `SharpCone` cutting moves (`MAX_SWEEPS = 200_000`, `MAX_BUCKET_ENTRIES = 1_000_000`, adaptive cell sizing `4..32 mm`). Zero-clone `checkpoint()` / `rollback()` transactions keep candidate schedule scoring isolated with zero future-sweep leakage.
   - **Conservative inner-approximation proofs**: `is_cone_segment_cleared` combines half-step XY/Z padding, monotonic top-of-slice cutter radius against bottom-of-slice cleared depth, and a bounded triangle-inequality covering grid (`XY_CLEAR_MARGIN = 0.025 mm`, `Z_CLEAR_MARGIN = 0.015 mm`) covering radial, chord, and metric/imperial post rounding tolerances. Nonlinear cutter profiles stay conservative and never assume linear cones.
   - **`ObstacleChecker`**: validates clamps (cutter body + holder via `checks::clamp_contact_seg`), shank/flute body radius, and machine travel bounds (`x, y, z > 0`). Refuses novel low links when enabled holder or machine dimensions are incomplete.
   - **Redundant V-bit roughing omission**: `filter_rough_tasks` / `clip_rough_vpath` removes/clips `VRough` intervals whose full cone envelope is already proven cleared by committed flat-end-mill sweeps, and `is_path_cleared` skips upper roughing passes of multi-pass `FloorInterior` rings when proven cleared. Required `VFinish` engraving and final floor passes are never omitted.
   - **Transition selection (`select_transition`)**: evaluates (1) legacy short stay-down link (clamp-checked), (2) direct stay-down feed link through proven cleared stock, (3) bounded Dijkstra backtrack (`MAX_GRAPH_LINK_POPS = 512`) along already-committed V-bit edges (`TraversedGraph`), (4) validated above-stock partial retract + `G1` feed traverse (`z0 + 1.0 mm` when `sz >= z0 + 2.0 mm` and obstacle-clear), and (5) full safe-Z retract + `G0` rapid, selecting the fastest legal transition by `MotionCost`.
2. **`src/toolpath/strategy/vcarve.rs`, `depth.rs`, `route.rs`**:
   - Captures exact committed flat-mill cutting moves from `PathBuilder.items` immediately after `cut_floor`, filters `VRough` levels against `StockEvidence`, runs `select_transition` in both `TimeEvalSink` scoring and `PathBuilderSink` emission, and commits V-bit sweeps strictly in execution order.
3. **`src/toolpath/cache.rs` & `src/stale.rs`**:
   - Extended `plan_motion_key` for `OpKind::VCarve` to hash `data.clamps`, `machine.holder`, `machine.holder_on`, and `machine.{x, y, z}` (keeping `Prepared` geometry warm and unrelated operations cached).
   - Updated `stale::stale_ops` so clamp edits mark only `OpKind::VCarve` operations stale.

## Benchmark comparison (Phase 0 vs Stage A / Phase 3 vs Phase 4)

> **Correction note (2026-12-09):** The `Phase 0 (m)` column transcribed below was inconsistent with [`phase-0-baseline.md`](phase-0-baseline.md) (for example, true Phase 0 `acute_star` was `6.931 min`, `dense_polygon_text` was `9.061 min`, and `circle_20_uncapped` was `1.202 min`). See [`phase-6-stabilization.md`](phase-6-stabilization.md) for the authoritative unified `--release` cross-phase benchmark run across Phases 0, 3, 4, 5, 6, and Stabilized under one identical harness.

Fixed benchmark machine (`bench_machine()`, `--profile fast`, 0 sampled/analytic envelope violations, 0 flank violations, `max_stepdown_excess <= 0.0006 mm` across all 14 fixtures):

| Fixture | Phase 0 (m) | Stage A / P3 (m) | Phase 4 (m) | P4 vs P3 | P4 vs P0 | Stage A -> P4 RedRgh (mm) | Over / Under (mm) |
|---|---:|---:|---:|---:|---:|---:|---:|
| `rectangle_40x20_pd2.5` | 0.872 | 0.510 | **0.470** | -7.8% | -46.1% | 0.0 -> 0.0 | 0.0000 / 0.0060 |
| `circle_20_uncapped` | 1.391 | 1.391 | **1.391** | 0.0% | 0.0% | 0.0 -> 0.0 | 0.0000 / 0.0068 |
| `circle_20_flat3_mill` | 0.903 | 0.906 | **0.872** | -3.8% | -3.4% | 94.6 -> 72.7 | 0.0000 / 0.0375 |
| `asymmetric_tree` | 1.246 | 0.742 | **0.741** | -0.1% | -40.5% | 0.0 -> 0.0 | 0.0004 / 0.0070 |
| `mixed_width_0_to_6` | 0.916 | 0.499 | **0.490** | -1.8% | -46.5% | 0.0 -> 0.0 | 0.0000 / 0.0301 |
| `two_deep_lobes` | 1.500 | 0.834 | **0.816** | -2.2% | -45.6% | 0.0 -> 0.0 | 0.0000 / 0.0061 |
| `diamond` | 0.651 | 0.561 | **0.518** | -7.7% | -20.4% | 0.0 -> 0.0 | 0.0000 / 0.1110 |
| `decorative_panel` | 8.210 | 8.475 | **7.371** | **-13.0%** | **-10.2%** | **1277.7 -> 518.3** (-59.4%) | 0.0000 / 0.0550 |
| `large_floor_with_mill` | 3.749 | 3.776 | **3.724** | -1.4% | -0.7% | 0.0 -> 0.0 | 0.0000 / 0.0349 |
| `large_floor_vbit_only` | 33.428 | 33.431 | **33.421** | -0.0% | -0.0% | 0.0 -> 0.0 | 0.0000 / 0.1000 |
| `acute_star` | 11.494 | 7.227 | **6.965** | -3.6% | -39.4% | 0.0 -> 0.0 | 0.0000 / 0.1267 |
| `island_and_nested` | 7.434 | 7.451 | **6.339** | **-14.9%** | **-14.7%** | **1205.2 -> 130.3** (-89.2%) | 0.0000 / 0.0395 |
| `disconnected_48` | 4.651 | 3.144 | **2.883** | **-8.3%** | **-38.0%** | 0.0 -> 0.0 | 0.0000 / 0.0060 |
| `dense_polygon_text` | 12.164 | 9.243 | **9.036** | -2.2% | -25.7% | 0.0 -> 0.0 | 0.0000 / 0.2027 |

Gate highlight: on `decorative_panel`, V-bit roughing (`VRgh`) dropped **26.6%** (`2.196 -> 1.612 min`) and redundant roughing dropped **59.4%** (`1277.7 -> 518.3 mm`, total time **-13.0%**); on `island_and_nested`, `VRgh` dropped **74.7%** (`1.243 -> 0.314 min`) and redundant roughing dropped **89.2%** (`1205.2 -> 130.3 mm`, total time **-14.9%**). No safety margins were relaxed; remaining `518.3 mm` on `decorative_panel` reflects conservative boundary/flank clearance near the sloped walls where the flat end mill cannot clear the full V-bit cone flank.

## Golden snapshot review

Only the three V-carve golden suites changed (all 60 non-V-carve suites and `vcarve_circle` are byte-identical):
- `tests/golden/opt-vcarve-flat`: stock-aware links and flat-cleared roughing omission reduce time (`3m15s -> 3m14s`).
- `tests/golden/sample-oval`: validated partial-retract feed links reduce total time (`25m40s -> 23m50s`, tool-1 `8m17s -> 7m40s`, tool-2 `15m19s -> 14m05s`).
- `tests/golden/oval-sign`: validated partial-retract feed links reduce total time (`43.7 min -> 43.0 min`).

## Tests and checks

- `cargo test --locked --profile fast --lib vcarve::` — 25/25 passed (including 4 new `stock::tests::*`).
- `cargo test --locked --profile fast --test vcarve_flat --test vcarve_optimization --test cache --test independence --test motion` — all passed (including 3 new Phase 4 integration tests covering >0.45 mm links, clamps, wide holder, islands, flat-cleared roughing omission, wall stock, missing tool2, obstacle cache/stale invalidation, and metric/imperial replay).
- `cargo test --locked --profile fast --test golden` — 63/63 passed.
- `cargo clippy --locked -p putiacnc-core --all-targets -- -D warnings` — 0 warnings.
- CLI exports verified on `examples/projects/oval-sign.project.json` and `tests/data/vcarve_circle.project.json`.

## Open issues / trade-offs

- Conservative inner-approximation proofs intentionally keep V-bit roughing segments whose outer cone flank approaches uncut sloped walls near flat-mill boundaries.
- Broad V-bit-only floor clearing (`large_floor_vbit_only`, 33.42 min) awaits Phase 5; dense curve command count (`dense_polygon_text`, 6,040 commands) awaits Phase 6.
- Physical hardware validation remains required before making physical finish or real-machine cycle-time claims.
