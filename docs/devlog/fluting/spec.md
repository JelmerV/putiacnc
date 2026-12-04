# Fluting: depth and patterns along a path — Design Specification

2026-12-04 · first draft with phase 1

## Summary

A new operation kind, **Flute**, makes the tool follow a path on the line while its depth changes along the way. The simple part
covers what most people want: a groove that tapers in and out at its ends (the flutes of a column or a pilaster), a ramp from
one depth to another, or a constant depth. The advanced part, the **pattern**, weaves a repeating motion over that path. It can
lift the tool up and down (beads, dashes), move it from side to side (a zigzag), or do both in step (a stitch that crosses the
line lifted out of the stock, like a sewing machine).

The first target is a fluted panel. Draw four parallel lines, give them one Flute operation with a ball nose, a 4 mm depth and a
round taper, and the program carves four flutes with rounded ends. Every pass goes at most one pass depth deeper than the one
before it.

## Background

As of v0.8.0 the only way to follow a line is *Profile on the line*: one depth, in passes, with a ramp only to enter. A V-carve
varies depth, but from the shape's width, not along a path. Nothing lets the user decide the depth as a function of the
distance along a path, and nothing moves the tool sideways off the line.

What exists and is reused:

| Piece | Where | Used for |
|---|---|---|
| `Strategy` + `STRATEGIES` | `src/toolpath/strategy/mod.rs` | one new strategy, `flute.rs`; nothing else in the pipeline changes |
| `OpKind` + `Setting` table | `src/opkind.rs` | the kind, its card body (`Card::Flute`), its rows (`FluteProfile`, `FlutePattern`) |
| `PathBuilder` / `OpPath` | `src/toolpath/oppath.rs` | the moves; the emitter, posts, read-back and cross-check stay as they are |
| start points | `plan::start_points` | where a closed path's profile and pattern start |
| `ToolGeo::r_at` | `src/toolpath/mod.rs` | the width of the groove at its deepest, a note and a readout on the card |

## Goals and non-goals

Goals:

1. A Flute operation follows open and closed paths at a depth given by a profile: constant, ramp (start depth → depth) or taper
   (in length, out length), with the curve linear, smooth or round.
2. An optional pattern: a **rise** wave (lifts the tool from the profile by up to a height) and a **side** wave (moves it up to a
   distance to either side). Each wave has a shape (sine, triangle, square, saw), a size, a length along the path and a phase.
3. Ready-made patterns (beads, zigzag, dashes, stitch) set both waves. After that the user can change them, and the card then
   shows "Custom".
4. The waves can be fitted so a whole number of them covers each path (so a closed path joins up), and they can fade in and out
   at the ends.
5. Depth goes down in passes, each capped at one pass depth deeper than the one before (`min(depth(s), cap_k)`). A move down is
   held to the plunge feed along Z.
6. The card keeps the simple and the advanced parts apart. *Depth along the path* is always shown, with a side-view preview.
   *Pattern* sits behind Advanced options, with a top-view preview. Both previews draw the same numbers the generator cuts
   (`flute::preview`).
7. The math lives in core with tests (`src/flute.rs`). The G-code goes through the usual post, read-back and cross-check, and the
   independence rule holds.

Non-goals (for this sprint):

- A rotary (4th) axis that wraps the path around a turned column. The data model leaves room for it (see "Later").
- Free-form depth curves drawn by hand (keyframes). Room for it is left as a new `Profile` variant.
- Avoiding collisions between neighbouring flutes, or gouge checks with the side wave at sharp corners. The note and the preview
  are the guard; the 3D preview shows the result.
- Arcs in the output: the post's arc fitter already fits what lies on a circle.

## Architecture

```
OpParams.flute: Flute ──► flute::sample(path, closed, flute, depth, step) ──► [x, y, depth] per point
        │                         (pure, in core, tested)                          │
        │                                                                          ▼
        └──► card (gui) ──► flute::preview(flute, len, depth, n)       strategy/flute.rs: passes, caps, plunge feed, order
                              (same function: the preview is the cut)              │
                                                                                   ▼
                                                               OpPath ──► emitter ──► post ──► read-back (unchanged)
```

