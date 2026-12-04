# Phase 4: stage ergonomics

[Index](../README.md) · [Specification](spec.md) · [Previous: phase 3](phase-3-shell.md)

**Status: done, merged to `main` in #59** (the integration of phases 3 and 4; it replaced the stacked PR #58).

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

- New tests:
  - `toolpath::note` units: a note keeps its text, op, level and code.
  - `checks::drawing_tests`: a tidy drawing, each kind, and the generator saying `StockExceedsMachine` too.
  - `workflow` `operations_is_pick_safe_until_arrange_is_on`.
  - The canvas test `operations_picks_without_moving_until_arrange_is_on`: no drawing tool and no move or handle in Operations,
    Arrange moves, Design moves.
  - `paused_tests`:
    - edits in Design stop the job and start none over several frames;
    - the drawing warnings follow the edits;
    - entering Operations starts one job;
    - the export window starts one from Design, and Setup sheet can.
  - `setting_warning_tests`: `add_setting_warnings` in English and Italian (child processes) reads `op` and `level`.
- Changed tests:
  - The dialog audit opens point editing and the text tool in Design.
  - The Export tab's lists are built through `App` methods, for `app_lint`.
  - Card notes moved to the bottom of the card, so the tips test's hover points do not shift when the toolpath arrives.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. `cargo test --workspace`: 1215 passed, then the 4 fixed tests
  pass. Goldens and `.notes.txt` are unchanged, and the walkthrough passes.
- `audit::cards_in_one_language` takes about 6.5 minutes per language. Some adaptive-pocket states reach `fuzz::settle`'s 60 s cap
  in debug builds. The GUI suite took 810 s in phase 3 and in phase 4, so this is older than this phase.
- Screenshots of the three steps checked by eye, on a project with a shape off the stock and without an operation, and an
  operation deeper than the stock:
  - Design lists both drawing warnings at the top of the left panel and marks the shape. The Operations tab has its dot, and no
    toolpath is generated.
  - Operations has the chip, Clamps, Layers and Objects on the left, Arrange and 2D + 3D in the bottom bar, and the warnings bar.
  - Export has the count on its tab, the Operations list, the checks inline and the summary.

## Next

Phase 5: cards ask the core.
