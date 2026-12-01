# Devlog: three-step workflow and linked parts

The sprint that reorganises PutiaCNC into a loosely coupled three-step workflow (`Design` → `Operations` → `Export`) with the step
switcher centred in the window header bar, and adds first-class linked Parts (`PartDef` + `PartInstance`) plus Mirror-copy so
duplicating or mirroring a design carries its operations, tabs and start points along and keeps geometry in sync until made unique.

**Status: proposed (1 Dec 2026), not started.** Sequenced **after** [toolpath-pipeline](../toolpath-pipeline/README.md) and
[app-architecture](../app-architecture/README.md), building on cached cancellable generation and the split `App`.

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| 0: three-step shell | `src/workflow.rs`; `Design \| Operations \| Export` switcher in `csd::header` (OrcaSlicer-style step action at right, VS Code-style Command Center and layout toggles); `Ctrl+1/2/3`; remove `viewtabs`; step-scoped panels; `workspace.rs` and `scenes.rs` updates | | `layout_tests` green across all 3 steps/languages/units; goldens unchanged; screenshots | open |
| 1: stage ergonomics | Paused generation in `Design` (auto-start on `Operations`/`Export`); pick-safe `Operations` canvas + Arrange toggle + jump to `Design`; Machine/Stock chip & Clamps in `Operations`; consolidated `Export` tab | | paused-gen and pick-safe tests; goldens unchanged; walkthrough & screenshots | open |
| 2: mirror-copy | `shapes::mirror_copy_selection` for plain shapes; symmetric `LoopData.start` mirroring; Modify/context/`Ctrl+K` actions | | unit & simulation tests; existing goldens unchanged | open |
| 3: core parts | `PartDef`, `PartInstance` (incl. `skip`), `PartTabPt`, `src/parts.rs` (transform, winding, tabs, start points, expand, `inlay_conflicts`), `SelItem`, integration with `toolpath`, `stale`, `deps`, `objects`, `changes`, CLI | | unit, simulation & `verify`/`crosscheck` tests on rotated/mirrored parts; existing goldens byte-identical | open |
| 4: design part UX | Make Part (`Ctrl+Shift+P`), Convert import to Part, Duplicate/Mirror-copy/Array/Nest instances, Objects & Parts list with Skip cutting toggle, Make unique, Break into shapes, in-place Part edit mode | | GUI walkthrough & fuzz tests; screenshots | open |
| 5: operations part UX | Cross-instance feature picking & highlight, attach/detach ops, shared tabs & start-point dragging across mirrored/rotated instances, hover links, dependency delete warnings | | end-to-end GUI & simulation test; screenshots | open |
| 6: polish | Narrow-window header (menus fold into `☰` below ~760 px, one row down to `680 px`, Italian), Quick Tour, Command Palette, `shortcuts.rs`, Italian translations, full `shot-sweep.py` / `audit` / `fuzz` | | CI & `shot-sweep.py` clean; zero missing translations/tips | open |

Next: finish [toolpath-pipeline](../toolpath-pipeline/README.md) and [app-architecture](../app-architecture/README.md), then start phase 0
(no open questions are left in [`spec.md`](spec.md)).

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 1 Dec 2026 | decided (maintainer) | Sequence after `toolpath-pipeline` and `app-architecture` | Avoids colliding with the `App` split and builds on cached cancellable generation |
| 1 Dec 2026 | decided (maintainer) | Centred `Design \| Operations \| Export` switcher in `csd::header`; remove `viewtabs`; compact project name beside menus; `Notes` tab in `Export` | Reclaims vertical height and makes the 3-step flow the top-level navigation |
| 1 Dec 2026 | decided (maintainer) | One panel in `Design` (left) and `Export` (right); two panels in `Operations` (left: Clamps/Objects/Layers + Machine/Stock chip; right: Operations) with optional `2D + 3D` split | Gives full room to draw and simulate while keeping shape/clamp picking beside operations |
| 1 Dec 2026 | decided (maintainer) | Pause toolpath generation in `Design`; auto-start on entering `Operations`/`Export` (or exporting) | Quiet, stutter-free sketching; fast catch-up via the pipeline cache |
| 1 Dec 2026 | decided (maintainer) | Pick-safe canvas in `Operations` (Arrange / menu / keys for moving whole instances; drawing tools jump to `Design` keeping selection) | Prevents accidental geometry shifts while assigning operations, tabs and start points |
| 1 Dec 2026 | decided (maintainer) | Flat `PartDef` + `PartInstance` (local coords), in-place Part edit mode, cross-instance feature selection in `Operations`, *Make unique* to detach; SVG/DXF stay plain groups with one-click *Convert to Part* | Clean transform/mirror/tab math, untouched strategies/posts, and opt-in without breaking existing workflows |
| 1 Dec 2026 | decided (maintainer) | Inlay/plug on a Part with more than one non-skipped instance is refused with a warning; *Break into shapes* first | Inlay pairs are tied to one placement; keeping them per instance is not worth the complexity |
| 1 Dec 2026 | decided (maintainer) | `PartInstance.hide` stays visual only; a separate `skip` toggle (like LightBurn's layer Output) leaves an instance out of the cut | Hiding to declutter must never silently change the G-code |
| 1 Dec 2026 | decided (maintainer) | Header after OrcaSlicer (centred stages, step action button) and VS Code (menus left, Command Center, layout toggles); the app keeps its own header on macOS (native title bar plan in `TODO.md` dropped) | One consistent header on every platform that carries the step switcher |
| 1 Dec 2026 | decided (maintainer) | Implement the suggested shortcuts (`Ctrl+1/2/3` for steps, `Ctrl+Shift+P` Make Part) | Fast step switching like slicers; matches the Command Palette |

## Where the code lives

Filled in as phases land; the target module layout is in [`spec.md`](spec.md#core--gui-module-map).

## Open problems carried forward

None yet.
