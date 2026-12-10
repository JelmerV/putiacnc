# PutiaCNC — V-carve machining and toolpath optimization

**Status:** Proposed implementation specification  
**Date:** 2026-12-07  
**Target:** `JelmerV/putiacnc`, `main`  
**Suggested repository path:** `docs/devlog/vcarve-optimization/spec.md`  
**Execution:** One coordinated kickoff session for phases 0–3, with separate reviewable phase checkpoints/PRs in dependency order. Independent work and testing may overlap; merge gates remain mandatory.  
**Source baseline:** `src/toolpath/strategy/vcarve.rs` blob `793200460505fa27266b276cfb789babc6075f3a`; `src/toolpath/strategy/vcarve/medial.rs` blob `8e29e436c8edf0715f6c483ac37183b632f5b570`, inspected on 2026-12-07. Record the actual integration commit SHA and fresh benchmark results at phase 0.

## 1. Decision and objective

Retain the existing segment-Voronoi V-carve geometry solver. Improve the machining planner between geometry calculation and `OpPath` generation. The goal is to produce machining programs comparable in efficiency and finish consistency to mature 2.5D CAM software, without introducing a second toolpath pipeline or compromising safety.

The central machining decision is **rough first, finish last**. Roughing removes bulk material with an optional flat end mill and/or depth-limited passes of the V-bit. The final V-bit pass follows the complete required variable-depth engraving geometry at its final target depth, including shallow features and corners. Do not finish individual depth bands independently by default. This intentionally allows one final traversal of shallow regions in exchange for a consistent finish, fewer pass-boundary witness marks and a predictable machining sequence.

This supersedes the earlier suggestion to finish each region as soon as its final depth is reached. Depth-aware pruning is a roughing optimization; it must not fragment the final engraving pass merely to save distance. A finishing pass is not a license to recut an entire cleared flat floor at V-bit stepover.

### 1.1 Goals

- Reduce unnecessary cutting, backtracking, retractions, plunges and air-cutting.
- Improve the consistency of the finished sloped walls and sharp corners.
- Respect cutter limits, pass depth, tool diameter, depth cap, stock allowance, cutting direction, machine limits and collision constraints.
- Preserve continuous variable-depth cuts when physically safe and beneficial; use actual machine-time costs rather than XY distance alone.
- Use optional clearance-tool sweeps to avoid redundant V-bit roughing while preserving final engraving coverage.
- Make broad flat-floor clearing scale with the area and requested finish tolerance rather than an arbitrary dense ring count.
- Keep deterministic, cancellable, testable generation through the existing strategy, cache, emitter, post and independent replay.
- Deliver useful incremental improvements early, rather than block the sprint on a CAD-kernel rewrite, native arcs or a general stock engine.

### 1.2 Non-goals

- New operation kind, competing V-carve engine, duplicate `ToolGeo`, replacement of BoostVoronoi, or controller-specific G-code in the strategy.
- General-purpose 3D adaptive clearing, full rigid-body collision simulation, or guaranteed globally optimal routing for arbitrary graphs.
- Changing the design document, file format, selection workflow, post architecture, ATC setup or unrelated CAM strategies except narrowly justified shared contracts.
- Reducing machining time by relaxing the existing finish or safety tolerances, omitting required corners, bypassing pass-depth limits or silently exporting incomplete floors.
- Automatically inferring material-specific safe cutting engagement without sufficient tool/material information. Existing feeds and stepdowns are hard limits; richer engagement control is a separate capability.
- Copying proprietary Vectric algorithms or treating its exact internal implementation as known. Use external programs as black-box benchmarks.

## 2. Current implementation and diagnosed limitations

| Location | Current behavior | Required change |
|---|---|---|
| `strategy/vcarve/medial.rs:448–641` | Segment Voronoi candidates are validated, pruned and flattened by depth-first traversal; backtracking follows existing edges. | Retain topology and distinguish required cuts from repeated travel. Choose entries, exits and branch order by cost. |
| `strategy/vcarve.rs:428–434`, `geom.rs:17–27` | Nearest-start ordering assumes the preceding path ends at its start; above 2,000 paths ordering is skipped. | Use actual exit state, legal reversals/loop starts and bounded spatial search. |
| `strategy/vcarve.rs:435–477` | The deepest point determines equal depth increments for the whole path; every increment traverses the whole route. | Generate only necessary roughing cuts, then one complete final engraving traversal at target depth. |
| `strategy/vcarve.rs:239, 445–456` | Stay-down connection distance is at most 0.45 mm; a geometric boundary test permits some fresh-material links. | Compare validated transition types using machine cost; distinguish cutting links from proven cleared-space travel. |
| `strategy/vcarve.rs:99–155, 324–361` | Flat end mill pockets and residual floor calculation; fine V-bit offset rings with fixed spacing rules and a ring budget. | Preserve sweep-based residual coverage; improve connected/raster clearing and expose a meaningful cusp tolerance later. |
| `medial.rs:349–382` | Recursive safe sampling at 0.015 mm chord tolerance; 0.006 mm radial margin. | Retain safety checks; simplify final XYZ trajectories only within explicit tolerances. |
| `toolpath/cache.rs:65–135` | `OpKey` covers current strategy dependencies, but not all machine motion/obstacle inputs required by new routing. | Extend keys before using new dependencies; test warm/cold equivalence. |

The current `Strategy::prepare` is position-independent and cancellable. `Strategy::plan` receives the actual starting position but currently has no cancellation argument. It returns `Planned`, including `OpPath`, and uses `PathBuilder` to record motion. `ResolvedTools` has exactly three slots; this sprint initially keeps the current V-bit and one optional clearance tool. `motion.rs` already provides machine rates, acceleration-aware retiming and junction behavior.

Historical data from `docs/devlog/vcarve/phase-3-medial-axis.md` for a 90° Ø12 mm V-bit and Ø8 mm end mill on mixed decorative geometry:

| Planner | Cutting runs | Cutting distance (mm) | Rapid distance (mm) | Plunges | Estimated time (min) |
|---|---:|---:|---:|---:|---:|
| Original | 271 | 13,521.15 | 11,004.10 | 272 | 16.713 |
| Depth-limited offsets | 271 | 21,427.87 | 11,987.49 | 398 | 23.886 |
| Segment medial axis | 81 | 7,519.41 | 1,450.94 | 144 | 6.490 |

These are historical reported estimates, not fresh measurements or real-machine results. The optimization baseline is the current implementation after all merged changes, not the original offset strategy. The previous circle/oval sign increases were partly caused by improved depth limits and floor coverage; do not undo those fixes to claim a speedup.

## 3. Mathematical and machining model

### 3.1 Geometry and units

Work internally in millimetres and stock coordinates. Use positive `depth_mm` values for material depth below the operation's effective stock surface `z0`; convert to machine-tip coordinate `z = z0 - depth_mm` once at the planning boundary. Preserve existing air-cut semantics, work zero and output rounding.

Let `R` be the normalized even-odd region including holes. Let `c(p)` be the unsigned distance from an interior XY point to the nearest boundary. For a sharp cone with included angle `θ`, `k = tan(θ/2)`:

```
r(d) = d * k
ideal_depth(p) = min(c(p) / k, D)
D = min(operation depth, effective flat depth if set, ToolGeo.z_full)
```

The ideal target surface is the capped distance field for a sharp cone. Production tool-center paths must retain the existing radial safety margin and post-rounding allowance. Use existing `ToolGeo::rise` and `r_at` as the implementation authority, not a second cutter library. Keep the existing validated offset fallback for non-sharp cones, rounded tips, ball/arc profiles and unavailable medial geometry; the sharp-cone linear-radius proof does not apply to nonlinear profiles.

For flat-bottom carving, the ideal flat-floor region is `R ⊖ disk(r(D))`. It is independent of the roughing tool's radius. An end mill may cut its own centerline only where its full cutter footprint fits inside the allowed cross-section at that depth, including wall stock and existing safety margins. Preserve the current conservative inset for nonlinear profiles.

### 3.2 Required finishing geometry

For sharp V-bits:

- Medial edges that reproduce the variable-depth target, including sharp corner branches.
- Capped-depth wall-perimeter paths where there is a broad flat floor, including islands.
- Residual flat-floor machining where preceding tools did not achieve the target floor tolerance.

Prune only coverage-proven redundant geometry. Retain the graph as a connectivity witness even where an edge is not a required finishing cut. A transit edge across an already cleared capped floor is not necessarily a cutting obligation. Do not force a complete finish traversal across every original unpruned Voronoi edge.

The finishing planner should cover the complete **required engraving graph** and wall contours after roughing. A single uninterrupted route is desirable for a connected component, but not mandatory when safety, pass direction, topology or machine-time cost favors a validated re-entry. No finish cuts may cross unmachined islands or unrelated features.

### 3.3 Rough-first, finish-last policy (normative)

The following order is the default for each V-carve operation:

