# Phase 4: the CI jobs

[Index](README.md) · previous: [Phase 3](phase-3-linker.md) · next: [Phase 5](phase-5-slow-tests.md)

The Linux checks were two jobs that each built the whole workspace and ran their test binaries one after another with `cargo
test`, with Clippy after the unit tests on the same runner. Now three Linux jobs run side by side: the core's tests and the GUI's
tests, each built once and run with cargo-nextest, and Clippy. Caches are saved from `main` only. With a warm cache a PR's `test`
check goes green in a median of 186 s instead of 301 s. The check name `test`, the golden-file report and the per-job logs are
unchanged.

## What changed

- `.github/workflows/ci.yml`, job `linux`, a matrix of three:
  - `core`: `cargo nextest run --profile ci --workspace --lib --bin putia-gcode --bin putia-i18n --test integration --test i18n`,
    then `cargo test --workspace --doc`. No system libraries needed.
  - `gui`: `cargo nextest run --profile ci --workspace --bin putiacnc`.
  - `clippy`: `cargo clippy --workspace --all-targets -- -D warnings`.

  Both test jobs select `--workspace` and filter the targets, so the dependencies get the features they have in the app (see
  phase 5 on `-p`). The apt install starts in the background before the toolchain, nextest and cache steps, and its result is
  checked (`pkg-config --exists …`) before the build.
- `.config/nextest.toml`: profile `ci` with `fail-fast = false`, a slow-test warning at 60 s, a stop at 5 minutes, and JUnit
  output (`target/nextest/ci/junit.xml`). Local `cargo test` ignores it.
- `.github/ci/summarize-tests.py` reads the JUnit file (counts per crate, failures, the 15 slowest tests) and the doc-test log.
- `Swatinem/rust-cache`: `save-if: github.ref == 'refs/heads/main'` for the Linux jobs and Windows. Cache sizes after phase 2:
  core 208 MB, gui 350 MB, clippy 246 MB, Windows 294 MB (Linux was one 649 MB cache before).
- Windows smoke: one build step for the three test steps (each then only runs), the CLI smoke selects `--workspace` (with `-p
  putiacnc-core` it built a second copy of the core: 97 s), and `CARGO_PROFILE_DEV_OPT_LEVEL=0` (its tests run for seconds; at
  opt-level 1 the build took 245 s instead of about 90).

## Options tried and dropped

| option | measurement | why dropped |
|---|---|---|
| one Linux tests job for the whole workspace, Clippy beside it | warm: 249 s (build 106 s, tests 103 s) | the run is bound by the total test time over four cores; splitting by crate gives each job half |
| build once (`cargo nextest archive`), run 2–3 partitions on more runners | the archive is 76 MB and takes 1 s; the full run is 67 s locally, ~100 s on CI | each partition job adds a start, checkout, nextest install and the archive download (~40–50 s), about what it saves; the crate split gets the same parallelism without the hand-off |
| Markdown-only PRs run only `docs_links` and Clippy | — | three other tests read Markdown (`tests/cli.rs` reads `docs/posts/authoring.md`, `src/post/tests.rs` a devlog spec, `gui/src/scenes.rs` `docs/testing.md`), so a Markdown-only PR can break them; running them needs the full build anyway, leaving about 60 s of test time to save in exchange for a hand-kept list. Markdown-only PRs still skip the Windows job, as before. |
| rust-lld on Windows | phase 3 | no measurable gain |

## Timing

Warm cache, `workflow_dispatch` runs on this branch, which restore the branch's cache as a PR restores `main`'s. Seconds.

| job | before (median of 10 PR runs) | after: 48389184198 | 48390162519 | 48415791326 | after, median |
|---|---:|---:|---:|---:|---:|
| Linux unit tests → **Linux gui** | 280 | 168 | 146 | 166 | **166** |
| · build | ~95–125 | 74 | 72 | 71 | 72 |
| · tests | ~92 | 41 | 47 | 42 | 42 |
| Linux integration tests → **Linux core** | 196 | 166 | 154 | 151 | **154** |
| · build | ~60–78 | 86 | 80 | 79 | 80 |
| · tests (and doc tests) | 75–150 | 58 | 52 | 58 | 58 |
| **Linux clippy** (was 12 s at the end of the unit job) | — | 39 | 80 | 38 | **39** |
| **`test` green, from the run's start** | **300** | 186 | 169 | 185 | **185** |

Over all five warm runs (including two that also saved the cache), the `test` check was green after 169–212 s, median 186 s.

Windows (`Build and smoke`), before: 169 s median, of which the four cargo steps took ~133 s. After, warm (runs 48385956918 and
48388388959): 166 and 172 s including a 30 s cache save that PRs skip, with 88–92 s in cargo. The three later runs above rebuilt
226 crates because their cache was saved while phase 3's experiment set `linker = "link.exe"` explicitly; that goes away with the
first cache `main` saves.

## Open problems

- The first PR after this lands, and the first push to `main`, build cold (new cache keys: 263–366 s for the Linux jobs and
  227 s for Windows in the cold runs on this branch). From then on PRs restore `main`'s cache.
- `panels::bottom::bar_tests::the_bottom_bars_fit_in_every_step` failed once in a full local `cargo test --workspace` and passed
  in the next five local runs and in every CI run; its message was not captured. It draws four frames while background jobs
  may still be running, so it may depend on load.
