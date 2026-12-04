# Phase 1: core and card

[Index](README.md)

The Flute operation kind, end to end. It covers the math in `src/flute.rs`, the strategy, the operation kind and its rows in the
settings table, the Flute button and the card (*Depth along the path* with a side view, *Pattern* behind Advanced options with
presets and a top view), a fixture with a golden snapshot, and read-back tests. Phase 2 of the spec (the card) was done here too:
the card was small once the core existed. Gate: `cargo test --workspace` and clippy pass, and no existing golden snapshot changed.
The only changes under `tests/data` are new files and six added Flute entries in `op_card_rows.json`.

## What moved where

- `src/flute.rs` (new): settings types and the pure functions `at`, `base_depth`, `fit_scale`, `max_depth`, `sample`, `preview`,
  `longest_path`, `cut_radius`, and the field ranges.
- `src/toolpath/strategy/flute.rs` (new): `Flute` strategy, registered in `STRATEGIES`.
- `src/model.rs`: `OpParams.flute`. `src/shapes.rs`: `add_operation` handles Flute (ball nose, else a V-bit; default taper).
- `src/opkind.rs`: the kind (`"flute"`), `Card::Flute`, the rows `FluteProfile` (basic) and `FlutePattern` (advanced, counted
  as on when a wave is set). The cut direction is greyed out.
- `gui/src/panels/flutecard.rs` (new), hooked into the cut card in `project.rs`. The Flute button is ninth, in the second group.
  `Icon::Flute`.
- `src/relief.rs`: `detail_lines_cancel` adds the row step with `saturating_add` (see below).

## Decisions / deviations from the spec

- The card is the generic cut card plus the two Flute sections, not a body of its own. It reuses the Tool and Depth/Pass rows,
  and the card-rows test checks it like every other kind. `Card::Flute` exists for the table, and the GUI does not branch on it.
- A pre-existing overflow surfaced. Adding `flute_column.project.json` changed which sample file each seed of
  `tests/hostile.rs` picks, and seed 134 then gave `relief-ledges` a detail stepover of `1e300`. That overflowed `j + step` in
  `relief::detail_lines_cancel` (debug panic). It is fixed with a saturating add. The same test passes on the base commit, where
  the seed picks a different file.

## Gate: what was run

- `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`.
- `putia-gcode tests/data/flute_column.project.json`: exit 0, notes "the groove is 6 mm wide at its deepest" and "1.732 mm"
  (60° V-bit at 1.5 mm). The G-code was read: round tapers start at Z0, two passes of 2 mm with the second running back
  (alternate), and the stitch lifts to Z+1 where it crosses the line and reaches Z-1.5 at its far points.
- `scripts/shot.sh` on the fixture with operations 1 and 2 active: `screenshots/phase-1/taper-card.png` and
  `stitch-card.png`. The narrow Depth/Pass fields are the shared row and look the same on a profile card.

## Tests added

- `src/flute.rs`: 18 unit tests (curves, waves, each profile, rise and side, fade, fit, sampling, jumps, closed paths, the point
  limit, presets, JSON keys, preview length).
- `src/toolpath/strategy/flute.rs`: `straighten`.
- `tests/flute.rs`: export checks, the taper and its capped passes, alternate passes, plunge-held feed, the stitch geometry, one
  move per pass for a constant groove, a rise above the surface.
- `tests/golden.rs`: `flute_column` (new snapshot).
- `tests/data/op_card_rows.json`: six Flute cases.

## Open problems

- The side wave uses a bisector normal at corners. A width bigger than the corner allows makes loops (visible in the 3D preview).
- The canvas shows the pattern only after generating (it draws the moves).

## Traps for the next phase

- `flute::sample` is direction-free on purpose. Anything that depends on direction (a flip of which end is "in") must reverse the
  input points before sampling, not the output.
- `Pattern::of` compares the waves exactly. Presets depend on the depth and the tool diameter, so a change of tool turns a preset
  into "Custom". That is intended.
- Adding a file to `tests/data/*.project.json` reshuffles `tests/hostile.rs`. Run it.