Everything is a function of `s`, the distance along the path. The result does not depend on the direction the path is cut in,
so an open path can be cut from either end, and *alternate passes* simply reverses the points.

## Data model

`OpParams.flute: Option<Flute>` (JSON key `flute`; `None` = `Flute::default()`, a smooth taper of 20 mm at each end). It is a
typed, nested payload, the shape the extensible-architecture sprint wants for every kind (§5.2), so it needs no migration
later. It is kept when the kind changes, so switching away and back restores it.

```json
"flute": {
  "profile": { "mode": "taper", "in": 25, "out": 25, "curve": "round" },
  "rise":    { "shape": "sine", "amp": 2.5, "len": 6, "phase": 180 },
  "side":    { "shape": "triangle", "amp": 3, "len": 12 },
  "fit": true, "fade": 5, "alt": true
}
```

| Field | Meaning |
|---|---|
| `profile.mode` | `constant`, `ramp` (`start` mm → the operation's depth), `taper` (`in`, `out` mm; shrunk in proportion when they do not fit) |
| `profile.curve` | `linear`, `smooth` (smoothstep), `round` (quarter circle: steep at the surface, flat at the bottom) |
| `rise` | `depth(s) = profile(s) − amp · lift(s)`; `lift` runs 0..1 and starts at the bottom. A rise taller than the profile lifts the tool out of the stock |
| `side` | offset `amp · swing(s)` along the left normal; `swing` runs −1..1 and starts on the line, going left |
| `fit` | stretch the waves so a whole number of the longest fits each path; the other wave keeps its ratio |
| `fade` | the waves grow from nothing over this length at each end |
| `alt` | open paths: every other pass goes backwards (no travel back to the start) |

The operation's *Depth* row is the profile's deepest point (a ramp's `start` may be deeper: then that is the deepest). *Pass*
is the usual depth per pass. *Cut direction* is greyed out ("This kind of operation has no cut direction").

## Sampling and passes

- `flute::sample` keeps every corner of the path. When the depth or the offset bends (a wave, a smooth or round curve, a fade),
  it puts in points every 0.25 mm, and never more than 1/48 of the shortest wave apart. It also puts points at the ends of a
  taper, the ends of a fade and at every jump of a square or saw wave, where it writes two points in the same place: before the
  jump and after it. A constant or linear profile with no pattern stays at the path's own corners. More than 2,000,000 points on
  one path stops the operation with a message to make the waves longer.
- At a corner the side offset follows the bisector of the two edges. A wide side wave on a sharp corner makes a loop; the preview
  and the 3D view show it.
- Passes: `n = ceil(deepest / pass)`. Pass `k` cuts `min(depth(s), deepest · k / n)`. Points above the surface stay above it,
  never higher than the safe height. A closed path goes straight on into the next pass. An open path either retracts and goes back
  to its start, or, with `alt`, reverses.
- Straight runs of a pass (a capped bottom, the middle of a taper) are written as one move (`straighten`, within 0.5 µm).
- A move down is held to the plunge feed along Z: `feed = min(feed, plunge · len / |dz|)`.

## UI and user flow

The Operations step gets a **Flute** button beside V-carve, using the selected shapes like every other cut. A new flute starts
with a ball nose (else a V-bit) and the default taper.

The card (`Card::Flute`):

```
Type  [Flute]                     Cut [— greyed —]
Tool  [6 mm ball nose      ▾]     groove 6 mm wide at its deepest
Depth [4.0] mm                    Pass [2.0] mm   2 passes

┌ Depth along the path ───────────────────────────────────────┐
│ Shape  (•) Constant  ( ) Ramp  ( ) Taper in and out         │
│ In [25] mm   Out [25] mm   Curve [Round ▾]                  │
│ ▁▂▅▇████████████████████████████████████████▇▅▂▁  side view │
└──────────────────────────────────────────────────────────────┘
▸ Advanced options (1 on)
┌ ☑ Pattern ──────────────────────────────────────────────────┐
│ Preset [Stitch (over the line) ▾]                           │
│ Up and down  [Sine ▾]  height [2.5] mm  every [6] mm  at [180]° │
│ Side to side [Triangle ▾] width [3] mm  every [12] mm at [0]°   │
│ ☑ Whole waves on each path   Fade in/out [5] mm             │
│ ╱╲╱╲╱╲╱╲╱╲╱╲╱╲╱╲  top view       ∿∿∿∿∿∿∿∿  side view        │
└──────────────────────────────────────────────────────────────┘
☐ Alternate direction on open paths   (Advanced)
Air cut · Pause · Custom feeds          (Advanced, as everywhere)
```

Rules that keep it clear:

- *Depth along the path* is always visible: it is the operation. Each mode shows only its own fields.
- *Pattern* is one row (`Setting::FlutePattern`) in the Advanced group. Turned on, it counts in "Advanced options (n on)" and
  stays visible when the options are folded, like every advanced row that is on.
- A preset fills both waves. Any change after that shows "Custom" (`Pattern::of`). Picking *None* turns the pattern off.
- The previews draw `flute::preview` over a straight length: the operation's longest path, or 100 mm without shapes. What you
  see is what is cut.

## Verification

- `src/flute.rs` unit tests: the curves, the wave shapes and phases, each profile, rise and side, fade, fit, sampling (corners
  kept, the step respected, jumps written as two points, a closed path closes, too many points refused), presets recognised
  until changed, the JSON keys round-trip and an unknown mode is refused.
- `src/toolpath/strategy/flute.rs`: `straighten` keeps bends and merges straight runs.
- `tests/flute.rs`: generating `tests/data/flute_column.project.json` and replaying the G-code (independent reader) gives the
  deepest Z at −depth, open flutes starting and ending at Z0, the stitch lifting above Z0, no pass deeper than one pass depth
  below the previous at the same place, and the export checks passing.
- Golden snapshot `flute_column` (new, reviewed by hand).
- CLI: `putia-gcode tests/data/flute_column.project.json`, with the notes read.
- UI (phase 2): `scripts/shot.sh` on a project with a Flute operation, the card with the pattern on and off.

## Roadmap

| Phase | What | Gate | Status |
| --- | --- | --- | --- |
| [1](phase-1-core.md) | Core: `flute.rs`, `OpKind::Flute`, strategy, fixture, golden, tests | all tests and clippy pass; no existing golden changes; the CLI writes a verified program | done |
| 2 | Card: Flute button, *Depth along the path* with the side-view preview, *Pattern* with presets and the top view, the `op_card_rows` fixture | opkind_cards and the panel lints pass; screenshots of the card checked | done in phase 1 |
| 3 | Polish: per-path flip (which end a taper's `in` is on), the canvas showing the side offset before generating, a "Fluted column" sample | sample project generates and verifies | open |

## Later (not scheduled)

- **Rotary axis**: wrap X (or Y) round a cylinder of the stock's diameter and write A. The sampler already gives `[s, depth,
  offset]`, so a rotary column is a different mapping of the same points to machine axes, done in the strategy and not in
  `flute.rs`.
- **Keyframes**: `Profile::Points { pts: [(fraction, depth)] , curve }`, drawn on the side-view preview.
- **Depth from a picture** along the path.

## Risks and decisions

| Risk | Impact | Mitigation |
|---|---|---|
| Many points on long patterned paths | big files, slow preview | 0.25 mm step, straight runs merged, 2 M point limit with a message |
| Side wave with a large size at sharp corners | loops, gouges | bisector normal; the preview and the 3D view show it; documented |
| Rise above the surface moves at feed in the air | slow | acceptable for patterns; capped at the safe height |

| Date | Question | Decision |
|---|---|---|
| 2026-12-04 | A new kind or an option on *Profile on the line*? | A new kind: its card is different (a profile and a pattern instead of tabs, leads and ramps), and the `Strategy` table makes a kind cheap |
| 2026-12-04 | Flat fields on `OpParams` or a nested payload? | Nested `flute` struct, typed with serde tags: the form the typed-payload phase wants, and a pattern needs two waves of the same type |
| 2026-12-04 | Proportional passes (the whole profile scaled) or capped passes? | Capped: no pass takes more than one pass depth anywhere, which is what *Pass* promises everywhere else |
| 2026-12-04 | How a stitch is described | Two waves (rise at half the length of the side wave, phase 180°) and no special kind of pattern, so any custom mix is possible and the preset is only a starting point |
