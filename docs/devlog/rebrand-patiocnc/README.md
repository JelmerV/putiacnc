# Devlog: rebranding the fork to PatioCNC

The sprint that rebrands this fork from **PutiaCNC** to **PatioCNC** so it is clearly distinct from upstream `tonyrh/putiacnc`, installs cleanly side by side without config, binary or file-association collisions, and ships under its own identity before the first public release tag. GPL-3.0-or-later licensing and upstream attribution to `tonyrh/putiacnc` stay intact everywhere.

The rename is split into eight gated phases so mechanical renames, file-format cutover with legacy import, golden-snapshot header updates, packaging/CI changes, visual assets, the GitHub repository rename, and the app's new theme and fonts each land and verify independently.

**Status: phase 0 done 10 Dec 2026 (PR #103); phases 1–4 implemented 10 Dec 2026 in one PR on `ca92cd4`: the code, formats, G-code, UI, packaging and docs say PatioCNC, and PutiaCNC's files and config folder are imported (D2, D5). Phases 5–7 open.**

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| [0: guards and audit](phase-0-guards-and-audit.md) | Lock decisions D1–D8; re-count the inventory; record the leftover-`putia` audit; confirm baseline tests and zero release tags; add the brand assets (`assets/brand/`) | | baseline CI green; decisions locked in `spec.md` | done |
| [1: crates, binaries and imports](phase-1-crates-and-binaries.md) | Rename workspace crates (`patiocnc-core`, `patiocnc-gui`), binaries (`patiocnc`, `patio-gcode`, `patio-i18n`), all `putiacnc_core` imports, `CARGO_BIN_EXE_*` and lint path lists (`persist_lint.rs`, `app_lint.rs`) | | **zero golden changes**; `cargo test --workspace` and clippy green | implemented |
| [2: identity, config, formats and env vars](phase-2-identity-formats-and-import.md) | Rename `APP_ID` (`io.github.jelmerv.patiocnc`), `config_dir`, file formats and extensions (`"patio-cnc"`, `.patio`, `.patiomachine`, `.patiobackup`, `"patio-cnc-tools"`, `"patio-cnc-toollibs"`, `.patio-recovery`), `libraries/*.json`, fixture project JSONs, and `PATIOCNC_*` env vars; **import of every PutiaCNC file by a single-step translation at load (D2) and a one-time silent import of the old config folder (D5)** | | **zero golden `.nc` changes**; compat tests; `scenes_matches_testing_docs`, `walkthrough`, workspace tests and clippy green | implemented |
| [3: G-code headers, UI copy and translations](phase-3-gcode-headers-and-ui-text.md) | Update `(PatioCNC - <post>)` and `(Summary, written by PatioCNC)`, regenerate goldens in an isolated commit; update all GUI/core user strings (keeping upstream PutiaCNC attribution); run `patio-i18n extract` and sync `locales/it.json` | | golden diff contains **only** comment header lines; `tests/i18n.rs`, `tests/tx35.rs`, workspace tests, clippy and UI screenshots clean | implemented |
| [4: packaging, CI and docs](phase-4-packaging-ci-and-docs.md) | Rename `packaging/` files (`.desktop`, `.metainfo.xml`, MIME XML, Flatpak manifest, WiX installer with a new `UpgradeCode`), update `build-appimage.sh`, `build-dmg.sh`, `install.sh`, `gui/build.rs`, `release.yml`, `screenshots.yml`, `.github/ISSUE_TEMPLATE/`, `about.hbs`, `THIRD-PARTY-LICENSES.txt`, `.gitignore`, `README.md`, `AGENTS.md`, `ARCHITECTURE.md`, `docs/*.md`, `docs/site/*.html` | | `desktop-file-validate`, `appstreamcli validate --no-net`, `tests/docs_links.rs`, workspace tests and clippy green | implemented |
| 5: visual branding | Icons (`assets/patiocnc.svg`, `.ico`, PNG set) from `assets/brand/patiocnc-icon.svg`, banners, favicons, social preview, site styles from `assets/brand/patiocnc.css`, refreshed `docs/site/` screenshots | | builds with new icons; About and main-window screenshots visually verified via `scripts/shot.sh`; `docs_links` green | open |
| 6: GitHub cutover and final sweep | Rename `JelmerV/putiacnc` → `JelmerV/patiocnc` on GitHub; verify update-checker and zsync URLs; run leftover-`putia` sweep (only attribution, `tests/data/tx35/` and historical `docs/devlog/` remain); dry-run `release.yml` | | leftover-`putia` sweep clean; release workflow builds all three platforms | open |
| 7: app theme and fonts | Brand palette (D4) as the default accent and surfaces, bundled Inter and IBM Plex Mono as the default fonts, Preferences opt-outs for desktop accent and fonts (D6, D7) | | light/dark screenshots inspected; contrast test; i18n, workspace tests and clippy green | open |

Next: phase 5 (visual branding) and phase 7 (theme and fonts), in either order; phase 6 (GitHub rename) after them.

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 3 Dec 2026 | proposed | Full rename (crates, binaries, env vars, formats, UI, packaging, repo) rather than UI-only | Leaves zero split-brain `putia`/`patio` identifiers in code, CLI or config; fork has already diverged from upstream |
| 3 Dec 2026 | proposed | Isolate G-code header comment change and golden regeneration into phase 3 alone | Keeps ~600 golden snapshot diffs trivial to audit line by line (comment header only), honouring `AGENTS.md` |
| 3 Dec 2026 | proposed | Strict format cutover (`"patio-cnc"` / `.patio` / `.patiomachine`) with clear refusal messages as default; optional `.putia` read-only import flagged for maintainer call | Matches `AGENTS.md` "no legacy readers" rule while noting the exact hook if upstream file migration is wanted |
| 3 Dec 2026 | proposed | Preserve GPL-3.0-or-later license, upstream `tonyrh/putiacnc` attribution, `tests/data/tx35/` reference fixtures, and historical `docs/devlog/` entries verbatim | Legal/ethical compliance under GPL-3.0, unchanged VCarve references, and honest project history |
| 3 Dec 2026 | proposed | Split visual branding (new icon/banners) into phase 5 | Code, packaging and tests do not block on artwork |
| 10 Dec 2026 | 0 | D1 PatioCNC; D3 full rename (as proposed) | Confirmed by the maintainer |
| 10 Dec 2026 | 0 | **D2: import legacy formats and file names by a direct single-step translation to the current format at load; saving only ever writes the current format** (replaces the 3 Dec strict-cutover default) | PutiaCNC users keep their files; the translation lives in one place, the persistence compat stage, as the app-architecture plans put it |
| 10 Dec 2026 | 0 | D5: the old config folder is imported silently on first start; the old folder is never changed | No setup step for existing users; upstream data goes through the same loaders and refusals |
| 10 Dec 2026 | 0 | D4: the brand guidelines sheet's palette is canonical | It is the detailed sheet and matches the delivered logo |
| 10 Dec 2026 | 0 | D6, D7: brand palette and bundled Inter / IBM Plex Mono by default, desktop accent and fonts as Preferences choices; new phase 7 | The app should look like the brand; the GNOME-native look stays one click away |
| 10 Dec 2026 | 0 | D8: phases 1–4 right after phase 0, before R2.1a | The crate rename touches every GUI file; landing it first keeps later sprints conflict-free |
| 10 Dec 2026 | 0 | Save of a project opened from `.putia` acts as Save As with `<stem>.patio` suggested; the old file is never overwritten | Follows from D2 ("saving only ever stores the current format") applied to file names; open to revisiting |
| 10 Dec 2026 | 0 | The WiX installer gets a new `UpgradeCode` | Zero releases, so nothing to upgrade; a PatioCNC MSI must never remove a PutiaCNC install |
| 10 Dec 2026 | 1–4 | Phases 1–4 land as one PR, a commit per phase (3 split into 3a goldens and 3b text) | Asked by the maintainer; the commits keep each phase's diff auditable on its own |
| 10 Dec 2026 | 2 | `.patiocnc` is not a file type: only `.putia` and `.putiacnc` are read as old projects | No program ever wrote `.patiocnc` |
| 10 Dec 2026 | 2 | The config import is a staged copy through the loaders, renamed into place, not a backup restore | Atomic; files the loaders refuse are named in the banner instead of copied |
| 10 Dec 2026 | 3 | The engraved "PutiaCNC" of the sample projects changes in phase 5, not 3 | It changes geometry and goldens, and the screenshots that show it are phase 5's |
| 10 Dec 2026 | 3 | `locales/it.json`: renamed keys moved by hand, no `sync` | `sync` would add ~70 untranslated keys that predate the sprint |

## Where the code lives

Filled in as phases land; the complete file-by-file inventory is in [`spec.md`](spec.md#detailed-inventory-by-subsystem).

- Brand assets (phase 0): [`assets/brand/`](../../../assets/brand/README.md): the supplied reference sheets, the vector mark,
  app icon and logos, `patiocnc.css` tokens, and `tools/gen_logos.py`, which writes the SVGs.
- PutiaCNC names (phase 2): [`src/legacy.rs`](../../../src/legacy.rs), the one table of old format tags and file names and
  the first-start config import; rows in [`docs/legacy.md`](../../legacy.md); tests in
  [`tests/legacy_names.rs`](../../../tests/legacy_names.rs) with fixtures in `tests/fixtures/putiacnc/`.
- Config folder: `src/machines/store.rs` (`config_dir`, `config_dir_named`); the first-start banner in `gui/src/toolmgr.rs`.
- Packaging (phase 4): `packaging/io.github.jelmerv.patiocnc.*`, `packaging/patiocnc-project.xml`,
  `packaging/windows/patiocnc.wxs`.

## Open problems carried forward

- The new legacy-import banner strings are untranslated in Italian (phase 3 log).
- Icon file names (`assets/putiacnc.*`, `assets/icons/putiacnc-*.png`) and the engraved sample text wait for phase 5.
- AGENTS.md's cloud setup line names the checkout folder `patiocnc`, true only after the repo rename (phase 6).