1. **Optional flat-tool roughing and floor clearance.** Run the configured clearance tool using its own stepdown, feeds, direction and wall allowance; track the material it actually removes. Omit the tool change if it has no legal useful cuts, with a diagnostic.
2. **V-bit roughing.** Run successively deeper, depth-limited roughing passes wherever needed to prepare the final engraving. Roughing follows the general target shape at less than its final depth. Skip shallow portions where the final pass can remove the remaining material within limits; allow shallower passages or continuous roughing tracks when they are needed for access, safety or efficiency.
3. **V-bit finishing.** Once required roughing and any residual floor work that would interfere with finishing are complete, traverse the complete required variable-depth engraving geometry at final target depths, from shallow ends and corners to deep regions. Finish wall perimeter paths at the final depth. Avoid a patchwork of disconnected final-depth bands. Retain legal stay-down transitions and normal finish direction where applicable.
4. **Exit** at safe Z with the existing operation-pause and tool-change semantics.

A final pass may be the only pass if the target is shallow enough. It must not be a constant-depth pass at `D`; it follows the actual target depth along each edge. It is not a full-depth plunge into previously uncut material. The final step must be at most the effective pass depth everywhere, including between sampled vertices and in partially cleared areas.

Where floor clearing is required by the V-bit itself, perform bulk floor work before the final wall/skeleton finish where possible, using legal stepdowns. Finish only the residual floor area to the requested tolerance. The final complete engraving pass does **not** mean repeating a dense flat-floor raster after that floor has been cleared. Schedule adjacent work to avoid recutting finished walls with a roughing cutter. No later roughing may intersect a completed finish surface except for a separately validated noncutting link.

For a local target depth `d_f(s)` along a finishing path and effective V-bit stepdown `P`, choose a finish allowance `a(s)` bounded by `P` and by `d_f(s)`. Initially use a conservative internal policy `a(s) = min(d_f(s), P)` (maximum allowed final axial increment); do not introduce a mandatory extra shallow pass for already-safe one-pass jobs. If phase 2 benchmarks show visible witness marks or excessive finishing engagement, adopt an explicitly reviewed smaller finish allowance policy (e.g. a fraction of `P`), or expose an advanced setting only after validation. A depth allowance is not a radial wall-stock setting; for a sharp cone its approximate lateral offset is `a*k`. A small allowance is helpful only if engagement remains suitable for the material and tool.

For stock not already cleared by another tool, define the roughing target:

```
d_rough(s) = max(0, d_f(s) - a(s))
rough_cap_j = j * P
rough_depth_j(s) = min(d_rough(s), rough_cap_j)
```

Generate roughing intervals only where the new cap increases the previous proven clearance (or where the move is necessary as a legal connector). Split at threshold intersections, not at arbitrary vertex indices. At roughing/finishing transitions interpolate and revalidate the entire swept segment. Choose cap increments that preserve the existing stepdown safety and avoid very small redundant terminal roughing passes when possible. The final path is generated from `d_f`, not the fragments of `d_rough`.

**Example:** target depth varies 0–6 mm and `P=2 mm`. With a 2 mm final allowance, rough only where the final depth exceeds 2 mm, using depth caps at 2 mm then 4 mm where needed. Then follow the full required path at its variable 0–6 mm target. Regions at or below 2 mm are normally cut once, on the finish pass. A 6 mm region receives 2 mm, 4 mm, then 6 mm cuts. A 3 mm region can be roughed to 1 mm and finished to 3 mm. No sudden jump from untouched stock to 6 mm is permitted.

```
                deeper feature
                     /\                    depth down
Target:   ___/\_____/  \_____/\___         0..6 mm
Rough 1:          __/--\__                max 2 mm
Rough 2:             /--\                 max 4 mm
Finish:   ___/\_____/  \_____/\___         complete target
```

Diagram is conceptual, not a plotted depth curve. Rough caps are measured from the stock surface. When a clearance tool has removed material, only skip a roughing interval if its required cutter envelope is conservatively proven cleared or its remaining engagement is proven within limits; checking just the tip-depth at the centerline is insufficient.

### 3.4 Safety contract: axial depth is not the entire engagement problem

At each newly planned cutting segment, the axial increment from the locally proven prior machined state must be bounded by `P`, including entry, ramp and the entire interpolated segment. For a sharp cone, clipping the same previously swept centerline at `P` increments supplies a constructive proof; missing or changed paths require equivalent coverage evidence. Where the final pass visits a point never roughed, its target depth must be within `P` unless prior clearing is proven adequate.

The cutter may engage material on its flanks even when its tip is already in cleared space. A stock-aware optimization must conservatively bound the full cutting envelope at relevant depth slices; if it cannot establish that the revised cut is no more aggressive than the accepted depth-limited plan, fall back to that plan for the affected component. Do not claim a general chip-load or force guarantee from stepdown alone. User-configured stepover and any existing explicit engagement limits remain hard constraints; new physical engagement models need separate validation.

## 4. Target architecture and contracts

```
                  Existing operation resolution / prepare_cut
                                      |
                       normalized region, ToolGeo, settings
                                      |
             +------------------------+-----------------------+
             |                                                |
      MedialGraph + wall/floor targets               Clearance-tool plans
             |                                                |
             +--------------------+---------------------------+
                                  |
                    Roughing / finishing task construction
                                  |
                   conservative local swept-stock evidence
                                  |
                       route and transition optimizer
                                  |
                  optional tolerance-bounded XYZ simplifier
                                  |
                       PathBuilder / existing OpPath
                                  |
                existing Em -> Program -> Post -> G-code
                                  |
                     independent verify/replay + tests
```

### 4.1 Code organization

Keep `src/toolpath/strategy/vcarve.rs` as the strategy coordinator. Suggested private modules (names illustrative, avoid gratuitous splitting):

| Module | Responsibility |
|---|---|
| `vcarve/medial.rs` | Voronoi calculation, clearance/BVH, geometry sampling and proof helpers. |
| `vcarve/graph.rs` | Validated nodes, edges, topology, required-vs-transit roles. |
| `vcarve/depth.rs` | Roughing and final pass tasks, threshold splitting, allowance and coverage contracts. |
| `vcarve/route.rs` | Entries/exits, weighted traversal, transition candidates and cost ranking. |
| `vcarve/stock.rs` | Conservative swept-area evidence local to the operation, if needed. |
| `vcarve/floor.rs` | Floor target and clearance/residual planning; use existing clipping and pocket helpers. |
| `vcarve/simplify.rs` | Optional safe XYZ simplification. |

Only promote an abstraction into shared `toolpath` modules when another strategy actually needs it. `Strategy::prepare/plan`, `Prepared`, `Planned`, `OpPath`, `PathBuilder`, `MoveKind`, `ToolGeo` and the existing post pipeline remain canonical. Avoid a duplicate public CAM IR. Proposed private task structures are a planning representation, not a second motion format.

```rust
// Illustrative private contracts; use existing point types where suitable.
struct AxisSample {
    xy_mm: [f64; 2],
    clearance_mm: f64, // true or explicitly conservative radius; document which
}
struct AxisEdge {
    from: NodeId,
    to: NodeId,
    samples: Vec<AxisSample>,
    required_finish: bool,
}
struct MedialGraph {
    nodes: Vec<AxisNode>,
    edges: Vec<AxisEdge>,
}
struct CutTask {
    id: TaskId,
    component: ComponentId,
    stage: Stage, // FlatRough, VRough, FloorFinish, VFinish
    geometry: Vec<[f64; 3]>, // positive depths; convert at PathBuilder
    predecessors: Vec<TaskId>,
    direction: DirectionPolicy,
}
```

`prepare` generates position-independent targets and expensive geometry; `plan` picks actual paths/order/transitions from `from`. Do not cache a plan conditioned on mutable stock from earlier operations under the current `(OpKey, from)` contract. The initial stock evidence is operation-local and conservative (assume solid stock except for preceding moves within this operation). Cross-operation stock reuse is explicitly deferred.

### 4.2 Routing and scheduling

Maintain precedence edges: a finishing task cannot run until all necessary roughing tasks have been completed. Do not optimize across tool changes or phase boundaries just to reduce travel. Stable task IDs and tie-breaking ensure determinism. Stage completion is tracked separately from visualization pass/stroke numbering; preserve existing consumers of `Seg.pass` and tool slots. Cut direction is reversible only when the operation semantics permit it; constant-depth walls/pocket contours preserve climb/conventional winding.

For disconnected open paths, evaluate both legal orientations and the actual resulting exit. For closed paths, choose a legal entry vertex or a safe interior point on an edge, rotate the path, and preserve winding and closure. Include all intermediate depth passes in the exit computation, including parity of reversed passes. Use actual `PathBuilder.cur` during execution. Rank by transition-time estimate, not the next path's start-to-start distance. For many paths use a deterministic spatial index or bounded candidate set; do not disable optimization above a fixed count. A bounded local improvement (2-opt/relocate/reverse with precedence checks) may follow initial greedy scheduling. Do not apply generic TSP over sampled vertices.

For a tree of required undirected edges with symmetric fixed weights and unrestricted endpoints, the optimal continuous edge-covering route has cost `2*sum(edge_weights) - weighted_diameter`. Use the diameter as a starting heuristic; follow off-spine branches and return, then exit along the spine. For cycles and general graphs, use open route inspection / Chinese Postman-style odd-node pairing or a deterministic bounded heuristic; Euler paths where available. Entry/exit selection must account for neighboring tasks, descending-vs-ascending costs and required cutting direction. The tree identity is not a proof of global optimality with directional, acceleration or stock-dependent costs. Compare a bounded candidate route against the existing validated DFS; retain the cheaper safe route. Repeated edges become explicit transit candidates, not automatically fresh cuts.

