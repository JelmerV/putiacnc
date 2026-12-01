# Three-step workflow, linked parts and the document underneath — Design Specification

1 Dec 2026 · draft for review (@Jelmer) · revised the same day after a review against main at 727e51f (see "Review of the first draft")
· sprint folder `docs/devlog/three-step-workflow/`

<!-- Kept up to date as phases land: a phase that builds something differently says so in an "As built (phase n)" paragraph
     where it applies, and in its own phase file. -->

## Summary

This sprint reshapes PutiaCNC around a **three-step workflow** (`Design` → `Operations` → `Export`), similar in spirit to a 3D slicer,
and adds **linked Parts**. The steps stay loosely coupled, so users can move back and forth without losing work. Both features
need a sounder document underneath first, so the sprint has three parts, in this order:

- **A. The document underneath** (phases 0–2, no change to the G-code). Shapes get stable ids. The project's `Document` (made by
  [app-architecture](../app-architecture/spec.md) phase 5a) moves into the core and becomes the only way to change a project:
  every edit goes through `Document::edit`, which records the undo step, says what changed, and cannot forget a field. Today two kinds
  of edit already fall out of undo (confirmed on main, below), and Parts would add a third.
- **B. Three steps** (phases 3–5). The segmented step switcher moves into the centre of the window header bar (`csd::header`),
  reclaiming the height of the old `2D design | 2D + 3D | 3D preview` strip. Each step shows only the chrome it needs:
  - **Design** hides the right panel and pauses toolpath generation, so drawing is calm and wide.
  - **Operations** opens both side panels with a pick-safe 2D canvas (plus an optional `2D + 3D` split toggle), Clamps and live
    cached toolpaths.
  - **Export** gives the full 3D simulation beside one right panel (`Export`, `G-code`, `Notes`).

  Menus, shortcuts, the command palette and the step action button share one list of actions. Operation cards are built from what
  the core says each operation kind has.
- **C. Mirror-copy and linked Parts** (phases 6–10).
  - Designs can be turned into Parts (`PartDef` + `PartInstance`), whose shapes carry their operation links, manual tabs and start
    points in local coordinates.
  - Duplicating, arraying or mirror-copying a Part places linked instances whose operations follow. Double-clicking an instance edits
    the Part in place, and every normal and mirrored sibling updates live. *Make unique* detaches one instance.
  - Parts and the live grid arrays already on main go through one expansion stage.
  - Plain shapes gain **Mirror-copy**, with the start point and tabs mirrored correctly.

An optional last phase (11) adds **operations by layer**, the LightBurn way: an operation can cut everything on a layer.

**First end-to-end target:**
1. In **Design**, draw a multi-operation part (outer profile, pocket, drill holes) and turn it into a Part.
2. Duplicate and mirror-copy it across the stock.
3. In **Operations**, configure its operations and clamps, checking with the `2D + 3D` split.
4. In **Export**, inspect the simulation and export the G-code.
5. Jump back to **Design**, double-click one instance and resize its pocket, then undo and redo that edit. The step must undo as one.
6. Return to **Operations** or **Export**: every normal and mirrored instance's toolpath has updated together.

## Review of the first draft (1 Dec 2026)

The first draft (76270d6) was written on a base from before #19 merged. Checked against main at 727e51f:

| # | Finding | Evidence | Change in this spec |
|---|---|---|---|
| 1 | **Main already has a second instancing mechanism.** #19 added live grid arrays, and the draft does not know them | `ProjectData.arrays: Vec<GridArray>`, `LoopData.arr`, and `arrays::expand` (a `Cow<ProjectData>`) that `generate_with`, `checks::run`, `pieces::split` and `setupsheet::html` call before anything else; the canvas draws the copies faded (`arrays::copies`). The draft's Array tool makes loose `PartInstance`s | One expansion stage for live arrays and Parts, with one provenance list ("One expansion: live arrays and Parts"). A live grid of an instance stays live |
| 2 | **Undo already loses edits outside the shapes, and Parts would make it worse.** Not mentioned in the draft | `History::classify` treats an edit as a drawing edit when `loops` or `groups` differ, and as a project edit when `rest_eq` finds a difference. `rest_eq` lists ten fields by hand and has no `layers`, `active_layer`, `arrays`, `backdrop` or `hidden_ops`. A scratch test on 727e51f: changing a live array's spacing leaves **0 undo steps**, and so does adding a layer. The draft adds `parts`, `instances` and `pid` to `ProjectData`. *Make Part* moves shapes from `loops` into a `PartDef`, so without manual tabs it would be classified as a drawing edit, and its undo (`restore` with `Kind::Drawing`, from the toolbar and from Ctrl+Z alike) would put the shapes back while the `PartDef` stays: the shapes would be there twice | Phase 2: the `Document` in the core; history splits a project into drawing and the rest through one exhaustive destructuring, so a new field cannot be missed. A small fix for today's two holes lands on main before the sprint ("Before the sprint") |
| 3 | **The draft builds on indices, which every Part edit shifts** | `ShapeRef::Top(usize)`, `SelItem::Loop(usize)`, `SelItem::PartLoop { local_idx }`, `PartTabPt.l: usize`. *Make Part* removes shapes from `loops`, which shifts the index of every later shape: other operations' `TabPt.l`, the selection, live-array originals. `changes.rs` already says "Shapes have no stable id, so they are matched" (by an edit-distance alignment); `tabs_after_delete`, `tabs_copy` and `repair_refs` exist only to keep indices right | Phase 1: stable shape ids. Selection, tab anchors, Parts and provenance refer to ids |
| 4 | **The start-point formula is wrong** | Closed shapes do not store their closing point (`shapes::ring_mm` adds it), and `shapes::mirror_x` / `mirror_y` reverse the points with a plain `reverse()`, so the new first point is the old last one. The fraction then maps to `(1 − e/L − s) mod 1`, where `e` is the closing edge's length and `L` the perimeter, not to the draft's `1 − s`. A 10 mm square starting at (5, 0) (`s = 0.125`), mirrored left to right about x = 5: the start should stay at (5, 0), which is `s' = 0.625`, but `1 − s = 0.875` puts it at (10, 5), one side away | One rule, inside `shapes::mirror_x` / `mirror_y`: mirror the start *point*, then measure it again on the mirrored shape (`shapes::fraction_at`). Mirror, Mirror-copy, live-array copies (`arrays::place`, which today copies `start` unchanged) and Part instances all get it |
| 5 | **Two mirror flags for one transform** | `mirror_x` and `mirror_y` together are a rotation by 180°, so one placement has two encodings. Cache keys, the change labels and equality would differ for the same result | `PartInstance.mirror: bool` (a left-to-right flip before the rotation) plus `rot_deg`; mirroring top to bottom is `mirror` toggled and `rot_deg = 180° − rot_deg` |
| 6 | **The Operations step's cards decide things the core should** | `gui/src/panels/project.rs` has 46 `kind == "…"` tests (124 in the whole code base, kinds are strings) and sets model defaults itself (`p.flat = Some(p.depth / 2.0)`, line 974), against the core-decides rule | Phase 5: operation kinds and their settings as one table in the core; the card is drawn from it |
| 7 | **Pausing generation in Design also pauses warnings that have nothing to do with toolpaths** | "Shapes extend beyond the stock" and "Some shapes have no operation" are notes of `toolpath::generate_with`; in Design they would go stale | Phase 4: `checks::drawing`, typed findings worked out without a toolpath, shown in Design |
| 8 | **One action, five triggers** | *Make Part*, *Mirror copy* and the steps each get a menu item, a right-click entry, a `Ctrl+K` entry, a shortcut and sometimes the step action button. Today `gui/src/commands.rs` keeps its own 19-entry `Command` enum for the palette only, while menus and toolbar call `App` methods directly | Phase 3: one action list (name, shortcut, the step it belongs to, why it is greyed out, what it does) that the menus, the palette, right-click menus, the shortcut list and the step action read; the shortcut-clash test reads it too |
| 9 | **The draft waits longer than it needs to** | It waits for both earlier sprints to finish entirely. It needs the pipeline's phases 0–4 (cache, cancellation, typed notes) and app-architecture's phases 0–5 (jobs, Export from a snapshot, `edit_ver`, `scenes.rs`, the parts of `App`); not the pipeline's corner relief and bore (5–6), nor app-architecture's lints (6) | Prerequisites stated exactly ("Roadmap"). The pipeline's phases 5–6 move after this sprint's phase 5, so their controls are rows of the settings table instead of hand-built cards |
| 10 | Smaller points | `touch()` is in `gui/src/app/edit.rs`, not `generate.rs`. Main allows an inlay plug on a live array (`pieces::split` expands arrays first), while the draft refuses one on a multi-instance Part | Background corrected; one inlay rule for both mechanisms ("Open questions") |

