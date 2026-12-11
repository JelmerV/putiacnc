# Phase 8 (finalization), workstream C: brand and public presentation

[Index](README.md) · previous: [Phase 7](phase-7-styling-system.md)

The public face catches up with phases 5 and 7: the README no longer lists the delivered theme as planned, the website loads
its own fonts instead of naming them, and the projects that show the name (the screenshot sign, the gallery's name plate and
oval sign) carry "PatioCNC" in a font anyone can reproduce, written by committed programs. One core function was added
(`text::relay_group`); no existing function changed behaviour, and `git diff origin/ai/upbeat-mendel-ycfpkz -- tests/` is empty:
no golden file, fixture or test changed. Nothing under `gui/` changed (another workstream owns it).

Built on `ai/upbeat-mendel-ycfpkz` at `07dd521` (phase 7), branch `wsC-brand`.

## Re-laying a text group in the core

`text::relay_group(d, gid, font, content, old_font)` sets the text of group `gid` again: new words, a new font (an outline
font's bytes, face index and the name the text records, or a built-in single-line font by id: `RelayFont`), with the group's own
size, spacing, word spacing, kerning, alignment, flow and shadow. It is the core of the GUI's *Edit text* (`gui/src/text.rs`,
`begin_edit` and `place`) without the window:

| The old text | Where the new letters go |
|---|---|
| along a shape (`Flow::Shape`) | along the recorded `path`, as the Text tool sets them (`along_shape`) |
| any flow, `old_font` given and it still draws the old letters | the move, turn and size found by `fit_affine` (residual under 0.02 mm), as *Edit text* does |
| straight, no usable old font | the old letters' left edge, middle or right edge (by the alignment), lowest points meeting |
| other flows without the old font | refused with an error; nothing changes |

`TextSpec` stores no origin, so without the old font the place is read from the old outlines. Meeting at the lowest points (not
"baseline at the old minimum y") makes the call idempotent: the same words in the same font land where they were. The letters
keep the first old letter's group, operations, layer, Edit > Group and visibility; with as many shapes as before each keeps its
id and its own operations (tabs stay), otherwise the old ones and their tabs go and the new ones get fresh ids in the old
letters' place in the drawing order. The group's name becomes `Text: <first line, 24 characters>` (as the GUI names it),
`content` and `font` follow.

Tests (`text::relay_tests`, on the built-in samples with the bundled Inter): straight text centred on the old one with the
lowest points equal, other shapes untouched, unique ids, closed outlines in the old operation, and the project still
generates; with the old single-line font a turned text stays turned; text along the oval follows the oval and a second identical
call keeps every id and point; a missing group, or an arc text without its font, changes nothing.

## Demonstration projects

| Project | Text now | Font | Made by | `patio-gcode` |
|---|---|---|---|---|
| `docs/screenshot-projects/sign-mm.project.json` | PatioCNC (12 shapes, 132.0 mm wide) | Inter SemiBold | `cargo run --example demo_projects` | exit 0, no notes, 5499 lines, 25.2 min (was 6339, 25.9 in Inter Bold) |
| `docs/screenshot-projects/sign-in.project.json` | PatioCNC | Inter SemiBold | the same | exit 0, no notes, 3213 lines, 17.9 min |
| `docs/site/gallery/name-plate.project.json` | PatioCNC (14 strokes, same box as before) | Single line · Sans, exact place (`old_font`) | `cargo run --example gallery -- docs/site/gallery --only name-plate` | exit 0, no notes, 1497 lines |
| `docs/site/gallery/oval-sign.project.json` | PatioCNC; "design and CAM" and "free open source software" along the oval | Inter SemiBold; Inter Regular | `... --only oval-sign` | exit 0, 35855 lines; the same four V-carve notes as before (depth limit, unknown machine travel) |

