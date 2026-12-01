# Devlog: three-step workflow, linked parts and the document underneath

The sprint that reorganises PutiaCNC into a loosely coupled three-step workflow (`Design` → `Operations` → `Export`), with the step
switcher centred in the window header bar, and adds linked Parts (`PartDef` + `PartInstance`) and Mirror-copy. Duplicating, arraying or
mirroring a design then carries its operations, tabs and start points along, and keeps the geometry in step until made unique.

Both need a sounder document first, so the sprint starts underneath. Shapes get stable ids. The `Document` moves into the core, and
`Document::edit` becomes the only way to change a project, so every edit is undoable and nothing falls out of history. Today a live
array's spacing and a new layer already do (checked on main at 727e51f).

Further on, one action list feeds the menus, palette, shortcuts and step action, and operation cards ask a settings table in the core.
Live grid arrays (#19) and Parts share one expansion stage. Operations by layer, the LightBurn way, is an optional last phase.

**Status: ready to implement (1 Dec 2026), not started.** Every decision is taken; the spec has no open questions. Its "Phases in
detail" section is each phase session's work list.

Prerequisites:
- [app-architecture](../app-architecture/README.md) phases 0–5;
- [toolpath-pipeline](../toolpath-pipeline/README.md) phases 0–4;
- the fixes in the spec's "Before the sprint", which phase 0 checks and finishes.

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| 0: guards | "Before the sprint" checked and finished; the every-field undo test, the reader dependency test, the `live-array` golden case, the perf baseline | | only new tests and goldens | open |
| 1: shape ids | `LoopData.id`, the `sid` counter, `TabPt.s`, `src/ids.rs`; selection, `changes`, live arrays and tabs by id; older projects' position-anchored tabs dropped with a note | | goldens unchanged; round trip; ids unique under fuzz; perf within 5 % | open |
| 2: document in the core | `src/document.rs`: `edit` as the only writer, continuous steps, `Changed`; history by drawing, rest and view; widgets commit copies | | goldens and sample JSON unchanged; every-field undo test through `Document`; no `&mut` accessor | open |
| 3: three-step shell | `src/workflow.rs`; `Design \| Operations \| Export` in `csd::header` (OrcaSlicer-style step action, VS Code-style Command Center and layout toggles); `Ctrl+1/2/3`; `viewtabs` removed; step-scoped panels; `gui/src/actions.rs`; `workspace.rs`, `scenes.rs` | | `layout_tests` in all three steps, languages and units; clash test; goldens unchanged; screenshots | open |
| 4: stage ergonomics | Paused generation in `Design`; typed notes if the pipeline has not; `checks::drawing`; badges and card notes; pick-safe canvas, Arrange; Machine/Stock chip and Clamps in `Operations`; the `Export` tab | | paused-generation and pick-safe tests; `.notes.txt` unchanged; walkthrough and screenshots | open |
| 5: cards ask the core | `OpKind`; `src/opkind.rs` settings table; the card asks it; defaults in the core | | the shown-rows fixture; no `kind == ` in `gui/src/panels/`; goldens unchanged | open |
| 6: mirror-copy | `shapes::mirror_copy_selection`, placed beside the original; menu, right-click and palette actions | | unit and simulation tests; goldens unchanged | open |
| 7: core parts | `PartDef`, `PartInstance` (`mirror`, `skip`), `PartTabPt`, `src/parts.rs`, `src/expand.rs` (live arrays and instances, provenance), `SelItem`, `inlay_conflicts` (Parts and live arrays) | | unit, simulation, `verify`/`crosscheck` tests; existing goldens byte-identical; new `parts` case | open |
| 8: design part UX | Make Part (`Ctrl+Shift+P`), Convert to Part, Duplicate/Mirror-copy/Array/Nest of instances, `Objects & Parts` with Skip cutting, Make unique, Break into shapes, in-place Part edit mode | | walkthrough and fuzz with Parts; screenshots | open |
| 9: operations part UX | Cross-instance picking and highlight, attach and detach, shared tabs and start points on turned and mirrored instances, hover links, delete warnings | | end-to-end GUI and simulation test; screenshots | open |
| 10: polish | Narrow header (`☰` below about 760 px, one row down to 680 px, Italian), the tour, palette and shortcuts complete, Italian translations, full sweep, `audit`, `fuzz`, `ARCHITECTURE.md` | | CI and `shot-sweep.py` clean; no missing translations or tips | open |
| 11: operations by layer (optional) | `OpParams.layers`: an operation also cuts everything on its layers; the Layers list and card row in `Operations` | | `opt-layer-op`; no existing golden changed | open (may move to the next sprint) |

Next: land "Before the sprint" on main; after the prerequisites, phase 0.

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 1 Dec 2026 | decided (maintainer) | Sequence after `toolpath-pipeline` and `app-architecture` | Avoids colliding with the `App` split and builds on cached cancellable generation. Made exact in the second round (below) |
| 1 Dec 2026 | decided (maintainer) | Centred `Design \| Operations \| Export` switcher in `csd::header`; remove `viewtabs`; compact project name beside menus; `Notes` tab in `Export` | Reclaims vertical height and makes the three steps the top-level navigation |
| 1 Dec 2026 | decided (maintainer) | One panel in `Design` (left) and `Export` (right); two panels in `Operations` (left: Clamps/Objects/Layers and Machine/Stock chip; right: Operations) with an optional `2D + 3D` split | Full room to draw and to simulate, with shape and clamp picking beside the operations |
| 1 Dec 2026 | decided (maintainer) | Pause toolpath generation in `Design`; start it on entering `Operations`/`Export` (or exporting) | Quiet sketching; quick catch-up through the pipeline cache |
| 1 Dec 2026 | decided (maintainer) | Pick-safe canvas in `Operations` (Arrange, menu or keys move whole instances; drawing tools jump to `Design` keeping the selection) | No accidental geometry shifts while assigning operations, tabs and start points |
| 1 Dec 2026 | decided (maintainer) | Flat `PartDef` + `PartInstance` (local coordinates), in-place Part edit mode, cross-instance feature selection in `Operations`, *Make unique* to detach; SVG/DXF stay plain groups with one-click *Convert to Part* | Clean transform, mirror and tab math, untouched strategies and posts, opt-in |
| 1 Dec 2026 | decided (maintainer) | Inlay/plug on a Part with more than one non-skipped instance is refused with a warning; *Break into shapes* first | Inlay pairs are tied to one placement |
| 1 Dec 2026 | decided (maintainer) | `PartInstance.hide` stays visual only; a separate `skip` toggle (like LightBurn's layer Output) leaves an instance out of the cut | Hiding to declutter must never change the G-code |
| 1 Dec 2026 | decided (maintainer) | Header after OrcaSlicer (centred stages, step action button) and VS Code (menus left, Command Center, layout toggles); the app keeps its own header on macOS (the native title bar plan in `TODO.md` dropped) | One header on every platform that carries the step switcher |
| 1 Dec 2026 | decided (maintainer) | `Ctrl+1/2/3` for the steps, `Ctrl+Shift+P` for Make Part | Fast step switching like slicers |
| 1 Dec 2026 | decided (maintainer, second round) | Older projects' manual tabs, anchored by position, are not read; the project opens with a note naming the operations whose tabs must be placed again | No legacy reader (`AGENTS.md`), and nothing lost silently |
| 1 Dec 2026 | decided (maintainer, second round) | The "no inlay on a multi-copy Part" rule applies to live arrays too | One rule for every kind of copy; a CHANGELOG line, since main allows it today |
| 1 Dec 2026 | decided (maintainer, second round) | `Ctrl+Shift+P` stays Make Part; `Ctrl+K` stays the command palette | No change to the shortcuts |
| 1 Dec 2026 | decided (maintainer, second round) | Relief and backdrop count as drawing for the toolbar's undo | They are moved on the canvas like shapes |
| 1 Dec 2026 | decided (maintainer, second round) | The spec made ready to implement with the review's proposals: one sprint in three parts; exact prerequisites (pipeline 5–6 after phase 5); stable shape ids; `Document` in the core as the only writer; history by drawing, rest and view with no fields moved; start points measured again after a mirror (fixed on main first); one `mirror` flag; one expansion stage; `checks::drawing`; one action list; cards asking a settings table | Undo already loses edits; Parts move shapes between lists; live arrays and Parts must not drift; the cards hold 46 kind tests |

## Where the code lives

Filled in as phases land; the target module layout is in [`spec.md`](spec.md#core--gui-module-map).

## Open problems carried forward

None yet.
