# R1 — Structural modernization — Design Specification

2026-12-07 · proposed · baseline `0cf87c4de446164f61d2f6f02dd9469cc87f752c` · see the [program specification](../rust-modernization/spec.md) for shared contracts, dependency gates and execution rules.

## Summary

Make the biggest implementation hotspots navigable and independently testable without changing UI or CAM behavior. Preserve existing `App`, `Document`, action registry, `opkind` settings, Jobs, `CanvasState` and mesh cache. Do not introduce the command/journal model (R3), typed operation payloads (R2), or new CAM algorithms (R4). Move first, improve boundaries second, remove compatibility shims last.

## R1.0 — Contract freeze and characterization

Record current file/function sizes, public interfaces, dependencies and hot paths. Capture operation-card layouts for all registered kinds including disabled/advanced settings, machine/stock/import states, multiple languages and themes. Record GUI input sequences for drag, shift constrain, alt/ctrl bypass, selection, node edit, tabs, draw tools, Parts/arrays, focus and undo. Use existing `canvas::snap_tests`, `walkthrough`, GUI fuzz and screenshot harness. Add missing characterization tests before extraction, including exact undo count and cache invalidation. Define shared interfaces with the R2/R3 leads. Avoid full-project clones just to satisfy the borrow checker.

## R1.1 — Project panel (GUI lane A)

Owner: `gui/src/panels/project.rs` and new private child modules; coordinate existing `panels/stock.rs`, `flutecard.rs`, etc. At baseline `project_panel` spans ~1,550 lines. Split by responsibility: outer panel orchestration, imports/placement, operation list/timing/notes, common controls, per-kind or shared operation cards. Proposed module paths are `panels/project/{mod,imports,placement,operations,cards/*}.rs`, adjusted to avoid duplicating existing helpers. Keep exactly one settings table (`opkind`) for visibility/defaults/disabled reasons. Reuse field builders and existing translation keys/egui IDs. Card rendering returns explicit changes or edits a scoped copy via existing Document API; don't introduce a parallel command system or bypass undo. Move one card group at a time; compare disabled reasons, defaults, custom feeds, tool selection and UI screenshots. Preserve localized layout, focus/scroll and state when selection changes. Reduce root orchestrator toward <150 lines if natural; explain remaining complexity, do not optimize for line counts. Gate: all registered kinds covered, old card tests preserved, headless GUI and screenshots pass.

## R1.2 — Canvas (GUI lane B)

Owner: `gui/src/canvas/mod.rs` and existing `snap`, `draw`, `handles`, `nodes`, `tabs` etc. Independent of lane A except shared GUI state interfaces; no concurrent `App` mutation schema changes. `canvas()` currently mixes input, interaction, transforms, selection and paint. Extract frame phases preserving original ordering: collect input (existing `FrameInput`/`Keys`), calculate view/policy, resolve active interaction, apply existing document edits, prepare render state, paint overlays/meshes. Separate render-only functions from mutating interaction logic. One snap/constraint policy for placement/drag tools; if current behavior is inconsistent, characterize it and file separate UX bug fix rather than silently change it in this refactor. Respect current modifiers on press/drag/release, overlap cycling, focus, operation pick-safe policy, part editing, view fit, toolpath mesh cache and palette. Do not change floating-point transforms or cache keys while moving code. Tests must cover multiple-frame interactions, modifiers released before mouse-up, cancel and selection, screenshot sweeps. Gate: behavior and frame-time baseline within budget, no changed undo or redraw semantics.

## R1.3 — Core module boundaries (core lane C)

Owner: `src/shapes.rs`, independent portions of `src/machines.rs` and other large files only after conflict audit. Split shape construction, transforms, hit-testing/queries, editing and operation/ID bookkeeping into private modules using existing public facade/reexports until callers migrate. Respect `shapes`/`parts`/`arrays`/`expand` semantics and avoid duplicate geometry representations. For machine store separate persistence, import/export, validation and domain queries; do not move sandbox or post policy across owner boundary. Move inline tests with their subjects. Audit broad imports, reduce public visibility where no consumers require it, use explicit interfaces. No numerical changes, new geometry library, model field renames, post refactor or verifier sharing. Other hotspots (`gui/src/text.rs`, `objlist.rs`, `view3d.rs`, `widgets.rs`) are follow-on slices if evidence shows the same problem; no blanket mandate to split every large file. Gate: targeted core tests, golden output and independent verification intact; source links/docs updated.

## R1.4 — Shared helper audit (serialized small slices)

Inventory duplicates before extracting. Example: GUI stock origin math appears in `canvas/mod.rs` and `panels/project.rs`; core emitter owns `zero_offsets`. Confirm coordinate frames and signs are identical before consolidating, and test all supported XY/Z modes and units. Do not share independent verifier math with generator. Investigate geometry queries, tool selection, unit conversion and edit interactions; extract only semantically identical logic. Maintain boundary visibility and avoid generic utility dumping grounds. If helper ownership overlaps R2/R4, leave a tracked item for that sprint.

## Verification and roadmap

| Phase | Gate | Parallelism |
|---|---|---|
| 0 | Characterization tests + screenshots and dependency map | before extraction |
| 1 | Card tests, layout/focus/undo equivalence | A |
| 2 | Input sequence tests, screenshots, cache/perf checks | B |
| 3 | Core tests, stable facade, goldens | C |
| 4 | Shared helper equivalence tests; no verifier dependency | after owner contract review |
| 5 | Full program gate, no unexplained changes, architecture docs updated | integration |

Each lane may contain several small commits/PRs. The lead integrates on one tested SHA, retains facade compatibility only until callers are updated and reports before/after function complexity with examples. Do not assert improvement solely from moving lines. Run `cargo test --locked -p putiacnc-gui` with focused filters while working; use `scripts/shot.sh`/`shot-sweep.py` and inspect actual captures. If screenshot differences are incidental to environment, explain and reproduce on comparable config; don't silently approve. Existing screenshot and docs links tests must pass.
