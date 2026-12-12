# Phase 7: the application styling system, brand theme and fonts

[Index](README.md) · previous: [Phase 5](phase-5-visual-branding.md)

The app now wears PatioCNC: one styling system in `gui/src/theme/` turns the five palette colours into semantic tokens for
light and dark, hands them to egui once (`apply_style`), and ships Inter and IBM Plex Mono inside the binary. *Preferences →
Appearance* gives the desktop look back with two choices (D6, D7). The header bar, About and the Setup welcome show the mark.
The layout, the interaction model and CAM are unchanged: no file in `src/` or `tests/` changed, and no golden file.

Built on the phase 5 branch (`ai/upbeat-mendel-ycfpkz`, PR #105, which targets the phases 1–4 branch of PR #104).

## What moved where

`gui/src/theme.rs` became a folder; `Theme`, `for_mode`, `apply_style`, `apply_fonts` and the desktop reading stay the entry
points.

| File | What it holds |
|---|---|
| `theme/mod.rs` | `Theme` (`dark`, `desktop_accent`, `size`, `colours`), the desktop reading (gsettings, the portal, fontconfig), `for_mode` with `PATIOCNC_THEME` and `PATIOCNC_COLOURS` |
| `theme/tokens.rs` | `palette` (Carbon, Petrol, Jade, Mist, Canvas); `Colours` (PatioCNC, Desktop); `Tokens`, the semantic roles for each mode and colour choice; `Status`, the functional status hues; `ink_on`, `best_ink`, WCAG `contrast` |
| `theme/style.rs` | the scales (`space`, `radius`, `stroke`, `icon`, `CONTROL_HEIGHT`); `apply_style`, which maps the tokens to `Visuals` and the type roles to `TextStyle`s and stores the tokens in the context; `tokens(ctx)` for code without the app at hand |
| `theme/fonts.rs` | the bundled fonts, the desktop fonts (the fontconfig path as before), the named families `medium` and `semibold`; `apply_fonts` with `PATIOCNC_FONTS` |
| `theme/viewport.rs` | the drawing's and the 3D view's functional colours (grid, materials, shape idle/selected, rapids, HUD, `op_color`), values unchanged; the grid takes the brand neutrals with the PatioCNC colours |
| `theme/mark.rs` | the mark: a white mask of the P tinted by a theme colour, and its Jade corner drawn as a triangle |
| `colour_lint.rs` | the guard (below) |

### Tokens

Semantic roles (names as in `assets/brand/patiocnc.css`): `surface_{window,panel,raised,sunken,faint}`, `scrim`,
`text_primary`, `fade` (what egui greys out towards: secondary text and disabled widgets are half way to it), `text_on_accent`,
`line_{subtle,strong}`, `accent`, `selection_bg`, `focus`, `control_{rest,hover,active}`, `error`, `warning`, `success`,
`info`, `attention`, `brand_fill`, `text_on_brand`.

| Role | Light, PatioCNC | Dark, PatioCNC |
|---|---|---|
| window / panel / raised / sunken | Canvas `#F6F8F7` / `#EBF0EE` / white / white | Carbon `#182321` / `#1D2A27` / `#22312E` / `#121B19` |
| text / secondary | Carbon / `#646F6C` (4.5:1 on panel, 4.9:1 on Canvas) | Canvas / 5.5:1 |
| accent, selection, focus | Petrol (7.3:1 on Canvas) | Jade, Carbon text on it |
| control outline (`line_strong`) | `#768983` (3.2:1 on panel) | `#6B857F` |
| controls rest / hover / pressed | `#E4EBE8` / Mist / `#CDD8D4` | `#2E403B` / `#364A45` / `#3F544E` |
| brand panel | Petrol, Canvas text | Petrol, Canvas text |

*Colours: Desktop* reproduces the look before the rebrand value for value (the grey surfaces and the desktop's accent), with
`text_on_accent` computed from the accent. The status hues are the same with either choice.

Component states map onto egui's `Visuals`: `inactive` (rest: control fill, `line_strong` outline), `hovered`, `active` (pressed
**and keyboard focus**: egui draws a focused widget with `active`, so it gets the 1.5 px focus ring in the accent), `open`;
selected items use `selection` (accent fill, `text_on_accent`); disabled widgets and weak text fade towards `fade`; error and
warning text use `error_fg_color` / `warn_fg_color`. Radii: 5 px controls and cards, 8 px windows and menus, 3 px check boxes.

### Type

Body Inter Regular, buttons Inter Medium, headings Inter Semibold (1.15 × the body size), small 0.85 ×, monospace IBM Plex Mono
0.95 ×; sizes stay relative to the desktop's font size. With *Use desktop fonts* the named families point at the desktop's UI
font, so nothing else changes. The fonts: Inter 4.001 Regular, Medium and SemiBold (static TTFs from the rsms/inter v4.1
release, `extras/ttf`), IBM Plex Mono 2.3 Regular (google/fonts `ofl/ibmplexmono`), with their OFL texts, in `assets/fonts/`.
Their licences are in `about.hbs`, `THIRD-PARTY-LICENSES.txt` (which the packages ship) and About → Notices.

### Widgets moved onto the tokens

- Text on the accent: white became `selection.stroke` (`text_on_accent`) in icon buttons, row toggles, the tool and machine
  lists, the zoom card, check boxes, the primary buttons of the Save-changes, update, tour and Setup windows, the view cube and
  the Setup tiles (white on Jade is 2.5:1).
- Status: the attention amber (`csd.rs`, export summary), success green (`panels/mod.rs`, `toolmgr.rs`, Setup's last step),
  the banner signs (`msg.rs`: the sign's ink is black or white for the hue), error and warning labels (`trace.rs`, `text.rs`,
  `model3d.rs`, `picrelief.rs`) and `msg::colour` all come from `theme::status`.
- Scrims (`commands.rs`, `recovery.rs`, `setup.rs`, `tour.rs`) use `tokens.scrim`; the time window's waits row uses weak text;
  the flag frame uses `line_strong`; text on an operation's colour takes `best_ink`.
- Setup's welcome panel: the old blue (`#2563D6`) is `brand_fill` with the mark; its line is the tagline. The About window
  shows the mark at 64 px and "Design and CAM software for CNC routers. From design to machining." (fork line unchanged).
  The header bar draws the mark (20 px) at its left edge.

### The guard

`colour_lint::interface_colours_come_from_the_theme` counts the literal colours (`Color32::from_rgb(0x…`, `from_rgba_*`,
`from_gray` with numbers; test modules left out) of every file outside `theme/` and fails on any file over its allowance. The
allowlist is the inventory's exceptions, each with its reason:

| File | Literals | Why they stay |
|---|---:|---|
| `canvas/render.rs` | 17 | the drawing's functional colours: cut sides, lead-ins, tabs, warnings on the sheet |
| `view3d.rs` | 13 | the 3D preview's functional colours: cuts, rapids, the tool, markers |
| `canvas/rulers.rs`, `canvas/measure.rs` | 2, 2 | guide lines and the measuring tape on the drawing |
| `checkui.rs` | 1 | the warning marker in the 3D view |
| `trace.rs`, `picrelief.rs` | 3, 1 | outlines over a picture; the wood a relief is previewed on |
| `panels/flutecard.rs`, `setup.rs` | 4, 3 | pictures of real things: a cutter in wood, a wooden ruler and sheet |
| `widgets.rs` | 4 | the language flags |

Counting test modules too, 77 literal colours sat outside `theme.rs` in 19 files before the phase, and 52 in 12 now; the
lint, which leaves test modules out, sees 50 in the 10 listed files. A test also keeps the lint
honest (a literal is seen, a computed colour and a test module are not), and it asks for a lower count when a file loses one.

## Tests added

- `theme::tokens::tests::text_and_controls_have_enough_contrast_in_every_mode`: for light and dark, PatioCNC and Desktop, body
  text and the five status hues reach 4.5:1 on window, panel, raised, sunken and control surfaces; selected text and brand-panel
  text on their fills (4.5:1, or 3:1 on a desktop accent of any colour); with the PatioCNC colours secondary text and accent text
  4.5:1 and control outlines and the focus ring 3:1.
- `jade_is_not_text_on_light_surfaces`, `the_desktop_choice_keeps_the_desktop_accent_and_the_old_greys`,
  `text_on_any_desktop_accent_is_readable`, `the_colour_setting_reads_and_writes_the_same_words`,
  `the_palette_matches_the_brand_css` (the five constants equal `--patio-*` in `assets/brand/patiocnc.css`).
- `theme::fonts`: every symbol the interface draws is in all four families of both font sets; every string of
  `locales/it.json` has glyphs in the bundled fonts; the bundled fonts come first; the OFL texts are in the notices.
- `theme::style::tests::the_style_uses_the_tokens`, `theme::mark::tests::the_masks_decode_white_in_the_marks_proportions`,
  `theme::tests::the_colour_choice_decides_the_accent`.
- `colour_lint` (two tests, above).

## Decisions / deviations from the spec

- **Accessibility moved some values.** Light warning text `#D35400` (3.6:1) became `#A84500`; light success `#276E2C`; dark
  error `#FF8670`; the light attention amber `#B58300` (2.9:1, used as text in the export summary) became `#8A6200`. The fade
  target is chosen so egui's weak text reaches 4.5:1 (it was 2.9:1 on the old light theme).
- **Text on a desktop accent** is white while it reaches 3:1 (as desktops draw it; it sits on fills of large or bold text),
  else black; text on a data colour (an operation's) takes whichever contrasts more. The spec asked for "whichever contrasts
  more" everywhere: on GNOME's blue that gives black, which no desktop does.
- **Headings are Inter Semibold**, not Manrope: Manrope is the brand's display face for the wordmark and the website; the app
  bundles only the UI and code faces the spec's step 2 lists (D7), and its headings are only 15 % larger than body text.
- **Numeric fields stay proportional.** G-code and the mono roles use IBM Plex Mono; number fields keep Inter, because Plex
  Mono is wider and the dense rows (operation cards, the stock panel) would clip.
- **The viewport colours were not moved into `theme::viewport`** where they are computed in place (`canvas/render.rs`,
  `view3d.rs`, …): they are allowlisted in the lint instead, so this phase did not touch drawing code. `viewport.rs` holds the
  ones `Theme` already provided. Shape-selected against operation colour 0 and the selection outline against the wood materials
  were checked in the screenshots: unchanged colours, no clash with Petrol or Jade.
- **Icons** keep their tints (the inactive foreground, the selection ink when on); one radius token for icon buttons. A
  per-context icon size pass (step 5) is left for a later change: it moves layout, which this phase kept still.
- **Component tokens are egui's `Visuals` slots** (the spec's trap: egui 0.27 has no per-widget lookup), plus `tokens(ctx)` for
  the app's own painted widgets; there is no separate `button.primary.hover` table.
- *Colours: Desktop* keeps the brand's mark in the header bar and About: it is identity, not chrome.
- The setting is `colours` (`"patiocnc"` or `"desktop"`) and `desktop_fonts` in `settings.json`; absent means PatioCNC and
  bundled fonts. `PATIOCNC_COLOURS` and `PATIOCNC_FONTS` override them for screenshots (documented in `docs/testing.md`).

## Binary size

`cargo build --release -p patiocnc-gui --locked`, Linux x86-64 (the release profile as configured):

| Build | Size |
|---|---:|
| before (phase 5, `66e8e77`) | 28,817,096 bytes (27.48 MiB) |
| after (`fd0f2a2`) | 30,289,688 bytes (28.89 MiB) |

The difference, 1,472,592 bytes (+5.1 %), is mostly the four fonts (1.38 MB) and the two mark masks (8 kB); the rest is code.

## Gate: what was run

On `fd0f2a2` (the code commits plus the docs; the result for this log's commit differs only in Markdown):

- `cargo nextest run --workspace --locked`: **1,629 passed, 18 skipped** (the 1,615 of phase 5 plus 14 new tests).
- `cargo test --workspace --locked --no-fail-fast`: every binary passes (core 746, integration 465, GUI 415, i18n 3, doc tests).
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `git diff --stat 66e8e77 -- src tests`: empty, so no golden file and no CAM code changed.
- `patio-i18n check it`: 0 stale, 0 wrong placeholders, 0 wrong plurals (the new strings are translated; 128 older ones were
  already untranslated).
- An earlier run on `0687bdc` failed one test, `docs_links`: two links in the spec still pointed at `gui/src/theme.rs`. Fixed in
  `fd0f2a2`.

Screenshots (`scripts/shot.sh` and the same launch with `xdotool` for the pointer and clicks, under Xvfb), each opened and
inspected, light and dark: Design, Operations, Export (3D at 60 %), an operation card with its Name field focused (focus ring
in the accent) and the next card hovered, the File menu, Preferences (the new Colours and Fonts rows), About, Setup's welcome,
the error banner; *Colours: Desktop* with *Use desktop fonts* in both modes; the Operations window at
`WINIT_X11_SCALE_FACTOR` 1.0, 1.5 and 2.0 (1354 × 800 logical, on a 2800 × 1700 screen). Two problems the screenshots showed were
fixed before the final run: the dark slider rail vanished on the dialog surface (dark control fills raised a step) and Setup's
unselected tiles were drawn in the fade colour (now the control fill).

## Deferred phase 5 screenshot refresh: done, in Inter Bold

The engraved "PutiaCNC" of the screenshot projects (`docs/screenshot-projects/sign-{mm,in}.project.json`) was set in
**E-SQUARE**, which is not on this machine, and the projects store only the outlines. On the maintainer's direction the word was
re-laid in **Inter Bold** (the brand typeface, phase 5) as "PatioCNC": a throwaway program laid it out with
`patiocnc_core::text::text_loops` with the group's own size and spacing, unchanged (size 20 mm in the mm project, 19.05 mm
in the inch one), centred it on the old text's box with the baseline where it was, and replaced the group's outlines, its name
("Text: PatioCNC") and its font ("Inter Bold"); the rest of each file is byte-for-byte the same. The word is 133.4 mm wide
(was 148.4). `patio-gcode` on both: exit 0, no notes (sign-mm 6339 lines, 25.9 min; sign-in 3940 lines, 18.6 min).

`.github/ci/capture-sign.sh` still set `PATIOCNC_VIEW`, which the three-step window no longer reads, so the pictures opened in
Design without the operations panel. It now sets `PATIOCNC_STEP=operations PATIOCNC_OP=1` (2D, dark) and
`PATIOCNC_STEP=export PATIOCNC_OP=2 PATIOCNC_PLAY=1.0` (3D, light, inches). Retaken and inspected:

- `docs/site/screenshot-2d.png` and `screenshot-3d.png`: `capture-sign.sh` under Xvfb (1920 × 1080, cropped to 1876 × 1077
  as before).
- `docs/images/appstream-2d.png`: `scripts/shot.sh -t dark -w 1600x900 -e PATIOCNC_STEP=operations -e PATIOCNC_OP=1` on
  `sign-mm`.

Still open, and why: the gallery's name plate and oval sign (`docs/site/gallery/`) come from the built-in samples through
`examples/gallery.rs`, whose text feeds the golden matrix and waits for a separately approved golden change; the demo video
and its poster are recorded by hand.

## Open problems

- The gallery pictures and the demo video (above).
- Icon sizes per context (spec step 5), and moving the drawing's computed colours into `theme::viewport` (step 6): both are
  layout or drawing changes left for a focused follow-up.

## Traps for the next phase

- egui panics on a `FontFamily::Name` it does not have. `apply_style` installs the bundled fonts on a context where
  `apply_fonts` never ran (tests), and code draws headings with `TextStyle::Heading`, never with the named family directly.
- egui greys out towards `noninteractive.weak_bg_fill` (`fade`), which is darker than a surface on light: do not paint a fill
  with it.
- `THIRD-PARTY-LICENSES.txt` has CRLF line endings in its crate part; append to it byte-wise, or regenerate it with
  `cargo about generate --workspace about.hbs`.