### 4.3 Transition planning

Evaluate feasible alternatives with conservative local costs:

1. Existing full safe-Z retract, horizontal rapid, vertical approach and feed-controlled entry (fallback).
2. Direct feed link through proven cleared volume at a safe depth.
3. Backtrack along already machined graph edges, with legal feed and depth.
4. Lift to a shallower proven-clear plane and traverse at feed, then feed down.
5. A cutting link only when explicitly treated as a cut, its entire footprint fits the target and its fresh engagement respects the active pass limit; do not conflate boundary clearance with prior material removal.

In early phases retain full safe-Z for all XY rapids. Any partial-Z XY rapid is out of scope until the machine's rapid semantics, stock and obstacles are independently verified; partial retract links are feed moves. Never move diagonally down from safe Z through unverified material. Preserve `Boundary::permits_flat`/swept variable-radius safety and additionally check clamp/keep-out geometry for any new low link. If obstacle dimensions or machine travel information are unavailable, decline the novel link rather than assume safety. Handle tool body/shank clearance with existing capabilities and conservative bounds; do not assume the cutting-radius proof covers the holder. A full retract remains subject to existing machine/fixture safety checks.

Compare approach/retract/plunge and cutting costs using `Machine::rates`, `Machine::motion`, `motion::cap_speed` and `motion::retime` or a small adapter to the same physics. Cheap conservative candidate estimates may use length/feed plus stop costs. Score complete alternative routes using the same final time estimator with acceleration, axis rates, junctions and tool feeds. Retain explicit tool-change/spindle overhead accounting where available; report manual pauses and unmodeled ATC time separately. An estimated time win is not proof of actual controller cycle time.

### 4.4 Conservative stock evidence

Use local evidence of the union of completed tool sweeps. For flat-floor coverage continue using actual pocket centerline sweeps, including any modified ring/entry paths relevant to material removal. A conservative depth-slice representation is sufficient initially:

- At depth slice `h`, a V-bit at tip depth `d >= h` cuts a disk with radius `ToolGeo::r_at(d-h)`; a flat mill cuts its radius where the tip is below the slice. Include the relevant tool profile and depth constraints.
- For a variable-depth segment, use a conservative swept union (inner approximation for cleared-space proof); for gouge checking use a conservative outer envelope or exact segment test. Do not use the same approximation direction for both purposes.
- Use a bounded set of slices tied to pass thresholds and finish tolerance, with conservative interval bounds between slices; center sampling alone is not evidence that an entire cell or sweep is clear.
- Account for post rounding and simulation discretization. A preview heightmap may support visualization and testing but is not sufficient by itself to authorize low links or omit cuts.
- Add evidence only after the actual planned moves have been committed in order. Never use future paths as if they were already cut. Maintain a bounded memory budget and fallback when proof is inconclusive.

Phase 2 may implement a simpler same-centerline evidence model before phase 4. In all cases a skipped roughing or floor task needs a coverage proof. Any uncertain area remains a cutting obligation or causes a conservative fallback, not silent undercut.

### 4.5 Finish quality and floor machining

For a sharp V-bit on a flat floor, with two parallel passes at spacing `s`, the ideal cusp height is `h = s/(2*k)`; hence `s <= 2*h*k`. The current `0.24*k` and `0.13*k` terms imply nominal cusp heights of 0.12 mm and 0.065 mm respectively before other caps and the minimum spacing. These are legacy nominal values, not verified maximum error for every geometry. The minimum spacing of 0.02 mm must not override a stricter requested finish tolerance without a diagnostic and safe failure/fallback.

Phase 5 introduces an advanced `maximum floor cusp` setting only for supported tools if the GUI and typed settings contracts allow it. Default settings must preserve at least the existing effective finish quality; retain a conservative allowance for geometry/post errors rather than treating theoretical cusp height as the entire error budget. Derive floor step from actual cutter geometry for nonlinear profiles only after separate validation; keep the existing fallback otherwise. Keep unit conversion, persistence, localization and presets consistent with the existing settings registry.

For broad flat floors use the end mill where legal, with an explicit perimeter/wall finish pass and clearance-derived raster or connected contour-parallel paths. Raster clipped against the legal cutter-center region, including islands; segment endpoints and any connectors must pass footprint validation. Compare raster directions (principal axis / X / Y) and existing rings, using machine-time scoring and conservative coverage. Residual strips and tiny islands require verified cleanup. Spiral connections are optional and must not cross islands or leave unmachined wedges. Never lower tolerance simply to avoid the 4,000-ring limit; when no bounded valid strategy exists, refuse generation with actionable advice, as current code does.

For final wall/skeleton finish, prioritize continuous monotonic transitions where possible, avoid dwell and unnecessary vertical plunges into finished surfaces, preserve sharp detail and avoid unnecessary repeat finishing. Surface marks are also affected by rigidity, tool runout, grain, feeds and cutting direction; validate on material before claiming improved finish.

### 4.6 Trajectory simplification

Keep current 0.006 mm radial margin and 0.015 mm chord tolerance until a separate reviewed study changes them. Simplify consecutive XYZ line segments only if the replacement satisfies continuous swept-tool clearance, required coverage and depth/allowance constraints, with explicitly budgeted XY and Z error. Preserve stage boundaries, branch junctions, sharp-corner extrema, cap transitions, required stops and changes of feed/tool/direction. Reject simplifications that alter required geometry beyond tolerance. Do not smooth across a cusp or branch to reduce command count at the expense of finish.

Use post-level existing arc fitting for eligible moves. Do not add a competing arc emitter or claim arbitrary varying-Z arcs fit the current IR. Native arcs, if justified, belong to the existing `toolpath-architecture-followup` curve-preserving sprint. Any post-generated arc must be tested on its actual replayed envelope. Begin with deterministic bounded line simplification; dynamic programming is optional if it measurably improves the result within CPU limits.

## 5. Integration requirements

### R1 — Existing workflow and data contracts

The operation kind remains `OpKind::VCarve`. Preserve existing depth/flat-depth settings, `tool2`, `flat_pass`, wall stock, primary and secondary custom feeds, tool selection and eligibility diagnostics, machine limits, operation pause, work zero, air cut, metric/imperial output, previews, split export, setup sheets and ATC behavior. No new UI settings in phases 0–4. A new floor tolerance setting in phase 5 must go through the existing `OpKind`/settings registry and document edit boundary; use the typed payload if that migration has landed. No unrelated schema changes. The one optional end mill remains slot 1 and the V-bit slot 0, even when the end mill is emitted first.

Never skip a configured primary tool merely because its floor is already cleared: required V-bit engraving and wall finishing remain. Do not select or change to a tool that generates no useful motion. Preserve informative diagnostics for missing/ineligible secondary tools, capped depth, offset fallback and exhausted floor budgets. Introduce stable diagnostic codes through the existing `Note` mechanism if available, not a second diagnostics architecture. Localize new messages; cancellation is not a machining error and must not publish incomplete output.

### R2 — Cache validity and cancellation

`OpKey` currently hashes operation params, resolved tools, stock and some machine settings. Before using machine-time or obstacle-aware routing, audit every new read. Include all machine rapid/axis rates, acceleration, junction parameters and relevant time correction in the appropriate plan key. Include any clamp/keep-out geometry and clearance parameters actually used; verify stock origin and safe-height dependencies as well. If splitting geometry and plan keys is helpful, keep the current bounded LRU mechanism and explicitly document dependency ownership; do not introduce a parallel cache. Cache keys must not depend on allocation addresses, random IDs or scheduling order.

Warm and cold outputs must agree for equal inputs. Changing machine motion parameters must invalidate any cached ordering that depends on them, even if the operation geometry is identical. Changes to tool angle, tip, depth, pass depth, wall stock, clearing settings, feeds, origin, safety heights, obstacles and floor tolerance must affect the appropriate cache entries. Unrelated operations should not invalidate unless their actual dependencies change. Keep geometry preparation reusable when only the starting position or route cost changes, if feasible without a second architecture.

`prepare` already receives `Cancel`; the inspected `Strategy::plan` interface does not. Before introducing expensive route search, either extend the existing contract to pass cancellation through the planner (minimal mechanical change, coordinated with shared toolpath work), or bound the new search tightly enough to prove acceptable latency and propagate cancellation at the existing boundary. Prefer the former for any unbounded geometry/stock work. Check cancellation inside graph, stock, floor, candidate-search and simplification loops. Noninterruptible Voronoi construction remains component-bounded where possible. Reject nonfinite or excessively large inputs; no partial paths on cancellation or budget exhaustion. Prepared byte estimates must include graph nodes, adjacency, samples and other cached heap allocations; planning temporaries must also have explicit limits.

### R3 — Compatibility with existing devlogs

