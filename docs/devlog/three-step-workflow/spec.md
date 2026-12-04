# Three-step workflow, linked parts and the document underneath — Design Specification

1 Dec 2026 · re-checked and updated 2 Dec 2026 against `app-architecture` (`d3f08bd`, with `toolpath-pipeline` phases 0–5 and
`app-architecture` phases 0–6 landed) · ready to implement: every decision taken by the maintainer (1–2 Dec 2026) · sprint folder
`docs/devlog/three-step-workflow/`

<!-- Kept up to date as phases land: a phase that builds something differently says so in an "As built (phase n)" paragraph
     where it applies, and in its own phase file. -->

## Summary

This sprint reshapes PutiaCNC around a **three-step workflow** (`Design` → `Operations` → `Export`), similar in spirit to a 3D slicer,
and adds **linked Parts**. The steps stay loosely coupled, so users can move back and forth without losing work. Both features
need a sounder document underneath first, so the sprint has three parts, in this order:

- **A. The document underneath** (phases 0–2, no change to the G-code). Shapes get stable ids. The project's `Document` (made by
  [app-architecture](../app-architecture/spec.md) phase 5a) moves into the core and becomes the only way to change a project:
  - every user edit goes through `Document::edit` / `edit_continuous`, which records one atomic undo step (including compound
    edits that touch both shapes and operation data under both undo scopes) and says which part changed;
  - view state (`act`, `hidden_ops`), automatic tool/machine library synchronization (`sync_tools`, `sync_machine`), and scratch
    previews use narrowly scoped non-closure methods, with no `&mut ProjectData` accessor or unrestricted mutation closure anywhere;
  - the compiler makes sure no field of the project is forgotten.
- **B. Three steps** (phases 3–5). The step switcher moves into the centre of the window header bar (`csd::header`), with compact
  project-wide Undo/Redo buttons beside the menus, and the old `2D design | 2D + 3D | 3D preview` strip goes. Each step shows only
  the chrome it needs:
  - **Design** hides the right panel and pauses toolpath generation, so drawing is calm and wide (the floating drawing palette keeps
    its drawing-scope Undo/Redo).
  - **Operations** opens both side panels with a pick-safe 2D canvas (plus an optional `2D + 3D` split toggle), Clamps and live
    cached toolpaths.
  - **Export** gives the full 3D simulation beside one right panel (`Export`, `G-code`, `Notes`).

  Menus, shortcuts, the command palette, the topbar Undo/Redo and the step action button share one list of actions. Operation cards
  ask the core which settings each operation kind has.
- **C. Mirror-copy and linked Parts** (phases 6–10).
  - Designs can be turned into Parts (`PartDef` + `PartInstance`), whose shapes carry their operation links, manual tabs and start
    points in local coordinates.
  - Duplicating, arraying or mirror-copying a Part places linked instances whose operations follow. Double-clicking an instance
    edits the Part in place, and every normal and mirrored sibling updates live. *Make unique* detaches one instance.
  - Parts and the live grid arrays already on main go through one expansion stage.
  - Plain shapes gain **Mirror-copy**.

An optional last phase (11) adds **operations by layer**, the LightBurn way: an operation can cut everything on a layer.

**First end-to-end target:**
1. In **Design**, draw a multi-operation part (outer profile, pocket, drill holes) and turn it into a Part.
2. Duplicate and mirror-copy it across the stock.
3. In **Operations**, configure its operations and clamps, checking with the `2D + 3D` split.
4. In **Export**, inspect the simulation and export the G-code.
5. Jump back to **Design**, double-click one instance and resize its pocket, then undo and redo that edit. The step must undo as one.
6. Return to **Operations** or **Export**: every normal and mirrored instance's toolpath has updated together.

**How to use this spec.** "Phases in detail" is the work list of each phase session: what to change, file by file, the tests to add,
the gate, and the traps. The sections before it are the design those lists refer to. Phases land in order, each when its gate passes
(`AGENTS.md`).

## Review of the first draft (1 Dec 2026)

The first draft (76270d6) was written on a base from before #19 merged. Checked against main at 727e51f:

| # | Finding | Evidence | Change in this spec |
|---|---|---|---|
| 1 | **Main already has a second instancing mechanism.** #19 added live grid arrays, and the draft does not know them | `ProjectData.arrays: Vec<GridArray>`, `LoopData.arr`, and `arrays::expand` (a `Cow<ProjectData>`) that `generate_with`, `checks::run`, `pieces::split` and `setupsheet::html` call before anything else; the canvas draws the copies faded (`arrays::copies`). The draft's Array tool makes loose `PartInstance`s | One expansion stage for live arrays and Parts, with one provenance list ("One expansion: live arrays and Parts"). A live grid of an instance stays live |
| 2 | **Undo already loses edits outside the shapes, and Parts would make it worse** | `History::classify` treats an edit as a drawing edit when `loops` or `groups` differ, and as a project edit when `rest_eq` finds a difference. `rest_eq` lists ten fields by hand and has no `layers`, `active_layer`, `arrays`, `backdrop` or `hidden_ops`. A scratch test on 727e51f: changing a live array's spacing leaves **0 undo steps**, and so does adding a layer. *Make Part* moves shapes from `loops` into a `PartDef`, so without manual tabs it would be classified as a drawing edit. Its undo (`restore` with `Kind::Drawing`, from the toolbar and from Ctrl+Z alike) would put the shapes back while the `PartDef` stays: the shapes would be there twice | Phase 2: the `Document` in the core; history splits a project into drawing, rest and view through one exhaustive destructuring, so a new field cannot be missed. A small fix for today's holes lands on main before the sprint |
| 3 | **The draft builds on indices, which every Part edit shifts** | `ShapeRef::Top(usize)`, `SelItem::Loop(usize)`, `SelItem::PartLoop { local_idx }`, `PartTabPt.l: usize`. *Make Part* removes shapes from `loops`, which shifts the index of every later shape: other operations' `TabPt.l`, the selection, live-array originals. `changes.rs` already says "Shapes have no stable id, so they are matched" (by an edit-distance alignment); `tabs_after_delete`, `tabs_copy` and `repair_refs` exist only to keep indices right | Phase 1: stable shape ids. Selection, tab anchors, Parts and provenance refer to ids |
| 4 | **Start points under a mirror: wrong on main, and wrong in the draft** | Closed shapes do not store their closing point (`shapes::ring_mm` adds it), and `shapes::mirror_x` / `mirror_y` reverse the points with a plain `reverse()` and keep `start` as it is. A scratch test on 727e51f: a 10 mm square starting at (5, 0) starts at (5, 10) after `mirror_x` about x = 5, the opposite edge; a mirrored live-array copy does the same. The draft's fix `1 − s` is wrong too. The new first point is the old last one, so the fraction maps to `(1 − e/L − s) mod 1`, where `e` is the closing edge's length and `L` the perimeter. `1 − s` puts that start at (10, 5) | Fixed before/in phase 0 ("Before the sprint", 4): mirror the start *point*, then measure it again on the mirrored shape (`shapes::fraction_at`). Mirror, live-array copies, Mirror-copy and instances all get it |
| 5 | **Two mirror flags for one transform** | `mirror_x` and `mirror_y` together are a rotation by 180°, so one placement has two encodings: cache keys, the change labels and equality would differ for the same result | `PartInstance.mirror: bool` (a left-to-right flip before the rotation) plus `rot_deg`; mirroring top to bottom is `mirror` toggled and `rot_deg = 180° − rot_deg` |
| 6 | **The Operations step's cards decide things the core should** | `gui/src/panels/project.rs` has 33 `kind ==`/`!=` tests (46 at 727e51f; kinds are strings) and sets model defaults itself (`p.flat = Some(p.depth / 2.0)`, line 1025), against the core-decides rule | Phase 5: operation kinds as an enum, and their settings as one table in the core that the card asks |
| 7 | **Pausing generation in Design also pauses warnings that have nothing to do with toolpaths** | "Shapes extend beyond the stock", "Stock larger than machine" and "Some shapes have no operation" are notes of `toolpath::generate_cached_with`; in Design they would go stale | Phase 4: `checks::drawing`, findings worked out without a toolpath, shown in Design |
| 8 | **One action, five triggers** | *Make Part*, *Mirror copy* and the steps each get a menu item, a right-click entry, a `Ctrl+K` entry, a shortcut and sometimes a header button. Today `gui/src/commands.rs` keeps its own 19-entry `Command` enum for the palette only, while menus and toolbar call `App` methods directly | Phase 3: one action list (`gui/src/app/actions.rs`) that the menus, the palette, right-click menus, the shortcut list, the topbar Undo/Redo and the step action read; the shortcut-clash test reads it too |
| 9 | **The draft waits longer than it needs to** | It waited for both earlier sprints to finish entirely. Both prerequisites (`app-architecture` 0–6 and `toolpath-pipeline` 0–5, including corner relief) have now landed on `d3f08bd`; only the pipeline's phase 6 (Bore) remains open | Prerequisites satisfied ("Roadmap"). `OpParams.corners` is already in the code and joins phase 5's settings table; pipeline phase 6 (Bore) adds its `OpKind` and `Setting`s afterwards |
| 10 | Smaller points | `touch()` is in `gui/src/app/edit.rs`, not `generate.rs`. Main allows an inlay plug on a live array (`pieces::split` expands arrays first), while the draft refuses one on a multi-instance Part. `Output.notes` is still `Vec<String>` after pipeline phases 0–5 | Background corrected; the Part inlay rule applies to live arrays too (decided); phase 4 owns typing `Output.notes` |

## Before the sprint (status on `app-architecture` at `d3f08bd`)

Three of the four items landed on main/this branch before the sprint; phase 0 finishes the remaining two pieces:

1. **Undo of layers, live arrays, relief, backdrop and atomic compound steps — partially landed (`a20fd9d`).** `src/history.rs` now
   uses exhaustive destructuring in `parts()` and `restore()`, with a per-field test. However, `a20fd9d` left `backdrop`, `relief`
   and `act` in `Rest`, still restores `cur.hidden_ops` on project undo, and `History::step` still splits `Kind::Both` entries
   under `Scope::Drawing` (which separates drawing geometry from coupled manual-tab edits). Phase 0 aligns `src/history.rs` with
   "Drawing, rest and view":
   - `layers`, `active_layer`, `arrays`, `relief` and `backdrop` belong to `Drawing`;
   - `act` and `hidden_ops` are `View` (neither compared nor restored);
   - `Kind::Both` entries are undone and redone atomically under both `Scope::All` and `Scope::Drawing` (no splitting).
2. **`replay` independence — done (`7342081`).** `src/replay.rs` is independent of `toolpath` and `post`, enforced by
   `tests/independence.rs` (Phase 7 extends `tests/independence.rs` for strategies/posts/readers vs. `parts`/`arrays`/`expand`).
3. **`AGENTS.md` and `ARCHITECTURE.md` — done (`5bce35e`).** Updated to reflect pure-Rust `i_overlay` and the current module tables.
4. **Start points under a mirror — still open (land in Phase 0).** `shapes::mirror_x` / `mirror_y`:
   - before mirroring, take the start point (`point_at_fraction(l, s)`) and mirror it with the shape;
   - after mirroring and reversing a closed shape's points, set `start = fraction_at(mirrored, mirrored point)`.

   This fixes Mirror, `mirror_selection` and mirrored live-array copies (`arrays::place`). Unit tests on a square, a rounded rectangle
   and an irregular polygon in both directions. No existing golden in `tests/golden.rs` or `tests/data/` currently combines a mirrored
   shape with a `start` point, so existing goldens are expected to stay byte-identical; any unexpected golden diff requires line-by-line
   inspection and an explicit justification per `AGENTS.md`. A new golden case `opt-mirror-start` pins the fix.

## Background

At `d3f08bd` (`toolpath-pipeline` phases 0–5 and `app-architecture` phases 0–6 already landed):

| Where | What it does today | Why it blocks the goal |
|---|---|---|
| `gui/src/main.rs` (`show_left`, `show_right`) | Shows both `LEFT_W` (394 px) and `RIGHT_W` (440 px) side panels in every view mode | 834 px of permanent chrome crowds both sketching and 3D inspection, and mixes setup, drawing, operations and G-code on one screen |
| `gui/src/view3d.rs` (`tab_strip`, `ViewTab`) | A strip of its own (`2D design \| 2D + 3D \| 3D preview`) below the header bar | Switches the viewport only, not the stage of the work, and spends about 36 px of height |
| `gui/src/csd.rs` (`header`) | Menus on the left, the project title centred, panel toggles and window buttons on the right | The header's centre is passive text while the mode switcher sits on a second row |
| `gui/src/app/edit.rs` (`touch`), `gui/src/app/generate.rs` (`start_generation`) | Every edit starts a generation | While sketching, background generation and stale marks churn even when nobody looks at toolpaths |
| `gui/src/canvas/mod.rs` | Dragging a selected shape moves it in every 2D mode | When clicking outlines to attach operations, place tabs or drag start points, it is easy to nudge geometry |
| `src/model.rs` (`LoopData`, `TabPt`), `src/changes.rs`, `src/toolpath/cache.rs` | Shapes have no id. Selection, tab anchors (`TabPt.l`), `op_key` manual-tab hashing and live-array copies refer to shapes by index; `changes::match_shapes` aligns two shape lists by edit distance | Parts move shapes between lists; every move shifts indices |
| `src/history.rs` (`parts`, `restore`) | Exhaustive destructuring landed (`a20fd9d`), but `backdrop`, `relief` and `act` are in `Rest` and `restore` still overwrites `hidden_ops` | Moving the relief or backdrop is not in drawing undo, and `act`/`hidden_ops` are not yet view-only |
| `gui/src/app/document.rs` and GUI callers | `Document` exposes `pub project: ProjectFile`; callers mutate `doc.project.data` directly, record history and call `touch()` by hand | Nothing guarantees that an edit is undoable, normalized or bumps `edit_ver` |
| `src/arrays.rs` (#19) | Live grid arrays: originals carry `arr`, `expand` adds the copies before generation, checks, plug pieces and the setup sheet | A second instancing mechanism beside the Parts this sprint adds |
| `src/shapes.rs` (`mirror_selection`), `gui/src/app/edit.rs` (`duplicate_selection`) | Mirror flips in place; duplicate copies flat `LoopData` with `ops` and tabs | No Mirror-copy; copies drift apart on later edits |
| `gui/src/panels/project.rs` | Draws every operation card with 33 `kind ==`/`!=` tests and sets defaults itself (e.g. `p.flat`) | Operations is the step these cards live in; the rules belong in the core |
| `gui/src/commands.rs`, `gui/src/panels/menu.rs`, `gui/src/shortcuts.rs` | The palette has its own command list; menus and the toolbar call `App` methods; shortcuts are listed by hand | New actions would have to be added in five places |
| `src/workspace.rs`, `gui/src/prefs.rs` | Stores `view: "design" \| "split" \| "preview"` and `right_tab: "ops" \| "gcode" \| "notes"` | Tied to the old three views and the single right panel |

## Goals and non-goals

**Goals**

1. **Shapes have stable ids.** Selection, tab anchors, Parts, live arrays and the change list refer to shapes by id; no code keeps
   indices in step after an edit. Manual tabs that an older project anchored by position are not read; the project opens with a note
   naming the operations whose tabs must be placed again (decided).
2. **One way to change a project.** `putiacnc_core::document::Document` holds the project privately with no `&mut ProjectData`
   accessor and no unrestricted mutation closure. Every user edit goes through `Document::edit` / `edit_continuous` (with narrow
   non-closure methods for view state, automatic tool/machine library syncs, and scratch previews):
   - it records one atomic undo step (merged within a drag or a typed value, never split across dependent drawing+operation edits
     under `Scope::Drawing`), bumps `edit_ver` monotonically on per-frame effective changes, and repairs references on edit, undo
     and redo;
   - it returns which part changed (`Changed { drawing, rest }`);
   - an edit (or a continuous drag moved away and back to its origin) whose net change is zero leaves no undo step and restores
     `modified`.

   Every field of `ProjectData` is drawing, rest or view, checked by the compiler.
3. **Header step switcher and topbar Undo/Redo.** `Design | Operations | Export` sits centred in `csd::header`, and the `viewtabs`
   strip is gone.
   - Compact project-wide Undo/Redo buttons (`Scope::All`) and a compact project name (`name •`) sit beside the menus on wide
     windows and drop in order on narrow ones.
   - Switching steps by click or `Ctrl+1` / `Ctrl+2` / `Ctrl+3` never loses edits or selection.
4. **Stage-focused chrome.**
   - **Design:** left panel only (`Project`, `Machine`, `Stock`, `Imported & Text`, `Layers`, `Objects & Parts`, `Backdrop`), the full
     drawing tools (floating palette keeps drawing-scope Undo/Redo), right panel hidden.
   - **Operations:** both side panels (left: a compact Machine/Stock summary chip with a one-click jump to Design, `Clamps`,
     `Objects & Parts`, `Layers`; right: `Operations`, `Presets`, the multi-operation card) and an optional `2D + 3D` split toggle.
   - **Export:** the full 3D simulation, the right panel only (`Export`, `G-code`, `Notes` tabs) and the bottom playback bar.
5. **Quiet sketching.**
   - Edits in **Design** mark toolpaths stale and cancel a running generation. A new one starts only on entering **Operations** or
     **Export**, or on Export or Setup sheet.
   - The drawing's own warnings (outside the stock, stock larger than machine, no operation, open contours, operations without
     shapes) stay live in Design without a toolpath.
6. **Pick-safe Operations canvas.**
   - In **Operations**, clicking and dragging selects shapes or part features, pans, drags manual tabs and start points, or moves
     clamps, without nudging geometry.
   - Moving, mirroring or duplicating whole Parts or instances is available through an explicit Arrange toggle, the right-click menu
     or the keyboard.
   - Any drawing or modify action jumps to **Design** and keeps the selection.
7. **One action list.** Menus, `Ctrl+K`, right-click menus, the shortcut list, the topbar Undo/Redo and step action buttons, and the
   tour read one list (`gui/src/app/actions.rs`); no two actions share a key (test).
8. **Operation cards ask the core.** Which settings an operation kind shows, their ranges and defaults, and why one is unavailable,
   come from one table in the core. The card holds no `kind == "…"` test.
