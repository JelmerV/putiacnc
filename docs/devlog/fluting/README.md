# Devlog: fluting (depth and patterns along a path)

A new **Flute** operation: the tool follows a path while its depth changes along it. The simple part is a constant depth, a ramp,
or a taper in and out for the flutes of a column. The advanced part is a pattern woven over the path: rises, side-to-side waves,
and stitches. The math is in `src/flute.rs`, and the operation is one more `Strategy` in the toolpath pipeline.

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it did | PR | Gate | Status |
|---|---|---|---|---|
| [1: core and card](phase-1-core.md) | `flute.rs`, `OpKind::Flute`, the strategy, fixture and golden; the card with both previews (phase 2 of the spec pulled in) | | all tests and clippy; no existing golden changed | done |
| 3: polish | per-path flip, sample project, the canvas showing the offset before generating | | | open |

Next: phase 3. Start with "Traps for the next phase" in [phase 1](phase-1-core.md).

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 2026-12-04 | 1 | A kind of its own with a nested, typed `flute` payload | a different card; the payload is the form the typed-payload work wants |
| 2026-12-04 | 1 | Capped passes, `min(depth(s), cap_k)` | no pass takes more than *Pass* anywhere |
| 2026-12-04 | 1 | Patterns are two waves plus presets, no special kinds | any mix stays possible; a preset is only a start |

## Where the code lives

| Path | What |
|---|---|
| `src/flute.rs` | settings (`Flute`, `Profile`, `Wave`, `Pattern`), `at`, `sample`, `preview`, `fit_scale`, `cut_radius` |
| `src/toolpath/strategy/flute.rs` | the strategy: tracks, passes, plunge-held feed, `straighten` |
| `src/opkind.rs` | `OpKind::Flute`, `Card::Flute`, `Setting::FluteProfile` / `FlutePattern` |
| `gui/src/panels/flutecard.rs` | the two card sections and their previews |
| `tests/flute.rs`, `tests/data/flute_column.*` | read-back tests and the golden snapshot |

## Open problems carried forward

- None found yet in the phase 1 gate. Ideas for later are in [spec.md](spec.md), "Later".
