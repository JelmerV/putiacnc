# Phase 5: visual branding and product positioning

[Index](README.md) · previous: [Phase 4](phase-4-packaging-ci-and-docs.md)

PatioCNC has its own icon set, banners, favicons and social preview, all generated from the approved mark by scripts in
`assets/brand/tools/`, in the palette the maintainer approved for this phase (D4 revised). The README, the website and the
packaging metadata introduce PatioCNC as a product of its own, with the fork comparison moved to a *Project origins*
section. The phase 7 spec is extended into an application styling system. No Rust source other than three icon paths changed,
and no test, golden file or CAM behaviour: `git diff --stat fc0eb75 -- src tests` is empty, and `gui/` changes only the
`include_bytes!`/`set_icon` paths in `about.rs`, `main.rs` and `build.rs`.

Built on the phases 1–4 branch (`rebrand-patiocnc/phases-1-4`, PR #104, at `fc0eb75`), which was not merged into `main` yet;
the PR for this phase targets that branch.

## Maintainer direction (11 Dec 2026)

Given with the phase prompt, and now part of the spec ([Phase 5](spec.md#phase-5-visual-branding-icon-banners-and-screenshots)):

- **Brand direction:** modern, professional, approachable design and CAM software for CNC routers, like contemporary creative
  and engineering software. Principles: precision, clarity, consistency, approachable professional capability. Tagline
  *From design to machining*.
- **Logo:** keep the approved P and the single-source generator; review alignment, clear space, wordmark proportions and
  small-icon legibility; refine only where needed.
- **D4 revised:** Carbon `#182321`, Petrol `#205C4E`, Jade `#45B892`, Mist `#DCE7E3`, Canvas `#F6F8F7`, superseding the
  colours read from the reference sheets. Petrol and Jade identify; Carbon, Canvas and derived neutrals carry the surfaces. No
  Jade small text on light.
- **Type:** Manrope Semibold headings, the outlined wordmark keeps its weight, Inter for UI and docs, IBM Plex Mono for
  G-code and numbers.
- **Product language:** the given introduction; factual; overview in design, toolpaths, simulation, manufacturing,
  extensibility; future goals apart; fork comparison out of the introduction. Repository description prepared for phase 6.
- **Phase 7:** a styling system on the existing egui theme, not a colour and font swap.
- Keep goldens, CAM behaviour, file compatibility and architecture unchanged.

## What moved where

Commits on this branch, in order:

1. **Brand sources** (`ce32558`, `assets/brand/`):
   - `tools/gen_logos.py`: the new palette; the alignment refinements below; hinted 16/24/32 px icons; a full-bleed square
     icon; a reversed compact lockup; the banners and the social preview as SVGs. Deterministic number formatting, fonts passed
     as arguments (Manrope for the lockups, Inter for the social-preview line).
   - `tools/export_rasters.py` (new): every PNG and ICO from the SVGs with cairosvg and Pillow, no time or text chunks.
   - `tools/preview_sheet.py` (new): `preview.png`, every asset on light and dark with the hinted icons enlarged.
   - `patiocnc.css`: the palette plus derived neutrals, radii, spacing and light/dark semantic tokens with their ratios.
   - `README.md`: brand direction, file table, regeneration steps with font hashes and tool versions, the mark's rules
     (fillets, lockups, clear space, small sizes, don'ts), palette with roles and a contrast table, typography, use.
2. **App icons** (`55e34bd`): `assets/patiocnc.svg`, `assets/patiocnc.ico` (16–256 px), `assets/icons/patiocnc-*.png` (16–512
   px); the `putiacnc` ones removed; paths updated in `gui/src/about.rs`, `gui/src/main.rs`, `gui/build.rs`,
   `packaging/build-appimage.sh`, `build-dmg.sh`, `build-msi.sh`, `install.sh` and the Flatpak manifest.
3. **Website** (`9c0dd15`): `docs/site/` banners, favicons, apple-touch icon, 192 px icon and social preview regenerated;
   `docs/site/patiocnc.css` (a copy of the brand CSS) replaces both pages' own blue palette; headings Manrope Semibold, body Inter,
   code IBM Plex Mono (named in the font stacks, not downloaded); the index copy and its feature cards rewritten.
4. **Product language** (`88ecca9`): `README.md` (tagline, the given introduction, *Overview* in five areas, a separate *Planned,
   not in the app yet* line, *Project origins* before the licence holding the former *What this fork adds* list unchanged);
   AppStream summary and description, `.desktop` Comment, WiX descriptions.
5. **Docs** (this log's commit): spec (D4, subsystem 5 and 7 tables, phase 5 direction and deferred list, phase 6 description,
   phase 7 rewritten, roadmap, decisions), this log, the sprint README, `docs/devlog/README.md`, the phase ledger, `CHANGELOG.md`.

## Brand review: what was refined and why

Measured on the generator's grid (the mark is 401 × 478 units):

| Item | Before | After | Why |
|---|---|---|---|
| Primary lockup, vertical | text block (wordmark cap top to tagline baseline) centred 34 units below the mark's centre | centred on the mark | the text sat visibly low beside the mark |
| Tagline, horizontal | its *F* stem 5.4 units left of the wordmark's *P* stem (advance boxes aligned) | stems aligned (side bearings taken into account) | optical left edge |
| Compact lockup | cap height centred 19 units low | baseline on the bowl's bottom edge (y 348): cap height centred within 3 units | ties the wordmark to a line of the mark |
| Icon, mark position | 6 units right of the box centre | 6 right, 7 down: a third of the way to the area centroid (28 left, 34 above the box centre at full scale) | the bowl and triangle make the mark top-heavy |
| Tagline colour on light | Jade (2.3:1 on Canvas) | Petrol (7.3:1) | Jade is never small text on light |
| 16, 24, 32 px icons | the 512 master scaled down: the counter nearly closed at 16 px, edges soft at 32 | separate drawings on the pixel grid; counter opened by about a pixel; triangle moved off the chamfer so a 1.4 px gap remains; mark 75 % of the tile at 16/24, 62 % at 32 | legibility where pixels are scarce |

Unchanged on purpose: the mark's outline, chamfers, triangle and `TOOL_R = 20` fillets; the wordmark (Manrope ExtraBold,
cap height 47 % of the mark, tracking −0.02) and tagline sizes; the mark-to-wordmark gap (90 units, 0.8 of the triangle). Clear
space is defined as one triangle width (115 units) and kept by the banners (38 px at their scale).

Colours: on light, P Petrol, wordmark Carbon, tagline Petrol; on dark, P and wordmark Canvas, tagline Jade (6.5:1 on Carbon).
The icon tile is Petrol (Canvas P 7.3:1, Jade triangle 3.2:1 against it). The banners are transparent so they sit on GitHub's
page colour in both schemes; the social preview is on Carbon.

## Decisions / deviations from the spec

- **Promotional screenshots and the engraved sample text are deferred to after phase 7** (step 4; the maintainer allowed this).
  The screenshots would have to be retaken when phase 7 changes the look. The spec's phase 5 lists the files: `screenshot-2d.png`
  and `screenshot-3d.png` (engraved "PutiaCNC" and the window title "Sign - PutiaCNC"), `docs/images/appstream-2d.png` (the
  same), `demo.mp4`/`demo-poster.jpg`, the gallery's name plate and oval sign.
- **The built-in samples keep the engraved "PutiaCNC"** (`src/sample.rs`, `examples/projects/oval-sign.project.json`): they
  feed `tests/golden/sample-name-plate/` and `sample-oval/`, and the maintainer kept goldens unchanged. Changing them is a
  separate change that regenerates those goldens with the reason in its commit message.
- **Hinted 32 px icon** in addition to the 16 and 24 px the phase 0 note expected: the scaled master was soft at 32 px.
- **Banners stay transparent** (as before), rather than the reversed lockup "on Deep Machine Green" the spec's table named.
  On GitHub the light and dark banners then sit on the page colour of each scheme.
- **The web fonts are named, not loaded**: no request to a font host from the page; with the fonts not installed, it falls back to
  the system font. Bundling fonts is for the app (phase 7).
- **The About window's tagline** ("A CNC toolpath studio for GRBL and Mach3 / LinuxCNC machines.") is app text with an Italian
  translation; it changes in phase 7, which reworks About anyway (step 8 there), not here.
- The site's analytics address (`putiacnc.goatcounter.com`) is an external account: left for phase 6.

## Gate: what was run

On `88ecca9` (the four asset/copy commits; the docs commit after it changes only Markdown, and `docs_links` was rerun on it):

- `cargo nextest run --workspace --locked`: **1,615 passed, 18 skipped**.
- `cargo test --workspace --locked` and `cargo clippy --workspace --all-targets --locked -- -D warnings`: see the PR (run on the
  final commit).
- Determinism: `gen_logos.py`, `export_rasters.py` and `preview_sheet.py` run twice; the SHA-256 of every SVG, PNG and ICO is
  unchanged. The ICOs hold the exact hinted bitmaps (pixel diff against the PNGs: none).
- `desktop-file-validate packaging/io.github.jelmerv.patiocnc.desktop`: clean. `appstreamcli validate --no-net` on the
  metainfo: passes (one info, `developer-info-missing`, as before).
- `git ls-files assets | grep putiacnc`: empty.
- Screenshots (`scripts/shot.sh`, `PATIOCNC_SHOW_ABOUT=1`, light and dark): the About window shows the new icon, crisp at its
  displayed size, with the fork line and upstream link intact. The window-chrome icon cannot be seen in a picture under Xvfb (no
  window manager draws it, and the app's own header bar has no icon), so it was read instead: the running window's
  `_NET_WM_ICON` (`xprop`) is 256 × 256 and identical to `assets/icons/patiocnc-256.png` in every row `xprop` printed (it cuts
  off the last 12 rows of a property that long).
- `preview.png` inspected: lockups on Canvas and Carbon, the banners at 480 px on `#ffffff` and `#0d1117`, the icons at 256,
  64, 48, 32, 24 and 16 px and enlarged 8×, on a dark and a light task bar, the social preview.
- The website rendered in headless Chromium in the light and dark colour schemes: banners, tokens, buttons and cards correct.
- `cargo test --test integration docs_links::` after every Markdown change.

## Open problems

- The deferred screenshots and sample text (above).
- The Italian translation of the About tagline when phase 7 changes it.

## Traps for the next phase

- Phase 7: take colours from `assets/brand/patiocnc.css` (the semantic tokens and their ratios), not from the reference images.
  The token names in the phase 7 spec mirror the CSS ones on purpose.
- Regenerate rasters with one cairo version: anti-aliased edge pixels differ between versions, which would show as a binary
  change to every PNG.
- Pillow's ICO writer resizes the largest image unless every size is passed in `append_images`.