9. **Mirror-copy for plain shapes.** Mirror-copy (left to right, top to bottom) places a mirrored copy beside the original, keeps
   `ops`, and mirrors manual tabs and start points.
10. **Linked Parts (`PartDef` + `PartInstance`).**
    - A selection (or an imported SVG/DXF through *Convert to Part*) becomes a named Part in local coordinates.
    - Duplicating, mirror-copying, arraying or nesting a Part makes or moves linked instances whose operations, tabs and start points
      follow.
    - Parts and live grid arrays are expanded by one stage.
11. **In-place Part editing and cross-instance Operations.**
    - Double-clicking an instance in **Design** enters in-place Part edit mode: other shapes dimmed, a
      `"Editing part: <name> (N instances) · Done"` bar, and every sibling updated live.
    - Clicking a feature inside a Part in **Operations** selects and highlights it on all instances. Attaching or detaching an
      operation, placing a tab or dragging a start point applies to all instances.
    - *Make unique* and *Break into shapes* detach an instance.
12. **Core decides; strategies, posts and readers stay untouched.**
    - Step rules (`src/workflow.rs`), the expansion (`src/expand.rs`), Part geometry (`src/parts.rs`) and the settings table
      (`src/opkind.rs`) live in `putiacnc-core` with unit tests.
    - Strategies, dressups, posts, `verify`, `replay` and `crosscheck` see expanded shapes and never a Part or an array.
13. **Zero change for existing projects.** A project without Parts, layer operations or an inlay on a live array generates
    byte-identical G-code across the golden matrix (`tests/golden/` and `tests/data/`) in every phase — including the existing
    programmatic manual-tab case (`opt-manual-tabs` in `tests/golden.rs`, updated to id-based anchors in phase 1). New behaviour
    adds new golden cases only (`opt-mirror-start`, `live-array`, `parts`, `opt-layer-op`); no existing golden is expected to
    change, and any unexpected modification requires line-by-line review and an explicit exception in the phase log and commit
    message (`AGENTS.md`).
14. **Quality gates hold in all three steps.** `layout_tests` (all languages, mm/in), `disabled_lint`, `tips`, `audit`, `fuzz`,
    `docs_links` and `scripts/shot-sweep.py` pass for every step.

**Non-goals**

- Nested parts (a Part containing other Parts): Parts are flat collections of shapes and text groups.
- Parametric sketch constraints or dimensions.
- Per-instance operation overrides (skipping one operation on one instance without *Make unique*).
- Hard-locked steps or wizard dialogs that block jumping from **Design** straight to **Export**.
- Moving fields of `ProjectData` into sub-structs. There are about 1,050 uses of `.loops` alone (321 in the core, 599 in the GUI,
  128 in tests). The exhaustive destructuring in `history.rs` gives the same guarantee without that churn.
- A command pattern with an inverse for every edit. Snapshots stay; they are cheap once app-architecture phase 3a shares the relief.
- Legacy readers (`AGENTS.md`). Old `workspaces.json` `view` strings and manual tabs anchored by position are not converted; the
  latter get a note (goal 1).
- Removing `ug` (Edit → Group) or `grp` (imported drawings, text): plain groups stay; Parts are opt-in.
- Redesigning the operation cards' layout or their number fields (issue #11 in `TODO.md`): phase 5 changes where the rules live,
  not how a card looks.

## Architecture

```
  Window header (csd::header)
  ┌───────────────────────────────────────────────────────────────────────────────────┐
  │ Menus · [↶][↷] · Project •     [ Design | Operations | Export ]     Panels · Win │
  └───────────────────────────────────────────────────────────────────────────────────┘

  Actions (gui/src/app/actions.rs, rules in core)    Step policy (putiacnc_core::workflow)
  menu · Ctrl+K · right-click · keys · topbar        Design: paused generation, draw/edit, Part edit mode
            │                                        Operations: live (cached), pick-safe, Arrange toggle
            ▼                                        Export: live, 3D, checks, export from a snapshot
  Document::edit / edit_continuous ── the only writer ──► History (drawing / rest / view, atomic Kind::Both), edit_ver, ids, repair_refs
            │ returns Changed { drawing, rest }           (view mutators + narrow sync_tools / sync_machine only)
            ▼
  stale marks (lazy Toolpaths::stale_ops) · step badges · generation (paused in Design) · drawing checks

  ProjectData { loops (ids), arrays, parts, instances, ops, … }
        │ shared transform & array-composition core (src/expand.rs)
        │   0. layer operations (phase 11): an operation joins the shapes on its layers
        │   1. live arrays: copies of their originals (shapes and instances), cell by cell
        │   2. Part instances (real and from arrays): mirror → rotate → translate, winding, start points, tabs
        ├──► expand::for_cutting (manufacturing: skips `skip`, keeps `hide`; borrowed when unchanged)
        │      ├──► toolpath::generate_cached (strategies, dressups, OpKey cache)
        │      └──► stale::stale_ops, checks::run, pieces::split, setupsheet::html, add_inlay / put_plug_on_piece
        └──► expand::for_display (2D canvas & picking: keeps `skip` tagged, hides `hide`; provenance ShapeRef)
               └──► canvas: copies and instances drawn and picked from it; clicks map back through provenance
                                               Program ──► post ──► G-code ──► verify / crosscheck / replay (text only)
```

Rules that keep the boundaries clean:

- **Core owns every rule.** These all live in `putiacnc-core`:
  - which step allows which canvas drag, and when an action switches to `Design`;
  - whether generation runs;
  - how a Part transforms points, winding, tabs and start points;
  - what deleting an instance or a Part takes from operations;
  - which settings an operation kind has;
  - what an undo step holds and what it is called.
- **Only `Document` writes, with no `&mut ProjectData` accessor or unrestricted mutation closure.** `Document`'s `file: ProjectFile`
  is private. User edits (including user-initiated machine/post selection and op-reassigning library switches) go through `edit` /
  `edit_continuous`; view-only fields (`act`, `hidden_ops`), automatic tool/machine library syncs (`sync_tools`, `sync_machine`), and
  scratch previews have narrow, non-closure methods on `Document`. The GUI gets `&ProjectData` and edits a copy of what a widget
  shows, committing it when it differs. App-architecture's `edit_ver` fuzz check stays.
- **Strategies, posts and readers never know about Parts or arrays.** `expand::for_cutting` hands them flat shapes and tabs. Moving,
  mirroring or skipping one instance changes the expanded shapes only of the operations that use the Part, and `OpKey` hashes manual
  tabs per shape independent of shape/expanded id numbering, so the pipeline's cache skips every other operation (even with manual
  tabs).
- **No `verify` / `replay` / `crosscheck` sharing.** They read only the final G-code text (`tests/independence.rs`).
- **Built on app-architecture's `App` split and lints.** `Step` and `ops_split` live in `Chrome`; the Part edit context
  (`editing_part: Option<PartEditCtx>`) lives in `CanvasState`; `Document` moves from `gui/src/app/` into the core while its
  GUI-only memos (`sel_memo`, `obj_count_memo`) stay in `gui/src/app/doc_memos.rs`. All production code in both crates obeys
  `#![deny(clippy::unwrap_used, clippy::expect_used)]` and `gui/src/app_lint.rs`'s `&mut App` allowlist.

## Part A: the document underneath

### Shape ids (phase 1)

- `LoopData.id: u64` (JSON `id`), unique in a project.
  - New ids come from a counter, `ProjectData.sid` (JSON `sid`), that only grows, as `oid` does for operations. An id is never reused,
    and undo never lowers `sid` ("Drawing, rest and view").
  - Ids `0` and `≥ 2^63` are reserved and never saved: `0` means "not given yet", and `≥ 2^63` (`expand::EXPANDED_ID = 1 << 63`) is
    reserved exclusively for synthetic shapes made by expansion.
- `src/ids.rs` owns the rules:
  - `normalize(&mut ProjectData)` validates every stored id (`LoopData.id`, and from phase 7 `PartDef.id`, `PartDef.loops[].id`, and
    `PartInstance.id`): any id that is `0`, `≥ EXPANDED_ID`, or a duplicate of an earlier id is reassigned a fresh valid id in
    `1..EXPANDED_ID` (in deterministic list order; the first occurrence of a valid duplicate keeps it), and `sid` is clamped below
    `EXPANDED_ID` and raised above every surviving valid id. It runs on load, after every edit, and after undo/redo.
  - `fresh(&mut ProjectData) -> u64` hands out one valid id (`< EXPANDED_ID`), for code that must know a copy's id at once (to copy
    its tabs).
  - `positions(&ProjectData, &BTreeSet<u64>) -> Vec<usize>` walks the shapes once, for code that needs positions; nothing calls a
    per-id lookup in a loop over a selection.
  - Ids are given deterministically (list order, from `sid`), so a file without ids opens with the same ids every time.
- A copy, a duplicate, a boolean result, an offset, a mirror copy and a flattened array copy get new ids. A shape edited in place
  keeps its id.
- `TabPt` is anchored by id: `TabPt { s: u64, u, v }` (JSON `s`; `l` is gone). `tabs_after_delete` and the index arithmetic go;
  `repair_refs` drops tabs whose shape is gone or whose `s` is `0` or `≥ EXPANDED_ID`, by id.
- **ID-invariant manual-tab cache key (`toolpath::cache::op_key`).** `Profile::prepare` resolves each `TabPt` only to find which
  points belong to which shape (`shapes::tab_resolve`). Therefore `op_key` clears `params.tab_pts` before hashing `params` (recording
  a `has_manual_tabs = o.p.tab_pts.is_some()` boolean so auto mode `None` and empty manual mode `Some([])` stay distinct), and for
  each shape `l` used by operation `o` when `has_manual_tabs` is true, hashes `stale::cut_part(l)` paired with the `(u, v)` pairs of
  all `TabPt`s anchored to `l.id` (never hashing `l.id` or `t.s` directly). Adding, reordering, deleting, or skipping unrelated
  shapes, arrays, or Part instances therefore never invalidates another operation's cache even when it has manual tabs.
- **Older projects' manual tabs (decided).**
  - A `tabPts` entry with an `l` and no `s` is an anchor by position. It is not read: it loads with `s = 0` and `repair_refs` drops
    it.
  - `machines::old_tab_note(json: &str) -> Option<String>` names the operations that had such tabs: *"Manual tabs of Profile 1 and
    Pocket 2 were placed by an older version and are not read: place them again."*
  - It works like `old_machine_note`: the app shows it in the banner as a warning when the project opens, and `putia-gcode` prints it
    as a `note:` line.
- The selection is a set of ids (`selection.rs`, and `Document`'s `sel`). Positions survive only inside one function or one drag:
  `snap.skip`, `pick_cycle` and `Drag::Resize` / `Rotate.orig`. Anything kept across frames or edits holds ids: `sel`, `node_edit`,
  `delete_ask`, `rot_sel`, `Drag::Start`.
- `changes::match_shapes` pairs shapes by id; the alignment code goes. `Change.shape` and `Change.was` hold ids.
- Live arrays (`arrays::place`, `push_copies`, `flatten`) refer to their originals by id, derive expanded copy ids deterministically
  from provenance `(0, arr_id, col, row, src_id)` with `EXPANDED_ID` set (rather than a global sequential counter), and map tabs by id.

### The document in the core (phase 2)

App-architecture phase 5a made `Document` a zero-egui part of `App` (`gui/src/app/document.rs`): path, project, history, selection,
`modified`, `saved_data`, `edit_ver`, `edit_snap` and two GUI memos. This phase moves `Document` to `src/document.rs`, leaving the
two GUI memos (`sel_memo`, `obj_count_memo`, which use `gui/src/memo.rs`) in a small `DocMemos` struct in `gui/src/app/doc_memos.rs`
(keyed by `doc.edit_ver()` and `doc.selection()`). That lets the CLI, tests and fuzz runs edit a project through `Document` without
the GUI.

```rust
pub struct Document {
    file: ProjectFile,                    // private: no &mut accessor or unrestricted closure anywhere
    hist: History,
    sel: BTreeSet<u64>,                   // phase 7: BTreeSet<SelItem>
    edit_ver: u64,
    edit_snap: Option<(u64, Arc<ProjectData>)>,
    continuous: Option<ContinuousEdit>,   // open gesture: { before_modified: bool } while hist.open is true
    path: String,
    modified: bool,
    saved: Option<ProjectData>,           // the saved copy (the comparison window)
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed {
    pub drawing: bool,                    // a drawing field changed ("Drawing, rest and view")
    pub rest: bool,                       // a rest field changed
}

impl Document {
    pub fn new(file: ProjectFile, path: String) -> Document; // open, new, sample, recovery: normalized, empty history
    pub fn file(&self) -> &ProjectFile;
    pub fn data(&self) -> &ProjectData;
    pub fn edit_snapshot(&mut self) -> Arc<ProjectData>;
    pub fn set_name(&mut self, name: &str);
    /// Closes any open continuous step first, then runs one discrete undo step named `label` (or by `changes::label`).
    /// Nothing changed: no step, `edit_ver` unchanged, `Changed::default()`.
    pub fn edit<R>(&mut self, label: Option<&str>, f: impl FnOnce(&mut ProjectData) -> R) -> (R, Changed);
    /// Joins the open continuous step, or opens one: every frame of a drag, every keystroke of a typed value.
    /// Reports per-frame `Changed` and bumps `edit_ver` on every effective frame change (see "Continuous steps").
    pub fn edit_continuous<R>(&mut self, label: Option<&str>, f: impl FnOnce(&mut ProjectData) -> R) -> (R, Changed);
    /// Closes the continuous step, resolving net-zero gestures against the gesture-start snapshot.
    /// The GUI calls it where `hist.open = false` is set today (pointer up, no text focus).
    pub fn end_continuous(&mut self);
    /// Closes any open continuous step, steps `History` (atomic for `Kind::Both`), runs `ids::normalize` and
    /// `shapes::repair_refs`, prunes `sel` to surviving items, bumps `edit_ver`, sets `modified`, returns `Changed`.
    pub fn undo(&mut self, scope: Scope) -> Option<Changed>;
    pub fn redo(&mut self, scope: Scope) -> Option<Changed>;
    /// View-only fields on `ProjectData` (`act`, `hidden_ops`): no snapshot, no undo step, no `modified` or `edit_ver` bump.
    pub fn set_active_op(&mut self, id: i64);
    pub fn set_hidden_ops(&mut self, ids: Vec<i64>);
    pub fn toggle_hidden_op(&mut self, id: i64);
    /// Narrow automatic tool-library sync: runs `toollib::reassign_missing` on `ops` and updates `data.tools` only.
    /// Bumps `edit_ver` whenever `n > 0` or `data.tools` changed; sets `modified` only when `mark_dirty_if_changed && changed`.
    /// Records no undo step.
    pub fn sync_tools(&mut self, tools: Vec<Tool>, mark_dirty_if_changed: bool) -> usize;
    /// Narrow automatic machine-list sync: calls `machines::apply_keeping_post` (if `keep_post` is `Some`) or
    /// `machines::apply_to_project` (updating `data.machine` and `data.job.safe` only). Bumps `edit_ver` when changed;
    /// sets `modified` only when `mark_dirty_if_changed && changed`. Records no undo step.
    pub fn sync_machine(&mut self, machine: &Machine, keep_post: Option<&Machine>, mark_dirty_if_changed: bool) -> bool;
    /// Scratch copy for live tool previews (`gui/src/preview.rs`): swaps in a clone of `file` + `sel` with empty history and
    /// returns the original `Document`; `restore_scratch` puts the original back untouched and returns the previewed `ProjectData`.
    pub fn take_scratch(&mut self) -> Document;
    pub fn restore_scratch(&mut self, orig: Document) -> ProjectData;
    pub fn history(&self) -> &History;                       // labels for the History window
    pub fn selection(&self) -> &BTreeSet<u64>;
    pub fn set_selection(&mut self, sel: BTreeSet<u64>);
    pub fn edit_ver(&self) -> u64;
    pub fn dirty(&self) -> bool;
    pub fn clear_dirty(&mut self);                           // open/save without pretending data changed
    pub fn mark_dirty(&mut self);                            // recovery/scenes/tests: bumps `edit_ver` and sets `modified`
    pub fn mark_saved(&mut self, path: &str);
    pub fn path(&self) -> &str;
    pub fn set_path(&mut self, path: String);
    pub fn saved_data(&self) -> Option<&ProjectData>;
    pub fn capture_saved_data(&mut self);
}
```

**Automatic library sync vs. user-initiated edits:**
- **Automatic system synchronization** uses only `sync_tools` / `sync_machine` (no undo step, cannot touch `loops`, `parts`,
  `instances`, `stock`, `clamps`, or op depths): opening/creating a project (`sync_tools`, `sync_machine`), re-applying the master
  tool library and installed machine after undo/redo (`after_history`), first-run setup (`setup.rs`), and propagating edits made in
  the external Tool Library or Machine Manager windows when no operation's tool assignment changes (`tools_edited`,
  `machine_edited`).
- **User-initiated project edits** go through `Document::edit` (and are therefore undoable): choosing a different machine for the
  project (`set_machine`), answering *Keep the project's post* (`answer_post_question(KeepProject)`), and switching tool libraries
  (`after_lib_switch`) or deleting a tool in the Tool Manager when `toollib::reassign_missing` changes any operation (`n > 0`).

**Discrete `Document::edit` does, in order:**
1. If a continuous step is open, close it via `end_continuous()`.
2. Take a pre-edit snapshot.
3. Run `f`.
4. Run `ids::normalize` and `shapes::repair_refs`.
5. Compare with the snapshot by part (`history::drawing_eq`, `rest_eq`).
6. If nothing changed, drop the snapshot and return `Changed::default()`. Otherwise push and classify the step, bump `edit_ver`
   (clearing `edit_snap`), set `modified = true`, and return `Changed { drawing, rest }`.

**`Document::undo(scope)` and `Document::redo(scope)` do, in order:**
1. If a continuous step is open, close it via `end_continuous()`.
2. Snapshot the pre-step state (to compute `Changed`) and call `self.hist.step(&mut self.file.data, scope, undo)`. If `false`,
   return `None`.
