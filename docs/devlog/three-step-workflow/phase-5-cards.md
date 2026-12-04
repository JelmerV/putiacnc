# Phase 5: cards ask the core

[Index](README.md) · [Specification](spec.md) · [Previous: phase 4](phase-4-stages.md)

**Status: done, on branch `feat/three-step-phase5`, in review.**

The operation card stops deciding things. An operation's kind is an enum in the core (`OpKind`), and every rule the card held
lives in one table in `src/opkind.rs`:
- which rows a kind shows;
- why a row is greyed out;
- the range and default of each value;
- what a change makes follow.

The card in `gui/src/panels/project.rs` keeps its layout and drawing code and asks the table for each row. The JSON of projects
is unchanged, and so is every G-code golden.

## What changed

- **The fixture first** (`tests/data/op_card_rows.json`, its own commit). Before any card rule moved, the card was instrumented to
  record the rows it drew. There are 35 cases over the 11 kinds:
  - a second tool;
  - helix, tabs (automatic and manual), no ramp, dogbone and T-bone corners;
  - a finishing pass and relief steps;
  - adaptive and trochoidal clearing, lead-in, lead with helix;
  - corner slow-down, air cut, pause, custom feeds for one and two tools;
  - a missing preset, rest machining (flat and ball), the flat V-carve floor with and without its own stock;
  - a hatch and Join for Draw, a plug piece, a relief with roughing and/or finishing off, a typed relief depth;
  - every main tool shape.

  Each case records the rows drawn with *Advanced options* folded and open, the rows drawn greyed out, and the count on the
  *Advanced options* header.
- **`OpKind`** (`src/opkind.rs`):
  - The variants are `Outside`, `Inside`, `Online`, `Pocket`, `VCarve`, `Drill`, `Inlay`, `Plug`, `Relief`, `Photo` and `Draw`.
  - It serializes as the old string (`"type": "vcarve"`), so no project JSON changes.
  - An unknown type is refused. `load_project` says `Operation 3 has an unknown type "spiral".`: the operation's number and the
    value. No reader turns it into something else.
  - `OpParams.kind`, the strategies (`kinds()`, `find`), `OpCtx`, `shapes`, `why`, `multiop`, `op_presets`, `setupsheet`,
    `split`, `checks` and every test now use the enum. `objects::OP_KINDS`, `panels::KINDS` and `panels::PROFILES` are gone:
    `OpKind::ALL`, `OpKind::choices` and `OpKind::is_profile` replace them.
  - The kind answers what the card used to test by string:
    - its label and icon;
    - which kinds it may switch to;
    - whether it cuts the model;
    - whether it is a pen, a photo or a relief;
    - whether a tool fits it;
    - whether the second tool sets the pass depth;
    - whether the depth row counts passes or pecks;
    - which of the three card layouts it uses.
- **`Setting`** has one variant per row (43 rows, `Setting::ROWS`, `Setting::Corners` included), plus the field variants that
  carry a range or default (helix circle and angle, tab count, width and height, hatch angle and gap). The table's functions:
  - `shows(kind, s, p)`: the operation itself decides.
  - `tools_allow(kind, s, p, tools)`: the tool decides. Examples: rest machining needs a flat main tool for a pocket and a ball for
    a relief; the clearing rows need a clearing tool.
  - `visible` is both.
  - `why_off(kind, s, p)`: the reason a shown row is greyed out. Direction is off for drill, relief, photo and draw. Ramp and
    Helix are off while a lead-in arc is set.
  - `group`, `folded`, `is_on` and `advanced_on`: the *Advanced options* fold and its count.
  - `range(kind, s)` and `default(kind, s)`, plus `default_lead` and `default_finish_step`, which need the tool.
  - `label` and `tip`: the texts that change with the kind, such as *Peck* or *Pass*, *Rough* or *Clear with*, and *Air run* for
    a pen.
  - `can_clear` and `two_tools`.
  - `on_change(kind, s, &mut p)`: what follows a change.
    - A V-carve given a clearing tool gets its flat floor at half the depth. This was `project.rs:1025`.
    - A relief's typed depth stops following the model.
    - Custom feeds for a second tool follow the first.
    - A repeat, dwell, flat stock or photo line spacing equal to its default is stored as not set.
  - `settings(kind)`: the rows a kind can show. `Strategy::settings` returns it, and the strategy test checks that it is not
    empty for every kind.
