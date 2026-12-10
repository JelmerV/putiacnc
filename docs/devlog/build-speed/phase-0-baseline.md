# Phase 0: baseline

[Index](README.md) · next: [Phase 1](phase-1-one-test-binary.md)

The numbers every later phase is compared with, taken before any change, on `origin/main` at `1082740` (after #93). Three
sources: the last ten pull-request runs of `ci.yml`, a cold and incremental build in a fresh Linux cloud session, and the
per-test times from cargo-nextest with CI's settings and with plain `cargo test`. Nothing changed in this phase.

## CI: the last ten PR runs of `ci.yml`

Runs 48256435815, 48252007387, 48247782494, 48247180643, 48243598657, 48186306811, 48178284743, 48174770537, 48174766451,
48174674019 (2026-12-08/09; `gh run view <id> --json jobs`). Seconds, median and range. The runners are GitHub's public
`ubuntu-24.04` and `windows-latest` (4 vCPU).

| Job / step | median | range |
|---|---:|---:|
| **Run, created → last job done (time to green)** | **301** | 235–427 |
| Linux unit tests (job) | 280 | 218–405 |
| · rust-cache restore | 15 | 8–23 |
| · apt (system libraries) | 28 | 15–35 |
| · `cargo test --lib --bins` (build + run) | 202 | 168–357 |
| · Clippy (after the tests, same runner) | 12 | 12–17 |
| Linux integration tests (job) | 196 | 163–244 |
| · rust-cache restore | 13 | 8–16 |
| · `cargo test --test '*'` (build + run) | 170 | 136–219 |
| · doc tests | 2 | 1–2 |
| Build and smoke (windows-latest) (job) | 169 | 132–205 |
| · rust-cache restore | 19 | 16–25 |
| · build CLI and app | 63 | 49–73 |
| · CLI smoke (`--test cli`, compiles its test binary) | 22 | 14–24 |
| · GUI walkthrough (compiles the GUI test binary) | 20 | 14–23 |
| · backup regressions (compiles the core's and GUI's unit tests) | 28 | 19–31 |
| Classify PR changes | 8 | 4–13 |
| `test` (golden report, gate) | 12 | 8–17 |

Inside the unit step the build takes 94–124 s (`Finished` lines) and the tests the rest: `cargo test` runs one binary after
another, and the GUI's binary alone takes ~92 s, nearly all of it one test (`audit::operation_cards_do_not_run_out_of_the_panel`).
The integration step builds and links 62 test executables in 60–78 s and runs them one after another in 75–150 s.

**rust-cache hit rate: 30 of 30** jobs (10 runs × 3) restored an exact key (`Cache hit for: v0-rust-workspace-tests-test-Linux-x64-…`,
`v0-rust-native-smoke-…`). The Linux cache is 649 MB, the Windows one 406 MB. A PR whose lock file matched `main` never saved;
one that did not would have saved its own copy (`save-if` was the `unit` job, on any ref).

The critical path is the Linux unit job: build, then the GUI tests serially, then Clippy.

## A fresh Linux checkout (a remote agent's first build)

A cloud session: 4 cores, 15 GB, Rust 1.97.0, `target/` empty, crates fetched. `cargo test --workspace --no-run`, then the same
after a change. "Edit" appends a function to the file; "touch" only changes its time.

| | plain `cargo test` (opt 0, full debug info) | CI's settings (opt 1, line tables, as env vars) |
|---|---:|---:|
| cold | 129 s | 242 s |
| no-op | 0.3 s | 0.3 s |
| touch `src/lib.rs` | 39.3 s | 17.5 s |
| edit `src/lib.rs` | 39.4 s | 24.7 s |
| edit `tests/wcs.rs` | 1.4 s | 0.6 s |
| edit `gui/src/main.rs` | 4.4 s | 3.3 s |
| size of `target/` | 17 GB | 8.6 GB |

An edit to the core rebuilds its library, its unit tests, the GUI, and relinks all 62 integration executables (178 MB each with
full debug info). The `--timings` report of the cold build: the GUI's test binary (41 s), the core library (29 s) and its unit
tests (22 s) are the longest units; each integration test binary takes ~3 s. The linker is already rust-lld: `readelf -p .comment`
on a test executable shows `Linker: LLD 22.1.6`.

## The slowest tests

`cargo nextest run --workspace` (nextest 0.9.114), every test in its own process, 4 at a time.

### With CI's settings (opt-level 1, line tables): 125 s wall

Total test time 338 s over 1411 tests.

| # | s | binary | test |
|---:|---:|---|---|
| 1 | 89.6 | `gui::bin/putiacnc` | `audit::operation_cards_do_not_run_out_of_the_panel` |
| 2 | 68.0 | `gui::bin/putiacnc` | `walkthrough::install_the_tx35_set_its_rack_and_park_height_test_its_post_and_export_as_the_cli_does` |
| 3 | 25.7 | `core::cache` | `cached_matches_uncached_and_stale_matches_keys_over_random_edits` |
| 4 | 22.4 | `core::golden` | `matrix::golden_examples` |
| 5 | 22.1 | `core::golden` | `matrix::golden_sample_oval` |
| 6 | 12.4 | `core::random_projects` | `twenty_random_projects_are_clean` |
| 7 | 8.2 | `core::hostile` | `hostile_values_in_sample_projects` |
| 8 | 7.4 | `gui::bin/putiacnc` | `layout_tests::panels_keep_their_width` |
| 9 | 6.0 | `gui::bin/putiacnc` | `audit::every_dialog_is_laid_out_properly` |
| 10 | 5.2 | `core::golden` | `matrix::golden_sample_shaped_relief` |
| 11 | 4.5 | `core::verify_programs` | `the_sample_projects_are_clean_in_every_variant` |
| 12 | 3.5 | `gui::bin/putiacnc` | `tips::every_tool_shape_in_the_tool_window` |
| 13 | 3.4 | `core::replay` | `the_replay_agrees_with_the_generator_on_every_sample_and_variant` |
| 14 | 3.1 | `gui::bin/putiacnc` | `fuzz::a_few_random_sequences_of_actions_leave_the_project_sound` |
| 15 | 2.6 | `core::cache` | `cached_matches_uncached_across_samples_and_projects` |
| 16 | 2.2 | `gui::bin/putiacnc` | `perf::the_preview_of_a_busy_toolpath_keeps_a_usable_frame_time` |
| 17 | 1.8 | `core::cache` | `only_the_edited_operation_is_prepared_again` |
| 18 | 1.7 | `core` | `text::shape_tests::text_too_long_or_a_shape_too_small_gives_a_message` |
| 19 | 1.6 | `core::adaptive` | `the_pocket_is_cleared_as_before_with_a_lighter_stepover` |
| 20 | 1.5 | `core::golden` | `matrix::golden_sample_box` |

### With plain `cargo test` settings (opt-level 0): 671 s wall

Total test time 1605 s over 1411 tests.

| # | s | binary | test |
|---:|---:|---|---|
| 1 | 431.6 | `gui::bin/putiacnc` | `audit::operation_cards_do_not_run_out_of_the_panel` |
| 2 | 209.9 | `core::golden` | `matrix::golden_examples` |
| 3 | 209.6 | `core::golden` | `matrix::golden_sample_oval` |
| 4 | 161.5 | `core::cache` | `cached_matches_uncached_and_stale_matches_keys_over_random_edits` |
| 5 | 74.9 | `core::random_projects` | `twenty_random_projects_are_clean` |
| 6 | 60.7 | `gui::bin/putiacnc` | `layout_tests::panels_keep_their_width` |
| 7 | 36.9 | `gui::bin/putiacnc` | `walkthrough::install_the_tx35_set_its_rack_and_park_height_test_its_post_and_export_as_the_cli_does` |
| 8 | 31.2 | `gui::bin/putiacnc` | `audit::every_dialog_is_laid_out_properly` |
| 9 | 27.4 | `core::hostile` | `hostile_values_in_sample_projects` |
| 10 | 25.0 | `core::replay` | `the_replay_agrees_with_the_generator_on_every_sample_and_variant` |
| 11 | 24.0 | `gui::bin/putiacnc` | `tips::every_tool_shape_in_the_tool_window` |
| 12 | 23.3 | `core::verify_programs` | `the_sample_projects_are_clean_in_every_variant` |
| 13 | 21.6 | `core::golden` | `matrix::golden_sample_shaped_relief` |
| 14 | 21.5 | `core::cache` | `cached_matches_uncached_across_samples_and_projects` |
| 15 | 15.8 | `gui::bin/putiacnc` | `fuzz::a_few_random_sequences_of_actions_leave_the_project_sound` |
| 16 | 15.7 | `core::cache` | `only_the_edited_operation_is_prepared_again` |
| 17 | 13.6 | `core` | `text::shape_tests::text_too_long_or_a_shape_too_small_gives_a_message` |
| 18 | 10.3 | `core::cache` | `lru_budget_and_disabled_cache_behave_as_specified` |
| 19 | 9.1 | `core::golden` | `matrix::golden_sample_box` |
| 20 | 8.6 | `core::cache` | `cancellation_stops_generation_and_keeps_finished_prepares` |

The walkthrough test's time is mostly a `cargo build -p putiacnc-core --bin putia-gcode` it runs itself.
