# R1.0–R1.4 — Structural modernization

[Index](README.md) · [Spec](spec.md) · [Program ledger](../rust-modernization/phase-ledger.md)

Split the four largest structural hotspots across `putiacnc-core` and `putiacnc-gui` into cohesive, `rustfmt`-clean submodules and consolidated duplicated stock-origin math behind `Stock::work_zero_xy` / `Stock::top_z`, without altering CAM outputs, golden fixtures, UI behavior, undo/redo semantics, or independent verifier isolation.

## Commits on `modernization/r1-structural`

| Phase | Commit | Scope |
|---|---|---|
| **R1.0** Characterization | `df42a84` | Updated `gui/src/audit.rs` (`cards_in_one_language`, `survey_of_number_fields`) from hardcoded 11-kind list to `OpKind::ALL` (adding `OpKind::Flute`); made `tests/opkind_cards.rs` walk `gui/src/panels` recursively; added canvas multi-frame drag undo/stale and Esc draw-cancel tests in `gui/src/canvas/mod.rs`. |
| **R1.3** Core module boundaries | `b2b984e` | Split `src/shapes.rs` (1,974 lines) into `src/shapes/{mod,construct,query,edit,ops}.rs` and `src/machines.rs` (1,452 lines) into `src/machines/{mod,store,manager}.rs`, preserving all public/crate re-exports and moving inline tests alongside their subjects. |
| **R1.4** Shared helper audit | `b728bac` | Added `Stock::work_zero_xy(&self) -> (f64, f64)` and `Stock::top_z(&self) -> f64` with full unit/equivalence tests in `src/model.rs`; consolidated duplicate inline `Stock.zr` matches in `src/toolpath/emit.rs`, `src/setupsheet.rs`, `gui/src/canvas/handles.rs`, `gui/src/text.rs`, `gui/src/panels/project/imports.rs`, `gui/src/canvas/mod.rs`, and `gui/src/canvas/render.rs`. Kept `src/replay.rs` strictly independent. |
| **R1.1** Project panel split | `a329dea` | Split `gui/src/panels/project.rs` (1,877 lines) into `gui/src/panels/project/{mod,placement,imports,operations}.rs` and `gui/src/panels/project/cards/{mod,picture_relief,advanced}.rs`. Updated the 3 moved paths in `gui/src/app_lint.rs` with zero `&mut App` allowlist growth. |
| **R1.2** Canvas frame-phase split | `075d439` | Split `gui/src/canvas/mod.rs` (1,791 lines) into explicit frame phases: `mod.rs` (setup, orchestration, `handle_keys`, tests), `interact.rs` (`App::canvas_interact` mutation/routing), and `render.rs` (`sync_textures` + read-only `paint(&App, ...)` enforcing compile-time render purity, plus cached 2D shape/toolpath meshes). |

## What moved where (before / after)

Note: the after-split line counts below reflect standard multi-line `rustfmt --edition 2021` formatting (baseline files used dense single-line formatting before `rustfmt`; all 18 split modules now pass `rustfmt --edition 2021 --check`).

| Hotspot (baseline `0cf87c4`) | After split (responsibility-focused modules) | Key boundary improvement |
|---|---|---|
| `src/shapes.rs` (1,974 lines) | `src/shapes/mod.rs` (55), `construct.rs` (361), `query.rs` (381), `edit.rs` (1,079), `ops.rs` (1,508) | Stable facade in `mod.rs`; construction, hit/bbox queries, transforms/tabs, and operation membership cleanly isolated with co-located unit tests (81 tests). |
| `src/machines.rs` (1,452 lines) | `src/machines/mod.rs` (657), `store.rs` (1,154), `manager.rs` (818) | Types/validation (`mod.rs`), filesystem/`.putiamachine` persistence (`store.rs`), and machine-manager domain decisions (`manager.rs`) separated cleanly (28 tests). |
| `gui/src/panels/project.rs` (1,877 lines) | `gui/src/panels/project/mod.rs` (471), `placement.rs` (67), `imports.rs` (186), `operations.rs` (786), `cards/mod.rs` (1,051), `cards/picture_relief.rs` (394), `cards/advanced.rs` (456) | Explicit `OpListState`/`OpListCtx`/`OpListOut` and `CardCtx`/`CardLayout`/`CardOut` interfaces replace monolithic closure state; `tests/opkind_cards.rs` now enforces zero `OpKind` comparisons recursively across `gui/src/panels/**`; zero new `#[allow(clippy::too_many_arguments)]`. |
| `gui/src/canvas/mod.rs` (1,791 lines) | `gui/src/canvas/mod.rs` (848, incl. `handle_keys` + tests; `canvas()` orchestrator ~110 lines), `interact.rs` (963), `render.rs` (2,007, incl. mesh caches) | `render::paint` takes immutable `&App` + `RenderPrep` snapshot, enforcing at compile time that canvas rendering cannot mutate `Document` or interaction state. Zero new `&mut App` free functions added to `app_lint.rs`. |

