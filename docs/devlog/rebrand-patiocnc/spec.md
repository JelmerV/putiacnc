# Rebranding to PatioCNC — Design Specification

3 Dec 2026 · proposed against `app-architecture` (`fd73fbe`) · **re-audited and decisions locked in phase 0, 10 Dec 2026, against
`main` @ `a3e2835`** · sprint folder `docs/devlog/rebrand-patiocnc/`

> **Phase 0 changed this spec.** All pre-start decisions are now locked ([Pre-start decisions](#pre-start-decisions), D1–D7).
> D2 is *not* the recommended strict cutover: legacy PutiaCNC files and names are **imported by a single-step migration at the
> persistence boundary**, and the old config folder is **imported automatically** on first start. A new **phase 7** applies the
> brand palette and bundled fonts to the app. The brand assets (logos, palette, type) are in [`assets/brand/`](../../../assets/brand/README.md).
> The inventory below was refreshed at `a3e2835`; surfaces added since `fd73fbe` (Flatpak, MSI, setup backup, CI scripts) are
> marked *(new at a3e2835)*.

## Summary

This sprint rebrands the `JelmerV/putiacnc` fork from **PutiaCNC** to **PatioCNC** across crates, binaries, desktop
integration, on-disk configuration and file formats, G-code comments, UI copy, translations, packaging, CI/CD, visual assets,
documentation, and the GitHub repository.

The fork has already diverged substantially from upstream `tonyrh/putiacnc` (machine-bound `post.toml` packages, tool racks,
`.putiamachine` bundles, independent motion cross-checking, atomic persistence, a split GUI architecture, and dropped parity
and backwards-compatibility goals). Rebranding gives the project its own clear identity, eliminates side-by-side install
collisions with upstream PutiaCNC (binary name, config directory, MIME types, file extensions, window title), prevents
misrouted bug reports, and lands while the repository still has zero published release tags and GitHub Pages disabled.

**First end-to-end target:**
1. Build and run `patiocnc` and `patio-gcode` from a clean workspace with `cargo test --workspace` and
   `cargo clippy --workspace --all-targets -- -D warnings` both green.
2. Launch `patiocnc` on Linux (under Xvfb via `scripts/shot.sh`): window title, About dialog, Setup assistant, and icon show
   **PatioCNC** while About still credits upstream PutiaCNC (`github.com/tonyrh/putiacnc`) and GPL-3.0-or-later.
3. Save a `.patio` project, export a `.patiomachine`, and export G-code via both the GUI and `patio-gcode`: files write
   under `~/.config/patiocnc` (or `PATIOCNC_CONFIG_DIR`), G-code headers read `(PatioCNC - <post>)`, and the TX-35 output
   still passes `tests/tx35.rs` against the untouched VCarve references.
4. Validate Linux desktop/AppStream files (`desktop-file-validate`, `appstreamcli validate --no-net`), verify all relative
   doc links (`tests/docs_links.rs`), and pass the leftover-`putia` audit check.

**Sequencing with other sprints:** This sprint is independent of [`three-step-workflow`](../three-step-workflow/README.md).
It can land either **before** `three-step-workflow` (cleanest if done right after `app-architecture` merges to `main`, so new
`three-step-workflow` code starts with `patiocnc_core` and `PATIOCNC_*`) or **after** `three-step-workflow` (before the first
public release tag). Do **not** run the two sprints concurrently on parallel branches: renaming `putiacnc_core` across every
GUI file would conflict with every phase of `three-step-workflow`.

**How to use this spec.** "Phases in detail" is each phase session's executable work list: exact files, edits, tests, gate,
and traps. Phases land in order (`0` → `6`), each only when its gate passes ([AGENTS.md](../../../AGENTS.md)).

## Background

Audited against `app-architecture` at commit `fd73fbe` (package version `0.8.0`, zero git release tags).

Today the fork already uses its own desktop app ID (`io.github.jelmerv.putiacnc` in
[`gui/src/main.rs`](../../../gui/src/main.rs)) so Wayland launchers distinguish it from upstream, yet every other user-visible
and filesystem boundary still shares the upstream name:

| Collision / coupling surface | Current value (`fd73fbe`) | Where defined | Problem if left unchanged |
|---|---|---|---|
| Config / library directory | `~/.config/putiacnc`, `~/Library/Application Support/PutiaCNC`, `%APPDATA%\PutiaCNC` | [`src/machines/store.rs`](../../../src/machines/store.rs) (`config_dir`) | Overwrites or clashes with upstream PutiaCNC's `settings.json`, `tool-libraries.json`, and machine folders |
| Executables | `putiacnc`, `putia-gcode`, `putia-i18n` | [`Cargo.toml`](../../../Cargo.toml), [`gui/Cargo.toml`](../../../gui/Cargo.toml) | `~/.local/bin/putiacnc` and PATH entries overwrite upstream |
| Window title & UI copy | `PutiaCNC`, `About PutiaCNC`, `Welcome to PutiaCNC` | [`gui/src/main.rs`](../../../gui/src/main.rs), [`gui/src/csd.rs`](../../../gui/src/csd.rs), [`gui/src/about.rs`](../../../gui/src/about.rs), [`gui/src/setup.rs`](../../../gui/src/setup.rs), [`gui/src/tour.rs`](../../../gui/src/tour.rs) | Users and screenshots cannot tell fork from upstream |
| File extensions & MIME/UTI | `.putia`, `.putiacnc`, `.putiamachine`, `.putia-recovery`, `application/x-putiacnc-project` | [`gui/src/app/files.rs`](../../../gui/src/app/files.rs), [`src/machines/store.rs`](../../../src/machines/store.rs), [`gui/src/recovery.rs`](../../../gui/src/recovery.rs), `packaging/putiacnc-project.xml` (now [`patiocnc-project.xml`](../../../packaging/patiocnc-project.xml)), [`packaging/build-dmg.sh`](../../../packaging/build-dmg.sh) | OS file associations hijack upstream project files (or vice versa) |
| JSON format tags | `"app": "putia-cnc"`, `"putia-cnc-tools"`, `"putia-cnc-toollibs"`, `"putia-recovery-v1"` | [`src/lib.rs`](../../../src/lib.rs), [`src/toollib.rs`](../../../src/toollib.rs), [`gui/src/recovery.rs`](../../../gui/src/recovery.rs) | Fork-specific fields and incompatible pre-0.8 rules share upstream's format tag |
| G-code headers & summary | `(PutiaCNC - <post>)`, `(Summary, written by PutiaCNC)` | [`src/toolpath/mod.rs`](../../../src/toolpath/mod.rs), [`src/summary.rs`](../../../src/summary.rs) | Exported `.nc` files claim to be written by PutiaCNC |
| Packaging & release artifacts | `putiacnc-<v>-x86_64.AppImage`, `PutiaCNC-<v>-macos.dmg`, `PutiaCNC-<v>-windows-x86_64.zip`, `PutiaCNC.app`, `PutiaCNC.exe` | [`packaging/build-appimage.sh`](../../../packaging/build-appimage.sh), [`packaging/build-dmg.sh`](../../../packaging/build-dmg.sh), [`.github/workflows/release.yml`](../../../.github/workflows/release.yml), [`gui/build.rs`](../../../gui/build.rs) | Downloaded installers and auto-updater (`zsync` / GitHub Releases) carry the upstream name |
| GitHub repo & updater URL | `JelmerV/putiacnc` | [`gui/src/update.rs`](../../../gui/src/update.rs), [`gui/src/about.rs`](../../../gui/src/about.rs), [`packaging/build-appimage.sh`](../../../packaging/build-appimage.sh), `packaging/io.github.jelmerv.putiacnc.metainfo.xml` (now [`io.github.jelmerv.patiocnc.metainfo.xml`](../../../packaging/io.github.jelmerv.patiocnc.metainfo.xml)) | Hardcoded repo slug breaks auto-update and zsync if renamed without code updates |
| Crates & env vars | `putiacnc-core`, `putiacnc-gui`, `PUTIACNC_*`, `PUTIA_*` | [`Cargo.toml`](../../../Cargo.toml), [`gui/Cargo.toml`](../../../gui/Cargo.toml), [`gui/src/scenes.rs`](../../../gui/src/scenes.rs), [`src/toolpath/cache.rs`](../../../src/toolpath/cache.rs), [`scripts/shot.sh`](../../../scripts/shot.sh), [`scripts/shot-sweep.py`](../../../scripts/shot-sweep.py) | Internal naming drift between code, CLI, env vars, and docs |

### Baseline occurrence count (re-counted in phase 0 at `a3e2835`, case-insensitive, excluding `Cargo.lock` and `target/`)

`rg -il putia <dir> | wc -l` and `rg -io putia <dir> | wc -l`, hidden files included:

| Directory | Files with `putia` | Occurrences | Change since `fd73fbe` |
|---|---:|---:|---|
| `<root>` | 8 | 113 | |
| `src/` | 33 | 150 | `backup.rs` (setup backup), split `machines/`, `shapes/` |
| `gui/` | 117 | 1,519 | more split modules (`app/`, `panels/`, `canvas/`), `backup.rs` |
| `tests/` | 662 | 1,897 | more golden files, `arch_persistence.rs`, `test_registration.rs` |
| `packaging/` | 10 | 125 | Flatpak manifest, WiX installer and `build-msi.sh` |
| `.github/` | 15 | 89 | `ci.yml`, `flatpak.yml`, `extended-fuzz.yml`, `.github/ci/*` scripts |
| `scripts/` | 3 | 85 | `agent-setup.sh` |
| `libraries/` | 10 | 13 | |
| `locales/` | 2 | 78 | |
| `examples/` | 22 | 143 | |
| `docs/` | 128 | 1,225 | mostly historical `docs/devlog/` (left as is) |
| **Filenames** | **17** | — | + `packaging/io.github.jelmerv.putiacnc.yml`, `packaging/windows/putiacnc.wxs` |

Identifier frequencies outside `docs/devlog/` and `tests/data/tx35/`: `putiacnc_core` 1,875; `"putia-cnc"` 46; `.putiamachine` 42;
`.putiacnc` 40; `.putia` 36; `.putiabackup` 7; `"putia-cnc-tools"` 13; `"putia-cnc-toollibs"` 7; `.putia-recovery` 5; about
110 distinct `PUTIACNC_*` variables (most in `gui/src/scenes.rs`); `PUTIA_SAMPLES`/`PUTIA_DUMP`/`PUTIA_STL`.

The original count at `fd73fbe`, kept for history:

| Directory | Files with `putia` | Occurrences | Primary nature of occurrences |
|---|---:|---:|---|
| `<root>` | 9 | 102 | `Cargo.toml`, `README.md`, `AGENTS.md`, `ARCHITECTURE.md`, `CHANGELOG.md`, `TODO.md`, `about.hbs`, `THIRD-PARTY-LICENSES.txt`, `.gitignore` |
| `src/` | 27 | 130 | Binaries (`putia-gcode`, `putia-i18n`), `config_dir`, format tags, G-code/summary headers, error messages, comments |
| `gui/` | 101 | 1,129 | Mostly `putiacnc_core` imports; 36 files have non-import references (`scenes.rs` 207 lines, `about.rs`, `files.rs`, `update.rs`, `recovery.rs`, `walkthrough.rs`, `main.rs`, etc.) |
| `tests/` | 613 | 1,483 | ~600 golden `.nc` files (line 1 header), project JSON fixtures (`"app"`), 12 Rust integration test files |
| `packaging/` | 6 | 83 | Desktop file, AppStream metainfo, MIME XML, AppImage/DMG/install scripts |
| `.github/` | 5 | 42 | `release.yml`, `screenshots.yml`, 3 issue templates |
| `scripts/` | 2 | 68 | `shot.sh`, `shot-sweep.py` (`PUTIACNC_*`, binary path, `.putiamachine`) |
| `libraries/` | 10 | 13 | 9 bit library JSONs + `gen_bit_libraries.py` (`"app": "putia-cnc-tools"`) |
| `locales/` | 2 | 65 | `template.json` and `it.json` (regenerated by `patio-i18n`) |
| `examples/` | 20 | 87 | Rust examples (`use putiacnc_core`), TX-35 README, `oval-sign.project.json` |
| `docs/` | 50 | 483 | User docs (`features.md`, `testing.md`, `translating.md`, `posts/authoring.md`), `docs/site/` HTML/projects, historical `docs/devlog/` |
| **Filenames** | **15** | — | 10 files in `assets/`, 3 files in `packaging/`, 2 files in `src/bin/` |

## Goals and non-goals

### Goals

1. **Zero side-by-side collision with upstream PutiaCNC.** Binary names, desktop app ID, config directory, MIME type, macOS
   bundle ID / UTI, Windows exe metadata, and default file extensions are all PatioCNC-specific.
2. **Complete, consistent naming across workspace and tooling.** Crates, binaries, `PATIOCNC_*` environment variables, UI
   strings, G-code comments, setup sheet, crash reports, locales, packaging scripts, CI workflows, and user documentation all
   use PatioCNC consistently.
3. **GPL-3.0-or-later and upstream attribution preserved.** [`LICENSE`](../../../LICENSE) is unchanged; the About dialog,
   `README.md`, and AppStream metainfo continue to credit upstream PutiaCNC by tonyrh (`github.com/tonyrh/putiacnc`) and
   GPL-3.0-or-later, verified by unit test in [`gui/src/about.rs`](../../../gui/src/about.rs).
4. **Auditable, zero-behaviour-change golden transition.** Phases 1 and 2 change zero `.nc` golden files; Phase 3 changes
   *only* the comment header line in golden `.nc` files, verified by diff inspection and `tests/tx35.rs` against the untouched
   VCarve fixtures in `tests/data/tx35/`.
5. **All architectural invariants remain green.** `tests/independence.rs`, `tests/persist_lint.rs`, `tests/i18n.rs`,
   `tests/docs_links.rs`, `gui/src/app_lint.rs`, and `gui/src/scenes.rs::scenes_matches_testing_docs` all pass at every phase
   gate.
6. **Clean leftover audit.** After Phase 6, a repository grep for `putia` (case-insensitive) finds matches *only* in the
   explicit allowlist: upstream attribution lines, `tests/data/tx35/` fixtures, historical `docs/devlog/` entries,
   `CHANGELOG.md` entries for versions ≤ 0.8.0, and the **legacy-name compat rules** of D2/D5 (the one table of old names in
   the persistence compat stage, its tests and fixtures under `tests/fixtures/putiacnc/`, and its `docs/legacy.md` rows).
7. **PutiaCNC users keep their work (D2, D5).** Every file PutiaCNC wrote opens in PatioCNC, translated in one step at load
   into the current format; PatioCNC only ever writes the current format; the old config folder is imported once, on first
   start, and never changed.
8. **The app looks like PatioCNC (D6, D7).** The brand palette and bundled Inter / IBM Plex Mono fonts by default, with
   Preferences choices that bring back the desktop accent and fonts.

### Non-goals

- **No new pre-0.8.0 readers.** The legacy-name import of D2/D5 translates *names* (format tags, extensions, the folder); it does
  not bring back readers of pre-0.8.0 *shapes* that `AGENTS.md` refuses (an old `machines.json`, old machine posts). Those keep
  their current refusal and notes after the name is translated. Settings that the current loader ignores stay ignored.
- **No dual writing.** Nothing ever writes a `putia` name or format tag, and the old config folder and old files are never
  changed (not even renamed or marked).
- **No edits to `tests/data/tx35/`.** Those VCarve reference files are immutable inputs ([AGENTS.md](../../../AGENTS.md)).
- **No rewriting historical devlogs or old changelog sections.** Entries in `docs/devlog/` (other than updating
  [`docs/devlog/README.md`](../README.md)) and `CHANGELOG.md` sections prior to the rebrand record history as it happened.
- **No feature changes, refactors, or G-code geometry changes.** Motion, toolpaths, simulation, and UI layout stay identical
  aside from branding text and artwork.
- **No crates.io publishing or Flatpak/Homebrew submission** in this sprint (separate follow-up work once `v0.9.0` or `v1.0.0`
  ships).

## Pre-start decisions

**Locked by the maintainer in phase 0 (10 Dec 2026).** The table below is the proposal as written on 3 Dec; the locked answers
follow it and win where they differ.

| # | Question | Recommended default | Alternative & exact delta |
|---|---|---|---|
| **D1** | **Final brand name** | **PatioCNC** (`patiocnc`, `patio-gcode`, `patio-i18n`, `.patio`, `.patiomachine`) | Any other name works identically — substitute the three tokens (`DisplayName`, `slug`, `short`) across the Identity Map before Phase 1. |
| **D2** | **Upstream `.putia` / `"putia-cnc"` files** | **Strict cutover** (matches `AGENTS.md` "no legacy readers"): write and read `"patio-cnc"` / `.patio` / `"patio-cnc-tools"` / `"patio-cnc-toollibs"`. Refusing `"putia-cnc"` returns a clear message naming it (`"This is a PutiaCNC project file, not a PatioCNC project file."`). | **Read-only import of upstream files:** allow `load_project` to accept `f.app == "patio-cnc" \|\| f.app == "putia-cnc"` (and save as `"patio-cnc"`), accept `"putia-cnc-tools"` in `ToolLibs::import_library`, and include `"putia"` in `PROJECT_EXTENSIONS` for File → Open only. Only 3 call sites differ (`src/lib.rs:69`, `src/toollib.rs:267`, `gui/src/app/files.rs:6`). |
| **D3** | **Scope of internal rename** | **Full rename** (crates, binaries, `PATIOCNC_*` env vars, file formats, UI, packaging, repo). | **User-facing only:** skip Phase 1 crate renames and Phase 2 `PUTIACNC_*` env-var renames; rename only binaries, `APP_ID`, `config_dir`, UI copy, packaging, assets, and repo. Not recommended because `putiacnc_core` and `PUTIACNC_CONFIG_DIR` leak into user docs and CLI help. |

### Locked decisions (phase 0, 10 Dec 2026)

| # | Decision | Locked answer | Consequence for the phases |
|---|---|---|---|
| **D1** | Name | **PatioCNC** (`patiocnc`, `patio-gcode`, `patio-i18n`, `.patio`, `.patiomachine`, `.patiobackup`) | As the identity map. |
| **D2** | Upstream / legacy files | **Import, by a direct single-step translation to the current format at load; save only ever writes the current format.** Not the strict cutover. | Phase 2 adds the compat rules (below); `AGENTS.md` "No legacy readers" gets one named exception in the same commit. |
| **D3** | Scope | **Full rename** (crates, binaries, `PATIOCNC_*`, formats, UI, packaging, repo) | As written. No aliases for old binaries or env vars. |
| **D4** | Palette | **The brand guidelines sheet** (Deep Machine Green `#163F35`, Petrol `#1F5A4E`, Jade `#58B79B`, Warm Light `#F4F2EC`, Slate `#6E7875`); the overview sheet's palette is not used | Phase 5 and 7; recorded in [`assets/brand/README.md`](../../../assets/brand/README.md). |
| **D5** | The old config folder | **Silent automatic import on first start**: when the PatioCNC folder does not exist and the PutiaCNC one does, read it, translate it, write the new folder, show a one-time banner naming the source. The old folder is never changed. | Phase 2 (core function + GUI start-up hook + banner). |
| **D6** | App colours | **Brand palette by default**; Preferences → Appearance gets *Accent colour: PatioCNC / Desktop* (Desktop = today's behaviour) | Phase 7. |
| **D7** | App fonts | **Bundle Inter (UI) and IBM Plex Mono (G-code, numbers), used by default**; Preferences → *Use desktop fonts* restores today's `fc-match` path; egui's fonts stay as glyph fallback | Phase 7. |
| **D8** | Timing | **Phases 1–4 run right after phase 0**, back to back, one PR each, before rust-modernization R2.1a continues; phases 5–7 may interleave with other work | Phase ledger updated. |

#### D2 in detail: what "import" means

One rule set, in the persistence compat stage (today `src/lib.rs` `load_project` and the per-family loaders; when R2.4 slice 8.2
lands, `src/persistence/compat.rs`). Each rule is tagged `// compat(L-PUTIA-xx)` and gets a row in `docs/legacy.md` (created by
phase 2 if R2.4 has not created it yet). The translation happens **once, at decode, before identify**: an old tag or extension
becomes the current one, then the current loader (with its migrations, normalize and repair) runs unchanged. Nothing after the
loader ever sees an old name.

| id | Family | Old | Read as | On save / export |
|---|---|---|---|---|
| L-PUTIA-01 | Project | `"app": "putia-cnc"`; extensions `.putia`, `.putiacnc` (File → Open, drag and drop, recent files, CLI argument) | `"patio-cnc"` | written as `"patio-cnc"`. **Save of a project opened from a `.putia`/`.putiacnc` file does not overwrite it**: it acts as *Save As* with `<stem>.patio` suggested in the same folder, and the window title shows the project as not yet saved in the new format (decided here; the maintainer may revisit). |
| L-PUTIA-02 | Recovery snapshot | `"putia-recovery-v1"`, `*.putia-recovery` | `"patio-recovery-v1"` | `*.patio-recovery` |
| L-PUTIA-03 | Tool library export | `"putia-cnc-tools"` | `"patio-cnc-tools"` | `"patio-cnc-tools"` |
| L-PUTIA-04 | Tool library store | `"putia-cnc-toollibs"` | `"patio-cnc-toollibs"` | `"patio-cnc-toollibs"` (the store is rewritten in the new folder only) |
| L-PUTIA-05 | Machine bundle | `*.putiamachine` (Machines → Import, drag and drop, `@…` in `shot.sh`) | same zip contents | `*.patiomachine` |
| L-PUTIA-06 | Setup backup | `"app": "putiacnc-setup"`, `*.putiabackup` | `"patiocnc-setup"` | `*.patiobackup` |
| L-PUTIA-07 | Config folder | `~/.config/putiacnc`, `~/Library/Application Support/PutiaCNC`, `%APPDATA%\PutiaCNC` (and `$XDG_CONFIG_HOME/putiacnc`) | imported once into the PatioCNC folder (D5) | the PatioCNC folder only |

Not translated (no alias, refused as today or simply unknown): `PUTIACNC_*` / `PUTIA_*` environment variables, the old binary
names, the old desktop id and UTI. PatioCNC defines only its own MIME type; its `.desktop` file also *lists*
`application/x-putiacnc-project`, so where PutiaCNC is installed PatioCNC appears under *Open with* for `.putia` files
without taking the default (phase 4; macOS lists `putia`/`putiacnc` as a Viewer document type), and every pre-0.8.0 shape `AGENTS.md` refuses.

#### D5 in detail: the config folder import

- **When:** at start-up, before settings are read, only if the PatioCNC config folder does not exist *and* the platform's
  PutiaCNC folder does, and `PATIOCNC_CONFIG_DIR` is unset (tests, `shot.sh` and CI never import). Runs once: afterwards the new
  folder exists.
- **What:** `settings.json`, `tool-libraries.json` (L-PUTIA-04), `workspaces.json`, the `machines/` folders with their posts, and
  `recovery/*.putia-recovery` (L-PUTIA-02). Paths inside the settings (recent files, workspace keys) are kept as they are: they
  point at the user's `.putia` files, which open through L-PUTIA-01. Anything else in the folder is not copied.
- **How:** reuse the setup backup's *staged, journalled restore* (`src/backup.rs`): build a `Bundle` from the old folder in
  memory, run each file through the same compat rules and the same validation an imported `.patiobackup` gets, stage it, then
  commit it as the new folder. A file that fails validation is left out and named in the banner; the import never fails the
  start-up, and an unreadable old folder means a normal first start (with the Setup assistant).
- **Upstream data:** the PutiaCNC folder may belong to *upstream* PutiaCNC (which shares its name) and hold data older than
  0.8.0. It goes through the same rules: what the current loaders refuse (an old `machines.json`, a machine without a valid
  post) is left out and noted, exactly as `Store::load` notes it today.
- **Banner (once):** "Imported your setup from PutiaCNC (`<old folder>`). The PutiaCNC folder was not changed." plus the list of
  anything left out. Translated through `tr()`.
- **Setup assistant:** not shown after a successful import (the setup exists); shown as today when nothing was imported.
- **Core/GUI split:** the decision and the translation live in core (`machines::store` beside `config_dir`, e.g.
  `legacy_config_dir()` and `import_legacy_config(old, new) -> Result<ImportReport, _>`) with unit tests on temp folders; the
  GUI only calls it before loading settings and shows the report.

## Identity and naming map

Single source of truth for every identifier changed by this sprint.

| Surface | Before (`fd73fbe`) | After (PatioCNC) |
|---|---|---|
| Display name | `PutiaCNC` | `PatioCNC` |
| Repository slug | `JelmerV/putiacnc` | `JelmerV/patiocnc` |
| Upstream attribution (unchanged) | `PutiaCNC by tonyrh (github.com/tonyrh/putiacnc)` | `PutiaCNC by tonyrh (github.com/tonyrh/putiacnc)` |
| Core crate / Rust lib | `putiacnc-core` / `putiacnc_core` | `patiocnc-core` / `patiocnc_core` |
| GUI crate | `putiacnc-gui` | `patiocnc-gui` |
| GUI binary | `putiacnc` (Windows release: `PutiaCNC.exe`) | `patiocnc` (Windows release: `PatioCNC.exe`) |
| CLI binaries | `putia-gcode`, `putia-i18n` | `patio-gcode`, `patio-i18n` |
| Desktop / bundle App ID | `io.github.jelmerv.putiacnc` | `io.github.jelmerv.patiocnc` |
| Desktop & metainfo files | `packaging/io.github.jelmerv.putiacnc.{desktop,metainfo.xml}` | `packaging/io.github.jelmerv.patiocnc.{desktop,metainfo.xml}` |
| Linux MIME file & type | `packaging/putiacnc-project.xml`, `application/x-putiacnc-project` | `packaging/patiocnc-project.xml`, `application/x-patiocnc-project` |
| macOS app & UTI | `PutiaCNC.app`, `io.github.jelmerv.putiacnc.project` | `PatioCNC.app`, `io.github.jelmerv.patiocnc.project` |
| Config directory (Linux) | `$XDG_CONFIG_HOME/putiacnc` / `~/.config/putiacnc` | `$XDG_CONFIG_HOME/patiocnc` / `~/.config/patiocnc` |
| Config directory (macOS) | `~/Library/Application Support/PutiaCNC` | `~/Library/Application Support/PatioCNC` |
| Config directory (Windows) | `%APPDATA%\PutiaCNC` | `%APPDATA%\PatioCNC` |
| Project extension & `"app"` | `.putia` (accepts `.putiacnc`, `.json`), `"putia-cnc"` | `.patio` (accepts `.patiocnc`, `.json`), `"patio-cnc"` |
| Machine bundle extension | `.putiamachine` | `.patiomachine` |
| Tool library `"app"` tags | `"putia-cnc-tools"`, `"putia-cnc-toollibs"` | `"patio-cnc-tools"`, `"patio-cnc-toollibs"` |
| Recovery format & extension | `"putia-recovery-v1"`, `.putia-recovery` | `"patio-recovery-v1"`, `.patio-recovery` |
| Atomic temp file marker | `.{file}.putia-tmp-{pid}-{seq}` | `.{file}.patio-tmp-{pid}-{seq}` |
| Environment variable prefix | `PUTIACNC_*`, `PUTIA_SAMPLES`, `PUTIA_DUMP`, `PUTIA_STL` | `PATIOCNC_*`, `PATIO_SAMPLES`, `PATIO_DUMP`, `PATIO_STL` |
| G-code header comment | `(PutiaCNC - <post>)` | `(PatioCNC - <post>)` |
| Summary header comment | `(Summary, written by PutiaCNC)` / `; Summary, written by PutiaCNC` | `(Summary, written by PatioCNC)` / `; Summary, written by PatioCNC` |
| Test-program comment | `(PutiaCNC - test program)` | `(PatioCNC - test program)` |
| Update checker User-Agent | `PutiaCNC/{CURRENT}` | `PatioCNC/{CURRENT}` |
| Release artifacts | `putiacnc-{V}-x86_64.AppImage`, `PutiaCNC-{V}-macos.dmg`, `PutiaCNC-{V}-windows-x86_64.zip` | `patiocnc-{V}-x86_64.AppImage`, `PatioCNC-{V}-macos.dmg`, `PatioCNC-{V}-windows-x86_64.zip` |
| Icon asset files | `assets/putiacnc.{svg,ico}`, `assets/icons/putiacnc-{16..512}.png` | `assets/patiocnc.{svg,ico}`, `assets/icons/patiocnc-{16..512}.png`, from `assets/brand/patiocnc-icon.svg` |
| Setup backup *(new at a3e2835)* | `"app": "putiacnc-setup"`, `.putiabackup` (`src/backup.rs`) | `"patiocnc-setup"`, `.patiobackup` |
| Flatpak manifest *(new at a3e2835)* | `packaging/io.github.jelmerv.putiacnc.yml`, module `putiacnc` | `packaging/io.github.jelmerv.patiocnc.yml`, module `patiocnc` |
| Windows installer *(new at a3e2835)* | `packaging/windows/putiacnc.wxs`, product/manufacturer `PutiaCNC`, `HKLM\Software\PutiaCNC` | `packaging/windows/patiocnc.wxs`, `PatioCNC`, `HKLM\Software\PatioCNC`, **new `UpgradeCode` GUID** (zero releases, so nothing to upgrade from; a PatioCNC MSI must never uninstall a PutiaCNC one) |
| Brand palette, type | none (desktop accent, desktop fonts) | [`assets/brand/`](../../../assets/brand/README.md): palette D4, Inter / IBM Plex Mono / Manrope (phase 7) |

## Architecture and invariants

No modules move and no architectural boundaries change. The following existing automated guards interact directly with renamed
paths, strings, or env vars and must stay green at every phase:

1. **Module independence ([`tests/independence.rs`](../../../tests/independence.rs)).** `verify`, `replay`, `crosscheck`, and
   `moves` remain completely independent of `toolpath` and `post`.
2. **Atomic persistence allowlist ([`tests/persist_lint.rs`](../../../tests/persist_lint.rs)).** Line 204 exempts
   `src/bin/putia-i18n.rs`; Phase 1 must update this exact path to `src/bin/patio-i18n.rs`.
3. **GUI architecture lints ([`gui/src/app_lint.rs`](../../../gui/src/app_lint.rs)).** Lines 652–653 list
   `src/bin/putia-gcode.rs` and `src/bin/putia-i18n.rs` in `crate_roots`; Phase 1 must update both paths.
4. **Scene env-var ↔ docs parity ([`gui/src/scenes.rs`](../../../gui/src/scenes.rs)).** `scenes_matches_testing_docs` scans
   `gui/src/scenes.rs` and `docs/testing.md` for the `PUTIACNC_` prefix (lines 603–687) and fails if any variable is missing
   or extra. Phase 2 must rename the prefix in `scenes.rs`, all GUI call sites, and `docs/testing.md` in the same commit.
5. **Translation completeness ([`tests/i18n.rs`](../../../tests/i18n.rs)).** Checks `locales/template.json` against live `tr()`
   extraction and asserts `locales/it.json` has zero stale keys. Phase 3 must run `patio-i18n extract` and update
   `locales/it.json` in the same commit as UI copy changes.
6. **Relative doc link checker ([`tests/docs_links.rs`](../../../tests/docs_links.rs)).** Checks every tracked `.md` and `.html`
   file for broken relative links and `src=`/`href=`/`srcset=` attributes. Phase 4 and Phase 5 must keep all renamed asset and
   doc links valid.
7. **Upstream attribution test ([`gui/src/about.rs`](../../../gui/src/about.rs)).** Asserts `FORK_LINE` starts with
   `"A fork of PutiaCNC by tonyrh (github.com/tonyrh/putiacnc)"`, ends with `"GPL-3.0-or-later."`, `UPSTREAM_URL` points at
   `github.com/tonyrh/putiacnc`, and `REPO_URL` does not contain `tonyrh`. Keep this test intact and extend it to assert
   `REPO_URL` points at `github.com/JelmerV/patiocnc`.
8. **TX-35 VCarve parity ([`tests/tx35.rs`](../../../tests/tx35.rs)) & replay comment skipping
   ([`tests/replay.rs`](../../../tests/replay.rs)).** `tests/replay.rs:151` skips comments starting with `(PutiaCNC` — Phase 3
   must update that prefix to `(PatioCNC` alongside [`src/toolpath/mod.rs`](../../../src/toolpath/mod.rs).

## Detailed inventory by subsystem

### 1. Crates, binaries and imports (Phase 1)

| Path | Changes |
|---|---|
| [`Cargo.toml`](../../../Cargo.toml) | `name = "patiocnc-core"`, `description`, `[[bin]]` names `patio-gcode` and `patio-i18n` and paths `src/bin/patio-*.rs` |
| [`gui/Cargo.toml`](../../../gui/Cargo.toml) | `name = "patiocnc-gui"`, `description`, `[[bin]] name = "patiocnc"`, dependency `patiocnc-core = { path = ".." }` |
| `src/bin/putia-gcode.rs` → `src/bin/patio-gcode.rs` | `git mv`; update `putiacnc_core` imports, doc comment, usage text |
| `src/bin/putia-i18n.rs` → `src/bin/patio-i18n.rs` | `git mv`; update `putiacnc_core` imports, usage text |
| [`src/i18n_tools.rs`](../../../src/i18n_tools.rs) | Doc comment referencing `patio-i18n` |
| `gui/src/**/*.rs`, `tests/**/*.rs`, `examples/*.rs` | Mechanical `putiacnc_core` → `patiocnc_core` import/path rename |
| [`tests/cli.rs`](../../../tests/cli.rs), [`tests/tx35.rs`](../../../tests/tx35.rs) | `CARGO_BIN_EXE_putia-gcode` → `CARGO_BIN_EXE_patio-gcode`, helper names |
| [`gui/src/walkthrough.rs`](../../../gui/src/walkthrough.rs) | `cargo build -p patiocnc-core --bin patio-gcode` and artifact name `"patio-gcode"` |
| [`tests/persist_lint.rs`](../../../tests/persist_lint.rs) | Exempt path `src/bin/patio-i18n.rs` (line 204) |
| [`gui/src/app_lint.rs`](../../../gui/src/app_lint.rs) | `crate_roots` paths `src/bin/patio-gcode.rs`, `src/bin/patio-i18n.rs` (lines 652–653) |
| [`tests/i18n.rs`](../../../tests/i18n.rs) | Hint messages referencing `patio-i18n` |
| `Cargo.lock` | Regenerated automatically by `cargo check --workspace` |

### 2. Identity, storage, file formats and env vars (Phase 2)

| Path | Changes |
|---|---|
| [`gui/src/main.rs`](../../../gui/src/main.rs) | `APP_ID = "io.github.jelmerv.patiocnc"`, `PATIOCNC_LAYOUT_LANG`, `PATIOCNC_CONFIG_DIR` |
| [`src/machines/store.rs`](../../../src/machines/store.rs), [`src/machines/mod.rs`](../../../src/machines/mod.rs) | `EXTENSION = "patiomachine"`, `config_dir()` (`PATIOCNC_CONFIG_DIR`, `PatioCNC`, `patiocnc`), inline test JSON `"app":"patio-cnc"` |
| [`src/lib.rs`](../../../src/lib.rs) | `load_project`: identify `"patio-cnc"`; compat rule L-PUTIA-01 translates `"putia-cnc"` first (D2) |
| [`src/backup.rs`](../../../src/backup.rs), [`gui/src/backup.rs`](../../../gui/src/backup.rs) *(new at a3e2835)* | `APP = "patiocnc-setup"`, `EXTENSION = "patiobackup"`, L-PUTIA-06; reuse its staged restore for the D5 folder import |
| new: legacy compat table + `import_legacy_config` | One `const` table of old → new names used by every rule L-PUTIA-01…07; `legacy_config_dir()` beside `config_dir()` in [`src/machines/store.rs`](../../../src/machines/store.rs); fixtures under `tests/fixtures/putiacnc/` (a `.putia` project, a `.putiamachine`, a `putia-cnc-tools` export, a `.putiabackup`, an old config folder) |
| [`gui/src/main.rs`](../../../gui/src/main.rs) / start-up, [`gui/src/setup.rs`](../../../gui/src/setup.rs) | Call the D5 import before settings load (skipped when `PATIOCNC_CONFIG_DIR` is set); one-time banner; no Setup assistant after a successful import |
| [`AGENTS.md`](../../../AGENTS.md), `docs/legacy.md` | "No legacy readers": add the one exception (PutiaCNC → PatioCNC names, translated at the persistence boundary by the L-PUTIA rules). One `docs/legacy.md` row per rule |
| [`src/shapes/construct.rs`](../../../src/shapes/construct.rs), [`src/pieces.rs`](../../../src/pieces.rs), [`gui/src/text.rs`](../../../gui/src/text.rs) | `ProjectFile { app: "patio-cnc".into(), .. }` |
| [`src/toollib.rs`](../../../src/toollib.rs) | `"patio-cnc-toollibs"`, `"patio-cnc-tools"`, error checks & unit tests |
| [`src/persist.rs`](../../../src/persist.rs) | Atomic temp file marker `.{file_name}.patio-tmp-{pid}-{seq}` and test filenames |
| [`gui/src/app/files.rs`](../../../gui/src/app/files.rs) | `PROJECT_EXTENSION = "patio"`, `PROJECT_EXTENSIONS = &[PROJECT_EXTENSION, "patiocnc", "json"]`, file dialog filters & unit tests |
| [`gui/src/recovery.rs`](../../../gui/src/recovery.rs) | `"patio-recovery-v1"`, `.patio-recovery` extension & unit tests |
| [`src/toolpath/cache.rs`](../../../src/toolpath/cache.rs) | `PATIOCNC_NO_CACHE` |
| [`gui/src/scenes.rs`](../../../gui/src/scenes.rs) | All `PUTIACNC_*` → `PATIOCNC_*` and `extract_patiocnc_vars` parity test against `docs/testing.md` |
| [`gui/src/text.rs`](../../../gui/src/text.rs), [`gui/src/theme.rs`](../../../gui/src/theme.rs), [`gui/src/update.rs`](../../../gui/src/update.rs), [`gui/src/view3d.rs`](../../../gui/src/view3d.rs), [`gui/src/wmstate.rs`](../../../gui/src/wmstate.rs), [`gui/src/prefwin.rs`](../../../gui/src/prefwin.rs), [`gui/src/histui.rs`](../../../gui/src/histui.rs), [`gui/src/panels/bottom.rs`](../../../gui/src/panels/bottom.rs), [`gui/src/canvas/palette.rs`](../../../gui/src/canvas/palette.rs), [`gui/src/app/generate.rs`](../../../gui/src/app/generate.rs), [`gui/src/audit.rs`](../../../gui/src/audit.rs) | Non-`scenes.rs` `PUTIACNC_*` env vars (`EDIT_SIZE`, `FONT_LIST`, `THEME`, `UPDATE_URL`, `T_FILE`, `ZOOM`, `NO_WMSTATE`, `PSEUDO`, `HISTORY_HOVER`, `DROPUP`, `SUBMENU`, `STALE_DEMO`, `CHECK_SHOW`, `CARDS_LANG`, `CONFIG_DIR`) |
| [`tests/checks_samples.rs`](../../../tests/checks_samples.rs), [`tests/draw.rs`](../../../tests/draw.rs), [`tests/relief.rs`](../../../tests/relief.rs) | `PATIO_SAMPLES`, `PATIO_DUMP`, `PATIO_STL` |
| [`scripts/shot.sh`](../../../scripts/shot.sh), [`scripts/shot-sweep.py`](../../../scripts/shot-sweep.py) | Binary path `patiocnc`, all `PATIOCNC_*` env vars, `@tx35.patiomachine` |
| [`docs/testing.md`](../../../docs/testing.md) | All `PATIOCNC_*` env vars and CLI/script invocations (must stay in lockstep with `gui/src/scenes.rs`) |
| `libraries/gen_bit_libraries.py`, `libraries/*.json` (9 files) | Update `"app": "patio-cnc-tools"` |
| `tests/data/*.project.json`, `examples/projects/oval-sign.project.json`, `docs/screenshot-projects/*.project.json`, `docs/site/gallery/*.project.json` (27 project JSONs) | Update `"app": "patio-cnc"` (leave text shapes for Phase 3/5 as appropriate) |
| Temp directory prefixes in tests (`src/workspace.rs`, `src/machines.rs`, `gui/src/compareui.rs`, `gui/src/crash.rs`, `gui/src/exportui.rs`, `gui/src/jobs.rs`, `gui/src/machmgr.rs`, `gui/src/perf.rs`, `gui/src/toolmgr.rs`, `gui/src/update.rs`, `gui/src/walkthrough.rs`, `gui/src/wsui.rs`, `tests/random_projects.rs`) | Update `putia-*` / `putiacnc-*` temp dir prefixes to `patio-*` / `patiocnc-*` for cleanliness |

### 3. G-code comments, UI copy and translations (Phase 3)

| Path | Changes |
|---|---|
| [`src/toolpath/mod.rs`](../../../src/toolpath/mod.rs) | Line 393: `format!("PatioCNC - {}", post.name())` |
| [`src/summary.rs`](../../../src/summary.rs) | Line 281: `"(Summary, written by PatioCNC)"` |
| [`src/post/mod.rs`](../../../src/post/mod.rs) | Line 326: `"PatioCNC - test program"`, error text on lines 51–52 |
| `src/post/builtin/*/post.toml` (5 files) | Header comments (`(PatioCNC - GRBL)`, etc.) |
| [`src/post/machine.rs`](../../../src/post/machine.rs), [`src/post/manifest.rs`](../../../src/post/manifest.rs), [`src/post/props.rs`](../../../src/post/props.rs), [`src/post/check.rs`](../../../src/post/check.rs), [`src/post/tests.rs`](../../../src/post/tests.rs) | User-facing error strings naming PatioCNC and `patio-gcode`; update test assertions |
| [`src/setupsheet.rs`](../../../src/setupsheet.rs) | HTML subtitle `PatioCNC {}` and footer `"Made by PatioCNC..."` |
| [`src/sample.rs`](../../../src/sample.rs) | Sample name plate & oval sign engraving text `"PatioCNC"` and notes |
| [`tests/replay.rs`](../../../tests/replay.rs), [`tests/spindle.rs`](../../../tests/spindle.rs), [`tests/cli.rs`](../../../tests/cli.rs), [`tests/post_exports.rs`](../../../tests/post_exports.rs), [`tests/tx35.rs`](../../../tests/tx35.rs), [`gui/src/machmgr.rs`](../../../gui/src/machmgr.rs) | Assertions expecting `(PatioCNC - ...)` and `(Summary, written by PatioCNC)` |
| `tests/data/*.snapshot.nc`, `tests/golden/**/*.nc` | Regenerated via `UPDATE_SNAPSHOTS=1 cargo test --test integration golden::`; diff audited to confirm **only** comment header lines changed |
| [`gui/src/main.rs`](../../../gui/src/main.rs), [`gui/src/csd.rs`](../../../gui/src/csd.rs) | Window title `"PatioCNC"` and `"{name} - PatioCNC"` |
| [`gui/src/about.rs`](../../../gui/src/about.rs) | `REPO_URL = "https://github.com/JelmerV/patiocnc"`, dialog title `"About PatioCNC"`, heading `"PatioCNC"`, system info header `"PatioCNC {v}"`, trademark disclaimer; **keep** `UPSTREAM_URL` and `FORK_LINE` crediting upstream PutiaCNC by tonyrh |
| [`gui/src/update.rs`](../../../gui/src/update.rs) | `REPO = "JelmerV/patiocnc"`, User-Agent `"PatioCNC/{CURRENT}"`, dialog copy & test fixtures |
| [`gui/src/panels/menu.rs`](../../../gui/src/panels/menu.rs), [`gui/src/setup.rs`](../../../gui/src/setup.rs), [`gui/src/tour.rs`](../../../gui/src/tour.rs), [`gui/src/prefwin.rs`](../../../gui/src/prefwin.rs), [`gui/src/crash.rs`](../../../gui/src/crash.rs), [`gui/src/exportui.rs`](../../../gui/src/exportui.rs), [`gui/src/machmgr.rs`](../../../gui/src/machmgr.rs), [`gui/src/posttab.rs`](../../../gui/src/posttab.rs), [`gui/src/testpost.rs`](../../../gui/src/testpost.rs), [`gui/src/toolmgr.rs`](../../../gui/src/toolmgr.rs), [`gui/src/audit.rs`](../../../gui/src/audit.rs) | All remaining user-facing `"PutiaCNC"` / `"putia-gcode"` / `".putiamachine"` copy and test fixtures |
| `locales/template.json`, `locales/it.json` | Run `cargo run --bin patio-i18n -- extract` and `sync it`; update Italian strings containing `PutiaCNC` → `PatioCNC` (keeping upstream attribution string intact); verify `cargo run --bin patio-i18n -- check` exits 0 |

### 4. Packaging, CI workflows and documentation (Phase 4)

| Path | Changes |
|---|---|
| `packaging/io.github.jelmerv.putiacnc.desktop` → `packaging/io.github.jelmerv.patiocnc.desktop` | `git mv`; `Name=PatioCNC`, `Exec=patiocnc %f`, `Icon=io.github.jelmerv.patiocnc`, `MimeType=application/x-patiocnc-project;application/x-putiacnc-project;` (D2: listed, not defined), `StartupWMClass=io.github.jelmerv.patiocnc` |
| `packaging/io.github.jelmerv.putiacnc.metainfo.xml` → `packaging/io.github.jelmerv.patiocnc.metainfo.xml` | `git mv`; `<id>`, `<name>`, `<launchable>`, `<provides><binary>patiocnc</binary>`, repo/screenshot URLs, description (keep upstream PutiaCNC fork credit line) |
| `packaging/putiacnc-project.xml` → `packaging/patiocnc-project.xml` | `git mv`; `application/x-patiocnc-project`, `<comment>PatioCNC project</comment>`, `<glob pattern="*.patio"/>`, `<glob pattern="*.patiocnc"/>`, `<icon name="io.github.jelmerv.patiocnc"/>` |
| [`packaging/build-appimage.sh`](../../../packaging/build-appimage.sh) | `patiocnc-gui`, `patiocnc.AppDir`, `ID=io.github.jelmerv.patiocnc`, `patiocnc-project.xml`, zsync URL `gh-releases-zsync\|JelmerV\|patiocnc\|latest\|patiocnc-*x86_64.AppImage.zsync`, output filename |
| [`packaging/build-dmg.sh`](../../../packaging/build-dmg.sh) | `patiocnc-gui`, `PatioCNC.app`, `patiocnc` binary, `CFBundle*`, `UTTypeIdentifier`, `.patio`/`.patiocnc`, `PatioCNC-$VER-macos.dmg` |
| [`packaging/install.sh`](../../../packaging/install.sh) | `BIN`, `ID`, `patiocnc-project.xml`, `patiocnc-gui`, messages |
| [`gui/build.rs`](../../../gui/build.rs) | `ProductName = "PatioCNC"`, `FileDescription = "PatioCNC"` (icon filename updated in Phase 5 alongside the file rename, or here if renamed together) |
| [`.github/workflows/release.yml`](../../../.github/workflows/release.yml) | Package names, metainfo/desktop validation paths, `PATIOCNC_CONFIG_DIR`, `PATIOCNC_SKIP_SETUP`, AppImage/DMG/ZIP names, `PatioCNC.exe` |
| [`.github/workflows/screenshots.yml`](../../../.github/workflows/screenshots.yml) | `patiocnc-gui`, binary `patiocnc`, all `PATIOCNC_*` env vars |
| `.github/ISSUE_TEMPLATE/{bug_report.yml,config.yml,feature_request.yml}` | Brand name and `JelmerV/patiocnc` URL |
| [`about.hbs`](../../../about.hbs), [`THIRD-PARTY-LICENSES.txt`](../../../THIRD-PARTY-LICENSES.txt), [`.gitignore`](../../../.gitignore) | PatioCNC header in `about.hbs` (regenerate `THIRD-PARTY-LICENSES.txt` if `cargo-about` is installed, else update header lines matching `about.hbs`), `patiocnc-gui.zip` in `.gitignore` |
| [`README.md`](../../../README.md), [`AGENTS.md`](../../../AGENTS.md), [`ARCHITECTURE.md`](../../../ARCHITECTURE.md), [`TODO.md`](../../../TODO.md) | Update project name, crate/binary names, paths, env vars, URLs; keep GPL-3.0 & upstream PutiaCNC attribution in `README.md` |
| [`docs/features.md`](../../../docs/features.md), [`docs/posts/authoring.md`](../../../docs/posts/authoring.md), [`docs/translating.md`](../../../docs/translating.md), [`examples/machines/tx35/README.md`](../../../examples/machines/tx35/README.md), [`examples/projects/README.md`](../../../examples/projects/README.md) | Update brand, CLI (`patio-gcode`, `patio-i18n`), `.patio`/`.patiomachine`, paths |
| `docs/site/{index.html,gallery.html,sitemap.xml}` | Update page titles, copy, repo URLs, download links (keep fork attribution) |
| `packaging/io.github.jelmerv.putiacnc.yml` → `packaging/io.github.jelmerv.patiocnc.yml` *(new at a3e2835)* | `git mv`; `id`, `command`, module name, install paths; [`.github/workflows/flatpak.yml`](../../../.github/workflows/flatpak.yml) and [`.github/ci/smoke-flatpak.sh`](../../../.github/ci/smoke-flatpak.sh) |
| `packaging/windows/putiacnc.wxs` → `packaging/windows/patiocnc.wxs`, `packaging/build-msi.sh` *(new at a3e2835)* | `git mv`; names, registry key, `ARPHELPLINK`, **new `UpgradeCode`**; [`.github/ci/smoke-msi.ps1`](../../../.github/ci/smoke-msi.ps1) |
| [`.github/workflows/ci.yml`](../../../.github/workflows/ci.yml), [`extended-fuzz.yml`](../../../.github/workflows/extended-fuzz.yml), `.github/ci/*` (`README.md`, `capture-sign.sh`, `summarize-tests.py`, `test_ci_scripts.py`, `test_modgraph.py`) *(new at a3e2835)* | Package and binary names (`--bin patiocnc`, `--bin patio-gcode`, `--bin patio-i18n`), `PATIOCNC_*`. Note: ci.yml's names must change **in phase 1** with the binaries, or the required `test` check breaks; this row is only what remains |
| [`scripts/agent-setup.sh`](../../../scripts/agent-setup.sh) *(new at a3e2835)* | Package names, if any (check in phase 1 too) |
| [`CHANGELOG.md`](../../../CHANGELOG.md) | Add an `[Unreleased]` entry documenting the PatioCNC rebrand and format/config-dir cutover; leave released ≤ 0.8.0 sections untouched |

### 5. Visual branding (Phase 5)

| Path | Changes |
|---|---|
| `assets/putiacnc.svg` → `assets/patiocnc.svg` | Copy of [`assets/brand/patiocnc-icon.svg`](../../../assets/brand/patiocnc-icon.svg) (added in phase 0) |
| `assets/icons/putiacnc-{16,24,32,48,64,128,256,512}.png` → `assets/icons/patiocnc-*.png` | Exported crisp PNGs from `assets/patiocnc.svg` |
| `assets/putiacnc.ico` → `assets/patiocnc.ico` | Multi-size Windows icon generated from the PNG set |
| [`gui/src/main.rs`](../../../gui/src/main.rs), [`gui/src/about.rs`](../../../gui/src/about.rs), [`gui/build.rs`](../../../gui/build.rs), [`packaging/build-appimage.sh`](../../../packaging/build-appimage.sh), [`packaging/build-dmg.sh`](../../../packaging/build-dmg.sh), [`packaging/install.sh`](../../../packaging/install.sh) | Point all `include_bytes!` and packaging icon paths to `assets/patiocnc.*` / `assets/icons/patiocnc-*.png` |
| `docs/site/{banner-light.png,banner-dark.png,favicon.ico,favicon-48.png,icon-192.png,apple-touch-icon.png,social-preview.png}` | Regenerated from `assets/brand/patiocnc-logo.svg` (light), `patiocnc-logo-reversed.svg` on Deep Machine Green (dark, social preview) and `patiocnc-icon.svg` (favicons) |
| `docs/site/*.html` styles | Use the tokens of [`assets/brand/patiocnc.css`](../../../assets/brand/patiocnc.css) (copy or link; `docs/site/` is what Pages publishes, so a copy at `docs/site/patiocnc.css` with a note naming the source) |
| `docs/site/{screenshot-2d.png,screenshot-3d.png}` & `docs/screenshot-projects/sign-{mm,in}.project.json` | Update sample sign text in screenshot projects to `"PatioCNC"` and recapture screenshots (via `screenshots.yml` or `scripts/shot.sh`); recapture `demo.mp4` / `demo-poster.jpg` if they show the old wordmark |

### 6. GitHub cutover & final audit (Phase 6)

- Rename repository on GitHub (`Settings → General → Repository name`: `putiacnc` → `patiocnc`).
- Update local git remotes (`git remote set-url origin https://github.com/JelmerV/patiocnc.git`).
- Update GitHub repository description, topics, and social preview image.
- Verify in-app update check against `https://api.github.com/repos/JelmerV/patiocnc/releases/latest` (returns 404 cleanly before first release, or valid JSON once a release exists).
- Run the leftover-`putia` audit check and a dry-run of `.github/workflows/release.yml` (draft release on `main`, then delete draft or publish).

### 7. App theme and fonts (Phase 7, new in phase 0)

| Path | Changes |
|---|---|
| [`gui/src/theme.rs`](../../../gui/src/theme.rs) | A brand palette (`Brand` consts from D4) and the light/dark surfaces derived from it (light: Warm Light window, white view, Slate borders; dark: Deep Machine Green family); `Theme.accent` = Jade (dark) / Petrol (light) unless *Accent colour: Desktop*; `apply_fonts` puts bundled Inter / IBM Plex Mono first unless *Use desktop fonts* |
| `gui/assets/fonts/` (or `assets/fonts/`) + licence | Inter (Regular, Medium, Semibold) and IBM Plex Mono (Regular) static TTFs, `include_bytes!`; `OFL.txt` for each; `about.hbs`/`THIRD-PARTY-LICENSES.txt` and the About window list them |
| [`gui/src/prefs.rs`](../../../gui/src/prefs.rs), [`gui/src/prefwin.rs`](../../../gui/src/prefwin.rs) | Two settings: `accent: "brand" \| "desktop"` (default `brand`), `desktop_fonts: bool` (default `false`); both `#[serde(default)]` |
| [`gui/src/csd.rs`](../../../gui/src/csd.rs), [`gui/src/about.rs`](../../../gui/src/about.rs), [`gui/src/setup.rs`](../../../gui/src/setup.rs) | Header bar / About / Setup welcome use the mark and wordmark (`assets/brand/`), rasterized once at start-up or shipped as PNG |
| Op colours, materials, canvas | Unchanged unless a colour clashes with Jade/Petrol selection (check shape-selected vs op colour 0 in both modes) |

## Phases in detail

### Phase 0: Guards and baseline audit

**Goal:** Lock pre-start decisions D1–D3 and establish a repeatable audit command so no stale reference slips through later phases.

**Work list:**
1. Confirm decisions **D1** (name), **D2** (strict format cutover vs. read-only `.putia` open), and **D3** (full rename) with the maintainer and record them in `docs/devlog/rebrand-patiocnc/README.md` ("Decisions").
2. Confirm `git tag -l` is still empty (or, if a release has shipped in the meantime, note the migration line required in `CHANGELOG.md`).
3. Verify the baseline workspace is green:
   ```bash
   cargo test --workspace
   cargo clippy --workspace --all-targets -- -D warnings
   ```
4. Record the baseline leftover-`putia` audit command (reused in Phase 6). *Phase 0 added `--hidden --glob '!.git/**'`: without
   it `rg` skips `.github/`.*
   ```bash
   rg -i "putia" --hidden \
     --glob '!.git/**' \
     --glob '!target/**' \
     --glob '!Cargo.lock' \
     --glob '!tests/data/tx35/**' \
     --glob '!docs/devlog/**' \
     --glob '!CHANGELOG.md'
   ```
   After Phase 6, every line printed by this command must be an intentional upstream attribution line (in `README.md`, `gui/src/about.rs`, `packaging/io.github.jelmerv.patiocnc.metainfo.xml`, `docs/site/index.html`, and — if D2 chooses strict refusal — the `"putia-cnc"` refusal check/test in `src/lib.rs`).

**Gate:** Decisions recorded; baseline `cargo test --workspace` and clippy pass; no code changed in Phase 0.

**As built (10 Dec 2026, [log](phase-0-guards-and-audit.md)):** D1–D8 locked (see [Locked decisions](#locked-decisions-phase-0-10-dec-2026));
zero tags; baseline green at `a3e2835`; inventory re-counted. Phase 0 also added the brand assets the maintainer supplied
(`assets/brand/`: reference sheets, vector mark/icon/logos, CSS tokens). No code changed.

---

### Phase 1: Crates, binaries and internal imports

**Goal:** Rename crates and binaries with zero runtime behaviour change and zero golden file changes.

**Files to change:** Every row in [Subsystem 1](#1-crates-binaries-and-imports-phase-1).

**Steps:**
1. Edit [`Cargo.toml`](../../../Cargo.toml) and [`gui/Cargo.toml`](../../../gui/Cargo.toml).
2. `git mv src/bin/putia-gcode.rs src/bin/patio-gcode.rs` and `git mv src/bin/putia-i18n.rs src/bin/patio-i18n.rs`.
3. Replace `putiacnc_core` with `patiocnc_core` across `src/`, `gui/src/`, `tests/`, and `examples/`.
4. Update `CARGO_BIN_EXE_putia-gcode` → `CARGO_BIN_EXE_patio-gcode` in [`tests/cli.rs`](../../../tests/cli.rs) and [`tests/tx35.rs`](../../../tests/tx35.rs), plus the build invocation in [`gui/src/walkthrough.rs`](../../../gui/src/walkthrough.rs).
5. Update hardcoded binary paths in [`tests/persist_lint.rs`](../../../tests/persist_lint.rs) (`src/bin/patio-i18n.rs`) and [`gui/src/app_lint.rs`](../../../gui/src/app_lint.rs) (`src/bin/patio-gcode.rs`, `src/bin/patio-i18n.rs`).
5b. *(Added in phase 0.)* Update every place that names a package or binary **in the same PR**, or the required CI check breaks:
   [`.github/workflows/ci.yml`](../../../.github/workflows/ci.yml) (`--bin patio-gcode --bin patio-i18n`, `--bin patiocnc`,
   `-p patiocnc-gui`), [`.github/ci/summarize-tests.py`](../../../.github/ci/summarize-tests.py) (`patiocnc-gui` prefix) and its
   test, `release.yml`/`screenshots.yml`/`flatpak.yml`/`extended-fuzz.yml` build lines, `scripts/agent-setup.sh`, and the
   commands in `AGENTS.md`, `docs/testing.md` and `docs/engineering/*.md` (the agent loop must keep working). Prose renames of
   those files wait for phase 4.
6. Refresh `Cargo.lock` via `cargo test --workspace`.

**Gate:**
- `git diff tests/data tests/golden` is **empty**.
- `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass.
- `cargo run --bin patio-gcode -- tests/data/two_ops_toolchange.project.json -o /tmp/p1.nc` exits 0 and matches the pre-rename output byte for byte.

**Traps:**
- `tests/persist_lint.rs` and `gui/src/app_lint.rs` match exact relative source paths as strings; forgetting either causes immediate lint-test failures.
- `gui/src/walkthrough.rs` spawns `cargo build -p patiocnc-core --bin patio-gcode` and parses JSON compiler artifacts by `"name": "patio-gcode"`.


**As built (10 Dec 2026, [log](phase-1-crates-and-binaries.md)):** as specified, commit `7b6aa61`; no golden change. Package descriptions waited for phase 4.

---

### Phase 2: Identity, config dir, file formats and env vars

**Goal:** Eliminate every filesystem, OS-ID, format-tag, and environment-variable collision with upstream PutiaCNC without changing G-code output.

**Files to change:** Every row in [Subsystem 2](#2-identity-storage-file-formats-and-env-vars-phase-2).

**Steps:**
1. Update `APP_ID` in [`gui/src/main.rs`](../../../gui/src/main.rs) and `EXTENSION` + `config_dir()` in [`src/machines/store.rs`](../../../src/machines/store.rs).
2. Update project, tool-library, recovery, and temp-file formats in [`src/lib.rs`](../../../src/lib.rs), [`src/shapes/construct.rs`](../../../src/shapes/construct.rs), [`src/pieces.rs`](../../../src/pieces.rs), [`src/toollib.rs`](../../../src/toollib.rs), [`src/persist.rs`](../../../src/persist.rs), [`gui/src/app/files.rs`](../../../gui/src/app/files.rs), [`gui/src/recovery.rs`](../../../gui/src/recovery.rs), and [`gui/src/text.rs`](../../../gui/src/text.rs) according to Decision D2.
   - Add a unit test in `src/lib.rs` verifying that opening a `"putia-cnc"` file either fails with a clear message naming PutiaCNC (strict default) or opens cleanly and saves as `"patio-cnc"` (if D2 chose read-only import).
3. Update `"app"` in `libraries/gen_bit_libraries.py`, the 9 `libraries/*.json` files, and all 27 tracked project JSON fixtures (`tests/data/*.project.json`, `examples/projects/`, `docs/screenshot-projects/`, `docs/site/gallery/`).
3b. *(Added in phase 0, D2/D5.)* Implement the legacy-name compat rules L-PUTIA-01…07 and the config-folder import as
   specified in [D2 in detail](#d2-in-detail-what-import-means) and [D5 in detail](#d5-in-detail-the-config-folder-import):
   one table of old names in core, translation at decode before identify, `docs/legacy.md` rows, the `AGENTS.md` exception,
   and tests on fixtures in `tests/fixtures/putiacnc/`: each old file loads and equals its `patio` twin after load; saving
   writes only the new tag and extension; Save on a project opened from `.putia` goes to Save As and leaves the old file
   byte-identical; the folder import on a temp old folder (including an upstream pre-0.8.0 `machines.json`, which is noted and
   left out) writes the new folder, leaves the old folder byte-identical, and runs only once; `PATIOCNC_CONFIG_DIR` disables it.
4. Rename all `PUTIACNC_*` env vars to `PATIOCNC_*` (and `PUTIA_SAMPLES`/`PUTIA_DUMP`/`PUTIA_STL` to `PATIO_*`) across `src/`, `gui/src/`, `tests/`, `scripts/shot.sh`, `scripts/shot-sweep.py`, and [`docs/testing.md`](../../../docs/testing.md). Update `extract_putiacnc_vars` → `extract_patiocnc_vars` in [`gui/src/scenes.rs`](../../../gui/src/scenes.rs).

**Gate:**
- `git diff tests/golden` is **empty**; `git diff tests/data/*.snapshot.nc` is **empty** (only `"app"` lines in `tests/data/*.project.json` change).
- `cargo test --workspace` (including `scenes_matches_testing_docs`, `walkthrough`, `tests/cli.rs`, `tests/tx35.rs`) and `cargo clippy --workspace --all-targets -- -D warnings` pass.
- `scripts/shot.sh -o /tmp/p2.png tests/data/outside_holes.project.json` exits 0 and writes a valid screenshot using the `patiocnc` binary and `PATIOCNC_*` variables.
- *(D2/D5)* `patio-gcode` on the `.putia` fixture writes the same bytes as on its `.patio` twin; a screenshot of the import
  banner (start with `HOME` pointed at a temp folder holding `.config/putiacnc`, `PATIOCNC_CONFIG_DIR` unset) is inspected.

**Traps:**
- `gui/src/scenes.rs::scenes_matches_testing_docs` reads `docs/testing.md` at test time; `scenes.rs` and `docs/testing.md` must switch `PUTIACNC_` → `PATIOCNC_` in the same commit.
- `scripts/shot.sh` and `scripts/shot-sweep.py` both pass `PUTIACNC_CONFIG_DIR` and `PUTIACNC_SKIP_SETUP`; missing any env var causes the setup assistant modal to pop up and break screenshots.
- Do **not** touch `tests/data/tx35/` fixtures.
- Phase 2 is the largest phase now; it may land as 2a (identity, formats, env vars: mechanical) and 2b (compat rules and folder
  import: new code), each with the gate.
- The fixture JSONs in `tests/data/*.project.json` change their `"app"` line: keep one untouched `"putia-cnc"` copy as a
  compat fixture instead of editing every fixture twice.


**As built (10 Dec 2026, [log](phase-2-identity-formats-and-import.md)):** commit `68a1c2c` (+ `arch_persistence` follow-up). Old names live in one table, `src/legacy.rs` (`compat(L-PUTIA-01..07)`, [`docs/legacy.md`](../../legacy.md)). Deviations: `.patiocnc` is not an extension (never written by anyone); the config import is a staged copy through the loaders renamed into place, not a backup restore; it is skipped when `PATIOCNC_CONFIG_DIR` is set or the new folder exists.

---

### Phase 3: G-code comments, UI strings and translations

**Goal:** Switch G-code comment headers and all user-facing strings to PatioCNC while keeping upstream attribution and translations 100% consistent.

**Files to change:** Every row in [Subsystem 3](#3-g-code-comments-ui-strings-and-translations-phase-3).

**Steps (recommended as two commits in one PR — 3a G-code headers + goldens, 3b UI strings + locales):**
1. **Commit 3a (G-code headers & goldens):**
   - Update [`src/toolpath/mod.rs`](../../../src/toolpath/mod.rs) (`PatioCNC - {}`), [`src/summary.rs`](../../../src/summary.rs) (`(Summary, written by PatioCNC)`), [`src/post/mod.rs`](../../../src/post/mod.rs) (`PatioCNC - test program`), `src/post/builtin/*/post.toml` comments, and the matching assertions in `src/post/tests.rs`, `tests/replay.rs`, `tests/spindle.rs`, `tests/cli.rs`, `tests/post_exports.rs`, `tests/tx35.rs`, and `gui/src/machmgr.rs`.
   - Run `UPDATE_SNAPSHOTS=1 cargo test --test integration golden::`.
   - Audit the entire golden diff programmatically to prove **zero** non-comment lines changed:
     ```bash
     git diff -U0 tests/data tests/golden | rg '^[+-][^+-]' | rg -v 'PutiaCNC|PatioCNC'
     ```
     That command must produce **empty output**. State the exact reason for the golden update in the commit message ([AGENTS.md](../../../AGENTS.md)).
2. **Commit 3b (UI copy, core messages & locales):**
   - Update all user-facing strings across `src/` (`post/*.rs`, `setupsheet.rs`, `sample.rs`) and `gui/src/` (`main.rs`, `csd.rs`, `about.rs`, `update.rs`, `panels/menu.rs`, `setup.rs`, `tour.rs`, `prefwin.rs`, `crash.rs`, `exportui.rs`, `machmgr.rs`, `posttab.rs`, `testpost.rs`, `toolmgr.rs`, `audit.rs`).
   - Preserve `UPSTREAM_URL` and `FORK_LINE` in [`gui/src/about.rs`](../../../gui/src/about.rs); update `REPO_URL` to `https://github.com/JelmerV/patiocnc` and `REPO` in [`gui/src/update.rs`](../../../gui/src/update.rs) to `"JelmerV/patiocnc"`.
   - Run:
     ```bash
     cargo run --bin patio-i18n -- extract
     cargo run --bin patio-i18n -- sync it
     ```
     Update the newly added Italian translations in `locales/it.json` (each is a direct `PutiaCNC` → `PatioCNC` carry-over from the synced keys) and verify `cargo run --bin patio-i18n -- check` exits 0.

**Gate:**
- Golden diff check (`rg -v 'PutiaCNC|PatioCNC'`) is empty.
- `cargo test --workspace` (including `tests/i18n.rs`, `tests/golden.rs`, `tests/tx35.rs`, `gui::about::tests`, `gui::audit`) and `cargo clippy --workspace --all-targets -- -D warnings` pass.
- CLI check: `cargo run --bin patio-gcode -- tests/data/tx35_two_tools.project.json --machine examples/machines/tx35 -o /tmp/tx35.nc` writes CRLF output starting with the expected header and zero unexpected `note:` lines.
- Visual check via `scripts/shot.sh`: capture and inspect screenshots of main window, About (`PATIOCNC_SHOW_ABOUT=1`), Setup (`PATIOCNC_SHOW_SETUP=1`), and Machines (`PATIOCNC_SHOW_MACHINES=1`) confirming **PatioCNC** everywhere and upstream attribution visible in About.

**Traps:**
- `tests/replay.rs:151` filters header comments with `!body(x).starts_with("(PutiaCNC")`; missing it causes replay tests to miscount leading user comments.
- `gui/src/about.rs` has a unit test checking `hide_home("/home/anna/.config/putiacnc", ...)` and `FORK_LINE` — keep the `FORK_LINE` assertion intact (it intentionally says `PutiaCNC by tonyrh`), and update the example config path in the `hide_home` test.
- `locales/it.json` must have zero missing and zero stale keys, or `tests/i18n.rs` fails.


**As built (10 Dec 2026, [log](phase-3-gcode-headers-and-ui-text.md)):** commits `286137f` (headers; 570 goldens, header lines only) and `76c162f` (UI text, locales). Deviations: the sample projects' engraved "PutiaCNC" moves to phase 5 (geometry and goldens); `it.json` keys moved by hand without `sync`, so the new legacy-banner strings are untranslated.

---

### Phase 4: Packaging, CI workflows and documentation

**Goal:** Align all OS installers, release workflows, issue templates, license template, website HTML, and docs with PatioCNC.

**Files to change:** Every row in [Subsystem 4](#4-packaging-ci-workflows-and-documentation-phase-4).

**Steps:**
1. `git mv` the packaging metadata files (`desktop`, `metainfo.xml`, `project.xml`, the Flatpak `.yml`, `windows/*.wxs`) and update every file in `packaging/` (new `UpgradeCode` in the WiX file). Keep the `assets/icons/putiacnc-*.png` paths working until Phase 5 renames the icon files (or rename icon filenames here with placeholder/existing artwork and replace artwork in Phase 5 — keeping every commit buildable).
2. Update [`gui/build.rs`](../../../gui/build.rs), [`.github/workflows/release.yml`](../../../.github/workflows/release.yml), [`.github/workflows/screenshots.yml`](../../../.github/workflows/screenshots.yml), `.github/ISSUE_TEMPLATE/*`, [`about.hbs`](../../../about.hbs), [`THIRD-PARTY-LICENSES.txt`](../../../THIRD-PARTY-LICENSES.txt), and [`.gitignore`](../../../.gitignore).
3. Update [`README.md`](../../../README.md), [`AGENTS.md`](../../../AGENTS.md), [`ARCHITECTURE.md`](../../../ARCHITECTURE.md), [`TODO.md`](../../../TODO.md), [`CHANGELOG.md`](../../../CHANGELOG.md) (`[Unreleased]` section only), `docs/{features,posts/authoring,translating}.md`, `examples/machines/tx35/README.md`, `examples/projects/README.md`, and `docs/site/{index.html,gallery.html,sitemap.xml}`.
4. Validate desktop & AppStream metadata locally:
   ```bash
   desktop-file-validate packaging/io.github.jelmerv.patiocnc.desktop
   appstreamcli validate --no-net packaging/io.github.jelmerv.patiocnc.metainfo.xml
   ```
5. Verify relative links across all `.md` and `.html` files:
   ```bash
   cargo test --test integration docs_links::
   ```

**Gate:**
- `desktop-file-validate` and `appstreamcli validate --no-net` pass with exit code 0.
- `cargo test --workspace` (including `tests/docs_links.rs`) and `cargo clippy --workspace --all-targets -- -D warnings` pass.
- `packaging/install.sh` tested into a temporary `PREFIX=$(mktemp -d)` succeeds and `--uninstall` leaves the prefix empty.

**Traps:**
- `release.yml` line 68 checks that `packaging/io.github.jelmerv.patiocnc.metainfo.xml` contains `<release version="$VER"` matching `Cargo.toml`; verify the `<release>` version still matches.
- `tests/docs_links.rs` scans HTML `src=`/`href=`/`srcset=` inside `docs/site/*.html` and `README.md`; don't point links at Phase 5 asset filenames until those files exist.


**As built (10 Dec 2026, [log](phase-4-packaging-ci-and-docs.md)):** commit `0ca7b06`. The MIME type globs `*.patio` only (no `*.patiocnc`, see phase 2); the dmg lists `.putia`/`.putiacnc` as a Viewer type; new WiX `UpgradeCode`. Icon paths, engraved sample text, the GoatCounter account and upstream credit kept. `install.sh --uninstall` leaves the empty system caches it rebuilds, as before.

---

### Phase 5: Visual branding (icon, banners and screenshots)

**Goal:** Give PatioCNC a distinct icon, banners, favicons, and refreshed screenshots so it is visually unmistakable from upstream PutiaCNC.

**Files to change:** Every row in [Subsystem 5](#5-visual-branding-phase-5).

**Steps:**
1. Copy `assets/brand/patiocnc-icon.svg` to `assets/patiocnc.svg` and export the crisp PNG set (`16, 24, 32, 48, 64, 128, 256, 512` px) into `assets/icons/patiocnc-<size>.png` and multi-size `assets/patiocnc.ico`. Remove the old `assets/putiacnc.*` and `assets/icons/putiacnc-*.png`.
2. Update all icon paths in [`gui/src/main.rs`](../../../gui/src/main.rs), [`gui/src/about.rs`](../../../gui/src/about.rs), [`gui/build.rs`](../../../gui/build.rs), [`packaging/build-appimage.sh`](../../../packaging/build-appimage.sh), [`packaging/build-dmg.sh`](../../../packaging/build-dmg.sh), and [`packaging/install.sh`](../../../packaging/install.sh).
3. Regenerate `docs/site/{banner-light.png,banner-dark.png,favicon.ico,favicon-48.png,icon-192.png,apple-touch-icon.png,social-preview.png}`.
4. Update engraved wordmark in `docs/screenshot-projects/sign-{mm,in}.project.json` (and `docs/site/gallery/{name-plate,oval-sign}.project.json`) from `"PutiaCNC"` to `"PatioCNC"`, then recapture `docs/site/screenshot-2d.png` and `docs/site/screenshot-3d.png` (and update `demo.mp4` / `demo-poster.jpg` if the old name is visible).

**Gate:**
- `cargo test --workspace` (including `tests/docs_links.rs`) and `cargo clippy --workspace --all-targets -- -D warnings` pass.
- Visually inspect `scripts/shot.sh` captures of the main window and About dialog (`PATIOCNC_SHOW_ABOUT=1`) confirming the new PatioCNC icon renders crisply at 256 px and in window chrome.
- Verify no old `assets/putiacnc*` files remain in `git ls-files assets/`.

**Traps:**
- The brand vectors are outlined paths and need no font, but rasterizing needs a renderer (`rsvg-convert`, Inkscape or headless
  Chromium via Playwright); write the export as a script in `assets/brand/tools/` so it can be rerun. Look at the 16 and 24 px
  PNGs by eye: the P's counter closes up at 16 px and may need a hinted variant.
- `packaging/build-dmg.sh` expects exact sizes (`16, 32, 64, 128, 256, 512`) to assemble `iconutil`'s `.iconset`; missing `64` breaks macOS `icon_32x32@2x.png`.
- `gui/build.rs` emits `cargo:rerun-if-changed=../assets/patiocnc.ico` — update both `set_icon` and `rerun-if-changed`.

---

### Phase 6: GitHub cutover and final sweep

**Goal:** Rename the GitHub repository, confirm zero unintended leftover `putia` references, and prove the release pipeline end to end.

**Steps:**
1. Run the leftover-`putia` audit from Phase 0:
   ```bash
   rg -i "putia" --hidden \
     --glob '!.git/**' \
     --glob '!target/**' \
     --glob '!Cargo.lock' \
     --glob '!tests/data/tx35/**' \
     --glob '!docs/devlog/**' \
     --glob '!CHANGELOG.md'
   ```
   Verify every match is strictly upstream attribution (or the intentional `"putia-cnc"` refusal/import rule per D2).
2. Rename `JelmerV/putiacnc` → `JelmerV/patiocnc` in GitHub repository settings; update description, topics, and social preview image; update local `origin` remote URL.
3. Run `.github/workflows/release.yml` (`workflow_dispatch` on `main`) to produce draft Linux AppImage (+ `.zsync`), macOS `.dmg`, and Windows `.zip` artifacts; verify every filename, embedded icon, metadata, and launch smoke test. (Keep or delete the draft depending on whether you are shipping immediately.)
4. Test in-app "Check for updates" against the new `JelmerV/patiocnc` endpoint.

**Gate:**
- Leftover-`putia` audit contains only allowlisted attribution / D2 lines.
- CI (`ci.yml`) and Release builds (`release.yml`) pass across Linux, macOS, and Windows.
- `docs/devlog/README.md` and `docs/devlog/rebrand-patiocnc/README.md` updated to `done` once phase 7 has landed too.

---

### Phase 7: App theme and fonts (new in phase 0, D6/D7)

**Goal:** The app itself looks like the brand sheet: brand palette and Inter / IBM Plex Mono by default, layout unchanged, with
Preferences choices that bring back the desktop accent and fonts. May land any time after phase 3 (it touches `gui/` strings and
`locales/`), independent of phases 4–6.

**Files to change:** Every row in [Subsystem 7](#7-app-theme-and-fonts-phase-7-new-in-phase-0).

**Steps:**
1. Fonts: add the static TTFs and their `OFL.txt`; in `theme.rs`, a `bundled_fonts()` that inserts Inter first in
   `Proportional` and IBM Plex Mono first in `Monospace`, keeping egui's fonts and Hack as fallbacks; `apply_fonts` uses it
   unless `desktop_fonts`. Keep `every_symbol_in_the_interface_can_be_drawn` passing with the bundled set; add a test that
   Italian text and every `tr()` string of `locales/it.json` has glyphs.
2. Colours: brand constants from D4 and the derived light/dark surfaces; `for_mode` takes the accent choice. Check contrast:
   body text ≥ 4.5:1 on its surface in both modes (Jade is never text on light surfaces; see `assets/brand/README.md`). A unit
   test computes the ratios for the text/surface pairs `apply_style` sets.
3. Preferences → Appearance: *Accent colour* (PatioCNC / Desktop) and *Use desktop fonts*; `tr()` strings, `patio-i18n extract`,
   `locales/it.json`.
4. Header bar, About and Setup welcome show the mark (`assets/brand/`).
5. Record the binary size before and after (fonts add roughly 1–2 MB) in the phase log.

**Gate:** `cargo test --workspace` and clippy green; `tests/i18n.rs` green; screenshots via `scripts/shot.sh` of the main window
(Design, Operations, Export), Preferences, About and Setup in **light and dark** (`PATIOCNC_THEME`), plus one with
*Accent: Desktop* and *Use desktop fonts*, inspected and attached to the log; no golden change.

**Traps:**
- `scenes.rs` screenshots and `docs/site/` screenshots change look: recapture the site screenshots after this phase if phase 5
  ran first.
- egui sizes are tuned to the desktop font size (`Desktop.size`); Inter's metrics differ from Cantarell's, so check that dense
  panels (operation cards, the objects list) do not clip.

## Verification

| Goal | Automated / repeatable check |
|---|---|
| G1: Zero side-by-side collision | `cargo test --workspace` (`machines::*`, `files::*`, `recovery::*`); `packaging/install.sh` + `--uninstall` into temp prefix; inspect `.desktop`, `.metainfo.xml`, `Info.plist` |
| G2: Consistent naming | Phase 6 `rg -i "putia"` audit command; `cargo test --test integration cli::`; `gui::scenes::tests::scenes_matches_testing_docs`; `tests/i18n.rs` |
| G3: GPL & upstream attribution | `gui::about::tests` asserts `FORK_LINE` and `UPSTREAM_URL`; `LICENSE` untouched in `git diff`; visual check of About screenshot |
| G4: Zero behaviour change in G-code | Phases 1 & 2: `git diff tests/golden` empty; Phase 3: `git diff -U0 tests/data tests/golden \| rg '^[+-][^+-]' \| rg -v 'PutiaCNC\|PatioCNC'` empty; `cargo test --test integration tx35::` green |
| G5: Architectural invariants | `cargo test --test integration -- independence:: persist_lint:: docs_links::` and `cargo test --test i18n`; `cargo test -p patiocnc-gui app_lint`; `cargo clippy --workspace --all-targets -- -D warnings` |
| G6: End-to-end user flow | Run `patio-gcode` on `tests/data/two_ops_toolchange.project.json` and `tests/data/tx35_two_tools.project.json --machine examples/machines/tx35`; inspect `scripts/shot.sh` screenshots of main window, About, Setup, Machines, Export |

## Roadmap

| Phase | What | Gate | Status | PR |
| --- | --- | --- | --- | --- |
| 0 | Lock D1–D8 decisions; baseline tests and audit command; brand assets in `assets/brand/` | baseline CI green; decisions recorded | done (10 Dec 2026) | |
| 1 | Rename crates, binaries, imports, `persist_lint` & `app_lint` paths | zero golden changes; workspace tests & clippy green | open | |
| 2 | Rename `APP_ID`, `config_dir`, file formats/extensions, fixtures, `PATIOCNC_*` env vars; legacy-name import (D2) and config-folder import (D5) | zero golden `.nc` changes; compat tests; `scenes_matches_testing_docs`, `walkthrough`, `shot.sh` green | open | |
| 3 | Update G-code comment headers + goldens; update UI copy & `locales/` | golden diff comment-only; `tests/i18n.rs`, `tests/tx35.rs`, screenshots clean | open | |
| 4 | Rename `packaging/` files; update CI/release workflows, `about.hbs`, docs & site HTML | `desktop-file-validate`, `appstreamcli`, `docs_links`, install/uninstall clean | open | |
| 5 | Replace/rename icons, banners, favicons & refreshed screenshots | builds cleanly; About & window screenshots verified; `docs_links` green | open | |
| 6 | Rename GitHub repo `JelmerV/patiocnc`; leftover audit; dry-run release build | leftover audit clean; all-platform release workflow green | open | |
| 7 | Brand palette and bundled Inter / IBM Plex Mono in the app, with desktop opt-outs (D6, D7) | light/dark screenshots inspected; contrast test; i18n green | open | |

## Risks and decisions

### Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Conflict with `three-step-workflow` if run in parallel | Massive merge conflicts across `gui/src/` imports and `scenes.rs` | Sequence strictly before or after `three-step-workflow`; never in parallel |
| Accidental G-code regression hidden inside 600+ golden diffs | Broken machine programs | Strictly zero `.nc` golden diffs in Phases 1–2; Phase 3 isolates comment-only diffs and runs the automated diff filter + `tests/tx35.rs` |
| Broken auto-updater / AppImage zsync after GitHub repo rename | Installed builds fail update checks | Keep repo rename as Phase 6 after `update.rs` and `build-appimage.sh` already point to `JelmerV/patiocnc`; GitHub redirects old URLs until a new repo takes the name |
| Missing a hardcoded path in lint or walkthrough tests | CI failures in `persist_lint`, `app_lint`, `walkthrough`, `scenes`, `docs_links`, or `i18n` | Every guard is explicitly enumerated in [Architecture and invariants](#architecture-and-invariants) and tested at each phase gate |
| Dropping GPL / upstream credit during bulk find-and-replace | License violation and poor open-source citizenship | Automated unit test in `gui/src/about.rs` pins `FORK_LINE` and `UPSTREAM_URL`; `LICENSE` never edited |
| Visual similarity of "PatioCNC" to "PutiaCNC" | Users skimming text may misread it as a typo | Compensated by the distinct green P mark and palette (`assets/brand/`, phases 5 and 7) |
| The config import (D5) picks up an *upstream* PutiaCNC folder | Upstream's pre-0.8.0 data enters PatioCNC | Same loaders and refusals as an imported backup; refused parts are left out and named in the banner; the old folder is never changed |
| Bundled fonts change text metrics (D7) | Clipped labels in dense panels | Phase 7 screenshot sweep in both modes; desktop-fonts opt-out |

### Decisions

| Date | Question | Decision | Effect on plan |
|---|---|---|---|
| 3 Dec 2026 | Should the fork be rebranded now or after first release? | Rebrand before first public release tag (0 tags exist at `fd73fbe`) | Avoids migrating existing users' config directories, `.putia` files, and AppImage zsync URLs |
| 3 Dec 2026 | Full rename vs. UI-only rename? | Full rename (recommended default, D3) | Phase 1 renames crates/binaries; Phase 2 renames env vars & formats; zero mixed naming |
| 3 Dec 2026 | How to handle upstream `"putia-cnc"` files? | Strict cutover with explicit refusal message (recommended default, D2); read-only import documented as a 3-line alternative | Consistent with `AGENTS.md` "no legacy readers" unless maintainer opts into read-only import at Phase 0 |
| 3 Dec 2026 | How to handle the ~600 golden snapshot updates? | Dedicated Phase 3a commit with automated diff verification | Guarantees no toolpath or motion change sneaks into the rename |
| 3 Dec 2026 | Should icon redesign block code rename? | No — isolated in Phase 5 | Code, packaging, and CI land cleanly in Phases 1–4; artwork swaps in cleanly in Phase 5 |
| 3 Dec 2026 | What happens to historical `docs/devlog/` and old `CHANGELOG.md` entries? | Left untouched as history | Only `docs/devlog/README.md` and `CHANGELOG.md`'s `[Unreleased]` section are updated |
| 10 Dec 2026 | How to handle upstream `"putia-cnc"` files? (revisits 3 Dec) | **Import by single-step translation at load; save writes only the current format** (D2) | Phase 2 adds the L-PUTIA compat rules and an `AGENTS.md` exception |
| 10 Dec 2026 | The old config folder? | **Silent automatic import on first start, old folder untouched** (D5) | Phase 2 adds `import_legacy_config` and a banner |
| 10 Dec 2026 | Palette? | **Brand guidelines sheet** (D4) | `assets/brand/` |
| 10 Dec 2026 | Restyle the app? | **Yes: brand palette and bundled fonts by default, desktop opt-outs** (D6, D7) | New phase 7 |
| 10 Dec 2026 | When? | **Phases 1–4 right after phase 0**, before R2.1a resumes (D8) | Phase ledger |

## Sources

- Repository rules and testing workflow: [AGENTS.md](../../../AGENTS.md), [ARCHITECTURE.md](../../../ARCHITECTURE.md), [docs/testing.md](../../testing.md)
- Devlog conventions and active sprints: [docs/devlog/README.md](../README.md), [docs/devlog/three-step-workflow/spec.md](../three-step-workflow/spec.md)
- Core identity, storage, and formats: [Cargo.toml](../../../Cargo.toml), [src/lib.rs](../../../src/lib.rs), [src/machines/mod.rs](../../../src/machines/mod.rs), [src/machines/store.rs](../../../src/machines/store.rs), [src/toollib.rs](../../../src/toollib.rs), [src/persist.rs](../../../src/persist.rs), [src/toolpath/mod.rs](../../../src/toolpath/mod.rs), [src/summary.rs](../../../src/summary.rs)
- GUI identity, updater, recovery, and scenes: [gui/Cargo.toml](../../../gui/Cargo.toml), [gui/build.rs](../../../gui/build.rs), [gui/src/main.rs](../../../gui/src/main.rs), [gui/src/about.rs](../../../gui/src/about.rs), [gui/src/update.rs](../../../gui/src/update.rs), [gui/src/app/files.rs](../../../gui/src/app/files.rs), [gui/src/recovery.rs](../../../gui/src/recovery.rs), [gui/src/scenes.rs](../../../gui/src/scenes.rs), [gui/src/app_lint.rs](../../../gui/src/app_lint.rs)
- Packaging and workflows: [packaging/build-appimage.sh](../../../packaging/build-appimage.sh), [packaging/build-dmg.sh](../../../packaging/build-dmg.sh), [packaging/install.sh](../../../packaging/install.sh), [.github/workflows/release.yml](../../../.github/workflows/release.yml), [.github/workflows/screenshots.yml](../../../.github/workflows/screenshots.yml), [.github/workflows/pages.yml](../../../.github/workflows/pages.yml)
- Automated guards: [tests/independence.rs](../../../tests/independence.rs), [tests/persist_lint.rs](../../../tests/persist_lint.rs), [tests/i18n.rs](../../../tests/i18n.rs), [tests/docs_links.rs](../../../tests/docs_links.rs), [tests/tx35.rs](../../../tests/tx35.rs), [tests/replay.rs](../../../tests/replay.rs)
- License: [LICENSE](../../../LICENSE)
