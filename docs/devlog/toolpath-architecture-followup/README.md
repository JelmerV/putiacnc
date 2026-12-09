# Devlog: toolpath architecture follow-up and curve-preserving geometry

The follow-up to the V-carve and extensible-architecture sprints: harden the merged medial-axis V-carve with analytical,
replayed-G-code tests, then add a curve representation that keeps circular arcs through import, design editing and selected
CAM operations without weakening the existing safety model. The audit starts from `main` at `4740b6b` (after #53 and #54)
and rejects the historical `plugin-architecture` branch as a production implementation: its strategy, context, diagnostics
and lowering are superseded by what already landed, and only its test intent and curve concept are kept. Three streams run
in parallel where their interfaces do not overlap: near-term V-carve tests, shared descriptor/diagnostics/context work owned
by the existing architecture roadmap, and the new curve-preserving geometry. Phases 3–4 are contribution checklists for the
[three-step](../three-step-workflow/README.md) and [extensible-architecture](../extensible-architecture/README.md) sprints,
not second implementations; phase 7 coordinates with the [toolpath-pipeline](../toolpath-pipeline/README.md) Bore phase.

**Status: proposed; not started.** Phase 0 changes no production behaviour and is the only recommended immediate
V-carve-specific work after phase 1. Phase 2 is optional and proceeds only if direct tests cannot isolate graph topology;
phases 3–4 land with their owning sprint; phase 5 can start independently; phase 6c waits for stable `Document`/Parts
contracts; phase 7 waits for phases 5/6 and the Bore work; phase 8 is a decision gate, not permission for a kernel
replacement.

Baseline: `main` at `4740b6b768700f66616767b55788ea8075413081` (PR #53 and #54 merged). PR #55 (archives and Document
integration) was still open at the audit; verify it and the pinned historical source before phase 0. Do not merge the old
V-carve algorithm, add a `vcarve_mat` operation, or build a competing planner, post interface or emission IR.

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| 0: baseline | record `main` SHA and PR #55 state, verify archival source coverage, capture release-binary output hashes and generation CPU for mixed decoration / single-tool circle / oval sign / dense SVG, inventory existing V-carve, cache, replay and independence checks, map every work item to an owner | | reproducible baseline, CI result recorded, approved task ownership and missing-test list; isolate any pre-existing failure | open |
| 1: analytical tests | independent rectangle, circle and concave depth/clearance oracles on replayed G-code; islands, rounded fallback, air lift, work-zero, imperial, clearing order and split modes; pre-cancelled and interrupted determinism; assert no unsafe XY links and floor-budget refusal | | mutation that removes a cap/clearance or suppresses clearing is caught; existing goldens unchanged | open |
| 2: medial seam (optional) | smallest private provider or function boundary between diagram construction and safety sampling/routing; deterministic rectangle plus invalid/unavailable/cancelled/disconnected fixtures; validation stays downstream | | same production graph and goldens; fault-injection coverage proven; ≤ 5 % reproducible median generation regression or skip with reason | open |
| 3: descriptor and notes | geometry/tool requirements on the existing `Strategy` registry and settings table (Drill and V-carve pilot), typed notes with stable codes and units, shared UI/validation query, registry consistency tests | | one registry, one settings vocabulary, one note formatter; no duplicated kind lists; current cards, CLI text and localization pass | open |
| [4: restricted context](phase-4-restricted-context.md) | audit every `OpInput` project/machine read, resolved borrowed context and per-kind views, explicit `op_key` dependencies, cache byte accounting and cancellation with mutation tests, architecture check against new project-wide reads | #87 → integration PR | cached = uncached output, headless strategy tests, full goldens unchanged, no GUI/post dependency, ≤ 5 % median regression or reported | implemented: `OpInput` without `ProjectData`/`Machine`, key = hash of the resolved input; merge pending (integration PR) |
| [4b: input hardening](phase-4b-input-hardening.md) | minimal computational types (`Contour`, `HeightMap`, held tools, `ToolChoice`), key = hash of the serialized `OpInput`, machine limits held in the resolver, `cut_part` out of `stale`; locale stays until typed notes | #87 → integration PR | cached = uncached for every resolved input, goldens unchanged | implemented; merge pending (integration PR) |
| [4c: V-carve integration](phase-4c-vcarve-integration.md) | #87 onto post-#95 `main`: V-carve planning and safety inputs resolved as `PlanEnv` (raw and effective machine, holder, stock, clamps, `MotionEnv`), stage-specific `prep_key` / `plan_key` / fingerprint from the serialized input, guarded rendering with arc contexts rebuilt from current inputs, architecture check fixed | integration PR (replaces #87) | goldens unchanged, release CLI byte-identical to `4230f55`, warm = uncached with exact stage counts, negative controls caught, full CI gates | implemented; merge pending |
| 5: curve primitives | validated line/arc `CurveContour` with bulge, signed area, length, reversal, rigid/uniform transforms and reflection; bounded flattening with chord and quantization budgets; `LoopData.pts` adapter; dependency evaluation | | independent area/length/sagitta tests, deterministic bounded flattening, existing imports and goldens unchanged, no new project schema | open |
| 6: curve-aware import | 6a DXF LINE/ARC/CIRCLE/bulge with INSERT and transforms; 6b SVG circular segments and bounded Bézier approximation; 6c schema decision and routing every edit/transform through one authoritative geometry | | unchanged default import and G-code; no dual-authority geometry; mirrored DXF arc → document → undo/redo → save/reopen regression | open |
| 7: native arc pilot | opt-in circular operation or existing Bore output, not V-carve or curved offsets; compact `OpPath` arc variant only if needed; `Program::Event::Arc` with capability-aware fallback and bounded tessellation | | exact arcs on capable controllers, bounded fallback elsewhere, correct replay and source maps, unchanged non-opt-in goldens | open |
| 8: evaluation and closeout | compare the polygon kernel with one arc-aware candidate on profile/pocket fixtures; record failure modes, error, determinism, time, memory and licence; adopt only behind opt-in or keep `clip`/`i_overlay`; update docs and record every historical proposal's disposition | | documented adoption/no-adoption decision, no unfinished experimental runtime paths, accepted regression report, all CI green | open |

Next: phase 0 — record the starting SHA and PR #55 state, then run the existing focused V-carve, golden, replay, cache and
independence suites without changing any output. Phase 1 is the only recommended immediate V-carve-specific implementation.

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 2026-12-03 | spec | Do not merge the historical `plugin-architecture` branch; the landed strategy/emitter/cache/Document/Note contracts are the single source | The prototype's V-carve does not compute the diagram, clear the floor, or prove clearance; spec §2.1 and §8 |
| 2026-12-03 | spec | Keep the merged medial-axis V-carve and `vcarve` operation; no `vcarve_mat`, competing planner, post interface or emission IR | Avoid duplicate abstractions and unsafe regressions |
| 2026-12-03 | spec | One authoritative geometry per shape: native contour when present, `LoopData.pts` as a derived compatibility/rendering cache otherwise | Prevent two persisted representations drifting; spec R6 |
| 2026-12-03 | spec | Only similarity transforms preserve circular arcs; nonuniform scale/shear flattens within an explicit tolerance | An affine map turns a circle into an ellipse |
| 2026-12-03 | spec | Keep `clip`/`i_overlay` and integer paths for polygon booleans, V-carve Voronoi and current offsets; arc-aware kernel is an evaluation candidate | Measured benefit before adoption; no kernel rewrite for symmetry |
| 2026-12-03 | spec | Typed diagnostics extend the existing `Note` mechanism; no second `Diagnostic`; fatal floor failures stay fatal | One formatter for cards and CLI; spec R5 |

## Where the code lives

The paths below are the current or suggested locations named in the spec; phase 0 confirms them against the merged code.

| Path | What |
|---|---|
| `src/toolpath/strategy/vcarve.rs`, `src/toolpath/strategy/vcarve/medial.rs` | merged medial-axis V-carve and the proposed private seam (phase 2) |
| `src/toolpath/strategy/mod.rs` | `Strategy` registry and descriptors (phase 3) |
| `src/toolpath/oppath.rs` | `OpPath`, `PathBuilder` and the proposed compact arc variant (phase 7) |
| `src/toolpath/cache.rs` | `prepare`/`plan` cache, `op_key` dependencies and cancellation (phase 4) |
| `src/program.rs` | `Program::Event::Arc` already exists; native arc lowering target (phase 7) |
| `src/dxf.rs`, `src/svg.rs` | curve-aware import pilots (phase 6) |
| `src/geometry/contour.rs`, `src/geometry/flatten.rs` (suggested) | validated curve types and bounded flattening (phase 5) |
| `tests/vcarve_flat.rs`, `tests/vcarve_limits.rs`, `tests/vcarve_geometry.rs` (suggested) | analytical and integration suites (phase 1) |
| `tests/curve_geometry.rs` (suggested) | analytic area/length/sagitta and flattening tests (phase 5) |
