# Phase 3a: shared project data

[Index](README.md) · previous: [Phase 2b](phase-2b-no-waiting.md) · next: [Phase 3b](phase-3b-drawing-at-scale.md) · [Spec](spec.md)

Relief height maps and generation snapshots are now shared behind `Arc` instead of being deep-copied on every undo snapshot, generation start, or export snapshot.

## What changed

- **`Relief.hm: Arc<str>` (`src/model.rs`)**:
  - Changed `Relief.hm` from `String` to `std::sync::Arc<str>` (using serde's existing `rc` feature, so the JSON representation stays a plain string).
  - Updated constructors in `src/relief.rs`, `src/reliefshapes.rs`, `src/photo.rs`, `src/sample.rs`, `examples/gallery.rs`, `tests/golden.rs`, `tests/photo_vcarve.rs`, and `gui/src/perf.rs`.
  - Added `sample::tests::sample_projects_json_round_trip_and_share_relief_hm` verifying all five sample projects round-trip JSON identically and share the same `Arc<str>` pointer across clones.
- **`gen_from`, `out_from`, and `ExportSnapshot.data` behind `Arc<ProjectData>`**:
  - Changed `App.gen_from`, `App.out_from`, and `ExportSnapshot.data` (`gui/src/app/mod.rs`) to `Arc<ProjectData>`.
  - `start_generation()` (`gui/src/app/generate.rs`) clones the project once into an `Arc<ProjectData>` and shares it between `gen_from` and the worker thread.
  - `capture_export_snapshot()` (`gui/src/app/files.rs`) shares `out_from` by `Arc::clone` instead of copying `ProjectData`.

## Measured results

- `perf::undo_memory_with_relief_baseline` (60 undo steps on a 600,000-cell relief):
  - Phase 0 baseline: 60 unique relief buffers (**91.6 MB**)
  - Phase 3a: **1** unique relief buffer (**1.5 MB**, 60× reduction; asserted with `seen.len() == 1`).

## Gate

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `sample::tests::sample_projects_json_round_trip_and_share_relief_hm`, `photo::tests::*`, `perf::undo_memory_with_relief_baseline`, `gen_tests::*`: all pass.
- Goldens untouched (`tests/golden`, `tests/data`).
