# Phase 2 — Depth-aware roughing and complete variable-depth finish

Index: [vcarve-optimization](README.md) · [spec](spec.md) · prev: [phase 1](phase-1-routing-basics.md) · next: pending (`phase-3-medial-graph.md`)

Branched from Phase 1 (`vcarve-opt/phase-1` at `4179c88dbef5025a01d7dd3297169f31f8354825`, PR #83 CI green). Replaced whole-path repeated capped passes with explicit rough-first, complete-variable-depth-finish machining stages (`src/toolpath/strategy/vcarve/depth.rs`) following Section 3.3 and Section 3.4 of `spec.md`.

## What changed

- **Path role classification (`src/toolpath/strategy/vcarve.rs`, `src/toolpath/strategy/vcarve/route.rs`)**:
  - Classified prepared V-carve paths into `PathRole::Medial` (variable-depth engraving), `PathRole::WallPerimeter` (capped floor perimeter with preserved climb/conventional winding), `PathRole::FloorInterior` (interior/residual V-bit floor clearing rings), and `PathRole::OffsetFallback` (nonlinear/fallback contours).
- **Depth-stage planner (`src/toolpath/strategy/vcarve/depth.rs`)**:
  - Normative execution order:
    1. `FlatRough`: optional flat end mill on tool slot 1 (unchanged).
    2. `VRough` levels `j = 1..=L`: for variable-depth sharp-cone medial paths with `max d_f > P`, splits segments at every exact integer threshold crossing `d_f = k * P` (`split_at_thresholds`), retains only active runs where `d_f > j * P` with exact linear `rough_depth_j(s) = min(max(0, d_f(s) - P), j * P)`, handles closed variable-depth loop seam wrap-around, trims already-roughed DFS backtrack tails/duplicate runs within the same level, and validates every split subsegment against `Boundary::permits_cone` plus constructive same-centerline axial-increment proof (`ru <= prev_u + P`). Falls back conservatively to complete capped passes if any proof fails.
    3. `FloorFinish`: executes all `FloorInterior` residual floor rings locally in place with legal `<= P` stepdowns BEFORE `VFinish`, so broad or residual floors are cleared before final engraving and are never repeated during `VFinish`.
    4. `VFinish`: complete final pass of all `Medial` paths at exact variable depth `d_f(s)`, plus `WallPerimeter` and `OffsetFallback` at target depth. Shallow paths (`max d_f <= P`) emit zero roughing tasks and are cut once on their final pass.
- **Stage emitter safety (`src/toolpath/strategy/vcarve/route.rs`, `src/toolpath/strategy/vcarve/medial.rs`)**:
  - Exposed `Boundary::permits_cone` for split-segment revalidation.
  - Added `emit_stage_paths` (single-pass per stage) and `emit_multipass_stage_paths` (local multi-pass for `FloorFinish`).
  - Capped horizontal stay-down links at `link_z = cur.max(entry_z).max(z0 - pass_depth)` so no stay-down link can cross uncut stock deeper than `pass_depth`.
  - Stepped deep vertical re-entry through already-cleared space in `<= pass_depth` increments so every individual vertical plunge move satisfies `from[2].min(z0) - to[2] <= pass_depth` with zero cycle-time penalty (collinear Z moves blend continuously).

## Benchmark comparison (Phase 0 / Phase 1 -> Phase 2)

Fixed `bench_machine()`, `--profile fast`, median of 5 cold/warm generation runs. Times are deterministic estimates from `motion::retime` + `cap_speed` (not physical CNC measurements). All 14 fixtures recorded `0` envelope violations, `0` continuous stepdown excess violations (`<= 0.015 mm`), and `0` overcut/undercut regressions.

| Fixture | Time P0 / P1 -> P2 (min, ΔP1, ΔP0) | Cut P1 -> P2 (mm) | Redund P0 -> P2 (mm, Δ%) | Rapid P1 -> P2 (mm) | Plng / Rtrc | Over/Under (mm) |
|---|---:|---:|---:|---:|---:|---:|
| `rectangle_40x20_pd2.5` | 0.583 / 0.583 -> 0.623 (+6.8%, +6.8%) | 536.6 -> 322.2 | 205.4 -> 73.3 (-64.3%) | 37.8 -> 220.4 | 12 / 8 | 0.0000 / 0.0060 |
| `circle_20_uncapped` | 1.202 / 1.202 -> 1.399 (+16.4%, +16.4%) | 460.4 -> 501.6 | 297.1 -> 388.6 (+30.8%) | 74.0 -> 74.0 | 4 / 1 | 0.0000 / 0.0068 |
| `circle_20_flat3_mill` | 0.889 / 0.889 -> 0.910 (+2.4%, +2.4%) | 536.1 -> 537.1 | 423.5 -> 423.5 (-0.0%) | 111.8 -> 126.9 | 8 / 5 | 0.0000 / 0.0375 |
| `asymmetric_tree` | 1.076 / 1.076 -> 1.019 (-5.3%, -5.3%) | 1066.3 -> 628.8 | 509.6 -> 189.9 (-62.7%) | 37.8 -> 390.0 | 13 / 13 | 0.0004 / 0.0070 |
| `mixed_width_0_to_6` | 0.747 / 0.747 -> 0.575 (-23.1%, -23.1%) | 723.0 -> 348.9 | 442.1 -> 104.0 (-76.5%) | 41.1 -> 186.4 | 7 / 7 | 0.0000 / 0.0301 |
| `two_deep_lobes` | 1.154 / 1.153 -> 1.017 (-11.8%, -11.9%) | 1101.7 -> 573.1 | 650.8 -> 203.1 (-68.8%) | 39.5 -> 407.9 | 13 / 13 | 0.0000 / 0.0061 |
| `diamond` | 0.816 / 0.532 -> 0.572 (+7.6%, -29.9%) | 328.4 -> 334.3 | 52.3 -> 52.0 (-0.6%) | 138.7 -> 151.2 | 5 / 5 | 0.0000 / 0.1110 |
| `decorative_panel` | 9.043 / 9.037 -> 8.882 (-1.7%, -1.8%) | 8697.6 -> 7221.3 | 6114.4 -> 4551.6 (-25.6%) | 1131.3 -> 2255.9 | 172 / 71 | 0.0000 / 0.0550 |
| `large_floor_with_mill` | 3.757 / 3.664 -> 3.776 (+3.1%, +0.5%) | 4510.5 -> 4515.9 | 3337.8 -> 3334.6 (-0.1%) | 387.4 -> 592.0 | 10 / 10 | 0.0000 / 0.0349 |
| `large_floor_vbit_only` | 33.415 / 33.383 -> 33.431 (+0.1%, +0.0%) | 39092.6 -> 39094.7 | 333.7 -> 247.8 (-25.7%) | 52.1 -> 134.6 | 3 / 3 | 0.0000 / 0.1000 |
| `acute_star` | 6.931 / 6.758 -> 7.191 (+6.4%, +3.7%) | 5703.8 -> 5569.7 | 3983.7 -> 3635.3 (-8.7%) | 458.3 -> 919.1 | 164 / 33 | 0.0000 / 0.1267 |
| `island_and_nested` | 7.793 / 7.689 -> 7.816 (+1.7%, +0.3%) | 8369.7 -> 8231.3 | 5113.1 -> 4985.7 (-2.5%) | 1194.6 -> 1445.5 | 87 / 37 | 0.0000 / 0.0395 |
| `disconnected_48` | 3.691 / 3.637 -> 3.637 (+0.0%, -1.5%) | 2236.7 -> 2236.7 | 940.2 -> 940.2 (+0.0%) | 986.1 -> 986.1 | 48 / 48 | 0.0000 / 0.0060 |
| `dense_polygon_text` | 9.061 / 8.732 -> 9.440 (+8.1%, +4.2%) | 8405.2 -> 8260.2 | 5100.6 -> 4223.4 (-17.2%) | 460.3 -> 1361.3 | 155 / 43 | 0.0000 / 0.2027 |

Existing `tests/vcarve_flat.rs` decorative fixture on default machine:
- `mixed_width_decoration_with_an_island_and_flat_floor`: `paths=133 cut=8927.81mm rapid=1997.91mm plunges=148 time=7.852min` (down from Phase 0 `cut=9992.24mm time=8.059min`: `-1,064 mm` cutting distance, `-0.207 min`).

### Explicit accounting of deliberate finish-quality trade-offs (Section 7.3)

- **Targeted mixed-depth wins**: `mixed_width_0_to_6` achieves **-76.5%** redundant roughing and **-23.1%** cycle time (`0.747 -> 0.575 min`); `two_deep_lobes` achieves **-68.8%** redundant roughing and **-11.9%** cycle time (`1.154 -> 1.017 min`); `asymmetric_tree` cuts **-62.7%** redundant roughing and **-5.3%** time; `decorative_panel` cuts **-25.6%** redundant roughing and **-1.8%** time.
- **Deliberate cost of rough-first + complete final finish**:
  - `rectangle_40x20_pd2.5` (`+6.8%` time despite `-40.0%` cutting length / `-64.3%` redundant roughing), `dense_polygon_text` (`+8.1%` time despite `-17.2%` redundant roughing), and `acute_star` (`+6.4%` time despite `-8.7%` redundant roughing) incur extra safe-Z retracts between restricted roughing stages and the full final engraving pass — and currently still inherit DFS-flattened roughing fragments (which Phase 3's medial graph subgraphs will keep connected).
  - `circle_20_uncapped` (`+16.4%` time): smooth `rough_depth = d_f - P` ramping on the uncapped radial star has descending XYZ segments properly feed-capped by `tool.plunge * len / dz` instead of flat horizontal caps.
  - `oval-sign` CLI export drops cutting length (`17133.7 -> 16745.7 mm`) and line count (`40671 -> 39067`) while estimated time increases `41.9 -> 44.3 min` due to completing all V-bit roughing stages across all letters before the final continuous variable-depth engraving pass.
  - Finish quality improvement from uninterrupted final variable-depth engraving is a design intent and simulated coverage result; physical coupon validation has not been performed on hardware.

## Golden snapshot review

Only the 4 V-carve golden cases changed; all 59 non-V-carve cases (including `tx35`, `pocket_island`, `outside_ramp`, `vbit_profile`, `flute_column`, `sample_box`, `sample_relief`, `sample_name_plate`) remain byte-identical:

- `tests/data/vcarve_circle.snapshot.{nc,json}`: separates `WallPerimeter` (`VFinish`) from `FloorInterior` (`FloorFinish`), `396.7 s -> 397.7 s`, `5354 -> 5359` lines, identical coverage.
- `tests/golden/opt-vcarve-flat/*` (5 files): executes `VRough -> FloorFinish -> VFinish` ordering with preserved end-mill clearing first and preserved wall winding.
- `tests/golden/oval-sign/*` (60 files) and `tests/golden/sample-oval/*` (60 files): roughs only `d_f > j * P` regions across multi-pass letters before full variable-depth final engraving (`17134 -> 16746 mm` cutting, `40671 -> 39067` lines on noarcs; non-V-carve operations unchanged).

## Verification

- Unit tests: `cargo test --locked --profile fast --lib vcarve::` (11/11 passed: 6 new `vcarve::depth` unit tests covering 0–6 mm threshold splitting, exact vertex threshold + 3 mm plateau, disconnected deep lobes, closed variable-depth loop seam wrap-around, single-pass non-duplication, conservative fallback; 4 `vcarve::route` tests; 1 `vcarve` test).
- Integration tests (`--profile fast`): `vcarve_optimization` (14/14 passed, including 3 new Phase 2 end-to-end replay tests), `vcarve_flat` (15/15), `vcarve_limits` (1/1), `motion` (4/4), `independence` (5/5), `tx35` (14/14), `docs_links` (2/2), `golden` (63/63 after reviewing and updating the 4 V-carve snapshot sets).
- Lint: `cargo clippy --locked -p putiacnc-core --all-targets -- -D warnings` (0 warnings).
- CLI exports:
  - `putia-gcode tests/data/vcarve_circle.project.json -o /tmp/phase2_vcarve_circle.nc`: exit 0, `note: Op 1: Effective V-carve depth limit: 3 mm.`, `5359 lines, cutting 4009.3 mm, estimated 6.6 min`.
  - `putia-gcode examples/projects/oval-sign.project.json -o /tmp/phase2_oval_sign.nc`: exit 0, `note: Op 1: Effective V-carve depth limit: 2.4 mm.`, `note: Op 2: Effective V-carve depth limit: 1 mm.`, `39067 lines, cutting 16745.7 mm, estimated 44.3 min`.
- Status: **locally validated**; full workspace CI launched via stacked draft PR targeting `vcarve-opt/phase-1`.

## Traps for Phase 3

- Because Phase 2 receives DFS-flattened medial polylines from `medial.rs`, roughing runs that cross shallow corners split into separate fragments and `VFinish` still pays full DFS backtracking along tree spines (`asymmetric_tree`, `rectangle_40x20`, `two_deep_lobes`). Phase 3 preserves the `MedialGraph` topology directly so depth-restricted roughing subgraphs stay connected and tree/cyclic traversals avoid unnecessary backtracking.
