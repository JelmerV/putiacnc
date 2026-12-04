# Phase 4: stage ergonomics

[Index](../README.md) · [Specification](spec.md) · [Previous: phase 3](phase-3-shell.md)

Phase 4 makes each step behave like itself:
- Design draws without generating.
- Operations picks without moving.
- Export reads like a checklist.

The generator's notes are typed, and the drawing's own problems are known without a toolpath. Goldens, `.notes.txt` included, are
unchanged.

## What changed

- **Typed generator notes** (`src/toolpath/note.rs`):
  - `Output.notes` is a `Vec<Note>`, with `Note { level: NoteLevel, op: Option<usize>, code: NoteCode, text }`.
  - `text` is the old sentence, byte for byte. The golden writer writes `text`, and `Note` derefs to `str`, so `n.contains(…)`
    in tests still reads.
  - The job-wide notes in `generate_cached_with` give their level and code where they are pushed: `OutsideStock`,
    `StockExceedsMachine`, `NoOperation` and `MachineLimits`.
  - `toolpath::is_no_shapes_note` is gone. `pieces` and `split` filter on `code == NoShapes` and `op`.
  - `Toolpaths::add_setting_warnings` reads `level`, `op` and `code` (`DepthExceedsStock`). The V-carve notes of the cards read
    `op` and `Note::plain`.
- **`checks::drawing`**:
  - It finds `OutsideStock`, `StockExceedsMachine`, `NoOperation`, `OpenContour` and `EmptyOperation`, each with a translated
    title and a mark at the first shape concerned.
  - `checks::shapes_outside_stock` and `checks::stock_exceeds_machine` are the generator's own tests. The generator calls them
    too.
  - The GUI memoizes it per `edit_ver` (`App::drawing_findings`). Design shows it at the top of the left panel and as signs on
    the canvas.
- **Paused generation**:
  - `App::wants_toolpaths()` is `workflow::generates(step) || export window open`. The frame starts a generation only then.
  - `App::after_edit` cancels a running job when generation is paused (`cancel_generation`).
  - Entering Operations or Export starts the waiting generation on the next frame, and so does opening the export window.
  - Setup sheet, greyed out while toolpaths are stale, stays clickable while they are paused, and its click starts one.
  - `gen_deferred()` and `gen_running()` drive the badges. The canvas "Updating toolpath" badge shows only while a job runs.
- **`workflow::canvas_policy(step, arrange)`**:
  - It returns `CanvasPolicy { move_shapes, draw, edit_points, tabs, start_points, clamps }`.
  - The canvas asks it before:
    - a move, a resize or rotate handle (they are not drawn either);
    - a clamp, start-point, backdrop or model drag;
    - a drawing tool (the canvas drops back to Select);
    - point editing, placing tabs, or an arrow-key nudge.
  - The **Arrange** action (`A`, `StepOf::Operations`) and its checkbox in Operations' bottom bar turn moving on in Operations.
- **Operations' left panel**:
  - A Machine & Stock chip ("My CNC machine", then `200 × 150 × 12 mm · Oak · Z0 Stock top`). *Edit in Design* switches step
    and unfolds Machine and Stock.
  - Clamps, moved here from Design, then Layers and Objects. Imported & Text stays in Design.
- **Export tab**, above "What this will do":
  - An **Operations** list: name, time, cutter on hover, eye, Solo, and → to the card in Operations.
  - **Checks and warnings**: the findings inline (a click on one with a move shows it in 3D), "Checking the toolpath…" while they
    run, or a green "No warnings" line.
- **Badges**: the Operations tab has a dot while toolpaths wait and a spinner while they are worked out. The Export tab keeps
  phase 3's warning count.
- **Operation cards** show every info note of their operation, by `op`; until now only V-carve did. Warnings stay in the warnings
  list.

## Deviations and traps

- **The strategies still push sentences.** The ~90 notes inside the strategies are per operation. `Note::of_op(k, text)` makes
  them typed at the one place they leave the operation: the level comes from the `⚠ ` sign of their own sentence, and `NoShapes` /
  `DepthExceedsStock` are recognised by building the same sentence (`no_shapes_note`, `depth_note`). This happens in the core, in
  the language the sentence was just made in, so the GUI no longer parses translated text. A code per strategy site can come when
  a consumer needs one.
- **`canvas_policy` has no `mode` argument.** The GUI's `Mode` is not in the core, and drawing tools are covered by `draw`.
- **`OpenContour` uses the generator's rule** (open paths are skipped by every operation but Profile on-line and Drill), not
  `cleanup::loose_ends`. That way it says exactly what the generator will skip.
- **Toolpaths are not hidden by default in Design.** The overlay toggle is shared by the steps. While toolpaths are paused they
  are drawn grey (stale), as before.
- **Clamps are no longer in Design's panel.** The spec puts them in Operations. They stay visible on the canvas and in 3D.
- **The test `App` starts in Design**, so tests that read the operation cards set `Step::Operations` (done in phase 3). Tests that
  generate call `finish_generation`/`regenerate`, which ignore the pause.

## Tests and verification

Filled in below by the verification run.

## Next

Phase 5: cards ask the core.
