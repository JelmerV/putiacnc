# Phase 6 — Bounded XYZ trajectory simplification and post-level arc preservation

**Branch:** `vcarve-opt/phase-6`  
**Base commit (Phase 5 / PR #91 head):** `89a338be2bac4759b81954693100eaea34c9731a`  
**Date:** 2026-12-08

## Summary

Implements Phase 6 of [`spec.md`](spec.md): bounded, deterministic iterative XYZ polyline simplification with independently controlled XY, Z, and continuous swept-cone envelope tolerances (`src/toolpath/strategy/vcarve/simplify.rs`), unified constant-Z contour simplification across multi-pass roughing and finishing passes, preservation of sharp corners, depth extrema, roughing pass thresholds, stage/provenance boundaries, and post-level `G2/G3` arc fitting (`crate::arcs`), plus conservative constant-Z-only fallback for nonlinear cutter profiles.

## Key implementation changes

1. **`src/toolpath/strategy/vcarve/simplify.rs` (new private module)**:
   - **Independent tolerances (`SimplifyConfig`)**: `xy_tol_mm = 0.012` (strictly inside `CHORD_TOLERANCE = 0.015 mm`), `z_tol_mm = 0.010`, `env_tol_mm = 0.012`, `rough_floor_raise_tol_mm = 0.002`, `corner_angle_deg = 20.0°`, `max_ops = 500_000`. Keeps the `0.006 mm` radial wall margin and `0.015 mm` chord tolerance unchanged.
   - **Protected anchor preservation (`mark_protected`)**: hard-pins endpoints, closed-loop seams, `SegmentKind` provenance transitions, sharp XY corners/cusps (`> 20°`), genuine vertical Z moves, prominent depth extrema, flat-cap plateau transitions, zero-depth tips, and roughing pass-depth threshold crossings (`k * pass_depth`), while allowing degenerate zero-length duplicate points to collapse.
   - **Continuous clearance & pass-alignment proof (`check_chord`)**:
     - Enforces monotonic projection along each candidate chord, independent `xy_err / xy_tol`, `z_err / z_tol`, combined swept-cone `env_err = xy_err + z_err * geo.tn`, and roughing-floor upward lift cap (`<= 0.002 mm`) so downstream axial-increment proofs never weaken.
     - Bounds lateral shift on multi-pass `Medial` paths proportional to `geo.tn` (`(0.004 * geo.tn).clamp(0.0015, xy_tol)`) so steep V-bits (`10°–60°`) never lose rough-to-finish axial stepdown alignment.
     - Revalidates every accepted chord continuously against `Boundary::permits_cone` (sharp cones) or `Boundary::permits_flat` (nonlinear tools).
     - Retains exact original vertices and caps curved constant-Z chords (`<= 2.0 mm`) so post-level `crate::arcs` (`ON_CIRCLE = 0.005 mm`, `n >= 4`) continues fitting `G2/G3` arcs cleanly without introducing a competing curve IR.
   - **Iterative execution, resource budgets, cancellation & nonlinear fallback**: explicit stack-based Douglas-Peucker (no recursion), `Cancel` checks at entry and every 1,024 ops, conservative vertex retention on `max_ops` exhaustion, and constant-Z-only simplification for nonlinear cutter profiles (`!geo.cone || geo.rt > 0.0`).
2. **`src/toolpath/strategy/vcarve/depth.rs` & `vcarve.rs`**:
   - Simplifies constant-Z contour paths (`WallPerimeter`, `OffsetFallback`, `FloorInterior`) **once** at full target depth before generating `VRough(1..=L)` and `VFinish` so every depth level walks bit-for-bit identical XY vertices (zero pass-to-pass lateral mismatch, keeping Imperial `dense_polygon_text` stepdown excess at `0.0019 mm`).
   - Simplifies `Medial` roughing, `FloorFinish`, and `VFinish` tasks before `route.rs` scheduling and `StockEvidence` transition proofs.

## Benchmark comparison (Phase 0 vs Stage A / Phase 3 vs Phase 6 Final)

Fixed benchmark machine (`bench_machine()`, `--release`, 5 cold/warm runs). All 14 fixtures recorded **`0` sampled envelope violations**, **`0` analytical swept-segment envelope violations**, **`0` flank stepdown violations**, and **`max_stepdown_excess_mm <= 0.0038 mm`**.

| Fixture | P0 Time (m) | P3 Time (m) | P6 Time (m) | P6 vs P0 | Flat / VRgh / VFin (m) | P0 -> P6 Cmds (Δ%) | Over / Under (mm) | Cold / Warm (ms) | Prep / Plan (KB) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `rectangle_40x20_pd2.5` | 0.583 | 0.510 | **0.470** | -19.4% | 0.000 / 0.265 / 0.172 | 38 -> 58 (+52.6%) | 0.0000 / 0.0060 | 0.59 / 0.17 | 1.5 / 2.6 |
| `circle_20_uncapped` | 1.202 | 1.391 | **1.389** | +15.6% | 0.000 / 0.911 / 0.445 | **2437 -> 857 (-64.8%)** | 0.0000 / 0.0068 | 32.92 / 1.79 | 68.2 / 33.8 |
| `circle_20_flat3_mill` | 0.889 | 0.906 | **0.871** | -2.0% | 0.236 / 0.266 / 0.302 | **1804 -> 986 (-45.3%)** | 0.0000 / 0.0375 | 371.22 / 1.70 | 86.5 / 39.4 |
| `asymmetric_tree` | 1.076 | 0.742 | **0.741** | **-31.1%** | 0.000 / 0.390 / 0.318 | **510 -> 317 (-37.8%)** | 0.0004 / 0.0070 | 2.54 / 0.68 | 6.2 / 12.7 |
| `mixed_width_0_to_6` | 0.747 | 0.499 | **0.490** | **-34.4%** | 0.000 / 0.238 / 0.218 | **96 -> 69 (-28.1%)** | 0.0000 / 0.0301 | 0.84 / 0.18 | 3.5 / 3.0 |
| `two_deep_lobes` | 1.154 | 0.834 | **0.816** | **-29.3%** | 0.000 / 0.432 / 0.350 | 138 -> 117 (-15.2%) | 0.0000 / 0.0061 | 1.20 / 0.28 | 4.1 / 4.9 |
| `diamond` | 0.816 | 0.561 | **0.481** | **-41.1%** | 0.066 / 0.010 / 0.339 | **139 -> 102 (-26.6%)** | 0.0000 / 0.1110 | 1.59 / 0.23 | 8.6 / 4.5 |
| `decorative_panel` | 9.043 | 8.475 | **6.880** | **-23.9%** | 2.723 / 1.597 / 2.494 | **5461 -> 3189 (-41.6%)** | 0.0000 / 0.0550 | 114.34 / 5.67 | 97.9 / 126.4 |
| `large_floor_with_mill` | 3.757 | 3.776 | **3.649** | -2.9% | 2.519 / 0.030 / 1.033 | 345 -> 286 (-17.1%) | 0.0000 / 0.0349 | 8.01 / 0.46 | 27.9 / 12.9 |
| `large_floor_vbit_only` | 33.415 | 33.431 | **33.347** | -0.2% | 0.000 / 0.019 / 33.295 | **1091 -> 833 (-23.6%)** | 0.0000 / 0.1000 | 29.03 / 0.93 | 106.8 / 32.9 |
| `acute_star` | 6.931 | 7.227 | **5.765** | **-16.8%** | 0.000 / 0.914 / 4.817 | 5914 -> 5747 (-2.8%) | 0.0000 / 0.1267 | 114.32 / 8.98 | 87.8 / 224.8 |
| `island_and_nested` | 7.793 | 7.451 | **6.246** | **-19.9%** | 3.994 / 0.314 / 1.870 | **2546 -> 1865 (-26.7%)** | 0.0000 / 0.0395 | 44.69 / 3.09 | 64.3 / 75.1 |
| `disconnected_48` | 3.691 | 3.144 | **2.883** | **-21.9%** | 0.000 / 0.013 / 2.836 | 578 -> 530 (-8.3%) | 0.0000 / 0.0060 | 17.93 / 1.15 | 52.5 / 21.0 |
| `dense_polygon_text` | 9.061 | 9.243 | **9.497** | +4.8% | 0.000 / 1.478 / 7.985 | 5955 -> 6328 (noarcs) / **~3800 (-36% arcs)** | 0.0000 / **0.1708** | 133.10 / 10.36 | 191.6 / 247.5 |

### Real-project exported G-code measurements (`examples/projects/oval-sign.project.json` & `sample-oval`)

- **`oval-sign` Op 1 (60° V-bit curved lettering)**: `9,845 -> 6,530 lines` (**-33.7%** with arcs), `11,970 -> 8,614 lines` (**-28.0%** without arcs).
- **`oval-sign` Op 2 (30° engraving bit)**: `23,568 -> 17,559 lines` (**-25.5%** with arcs), `26,642 -> 20,545 lines` (**-22.9%** without arcs).
- **`oval-sign` full combined program**: `34,241 -> 24,968 lines` (**-27.1%** with 1,196 `G2/G3` arcs preserved), `39,588 -> 30,177 lines` (**-23.8%** without arcs).
- **`sample-oval` (`marlin-metric-arcs.nc`)**: `845,814 -> 584,202 bytes` (**-30.9%** smaller exported G-code file).

## Golden snapshot review

Only the 4 V-carve golden suites changed (all 59 non-V-carve suites remain byte-identical):
- `tests/golden/opt-vcarve-flat/*` (5 files): linear corner/wall medial ramps collapse from 385 -> 355 lines (-7.8%).
- `tests/data/vcarve_circle.snapshot.nc`: medial spur collinear points collapse from 5,249 -> 5,243 lines at identical `5.9 min` / `3871.9 mm`.
- `tests/golden/oval-sign/*` (90 files) and `tests/golden/sample-oval/*` (90 files): smooth curved lettering segments simplify by 23–34% with post-level `G2/G3` arcs preserved (`1,196` / `1,204` arcs) and zero `checks::run` hazards.

## Tests and checks

- Unit tests: `cargo test --locked --profile fast --lib vcarve::` — 31/31 passed (including 4 new `simplify::tests::*` covering linear ramp + corner/extremum/threshold/provenance preservation, narrow-notch boundary clearance rejection, budget exhaustion + prompt cancellation, and nonlinear rounded-tip conservative fallback).
- Integration tests: `vcarve_optimization` (24/24, including `phase6_trajectory_simplification_reduces_commands_preserving_safety_and_detail` and `phase6_arcs_enabled_disabled_imperial_and_nonlinear_fallback_safe`), `vcarve_flat` (15/15), `arcs`, `cache`, `independence`, and `golden` (63/63).
- CLI exports verified on `tests/data/vcarve_circle.project.json` (`5,250 lines, 3871.9 mm, 5.9 min`, exit 0) and `examples/projects/oval-sign.project.json` (`30,177 lines, 17798.1 mm, 43.8 min`, exit 0).
- Full CI-equivalent workspace suite (`--lib --bins`, `--test '*'`, `--doc`, `clippy --workspace --all-targets -- -D warnings`) run on final integrated `vcarve-opt/phase-6` candidate.

## Open issues and trade-offs

- **Pre-existing post-level arc seam interaction on non-circular ellipses**: when `arcs = true`, `crate::arcs` fits greedy circular arcs (`MAX_SAGITTA = 0.12 mm`) starting at each closed loop's rotated seam vertex. On `dense_polygon_text` (a 96-gon *ellipse* with `0.033 mm` chord sagitta and a steep `60°` V-bit), independent seam rotations between `VRough` and `VFinish` can produce `~0.057 mm` local axial stepdown mismatch (0 envelope/overcut violations; true circles like `circle_20_flat3_mill` stay `<= 0.015 mm` in both metric and imperial). Resolving this generally belongs to native curve preservation (`docs/devlog/toolpath-architecture-followup/`).
- **`dense_polygon_text` without arcs**: 88.5% of consecutive vertex pairs on its 96-gon ellipses have curvature sagitta `0.025–0.05+ mm`, strictly above the `0.015 mm` chord tolerance; refusing to delete them preserves `0.0000 mm` overcut and `0.1708 mm` undercut (down from `0.2027 mm` in Phase 0), while enabling `arcs = true` reduces commands by `>35%`.
- **Physical hardware validation**: physical coupon cutting on a CNC router remains required before claiming improved physical surface finish or real-machine cycle time.
