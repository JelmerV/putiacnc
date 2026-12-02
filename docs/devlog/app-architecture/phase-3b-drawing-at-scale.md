# Phase 3b: drawing at scale

[Index](README.md) · previous: [Phase 3a](phase-3a-shared-data.md) · next: [Phase 4](phase-4-scenes.md) · [Spec](spec.md)

The 2D editor now meets all Goal 6 frame-time targets up to 5,000 shapes (505,000 moves) through `edit_ver`-keyed caches, lazy `edit_snapshot`, and cached pre-tessellated `egui::Mesh` rendering for both 2D toolpaths and 2D shape outlines.

## What changed

- **`edit_ver` & fuzz guard**:
  - Added monotonic `App.edit_ver: u64` (`gui/src/app/mod.rs`), bumped on every mutation via `App::bump_edit_ver()` (`touch()`, `reset_after_load()`, `load_sample()`, and `notes_panel()`).
  - Added a guard in `gui/src/fuzz.rs` that fails any fuzzer sequence if `project.data` changes without `edit_ver` advancing.
- **`Memo<K, V>` & UI caches (`gui/src/memo.rs`)**:
  - **`objlist.rs`**: cached `objects::rows(d)`, hidden count, and filtered indices keyed by `(edit_ver, query)`.
  - **Selection & handles (`App::sel_info`, `gui/src/canvas/handles.rs`, `gui/src/canvas/mod.rs`)**: cached selection bbox, `handles_apply`, `locked`, hidden indices, object count, and single-object fallback name keyed by `(edit_ver, sel)`.
  - **Lazy `App::edit_snapshot()`**: eliminated per-frame `ProjectData` clones in `panels/project.rs`, `panels/mod.rs`, and `canvas/handles.rs`; `ProjectData` is now cloned at most once per `edit_ver` and only pushed to undo history when a control actually changes.
  - **Other O(N) per-frame scans**: memoized `timeui::total_timing` by `(out_ver, ops.len())` (and skipped it on the left panel), `stale_ops` by `(out_ver, edit_ver, gen_stale)`, `cutcues` by `(out_ver, step_mm)`, total object count, layer counts (`layers.rs`), and operation shape counts (`panels/project.rs`).
- **2D toolpath and shape rendering (`gui/src/canvas/mod.rs`)**:
  - **Steps 1 & 2** (`draw_toolpath_runs`): precomputed per-operation styles once per frame, coalesced consecutive moves of one style into polylines, merged screen points closer than 0.5 px, and dropped sub-pixel collinear points (`simplify_screen_pts`, 0.25 px perpendicular tolerance).
  - **Step 3** (needed because 5,000 shapes stayed at 95.6 ms with Steps 1+2 alone): pre-tessellated both 2D toolpaths and 2D shape outlines into cached `egui::Mesh`es via `epaint::Tessellator`, keyed by version/style/zoom/DPI and translated on pan (`mesh.translate(delta)`). For very dense toolpaths (>20,000 moves), feathering is disabled and exact XY-duplicate Z passes are deduplicated so the cached mesh stays compact while normal projects keep unchanged rendering.
- **`gui/src/perf.rs`**: enforced Goal 6 limits in `frame_times_2d_at_scale` for optimized builds.

## Measured 2D frame times (`--profile fast`, `frame_times_2d_at_scale`)

| Workload | Phase 0 baseline | Steps 1+2 + `objlist`/sel caches | Phase 3b final (Step 3 + timing memo) | Goal 6 target |
|---|---:|---:|---:|---|
| 500 shapes (50,500 moves), at rest | 32.8 ms | 14.6 ms | **3.8 ms** | — |
| 2,000 shapes (202,000 moves), at rest | 94.7 ms | 64.6 ms | **4.3 ms** | ≤ 20 ms |
| 5,000 shapes (505,000 moves), at rest | 440.8 ms | 95.6 ms | **32.4 ms** | ≤ 33 ms |
| 5,000 shapes, updating | 407.1 ms | 128.8 ms | **24.4 ms** | ≤ 40 ms |
| 5,000 shapes, all selected | 515.6 ms | 111.4 ms | **30.9 ms** | ≤ 40 ms |
| `objlist` at 5,000 shapes | 72.2 ms | 0.2 ms | **0.1 ms** | — |
| Left panel at 5,000 shapes | 59.0 ms | 9.1 ms | **0.6 ms** | — |

## Gate

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `fuzz::a_few_random_sequences_of_actions_leave_the_project_sound` (with `edit_ver` guard), `memo::*`, `objlist::*`, `canvas::*`, `layers::*`, `audit::*`, `tips::*`, `app_lint::*`, `disabled_lint::*`: all pass.
- `cargo test --profile fast -p putiacnc-gui perf::frame_times_2d_at_scale -- --ignored --nocapture`: passes all Goal 6 assertions.
- Goldens untouched (`tests/golden`, `tests/data`).
