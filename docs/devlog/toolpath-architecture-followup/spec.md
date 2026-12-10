# PutiaCNC — Toolpath architecture follow-up and curve-preserving geometry

**Status:** proposed implementation plan, not implemented  
**Audit date:** 2026-12-03  
**Baseline:** `main` at `4740b6b768700f66616767b55788ea8075413081` (after PR #53 and #54)  
**Historical source:** `claude/wonderful-mendel-sm13k9` at `bd5faa4a325d01e4f722398be56d6c6e7ecbf095`, archived on `main` as [`archived-toolpath-architecture/`](../archived-toolpath-architecture/README.md) (the same skeleton; the spec differs only in its paths)  
**Suggested location:** `docs/devlog/toolpath-architecture-followup/spec.md`

## 1. Decision and scope

Do not merge the historical branch into production. Its only unique commit adds a design document and a standalone Rust skeleton under `docs/devlog/plugin-architecture/`, plus a devlog index edit. It is not a production implementation. At the audit baseline it is one commit ahead and 84 behind `main`.

PR #21 already implemented the strategy registry, operation path, shared emitter, dressups, preparation/planning caches and cancellation. PR #53 already implemented medial-axis V-carve with actual segment Voronoi computation, validated cutter clearance and floor clearing. Retain those implementations and the current operation type `vcarve`. Do not add a `vcarve_mat` operation or a competing planner, post interface or emission IR.

PR #55 (open at audit time) already proposes archiving the original skeleton and spec under `docs/devlog/archived-toolpath-architecture/` and integrating three-step phase 2. Wait for its archival changes to land before deleting the historical branch; verify the archive contents against the pinned source commit. Rebase this plan on the merged Document API when necessary. Do not duplicate its work.

The remaining work is organized into three streams:

1. **Small, near-term hardening:** independent analytical V-carve regression cases and an injectable medial-axis test seam where it improves coverage.
2. **Shared architecture work:** typed strategy descriptors, restricted inputs and structured diagnostics, integrated into the existing three-step and extensible-architecture sprints rather than built a second time.
3. **New geometry capability:** preserve circular arcs and curve provenance across import, design editing and selected CAM operations, with controlled flattening and an independently verified arc-emission path.

The third stream is the main new feature. It must not be a prerequisite for using the already improved V-carve.

### 1.1 Non-goals

- Replacing the merged V-carve algorithm, changing its default behavior or weakening any clearance, depth or floor-coverage checks.
- Replacing `Strategy::prepare/plan`, `Prepared`, `Planned`, `OpPath`, `PathBuilder`, `Program`, `post::Post`, source maps, or the existing caches.
- Runtime native plugins, WASM, a new scripting engine, new geometry editors, arbitrary exact spline booleans, or a full CAD kernel.
- A workspace-wide crate rewrite: crate boundaries are owned by `extensible-architecture`.
- Restoring obsolete format readers contrary to `AGENTS.md` or changing the project format without explicit review.
- Implementing Bore here; the existing toolpath-pipeline phase 6 owns that feature.

## 2. What the old branch actually provides

| Historical artifact | Current equivalent / gap | Disposition |
|---|---|---|
| `skeleton/src/strategies/vcarve_mat.rs` | `src/toolpath/strategy/vcarve.rs` and `vcarve/medial.rs` | Superseded; extract test-seam idea only. |
| `MedialAxis::branches`, `AxisPoint` | Concrete BoostVoronoi graph and validated paths in `medial.rs` | Consider a private injectable raw-graph provider; no second geometry solver. |
| `geom.rs` (`Vertex`, `Contour`, bulge, `GeometrySet`) | `LoopData.pts` in integer micrometres; DXF and SVG flatten on import | Preserve the curve representation concept; rewrite robustly against current IDs and transforms. |
| `context.rs` (`MachiningContext`, tool roles, typed tool shape) | `OpInput`, `OpTools`, `CutSetup`, `ToolGeo`, `ResolvedTools` | Narrow the existing interface; do not duplicate tool geometry or tool resolution. |
| `strategy.rs` descriptor and typed params | Existing `Strategy` registry; three-step phase 5 and extensible typed payloads planned | Add missing semantic requirements through the existing registry. |
| `diag.rs` codes and typed arguments | `Prepared.notes` and `Planned.notes` are `Vec<String>`; typed notes planned in three-step phase 4 | Extend that one notes design. |
| `toolpath.rs` symbolic feed/height and roles | `OpPath`, `Item`, `Seg`, `MoveKind`, slot selection, shared emission | Keep current IR; optional native arcs as a small extension only. |
| `lower.rs`, `post.rs`, minimal GRBL post | Production `Em`, `Program`, post engine and independent readers | Reject production adoption; retain test intent. |
| `tests.rs` | Current golden, replay, V-carve, independence and cache suites | Port missing invariants rather than copying skeleton assertions. |

### 2.1 PR #53 comparison

The historical V-carve prototype consumes branches supplied by a provider. Its rectangle test supplies five hand-authored branches; it does not calculate the Voronoi diagram. Depth is derived from radius and cone angle, capped by depth and flat-floor limit. Nearest-first ordering joins coincident endpoints. It warns of an uncleared floor if no secondary tool exists, but does not actually generate a flat-end-mill clearing pass or prove the residual floor is machined. Its strategy does not enforce per-tool axial increments or prove the swept cutter is inside the region. A hop is not a general proof of safe rapid clearance. `ToolSpec` duplicates tool geometry and its cone formula is insufficient for rounded tips. These are reasons not to transplant it.

The production strategy after PR #53:

- Uses `boostvoronoi = "0.12.1"` and internal segment Voronoi edges, including sampled parabolas; filters exterior and island edges using the even-odd region.
- Computes depth through existing `ToolGeo`, uses a wall BVH and verifies linearly varying cutter radius over an entire segment. Current radial margin is 0.006 mm and chord tolerance 0.015 mm; preserve these until a separate reviewed tolerance study.
- Prunes branches covered by neighboring sweeps or the floor, connects paths only where permitted and backtracks along already cut graph edges.
- Applies each cutter's pass-depth limit and operation caps, with independent clearing stepdown and optional wall stock. A positive wall stock allows clearing-first, zero retains the normal sequence. An inaccessible clearing tool falls back with a note.
- Uses an absolute floor inset, actual planned end-mill sweeps and V-bit residual floor coverage. Refuses incomplete floor plans beyond the ring budget rather than silently exporting them.
- Keeps constant-depth fallback for nonlinear tool profiles (rounded-tip, ball and arc). The sharp-cone path is not a safe universal substitute.
- Keeps the established post, simulation, split export, tool selection and independent verification pipeline. Split filenames retain configured-tool naming, while setup instructions follow the actual first emitted tool.

### 2.2 Baseline performance to preserve

The repository's `docs/devlog/vcarve/phase-3-medial-axis.md` reports these measurements on its decorative fixture (90-degree diameter-12 V-bit, diameter-8 flat end mill, requested depth 10.5 mm, floor 5.25 mm):

| Planner | Cutting runs | Cutting distance (mm) | Rapid distance (mm) | Plunges | Estimated machining time (min) |
|---|---:|---:|---:|---:|---:|
| Original | 271 | 13,521.15 | 11,004.10 | 272 | 16.713 |
| Depth-limited offsets | 271 | 21,427.87 | 11,987.49 | 398 | 23.886 |
| PR #53 medial axis | 81 | 7,519.41 | 1,450.94 | 144 | 6.490 |

About 61% estimated time reduction relative to the original for this fixture. Single-tool circle and oval-sign estimates rose because stepdown and floor coverage improved. Do not optimize by removing those constraints. Generation CPU time and estimated machine time are different metrics. The above figures are historical reported results, not independently reproduced here. Capture new baselines after rebasing. Phase 4 review reports 1,175 passing tests and 14 ignored, plus Clippy and doc tests; verify current CI rather than assuming these counts persist.

## 3. Target architecture

```text
 Importers / design generators
           |
           v
 existing Document + stable IDs  --> optional canonical curve data (future phase)
           |
           v
 resolved operation geometry / typed settings / tools / bounded context
           |
           v
 existing Strategy registry --> prepare (position-independent, cached)
                            --> plan (position-dependent, cached)
                                      |
                                      v
                         OpPath + typed diagnostics
                                      |
                                      v
                         existing Em --> Program --> existing Post --> G-code
                                                                     |
                                                                     v
                                                        independent verify/replay
```

Ownership: `Document` owns persisted geometry and edits; the resolver owns membership and expansion; the strategy owns machining geometry; the emitter owns modal rules and machine-frame conversion; the post owns controller syntax; verification reads final text independently. No strategy may call the GUI, read an arbitrary file, emit controller-specific strings as motion, or change the document. Existing machine/operation semantics must remain available, including tool numbers, air cuts, tabs, clamps, split exports, custom feeds, WCS and post capabilities.

## 4. Requirements and proposed contracts

### R1 — Analytical V-carve coverage, not just snapshots

Test the rectangle whose ideal medial graph has a center segment and four corner bisectors, using a sharp 90-degree cone with diameter greater than 20 mm. Uncapped theoretical depth is 10 mm on a 40 x 20 mm rectangle. Actual planned depth is slightly shallower where the current radial margin applies; check against an explicitly derived tolerance. Add an independent calculation of wall distance and cutter radius, not an assertion that repeats production helpers. Compare actual replayed G-code, not only pre-post moves. Do not require exactly three plunges: the skeleton's count ignores depth passes and safety constraints.

Other analytical cases: circle, acute triangle, L-shape, hole/island, disconnected regions, duplicate/degenerate geometry, shallow flat floor, inaccessible clearing tool, rounded fallback, cancellation. Reuse existing fixture coverage where present. Verify at least one imperial and one non-default work zero case, both clearing orders and both split modes; do not create an enormous Cartesian test matrix.

### R2 — Medial-axis test seam (conditional)

Extract the smallest pure geometry boundary that allows graph topology and downstream machining safety to be tested independently. Prefer a private module within `src/toolpath/strategy/vcarve/` or a shared geometry module only when there is a second consumer. Proposed contract, names illustrative:

```rust
struct AxisSample { xy_mm: [f64; 2], clearance_mm: f64 }
struct AxisGraph { /* finite nodes and edges, stable local indices */ }
trait AxisProvider {
    fn graph(&self, region: &[Path], cancel: &Cancel)
        -> Result<AxisGraph, GenError>;
}
```

A provider proposes geometry, never authorizes cutting. Independently validate finite coordinates, interior membership, real boundary clearance and every swept chord; reject or conservatively resample unsafe segments. Preserve curved-edge sampling and production graph connectivity; do not flatten the graph to disconnected polylines if that loses routing information. Distinguish cancellation from unavailable/invalid geometry and preserve the existing explicit offset fallback. Provider choice and algorithm/tolerance changes must invalidate relevant cache entries if configurable; test-only injection should not enter production cache keys. If a function-level seam is sufficient, do not introduce a trait or generic planner merely to match the skeleton.

### R3 — One declarative strategy descriptor

Extend the existing `Strategy` registry, coordinated with three-step phase 5 (`OpKind`, `Setting`, `Strategy::settings()`) and extensible-architecture phase 7 (typed payloads). A descriptor should provide stable kind ID, label key, supported geometry forms, primary/secondary/detail tool requirements, conditions for eligibility and settings references. Use existing `ShapeKind`/`ToolGeo` and slot semantics, not a second `ToolShape` enum. Descriptors may declare a policy: missing primary = fatal; optional clearing tool unavailable = warning plus fallback when currently supported. Do not make the prototype's blanket wrong-tool rejection change PR #53 behavior. Selection filtering, cards, validation and setup-sheet consumers should share this metadata where semantics actually match.

### R4 — Restricted context and explicit cache dependencies

`OpInput` currently exposes `&ProjectData`, `&Machine`, operation and shapes. Move toward a resolved, borrowed view of the exact inputs each strategy needs, not a serialized clone per operation. Begin by auditing all reads, including indirect helpers, stock/setup, relief, clamps, arrays/Parts, custom feeds and post-derived capabilities. Pass those values explicitly, keep shared `prepare_cut`, `CutSetup`, `OpCtx` and `ToolGeo` as appropriate. Resolve membership before planning. Preserve prepare/plan separation and bounded cache/cancellation behavior.

`OpKey` must cover all inputs used during preparation and planning; preserve ID-invariant manual-tab semantics and `None` versus `Some([])`. Test changes to tool diameter/angle, floor, clearing pass, wall stock, both custom feed sets, safety heights, origin, selected geometry and curve data. Do not invalidate unrelated operations unless a genuine shared dependency changed. Locale/units currently participate in keys because strings are localized; removing them is permitted only after all cached output is locale/unit neutral or the remaining dependencies have been verified.

### R5 — Typed diagnostics through one pipeline

Use the existing planned `Note` mechanism (three-step phase 4), extending it with stable codes, severity, operation identity/location and typed values (length, count, percent, tool reference, text). Example conceptual diagnostic `vcarve.depth_capped` with effective depth in mm. Keep translations at formatting boundary; GUI cards and CLI use the same formatter and current language/units. Preserve note order, source attribution and error semantics. Do not duplicate `Diagnostic` beside `Note`; do not turn fatal floor-budget failures into warnings.

Cover at minimum depth cap, missing/invalid secondary tool, no room with wall stock, floor not reachable, offset fallback, and ring-limit refusal. Tests assert code + typed payload and verify English/Italian plus metric/imperial formatting. The existing golden note text must remain unchanged in a refactor unless explicitly approved. Update localization catalogue when adding messages. Cancelled work is not a user-facing machining error; do not publish stale generation results.

### R6 — Curve-preserving geometry, with one source of truth

The useful new geometry proposal is a contour with straight segments and circular arcs. A bulge is `tan(sweep/4)` for the segment to the next vertex; positive is CCW in a right-handed Y-up frame. A full circle needs multiple non-degenerate arcs. Nonuniform scale/shear transforms a circle into an ellipse, so a circular-bulge representation must flatten or use an explicitly supported alternative, not pretend the transformed curve is still circular.

Proposed types (adapt to current IDs, units and document schema):

```rust
struct CurveVertex { xy_mm: [f64; 2], bulge: f64 }
struct CurveContour { vertices: Vec<CurveVertex>, closed: bool }
// Existing ShapeId / u64 is reused, including reserved expanded-ID policy.
```

Use a transient curve representation in the first phases, and only introduce persistence after review. Keep integer-micrometre `LoopData.pts` as the existing production input until the relevant strategy explicitly opts in. If both representations are persisted, designate one authoritative per shape: native contour when present, polyline otherwise. The polyline is a derived compatibility/rendering cache for native curves, never an independently editable second geometry. All edits, transforms and import paths must preserve this invariant. A destructive operation unable to preserve curves must explicitly output a polyline and clear curve metadata, not leave stale native arcs. Document undo/redo and Parts/array expansion must preserve or invalidate curves atomically; stable shape ID is not a substitute for geometry identity.

Implement validated finite input, bounded subdivisions, an explicit chord-error budget, endpoint continuity and deterministic quantization. No hardcoded minimum angular step may violate the requested tolerance. Reject nonfinite or invalid tolerances. Test positive/negative bulges, semicircles, arcs >180 degrees, very small/large radii, near-zero bulges, degenerate chords, reversing closed/open contours, mirrored transforms and full circles. Independent tests should measure maximum sagitta, not just check that points lie on the source circle. Include micrometre rounding in the error budget. Reuse existing curve math where sound; evaluate dependencies only after a gap is shown.

### R7 — Kernel and native arc emission are incremental

Keep `clip`/`i_overlay` and integer paths for polygon booleans, V-carve Voronoi and current offsets. A single `flatten_for_kernel(tolerance)` conversion should be shared once curve data is adopted. Do not import the old `clipper-sys` assumption or add an alternate geometry kernel merely for abstractness. `cavalier_contours` (arc-aware offsets/booleans) and `kurbo` (curve utilities) are evaluation candidates, not mandated dependencies. Benchmark robustness with islands, concave regions, tiny edges and realistic drawings before adoption.

`Program::Event::Arc` already exists. `OpPath::Seg` currently represents straight moves; if a native arc pilot needs it, introduce a compact arc variant compatible with current `PathBuilder`, shared emitter, source maps and replay. Respect the existing 48-byte `Item` size guard (e.g. boxed arc payload if justified), post capabilities, helical support restrictions, chord tolerance, rounding, direction and max sweep. Derive time/move representations through a shared and tested expansion, and prevent arc fitting from refitting already exact arcs. For unsupported posts, lower to bounded line segments once, never emit unsupported syntax. Do not claim V-carve parabolic branches can be exported as exact circular arcs.

## 5. Implementation plan

Each phase is an independently reviewable PR. All phases except approved opt-in geometry behavior must leave existing G-code and note goldens unchanged. Paths below are current or suggested locations; update them after verifying the new baseline. A task may be marked already satisfied only with file/test evidence.

### Phase 0 — Baseline and archive reconciliation (S)

**Dependencies:** PR #53 merged; inspect PR #55 and #54 before implementation.

- [ ] Record current `main` SHA, status of PR #55, three-step phases, toolpath-pipeline phase 6 and extensible-architecture phase owners.
- [ ] Verify archival source coverage: historical spec plus all skeleton modules and tests; no duplicate `plugin-architecture` directory collisions.
- [ ] Run existing focused V-carve tests, goldens, replay, cache and independence tests. Capture baseline output hashes and generation CPU wall time for mixed decoration, single-tool circle, oval sign and a dense SVG case. Use same release binary, same hardware, fixed threads, warm-up and median of five runs; record estimated cutting time separately.
- [ ] Inventory existing checks for analytical geometry, whole-segment clearance, depth caps, clearing order, rounded fallback, split tool selection, stale/cancelled cache and floor budget.
- [ ] Map every proposed work item to an existing sprint owner or this spec. Do not start a parallel document/settings/diagnostics migration.

**Gate:** reproducible baseline, current CI result recorded, approved task ownership and missing-test list. If baseline fails, isolate pre-existing failure before proceeding.

### Phase 1 — Port analytical and integration test intent (S–M)

**Dependencies:** phase 0. **Files:** `tests/vcarve_flat.rs`, `tests/vcarve_limits.rs`, suggested `tests/vcarve_geometry.rs`, `src/toolpath/strategy/vcarve/medial.rs` tests.

- [ ] Add independent rectangle and circle depth/coverage oracles; verify cap, clearance margin and actual replayed cutter path.
- [ ] Add missing cases for sharp corner/concavity, islands and disconnected geometry, rounded-tool fallback, air lift and work-zero transforms; reuse existing fixtures if their assertions are equivalent.
- [ ] Check each tool's axial increment, cutting radius and tool-switch ordering using independent replay facts. Test zero wall stock and clearing-first, no-room fallback and the floor-budget refusal with no incomplete output.
- [ ] Check no tool movement through unverified unsafe XY links; exercise clamps/safe height using established verifier conventions. Include controller output rounding and arc-fitting effects where enabled.
- [ ] Add deterministic and cancellation regressions: pre-cancelled and interrupted dense work; cancelled preparation must not populate a cache or replace a newer result. Avoid flaky strict wall-clock assertions in ordinary CI.

**Gate:** tests catch intentional local mutations that remove a cap/clearance or suppress a clearing pass (discard mutations). Existing goldens unchanged; no production rewrite to satisfy prototype-specific plunge counts.

### Phase 2 — Minimal medial graph seam (optional M)

**Dependencies:** phase 1; proceed only if direct tests cannot isolate graph topology or errors.

- [ ] Identify the exact line between diagram construction and safety sampling/routing in `medial.rs`; retain production BoostVoronoi, BVH, pruning and routing.
- [ ] Introduce a private provider or function seam per R2 with a deterministic rectangle fixture, and invalid, unavailable, cancelled and disconnected graph fixtures.
- [ ] Keep all safety validation downstream of the seam. Demonstrate malformed provider output cannot become unsafe G-code or silently incomplete floor output.
- [ ] Compare production output byte-for-byte, memory footprint and release preparation time before/after. Do not add dynamic dispatch inside hot segment loops.

**Gate:** same production graph behavior and goldens; evidence that the seam adds useful fault-injection coverage. Proposed performance guard: no >5% reproducible median generation regression on dense and ordinary cases unless reviewed. If not useful, skip with explanation.

### Phase 3 — Strategy metadata and typed diagnostics (shared ownership, M)

**Dependencies:** three-step phases 4/5 and extensible-architecture typed settings plan. This phase is a contribution checklist for those PRs, not an independent competing implementation.

- [ ] Add geometry/tool requirements to existing strategy descriptors and settings tables; pilot Drill and V-carve, then migrate other kinds incrementally. Preserve conditional secondary-tool fallback.
- [ ] Move V-carve notes to the shared typed-note contract (R5), including fatal errors and units; preserve CLI/card behavior and golden text. Test unknown kind and wrong/missing tool policies.
- [ ] Make operation UI and validation query the same descriptor where applicable; keep custom layout and domain-specific validators when necessary.
- [ ] Add registry consistency tests: each supported kind exactly once, valid settings keys/defaults, role/slot requirements, matching strategy/UI coverage.

**Gate:** one registry, one settings vocabulary, one diagnostic formatter, no duplicated kind lists introduced. Tests of current V-carve warning cards, CLI output and localization pass.

### Phase 4 — Restricted strategy context (M–L)

**Dependencies:** phases 0/3, stable Document/Parts contract for affected consumers. Can be split by strategy.

- [ ] Inventory every `OpInput` project and machine read, including `prepare_cut`, photo, relief, inlay and tool geometry helpers. Document a dependency table for each strategy.
- [ ] Introduce resolved common context and per-kind views; adapt Drill first, V-carve next, then remaining strategies. Pass borrowed data and current typed payload views, not JSON per call.
- [ ] Replace unrestricted project access with narrow fields/services, preserve operation identity and geometry ordering. Keep position-independent preparation and position-dependent planning separate.
- [ ] Audit `op_key`, cache byte accounting and cancellation against every dependency; add cache hit/miss tests for settings introduced by #53 and no unrelated geometry invalidation.
- [ ] Add an architecture check prohibiting new direct project-wide reads in migrated strategy modules except a documented, temporary adapter.

**Gate:** cached and uncached output equivalent; strategy tests run headless; full goldens unchanged; no GUI/post dependency added. Proposed median regression limit 5% on baseline generation CPU times; report any deviation.

### Phase 5 — Curve geometry foundation (M)

**Dependencies:** phase 0; independent of phases 2–4 where interfaces do not overlap. **Files:** suggested `src/geometry/contour.rs`, `src/geometry/flatten.rs`, `tests/curve_geometry.rs`; use the geometry crate if extraction has landed.

- [ ] Implement validated line/arc contour types, segment iteration, length, signed area, reversal, rigid transforms, uniform scaling and reflection. Avoid duplicating existing ID and unit types.
- [ ] Implement bounded flattening with chord and quantization tolerances, a vertex budget, and explicit error reporting. Test major arcs and signed bulges, near-zero bulges, exact semicircles, closed seams and invalid input.
- [ ] Implement a polyline adapter from existing `LoopData.pts`; round-trip it without changing point order, duplicates policy or quantization. No persistence or CAM behavior change in this phase.
- [ ] Evaluate whether existing dependencies provide enough curve math. Document any proposed dependency, license, Rust minimum version, binary size and platform/Flatpak impact; do not introduce a dependency solely for architectural symmetry.

**Gate:** independent analytic area/length/sagitta tests; deterministic bounded flattening; existing import outputs and goldens unchanged. No new project schema.

### Phase 6 — Curve-aware import and design integration (L, split by source)

**Dependencies:** phase 5 and stable Document/Parts edit contracts. Coordinate with the importer registry phase of `extensible-architecture`.

**6a: DXF pilot**

- [ ] Add transient curve output for DXF LINE, ARC, CIRCLE and polyline bulges. Preserve existing imported polyline output and metadata exactly while the feature is inactive.
- [ ] Handle INSERT, nested transforms, units, reflections and nonuniform scales; flatten unsupported transformed curves within an explicit tolerance. Preserve layers, path closure, shape assignment and document placement.
- [ ] Add fixture tests for both native contours and legacy-equivalent `pts`. Retain existing protections against malformed angles, unbounded allocation and pathological DXF input.

**6b: SVG pilot**

- [ ] Preserve supported circular segments when identifiable reliably; use bounded line approximations for general cubic/quadratic curves, or retain transient source curve data for future work. Do not claim arbitrary Béziers are exact circular arcs.
- [ ] Test transforms, viewBox, unit conversion, fill/closure semantics and existing imported-text behavior. Keep the existing flattening path as default until the integration gate is met.

**6c: document and persistence proposal**

- [ ] Write an explicit schema decision for native contours, authority and derived `pts`, including version policy and file-size impact. Obtain approval before changing saved files. Follow the current compatibility policy; do not restore obsolete readers.
- [ ] Route translate/rotate/scale/mirror, duplicate, arrays, Parts, node edits, trim, boolean and offsets through the authoritative geometry contract. Operations that cannot preserve a curve must deliberately replace it with a polyline. Prevent stale curve metadata after every edit.
- [ ] Integrate with stable IDs, command transactions, selection, start-point and tab anchoring, copy/paste, serialization, undo and redo. Use revisions/cache dependencies to invalidate native-curve changes.
- [ ] Audit hit testing, bounds, previews, geometry exports and operation membership. The user must see the actual contour being machined within the documented flattening tolerance.

**Gate:** unchanged default import and G-code output; native metadata retained through supported edits and save/load if persistence is approved; no dual-authority geometry. Existing project fixtures still load per current policy. Add an end-to-end mirrored DXF arc → document → undo/redo → save/reopen regression. Unsupported or lossy operations are explicit and tested.

### Phase 7 — Native arc pilot through existing CAM pipeline (L)

**Dependencies:** phases 5/6; coordinate with toolpath-pipeline phase 6 (Bore). Reuse its native arc output if already available.

- [ ] Choose a small opt-in pilot: circular on-line operation or existing Bore output, not V-carve or general curved offsets. Establish a fixture and independent expected radii, endpoints, direction and depth.
- [ ] Extend existing `OpPath` only if necessary to represent an exact arc; retain compact item layout and current planner/emitter contracts. Lower to `Program::Event::Arc`; no new post engine.
- [ ] Test metric/imperial conversion, non-default work zero, full circles split according to capabilities, CW/CCW, max sweep, unsupported arcs/helix, machine limits, air lift and split source maps. For posts that cannot emit arcs, use bounded tessellation and verify endpoints and chord error.
- [ ] Keep generation, time estimation, simulation and replay aligned; independent text verification must not depend on generator or post internals. Compare tool-centre path and cutter swept area with reference geometry, not only G-code line counts.
- [ ] Benchmark line count, generation CPU time, memory, output size and estimated motion time. Preserve existing output for non-opt-in operations.

**Gate:** verified exact arcs on capable controllers, bounded fallback on others, correct replay and source mapping, unchanged existing goldens. Any new/changed opt-in goldens require documented rationale and review.

### Phase 8 — Geometry-kernel evaluation and closeout (optional M)

**Dependencies:** phases 5–7. This is a decision gate, not permission for a wholesale kernel replacement.

- [ ] Compare current polygon kernel and one candidate arc-aware implementation on profile/pocket fixtures: lines/arcs, holes, acute corners, near-tangent and self-intersecting shapes, large coordinates, negative offsets and narrow channels.
- [ ] Record failure modes, Hausdorff/area error, determinism, time, memory, dependency footprint and licensing. Set per-operation acceptance limits before selecting a candidate.
- [ ] If a clear benefit exists, propose a separate scoped strategy pilot behind opt-in settings, with deliberate reviewed output changes. Otherwise keep `clip`/`i_overlay` and close the evaluation.
- [ ] Assess whether the curve representation reduces preprocessing cost on dense V-carve inputs. V-carve continues to consume validated polygon paths unless a future separate project proves equal or better safety and coverage. Do not weaken the radial margin or change graph pruning as a side effect of curve import.
- [ ] Update `ARCHITECTURE.md`, `docs/features.md`, `docs/testing.md`, sprint index and cross-links. Record the disposition of every historical proposal. After PR #55 or an equivalent archive is merged and verified, the historical branch may be deleted.

**Gate:** documented adoption/no-adoption decision, no unfinished experimental runtime paths, accepted regression report and all current CI gates green.

## 6. Suggested execution order and parallelism

```text
#53 (merged) -> 0 baseline -> 1 tests -> 2 optional provider seam
                    |
                    +-> 5 curve primitives -> 6a DXF -> 6b SVG -> 6c Document
                    |                                                  |
                    |                                                  v
                    |                                      7 native arc pilot -> 8 evaluation
                    |
                    +-> 3 descriptors/notes -> 4 restricted context
                         (existing sprint owners)
```

Phase 1 is the only recommended immediate V-carve-specific work. Phase 2 is optional; do not invest in abstraction without a demonstrated test or second-consumer benefit. Phase 5 can proceed separately from Document and settings work because it is a pure geometry library. Phase 6c requires the central Document and Parts contracts to be stable; do not block urgent V-carve fixes on this. Phases 3–4 must share a branch owner with the existing architecture roadmap to avoid conflicting operation-settings and diagnostic changes. Review the order of Bore and native arc work before starting phase 7.

## 7. Verification matrix

| ID | Verification | Required in phases | Acceptance |
|---|---|---|---|
| V1 | Existing golden matrix and fixtures | All | Byte-identical existing G-code and notes unless explicitly approved for a feature. |
| V2 | Analytical geometry oracle | 1–2, 5–8 | Independent depth, wall clearance, arc area/length and sagitta as appropriate. |
| V3 | Replayed G-code machining safety | 1–2, 4, 7–8 | Tool roles, pass increments, clearance, floor coverage and machine frame correct; no silent incomplete output. |
| V4 | Cancellation, caches and determinism | 1–4, 6–8 | No stale/cancelled publication; every relevant input changes key; no unrelated invalidation. |
| V5 | Descriptors and note formatting | 3–4 | One source of requirements; conditional fallback and unit/language formatting preserved. |
| V6 | Curve validity and bounded flattening | 5–8 | Finite/valid input; maximum error and resource budgets proven; transformations preserve or explicitly flatten arcs. |
| V7 | Document and file round-trip | 6–8 | Stable IDs, reference integrity, no stale metadata, undo/redo restores representation. |
| V8 | Native arc end-to-end | 7–8 | Controller-capability-aware emission, independent replay, source mapping and bounded fallback. |
| V9 | Architecture independence | All | No reader dependency on generator/post; GUI not in core geometry/strategy. |
| V10 | Packaging and CI | All, especially dependencies | Existing CI green; locked dependencies; Flatpak offline source list and platform packaging updated when required. |
| V11 | Performance | 0, 2, 4, 5–8 | Same-host comparison; separate CPU time vs estimated machining time. Explain regressions rather than hiding safety costs. |

### Commands (adapt after crate extraction)

```bash
cargo test --locked --test integration --no-fail-fast -- vcarve_flat:: vcarve_limits::
cargo test --locked --test integration golden::
cargo test --locked --test integration -- replay:: cache:: independence::
cargo test --locked --workspace --lib --bins --no-fail-fast
cargo test --locked --workspace --test '*' --no-fail-fast
cargo test --locked --workspace --doc
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --release --test integration vcarve_flat::mixed_width_decoration -- --nocapture
cargo run --locked --bin putia-gcode -- tests/data/vcarve_circle.project.json -o /tmp/vcarve.nc
```

Follow `AGENTS.md` and `docs/testing.md` for current CI and GUI checks. For UI changes build the GUI and inspect captures using `scripts/shot.sh`/`scripts/shot-sweep.py` as documented; a missing screenshot is a failure, not a pass. Inspect CLI exit code and notes, tool-change instructions and replay output; file existence alone is insufficient. Never rewrite TX-35 reference fixtures. The ignored performance checks must be run when relevant and reported separately. Use the existing release timing example `examples/vcarve_time.rs` after checking its actual arguments. Verify dependency changes against `packaging/cargo-sources.json` and the documented offline generation procedure.

## 8. Risks and explicit decisions

| Risk | Mitigation / decision |
|---|---|
| Regression from old V-carve skeleton | Do not merge algorithm; current implementation is authoritative. |
| Duplicate abstractions and sprints | Existing strategy/emitter/cache/Document/Note contracts are the single source. Cross-link tasks to their owning sprint. |
| Two persisted representations drift | Single authority; derived polyline invalidated or regenerated atomically; schema approval required. |
| False assumption that affine transforms preserve circular arcs | Only similarity transforms preserve circles; otherwise bounded approximation or supported alternative. |
| Unsafe provider or discretization | Independent full-segment clearance validation; preserve conservative bounds; fail closed on invalid/incomplete work. |
| V-carve output becomes faster at cost of unsafe increments or floor coverage | Compare safety and actual replayed coverage first; timing is secondary. |
| Cache key excludes native curve/tolerance or settings | Explicit read dependency audit and mutation tests. |
| Native arcs break post, simulation or replay | Capability-aware fallback; crosscheck with independent text reader; source-map tests. |
| Scope creep into CAD kernel | Pilot one operation and evaluate before adoption; keep general curved booleans optional. |
| Stale branch archive or pending Document changes | Verify PR #55 and pinned source; rebase before implementation. |

## 9. Coding-agent instructions (one phase per assignment)

```text
Implement only Phase <N> from docs/devlog/toolpath-architecture-followup/spec.md.
Read AGENTS.md, ARCHITECTURE.md, the latest relevant devlogs and PR #53.
Inspect actual main and pending/merged PR #55. Report the starting SHA.
Do not reimplement any existing Strategy, OpPath, emitter, post, Document,
settings registry, or diagnostic system. Check the owning sprint first.
Mark tasks already satisfied only with file and test evidence.
Use a new branch from current main (or the explicitly assigned integration
branch). Keep commits small and avoid formatting unrelated code.
Add failing regression tests first when fixing behavior. Run narrow tests while
iterating, then every required gate. Do not regenerate existing goldens just
because a test fails. Do not suppress failures or add broad exceptions.
For geometry safety, prove clearance, depth increments and floor coverage on
replayed final output independently of the generator where applicable.
Keep phase log with completed task IDs, decisions, changed files, commands,
results, measured baselines and remaining risks. Open a PR only when all gates
pass; if a gate cannot run, report it explicitly and leave PR draft.
Stop at the phase boundary. Do not start the next phase or merge automatically.
```

## 10. Sources and review status

- [Historical branch pinned commit](https://github.com/JelmerV/putiacnc/tree/bd5faa4a325d01e4f722398be56d6c6e7ecbf095/docs/devlog/plugin-architecture): original spec, `skeleton/src/geom.rs`, `context.rs`, `strategy.rs`, `diag.rs`, `toolpath.rs`, `lower.rs`, `strategies/vcarve_mat.rs`, `tests.rs`.
- [PR #21 — pluggable toolpath pipeline](https://github.com/JelmerV/putiacnc/pull/21).
- [PR #53 — V-carve and clearing](https://github.com/JelmerV/putiacnc/pull/53), merged 2026-12-03 22:03 UTC.
- [PR #54 — refreshed extensible architecture](https://github.com/JelmerV/putiacnc/pull/54), merged 2026-12-03 22:10 UTC.
- [PR #55 — Document integration and historical archives](https://github.com/JelmerV/putiacnc/pull/55), open at audit time.
- [Pinned main](https://github.com/JelmerV/putiacnc/tree/4740b6b768700f66616767b55788ea8075413081): `src/toolpath/strategy/vcarve.rs`, `src/toolpath/strategy/vcarve/medial.rs`, `src/toolpath/strategy/mod.rs`, `src/toolpath/oppath.rs`, `src/toolpath/cache.rs`, `src/program.rs`, `src/dxf.rs`, `src/svg.rs`, `tests/vcarve_flat.rs`, `tests/vcarve_limits.rs`, `Cargo.toml`.
- [V-carve devlog](https://github.com/JelmerV/putiacnc/tree/4740b6b768700f66616767b55788ea8075413081/docs/devlog/vcarve), phases 1–4: benchmark, clearing decisions, safety model and review fixes.
- [Current extensible-architecture spec](https://github.com/JelmerV/putiacnc/blob/4740b6b768700f66616767b55788ea8075413081/docs/devlog/extensible-architecture/spec.md), [three-step workflow spec](https://github.com/JelmerV/putiacnc/blob/4740b6b768700f66616767b55788ea8075413081/docs/devlog/three-step-workflow/spec.md), [toolpath-pipeline spec](https://github.com/JelmerV/putiacnc/blob/4740b6b768700f66616767b55788ea8075413081/docs/devlog/toolpath-pipeline/spec.md).

Review method: static source and PR inspection through GitHub. No Rust build, CI rerun, machining trial or independent benchmark was performed for this document. APIs, phases, optional choices and numerical performance gates are proposed design decisions, not claims of implementation. No repository write or branch deletion was performed. Recheck moving refs and existing test coverage at phase 0.
