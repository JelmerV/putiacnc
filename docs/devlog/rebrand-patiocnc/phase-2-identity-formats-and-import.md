# Phase 2: identity, config folder, formats, env vars, and the PutiaCNC import

[Index](README.md) · previous: [Phase 1](phase-1-crates-and-binaries.md) · next: [Phase 3](phase-3-gcode-headers-and-ui-text.md)

PatioCNC now has its own identity on disk: the app id, the config folder, every format tag, file extension and environment
variable. Everything PutiaCNC wrote still opens (decision D2). One table, `src/legacy.rs`, translates it to the current format
in one step at load, and nothing ever writes an old name. On the first start, PutiaCNC's config folder is copied into
PatioCNC's (D5) and left unchanged. No G-code changed: `git diff ca92cd4 68a1c2c -- tests/data tests/golden` touches only
the `"app"` line of the 18 `tests/data/*.project.json` files (`"putia-cnc"` → `"patio-cnc"`), and no `.nc` file. Landed in
commit `68a1c2c`.

## What moved where

- **Identity**: `APP_ID = "io.github.jelmerv.patiocnc"` (`gui/src/main.rs`).
- **Config folder**: `src/machines/store.rs` `config_dir()` picks `~/.config/patiocnc`, `%APPDATA%\PatioCNC` or
  `~/Library/Application Support/PatioCNC`, through the new `config_dir_named(lower, title)`, which the import reuses for
  PutiaCNC's folder.
- **Formats and files**: `"patio-cnc"` (project), `"patio-cnc-tools"`, `"patio-cnc-toollibs"`, `"patio-recovery-v1"`,
  `"patiocnc-setup"` (backup manifest); `.patio`, `.patiomachine`, `.patiobackup`, `.patio-recovery`, `.patio-tmp-*`.
- **Environment variables**: `PATIOCNC_*` and `PATIO_*` in the code, `gui/src/scenes.rs` (`extract_patiocnc_vars`),
  `docs/testing.md`, `scripts/shot.sh`, `scripts/shot-sweep.py` and the workflows.
- **`src/legacy.rs`** (new), the one place that knows PutiaCNC's names:
  - `current_tag(tag)` maps the five old format tags to the current ones and passes anything else through, so a caller's
    refusal message stays its own;
  - `PROJECT_EXTENSIONS`, `RECOVERY_EXTENSION`, `MACHINE_EXTENSION`, `BACKUP_EXTENSION`, `is_project_path`;
  - `config_dir()` (PutiaCNC's folder), `import_config_on_first_start()` and `import_config(old, new)` → `ConfigImport { from,
    left_out }`.
- **Readers that go through it**: `load_project` (`src/lib.rs`), `toollib::parse_json` and `toollib::import`,
  `backup::Manifest::parse`, `gui/src/recovery.rs` `read`/`scan`, and the file filters of `gui/src/backup.rs`,
  `gui/src/machmgr.rs` and `gui/src/app/files.rs`. Each sets the current tag after reading, so a save writes the new one.
- **Save on an old project** (`gui/src/app/files.rs`): `save_in_place` is false for a `.putia`/`.putiacnc` path, so Save opens
  Save As with `<stem>.patio` suggested; opening one shows an Info banner saying so.
- **First start** (`gui/src/main.rs`, `gui/src/toolmgr.rs`): `toolmgr::import_legacy_config()` runs before anything reads the
  config folder; `legacy_import_message` turns the result into the banner (what was imported, what was left out, or the error).
- `docs/legacy.md` (new) lists the rows `compat(L-PUTIA-01..07)` that the code's comments point at. AGENTS.md names them as the
  one exception to "No legacy readers".

## Decisions / deviations from the spec

- **`.patiocnc` is not an extension.** The spec's MIME row lists `*.patiocnc`; no program ever wrote such a file (PutiaCNC
  wrote `.putia` and `.putiacnc`, PatioCNC writes `.patio`), so it is neither opened nor registered.
- **The config import is a staged copy, not a backup restore.** The spec left the mechanism open. `import_config` copies into
  `.<name>.import-<pid>` beside the new folder and renames that into place, so a crash halfway leaves no half-made PatioCNC
  folder. Each file goes through the loader that will read it: a machine folder `read_folder` refuses, a file that is not
  JSON, and a pre-0.8.0 `machines.json` are left out and named in the banner instead of copied.
- **The import is skipped** when `PATIOCNC_CONFIG_DIR` is set, when PatioCNC's folder already exists, and under `cfg(test)`,
  so tests and people who chose a folder never get one.

## Gate: what was run

- `cargo test --test integration legacy_names::` (5 tests), `cargo test --lib legacy` (2), the GUI recovery and files tests
  (12), `tests/i18n.rs` (3), `scenes_matches_testing_docs` and the scenes tests, `cargo clippy --all-targets -- -D warnings`,
  `cargo fmt --all -- --check`: all pass.
- Golden: no `.nc` change; the `"app"` lines above are the only `tests/data` change.

## Tests added

- `tests/legacy_names.rs`: a `.putia` project loads equal to its `.project.json` twin; another program's file is refused with
  "This is not a PatioCNC project file."; `patio-gcode` writes byte-identical G-code from both; tool libraries in both old
  formats import; an old backup manifest is accepted.
- `src/legacy.rs`: `old_tags_read_as_current_ones_and_others_pass_through`, and
  `a_putiacnc_config_folder_is_imported_and_left_untouched` (old folder byte for byte the same, the three left-out files named,
  the new folder loads without notes, no stage folder left, a second import refused).
- `gui/src/recovery.rs`: `a_putiacnc_recovery_snapshot_is_offered`.
- `gui/src/app/files.rs`: `a_putiacnc_project_opens_and_save_does_not_overwrite_it`.
- Fixtures `tests/fixtures/putiacnc/` (`two_ops_toolchange.putia`, `tools.json`): files in PutiaCNC's format, never rewritten.

## Traps for the next phase

- `tests/fixtures/putiacnc/` and `tests/fixtures/old-project/` keep their old tags on purpose; a bulk rename must skip them.
