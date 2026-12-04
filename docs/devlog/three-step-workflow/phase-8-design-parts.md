# Phase 8: Parts in the Design step

[Index](README.md) · [Specification](spec.md) · [Previous: phase 7](phase-7-parts.md)

**Status: done, on branch `feat/three-step-phase8` (stacked on phase 7, #64), in review.**

Parts can now be made, placed, listed and edited in the app. Select shapes and press `Ctrl+Shift+P` (Edit → Make part) to make
them one Part, placed where they were. Its instances are moved, turned, mirrored, copied, arrayed and nested like shapes. To change
the Part, double-click an instance. The Part opens in place, the other placements are drawn dimmed around it and follow each change
live. Done or `Esc` writes the changes back to every instance as one undo step. The object list becomes `Objects & Parts`. Each
Part has a row, with its instances under it, and each instance has a scissors toggle to skip it from the cut.

## What changed

- **Core** (`src/parts.rs`), the instance operations the window calls, each with a test:
  - `selection_bbox`, `selected_instances` and `translate_selection`: move shapes and instances together.
  - `rotate_instances` about a centre, `delete_instances`, `duplicate_instances` and `set_skip`.
  - `pick_instance` (through `expand::for_display`, so what is picked is what is drawn) and `instances_in_box` (enclosed or
    touched).
  - `shape_local`, the inverse of `shape_world`.
  - The edit session:
    - `edit_session(d, inst)` builds a sub-project. It holds the Part's shapes, placed as that instance places them, with the
      main project's operations, layers, tools and stock. Its manual tabs are the Part's tabs, placed.
    - `commit_session(d, inst, sub)` brings the shapes back through `shape_local`. It keeps the main project's own tabs and takes
      the session's operations, layers and next id. A Part left empty is removed with its instances.
    - `session_ghosts(main, inst, sub)` gives the other placements of the Part as they would be with the session's shapes.
  - `make_part` asks `why::make_part`, so the menu and the core refuse the same selections.
- **`src/document.rs`**:
  - `Document::session(data)` gives a document for the editor, with the same settings and a fresh history.
  - `Document::follow(other)` keeps `edit_ver` rising across the swap, so the caches keyed by it never see an old version again.
  - `sel_locked` counts locked instances. `pick_shape` falls back to `parts::pick_instance`.
- **`src/objects.rs`**:
  - `Row` gains `part`, `instance`, `skipped` and `depth`.
  - `part_rows` lists each Part ("Part · 3 instances", with the operations of its shapes), then its instances indented under it.
  - Rename, hide and lock reach instances. `rename_part` renames a Part.
- **`src/why.rs`**: `instances` (Make unique, Break into shapes, Skip cutting), `edit_part` (exactly one instance) and `make_part`
  (no instance in the selection). `editable` and the lock test know instances.
- **`src/checks.rs`**: `Kind::AllSkipped`, the check phase 7 left for the Skip cutting control. When every instance of a Part is
  skipped, Design says so once, naming the Part ("Every instance of the part Bracket is skipped, so it is not cut."). The canvas
  draws no marker for it, since it has no one place.
- **`src/arrays.rs`**: `create_for(d, sel, g)` links instances into a new live array before pruning it, so an array of instances
  only is kept. `array_of` finds the array of an instance.
- **Window** (`gui/`):
  - `gui/src/app/part_edit.rs` (new): `PartEditCtx { part, instance, name, main, ghosts }` in `CanvasState`, and the App
    methods:
    - `enter_part_edit` swaps the session document in and stashes the main one;
    - `finish_part_edit` commits one "Edit part {name}" step, or none when nothing changed;
    - `part_edit_guard` closes the editor when the step leaves Design. Opening, saving and Save as close it first;
    - `make_part_from_selection`, `make_unique_selection`, `break_selection`, `toggle_skip_selection`.
  - **Actions** (`gui/src/app/actions.rs`): `MakePart` (`Ctrl+Shift+P`), `EditPart`, `MakeUnique`, `BreakShapes` and `SkipCut`
    (a checked entry). They are in the Edit menu, the right-click menu and the command palette. Select all includes instances.
  - **Canvas**:
    - a click, a drag or a box picks instances;
    - a drag moves shapes and instances together;
    - selected instances are highlighted;
    - double-click opens the Part editor;
    - in the editor, the other placements are drawn dimmed after the stock, with the bar "Editing part: Bracket (3 instances)" and
      Done at the top;
    - `Esc` closes the editor once nothing else is left to cancel.
  - **Edit tools on instances**: delete, duplicate, mirror, mirror-copy, rotate (Modify menu) and nudge. Align and Nest move each
    instance as one rigid unit. The Array tool makes a grid of instances, live or flattened.
  - **`Objects & Parts`** (`gui/src/objlist.rs`): shown as soon as there is an instance. Part rows, indented instance rows,
    a scissors toggle, skipped rows greyed, and a Part renamed from its row.
  - **Imported drawings**: *Convert to Part* on an import card makes its shapes one Part named after the file.
  - `Icon::Scissors`.
  - The recovery file is not written while the editor is open: the document then holds only the Part.
- **Scenes**: `PUTIACNC_EDIT_PART=1` opens the editor on the first instance (`docs/testing.md`).
- **Fuzz** (`gui/src/fuzz.rs`): six Part actions join the random run:
  - Make part, duplicate, skip, make unique, break, and open/close the editor with a nudge inside;
  - `broken()` checks the Part invariants (every instance names a Part, no Part without an instance, ids unique);
  - the editor is closed before the final undo-all.

## Decisions taken in the phase

| Decision | Why |
|---|---|
| The Part editor works on a sub-document swapped into `app.doc`, the main one stashed in `PartEditCtx` | Every existing tool (draw, node edit, offset, combine, text, tabs, the property panel) then edits the Part with no change and no `to_local` at each call. The placement is applied once, on entering and leaving |
| The editor's undo history is its own; leaving makes one step in the main history | The spec's "one undo step per edit session". Undo inside the editor steps through the session's changes |
| The selection stays `BTreeSet<u64>` | As in phase 7: ids are unique across shapes, Part shapes and instances, so `SelItem` is worked out from the id |
| Edit part has no shortcut | A plain `Enter` is the Line tool's finish key. Double-click, the menus and the palette open it |
| Circle and along-path arrays of instances are refused with a note | Those copies are turned per copy. A rotated live copy of an instance needs its own placement, which the expansion does not have yet. Flattened grids and live grids work |
| The canvas resize and turn handles are hidden for a selection that holds an instance | An instance is not scaled. Turning by a free angle goes through Modify → Rotate, which turns about the selection's centre |

## Tests

- `src/parts.rs`:
  - `shape_local` undoes `shape_world` for turned and mirrored placements;
  - moving, turning, deleting and picking instances;
  - an edit session writes back into the Part and reaches every instance.
- `src/objects.rs`: Parts are listed with their instances under them.
- `tests/parts.rs`: skipping every instance gives one `AllSkipped` finding naming the Part; cutting one instance again clears it.
- `gui/src/app/part_edit.rs`:
  - Make part selects the instance, in one undo step;
  - the editor changes every instance and undoes in one step, with the sibling following live;
  - closing without a change leaves no step;
  - skip, make unique and break on the selected instance;
  - duplicate, mirror-copy, rotate, nudge and delete on instances;
  - align, a live grid, the refused circle array and nest take instances as whole units.
- `gui/src/objlist.rs`: Parts show with their instances, and the scissors skips one.
- `gui/src/walkthrough.rs`, the walkthrough with Parts, with whole-window frames between the steps:
  - open `two_ops_toolchange`, select everything, Make part, Duplicate;
  - double-click into the Part, nudge a shape, Done (one "Edit part" step);
  - skip the copy, then cut it again;
  - Save as and open again;
  - export the G-code, break both instances into shapes, export again: the two files are the same, byte for byte.
- `gui/src/app/actions.rs`: the shortcut test now checks that `Ctrl+Shift+P` belongs to Make Part (it checked that the key was
  still free).
- `gui/src/fuzz.rs` with the Part actions.

## Verification

- `cargo clippy --locked --workspace --all-targets -- -D warnings`: clean (after one redundant closure in a test).
- `cargo test --locked --workspace --no-fail-fast`: 1274 passed, 15 ignored, 2 failed. Both failures were guards from earlier phases,
  and both are fixed:
  - `no_two_actions_share_a_key` still expected `Ctrl+Shift+P` to be free;
  - `app_lint::mut_app_functions_allowlist` caught the new bar function taking `&mut App`. It now takes `&App` and returns
    whether Done was pressed, so the allowlist does not grow.

  After the fixes, these all pass: the GUI tests of the actions, `app_lint`, `part_edit`, `objlist` and the walkthrough;
  `tests/parts.rs`; the core `checks` and `i18n` tests; `tests/i18n.rs`. `fuzz`, `scenes_matches_testing_docs`, `disabled_lint` and
  `tips` passed in the full run.
- `putia-i18n extract`: the template has the new texts (2550).
- Goldens: `git status tests/golden tests/data` is clean. Phase 8 changes no output.
- CLI: `putia-gcode tests/data/parts.project.json` exits 0 with no `note:` line (801 lines, 3383.8 mm, 3.2 min, as in phase 7).
- Screenshots (`scripts/shot.sh -s 8` on `tests/data/parts.project.json`):
  - Design: the left panel shows `Objects & Parts (4)`, with "Bracket · Part · 3 instances · Cut out, Pocket, Holes" and Bracket
    #1–#3 indented under it, each with an eye, a scissors toggle and a lock. The four placements are drawn on the stock.
  - `PUTIACNC_EDIT_PART=1`: the bar "Editing part: Bracket (3 instances)" with Done at the top of the canvas. The first instance's
    outline, pocket and holes are drawn as ordinary editable shapes, with their operation badges, and the other three placements
    are dimmed around them. The list holds the Part's four shapes (Outline, Rectangle 1, Point 1, Point 2), and the status bar says
    "4 shapes".

## Open problems carried forward

- Phase 9: picking a feature of a Part across its instances in Operations, tabs and start points on placed instances, hover links
  and delete warnings. The operation cards still count top-level shapes only.
- A selection that mixes shapes and instances is mirror-copied about two axes: the shapes about theirs, the instances about theirs.
- Circle and along-path arrays of instances (see the decisions).