3. Run `ids::normalize(&mut self.file.data)` (never lowering `sid`) and `shapes::repair_refs(&mut self.file.data)` (which removes
   dangling `ops`, `tab_pts`, `arrays`, and from phase 7 dangling `PartInstance.part`, `PartTabPt` and orphan `PartDef`s — undo or
   redo can bring back a drawing step whose operation was later deleted).
4. Prune `self.sel` to only ids / `SelItem`s still present in `self.file.data` (the GUI's `App::step` wrapper retains whole-text
   and `ug` group selection tracking around the call, as `gui/src/app/edit.rs` does today).
5. Bump `edit_ver` (clearing `edit_snap`), set `modified = true`, and return `Some(Changed { drawing, rest })`. The GUI wrapper
   then runs `doc.sync_tools(...)` and `doc.sync_machine(...)` (keeping external libraries authoritative) and `App::after_edit`.

`Changed` deliberately does **not** run `stale::stale_ops`: `stale_ops` hashes every operation's shapes through `toolpath::op_key`,
which would regress 2D drag frame times at 5,000 shapes (especially in Design, where generation is paused), and compares against the
previous edit rather than the last generated toolpath. Per-operation staleness stays lazy and memoized in `Toolpaths::stale_ops`
against `tp.state.out_from`, while the Operations badge reads `tp.gen_stale()`.

#### Drawing, rest and view (and atomic compound undo/redo)

`history.rs` takes a project apart with one exhaustive destructuring (`let ProjectData { stock, job, … } = d;`, no `..`) in each of
`parts` (`drawing_eq`, `rest_eq`), per-part fingerprinting (`part_fingerprints`), and `restore`. A new field does not compile until
it is placed.

| Part | Fields | Compared | Restored by undo |
|---|---|---|---|
| drawing | `loops`, `groups`, `layers`, `active_layer`, `arrays`, `relief`, `backdrop` (decided 1 Dec 2026: relief and backdrop count as drawing), `sid` (from phase 1); from phase 7 `parts`, `instances` | yes | with `Kind::Drawing` or `Kind::Both`; `sid` is never lowered (`max(current, snapshot)`) |
| rest | `stock`, `job`, `machine`, `ops`, `tools`, `clamps`, `notes`, `oid` | yes | with `Kind::Project` or `Kind::Both` |
| view | `act`, `hidden_ops` | no | never: kept from the current project |

- Choosing an operation or hiding one in the 3D view is not an edit, so it is view (mutated through `set_active_op` /
  `set_hidden_ops` / `toggle_hidden_op`).
- The floating palette's drawing undo now also takes back moves of the relief model and the backdrop picture.
- **Atomic compound undo/redo (`Kind::Both` is never split).** Real edits that touch both `Drawing` and `Rest` in one
  `Document::edit` are **dependent compound edits** — notably *Make Part*, *Break into shapes*, delete, mirror, and rotate on shapes
  carrying manual tabs (`ops[].p.tab_pts`). Splitting a `Kind::Both` entry under `Scope::Drawing` (as `History::step` did before
  phase 0) restores geometry while leaving `ops[].p.tab_pts` in the post-edit state, causing `repair_refs` to drop manual tabs or
  leaving tabs mirrored/rotated on un-mirrored shapes. Therefore `History::step` **never splits `Kind::Both`**:
  - Under **both** `Scope::All` and `Scope::Drawing`, stepping a `Kind::Both` entry restores both drawing and rest atomically
    (`restore(cur, e.snap, Kind::Both)`), leaves no residual split entry on the stack, and pushes a `Kind::Both` entry to the
    opposite list so redo is symmetrically atomic.
  - Pure `Kind::Project` steps (e.g., changing stock size or an operation's depth between two drawing edits) are still skipped by
    `Scope::Drawing` and taken back only by `Scope::All`.
  - `restore` with `Kind::Drawing` keeps current rest and view; with `Kind::Project`, current drawing and view; with `Kind::Both`,
    only current view.

#### Continuous steps

Continuous edits (dragging shapes, nodes, tabs, start points, or clamps; scrubbing sliders; typing into numeric fields) separate
four distinct concerns:

1. **Undo snapshot (gesture scope):** Taken **once** when the first `edit_continuous` call opens a continuous gesture (`before_gesture`
   pushed as the open entry in `History`, together with `before_modified = self.modified`). Subsequent frames in the same gesture do
   not clone `ProjectData` for history, so a drag costs one snapshot copy, not one per frame.
2. **Per-frame effective change (`Changed`):** Before running `f`, `edit_continuous` computes a zero-allocation per-part fingerprint
   `(draw_fp0, rest_fp0)` over `history::parts` (hashing floats via `f64::to_bits()` and `Arc<str>` reliefs by pointer + length),
   runs `f` + `ids::normalize` + `shapes::repair_refs`, and computes `(draw_fp1, rest_fp1)`. Per-frame
   `Changed { drawing: draw_fp0 != draw_fp1, rest: rest_fp0 != rest_fp1 }` reflects whether **this frame** actually changed `data`
   relative to the previous frame — including frames where an object is dragged *back* toward its starting position.
3. **`edit_ver` invalidation:** Whenever per-frame `changed.drawing || changed.rest` is true, `edit_ver` increments monotonically
   (clearing `edit_snap` so canvas/selection memos, live redraws and `checks::drawing` invalidate accurately on both outward and
   return frames), and `modified` is set to `true` while the gesture is in flight. `edit_ver` is never decremented.
4. **Net-zero edit resolution on `end_continuous()`:** When the gesture ends (`end_continuous()`, or implicitly before discrete
   `edit()`, `undo()`, or `redo()`), `Document` compares the final `ProjectData` against `before_gesture` with exact
   `history::drawing_eq` and `history::rest_eq`:
   - **Net-zero** (e.g. the user dragged a shape 10 mm right and back 10 mm left to its exact original position): drop the open undo
     entry (no empty step in `hist.undo`), leave `hist.redo` **intact** (do not discard redo history), restore
     `self.modified = before_modified` (a clean document dragged away and back stays clean), and keep `edit_ver` monotonic.
   - **Net non-zero:** classify and finalize the single undo step against `before_gesture` (`Kind::Drawing`, `Kind::Project`, or
     `Kind::Both`), pruning conflicting redo entries as usual, and keep `self.modified = true`.

#### Widgets edit a copy

- The operations panel copies the operation it draws (`let mut p = op.p.clone()`), draws its widgets on the copy, and calls
  `edit_continuous` when `p != op.p`.
- The `changed = true` flags go, and the per-panel `before = app.edit_snapshot()` history boilerplate goes.
- The stock card, the layers and objects lists, and the tool windows work the same way.

#### What changed drives the rest

The GUI's wrappers, `App::edit(label, f)` and `App::edit_continuous(label, f)`, call `self.doc.edit*` and (when not inside a
`preview` scratch run and `changed.drawing || changed.rest`) call `App::after_edit(&Changed)`. That holds what `touch()` did besides
the history:
- `clear_fixed_notes` and `note_empty_ops`;
- the title's `*`;
- the generation request (deferred in Design from phase 4);
- the step badges (phase 4).

`App::preview` (`gui/src/preview.rs`) calls `self.doc.take_scratch()`, runs the tool closure with a preview guard suppressing
`after_edit` side effects on `tp`/`ui`, and restores the original `Document` via `self.doc.restore_scratch(orig)`.

`touch()`, `run_tool`'s history handling and the hand-written `hist.record*` / `push_named` calls go.

### Messages and drawing checks (phase 4)

- **Typed generator notes.** `Output.notes` is still `Vec<String>` after `toolpath-pipeline` phases 0–5, so phase 4 types it:
  - `toolpath::Note { level: NoteLevel, op: Option<usize>, code: NoteCode, text: String }`, with `NoteLevel::{Info, Warning}`;
  - `op` is the operation's position, as in `Move::op` and `checks::Finding::op`;
  - `text` stays exactly today's sentence, `⚠ ` included, so every golden `.notes.txt` stays byte for byte;
  - each place that pushes a note today gives its `NoteCode`.

  `Toolpaths::add_setting_warnings` reads `level` and `op` instead of parsing "Op 3:" and comparing with a translated sentence, and
  `is_no_shapes_note` becomes `code == NoteCode::NoShapes`.
- **`checks::drawing(&ProjectData) -> Vec<Finding>`** works out, without a toolpath, what is a property of the drawing. It uses new
  `Kind`s with translated titles:
  - `OutsideStock`: the generator's own outside-stock test, moved to a function both call;
  - `StockExceedsMachine`: the generator's own stock-vs-machine-area test (`st.w > machine.x || st.h > machine.y || st.t > machine.z`),
    moved to a function both call, since Machine and Stock live in Design;
  - `NoOperation`: shapes no operation cuts;
  - `OpenContour`: open contours that a closed-shape operation uses (`cleanup::loose_ends`);
  - `EmptyOperation`: operations without shapes;
  - `AllSkipped` (phase 7): a Part whose every instance is skipped.

  Design shows these findings at the top of its left panel and marks them on the canvas. They are recomputed per `edit_ver`, which is
  cheap. **Operations** and **Export** show the generator's notes and the toolpath checks, as today.
- Operation cards in **Operations** show the notes of their operation, by `op`.

## Part B: the three steps

### Header bar (`gui/src/csd.rs`)

The header keeps the app's own client-side decorations on every platform: Linux, Windows and macOS alike. The native macOS title bar
once planned in `TODO.md` is dropped. Two references shape it:

- **OrcaSlicer:** the stages of the job are big, centred tabs in the top bar (*Prepare* / *Preview* there; `Design` / `Operations` /
  `Export` here), and the stage's main action sits at the right end of the same bar (*Slice plate* / *Print plate* there). Here the
  action button follows the step: nothing in **Design**, **Generate** in **Operations** (only while toolpaths are stale or deferred),
  **Export G-code…** in **Export**.
- **Visual Studio Code:** a custom title bar with the menus at the left, a compact centre item, and small **layout toggles** at the
  right (primary side bar, secondary side bar, panel) before the window buttons. Here:
  - compact **project-wide Undo / Redo** icon buttons (`Scope::All`, from `ACTIONS`, with step-name tooltips) sit right after the
    menus so Undo/Redo is one click away in every step;
  - the panel toggles keep that form, and only show the panels the active step has;
  - the command palette gets a small search button beside the step tabs, the way VS Code's *Command Center* sits in its title bar.
  The palette stays on `Ctrl+K`; `Ctrl+Shift+P` is Make Part (decided).

```
Wide window (≥ ~960 px):
[ File Edit Draw Modify Generate View Help ] [↶][↷] My Sign •  ( Design | Operations | Export ) [⌕]  [Export G-code…] [◧][◨]  ─ □ ×

Medium window (~760–960 px):
[ File Edit Draw Modify Generate View Help ] [↶][↷]            ( Design | Operations | Export ) [⌕]  [Export…] [◧][◨]  ─ □ ×

Narrow window (680–760 px, or long translations such as Italian):
Row 1: [ ☰ ]  ( Design | Operations | Export )                                                       [◧][◨]  ─ □ ×
```

- **Step switcher:** a segmented control with three items, `Design`, `Operations`, `Export`, centred on the window.
  - **Operations badge:** a dot when toolpaths are stale (`tp.gen_stale()`, edited in **Design** since the last generation), a
    spinner while they update.
  - **Export badge:** a count of unresolved warnings (amber or red, as `checkui`).
  - **Shortcuts (decided):** `Ctrl+1` → Design, `Ctrl+2` → Operations, `Ctrl+3` → Export. They come from the action list, so the
    shortcut list, the palette and the `View` menu show them. On macOS `Ctrl` reads `Cmd`, as everywhere in the app.
- **Topbar Undo / Redo (decided 2 Dec 2026):** compact `↶` / `↷` icon buttons (`Scope::All`, `Ctrl+Z` / `Ctrl+Shift+Z`) right after
  the menus, read from `ACTIONS` with disabled reasons and step-name tooltips (*"Undo Resize rectangle"*). The floating drawing
  palette in **Design** keeps its own drawing-scope Undo / Redo (`Scope::Drawing`).
- **Step action (OrcaSlicer):** one primary button at the right end, before the layout toggles.
  - **Generate** in **Operations**: shown only while toolpaths are stale, with the spinner while they update.
  - **Export G-code…** in **Export**: greyed out with its reason while generation or the checks run.
  - Hidden as the window narrows; `Ctrl+E` always works.
- **Command palette button (VS Code):** a small search icon right of the step tabs opens the palette; hidden on narrow windows.
- **Project name:** a compact `"<name> •"` right after the Undo/Redo buttons, when there is at least 80 px before the centred
  switcher. It is elided with `…`, and hidden first as the window narrows. The full title stays in the OS window title and the
  `Project` card.
- **Layout toggles (VS Code):** only the toggles the active step has: left in **Design**, both in **Operations**, right in **Export**.
- **Narrow fallback:** below about 760 px (or when the Italian menus do not fit), the menus fold into one `☰` button, as VS Code does in
  a narrow window. The step tabs then stay on the single header row instead of needing a second one.
- **Hiding order** as the window narrows: (1) project name, (2) topbar Undo/Redo, (3) Command Center button, (4) step action; then
  (5) menus fold into `☰`.
- **Removed:** the `TopBottomPanel::top("viewtabs")` strip in `gui/src/main.rs`, which gives back about 36 px of height.

### Panels, canvas and bars per step

| Area | Step 1: `Design` | Step 2: `Operations` | Step 3: `Export` |
|---|---|---|---|
| **Left panel** (`LEFT_W`) | `Project` (name), `Machine`, `Stock`, `Imported & Text`, `Layers`, `Objects & Parts`, `Backdrop`; drawing warnings at the top | A compact `Machine & Stock` summary chip (click → Design), `Clamps`, `Objects & Parts`, `Layers` | Hidden |
| **Right panel** (`RIGHT_W`) | Hidden | `Operations` (add-operation buttons, `Presets`, the multi-operation card, operation cards, each with its notes; no `G-code` or `Notes` tabs) | Tabs `Export` · `G-code` · `Notes` |
| **Central viewport** | 2D canvas, the floating drawing palette (keeps drawing-scope Undo/Redo), options bar, selection bar, object snap and guides | 2D canvas (pick-safe) and an optional `2D + 3D` split (`Side by side` / `Stacked`) | The 3D material-removal simulation, the view cube and the zoom card |
| **Toolpaths in 2D** | Hidden by default (the bottom bar still toggles them; drawn muted while stale) | Shown by default, live through the cache | N/A (3D view) |
| **Bottom toolbar** (`panels/bottom.rs`, no `&mut App`) | 2D view toggles (Grid, Snap, Guides [Rulers, Axes, Machine area], Toolpaths) | Arrange toggle, `2D + 3D` split toggle (and orientation), view toggles (Toolpaths, Rapids, Clamps, Cut cues), plus 3D playback when split is on | 3D playback scrubber, Play/Pause/Restart, Speed, Rapids and Toolpaths toggles |
| **Top warning banners** | The message banner only (import and fit notes, errors) | The message banner, the clamp-hit bar and the checks summary bar | The message banner, the clamp-hit bar and the checks summary bar |

The user's panel toggles still hide a panel the step has; they never show a panel the step does not have.

### Details of each step

#### Step 1: `Design`

- **Geometry and job setup.** Machine and Stock live here, because the stock and the machine's work area define the drawing board.
  `Imported & Text` keeps its placement controls and gains *Convert to Part* per imported group (phase 8).
- **Paused generation.**
  - An edit's `Changed` marks toolpaths stale and sets the pipeline's `Cancel` on a running generation. It records `gen_deferred = true`
    and starts no job.
  - Sketching, resizing, booleans and dragging stay silent.
  - `checks::drawing` runs per `edit_ver` and keeps the drawing warnings live.
- **Used-by chips without clutter.** A selected shape that belongs to operations still shows compact read-only operation chips in the
  selection bar. Clicking one jumps to **Operations** and scrolls to that card.

#### Step 2: `Operations`

- **Machine & Stock chip.** The top of the left panel shows a compact two-line card (for example
  `TX-35 · 200 × 120 × 18 mm · Wood · Z top`) with an *Edit in Design* link. The user always sees which stock and machine are active,
  without a second copy of the forms.
- **Clamps live here.** Clamps are hold-downs that affect toolpath clearance, so placing them beside the operations, with live
  clamp-collision marks, makes sense. They stay visible in **Export**'s 3D view.
- **Pick-safe canvas.** The rules are `workflow::canvas_policy`, in the core:
  - A drag on empty space box-selects; a middle or right drag pans.
  - Clicking a shape, or a feature inside a `PartInstance`, selects it and never starts a move.
  - Handles that are active in **Operations**: manual holding tabs (`tab_edit`), the profile start-point `S` marker (`startpt`), and
    the clamps' drag and resize handles.
  - Moving, rotating, duplicating or mirroring whole instances or top-level shapes is available through an explicit **Arrange** toggle
    (`A` or a toolbar pill), the right-click menu, or the keyboard (`Ctrl+D`, Mirror, Mirror copy, arrows while Arrange is on).
  - A drawing or modify action (`R`, `E`, `L`, `T`, `N`, `X`, Offset, Combine, Fillet, Fingers, Box, …) or *Edit in Design* switches
    to `Step::Design` and keeps the selection and the camera. Each action's entry in the action list says its step, and
    `workflow::step_for` decides the switch.
- **Optional `2D + 3D` split.** A toggle in the bottom bar opens the 3D preview beside or below the 2D canvas (the existing
  `split_vertical` preference), for feedback while tuning depths, V-carve flat floors or tabs.

#### Step 3: `Export`

- **The full 3D preview and one Export sidebar**, with three tabs:
  - **`Export` tab (default):**
    - A compact **Operations** list: read-only names, cutters and times, each with its eye and Solo for the 3D view. An operation's
      edit icon jumps to **Operations** on that card.
    - **Checks & Warnings**: the findings inline, with *Show in 3D*, and a green confirmation when there are none.
    - **What this will do** (`summary::describe`): stock, XY/Z zero, the WCS picker, the plug-piece selector, the tools in order, the
      total time, and every instance that is skipped.
    - The primary **`Export G-code…`** button, waiting with a spinner and its reason while generation or the checks run
      (app-architecture phase 2b), and **`Setup sheet…`**, both pinned to the bottom.
  - **`G-code` tab:** the line viewer linked to the 3D scrubber (`gcodelink`), Copy, Export and the plug-piece selector.
  - **`Notes` tab:** the project's free-form notes (`ProjectData.notes`), also printed on the setup sheet.