## Decisions and deviations from spec

- **Atomic bisectable commit order:** `R1.4` (`Stock::work_zero_xy` / `Stock::top_z`) was committed ahead of `R1.1` and `R1.2` so that every commit on `modernization/r1-structural` compiles standalone without duplicate stock-origin edits.
- **`src/toolpath/mod.rs` `zt` helper deferred:** Two inline `if st.zm == "top" { 0.0 } else { st.t - st.zh }` lines in `src/toolpath/mod.rs` were intentionally left untouched in R1 to avoid merge conflicts with active open PRs `#82`–`#85` (`vcarve-opt/phase-0..3`); tracked for R2/R4 once `vcarve-opt` merges.
- **Independent verifier preserved:** `src/replay.rs` retains its own work-zero and Z-top parsing logic and shares zero helpers with `src/model.rs` coordinate methods or `src/toolpath/`.
- **Zero new lint allows:** Introduced small typed parameter structs (`CardLayout`, `OpListState`, `CanvasFrame`, `InteractOut`, `RenderPrep`) so none of the newly extracted phase/section functions require `#[allow(clippy::too_many_arguments)]`. Only the 3 pre-existing helper allows (`custom_rows`, `draw_shapes_mesh`, `draw_toolpath_runs`) were retained with inline reasons.
- **Formatting scope:** All 18 newly split/refactored files pass `rustfmt --edition 2021 --check`; untouched legacy files remain deferred under the dated R0.3 block until `vcarve-opt` `#82`–`#85` land or rebase.

## Verified gates on R1.0–R1.4

- `rustfmt --edition 2021 --check` passed on all 18 split modules.
- `cargo clippy --locked --workspace --all-targets -- -D warnings` passed with 0 warnings.
- Targeted GUI verification passed 70/70 runnable tests (1 ignored `survey_of_number_fields`): all 11 `app_lint` checks, all 3 `disabled_lint` checks, all 8 `canvas::interaction_tests`, all 23 `canvas::snap_tests`, all 19 `tips` checks, and all 6 `audit` checks (including `operation_cards_do_not_run_out_of_the_panel` covering `OpKind::ALL` with `Flute`).
- `tests/opkind_cards.rs` passed 2/2 recursively over `gui/src/panels/**`.
- Full CI-parity integration gate (unit, integration, doc tests, Clippy, CLI export check, headless GUI screenshots, and golden immutability check) is executed on the exact candidate tip commit (R1.5) and reported in the pull request and completion summary.

## Stabilization pass (PR #90)

- **Canvas characterization tests (`gui/src/canvas/mod.rs`):** Updated `Rig` to drive the full production `App::ui_frame` lifecycle (`action_keyboard` -> `canvas::handle_keys` -> `canvas::canvas` -> end-of-frame `doc.end_continuous()`). `multi_frame_drag_move_is_one_undo_step_and_marks_toolpath_stale` now opens `tests/data/two_ops_toolchange.project.json`, generates a genuinely current toolpath (`!gen_stale()`), runs two consecutive multi-frame drags finalized solely by `ui_frame` (no manual `end_continuous()`), verifies production stale invalidation and one undo entry per drag, and verifies exact undo/redo restoration. `escape_cancels_draw_drag_without_adding_shape_or_undo_step` now delivers `Escape` solely through `App::ui_frame` keyboard handling.
- **Setup-sheet clamping & stock-origin audit (`src/model.rs`, `src/setupsheet.rs`):** Added `pub(crate) fn Stock::work_zero_xy_for(&self, w: f64, h: f64)` so `setupsheet::diagram()` evaluates the SVG origin crosshair on its display-clamped `(w, h) = (st.w.max(1.0), st.h.max(1.0))` box while `Stock::work_zero_xy()` stays strictly physical (unclamped). Added regression tests covering all XY modes (`ll`, `lr`, `ul`, `ur`, `c`, `""`, unknown fallback) on both normal and sub-1 mm stock (`0.4 x 0.2`, `0.0 x 0.0`). Exhaustive grep of `.zr`/`.zm`/`.zh` across `src/` and `gui/src/` confirmed no remaining duplicated XY/Z origin coordinate math outside independent `src/replay.rs` and the two deferred `src/toolpath/mod.rs` (`zt`) lines (retained deferred to avoid conflicts with active `vcarve-opt` `#85`/`#88`/`#91`/`#92` and PR `#87`).
- **Multiline panel lint hardening (`tests/opkind_cards.rs`):** Replaced the line-by-line substring check with a tokenizing scanner (`find_kind_comparisons`) that ignores comments (including nested `/* ... */`), normal/raw strings, and UTF-8 char literals while catching single-line and multiline `==`/`!=`/`match`/`matches!`/`if let` operation-kind comparisons across `gui/src/panels/**`. Added dedicated positive and negative lint unit tests.

