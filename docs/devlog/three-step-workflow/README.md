# Devlog: three-step workflow, linked parts and the document underneath

The sprint that reorganises PutiaCNC into a loosely coupled three-step workflow (`Design` → `Operations` → `Export`), with the step
switcher centred in the window header bar and project-wide Undo/Redo beside the menus, and adds linked Parts
(`PartDef` + `PartInstance`) and Mirror-copy. Duplicating, arraying or mirroring a design then carries its operations, tabs and
start points along, and keeps the geometry in step until made unique.

Both need a sounder document first, so the sprint starts underneath. Shapes get stable ids. `Document` moves into the core with no
`&mut ProjectData` accessor and no unrestricted mutation closure: every user edit goes through `Document::edit` / `edit_continuous`
(with narrow non-closure methods for view state, automatic tool/machine library syncs `sync_tools`/`sync_machine`, and scratch
previews), so every edit is undoable (and compound edits stay atomic under both undo scopes) and nothing falls out of history.

Further on, one action list (`gui/src/app/actions.rs`) feeds the menus, palette, shortcuts, topbar Undo/Redo and step action, and
operation cards ask a settings table in the core. Live grid arrays (#19) and Parts share one expansion core (`expand::for_cutting`
for manufacturing and `expand::for_display` for 2D display/picking). Operations by layer, the LightBurn way, is an optional last
phase.

