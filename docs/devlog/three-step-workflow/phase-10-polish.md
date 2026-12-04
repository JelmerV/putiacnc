# Phase 10: polish

[Index](README.md) · [Specification](spec.md) · [Previous: phase 9](phase-9-operations-parts.md)

**Status: done, on branch `feat/three-step-phase10` (stacked on phase 9, #72), in review.**

The sprint's closing round: the texts phases 5–9 added are in Italian, the tour talks about Parts, the palette and the shortcut
window can no longer miss an action, `ARCHITECTURE.md` describes the modules the sprint added, and the screenshot sweep covers
Parts.

## What changed

- **Italian** (`locales/it.json`): the 65 texts phases 5–9 left untranslated, and the new tour text. A Part is a *componente*
  and an instance an *istanza*, as in the CAD programs Italian users know. `putia-i18n check it`: 2554 of 2554.
  `locales/template.json` is extracted again (2554).
- **The quick tour** (`gui/src/tour.rs`): a new step, *Parts*, before *Design, Operations, Export*: how to make one
  (`Ctrl+Shift+P`), edit it from any copy, and set an operation, its tabs and its start once for every copy. The G-code step is
  found by its title, not by its index, so a step added before it no longer sends the tour to the wrong tab.
- **The command palette**: the four drawing exports (drawing or selection, SVG or DXF) had no palette words, so the palette did not
  list them. They have now. The new test `every_action_but_the_palette_itself_is_in_the_palette` (`gui/src/commands.rs`) fails on
  any action added without palette words.
- **The shortcut window** (`gui/src/shortcuts.rs`): it lists the keys of some action groups only (Draw, Steps, File and Help, Edit
  and View). Every key is in those groups today. The new test `every_action_with_a_key_is_in_the_window` fails when an action with
  a key lands in a group the window does not show.
- **`ARCHITECTURE.md`**:
  - The data section describes Parts and instances, the one id space and the one expansion (`expand`) that the cut, the drawing,
    the checks and the exports all read.
  - Rows for `expand`, `parts`, `ids`, `workflow` and `opkind`, and `arrays`, `selection`, `objects` and `deps` brought up to date.
  - GUI rows for `app/actions.rs`, `app/part_edit.rs` and `scenes.rs`; `objlist`, `commands` and `delask` brought up to date.
- **`scripts/shot-sweep.py`**: three Parts states, `design-parts` (the *Objects & Parts* list), `part-edit` (the Part editor) and
  `ops-part-feature` (a feature picked in Operations).

## Checked, nothing to change

- **The narrow header in Italian**: at 680 and 760 px wide (`PUTIACNC_LANG=it`, `PUTIACNC_WIN`), *Disegno · Lavorazioni ·
  Esporta* sit in one row between the `☰` menu and the window buttons, with no overlap. The zoom bar and the bottom bar fit.
- **Hover help and greyed-out reasons**: every control phases 5–9 added has a tip and a reason. `tips` and `disabled_lint` pass.
- **`audit` and `fuzz`** run in the GUI tests (the fuzz has had the Part actions since phase 8).

## Decisions taken in the phase

| Decision | Why |
|---|---|
| *componente* / *istanza* for Part / instance | The words of the Italian CAD programs, and neither clashes with *forma* (shape) or *lavorazione* (operation) |
| The tour's Parts step points at nothing (`target: None`) | A Part has no fixed place in the window: it is made from the selection, and its controls are in the menus and on the canvas |
| A test per list instead of building the shortcut window from every group | The window is laid out in two columns by hand. The test keeps it complete without changing its layout |

## Tests

- `gui/src/commands.rs`: `every_action_but_the_palette_itself_is_in_the_palette`.
- `gui/src/shortcuts.rs`: `every_action_with_a_key_is_in_the_window`.
- `ARCHITECTURE.md` links: `docs_links`.
- Translations: `putia-i18n check it` and the i18n tests.

## Verification

- `cargo clippy --locked --workspace --all-targets -- -D warnings`: clean.
- `cargo test --locked --workspace --no-fail-fast`: 1282 passed, 15 ignored, none failed. This includes the two new list tests,
  `tips`, `disabled_lint`, `audit`, `fuzz`, `docs_links` and the i18n tests.
- `scripts/shot-sweep.py` (quick: light theme, 1354×640 and 1500×900, 37 states including the three new Parts states): 74 pictures,
  "no problems found in the pictures themselves". There was no baseline to compare against: `shot-sweep/` is not in git.
  - `ops-part-feature`: the outline is selected on all three instances, the S marker is on the first, the status bar reads "Part
    feature · 3 instances", and the Cut out card says "4 shapes".
- Italian header screenshots (`PUTIACNC_LANG=it`, 680×520 and 760×520, `tests/data/parts.project.json`): one row, no overlap.
- Goldens: none changed; phase 10 touches no generation code.

## Open problems carried forward

- The object list shows instances, not the features inside them (phase 9).
- Circle and along-path arrays of instances (phase 8).