- **The card** asks the table for each row. A row is drawn when it is `visible` (and `folded` while *Advanced options* is
  closed), greyed out with the `why_off` text, given its `range` and `default`, labelled with `label` and `tip`, and followed by
  `on_change`. The card branches only on `k.card()` (picture, relief or cut layout) and `k.pass_count()`. Its widgets, order and
  spacing are the phase 4 code.
- **`layout_tests::KINDS`** is `OpKind::ALL`, so Plug is covered now as well.

## Decisions taken in the phase

| Decision | Why |
|---|---|
| `range` and `group` take the kind as well as the setting (the spec gives `range(s)`) | The pass depth range and the custom-feed group differ by kind (custom feeds are basic rows on a relief) |
| The tool-dependent conditions are a separate `tools_allow`, and `visible` joins it to `shows` | `shows` stays a function of the operation alone, as the spec has it, while the fixture's tool cases still pass through one call |
| The flat V-carve floor's own stock (`FlatStock`) stays advanced-only, even when it is set | The card drew it so before. Changing it would be a behaviour change outside this phase |
| `advanced_on` counts the raw flags as before (trochoidal counts on a non-pocket, where its row is hidden) | The same count as phase 4. Fixing it is a separate, visible change |
| Pluralised texts (`{n} passes`, `{n} pecks`) stay as `tr_n` literals in the card, chosen by `PassCount` | The i18n scan needs the plural pair at the call site |

## Tests

- `tests/opkind_cards.rs`:
  - `the_core_gives_the_rows_the_card_drew` loads the fixture. For every case it builds the operation, asks `visible`/`folded`
    for both fold states, `why_off` and `advanced_on`, and compares with the recorded rows. The rows are compared as sets: their
    order is the card's layout. It also checks that the fixture covers all 11 kinds.
  - `the_panels_do_not_compare_operation_kinds` fails on `p.kind ==`/`!=`, `== OpKind::`, `match p.kind`, `match k {` or a
    `matches!` on the kind anywhere in `gui/src/panels/`.
- Unit tests in `src/opkind.rs`:
  - every kind round-trips through its name and through JSON;
  - an unknown kind's error names it;
  - `on_change` for the V-carve floor (set only when empty), the relief depth, the custom feeds for one and two tools, and the
    values stored as not set;
  - every default lies in its range;
  - the type choices.
- `toolpath::tests::unknown_operation_kind` loads a project whose third operation is `"spiral"` and checks the whole message.
- `every_op_kind_has_exactly_one_strategy` runs over `OpKind::ALL`.

## Verification

- `cargo clippy --locked --workspace --all-targets -- -D warnings`: clean.
- `cargo test --locked --workspace --no-fail-fast`: 1229 passed, 15 ignored, one failure:
  `panels::bottom::bar_tests::the_bottom_bars_fit_in_every_step` ("Copy" runs into the G-code line "G4 P2" in Export, split view).
  It passed three times out of three on its own. The test draws 4 frames and the Export view differs depending on whether the
  background generation has finished by then, which it may not have under the load of the full parallel run. It touches no card
  code; it is a timing-dependent test, not a result of this phase.
- The dialog audit (`gui/src/audit.rs`), mm and inches, including the card-border test over every kind: passed in that run.
  `layout_tests` now runs all 11 kinds.
- Goldens: `git diff --stat origin/main -- tests/golden tests/data examples/projects` shows only the new fixture. `tests/golden.rs`
  passed, so every G-code golden is byte-identical.
- The projects load: `putia-gcode` on all 14 `tests/data/*.project.json` and `examples/projects/oval-sign.project.json` exits 0;
  the oval sign gives its two V-carve depth notes as before. The sample tests (`sample::tests`, including the JSON round trip of
  every sample) passed. `OpKind` writes the same strings (`kinds_round_trip_through_their_strings`), so the sample JSON is
  unchanged.
- Screenshots: every kind's card, open in the Operations step (`PUTIACNC_OP=1..11`, a project with one operation of each kind,
  1920×1080, the right panel cropped), was taken with the phase 4 binary and with this one, in mm and in inches. All 22 pairs
  are identical pixel for pixel (`compare -metric AE` gives 0).

## Open problems carried forward

- `FlatStock` is hidden while *Advanced options* is folded even when it holds a value, and `advanced_on` counts trochoidal on
  kinds that hide it. Both are kept from phase 4 (see the decisions above) and are now one-line changes in `src/opkind.rs`.
- The card still draws the rows in its own order. Driving the order from `Setting::ROWS` too would let the card become a loop,
  but it changes the layout, which this phase kept.
