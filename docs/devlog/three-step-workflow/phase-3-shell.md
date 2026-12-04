# Phase 3: the three-step shell and the action list

[Index](../README.md) · [Specification](spec.md) · [Previous: phase 2](phase-2-document.md)

**Status: done, merged to `main` in #59** (the integration of phases 3 and 4; it replaced the stacked PR #57).

Phase 3 makes `Design` → `Operations` → `Export` the top-level navigation and puts every user action in one list. The header bar
carries the step tabs, project-wide Undo/Redo and the step's main action. The `viewtabs` strip and `view3d::ViewTab` are gone, and
the menus, the command palette, the right-click menu, the shortcut window and the global keys all read
`gui/src/app/actions.rs`. Goldens are unchanged.

## What moved where

- `src/workflow.rs` (new): `Step { Design, Operations, Export }` (`as_str`, `parse`: anything unknown is `Design`), `StepOf`,
  `step_for(of, now)`, `generates(step)` (used from phase 4) and `panels(step)`.
- `src/workspace.rs`: `step`, `ops_split` and `export_tab` replace `view` and `right_tab`. An older `workspaces.json` opens in
  `Design`; its view and tab are dropped, not converted.
- `gui/src/app/chrome.rs`: `step`, `ops_split`, `export_tab` (`ExportTab { Export, Gcode, Notes }` replaces `RightTab`), and the
  helpers `shows_3d`, `split_3d`, `only_3d`, `panels`, `show_operations`, `show_export_tab` and `show_in_3d` that replace
  `ViewTab`'s meaning everywhere it was read.
- `gui/src/app/actions.rs` (new):
  - `ActionId`, `Action` and `ACTIONS`, in `ActionId` order.
  - Each `Action` has a label, an optional short label for submenus, a tip, keys, its `StepOf`, a `Group` (its menu, and the
    section in the shortcut window), palette words, `why`, `run` and, for a toggle, `checked`.
  - `App::run_action` checks `why` first, then switches step (`workflow::step_for`), then runs. A disabled action never switches
    step.
  - `App::action_keyboard` replaces `commands::keyboard` and the global keys of `canvas::handle_keys`. Combinations with more
    modifiers are tried first, because egui's `consume_key` ignores an extra Shift. Plain letters and Delete are off while tabs
    are placed or points edited, as before.
  - `App::menu_item`, `menu_item_short`, `action_button` and `action_icon_button` render an action and always wire
    `on_disabled_hover_text`.
  - New actions: `StepDesign` / `StepOperations` / `StepExport` on `Ctrl+1/2/3`, and `Generate`.
- `gui/src/panels/menu.rs`: every row is `app.menu_item(ui, ActionId::…)`. The recent-projects list is the one data-driven
  exception. `menu_bar(ui, app, folded)` draws the menus in a row or under `☰`.
- `gui/src/commands.rs`: the palette lists the `ACTIONS` that have palette words (toggles show ☑/☐). The `Command` enum, its
  table and `execute` are gone.
- `gui/src/shortcuts.rs`: the key rows come from `ACTIONS`, grouped by `Group`. The mouse rows and the in-mode keys (arrows,
  points) stay written by hand.
- `gui/src/canvas/palette.rs`: the right-click menu's rows are actions, apart from the grid-array rows.
- `gui/src/canvas/mod.rs`: `handle_keys` keeps the keys of modes and drags (Esc, Enter/C while drawing a line, arrows, the tab and
  point modes). `App::choose_tool` drops a drag in progress, as the removed `canvas::choose_tool` did.
- `gui/src/csd.rs`, the header: `HeaderLayout` records where each part went, and the width tests read it.
  - Left: the menus (or `☰`), Undo/Redo (`Scope::All`, tips "Undo Resize rectangle (Ctrl+Z)"), the project name with `•`.
  - Centre: the step tabs, a segmented control with a spinner on `Operations` while toolpaths update and an amber warnings count
    on `Export`. Beside them, the command palette button.
  - Right: the step action (Generate in `Operations` while toolpaths update, Export G-code… in `Export`), then toggles for the
    step's panels only, then the window buttons.
  - As the window narrows: name, Undo/Redo, palette button and step action hide in that order, then the menus fold into `☰`. The
    tabs stay centred until the left side reaches them.