- **Export from anywhere.** `Ctrl+E` and `File → Export G-code…` still work from **Design** or **Operations**. If toolpaths are stale
  (deferred in **Design**), opening Export starts the generation at once and shows the waiting state.
- **Sample projects (`load_sample`) and *Show in 3D* (`checkui::show_in_3d`):**
  - Loading a sample project (`Generate → Sample projects`) opens in **`Step::Export`** on the **`Notes` tab** (unless `scenes`
    overrides step/tab), showing the 3D finished preview beside the Notes that explain the sample.
  - Clicking **Show in 3D** on a warning or clamp-hit bar stays in place when already in `Step::Export` or in `Step::Operations` with
    `ops_split` on; otherwise it switches to `Step::Export`.

### One action list (phase 3)

`gui/src/app/actions.rs` (inside `gui/src/app/`, so it never adds to `app_lint::mut_app_functions_allowlist`) holds every user action
once:

```rust
pub struct Action {
    pub id: ActionId,                          // an enum, one variant per action
    pub label: &'static str,                   // n_() key, translated where shown
    pub keys: &'static [Shortcut],             // shown in the shortcut window and the menus
    pub step: workflow::StepOf,                // Design, Operations, Export or Any
    pub palette: Option<&'static str>,         // Some(search aliases) when Ctrl+K lists it
    /// Already-translated disabled reason (calls `tr(...)` on `putiacnc_core::why::*` keys), or `None` when enabled.
    pub why: fn(&App) -> Option<String>,
    pub run: fn(&mut App, &egui::Context),
}
pub static ACTIONS: &[Action];

impl App {
    pub fn run_action(&mut self, ctx: &egui::Context, id: ActionId); // switch step (workflow::step_for), check why, run
    pub fn action_keyboard(&mut self, ctx: &egui::Context);          // consumes every action's shortcut
}
```

- **Readers.**
  - the menus (`panels/menu.rs`, all items);
  - the palette (`commands.rs`, whose `Command` enum and `execute` go — shrinking the `&mut App` allowlist);
  - the right-click menu on the selection;
  - the shortcut window (`shortcuts.rs`: every key row comes from `ACTIONS`; the mouse-only rows stay written by hand);
  - the topbar Undo/Redo buttons and step action button (`csd.rs`);
  - the tour.
- **Disabled reasons (`disabled_lint.rs`).** Menus and buttons render actions through shared helpers (`action_menu_item`,
  `action_button`, `action_icon_button`) that always wire `.on_disabled_hover_text(why)` from `Action::why`, so `gui/src/disabled_lint.rs`
  passes without exceptions.
- **Global keys.**
  - `app.action_keyboard(ctx)` replaces `commands::keyboard` and the global keys of `canvas::handle_keys`.
  - The tool keys `V`, `N`, `L`, `R`, `E`, `D`, `P`, `T`, `X` and `M` are actions with step `Design`.
  - Keys that only mean something inside a drag or a dialog (Esc, arrows while moving, Enter in a field) stay where they are.
- **Undo.** An action changes the project only through `App::edit`, so its undo is the same whichever trigger ran it. Undo does not
  depend on the action list: a change made outside an action still goes through `edit`.

### Operation cards from the core (phase 5)

- **`src/opkind.rs`: the `OpKind` enum.**
  - `OpParams.kind` becomes an `OpKind`: `Outside`, `Inside`, `Online`, `Pocket`, `VCarve`, `Drill`, `Inlay`, `Plug`, `Relief`,
    `Photo`, `Draw`.
  - Serde reads and writes the same strings as today (`#[serde(rename = "…")]`, JSON key `type`). An unknown string fails to load
    with a message that names it: *"Operation 3 has an unknown type "foo"."*
  - `OpKind::label()` replaces `objects::OP_KINDS` and `op_kind_label`.
  - Every `kind == "…"` becomes a comparison or a `match` on the enum. The compiler finds every site in core, GUI and tests (33 in
    `gui/src/panels/project.rs`).
- **`Setting`: one variant per `OpParams` field that a card shows.** Includes: `Dir`, `Depth`, `PassDepth`, `Ramp`, `Tabs`, `Lead`,
  `Corners` (dogbone / T-bone corner relief, already landed in `toolpath-pipeline` phase 5), `CornerSlow`, `Helix`, `Adaptive`,
  `Trochoidal`, `WallLeave`, `FinishPass`, `Rest`, `Tool2`, `Flat`, `Fit`, `Piece`, `Hatch`, `Lift`, `Join`, `Repeat`, `Dwell`,
  `Pause`, `Custom`, `Air`, `Preset`, and the relief settings.
  - `opkind::shows(kind, setting, &OpParams) -> bool`: whether the row is on the card. It covers conditions such as "a second tool is
    set" or "helix is on".
  - `opkind::why_off(kind, setting, &OpParams) -> Option<&'static str>`: the reason a row is greyed out.
  - `opkind::range(setting) -> (f64, f64)` (in mm, mm/min or %) and `opkind::default(kind, setting)`.
  - `opkind::group(setting) -> Group::{Basic, Advanced}`, for the *Advanced options* toggle.
  - `opkind::on_change(kind, setting, &mut OpParams)`: the follow-up a change makes. One example is the flat depth that
    `project.rs:1025` sets today when a clearing tool is picked (`p.flat = Some(p.depth / 2.0)`).
- **The card asks the table.** The card keeps its hand-written layout, one drawing function per row or group of rows. Each row asks
  `shows` and `why_off`, clamps with `range`, and calls `on_change` after a change. No `kind == …` test is left in
  `gui/src/panels/`.
- `Strategy::settings()` (in `src/toolpath/strategy/mod.rs`) returns `opkind::settings(kind)`, so a strategy and its card cannot
  disagree.
- The pipeline's remaining open phase, phase 6 (Bore), then adds `OpKind::Bore` and its `Setting` rows to this table.

## Part C: mirror-copy and linked Parts

### Mirror-copy (phase 6)

- The start-point fix for every mirror is on main before the sprint ("Before the sprint", 4). Mirror-copy builds on it.
- **`shapes::mirror_copy_selection(d, sel, left_right: bool, gap: f64) -> Vec<u64>`** makes copies of the selected shapes with new
  ids. The copies keep `ops`, the layer and the groups (fresh group ids through `GroupCopies`).
  - They are mirrored about a line `gap / 2` beyond the selection's right edge (left to right) or top edge (top to bottom), so the
    copy sits beside the original and never overlaps it.
  - `gap` is the Array tool's last spacing (X or Y), 5 mm by default.
  - Manual tabs are copied by id (`tabs_copy`), then `u → 1 − u` (left to right) or `v → 1 − v` (top to bottom), as
    `arrays::push_copies` does. Start points follow through `mirror_x` / `mirror_y`.
  - It returns the copies' ids, which become the selection.
- Locked shapes are refused with the reason `why::editable` gives.
- Actions `MirrorCopyX` and `MirrorCopyY`: Modify menu, right-click menu, palette.

### Data model (`src/model.rs`, phase 7)

Existing projects stay valid; Parts add optional fields to `ProjectData`:

```rust
#[serde(default, skip_serializing_if = "Vec::is_empty")] pub parts: Vec<PartDef>,
#[serde(default, skip_serializing_if = "Vec::is_empty")] pub instances: Vec<PartInstance>,
```

Parts and instances take their ids from the same counter as shapes (`sid`, through `ids::fresh`), so a selection item can carry a
plain id and ids never collide across kinds. `ids::normalize` covers Part shapes, Parts and instances.

