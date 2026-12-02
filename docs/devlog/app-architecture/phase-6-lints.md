# Phase 6: Lints

[Index](README.md) · previous: [Phase 5e](phase-5e-canvas-chrome.md) · [Spec](spec.md)

Both workspace crates now deny `clippy::unwrap_used` and `clippy::expect_used` outside tests via `clippy.toml` (`allow-unwrap-in-tests = true`, `allow-expect-in-tests = true`), production float sorts and min/max comparisons use `f64::total_cmp`, and the crate-wide `clippy::too_many_arguments` and `clippy::type_complexity` allows have been removed in favour of type aliases and reasoned local allows. Per the spec, `src/toolpath.rs` keeps a local `#[allow(clippy::unwrap_used)]` on `pub mod toolpath;` in `src/lib.rs` until the [toolpath-pipeline](../toolpath-pipeline/README.md) sprint refactors it (while `clippy::expect_used` is enforced on `toolpath/` as well).

## What changed

- **Workspace clippy config (`clippy.toml`)**:
  - Enabled `allow-unwrap-in-tests = true` and `allow-expect-in-tests = true` so test code may continue using `.unwrap()`/`.expect()` freely while production code cannot.
- **Crate roots**:
  - Added `#![deny(clippy::unwrap_used, clippy::expect_used)]` to `src/lib.rs`, `src/bin/putia-gcode.rs`, `src/bin/putia-i18n.rs`, and `gui/src/main.rs`.
  - Removed crate-wide `clippy::too_many_arguments` and `clippy::type_complexity` allows from `src/lib.rs` and `gui/src/main.rs`.
  - Added `#[allow(clippy::unwrap_used)]` on `pub mod toolpath;` in `src/lib.rs` with a comment referencing the toolpath-pipeline sprint.
- **`putiacnc-core` fixes (16 files + `putia-i18n`)**:
  - Replaced production `.unwrap()` and `.expect()` calls with safe fallbacks (`unwrap_or`, `let ... else`, direct bounded indexing, `unwrap_or_else(|e| e.into_inner())` for mutex poison recovery, saturating clipping in `src/clip.rs`, and returning `GenError::Failed` in `src/toolpath/mod.rs`) across `src/arcs.rs`, `src/bitmap.rs`, `src/cleanup.rs`, `src/clip.rs`, `src/dxf.rs`, `src/i18n.rs`, `src/i18n_tools.rs`, `src/joints.rs`, `src/linetext.rs`, `src/relief.rs`, `src/reliefshapes.rs`, `src/shapes.rs`, `src/split.rs`, `src/svg.rs`, `src/text.rs`, `src/toollib.rs`, `src/toolpath/`, `src/trim.rs`, and `src/bin/putia-i18n.rs`.
  - Switched production float orderings (`sort_by`, `min_by`, `max_by`, `binary_search_by`) to `f64::total_cmp` in `src/bitmap.rs`, `src/reliefshapes.rs`, `src/shapes.rs`, `src/text.rs`, and `src/trim.rs`.
  - Replaced `type_complexity` tuples with type aliases (`PackageCache` in `src/post/machine.rs`, `CornerInfo` in `src/shapes.rs`, `FlatClear<'a>` and `RingCheck` in `src/toolpath.rs`) and added reasoned local `#[allow(clippy::too_many_arguments)]` on `src/dxf.rs::entities` and `src/toolpath.rs::{emit_rings, relief_op}`.
- **`putiacnc-gui` fixes (13 files)**:
  - Replaced all production `.unwrap()` and `.expect()` calls across `gui/src/align.rs`, `gui/src/app/edit.rs`, `gui/src/canvas/mod.rs`, `gui/src/canvas/nodes.rs`, `gui/src/canvas/tabs.rs`, `gui/src/canvas/trim.rs`, `gui/src/dynin.rs`, `gui/src/memo.rs`, `gui/src/osnap.rs`, `gui/src/panels/project.rs`, and `gui/src/view3d.rs` (using `f64::total_cmp`, `let Some(...) else`, `Option::get_or_insert_with`, `swap_remove(0)`, direct bounded indexing, and poison-recovering mutex locks).
  - Replaced complex types with named aliases: `GenResult`, `ChecksResult`, and `StaleMemo` in `gui/src/app/toolpaths.rs`; `OpStyle` in `gui/src/canvas/mod.rs`; `HistoryHover` in `gui/src/histui.rs`; `PendingHeightmap` in `gui/src/view3d.rs`.
  - Added reasoned local `#[allow(clippy::too_many_arguments)]` on `gui/src/canvas/mod.rs::{draw_shapes_mesh, draw_toolpath_runs}`, `gui/src/canvas/nodes.rs::node_interaction`, `gui/src/canvas/rulers.rs::draw_rulers`, `gui/src/panels/project.rs::custom_rows`, `gui/src/recovery.rs::tick`, `gui/src/setup.rs::field`, and `gui/src/widgets.rs::{num_kind, len, num}`.
- **Lint tests (`gui/src/app_lint.rs`)**:
  - Replaced `baseline_unwrap_counts` (Phase 0 ceiling: 71 core, 22 GUI) with `no_unwrap_outside_tests_and_toolpath` and `no_expect_outside_tests`, asserting `clippy.toml` enables both test allows, all workspace crate roots (derived from `Cargo.toml`) declare `#![deny(clippy::unwrap_used, clippy::expect_used)]` without crate-wide `too_many_arguments`/`type_complexity` allows, and production `.unwrap()`/`.expect()` counts are 0 (outside `src/toolpath/` for `.unwrap()`).
- **Translations (`locales/template.json`, `locales/it.json`)**:
  - Synced via `putia-i18n extract` and `putia-i18n sync it` to pick up new strings added in earlier sprint phases (crash banner, background export) and drop removed ones, keeping `tests/i18n.rs` green.

## Verification

- `cargo clippy --workspace --all-targets -- -D warnings`: clean (0 warnings, 0 errors).
- `cargo test -p putiacnc-core`: all unit and integration tests pass (including `golden`, `verify_programs`, `replay`, `cli`, `tx35`, `hostile`, `docs_links`, `persist_lint`).
- `cargo test --profile fast -p putiacnc-gui`: all GUI tests pass (including `app_lint::no_unwrap_outside_tests_and_toolpath`, `disabled_lint`, `audit`, `perf`, `scenes`).
- `git diff --stat main -- tests/golden tests/data`: empty (goldens and test fixtures untouched).
- CLI smoke checks on `tests/data/two_ops_toolchange.project.json` and `examples/projects/oval-sign.project.json`: pass.
