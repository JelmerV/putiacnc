# App setup backup — Design Specification

4 Dec 2026 · requested by the maintainer · sprint folder `docs/devlog/app-setup-backup/`

<!-- Kept up to date as phases land: a phase that builds something differently says so in an "As built (phase n)" paragraph
     where it applies, and in its own phase file. -->

**As built (phase 0):** as planned. `src/backup.rs` holds the bundle, the manifest, the zip, `collect` and `restore`, with a test for
every rule. The bundle's paths are checked with `setup_path`, which the restore also uses, so a path that could point outside the
config folder is refused twice: once when the file is read, once before anything is written.

**As built (phase 1):** as planned, with two additions. The import window is drawn by the dialog audit (`gui/src/audit.rs`), so the
audit checks its layout like every other window. A scene hook, `PUTIACNC_SHOW_SETUP_IMPORT=file`, opens the import window with a
setup backup, so a screenshot of the window can be taken without a file dialog.

## Summary

PutiaCNC keeps everything that belongs to the *person* rather than to a project in one config folder: the settings (units, theme,
language, steps, the folders last used), the tool libraries (the tools, their shapes and their speeds), the machines (their work area,
their limits, their post, **their tool rack**) and the remembered window arrangements per project. Today the only way to move that
setup to another computer is to copy the config folder by hand, which is easy to get wrong and easy to forget.

This sprint adds **one file that holds the whole setup**: *File → Export app setup…* writes it, *File → Import app setup…* restores it
in one click. The file is a zip (like a `.putiamachine`), so it holds the machine folders and their post files as they are on disk.
Restoring is a *restore*, not a merge: the setup in the file replaces the one in the app, and the one it replaces is kept aside (never
deleted), so nothing is lost when the wrong file is imported.

**First end-to-end target:** on the machine where the setup lives, *File → Export app setup…* writes `setup.putiabackup`; on the other
computer, *File → Import app setup…* picks it, the window says what is in it, one click restores it, and the app has the same tools,
the same machines (with their racks and their own posts), the same preferences and the same tool libraries, with the toolpath of the
open project regenerated against the restored machine.

## Background

What is in the config folder today (`putiacnc_core::machines::config_dir()`: `PUTIACNC_CONFIG_DIR`, else `$XDG_CONFIG_HOME/putiacnc`,
`~/.config/putiacnc`, `%APPDATA%\PutiaCNC`, `~/Library/Application Support/PutiaCNC`):

| Path | Written by | What it holds |
|---|---|---|
| `settings.json` | `gui/src/prefs.rs` (`prefs::Settings`) | Everything the person chose: units, decimals, theme, language, steps, the folders last used, the recent projects, the operation presets, the custom colours, the update check |
| `tool-libraries.json` | `gui/src/toolmgr.rs` (`putiacnc_core::toollib::ToolLibs`) | The named libraries of tools, with each tool's shape, size, speeds, notes, ink colour and tool number |
| `machines/index.json` | `src/machines.rs` (`machines::Store::save`) | The order of the machine list and the default machine |
| `machines/<folder>/machine.json` | the same | One machine: work area, limits, safe Z, post reference and property values, **and the tool rack** (`tool_table`) |
| `machines/<folder>/post.toml`, `post.rhai` | the same | A machine's own post package (when it has one) |
| `workspaces.json` | `src/workspace.rs` | The window arrangement remembered per project (zoom, split, folded cards) |

What is **not** part of the setup, and must stay out of the file:

| Path | Why it stays out |
|---|---|
| `recovery/*.putia-recovery` | Recovery copies of unsaved projects; they belong to the machine they were made on and are copied on their own |
| `crash-*.txt`, `last-crash.txt` | Crash reports of this machine |
| `machines/.deleted/` | The graveyard of deleted machines; not part of the setup |
| `settings.json`'s `window` (place and size) | The screen of the other computer is not this one: the window is not restored |
| `settings.json`'s `recent` (recent projects) | The paths of the other computer do not exist here |

The tool rack and the tools travel with what holds them: a rack is a list of tool ids in the machine that has it (`Machine.tool_table`),
and the tools themselves are in the tool library. Both are in the file, so a machine's rack still points at tools that exist after the
restore.

## Goals and non-goals

1. One file holds the whole setup: the settings, the tool libraries, the machines with their racks and their own posts, and the
   remembered workspaces. Nothing of the setup is left out.
