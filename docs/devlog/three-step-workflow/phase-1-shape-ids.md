# Phase 1: shape ids

[Index](../README.md) · [Specification](spec.md) · [Previous: phase 0](phase-0-guards.md)

Phase 1 gives every shape a stable id (`LoopData.id: u64`), so shapes keep their identity when the shape list is reordered and everything that points at a shape (selection, manual tabs, changes, live arrays, path arrays, node editing, delete prompts, start-point drags) addresses it by id instead of list position. Existing G-code goldens are byte-identical (`tests/data/old_tab_anchors.project.json` is the only new fixture), the full workspace test suite and clippy are green, and the 3-run `--release` 5,000-shape 2D performance gate beats the same-host phase 0 baseline on every metric.

## What moved where

- `src/ids.rs` (new): stable id rules. Real ids live in `1..EXPANDED_ID`; `0` ("not given yet") and `>= EXPANDED_ID` (`1 << 63`, reserved for expansion) are never saved. `ProjectData::sid` is the monotonic counter (`fresh`), and `normalize` deterministically reassigns `0`, `>= EXPANDED_ID`, or duplicate ids in list order, clamping corrupt `sid >= EXPANDED_ID` and never lowering a valid `sid`. `positions(&ProjectData, &BTreeSet<u64>)` resolves a selection in a single linear pass.
- `src/model.rs`: `LoopData.id` (saved in JSON as `id`), `ProjectData.sid` (saved as `sid`), and `TabPt { s: u64, u, v }` (JSON `s`; legacy `l` removed).
- `src/lib.rs`, `src/sample.rs`: `load_project` calls `ids::normalize` followed by `shapes::repair_refs` (dropping legacy index-anchored tabs with `s == 0` and dangling refs); `sample::fill_kind` normalizes shape ids before returning.
- `src/machines.rs`, `src/bin/putia-gcode.rs`, `gui/src/app/files.rs`, `locales/template.json`: added `machines::old_tab_note(json: &str) -> Option<String>` to detect legacy `tabPts` entries written with `l` and no `s`, naming the affected operations. `putia-gcode` prints it as a `note:` line on stderr; `App::open` shows it as a `Level::Warning` banner (concatenating if `old_machine_note` already fired).
- `src/toolpath/cache.rs`: `op_key` clears `params.tab_pts`, records `has_manual_tabs = o.p.tab_pts.is_some()`, and hashes each cut shape's `stale::cut_part` paired with the `(u, v)` coordinates of tabs anchored to `l.id` — never hashing shape ids or expanded ids. Added end-to-end `generate_cached_with` cache-reuse regression tests covering plain shapes and live arrays.
- `src/arrays.rs`: live arrays reference originals by id, derive expanded copy ids deterministically from provenance `(0, arr_id, col, row, src_id)` with `EXPANDED_ID` set, and map tabs by id. `array_of` and `place` use `HashMap` lookups instead of per-id linear scans.
- `src/shapes.rs`: `rotate_selection`, `mirror_selection`, `add_operation`, `add_inlay`, `assign_to_op`, `edit_operation_shapes`, and `delete_shapes` address shapes by `u64` id; `GroupCopies::apply` clears `l.id = 0` so copies get fresh ids.
- `src/history.rs`: `sid` is a view field (not compared across undo scopes and never lowered by `restore`).
- `src/changes.rs`, `src/deps.rs`, `src/objects.rs`, `src/selection.rs`, `src/why.rs`, `src/rest.rs`, `src/split.rs`, `src/svg.rs`: shape references and change records hold `u64` ids, with O(N) single-pass or `HashMap` lookups across selections.
- `gui/src/**`: selection (`doc.sel`), `canvas.node_edit`, `ui.delete_ask`, `canvas.rot_sel`, `Drag::Start { id }`, and `ArrayTool.path` all hold `u64` shape ids. `reset_after_load` and `after_history` normalize ids; `saved_data` is taken after normalization.
- `tests/ids.rs` (new) and `tests/data/old_tab_anchors.project.json` (new): integration coverage for random core edits, corrupt/reserved/duplicate id normalization, round-trips of all samples and `examples/projects/*.project.json`, and the legacy tab-anchor fixture + CLI `note:` exit-0 flow.

## Bugs found and fixed on the way

