# Devlog: app setup backup

The sprint that gives the app **one file with the whole setup**: the settings, the tool libraries, the machines with their tool racks
and their own posts, and the remembered window arrangements. *File → Export app setup…* writes it, *File → Import app setup…* restores
it in one click, so a backup or a second computer is one click and one file instead of a copied config folder.

The format and its rules live in the core (`src/backup.rs`): the file is a zip, like a `.putiamachine`, so the machine folders and
their post files travel as they are on disk. Import replaces the components listed in the preview and leaves omitted components in place.
The window's placement and recent projects stay local. The open project retains its current tool assignments, tool data and machine copy.

**Status** · Phases 0–2 are implemented in [PR #79](https://github.com/JelmerV/putiacnc/pull/79).

[Spec](spec.md) · [prompts](prompts/README.md)

| Phase | What it does | PR | Gate |
|---|---|---|---|
| [0: the core module](phase-0-core.md) | Archive validation, staged replacement and recovery | [#79](https://github.com/JelmerV/putiacnc/pull/79) | Core tests and Clippy |
| [1: the app](phase-1-app.md) | File menu, Preferences, import preview and applying the restored setup | [#79](https://github.com/JelmerV/putiacnc/pull/79) | Workspace tests, Clippy, Linux and Windows CI |
| [2: the docs](phase-2-docs.md) | Feature list, changelog, devlog and recovery instructions | [#79](https://github.com/JelmerV/putiacnc/pull/79) | Documentation link test |

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 4 Dec 2026 | proposed | The file is a zip, like a `.putiamachine` | It holds machine folders and their post files; a zip keeps them as they are on disk |
| 4 Dec 2026 | proposed | The restore replaces the setup and keeps the old one aside | The goal is "the complete setup I am used to", not a merge |
| 4 Dec 2026 | proposed | The window's place and size and the recent projects are not restored | They belong to the other computer's screen and file system |
| 4 Dec 2026 | proposed | The export is all or nothing | A choice of what to include makes the file's meaning unclear |

## Where the code lives

| Path | What |
|---|---|
| `src/backup.rs` | The format: the bundle, the manifest, the zip, the shared validator, `collect`, the journalled `restore_and_load`, `recover` |
| `src/persist.rs` | `try_lock_file`: the restore lock |
| `src/machines.rs`, `src/toollib.rs` | `parse_folder` and `ToolLibs::parse_json`, so a bundle's machines and libraries are parsed without touching disk |
| `gui/src/backup.rs` | The export, the import window and its summary, applying the restore to the running app |
| `gui/src/app/actions.rs`, `gui/src/panels/menu.rs` | The two File menu rows (*Export app setup…*, *Import app setup…*) |
| `gui/src/app/mod.rs`, `gui/src/app/files.rs` | The `SetupExport` and `SetupImport` file dialogs |
| `gui/src/app/session.rs`, `gui/src/app/libraries.rs`, `gui/src/app/edit.rs`, `gui/src/machmgr.rs`, `gui/src/toolmgr.rs` | `apply_settings` and `current_settings`, `try_save_machines`, and the open project keeping its own tools and machine after an import |
| `gui/src/main.rs` | Rolls back an interrupted restore before the settings load |
| `gui/src/prefwin.rs` | The Backup section of the Preferences window |
| `gui/src/audit.rs` | The import window in the dialog audit's list |
| `gui/src/scenes.rs`, `docs/testing.md` | The scene hook `PUTIACNC_SHOW_SETUP_IMPORT=file` |
| `locales/template.json`, `locales/it.json` | The new texts and their Italian translations |
| `.github/workflows/ci.yml` | The backup regression tests on Windows |

## Recovering a setup

- A successful import reports a `setup-replaced-…` folder in the app's config directory. Its `previous/` directory holds the original
  on-disk files and the entire previous machine directory, where present. Its `unsaved/` directory holds the captured live preferences,
  tool libraries and workspaces for the parts replaced. It also holds a machine snapshot when the list had pending edits.
- If PutiaCNC exits during a restore, it rolls back the file changes before loading configuration on the next launch. The recovery
  message names the `setup-recovered-…` folder that holds captured values. If rollback cannot finish, keep the `.setup-restore` folder
  intact, close other instances, fix the filesystem error named in the dialog and restart. Startup waits for a successful rollback
  before loading configuration.
- To recover a component from a retained folder, close PutiaCNC and copy it back to the config directory. Use the copy in
  `unsaved/` for the value that was in the app at import time, or `previous/` for the files that were on disk. Restore a machine
  directory as a unit. The on-disk copy also preserves files outside the machine setup format.

## Limits

- A bundle must contain at least one setup component and can contain up to 64 files including the manifest. Limits are 4 MiB per
  file, 32 MiB uncompressed in total and 40 MiB for the archive. Files use portable names and implicit ZIP directories.
- Close other PutiaCNC instances that share the same config directory before restoring. The restore lock serializes restores and
  recovery. Ordinary autosaves or edits made by another process can still interfere. Recovery handles app interruption. The journal
  does not guarantee recovery from power loss or filesystem damage.
- Retained recovery folders have no automatic expiry. The project keeps its copies while open. Opening it again or explicitly switching
  libraries or machines uses the normal project synchronization workflow.