Coordinate with `docs/devlog/toolpath-architecture-followup/spec.md`: reuse its analytical tests and private medial graph seam; this sprint supplies the graph topology and routing consumer. Do not build a competing `AxisProvider`, curve IR, notes system, typed settings system or restricted strategy context. The prior document's non-goal of changing V-carve behavior applies to that architecture sprint, not to this dedicated machining optimization sprint. If its phase 0/1 tests already landed, extend those rather than duplicating them. Native arc representation stays with its curve-preserving phases.

Work from current `main`, not a historical architecture branch. If concurrent three-step or extensible-architecture work changes `OpInput`, `OpParams` or `Document`, adapt to the merged contract before proceeding. No parallel changes to the same strategy/IR/cache contracts. Add this sprint to the devlog index with proposed status; each merged phase updates its own README and dated phase report with baseline SHA, decisions, measurements, tests and open issues. Do not mark later phases complete on the basis of scaffolding.

## 6. Implementation phases and merge gates

Every phase remains a separate, independently reviewed PR. Start with phase 0. The kickoff assignment in section 9.1 implements phases 0–3 in one coordinated session using successive immutable checkpoints and, where authorized, stacked draft PRs. Focused gates and relevant prerequisites must pass before provisional dependent production work; full gates and independent review must pass before each phase is accepted or merged. Long validation may overlap independent review, test preparation, and provisional work on isolated child branches. Failed parents block descendant promotion and require affected checks on the corrected SHAs. Names below are suggested devlog files. Relative links should point to files only after they exist.

### Phase 0 — Benchmark, analytical oracle and safety baseline

**File:** `phase-0-baseline.md`  
**Scope:** Tests, measurement and documentation only; no intentional production toolpath changes.

1. Pin the integration commit; inspect the current V-carve, `motion`, simulation/replay, cache and testing contracts.
2. Reuse `tests/vcarve_flat.rs` fixtures and `report_metrics`; add a dedicated `tests/vcarve_optimization.rs` or equivalent shared fixtures with deterministic serialization. Add the analytical rectangle, variable-depth mixed-width stroke, T/tree, island/loop and large floor cases from section 7. Use generated geometry with explicit dimensions rather than GUI screenshots as the sole input.
3. Implement an independent target surface and sampled/analytic cutter-envelope oracle for sharp cones. Compute even-odd inclusion and wall distance independently of the production BVH, using simple segment-distance calculations. Independently validate rounded fallback separately. For stepdown tests, replay and track actual previous sweeps or analytically construct the required prior passes; checking vertical plunges alone is insufficient.
4. Capture cold/warm generation time, peak/estimated memory, move counts, rapid/plunge/cutting/link distances, redundant travel where reliably classifiable, machine time and final material error. Do not infer cutting engagement from `Move.cut` alone. Separate estimator time from measured machine time; use the same machine settings in every before/after comparison.
5. Produce reproducible machine-readable benchmark output (JSON or CSV), fixture parameters, command lines and a short table in the devlog. Keep performance baselines separate from golden G-code; avoid huge machine-dependent data in the repository.

**Gate:** Existing golden outputs unchanged; new analytical and replay tests pass or document existing failures as explicit phase blockers (no hiding them by loosening tolerance). Existing safety behaviors are established; fresh current-main metrics recorded. A subsequent phase must fix any pre-existing issue directly affecting its safety contract before optimizing that case.

### Phase 1 — Correct endpoint-aware path ordering

**File:** `phase-1-routing-basics.md`  
**Scope:** `vcarve.rs`, private routing helpers, narrowly scoped cache and tests. No geometry/stepdown change.

- Replace V-carve's use of `nearest_order(starts, from)` with selection based on actual entry and exit, including pass-count parity. Do not change unrelated consumers of `geom::nearest_order`.
- Evaluate both orientations of eligible open paths and legal rotated starts on closed paths; preserve winding for direction-sensitive contours. Use deterministic bounded candidate selection for both small and >2,000-path jobs. Initial implementation may keep path stage grouping unchanged and use current link safety rules.
- Compare time cost of candidate transitions using actual machine rates and safe entry/retract geometry; extend cache dependencies first. Use a simple greedy approach plus bounded local improvement only if measured useful.
- Keep an internal test-only comparison against the old planner. If the optimized candidate increases estimated total time, retain the cheaper safe candidate, subject to equal machining obligations.

**Gate:** Endpoint regression demonstrates the old start-based mistake; open-path reversal, even/odd pass exit, closed-loop rotation, deterministic ties, >2,000 paths, cache invalidation and cancellation/budget tests pass. Same final machining geometry and stepdown envelope as baseline within tolerance. The disconnected-path fixture improves travel time by at least 15% (proposed fixture target); no unexplained total estimated time increase on the core suite. Any changed V-carve snapshots are explicitly reviewed; unrelated snapshots remain unchanged.

### Phase 2 — Depth-aware roughing plus complete final engraving

**File:** `phase-2-depth-and-finish.md`  
**Scope:** New depth task builder, existing routes as initial input, independent rough/finish tests.

- Replace the whole-path repeated capped passes with the policy of section 3.3. Maintain positive-depth target geometry independently of roughing tasks. Split at exact/interpolated threshold crossings, not just vertices. Preserve all final-depth corner and wall obligations.
- Generate roughing caps only where needed; omit already-safe shallow regions from roughing. Use the same centerline and cap proof initially; do not depend on an unimplemented global stock model. If the old route contains backtracking, preserve enough provenance to distinguish required intervals where practical; full weighted graph traversal comes in phase 3.
- Execute all required V-bit roughing and applicable residual floor work before the complete final engraving pass. Keep the optional end mill first. A single-pass operation remains single-pass. Use a stable finish direction, avoid reversing finish walls without permission, and allow a safe separate entry if necessary.
- Validate entry into each roughing or finishing interval: feed down at a proven previously cleared entry, or a point where the fresh increment is safe, or use a validated ramp. Never jump to a later cap at an unprepared point. Track prior sweep evidence for every skipped interval. An unreachable proof falls back to conservative complete capped passes followed by a full final traversal, not premature finishing of isolated bands.
- Add diagnostic/benchmark stage attribution (test instrumentation or existing motion metadata, not necessarily a new user-facing setting).

**Gate:** A 0–6 mm variable-depth fixture with 2 mm pass depth demonstrates restricted roughing and a complete final 0–6 mm traversal. Every previously untouched shallow portion appears in the final required cut, all deep portions are roughed first, no roughing follows completed engraving finish, and one-pass jobs are not duplicated. Verify local axial increment continuously along ramps/links and replayed segments, not only plunges. Test threshold exactly on vertex, flat plateau, disconnected deep intervals, closed loop, reversal and shallow clearance-tool scenario. Aim for ≥20% less redundant roughing XY distance and ≥10% lower estimated cycle time on the deliberately mixed-depth fixture; finish error and safety cannot regress. Explicitly document any case in which preserving the complete finish pass costs extra time.

### Phase 3 — Preserve medial graph and optimize its traversal

**File:** `phase-3-medial-graph.md`  
**Scope:** `medial.rs`, graph/routing modules and graph-aware depth tasks; no new geometry kernel.

- Extract the smallest graph seam compatible with the existing follow-up spec. Return validated finite graph nodes/edges and their samples; do not discard topology before scheduling. Preserve required-versus-transit distinction through floor and neighbor pruning. Expose a private test seam for synthetic graphs only if necessary.
- Represent depth-restricted roughing subgraphs by splitting edges at thresholds, retaining connectivity of each active component. Preserve the full required finish graph for final routing.
- Implement tree diameter/open edge-covering route with deterministic branch order and legal endpoint choices. For cyclic graphs, implement a bounded route-inspection heuristic that covers every required edge; exploit Euler paths where available. Always retain a validated DFS candidate. Evaluate edge direction and transition cost; compare actual machine-time estimate of complete plans, not just length.
- Mark repeated edges as transit candidates; preserve conservative feed motion initially. No new low links based only on graph connectivity. A graph may contain islands and disconnected subgraphs; do not invent connecting cutting edges.

**Gate:** Synthetic weighted tree attains `2L - diameter` under the symmetric test assumptions; Euler-cycle and odd-degree graph fixtures cover every required edge; branch clipping preserves topology and final corner coverage. Validate the existing shallow-roughed diamond's continuous final spine traversal (or an explicitly justified safe equivalent), final finish completeness and no extra cutting obligations. On the asymmetric tree fixture reduce repeated required-edge travel by ≥25% versus phase 2 DFS; no unsafe motion or uncovered edge on any candidate. General graph optimization remains bounded and deterministic; retain cheaper baseline where improvement is absent.

### Phase 4 — Stock-aware transitions and clearance-tool integration

**File:** `phase-4-stock-and-links.md`  
**Scope:** Operation-local conservative stock evidence, actual roughing sweeps and validated links. No cross-operation stock cache.

- Model completed flat-end-mill and V-bit sweeps at relevant depth slices using section 4.4. Incorporate wall allowance and shallow-only roughing. Do not rely solely on `remaining_floor`, which accounts only for floor coverage at one depth.
- Use prior clearance-tool evidence to remove redundant V-bit roughing only where the full envelope or conservative engagement bound is proven. Preserve the final complete engraving pass even when portions are mostly air cuts. This is intentional for finish consistency.
- Compare direct stay-down feed links, proven backtrack routes, partial lift/feed links and full retract. Remove the fixed 0.45 mm distance threshold only for proven new candidates. Include cutter body, machine limits, island and fixture checks. Keep full-safe-Z XY rapid semantics.
- Integrate floor-clearance planning and engraving scheduling using actual completed paths; do not plan against predicted material that is not removed after tool eligibility or path filtering.
- Maintain conservative fallback for complex unsupported tools and insufficient proof. Cap memory and candidate count; return existing explicit generation errors for genuinely incomplete plans.