2. *Export app setup…* writes it; *Import app setup…* restores it in one click: after the import the running app has the restored
   settings (theme, language, units and steps take effect at once), the restored tool libraries and the restored machines, and the open
   project follows them.
3. Restoring is a restore, not a merge: the setup in the file replaces the current one, and the current one is kept aside on disk, never
   deleted.
4. A file that is not a PutiaCNC setup backup, or that is damaged, is refused with a sentence that says why; nothing is written.
5. The file is safe: no path in it can point outside the config folder, no entry is bigger than a machine file, and there is a limit on
   the number of entries.
6. The window that shows what is in the file says it before anything is written: how many tool libraries and tools, which machines (with
   their posts), whether the workspaces are in it, and when it was made.
7. No change to the G-code, to the project format, to the machine folders or to any existing file format. The backup file is a new
   format of its own.

**Non-goals:** backing up projects (they are files of their own, and the recovery copies already cover unsaved work); a scheduled or
automatic backup; merging two setups; choosing what to include (the export is all or nothing); changing the settings file format; a
command-line tool for the backup (the CLI keeps its own machine handling); the app's own updater or the crash reporter.

## The file

**Name and shape.** `putiacnc-setup.putiabackup`: a zip (the same crate the machine files use), deflated, with a fixed date, so the same
setup gives the same bytes.

```
manifest.json              the app, the format version, the moment of the export, the version of the app
settings.json              the settings, as they are on disk
tool-libraries.json        the tool libraries, as they are on disk
workspaces.json            the remembered window arrangements (optional: absent when there are none)
machines/index.json        the order of the machine list and the default machine
machines/<folder>/machine.json
machines/<folder>/post.toml      (only for a machine with its own post)
machines/<folder>/post.rhai      (only for a machine with a script post)
```

`manifest.json`:

```json
{
  "app": "putiacnc-setup",
  "v": 1,
  "created": 1764892800,
  "app_version": "0.8.0"
}
```

`created` is seconds since 1970 (`putiacnc_core::workspace::now()`).

**Manifest first, then the parts.** A file without a `manifest.json`, or with another `app` or a higher `v`, is refused with a sentence
that names it. The parts are named in the file itself, exactly as above: a part that is not there is simply not there (a setup with no
workspaces has no `workspaces.json`). The manifest says what kind of file this is and when it was made.

**What the machine folders keep.** A machine folder is copied as it is on disk: `machine.json` and the post files. The folder's *name* is
kept too (`machines/<folder>/`), so the machine keeps the folder the app knows it by (the post package names it: `machines/tx35`).

## The core module

New file `src/backup.rs` in `putiacnc-core`, with a test for every rule. It owns the *format*; the GUI owns what the settings mean.

```rust
pub const APP: &str = "putiacnc-setup";      // the `app` of the manifest
pub const EXTENSION: &str = "putiabackup";    // the file's extension
pub const MANIFEST: &str = "manifest.json";
pub const SETTINGS: &str = "settings.json";
pub const TOOL_LIBS: &str = "tool-libraries.json";
pub const WORKSPACES: &str = "workspaces.json";
pub const MACHINES: &str = "machines";

/// The files of a setup, by their path inside the file.
pub struct Bundle { pub files: std::collections::BTreeMap<String, String> }

impl Bundle {
    pub fn new() -> Bundle;
    pub fn put(&mut self, path: &str, text: &str);
    pub fn get(&self, path: &str) -> Option<&str>;
    pub fn has(&self, path: &str) -> bool;
    /// The files as a zip (deflated, a fixed date: the same setup gives the same bytes).
    pub fn to_zip(&self) -> Result<Vec<u8>, String>;
    /// The files of a zip, checked: only the paths a setup may hold, no path outside the config folder.
    pub fn from_zip(bytes: &[u8]) -> Result<Bundle, String>;
    /// The manifest, when the bundle has one that is ours.
    pub fn manifest(&self) -> Option<Manifest>;
}

/// The manifest of a setup file.
pub struct Manifest { pub app: String, pub v: u32, pub created: u64, pub app_version: String }

/// Reads the setup in `config` into a bundle (the parts that are there; a missing part is left out).
pub fn collect(config: &std::path::Path) -> Bundle;

/// Writes the bundle's files into `config`, keeping the ones it replaces aside. Returns what it wrote and what it kept.
pub fn restore(bundle: &Bundle, config: &std::path::Path) -> Result<Restore, String>;

/// What `restore` did.
pub struct Restore { pub written: Vec<String>, pub kept: Vec<String> }
```

