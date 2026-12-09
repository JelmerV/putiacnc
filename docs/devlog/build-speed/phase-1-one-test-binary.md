# Phase 1: one integration test binary

[Index](README.md) · previous: [Phase 0](phase-0-baseline.md) · next: [Phase 2](phase-2-profile.md)

The 61 files of integration tests are modules of one test binary, `integration` (`tests/main.rs`), instead of 61 executables
each linked against every dependency; `tests/i18n.rs` keeps its own binary. Every `--test <name>` command in the workflows, the
guides and the tests' doc comments now reads `--test integration <name>::`. Gate: the merged binary passed three full runs in a
row, 334 tests as before, and no G-code changed.

## What moved where

- `Cargo.toml`: `autotests = false`, `[[test]] integration` (`tests/main.rs`) and `[[test]] i18n` (`tests/i18n.rs`).
- `tests/main.rs`: `mod common;` and one `mod <file>;` per file. The files stay where they are, so `tests/golden.rs` and the
  other paths in the docs are still right, and `include_str!("data/…")` still resolves.
- `tests/random_projects.rs`, `tests/replay.rs`: `use crate::common;` instead of `mod common;`.
- `gui/src/app_lint.rs`: the crate-root lint (`#![deny(clippy::unwrap_used, …)]` in every production crate root) read every
  `path =` in `Cargo.toml`; it now skips `[[test]]` blocks.

## Process-wide state

Only `tests/i18n.rs` changes state the whole process shares: `i18n::set_language` (`src/i18n.rs`, `CURRENT`). In a trial merge
it changed the text under `layers::a_hidden_layer_is_still_cut` and two golden matrix tests. The rest of `tests/` was searched
for `static`, `set_var`, `set_current_dir`, `OnceLock`/`LazyLock` and fixed paths: the statics in `src/` are caches keyed by
content (`post::machine::load_package`, fonts, the built-in posts) or counters; the temp paths carry a per-file prefix and the
process id (`putia-cli-…`, `putia-tx35-…`, `putia-random-<seed>…`), so two files never share one. No other test needed its own
binary.

## Timing

Same machine as phase 0, CI's settings (opt-level 1, line tables, as environment variables), before and after the merge:

| | 62 binaries | one binary |
|---|---:|---:|
| cold `cargo test --workspace --no-run` | 242 s | 231 s |
| rebuild after an edit to `src/lib.rs` | 24.7 s | 13.8 s |
| rebuild after an edit to `tests/wcs.rs` | 0.6 s | 1.2 s |
| size of `target/` | 8.6 GB | 4.4 GB |
| `cargo test --test integration` (run) | 62 binaries one after another | 38 s, one binary on all cores |

An edit to one test file now recompiles the whole `integration` crate (incrementally: 1.2 s); everything else got faster.
