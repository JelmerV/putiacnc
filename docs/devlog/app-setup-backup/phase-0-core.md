# Phase 0: the format and the core module

The file format and the rules that keep it safe, in the core, with a test for every rule. Nothing in the app changes yet.

[Index](README.md) · [spec](spec.md) · next: [phase 1](phase-1-app.md)

## What to build

New file `src/backup.rs` in `putiacnc-core`, added to `src/lib.rs` (`pub mod backup;`). It holds the format and nothing else: the
GUI owns what the settings mean.

### The pieces

- **The constants**: `APP` (`"putiacnc-setup"`), `EXTENSION` (`"putiabackup"`), `MANIFEST` (`"manifest.json"`), `SETTINGS`
  (`"settings.json"`), `TOOL_LIBS` (`"tool-libraries.json"`), `WORKSPACES` (`"workspaces.json"`), `MACHINES` (`"machines"`).
- **`Manifest`**: `app`, `v`, `created`, `app_version`, with `serde`. `to_json` and `from_json`.
- **`Bundle`**: `files: BTreeMap<String, String>` (the path inside the file → the text). `new`, `put`, `get`, `has`, `to_zip`,
  `from_zip`, `manifest`.
- **`collect(config: &Path) -> Bundle`**: reads the parts of the config folder that exist:
  - `settings.json`, `tool-libraries.json`, `workspaces.json` (each only when the file is there);
  - `machines/index.json` and, for every folder under `machines/` that is not `.deleted`, its `machine.json` and its post files
    (`post.toml`, `post.rhai`).
  It leaves out the recovery copies, the crash reports and everything else. It never reads outside `config`. A file that is not
  UTF-8 text is left out (not an error: the export must not fail over one odd file).
- **`restore(bundle: &Bundle, config: &Path) -> Result<Restore, String>`**: writes the bundle's files into `config`:
  - `settings.json`, `tool-libraries.json`, `workspaces.json` are written over the current ones; the current file is first moved to
    `settings.json.replaced` (with `-2`, `-3`, … when the name is taken);
  - the current `machines/` folder is moved to `machines-replaced-<seconds>/` (a sibling, with a number when the name is taken);
  - the bundle's `machines/` files are written into a fresh `machines/` folder.
  Nothing is deleted. `Restore` says what was written and what was kept aside.
- **`from_zip(bytes) -> Result<Bundle, String>`**: reads a zip and checks it:
  - at most 64 entries and 4 MB per entry;
  - every path is one of ours (see the rules below); anything else refuses the **whole file**;
  - every entry is UTF-8 text;
  - a path outside the config folder (`..`, an absolute path, a drive letter, a backslash), a symlink or a directory entry that is not
    ours refuses the whole file.
  The checks of the machine files (`machines::unzip_folder`) are the model: read everything, refuse everything, write nothing.

### The path rules

| Path | Rule |
|---|---|
| `manifest.json`, `settings.json`, `tool-libraries.json`, `workspaces.json` | exactly those names, at the top level |
| `machines/index.json` | exactly that |
| `machines/<folder>/machine.json` | `<folder>` is letters, digits, `.`, `-` and `_` (others become `_`, as `machines::folder_name` does); the file is `machine.json` |
| `machines/<folder>/post.toml`, `machines/<folder>/post.rhai` | the same folder; the file is one of the two post files (`machines::POST_FILES`) |

Anything else is refused. The names are checked with the same rules the machine folders use, so a folder the app could not have made is
not read.

### The manifest's rules

- No `manifest.json`: the file is not a setup backup ("This is not a PutiaCNC setup backup.").
- Another `app`: the same sentence.
- A higher `v`: the file is from a newer version ("This setup backup is from a newer version of PutiaCNC.").

### The tests (in `src/backup.rs`)

1. A bundle survives a zip round trip, byte for byte (the same bundle gives the same bytes: the zip has a fixed date).
2. A zip with a path outside the config folder is refused: `../evil`, `/etc/passwd`, `a\..\b`, `C:/evil`, a symlink, an unknown name
   (`notes.txt`, `machines/x/other.toml`), and a file over the size limit and more entries than the limit. Nothing is imported.
3. A file that is not a zip, and one without a manifest, are refused.
4. `collect` reads the parts of a config folder (settings, libraries, workspaces, the machine folders with their posts) and leaves out
   the recovery copies, the crash reports and `machines/.deleted`.
5. `restore` writes the parts into a config folder, keeps the replaced ones aside (`settings.json.replaced`, `machines-replaced-…`),
   and never deletes anything: the old machine folders are still there, moved aside.
6. A restore into a folder that has no setup yet works (nothing is kept aside).

## The gate

- `cargo test -p putiacnc-core` is green, and only new tests were added (no other file changes but `src/lib.rs`).
- `cargo clippy --workspace --all-targets -- -D warnings` is green (the core denies `unwrap_used` and `expect_used` outside tests).
- No golden file changed.

## Traps for the next phase

- The core has no GUI: the bundle is text in, text out. The GUI's `Settings` and `ToolLibs` are read and written by the app, not by the
  core: `collect` copies the files as they are, and the app applies what it reads back.
