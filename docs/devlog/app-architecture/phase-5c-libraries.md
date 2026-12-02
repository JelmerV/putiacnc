# Phase 5c: `Libraries`

[Index](README.md) · previous: [Phase 5b](phase-5b-toolpaths.md) · next: [Phase 5d](phase-5d-tool-windows.md) · [Spec](spec.md)

Tool libraries, machines, machine store, post/rack editor state, and pending machine-import / post-choice prompts now live in `gui/src/app/libraries.rs` (`pub struct Libraries`, `App.libs`), and 11 more functions moved off `&mut App` (100 → 89).

## What changed

- **`gui/src/app/libraries.rs`**:
  - Extracted `pub struct Libraries` with `Libraries::load()` holding the 21 library and machine manager fields (`tool_libs`, `tool_query`, `tool_sel`, `tool_msg`, `confirm_tool_del`, `confirm_lib_del`, `ready_open`, `lib_name_buf`, `libs_dirty`, `machines`, `mach_store`, `mach_sel`, `mach_msg`, `confirm_mach_del`, `grbl_paste`, `machines_dirty`, `mach_tab`, `customise_ask`, `post_question`, `kept_post`, `mach_import`).
  - Renamed all 21 fields across 17 files with `rename_app_part.py`, compiling cleanly on the first run.
- **Migrated 11 functions off `&mut App` (100 → 89)**:
  - `gui/src/testpost.rs`: `window(ctx, libs: &Libraries, open: &mut bool)`
  - `gui/src/postask.rs`: `window(ctx, libs: &Libraries) -> Option<Answer>`
  - `gui/src/machimport.rs`: `window(ctx, libs: &mut Libraries) -> Option<bool>`
  - `gui/src/machmgr.rs`: `list(ui, libs: &mut Libraries, used: &str, h: f32)` and `paste_panel(ui, libs: &mut Libraries) -> bool`
  - `gui/src/posttab.rs`: `settings(ui, disp_in: bool, mach_msg: &mut String, ...)`
  - `gui/src/racktab.rs`: `rack_tab(ui, libs: &mut Libraries, doc: &Document, tools_open: &mut bool) -> bool`
  - `gui/src/toolmgr.rs`: `ready_window(ctx, libs: &mut Libraries) -> Option<usize>`, `units_row(ui, disp_in, tool_speed_mm, tool_speed_in)`, `lib_row(ui, libs: &mut Libraries) -> Option<LibAct>`, `lib_row_inner(ui, libs: &mut Libraries) -> Option<LibAct>`
- **`gui/src/app_lint.rs`**: shrunk `mut_app_functions_allowlist` from 100 to 89 entries.

## Gate

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `app_lint::*`, `disabled_lint::*`, `toolmgr::*`, `machmgr::*`, `posttab::*`, `racktab::*`, `testpost::*`, `postask::*`, `machimport::*`, `docs_links`: pass.
- Goldens untouched (`tests/golden`, `tests/data`).
