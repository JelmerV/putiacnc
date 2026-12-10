# Phase 8: integration onto main and hardening

[Index](README.md) · previous: [Phase 7](phase-7-windows-fixes.md)

PR #97 brought up to date with `main` after #95 (V-carve), #98 (staged pipeline) and #96 (R5), then made safe for parallel
work: a test file that is not registered fails the PR checks, CI cannot go green with missing results, two GUI tests that
failed now and then under `cargo test` were fixed, and the agent workflow is written down once in `AGENTS.md`. No G-code changes.

- Baseline: `main` at `b1010b3` (#96). Branch before this phase: `a768edf`.
- Candidate: the commits of this phase on `ai/blissful-lamport-gzkeqe`, starting at the merge `351578a`.

## The merge

One textual conflict, `docs/devlog/README.md` (the sprint table): both rows kept. One semantic conflict: `Cargo.toml` has
`autotests = false`, so the two test files `main` added while the branch was open, `tests/vcarve_optimization.rs` (#95) and
`tests/r5_properties.rs` (#96), would not have been compiled at all, with CI still green. Both are modules of the `integration`
binary now. Neither changes process-wide state (they only read the `VCARVE_BENCH_*` variables in an ignored benchmark).

`main`'s own CI was red at `b1010b3`: Clippy (Rust 1.100) rejects `chunks_exact(2)` with a constant size in four places of
`tests/r5_properties.rs`. They use `as_chunks::<2>().0` now, which visits the same pairs and also drops an odd last element.
Test code only.

## Unregistered test files fail

`tests/test_registration.rs` (in the `integration` binary, so in the required core job) reads `tests/`, `tests/main.rs` and
`Cargo.toml` and fails, naming the file and the fix, on: a test source that is neither `mod name;` in `tests/main.rs` nor a
`[[test]]`; a `mod` line without a file; a module declared twice, or both as module and `[[test]]`; a `[[test]]` other than
`integration` that is not listed with its reason in `STANDALONE` (only `i18n`); `#[path]`. Directories without `.rs` files
(`tests/data/`, `tests/golden/`, `tests/fixtures/`) are data. A second test runs the rules on made-up inputs.

Kept explicit registration rather than going back to Cargo's discovery: Rust has no way to declare the modules of one binary
automatically without a build script or a macro, and one binary per file is what made the test build slow (phase 1). The
check costs 0.01 s.

Negative controls, run on the candidate and then removed:

| change | result |
|---|---|
| new `tests/zz_probe.rs`, not registered | `every_integration_test_file_is_registered` fails: "tests/zz_probe.rs is not registered, so its tests never run: add `mod zz_probe;` to tests/main.rs" |
| `mod zz_probe;` added | the check passes and `zz_probe::the_probe_runs` runs |
| the merge as git made it (the two `mod` lines removed) | fails naming `tests/r5_properties.rs` and `tests/vcarve_optimization.rs` (48 tests would have been dropped) |
| `mod wcs;` twice | rustc already refuses it (E0428); the check's own test covers the case |

## Test inventory

`cargo nextest list --workspace` on `main` (`b1010b3`, CI's opt-level 1 settings) and on the candidate, compared by test name
and ignored status, with `main`'s `putiacnc-core::<file> <test>` mapped to `putiacnc-core::integration <file>::<test>`:

| binary | `main` run / ignored | candidate run / ignored |
|---|---:|---:|
| core library | 740 / 1 | 740 / 1 |
| integration (64 files on `main`) | 385 / 10 | 388 / 10 |
| `i18n` | 3 / 0 | 3 / 0 |
| GUI | 393 / 6 | 397 / 6 |

Every test of `main` is present with the same ignored status, except `audit::operation_cards_do_not_run_out_of_the_panel`,
which phase 5 split into `…_en_mm`, `…_en_in`, `…_it_mm`, `…_it_in`: the old test ran English and Italian, each in both units.
Added: the three `test_registration::` tests and `toolmgr::config_dir_tests::each_test_thread_has_its_own_config_folder`.
Neither tree has doc tests (`cargo test --doc` runs and reports 0). The ignored ones (fuzz sweeps, V-carve and GUI benchmarks)
keep their names under the module prefix; `extended-fuzz.yml` uses those names with `--exact` and now fails if they select
nothing.

## Flaky GUI tests

`cargo test` runs all GUI tests as threads of one process; nextest (CI) gives each a process. Two failures came up in full local
`cargo test -p putiacnc-gui` runs while other builds ran:

- `array::tests::an_apply_that_changes_nothing_talks_in_the_window_not_the_banner`: "the machine id … is also another
  folder's". The test build of `toolmgr::config_dir` was one temporary folder per process; `App::new` loads settings, machines
  and tool libraries from it and every frame saves the settings, so tests saw what another had just written. The folder is now
  per process and per test thread (libtest names each test's thread after the test).
- `view3d::scrub_tests::scrubbing_back_neither_rebuilds_nor_starts_from_the_uncut_stock`: "at 0.3: left 65, right 73". The
  simulation advances in slices of wall-clock time, and the test drew a fixed 5 frames. It now draws until `catching_up` is
  false (bounded), as `gui/src/perf.rs` does. Assertions unchanged.

`panels::bottom::bar_tests::the_bottom_bars_fit_in_every_step` was not reproduced. Holding back the toolpath, checks and 3D
preview workers so that each arrived before any one of the four frames never gave an overlap, nor did a dozen saved-settings
variations; so the job timing is not the cause found. It now waits for its toolpath and checks explicitly
(`App::finish_generation`, `App::finish_checks`, `Job::finished`, test-only), draws until the layout settles, and asserts that no
background work started again; the layout assertion is unchanged. The shared config folder above is the interference found in
the same conditions (only under `cargo test`, never in CI's nextest runs). After the fixes: 30 isolated runs passed. Not done:
enough full-suite repeats to show the rare original failure is gone.

## CI

- The summary step fails when the JUnit file or the doc-test log is missing, does not parse, or is empty, and lists the failed
  tests; nextest runs with `--no-tests=fail`; a missing JUnit file is reported.
- The window libraries still install in the background (it overlaps the toolchain and cache restore, 13–29 s of wait left in the
  GUI and Clippy jobs), but through `.github/ci/linux-deps-background.sh`, which keeps the installer's exit status and fails on
  an error or after ten minutes instead of waiting on a pid.
- `.github/ci/expect-tests.py` fails a filtered `cargo test` that ran no test: the Windows smoke steps and the Extended fuzz
  steps use it.
- `.github/ci/test_ci_scripts.py` tests those scripts; the required `test` job runs it. Its first CI run failed on a race in
  the test helper (run 48616430575), fixed in the next commit.
- `test` still requires `needs.linux.result == success` (failure, cancelled and skipped all fail) and keeps its name, so branch
  protection is unchanged. Windows stays its own check. `shell: bash` runs steps with `-eo pipefail`, so `| tee` keeps failures.

| run | what | `test` check done | runner time (all jobs) |
|---|---|---:|---:|
| [48486066611](https://github.com/JelmerV/putiacnc/actions/runs/48486066611) | `main` `873ab5b`, old workflow, warm | 360 s | 798 s |
| [48605786803](https://github.com/JelmerV/putiacnc/actions/runs/48605786803) | `main` `b1010b3`, old workflow (Clippy red) | 428 s | 885 s |
| [48616430575](https://github.com/JelmerV/putiacnc/actions/runs/48616430575) | candidate, cold cache | 345 s | 955 s |
| [48618147790](https://github.com/JelmerV/putiacnc/actions/runs/48618147790) | candidate, cold cache, all green | 344 s | 1009 s |

Cold here because PRs only restore caches `main` saved, and `main` has not saved the new keys yet. Cold, the PR check is
already as quick as `main` warm; it uses about 25 % more runner time (three Linux runners instead of two). Phase 4's warm runs
of this branch finished the check in 169–212 s. Expect the first push to `main` after the merge to be cold too (about 330 s per
Linux test job, 220 s Windows); later PRs restore it. Cache storage stays phase 4's (about 0.8 GB Linux plus 0.3 GB Windows,
saved from `main` only); not re-measured.

## Build profiles

Unchanged from phase 2: `[profile.dev]` opt-level 1, `debug = "line-tables-only"`, no debug info for dependencies; debug
assertions and overflow checks are the dev defaults (on); `[profile.release]` and the `fast` profile are untouched.
`AGENTS.md` now says not to test with `--profile fast` (it inherits release: assertions off, another target directory).

## Not done

- Local before/after timings: a run on this Windows machine was stopped half way when profiling went out of scope; the
  numbers above are CI's.
- `scripts/agent-setup.sh` was changed but not run on Linux here (WSL would not start); its package-list parsing and syntax were
  checked with Git Bash.

## Recommendation

Mergeable: CI green on the exact commit, no golden or production change beyond phase 7's `src/persist.rs`, and it fixes
`main`'s red Clippy.
