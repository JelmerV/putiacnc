# Phase 9: final visual polish

[Index](README.md) · previous: [Phase 8](phase-8-finalization.md)

The last styling pass before PR #105 merges. The brand (logo, typography, tagline, palette and design system of phases 5, 7 and 8)
stays as approved; this pass changes how the application applies it. The brand colours mark what matters (actions, selection,
focus, the logo), and the surfaces carry no hue. It also finishes the sprint's leftovers: the built-in samples engrave PatioCNC,
and the project page carries no analytics.

Out of scope, as asked: the workspace layout ([Workspace & Interaction Design](../workspace-interaction-design/spec.md), U0–U5),
CAM changes, architectural refactoring and new features.

Commits on `ai/upbeat-mendel-ycfpkz` (PR #105):

| Commit | What |
|---|---|
| `d41e836` | Neutral surfaces and quiet controls: surface, line and control tokens without hue; borderless buttons; input boundaries kept by one component; lighter floating bars |
| `b294675` | Operation cards: neutral headers with a colour stripe |
| `cfd7489` | Restrained default operation colours and a neutral default stock |
| `b753a19` | The project page loads no analytics |
| `f93f9bf` | The built-in samples engrave PatioCNC (source, notes, translations) |
| `f1c1db8` | Their golden files, regenerated and reviewed in a commit of their own |
| *(this log's commit and the ones listed under "Pictures")* | Screenshots, the demo video and the documentation |

The remote branch also received a merge of `main` (PR #104) from the maintainer during this pass (`3efe7b8`); it was merged
into the local branch (`eceddb0`) without file changes of its own.

## Decisions

| # | Decision | Why |
|---|---|---|
| P1 | Surfaces, text, lines and controls are neutral greys in both themes: no petrol or carbon tint | The tinted surfaces read as "green app" and competed with the accent; a neutral ground lets Petrol and Jade mean something |
| P2 | Petrol (light) and Jade (dark) stay on the accent: primary button, selection, focus ring, chosen option, active tool and workspace, brand fill | Unchanged roles from phase 7; only the ground changed |
| P3 | The canonical palette (`theme::palette`, `assets/brand/`) is unchanged and still used by the logo, About, the Setup welcome and the website; `MIST` stays in the palette though the app no longer paints with it | The logo and promotional assets keep their colours |
| P4 | Buttons, cards, containers and toolbars draw no outline in the brand look; hierarchy comes from surface steps (window → panel → raised), spacing and type | Fewer lines on screen |
| P5 | Fields keep a hairline boundary at 3:1 or more (`components::input_stroke`), checkboxes and radios too; the focus ring and disabled states are unchanged | An input must stay findable without hovering it (WCAG 1.4.11) |
| P6 | Floating bars (tools palette, tabs, zoom card, handle bars) are one component, `components::floating_bar`: popup fill, no outline, a soft short shadow | Same place and function, less weight |
| P7 | *Colours: Desktop* keeps outlines and the desktop's look | The appearance opt-out stays what it was |
| P8 | Operation card: neutral header, the operation's colour as a stripe on the left edge, standard text colours; the selected card has a light accent tint and an accent outline | The colour identifies; it no longer paints the whole header |
| P9 | Default operation colours are six softer hues per theme, each 3:1 or more on the stock and on the drawing ground and apart from each other; strong colours stay for selection, warnings and collisions | The old defaults were saturated and some failed 3:1 on the stock |
| P10 | The default 2D stock is a neutral sand (light) / warm grey (dark), not brown; the 3D wood and the other materials are unchanged | The brown read muddy next to neutral panels; the 3D material is a realistic texture the user chose |
| P11 | A colour the user gave a layer, and every persisted value, stays as it is; nothing here reaches the G-code | Styling only |
| P12 | No analytics on the project page for now | The script counted for the upstream's account |

## Tokens

The brand look's semantic tokens (`gui/src/theme/tokens.rs`); accent, selection, focus, status and text-on-accent are unchanged.

| Token | Light before → after | Dark before → after |
|---|---|---|
| `surface_window` | `#F6F8F7` (Canvas) → `#F5F5F6` | `#182321` (Carbon) → `#1C1D1F` |
| `surface_panel` | `#EBF0EE` → `#ECECEE` | `#1D2A27` → `#222325` |
| `surface_raised` | white → white | `#22312E` → `#28292C` |
| `surface_sunken` | white → white | `#121B19` → `#161718` |
| `surface_faint` | `#F0F4F2` → `#F0F0F2` | `#1E2B28` → `#212224` |
| `text_primary` | `#182321` (Carbon) → `#1D1D1F` | `#F6F8F7` (Canvas) → `#ECECEE` |
| `line_subtle` | `#D3DDD9` → `#DDDDE0` | `#2E3E3A` → `#333437` |
| `line_strong` | `#768983` → `#7A7A80` | `#6B857F` → `#76787E` |
| `control_rest` / `hover` / `active` | `#EDF2F0` / Mist / `#C9D6D1` → `#E6E6E8` / `#DBDBDE` / `#CECED2` | `#2E403B` / `#3A4F4A` / `#465C56` → `#313236` / `#3B3C41` / `#47484E` |

Shadows (brand look): window `(0, 4)` blur 16 (alpha 34 light, 110 dark), popup `(0, 2)` blur 8, floating bar `(0, 1)` blur 6
(alpha 22 / 90). The drawing grid is `#E8E8EB` / `#242528`, and the ruler's selection band is lighter (accent at 16 %).

Viewport (`gui/src/theme/viewport.rs`):

| | Light before → after | Dark before → after |
|---|---|---|
| Default 2D stock fill / outline | `#E9DBC3` / `#A07C45` → `#E7DFD1` / `#A8977A` | `#5C4B36` / `#B4966C` → `#3F3A33` / `#9C8C74` |
| Operation colours 1–6 | `#1C71D8` `#E66100` `#26A269` `#9141AC` `#C88800` `#2190A4` → `#3066B8` `#C2562A` `#3E8A3A` `#7B55A8` `#9A7A16` `#1A8580` | `#62A0EA` `#FFA348` `#57E389` `#DC8ADD` `#F8E45C` `#5BC8AF` → `#6AA8E8` `#E59A73` `#8CC47A` `#B49BDC` `#DACF52` `#5ECCB4` |

The operation colour is the same function (`theme::viewport::op_color`) for the card stripe, the 2D drawing, the
timeline, the cut cues and the 3D preview, so one operation keeps one colour everywhere.

## Components

- `components::field(ui, widget)` adds a text field with its boundary; `components::input_scope` does the same for egui's
  checkboxes and radios; `widgets::num_with` draws the number field's frame with the same stroke. All 30 `TextEdit`s go through
  `field`, and a style-lint rule keeps it so (`text_fields_have_their_boundary`: no file has more `TextEdit`s than `field` calls).
- `components::floating_bar(ui)`: the floating bars' frame. The part-edit banner in the drawing keeps the plain popup frame: it
  is a message, not a toolbar.
- `components::tint(base, over, t)`: the selected card's header.
- `style::brand_look(ctx)`: whether the brand look is on, for components that differ from the desktop look.
- Icon buttons were already transparent with a hover and an active fill (phase 8); they are unchanged.

## Operation cards

`gui/src/panels/project/operations.rs`, no layout change:

- header: `surface_raised`; hover `control_rest`; selected: raised with 12 % of the selection colour, outlined in the accent;
- the operation's colour: a stripe on the left edge (the radius's width, rounded on the left), dimmed when the operation is
  hidden in 3D;
- name in the text colour (weak when hidden), the tool and time summary in the weak text colour, the parameters below in the body
  style; a hairline (`line_subtle`) under the header of an open card;
- expand, select, visibility, order and delete work and sit where they did; the multi-selection outline is the focus colour.

## Samples and goldens

- The name plate (`src/sample.rs`) engraves "PatioCNC" in the same single-line font.
- The oval sign (`examples/projects/oval-sign.project.json`) has "PatioCNC" in Inter SemiBold and "design and CAM" and "free open
  source software" in Inter Regular, each centred where the old line was (`text::relay_group`). It is the lettering the gallery's
  oval got in phase 8; `cargo run --release --example gallery -- --relay-oval-sample` wrote it, replacing the example's
  `demo_text`. The file was saved in the current format (loop ids, no empty `gcode`).
- The notes of both samples follow, and the Italian translation keeps its keys (`patio-i18n check it`: 0 stale).
- The phase-6 V-carve optimisation test measures command counts on the old oval's geometry; it now reads that file, kept as
  `tests/data/oval_sign_phase5.project.json`, with its thresholds unchanged.
- Goldens, in their own commit (`f1c1db8`) with the reason per directory: `sample-name-plate/` 60 of 120 files (the engraving
  tool's files and the whole-job files), `sample-oval/` and `oval-sign/` 90 of 160 each (the V-bit and engraving-bit files and
  the whole-job files). The cut-out of each sample is byte-identical, as are the stock, depths, tools and warnings.
  `UPDATE_SNAPSHOTS=1` changed nothing in `tests/data`.
- `patio-gcode examples/projects/oval-sign.project.json`: exit 0, 35,863 lines, the four V-carve notes as before.

## Verification

### Pictures

Before (phase 8, build of `eec5823`) and after, side by side, all taken under Xvfb with the debug build and opened and checked:

| View | Light | Dark |
|---|---|---|
| Design | [design-light](phase-9-screenshots/design-light.jpg) | [design-dark](phase-9-screenshots/design-dark.jpg) |
| Operations | [ops-light](phase-9-screenshots/ops-light.jpg) | [ops-dark](phase-9-screenshots/ops-dark.jpg) |
| 3D preview and export | [export3d-light](phase-9-screenshots/export3d-light.jpg) | [export3d-dark](phase-9-screenshots/export3d-dark.jpg) |
| Export dialog | [exportdlg-light](phase-9-screenshots/exportdlg-light.jpg) | [exportdlg-dark](phase-9-screenshots/exportdlg-dark.jpg) |
| Setup assistant | [setup-light](phase-9-screenshots/setup-light.jpg) | [setup-dark](phase-9-screenshots/setup-dark.jpg) |
| Component gallery | [gallery-light](phase-9-screenshots/gallery-light.jpg) | [gallery-dark](phase-9-screenshots/gallery-dark.jpg) |
| 1354 × 640, operations split | [small-light](phase-9-screenshots/small-light.jpg) | [small-dark](phase-9-screenshots/small-dark.jpg) |
| Display scale 1.5 | | [scale15-dark](phase-9-screenshots/scale15-dark.jpg) |
| UI font 18 px | [font18-light](phase-9-screenshots/font18-light.jpg) | |

What they show: surfaces without hue in both themes; Petrol/Jade only on the active workspace, the selected row and card,
the primary button, the chosen option, checked boxes and the active tool; buttons and the floating bars without outlines; text
and number fields, check boxes and radios with their boundary; the selected operation card outlined in the accent, the others
neutral with their colour stripe; the stock sand (light) or warm grey (dark) with the softer operation colours on it. The 3D
wood is unchanged. At 1354 × 640, scale 1.5 and 18 px nothing clips that did not before.

Retaken with the phase 8 settings and committed: `docs/site/screenshot-2d.png`, `screenshot-3d.png` (the settings of
`.github/ci/capture-sign.sh`), `docs/images/appstream-2d.png`, and `docs/site/demo.mp4` with `demo-poster.jpg` (dark Export
preview of the sign, 13 s at 1920 × 1050). The gallery thumbnails show the 3D preview with the panels hidden, which this pass
does not change, so they stay.

### Tests

On `8340da7` plus the documentation of this log (no code changed after it):

- `cargo nextest run --workspace --locked`: **1,646 passed**, 18 skipped.
- `cargo test --workspace --locked`: core 750 passed (1 ignored), integration 465 passed (11 ignored), GUI 428 passed
  (6 ignored), i18n 3 passed; doc tests green.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean. `cargo fmt --all -- --check`: clean.
- `cargo test --test integration docs_links::` on the final documentation: 2 passed.
- New tests: `theme::viewport::tests::operation_colours_show_on_the_stock_and_differ`, the style-lint rule
  `text_fields_have_their_boundary`; the brand style test now expects no outline on resting buttons.
- Golden files: `git diff --stat eec5823..HEAD -- tests` lists only `tests/golden/{sample-name-plate,sample-oval,oval-sign}/`
  (commit `f1c1db8`), `tests/vcarve_optimization.rs` and the new `tests/data/oval_sign_phase5.project.json` (commit `f93f9bf`).
  The styling commits change no file under `tests/`.
- `patio-i18n check it`: 0 stale. `patio-gcode examples/projects/oval-sign.project.json`: exit 0.
- Sweep (`scripts/shot-sweep.py --full`, 222 pictures: 37 states, 3 sizes, light and dark): no problems reported; the
  tool library, machines and post, part edit, tab placement and dialogs looked at by eye as well.
- Not run: the ignored release-mode stress, fuzz and benchmark tests (generation is unchanged).

## Open problems

- Phase 6 (the GitHub rename) is still to do; it needs the maintainer.
- The README's video is a poster linking to `docs/site/demo.mp4`; an inline player needs an upload through the GitHub web interface.
- Layout findings stay in the [Workspace & Interaction Design](../workspace-interaction-design/spec.md) proposal.