**The rules the core enforces.**

- *Paths.* A bundle's paths are `manifest.json`, `settings.json`, `tool-libraries.json`, `workspaces.json`, `machines/index.json` and
  `machines/<folder>/<file>`. A folder name is letters, digits, `.`, `-` and `_` (others become `_`, as `machines::folder_name` does);
  a file is `machine.json`, `post.toml` or `post.rhai`. Anything else (an absolute path, a drive, `..`, a backslash, a symlink, an
  unknown name) refuses the **whole file**: nothing is imported.
- *Size.* At most 64 entries and 4 MB per entry (a machine file is a few kilobytes; the whole setup is small). A file bigger than that
  is refused.
- *Text.* Every part is UTF-8 text. A part that is not text is refused.
- *No partial import.* `from_zip` reads and checks the whole file before anything is written; `restore` writes only after the bundle has
  been read.
- *Nothing is deleted.* `restore` writes `settings.json`, `tool-libraries.json` and `workspaces.json` over the current ones, keeping the
  old file next to it as `settings.json.replaced` (and the same for the other two). The current `machines/` folder is moved to
  `machines-replaced-<seconds>/` (a sibling of `machines/`, so the machine list does not see it) before the file's machine folders are
  written. The names are chosen so they are not taken already (`settings.json.replaced-2`, …).

**What `collect` leaves out:** `recovery/`, `crash-*.txt`, `last-crash.txt`, `machines/.deleted/`, and anything that is not in the table
above. It never reads a file outside `config`.

## The app

### Where the option lives

Two places, both opening the same windows:

- **File menu**, next to *Import machine…* / *Export machine…*: **Export app setup…** and **Import app setup…**.
- **File → Preferences… → Data**: a "Backup" section with the same two buttons, next to *Open config folder* (the button that opens
  the folder the setup lives in).

The Preferences entry is the one people find when they look for their settings; the File menu is the one that sits next to the other
import and export.

### Export

*File → Export app setup…* asks where to write the file (the file name `setup.putiabackup`, the folder of the last machine export, else
the home folder), then:

1. The app writes what is still only in memory: the tool libraries (`save_tool_libs`) and the machines (`save_machines`). The settings
   are written every frame (`sync_prefs`), so they are on disk; the export uses the live `ui.prefs`, so a change the person just made is
   in the file even if the frame has not saved it yet.
2. `backup::collect(config)` reads the setup from the config folder into a bundle.
3. The bundle's manifest is written (`created` = now, `app_version` = the app's version).
4. The bundle is written to the chosen file, atomically (`persist::write_atomic`).

The banner says what was written and where. A file that cannot be written says why.

### Import

