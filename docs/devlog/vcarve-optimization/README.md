# Devlog: V-carve machining and toolpath optimization

Retains the segment-Voronoi V-carve geometry solver and improves the machining planner between geometry calculation and `OpPath` emission: endpoint-aware routing, rough-first / complete-variable-depth-finish depth planning, and medial graph topology preservation and route optimization.

Starts from `main` at `0cf87c4de446164f61d2f6f02dd9469cc87f752c` (after PR #79), building directly on the merged medial-axis V-carve (`docs/devlog/vcarve/`) and coordinating with `docs/devlog/toolpath-architecture-followup/spec.md`.

[Spec](spec.md) · phases: the table below.

| Phase | What it did | PR | Gate | Status |
|---|---|---|---|---|
| [0: Baseline, oracle and benchmarks](phase-0-baseline.md) | Independent analytical oracle, swept-cutter/stepdown replay checks, deterministic fixtures and reproducible baseline metrics | PR #82 (draft) | Golden unchanged, oracle & safety baseline green | CI green |
| [1: Endpoint-aware routing](phase-1-routing-basics.md) | Actual exit parity, open reversal, closed-loop rotation, bounded >2,000-path search, motion-aware cache keys and plan cancellation | PR #83 (draft) | Focused gate, motion test & V-carve golden review green | CI green |
| [2: Depth-aware roughing and full finish](phase-2-depth-and-finish.md) | Optional flat clearing, threshold-split V-roughing, local FloorFinish, complete final variable-depth V-carve engraving and wall finish | PR #84 (draft) | 0–6 mm rough/finish gate & V-carve golden review green | CI green |
| [3: Medial graph preservation and traversal](phase-3-medial-graph.md) | Private medial graph seam, depth-restricted roughing subgraphs, iterative weighted tree diameter, bounded spatial routing, complete-plan optimization, provenance & resource budgets | PR #85 (draft) | Tree `2L - diameter`, Stage A stabilization (A1–A6), cyclic/island, diamond spine & V-carve golden review green | CI green |
| [4: Stock-aware machining and linking](phase-4-stock-and-links.md) | Operation-local swept-stock evidence, flat-cleared V-roughing omission, stay-down/medial-backtrack/partial-retract links, clamp/holder/shank checks & obstacle cache keys | PR #88 (draft) | >0.45 mm legal links, clamp/holder/island safety, flat-cleared roughing omission, metric/imperial replay & golden review green | CI green |
| [5: Floor-clearing optimization](phase-5-floor-clearing.md) | Geometry-derived sharp-cone stepover, connected contour-parallel & clipped raster vs rings by machine time, island pinch-off remediation, advanced `Floor cusp` setting | PR #91 (draft) | Wide/strip/island/angle floor coverage, `flat_cusp` quality & infeasible rejection, i18n, opkind cards, GUI screenshot & golden review green | CI green |
| [6: Trajectory simplification](phase-6-trajectory.md) | Bounded iterative XYZ simplification with independent XY/Z/envelope tolerances, unified multi-pass contour alignment, post arc preservation & nonlinear fallback | PR #92 (draft) | `oval-sign` (-27.1% arcs / -23.8% noarcs), `circle_20_uncapped` (-64.8%), metric/imperial arcs/noarcs, nonlinear fallback, cancellation/budgets & golden review green | CI green |
| [Final stabilization (A–F)](phase-6-stabilization.md) | Unified validated transition IR, `stock/` module split (8 submodules), end-to-end `flat_cusp` budget, per-arc safety guard with local linear fallback (`arc_guard.rs`), extended replay oracle, and unified P0–Stab benchmarks | Stacked PR on #92 (draft) | All 8 extended oracle hazard counters zero, strict `dense_polygon_text` Imperial/Metric arc stepdown `<= 0.02 mm`, full workspace CI + golden review green | Superseded by the integration PR |
| [Final correctness & integration](phase-6-final-correctness.md) | Validated full-retract fallback with structured `TransitionFailure` / `UnverifiedRetract`, exact flat sweep interval, conservative arc evidence (`dev` slack), full arc revalidation (clamps, holder, travel, shank, budgets), oracle negative controls; rebased onto `main` (R0/R1) as one integration branch | Integration PR (replaces #82–#85, #88, #91, #92, #94) | Full workspace tests, clippy, golden (80 V-carve arc files, reasoned), oracle negative controls, CLI smoke, benchmarks | Ready for review |

Phases 0–6, the stabilization (Workstreams A–F) and the final correctness pass are complete and integrated onto `main` in one PR (Phase 7 optional follow-up deferred per spec).

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 2026-12-07 | 0 | Pin fixed benchmark machine (`rapid=3000`, `accel=[300,300,100]`, `rate=[3000,3000,800]`, `junction=0.01`, `tsc=1.0`, `safe=5.0`) | Identical acceleration/axis-limited motion estimates across all phase comparisons |
| 2026-12-07 | 0 | Analytical continuous prior-sweep tracker in oracle | Evaluates axial stepdown continuously without coarse heightmap aliasing |
| 2026-12-07 | 1 | Separate `plan_motion_key` in `CacheState::plan` keyed by `(OpKey, MotionKey, from_bits)` | Invalidates V-carve route plans on machine motion edits without re-running Voronoi `prepare` or invalidating unrelated operations |
| 2026-12-07 | 1 | Retain cheaper of optimized vs baseline schedule under `estimate_items_time` | Guarantees no estimated machine-time regression while preserving safety and machining obligations |
| 2026-12-07 | 2 | Execute `FloorInterior` residual rings multi-pass in place in `FloorFinish` before `VFinish`; cap horizontal stay-down links at `z0 - pass_depth` | Avoids 3x cross-panel rapids on disconnected residual patches while completing all floor clearing before final engraving and guaranteeing stepdown-safe links |
| 2026-12-07 | 3 | Exact `O(V)` weighted diameter on trees, Hierholzer on Eulerian/semi-Eulerian, exact bitmask DP Open Chinese Postman (`|O| <= 14`) + bounded greedy (`<= 64`) vs validated DFS | Minimizes repeated required-edge travel and preserves connected roughing subgraphs with guaranteed machine-time non-regression |
| 2026-12-08 | 4 | Operation-local `StockEvidence` with zero-clone checkpoint/rollback, triangle-inequality covering grid, `ObstacleChecker`, and `G1`-only partial retract (`z0 + 1.0 mm`) | Proves stock clearance strictly from committed sweeps, eliminates redundant V-bit roughing over flat-cleared stock, avoids low-Z rapids, and keeps clamps/holders/shanks strictly protected |
| 2026-12-08 | 5 | Geometry-derived sharp-cone stepover (`2 * h_eff * tn`), per-component rings + connected contour-parallel + clipped boustrophedon raster scored in `plan()`, plus advanced `Setting::FlatCusp` | Eliminates arbitrary `0.30 mm` cap on wide-angle bits, slashes multi-pass floor plunges/retracts, fixes island corridor pinch-off ridges, and refuses infeasible tolerances cleanly |
| 2026-12-08 | 6 | Iterative Douglas-Peucker XYZ simplifier (`simplify.rs`) with independent XY/Z/swept-cone tolerances, unified once-at-target-depth contour simplification, and post-level `crate::arcs` reuse | Cuts exported command count 23–65% on dense curved jobs with zero envelope/overcut regressions while avoiding a competing curve IR |
| 2026-12-09 | final | Only `validate_transition` / `validate_full_retract` construct a `ValidatedTransition`; unknown machine data gives a separate `UnverifiedRetract`, a known unsafe setup a structured `TransitionFailure` | A fallback that is never checked cannot be called validated; missing data and a proven hazard need different answers (note vs refusal) |
| 2026-12-09 | final | Arc chords are committed to stock evidence eroded by their proven deviation (`sagitta + |r1 - r0|`), and fitted arcs are revalidated against every obstacle or fall back to `G1` | Evidence must stay inside the real sweep; a post arc is a new move and gets the same proofs as the line it replaces |

## Where the code lives

| Path | What |
|---|---|
| `docs/devlog/vcarve-optimization/spec.md` | Authoritative sprint specification |
| `src/toolpath/strategy/vcarve/graph.rs` | Preserved `MedialGraph` seam, depth-restricted roughing subgraphs, and tree/Euler/cyclic traversal optimizer |
| `src/toolpath/strategy/vcarve/medial.rs` | Segment-Voronoi computation, wall BVH, sampling/pruning proofs, and `MedialGraph` builder |
| `src/toolpath/strategy/vcarve/depth.rs` | Threshold-split roughing, stage ordering (`VRough -> FloorFinish -> VFinish`), and conservative fallback |
| `src/toolpath/strategy/vcarve/route.rs` | Endpoint-aware V-carve scheduler, closed-loop rotation, spatial grid, stage emitters, and machine-time scorer |
| `src/toolpath/strategy/vcarve/stock/` | Modular stock-aware subsystem (`mod`, `grid`, `evidence`, `proof`, `obstacles`, `rough_omit`, `traversed`, `transition`) |
| `src/toolpath/strategy/vcarve/floor.rs` | Geometry-derived floor stepover (`FloorToleranceBudget`), connected contour-parallel, clipped boustrophedon raster, coverage verification, and per-component ring generation |
| `src/toolpath/strategy/vcarve/simplify.rs` | Bounded iterative XYZ trajectory simplifier with narrow-angle/cusp scaling, vertex-eval budget, and rough-to-finish engagement revalidation |
| `src/toolpath/strategy/vcarve/arc_guard.rs` | Per-arc postprocessor safety guard validating boundary clearance, sagitta, and continuous tip/flank stepdown with local linear `G1` fallback |
| `src/toolpath/cache.rs` | Motion- and obstacle-aware `plan_motion_key` for `OpKind::VCarve` |
| `tests/vcarve_optimization.rs` | Independent oracle, deterministic fixtures, Phase 0–6 tests, and reproducible benchmark collector |

## Open problems carried forward

- Phase 7 (arbitrary multiple clearance tools) remains deferred pending a shared tool-resolution/IR extension proposal.
- Physical coupon validation on hardware remains required before claiming improved physical surface finish or real-machine cycle time.