- The atomic writes are `persist::write_atomic`; the restore writes several files, so each is written atomically on its own. A restore
  that fails halfway leaves the files it wrote and the ones it kept aside: say so in the message (`Restore`).
- `machines::POST_FILES` and `machines::MANIFEST` are the names of the post files; do not write them again.
- `zip_files` in `src/machines.rs` is `pub`: the same zip writer can be used, but the backup needs its own reader with its own rules
  (a machine file holds one machine; a setup holds many).

## What was built

Landed as commit `005f149` on `feat/app-setup-backup`, squashed into `main` with [PR #79](https://github.com/JelmerV/putiacnc/pull/79)
(`0cf87c4`). This section describes the module as it was at `005f149`. The stabilization below changed it before the merge.

### What moved where

- New core module `src/backup.rs`, added to `src/lib.rs` (`pub mod backup;`). No other file changed.
- It holds the constants (`APP`, `V` = 1, `EXTENSION`, `MANIFEST`, `SETTINGS`, `TOOL_LIBS`, `WORKSPACES`, `MACHINES`, `INDEX`), the
  `Manifest` (`now`, `to_json`, `parse`), the `Bundle` (`new`, `put`, `get`, `has`, `manifest`, `to_zip`, `from_zip`), the path
  check `setup_path`, `collect(config) -> Bundle` and `restore(bundle, config) -> Result<Restore, String>`.

### Decisions

- **A zip, like a `.putiamachine`.** Machine folders and their post files travel as they are on disk. `to_zip` deflates every entry
  with a fixed date, so the same bundle always gives the same bytes. It has its own writer and reader and does not reuse
  `machines::zip_files`, because a setup holds many machines and has its own rules.
- **Every path goes through `setup_path`**, both when a zip is read (`from_zip`) and again in `restore` before anything is written.
  It accepts only the four top-level files, `machines/index.json` and `machines/<folder>/{machine.json,post.toml,post.rhai}`. Folder
  names may contain only letters, digits, `.`, `-` and `_`. Anything else refuses the whole file. Symlinks are refused too.
- **Limits:** at most 64 entries (`MAX_ENTRIES`) and 4 MB per entry (`MAX_FILE`). The read is capped at the limit plus one byte, so
  a size in the header that lies does not get past it.
- **Text only.** An entry that is not UTF-8 refuses the file on import. On export, `collect` leaves out a part that is not UTF-8,
  so one odd file cannot make the export fail.
- **No partial import.** The manifest decides whether the file is ours. A missing manifest, another `app` or a higher `v` refuses
  it with the core's sentence.
- **A restore replaces the setup and keeps the replaced one aside.** It never deletes anything. Each replaced file is renamed to
  `<name>.replaced` (or `-2`, `-3`, … when that name is taken), and the whole `machines/` folder is moved to
  `machines-replaced-<seconds>`. Each new file is written with `persist::write_atomic`. `Restore` lists what was written and what
  was kept aside.
- **Out of the file:** `collect` reads only the setup parts and skips `machines/.deleted`, the recovery copies and the crash
  reports. Keeping the window's place and size and the recent projects out of a restore was left to the app (phase 1). The core
  only moves text.

### Tests added

There are ten unit tests in `src/backup.rs`:

1. `a_bundle_survives_a_zip_round_trip`: the same bundle gives the same bytes.
2. `a_path_outside_the_config_folder_is_refused`: `../`, absolute and drive-letter paths, backslashes.
3. `an_unknown_name_is_refused`.
4. `a_file_that_is_not_a_setup_backup_is_refused`: not a zip, or no manifest.
5. `too_many_entries_are_refused`.
6. `collect_reads_the_setup_and_leaves_the_rest_out`: recovery copies, crash reports and `machines/.deleted` are left out.
7. `a_restore_writes_the_parts_and_keeps_the_old_ones_aside`.
8. `a_restore_into_an_empty_folder_works`.
9. `a_bundle_that_is_not_ours_is_refused_before_anything_is_written`.
10. `the_manifest_says_what_the_file_is`.

### The gate and what was run

The gate was `cargo test -p putiacnc-core` and `cargo clippy --workspace --all-targets -- -D warnings`, both green, with no golden
file changed. The commit records no other commands. The merged result of PR #79 passed CI: Linux unit tests, Linux integration
tests, and the Windows build and smoke run.

### Open problems

None beyond what the code shows. A restore that failed halfway left the files it had already written, with the replaced ones kept
aside, and had no rollback. The stabilization below replaced it with a journalled restore.

### Traps for the next phase

- The core only moves text. The GUI owns what the settings mean. It must parse `settings.json` itself and keep this computer's
  window and recent projects.
- Each file is written atomically on its own, but the restore as a whole is not atomic.
- Reuse the machine names `machines::MACHINE_JSON` and `machines::POST_FILES`; do not spell them out again.

## PR #79 stabilization

A shared validator now checks export and import for the same entry, path and size limits and parses each included core component.
The transaction stages all files and takes a recovery snapshot before it changes the active configuration. It retains a restore plan
until the installed files have been read back and loaded. The tests cover malformed components, ZIP collisions, size limits,
filesystem errors, rollback and restart recovery. See [recovery and limits](README.md#recovering-a-setup) for the retained folders.
