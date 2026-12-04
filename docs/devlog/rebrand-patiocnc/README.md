# Devlog: rebranding the fork to PatioCNC

The sprint that rebrands this fork from **PutiaCNC** to **PatioCNC** so it is clearly distinct from upstream `tonyrh/putiacnc`, installs cleanly side by side without config, binary or file-association collisions, and ships under its own identity before the first public release tag. GPL-3.0-or-later licensing and upstream attribution to `tonyrh/putiacnc` stay intact everywhere.

The rename is split into seven gated phases so mechanical renames, file-format cutover, golden-snapshot header updates, packaging/CI changes, visual assets, and the final GitHub repository rename each land and verify independently.

**Status: proposed 3 Dec 2026 against `app-architecture` @ `fd73fbe`, spec ready, not started.** Three pre-start maintainer choices are flagged in [`spec.md`](spec.md#pre-start-decisions) with recommended defaults baked into the phase plans.

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| 0: guards and audit | Confirm pre-start decisions; add baseline leftover-`putia` audit allowlist and confirm clean baseline tests and zero release tags | | baseline CI green; decisions locked in `spec.md` | open |
| 1: crates, binaries and imports | Rename workspace crates (`patiocnc-core`, `patiocnc-gui`), binaries (`patiocnc`, `patio-gcode`, `patio-i18n`), all `putiacnc_core` imports, `CARGO_BIN_EXE_*` and lint path lists (`persist_lint.rs`, `app_lint.rs`) | | **zero golden changes**; `cargo test --workspace` and clippy green | open |
| 2: identity, config, formats and env vars | Rename `APP_ID` (`io.github.jelmerv.patiocnc`), `config_dir`, file formats and extensions (`"patio-cnc"`, `.patio`, `.patiomachine`, `"patio-cnc-tools"`, `"patio-cnc-toollibs"`, `.patio-recovery`), `libraries/*.json`, fixture project JSONs, and `PATIOCNC_*` env vars (`scenes.rs`, `shot.sh`, `shot-sweep.py`, `docs/testing.md`) | | **zero golden `.nc` changes**; `scenes_matches_testing_docs`, `walkthrough`, workspace tests and clippy green | open |
| 3: G-code headers, UI copy and translations | Update `(PatioCNC - <post>)` and `(Summary, written by PatioCNC)`, regenerate goldens in an isolated commit; update all GUI/core user strings (keeping upstream PutiaCNC attribution); run `patio-i18n extract` and sync `locales/it.json` | | golden diff contains **only** comment header lines; `tests/i18n.rs`, `tests/tx35.rs`, workspace tests, clippy and UI screenshots clean | open |
| 4: packaging, CI and docs | Rename `packaging/` files (`.desktop`, `.metainfo.xml`, MIME XML), update `build-appimage.sh`, `build-dmg.sh`, `install.sh`, `gui/build.rs`, `release.yml`, `screenshots.yml`, `.github/ISSUE_TEMPLATE/`, `about.hbs`, `THIRD-PARTY-LICENSES.txt`, `.gitignore`, `README.md`, `AGENTS.md`, `ARCHITECTURE.md`, `docs/*.md`, `docs/site/*.html` | | `desktop-file-validate`, `appstreamcli validate --no-net`, `tests/docs_links.rs`, workspace tests and clippy green | open |
| 5: visual branding | Replace/rename icons (`assets/patiocnc.svg`, `.ico`, PNG set), banners, favicons, social preview and refreshed `docs/site/` screenshots | | builds with new icons; About and main-window screenshots visually verified via `scripts/shot.sh`; `docs_links` green | open |
| 6: GitHub cutover and final sweep | Rename `JelmerV/putiacnc` → `JelmerV/patiocnc` on GitHub; verify update-checker and zsync URLs; run leftover-`putia` sweep (only attribution, `tests/data/tx35/` and historical `docs/devlog/` remain); dry-run `release.yml` | | leftover-`putia` sweep clean; release workflow builds all three platforms | open |

Next: phase 0 (lock pre-start decisions and run baseline audit).

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 3 Dec 2026 | proposed | Full rename (crates, binaries, env vars, formats, UI, packaging, repo) rather than UI-only | Leaves zero split-brain `putia`/`patio` identifiers in code, CLI or config; fork has already diverged from upstream |
| 3 Dec 2026 | proposed | Isolate G-code header comment change and golden regeneration into phase 3 alone | Keeps ~600 golden snapshot diffs trivial to audit line by line (comment header only), honouring `AGENTS.md` |
| 3 Dec 2026 | proposed | Strict format cutover (`"patio-cnc"` / `.patio` / `.patiomachine`) with clear refusal messages as default; optional `.putia` read-only import flagged for maintainer call | Matches `AGENTS.md` "no legacy readers" rule while noting the exact hook if upstream file migration is wanted |
| 3 Dec 2026 | proposed | Preserve GPL-3.0-or-later license, upstream `tonyrh/putiacnc` attribution, `tests/data/tx35/` reference fixtures, and historical `docs/devlog/` entries verbatim | Legal/ethical compliance under GPL-3.0, unchanged VCarve references, and honest project history |
| 3 Dec 2026 | proposed | Split visual branding (new icon/banners) into phase 5 | Code, packaging and tests do not block on artwork |

## Where the code lives

Filled in as phases land; the complete file-by-file inventory is in [`spec.md`](spec.md#detailed-inventory-by-subsystem).

## Open problems carried forward

None yet.
