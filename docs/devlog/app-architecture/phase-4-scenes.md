# Phase 4: scenes out of start-up

[Index](README.md) · previous: [Phase 3b](phase-3b-drawing-at-scale.md) · next: [Phase 5a](phase-5a-document.md) · [Spec](spec.md)

All start-up and screenshot `PUTIACNC_*` hooks previously scattered across `gui/src/main.rs` and `gui/src/app/` now live in a single typed `Scenes` struct in `gui/src/scenes.rs`.

## What changed

- **`gui/src/scenes.rs`**:
  - Added `pub struct Scenes` (`Default`, `Clone`, `Debug`) with one documented field per start-up `PUTIACNC_*` variable (92 variables covering window size, language/unit overrides, generation/check hooks, pre-open flags, post-open demo scenes, and `main.rs` showcase hooks).
  - `Scenes::from_env()` reads every start-up environment variable once in `main()`.
  - `App::apply_scenes_before_open(&mut self, &Scenes)` and `App::apply_scenes_after_open(&mut self, &Scenes)` apply each hook at the exact point in start-up where it previously ran.
  - Added unit tests `default_scenes_is_inert_and_with_applies_fields` and `scenes_matches_testing_docs` (checking that `Scenes` and the non-startup module env vars match `docs/testing.md` in both directions).
- **`gui/src/app/mod.rs`, `session.rs`, `generate.rs`, `machmgr.rs`, `main.rs`**:
  - Added `App.scenes: Scenes` and `App::with(arg, &Scenes)`.
  - `App::new(arg)` delegates to `App::with(arg, &Scenes::default())` so all 91 test call sites keep their signature and stay insulated from ambient `PUTIACNC_*` variables.
  - `main()` reads `Scenes::from_env()` once and passes it to `App::with(arg, &scenes)` and `start_size(&saved, scenes.win)`.
  - Removed all `std::env::var` / `std::env::var_os` reads from `gui/src/app/` and removed `MachTab::from_env()`.
- **`gui/src/app_lint.rs`**:
  - Tightened `baseline_env_reads_in_app` (77 baseline) to `no_env_reads_in_app`, asserting **0** `env::var` / `env::var_os` reads under `gui/src/app/`.
- **`docs/testing.md`**:
  - Documented the 16 existing start-up variables that were previously only mentioned in comments (`PUTIACNC_LANG`, `PUTIACNC_UNITS`, `PUTIACNC_FRACTIONS`, `PUTIACNC_SELECT_ONE`, `PUTIACNC_CTX_MENU`, `PUTIACNC_SHOW_CRASH`, `PUTIACNC_SHOW_PREFS`, `PUTIACNC_SHOW_RELIEFGEN`, `PUTIACNC_SHOW_TIME`, `PUTIACNC_SHOW_TOUR`, `PUTIACNC_ALIGN`, `PUTIACNC_ARRAY_PATH`, `PUTIACNC_TEXT_SHAPE`, `PUTIACNC_TEXT_DEG`, `PUTIACNC_TEXT_IN`, `PUTIACNC_TEXT_PLACE`).

## Gate

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `app_lint::no_env_reads_in_app`: 0 `env::var` / `env::var_os` reads under `gui/src/app/`.
- `scenes::tests::default_scenes_is_inert_and_with_applies_fields` & `scenes::tests::scenes_matches_testing_docs`: pass.
- `disabled_lint::*`, `icon_tests::*`, `machmgr::*`, `walkthrough::*`, `docs_links`: pass.
- Goldens untouched (`tests/golden`, `tests/data`).
