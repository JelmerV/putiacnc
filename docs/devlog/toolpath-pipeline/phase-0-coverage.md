# Phase 0: byte coverage and timing baseline (commits ecc4468, 401193b)

[Index](README.md) · next: [Phase 1](phase-1-modules.md)

Closes the golden-matrix coverage gap for every path `cut()` and the operation branches take before any refactor begins, and adds `examples/op_time.rs` with baseline timings. Gate: only new golden files added (`git diff --stat 39b5752 -- tests/golden tests/data` touches only `tests/golden/README.md` and the 14 new `tests/golden/opt-*/` folders); deterministic across runs, single-thread execution (`RAYON_NUM_THREADS=1`, `--test-threads=1`) and `LC_ALL=C`.

## What moved where

- `tests/golden.rs` (`mod matrix::cases` and 14 new `golden_opt_*` tests): 14 new option cases covering every branch of `cut()` and the per-kind generation logic that the existing matrix and snapshots did not pin byte for byte.
- `tests/golden/opt-*/`: 140 new files (70 `.nc` + 70 `.notes.txt`, 1.2 MB total), five built-in dialects × metric × arcs off, documented in [`tests/golden/README.md`](../../../tests/golden/README.md).
- `examples/op_time.rs` (new): measures whole-project and per-operation generation times on the fixed golden machine (GRBL, metric, arcs off).

## New golden option cases

| Case | Covers |
|---|---|
| `opt-lead` | Outside rectangle + inside circle with 2 mm lead-in/out arcs (`waste_inside` false and true), plus a tight 1.85 mm radius inside circle exercising `lead_skipped` (1 path noted) |
| `opt-helix` | Outside rectangle (hitting `start_mid_edge` fallback) + outside circle, pocket with island (outer ring helix + inner ring linking at depth), plus a tight 1.85 mm inside circle exercising `helix_skipped` (1 path noted) |
| `opt-corner-slow` | `pocket_island` with 50% corner slowdown (`slow_moves`) |
| `opt-finish-pass` | Outside profile (`f_pass = None`, multi-step) and pocket (`f_pass = Some(0.0)`, full depth) leaving 0.3 mm on walls (`w_leave`, `finish_depths`, `finish_pass`) |
| `opt-adaptive` | 55 × 38 mm pocket with 14 × 12 mm island, 6 mm cutter, 18% adaptive clearing (rounded inner rings and narrow-finger difference) |
| `opt-manual-tabs` | `outside_holes` with two anchored manual tabs (`assign_manual_tabs`, `tab_pass`) |
| `opt-start-points` | Outside (`climb`) and inside (`conv`) rectangles with shape start points (`start_points`, `apply_starts`, `path_from`) |
| `opt-open-line` | Open L-shaped polyline on the line over 3 depths (`at_end` back-and-forth) |
| `opt-drill-peck` | 3 circles nearest-first, a drill point, a wide circle and a square, 6 mm in 2 mm pecks (order, peck retracts, wide and non-circle notes) |
| `opt-vcarve-flat` | 90° 12 mm V-bit + 3 mm flat end mill on a 60 × 40 mm rectangle, 2 mm flat depth (sloped walls, flat clearing, `floor_left` / `floor_rings` corner cleanup) |
| `opt-tabs-lead` | Outside rectangle with auto tabs + 2 mm lead-in/out (lead wraps both plain passes above tab top and tabbed passes below) |
| `opt-tabs-helix` | Outside rectangle with auto tabs + helical entry (passes above tab top helix in; passes below plunge and lift over tabs) |
| `opt-ramp-so-45` | `pocket_island` ramped at 45% stepover (`inner_plunge = true`: outer rings level every depth, inner rings link at depth) |
| `opt-ramp-so-50` | `pocket_island` ramped at 50% stepover (`inner_plunge = false`: inner rings ramp, levelling lap on the last depth only) |

## Decisions / deviations from the spec

- **Base commit is `39b5752` (after PR #16 and PR #17).** Since the spec was written at `v0.8.0` (`8cd152a`), PR #16 added finishing-pass depth control (`f_pass`) and PR #17 replaced Clipper (C++) with `i_overlay` (pure Rust). `opt-finish-pass` pins both `f_pass = None` and `f_pass = Some(0.0)`, and the baseline timings below reflect `i_overlay`.
- **Compact `opt-adaptive` geometry.** Running `pocket_island` at the default 12% adaptive stepover took 127 s in debug mode across the 5 dialects; a dedicated 55 × 38 mm pocket with a 14 × 12 mm island and a 6 mm cutter at 18% adaptive stepover exercises the same code paths (`gen = 0`, rounded inner rings, narrow-finger difference, linking) in under 3 s.
- **`opt-lead` inside profile uses a circle.** A sharp inside 90° rectangle corner has no room for tangent lead arcs at the corner, so using a 12 mm radius circle + a 1.85 mm radius circle verifies both successful inside lead-in/out and `lead_skipped`.

## Timing

Release build (`opt-level = 3`, `lto = true`), 2-core Linux container, baseline at `401193b`:

`cargo run --release --example op_time` (GRBL, metric, arcs off, best of 3):

| Project | Whole project | Each operation alone |
|---|---|---|
| sample oval sign (`Kind::Oval`) | 586.1 ms | vcarve 412.4 ms, vcarve 141.6 ms, online 8.0 ms, outside 4.7 ms |
| `examples/projects/oval-sign.project.json` | 570.1 ms | vcarve 410.7 ms, vcarve 142.2 ms, online 8.0 ms, outside 4.8 ms |
| sample relief (`Kind::Relief`) | 49.9 ms | relief 47.7 ms |
| sample shaped relief (`Kind::ShapedRelief`) | 375.0 ms | relief 371.6 ms |
| sample box (`Kind::Box`) | 109.6 ms | outside 107.7 ms |
| sample name plate (`Kind::NamePlate`) | 3.0 ms | outside 1.5 ms, pocket 0.3 ms, online 1.2 ms |

`cargo run --release --example gen_time` (GRBL, metric):

| Case | Lines | Moves | Runs | Min | Median | Max |
|---|---|---|---|---|---|---|
| `sample-shaped-relief` (arcs off) | 7,541 | 7,225 | 7 | 0.387 s | 0.388 s | 0.406 s |
| `BUSY=60` (arcs off) | 1,064,831 | 1,062,660 | 5 | 5.193 s | 5.245 s | 5.328 s |
| `BUSY=60` (arcs on) | 185,711 | 1,062,660 | 5 | 5.335 s | 5.556 s | 5.647 s |

## Gate: what was run

- `cargo test -p putiacnc-core --test golden`: 55 passed, 0 failed (all 41 existing golden & snapshot tests plus all 14 new `golden_opt_*` tests, `every_case_has_a_test`, and `golden_dirs_have_a_project`).
- `RAYON_NUM_THREADS=1 LC_ALL=C cargo test -p putiacnc-core --test golden -- --test-threads=1 golden_opt_`: 19 passed, 0 failed (10.47 s).
- `git diff --stat 39b5752 -- tests/golden tests/data`: only `tests/golden/README.md` and the 14 new `tests/golden/opt-*/` directories; zero existing golden files or snapshots modified.
- `cargo run --release --example op_time` and `gen_time` (plain, `BUSY=60`, `BUSY=60 arcs`): all ran cleanly.
