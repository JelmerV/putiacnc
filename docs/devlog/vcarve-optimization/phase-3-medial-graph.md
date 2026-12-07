# Phase 3 — Preserve medial graph and optimize its traversal

Index: [vcarve-optimization](README.md) · [spec](spec.md) · prev: [phase 2](phase-2-depth-and-finish.md)

Branched from Phase 2 (`vcarve-opt/phase-2` at `80c4daf308ac0eecdac5b91d1501cfdd5607bd36`, PR #84 CI green). Preserved the validated BoostVoronoi medial graph topology in a private seam (`src/toolpath/strategy/vcarve/graph.rs`) compatible with `docs/devlog/toolpath-architecture-followup/spec.md` R2, constructed depth-restricted roughing subgraphs directly on the graph without truncating the full finish graph, and optimized tree, Eulerian, and general cyclic traversals against the validated DFS baseline using the exact machine-time model.

## What changed

- **Private medial graph seam (`src/toolpath/strategy/vcarve/graph.rs`, `src/toolpath/strategy/vcarve/medial.rs`)**:
  - Added `AxisSample`, `AxisNode`, `AxisEdge`, and `MedialGraph` preserving node connectivity, sampled clearances (`0.006 mm` radial margin, `0.015 mm` chord tolerance unchanged), positive target depths, and `required_finish` vs transit roles.
  - Added downstream `MedialGraph::validate()` checking finite coordinates, non-negative clearances/depths, valid indices, and endpoint alignment (rejecting invalid graphs to trigger the existing offset fallback), plus exact heap accounting (`MedialGraph::bytes()`) for `Prepared` cache budgets.
  - Refactored `medial.rs` (`medial::graphs`) to return compacted validated `MedialGraph`s per connected design component instead of flattening via DFS prior to planning. Kept BoostVoronoi, `Boundary`, `WallTree`, `Sampling`, `covered_by_disk`, `covered_by_floor`, and `keep_floor_connections` (including the shallow-roughed diamond's required final spine) unchanged.
- **Depth-restricted roughing subgraphs (`graph.rs`, `depth.rs`, `vcarve.rs`)**:
  - `MedialGraph::roughing_subgraph(level, pass_depth, boundary, geo)` splits required edges at exact `k * P` crossings, creates threshold leaf nodes inside split edges while retaining active junction connectivity, validates every split subsegment via `Boundary::permits_cone` and same-centerline axial-increment proof, and falls back conservatively to capped passes if any proof fails.
  - Full `MedialGraph` stays completely untouched for `VFinish`.
- **Graph traversal optimizer (`graph.rs`)**:
  - Partitions required edges into connected components without inventing cross-component cutting edges.
  - **Acyclic trees (`E == V - 1`)**: exact `O(V)` two-DFS weighted diameter `(u*, v*)` traversing off-spine subtrees out-and-back and the diameter spine ONCE (attaining exact `2 * sum(w) - weighted_diameter` under symmetric weights).
  - **Eulerian (`0` odd nodes) & semi-Eulerian (`2` odd nodes)**: deterministic Hierholzer trail covering every required edge with `0` repeats.
  - **General cyclic graphs (`>= 4` odd nodes)**: bounded deterministic Open Route Inspection (Dijkstra shortest paths over required + transit edges, exact `O(k * 2^k)` bitmask DP open matching for `|O| <= 14`, greedy nearest-odd dropping heaviest pair for `16..=64`, DFS safety guard above `64`), emitting matched transit paths at proven safe feed depths (no speculative low links or cross-island cuts).
  - **Machine-time comparison**: compares the optimized component route against the validated deterministic DFS baseline using `route::estimate_items_time` (`cap_speed` + `motion::retime`) and retains the cheaper equally-safe, equally-complete candidate.

## Benchmark comparison (Phase 0 / Phase 2 -> Phase 3)

Fixed `bench_machine()`, `--profile fast`, median of 5 cold/warm generation runs. Times are deterministic estimates from `motion::retime` + `cap_speed` (not physical CNC measurements). All 14 fixtures recorded `0` envelope violations, `0` continuous stepdown excess violations (`<= 0.015 mm`), `0` overcut/undercut regressions, and `0` time regressions vs Phase 2.

| Fixture | Time P0 / P2 -> P3 (min, ΔP2, ΔP0) | Cut P0 -> P3 (mm, Δ%) | Redund P0 -> P3 (mm, Δ%) | Rapid P0 -> P3 (mm) | Plng / Rtrc | Cmds P0 -> P3 | Over/Under (mm) |
|---|---:|---:|---:|---:|---:|---:|---:|
| `rectangle_40x20_pd2.5` | 0.583 / 0.623 -> 0.510 (-18.2%, -12.6%) | 536.6 -> 334.9 (-37.6%) | 205.4 -> 91.4 (-55.5%) | 37.8 -> 95.0 | 5 / 4 | 38 -> 65 | 0.0000 / 0.0060 |
| `circle_20_uncapped` | 1.202 / 1.399 -> 1.391 (-0.6%, +15.7%) | 460.4 -> 496.1 (+7.8%) | 297.1 -> 381.8 (+28.5%) | 74.0 -> 73.3 | 4 / 1 | 2437 -> 2385 | 0.0000 / 0.0068 |
| `circle_20_flat3_mill` | 0.889 / 0.910 -> 0.906 (-0.4%, +1.9%) | 536.1 -> 534.9 (-0.2%) | 423.5 -> 421.3 (-0.5%) | 113.3 -> 126.2 | 8 / 5 | 1804 -> 1782 | 0.0000 / 0.0375 |
| `asymmetric_tree` | 1.076 / 1.019 -> 0.742 (-27.2%, -31.0%) | 1066.3 -> 588.6 (-44.8%) | 509.6 -> 151.3 (-70.3%) | 37.8 -> 157.1 | 3 / 3 | 510 -> 363 | 0.0004 / 0.0070 |
| `mixed_width_0_to_6` | 0.747 / 0.575 -> 0.499 (-13.2%, -33.2%) | 723.0 -> 314.6 (-56.5%) | 442.1 -> 71.3 (-83.9%) | 41.1 -> 145.0 | 3 / 3 | 96 -> 69 | 0.0000 / 0.0301 |
| `two_deep_lobes` | 1.154 / 1.017 -> 0.834 (-18.0%, -27.7%) | 1101.7 -> 509.0 (-53.8%) | 650.8 -> 141.2 (-78.3%) | 41.1 -> 234.3 | 5 / 5 | 138 -> 117 | 0.0000 / 0.0061 |
| `diamond` | 0.816 / 0.572 -> 0.567 (-0.8%, -30.5%) | 372.5 -> 318.6 (-14.5%) | 52.3 -> 36.3 (-30.6%) | 254.4 -> 168.1 | 5 / 5 | 139 -> 125 | 0.0000 / 0.1110 |
| `decorative_panel` | 9.043 / 8.882 -> 8.461 (-4.7%, -6.4%) | 8696.9 -> 7278.3 (-16.3%) | 6114.4 -> 4611.3 (-24.6%) | 1136.7 -> 1810.8 | 140 / 45 | 5461 -> 4684 | 0.0000 / 0.0550 |
| `large_floor_with_mill` | 3.757 / 3.776 -> 3.776 (+0.0%, +0.5%) | 4514.3 -> 4515.9 (+0.0%) | 3337.8 -> 3334.6 (-0.1%) | 543.5 -> 592.0 | 10 / 10 | 345 -> 346 | 0.0000 / 0.0349 |
| `large_floor_vbit_only` | 33.415 / 33.431 -> 33.431 (+0.0%, +0.0%) | 39092.6 -> 39094.7 (+0.0%) | 333.7 -> 247.8 (-25.7%) | 147.3 -> 134.6 | 3 / 3 | 1091 -> 1093 | 0.0000 / 0.1000 |
| `acute_star` | 6.931 / 7.191 -> 7.191 (+0.0%, +3.7%) | 5687.6 -> 5569.7 (-2.1%) | 3983.7 -> 3635.3 (-8.7%) | 495.1 -> 919.1 | 164 / 33 | 5914 -> 5983 | 0.0000 / 0.1267 |
| `island_and_nested` | 7.793 / 7.816 -> 7.451 (-4.7%, -4.4%) | 8370.6 -> 7849.2 (-6.2%) | 5113.1 -> 4606.4 (-9.9%) | 1240.4 -> 1398.7 | 84 / 33 | 2546 -> 2365 | 0.0000 / 0.0395 |
| `disconnected_48` | 3.691 / 3.637 -> 3.144 (-13.6%, -14.8%) | 2236.7 -> 1628.7 (-27.2%) | 940.2 -> 332.2 (-64.7%) | 1148.1 -> 1100.3 | 48 / 48 | 578 -> 530 | 0.0000 / 0.0060 |
| `dense_polygon_text` | 9.061 / 9.440 -> 9.407 (-0.4%, +3.8%) | 8380.4 -> 8198.7 (-2.2%) | 5100.6 -> 4157.8 (-18.5%) | 698.6 -> 1337.7 | 155 / 45 | 5955 -> 6033 | 0.0000 / 0.2027 |

Existing `tests/vcarve_flat.rs` decorative fixture on default machine:
- `mixed_width_decoration_with_an_island_and_flat_floor`: `paths=85 cut=8578.67mm rapid=1974.61mm plunges=147 time=7.602min` (down from Phase 0 `cut=9992.24mm time=8.059min` and Phase 2 `cut=8927.81mm time=7.852min`: `-1,414 mm` cutting distance and `-5.7%` estimated time).

## Golden snapshot review

Only 3 V-carve golden matrix cases changed (even `tests/data/vcarve_circle.snapshot.*` and all 59 non-V-carve cases remained byte-identical):

- `tests/golden/opt-vcarve-flat/*` (5 files): medial corner/wall branches planned from preserved `MedialGraph` instead of DFS-flattened polylines.
- `tests/golden/oval-sign/*` (60 files) and `tests/golden/sample-oval/*` (60 files): weighted diameter + Open Route Inspection + connected roughing subgraphs reduce line count (`39067 -> 37575` on `oval-sign` noarcs, `-3,111` lines vs Phase 0), cutting length (`16745.7 -> 16622.7 mm`), and estimated time (`44.3 -> 43.7 min`; `tool-2` `22 min 34 s -> 22 min 4 s`). Non-V-carve operations are unchanged.

## Verification

- Unit tests: `cargo test --locked --profile fast --lib vcarve::` (17/17 passed: 6 new `vcarve::graph` unit tests proving exact `2L - diameter` on a weighted tree, Euler/semi-Euler zero-repeat trails, 8-odd-node Open Chinese Postman optimality, disconnected component separation, threshold-clipped roughing subgraphs preserving connectivity & full finish, and malformed graph rejection; plus 6 `vcarve::depth`, 4 `vcarve::route`, 1 `vcarve` tests).
- Integration tests (`--profile fast`): `vcarve_optimization` (16/16 passed, including `phase3_asymmetric_tree_reduces_repeated_edge_travel_vs_phase2_dfs` and `phase3_diamond_preserves_continuous_final_spine_and_island_cyclic_safe`), `vcarve_flat` (15/15), `vcarve_limits` (1/1), `motion` (4/4), `independence` (5/5), `tx35` (14/14), `docs_links` (2/2), `golden` (63/63 after reviewing and updating the 3 affected V-carve snapshot sets).
- Full CI-equivalent local validation (`--workspace --lib --bins`, `--workspace --test '*'`, `--workspace --doc`, `clippy --workspace --all-targets -- -D warnings`): run on final integrated `vcarve-opt/phase-3` candidate.
- CLI exports:
  - `putia-gcode tests/data/vcarve_circle.project.json -o /tmp/phase3_vcarve_circle.nc`: exit 0, `note: Op 1: Effective V-carve depth limit: 3 mm.`, `5359 lines, cutting 4009.3 mm, estimated 6.6 min`.
  - `putia-gcode examples/projects/oval-sign.project.json -o /tmp/phase3_oval_sign.nc`: exit 0, `note: Op 1: Effective V-carve depth limit: 2.4 mm.`, `note: Op 2: Effective V-carve depth limit: 1 mm.`, `37575 lines, cutting 16622.7 mm, estimated 43.7 min`.
- Unmeasured claims / remaining scope: physical CNC coupon validation has not been performed on hardware; GUI was not modified (no new UI settings in Phases 0–3, so Xvfb GUI screenshot sweep skipped by scope).

## Next phase (after Phase 3 merges)

Phase 4 (`phase-4-stock-and-links.md`): operation-local conservative swept-stock evidence and stock-aware stay-down/partial-lift feed links (replacing the fixed `0.45 mm` stay-down threshold where full swept clearance is proven, and omitting redundant V-bit roughing already cleared by the flat end mill while preserving the full final engraving pass).
