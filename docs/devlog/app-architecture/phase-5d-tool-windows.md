# Phase 5d: `ToolWindows`

[Index](README.md) · previous: [Phase 5c](phase-5c-libraries.md) · next: [Phase 5e](phase-5e-canvas-chrome.md) · [Spec](spec.md)

All floating tool windows and generators now live in `gui/src/app/tool_windows.rs` (`pub struct ToolWindows`, `App.tools`), with `OffsetTool`, `CombineTool`, and `AlignTool` grouped like `ArrayTool`, and 8 more functions moved off `&mut App` (89 → 81).

## What changed

- **`gui/src/app/tool_windows.rs`**:
  - Grouped loose fields into `OffsetTool` (`open`, `mm`, `inward`, `keep`), `CombineTool` (`open`, `op`, `keep`, `swap`), and `AlignTool` (`open`, `btn`).
  - Extracted `pub struct ToolWindows` holding `offset`, `combine`, `align`, `clean`, `text`, `trace`, `pic`, `place_origin`, `model3d`, `picrelief`, `array`, `nest`, `corners`, `fingers`, `surface`, `reliefgen`, `boxgen`, `seen`, and `note`, plus `close_selection`, `close_text`, `is_open`, `clear_note`, and `note_for`.
  - Extended `rename_app_part.py` with `old=new` field mappings and rewrote all 26 fields across 30 files in one pass with zero compile errors.
- **Migrated 8 functions off `&mut App` (89 → 81)**:
  - `gui/src/align.rs`: `button(ui, doc: &Document, align: &mut AlignTool) -> bool` and `popover(ctx, doc: &mut Document, align: &mut AlignTool, anchor, canvas_right) -> bool`
  - `gui/src/imagechoice.rs`: `dialog(ctx, pic: &mut ImageChoice) -> Option<Action>`
  - `gui/src/model3d.rs`: `dialog(ctx, t: &mut ModelTool) -> Option<Action>`
  - `gui/src/picrelief.rs`: `dialog(ctx, t: &mut PicRelief, tools: &[Tool]) -> Option<Action>`
  - `gui/src/trace.rs`: `dialog(ctx, t: &mut TraceTool) -> Option<Action>`
  - `gui/src/reliefgen.rs`: `dialog(ctx, tools: &mut ToolWindows, doc: &Document, anchor) -> Option<Params>`
  - `gui/src/surface.rs`: `dialog(ctx, tools: &mut ToolWindows, doc: &Document, tools_open: &mut bool, anchor) -> Option<(Spec, bool)>`
- **`gui/src/app_lint.rs`**: shrunk `mut_app_functions_allowlist` from 89 to 81 entries.

## Gate

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `app_lint::*`, `disabled_lint::*`, `align::*`, `array::*`, `boxgen::*`, `corners::*`, `editpoints::*`, `fingers::*`, `nest::*`, `surface::*`, `reliefgen::*`, `text::*`, `preview::*`, `commands::*`, `canvas::nodes::*`, `docs_links`: pass.
- Goldens untouched (`tests/golden`, `tests/data`).
