# Phase 0: guards

[Index](../README.md) · [Specification](spec.md) · [Next: phase 1](phase-1-shape-ids.md)

Phase 0 finished the sprint guards: history now classifies every project field as drawing, rest or view; compound drawing-and-operation steps are atomic under both undo scopes; mirrored shapes keep the start point; and the two authorized golden cases pin the current live-array and mirrored-start behavior. No existing G-code golden changed.

## What moved where

- `src/history.rs`: `backdrop` and `relief` now belong to Drawing. `act` and `hidden_ops` belong to View, so they are neither compared nor restored. `History::step` no longer splits a `Kind::Both` entry under `Scope::Drawing`: undo and redo restore both halves atomically under `Scope::Drawing` and `Scope::All`, and the opposite stack receives a `Kind::Both` entry. Pure `Kind::Project` steps remain outside the drawing scope.
- `tests/history_fields.rs`: exhaustive one-field coverage for `ProjectData`. Drawing and rest fields create one undo step and restore; view fields create none and remain untouched.
- `src/shapes.rs`: `mirror_x` and `mirror_y` take the start point before mirroring, mirror that point with the shape, and measure it again after the outline is reversed.
- `tests/golden.rs`, `tests/golden/README.md`: added the authorized `opt-mirror-start` and `live-array` cases.

## Tests

- `cargo test -j 2 --lib history -- --nocapture`: 13 passed.
- `cargo test -j 2 --test history_fields -- --nocapture`: 3 passed.
- `cargo test -j 2 --lib start_tests -- --nocapture`: 4 passed.
- `cargo test -j 2 --test golden golden_opt_mirror_start -- --nocapture`: 1 passed.
- `cargo test -j 2 --test golden golden_live_array -- --nocapture`: 1 passed.
- Existing tracked golden expected files have no diff. The only golden additions are the two authorized cases above.

## Regression coverage

The history unit tests cover Delete, Mirror and Rotate of shapes carrying manual tabs under both `Scope::Drawing` and `Scope::All`. They verify the tabs return with their shapes, remain on the correct outlines, and leave no split entry on either stack. The mirror tests cover a square, rounded rectangle and irregular polygon in both mirror directions.

## Performance baseline

Measured on `93b6c4a` via three back-to-back runs of `cargo test -p putiacnc-gui --release frame_times_2d_at_scale -- --ignored --nocapture` on Linux 6.18.65, 2-vCPU Intel(R) Xeon(R) CPU @ 2.30GHz (5,000 shapes, 505,000 moves):

| Metric (5,000 shapes) | Run 1 | Run 2 | Run 3 | Median of 3 |
|---|---:|---:|---:|---:|
| `at rest` | 31.5 ms | 37.9 ms | 32.4 ms | **32.4 ms** |
| `updating` | 30.5 ms | 46.4 ms | 54.3 ms | **46.4 ms** |
| `all selected` | 43.2 ms | 49.7 ms | 48.5 ms | **48.5 ms** |

## Deviations and traps

- The `live-array` golden was recorded after the mirror start-point fix, as the specification requires, so it does not pin the old start-point bug.
- `Kind::Both` is intentionally not eligible for a drawing-only partial restore. The drawing scope takes the complete dependent step.

## Next

[Phase 1](phase-1-shape-ids.md) adds stable shape ids and id-invariant manual-tab cache keys.
