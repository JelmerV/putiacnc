# Devlog: build speed

Shorter PR checks and a faster edit, build and test loop for remote agents on Linux. The integration tests become one test
binary, the test build profile moves from CI's environment into `Cargo.toml`, CI runs the tests with cargo-nextest on one runner
and Clippy on another, the slowest test is split, and cloud sessions get a setup script and a list of the quickest correct
commands. No G-code changes.

[Spec](spec.md) · phases: the table below.

| Phase | What it did | PR | Gate | Status |
|---|---|---|---|---|
| [0: baseline](phase-0-baseline.md) | CI job times over ten PR runs, cold and incremental builds, the 20 slowest tests | | nothing changed | done |
| [1: one test binary](phase-1-one-test-binary.md) | the integration tests as one binary; `tests/i18n.rs` kept apart | | three full runs pass, no G-code change | done |
| [2: profile](phase-2-profile.md) | `[profile.dev]` in `Cargo.toml`: opt-level 1, line tables, no debug info for dependencies | | debug assertions on, no G-code change | done |
| [3: linker](phase-3-linker.md) | rust-lld already on Linux; on Windows no gain, dropped | | measured | done, nothing kept |
| [4: CI jobs](phase-4-ci-jobs.md) | core, GUI and Clippy jobs side by side, nextest, caches from `main` only | | CI green | done |
| [5: slowest tests](phase-5-slow-tests.md) | the card audit split in four, the walkthrough no longer rebuilds the CLI | | nothing moved out of the PR checks | done |
| [6: agent loop](phase-6-agent-loop.md) | `default-members`, `scripts/agent-setup.sh`, the commands and times in `AGENTS.md` | | measured on a fresh clone | done |
| [7: Windows fixes](phase-7-windows-fixes.md) | a path compared as text, an `unused_mut`, a `needless_return` | | Windows-target Clippy passes | done |
| [8: integration and hardening](phase-8-hardening.md) | `main` merged in (#95, #98, #96), unregistered test files fail, CI cannot pass with missing results, a config folder per GUI test | #97 | CI green on the final commit, same tests as `main` | done |

## Before and after

| | before | after |
|---|---:|---:|
| PR: `test` check green (warm cache, from the run's start; median) | 300 s | 185 s |
| PR: Linux critical job | 280 s (unit + Clippy) | 166 s (gui) |
| PR: other Linux jobs | 196 s (integration) | 154 s (core), 39 s (Clippy) |
| PR: Windows build and smoke | 169 s | 136–142 s without the cache save (88–92 s in cargo) |
| Linux cache | 649 MB, saved from any ref | 208 + 350 + 246 MB, saved from `main` only |
| fresh checkout: first `cargo test --workspace --no-run` | 129 s (opt 0) / 242 s (CI settings) | 207 s; or 0 s after `scripts/agent-setup.sh` |
| rebuild after an edit to `src/lib.rs` | 39.4 s (opt 0) / 24.7 s (CI settings) | 12.3 s |
| rebuild after an edit to a test file | 1.4 s / 0.6 s | 1.1 s |
| first `cargo test --test integration golden::` after a workspace build | rebuilt part of the dependencies and the core (69 s) | reuses the build (31 s, the tests' run) |
| all tests, `cargo nextest run --workspace`, 4 cores | 671 s (opt 0) / 125 s (CI settings) | 67 s |
| slowest test | card audit, 432 s (opt 0) / 89 s (opt 1) | 25 s (`cache::…over_random_edits`) |
| `target/` | 17 GB (opt 0) / 8.6 GB | 4.3 GB |

Nothing moved out of the PR checks: the sweeps (5,000 random projects, 3,000 hostile projects, 500 GUI sequences) were already
`#[ignore]` and run weekly in `extended-fuzz.yml`, which now names the merged binary.

## Where the code lives

| Path | What |
|---|---|
| `tests/main.rs`, `Cargo.toml` `[[test]]` | the `integration` test binary; `tests/i18n.rs` on its own |
| `Cargo.toml` `[profile.dev]`, `default-members` | the build profile for tests and work; plain commands select the workspace |
| `.github/workflows/ci.yml`, `.config/nextest.toml`, `.github/ci/summarize-tests.py` | the CI jobs, nextest's `ci` profile, the run summary |
| `scripts/agent-setup.sh` | the setup for cloud sessions |
| `gui/src/audit.rs`, `gui/src/walkthrough.rs` | the split card audit; the walkthrough's CLI build |

## Open problems carried forward

- The first push to `main` after the merge, and PRs until then, build cold (new cache keys); see [phase 8](phase-8-hardening.md).
- `the_bottom_bars_fit_in_every_step`'s rare local failure was not reproduced; the test now waits for its toolpath and the GUI
  tests no longer share a config folder (see [phase 8](phase-8-hardening.md)).