**Gate:** Demonstrate a long legal link (>0.45 mm) that replaces a retract, and an adjacent but obstructed/uncleared link that must retract. Test clamps, holes, shank clearance, partial-depth clearance, insufficient wall stock, narrow floor, missing secondary tool, no useful tool change, and stock evidence from future tasks not yet executed. Validate safety and material coverage after replay in metric and imperial output. On the clearance-heavy decorative fixture aim for ≥20% reduction in non-finishing travel/plunge time or ≥15% total estimated cycle-time reduction relative to phase 3, without increasing maximum permitted fresh engagement. If those targets are not reached, report why; do not relax proof criteria to pass.

### Phase 5 — Efficient flat-floor clearing and finish tolerance

**File:** `phase-5-floor-clearing.md`  
**Scope:** Floor and residual clearing strategies; narrowly scoped settings integration.

- Derive V-bit spacing from the requested cusp tolerance and actual cutter geometry. Keep default effective quality at least as good as baseline; validate any numerical change. Expose one meaningful advanced floor-finish tolerance if supported, not a list of algorithmic constants. For unsupported nonlinear tips retain existing conservative behavior with clear explanation.
- Compare raster/boustrophedon and connected contour-parallel strategies to the existing ring approach. Reuse pocket geometry helpers. Generate legal in-region endpoints and swept links; add perimeter and residual cleanup where raster coverage is incomplete.
- Choose strategy by estimated total time subject to coverage, engagement and finish requirements. V-bit floor rough/finish tasks must precede final wall/skeleton finishing where they could affect the finish. Do not recut flat-tool-cleared broad floor simply because the final V-bit pass is required.
- Preserve ring-budget safety; introduce bounded equivalent budgets for raster/sweep tasks. Provide actionable diagnostic for infeasible tolerance/tool combination. Do not silently clamp a requested finish tolerance to an unsafe or visibly coarser value.

**Gate:** Independent floor-height and wall-coverage tests for wide floor, narrow strip, island, disconnected residual patches, acute corners and 10°/60°/90° bits. At least one formerly inefficient broad-floor case uses a faster legal strategy or rejects impractical V-bit-only generation with the same or better diagnostic. Aim for ≥20% lower estimated time on a large V-bit-only or residual floor case at equal or tighter measured error; acknowledge the area/stepover lower bound. GUI card, localization, presets, project round-trip, CLI and screenshots tested if a setting is added.

### Phase 6 — Safe XYZ simplification and finish trajectory optimization

**File:** `phase-6-trajectory.md`  
**Scope:** Private simplifier, existing post fitting and independent replay checks.

- Start with a deterministic bounded XYZ simplifier. Preserve protected samples and stage boundaries; accept replacements only if geometric and material proofs hold. Add separate XY, Z and swept-envelope error budgets. Re-evaluate the finish allowance/entry proof if a roughing or finishing segment is modified.
- Measure actual post output, not merely pre-post points. Use existing post arc fitting where permitted; coordinate native curve work with the existing follow-up sprint rather than blocking this phase on arcs.
- Preserve commanded feed/plunge limits on descending segments, including the vertical component of simultaneous XYZ movement. Use existing machine-aware motion model; do not add material-adaptive feed control without physical validation.

**Gate:** Dense curved logo/lettering fixture achieves ≥25% fewer emitted cutting commands or a documented comparable machine-time benefit at equal safety and tolerance. No loss of sharp corners, depth extrema, cap transitions or finish continuity. Test both arcs-enabled and arcs-disabled posts, imperial rounding and a nonlinear fallback. Generation CPU/memory stay within phase 0 budgets or an explicit reviewed trade-off.

### Phase 7 — Multiple clearance tools and engagement-aware roughing (optional follow-up)

**File:** `phase-7-clearance-tools.md`  
**Status:** Decision gate after phases 0–6; not required for completion of the core optimization sprint.

Current `ResolvedTools` is a fixed three-slot array with operation-specific semantics; do not silently repurpose the relief detail slot or overload existing tool IDs. Before implementing, write a small approved shared tool-resolution/IR extension proposal that covers arbitrary ordered clearance tools, per-tool custom settings, cache keys, ATC/manual selection, split exports, setup sheets, UI and persistence. Align with the existing typed operation/settings architecture. Preserve a deterministic tool sequence and skip empty rest stages.

Use progressively smaller flat mills only where actual swept-stock residual justifies the tool change; compare setup cost with V-bit clearing time. The V-bit remains the final engraving tool. More detailed radial engagement, chip-thickness, adaptive roughing or material-specific finish allowance selection requires explicit inputs and validation; do not infer safety from geometry alone.

**Gate:** Separate approved design and complete integration tests before merge. Demonstrate measurable benefit over the two-tool plan after tool-change overhead and no regression of setup/replay semantics. This phase may be deferred without compromising core sprint completion.

## 7. Verification and benchmarking matrix

### 7.1 Deterministic fixtures

All dimensions below are millimetres. Offset into stock as needed; use sufficient thickness and an explicitly configured safe height. Document actual tool diameter/angle/depth/feeds/acceleration and output units with each fixture. For analytical sharp-cone cases use a diameter large enough to avoid unintended cap unless the cap is the purpose of the test.

| Fixture | Parameters / geometry | Required evidence |
|---|---|---|
| Rectangle | 40×20, sharp 90°, diameter >20, requested depth ≥10 | Theoretical center depth 10; four corner bisectors and center spine; tolerance accounts for existing margin. |
| Circle | Ø20, sharp 90°, capped and uncapped variants | Symmetry, center depth, correct floor, no excessive false branches; include existing golden circle. |
| Asymmetric T/tree | 80×10 main stroke, unequal branch lengths, optional synthetic exact graph | Weighted route coverage, short backtracking, final continuous finish where safe. |
| Mixed-width stroke | Vary local target depth 0–6; 2 mm stepdown; long ≤2 mm portions | Only necessary roughing; complete final path; threshold splitting and local stepdown. |
| Multiple deep islands in one stroke | Two deep lobes separated by shallow material | Roughing tasks disconnected at cap, but final cut covers shallow connection. |
| Diamond | Existing `the_diamond_is_roughed_shallow_and_engraved_in_one_medial_traverse` | End mill roughs shallow, V-bit finishes both tips and capped spine in final traversal. |
| Decorative panel | Reuse `decorative_project` | Baseline benchmark, island, narrow arm, separate ornaments, secondary sweep coverage. |
| Large floor | 100×100 or 200×200; shallow cap; V-bit only and with flat tool | Cusp, budget, raster/offset coverage, no full cleared-floor repetition. |
| Acute star/triangle | Acute external corners, interior concave transitions | Preserve sharp detail; no excessive pruned branches or gouges. |
| Hole/island & nested contours | Multiple holes and even-odd nested components | No crossing or accidental island cutting; legal wall direction and floor links. |
| Disconnected paths | Many short/long open paths and closed loops; >2,000 tasks | Actual endpoint routing, correct parity, bounded planning, deterministic ties. |
| Dense imported logo/text | Polygonized curves with near-collinear vertices, narrow/wide letters | Coverage, bounded graph generation, command count and smooth depth profile. |
| Nonlinear tools | Rounded-tip V-bit, ball, arc profile | Existing validated fallback; no linear-radius assumption or unsupported setting. |
| Fixture obstacle | Clamp/keep-out between two close paths | Unsafe shortcut refused; full retract subject to machine clearance. |
| Degenerate input | Duplicate points, zero-area components, tiny geometry, huge requested job | No panic, NaN, runaway loops or silent partial output. |

Use a manageable pairwise matrix: V-bit angles 10°/30°/60°/90°, shallow/full/multiple-step depths, reachable/unreachable/shallow-only flat mills, zero/positive wall stock, different machine accelerations and axis rates, metric/imperial and at least one non-default work zero. Avoid an unnecessarily large Cartesian product. Use small synthetic graph/depth tests in fast CI and heavier end-to-end performance tests in a documented opt-in benchmark command.

### 7.2 Independent correctness checks

- **Target coverage:** compare replayed machined surface against an analytical or independently sampled target; record maximum overcut/undercut, area/volume outside tolerance and locations of worst errors. Track floors, slopes, islands, tips and outside stock separately. Sample at more than one resolution and include exact analytical witness points; a coarse heightmap can miss narrow gouges. Use continuous envelope validation for safety-critical segments.
- **Depth/engagement:** evaluate each new cut against the already removed volume at that point in the program, including approach, simultaneous XYZ, links and rest machining. Check local axial increments and preserve all existing engagement/stepping constraints. Distinguish tool profiles; independently validate the flat-tool clearance envelope.
- **Finish completeness:** verify that every required final edge/contour is covered at target depth after its roughing prerequisites, including shallow segments; no later roughing cuts intersect its finish surface. Test graph coverage separately from geometric surface coverage. Verify no duplicate final pass for a naturally single-pass job.
- **Transitions:** verify rapid semantics, machine travel, stock/fixture clearance, permitted directions and tool-change safety. Existing warnings and independent replay remain active. New optimization must not downgrade an existing fatal error.
- **Determinism:** identical project, machine, locale, units and start position yield identical outputs and notes, with/without cache and across repeated runs. Test deterministic ordering under parallel prepare.

