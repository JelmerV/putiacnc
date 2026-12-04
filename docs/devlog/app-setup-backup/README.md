# Devlog: app setup backup

The sprint that gives the app **one file with the whole setup**: the settings, the tool libraries, the machines with their tool racks
and their own posts, and the remembered window arrangements. *File → Export app setup…* writes it, *File → Import app setup…* restores
it in one click, so a backup or a second computer is one click and one file instead of a copied config folder.

The format and its rules live in the core (`src/backup.rs`): the file is a zip, like a `.putiamachine`, so the machine folders and
their post files travel as they are on disk. A restore replaces the setup and keeps the replaced one aside (never deletes it). The
window's place and size and the recent projects are not restored: they belong to the other computer.

**Status: phases 0 and 1 landed (2026-12-04); phase 2 (the docs) is next.**

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| [0: the core module](phase-0-core.md) | `src/backup.rs`: the bundle, the zip, the manifest, `collect`, `restore`, and the tests for every rule | | `cargo test -p putiacnc-core` green; only new tests; clippy green | landed |
| [1: the app](phase-1-app.md) | The File menu rows, the Preferences section, the import window, applying the restore, the i18n texts, the audit | | `cargo test --workspace` and clippy green; the audit draws the new window; a screenshot; no golden changed | landed |
| [2: the docs](phase-2-docs.md) | The phase logs, `docs/features.md`, this README and the devlog table | | `cargo test --test docs_links` green | open |

Next: phase 2 (the docs).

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
| `src/backup.rs` | The format: the bundle, the manifest, the zip, `collect`, `restore` |
| `gui/src/backup.rs` | The File menu rows, the Preferences section, the import window, applying the restore |
| `gui/src/app/actions.rs` | The two File menu rows (*Export app setup…*, *Import app setup…*) |
| `gui/src/prefwin.rs` | The Backup section of the Preferences window |
| `gui/src/audit.rs` | The import window in the dialog audit's list |

## Open problems carried forward

- None yet.