**Status: phases 0–5 done and on `main` (phases 0–1: #50; phase 2: #55; phases 3–4: #59, which replaced the stacked #57 and #58; phase 5: #60); phases 6 (#63), 7 (#64), 8 (#65), 9 (#72), 10 and 11 (stacked on them) done, in review. The sprint is complete.** Every decision is taken; the spec has no open questions. Its "Phases in detail"
section is each phase session's work list.

Prerequisites (all landed on `app-architecture` @ `d3f08bd`):
- [app-architecture](../app-architecture/README.md) phases 0–6 (**done**);
- [toolpath-pipeline](../toolpath-pipeline/README.md) phases 0–5 (**done**; phase 6 Bore lands after this sprint's phase 5);
- "Before the sprint": items 1–4 **done** in [phase 0](phase-0-guards.md).

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| 0: guards | Align `history.rs` placement (`relief`/`backdrop` → Drawing, `act`/`hidden_ops` → View) + atomic `Kind::Both` undo/redo + `tests/history_fields.rs`; mirror start points + `opt-mirror-start`; `live-array` golden; `--release` perf baseline | | only history fix, mirror fix, new tests and new goldens; existing goldens byte-identical | done ([log](phase-0-guards.md)) |
| 1: shape ids | `LoopData.id`, `sid`, `TabPt.s`, `src/ids.rs` (reserved-id validation), ID-invariant manual-tab `cache::op_key`, provenance expanded ids; selection, `changes`, live arrays and tabs by id; older projects' position-anchored tabs dropped with a note | | existing goldens byte-identical (incl. `opt-manual-tabs`); cache-reuse & reserved-id tests; round trip; ids unique under fuzz; `--release` perf within `max(5%, 1.0 ms)` | done ([log](phase-1-shape-ids.md)) |
| 2: document in the core | `src/document.rs`: `edit` / `edit_continuous` (per-frame fingerprints + net-zero resolution), `undo`/`redo` ref repair, `Changed { drawing, rest }`, view mutators, narrow `sync_tools`/`sync_machine`, `take_scratch`/`restore_scratch`; `gui/src/app/doc_memos.rs`; history by drawing, rest and view; widgets commit copies | [#55](https://github.com/JelmerV/putiacnc/pull/55) | goldens and sample JSON unchanged; every-field, atomic-undo, net-zero-drag & ref-repair tests through `Document`; no `&mut` accessor or closure escape hatch; `--release` perf gate; `preview` and `app_lint` green | done ([log](phase-2-document.md)) |
| 3: three-step shell | `src/workflow.rs`; `Design \| Operations \| Export` + topbar Undo/Redo in `csd::header` (OrcaSlicer-style step action, VS Code-style Command Center and layout toggles); `Ctrl+1/2/3`; `viewtabs` removed; step-scoped panels; `gui/src/app/actions.rs`; `workspace.rs`, `prefs.rs`, `scenes.rs`, step-aware `shot-sweep.py` | [#59](https://github.com/JelmerV/putiacnc/pull/59) (was #57) | done ([log](phase-3-shell.md)) |
| 4: stage ergonomics | Paused generation in `Design`; typed `Output.notes`; `checks::drawing` (including `StockExceedsMachine`); badges and card notes; pick-safe canvas, Arrange; Machine/Stock chip and Clamps in `Operations`; the `Export` tab | [#59](https://github.com/JelmerV/putiacnc/pull/59) (was #58) | done ([log](phase-4-stages.md)) |
| 5: cards ask the core | `OpKind`; `src/opkind.rs` settings table (including `Setting::Corners`); the card asks it; defaults in the core | [#60](https://github.com/JelmerV/putiacnc/pull/60) | the shown-rows fixture; no `kind == ` in `gui/src/panels/`; goldens unchanged | done ([log](phase-5-cards.md)) |
| 6: mirror-copy | `shapes::mirror_copy_selection`, placed beside the original; menu, right-click and palette actions | [#63](https://github.com/JelmerV/putiacnc/pull/63) | unit and simulation tests; goldens unchanged | done ([log](phase-6-mirror-copy.md)) |
| 7: core parts | `PartDef`, `PartInstance` (`mirror`, `skip`), `PartTabPt` (auto-vs-manual rules), `src/parts.rs`, `src/expand.rs` (`for_cutting` + `for_display` sharing transform core, provenance expanded ids, idempotent), `SelItem`, `inlay_conflicts` + 1-instance inlay rules | [#64](https://github.com/JelmerV/putiacnc/pull/64) | unit, cache-reuse, atomic-undo, cut-vs-display, simulation, `verify`, `crosscheck` and `independence` tests; existing goldens byte-identical; new `parts` case | done ([log](phase-7-parts.md)) |
| 8: design part UX | Make Part (`Ctrl+Shift+P`), Convert to Part, Duplicate/Mirror-copy/Array/Nest of instances, `Objects & Parts` with Skip cutting, Make unique, Break into shapes, in-place Part edit mode | [#65](https://github.com/JelmerV/putiacnc/pull/65) | walkthrough and fuzz with Parts; `scenes_matches_testing_docs`; screenshots | done ([log](phase-8-design-parts.md)) |
| 9: operations part UX | Cross-instance picking and highlight, attach and detach, shared tabs and start points on turned and mirrored instances, hover links, delete warnings | | [#72](https://github.com/JelmerV/putiacnc/pull/72) | end-to-end GUI and simulation test; screenshots | done ([log](phase-9-operations-parts.md)) |
| 10: polish | Narrow header (`☰` below about 760 px, one row down to 680 px, Italian), the tour, palette and shortcuts complete, Italian translations, full sweep, `audit`, `fuzz`, `ARCHITECTURE.md` | | CI and `shot-sweep.py` clean; no missing translations or tips | done ([log](phase-10-polish.md)) |
| 11: operations by layer (optional) | `OpParams.layers`: an operation also cuts everything on its layers; the Layers list and card row in `Operations` | | `opt-layer-op`; no existing golden changed | done ([log](phase-11-layer-ops.md)) |

Next: nothing in this sprint; the open problems are in the phase logs.

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 1 Dec 2026 | decided (maintainer) | Sequence after `toolpath-pipeline` and `app-architecture` | Avoids colliding with the `App` split and builds on cached cancellable generation. Both prerequisites now landed |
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
| 1 Dec 2026 | decided (maintainer, second round) | Relief and backdrop count as drawing for the floating palette's undo | They are moved on the canvas like shapes |
| 1 Dec 2026 | decided (maintainer, second round) | One sprint in three parts: stable shape ids; `Document` in the core as the only writer; history by drawing, rest and view; start points measured again after a mirror; one `mirror` flag; one expansion stage; `checks::drawing`; one action list; cards asking a settings table | Undo already loses edits; Parts move shapes between lists; live arrays and Parts must not drift; the cards hold kind tests |
| 2 Dec 2026 | decided (maintainer, third round) | Drawing-scope Undo/Redo stays in the floating palette (Design); project-wide Undo/Redo (`Scope::All`) sits in the topbar (`csd::header`) beside the menus; bottom toolbar has no Undo/Redo | One-click Undo/Redo in every step without re-adding `&mut App` to `bottom.rs` |
| 2 Dec 2026 | decided (maintainer, third round) | Keep 1-instance Part inlay support with explicit placement/rebuild rules (`add_inlay` and `put_plug_on_piece` read pocket geometry via `expand::for_cutting` and place/rebuild the top-level plug in `ProjectData.loops`) | Matches plain top-level inlay behaviour (free placement on stock or `PlugPiece`); adding a 2nd non-skipped instance triggers `inlay_conflicts` |
| 2 Dec 2026 | decided (maintainer, third round) | Samples (`load_sample`) open in `Step::Export` on the `Notes` tab; `show_in_3d` stays in `Export` or split `Operations`, else switches to `Export` | Shows the 3D result beside the notes explaining the sample |
| 2 Dec 2026 | decided (maintainer, third round) | Readiness-audit sync against `d3f08bd`: narrow `Document` view/sync/scratch methods and drop `Changed.ops`; `gui/src/app/doc_memos.rs` and `gui/src/app/actions.rs`; `Setting::Corners` in phase 5; `PartTabPt` auto-vs-manual and `expand` idempotency rules | Resolves gaps against landed `app-architecture` 0–6 and `toolpath-pipeline` 0–5 |
| 2 Dec 2026 | decided (PR #27 follow-up) | Preserve atomic `Kind::Both` undo/redo under both scopes (no splitting in `History::step`); replace `sync_untracked` with narrow `sync_tools`/`sync_machine` (user-initiated machine/library choices go through `Document::edit`); separate continuous edit snapshot, zero-alloc per-frame fingerprints (`Changed`/`edit_ver`), and net-zero resolution on `end_continuous()`; split `expand::for_cutting` vs `expand::for_display` over one shared transform core; normalize manual tabs per shape in `cache::op_key` + provenance-derived expanded ids; validate reserved ids (`0`, `≥ EXPANDED_ID`), repair refs on `undo`/`redo`, account for programmatic `opt-manual-tabs` golden (`tests/golden.rs`), specify authorized golden additions and 3-run `--release` perf gates | Closes all six remaining specification gaps before implementation begins |

## Where the code lives

Filled in as phases land; the target module layout is in [`spec.md`](spec.md#core--gui-module-map).

## Open problems carried forward

- Phase 5: the card keeps two phase 4 quirks, now one line each in `src/opkind.rs`: the V-carve floor's own stock is hidden while
  *Advanced options* is folded even when set, and the *Advanced options* count includes trochoidal on kinds that hide it
  ([log](phase-5-cards.md#open-problems-carried-forward)).