*File → Import app setup…* asks for the file (the filter is the app's own extension and `*.putiabackup`).

The file is read and checked (`backup::from_zip`) **before** anything is written. A file that is not a setup backup is refused with a
sentence that says why ("This is not a PutiaCNC setup backup.", "The setup backup is from a newer version of PutiaCNC.").

The window (like the machine import window, `gui/src/machimport.rs`) shows what the file holds:

- when it was made and with which version of the app;
- the settings (the file has them or not);
- the tool libraries: how many, and how many tools in each (by name);
- the machines: their names, their post (a built-in or their own), and whether they have a tool rack and how many slots;
- the remembered workspaces (the file has them or not).

and two buttons: **Restore** and **Cancel**. The window says what a restore does: *the setup in the file replaces the current one, and
the current one is kept in the config folder (`settings.json.replaced`, `machines-replaced-…`)*.

**Restore** does, in this order:

1. `backup::restore(bundle, config)`: the files are written, the old ones kept aside.
2. The running app takes the new setup:
   - the settings: the app reads `settings.json` again and applies it (theme, language, units, decimals, steps, the folders last used),
     exactly as at start-up (`App::apply_prefs`); the window's place and size and the recent projects are *not* restored (they are the
     other computer's);
   - the tool libraries: the new libraries are loaded, the current library is the file's, and the open project's operations are
     pointed at the tools that exist (`sync_tools`);
   - the machines: the machine list is read again from the folders (`machines::Store::load`), the open project takes the restored
     default machine (`sync_machine`), and the toolpath is marked as needing a new run.
3. The banner says what was restored.

A restore never touches the open project itself (its drawing, its operations), except that its tools and its machine follow the restored
setup, as they do when the tool library or the machine list is edited.

**Cancel** closes the window and writes nothing.

## Verification

**Unit tests in the core** (`src/backup.rs`):

- a bundle survives a zip round trip, byte for byte;
- a zip with a path outside the config folder (`../evil`, `/etc/passwd`, `a\..\b`, a drive letter) is refused, and so is one with an
  unknown name, a symlink, an entry over the size limit and more entries than the limit;
- a zip that is not a zip, and one without a manifest, are refused;
- `collect` reads the parts of a config folder and leaves out the recovery copies, the crash reports and the deleted machines;
- `restore` writes the parts, keeps the replaced ones aside, and never deletes anything;
- `restore` refuses a bundle whose parts are not ours (checked before anything is written).

**Tests in the app** (`gui/src/backup.rs`):

- an export from an app with a machine, a tool library and settings gives a file whose parts match the config folder;
- an import of that file into another app gives the same machines (with their racks), the same tool libraries and the same settings;
- the import refuses a file that is not a setup backup and writes nothing.

**The user sees it work**:

1. `cargo run --bin putia-gcode -- tests/data/two_ops_toolchange.project.json -o /tmp/out.nc` (the CLI still works; the setup does not
   change the G-code).
2. The app: *File → Export app setup…*, then *File → Import app setup…* with the file just written, *Restore*: the machines, the tools and
   the preferences are the ones that were exported. A screenshot of the Preferences window with the new section (`scripts/shot.sh`).
3. `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` are green, and no golden file changed.

## Roadmap

The phases land in order, each when its gate passes (`AGENTS.md`).

| Phase | What | Gate | Status |
|---|---|---|---|
| [0: the format and the core module](phase-0-core.md) | `src/backup.rs`: the bundle, the zip, the manifest, `collect`, `restore`, and the tests for every rule | `cargo test -p putiacnc-core` green; only new tests; no other file changes; clippy green | landed |
| [1: the app](phase-1-app.md) | The File menu rows, the Preferences section, the import window, applying the restore to the running app, the i18n texts, the dialog audit | `cargo test --workspace` and clippy green; the audit draws the new window; a screenshot of the Preferences section; no golden changed | landed |
| [2: the docs](phase-2-docs.md) | The phase logs, `docs/features.md`, the sprint's README and the devlog table | `cargo test --test docs_links` green; every relative link points at a file | open |

## Implementation plan

Each phase is an independently reviewable PR. The work list of each phase is in its phase file
([0](phase-0-core.md), [1](phase-1-app.md), [2](phase-2-docs.md)); this is the plan the phases follow.

### Phase 0 — The format and the core module (M)

**Dependencies:** none. **Files:** `src/backup.rs` (new), `src/lib.rs` (the module).

- [x] The constants (`APP`, `EXTENSION`, `MANIFEST`, `SETTINGS`, `TOOL_LIBS`, `WORKSPACES`, `MACHINES`) and `Manifest` with
      `serde` (`app`, `v`, `created`, `app_version`).
- [x] `Bundle` (`files: BTreeMap<String, String>`) with `new`, `put`, `get`, `has`, `to_zip`, `from_zip`, `manifest`.
- [x] `from_zip` checks the whole file before anything is written: at most 64 entries, at most 4 MB per entry, every path one of ours,
      every entry UTF-8 text; a path outside the config folder (`..`, an absolute path, a drive letter, a backslash), a symlink or an
      unknown name refuses the whole file.
- [x] `collect(config)` reads `settings.json`, `tool-libraries.json`, `workspaces.json` and the machine folders (with their post files)
      when they are there, and leaves out the recovery copies, the crash reports and `machines/.deleted`.
- [x] `restore(bundle, config)` writes the parts, keeps the replaced files aside (`settings.json.replaced`, `machines-replaced-<seconds>`)
      and deletes nothing; it refuses a bundle that is not ours before it writes anything.
- [x] The tests: a zip round trip, every refused path, the limits, a file that is not a zip, a file without a manifest, `collect`'s
      omissions, `restore`'s keeping-aside, a restore into an empty folder.

**Gate:** `cargo test -p putiacnc-core` green, only new tests added, clippy green, no golden file changed.

### Phase 1 — The app: export, the import window and the restore (M)

**Dependencies:** phase 0. **Files:** `gui/src/backup.rs` (new), `gui/src/main.rs`, `gui/src/app/mod.rs` (`DlgKind`),
`gui/src/panels/menu.rs` (the File menu), `gui/src/prefwin.rs` (the Preferences section), `gui/src/audit.rs`, `locales/*`.

- [x] *File → Export app setup…* and *File → Import app setup…* in the File menu, next to the machine import and export; the same two
      buttons in a "Backup" section of the Preferences window's Data section.
- [x] The export: the tool libraries and the machines are written first, `backup::collect` reads the config folder, the manifest is put
      in, the zip is written atomically, and the banner says what was written and where.
- [x] The import: the file is read and checked with `backup::from_zip` before anything is written; the window shows when the file was
      made, the settings, the tool libraries with their tools, the machines with their posts and their racks, and the workspaces; it
      says that a restore replaces the current setup and keeps it aside; the buttons are *Restore* and *Cancel*.
- [x] The restore: the files are written, the settings are read and applied (theme, language, units, decimals, steps; the window's place
      and size and the recent projects stay the ones of this computer), the tool libraries are loaded and the project's operations are
      pointed at tools that exist, the machine list is read again and the project takes the restored machine, and the toolpath is marked
      as needing a new run.
- [x] Every text goes through `tr`; `putia-i18n extract` and `putia-i18n sync it` are run, and `cargo test --test i18n` is green.
- [x] The new window is in the dialog audit's list; a screenshot of the Preferences section is looked at.

**Gate:** `cargo test --workspace` and clippy green, the audit draws the new window, a screenshot of the Preferences section is looked
at, no golden file changed.

### Phase 2 — The docs (S)

**Dependencies:** phase 1. **Files:** `docs/features.md`, `docs/devlog/app-setup-backup/*`, `docs/devlog/README.md`, `CHANGELOG.md`.

- [ ] `docs/features.md`: what the file holds and that a restore replaces the setup and keeps the old one aside.
- [ ] The phase files get their "what was built" sections; the sprint's README gets the phase table with the pull requests; the devlog's
      README gets the sprint's row; `CHANGELOG.md` gets a line under the version that gets the feature.

**Gate:** `cargo test --test docs_links` green, the devlog's table lists the sprint with its status and its spec.

## Risks and decisions

| Risk | Mitigation |
|---|---|
| A restore overwrites a setup the person wanted | The replaced files are kept aside (`settings.json.replaced`, `machines-replaced-…`), and the window says so before the button is pressed |
| A file from another program (or a damaged one) is imported | The manifest and every path are checked before anything is written; a zip that is not ours is refused with a sentence that says why |
| The settings of the other computer do not fit this one | The window's place and size and the recent projects are not restored; every other setting is |
| The open project breaks when the setup changes | The project's tools and machine follow the restored setup, as they do when the tool library or the machine list is edited; the toolpath is marked as needing a new run |

| Date | Decision | Why |
|---|---|---|
| 4 Dec 2026 | The file is a zip, like a `.putiamachine` | The setup holds machine folders and their post files; a zip keeps them as they are on disk and is already a format the app reads and writes |
| 4 Dec 2026 | The restore replaces the setup and keeps the old one aside | The goal is "the complete setup I am used to", not a merge; and a merge of machines and tool libraries has no clear meaning |
| 4 Dec 2026 | The window's place and size and the recent projects are not restored | They belong to the other computer's screen and its file system |
| 4 Dec 2026 | The export is all or nothing | A choice of what to include makes the file's meaning unclear; a person who wants less can copy the config folder by hand |
| 4 Dec 2026 | The format and its rules live in the core, the app owns what the settings mean | `AGENTS.md`: the core decides and is tested; the GUI shows and edits |

## Sources

- The code: `src/machines.rs` (the machine folders, `zip_files`, `unzip_folder`, the limits), `src/toollib.rs` (`ToolLibs`),
  `src/workspace.rs` (the remembered arrangements), `gui/src/prefs.rs` (`Settings`), `gui/src/toolmgr.rs` (the libraries on disk),
  `gui/src/machimport.rs` (the import window this one follows), `gui/src/app/session.rs` (`apply_prefs`, `sync_prefs`),
  `gui/src/app/files.rs` (the file dialogs), `src/persist.rs` (the atomic writes).
- The documents: `docs/devlog/README.md` (the devlog's rules), `docs/testing.md` (how to test), `docs/features.md` (the feature list).
- `AGENTS.md`: the working rules (core decides and is tested, no legacy readers, golden files need a reason).