- `examples/demo_projects.rs` reads each screenshot project as committed (plain serde, without `load_project`'s id pass), re-lays
  its text group from `assets/fonts/Inter-SemiBold.ttf` with the old font set to the same face, and writes it back. The rest of
  the file is unchanged except the empty legacy `"gcode":""`, which the current model no longer writes; shape ids are not
  added. A second run writes the same bytes (checked). The phase 7 Inter Bold came from a system font file; that word is replaced.
- `examples/gallery.rs` builds the two projects from the built-in samples as before, then `demo_text` re-lays their lettering
  and updates the notes ("PatioCNC", "design and CAM", and the oval's hint about the font). The samples in `src/sample.rs` and
  `examples/projects/oval-sign.project.json`, which the golden tests read, are unchanged. `--only <id>` now selects a sample too
  (it only selected the drawn projects). Every run gives the tools new ids (as before), so their ids differ from the old files.
- `examples/docproject.rs` writes "PatioCNC" and documents that the screenshot projects' lettering is now set by
  `demo_projects`. `examples/ovalsign.rs` (it rebuilds the sample) and the timing examples keep their words.

## Pictures

All taken with `scripts/shot.sh` on a debug build (`cargo build -p patiocnc-gui`) on display `:91`, opened and checked.

- `docs/site/gallery/name-plate.png`, `oval-sign.png` (765 × 420): window 1920 × 1050, `PATIOCNC_STEP=export`,
  `PATIOCNC_HIDE=left,right,machine,toolpaths`, light; the board found by its pixels and cropped with 10 % margins, then scaled
  (a throwaway script, not committed: how the old thumbnails were cropped is not recorded). The finished view always marks the
  current step: at `PATIOCNC_PLAY=1.0` the last move, the rapid to X0 Y0, is drawn in amber. On the oval sign it lies over plain
  wood, so that picture is at the end; on the name plate it crossed the word, so that one is at the `M5` line
  (`PATIOCNC_GCODE_LINE=1495`: the cut finished, the cutter lifted above the last letter). The other eight thumbnails show no
  lettering of the old identity (the cutting board says "Buon appetito") and were left.
- `docs/site/screenshot-2d.png`, `screenshot-3d.png`, `docs/images/appstream-2d.png`: retaken because the sign's word changed
  weight, with the settings of `.github/ci/capture-sign.sh` and the phase 7 command (1876 × 1077 dark Operations; light Export,
  inches as fractions, at the end; 1600 × 900 dark Operations), update check off. Same framing as phase 7.

## Website fonts

The pages set `font-family` to Inter, Manrope and IBM Plex Mono but loaded none, so visitors saw their own copies or the system
font. Now `assets/brand/patiocnc.css` carries `@font-face` rules (WOFF2, `font-display: swap`, no `local()` so an installed
older copy never stands in), and `docs/site/fonts/` holds the files with their OFL texts:

| File | From | Treatment | Bytes |
|---|---|---|---:|
| `Inter-Regular.woff2`, `Inter-Medium.woff2`, `Inter-SemiBold.woff2` | `assets/fonts/` (the app's) | subset to Latin + punctuation, arrows, symbols; kerning and ligatures kept, hinting dropped | 21,932 / 22,424 / 22,412 |
| `Manrope-SemiBold.woff2` (the headings) | google/fonts `ofl/manrope/Manrope[wght].ttf`, SHA-256 as in the brand README | instanced at wght 600, same subset | 16,380 |
| `IBMPlexMono-Regular.woff2` | `assets/fonts/` | repackaged whole: its licence reserves the name "Plex", which a modified (cut-down) copy could not keep | 39,176 |

`assets/brand/tools/export_webfonts.py "Manrope[wght].ttf"` writes them and `docs/site/patiocnc.css` (the brand CSS behind a
two-line header), so the two CSS files cannot drift; `--check` compares without writing. Deterministic with fontTools 4.69.1 and
brotli 1.2.1 (the subsetter keeps each font's `head.modified`): deleting the outputs and rerunning gave the same SHA-256 for every
file. Manrope's OFL text is kept beside the script (`tools/Manrope-OFL.txt`) and is not in `assets/fonts/`, because `about.hbs`
says that folder holds what the program embeds. In headless Chrome all five faces report `loaded`, and the home page renders in
them. The unicode-range is the same in the script and the CSS (a comment in each says so).

## Public copy

- README: "Planned, not in the app yet: an application theme ... Inter and IBM Plex Mono" was wrong since phase 7; the overview
  now has a *Workspace* line (PatioCNC colours with bundled Inter and IBM Plex Mono, or the desktop's accent and fonts; units;
  languages; setup assistant, tour, samples). The extensible-architecture registries stay as planned (that sprint is at phase 0).
  The long *Features* list repeated the overview and `docs/features.md` and was folded into them (the link stays); the
  "two crates" paragraph moved into the `patiocnc-core` section. The positioning paragraphs, the tagline, *Project origins* and
  the licence attribution are unchanged. The packaging notes name the web fonts and the example generators.
- `docs/features.md`: Preferences → Appearance lists Colours and Fonts; the screenshot projects are no longer E-SQUARE.
- `docs/site/gallery.html`: the two projects describe their new lettering; the samples in the program have "lettering of their
  own".
- `TODO.md`: `docs/site/` is a PatioCNC page, not "the upstream page".
- Checked and left as they are: `packaging/io.github.jelmerv.patiocnc.metainfo.xml` and `.desktop` (current wording;
  `appstreamcli validate --no-net`: valid, one info `developer-info-missing`; `desktop-file-validate`: clean; the
  `application/x-putiacnc-project` MIME type is the compat import of phase 2), `docs/site/index.html` (current product copy; the
  fork line is the attribution), the other `docs/*.md` (only the compat mention of `.putia` files in `docs/testing.md`). No
  "toolpath studio" is left outside history and the built-in oval sample.

## Gate: what was run

On `wsC-brand` (results for the code commit ``f1ecfcd``; this log's commit changes only Markdown):

- `cargo test --lib`: **750 passed**, 1 ignored (746 of phase 7 plus the 4 `relay_tests`).
- `cargo test --test integration` (the whole binary): **465 passed**, 11 ignored.
- `cargo clippy --all-targets -- -D warnings`: clean. `cargo fmt --all -- --check`: clean.
- `cargo test --test integration docs_links::`: 2 passed (also inside the run above).
- `git diff origin/ai/upbeat-mendel-ycfpkz -- tests/`: empty.
- `patio-gcode` on the four projects (table above); `appstreamcli validate --no-net` and `desktop-file-validate` (above);
  `export_webfonts.py --check`: no difference; `demo_projects` twice: identical bytes.
- Not run: the full `cargo nextest run --workspace` / `cargo test --workspace` gate with the GUI tests (no file in `gui/`
  changed) and the release-mode stress tests.

## Open problems

- `docs/site/index.html` counts visits with the upstream's GoatCounter site (`putiacnc.goatcounter.com`). A counter of this
  project's needs an account only the maintainer can make; the page is parked, so it is a TODO item before publishing.
- The built-in samples (`src/sample.rs` name plate, `examples/projects/oval-sign.project.json`) still engrave "PutiaCNC" and
  "toolpath studio": they feed the golden tests and wait for a separately approved golden change. `relay_group` and `demo_text`
  are the tools for it.
- The demo video and its poster (`docs/site/demo.mp4`, `demo-poster.jpg`) are recorded by hand and were not redone.
- The finished 3D view always highlights the current step (above), so a thumbnail cannot show the cut without a marker; an
  option to hide it belongs to the GUI workstream.
