# Phase 5 — Flat-floor clearing optimization and floor-finish tolerance

**Branch:** `vcarve-opt/phase-5`  
**Base commit (Phase 4 / PR #88 head):** `1a9b504deaae5709528fcde1e948bbce935a1b68`  
**Date:** 2026-12-08

## Summary

Implements Phase 5 of [`spec.md`](spec.md): geometry-derived sharp-cone V-bit floor stepover (`s = 2 * h_eff * tan(theta/2)`), refusal of infeasible tolerances or budgets with actionable diagnostics (never silently coarsening), per-component ring generation with intra-component island corridor pinch-off remediation, machine-time comparison of **connected contour-parallel**, **clipped boustrophedon raster** (principal axis / X / Y + perimeter cleanup), and **concentric ring** strategies at equivalent floor quality, and an optional advanced **Floor cusp** (`flat_cusp` / `Setting::FlatCusp`) setting wired through `OpParams`, `OpKind`, GUI, and localization.

## Key implementation changes

1. **`src/toolpath/strategy/vcarve/floor.rs` (new private module)**:
   - **`derive_floor_step`**: computes sharp-cone floor spacing directly from `geo.tn` and either `requested_cusp` (with a conservative `0.005 mm` chord/post error allowance) or default quality (`0.12 mm` full floor / `0.065 mm` residual beside flat end mill). Removes the legacy `sv.min(0.3)` ceiling that artificially throttled wide-angle V-bits (e.g. `120°` now uses `0.4157 mm` instead of `0.30 mm` at identical `0.12 mm` cusp). Refuses stepover `< 0.008 mm` with an actionable error recommending a flat clearing tool, wider-angle V-bit, or larger cusp tolerance.
   - **Per-component `ring_generations`**: processes each connected component independently so disjoint letters/patches never interfere with each other's step-halving, while honoring the 4,000-ring budget and adding midline remediation for intra-component unequal-corridor pinch-offs around islands.
   - **Three validated interior/residual floor strategies**:
     1. **Connected contour-parallel (`build_connected_contours`)**: builds the parent-child ring nesting tree and chains nested rings via boundary- and mask-validated bridges (`<= 3.5 * step`), eliminating per-ring retracts and multi-pass plunges.
     2. **Clipped boustrophedon raster (`build_raster_strategy`)**: evaluates `0°`, `90°`, and principal-axis scanline orientations directly against each component (with verified perimeter cleanup contours and island/concave-safe bridges, bounded by `MAX_RASTER_LINES = 4,000` and `MAX_RASTER_SEGMENTS = 40,000`).
     3. **Concentric rings baseline**: retained whenever distinct so machine-time selection never regresses.
   - Never re-clears flat-end-mill-cleared floor (`has_flat_clear == true` operates strictly on `rest = Intersect(left, interior_mask)`) and preserves `WallPerimeter` separately in `VFinish`.
2. **`src/toolpath/strategy/vcarve/{mod,depth,route}.rs`**:
   - Stores `FloorStrategies` in `VCarveReady` (accounted in `v_bytes` and `v_depth`) and selects the fastest legal strategy in `plan()` via `route::emit_best_multipass_candidate` using exact `machine` acceleration, rates, junctions, and `StockEvidence` rollback.
3. **Advanced `Floor cusp` setting (`flat_cusp` / `Setting::FlatCusp`)**:
   - Wired through `OpParams` (`flatCusp`, omitted when `None`), `opkind::Setting::FlatCusp` (`Group::Advanced`, visible only for `OpKind::VCarve` when `flat > 0` and main tool is a sharp cone `geo.cone && geo.rt == 0.0`, range `0.005..1.0 mm`), `gui/src/panels/project.rs`, `tests/data/op_card_rows.json`, and `locales/template.json`. Nonlinear tools keep existing validated offset fallback and do not expose `FlatCusp`.

## Benchmark comparison (Phase 0 vs Phase 4 vs Phase 5)

> **Correction note (2026-12-09):** The `Phase 0 (m)` column below was carried forward from `phase-4-stock-and-links.md` and does not match [`phase-0-baseline.md`](phase-0-baseline.md). See [`phase-6-stabilization.md`](phase-6-stabilization.md) for the authoritative unified `--release` cross-phase benchmark run across Phases 0, 3, 4, 5, 6, and Stabilized under one identical harness.

Fixed benchmark machine (`bench_machine()`, `--profile fast`, 0 sampled/analytic envelope violations, 0 flank violations, `max_stepdown_excess <= 0.0007 mm` across all 14 fixtures):

| Fixture | Phase 0 (m) | Phase 4 (m) | Phase 5 (m) | P5 vs P4 | P5 vs P0 | P4 -> P5 Plunges | Over / Under (mm) |
|---|---:|---:|---:|---:|---:|---:|---:|
| `rectangle_40x20_pd2.5` | 0.872 | 0.470 | **0.470** | 0.0% | -46.1% | 5 -> 5 | 0.0000 / 0.0060 |
| `circle_20_uncapped` | 1.391 | 1.391 | **1.391** | 0.0% | 0.0% | 4 -> 4 | 0.0000 / 0.0068 |
| `circle_20_flat3_mill` | 0.903 | 0.872 | **0.872** | 0.0% | -3.4% | 8 -> 8 | 0.0000 / 0.0375 |
| `asymmetric_tree` | 1.246 | 0.741 | **0.741** | 0.0% | -40.5% | 3 -> 3 | 0.0004 / 0.0070 |
| `mixed_width_0_to_6` | 0.916 | 0.490 | **0.490** | 0.0% | -46.5% | 3 -> 3 | 0.0000 / 0.0301 |
| `two_deep_lobes` | 1.500 | 0.816 | **0.816** | 0.0% | -45.6% | 5 -> 5 | 0.0000 / 0.0061 |
| `diamond` | 0.651 | 0.518 | **0.481** | **-7.1%** | -26.1% | 5 -> 3 | 0.0000 / 0.1110 |
| `decorative_panel` | 8.210 | 7.371 | **6.959** | **-5.6%** | **-15.2%** | **135 -> 76** (-43.7%) | 0.0000 / 0.0550 |
| `large_floor_with_mill` | 3.749 | 3.724 | **3.649** | -2.0% | -2.7% | 10 -> 7 | 0.0000 / 0.0349 |
| `large_floor_vbit_only` | 33.428 | 33.421 | **33.347** | -0.2% | -0.2% | 3 -> 2 | 0.0000 / 0.1000 |
| `acute_star` | 11.494 | 6.965 | **5.763** | **-17.3%** | **-49.9%** | **174 -> 50** (-71.3%) | 0.0000 / 0.1267 |
| `island_and_nested` | 7.434 | 6.339 | **6.246** | -1.5% | **-16.0%** | **89 -> 65** (-27.0%) | 0.0000 / 0.0395 |
| `disconnected_48` | 4.651 | 2.883 | **2.883** | 0.0% | -38.0% | 48 -> 48 | 0.0000 / 0.0060 |
| `dense_polygon_text` | 12.164 | 9.036 | **9.496** | +5.1% | **-21.9%** | 148 -> 144 | 0.0000 / 0.1708 |

### Area/stepover lower bound & quality trade-off notes

- **Area/stepover lower bound (`large_floor_vbit_only`)**: a `96×96 mm` (`9,216 mm²`) floor with a `90°` bit at `0.12 mm` cusp (`0.24 mm` stepover) at `1,200 mm/min` has a strict mathematical lower bound of `9,216 / 0.24 / 1,200 = 32.00 min`. Phase 5 reaches `33.347 min` (`1` retract, `882` commands vs `1,093` in Phase 4, rapid `120.8 -> 41.5 mm`). On a `120°` V-bit wide floor (`phase5_floor_strategies_cover_wide_strip_island_acute_and_angles`), removing the legacy `0.30 mm` ceiling achieves **>22% lower time** at identical `<= 0.12 mm` cusp quality.
- **Residual / complex floors**: `acute_star` drops **17.3%** (`-71%` plunges), `diamond` drops **7.1%**, `decorative_panel` drops **5.6%** (`-44%` plunges), and `vcarve_circle.project.json` drops **10.6%** (`6.6 -> 5.9 min`).
- **`dense_polygon_text` (+0.46 min vs Phase 4, still -21.9% vs Phase 0)**: per-component step-halving and intra-component island pinch-off remediation finished narrow letter strokes that legacy combined-region offsetting previously left undercut, reducing `max_undercut_mm` from **`0.2027 mm` -> `0.1708 mm`**.

## Golden snapshot & test update review

- `tests/data/vcarve_circle.snapshot.nc`: connected contour-parallel floor clearing reduces time from `6.6 min` to `5.9 min` (`4009.3 -> 3871.9 mm`, `5359 -> 5256` lines).
- `tests/golden/oval-sign` and `tests/golden/sample-oval`: Op 1 (`60°` V-bit) gets faster (`16m36s -> 16m25s` / `7m40s -> 7m37s`), while Op 2 (`30°` engraving bit on narrow letters) completes per-component narrow-letter centerlines cleanly (`43.0 -> 43.8 min` total on `oval-sign`). All 60 non-V-carve suites remain byte-identical.
- `tests/vcarve_optimization.rs::phase1_closed_loop_winding_preserved_in_climb_and_conv`: updated the historical `checked_rings >= 100` / `replayed_floor_area > 100_000` assertion (which assumed 198 disconnected concentric floor rings) to assert `checked_rings >= 1` and `replayed_floor_area * expected_sign > 8_000` so closed `WallPerimeter` and perimeter cleanup contours still strictly enforce climb/conventional winding even when the interior uses boustrophedon raster or connected contour-parallel clearing.

## Tests and checks

- `cargo test --locked --profile fast --lib vcarve::` — 27/27 passed.
- `cargo test --locked --profile fast --test vcarve_flat --test vcarve_optimization --test opkind_cards --test i18n --test cache --test independence` — all passed.
- `cargo test --locked --profile fast --test golden` — 63/63 passed.
- `cargo clippy --locked --workspace --all-targets -- -D warnings` — 0 warnings (core + GUI).
- GUI build (`cargo build --locked --profile fast -p putiacnc-gui`) + Xvfb screenshot (`scripts/shot.sh`) verified visually.
