# Phase 5e: `CanvasState` and `Chrome`

[Index](README.md) · previous: [Phase 5d](phase-5d-tool-windows.md) · next: [Phase 6](phase-6-lints.md) · [Spec](spec.md)

The remaining flat fields on `App` now live in `gui/src/app/canvas_state.rs` (`CanvasState`, `App.canvas`) and `gui/src/app/chrome.rs` (`Chrome`, `App.ui`), reducing `App` from ~200 flat fields to 8 clean fields (`ctx`, `doc`, `tp`, `libs`, `tools`, `canvas`, `ui`, `scenes`), and 14 more functions moved off `&mut App` (81 → 67, down from 115 at Phase 0).

## What changed

- **`gui/src/app/canvas_state.rs`**:
  - Extracted `pub struct CanvasState` (64 fields) covering 2D view/layout (`scale`, `offset`, `fit_pending`, `fit3d_pending`, `split_rect`, `view_touched`, `canvas_left`, `canvas_right`, `palette_extra`, `fit_extra`, `bars_bottom`, `zoom_act`), interaction/mode (`mode`, `drag`, `rotate_mode`, `rot_pivot`, `rot_sel`, `poly`, `measure`, `tab_edit`, `tab_drag`, `node_edit`, `node_sel`, `node_drag`, `node_tol`, `pick_cycle`, `solo_op`, `ghost`, `preview_on`, `ctx_menu`, `dyn_in`, `snap_hit`, `bd_scale`, `selection_aspect_lock`, `selection_anchor`), and drawing options/display toggles (`circle_mode`, `circle_diam`, `rect_radius`, `poly_sides`, `poly_star`, `poly_inner`, `point_ring`, `point_grid`, `grid_cols`, `grid_rows`, `point_count`, `point_sweep`, `grid_on`, `snap_on`, `snap_mm`, `osnap_on`, `snap_tol_mm`, `snap_skip`, `trim_extend`, `show_toolpath`, `show_rapids`, `show_machine_area`, `show_rulers`, `show_axes`, `show_badges`, `show_clamps`, `show_open_ends`, `relief_tex`, `backdrop_tex`).
- **`gui/src/app/chrome.rs`**:
  - Extracted `pub struct Chrome` (67 fields) covering preferences/workspaces, desktop/app theme, side panels & 3D view state, banners/notes, display units, open modal windows, and app lifecycle flags, with `say`, `banner_level_now`, `tool_speed`, and `tool_speed_slot`.
- **`gui/src/app/mod.rs`**:
  - `App` now consists solely of `ctx`, `doc`, `tp`, `libs`, `tools`, `canvas`, `ui`, and `scenes`.
- **`gui/src/msg.rs`**: updated the banner-level lint test to also guard `ui.error = Some(`.
- **Migrated 14 functions off `&mut App` (81 → 67)**:
  - `gui/src/update.rs`: `window(ctx, chrome: &mut Chrome)`
  - `gui/src/tour.rs`: `window(ctx, chrome: &mut Chrome)`
  - `gui/src/panels/bottom.rs`: `tool_bar(ui, canvas: &mut CanvasState, chrome: &mut Chrome)`, `guides_menu(ui, canvas: &mut CanvasState)`, `dropup(ui, name, label, contents)`
  - `gui/src/panels/mod.rs`: `message_bar(ui, chrome: &mut Chrome)`, `clamp_bar(ui, tp: &Toolpaths, chrome: &mut Chrome)`
  - `gui/src/checkui.rs`: `bar(ui, tp: &Toolpaths, chrome: &mut Chrome)`, `show_in_3d(tp: &Toolpaths, chrome: &mut Chrome, i: usize)`, `window(ctx, doc: &mut Document, tp: &Toolpaths, chrome: &mut Chrome)`
  - `gui/src/commands.rs`: `keyboard(ctx, state: &mut State)`
  - `gui/src/canvas/mod.rs`: `zoom_centre(canvas: &mut CanvasState, rect, f)`
  - `gui/src/view3d.rs`: `tab_strip(ui, chrome: &mut Chrome)`
  - `gui/src/delask.rs`: `window(ctx, doc: &mut Document, delete_ask: &mut Option<BTreeSet<usize>>) -> Option<DelAction>`
- **`gui/src/app_lint.rs`**: shrunk `mut_app_functions_allowlist` from 81 to 67 entries (48 functions migrated off `&mut App` across Phases 5a–5e).

## Gate

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `app_lint::*`, `disabled_lint::*`, `msg::*`, `tour::*`, `delask::*`, `checkui::*`, `commands::*`, `wsui::*`, `scenes::*`, `view3d::*`, `canvas::*`, `docs_links`: pass.
- Goldens untouched (`tests/golden`, `tests/data`).