Everything the maintainer decided in the first round stays as decided: the steps, the header, the panels, paused generation, the
pick-safe canvas, the Part model, skip versus hide, the inlay refusal on Parts and the shortcuts. Rows marked *proposed* in
"Risks and decisions" are this revision's additions, to be confirmed.

## Before the sprint (fixes on main now)

These are bugs or wrong documentation on main today. They do not wait for this sprint.

1. **Undo of layers and live arrays.** `history::rest_eq` and `history::restore` take a `ProjectData` apart with one exhaustive
   destructuring each (no `..`), so adding a field to `ProjectData` fails to compile until it is placed in the drawing or the rest.
   - `layers`, `active_layer` and `arrays` join the drawing (restored with `loops` and `groups`).
   - `backdrop` joins the rest.
   - `hidden_ops` and `gcode` are named in the destructuring but stay out of the comparison, as today.

   A test edits each compared field alone and expects one undo step. No golden changes.
2. **`replay` is not independent.** `src/replay.rs` imports `zero_offsets`, `stop_message`, `tool_label` and `Move` from `toolpath`,
   which `AGENTS.md` and `ARCHITECTURE.md` forbid: the 3D preview places moves with the generator's own zero offsets, so a mistake
   there would agree with itself. `replay` gets its own, and a test reads the `use` lines of `verify.rs`, `replay.rs` and
   `crosscheck.rs` and fails on `crate::toolpath` or `crate::post` (as `gui/src/disabled_lint.rs` reads the window code).
3. **`AGENTS.md`** still says a C++ compiler is needed for `clipper-sys`; since #17 the core is pure Rust (`i_overlay`).

Phase 0 checks that 1 and 2 are in, and adds them if not.

## Background

At 727e51f, with `toolpath-pipeline` and `app-architecture` assumed done before this sprint starts:

