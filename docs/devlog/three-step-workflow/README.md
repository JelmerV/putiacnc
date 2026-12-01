# Devlog: three-step workflow, linked parts and the document underneath

The sprint that reorganises PutiaCNC into a loosely coupled three-step workflow (`Design` → `Operations` → `Export`), with the step
switcher centred in the window header bar, and adds linked Parts (`PartDef` + `PartInstance`) and Mirror-copy. Duplicating, arraying or
mirroring a design then carries its operations, tabs and start points along, and keeps the geometry in step until made unique.

Both need a sounder document first, so the sprint starts underneath. Shapes get stable ids. The `Document` moves into the core, and
`Document::edit` becomes the only way to change a project, so every edit is undoable and nothing falls out of history. Today a live
array's spacing and a new layer already do (checked on main at 727e51f).

Further on, one action list feeds the menus, palette, shortcuts and step action, and operation cards are drawn from a settings table
in the core. Live grid arrays (#19) and Parts share one expansion stage. Operations by layer, the LightBurn way, is an optional last
phase.

**Status: proposed (1 Dec 2026), not started.** The first draft (76270d6) was reviewed against main the same day and revised: see the
spec's "Review of the first draft". The rows marked *proposed* below are to be confirmed by the maintainer. Prerequisites:
- [app-architecture](../app-architecture/README.md) phases 0–5;
- [toolpath-pipeline](../toolpath-pipeline/README.md) phases 0–4;
- the fixes in the spec's "Before the sprint".

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| 0: guards | The every-field undo test, the reader dependency test, a live-array golden case | | only new tests and goldens | open |
| 1: shape ids | `LoopData.id`, the `sid` counter, `TabPt.s`; selection, `changes`, live arrays and tabs by id | | goldens unchanged; round trip; ids unique under fuzz | open |
| 2: document in the core | `src/document.rs`: `edit` as the only writer, gestures, `Changed`; history by exhaustive destructuring; the end-of-frame guard | | goldens and sample JSON unchanged; every-field undo test; guard green | open |
| 3: three-step shell | `src/workflow.rs`; `Design \| Operations \| Export` in `csd::header` (OrcaSlicer-style step action, VS Code-style Command Center and layout toggles); `Ctrl+1/2/3`; `viewtabs` removed; step-scoped panels; the action list; `workspace.rs`, `scenes.rs` | | `layout_tests` in all three steps, languages and units; clash test; goldens unchanged; screenshots | open |
| 4: stage ergonomics | Paused generation in `Design`; `checks::drawing`; badges and card notes from typed notes; pick-safe `Operations` canvas, Arrange, jump to `Design`; Machine/Stock chip and Clamps in `Operations`; the consolidated `Export` tab | | paused-generation and pick-safe tests; goldens unchanged; walkthrough and screenshots | open |
| 5: cards from the core | `src/opkind.rs`: kinds and their settings; operation cards drawn from it; defaults in the core | | no `kind == "` in `gui/src/panels/`; same settings per kind; goldens unchanged | open |
| 6: mirror-copy | Start point kept by `shapes::mirror_x` / `mirror_y` (Mirror, live arrays, later instances); `mirror_copy_selection` | | unit and simulation tests; `opt-mirror-start`; each changed golden explained | open |
| 7: core parts | `PartDef`, `PartInstance` (`mirror`, `skip`), `PartTabPt`, `src/parts.rs`, `src/expand.rs` (live arrays and instances, provenance), `SelItem`; generation, checks, pieces, setup sheet and CLI on it | | unit, simulation, `verify`/`crosscheck` tests on turned and mirrored Parts; existing goldens byte-identical | open |
| 8: design part UX | Make Part (`Ctrl+Shift+P`), Convert to Part, Duplicate/Mirror-copy/Array/Nest of instances, `Objects & Parts` with Skip cutting, Make unique, Break into shapes, in-place Part edit mode | | walkthrough and fuzz with Parts; screenshots | open |
| 9: operations part UX | Cross-instance picking and highlight, attach and detach, shared tabs and start points on turned and mirrored instances, hover links, delete warnings | | end-to-end GUI and simulation test; screenshots | open |
| 10: polish | Narrow header (`☰` below about 760 px, one row down to 680 px, Italian), the tour, palette and shortcuts from the action list, Italian translations, full sweep, `audit`, `fuzz` | | CI and `shot-sweep.py` clean; no missing translations or tips | open |
| 11: operations by layer (optional) | `OpParams.layers`: an operation also cuts everything on its layers; the Layers list and card row in `Operations` | | `opt-layer-op`; no existing golden changed | open (may move to the next sprint) |

Next:
1. The maintainer confirms the *proposed* rows and answers the spec's four open questions.
2. The fixes in the spec's "Before the sprint" land on main.
3. After the prerequisites, phase 0.

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 1 Dec 2026 | decided (maintainer) | Sequence after `toolpath-pipeline` and `app-architecture` | Avoids colliding with the `App` split and builds on cached cancellable generation. Made exact by the review (below) |
| 1 Dec 2026 | decided (maintainer) | Centred `Design \| Operations \| Export` switcher in `csd::header`; remove `viewtabs`; compact project name beside menus; `Notes` tab in `Export` | Reclaims vertical height and makes the three steps the top-level navigation |
| 1 Dec 2026 | decided (maintainer) | One panel in `Design` (left) and `Export` (right); two panels in `Operations` (left: Clamps/Objects/Layers and Machine/Stock chip; right: Operations) with an optional `2D + 3D` split | Full room to draw and to simulate, with shape and clamp picking beside the operations |
| 1 Dec 2026 | decided (maintainer) | Pause toolpath generation in `Design`; start it on entering `Operations`/`Export` (or exporting) | Quiet sketching; quick catch-up through the pipeline cache |
| 1 Dec 2026 | decided (maintainer) | Pick-safe canvas in `Operations` (Arrange, menu or keys move whole instances; drawing tools jump to `Design` keeping the selection) | No accidental geometry shifts while assigning operations, tabs and start points |
| 1 Dec 2026 | decided (maintainer) | Flat `PartDef` + `PartInstance` (local coordinates), in-place Part edit mode, cross-instance feature selection in `Operations`, *Make unique* to detach; SVG/DXF stay plain groups with one-click *Convert to Part* | Clean transform, mirror and tab math, untouched strategies and posts, opt-in |
| 1 Dec 2026 | decided (maintainer) | Inlay/plug on a Part with more than one non-skipped instance is refused with a warning; *Break into shapes* first | Inlay pairs are tied to one placement |
| 1 Dec 2026 | decided (maintainer) | `PartInstance.hide` stays visual only; a separate `skip` toggle (like LightBurn's layer Output) leaves an instance out of the cut | Hiding to declutter must never change the G-code |
| 1 Dec 2026 | decided (maintainer) | Header after OrcaSlicer (centred stages, step action button) and VS Code (menus left, Command Center, layout toggles); the app keeps its own header on macOS (the native title bar plan in `TODO.md` dropped) | One header on every platform that carries the step switcher |
| 1 Dec 2026 | decided (maintainer) | `Ctrl+1/2/3` for the steps, `Ctrl+Shift+P` for Make Part | Fast step switching like slicers |
| 1 Dec 2026 | proposed (review of the draft) | One sprint in three parts: the document underneath (0–2), three steps (3–5), mirror-copy and Parts (6–10); operations by layer optional (11) | Parts and the steps both need ids and one writer |
| 1 Dec 2026 | proposed (review of the draft) | Prerequisites are app-architecture 0–5 and pipeline 0–4; pipeline 5–6 move after this sprint's phase 5 | Nothing here needs corner relief, bore or the lints; their controls become rows of the settings table |
| 1 Dec 2026 | proposed (review of the draft) | Stable shape ids; selection, tab anchors, Parts and provenance by id | *Make Part* moves shapes between lists, which shifts every index the draft relied on |
| 1 Dec 2026 | proposed (review of the draft) | `Document` in the core; `Document::edit` the only writer; history split by one exhaustive destructuring, no fields moved | Undo already loses live-array and layer edits; *Make Part* would leave doubled shapes on undo; about 1,050 `.loops` uses make a field move too costly |
| 1 Dec 2026 | proposed (review of the draft) | Start points measured again after a mirror, in `shapes::mirror_x` / `mirror_y`; one `mirror` flag on instances | The draft's `1 − s` misses the closing edge; two flags encode one placement twice |
| 1 Dec 2026 | proposed (review of the draft) | One expansion stage for live arrays and Parts, with provenance; a live grid of an instance stays live | Two instancing mechanisms must not drift |
| 1 Dec 2026 | proposed (review of the draft) | `checks::drawing` without a toolpath; one action list; operation cards from a settings table in the core | Paused generation would hide drawing warnings; actions have up to five triggers; the cards hold 46 kind tests |

## Where the code lives

Filled in as phases land; the target module layout is in [`spec.md`](spec.md#core--gui-module-map).

## Open problems carried forward

None yet. The spec's "Open questions" lists four points for the maintainer.
