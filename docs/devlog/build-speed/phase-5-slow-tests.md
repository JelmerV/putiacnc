# Phase 5: the slowest tests

[Index](README.md) · previous: [Phase 4](phase-4-ci-jobs.md) · next: [Phase 6](phase-6-agent-loop.md)

Two tests set the pace of a parallel run after phase 2: the card audit (89 s at opt-level 1, a sweep run as one test) and the
TX-35 walkthrough (65 s, almost all of it a build it started itself). The card audit is now four tests that run at the same time,
and the walkthrough no longer rebuilds anything. Nothing was moved out of the PR checks, no assertion changed, and no G-code
changed. A full `cargo nextest run --workspace` went from 125 s to 67 s on the phase 0 machine.

## What changed

- `gui/src/audit.rs`: `operation_cards_do_not_run_out_of_the_panel` ran its child process (the language is global) for
  English and Italian, each in millimetres and inches, one after another. It is now
  `operation_cards_do_not_run_out_of_the_panel_{en,it}_{mm,in}`, one child each (`PUTIACNC_CARDS_INCHES` picks the units; the
  child without it still does both). Same kinds, states, units and window sizes. About 21 s each, in parallel.
- `gui/src/walkthrough.rs`: the test asks Cargo for the `putia-gcode` executable. With `-p putiacnc-core` Cargo resolves fewer
  dependency features than `cargo test --workspace` (`fontdb`'s `fontconfig` and `memmap`, `bytemuck`'s `derive`, `hashbrown`, …:
  the features `gui/`'s dependencies add), so the test rebuilt part of the dependencies and the core: 37 s at opt-level 0, 65 s
  at opt-level 1 while the other tests ran. With `--workspace` it is the binary the test build already made: 0.3 s.

## Not moved, and why

After these two, the run is bound by the total test time over the cores, not by one test: on CI the longest tests are 31–38 s
and the core's tests take 57–70 s on four cores. The heavy ones are checks, not sweeps: the golden matrix
(`golden::matrix::golden_examples`, `golden_sample_oval`, 22 s each), eight seeded runs of twenty edits each against the cache
(`cache::cached_matches_uncached_and_stale_matches_keys_over_random_edits`, 25 s), twenty random projects (12 s). Halving the
cache test's seeds would save about 3 s of wall time per run and move coverage to the weekly fuzz; not worth it. The sweeps that
exist (5,000 random projects, 3,000 hostile projects, 500 GUI sequences, `checks_sweep`) were already `#[ignore]` and run in
`extended-fuzz.yml` or by hand.

## Timing: the 20 slowest tests after phases 1–5

`cargo nextest run --workspace` with the `Cargo.toml` profile, phase 0 machine: 67 s wall (125 s before at the same opt-level,
671 s with plain `cargo test` settings).

Total test time 267 s over 1414 tests.

| # | s | binary | test |
|---:|---:|---|---|
| 1 | 24.8 | `core::integration` | `cache::cached_matches_uncached_and_stale_matches_keys_over_random_edits` |
| 2 | 22.8 | `core::integration` | `golden::matrix::golden_sample_oval` |
| 3 | 22.0 | `core::integration` | `golden::matrix::golden_examples` |
| 4 | 21.9 | `gui::bin/putiacnc` | `audit::operation_cards_do_not_run_out_of_the_panel_en_in` |
| 5 | 20.9 | `gui::bin/putiacnc` | `audit::operation_cards_do_not_run_out_of_the_panel_en_mm` |
| 6 | 20.7 | `gui::bin/putiacnc` | `audit::operation_cards_do_not_run_out_of_the_panel_it_mm` |
| 7 | 20.3 | `gui::bin/putiacnc` | `audit::operation_cards_do_not_run_out_of_the_panel_it_in` |
| 8 | 13.0 | `core::integration` | `random_projects::twenty_random_projects_are_clean` |
| 9 | 9.0 | `core::integration` | `hostile::hostile_values_in_sample_projects` |
| 10 | 7.8 | `gui::bin/putiacnc` | `layout_tests::panels_keep_their_width` |
| 11 | 6.1 | `gui::bin/putiacnc` | `audit::every_dialog_is_laid_out_properly` |
| 12 | 5.6 | `core::integration` | `golden::matrix::golden_sample_shaped_relief` |
| 13 | 4.6 | `core::integration` | `verify_programs::the_sample_projects_are_clean_in_every_variant` |
| 14 | 3.5 | `core::integration` | `replay::the_replay_agrees_with_the_generator_on_every_sample_and_variant` |
| 15 | 3.3 | `gui::bin/putiacnc` | `fuzz::a_few_random_sequences_of_actions_leave_the_project_sound` |
| 16 | 3.1 | `gui::bin/putiacnc` | `tips::every_tool_shape_in_the_tool_window` |
| 17 | 2.9 | `gui::bin/putiacnc` | `perf::the_preview_of_a_busy_toolpath_keeps_a_usable_frame_time` |
| 18 | 2.7 | `core::integration` | `cache::cached_matches_uncached_across_samples_and_projects` |
| 19 | 1.9 | `core::integration` | `cache::only_the_edited_operation_is_prepared_again` |
| 20 | 1.7 | `core` | `text::shape_tests::text_too_long_or_a_shape_too_small_gives_a_message` |