| Where | What it does today | Why it blocks the goal |
|---|---|---|
| `gui/src/main.rs` (`show_left`, `show_right`) | Shows both `LEFT_W` (394 px) and `RIGHT_W` (440 px) side panels in every view mode | 834 px of permanent chrome crowds both sketching and 3D inspection, and mixes setup, drawing, operations and G-code on one screen |
| `gui/src/view3d.rs` (`tab_strip`, `ViewTab`) | A strip of its own (`2D design \| 2D + 3D \| 3D preview`) below the header bar | Switches the viewport only, not the stage of the work, and spends about 36 px of height |
| `gui/src/csd.rs` (`header`) | Menus on the left, the project title centred, panel toggles and window buttons on the right | The header's centre is passive text while the mode switcher sits on a second row |
| `gui/src/app/edit.rs` (`touch`), `gui/src/app/generate.rs` (`start_generation`) | Every edit starts a generation | While sketching, background generation and stale marks churn even when nobody looks at toolpaths |
| `gui/src/canvas/mod.rs` | Dragging a selected shape moves it in every 2D mode | When clicking outlines to attach operations, place tabs or drag start points, it is easy to nudge geometry |
| `src/model.rs` (`LoopData`, `TabPt`), `src/changes.rs` | Shapes have no id. Selection, tab anchors (`TabPt.l`) and live-array copies refer to shapes by index; `changes::match_shapes` aligns two shape lists by edit distance | Parts move shapes between lists; every move shifts indices |
| `src/history.rs` (`classify`, `rest_eq`, `restore`) | Drawing edit = `loops` or `groups` changed; project edit = one of ten hand-listed fields changed | Layer and live-array edits already leave no undo step; Parts would be split across the two kinds (Review, 2) |
| 44 GUI files | Change `project.data` directly; each call site records history (94 calls) and calls `touch()` (99 calls) itself | Nothing guarantees that an edit is undoable or regenerated |
| `src/arrays.rs` (#19) | Live grid arrays: originals carry `arr`, `expand` adds the copies before generation, checks, plug pieces and the setup sheet | A second instancing mechanism beside the Parts this sprint adds |
| `src/shapes.rs` (`mirror_x`, `mirror_y`, `mirror_selection`), `gui/src/app/edit.rs` (`duplicate_selection`) | Mirror flips in place and keeps `start` as it was (wrong after the points are reversed); duplicate copies flat `LoopData` with `ops` and tabs | No Mirror-copy; copies drift apart on later edits; mirrored start points move |
| `gui/src/panels/project.rs` | Draws every operation card with `kind == "…"` tests and sets some defaults | Operations is the step these cards live in; the rules belong in the core |
| `gui/src/commands.rs`, `gui/src/panels/menu.rs`, `gui/src/shortcuts.rs` | The palette has its own command list; menus and the toolbar call `App` methods; shortcuts are listed by hand | New actions would have to be added in five places |
| `src/workspace.rs` (`Workspace`) | Stores `view: "design" \| "split" \| "preview"` and `right_tab: "ops" \| "gcode" \| "notes"` | Tied to the old three views and the single right panel |

## Goals and non-goals

**Goals**

1. **Shapes have stable ids.** Selection, tab anchors, Parts, live arrays and the change list refer to shapes by id; no code keeps
   indices in step after an edit.
2. **One way to change a project.** `putiacnc_core::document::Document` holds the project privately. `Document::edit` is the only
   writer: it records one undo step (merged within a drag or a typed value), bumps `edit_ver`, repairs references and returns what
   changed. An edit that changes nothing records nothing. Every field of `ProjectData` is either drawing or rest, checked by the
   compiler.
3. **Header step switcher.** `Design | Operations | Export` sits centred in `csd::header`, and the `viewtabs` strip is gone.
   - A compact project name (`name •`) sits beside the menus on wide windows and is dropped on narrow ones.
   - Switching steps by click or `Ctrl+1` / `Ctrl+2` / `Ctrl+3` never loses edits or selection.
4. **Stage-focused chrome.**
   - **Design:** left panel only (`Project`, `Machine`, `Stock`, `Imported & Text`, `Layers`, `Objects & Parts`, `Backdrop`), the full
     drawing tools, right panel hidden.
   - **Operations:** both side panels (left: a compact Machine/Stock summary chip with a one-click jump to Design, `Clamps`,
     `Objects & Parts`, `Layers`; right: `Operations`, `Presets`, the multi-operation card) and an optional `2D + 3D` split toggle.
   - **Export:** the full 3D simulation, the right panel only (`Export`, `G-code`, `Notes` tabs) and the bottom playback bar.
5. **Quiet sketching.**
   - Edits in **Design** mark toolpaths stale and cancel a running generation. A new one starts only on entering **Operations** or
     **Export**, or on Export or Setup sheet.
   - The drawing's own warnings (outside the stock, no operation, open contours) stay live in Design without a toolpath.
6. **Pick-safe Operations canvas.**
   - In **Operations**, clicking and dragging selects shapes or part features, pans, drags manual tabs and start points, or moves
     clamps, without nudging geometry.
   - Moving, mirroring or duplicating whole Parts or instances is available through an explicit Arrange toggle, the right-click menu
     or the keyboard.
   - Any drawing or modify tool jumps to **Design** and keeps the selection.
7. **One action list.** Menus, `Ctrl+K`, right-click menus, the shortcut list, the step action button and the tour read one list; no
   two actions share a key (test).
8. **Operation cards from the core.** Which settings an operation kind has, their defaults and why one is unavailable come from one
   table in the core. The card draws that table and holds no `kind == "…"` test.
9. **Mirror-copy for plain shapes.** In-place Mirror and Mirror-copy (left to right, top to bottom) keep `ops`, copy and mirror manual
   tabs, and keep the start point where it was on the outline (Review, 4).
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
    - Step rules (`src/workflow.rs`), the expansion (`src/expand.rs`), Part geometry (`src/parts.rs`) and the settings table live in
      `putiacnc-core` with unit tests.
    - Strategies, dressups, posts, `verify`, `replay` and `crosscheck` see expanded shapes and never a Part or an array.
13. **Zero change for existing projects.** A project without Parts generates byte-identical G-code across the golden matrix
    (`tests/golden/` and `tests/data/`), apart from the start-point fix of phase 6, which changes only mirrored shapes with a start
    point and says so per file.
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
- Legacy readers: old `workspaces.json` `view` strings and old tab anchors are not converted (`AGENTS.md`). See "Open questions"
  for what an old project's manual tabs do.
- Removing `ug` (Edit → Group) or `grp` (imported drawings, text): plain groups stay; Parts are opt-in.
- Redesigning the number fields of the operation cards (issue #11 in `TODO.md`).

## Architecture

```
  Window header (csd::header)
  ┌───────────────────────────────────────────────────────────────────────────────────┐
  │ Menus · Project •          [ Design | Operations | Export ]          Panels · Win │
  └───────────────────────────────────────────────────────────────────────────────────┘

  Actions (gui/src/actions.rs, rules in core)       Step policy (putiacnc_core::workflow)
  menu · Ctrl+K · right-click · keys · step action   Design: paused generation, draw/edit, Part edit mode
            │                                        Operations: live (cached), pick-safe, Arrange toggle
            ▼                                        Export: live, 3D, checks, export from a snapshot
  Document::edit(label, |d| …) ── the only writer ──► History (drawing / rest, exhaustive), edit_ver, repair_refs
            │ returns Changed { drawing, rest, ops }
            ▼
  stale marks · step badges · generation (paused in Design) · drawing checks

  ProjectData { loops (ids), arrays, parts, instances, ops, … }
        │ expand::project  (borrowed, unchanged, when there are no Parts and no live arrays)
        │   1. live arrays: copies of their originals (shapes and instances), cell by cell
        │   2. Part instances (real and from arrays): mirror → rotate → translate, winding, start points, tabs
        ▼
  Expanded { data: Cow<ProjectData>, provenance: one ShapeRef per shape }
        ├──► toolpath::generate_cached (strategies, dressups, OpKey cache)
        ├──► stale::stale_ops, checks::run, pieces::split, setupsheet::html
        └──► canvas: copies and instances drawn from it; a click maps back through provenance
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
- **Only `Document::edit` writes.** The GUI gets `&ProjectData`. A widget edits a copy of what it shows and commits it through `edit`
  when it differs. A test-build check at the end of every frame finds a project that changed outside `edit` (app-architecture's
  `edit_ver` fuzz guard, extended).
- **Strategies, posts and readers never know about Parts or arrays.** `expand::project` hands them flat shapes and tabs. Moving,
  mirroring or skipping one instance changes the expanded shapes only of the operations that use the Part, so the pipeline's cache
  skips every other operation.
- **No `verify` / `replay` / `crosscheck` sharing.** They read only the final G-code text (made a test before the sprint).
- **Built on app-architecture's `App` split.** `Step` and `ops_split` live in `Chrome`; the Part edit context
  (`editing_part: Option<PartEditCtx>`) lives in `CanvasState`; the `Document` moves from `gui/src/app/` into the core.

## Part A: the document underneath

### Shape ids (phase 1)

- `LoopData.id: u64` (JSON `id`), unique in a project. New ids come from a counter `ProjectData.sid` that only grows (as `oid` does
  for operations), so an id is never reused, not even after an undo.
- A shape read without an id gets a fresh one on load. No old value is converted, since none exists (decision to confirm: "Open
  questions").
- A copy, a duplicate, a boolean result, an offset and a flattened array copy get new ids. A shape edited in place keeps its id.
- `TabPt` is anchored by id: `TabPt { s: u64, u, v }` (JSON `s`). `tabs_after_delete` and the index arithmetic go; `repair_refs` drops
  tabs whose shape is gone, by id.
- The selection is a set of ids (`selection.rs`, and `App`'s `sel`, 345 uses in 39 GUI files, through a rename script kept in the
  phase log). `selection::unit_of` works on ids.
- `changes::match_shapes` pairs shapes by id; the alignment code goes. A change names the shape by id, so the history and the
  comparison window point at the right shape after a reorder.
- Live arrays (`arrays::place`, `push_copies`) map tabs by id. Copies made by `expand` get ids that are never saved: the counter's
  value with a high bit set, plus the copy's number. Provenance maps them back.
- The G-code does not change: ids never reach the generator's output. Gate: goldens unchanged; the sample projects round-trip with
  ids; the changes tests pass by id.

### The document in the core (phase 2)

App-architecture phase 5a makes `Document` (path, project, history, selection, `modified`, the saved copy, `edit_ver`) a part of `App`.
This phase moves it to `src/document.rs`. That answers app-architecture's open question: the CLI, the tests and the fuzz runs can
then edit a project without the GUI.

```rust
pub struct Document { data: ProjectData, hist: History, sel: Selection, edit_ver: u64, gesture: Option<Gesture>, /* path, modified, saved */ }

pub struct Changed {
    pub drawing: bool,          // shapes, groups, layers, the active layer, live arrays, Parts and instances
    pub rest: bool,             // operations, tools, stock, job, machine, clamps, relief, backdrop, notes
    pub ops: BTreeSet<i64>,     // operations whose cut may differ (stale::stale_ops' rule)
}

impl Document {
    pub fn data(&self) -> &ProjectData;
    /// The only writer. Records one undo step named `label` (or by `changes::label`), unless nothing changed or a gesture is open
    /// and already has its step. Bumps `edit_ver`, runs `repair_refs`, returns what changed.
    pub fn edit<R>(&mut self, label: Option<&str>, f: impl FnOnce(&mut ProjectData) -> R) -> (R, Changed);
    /// A drag, a typed value or a slider: the edits until `end_gesture` are one step.
    pub fn begin_gesture(&mut self, label: Option<&str>);
    pub fn end_gesture(&mut self);
    pub fn undo(&mut self, scope: Scope) -> Option<Changed>;
    pub fn redo(&mut self, scope: Scope) -> Option<Changed>;
}
```

- **The compiler enforces it.** `Document`'s project is private. Every place in the GUI that changes `project.data` today (44
  files) becomes a compile error, and that list is the phase's work list. `run_tool`, `touch()` and the hand-written
  `hist.record` / `push_named` calls go.
- **Drawing or rest, decided once.** `history.rs` takes a project apart with one exhaustive destructuring: the drawing part
  (`loops`, `groups`, `layers`, `active_layer`, `arrays`, and from phase 7 `parts`, `instances`) and the rest. Classification compares
  the two parts, and the toolbar's drawing undo restores the drawing part whole, so a Part and its shapes always come back together.
  `act` and `hidden_ops` are view state: compared by neither, kept from the current project on undo (proposed).
- **Gestures.** The GUI opens a gesture when a drag or a text field starts and ends it where `hist.open` is cleared today (pointer up,
  no text focus: `gui/src/main.rs`). The step is compared against the gesture's first snapshot, so a drag costs one copy, not one
  per frame.
- **Widgets edit a copy.** An operation card copies the operation's settings, draws its widgets on the copy and commits through
  `edit` when the copy differs. The `changed = true` flags and the full-project copy that the operations panel makes on every frame it
  draws (`let before = app.project.data.clone()`) go.
- **What changed drives the rest.** `Changed` marks toolpaths stale, sets the step badges (phase 4), and pauses or starts generation.
- **The guard.** In test builds, the end of a frame compares the project with the last state `edit` committed and fails, naming the
  last action, when they differ. `fuzz.rs`, `audit.rs` and the walkthrough then catch any write that bypasses `edit`.
- Gate: goldens unchanged; the sample projects' JSON unchanged; the undo test edits every field of `ProjectData` and expects one step;
  the guard is green over the fuzz runs.

### Messages and drawing checks (phase 4)

- The generator's notes are typed by the pipeline sprint's phase 2 (handed over by app-architecture):
  `Note { level, op: Option<i64>, code, text }`, the text unchanged so the golden `.notes.txt` files stay. If they are not typed by
  then, phase 4 does it first.
- `checks::drawing(&ProjectData) -> Vec<Finding>` works out, without a toolpath, what is a property of the drawing:
  - shapes outside the stock;
  - shapes no operation cuts;
  - open contours a closed-shape operation uses;
  - operations without shapes;
  - instances every operation skips.

  The generator keeps its notes; the drawing checks are what Design shows while generation is paused.
- Operation cards in **Operations** show the notes of their operation (by `op`, never by parsing "Op 3:" from the text, as
  `add_setting_warnings` does today).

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
  - the panel toggles keep that form, and only show the panels the active step has;
  - the command palette (`Ctrl+K`) gets a small search button beside the step tabs, the way VS Code's *Command Center* sits in its
    title bar.

```
Wide window (≥ ~960 px):
[ File Edit Draw Modify Generate View Help ]  My Sign •   ( Design | Operations | Export ) [⌕]   [Export G-code…] [◧][◨]  ─ □ ×

Medium window (~760–960 px):
[ File Edit Draw Modify Generate View Help ]              ( Design | Operations | Export ) [⌕]   [Export…] [◧][◨]  ─ □ ×

Narrow window (680–760 px, or long translations such as Italian):
Row 1: [ ☰ ]  ( Design | Operations | Export )                                             [◧][◨]  ─ □ ×
```

- **Step switcher:** a segmented control with three items, `Design`, `Operations`, `Export`, centred on the window.
  - **Operations badge:** a dot when toolpaths are stale (edited in **Design** since the last generation; from `Changed`), a spinner
    while they update.
  - **Export badge:** a count of unresolved warnings (amber or red, as `checkui`).
  - **Shortcuts (decided):** `Ctrl+1` → Design, `Ctrl+2` → Operations, `Ctrl+3` → Export. They come from the action list, so the
    shortcut list, the palette and the `View` menu show them. On macOS `Ctrl` reads `Cmd`, as everywhere in the app.
- **Step action (OrcaSlicer):** one primary button at the right end, before the layout toggles.
  - **Generate** in **Operations**: shown only while toolpaths are stale, with the spinner while they update.
  - **Export G-code…** in **Export**: greyed out with its reason while generation or the checks run.
  - It is hidden first as the window narrows; `Ctrl+E` always works.
- **Command palette button (VS Code):** a small search icon right of the step tabs opens `Ctrl+K`; hidden on narrow windows.
- **Project name:** a compact `"<name> •"` right after the menu bar, when there is at least 80 px between the menus and the centred
  switcher. It is elided with `…`, and hidden first as the window narrows. The full title stays in the OS window title and the
  `Project` card.
- **Layout toggles (VS Code):** only the toggles the active step has: left in **Design**, both in **Operations**, right in **Export**.
- **Narrow fallback:** below about 760 px (or when the Italian menus do not fit), the menus fold into one `☰` button, as VS Code does in
  a narrow window. The step tabs then stay on the single header row instead of needing a second one.
- **Removed:** the `TopBottomPanel::top("viewtabs")` strip in `gui/src/main.rs`, which gives back about 36 px of height.

### Panels, canvas and bars per step

| Area | Step 1: `Design` | Step 2: `Operations` | Step 3: `Export` |
|---|---|---|---|
| **Left panel** (`LEFT_W`) | `Project` (name), `Machine`, `Stock`, `Imported & Text`, `Layers`, `Objects & Parts`, `Backdrop`; drawing warnings at the top | A compact `Machine & Stock` summary chip (click → Design), `Clamps`, `Objects & Parts`, `Layers` | Hidden |
| **Right panel** (`RIGHT_W`) | Hidden | `Operations` (add-operation buttons, `Presets`, the multi-operation card, operation cards drawn from the settings table, each with its notes; no `G-code` or `Notes` tabs) | Tabs `Export` · `G-code` · `Notes` |
| **Central viewport** | 2D canvas, the floating drawing palette, options bar, selection bar, object snap and guides | 2D canvas (pick-safe) and an optional `2D + 3D` split (`Side by side` / `Stacked`) | The 3D material-removal simulation, the view cube and the zoom card |
| **Toolpaths in 2D** | Hidden by default (the bottom bar still toggles them; drawn muted while stale) | Shown by default, live through the cache | N/A (3D view) |
| **Bottom toolbar** | Undo/Redo, 2D view toggles (Grid, Snap, Guides, Machine area, Toolpaths) | Undo/Redo, Arrange toggle, `2D + 3D` split toggle (and orientation), view toggles (Toolpaths, Rapids, Clamps, Cut cues) | 3D playback scrubber, Play/Pause/Restart, Speed, Rapids and Toolpaths toggles |
| **Top warning banners** | The message banner only (import and fit notes, errors) | The message banner, the clamp-hit bar and the checks summary bar | The message banner, the clamp-hit bar and the checks summary bar |

### Details of each step

#### Step 1: `Design`

- **Geometry and job setup.** Machine and Stock live here, because the stock and the machine's work area define the drawing board.
  `Imported & Text` keeps its placement controls and gains *Convert to Part* per imported group.
- **Paused generation.**
  - An edit's `Changed` marks toolpaths stale and sets the pipeline's `Cancel` on a running generation. It records `gen_deferred = true`
    and starts no job.
  - Sketching, resizing, booleans and dragging stay silent.
  - `checks::drawing` runs on the edit (it is cheap) and keeps the drawing warnings live.
- **Used-by chips without clutter.** A selected shape that belongs to operations still shows compact read-only operation chips in the
  selection bar. Clicking one jumps to **Operations** and scrolls to that card.

#### Step 2: `Operations`

- **Machine & Stock chip.** The top of the left panel shows a compact two-line card (for example
  `TX-35 · 200 × 120 × 18 mm · Wood · Z top`) with an *Edit in Design* link. The user always sees which stock and machine are active,
  without a second copy of the forms.
- **Clamps live here.** Clamps are hold-downs that affect toolpath clearance, so placing them beside the operations, with live
  clamp-collision marks, makes sense. They stay visible in **Export**'s 3D view.
- **Pick-safe canvas** (a core rule in `workflow::canvas_policy`):
  - A drag on empty space box-selects; a middle or right drag pans.
  - Clicking a shape, or a feature inside a `PartInstance`, selects it and never starts a move.
  - Handles that are active in **Operations**: manual holding tabs (`tab_edit`), the profile start-point `S` marker (`startpt`), and
    the clamps' drag and resize handles.
  - Moving, rotating, duplicating or mirroring whole instances or top-level shapes is available through an explicit **Arrange** toggle
    (`A` or a toolbar pill), the right-click menu, or the keyboard (`Ctrl+D`, Mirror, Mirror copy, arrows while Arrange is on).
  - A drawing or modify action (`R`, `E`, `L`, `T`, `N`, `X`, Offset, Combine, Fillet, Fingers, Box, …) or *Edit in Design* switches
    to `Step::Design` and keeps the selection and the camera. The action list says which step each action belongs to, and
    `workflow::step_for(action, step)` decides the switch.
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

### One action list (phase 3)

`gui/src/actions.rs` holds every user action once: its id, label (translated), shortcut, the step it belongs to (`Design`,
`Operations`, `Export` or any), its availability (a `why` reason from the core, as `putiacnc_core::why` gives today) and the function
it runs.
- The menus, the `Ctrl+K` palette (replacing the 19-entry `Command` enum in `commands.rs`), the right-click menus, the shortcut list
  (`shortcuts.rs`), the step action button and the tour read it.
- An action whose step is not the active one switches step first, by `workflow::step_for`.
- The shortcut-clash test reads the list, so two actions sharing a key fail the test.
- An action changes the project only through `Document::edit`, so its undo is the same whichever trigger ran it. Undo does not depend
  on the action list: a change made outside an action is still caught by `edit` and the guard.

### Operation cards from the core (phase 5)

- `src/opkind.rs`: `OpKind` (an enum for the eleven kinds of `objects::OP_KINDS`, read from and written to the same strings in the
  file; an unknown string is refused with its name, as the pipeline's registry refuses it) and, per kind, the list of settings it
  has. Each setting carries:
  - its key in `OpParams`;
  - its label and hover help;
  - its unit kind (length, feed, percent, angle, count);
  - its range and its default;
  - the condition under which it shows ("only with a second tool", "only when helix is on");
  - its group: basic or advanced, for the existing *Advanced options* toggle.
- Where the pipeline's strategies exist, each strategy gives its kind's list, so a new kind brings its card with it.
- `gui/src/panels/project.rs` draws a card from that list. The `kind == "…"` tests and the defaults set in the GUI move into the
  table, with tests.
- The rows stay as they are today. A test compares, per kind, the settings each card shows before and after, and the dialog audit
  draws every kind in mm and inches.
- The pipeline's corner relief (its phase 5) and bore (its phase 6) then add rows to this table, not hand-built controls.

## Part C: mirror-copy and linked Parts

### Mirror and the start point (phase 6)

- `shapes::mirror_x` / `mirror_y` keep the start point where it was on the outline. Before mirroring, they take the start point
  (`point_at_fraction(l, s)`); after mirroring the points and reversing a closed shape's order, they set `start` to
  `fraction_at(mirrored, mirrored point)`.
  - This is exact for any point order. The fraction formula is not: the draft's `1 − s` misses the closing edge (Review, 4).
- Mirror, Mirror-copy, `mirror_selection`, live-array copies (`arrays::place`) and Part instances all go through these two
  functions.
- `shapes::mirror_copy_selection`: copies the selected shapes with new ids, keeps their `ops`, mirrors the copies' points, tabs and
  start points, and keeps the originals. Offered under Modify, in the right-click menu and in `Ctrl+K`.
- G-code: a project changes only where a mirrored shape (or a mirrored live-array copy) has a start point. The phase says so per
  golden file in the commit message; a new golden case `opt-mirror-start` pins the fix.

### Data model (`src/model.rs`, phase 7)

Existing projects stay valid; Parts add optional fields to `ProjectData`:

```rust
#[serde(default, skip_serializing_if = "Vec::is_empty")] pub parts: Vec<PartDef>,
#[serde(default, skip_serializing_if = "Vec::is_empty")] pub instances: Vec<PartInstance>,
```

Parts and instances take their ids from the same counter as shapes (`sid`), so a selection item can carry a plain id and ids never
collide across kinds.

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
    /// Counter-clockwise rotation in degrees about the local origin, after the mirror.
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
5. **Start point.** Measured again on the transformed shape, as in "Mirror and the start point", never mapped by a formula.
6. **Shape metadata** (`rc`, `cr`, `el`, `pt`).
   - `cr` (circle) and `pt` (drill point) survive any placement.
   - `rc` (rectangle) and `el` (ellipse) survive when `rot_deg` is a multiple of 90° (within 1e-6°). Otherwise they are cleared, as a
     plain rotation clears them today.
7. **Manual tabs.**
   - Each `PartTabPt { op, s, x, y }` becomes, per instance, a `TabPt` on operation `op` anchored to the expanded shape. Its `(u, v)`
     is taken from `to_world([x, y])` and the expanded shape's bounding box.
   - Placing or removing a tab on any instance in **Operations** converts the click with `to_local` and edits `PartDef.tabs`, so every
     sibling gets it, mirrored and rotated.
8. **Inlay and plug on a multi-instance Part (refused, decided).**
   - An Inlay pocket or plug operation that uses a shape of a Part with more than one non-skipped instance is refused at generation,
     with a note naming the operation and the Part: *"Inlay on part 'Side panel' (3 instances): break the instances into shapes
     first (right-click → Break into shapes)."* The export stops, as for any operation error.
   - `parts::inlay_conflicts` decides it, with a test. `why::add_operation` greys out the Inlay button with the same reason while such
     a feature is selected.
   - A Part with one instance (or all but one skipped) is allowed: its plug follows that instance.
   - Whether the same rule applies to live arrays is an open question.

### One expansion: live arrays and Parts (`src/expand.rs`, phase 7)

- `expand::project(&ProjectData) -> Expanded` replaces the calls to `arrays::expand` in `generate_with`, `checks::run`,
  `pieces::split` and `setupsheet::html`. It also feeds `stale::stale_ops`, the pipeline's `OpInput` and `OpKey`, and the canvas.
- A project with no live array and no instance comes back borrowed and unchanged, as `arrays::expand` does today. That keeps every
  existing golden byte for byte.
- **Order.**
  1. Live arrays make their copies cell by cell. A copy of a shape is a shape, as today. A copy of an instance is an instance
     whose placement is the cell's move and flips composed with the original's, kept canonical (rule 3).
  2. Every instance, real or from an array, is expanded into shapes by the rules above.
  3. A skipped instance gives no shapes and no tabs; a grid copy of a skipped instance is skipped too.
- **Provenance.** `Expanded.provenance` holds, for every shape of the expanded project:

  ```rust
  ShapeRef { shape: u64, instance: Option<u64>, cell: Option<(i64, u32, u32)> }
  ```

  That is the original shape's id, the instance it came from and the array cell. A click on a faded array copy or an instance maps
  back through it: to the original in **Design**, to the Part feature in **Operations**.
- The tool's Grid mode on an instance with *Live array* on makes a live array whose original is the instance. Flattening it makes real
  instances, not loose shapes. Circle and Path modes, and Grid with *Live array* off, make instances directly. On plain shapes the
  Array tool works as it does today.
- When every instance of a Part is skipped, its operations get the "no shapes" note, naming the Part.

### Part operations and user flows

| Action | Trigger | Core behaviour (`src/parts.rs`, through `Document::edit`) |
|---|---|---|
| **Make Part** | `Edit → Make Part` (`Ctrl+Shift+P`), right-click menu, *Convert to Part* on an imported SVG/DXF card | Moves the selected top-level shapes (and the text groups they use) into a new `PartDef` centred at their joint bounding-box centre `(cx, cy)`. Converts their `TabPt`s to `PartTabPt`s, adds one instance at `(cx, cy)`, keeps every `ops` link and every id. One undo step that takes back shapes and Part together |
| **Duplicate Part** | `Ctrl+D`, `Edit → Duplicate`, Array tool | New instance(s) of the same Part, moved or turned; operations, tabs and start points follow. Grid with *Live array* on: a live array of the instance ("One expansion") |
| **Mirror / Mirror-copy** | `Modify → Mirror` (in place) and `Modify → Mirror copy` (keep the original), right-click menu, `Ctrl+K` | On an instance: rule 3 (`mirror` toggled, the rotation and the origin mirrored); Mirror-copy adds an instance instead. On plain shapes: `mirror_selection` / `mirror_copy_selection` |
| **Nest on stock** | `Modify → Nest on the stock` (`nest.rs`) | Treats each instance as one rigid footprint and changes its `(x, y, rot_deg)` without breaking the link |
| **In-place Part edit** | Double-click an instance in **Design**, the *Edit part* button, or `Enter` | Opens `PartEditCtx { part, instance }` in **Design**. The canvas dims everything else and shows `"Editing part: <name> (N instances) [Done · Esc]"`. Drawing, selection, node, offset, combine and delete tools work on `PartDef.loops` through `to_local` / `to_world`, and all siblings redraw live |
| **Select a Part feature (Operations)** | Click a shape inside an instance in **Operations** | Selects `SelItem::PartShape { part, shape }` (several with `Shift+Click`). The feature is highlighted on every instance of the Part, with `"Part feature · N instances"` in the selection bar. Attaching or detaching operations, dragging the `S` start point and placing tabs edit the `PartDef` |
| **Skip cutting** | Scissors toggle on the instance's row in `Objects & Parts` (beside the eye and the lock), right-click → *Don't cut this instance* | Sets `PartInstance.skip`. The instance stays drawn (greyed, "not cut" mark) and every operation leaves it out; the Export summary lists skipped instances. One undo step (`"Skip cutting Side panel #2"`) |
| **Make unique** | Right-click an instance → *Make unique*, or the `Objects & Parts` panel | Copies the `PartDef` with new ids (name `"<name> (copy)"`) and points the selected instance(s) at it. Operations stay attached |
| **Break into shapes** | Right-click an instance → *Break into shapes* | Replaces the instance with its expanded shapes (new ids) in `ProjectData.loops` and turns its `PartTabPt`s into `TabPt`s |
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

LightBurn's way of working, adapted to CNC, where one outline often gets several operations (a pocket and a profile), which a strict
"layer = operation" model cannot express:

- `OpParams.layers: Vec<i64>` (JSON `layers`): the operation also cuts every shape on these layers, including Part shapes on them. The
  explicit links (`LoopData.ops`) stay, and an operation's shapes are both together. Drawing on the "Cut out" layer is then enough to
  have it cut out.
- In **Operations**, the `Layers` list shows which operations each layer feeds, and an operation card has a *Layers* row.
- The expansion and `stale` include the layer rule. A new golden case `opt-layer-op`; no existing golden changes (no project has
  `layers` set).
- May move to the next sprint without blocking the close.

## Core & GUI module map

| Crate / module | Responsibility |
|---|---|
| `src/document.rs` *(new, from `gui/src/app/`)* | `Document`: the project (private), history, selection, `edit_ver`, `edit`, gestures, undo and redo, `Changed` |
| `src/history.rs` | One exhaustive destructuring into drawing and rest; classification and restore by part; view state kept |
| `src/model.rs` | `LoopData.id`, `ProjectData.sid`, `TabPt.s`; `PartDef`, `PartInstance` (`mirror`, `arr`, `hide`, `skip`, `lock`), `PartTabPt`; `OpParams.layers` (phase 11) |
| `src/workflow.rs` *(new)* | `Step`, `canvas_policy` (pick-safe, draw, arrange), the generation policy (paused or live), `step_for(action, step)`, `why` per step |
| `src/opkind.rs` *(new)* | `OpKind` and each kind's settings (key, label, help, unit, range, default, condition, group) |
| `src/expand.rs` *(new)* | `expand::project`: live arrays, then instances; `Expanded { data, provenance }`; borrowed when there is nothing to expand |
| `src/parts.rs` *(new)* | `make_part`, `duplicate_instance`, `mirror_instances`, `make_unique`, `break_into_shapes`, `to_world` / `to_local`, `inlay_conflicts`, `part_bbox`, `cleanup_orphans` |
| `src/arrays.rs` | Cells and layouts unchanged; copies of instances; `expand` moves into `expand.rs`; tabs by id |
| `src/shapes.rs` | Start point kept by `mirror_x` / `mirror_y`; `mirror_copy_selection`; ids for new shapes |
| `src/checks.rs` | `checks::drawing` (no toolpath needed) |
| `src/selection.rs` | Ids; `SelItem`; units for groups and instances |
| `src/changes.rs` | Shapes matched by id; labels (`"Make Part"`, `"Mirror copy Side panel"`, `"Edit part Side panel"`, `"Skip cutting Side panel #2"`) |
| `src/objects.rs` | The `Objects & Parts` tree (instances with their features and a count, search, hide, skip, lock, rename) |
| `src/deps.rs` | What deleting an instance, or a shape inside a Part, takes from operations |
| `src/stale.rs`, `src/toolpath/` | Consume `expand::project` for `OpKey` and `OpInput.shapes` |
| `src/workspace.rs` | `step` (`"design"` / `"operations"` / `"export"`), `ops_split`, `export_tab` |
| `gui/src/actions.rs` *(new)* | The action list that menus, palette, right-click menus, shortcuts, the step action and the tour read |
| `gui/src/csd.rs` | The header: centred step switcher, step action, Command Center button, project name, step-aware layout toggles, `☰` when narrow |
| `gui/src/main.rs` | No `viewtabs`; panels laid out per `Step`; generation paused in `Design`; the end-of-frame guard in test builds |
| `gui/src/panels/` | Step-aware left panel; the `Operations` right panel with cards drawn from `opkind`; the `Export` right panel (`Export` / `G-code` / `Notes`) |
| `gui/src/canvas/` | Pick-safe `Operations` and the Arrange toggle; Part edit mode and live siblings; cross-instance highlight; clicks mapped through provenance |
| `gui/src/scenes.rs` | `PUTIACNC_STEP=design\|operations\|export`, `PUTIACNC_OPS_SPLIT=1`, `PUTIACNC_EDIT_PART=1` for screenshots |

## Verification

Every phase runs `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `tests/docs_links.rs`, the CLI
flow with `putia-gcode` (exit code and `note:` lines, `tests/data/` and `examples/projects/`), and, for GUI phases, `scripts/shot.sh`
and `scripts/shot-sweep.py`, as `AGENTS.md` asks. Goldens are checked with `git diff --stat main -- tests/golden tests/data`.

| Goal | Proof |
|---|---|
| 1 Shape ids | Ids unique after every edit kind (unit tests and the fuzz run); the samples round-trip; `changes` tests pass by id; goldens unchanged |
| 2 One writer | The undo test edits every `ProjectData` field alone and expects one step; *Make Part* undone (toolbar or Ctrl+Z) leaves no orphan `PartDef` and no doubled shape; the end-of-frame guard is green over `fuzz`, `audit` and the walkthrough; no `project.data` write outside `document.rs` (compile) |
| 3 Header switcher | `csd` layout tests at 1440, 960, 760 and 680 px in English, Italian and the pseudo-locale; screenshots of all three steps |
| 4 Stage chrome | `layout_tests` for `Design`, `Operations` (plain and split) and `Export` (all three tabs) in `en`, `it`, `pseudo`, mm and inches |
| 5 Quiet sketching | GUI test: edits in `Design` start no generation and keep the drawing warnings current; entering `Operations` or `Export` starts one at once |
| 6 Pick-safe Operations | GUI canvas test: a drag over a shape in `Operations` selects without moving `pts`; tabs, start points and clamps drag; `R` switches to `Design` and keeps the selection |
| 7 One action list | Every menu item, palette entry and shortcut comes from it (a test reads `menu.rs` and `commands.rs` for calls outside it); the clash test |
| 8 Cards from the core | No `kind == "` in `gui/src/panels/` (test); per kind, the same settings shown before and after; `disabled_lint`, `tips`, the dialog audit in mm and inches |
| 9 Mirror-copy | Unit tests: `ops`, tabs and the start point on a square, a rounded rectangle and an open path, mirrored both ways; a simulation test of identical mirrored cuts; `opt-mirror-start` golden; each changed golden explained |
| 10 Linked Parts | Unit tests: `to_world` / `to_local` round trip at arbitrary rotations with and without the mirror; one encoding per placement; winding; start points; rotated and mirrored tabs; a skipped instance gives no moves while a hidden one still does; Inlay on a two-instance Part refused, on a one-instance Part allowed; a live grid of an instance expands as the same instances placed by hand. A simulation test of a pocket-and-profile Part placed normal, turned 90° and mirrored. `putia-gcode` on a multi-instance fixture with `verify` and `crosscheck` passing |
| 11 In-place edit, cross-instance | GUI walkthrough: make a Part → duplicate and mirror-copy → Operations: attach Profile, Pocket and tabs → Design: double-click the mirrored instance → resize the pocket → undo, redo → both instances' toolpaths and simulation update the same; *Make unique* detaches one |
| 12 Core decides | A dependency test: `src/toolpath/strategy/`, `src/post/`, `verify.rs`, `replay.rs` and `crosscheck.rs` import neither `parts`, `arrays` nor `expand`; the readers import neither `toolpath` nor `post` |
| 13 Existing projects | Goldens byte-identical except phase 6's start-point fix, each file explained |
| 14 Quality gates | `disabled_lint`, `tips`, `audit`, `fuzz` (extended with Part actions, step switching and gestures) and `scripts/shot-sweep.py` green |

By hand (the maintainer):
1. Walk through a real multi-part sign or cabinet-side job:
   - **Design**: import an SVG, Convert to Part, mirror-copy the left and right sides.
   - **Operations**: assign a pocket, a profile, tabs and clamps; check the `2D + 3D` split.
   - **Export**: scrub the 3D simulation, read the warnings, export the G-code.
2. Jump back to **Design**, double-click the mirrored side, move a hole, and undo and redo it. Jump to **Export** and check that both
   sides moved symmetrically and that the export passes `verify` and an air cut.

## Roadmap

**Prerequisites:**
- [app-architecture](../app-architecture/spec.md) phases 0–5: jobs, Export from a snapshot, `Arc` relief, `edit_ver`, `scenes.rs`,
  `Document` and the other parts of `App`.
- [toolpath-pipeline](../toolpath-pipeline/spec.md) phases 0–4: strategies, typed notes, the cache and cancellation.
- "Before the sprint", above.

The pipeline's phases 5 and 6 (corner relief, bore) move after this sprint's phase 5, so they add rows to the settings table.
App-architecture's phase 6 (lints) can land at any time.

Each phase lands in order, and only when its gate passes.

| Phase | What | Gate | Effort | Status | PR |
|---|---|---|---|---|---|
| 0 | **Guards:** the every-field undo test, the reader dependency test and the `AGENTS.md` line (added here if "Before the sprint" has not landed); a golden case with a live array (`live-array`) | only new tests and goldens | S | open | |
| 1 | **Shape ids:** `LoopData.id`, `sid`, `TabPt.s`; selection, `changes`, live arrays and tabs by id; the index bookkeeping removed | goldens unchanged; round trip; ids unique under fuzz | M | open | |
| 2 | **The document in the core:** `Document` to `src/document.rs`; `edit`, gestures, `Changed`; history by exhaustive destructuring; widgets commit copies; the end-of-frame guard | goldens and sample JSON unchanged; the every-field undo test; guard green | M | open | |
| 3 | **Three-step shell and header:** `src/workflow.rs`; the switcher centred in `csd::header`, the step action, the Command Center button, layout toggles, the project name; `Ctrl+1`/`2`/`3`; `viewtabs` removed; step-scoped panels; `workspace.rs` and `scenes.rs`; **the action list** | `layout_tests` in all three steps, languages and units; the clash test; goldens unchanged; screenshots of all three steps | M | open | |
| 4 | **Stage ergonomics:** paused generation in `Design` (from `Changed`); `checks::drawing`; badges and card notes from typed notes; the pick-safe canvas, Arrange and the jump to Design; the Machine/Stock chip and Clamps in `Operations`; the consolidated `Export` tab | paused-generation and pick-safe tests; goldens unchanged; walkthrough and screenshots | M | open | |
| 5 | **Operation cards from the core:** `src/opkind.rs`, the settings table, cards drawn from it, defaults moved into the core | no `kind == "` in `gui/src/panels/`; the same settings per kind; goldens unchanged; audit in mm and inches | M | open | |
| 6 | **Mirror-copy and start points:** start point kept by `mirror_x` / `mirror_y` (Mirror, live arrays, later instances); `mirror_copy_selection`; menu, right-click and `Ctrl+K` entries | unit and simulation tests; `opt-mirror-start`; every changed golden explained | S | open | |
| 7 | **Core Parts and one expansion:** `PartDef`, `PartInstance`, `PartTabPt`, `src/parts.rs`, `src/expand.rs` (arrays and instances, provenance), `SelItem`; `toolpath`, `stale`, `checks`, `pieces`, `setupsheet`, `deps`, `objects`, `changes`, `why` and `putia-gcode` on it | unit, simulation, `verify` and `crosscheck` tests on turned and mirrored Parts and live grids of instances; skip and inlay tests; existing goldens byte-identical | M–L | open | |
| 8 | **Design step Part UX:** Make Part (`Ctrl+Shift+P`), *Convert to Part*, Duplicate / Mirror-copy / Array / Nest for instances, the `Objects & Parts` list (eye, lock, scissors), *Make unique*, *Break into shapes*, in-place Part edit mode | walkthrough and fuzz with Parts; screenshots of the list and the edit bar | L | open | |
| 9 | **Operations step Part UX:** cross-instance selection and highlight, attach and detach, shared tabs and start points on normal, turned and mirrored instances, hover links, delete warnings | the end-to-end GUI and simulation test; screenshots | M | open | |
| 10 | **Polish:** the narrow header (`☰` below about 760 px, one row down to 680 px, Italian), the quick tour, the palette and the shortcut list from the action list, Italian translations, the full sweep, `audit` and `fuzz` | CI and `shot-sweep.py` clean; no missing translations or hover help | S–M | open | |
| 11 | **Operations by layer (optional):** `OpParams.layers`; the Layers list and card row in `Operations`; the expansion and `stale` | `opt-layer-op`; no existing golden changed | M | open (may move to the next sprint) | |

S is about one session, M two or three, L more.

## Risks and decisions

| Risk | Impact | Mitigation |
|---|---|---|
| Shape ids touch the selection (345 uses in 39 GUI files) | Merge conflicts; a missed index | After app-architecture's `App` split, no other GUI phase open; a rename script kept in the phase log; the compiler finds the rest (`u64` ids against `usize` indices) |
| An edit still bypasses `Document::edit` | An edit without undo or regeneration | The project is private to `Document`; the end-of-frame guard in test builds over `fuzz`, `audit` and the walkthrough |
| A new `ProjectData` field is neither drawing nor rest | It falls out of undo again | The exhaustive destructuring does not compile until the field is placed |
| Copying the project for each edit costs time on big projects | A slow drag | One copy per gesture, compared against at the end; the relief is shared (app-architecture 3a); measured in phase 2 |
| The header crowds at 680 px or in Italian | Overlapping text or clipped tabs | Hide, in order: the project name, the Command Center button, the step action; then fold the menus into `☰`. `csd` width tests in `en`, `it` and `pseudo` at 680, 760, 960 and 1440 px |
| The step action duplicates Export in the Export tab | Two buttons for one thing | Both are the same action from the list; the header one hides on narrow windows, the panel one is always there |
| Points creep during in-place editing of a turned or mirrored instance | Points move by 1 µm on repeated drags | `PartDef.loops` stay in local integer µm; `to_local` only for pointer positions and deltas |
| A placement with two encodings | Equal placements compare unequal (cache, labels) | One `mirror` flag; rotations kept in `[0°, 360°)` |
| `OpKey` misses an instance's move, mirror or skip | A stale cached toolpath | `OpKey` hashes the expanded shapes of `OpInput` (points, start points, projected tabs, skipped instances); cached-against-uncached tests |
| Live arrays and Parts drift apart | Two rules for copies (tabs, start points, inlay) | One expansion stage, one start-point rule in `shapes`, one inlay rule (open question) |
| A skipped instance is forgotten | A part missing from the job | Drawn with a "not cut" mark; the Export summary lists every skipped instance; `checks::drawing` names an all-skipped Part |
| Inlay on a multi-instance Part | Ambiguous plug placement | Refused (decided): a note at generation and a greyed-out Inlay button until the instances are broken into shapes |
| The settings table changes what a card shows | A setting disappears or moves | A per-kind test compares the settings shown before and after; screenshots of every kind |
| The screenshot hooks (`PUTIACNC_VIEW`) break `shot-sweep.py` | Broken visual checks | `scenes.rs` and `scripts/shot-sweep.py` updated in phase 3 with `ViewTab` |

### Decisions

Decided by the maintainer (1 Dec 2026), unchanged:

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
| Inlay on a multi-instance Part | Refused with a note and a greyed-out Inlay button; *Break into shapes* first. One non-skipped instance is allowed | No ambiguous plug placement; one rule in `parts::inlay_conflicts` |
| Hiding versus not cutting an instance | `hide` is visual only; `skip` (*Skip cutting*, scissors in `Objects & Parts`) leaves the instance out of every operation, like LightBurn's per-layer *Output* | Nothing skipped by accident, nothing skipped invisible |
| Header on macOS and its layout | The native macOS title bar planned in `TODO.md` is dropped; the app's own header on every platform, after OrcaSlicer (centred stage tabs, the stage's action at the right) and VS Code (menus left, Command Center, layout toggles, `☰` when narrow) | One header for all platforms; one row even at 680 px |
| Shortcuts | `Ctrl+1` / `Ctrl+2` / `Ctrl+3` for the steps, `Ctrl+Shift+P` for Make Part (free in `gui/src/shortcuts.rs` at v0.8.0) | Phase 3 adds the step keys, phase 8 Make Part; the clash test reads the action list |

Proposed in the review of the first draft (1 Dec 2026), to be confirmed:

| Question | Proposal | Why |
|---|---|---|
| Scope | One sprint in three parts: the document underneath (phases 0–2), three steps (3–5), mirror-copy and Parts (6–10), with operations by layer optional (11) | Parts and the steps both need ids and one writer; doing them in one sprint keeps them consistent |
| Prerequisites | App-architecture 0–5 and pipeline 0–4, not both sprints entirely; pipeline 5–6 after this sprint's phase 5 | Nothing here needs corner relief, bore or the lints; their controls become table rows |
| Shape identity | Stable ids (`LoopData.id`, counter `sid`); selection, tab anchors, Parts and provenance by id | Parts move shapes between lists, which shifts every index (Review, 3) |
| Writing the project | `Document` in the core, `Document::edit` the only writer, gestures, `Changed`, a guard in test builds | Undo already loses two kinds of edit (Review, 2); answers app-architecture's open question on `Document` |
| Drawing versus rest | One exhaustive destructuring in `history.rs`; no fields moved into sub-structs | The same guarantee without about 1,050 changed lines |
| View state in undo | `act` and `hidden_ops` neither compared nor restored by undo | Choosing an operation or hiding one in the 3D view is not an edit |
| Start points under mirror | Measured again on the mirrored shape, in `shapes::mirror_x` / `mirror_y`, for every mirror | The draft's `1 − s` is off by the closing edge (Review, 4); live-array copies have the same bug today |
| Instance transform | `mirror: bool` + `rot_deg`, no `mirror_y` | One encoding per placement (Review, 5) |
| Live arrays and Parts | One expansion stage (`expand.rs`) with provenance; a live grid of an instance stays live and flattens into instances | Two instancing mechanisms must not drift (Review, 1) |
| Drawing warnings while paused | `checks::drawing`, without a toolpath | The generator's drawing notes would go stale in Design (Review, 7) |
| Actions | One action list for menus, palette, right-click, shortcuts, the step action and the tour | Each Part and step action has up to five triggers (Review, 8) |
| Operation cards | `OpKind` and a settings table in the core; the card drawn from it | The Operations step's cards hold 46 kind tests and set defaults (Review, 6) |
| Generation and the post | Still one call (generate, post, read back), as today | The 2D overlay needs only moves, but with the cache the post and read-back are cheap; revisit only if Operations feels slow |

## Open questions

- **Old projects' ids and manual tabs.** Shapes without an id get a fresh one on load: nothing is converted, since no old value exists.
  Manual tabs anchored by index (`TabPt.l`) are an old value. The proposal follows `AGENTS.md`: they are not read, and the project
  opens with a note naming the operations whose manual tabs must be placed again, as an old project's machine must be chosen again.
  Keep that, or refuse such files?
- **Inlay on live arrays.** Main allows an inlay plug operation on shapes in a live array (`pieces::split` expands arrays first), while
  this spec refuses one on a multi-instance Part. Apply the Part rule to live arrays as well (proposed: yes, one rule in
  `parts::inlay_conflicts`), or allow both?
- **`Ctrl+Shift+P`.** The header follows VS Code, where `Ctrl+Shift+P` opens the command palette. Users coming from VS Code may press it
  for the palette. Keep it for Make Part, as decided, or make it a second key for the palette and give Make Part another?
- **Relief and backdrop in the drawing undo.** They are moved like shapes on the canvas but count as "rest" (the toolbar undo leaves
  them). Move them to the drawing part?

## Sources

- The maintainer's requirements and decisions (1 Dec 2026), and the first draft of this spec (76270d6).
- A review of the first draft against main at 727e51f:
  - the code read: `src/history.rs`, `src/arrays.rs`, `src/shapes.rs` (`mirror_x`, `mirror_y`, `ring_mm`, `point_at_fraction`,
    `fraction_at`, `repair_refs`, `tabs_after_delete`), `src/model.rs`, `src/changes.rs`, `src/pieces.rs`, `src/toolpath.rs`
    (`generate_with`'s notes), `src/replay.rs`, `gui/src/app/` (`mod.rs`, `edit.rs`, `generate.rs`), `gui/src/panels/project.rs`,
    `gui/src/commands.rs`, `gui/src/array.rs`, `gui/src/main.rs`;
  - a scratch test of `History::classify` on 727e51f (array spacing and a new layer: no undo step), since removed;
  - counts with `grep`: `.loops` uses, `kind == "…"` tests, history and `touch()` calls, selection uses.
- Code inspected for the first draft at v0.8.0: `gui/src/main.rs`, `gui/src/csd.rs`, `gui/src/view3d.rs`, `gui/src/panels/` (`mod.rs`,
  `project.rs`, `bottom.rs`), `gui/src/app/edit.rs`, `gui/src/array.rs`, `gui/src/wsui.rs`, `gui/src/shortcuts.rs`, `src/model.rs`,
  `src/shapes.rs`, `src/selection.rs`, `src/objects.rs`, `src/deps.rs`, `src/workspace.rs`.
- [`ARCHITECTURE.md`](../../../ARCHITECTURE.md), [`AGENTS.md`](../../../AGENTS.md), [`TODO.md`](../../../TODO.md), the
  [intuitive-workflow spec](../intuitive-workflow/spec.md), the [toolpath-pipeline spec](../toolpath-pipeline/spec.md) and the
  [app-architecture spec](../app-architecture/spec.md).