- `gui/src/main.rs`:
  - The side panels come from `Chrome::panels()`: the step's panels that the user has not hidden. `csd::fit_panels` still drops
    them on a narrow window.
  - The centre is the canvas (`Design`), the canvas with the optional 2D + 3D split (`Operations` with `ops_split`), or the 3D
    view (`Export`).
- `gui/src/panels/mod.rs`, right panel:
  - `Operations` shows the operation cards.
  - `Export` has the tabs `Export` (WCS, plug-piece picker, "What this will do", the toolpath notes, Export G-code…, Setup
    sheet…), `G-code` (the line viewer, Copy, Export) and `Notes`.
- `gui/src/panels/bottom.rs`: the `2D + 3D` toggle and its orientation in `Operations`. Otherwise the bar is unchanged.
- Samples open in `Export` on the Notes tab. Show in 3D stays where it is when the 3D view is on screen, and otherwise switches to
  `Export`. Places that opened the Operations tab (a card link, a check's operation, Compare) now switch to `Operations`.
- `gui/src/scenes.rs`: `PUTIACNC_STEP` and `PUTIACNC_OPS_SPLIT` replace `PUTIACNC_VIEW`. `PUTIACNC_TAB_GCODE` and
  `PUTIACNC_TAB_NOTES` open `Export` unless a step is given. `docs/testing.md` and `scripts/shot.sh` are updated.
- `scripts/shot-sweep.py`:
  - States that need the operation cards are now `ops-*` with `PUTIACNC_STEP=operations`. `3d-*` use `PUTIACNC_STEP=export`.
    `ops-split` is new.
  - `problems()` is step-aware: `Design` expects the left panel, `Operations` both, `Export` the right one.
- The tour's step 4 points at the step tabs (`tour::note(…, "steps", …)`) and switches step before pointing at a panel.
- Italian translations for the new texts. `locales/template.json` and `it.json` are synced, and the stale texts are dropped.

## Deviations and traps

- **The helpers are `App` methods.** The spec has `action_menu_item` / `action_button` / `action_icon_button` as free functions.
  `app_lint` counts any free function that takes `&mut App`, even inside `gui/src/app/`, so they became methods. `step_tabs`
  takes plain values and returns the clicked step.
- **Arranging actions are `StepOf::Any`.** Duplicate, Group, Ungroup, Mirror, Rotate, Align, Array and Nest do not jump to
  `Design`, since the spec keeps them in `Operations` (Arrange, phase 4). Drawing tools and reshaping (Offset, Fillet, Combine,
  Fingers, Clean) are `Design`.
- **F (fit)** is an action now. In the split view it frames both views (`App::fit_view`), where before it framed the view under
  the pointer.
- **The left panel is the same in `Design` and `Operations`** in this phase. The Machine & Stock chip and Clamps-only content of
  `Operations` come in phase 4.
- **Generate shows while toolpaths update** (`gen_stale`). Deferred generation, and the "stale" dot it needs, are phase 4.

## Tests and verification

- New tests:
  - `workflow` unit tests: parse, `step_for`, panels.
  - `actions`: the list is in `ActionId` order, no two actions share a key, labels are `n_` keys, step switching, the keyboard
    path in modes.
  - The palette tests.
  - `app_lint::menus_and_the_palette_are_built_from_actions`.
  - `csd::header_tests::the_header_fits_every_width_and_language`: 1440/960/760/680 px × en/it/pseudo × three steps; no
    overlaps; the hiding order.
  - `layout_tests` per step and Export tab.
  - The workspace round trip with `step`, including an old file.
- Changed tests:
  - `shared_geometry_tests` now runs in `Operations`, where the cards are.
  - The audit's left-panel edge check runs only where there is a left panel.
  - The `&mut App` allowlist lost `commands::execute` and `canvas::choose_tool`, and gained nothing.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. `cargo test --workspace`: green (1206 passed before the two
  fixes above, then their 4 tests pass). Goldens are unchanged.
- `scripts/shot-sweep.py` (quick, 34 states × 2 sizes): no problems. There was no baseline on this machine to compare against,
  so the per-window changes against phase 2 are not listed here.
- Screenshots of the three steps at 1920 × 985 checked by eye. Design has the left panel and one toggle. Operations has both
  panels and `2D + 3D` in the bottom bar. Export has the 3D view, the Export · G-code · Notes tabs and "Export G-code…" in the
  header.

## Next

Phase 4: stage ergonomics.