```rust
/// A reusable design in local coordinates (origin at the centre of its shapes' bounding box when it was made). Its shapes carry
/// operation links (`LoopData.ops`), layers, names, ids and start points like top-level shapes.
pub struct PartDef {
    pub id: u64,
    pub name: String,
    /// Shapes of this part, in local coordinates (1/1000 mm integers).
    #[serde(default)] pub loops: Vec<LoopData>,
    /// Placed texts or imported groups inside this part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub groups: Vec<ShapeGroup>,
    /// Manual holding tabs anchored to shapes of this part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub tabs: Vec<PartTabPt>,
}

/// A manual holding tab on a shape of a `PartDef`.
pub struct PartTabPt {
    /// The operation the tab belongs to.
    pub op: i64,
    /// The shape, by id.
    pub s: u64,
    /// Local position in mm, projected onto the transformed outline when expanded.
    pub x: f64,
    pub y: f64,
}

/// One placed copy of a `PartDef` on the stock.
pub struct PartInstance {
    pub id: u64,
    pub part: u64,
    /// Optional label; empty shows `<PartDef.name> #N` when there are several instances.
    #[serde(default, skip_serializing_if = "String::is_empty")] pub name: String,
    /// Where the Part's local origin goes, in mm.
    pub x: f64,
    pub y: f64,
    /// Counter-clockwise rotation in degrees about the local origin, after the mirror, kept in [0, 360).
    #[serde(default, skip_serializing_if = "is_zero")] pub rot_deg: f64,
    /// Flip left to right (across the local Y axis) before the rotation. A top-to-bottom flip is `mirror` plus 180° − rotation, so
    /// one placement has one encoding.
    #[serde(default, skip_serializing_if = "is_false")] pub mirror: bool,
    /// The live grid array this instance is an original of (as `LoopData.arr`).
    #[serde(default, skip_serializing_if = "Option::is_none")] pub arr: Option<i64>,
    /// Hidden from the 2D canvas; operations still cut it (like `LoopData.hide`).
    #[serde(default, skip_serializing_if = "is_false")] pub hide: bool,
    /// Not cut: every operation leaves this instance out of the toolpath, the 3D simulation and the G-code, while it stays drawn
    /// (greyed, with a "not cut" mark). Like LightBurn's per-layer *Output* switch, and separate from `hide`, so a hidden instance is
    /// never skipped by accident and a skipped one is never invisible.
    #[serde(default, skip_serializing_if = "is_false")] pub skip: bool,
    /// Locked against move, rotate, mirror and delete.
    #[serde(default, skip_serializing_if = "is_false")] pub lock: bool,
}
```

`PartTabPt` stores a local `(x, y)` in mm rather than the bounding-box `(u, v)` of `TabPt`. Under an arbitrary rotation, an
axis-aligned bounding box changes shape. Transforming a local point by the instance's placement, then projecting onto the transformed
outline, is exact for every rotation and mirror.

### Transform, winding, start-point and tab rules (`src/parts.rs`)

For an instance with `(x, y, rot_deg, mirror)`:

1. **`to_world(inst, [lx, ly])`:**
   - mirror (`mx = if mirror { −lx } else { lx }`);
   - rotate counter-clockwise by `θ = rot_deg.to_radians()`;
   - translate by `(x, y)`;
   - round to 1/1000 mm integers when written into `LoopData.pts`.
2. **`to_local(inst, [wx, wy])`:** the inverse (subtract, rotate by `−θ`, mirror). In-place Part editing applies it to pointer
   positions and drag deltas only, never to every vertex, so points do not creep.
3. **Mirroring an instance in the world.**
   - Left to right about a vertical line through `c`: `mirror` toggles, `rot_deg = −rot_deg`, and the origin is mirrored about `c`.
   - Top to bottom about a horizontal line through `c`: `mirror` toggles, `rot_deg = 180° − rot_deg`, and the origin is mirrored about
     `c`.
   - Rotations are kept in `[0°, 360°)`.
4. **Winding.**
   - A mirrored instance reverses the point order of every closed shape, as `shapes::mirror_x` does, so climb and conventional
     milling stay physically right.
   - Open paths keep their order.
5. **Start point.** Measured again on the transformed shape, as `shapes::mirror_x` does since "Before the sprint", 4; never mapped by a
   formula.
6. **Shape metadata** (`rc`, `cr`, `el`, `pt`).
   - `cr` (circle) and `pt` (drill point) survive any placement.
   - `rc` (rectangle) and `el` (ellipse) survive when `rot_deg` is a multiple of 90° (within 1e-6°). Otherwise they are cleared, as a
     plain rotation clears them today.
7. **Manual tabs (`PartTabPt`) vs. auto tabs.**
   - `expand::for_cutting` projects `PartTabPt { op, s, x, y }` for an operation `o` **only** when `o.p.tabs && o.p.tab_pts.is_some()`
     (manual tab mode). When `o.p.tab_pts` is `None` (evenly spaced auto tabs) or `o.p.tabs` is `false`, `PartTabPt`s for `o` are
     ignored so an operation in auto mode is never silently switched to manual.
   - For each active `PartTabPt`, `expand::for_cutting` adds per non-skipped instance a `TabPt` on operation `op` anchored to the
     expanded shape. Its `(u, v)` is taken from `to_world([x, y])` and the expanded shape's bounding box.
   - Placing the first manual tab on any instance in **Operations** when `o.p.tab_pts` is `None` switches `o.p.tab_pts` to
     `Some(...)` and seeds existing top-level shapes of `o` via `auto_tabs` (and any other Part shapes of `o` with evenly spaced
     `PartTabPt`s) before adding the clicked tab, so no existing shape loses its tabs.
   - Placing or removing a tab on any instance converts the click with `to_local` and edits `PartDef.tabs`, so every sibling gets
     it, mirrored and rotated. Switching `o` back to auto tabs (`o.p.tab_pts = None`) leaves `PartTabPt`s inactive (or clears them
     on confirm).
8. **Inlay and plug on copies (1-instance allowed with explicit rules; >1 refused, decided).**
   - `parts::inlay_conflicts(&ProjectData) -> Vec<String>` refuses an Inlay pocket or plug operation that uses a shape of:
     - a Part with more than one non-skipped instance, or
     - a live grid array with more than one cell (decided 1 Dec 2026: the same rule for live arrays).
   - Each conflict is a note naming the operation and the Part or array:
     - *"Inlay on part 'Side panel' (3 instances): break the instances into shapes first (right-click → Break into shapes)."*
     - *"Inlay on a live array (6 copies): flatten the array first (Array → Flatten)."*
   - It is called at the start of `pieces::generate_parts` and of `toolpath::generate_cached_with`, on the project before it is
     expanded, and a conflict stops the export like any operation error.
   - `why::add_operation` greys out the Inlay buttons with the same reason while such a shape is selected.
   - **One non-skipped instance (decided 2 Dec 2026):** a Part with at most one non-skipped instance is allowed, with explicit
     placement and rebuild rules matching how plain top-level inlays work:
     - `shapes::add_inlay` on a `SelItem::PartShape` attaches `pocket_id` to the shape inside `PartDef.loops`, reads its world-space
       geometry on the single non-skipped instance through `expand::for_cutting`, mirrors it left to right about its bbox centre, and
       adds the plug shape(s) as top-level `LoopData` in `ProjectData.loops` (`w + 10.0` mm right of the instance's world bbox). The
       plug can then be dragged freely onto scrap stock or moved onto a `PlugPiece`, just like a plain inlay.
     - `shapes::put_plug_on_piece` reads the pocket's closed shapes through `expand::for_cutting` (instead of scanning only
       `d.loops`), so toggling *Cut plug from separate piece* always rebuilds the plug from the single instance's current transformed
       pocket geometry.
     - Editing the Part or moving/rotating that single instance afterwards leaves the independent plug where placed (as with plain
       inlays); duplicating or arraying the instance so a second non-skipped instance exists immediately triggers `inlay_conflicts`.
   - Main allows an inlay on a live array today, so this changes behaviour: the CHANGELOG says so.

### One expansion: live arrays and Parts (`src/expand.rs`, phase 7)

Manufacturing and 2D display/picking have opposite rules for `skip` vs. `hide`, so `src/expand.rs` shares **one internal transform
and array-composition core** (`expand_array_cell`, `expand_instance`: canonical placement, `parts::to_world`, winding reversal,
start-point re-measurement, and tab projection) behind two explicit entry points:

- **Manufacturing expansion — `expand::for_cutting(&ProjectData) -> Expanded`:**
  - Replaces `arrays::expand` in `generate_cached_with`, `checks::run`, `pieces::split`, `setupsheet::html`, `shapes::add_inlay` /
    `put_plug_on_piece`, `stale::stale_ops`, and the pipeline's `OpInput` / `OpKey`. `arrays::expand` goes; `arrays::cells`, `place`,
    `prune` and `flatten` stay.
  - A project with no live array, no instance and no layer operation comes back borrowed (`Cow::Borrowed`) and unchanged, keeping
    every existing golden byte for byte.
  - **Order:**
    1. Layer operations (phase 11).
    2. Live arrays make their copies cell by cell. A live `GridArray` may reference plain shapes, instances, or both; its `pitch`
       and mirror centre come from the joint world bounding box of all its originals (shapes and instances). A copy of a shape is a
       shape, as today. A copy of an instance is an instance whose placement is the cell's move and flips composed with the
       original's, kept canonical (rule 3). `arrays::prune` checks both `d.loops` and `d.instances`.
    3. Every non-skipped instance, real or from an array, is expanded into shapes by the shared transform rules above.
  - **`skip` vs. `hide`:** a **skipped** instance (`inst.skip == true`, and every live-array copy of a skipped instance) emits **no**
    shapes and **no** tabs. A **hidden** instance (`inst.hide == true`) and hidden layers/shapes are **still included** so hiding
    for visual declutter never changes G-code, checks, pieces, or the setup sheet.
  - **Clean, idempotent output:** expanded Part shapes have `l.grp = None` and `l.ug = None` (so group ids never collide or dangle
    across instances), and owned `Expanded.data` clears `parts`, `instances` and `arrays` (and `op.p.layers` in phase 11), so
    calling `expand::for_cutting` twice is idempotent and returns `Cow::Borrowed`.
- **Display / picking expansion — `expand::for_display(&ProjectData) -> DisplayExpanded`:**
  - Feeds the 2D canvas (drawing, hit-testing, box selection, hover highlights, badges) and replaces `arrays::copies`.
  - Calls the **exact same shared transform & array-composition core** as `for_cutting`, so displayed geometry, start points, and
    tabs never drift from cut geometry.
  - **`skip` vs. `hide`:** **includes** skipped instances (`inst.skip == true` and their array copies) with `ShapeRef.skipped = true`
    so the canvas draws them greyed with a "not cut" mark and keeps them selectable/editable (and un-skippable) in Design and
    Operations. **Excludes** hidden instances (`inst.hide == true`) and hidden shapes/layers from normal 2D drawing and picking
    (while object-list hover preview calls the same shared transform helper to draw a dashed outline, matching today's canvas).
- **Provenance-derived expanded ids (never sequential):**
  - Every synthetic shape produced by expansion gets an id with MSB `EXPANDED_ID` (`1 << 63`) derived deterministically from its
    provenance `(instance_id_or_0, arr_id_or_0, col, row, src_shape_id)` via a 63-bit hash (collision-probing only if two shapes in
    the same expansion ever hash alike) — **not** a project-wide sequential counter `k`.
  - Paired with `toolpath::cache::op_key`'s per-shape manual-tab normalization ("Shape ids"), adding, deleting, or skipping an
    instance of Part A (or changing live array A) never shifts ids or invalidates caches of unrelated operations (including
    operations with manual tabs).
  - Expanded ids are never saved, and flattening or breaking into shapes assigns real ids (`< EXPANDED_ID`).
- **Provenance.** Both `Expanded.provenance` and `DisplayExpanded` carry one `ShapeRef` per shape:

  ```rust
  pub struct ShapeRef {
      pub shape: u64,
      pub instance: Option<u64>,
      pub cell: Option<(i64, u32, u32)>,
      pub skipped: bool,
  }
  ```

  That is the original shape's id, the instance it came from, the array cell, and whether the instance (or its array original) is
  skipped. A click on a faded array copy or an instance (including a skipped one) maps back through it: to the original in
  **Design**, to the Part feature in **Operations**.
- **The Array tool on instances.**
  - Grid with *Live array* on makes a live array whose original is the instance. Flattening it makes real instances, not loose
    shapes.
  - Circle and Path modes, and Grid with *Live array* off, make instances directly.
  - On plain shapes the tool works as it does today.
- When every instance of a Part is skipped, its operations get the "no shapes" note naming the Part, and `checks::drawing` reports
  `AllSkipped`.

### Part operations and user flows

| Action | Trigger | Core behaviour (`src/parts.rs`, through `Document::edit`) |
|---|---|---|
| **Make Part** | `Edit → Make Part` (`Ctrl+Shift+P`), right-click menu, *Convert to Part* on an imported SVG/DXF card | Moves the selected top-level shapes (and the text/import `ShapeGroup`s they use) into a new `PartDef` centred at their joint bounding-box centre `(cx, cy)`. Converts their `TabPt`s to `PartTabPt`s, adds one instance at `(cx, cy)`, keeps every `ops` link and every id. One atomic `Kind::Both` undo step under both `Scope::All` and `Scope::Drawing` |
| **Duplicate Part** | `Ctrl+D`, `Edit → Duplicate`, Array tool | New instance(s) of the same Part, moved or turned; operations, tabs and start points follow. Grid with *Live array* on: a live array of the instance ("One expansion") |
| **Mirror / Mirror-copy** | `Modify → Mirror` (in place) and `Modify → Mirror copy` (keep the original), right-click menu, palette | On an instance: rule 3. Mirror-copy adds an instance mirrored about the line `gap / 2` beyond the selection's edge, as for plain shapes. On plain shapes: `mirror_selection` / `mirror_copy_selection` |
| **Nest on stock** | `Modify → Nest on the stock` (`nest.rs`) | Treats each instance as one rigid footprint and changes its `(x, y, rot_deg)` without breaking the link |
| **In-place Part edit** | Double-click an instance in **Design**, the *Edit part* button, or `Enter` | Opens `PartEditCtx { part, instance }` in **Design**. The canvas dims everything else and shows `"Editing part: <name> (N instances) [Done · Esc]"`. Drawing, selection, node, offset, combine and delete tools work on `PartDef.loops` through `to_local` / `to_world`, and all siblings redraw live |
| **Select a Part feature (Operations)** | Click a shape inside an instance in **Operations** | Selects `SelItem::PartShape { part, shape }` (several with `Shift+Click`). The feature is highlighted on every instance of the Part, with `"Part feature · N instances"` in the selection bar. Attaching or detaching operations, dragging the `S` start point and placing tabs edit the `PartDef` |
| **Skip cutting** | Scissors toggle on the instance's row in `Objects & Parts` (beside the eye and the lock), right-click → *Don't cut this instance* | Sets `PartInstance.skip`. The instance stays drawn (greyed, "not cut" mark) and selectable via `expand::for_display`, while `expand::for_cutting` omits it from every operation; the Export summary lists skipped instances. One undo step (`"Skip cutting Side panel #2"`) |
| **Make unique** | Right-click an instance → *Make unique*, or the `Objects & Parts` panel | Copies the `PartDef` with new ids (name `"<name> (copy)"`) and points the selected instance(s) at it. Operations stay attached |
| **Break into shapes** | Right-click an instance → *Break into shapes* | Replaces the instance with its expanded shapes (fresh ids) in `ProjectData.loops`, turns its active `PartTabPt`s into `TabPt`s, and copies `PartDef.groups` into `ProjectData.groups` with fresh group/`ug` ids (`TextSpec.path` is transformed when unmirrored; a mirrored text group drops `text` to plain outlines). One atomic `Kind::Both` undo step under both undo scopes |
| **Delete instance / Part** | `Del` on an instance or inside Part edit mode | `deps::impact` counts the instances left: deleting 1 of 3 notes `"<Op> loses 1 instance (2 remain)"`; deleting the last one warns that operations lose the Part and removes the orphaned `PartDef` |

### Selection (`src/selection.rs`)

From phase 1 the selection holds ids. Phase 7 makes its items typed:

```rust
pub enum SelItem {
    /// A top-level shape, by id.
    Shape(u64),
    /// A whole placed instance, by id: Design, and Operations with Arrange on.
    Instance(u64),
    /// A shape inside a Part, by the Part's and the shape's ids: Operations picking and in-place Part editing.
    PartShape { part: u64, shape: u64 },
}
```

- In **Design** (outside Part edit mode), `Shape` and `Instance` can be selected. Inside Part edit mode, the selection is scoped to
  `PartShape` of the Part being edited.
- In **Operations**, normal picking gives `Shape` and `PartShape`; Arrange gives `Instance` and `Shape`.
- A live-array copy selects its original.

## Part D (optional): operations by layer (phase 11)

LightBurn's way of working, adapted to CNC, where one outline often gets several operations (a pocket and a profile). A strict
"layer = operation" model cannot express that, so a layer adds shapes to an operation instead:

- `OpParams.layers: Vec<i64>` (JSON `layers`, skipped when empty): the operation also cuts every shape on these layers, including
  Part shapes on them. The explicit links (`LoopData.ops`) stay, and an operation's shapes are both together, each shape once.
  Drawing on the "Cut out" layer is then enough to have it cut out.
- `expand::for_cutting` step 0 adds the operation to the `ops` of every shape on its layers, in the expanded copy only. A hidden
  layer's shapes are still cut, as today.
- `ProjectData::cut_by(&LoopData) -> Vec<i64>` gives a shape's operations, explicit and by layer. `objects`, `deps`, `stale` and the
  used-by chips use it instead of `LoopData.ops` where they mean "cut by".
- In **Operations**, the `Layers` list shows which operations each layer feeds. An operation card gets a *Layers* row (a `Setting`
  shown for every kind that takes shapes).
- A new golden case `opt-layer-op`; no existing golden changes, since no project has `layers` set.

## Core & GUI module map

| Crate / module | Responsibility |
|---|---|
| `src/ids.rs` *(new)* | `normalize` (rejects `0`, `≥ EXPANDED_ID` and duplicates; clamps `sid < EXPANDED_ID`), `fresh`, `positions`; `EXPANDED_ID` lives in `expand.rs` |
| `src/document.rs` *(new, from `gui/src/app/`)* | `Document`: the project (private, no `&mut` or closure escape hatch), history, selection, `edit_ver`, `edit_snap`, `edit`, continuous steps (per-frame fingerprint + net-zero resolution), undo/redo (with `normalize` + `repair_refs` + `sel` pruning), view mutators (`set_active_op`, `set_hidden_ops`), narrow `sync_tools` / `sync_machine`, `take_scratch` / `restore_scratch`, `Changed { drawing, rest }` |
| `src/history.rs` | Exhaustive destructuring into drawing, rest and view; per-part fingerprinting; atomic `Kind::Both` undo/redo under both `Scope::All` and `Scope::Drawing`; `sid` never lowered |
| `src/model.rs` | `LoopData.id`, `ProjectData.sid`, `TabPt.s`; `OpParams.kind: OpKind`; `PartDef`, `PartInstance` (`mirror`, `arr`, `hide`, `skip`, `lock`), `PartTabPt`; `OpParams.layers` (phase 11) |
| `src/machines.rs` | `old_tab_note` beside `old_machine_note` |
| `src/workflow.rs` *(new)* | `Step`, `StepOf`, `step_for`, `generates`, `panels`, `canvas_policy` |
| `src/opkind.rs` *(new)* | `OpKind`, `Setting` (including `Corners`), `shows`, `why_off`, `range`, `default`, `group`, `on_change`, `settings` |
| `src/expand.rs` *(new)* | Shared transform & array-composition core behind `expand::for_cutting` (omits `skip`, keeps `hide`, idempotent) and `expand::for_display` (keeps `skip` tagged, omits `hide`); provenance-derived `EXPANDED_ID`s; `ShapeRef { shape, instance, cell, skipped }` |
| `src/parts.rs` *(new)* | `make_part`, `duplicate_instance`, `mirror_instances`, `make_unique`, `break_into_shapes`, `to_world` / `to_local`, `inlay_conflicts`, `part_bbox`, `cleanup_orphans` |
| `src/arrays.rs` | Cells, `place`, `prune` (loops + instances), `flatten`; originals and tabs by id; provenance-derived expanded ids; copies of instances; `expand` moved into `expand.rs` |
| `src/shapes.rs` | `mirror_copy_selection`; tabs by id (`tab_anchor`, `tab_resolve`, `tabs_copy`); `add_inlay` / `put_plug_on_piece` via `expand::for_cutting`; no `tabs_after_delete` |
| `src/checks.rs` | `checks::drawing` and its `Kind`s (`OutsideStock`, `StockExceedsMachine`, `NoOperation`, `OpenContour`, `EmptyOperation`, `AllSkipped`) |
| `src/toolpath/` | `Note` (phase 4); `cache::op_key` with ID-invariant per-shape manual-tab hashing (phase 1) and `expand::for_cutting` (phase 7); `inlay_conflicts` first |
| `src/selection.rs` | Ids; `SelItem`; units for groups and instances |
| `src/changes.rs` | Shapes matched by id; labels (`"Make Part"`, `"Mirror copy Side panel"`, `"Edit part Side panel"`, `"Skip cutting Side panel #2"`) |
| `src/objects.rs` | The `Objects & Parts` tree (instances with their features and a count, search, hide, skip, lock, rename) |
| `src/deps.rs` | What deleting an instance, or a shape inside a Part, takes from operations |
| `src/stale.rs` | On `expand::for_cutting` |
| `src/workspace.rs` | `step` (`"design"` / `"operations"` / `"export"`), `ops_split`, `export_tab`; no `view`, no `right_tab` |
| `gui/src/app/actions.rs` *(new)* | `ActionId`, `Action`, `ACTIONS`, `App::run_action`, `App::action_keyboard` (inside `gui/src/app/`, no `&mut App` allowlist growth) |
| `gui/src/app/doc_memos.rs` *(new)* | GUI-side `DocMemos` (`sel_memo`, `obj_count_memo`) kept in `gui/` when `Document` moves to core |
| `gui/src/csd.rs` | The header: menus, topbar Undo/Redo (`Scope::All`), project name, centred step switcher, Command Center button, step action, step-aware layout toggles, `☰` when narrow |
| `gui/src/main.rs` | No `viewtabs`; panels laid out per `Step`; generation only where `workflow::generates` |
| `gui/src/panels/` | Step-aware left panel; `Operations` right panel with cards asking `opkind`; `Export` right panel (`Export` / `G-code` / `Notes`); `bottom.rs` stays free of `&mut App` (no Undo/Redo) |
| `gui/src/canvas/` | `canvas_policy`, the Arrange toggle; floating palette keeps drawing-scope Undo/Redo; Part edit mode and live siblings; cross-instance highlight; clicks mapped through `expand::for_display` provenance |
| `gui/src/scenes.rs` | `PUTIACNC_STEP=design\|operations\|export`, `PUTIACNC_OPS_SPLIT=1`, `PUTIACNC_EDIT_PART=1`; no `PUTIACNC_VIEW` (kept in sync with `docs/testing.md` via `scenes_matches_testing_docs`) |

## Verification

Every phase runs these, as `AGENTS.md` asks:
- `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` (enforcing `#![deny(clippy::unwrap_used, clippy::expect_used)]` outside tests);
- `tests/docs_links.rs` and `gui/src/app_lint.rs`;
- the CLI flow with `putia-gcode` on `tests/data/` and `examples/projects/`, checking the exit code and the `note:` lines;
- for GUI phases, `scripts/shot.sh` and `scripts/shot-sweep.py`.

Goldens are checked with `git diff --stat main -- tests/golden tests/data`.

| Goal | Proof |
|---|---|
| 1 Shape ids | Ids unique and strictly in `1..EXPANDED_ID` after every edit kind and after loading corrupt `0` / `≥ EXPANDED_ID` / duplicate ids (unit tests and fuzz); `op_key` normalizes manual tabs per shape (cache-reuse test confirms unrelated shape/array edits do not invalidate manual-tab ops); the samples and `examples/projects/` round-trip with ids; programmatic `opt-manual-tabs` golden stays byte-identical; an old-format project loses its position-anchored tabs and gets the note; `changes` tests pass by id |
| 2 One writer | The every-field undo test runs through `Document::edit`; atomic `Kind::Both` undo/redo under both `Scope::Drawing` and `Scope::All` preserves manual tabs on Delete, Mirror, Rotate, Make Part and Break into shapes (no orphan `PartDef`, no doubled shapes, no residual split entry); continuous drag away-and-back bumps `edit_ver` per frame yet drops the net-zero undo step, preserves redo and restores `dirty()`; `undo`/`redo` repair dangling references and prune `sel`; `preview` scratch runs leave `Document` untouched; automatic sync uses only narrow `sync_tools` / `sync_machine` while user-initiated machine/library choices go through `Document::edit`; a lint test on `src/document.rs` forbids both `&mut ProjectData`/`&mut ProjectFile` accessors and any other mutation closure; `app_lint`'s `&mut App` allowlist does not grow |
| 3 Header switcher | `csd` layout tests at 1440, 960, 760 and 680 px in English, Italian and the pseudo-locale (including topbar Undo/Redo hiding order); screenshots of all three steps |
| 4 Stage chrome | `layout_tests` for `Design`, `Operations` (plain and split) and `Export` (all three tabs) in `en`, `it`, `pseudo`, mm and inches |
| 5 Quiet sketching | GUI test: edits in `Design` start no generation and keep the drawing warnings (`checks::drawing`) current; entering `Operations` or `Export` starts one at once |
| 6 Pick-safe Operations | GUI canvas test: a drag over a shape in `Operations` selects without moving `pts`; tabs, start points and clamps drag; `R` switches to `Design` and keeps the selection |
| 7 One action list | `menu.rs`, `commands.rs` and `shortcuts.rs` take every item from `ACTIONS` (a test reads them); the clash test; `disabled_lint` passes |
| 8 Cards ask the core | No `kind == ` in `gui/src/panels/` (test); the shown-rows fixture matches per kind and condition (including `Corners`); `disabled_lint`, `tips`, the dialog audit in mm and inches |
| 9 Mirror-copy | Unit tests: `ops`, tabs, start points, ids and groups of the copies, no overlap with the original, in both directions; a simulation test of identical mirrored cuts |
| 10 Linked Parts | Unit tests: `to_world` / `to_local` round trip at arbitrary rotations with and without the mirror; one encoding per placement; winding; start points; rotated and mirrored tabs (and auto-vs-manual tab mode); `expand::for_cutting` omits skipped instances and keeps hidden ones while `expand::for_display` keeps skipped instances visible/selectable (`skipped: true`) and hides hidden ones with bit-identical geometry on shared shapes; provenance-derived expanded ids + cache-reuse test (mutating/skipping Part A does not invalidate Op 2 on Part B with manual tabs); reserved-id validation on `PartDef`/`PartInstance`; Inlay on a two-instance Part and on a live array refused, on a one-instance Part allowed with top-level plug and `put_plug_on_piece` rebuild; `expand::for_cutting` idempotent (`Cow::Borrowed` on second call) with `grp`/`ug` cleared; a live grid of an instance (and mixed shape+instance grid) expands as the same instances placed by hand. A simulation test of a pocket-and-profile Part placed normal, turned 90° and mirrored. `putia-gcode` on a multi-instance fixture with `verify` and `crosscheck` passing |
| 11 In-place edit, cross-instance | GUI walkthrough: make a Part → duplicate and mirror-copy → Operations: attach Profile, Pocket and tabs → Design: double-click the mirrored instance → resize the pocket → undo, redo → both instances' toolpaths and simulation update the same; *Make unique* detaches one |
| 12 Core decides | `tests/independence.rs` extended: `src/toolpath/strategy/`, `src/post/`, `verify.rs`, `replay.rs` and `crosscheck.rs` import neither `parts`, `arrays` nor `expand`; the readers import neither `toolpath` nor `post` |
| 13 Existing projects | Existing goldens byte-identical in every phase (including `opt-manual-tabs`); authorized additions only (`opt-mirror-start`, `live-array`, `parts`, `opt-layer-op`, plus non-G-code fixtures `old_tab_anchors.project.json`, `op_card_rows.json`, `parts.project.json`); any unexpected existing-golden change requires explicit review and justification (`AGENTS.md`) |
| 14 Quality gates | `disabled_lint`, `tips`, `audit`, `fuzz` (extended with Part actions, step switching and continuous edits), `scenes_matches_testing_docs` and step-aware `scripts/shot-sweep.py` green |

