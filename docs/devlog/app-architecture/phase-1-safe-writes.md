# Phase 1: safe writes and crash report

[Index](README.md) · previous: [Phase 0](phase-0-baseline.md) · next: [Phase 2a](phase-2a-jobs.md) · [Spec](spec.md)

Every file written by PutiaCNC and `putia-gcode` now goes through atomic write-and-rename (`src/persist.rs`), and panics write a crash report with a startup banner after a main-thread crash.

## What changed

- **`src/persist.rs`**:
  - `write_atomic(path, bytes)`: follows symlinks (including dangling symlinks), stages in a uniquely named temporary file in the same folder, copies existing file permissions, flushes and calls `sync_all()`, atomically renames over the target (on Windows retries 3 times, 50 ms apart; on Unix syncs the parent folder), and removes the temporary file on any failure.
  - `write_if_changed(path, bytes)`: skips rewriting when the target already holds the exact bytes.
  - `write_atomic_with(path, f)`: streaming variant used by the AppImage updater download (preserving permissions before `f` runs so `f` can set `0o755`).
  - `write_atomic_checked(path, bytes, should_commit)`: checks a predicate right before renaming so `recovery.rs` keeps its generation-token guard without maintaining its own `replace()` helper.
- **All 15 direct write sites migrated**:
  - `gui/src/app/files.rs` (project save, single export, split export, setup sheet)
  - `gui/src/toolmgr.rs` (`write_if_changed` for `tool-libraries.json`, `write_atomic` for library export)
  - `gui/src/machmgr.rs` (`.putiamachine` export)
  - `gui/src/prefs.rs` (`settings.json`)
  - `gui/src/recovery.rs` (`write_atomic_checked`)
  - `gui/src/update.rs` (`write_atomic_with`)
  - `src/machines.rs` (`write_if_changed` and `customise`), `src/workspace.rs`, `src/toolpath.rs` (`write_program`), `src/bin/putia-gcode.rs`.
- **`tests/persist_lint.rs`**: tightened from Phase 0's 15-site baseline to **0** direct writes outside `src/persist.rs`, `src/bin/putia-i18n.rs`, and the advisory lock in `gui/src/recovery.rs`.
- **`gui/src/crash.rs`**:
  - `install_hook` installed at the top of `main()`, writing `crash-<time>-<pid>.txt` to the config folder (version, OS/arch, timestamp, thread, location, message, backtrace) and invoking the previous panic hook.
  - Main-thread panics also write `last-crash.txt`; on the next start, `crash::bar` displays a dismissible banner with an *Open folder* button.

## Measured `fsync` write times (Linux VM)

From `persist::tests::measure_fsync_write_times` (20 iterations each, `write_atomic` with `sync_all` + parent dir sync):

| Workload | Median | p95 |
|---|---|---|
| Settings (1 KB) | 15.3 ms | 37.3 ms |
| Tool libraries (20 KB) | 9.1 ms | 12.6 ms |
| Project (250 KB) | 9.9 ms | 11.6 ms |
| Export (2 MB) | 12.3 ms | 26.2 ms |

Exports move off the UI thread onto a `Job` in Phase 2b; small settings writes stay synchronous and in order (and only run when values change and no mouse button is held).

## Gate

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `persist::tests` (6 tests), `tests/persist_lint.rs` (0 direct writes), `crash::tests` (2 tests), `recovery::`, `update::`, `app_lint::`, `disabled_lint::`, `saved_project_tests::`, `exportui::`, `wsui::`, `tests/cli.rs`: all pass.
- `putia-gcode` CLI run verified; goldens untouched.