Fix tolerances at phase 0 per fixture based on existing radial/chord/post margins and simulation resolution. Do not use the historical decorative fixture's 0.18 mm sample tolerance as a universal precision target. For a known regression that predates the sprint, document its baseline error and require no increase plus an explicit corrective decision. Never accept new gouges just because an aggregate error metric improves.

### 7.3 Performance metrics and acceptance policy

Record per operation and per stage, when available:

| Metric | Definition |
|---|---|
| Machine time | Existing acceleration/axis/junction-aware estimate, plus separately identified tool-change/spindle overhead; physical time if measured. |
| Cutting travel | 3D length of genuine cutting moves; distinguish full finishing obligations from redundant recuts. |
| Redundant roughing | Repeated motion through previously cleared volume, excluding the intentional final finishing traversal. Report conservative lower bound if uncertain. |
| Non-cutting travel | Full/partial retracts, rapids, proven stay-down travel and backtracks. |
| Entries | Count plunges, ramps, retracts and distinct cutting runs, by tool/stage. |
| Command count | Actual exported motion commands and total file bytes (with same post/options). |
| Quality | Max overcut, undercut, residual area/volume, cusp and final engraving coverage. |
| Generation performance | Cold prepare, plan, post/replay and warm cache times, prepared bytes and peak memory where practical. |

Use existing `Output.timing`, `Move`, `motion::retime`, `Program`, replay and test instrumentation; note where their current labels cannot distinguish a feed link from actual cutting. Do not invent a physical engagement metric from a label. Report median of repeated generation runs on the same host, build mode and fixed fixture; use deterministic estimated-time assertions in CI rather than fragile wall-clock thresholds. Record cold and warm cache behavior independently.

The percentages in phase gates are **proposed engineering targets for deliberately chosen fixtures**, not measured results or contractual gains on every job. Phase 0 must confirm that they are meaningful on the baseline and may refine them before optimization work begins, with written justification and review. For every phase require safety/finish non-regression, demonstrated improvement on its targeted workload and no unexplained major regression elsewhere. A phase with no measurable benefit should not ship speculative complexity. Aim for at least 20% aggregate cycle-time improvement on the targeted multi-pass and clearance-heavy cases across phases 1–6, not a universal promise. Compare each phase with both its immediate parent and the original phase 0 baseline, keeping fixture parameters unchanged.

A full required finish pass may add travel versus finishing separate depth bands; this is a deliberate quality trade-off. Report it separately, including whether the operation remains faster overall. Do not count necessary finishing as waste or delete it to meet a numeric target. Retain the cheaper **equally safe and equally complete** candidate, including the same finish policy, when an optimization offers no benefit.

### 7.4 External comparison and physical acceptance

If Vectric VCarve Pro or another reference CAM is available, export the same DXF/SVG and equivalent operation with identical tool profiles, feeds, depth/stepdown, clearance-tool settings, finish direction, machine limits and comparable tolerance. Compare independent replay or a compatible external simulator, command count, motion distance, retracts, estimated time and finished geometry. Document any unavoidable differences in settings or post capabilities. Do not assert proprietary implementation details based on output alone.

For final physical validation, run a small representative coupon on the intended machine: mixed-width stroke, sharp text/corners, flat floor plus island. Compare old and new programs with the same material, cutter, machine and feeds. First review simulation and use an appropriate safe dry-run/setup; record actual cycle time, visible pass-boundary witness marks, floor finish, wall finish and any abnormal load/noise. The specification does not authorize unattended machining or changing machine limits. Until this test is done, report finish improvement as a design intent and simulated result, not a demonstrated physical claim.

## 8. Required validation and repository workflow

Before each phase: read `AGENTS.md`, `ARCHITECTURE.md`, `docs/testing.md`, the active devlog specs, and the previous phase report. Rebase onto the intended integration branch and record its SHA. Run a focused red/green test before broad checks.

Minimum commands (adapt to current CI and actual fixture names). Run focused checks per checkpoint, and full validation on the final integrated candidate. Each phase still requires its applicable full CI-equivalent gate before merge; full local and remote checks may overlap independent work, and equivalent evidence need not be duplicated unnecessarily. Track each result against its exact immutable commit:

