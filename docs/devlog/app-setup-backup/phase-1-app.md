# Phase 1: the app

The two rows in the File menu, the section in the Preferences window, the import window and the restore that puts the setup back into
the running app.

[Index](README.md) · [spec](spec.md) · previous: [phase 0](phase-0-core.md) · next: [phase 2](phase-2-docs.md)

## What to build

New file `gui/src/backup.rs` (module in `gui/src/main.rs`), with the app's side of the feature.

### The export

- **The File menu row** (*File → Export app setup…*), next to *Export machine…*: a file dialog (a new `DlgKind::SetupExport`,
  `gui/src/app/mod.rs`), the file name `setup.putiabackup`, the folder of the last machine export (`prefs::dir_machine`), else the home
  folder.
- **The Preferences button** (a *Backup* section in the Data section, next to *Open config folder*): the same dialog.
- **What it does** (`App::export_setup(path)`):
  1. `save_tool_libs()` and `save_machines()` (the machines and the libraries are saved when the pointer is up; the export writes them
     first, so the file has what is on screen);
  2. `backup::collect(config_dir)`;
  3. the manifest is put in the bundle (`created` = `workspace::now()`, `app_version` = `env!("CARGO_PKG_VERSION")`);
  4. the bundle's zip is written with `persist::write_atomic`;
  5. the banner says what was written and where (`say(Level::Info, ...)`).

### The import

- **The File menu row** (*File → Import app setup…*), next to *Import machine…*, and the same button in the Preferences section.
- **The window** (`gui/src/backup.rs`, modelled on `gui/src/machimport.rs`): the file is read and checked with
  `backup::from_zip` before anything is written; a file that is not a setup backup is refused with the sentence the core gives.
  The window shows:
  - when the file was made and with which version of the app;
  - the settings (there or not);
  - the tool libraries: how many, and how many tools in each (by name);
  - the machines: their names, their post (a built-in or their own), and whether they have a rack and how many slots;
  - the workspaces (there or not).
  It says what a restore does: the setup in the file replaces the current one, and the current one is kept aside.
  Two buttons: **Restore** and **Cancel**.