By hand (the maintainer):
1. Walk through a real multi-part sign or cabinet-side job:
   - **Design**: import an SVG, Convert to Part, mirror-copy the left and right sides.
   - **Operations**: assign a pocket, a profile, tabs and clamps; check the `2D + 3D` split.
   - **Export**: scrub the 3D simulation, read the warnings, export the G-code.
2. Jump back to **Design**, double-click the mirrored side, move a hole, and undo and redo it. Jump to **Export** and check that both
   sides moved symmetrically and that the export passes `verify` and an air cut.

## Roadmap

**Prerequisites (satisfied on `app-architecture` @ `d3f08bd`):**
- [app-architecture](../app-architecture/spec.md) phases 0–6: **done** (atomic writes, jobs, Export from a snapshot, `Arc` relief,
  `edit_ver`, `scenes.rs`, `Document` and the `App` split into 8 parts, `unwrap_used` + `expect_used` denied).
- [toolpath-pipeline](../toolpath-pipeline/spec.md) phases 0–5: **done** (strategies, dressups, cache, cancellation, and corner
  relief `OpParams.corners`).
- "Before the sprint": items 2 (`tests/independence.rs`) and 3 (`AGENTS.md` / `ARCHITECTURE.md`) are **done**; phase 0 finishes
  item 1's `history.rs` placement & atomic `Kind::Both` fix and item 4 (mirror start points).

Only the pipeline's phase 6 (Bore) remains open; it lands after this sprint's phase 5 so Bore adds its `OpKind` and `Setting` rows
directly to the settings table.

| Phase | What | Gate | Effort | Status | PR |
|---|---|---|---|---|---|
| 0 | **Guards:** align `history.rs` placement (`relief`/`backdrop` → Drawing, `act`/`hidden_ops` → View) + atomic `Kind::Both` undo/redo + `tests/history_fields.rs`; mirror start points + `opt-mirror-start`; `live-array` golden; `--release` perf baseline | only history fix, mirror start-point fix, new tests and new goldens; existing goldens byte-identical | S | open | |
| 1 | **Shape ids:** `LoopData.id`, `sid`, `TabPt.s`, `src/ids.rs` (reserved-id validation); ID-invariant manual-tab `cache::op_key` + provenance expanded ids; selection, `changes`, live arrays and tabs by id; old tab anchors dropped with a note | existing goldens byte-identical (incl. `opt-manual-tabs`); cache-reuse & reserved-id tests; round trip; ids unique under fuzz; `--release` perf within `max(5%, 1.0 ms)` | M | open | |
| 2 | **The document in the core:** `src/document.rs` (`edit`, continuous steps with per-frame fingerprints + net-zero resolution, `undo`/`redo` ref repair, `Changed { drawing, rest }`, view mutators, narrow `sync_tools`/`sync_machine`, `take_scratch`/`restore_scratch`); `gui/src/app/doc_memos.rs`; history by drawing, rest and view; widgets commit copies | goldens and sample JSON unchanged; every-field, atomic-undo, net-zero-drag & ref-repair tests through `Document`; no `&mut` accessor or closure escape hatch; `--release` perf gate; `preview` and `app_lint` green | M–L | open | |
| 3 | **Three-step shell and the action list:** `src/workflow.rs`, the header with topbar Undo/Redo, `Ctrl+1/2/3`, `viewtabs` removed, step-scoped panels, `workspace.rs`, `prefs.rs`, `scenes.rs`, `shot-sweep.py`, `gui/src/app/actions.rs` | `layout_tests` in all three steps, languages and units; clash test; `&mut App` allowlist does not grow; goldens unchanged; screenshots | M–L | open | |
| 4 | **Stage ergonomics:** paused generation; typed `Output.notes`; `checks::drawing` (including `StockExceedsMachine`); badges and card notes; pick-safe canvas and Arrange; Machine/Stock chip and Clamps in `Operations`; the `Export` tab | paused-generation and pick-safe tests; `.notes.txt` goldens unchanged; walkthrough and screenshots | M | open | |
| 5 | **Cards ask the core:** `OpKind`, `src/opkind.rs` (including `Setting::Corners`), the card asking the table, defaults in the core | the shown-rows fixture; no `kind == ` in `gui/src/panels/`; goldens unchanged | M–L | done ([log](phase-5-cards.md)) | |
| 6 | **Mirror-copy** for plain shapes | unit and simulation tests; goldens unchanged | S | done ([log](phase-6-mirror-copy.md)) | |
| 7 | **Core Parts and one expansion:** `PartDef`, `PartInstance`, `PartTabPt`, `src/parts.rs`, `src/expand.rs` (`for_cutting` + `for_display` sharing transform core, provenance expanded ids), `SelItem`, `inlay_conflicts` (Parts and live arrays) + 1-instance inlay rules; generation, checks, pieces, setup sheet and CLI on it | unit, cache-reuse, atomic-undo, cut-vs-display, simulation, `verify`, `crosscheck` and `independence` tests; existing goldens byte-identical; new `parts` case | L | done ([log](phase-7-parts.md)) | |
| 8 | **Design step Part UX** | walkthrough and fuzz with Parts; screenshots of the list and the edit bar | L | done ([log](phase-8-design-parts.md)) | |
| 9 | **Operations step Part UX** | the end-to-end GUI and simulation test; screenshots | M | done ([log](phase-9-operations-parts.md)) | |
| 10 | **Polish** | CI and `shot-sweep.py` clean; no missing translations or tips | S–M | done ([log](phase-10-polish.md)) | |
| 11 | **Operations by layer (optional)** | `opt-layer-op`; no existing golden changed | M | done ([log](phase-11-layer-ops.md)) | |

S is about one session, M two or three, L more.

## Phases in detail

Each phase session reads this section, the design sections it points to, `AGENTS.md`, `ARCHITECTURE.md` and `docs/testing.md`, and
writes its log as `phase-<n>-<name>.md` in this folder (`docs/devlog/README.md`). Every phase runs the checks of "Verification".
Search for the named functions rather than relying on line numbers.

### Phase 0: guards (S)

**Changes**
- Finish "Before the sprint":
  - Item 1 (`src/history.rs`, already destructured in `a20fd9d`):
    - move `backdrop` and `relief` from `Rest` into `Drawing`; move `act` from `Rest` into `View`; stop overwriting `cur.hidden_ops`
      in `restore()`;
    - **preserve atomic compound undo/redo:** remove the `Kind::Both` splitting branch in `History::step` under `Scope::Drawing`, so
      any `Kind::Both` entry restores drawing and rest atomically and pushes a `Kind::Both` redo entry under both `Scope::All` and
      `Scope::Drawing` (while pure `Kind::Project` entries remain skipped by `Scope::Drawing`);
    - update the existing `src/history.rs` unit tests (replacing `the_toolbar_takes_back_the_whole_drawing_half_of_a_step_that_changed_both`
      with atomic `Kind::Both` undo/redo coverage) and add regression tests for Delete, Mirror, and Rotate of shapes with manual
      tabs undone and redone under **both** `Scope::Drawing` and `Scope::All` (verifying zero lost or mismatched tabs and no
      residual split entry on the stack).
  - Items 2 (`tests/independence.rs`) and 3 (`AGENTS.md`, `ARCHITECTURE.md`) are already done: verify `cargo test --test independence`
    passes.
  - Item 4 (`src/shapes.rs`): fix `mirror_x` and `mirror_y` to mirror `point_at_fraction(l, s)` and re-measure with `fraction_at`;
    add unit tests (square, rounded rectangle, irregular polygon in both directions) and golden case `opt-mirror-start` (with a row
    in `tests/golden/README.md`).
- `tests/history_fields.rs` (new). One case per `ProjectData` field, each changing that field alone; the list of cases is written as
  an exhaustive destructuring, so a new field breaks the test's build.
  - A drawing or rest field gives one undo step of its kind, and undo restores the old value.
  - A view field (`act`, `hidden_ops`) gives no step and is untouched by `restore`.
  - Today it calls `History::record` / `classify` / `step`; phase 2 switches it to `Document`.
- Golden case `live-array` in `tests/golden.rs` `cases()`, with a row in `tests/golden/README.md`.
  - A 2 × 2 live grid of a 40 × 30 mm rectangle with a profile (evenly spaced tabs) and a pocket.
  - The second column mirrored left to right, the rectangle with a start point.
  - It pins today's expansion before phases 1 and 7 touch it.
  - Record it **after** item 4 is in, or it pins the start-point bug.
- **Reproducible performance baseline:** run
  `cargo test -p putiacnc-gui --release frame_times_2d_at_scale -- --ignored --nocapture` three times back-to-back on the phase 0
  commit and record in the phase log: host CPU / environment, commit SHA, release ceilings pass (`5000 shapes` rest ≤ 33 ms,
  updating ≤ 40 ms, all selected ≤ 40 ms), and the median-of-3 medians (and p95) for 5,000 shapes (`at rest`, `updating`,
  `all selected`).

**Gate:** only the `history.rs` placement + atomic `Kind::Both` fix, the mirror start-point fix, new tests and the two authorized
new golden cases (`opt-mirror-start`, `live-array`); all existing goldens remain byte-identical (any unexpected existing-golden
change requires line-by-line review and an explicit exception per `AGENTS.md`); everything green.

### Phase 1: shape ids (M)

Design: "Shape ids".

**Changes (core)**
- `src/model.rs`:
  - `LoopData.id: u64` and `ProjectData.sid: u64`, both `#[serde(default, skip_serializing_if = "is_zero_u64")]` (a new helper
    beside `is_zero` and `is_false`);
  - `TabPt { s: u64, u: f64, v: f64 }`, with `#[serde(default)]` on `s`.
- `src/history.rs`: place `sid` in `Drawing`; `restore` keeps `cur.sid = cur.sid.max(snap.sid)` so undo never lowers `sid`. Update
  `tests/history_fields.rs`.
- `src/ids.rs` (new): `normalize`, `fresh`, `positions`, with unit tests covering `0`, reserved ids `≥ EXPANDED_ID` (`EXPANDED_ID`,
  `u64::MAX`), `sid ≥ EXPANDED_ID`, duplicates, `sid` raised and clamped strictly below `EXPANDED_ID`, and deterministic list order.
- `src/lib.rs` `load_project`: call `ids::normalize` and `shapes::repair_refs` after parsing.
- `src/machines.rs`: `old_tab_note(json)`, which reads `ops[].p.tabPts[]` entries with `l` and no `s`, and names their operations
  (`objects::operation_name`).
- `src/shapes.rs`:
  - `tab_anchor(loops, id, p)`, `tab_resolve(loops, op, t)` by id;
  - `tab_positions`, `rotate_selection` and `mirror_selection` take `&BTreeSet<u64>`;
  - `repair_refs` by id (dropping tabs whose `s` is `0`, `≥ EXPANDED_ID`, or missing from `loops`);
  - `tabs_copy(ops, from: u64, to: u64)`; `tabs_after_delete` removed;
  - `GroupCopies::apply` sets `id = 0`.
  - Duplicate, array flatten, booleans and offsets call `ids::fresh` for every copy whose tabs they copy, and leave the rest to
    `normalize`.
- `src/toolpath/cache.rs` (`op_key`): clear `params.tab_pts` before hashing `params` (keeping a `has_manual_tabs: bool` tag so
  `None` and `Some([])` stay distinct), and for each shape `l` of `o` when `has_manual_tabs` is true, hash `stale::cut_part(l)`
  paired with the `(u, v)` coordinates of the operation's `TabPt`s anchored to `l.id` (never hashing `l.id` or `t.s` directly).
- `src/arrays.rs`: `Copy.src: u64`; `originals` returns ids; `push_copies` maps tabs by id; expanded copies get provenance-derived
  ids with `EXPANDED_ID` MSB set from `(0, arr_id, col, row, src_id)` (`EXPANDED_ID` defined here for now, moved to `expand.rs` in
  phase 7); `flatten` returns the new real ids.
- `src/changes.rs`: match by id (`match_shapes` keeps its signature and pairs equal ids; the alignment goes); `Change.shape` and
  `Change.was` are ids.
- `selection.rs`, `why.rs`, `objects.rs`, `deps.rs`, `multiop.rs`, `stale.rs` (no change to `cut_part`) and whatever else the
  compiler names: ids where a shape is kept, `ids::positions` where positions are needed.

**Changes (GUI)**
- `Document` / `CanvasState` / `Chrome`: `doc.sel: BTreeSet<u64>`, `canvas.node_edit: Option<u64>`,
  `ui.delete_ask: Option<BTreeSet<u64>>`, `canvas.rot_sel: BTreeSet<u64>`, `Drag::Start { id }`. Use a rename script, kept in the log.
- `gui/src/app/files.rs` `open`: show `old_tab_note` in the banner as a warning.
- `src/bin/putia-gcode.rs`: print it as a `note:` line, beside `old_machine_note`.

**Tests**
- `tests/ids.rs`: random edits through the core functions (as `gui/src/fuzz.rs` does in the app) keep ids unique and strictly in
  `1..EXPANDED_ID`; loading JSON with `id = 0`, `id = EXPANDED_ID`, `id = u64::MAX`, duplicates, and `sid ≥ EXPANDED_ID` normalizes
  cleanly.
- **Cache-reuse regression tests (`src/toolpath/cache.rs`):**
  - reordering, adding, or deleting shapes of Op 1 — or changing live array 1's copy count — does **not** change `op_key` for Op 2
    when Op 2 has manual tabs (both on plain shapes and on live array 2), and `generate_cached_with` hits cache for Op 2
    (`prepare_hits >= 1`, `plan_hits >= 1`);
  - moving/adding/removing a manual tab on Op 2, or toggling Op 2 between `tab_pts: None` and `Some(vec![])`, **does** change
    `op_key`.
- Round trip: every sample and `examples/projects/*.project.json` saved and read back keeps its ids.
- New fixture `tests/data/old_tab_anchors.project.json`: a profile with two manual tabs written with `l`. It loads without tabs,
  `old_tab_note` names the profile, and `putia-gcode` prints the note and exits 0.
- `changes`: shapes reordered give no "moved", "added" or "removed".
- `tests/tabs.rs` updated for `TabPt.s`; update `tests/golden.rs`'s programmatic manual-tab case (`manual_tabs` /
  `opt-manual-tabs`, which constructs `TabPt` via `shapes::tab_anchor` in Rust) to normalize shape ids and call id-based
  `tab_anchor`, plus all other `TabPt` literals across src, gui and tests.

**Gate**
- Existing goldens byte-identical: `git diff --stat main -- tests/golden tests/data` shows **only** the new
  `tests/data/old_tab_anchors.project.json` fixture; all dialects of `opt-manual-tabs` remain byte-identical (no serialized
  `tests/data/*.project.json` fixture had `tabPts`).
- **Reproducible `--release` perf gate:** run `cargo test -p putiacnc-gui --release frame_times_2d_at_scale -- --ignored --nocapture`
  3 times back-to-back on the phase 0 commit and on the phase 1 commit on the same machine; release ceilings pass and each
  5,000-shape median (`at rest`, `updating`, `all selected`) stays within `max(5%, 1.0 ms)` of the same-machine phase 0 baseline.
- The screenshot sweep identical.
- `fuzz`, `audit`, `walkthrough` and the layout tests green.

**Not in this phase:** `SelItem` (phase 7); moving `Document` (phase 2).

**Traps**
- Give a copy its id before copying its tabs.
- Never look up an id inside a loop over the selection: use `ids::positions`, since 5,000 selected shapes would make it quadratic.
- `saved_data` (the comparison window) must be taken after `normalize`, or every shape of an old file reads as changed.

### Phase 2: the document in the core (M–L)

Design: "The document in the core", "Drawing, rest and view", "Continuous steps".

**Changes (core)**
- `src/document.rs` (new) with the API above (`edit`, `edit_continuous`, `end_continuous`, `undo`, `redo`, `set_active_op`,
  `set_hidden_ops`, `toggle_hidden_op`, narrow `sync_tools` / `sync_machine`, `take_scratch`, `restore_scratch`, `edit_snapshot`,
  `clear_dirty`, `mark_dirty`, `mark_saved`, `Changed { drawing, rest }`). The `file: ProjectFile` field is private and has no
  `&mut` accessor and no unrestricted mutation closure, not even for tests. History, selection, `edit_ver`, `edit_snap`, the path,
  `modified` and `saved` move here from `gui/src/app/document.rs`.
  - `edit_continuous` uses zero-allocation per-part fingerprints (`history::part_fingerprints`) for per-frame `Changed` and
    monotonic `edit_ver` invalidation, and `end_continuous` resolves net-zero gestures via exact `drawing_eq`/`rest_eq` (dropping
    empty steps, preserving `hist.redo`, and restoring `modified` to `before_modified`).
  - `undo` and `redo` close any open continuous step, run `ids::normalize` (preserving `sid`) and `shapes::repair_refs`, and prune
    `self.sel` to surviving ids.
- `src/history.rs`:
  - `parts` (`drawing_eq`, `rest_eq`), `part_fingerprints`, and `restore` use exhaustive destructuring; keep atomic `Kind::Both`
    undo/redo under both scopes, `sid` never lowered, and view fields untouched.
  - `classify` stays for steps the History window has not named.

**Changes (GUI)**
- `gui/src/app/doc_memos.rs` (new, replacing `gui/src/app/document.rs`): holds `DocMemos` (`sel_memo`, `obj_count_memo`) keyed on
  `doc.edit_ver()` and `doc.selection()`, keeping `gui/src/memo.rs` in `gui/`.
- `gui/src/app_lint.rs`: update `document_has_no_egui` to check `src/document.rs` (or retire it since `putiacnc-core` has no egui
  dependency).
- `App::edit` / `App::edit_continuous` wrappers and `App::after_edit(&Changed)`, holding `touch()`'s reactions (suppressed while in a
  `preview` scratch run). Remove:
  - `touch()`;
  - `run_tool`'s snapshot and comparison (its message handling stays);
  - every `hist.record*` / `push_named` / `name_last` call.