```sh
cargo test --locked --test vcarve_flat
cargo test --locked --test integration vcarve_optimization::
cargo test --locked --test golden
cargo test --locked --workspace --lib --bins --no-fail-fast
cargo test --locked --workspace --test '*' --no-fail-fast
cargo test --locked --workspace --doc
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Run the new optimization test target only once created. Use the existing CLI to export real fixtures and independently replay/read the resulting G-code. Test at least the built-in post matrix affected by the changes, plus the TX-35 machine/tool changer if applicable. Never edit `tests/data/tx35/` reference inputs. For any UI-visible change, build the GUI and inspect the actual screenshot using the documented Xvfb tooling; an absent or failed screenshot is not a pass. Report unavailable platform/GUI/physical checks explicitly; require the repository's configured CI jobs, including Windows if applicable, before merging.

Golden changes are expected when machining strategy changes. First prove correctness independently and then regenerate using the repository's documented snapshot command. Review each changed snapshot, state exactly which motion changes are intended and why, and ensure unrelated operation/post snapshots stay unchanged. Do not regenerate to hide a failure. Never weaken a test merely because it expects a previous route; if it encoded a historical implementation detail rather than a machining invariant, replace it with a stronger coverage/safety assertion and record the reason. Keep the existing diamond final-traversal intent, not necessarily its exact move count.

### PR completion checklist

- Scope restricted to the assigned phase; no unrelated refactors or dependency upgrades.
- Unit, integration, analytical/replay, cache/determinism and budget/cancellation tests appropriate to the phase.
- Before/after metrics on relevant fixtures, including both immediate parent and phase 0 comparison; quality metrics alongside time.
- Golden diff reviewed; changed paths and diagnostic text explained.
- CLI export and independent replay tested; relevant GUI/ATC/post/imperial coverage recorded.
- No weakened safety/finish constraints; fallback and failure behavior documented.
- New devlog phase report, updated sprint README/index, exact commands and their outcomes; explicit skipped checks and remaining limitations.
- CI green and independent review before merge. Do not claim completion from code generation alone.

## 9. Coding-agent assignments

Use section 9.1 for the initial multi-phase kickoff. The single-phase template in section 9.2 remains useful for follow-up phases or isolated repair assignments. Keep a single owner of shared production contracts; independent verification, review and test preparation may run concurrently.

### 9.1 Multi-phase kickoff prompt (phases 0–3)

Copy the assignment below into the coding agent. A standalone copy is supplied as `vcarve-optimization-kickoff.md`.

You are the lead implementation agent for `JelmerV/putiacnc`. Implement phases **0, 1, 2 and 3** of `docs/devlog/vcarve-optimization/spec.md` in one coordinated execution, with reviewable checkpoints. Do not stop after drafting a plan or after completing phase 0. Continue automatically through the assigned phases whenever the prerequisites are satisfied. Stop at phase 3; do not implement phases 4–7, unrelated architecture work, new UI settings or a new geometry kernel.

The specification is authoritative for machining behavior, numerical constraints, gates and scope. This prompt defines execution and concurrency, not an exemption from those gates. Read `AGENTS.md`, `ARCHITECTURE.md`, `docs/testing.md`, the active devlog index, the existing V-carve devlogs and `docs/devlog/toolpath-architecture-followup/spec.md`. Inspect current `main` and the actual strategy, tests, cache and motion contracts. Record the exact base SHA. Reuse any analytical tests or graph seam already merged; never create a second architecture to match an older proposal.

#### 1. Establish an efficient workspace

- Inspect Git status, active branches/PRs, available CPU, RAM, disk space, Rust toolchain, build targets and CI configuration. Do not destroy uncommitted changes or interfere with another agent's workspace. Use current `main` as the base; if an unrelated prerequisite is not merged, coordinate rather than merge historical branches.
- Use one designated integration owner and a linear checkpoint history, e.g. `vcarve-opt/phase-0`, `vcarve-opt/phase-1`, `vcarve-opt/phase-2`, `vcarve-opt/phase-3` as successive stacked branches. Use worktrees when concurrent edits/tests require isolation. Each phase has its own focused commits and devlog report; no blanket formatting or unrelated dependency updates.
- Preserve separate phase review boundaries and dependency order. If authorized to push/open PRs, prepare stacked draft PRs targeting the preceding phase branch (phase 0 targets `main`), clearly label dependencies and pending gates. Otherwise leave local branches/checkpoints and provide the commands/SHAs. Do not merge automatically, bypass protected-branch checks, force-push shared branches or delete branches. After each predecessor lands, retarget/rebase the next PR as appropriate and verify the resulting merge candidate again. Do not treat checks on an obsolete SHA as evidence for a new SHA.
- Reuse the existing dependency cache and an appropriate build directory. Check available resources before spawning jobs. Do not start several competing workspace builds against the same `CARGO_TARGET_DIR`; Cargo's locks may serialize them anyway. Use one primary build lane by default, with a second build lane only when disk/RAM/CPU permit and an isolated target directory is available. Reuse incremental artifacts where safe; never share mutable source workspaces between concurrent writers or build against a tree being edited.

#### 2. Run an overlapped implementation schedule

Use subagents if supported. Otherwise perform these lanes yourself while shell test processes or GitHub CI execute asynchronously in the current session. Assign each worker an explicit output, allowed files/worktree and completion gate. Workers report changes and evidence to the integration owner; only the owner integrates. Avoid spawning duplicate agents doing the same investigation or build.

| Lane | Work | Parallelism / dependencies |
|---|---|---|
| A — implementation | Phase 1 endpoint routing, then phase 2 depth tasks, then phase 3 graph routing | One owner of production V-carve code and shared contracts. Sequential integration; do not implement overlapping strategy changes concurrently. |
| B — independent validation | Phase 0 analytical oracle, replay/sweep tests, fixtures and metric collector; then adversarial phase-specific tests | Can run alongside initial code audit and design. Own test files assigned by the lead; no production edits. |
| C — verification | Focused tests, release benchmarks, golden review, full suites and CI monitoring | Test committed snapshots in a dedicated clean worktree; run while A/B perform nonconflicting work. |
| D — review / preparation | Read-only review of prior phase, future-phase design/test cases, devlog evidence and cache/safety audit | Can overlap long builds and tests. No speculative edits to shared contracts. |

Start A with code audit and interface design while B builds phase 0 fixtures and C establishes a baseline build. Freeze and commit phase 0 before changing production behavior. Run the independent oracle and capture baseline metrics on the exact pinned implementation. Do not begin production optimization until the relevant phase 0 correctness baseline and fixture parameters are established. A pre-existing safety failure blocks affected optimization; isolate and fix it with a documented, reviewed prerequisite instead of redefining a tolerance.

For **each phase N** thereafter:

1. Start from the preceding immutable checkpoint. Read its report and verify relevant prerequisites. Define a narrow expected diff and red/green tests.
2. Implement the phase and run targeted checks on the actual candidate, including its independent machining safety/finish tests and affected golden checks. Obtain a reproducible metric comparison against the immediate parent and phase 0. Resolve known blocking failures before making a dependent production change.
3. Commit a reviewable phase checkpoint and record its SHA. Launch longer tests/CI on that exact snapshot, with logs and exit-status tracking. While they run, proceed with independent reviews, benchmark analysis, writing tests for the next phase and, after the focused gate passes, **provisional** dependent implementation on a separate child worktree/branch. Do not mark the parent phase accepted or merge until its full gate passes. If a parent fails, halt dependent promotion, fix the parent, rebuild/rebase descendants and rerun checks affected by the new SHA. Never report stale descendants as verified.
4. Review the phase and golden diff independently. Update its report with completed checks and explicit pending items. Continue to the next assigned phase automatically; no user confirmation at routine boundaries.

Do not repeatedly poll a 20-minute test job or idle waiting for it if useful independent work remains. Queue work and periodically collect status; use completion notifications if the environment supports them. Do not start additional expensive commands just to stay busy. If all useful work is finished, collect the required test results before claiming completion; if the session cannot remain active, return the actual pending state and job/PR links rather than claiming success or promising background work.

#### 3. Implement the four checkpoints

**Phase 0 — Baseline and independent tests.** No intentional production toolpath changes. Add/reuse deterministic fixtures, an independent distance-field and swept-cutter/stepdown oracle, replay tests and reproducible machine-readable benchmarks. Capture current-main results, cold/warm timing and applicable quality metrics. Establish comparison parameters and proposed thresholds before optimization; record any justified adjustment, never tune targets after seeing an optimization fail. Existing golden output must be unchanged. If a baseline fixture or existing test fails, diagnose and record it; do not hide failures.

**Phase 1 — Correct endpoint-aware routing.** Use actual exits including pass parity, legal open reversals, closed-loop entry rotation and deterministic bounded search beyond 2,000 paths. Keep current validated link safety and machining obligations. Audit cache dependencies before consuming machine motion parameters; test changed rates/acceleration and warm/cold equivalence. Compare complete safe candidates by the existing machine-time model. Preserve unrelated `nearest_order` users and output. Meet phase 1's fixture and non-regression gates.

**Phase 2 — Depth-aware roughing and full variable-depth finish.** This is the key machining requirement. Optional flat-end-mill clearing first; then V-bit roughing only where necessary to prepare the final cut; then a complete final variable-depth V-bit engraving and wall pass at the target depth along the entire required geometry. Do not finish individual depth bands prematurely. Use the specified rough-target/allowance policy, split at threshold crossings and validate entry/stepdown continuously. Shallow portions can be cut once on the final pass; a 6 mm region with a 2 mm stepdown needs legal intermediate clearance before the 6 mm cut. Never turn the final pass into a constant-depth plunge or repeat an already cleared broad floor. Preserve finish direction, corners, tool order and residual floor coverage. Use conservative same-path proof and fallback when stock evidence is insufficient. Verify the 0–6 mm fixture and phase 2 metrics, including the deliberate cost of full finishing. No new stock engine or finish-setting UI.

**Phase 3 — Preserve and optimize the medial graph.** Reuse BoostVoronoi and the existing validated sampling, clearance and pruning proofs. Retain required and transit edge topology in a private graph seam shared with the architecture follow-up. Construct restricted roughing subgraphs without truncating the full finishing graph. Optimize tree traversals using weighted diameter/open edge covering; use deterministic bounded heuristics for general graphs and cycles; compare with safe DFS candidates. Preserve all required edges, valid direction and actual machine-time costs; no new speculative low links or cut-through islands. Cover tree formula, cycles, odd nodes, disconnected components, clipped thresholds and the diamond's final spine. Meet phase 3's gates, preserve phase 2 finish behavior and report improvements against both parent and phase 0.

#### 4. Verification without wasting build time

Use the exact commands in the spec and current CI; adapt test target names to the actual repository. Run a focused red/green loop first. Prefer compiling the necessary binaries once per checkpoint/profile and running relevant test filters, rather than rebuilding the GUI or running all workspace tests on every small edit. Consolidate release benchmark runs and use identical machine/fixture/post settings. Do not use parallelism to weaken verification.

Typical focused loop (once the optimization target exists):

```sh
cargo test --locked --test integration vcarve_optimization::
cargo test --locked --test vcarve_flat
cargo test --locked --test golden
```

Full validation on the final integrated candidate, and per-phase CI-equivalent gates before merge:

```sh
cargo test --locked --workspace --lib --bins --no-fail-fast
cargo test --locked --workspace --test '*' --no-fail-fast
cargo test --locked --workspace --doc
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Use the existing CLI to export representative V-carve projects and independently replay/read G-code. Verify the affected post matrix, metric/imperial and TX-35/ATC behavior as specified. Keep TX-35 reference inputs untouched. Inspect real GUI screenshots for UI-visible changes following repository rules. Required Windows/platform CI may run concurrently with local work, but must be green on the relevant merge candidate before its phase is merged.

For long local jobs, retain a log outside tracked source files and capture the process exit code. For example, from a clean detached test worktree with a dedicated target directory, a POSIX-shell execution lane can launch a command asynchronously:

```sh
# Example: use the actual worktree and a writable, resource-checked log directory.
# Each lane has its own tag; no overlapping builds in this target directory.
sha=$(git rev-parse HEAD)
logs="${TMPDIR:-/tmp}/putia-vcarve-$sha"
mkdir -p "$logs"
(
  cargo test --locked --workspace --lib --bins --no-fail-fast >"$logs/unit.log" 2>&1
  rc=$?
  printf '%s\n' "$rc" >"$logs/unit.exit.tmp"
  mv "$logs/unit.exit.tmp" "$logs/unit.exit"
  exit "$rc"
) &
unit_pid=$!
# Do independent work in another worktree. Collect this status later in this shell:
# wait "$unit_pid"; rc=$?; inspect the log and recorded exit code.
```

If the tool environment does not preserve shell processes across calls, use its supported persistent session/job mechanism or remote CI instead. Never assume a process survived. Maintain a ledger: phase, commit SHA, exact command, execution location, log/job link, start, status and exit code. Missing status, killed process, timeout, skipped jobs and unavailable tests are not passes. Avoid simultaneous full local and remote builds unless they provide distinct evidence or unblock work. If the machine is resource constrained, prioritize the focused build lane plus read-only agent work; limit Cargo jobs based on RAM/CPU and avoid filling the disk with multiple targets.

Run benchmark assertions with the same deterministic estimator; do not gate on noisy wall-clock timing alone. Review every intentional V-carve golden change only after independent coverage and safety tests pass; never regenerate to mask failures. Keep unrelated snapshots identical. Keep baseline and phase-specific comparison data reproducible, not just screenshots or manually copied summaries.