- **Shape removal with unnormalized id 0:** `retain_operation_geometry`, `delete_shapes`, and `put_plug_on_piece` initially removed shapes by id; programmatic builders that had not normalized shared id 0, causing 7 golden cases to lose all shapes. Fixed by normalizing at boundaries and matching by position where unnormalized shapes can appear.
- **`ids::normalize` idempotency and corrupt `sid`:** `normalize` initially handed out ids from 1 even when higher ids existed, and kept corrupt `d.sid >= EXPANDED_ID`. It now starts above every surviving valid id and clamps corrupt `sid` down to the highest surviving valid id.
- **`ArrayTool.path` id truncation:** `gui/src/canvas/mod.rs` was casting a `u64` shape id (`h as usize`) into `ArrayTool.path: Option<usize>` and indexing `loops[]` with it. Changed `ArrayTool.path` to `Option<u64>` across `array.rs`, `canvas/mod.rs`, and `scenes.rs`.
- **Scene hooks passing position `0` or unnormalized loops:** `gui/src/scenes.rs` (`demo_edits`, `apply_nothing`, `polygon`, `show_rest`) passed literal `&[0]` to id-based helpers or pushed new shapes without `ids::normalize`. Updated to use real ids and normalize.
- **Finger joints selection and refit ids:** `gui/src/fingers.rs` populated `doc.sel` in `finger_selection_with` before normalizing fresh ids (selecting `[0]`), overwrote `LoopData.id` with `0` on in-place `refit_fingers`, and scanned `loops` quadratically in `selection_has_rect`. Fixed all three and updated `fingers::tests` to re-select the restored rectangle's id after undo.
- **`tests/shared_geometry.rs::independent_geometry` duplicate ids:** cloning a shared outline into per-op loops left both copies with identical `id`, so Op 2's `tab_resolve` matched Op 1's loop and dropped Op 2's tab. Updated the test helper to clear `copy.id = 0` and normalize before remapping tabs.
- **O(N²) selection hotspots at 5,000 shapes:** the first `--release` 5,000-shape perf run hit 53.2–72.7 ms in `all selected` (ceiling 40 ms). Profiling traced the regression to `gui/src/panels/project.rs` lines 423 and 585–586 calling `loops.iter().find(|l| l.id == k)` inside `sel.iter()` every frame (~12.5M comparisons/frame for 5,000 selected shapes), plus a per-frame 5,000-element `BTreeSet` allocation in `gui/src/canvas/handles.rs` and linear selection lookups in `canvas/mod.rs`, `app/document.rs`, `app/edit.rs`, `corners.rs`, `layers.rs`, `cutcues.rs`, `preview.rs`, `text.rs`, `canvas/trim.rs`, `cleanup.rs`, `panels/menu.rs`, `src/changes.rs`, `src/objects.rs`, `src/selection.rs`, `src/arrays.rs`, and `src/why.rs`. Eliminating those dropped 5,000-shape `all selected` from 54.8 ms down to 32.9 ms.
- **Fuzz invariants and view-field exclusion:** `gui/src/fuzz.rs` now asserts unique shape ids in `1..EXPANDED_ID` and `d.sid < EXPANDED_ID` after every step, and excludes view-only fields (`sid`, `act`, `hidden_ops`) when checking full undo/redo JSON equality.

## Performance gate

Reproducible `--release` comparison (`cargo test -p putiacnc-gui --release frame_times_2d_at_scale -- --ignored --nocapture`, 3 back-to-back runs on the same host: Linux 6.18.65, 2-vCPU Intel(R) Xeon(R) CPU @ 2.30GHz, 5,000 shapes / 505,000 moves):

| Metric (5,000 shapes) | Ceiling | Phase 0 (`93b6c4a`) 3 runs | Phase 0 median | Phase 1 (3 runs) | Phase 1 median | Delta |
|---|---:|---|---:|---|---:|---:|
| `at rest` | ≤ 33.0 ms | 31.5 / 37.9 / 32.4 ms | 32.4 ms | 24.2 / 38.5 / 31.0 ms | **31.0 ms** | −1.4 ms (−4.3%) |
| `updating` | ≤ 40.0 ms | 30.5 / 46.4 / 54.3 ms | 46.4 ms | 22.4 / 24.9 / 33.5 ms | **24.9 ms** | −21.5 ms (−46.3%) |
| `all selected` | ≤ 40.0 ms | 43.2 / 49.7 / 48.5 ms | 48.5 ms | 32.9 / 33.3 / 30.8 ms | **32.9 ms** | −15.6 ms (−32.2%) |

All three 5,000-shape medians pass both the release ceilings and the `max(5%, 1.0 ms)` regression budget against phase 0. (Note: single runs on a shared 2-vCPU cloud VM occasionally show ~6–8 ms of host tessellation jitter; taking the median of 3 quiet runs separates VM jitter from real code cost.)

## Tests and verification

- `cargo test --workspace`: green (core unit + all integration tests including `golden`, `ids`, `tabs`, `cache`, `shared_geometry`, `history_fields`, `i18n`, `cli`, `docs_links`, `independence`; GUI unit + `fuzz`, `audit`, `walkthrough`, `app_lint`, `layout_tests`).
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings.
- Existing goldens byte-identical: `git diff --stat origin/three-step-workflow -- tests/golden tests/data` shows only the new `tests/data/old_tab_anchors.project.json` fixture.
- CLI flow: `putia-gcode` on `tests/data/old_tab_anchors.project.json` prints `note: Manual tabs of Outer profile were placed by an older version and are not read: place them again.`, writes valid GRBL G-code, and exits 0; `tests/data/two_ops_toolchange.project.json` exits 0 with identical output.
- UI screenshots (`scripts/shot.sh`): inspected `tests/data/old_tab_anchors.project.json` (amber warning banner visible, canvas/panels/status bar clean) and `tests/data/outside_holes.project.json` (clean 2D view).

## Deviations and traps

- `sid` is deliberately not lowered by undo (`restore` takes `cur.sid.max(sid)`). A restored shape keeps the id it had, so ids are never handed out twice.
- In `toolpath::cache`, `plan` is memoized by `(OpKey, from)` where `from` is the cutter position left by preceding operations; therefore `editing_op1_or_array1_keeps_op2_manual_tab_cache_warm` tests both orderings (manual-tab op first for `prepare_hits >= 1 && plan_hits >= 1`, and manual-tab op second for `op_key` invariance + `prepare_hits >= 1` even when Op 1's end position moves).
- Never call `loops.iter().find(|l| l.id == id)` inside a loop over a selection: iterate `loops` once with `sel.contains(&l.id)` or use `ids::positions` / a `HashMap<u64, _>`.

## Next

Phase 2: move `Document` into `putiacnc-core` (`src/document.rs`) as the sole writer, with `edit` / `edit_continuous` / `end_continuous`, narrow `sync_tools` / `sync_machine` / scratch helpers, and no `&mut ProjectData` escape hatch.
