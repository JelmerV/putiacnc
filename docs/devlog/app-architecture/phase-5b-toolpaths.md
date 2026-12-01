# Phase 5b: `Toolpaths`

[Index](README.md) · previous: [Phase 5a](phase-5a-document.md) · next: [Phase 5c](phase-5c-libraries.md) · [Spec](spec.md)

Toolpath outputs, plug pieces, background generation/check/export jobs, memos, and check findings now live in `gui/src/app/toolpaths.rs` (`pub struct Toolpaths`, `App.tp`), clamp-hit aggregation moved into `src/checks.rs`, and 6 more functions moved off `&mut App` (106 → 100).

## What changed

- **`src/checks.rs`**:
  - Added `pub fn clamp_hits(findings: &[(usize, Finding)]) -> Vec<(usize, Vec<usize>)>` with unit test `clamp_hits_groups_by_clamp_and_skips_non_clamp_findings`.
  - Replaced inline clamp-hit aggregation in `gui/src/app/generate.rs` with `putiacnc_core::checks::clamp_hits(&f)`.
- **`gui/src/app/toolpaths.rs`**:
  - Extracted `pub struct Toolpaths` holding `output`, `pieces`, `out_ver`, `summary`, `gcode_seen`, `gcode_part`, `gen_pending`, `gen_job`, `gen_started`, `gen_error`, `gen_ms`, `gen_from`, `out_from`, `checks`, `checks_ver`, `check_parts`, `clamp_hits`, `checks_job`, `stale_memo`, `timing_memo`, `export_snap`, `setup_snap`, and `export_job`.
  - Moved `gen_stale`, `stale_ops(&Document)`, `clear_on_load`, `add_setting_warnings`, and `total_timing(op_count)` onto `Toolpaths`.
  - Renamed all 23 fields across 27 files with the Phase 5a rename script (`python3 rename_app_part.py tp app/toolpaths.rs,app/generate.rs,app_lint.rs ...`) with zero compile errors on the first pass.
- **Migrated 6 functions off `&mut App` (106 → 100)**:
  - `gui/src/checkui.rs`: `chip(ui, tp: &Toolpaths)`
  - `gui/src/timeui.rs`: `window(ctx, doc: &Document, tp: &Toolpaths, dark: bool, open: &mut bool)`
  - `gui/src/exportui.rs`: `wcs_pick(ui, doc: &mut Document) -> bool` and `review(ui, doc: &Document, tp: &Toolpaths) -> bool`
  - `gui/src/view3d.rs`: `play_bar(ui, v3: &mut State)` and `speed_box(ui, v3: &mut State, width: f32)`
- **`gui/src/app_lint.rs`**: shrunk `mut_app_functions_allowlist` from 106 to 100 entries.

## Gate

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `putiacnc_core::checks::tests::clamp_hits_groups_by_clamp_and_skips_non_clamp_findings`: passes.
- `app_lint::*`, `disabled_lint::*`, `checkui::*`, `exportui::*`, `view3d::*`, `docs_links`: pass.
- Goldens untouched (`tests/golden`, `tests/data`).
