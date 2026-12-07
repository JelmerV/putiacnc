# Devlog: V-carve machining and toolpath optimization

Retains the segment-Voronoi V-carve geometry solver and improves the machining planner between geometry calculation and `OpPath` emission: endpoint-aware routing, rough-first / complete-variable-depth-finish depth planning, and medial graph topology preservation and route optimization.

Starts from `main` at `0cf87c4de446164f61d2f6f02dd9469cc87f752c` (after PR #79), building directly on the merged medial-axis V-carve (`docs/devlog/vcarve/`) and coordinating with `docs/devlog/toolpath-architecture-followup/spec.md`.

[Spec](spec.md) · phases: the table below.

| Phase | What it did | PR | Gate | Status |
|---|---|---|---|---|
| [0: Baseline, oracle and benchmarks](phase-0-baseline.md) | Independent analytical oracle, swept-cutter/stepdown replay checks, deterministic fixtures and reproducible baseline metrics | PR #82 (draft) | Golden unchanged, oracle & safety baseline green | CI green |
| [1: Endpoint-aware routing](phase-1-routing-basics.md) | Actual exit parity, open reversal, closed-loop rotation, bounded >2,000-path search, motion-aware cache keys and plan cancellation | draft PR | Focused gate & V-carve golden review green | locally validated |
| 2: Depth-aware roughing and full finish | Optional flat clearing, threshold-split V-roughing, complete final variable-depth V-carve engraving and wall finish | | | open |
| 3: Medial graph preservation and traversal | Private medial graph seam, depth-restricted roughing subgraphs, weighted tree diameter and bounded cyclic route optimization | | | open |

Next: Phase 2 (`phase-2-depth-and-finish.md`).

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 2026-12-07 | 0 | Pin fixed benchmark machine (`rapid=3000`, `accel=[300,300,100]`, `rate=[3000,3000,800]`, `junction=0.01`, `tsc=1.0`, `safe=5.0`) | Identical acceleration/axis-limited motion estimates across all phase comparisons |
| 2026-12-07 | 0 | Analytical continuous prior-sweep tracker in oracle | Evaluates axial stepdown continuously without coarse heightmap aliasing |
| 2026-12-07 | 1 | Separate `plan_motion_key` in `CacheState::plan` keyed by `(OpKey, MotionKey, from_bits)` | Invalidates V-carve route plans on machine motion edits without re-running Voronoi `prepare` or invalidating unrelated operations |
| 2026-12-07 | 1 | Retain cheaper of optimized vs baseline schedule under `estimate_items_time` | Guarantees no estimated machine-time regression while preserving safety and machining obligations |

## Where the code lives

| Path | What |
|---|---|
| `docs/devlog/vcarve-optimization/spec.md` | Authoritative sprint specification |
| `src/toolpath/strategy/vcarve/route.rs` | Endpoint-aware V-carve scheduler, closed-loop rotation, spatial grid, and machine-time scorer |
| `src/toolpath/cache.rs` | Motion-aware `plan_motion_key` for `OpKind::VCarve` |
| `tests/vcarve_optimization.rs` | Independent oracle, deterministic fixtures, Phase 1+ tests, and reproducible benchmark collector |

## Open problems carried forward

- Whole-path capped passes still re-traverse shallow sections on multi-pass variable-depth paths (addressed in Phase 2).
- `medial.rs` still flattens the Voronoi graph via DFS before routing (addressed in Phase 3).
