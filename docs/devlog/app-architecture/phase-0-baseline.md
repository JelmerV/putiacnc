# Phase 0: baseline

[Index](README.md) · [Spec](spec.md) · next: [Phase 1](phase-1-safe-writes.md)

Makes the spec's measurements permanent in `gui/src/perf.rs` and records today's static lint counts before any production code changes. Only new tests.

## What was added

- `gui/src/perf.rs`:
  - `the_2d_frame_baseline_runs` and `frame_times_2d_at_scale` (`#[ignore]`): outside profile on a grid of 8 mm squares (500, 2,000, and 5,000 shapes in release / `--profile fast`; 40 shapes in debug), measuring frames at rest (with build vs tessellation split and a finer split of `panels::left_panel`, `objlist::section`, and `canvas::canvas`), while updating (`stale_ops` active), and with all shapes selected.
  - `export_wait_baseline`: edits a settled project and times the UI-thread wait inside `export_gcode_dialog()`.
  - `output_handoff_baseline`: times cloning `Output` as `apply_generated()` does when handing it to the checks thread.
  - `undo_memory_with_relief_baseline`: records 60 undo steps with a 600,000-cell height map (~1.6 MB base64) and counts unique `Relief.hm` heap allocations and total bytes held.
- `tests/persist_lint.rs`: scans `src/` and `gui/src/` outside tests (and outside the allowlist: `src/persist.rs`, `src/bin/putia-i18n.rs`, and the advisory lock in `gui/src/recovery.rs`) for `fs::write`, `File::create`, and writing `OpenOptions`.
- `gui/src/app_lint.rs`: records today's non-test counts for `thread::spawn`/`thread::Builder`, `env::var`/`env::var_os` under `gui/src/app/`, functions taking `&mut App`, and `.unwrap()` in both crates.

## Baseline numbers

| Metric | Phase 0 count / measurement | Target phase |
|---|---|---|
| Direct file writes outside allowlist (`tests/persist_lint.rs`) | 15 sites | Phase 1 → 0 |
| `thread::spawn` / `thread::Builder` in `gui/src/` (`app_lint`) | 11 sites (10 `spawn` + 1 `Builder`) | Phase 2a → `jobs.rs` only |
| `env::var` / `env::var_os` in `gui/src/app/` (`app_lint`) | 77 sites | Phase 4 → 0 |
| Functions taking `&mut App` (`app_lint`) | 115 functions | Phase 5a–5e → shrinking allowlist |
| `.unwrap()` outside tests (`app_lint`) | core 71, gui 22 | Phase 6 → `#![deny(clippy::unwrap_used)]` |
| Undo memory with 600k-cell relief (60 steps) | 60 unique buffers, 91.6 MB | Phase 3a → 1 buffer (~1.5 MB) |

## Gate

- Only new tests (plus `#[cfg(test)] mod app_lint;` in `gui/src/main.rs`).
- `cargo clippy --workspace --all-targets -- -D warnings` clean.
- `persist_lint`, `app_lint`, and `perf::` pass; goldens untouched.
