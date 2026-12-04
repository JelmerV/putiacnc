# Phase 9: Parts in the Operations step

[Index](README.md) · [Specification](spec.md) · [Previous: phase 8](phase-8-design-parts.md)

**Status: done, on branch `feat/three-step-phase9` (stacked on phase 8, #65), in review.**

In Operations, a click on a placed Part picks the **feature**: the Part's shape, lit on every instance at once. The status bar
says "Part feature · 3 instances". With the feature selected, the ordinary controls reach every instance:

- Add an operation, or Edit shapes… → Add / Remove / Replace. The operation then cuts that shape of the Part on every instance.
- Drag the start marker. The start is kept in the Part, so each instance starts at the same place of its outline, mirrored ones
  included.
- Place, drag or remove manual tabs. The Part holds the tab, and every instance shows it and is cut with it.

With Arrange on, a click picks the whole instance again, as in Design.

## What changed

- **Core** (`src/parts.rs`), "Part features in the Operations step", each with a test:
  - Picking:
    - `pick_feature(d, p, tol)`: the feature and the instance it was picked on, through `expand::for_display`.
    - `features_in_box`: the box selection, enclosed or touched.
    - `pick_instance` is now `pick_feature`'s instance.
  - `feature_ids(d, sel)`: the Part shapes an operation edit reaches. These are the Part shapes in the selection, and every
    shape of a selected instance's Part.
  - `feature_instances` and `feature_label`, for the status bar.
  - `feature_world`: a Part shape as one instance places it.
  - Start points: `set_feature_start(d, shape, inst, w)` brings the pointer into the Part's coordinates (`to_local`) and measures
    the fraction there. `reset_feature_start` clears it.
  - Tabs:
    - `placed_tabs` and `nearest_feature`;
    - `add_part_tab`, `move_part_tab` and `remove_part_tab`, which keep the tab in the Part's millimetres;
    - `part_tab_count`, `clear_part_tabs`, and `seed_part_tabs`, which gives the Part's shapes evenly spaced starting tabs when an
      operation switches to manual tabs, as `shapes::auto_tabs` does for top-level shapes.
- **`src/shapes.rs`**:
  - `add_operation` and `edit_operation_shapes` (Add, Remove, Replace) reach the shapes of Parts through `parts::feature_ids`.
  - A removed link also drops the Part's tabs for that operation on that shape.
- **`src/workflow.rs`**: `CanvasPolicy.features`. In Operations without Arrange, a click picks features.
- **`src/document.rs`**: `Document::pick_feature`, a top-level shape or else a Part's feature. `App::pick_shape` chooses between it
  and `pick_shape` by the policy.
- **Window**:
  - **Canvas**:
    - In Operations, an instance's shapes are drawn solid at full strength, like shapes, not dashed and muted. Live-array copies
      stay dashed.
    - A selected feature is drawn selected on every instance. The operation under the pointer (hover links) lights its Part
      shapes too.
    - Hovering a feature lights its operations' cards.
    - A click remembers the instance it was made on (`CanvasState.feature_inst`).
    - A double click on a feature does nothing in Operations: the Part is edited in Design.
  - **Start marker** (`gui/src/startpt.rs`): a selected feature has its marker on the instance it was picked on, else the first
    shown instance. Dragging goes through `set_feature_start`, a double click through `reset_feature_start`.
  - **Tabs** (`gui/src/canvas/tabs.rs`):
    - `TabRef { Own(index), Part { part, index } }` names a tab. `nearest_outline` also finds the Part shapes of shown instances.
    - A click on a placed Part adds a Part tab. A Part tab is dragged along the Part's shapes on whichever instance the pointer
      is on, and a right-click removes it.
    - Part tabs are drawn on every instance. The tab bar and the card count them.
  - **Operation cards** (`gui/src/panels/project.rs`):
    - "{n} shapes" counts the shapes as they are cut: every placement of a Part and every live-array copy. Before, "0 shapes" was
      shown for an operation on a Part.
    - Edit shapes… sees the Part shapes, and so do the highlighted cards of the selection.
    - Tabs: "{n} tabs" includes the Part's. Clear removes them too. Automatic → Manual seeds them, and Manual → Automatic clears
      them.
  - **Delete** (`gui/src/delask.rs`):
    - Deleting instances asks first when an operation cuts their Part ("Profile outside loses 1 instance (1 remain)", or "loses
      the part Bracket").
    - Detach in that window takes only the top-level shapes out, never a Part's shape (that would reach every instance).
    - Del on a feature deletes nothing. A note says the Part's shapes are deleted in the Part editor.
  - The selection bar no longer drops the ids of instances and features from the selection: it keeps every id `ids::all_ids`
    knows. `sel_info` counts features.
  - The status bar: "Part feature · N instances".
  - `PUTIACNC_FEATURE=id` scene (in `docs/testing.md`).

## Decisions taken in the phase

| Decision | Why |
|---|---|
| The instance a feature was clicked on is kept in `CanvasState`, not in the selection | The selection stays one id per item (phase 7). The instance only says where the start marker is drawn and dragged; the edit lands in the Part either way |
| Manual tabs keep no preview marks (`Output.tab_marks` holds automatic tabs only), so the end-to-end test counts the cutter's lifts | That is how the generator already works for top-level manual tabs. The lifts are what the machine does |
| Detach in the delete window ignores instances | Detaching a Part's shape from an operation changes every instance. The delete window only lists what the operations lose |
| Switching an operation back to automatic tabs drops its Part tabs | The rule of phase 7: Part tabs apply only to manual-tab operations. Keeping them would bring old tabs back on the next switch |

## Tests

- `src/parts.rs`, `features_are_picked_attached_tabbed_and_started_on_every_instance`, on a Part with one instance as drawn and
  one mirrored and turned:
  - picking on each instance, box selection, the status-bar label;
  - attach and detach through `edit_operation_shapes`, counted in the cut;
  - a new operation on a selected instance takes every shape of its Part;
  - a tab placed on the mirrored instance lands at the right local point. It shows on both instances, drags on the other one, and
    is cut on both;
  - seeding and clearing;
  - a start set on the mirrored instance starts both placements at the same place of their outlines.
- `src/workflow.rs`: Operations picks features, and Arrange picks instances.
- `gui/src/walkthrough.rs`, `in_operations_a_click_picks_a_part_feature_and_its_tabs_and_start_apply_to_every_instance`, the
  end-to-end GUI and simulation test, on `tests/data/parts.project.json` (three instances, one in a live grid: four placements):
  - a click on the turned instance picks the outline feature. With Arrange on, it picks the instance;
  - the start marker on the turned instance, dragged. Every placement's profile then plunges beside its start point, and
    `verify` finds no hazard;
  - a tab placed on the turned instance: the cutter lifts for it on all four placements alike;
  - the pocket feature picked on the mirrored instance and detached: nothing is pocketed. Undo brings it back in one step.
- `gui/src/delask.rs`: deleting an instance asks and names what the operation keeps. Del on a feature leaves it with a note.
- `gui/src/startpt.rs`: the existing tests, with `drag_to` taking the instance.

## Verification

- `cargo clippy --locked --workspace --all-targets -- -D warnings`: clean, after two fixes. A complex tuple got the type alias
  `TabSpot`, and a nested `if` became a match guard.
- `cargo test --locked --workspace --no-fail-fast`: 1279 passed, 15 ignored, 1 failed: `tips::every_tool_shape_in_the_tool_window`.
  - It passes alone. In the full run the new Operations walkthrough opens `tests/data/parts.project.json`, whose tools are not in
    the default library. `sync_tools` merged them into the tool library, and the next frame saved it into the config folder that
    all the tests of the process share. The tests after it then drew a longer tool list, whose last rows were off the screen.
  - The walkthrough's frame helper now never writes the tool library (it clears `libs_dirty` before each frame).
  - The GUI tests were run again in full after the fix.
- Goldens: none changed. `putia-gcode tests/data/parts.project.json` exits 0 with no `note:` line. The file is the same, byte for
  byte, as phase 8's.
- Screenshots (`scripts/shot.sh -s 8` on `tests/data/parts.project.json`):
  - `PUTIACNC_FEATURE=1` (the outline):
    - the outline is drawn selected and solid on all three instances, and the grid's copy of the first is dashed;
    - the S marker sits on the first instance's outline;
    - the profile's two tabs show on every placement (8 marks);
    - the status bar reads "Part feature · 3 instances".

    The Cut out card said "1 shape" in its Edit shapes row (it counted the Part's one shape). It now says "4 shapes", the
    placements that are cut, as the header's count does.
  - `PUTIACNC_STEP=operations` with nothing selected: the instances drawn like shapes in their operation colours, the pockets and
    the holes cut on every placement.

## Open problems carried forward

- The object list shows instances, not the features inside them (the spec's tree has the features under each instance).
  Features are picked on the canvas.
- The status bar's "{n} shapes" counts top-level shapes only. The Part features are in "Part feature · N instances".
- A start marker or tab on a live-array copy of an instance is not draggable there; the copy follows its original.
