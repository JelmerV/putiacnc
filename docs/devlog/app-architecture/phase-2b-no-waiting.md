# Phase 2b: Save and Export without waiting

[Index](README.md) · previous: [Phase 2a](phase-2a-jobs.md) · next: [Phase 3a](phase-3a-shared-data.md) · [Spec](spec.md)

Save no longer blocks on toolpath generation, project files stop embedding an unused copy of the G-code, Export opens immediately and writes a frozen snapshot on a background `Job`, and Setup sheet is greyed out with a reason while updating and writes from a frozen snapshot.

## What changed

- **Embedded `ProjectData.gcode` removed**:
  - Removed `pub gcode: String` from `ProjectData` (`src/model.rs`) and its users in `gui/src/app/files.rs`, `gui/src/recovery.rs`, `src/shapes.rs`, and `tests/tx35.rs`.
  - Older project files containing a `"gcode"` key continue to open cleanly (serde ignores unknown keys without needing a legacy reader).
  - Documented in `CHANGELOG.md`.
- **Save never waits**:
  - `App::write_project()` (`gui/src/app/files.rs`) no longer calls `finish_generation()`. Save stays synchronous, atomic, and immediate even right after an edit while a background generation is running.
- **Export without waiting, from a snapshot**:
  - Added `ExportSnapshot` and `ExportDone` (`gui/src/app/mod.rs`) and `App::capture_export_snapshot()` (`gui/src/app/files.rs`).
  - `App::export_gcode_dialog()` opens the Export window immediately without calling `finish_generation()`.
  - In `gui/src/exportui.rs`, *Export…* is disabled with an on-screen spinner and hover reason (`The toolpath is still being worked out` / `Toolpath checks are still running` / `There is no toolpath to export`) until the toolpath and checks are current.
  - Pressing *Export…* freezes an `ExportSnapshot` (`Arc<Output>`, plug `PiecePart`s, `out_from` `ProjectData`, units, split mode, name); choosing a destination runs a background `Job` (`App::start_export_job` / `App::poll_export`) that generates split files if requested and writes all files via `persist::write_atomic` off the UI thread.
  - Edits made while the file dialog is open never alter the exported G-code.
- **Setup sheet**:
  - File → *Setup sheet…* (`gui/src/panels/menu.rs`) is disabled with `why::toolpath` while the toolpath is updating.
  - `setup_sheet_dialog()` freezes an `ExportSnapshot` (no `finish_generation()`); `write_setup_sheet()` writes that snapshot synchronously via `persist::write_atomic`.
- **Production code cannot block on jobs**:
  - `finish_generation()`, `regenerate()`, `gcode_files()`, and `Job::wait()` are now gated under `#[cfg(test)]`.

## Measured results (`--profile fast`)

- `perf::export_wait_baseline` (`oval-sign.project.json`, edit right before Export): **0.4–4.8 ms** (`export_open = true`, `gen_stale = true`; previously blocked for the full regeneration).
- `perf::export_during_generation_keeps_frames_responsive_and_writes_snapshot`: **18.7–27.5 ms** per frame during background generation (max **27.5 ms** < 50 ms gate), and the written `.nc` matches the snapshot captured before the subsequent edit.

## Gate

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `saved_project_tests::*` (including no `"gcode"` key, older file with `"gcode"` opens, Save returns immediately during pending generation), `exportui::*`, `checkui::*`, `msg::*`, `walkthrough::*`, `recovery::*`, `disabled_lint::*`, `app_lint::*`, `perf::export*`, `tests/tx35.rs`: all pass.
- Goldens untouched (`tests/golden`, `tests/data`).
