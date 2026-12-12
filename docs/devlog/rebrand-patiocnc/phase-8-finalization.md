# Phase 8: finalization (workstreams A, B and D)

[Index](README.md) · previous: [Phase 7](phase-7-styling-system.md) · workstream C: [brand and public presentation](phase-8-finalization-brand.md)

A finalization pass over phases 5 and 7 before the GitHub cutover (phase 6). It covers four workstreams:

- **A, CI and correctness:** the CI formatting failure; contrast, focus, disabled states and font scaling.
- **B, component consistency:** reusable component variants, icon and button sizes, the remaining local overrides, and lints
  that keep them in place.
- **C, brand and public presentation:** in [its own log](phase-8-finalization-brand.md).
- **D, visual verification:** a development component gallery and a screenshot review across window sizes, themes, scales,
  font sizes and languages.

CAM behaviour, file formats and generated output are unchanged: `git diff 9079e40 -- tests` is empty, and no golden file,
fixture or test-data file changed. The layout and workflow of the workspaces were out of scope: the project tree, navigation,
operation editing, property inspector and simulation/export. What the review found there is proposed as a follow-up sprint,
[Workspace & Interaction Design](../workspace-interaction-design/spec.md) (U0–U5).

Commits on `ai/upbeat-mendel-ycfpkz` (PR #105):

| Commit | What |
|---|---|
| `07dd521` | `cargo fmt` on the eight GUI files phase 7 left unformatted: the failing CI *Rust formatting* job |
| `1f4a525` | Contrast, focus ring, scales, component variants, call-site migration, the stricter colour lint and the style lint |
| `66cdd07` | The component gallery |
| `95be156`–`534e52c` | Workstream C (its own log) |
| `8c46106` | Panels, number fields and operation card headers follow a larger UI font |
| `644fa63` | `PATIOCNC_HIDE=step` and `scripts/gallery-thumb.py`: gallery thumbnails without the step highlight |
| `f1e0b85` | A new demo video and poster |
| `ba9fb35` | Site and AppStream screenshots retaken on the final GUI |
| `1fc9de5` | Two faults the sweep found: visible slider rails (`components::slider`, lint) and the split's orientation combo clear of the view toggles |

## A: contrast, focus, disabled states and font scaling

### Text on accent surfaces: 4.5:1 everywhere

Phase 7 asked 4.5:1 of body text on surfaces, but only 3:1 of text on the accent. With *Colours: Desktop* it took the
desktop's accent as it came, so white text on GNOME's blue measured 3.77:1 and on KDE's 2.49:1.

- `TEXT_CONTRAST = 4.5` applies to every text pair: body, weak, link and status text on every surface, and the text on the
  selection, the main button and the brand fill.
- `ink_on(c)` gives white when white reaches 4.5:1 on `c`, and black otherwise. One of the two always reaches at least 4.58:1.
- `accent_fill(accent)` returns a fill and its ink for desktop accents. If white already reaches 4.5:1 the accent is used as it
  is. Otherwise it is darkened in 1 % steps, up to 25 %, until white does. Past 25 % it would no longer look like the
  desktop's colour, so the accent keeps its own colour with black text instead.
- `accent_text`: the accent used as text (links) is checked against three surfaces of each theme. On the desktop surfaces
  (`DESKTOP_LIGHT_SURFACES`, `DESKTOP_DARK_SURFACES`), it is moved towards black or white until it reaches 4.5:1 on all three.
  `hyperlink_color` uses it.

| Desktop accent | Measured white text | Result |
|---|---:|---|
| GNOME blue `#3584E4` | 3.77:1 | `#3077CD`, white (10 % darker) |
| GNOME teal `#2190A4` | 3.76:1 | `#1D8092`, white (11 %) |
| GNOME yellow `#C88800` | — | `#9E6B00`, white (21 %) |
| KDE blue `#3DAEE9` | 2.49:1 | unchanged, black text |
| KDE `#1D99F3` | — | `#177AC2`, white (20 %) |
| Purple `#9141AC` | ≥ 4.5 | unchanged, white |

The brand colours were already above the floor: Canvas on Petrol is 7.29:1, and Carbon on Jade is 6.55:1.

Tests in `theme::tokens`:
- every pair above, in all four modes;
- links on three surfaces;
- `text_on_any_desktop_accent_is_readable`, which sweeps a grid of colours plus the GNOME and KDE accents;
- the desktop mode's selection is exactly `accent_fill(accent)`.

### Control fills

The light theme's rest, hover and pressed fills differed by too little: hover was hard to see in the gallery. Mist is now
the hover fill.

| | Light (phase 7 → 8) | Dark (phase 7 → 8) |
|---|---|---|
| rest | `#E4EBE8` → `#EDF2F0` | `#2E403B` (unchanged) |
| hover | Mist (unchanged) | `#364A45` → `#3A4F4A` |
| pressed | `#CDD8D4` → `#C9D6D1` | `#3F544E` → `#465C56` |

### Focus

egui outlines a focused `TextEdit` with `selection.stroke`, the colour of text *on* the accent. On a white field that ring
is white, so in the light theme a field being typed in looked the same as one that was not. `csd::focus_ring` now draws a
focus ring on a focused text field, from the mouse as well as the keyboard, around its rect:
- in the `focus` token;
- `stroke::FOCUS` wide;
- `radius::M` corners;
- clipped so that it does not spill into neighbours.

Other widgets keep the keyboard-only ring, now in the same colour.

Test: `csd::tests::a_focused_field_gets_the_focus_ring`.

### Disabled states

Disabled icons were drawn at 35 % opacity, which on dark surfaces nearly disappeared. They now use egui's `gray_out`, the
same treatment as disabled text (`icons.rs`). The existing `disabled_lint` still requires a reason on every disabled
control. The gallery shows the Disabled column for every control.

### Font scaling

`PATIOCNC_FONT_SIZE=<px>` (for screenshots and tests; listed in `docs/testing.md`) sets the body size. What follows it:

- `style::control_height(size) = max(28, round(1.9 × size))` sets `interact_size.y` and the scroll handle. Buttons and fields
  grow with the text instead of clipping it. Test: `style::tests::controls_follow_the_font_size`.
- `theme::text_scale(ctx)` is the body size over the default 14.67 px, clamped to 1.0–1.5. It scales:
  - the side panels (`left_w`, `right_w` in `main.rs`, also used by `csd::fit_panels`);
  - the number fields (`widgets::num_with`, which multiplies the width the caller asks for).
- Operation card headers take their height from the body and small text sizes (at least 40 px).
- Hardcoded font sizes in setup, the header bar, dialogs, tour, shortcuts, operations, About, the zoom card and the view cube
  now come from the type scale (`theme::font(ctx, type_scale::…)`).

At 18 px the screenshot before `8c46106` showed a clipped header, tiny number fields and an overflowing right panel. After it,
everything fits in a 1920-wide window. In a 1500-wide window the right panel hides, as `fit_panels` decides for any window
narrower than the canvas plus both panels.

## B: component consistency

### Scales

`gui/src/theme/style.rs`:

| Scale | Values | Used by |
|---|---|---|
| `icon::` | `TOOL` 16 px, `HEADER` 20 px; fractions of the button side `LARGE` 1.0, `MEDIUM` 0.72, `SMALL` 0.6, `INLINE` 0.44; `for_button(side)` | every `paint_icon` call; `icons::button_impl` picks the tier from the button size |
| `button::` | `LARGE` 36, `MEDIUM` 26, `SMALL` 22 | icon buttons; undo/redo moved from 30 to `LARGE` |
| `type_scale::` | `MICRO` 0.65, `SMALL` 0.85, `BODY` 1, `HEADING` 1.15, `TITLE` 1.3, `DISPLAY` 1.75 (× the body size) | `theme::font`, `theme::font_size` |
| `radius::`, `space::`, `stroke::` | phase 7 | interface corner radii: literals in 18 files replaced |

`icon_tiers_match_the_button_sizes` checks, at compile time, that each tier fits its button.

### Component variants

The new `gui/src/theme/components.rs` holds the variants that call sites used to build by hand:

| Variant | What | Replaces |
|---|---|---|
| `primary(ui, text)` | accent fill with its ink, control height | `Button::new(x).fill(selection.bg_fill)` in the post, group, backup, check, machine import (×2) and export dialogs, the tour and the setup assistant |
| `danger(ui, text)` | error fill, `ink_on` text | the delete confirmation |
| `toggle(ui, text, on)` | a selected button with the text-on-accent colour (egui keeps the body colour on a selected `Button`, unreadable on the accent) | array, history "● Now", the anchor grid |
| `section_header(ui, title)` | heading type and a separator | `prefwin::section`, `setup::section` |
| `badge(ui, text, Tone)` | small pill in a status tone (`Neutral`, `Info`, `Success`, `Warning`, `Error`, `Attention`) | — (new; shown in the gallery) |
| `slider(ui, slider)` | rail in the outline colour (`line_strong`), the played part in the accent (`1fc9de5`) | `ui.add(egui::Slider…)` at all nine sliders; the style lint's `sliders_use_the_component` keeps it so |
| `empty_state(ui, text)` | faint frame, weak wrapped text | the clamps placeholder, export "No operations yet" |

Tests:
- `variants_have_readable_text_in_every_mode`: each variant's text against its fill, at 4.5:1, in the four modes;
- `variants_draw`.

### Colour lint and style lint

The colour lint (`gui/src/colour_lint.rs`) used to miss three kinds of colour:
- calls split over lines;
- `from_hex` and string arguments;
- named constants such as `Color32::WHITE`.

It now scans the whole text of a file, without its tests. A named constant counts unless it is `TRANSPARENT` or `PLACEHOLDER`,
or the statement draws an image or a text layout (where white means "no tint"). The per-file allowances are now counted for
the viewport files that draw CAM colours:

| File | Allowed |
|---|---:|
| `canvas/render.rs` | 24 |
| `view3d.rs` | 27 |
| `widgets.rs` | 8 |
| `checkui.rs` | 7 |
| `colorpick.rs` | 2 |
| `startpt.rs`, `cutcues.rs`, `model3d.rs` | 1 each |

These are the toolpath, rapid, stock and status hues. They stay functional colours apart from the brand. A new interface
colour still fails the lint. Test: `the_lint_sees_split_calls_and_named_colours`.

The new `gui/src/style_lint.rs` (a test module) has two tests:
- `icons_use_the_theme_tiers`: the size argument of every `paint_icon` outside `icons.rs` must name an `icon::` tier.
- `corner_radii_come_from_the_theme`: a numeric corner radius of 2 px or more in `rect_filled`, `rect_stroke`, `.rect`,
  `Rounding::same` or `.rounding` is counted per file, against an allowance.

The radius allowances (canvas, 3D view, start point, check marks, trace, flute card, setup illustrations) are drawing shapes,
not interface corners. Both lints name the file and the line when they fail.

## D: visual verification

### Component gallery

`PATIOCNC_COMPONENT_GALLERY=1` opens a development window over the app (`gui/src/gallery.rs`, listed in `docs/testing.md` and
the scenes' non-startup variables). It is never shown otherwise. It draws:

- every control, in the states Rest, Hover, Pressed, Disabled and Selected: button/toggle, primary, danger, icon buttons, check
  box, radio, text field (with its focus ring), number field, combo box, slider, link;
- the icon tiers at the three button sizes;
- a form laid out with the shared label column;
- the type roles;
- the badges in every tone;
- an empty state;
- a card with a striped table;
- the colour roles of the current mode.

Test: `gallery::tests::the_gallery_draws`.

Looking at it in light and dark found three faults, fixed in `1f4a525`:
- a selected button had dark text on the accent (fixed by `toggle`);
- a disabled icon was nearly invisible (fixed by `gray_out`);
- hover was too subtle in light (fixed by the new control fills).

### Screenshot review

Every picture below was taken from the debug build, opened and looked at:
- targeted captures with Xvfb and `scripts/shot.sh`-style settings (`PATIOCNC_THEME`, `PATIOCNC_WIN`, `WINIT_X11_SCALE_FACTOR`,
  `PATIOCNC_FONT_SIZE`, `PATIOCNC_LANG`);
- `scripts/shot-sweep.py --full` on `ba9fb35`: 37 states × 3 window sizes (1354 × 640, 1500 × 900, 1920 × 985) × light and
  dark, 222 pictures. The sweep reported "no problems found in the pictures themselves", and its pictures were reviewed on
  contact sheets as well.

| What | Sizes and modes | Seen | Action |
|---|---|---|---|
| Design, Operations, Export | 1354 × 640, 1500 × 900, 1920; light, dark | consistent surfaces, accent and control fills; focus ring on the edited field | — |
| Preferences, Setup assistant, About | light, dark | section headers, primary buttons and tiles consistent; Setup *Next* is a `primary` | — |
| Machines (machine, post, tool rack), tool library and slots, machine import, test post | light, dark, 3 sizes | forms aligned; segmented choices readable; empty states consistent | — |
| Export dialog (TX-35), checks, estimated time, array, fillet/chamfer, offset, combine, clean, shortcuts | light, dark | warnings in the darkened amber read at 4.5:1; primary *Export…* | — |
| Error and warning banners | light, dark | readable status text on both | — |
| 3D preview, paused at a tool change, holder hit, V-bit, G-code line | light, dark | **the replay slider had no rail in light** (its rail was the control fill, the colour of the panel behind it) | fixed (`1fc9de5`): `components::slider`, all nine sliders, lint |
| Operations 2D + 3D | 1354 × 640 | **"Side by side" ran into "Toolpaths"** on the two-row bar | fixed (`1fc9de5`): the combo moves to the playback row on two rows; `bar_tests` now measures with Inter and sees the row |
| *Colours: Desktop* (green accent) | light, dark | selection and tabs filled with the darkened accent, white text | — |
| Italian | light | every label fits | — |
| Pseudo-locale (+40 %) | dark | all wraps except the pass count at the end of the card's Depth row | layout, see the follow-up (U3) |
| Small window | 1354 × 640 | both panels shown; the selection overlay covers much of the drawing | layout, follow-up (U2) |
| Display scale 1.5 | 2031 × 1200 (1354 × 800 points) | crisp, nothing clipped | — |
| UI font 18 px | 1500 and 1920 wide | before `8c46106`: header clipped, number fields tiny, right panel overflowing; after: everything fits at 1920, and at 1500 the right panel hides (by `fit_panels`) | fixed (`8c46106`) |
| UI font 22 px | 1920 | fits; dense, as expected at the upper end of the 1.5 clamp | — |
| Component gallery | light, dark | three faults: selected-button text, invisible disabled icon, subtle hover | fixed (`1f4a525`) |
| Site 2D/3D, AppStream, gallery thumbnails, demo video | as published | PatioCNC sign, current controls, no step highlight | retaken (`644fa63`, `f1e0b85`, `ba9fb35`) |

Remaining observations that are layout rather than styling are not changed here (see the scope above):
- the card's Depth/Pass number boxes get 40 px at the default font, 16 of them for the step arrows;
- the Operations panel disappears in narrow windows instead of narrowing;
- the selection overlay is large in small windows;
- hover help comes in paragraphs.

They are the background of the [Workspace & Interaction Design](../workspace-interaction-design/spec.md) proposal.

### Pictures kept

`phase-8-screenshots/` keeps 26 of the review's pictures as JPEG (1280 px wide, 3.3 MB in all). The sweep's 222 PNGs stay
out of the repository (`shot-sweep/` is ignored; rerun the sweep to get them).

| Group | Pictures |
|---|---|
| Gallery | `gallery-light`, `gallery-dark` |
| Workspaces | `operations-light`, `operations-dark` |
| Windows | `preferences-*`, `setup-*`, `machines-light`, `tool-library-dark`, `export-dialog-light`, `checks-light`, `about-dark`, `banner-warning-dark`, `preview-3d-paused-dark` |
| Colours and languages | `desktop-colours-*`, `italian-light`, `pseudo-locale-dark` |
| Sizes | `window-1354x640-*`, `split-1354x640-*` (after the fix), `display-scale-1.5-dark`, `font-18px-*` (after `8c46106`) |

Pictures taken before `1fc9de5` show the old slider rail in light: Preferences, and the 3D preview.

## Gate

On `67f5a93` (the commit after it changes only this log):

- `cargo nextest run --workspace --locked`: **1,644 passed**, 18 skipped.
- `cargo test --workspace --locked`: core 750 passed (1 ignored), integration 465 passed (11 ignored), GUI 426 passed
  (6 ignored), i18n 3 passed; doc tests green.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean. `cargo fmt --all -- --check`: clean.
- `git diff --stat 9079e40..HEAD -- tests src/sample.rs examples/projects`: empty. No golden, fixture or sample changed.
- Visual: the review above, plus the sweep (`scripts/shot-sweep.py --full`, 222 pictures, no problems reported).
- Not run: the ignored release-mode stress, fuzz and benchmark tests (nothing in generation changed).

## Open problems

- ~~**The built-in samples still engrave "PutiaCNC" and "toolpath studio".**~~ Done in [phase 9](phase-9-final-polish.md#samples-and-goldens). These are the name plate in `src/sample.rs` and
  `examples/projects/oval-sign.project.json`, shown under *Generate → Sample projects*. They feed the golden tests
  (`tests/golden/sample-name-plate`, `sample-oval` and the cache tests), so changing their text changes golden files and
  needs the maintainer's approval. `text::relay_group` and `examples/gallery.rs`'s `demo_text` are ready for it. Until then
  the rebrand is not complete: the app itself still shows the old name in two sample projects.
- ~~The website's GoatCounter script counts on the upstream's site~~ (removed in [phase 9](phase-9-final-polish.md)); a counter of PatioCNC's own needs a maintainer account
  (workstream C log, TODO).
- The README's video is a poster linking to `docs/site/demo.mp4`. An inline GitHub video player needs an upload through the
  GitHub web interface (a `user-attachments` URL), which only a maintainer can do.
- Layout findings that are not styling, such as the operation card's narrow Depth/Pass fields, the right panel vanishing
  rather than narrowing, and the selection overlay in small windows, are in the
  [Workspace & Interaction Design](../workspace-interaction-design/spec.md) proposal.