- Distinguish automatic synchronization from user-initiated edits:
  - `gui/src/preview.rs`: migrate `App::preview` to `doc.take_scratch()` / `doc.restore_scratch(orig)`.
  - Automatic library/machine syncs (`sync_tools`, `apply_lib_tools`, `tools_edited`, `sync_machine`, `apply_machine_job`,
    `machine_edited`, `after_history`, first-run `setup.rs`): migrate to narrow `doc.sync_tools(...)` / `doc.sync_machine(...)`.
  - User-initiated project edits (`set_machine`, `answer_post_question(KeepProject)`, and `after_lib_switch` / tool deletion in
    `gui/src/toolmgr.rs` when `ops` are reassigned): route through `App::edit` so they are undoable (with `after_history`
    re-applying external library tools/machines via `sync_tools` / `sync_machine` afterwards).
  - Op-card selection and 3D eye/Solo toggles: migrate to `doc.set_active_op` / `doc.set_hidden_ops` / `doc.toggle_hidden_op`.
- Every remaining write to the project goes through `App::edit` / `App::edit_continuous`. The compiler lists every call site.
  - Canvas drags and continuous widgets use `edit_continuous`.
  - Main's frame calls `doc.end_continuous()` where it clears `hist.open` today.
- Widgets edit a copy: the operations panel, the stock card, the layers and objects lists, and each tool window's Apply.
- Scenes, recovery, open, new and samples build a `ProjectFile` and call `Document::new`.

**Tests**
- `document.rs` unit tests:
  - an edit that changes nothing records no step and keeps `edit_ver`;
  - **continuous edit semantics:**
    - multi-frame drag that ends moved merges into one undo step (`dirty() == true`, undo restores original);
    - **drag away and back to original position:** `edit_ver` increments monotonically and `Changed.drawing` is `true` on both
      outward and return frames; after `end_continuous()`, 0 undo steps are added, existing `redo` stack is preserved, `dirty()`
      reverts to `false` (if clean before drag), and `edit_ver` stays monotonic;
    - discrete `edit()` (or `undo()` / `redo()`) while a continuous step is open closes the continuous step cleanly first;
  - **atomic compound undo/redo through `Document`:** Delete, Mirror, and Rotate of shapes with manual tabs undone and redone under
    **both** `Scope::Drawing` and `Scope::All` preserve manual tabs intact after `repair_refs`, with no residual split entry;
  - **reference repair after undo/redo:** cross-scope scenario (e.g., delete op under `Scope::All`, then undo/redo a drawing step
    under `Scope::Drawing`) repairs dangling `l.ops`, `tab_pts`, and `arrays`, prunes `doc.sel`, and keeps `act`/`hidden_ops` valid;
  - a drawing undo restores drawing fields only and keeps view fields (`act`, `hidden_ops`);
  - `sid` is never lowered;
  - `set_active_op` / `toggle_hidden_op` record no undo step and leave `edit_ver` and `dirty` unchanged;
  - `sync_tools` / `sync_machine` bump `edit_ver` iff changed, set `dirty` only when `mark_dirty_if_changed && changed`, and record
    no undo step;
  - `take_scratch` / `restore_scratch` leaves `hist`, `edit_ver`, `dirty`, `sel` and `data` untouched.
- `tests/history_fields.rs` through `Document`.
- Static lint test reading `src/document.rs`: fails on any `pub fn` returning `&mut ProjectData` or `&mut ProjectFile`, **and**
  fails on any `pub fn` taking a closure over `&mut ProjectData` or `&mut ProjectFile` other than `edit` and `edit_continuous`.
- **Reproducible `--release` perf check:** back-to-back `frame_times_2d_at_scale -- --ignored --nocapture` (3 reps, same machine,
  medians within `max(5%, 1.0 ms)` of phase 1) plus a 20-frame continuous-drag check on 5,000 shapes through
  `Document::edit_continuous` (confirming one clone per gesture).
- The CLI flow unchanged.

**Gate**
- Goldens unchanged; the sample projects' JSON unchanged.
- `fuzz`, `audit`, `walkthrough`, `app_lint` and the layout tests green.
- The `&mut App` allowlist does not grow; the sweep identical; `--release` perf check passes.

**Not in this phase:** paused generation (phase 4).

**Traps**
- The History window shows `doc.history()` labels. A step `edit` named stays named; an unnamed one is named by `changes::label` as
  today.
- Recovery reads `doc.file()`.
- `Document` holds no egui type.

### Phase 3: three-step shell and the action list (M–L)

Design: "Header bar", "Panels, canvas and bars per step", "One action list".

**Changes (core)**
- `src/workflow.rs` (new):
  - `Step { Design, Operations, Export }`, with `as_str` / `parse` (unknown → `Design`);
  - `StepOf { Design, Operations, Export, Any }`;
  - `step_for(of: StepOf, now: Step) -> Option<Step>` (`Some` when the action belongs to another step);
  - `generates(step) -> bool` (`false` for `Design`, used from phase 4);
  - `panels(step) -> (left: bool, right: bool)`.
  - Unit tests for each.
- `src/workspace.rs`: `step`, `ops_split`, `export_tab`; `view` and `right_tab` removed. An old `workspaces.json` opens in Design and
  is not converted.

**Changes (GUI)**
- `gui/src/app/actions.rs` (new, inside `gui/src/app/`): `ActionId`, `Action`, `ACTIONS`, `App::run_action`, `App::action_keyboard`.
  - Every menu item, palette command, right-click entry, topbar Undo/Redo, step action and global key is an entry.
  - The step actions (`StepDesign`, `StepOperations`, `StepExport` on `Ctrl+1/2/3`) and `Generate` are new.
  - `Action.why` returns already-translated `Option<String>`; shared `action_menu_item` / `action_button` / `action_icon_button`
    helpers wire `.on_disabled_hover_text` so `disabled_lint.rs` stays green.
