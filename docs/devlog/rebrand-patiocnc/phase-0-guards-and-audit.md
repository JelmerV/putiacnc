# Phase 0: guards and audit

[Index](README.md) · next: [Phase 1](phase-1-crates-and-binaries.md)

Phase 0 locked the sprint's decisions with the maintainer, re-counted the inventory against today's `main`, recorded the
leftover-`putia` audit, confirmed a green baseline and zero release tags, and added the brand assets the maintainer supplied. No
code changed: the diff is `docs/` and the new `assets/brand/` folder, so no golden file and no test can move
(`git diff --stat a3e2835 -- src gui tests` is empty).

## What moved where

- `assets/brand/` (new): the brand as delivered and as vectors. See its [README](../../../assets/brand/README.md).
  - `reference/brand-guidelines.webp`, `reference/brand-overview.webp`, `reference/logo-transparent.webp`: the three images the
    maintainer supplied, unchanged.
  - `patiocnc-mark.svg`, `patiocnc-mark-reversed.svg`, `patiocnc-icon.svg`, `patiocnc-logo.svg`, `patiocnc-logo-reversed.svg`,
    `patiocnc-logo-compact.svg`: vector versions, written by `tools/gen_logos.py`.
  - `patiocnc.css`: the canonical palette and type as CSS custom properties.
- [`spec.md`](spec.md): locked decisions D1–D8 with the detail of D2 (legacy-name rules L-PUTIA-01…07) and D5 (config-folder
  import); inventory re-counted at `a3e2835` with the surfaces added since `fd73fbe`; phases 1, 2, 4 and 5 amended; new phase 7
  (app theme and fonts); roadmap, risks and decisions updated.
- [`README.md`](README.md), [`../README.md`](../README.md), [`../rust-modernization/phase-ledger.md`](../rust-modernization/phase-ledger.md):
  status and decisions.

## Decisions / deviations from the spec

Asked and answered on 10 Dec 2026:

| # | Question | Answer |
|---|---|---|
| D1 | Name | PatioCNC (as proposed) |
| D2 | Upstream / legacy files | Import, by a direct translation to the current format, in one step at load; saving only ever writes the current format. **Not** the proposed strict cutover. |
| D3 | Scope | Full rename (as proposed) |
| D4 | Which of the two supplied palettes | The brand guidelines sheet (Deep Machine Green, Petrol, Jade, Warm Light, Slate) |
| D5 | The old config folder | Silent automatic import on first start |
| D6 | App colours | Brand palette by default, desktop accent as a Preferences choice |
| D7 | App fonts | Bundled Inter and IBM Plex Mono by default, desktop fonts as a Preferences choice |
| D8 | Timing | Phases 1–4 right after phase 0, before rust-modernization R2.1a |

Decided here, within those answers (each recorded in the README's Decisions and open to revisiting):

- D2 applied to file names: Save on a project opened from `.putia` acts as Save As with `<stem>.patio` suggested, so an old
  file is never overwritten with the new format.
- The legacy translation is a table of old names in the persistence compat stage, with `compat(L-PUTIA-xx)` markers and
  `docs/legacy.md` rows, matching the R2.4 persistence plan (`../rust-domain-model/persistence-inventory.md`, slices 8.1–8.2).
  It translates names only; pre-0.8.0 shapes keep their current refusals, so `AGENTS.md` gets one named exception, not a
  general change.
- The config import reuses the setup backup's staged restore and is skipped whenever `PATIOCNC_CONFIG_DIR` is set (tests,
  `shot.sh`, CI).
- The `.desktop` file lists the old MIME type without defining it, so PatioCNC appears under *Open with* for `.putia` files
  where PutiaCNC is installed without taking the default.
- The WiX installer gets a new `UpgradeCode`.
- Phase 1 must also rename the package and binary names in `ci.yml`, `.github/ci/summarize-tests.py`, the other workflows,
  `scripts/agent-setup.sh` and the agent commands in `AGENTS.md` / `docs/testing.md` / `docs/engineering/`, or the required
  CI check and the agent loop break.
- The audit command gains `--hidden --glob '!.git/**'`: without it `rg` skips `.github/`.

The vector logos are a redraw, not a trace: the mark was measured from `logo-transparent.webp` and put on a grid (45°
chamfers, the triangle aligned with the P's top and right edges, a 34-unit gap); the wordmark is Manrope ExtraBold and the
tagline Manrope Medium, outlined. Side by side with the supplied raster they match in proportion and weight. After review the
maintainer asked to keep a detail the redraw had lost: the inside corners are filleted as a router would cut them
(`reference/fillet-sketch.png`). The generator now rounds every inside corner (the counter's five and the stem/bowl corner) with
one radius, `TOOL_R = 20` on the 401 × 478 grid, and leaves the outside corners and the triangle sharp.

## Gate: what was run

All on `a3e2835` (the branch's base; phase 0 changes no code, so the result holds for the phase 0 commit too):

- `git tag -l`: empty. No release has shipped, so no `CHANGELOG.md` migration line is needed.
- `bash scripts/agent-setup.sh`, then `cargo test --workspace --locked`: **1,606 passed, 0 failed, 18 ignored** (the ignored
  tests are the stress, fuzz and benchmark tests `AGENTS.md` lists as optional).
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- Leftover-`putia` audit (the spec's command with `--hidden`): **908 files, 4,207 matching lines** at baseline. Phase 6 must bring
  this down to the allowlist.
- The SVGs were rendered in headless Chromium next to the supplied logo and inspected (light and dark backgrounds, the icon at
  256, 64, 32 and 16 px).
- After the doc edits: `cargo test --test integration docs_links::` (the relative links and anchors in the changed Markdown).

Skipped: `cargo nextest run` (no code changed; `cargo test --workspace` covers the same tests).

## Open problems

- At 16 px the P's counter nearly closes; phase 5 checks the small PNGs by eye and may need a hinted 16/24 px variant.
- The supplied overview sheet shows an app mock-up with a different layout (left tool rail, Design / Toolpaths / Simulate /
  Manufacture tabs). Phase 7 takes only colours and fonts from it; the layout is not part of this sprint.
- Fonts are not in the repository yet: phase 7 adds Inter and IBM Plex Mono (OFL) with their licence files. Manrope is only
  needed to regenerate the logo SVGs.

## Traps for the next phase

- Phase 1 renames binaries that `ci.yml` names (`--bin putia-gcode --bin putia-i18n`, `--bin putiacnc`, `-p putiacnc-gui`) and
  that `.github/ci/summarize-tests.py` matches by prefix: change them in the same PR.
- `AGENTS.md` and `docs/testing.md` give the commands agents run; update their package and binary names in phase 1, the prose
  in phase 4.
- `assets/brand/` names PutiaCNC only in its attribution sentence (README, "Use"); add that line to the audit allowlist, and keep every other `putia` out of the folder.
