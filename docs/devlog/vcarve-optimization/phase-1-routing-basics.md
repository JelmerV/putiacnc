# Phase 1 — Correct endpoint-aware path ordering

Index: [vcarve-optimization](README.md) · [spec](spec.md) · prev: [phase 0](phase-0-baseline.md) · next: pending (`phase-2-depth-and-finish.md`)

Branched from Phase 0 (`vcarve-opt/phase-0` at `5c6db46b648f22e9956931661f236c03d508314b`, PR #82 CI green). Replaced V-carve's start-point-only `nearest_order` scheduling with endpoint-aware routing (`src/toolpath/strategy/vcarve/route.rs`) using actual exits (including even/odd multi-pass parity), legal open-path reversals, winding-preserving closed-loop entry rotation, deterministic bounded spatial-grid ordering beyond 2,000 paths, machine-motion cache invalidation, and `Strategy::plan` cancellation.

## What changed

- **Motion-aware plan cache (`src/toolpath/cache.rs`, `src/toolpath/mod.rs`)**:
  - Added `plan_motion_key(data, machine, k)` hashing `(rapid, tsc, rate, rate_y, rate_z, accel, accel_y, accel_z, junction)` for `OpKind::VCarve` (and a constant key for other ops).
  - Keyed `CacheState::plan` by `(OpKey, OpKey, [u64; 3])`. Editing machine motion parameters invalidates only V-carve `Planned` routes while keeping `Prepared` Voronoi geometry warm and leaving unrelated operations cached.
  - Audited `src/stale.rs`: `stale_ops` already invalidates all ops on `machine` edits, staying consistent with the cache.
- **Planner cancellation (`src/toolpath/strategy/mod.rs` and all 9 strategies)**:
  - Extended `Strategy::plan` to accept `cancel: &Cancel` (minimal mechanical signature change across all strategies; no change to `geom::nearest_order` or any other strategy's output).
- **Endpoint-aware V-carve router (`src/toolpath/strategy/vcarve/route.rs`, `src/toolpath/strategy/vcarve.rs`)**:
  - `VPath` distinguishes reversible open medial paths from direction-sensitive closed contours (climb/conventional winding preserved).
  - `path_endpoints` computes exact entry, first-pass entry Z, and exit 3D coordinates accounting for multi-pass even/odd reversal parity.
  - `rotate_closed`, `best_closed_entry`, and `best_closed_entry_between` pick legal vertices or collinear edge interior points on closed contours without changing winding, closure, or swept 3D geometry.
  - `MotionCost` and `estimate_items_time` score transitions and complete routes using exact `motion::cap_speed` and `motion::retime` physics.
  - `SpatialGrid` indexes path endpoints deterministically for large jobs (`N > 512`, including `> 2,000` paths).
  - For interactive path counts (`2..=600`), bounded incremental local search runs orientation-flip, bounded 2-opt (window 24, parity-aware), and pair-aware closed-loop re-rotation using `O(1)`/`O(window)` local cost deltas.
  - Non-regression guard: `emit_vcarve_paths` scores both the optimized schedule and the Phase 0 baseline schedule under `estimate_items_time` and retains the cheaper equally-safe candidate.

## Benchmark comparison (Phase 0 -> Phase 1)

Fixed `bench_machine()`, `--profile fast`, median of 5 cold/warm generation runs. Times are deterministic estimates from `motion::retime` + `cap_speed` (not physical CNC measurements). All 14 fixtures recorded `0` envelope violations, `0` stepdown excess violations, and `0` overcut/undercut regressions.

| Fixture | Time P0 -> P1 (min, Δ%) | Rapid P0 -> P1 (mm, Δ%) | Retracts | Plunges | Cmds | Over/Under (mm) | Cold P0 -> P1 (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|
| `rectangle_40x20_pd2.5` | 0.583 -> 0.583 (+0.0%) | 37.78 -> 37.78 (+0.0%) | 1 -> 1 | 1 -> 1 | 38 -> 38 | 0.0000 / 0.0060 | 0.20 -> 0.25 |
| `circle_20_uncapped` | 1.202 -> 1.202 (+0.0%) | 73.97 -> 73.97 (+0.0%) | 1 -> 1 | 4 -> 4 | 2437 -> 2437 | 0.0000 / 0.0068 | 31.02 -> 32.48 |
| `circle_20_flat3_mill` | 0.889 -> 0.889 (-0.1%) | 113.34 -> 111.78 (-1.4%) | 4 -> 4 | 7 -> 7 | 1804 -> 1804 | 0.0000 / 0.0375 | 434.40 -> 461.60 |
| `asymmetric_tree` | 1.076 -> 1.076 (+0.0%) | 37.78 -> 37.78 (+0.0%) | 1 -> 1 | 1 -> 1 | 510 -> 510 | 0.0004 / 0.0070 | 1.57 -> 1.72 |
| `mixed_width_0_to_6` | 0.747 -> 0.747 (+0.0%) | 41.12 -> 41.12 (+0.0%) | 1 -> 1 | 1 -> 1 | 96 -> 96 | 0.0000 / 0.0301 | 0.67 -> 0.71 |
| `two_deep_lobes` | 1.154 -> 1.153 (-0.1%) | 41.12 -> 39.50 (-3.9%) | 1 -> 1 | 1 -> 1 | 138 -> 138 | 0.0000 / 0.0061 | 0.82 -> 0.88 |
| `diamond` | 0.816 -> 0.532 (-34.8%) | 254.37 -> 138.67 (-45.5%) | 12 -> 4 | 12 -> 4 | 139 -> 124 | 0.0000 / 0.1110 | 0.74 -> 1.41 |
| `decorative_panel` | 9.043 -> 9.037 (-0.1%) | 1136.74 -> 1131.29 (-0.5%) | 28 -> 28 | 119 -> 119 | 5461 -> 5464 | 0.0000 / 0.0550 | 23.74 -> 34.33 |
| `large_floor_with_mill` | 3.757 -> 3.664 (-2.5%) | 543.55 -> 387.41 (-28.7%) | 10 -> 8 | 10 -> 8 | 345 -> 342 | 0.0000 / 0.0349 | 2.73 -> 5.72 |
| `large_floor_vbit_only` | 33.415 -> 33.383 (-0.1%) | 147.30 -> 52.11 (-64.6%) | 2 -> 2 | 3 -> 3 | 1091 -> 1091 | 0.0000 / 0.1000 | 3.43 -> 36.59 |
| `acute_star` | 6.931 -> 6.758 (-2.5%) | 495.13 -> 458.31 (-7.4%) | 21 -> 17 | 149 -> 147 | 5914 -> 5908 | 0.0000 / 0.1267 | 101.69 -> 117.33 |
| `island_and_nested` | 7.793 -> 7.689 (-1.3%) | 1240.42 -> 1194.55 (-3.7%) | 32 -> 26 | 82 -> 76 | 2546 -> 2538 | 0.0000 / 0.0395 | 14.84 -> 21.39 |
| `disconnected_48` | 3.691 -> 3.637 (-1.5%) | 1148.13 -> 986.14 (-14.1%) | 48 -> 48 | 48 -> 48 | 578 -> 578 | 0.0000 / 0.0060 | 3.45 -> 12.79 |
| `dense_polygon_text` | 9.061 -> 8.732 (-3.6%) | 698.64 -> 460.34 (-34.1%) | 29 -> 14 | 136 -> 121 | 5955 -> 5946 | 0.0000 / 0.2027 | 46.99 -> 59.85 |

Notes on targeted disconnected-path travel:
- On `disconnected_48` (short 4 mm-wide rectangles with 48 fixed Z retracts), horizontal rapid distance dropped `-14.1%` (`1148.13 -> 986.14 mm`).
- On `phase1_disconnected_long_strokes_and_grid_improve_travel` (long 50 mm strokes where start-based `nearest_order` jumps across stroke length), endpoint-aware routing achieves `> 25%` travel reduction.
- On `dense_polygon_text` and `diamond`, closed-loop rotation and endpoint linking cut rapid distance by `34.1%` and `45.5%` and retracts by `51.7%` and `66.7%`.

## Golden snapshot review

Only the 4 V-carve golden cases changed; all 59 non-V-carve cases (including `tx35`, `pocket_island`, `outside_ramp`, `vbit_profile`, `flute_column`, `sample_box`, `sample_relief`, `sample_name_plate`) remain byte-identical:

- `tests/data/vcarve_circle.snapshot.{nc,json}`: closed floor rings now rotate their entry point to the vertex closest to the previous exit/origin (`X54.993 Y40.377` vs `X63.732 Y35.308`), reducing estimated time `398.5 s -> 396.7 s` (`4009.7 -> 4008.8 mm` cutting) at identical coverage and winding.
- `tests/golden/opt-vcarve-flat/*` (5 files): closed floor-ring rotation and V-bit path ordering reduce cutting length (`4058 -> 4054 mm`), line count (`387 -> 382`), and estimated time (`3 min 16 s -> 3 min 15 s`).
- `tests/golden/oval-sign/*` (60 files) and `tests/golden/sample-oval/*` (60 files): improved V-carve path order and closed-loop entries across all posts/units reduce total estimated time (`oval-sign`: `42 min 17 s -> 41 min 55 s`; `sample-oval`: `24 min 14 s -> 23 min 54 s`), cutting length (`17140 -> 17134 mm`), and line count. Non-V-carve operations are unchanged.

## Verification

- Unit tests: `cargo test --locked --profile fast --lib vcarve::route` (4/4 passed: endpoint parity mistake, even/odd pass exits, closed-loop winding & closure, >2,000-path deterministic spatial ordering).
- Integration tests (`--profile fast`): `vcarve_optimization` (11/11 passed, including new Phase 1 tests for long disconnected strokes, motion cache invalidation keeping `Prepared` warm and unrelated ops cached, climb/conv winding preservation, and >2,000-path end-to-end determinism/boundedness), `vcarve_flat` (15/15), `vcarve_limits` (1/1), `cache` (5/5), `ordering` (2/2), `independence` (5/5), `motion` (4/4 — updated `an_acceleration_makes_a_job_of_short_moves_take_longer` to keep exact byte-equality for `pocket_island`/`outside_ramp` and assert safety/geometry invariants for motion-aware `vcarve_circle`, since Phase 1 V-carve routing intentionally consults `machine.accel`), `tx35` (14/14), `docs_links` (2/2), `golden` (63/63 after reviewing and updating the 4 V-carve snapshot sets).
- Lint: `cargo clippy --locked -p putiacnc-core --all-targets -- -D warnings` (0 warnings).
- CLI exports:
  - `putia-gcode tests/data/vcarve_circle.project.json -o /tmp/phase1_vcarve_circle.nc`: exit 0, `note: Op 1: Effective V-carve depth limit: 3 mm.`, `5354 lines, cutting 4008.8 mm, estimated 6.6 min`.
  - `putia-gcode examples/projects/oval-sign.project.json -o /tmp/phase1_oval_sign.nc`: exit 0, `note: Op 1: Effective V-carve depth limit: 2.4 mm.`, `note: Op 2: Effective V-carve depth limit: 1 mm.`, `40671 lines, cutting 17133.7 mm, estimated 41.9 min`.
- Status: **locally validated**; full workspace CI launched via stacked draft PR targeting `vcarve-opt/phase-0`.

## Traps for Phase 2

- Phase 1 still uses whole-path capped passes inside `emit_scheduled`. Phase 2 must replace that with stage-ordered roughing (`FlatRough -> VRough level 1..k -> FloorFinish -> VFinish`), splitting variable-depth segments at exact `d_f = k * P` crossings and validating every split segment against `Boundary` and same-centerline axial-increment proof.
- In `vcarve.rs`, distinguish `WallPerimeter` (from `perimeter`, finished in `VFinish` at `zmax` with preserved winding) from `FloorInterior` (remaining interior rings finished in `FloorFinish` before `VFinish` so broad cleared floors are never repeated during final engraving).