- `panels/menu.rs`, `commands.rs`, `shortcuts.rs`, the right-click menu and `tour.rs` read `ACTIONS`. The `Command` enum,
  `commands::execute` (remove its stale entry from `app_lint.rs`'s allowlist!) and `commands::keyboard` go. `canvas::handle_keys`
  keeps only keys that act inside a drag or a mode.
- `csd.rs`: the header (menus, topbar Undo/Redo `Scope::All`, project name, centred step switcher with badges, Command Center
  button, step action, step-aware layout toggles, `☰` below about 760 px), with the hiding order of "Header bar".
- `panels/bottom.rs`: keeps its non-`&mut App` signature (`&mut CanvasState, &mut Chrome`), no Undo/Redo; draws per-step view
  toggles and 3D playback (floating palette in `canvas/palette.rs` keeps drawing-scope Undo/Redo).
- `main.rs`:
  - the `viewtabs` panel removed;
  - side panels from `workflow::panels` and the user's toggles;
  - the central panel by step (Design: canvas; Operations: canvas, plus the 3D split when `ops_split`; Export: 3D).
- `view3d::ViewTab` removed from `main.rs`, `app/mod.rs` (`show_in_3d`), `app/chrome.rs`, `app/session.rs` (`load_sample` →
  `Step::Export` + `Notes` tab, `apply_prefs`), `checkui.rs` (`show_in_3d`), `panels/bottom.rs`, `panels/menu.rs`, `panels/mod.rs`,
  `panels/project.rs`, `perf.rs`, `prefs.rs` (`right_tab` → `export_tab`), `scenes.rs`, `tour.rs`, `view3d.rs` (including
  `split_layout_tests`), `viewcube.rs` and `wsui.rs`.
- Right panel by step: Operations shows the Operations content; Export shows the tabs `Export` · `G-code` · `Notes`. In this phase
  the `Export` tab holds the summary and the buttons; phase 4 completes it.
- `scenes.rs`: `PUTIACNC_STEP` and `PUTIACNC_OPS_SPLIT`; `PUTIACNC_VIEW` removed. Update `docs/testing.md` (checked by
  `scenes_matches_testing_docs`) and `scripts/shot-sweep.py` (update states from `PUTIACNC_VIEW` to `PUTIACNC_STEP` and make
  `problems()` step-aware so Design expects left panel only, Operations both, Export right panel only).

**Tests**
- `workflow` unit tests.
- The shortcut-clash test over `ACTIONS`.
- A test that reads `menu.rs` and `commands.rs` and fails on an item not built from an `ActionId`.
- `csd` width tests at 1440, 960, 760 and 680 px in `en`, `it` and `pseudo`.
- `layout_tests` per step.
- Workspace round trip with `step`.

**Gate:** goldens unchanged; `app_lint` allowlist shrunk (not grown); `disabled_lint` and `scenes_matches_testing_docs` green;
screenshots of the three steps in the log; sweep references updated for the windows that changed (listed in the log).

**Traps**
- The tour's steps point at panels that may now be hidden: the tour switches step first (`tour.rs`).
- `layout_tests` builds panels for every kind of operation; give it the step.

### Phase 4: stage ergonomics (M)

Design: "Details of each step", "Messages and drawing checks".

**Changes**
- **Paused generation.**
  - `App::after_edit` in Design marks stale, sets `Cancel` on the running job and sets `gen_deferred`. The frame starts generation
    only when `workflow::generates(step)`.
  - Entering Operations or Export with stale toolpaths starts one at once.
  - `Ctrl+E` or Setup sheet in Design starts one; the export window waits, as app-architecture phase 2b made it.
- **Typed generator notes** (`Output.notes: Vec<Note>`, "Messages and drawing checks"). The golden writer writes `text`, so
  `.notes.txt` files do not change.
- **`checks::drawing`** with its `Kind`s (`OutsideStock`, `StockExceedsMachine`, `NoOperation`, `OpenContour`, `EmptyOperation`);
  the outside-stock and stock-exceeds-machine tests moved out of `generate_cached_with` into functions both use. Shown in Design
  (left panel top, canvas marks), recomputed per `edit_ver`.
- **`workflow::canvas_policy(step, arrange, mode) -> CanvasPolicy`** with `move_shapes`, `draw`, `edit_points`, `tabs`,
  `start_points` and `clamps`. The canvas asks it before starting a drag. The Arrange toggle (`A`, action `Arrange`) sits in the
  Operations bottom bar.
- **Operations left panel:** the Machine & Stock chip (*Edit in Design* switches step and unfolds Stock), Clamps moved from Design,
  Objects & Parts, Layers.
- **Export tab:** the operations list (read-only, eye, Solo, edit → Operations), the checks list, `summary::describe` with the WCS
  picker and plug-piece selector, and the Export and Setup sheet buttons.
- **Badges:** Operations (stale dot, spinner) and Export (warning count). Operation cards show their notes by `op`.

**Tests**
- A GUI test: edits in Design start 0 jobs and keep the drawing warnings current; switching to Operations starts 1.
- The pick-safe canvas test.
- `checks::drawing` unit tests (including `StockExceedsMachine`).
- `Toolpaths::add_setting_warnings` in Italian, reading `op` and `level`.

**Gate:** goldens (including `.notes.txt`) unchanged; walkthrough; screenshots of the three steps with warnings.

### Phase 5: cards ask the core (M–L)

Design: "Operation cards from the core".

**Changes**
- **First commit: fixture only.** Instrument today's card (`gui/src/panels/project.rs`) to record, per kind, the rows it draws into
  `tests/data/op_card_rows.json`. Record one entry per combination of:
  - second tool set or not;
  - helix, tabs, ramp, corner relief (`corners`) and finishing pass on or off;
  - trochoidal or adaptive;
  - relief steps;
  - a hatch for Draw.

  Nothing else changes in this commit.
- **`OpKind` in `src/opkind.rs`;** `OpParams.kind: OpKind`. Every `kind == "…"` in core, GUI and tests moves to the enum, guided by
  the compiler. Add `OpKind::Plug` to `layout_tests::KINDS` so all 11 kinds are covered.
- **`Setting`** (including `Setting::Corners`) and the functions of "Operation cards from the core". The defaults and follow-ups the
  card set itself (such as `p.flat` at `project.rs:1025`) move to `opkind::default` and `opkind::on_change`.
- **The card** asks `shows`, `why_off`, `range` and `on_change`. Its layout and drawing code stay.

**Tests**
- The fixture test: the table's `shows` against `op_card_rows.json`, per kind and combination.
- No `kind == ` in `gui/src/panels/` (test).
- `on_change` unit tests.
- Loading a project with an unknown type fails with its name.

**Gate:** goldens unchanged; the dialog audit in mm and inches; screenshots of every kind's card identical to phase 4, with any
difference explained in the log.

**Trap:** `OpKind` changes the JSON of nothing. Check that every golden project and sample still loads, and that the sample
projects' JSON is unchanged.

### Phase 6: mirror-copy (S)

Design: "Mirror-copy".

**Changes:** `shapes::mirror_copy_selection`; actions `MirrorCopyX` and `MirrorCopyY` in the Modify menu, the right-click menu and
the palette.

**Tests:** unit tests (the copies' `ops`, tabs, start points, ids and groups; no overlap with the original); a simulation test that
the mirrored copy's cuts are the mirror image of the original's.

**Gate:** goldens unchanged; a screenshot.

### Phase 7: core Parts and one expansion (L)

Design: "Data model", "Transform, winding, start-point and tab rules", "One expansion", "Selection".

**Changes**
- `src/model.rs`: the Part types; `parts` and `instances` on `ProjectData`, placed in the drawing part of `history.rs` (the build
  fails until they are).
- `src/parts.rs`: every function of the module map, with unit tests (including *Break into shapes* copying `PartDef.groups` with
  fresh group/`ug` ids and handling `TextSpec` on rigid vs. mirrored instances).
- `src/expand.rs`: shared internal transform & array-composition core behind `expand::for_cutting` (manufacturing) and
  `expand::for_display` (2D display & picking), `Expanded`, `DisplayExpanded`, `ShapeRef { shape, instance, cell, skipped }`, and
  `EXPANDED_ID`.
  - Switch manufacturing callers to `expand::for_cutting`: `generate_cached_with`, `checks::run`, `pieces::split`,
    `setupsheet::html`, `shapes::add_inlay` / `put_plug_on_piece`, `stale::stale_ops`, and the pipeline's `OpInput` / `OpKey`.
    Remove `arrays::expand`.
  - Switch 2D display/picking callers (and live-array copy rendering) to `expand::for_display`, replacing `arrays::copies`.
  - Manufacturing (`for_cutting`) omits `inst.skip` (and array copies of skipped instances) and **includes** `inst.hide` and hidden
    layers/shapes. Display (`for_display`) **includes** `inst.skip` (with `ShapeRef.skipped = true`, drawn greyed with a "not cut"
    mark and selectable) and excludes `inst.hide` and hidden layers/shapes from normal drawing/picking.
  - Assign synthetic expanded ids deterministically from provenance `(instance_id_or_0, arr_id_or_0, col, row, src_shape_id)` with
    `EXPANDED_ID` MSB set (never a project-wide sequential counter).
  - Project `PartTabPt`s in `for_cutting` only when `o.p.tabs && o.p.tab_pts.is_some()`.
  - Clear `grp`/`ug` on expanded Part shapes and clear `parts`/`instances`/`arrays` in owned `Expanded.data` so repeated
    `expand::for_cutting` calls are idempotent (`Cow::Borrowed`).
  - Update `arrays::prune` for `d.instances` and support mixed shape + instance live `GridArray`s (joint world bbox for `pitch`
    and mirror centre).
- `parts::inlay_conflicts` called first in `pieces::generate_parts` and `toolpath::generate_cached_with`; `why::add_operation`
  greys the Inlay buttons. Update `shapes::add_inlay` and `shapes::put_plug_on_piece` to read pocket shapes through
  `expand::for_cutting` so a 1-instance Part's top-level plug places beside that instance (or rebuilds onto a `PlugPiece`).
- `ids::normalize` covers `PartDef.id`, `PartDef.loops[].id` and `PartInstance.id` (rejecting `0`, `≥ EXPANDED_ID`, and duplicates,
  and clamping `sid < EXPANDED_ID`). `shapes::repair_refs` prunes dangling `PartInstance.part`, `PartTabPt` and orphan `PartDef`s.
- `selection::SelItem`: `Document`'s selection becomes `BTreeSet<SelItem>`.
- `deps`, `objects`, `changes` (labels) and `why` for instances.
- Extend `tests/independence.rs` so `src/toolpath/strategy/`, `src/post/`, `verify.rs`, `replay.rs` and `crosscheck.rs` cannot
  import `parts`, `arrays` or `expand`.
- New fixture `tests/data/parts.project.json`: a Part with a profile, a pocket and two holes; three instances (normal, 90°, mirrored);
  a live grid of an instance.

**Tests**
- The unit list of Verification goal 10:
  - **Manufacturing vs. display expansion:** skipped instances (and array copies of skipped instances) produce 0 shapes / 0 tabs /
    0 moves in `expand::for_cutting` while remaining present and selectable (`skipped: true`) in `expand::for_display`; hidden
    instances (`inst.hide == true`) and hidden layers are still manufactured identically by `for_cutting` and excluded from normal
    drawing/picking in `for_display`; non-skipped non-hidden shapes have bit-identical `pts`, winding and `start` across both modes.
  - **Cache-reuse regression test (`src/toolpath/cache.rs`):** adding, deleting, moving, or toggling `skip` on an instance of
    Part A does **not** change `op_key` for Op 2 cutting Part B (with manual tabs in `PartDef.tabs`), and `generate_cached_with`
    reuses Op 2's cached `Prepared` and `Planned` entries (`prepare_hits >= 1`, `plan_hits >= 1`).
  - **Atomic compound undo/redo through `Document`:** *Make Part* and *Break into shapes* on shapes carrying manual tabs undone and
    redone under **both** `Scope::Drawing` and `Scope::All` preserve every manual tab, leave no orphan `PartDef`, no doubled
    shapes, and no residual split entry.
  - **Reserved-id validation:** loading JSON with `0` or `≥ EXPANDED_ID` on `PartDef.id`, `PartDef.loops[].id`, `PartInstance.id`
    or `sid` normalizes cleanly to `1..EXPANDED_ID`.
  - 1-instance Part inlay + `put_plug_on_piece`, `PartTabPt` auto-vs-manual mode, `expand::for_cutting` idempotency and group
    clearing, mixed shape+instance live arrays, and *Break into shapes* with text groups.
- Inlay on a live array refused, with its note. Add a CHANGELOG line: *a project with an inlay on a live array no longer exports
  until the array is flattened*.
- `putia-gcode` on the fixture: exit 0, `verify` and `crosscheck` pass.

**Gate**
- Existing goldens byte-identical.
- A new golden case `parts` (the fixture) in every dialect.
- The `live-array` case unchanged.
- `tests/independence.rs` green.

**Traps**
- Canonical placement: compose the array cell's flips with the instance's, then bring the result to one `mirror` flag and a rotation
  in `[0°, 360°)`.
- Expanded ids must never reach a saved file. Test: save after an expansion, and expect no id at or above `EXPANDED_ID`.
- Do not populate `o.p.tab_pts = Some(...)` during `expand` for an op in auto tab mode (`o.p.tab_pts == None`), or non-Part shapes
  in that op silently lose their auto tabs.

### Phase 8: Design step Part UX (L)

Design: "Part operations and user flows" (Design rows).

**Changes**
- Make Part (`Ctrl+Shift+P`), *Convert to Part* on imported groups, Duplicate / Mirror-copy / Array / Nest on instances.
- The `Objects & Parts` tree: instances with a count, features, eye, lock and scissors; search; rename.
- *Make unique*, *Break into shapes*.
- In-place Part edit mode: the `PartEditCtx` in `CanvasState`, the edit bar, dimming, live siblings, and tools routed through
  `to_local` / `to_world`.
- `scenes.rs`: add `PUTIACNC_EDIT_PART=1` and document it in `docs/testing.md` (`scenes_matches_testing_docs`).
- Every action is an entry of `ACTIONS`.

**Tests:** the walkthrough with Parts; `fuzz` extended with the Part actions; `scenes_matches_testing_docs`.

**Gate:** screenshots of the list and the edit bar; sweep.

### Phase 9: Operations step Part UX (M)

Design: "Part operations and user flows" (Operations rows).

**Changes**
- Cross-instance selection (`SelItem::PartShape`) and highlight.
- Attaching and detaching operations on Part features.
- Tabs (seeding existing top-level/Part shapes when switching from auto to manual) and start points on any instance, through
  `to_local`, edited in the `PartDef`.
- Hover links; delete warnings (`deps::impact`).

**Tests:** the end-to-end GUI and simulation test of Verification goal 11.

**Gate:** screenshots; sweep.

### Phase 10: polish (S–M)

**Changes**
- The narrow header, checked in Italian down to 680 px.
- The quick tour rewritten for the three steps.
- The palette and the shortcut window complete from `ACTIONS`.
- Italian translations of every new text (`docs/translating.md`); hover help (`tips`) and greyed-out reasons (`disabled_lint`) for
  every new control.
- The full `shot-sweep.py`, `audit` and `fuzz`.
- `ARCHITECTURE.md` updated for every module this sprint added.

**Gate:** CI and the sweep clean; no missing translation or hover help.

### Phase 11: operations by layer (optional, M)

Design: "Part D".

**Changes**
- `OpParams.layers`.
- `expand::for_cutting` step 0.
- `ProjectData::cut_by`, used by `objects`, `deps`, `stale` and the used-by chips.
- The *Layers* `Setting` and card row.
- The Layers list in Operations showing the operations each layer feeds.

**Tests:** unit tests (a shape on a layer and attached explicitly is cut once; a hidden layer is still cut); the golden case
`opt-layer-op`.

**Gate:** no existing golden changed.

## Risks and decisions

| Risk | Impact | Mitigation |
|---|---|---|
| Shape ids touch the selection (345 uses in 39 GUI files) | Merge conflicts; a missed index | After app-architecture's `App` split, no other GUI phase open; a rename script kept in the phase log; the compiler finds the rest (`u64` ids against `usize` positions) |
| A new `ProjectData` field is neither drawing, rest nor view | It falls out of undo again | The exhaustive destructuring in `parts`, `part_fingerprints` and `restore` does not compile until the field is placed |
| `Scope::Drawing` splits a `Kind::Both` step | Manual tabs lost or left mismatched on Delete, Mirror, Rotate, Make Part, or Break into shapes | `History::step` never splits `Kind::Both`; both scopes undo and redo compound steps atomically, pinned by regression tests in phases 0, 2 and 7 |
| Copying the project for each edit costs time on big projects | A slow drag | One snapshot clone per continuous gesture, zero-allocation per-part fingerprints for per-frame `Changed`/`edit_ver`, exact `eq` net-zero resolution on `end_continuous()`; `Changed` does not run `stale_ops`; relief is `Arc`-shared; `--release` perf gate in phase 2 |
| Looking up ids in a loop over a big selection | A quadratic slowdown at 5,000 shapes | `ids::positions` (one pass); reproducible `--release` perf gate in phase 1 (`frame_times_2d_at_scale -- --ignored --nocapture`) |
| The header crowds at 680 px or in Italian | Overlapping text or clipped tabs | The hiding order of "Header bar" (project name → topbar Undo/Redo → Command Center → step action → `☰`); `csd` width tests in `en`, `it` and `pseudo` at 680, 760, 960 and 1440 px |
| The step action duplicates Export in the Export tab | Two buttons for one thing | Both are the same entry of `ACTIONS`; the header one hides on narrow windows, the panel one is always there |
| Points creep during in-place editing of a turned or mirrored instance | Points move by 1 µm on repeated drags | `PartDef.loops` stay in local integer µm; `to_local` only for pointer positions and deltas |
| A placement with two encodings | Equal placements compare unequal (cache, labels) | One `mirror` flag; rotations kept in `[0°, 360°)`; canonical after composing with an array cell |
| `OpKey` misses an instance change or suffers spurious misses from expanded id shifts | Stale cached toolpath, or unrelated manual-tab ops re-running on every edit | `OpKey` normalizes manual tabs per shape (`(cut_part(l), tabs_on(l))`, never hashing `l.id` or `t.s`) and `expand` derives synthetic ids from provenance rather than a global counter; cached-against-uncached and cache-reuse regression tests in phases 1 and 7 |
| Expanded ids reach a saved file or corrupt ids `≥ EXPANDED_ID` are loaded | Ids collide or `sid` overflows into reserved range | Never saved (test); `ids::normalize` rejects `0` and `≥ EXPANDED_ID` and clamps `sid < EXPANDED_ID`; flattening and breaking into shapes give real ids |
| A skipped instance vanishes from the canvas or a hidden instance is dropped from cutting | User cannot un-skip, or hiding alters G-code | Shared transform core with explicit `expand::for_cutting` (omits `skip`, keeps `hide`) vs. `expand::for_display` (keeps `skip` tagged `skipped: true`, omits `hide`); Export summary lists skipped instances; `checks::drawing` names an all-skipped Part |
| Inlay on a multi-copy Part or a live array | Ambiguous plug placement | Refused (decided): a note at generation and greyed-out Inlay buttons until the instances are broken into shapes or the array flattened; 1-instance Parts keep top-level plugs built via `expand::for_cutting` |
| The table changes what a card shows | A setting disappears or moves | The fixture recorded from today's card before the table exists; screenshots of every kind |
| An older project loses its manual tabs | A profile cut without tabs | Decided: the note names every operation whose tabs must be placed again, in the app and in `putia-gcode` |
| The screenshot hooks (`PUTIACNC_VIEW`) break `shot-sweep.py` | Broken visual checks | `scenes.rs`, `docs/testing.md` (`scenes_matches_testing_docs`) and step-aware `scripts/shot-sweep.py` updated in phase 3 with `ViewTab` |

### Decisions

Decided by the maintainer, first round (1 Dec 2026):

| Question | Decision | Effect on the plan |
|---|---|---|
| Step naming and placement | `Design` / `Operations` / `Export` tabs centred in `csd::header`; `viewtabs` removed | About 36 px of height back; slicer-like top-level navigation |
| Project name and Notes | A compact project name beside the menus (dropped on narrow windows); `Notes` stays a tab in `Export` | A clean header; Notes beside G-code and the setup sheet |
| Side panels per step | **Design:** left only; **Operations:** left (`Clamps`, `Objects & Parts`, `Layers`, Machine/Stock chip) and right (`Operations`); **Export:** right only (`Export`, `G-code`, `Notes`) | The most canvas in Design and the most 3D view in Export, with object and clamp picking beside the operations |
| `2D + 3D` split | An optional toggle in **Operations**; **Export** is the full 3D simulation | Quick 2D and 3D feedback while tuning, without cluttering Design or Export |
| Generation in **Design** | Paused; starts on entering **Operations** or **Export**, or on Export | Quiet sketching; quick catch-up through the cache |
| Setup placement | Machine and Stock in **Design** (a summary chip in **Operations**); Clamps in **Operations** (visible in **Export**) | Setup lives where it is used |
| Operations canvas | Pick-safe by default; moving, mirroring and duplicating whole instances through Arrange, menu or keys; drawing tools jump to **Design** keeping the selection | No accidental nudges, without feeling locked |
| Linked Parts | `PartDef` + `PartInstance`, flat (no nesting); operations apply to all instances; *Make unique* detaches one | Clean transform math, no strategy or post coupling, a predictable model |
| Editing inside a Part | In-place Part edit mode (double-click, dimmed surroundings, a `"Done"` bar, live siblings); in **Operations** a click selects a feature on all instances | No accidental sibling edits, and direct editing |
| Imported SVG/DXF | Plain groups by default, with *Convert to Part* (and `Ctrl+Shift+P` for any selection) | Import stays as it is; Parts are opt-in |
| Inlay on a multi-instance Part | Refused with a note and greyed-out Inlay buttons; *Break into shapes* first. One non-skipped instance is allowed | No ambiguous plug placement; one rule in `parts::inlay_conflicts` |
| Hiding versus not cutting an instance | `hide` is visual only; `skip` (*Skip cutting*, scissors in `Objects & Parts`) leaves the instance out of every operation, like LightBurn's per-layer *Output* | Nothing skipped by accident, nothing skipped invisible |
| Header on macOS and its layout | The native macOS title bar planned in `TODO.md` is dropped; the app's own header on every platform, after OrcaSlicer (centred stage tabs, the stage's action at the right) and VS Code (menus left, Command Center, layout toggles, `☰` when narrow) | One header for all platforms; one row even at 680 px |
| Shortcuts | `Ctrl+1` / `Ctrl+2` / `Ctrl+3` for the steps, `Ctrl+Shift+P` for Make Part (free in `gui/src/shortcuts.rs` at v0.8.0) | Phase 3 adds the step keys, phase 8 Make Part; the clash test reads the action list |

Decided by the maintainer, second round (1 Dec 2026), after the review of the first draft:

| Question | Decision | Effect on the plan |
|---|---|---|
| Older projects' manual tabs (anchored by position) | Not read; the project opens with a note naming the operations whose tabs must be placed again | `machines::old_tab_note` in phase 1; no legacy reader |
| Inlay on live arrays | The Part rule applies to live arrays too: an inlay or plug operation on a live array with more than one cell is refused until the array is flattened | `parts::inlay_conflicts` covers both in phase 7; a CHANGELOG line |
| `Ctrl+Shift+P` | Kept for Make Part; `Ctrl+K` stays the command palette | No change to the shortcuts |
| Relief and backdrop in undo | They count as drawing, so the floating palette's drawing undo takes their moves back | The placement table; "Before the sprint", 1 and phase 0 |
| The review's proposals | The spec made ready to implement with them: one sprint in three parts; stable shape ids; `Document` in the core as the only writer; history by drawing, rest and view (no fields moved); `act` and `hidden_ops` as view state; start points measured again after a mirror; one `mirror` flag; one expansion stage with provenance; `checks::drawing`; one action list; operation cards asking a settings table in the core; generation still running the post and the read-back in one call | The phases as written above |

Decided by the maintainer, third round (2 Dec 2026), after the readiness audit against `app-architecture` (`d3f08bd`):

| Question | Decision | Effect on the plan |
|---|---|---|
| Undo/Redo placement | Keep drawing-scope Undo/Redo in the floating palette (Design) and put project-wide Undo/Redo (`Scope::All`) in the topbar (`csd::header`) beside the menus; bottom toolbar (`panels/bottom.rs`) has no Undo/Redo | Undo/Redo is one click away in every step without re-introducing `&mut App` into `bottom.rs`; topbar Undo/Redo hides second on narrow windows |
| Inlay on a 1-instance Part | Keep 1-instance support with explicit placement/rebuild rules: `add_inlay` and `put_plug_on_piece` read pocket shapes via `expand::for_cutting` and place/rebuild the independent plug in top-level `ProjectData.loops` | Matches how plain top-level inlays work (free placement on scrap stock or `PlugPiece`); adding a 2nd non-skipped instance triggers `inlay_conflicts` |
| Sample projects & *Show in 3D* | `load_sample` opens in `Step::Export` on the `Notes` tab; `show_in_3d` stays in `Export` or split `Operations`, else switches to `Step::Export` | Samples show the 3D result beside the notes explaining them; all `ViewTab` callers accounted for |
| Readiness-audit fixes | `Document` gets narrow view/sync/scratch methods and drops `Changed.ops`; GUI memos stay in `gui/src/app/doc_memos.rs`; actions live in `gui/src/app/actions.rs` (shrinking `app_lint` allowlist); `Setting::Corners` joins phase 5 (pipeline phase 5 already landed); `PartTabPt` auto-vs-manual rules and `expand` idempotency/group-clearing made explicit | Spec synced to `d3f08bd` |

PR #27 follow-up specification tightening (2 Dec 2026):

| Gap | Resolution | Effect on the plan |
|---|---|---|
| Atomic compound undo/redo | Remove `Kind::Both` splitting in `History::step` under `Scope::Drawing`; undo and redo dependent compound edits atomically under both scopes | Prevents losing or desyncing manual tabs on Delete, Mirror, Rotate, Make Part and Break into shapes; regression tests in phases 0, 2 and 7 |
| Restrict `Document::sync_untracked` | Replace unrestricted closure with narrow `sync_tools` / `sync_machine` for automatic library/machine syncs; route user-initiated edits (`set_machine`, `KeepProject`, op-reassigning library switches/deletes) through `Document::edit`; forbid any other `&mut ProjectData` closure in `src/document.rs` lint test | Preserves the one-writer architecture without a mutation escape hatch (phase 2) |
| Continuous edit semantics | Separate gesture-start snapshot (1 clone), zero-allocation per-frame fingerprinting (`Changed`), monotonic `edit_ver` invalidation on every effective frame (including return frames), and exact `eq` net-zero resolution on `end_continuous()` (drops empty step, preserves redo, restores `dirty()`) | Handles dragging away and back to original position cleanly with zero stale memos and zero spurious dirty/history state (phase 2) |
| Manufacturing vs. display expansion | Share one internal transform & array-composition core behind `expand::for_cutting` (omits `skip`, keeps `hide`) and `expand::for_display` (keeps `skip` tagged `skipped: true`, omits `hide`) | Skipped instances stay visible and selectable without producing toolpaths; hidden instances stay manufactured; zero geometry drift (phase 7) |
| Manual-tab cache invalidation | Normalize manual tabs per shape in `cache::op_key` (independent of `l.id` / `t.s`) and derive expanded ids deterministically from provenance instead of a global sequential counter | Unrelated shape, live-array, or Part changes never invalidate manual-tab operation caches; cache-reuse regression tests in phases 1 and 7 |
| Reserved IDs, undo repair, goldens & perf | `ids::normalize` rejects `0` and `≥ EXPANDED_ID` and clamps `sid < EXPANDED_ID`; `Document::undo`/`redo` run `normalize`, `repair_refs` and `sel` pruning; programmatic `opt-manual-tabs` (`tests/golden.rs`) updated to id-based anchors with byte-identical output; explicit authorized golden additions only; reproducible 3-run `--release` `frame_times_2d_at_scale -- --ignored --nocapture` perf protocol | Eliminates edge-case ID/reference corruption, corrects the manual-tab golden inventory, and makes perf gates reproducible (phases 0, 1, 2, 7) |

## Open questions

None. A phase that finds a decision missing writes it in its log and in the README's decisions table before building on it.

## Sources

- The maintainer's requirements and decisions (1–2 Dec 2026, three rounds plus PR #27 follow-up revision), and the first draft of
  this spec (76270d6).
- Readiness audit against `app-architecture` at `d3f08bd` (2 Dec 2026, after `toolpath-pipeline` phases 0–5 and `app-architecture`
  phases 0–6 landed):
  - `src/history.rs`, `src/model.rs`, `src/shapes.rs`, `src/arrays.rs`, `src/pieces.rs`, `src/stale.rs`, `src/checks.rs`,
    `src/changes.rs`, `src/selection.rs`, `src/deps.rs`, `src/why.rs`, `src/workspace.rs`, `src/toolpath/mod.rs`,
    `src/toolpath/cache.rs`, `src/toolpath/strategy/mod.rs`, `src/toolpath/strategy/profile.rs`, `tests/independence.rs`,
    `tests/golden.rs`;
  - `gui/src/app/` (`mod.rs`, `document.rs`, `toolpaths.rs`, `chrome.rs`, `canvas_state.rs`, `edit.rs`, `generate.rs`,
    `session.rs`, `files.rs`), `gui/src/toolmgr.rs`, `gui/src/machmgr.rs`, `gui/src/setup.rs`, `gui/src/preview.rs`,
    `gui/src/app_lint.rs`, `gui/src/disabled_lint.rs`, `gui/src/csd.rs`, `gui/src/main.rs`, `gui/src/scenes.rs`,
    `gui/src/prefs.rs`, `gui/src/wsui.rs`, `gui/src/tour.rs`, `gui/src/commands.rs`, `gui/src/shortcuts.rs`,
    `gui/src/panels/` (`mod.rs`, `menu.rs`, `bottom.rs`, `project.rs`), `gui/src/canvas/mod.rs`, `gui/src/perf.rs`, and
    `scripts/shot-sweep.py`.
- Earlier reviews at `727e51f` (1 Dec 2026) and v0.8.0.
- [`ARCHITECTURE.md`](../../../ARCHITECTURE.md), [`AGENTS.md`](../../../AGENTS.md), [`TODO.md`](../../../TODO.md), the
  [intuitive-workflow spec](../intuitive-workflow/spec.md), the [toolpath-pipeline spec](../toolpath-pipeline/spec.md) and the
  [app-architecture spec](../app-architecture/spec.md).