- **The restore** (`App::restore_setup(bundle)`):
  1. `backup::restore(bundle, config_dir)` writes the files and keeps the old ones aside;
  2. the app takes the new setup:
     - the settings: `crate::prefs::load()` and the same applying as at start-up (`App::apply_prefs`); the window's place and size and
       the recent projects are **not** restored (they are the other computer's): take them from the current settings;
     - the tool libraries: `crate::toolmgr::load_tool_libs()` into `self.libs.tool_libs`, then `sync_tools()` so the open project's
       operations point at tools that exist;
     - the machines: `machines::Store::load(config_dir)` into `self.libs.mach_store` and `self.libs.machines`, then `sync_machine()` so
       the open project takes the restored machine, and `self.tp.state.gen_pending = true` so the toolpath is worked out again;
  3. the banner says what was restored.

### The texts

Every text goes through `tr` (`putiacnc_core::i18n`). Then:

- `cargo run --bin putia-i18n -- extract` rewrites `locales/template.json`;
- `cargo run --bin putia-i18n -- sync it` adds the new texts to `locales/it.json` (empty translations are fine: the test only wants no
  stale texts and the same placeholders);
- `cargo test --test i18n` is green.

### The audit and the screenshot

- The new import window is added to the list in `gui/src/audit.rs` (`dialogs()`), so the dialog audit draws it and checks the layout.
- `scripts/shot.sh` with the Preferences window open shows the new section (`PUTIACNC_*` scene hooks: see `docs/testing.md`).

## The gate

- `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` are green.
- The audit draws the new window; a screenshot of the Preferences section is looked at.
- No golden file changed.

## Traps for the next phase

- `sync_prefs` writes the settings every frame when they changed: after a restore the settings must not be written back over the
  restored ones before they are read (the restore reads the file, applies it, and `prefs_saved` must match).
- The app's `apply_prefs` is `pub(super)` and reads the whole settings file: it can be reused, but it also applies the theme and the
  language, which is what a restore wants.
- The settings of the other computer: the window's place and size (`settings.window`) and the recent projects (`settings.recent`) are
  kept from the current settings, not taken from the file.
- The machines' `post_package` names the folder (`machines/tx35`): after a restore the folder names are the file's, and they match.
- A machine's rack points at tool ids: the tools are in the libraries of the file, so they exist after the restore. When the file has
  no libraries, `sync_tools` points the operations at the first tool.

## What was built

Landed as commits `08be1d6` (export and import), `71aa518` (plurals in the import window and the scene hook) and `aa55e7e`
(wording, the audit and the Italian texts) on `feat/app-setup-backup`. All three were squashed into `main` with
[PR #79](https://github.com/JelmerV/putiacnc/pull/79) (`0cf87c4`). This section describes the app side as it was at `aa55e7e`. The
stabilization below changed the restore before the merge.

### What moved where

- `gui/src/backup.rs` (new, module in `gui/src/main.rs`):
  - the export (`export_setup_dialog`, `finish_setup_export`);
  - the import window (`read_setup_import`, `window`, `Summary`);
  - the restore (`restore_setup`);
  - the start folder of the file dialogs (`setup_dir`: the machine folder, then the project folder, then home).
- `gui/src/app/actions.rs`: two File menu rows, *Export app setup…* and *Import app setup…* (`ExportSetup`, `ImportSetup`), which
  can also be found in the command palette. `gui/src/panels/menu.rs` draws them in the File menu.
- `gui/src/app/mod.rs`: `DlgKind::SetupExport` and `DlgKind::SetupImport`. They remember the folder in `dir_machine`, like the
  machine dialogs do.
- `gui/src/prefwin.rs`: the *Backup* section of the Preferences window, with a *Settings and libraries* row, *Export…* and
  *Import…* buttons and a line that says what each does.
- `gui/src/audit.rs`: the import window is in the dialog audit's list, drawn with a setup that has a library, a machine with a rack
  and its own TX-35 post.
- `gui/src/scenes.rs` and `docs/testing.md`: the scene hook `PUTIACNC_SHOW_SETUP_IMPORT=file` opens the import window for that file.
- `locales/template.json` and `locales/it.json`: the 36 new texts, translated into Italian.

### Decisions

- **The export saves first.** It calls `save_machines()` and `save_tool_libs()` and puts the settings in the bundle as they are in
  memory, so the file holds what is on screen. Then it writes the zip with `persist::write_atomic`.
- **The import checks before it writes.** `read_setup_import` runs `Bundle::from_zip`. A file that is not a setup backup is
  refused with the core's sentence, and the window opens only for a file that passes.
- **The window says what the file holds:** when it was made and by which version, the settings, every library with its number of
  tools, every machine with its post (built-in or its own) and rack slots, and the workspaces. The counts use `tr_n`, so the plurals
  are right (`71aa518`).
- **A restore replaces the setup and keeps the old one aside** through `backup::restore`. Then the app reloads the settings,
  libraries, machines and workspaces from disk and follows them, through `after_lib_switch`, `sync_machine` and
  `gen_pending = true`.
- **This computer's settings stay.** The window's place and size and the recent projects are taken from the current settings, not
  from the file. The merged settings are saved, and `prefs_saved` is set to them, so that `sync_prefs` does not write over them.
- **The dialog audit draws the import window.** It is checked like every other dialog.

### Tests added

There are three tests in `gui/src/backup.rs`:

1. `the_moment_of_the_export_is_a_date_and_a_time`: the manifest's seconds shown as `YYYY-MM-DD HH:MM`.
2. `a_summary_says_what_the_file_holds`: libraries with their tool counts, machines with their post and rack slots.
3. `the_setup_survives_the_way_round`: the whole way round in the running app. The setup is exported, the library and machines are
   changed, then the setup is imported, and the library with its tools and the machine come back.

### The gate and what was run

The gate was `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`, both green. The audit draws the
new window, a screenshot of the Preferences section was looked at, and no golden file changed. The merged result of PR #79 passed
CI.

### Open problems

- The restore pointed the open project at the restored tools and machine. If the file lacked a tool or machine that the project
  used, the project silently changed. The stabilization below changed this, so the open project keeps its copies and the banner
  names what is missing.
- A failure between the core's restore and the app reloading left a half-applied setup. The journalled `restore_and_load` of the
  stabilization fixes this.

### Traps for the next phase

- `sync_prefs` writes the settings whenever they changed. After a restore, `prefs_saved` must match the restored settings, or the
  old ones are written back.
- `apply_prefs` is reused for the restore. It also applies the theme and the language, which a restore wants.
- The other computer's window place and recent projects must never come in from the file.
- After a restore, the machine folder names are the file's. A machine's `post_package` names its folder, so they match.
- A rack points at tool ids. When the file has no libraries, the rack can point at tools that do not exist.

## PR #79 stabilization

The dialog caches its summary on read. The app parses settings with its normal settings type and captures pending edits before the
transaction promotes any files. The open document keeps its tools and machine. Missing library or machine references are named in the
restore banner. Tests cover a TX-35 custom post, multiple libraries, workspace layouts, pending settings and catalogue edits, local
window placement, recent projects, and the open project's original references. Windows CI runs the backup regression tests.