#### 5. Hard constraints and escalation rules

- No changes that weaken cutter clearance, depth/stepdown, required finishing coverage, wall/island safety, existing fallback or post verification. Geometry containment is not proof of cleared stock. Preserve safe-Z XY rapids and existing controller semantics.
- No new global stock assumptions, phase 4 low-link optimizations, alternate CAM IR, or speculative rewrites. Any shared interface change (e.g. cancellation) must be minimal and checked for all strategies/cache consumers.
- Ensure deterministic generation, bounded search/memory, cancellation and correct warm/cold cache behavior. If a dependency is absent, a proof is inconclusive, or a proposed optimized route is not beneficial, choose the equally complete conservative candidate or explicitly report a blocker.
- Use a bounded debug loop: after two unsuccessful attempts at fixing the same failure, investigate the root cause and reassess before further edits. Do not repeatedly rebuild the full workspace without new evidence. If still blocked, preserve the last valid checkpoint, document the failing test/log and continue only with independent useful work. Do not promote unsafe or unverifiable descendants.
- Do not require the user to repeatedly approve routine internal decisions, review plans or test launches. Ask only for a material scope/safety decision, unavailable access/credentials, destructive action or a conflict with repository rules that cannot be resolved conservatively. Do not auto-merge.

#### 6. Deliverables and definition of done

Before returning, consolidate evidence for the assigned scope:

1. The specification installed unchanged apart from approved workflow clarifications, a sprint README/index entry, and individual phase 0–3 devlog reports with accurate states and valid links.
2. Reviewable commits/branches (and draft PR links if authorized), with exact base and head SHAs. No unrelated changes or dirty temporary build artifacts in the source tree.
3. Independent analytical/replayed-G-code verification, phase-specific focused tests, intentional golden-diff explanations, full final integrated CI-equivalent test results and phase CI states. If checks are pending, report them accurately and leave the affected phases unaccepted.
4. Per-phase and cumulative benchmark tables: estimated machine time, cutting/redundant roughing/link/rapid distances, plunges/retracts, command count, overcut/undercut/finish coverage and relevant generation/cache measurements. Clearly distinguish genuine measured values, estimates and unmeasured physical finish/engagement claims.
5. A concise final report with the following table:

| Phase | Commit / PR | Focused gate | Full CI / review | Key before → after metric | Remaining blocker |
|---|---|---|---|---|---|
| 0 | ... | ... | ... | ... | ... |
| 1 | ... | ... | ... | ... | ... |
| 2 | ... | ... | ... | ... | ... |
| 3 | ... | ... | ... | ... | ... |

Use distinct states: **implemented**, **locally validated**, **CI green**, **reviewed**, **merged**; never conflate them. State the actual wall-clock test overlap, where available, and whether any work had to be serialized due to resource constraints. Include what is ready to review/merge, what remains blocked and why, and which phase should follow after phase 3 has landed. Stop at the assigned scope.

**Start now.** First establish the repository baseline, then execute the four-phase schedule, overlapping independent work with tests rather than waiting at every intermediate checkpoint. Do not return merely an implementation plan.

### 9.2 Single-phase assignment template

Replace `[N]` with the assigned phase number. Do not delegate other phases in parallel on dependent files.

```text
Implement only phase [N] of docs/devlog/vcarve-optimization/spec.md.
Read AGENTS.md, ARCHITECTURE.md, docs/testing.md, the active follow-up
architecture spec, and the preceding phase report. Inspect current main
and record the exact starting commit. Do not assume proposed contracts
have already landed.

Preserve the existing strategy/OpPath/emitter/post/replay architecture,
ToolGeo, cutter-clearance proof, tool limits, and independent verification.
The default is optional flat-tool roughing, necessary V-bit roughing at
less than final depth, then complete variable-depth V-bit engraving
finish. Never finish individual depth bands early merely to reduce travel.
Do not repeat a fully cleared broad floor as part of the final engraving.

Add a focused failing test for the targeted problem. Implement the
smallest production change meeting the phase contract. Validate final
replayed G-code, not just planned paths. Compare before/after metrics
on the pinned fixtures; report finish coverage, stepdown, safety,
cycle time, command count and relevant travel metrics. Do not remove
checks, loosen tolerances, or update golden snapshots to hide failures.

Run focused checks then the required repository CI-equivalent checks.
Review intentional snapshot diffs. Add the phase report, recording
actual commands, results, metrics, decisions, any fallback, unavailable
checks and remaining limitations. Update the sprint status.

Stop after this phase. Do not begin later phases or merge automatically.
Return a concise PR summary, test evidence, benchmark comparison, and
any blockers. If a gate is not met, say so plainly and leave it open.
```

### 9.3 Independent review prompt

```text
Review this PR against phase [N] of the V-carve optimization spec.
Inspect the actual diff and current main, not only the PR description.
Verify that the full final engraving pass remains intact after roughing,
that no low travel or skipped cut relies on unproven stock clearance,
and that cutter limits hold along complete replayed trajectories.
Check cache invalidation, determinism, budgets, tool order, fallback,
independent replay, analytical coverage and benchmark reproducibility.
Check every changed golden file and ensure unrelated outputs stay stable.
Run focused tests if possible and verify all required CI jobs. Report
blocking findings with file/line references, then nonblocking issues.
Do not approve an unmeasured optimization or a weaker safety proof.
```

## 10. Decision log, open questions and references

### Decisions made in this specification

| Decision | Rationale |
|---|---|
| Full final variable-depth engraving after roughing | User preference for consistent finish and fewer depth-transition marks; integrates with flat-tool clearing. |
| Depth-aware pruning only for roughing | Avoids finishing shallow parts prematurely; preserves one logical finish sequence. |
| Keep segment Voronoi and current fallback | Current geometry is suitable; main opportunity is machining planning. |
| No mandatory extra finish allowance UI initially | Avoid premature settings complexity; use existing safe stepdown, evaluate actual finish, then refine if needed. |
| Graph-aware routing after basic ordering/depth fixes | Allows incremental improvements and measurable gates without a broad rewrite. |
| Conservative local stock evidence only | Avoids unsafe low links and stale cache dependence on previous operations. |
| Full safe-Z XY rapids retained | Safer integration with existing machine/post semantics; lower feed links require proof. |
| Machine-time optimization with deterministic bounded search | Real machine constraints matter more than minimum XY length; interactive generation must remain practical. |
| Multiple clearance tools deferred to decision gate | Current shared tool-slot interface needs explicit coordinated design before extension. |

### Open questions for measured phase decisions

- Which finish allowance produces acceptable wall appearance on the actual material and machine? The initial maximum-safe-increment policy is a starting point, not a proven optimal finishing engagement.
- Where does the actual acceleration-aware route estimator diverge from real controller time? Record coupon results and improve only with evidence.
- How much benefit comes from stock-aware roughing omission versus retaining a continuous path? Establish on clearance-heavy fixtures before building expensive general stock representations.
- Does an advanced floor cusp setting need to distinguish full-floor and residual-floor defaults? Preserve existing effective quality and review UX at phase 5.
- Is native XYZ arc support worth the shared IR changes after line simplification? Decide within the curve-preserving follow-up work, not as a prerequisite here.

### Repository references

- [Current V-carve strategy](https://github.com/JelmerV/putiacnc/blob/main/src/toolpath/strategy/vcarve.rs)
- [Segment Voronoi solver and graph traversal](https://github.com/JelmerV/putiacnc/blob/main/src/toolpath/strategy/vcarve/medial.rs)
- [Existing geometry ordering helpers](https://github.com/JelmerV/putiacnc/blob/main/src/toolpath/geom.rs)
- [Strategy contract](https://github.com/JelmerV/putiacnc/blob/main/src/toolpath/strategy/mod.rs)
- [Operation-path IR](https://github.com/JelmerV/putiacnc/blob/main/src/toolpath/oppath.rs)
- [Operation cache](https://github.com/JelmerV/putiacnc/blob/main/src/toolpath/cache.rs)
- [Machine motion timing](https://github.com/JelmerV/putiacnc/blob/main/src/motion.rs)
- [Existing V-carve flat-floor tests](https://github.com/JelmerV/putiacnc/blob/main/tests/vcarve_flat.rs)
- [Previous medial-axis phase and benchmark](https://github.com/JelmerV/putiacnc/blob/main/docs/devlog/vcarve/phase-3-medial-axis.md)
- [Toolpath architecture follow-up](https://github.com/JelmerV/putiacnc/blob/main/docs/devlog/toolpath-architecture-followup/spec.md)
- [Repository implementation and testing rules](https://github.com/JelmerV/putiacnc/blob/main/AGENTS.md)

### Scope of review

This design is based on inspection of the current strategy, medial-axis, cache, motion, `OpPath`, tests and existing architecture specification, and the user's requested finishing strategy. It is an implementation proposal, not a claim that the changes have been implemented or validated on a CNC. No code, repository branch, snapshots or CI configuration have been modified by authoring this specification. Phase 0 establishes fresh metrics, verifies the exact integration commit and converts proposed thresholds into reviewed acceptance gates. The multi-phase kickoff workflow is a proposed execution change: it allows provisional stacked development and overlapping validation, not premature merges or relaxed phase gates.
