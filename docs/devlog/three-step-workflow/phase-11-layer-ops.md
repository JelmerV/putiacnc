# Phase 11: operations by layer

[Index](README.md) · [Specification](spec.md) · [Previous: phase 10](phase-10-polish.md)

**Status: done, on branch `feat/three-step-phase11` (stacked on phase 10), in review.**

LightBurn's way of working, adapted to CNC (the spec's "Part D"). An operation can cut whole layers. Tick the "Cut out" layer on the
profile, and everything drawn on that layer is cut out, also what is drawn there later. The links to shapes stay as they were, and
an operation cuts both: its linked shapes and the shapes on its layers, each shape once.

## What changed

- **Model** (`src/model.rs`):
  - `OpParams.layers: Vec<i64>` (JSON `layers`, left out when empty, so no existing project or golden changes).
  - `ProjectData::op_cuts(o, l)`, `cut_by(l)` (the operations that cut a shape, linked or by layer, in list order),
    `op_layers(id)` and `ops_cutting_layer(id)`.
  - `ProjectData::remove_layer(id)`: the layer's shapes (Part shapes too) go to the first layer, and every operation stops cutting
    it. Before, the window deleted a layer itself and left Part shapes on the old id. Layer ids are reused (`max + 1`), so an
    operation that kept the id would start cutting the next new layer.
- **Expansion** (`src/expand.rs`): `for_cutting` links each shape on an operation's layers to it, in the expanded copy only. That
  covers array copies, the shapes of placed instances and hidden layers. The copy's `layers` are emptied, so expanding twice is
  expanding once, and a project whose only extra is an operation by layer is expanded too (it is no longer "plain"). The
  generator, the checks, the cache keys and `stale` read only links, so they follow with no change.
- **`cut_by` where "cut by" is meant**:
  - `objects`: the operations of a row, and of a Part row.
  - `deps`: what deleting shapes or instances takes from an operation.
  - `parts::inlay_conflicts`: an inlay by layer on a multi-instance Part or a live array is refused as one linked by hand is.
  - `stale` and the checks already go through `expand::cutting`.
- **New operations do not inherit layers**: `shapes::add_operation` starts from the last operation's settings, and now clears its
  `layers` there, as it clears the preset link.
- **Presets** (`src/op_presets.rs`): layers belong to the project, like manual tabs. A preset does not save them, and reapplying
  one keeps the operation's.
- **Settings table** (`src/opkind.rs`): `Setting::Layers`, a row for every kind that takes shapes, shown once the operation has a
  layer. `opkind::settings` (what a strategy reads) includes it.
- **Window**:
  - Operation card: Edit shapes… → *Cut whole layers*, a tick per layer. The *Layers* row, "Also cuts layers:", has one button per
    layer to stop. *Select operation shapes* also takes the shapes cut by layer.
  - Layers list (`gui/src/layers.rs`): under a layer that operations cut whole, "Cut by Profile outside, Pocket". Deleting a layer
    goes through `remove_layer`.
  - Used-by chips (`gui/src/usedby.rs`): a selection that an operation cuts only by layer shows "Profile outside (by layer)", with
    no ×. Detaching would not stop the cut, and the tip says what does.
  - Canvas: a shape cut by layer gets its operation's colour, badge, solo fade and hover light.
- **Italian**: the ten new texts.
- **Docs**: `ARCHITECTURE.md` (Data, `expand`, `layers.rs`), `docs/features.md` (Layers), CHANGELOG.

## Decisions taken in the phase

| Decision | Why |
|---|---|
| The *Layers* row shows only once the operation cuts a layer; layers are ticked in Edit shapes… | Most projects never use it, and the spec's row on every card would add a line to each. Edit shapes… is where an operation's shapes are chosen. The rows fixture of phase 5 (`tests/data/op_card_rows.json`) then stays as recorded |
| The layer links are added after the copies are made, at the end of `cut`, not as a "step 0" before them | Copies carry their source's layer, so the result is the same. Done last, one pass covers top-level shapes, array copies and Part shapes alike |
| The Layers list shows its "Cut by" line in both steps | A layer row is the same row in Design and Operations. The line is short, and only there when an operation cuts the layer |
| A selection cut only by layer has no × chip | Detaching removes a link, and there is none. The tip says how to stop the cut: another layer, or untick the layer |

## Tests

- `src/expand.rs`, `an_operation_cuts_every_shape_on_its_layers_once_hidden_layers_and_part_shapes_included`, on a hidden layer
  holding a new shape, the circle (also linked by hand) and a Part's inner rectangle (three placements):
  - the profile cuts one more top-level shape and three more placements, and the circle once;
  - no shape holds a link twice;
  - the expansion's operations hold no layers, and expanding again borrows;
  - the project itself is unchanged, and `cut_by` answers for a top-level shape, a doubly cut one and a Part shape;
  - `remove_layer` moves the Part shape off it and empties the operation's layers;
  - layer 0 (the first layer) on a plain project.
- `tests/golden.rs`:
  - the new case `opt-layer-op` (every post): three rectangles on "Cut out", the last also linked by hand, and a pocketed circle
    on the first layer;
  - `an_operation_by_layer_cuts_as_the_same_shapes_linked_by_hand`: the same project with the rectangles linked by hand writes the
    same files, byte for byte.

## Verification

- `cargo clippy --locked --workspace --all-targets -- -D warnings`: clean.
- `cargo test --locked --workspace --no-fail-fast`: 1285 passed, 15 ignored, none failed. The rows fixture test
  (`tests/opkind_cards.rs`) and the strategy-settings test pass with the new row.
- Goldens: the new `opt-layer-op` only (10 files, written with `UPDATE_GOLDEN=1 cargo test --test golden golden_opt_layer_op`).
  The whole golden suite passes, and `git status tests/` shows no other change.
  - In its G-code, operation 1 (outside) has one pass per rectangle, three in all, so the rectangle that is also linked by hand is
    cut once. Operation 2 then pockets the circle.
- `putia-i18n extract`: 2564 texts. `check it`: 2564 of 2564.
- CLI:
  - `putia-gcode tests/data/parts.project.json` exits 0 with no `note:` line, byte-identical to `tests/golden/parts`.
  - A copy of it where the Cut out profile cuts a "Cut out" layer instead of the Part outline's link, with a new unlinked "Shelf"
    rectangle on that layer: exit 0, no `note:` line, 871 lines. The Shelf and every placement of the outline are profiled.
- Screenshot of that project in Operations (`scripts/shot.sh -e PUTIACNC_STEP=operations`):
  - the Shelf has the profile's toolpath, and so do the four outline placements;
  - the Cut out card reads "5 shapes" with "Also cuts layers: Cut out ×";
  - the Layers list shows "Cut by Cut out" under the layer, and the Shelf's object row names Cut out.

## Open problems carried forward

- The delete window's *Detach* (phase 2) detaches links. For a shape an operation cuts by layer it changes nothing: the shape is
  still cut. The question lists the loss correctly.
- Manual tabs and the start marker look for linked shapes only (`gui/src/canvas/tabs.rs`, `parts::nearest_feature`,
  `gui/src/startpt.rs`). A shape that an operation cuts by layer is cut with evenly spaced tabs, or none, and from its automatic
  start, until it is also linked.
