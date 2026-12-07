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

## PR #79 stabilization

The dialog caches its summary on read. The app parses settings with its normal settings type and captures pending edits before the
transaction promotes any files. The open document keeps its tools and machine. Missing library or machine references are named in the
restore banner. Tests cover a TX-35 custom post, multiple libraries, workspace layouts, pending settings and catalogue edits, local
window placement, recent projects, and the open project's original references. Windows CI runs the backup regression tests.
