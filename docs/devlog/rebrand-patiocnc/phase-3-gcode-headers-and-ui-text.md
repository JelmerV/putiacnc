# Phase 3: G-code headers, UI text and translations

[Index](README.md) · previous: [Phase 2](phase-2-identity-formats-and-import.md) · next: [Phase 4](phase-4-packaging-ci-and-docs.md)

The programs PatioCNC writes, and everything it shows, carry the new name. Two commits:

- `286137f` (3a): the G-code header comment and the summary. Every built-in post's first comment is now
  `(PatioCNC - <post>)`, and the summary ends with `(Summary, written by PatioCNC)`. The 570 regenerated golden files differ
  **only** in those lines: `git diff --text -U0 ca92cd4 286137f -- tests/data tests/golden | grep -a '^[+-][^+-]' | grep -av 'PutiaCNC\|PatioCNC'`
  prints nothing (2,262 changed lines, every one a header or summary comment).
- `76c162f` (3b): the window title, menus, About, Setup, the tour, messages and hover texts; `locales/template.json`
  re-extracted and `locales/it.json` moved to the new keys (0 stale). No golden file changed.

## What moved where

- `src/toolpath/pipeline.rs`: `format!("PatioCNC - {}", post.name())`; `src/summary.rs`: the summary's last line;
  `src/post/mod.rs`: the `--check-post` test program's header ("PatioCNC - test program"). The comments in the built-in
  `post.toml` files name PatioCNC; their "byte for byte what PutiaCNC wrote" history lines stay, being history.
- `gui/src/` and `src/`: "PutiaCNC" → "PatioCNC" in every user-facing string, with these left as they are:
  - the fork credit and upstream link in `gui/src/about.rs` (`FORK_LINE`, `UPSTREAM_URL`);
  - the messages about files from "an older version of PutiaCNC" / "PutiaCNC older than 0.8.0", which name the program that
    wrote them;
  - the legacy import's messages and `compat(L-PUTIA-…)` comments;
  - the text engraved by the sample projects (`src/sample.rs`): changing it changes geometry and goldens, so it moves in
    phase 5 together with the screenshot projects and screenshots that show it.
- The repository URL is `https://github.com/JelmerV/patiocnc` in `gui/src/update.rs`, `gui/src/about.rs` (`REPO_URL`, pinned
  by the About test) and `gui/src/audit.rs`. GitHub forwards the old address once the repo is renamed (phase 6); until then
  the update check gets a 404 and says no release was found, which is also what it says today with zero releases.
- Hover texts for importing machines and backups: "… exported from PatioCNC (or PutiaCNC)"; their Italian translations added
  by hand.

## Decisions / deviations from the spec

- **Italian**: `patio-i18n sync it` was not run, because it would also add about 70 untranslated keys that were missing before
  this sprint. Renamed keys were moved by hand (`it.json` 0 stale). The new strings of the legacy banners (phase 2) are not
  translated yet, so Italian shows them in English.

## Gate: what was run

- 3a: `cargo test --test integration golden::` 63/63 after regeneration (`UPDATE_GOLDEN=1 UPDATE_SNAPSHOTS=1`); the golden
  diff audit above; `cli::`, `tx35::`, `replay::`, `spindle::`, `post_exports::`; `cargo test --lib post` (90); GUI `machmgr`
  (9). `docs/posts/authoring.md` and `docs/controllers.md` show the new header, so the `--check-post` doc test passes.
- 3b: GUI about/update/setup/audit/tour tests (27 pass, 1 ignored as before); `--lib` setupsheet/backup/machines/post (136);
  `tests/i18n.rs` 3/3; `cli::`, `tx35::`, `legacy_names::` (30); `cargo fmt --all -- --check`.
- `tests/data/tx35/` untouched (the VCarve reference output is VCarve's, not ours).

## Traps for the next phase

- Golden files are marked `-text`: audit their diff with `git diff --text`, or git shows "Binary files differ".
- Regenerating needs both `UPDATE_GOLDEN=1` (the matrix in `tests/golden`) and `UPDATE_SNAPSHOTS=1` (`tests/data`).
