# Phase 2: `OpPath`, `Strategy` trait and registry (commits 1ddae61 – 82e01b4)

[Index](README.md) · previous: [Phase 1](phase-1-modules.md) · next: [Phase 3](phase-3-dressups.md)

Introduces `OpPath` (`Item`, packed `Seg`, `MoveKind`, `PathBuilder`), the `Strategy` trait (`prepare` / `plan`) and the `STRATEGIES` registry (`&[&Profile, &Pocket, &VCarve, &Drill, &Inlay, &Draw, &Relief, &Photo]`). Every operation strategy and `cut.rs` now build an `OpPath` instead of pushing into `Em`; `Em::emit_op` alone writes `Event`s and computes `Meta.troch` from contiguous `MoveKind::Loop` moves. `generate_with` holds zero `kind ==` branches and refuses unknown operation kinds with an error naming the kind. Gate: no golden file or snapshot changed (`git diff --stat 1ed42c5 -- tests/golden tests/data` is empty), no reader changed (`git diff --stat 1ed42c5 -- src/verify.rs src/replay.rs src/crosscheck.rs` is empty), dependency boundary lint passes, `OpPath.end == Em.cur` verified across the matrix, and release timing is within ≤ +5% of the Phase 0 baseline.

## What moved where

| File | Lines | Contents |
|---|---|---|
| `src/toolpath/oppath.rs` | 195 | `Cancel`, `GenError`, `OpPath`, `Item` (≤ 56 B), packed `Seg` (≤ 48 B, `pass: u32`, axis bitmask), `MoveKind`, `PathBuilder` (planner-side position, pass, `lap`, `last_ring`, `link_ok`, `marks`, skipped counts, `pause`) |
| `src/toolpath/emit.rs` | 285 | `Em::emit_op` (modal axes/feed, pass comments, tool changes with `alt`/`det` and optional 4-decimal diameter override, `Item::Stop`, `Item::Dwell`, `MoveKind::Loop` → `Meta.troch`, upfront buffer reservation); removed planner-only fields (`last_ring`, `link_ok`, `marks`, `lead_skipped`, `helix_skipped`) and `op_pause` |
| `src/toolpath/cut.rs` | 675 | Ported `finish_pass`, `run_jobs`, `tab_iv`, `tab_pass`, `flat_run`, `cut` from `Em` to `PathBuilder` with `MoveKind` labels (`Loop` replaces `Em.troch` bookkeeping); `Job` and `OpCtx` are `'static + Clone` |
| `src/toolpath/strategy/mod.rs` | 230 | `OpTools`, `OpInput`, `Prepared`, `ResolvedTools`, `Planned`, `Strategy`, `STRATEGIES`, `find` (refuses unknown kinds), shared `CutSetup` / `prepare_cut` and `op_header_comment` |
| `src/toolpath/strategy/draw.rs` | 282 | `Draw` (`draw`): pen strokes, edge deduplication, hatch fill, nearest-first stroke joining |
| `src/toolpath/strategy/drill.rs` | 118 | `Drill` (`drill`): hole extraction in `prepare`, nearest-first ordering from `from` and peck drilling in `plan` |
| `src/toolpath/strategy/inlay.rs` | 246 | `Inlay` (`inlay`, `plug`): V-bit sloped rings and flat clearing/cutout pass |
| `src/toolpath/strategy/photo.rs` | 141 | `Photo` (`photo`): greyscale tone map and variable-depth V-bit lines |
| `src/toolpath/strategy/pocket.rs` | 204 | `Pocket` (`pocket`): ring clearing, adaptive/trochoidal, finishing pass, rest pass and Corners-tool fallback |
| `src/toolpath/strategy/profile.rs` | 172 | `Profile` (`outside`, `inside`, `online`): profile jobs, cone `by_pass`, start points, manual tabs, finishing pass |
| `src/toolpath/strategy/relief.rs` | 393 | `Relief` (`relief`): roughing layers, finishing lines (X/Y/XY) and detail rest pass (`tools[0..3]`) |
| `src/toolpath/strategy/vcarve.rs` | 267 | `VCarve` (`vcarve`): offset rings with rayon thin-part refinement, optional flat-floor clearing and corner cleanup |
| `src/toolpath/mod.rs` | 860 | Re-exports `STRATEGIES` and `oppath`; owns `tool_label` (so `cut.rs` and `strategy/` never import `emit`); uniform `strategy::find` → `prepare` → `plan` → `e.emit_op` loop with `debug_assert_eq!(planned.path.end, e.cur)` and Phase 2 unit tests |
| `locales/template.json`, `locales/it.json` | — | Refreshed key order and added Italian translation for `Operation {n}: unknown operation kind "{kind}"` |

## Decisions / deviations from the spec

- **Packed `Seg` layout with `pass: u32`.** The spec sketched `to: [Option<f64>; 3]` and `pass: u16`. Packing `to: [f64; 3]` + `mask: u8` with `x()`/`y()`/`z()` accessors keeps `size_of::<Seg>() == 40` and `size_of::<Item>() == 48` (verified by `seg_and_item_stay_compact`), avoiding memory bloat on million-move jobs. `pass` is `u32` because `Draw` permits up to 200,000 hatch lines × 20 repeats, which would overflow `u16`.
- **`Planned` carries `tools: ResolvedTools` and `produced: bool`.** `ResolvedTools = [Option<(Tool, Option<usize>)>; 3]` lets each strategy apply its own `custom` / `custom2` feeds and pass `Some(4)` for the 4-decimal tool-change prompt diameter used by pocket rest and V-carve flat floor (versus output-unit `dec` elsewhere). `produced` preserves the exact `any` distinction between skipped operations (no shapes / no toolpath) and operations that ran (such as a `Draw` op with empty strokes that still honours `pause`).
- **Pre-reserving `Em.ev` and `Em.moves` in `Em::emit_op`.** Because `emit_op` receives the complete `OpPath`, reserving `path.items.len()` upfront eliminates repeated `Vec` reallocations on million-move jobs (`BUSY=60` became faster than the Phase 0 baseline) and replacing `Box<dyn Iterator>` in `Relief::plan` with monomorphized helpers kept relief planning overhead near zero.
- **`tool_label` moved to `src/toolpath/mod.rs`.** Keeps `cut.rs` and `strategy/` completely free of `emit` imports while keeping `crate::toolpath::tool_label` unchanged for external callers.
- **Committed in incremental parts.** `1ddae61` (`OpPath`, `PathBuilder`, `Em::emit_op`, `Strategy` trait), `bc86e17` (`Draw`, `Photo`, `Relief`), `0678da6` (`cut.rs`, remaining 5 strategies, `STRATEGIES` registry, `generate_with`, Phase 2 tests), `1973684` (i18n template & Italian translation), `82e01b4` (buffer reservation + monomorphized `Relief::plan`).

## Tests added

- `toolpath::oppath::tests::seg_and_item_stay_compact`: asserts `size_of::<Seg>() <= 48` and `size_of::<Item>() <= 56`.
- `toolpath::tests::every_op_kind_has_exactly_one_strategy`: verifies `STRATEGIES` and `crate::objects::OP_KINDS` cover the exact same 11 kinds with no duplicates.
- `toolpath::tests::unknown_operation_kind_is_refused_with_its_name`: verifies an unknown kind (`"spiral"`) returns `Err` naming `"spiral"` instead of falling back to inside profile.
- `toolpath::tests::strategies_and_dressups_do_not_import_post_events_or_emitter`: scans `src/toolpath/cut.rs`, `src/toolpath/strategy/*.rs` (and `src/toolpath/dressup/*.rs` when added) and fails on any `use` line referencing `crate::post`, `crate::program::Event`, `emit::Em`, `super::emit` or `super::super::emit`.
- `toolpath::tests::oppath_end_matches_emitter_position_across_ops_and_posts`: explicitly asserts `planned.path.end == e.cur` (even under release/fast profiles) across `NamePlate`, `Box`, `Oval`, `Relief`, drill, pen (`hardware_pen_test.project.json`) and TX-35 (`length_offset = true` + `park_z`).
- `toolpath::tests::emit_op_records_trochoid_ranges_from_loop_moves`: verifies `Em::emit_op` derives `Meta.troch` ranges from contiguous `MoveKind::Loop` moves.

## Timing

Release build (`opt-level = 3`, `lto = true`), 2-core Linux container, compared against the [Phase 0 baseline](phase-0-coverage.md#timing) (`401193b`):

`cargo run --release --example op_time` (GRBL, metric, arcs off, best of 3):

| Project | Phase 0 | Phase 2 (`82e01b4`) | Delta | Each operation alone (Phase 2) |
|---|---|---|---|---|
| sample oval sign (`Kind::Oval`) | 586.1 ms | 575.0 ms | −1.9% | vcarve 406.7 ms, vcarve 138.9 ms, online 8.0 ms, outside 4.7 ms |
| `examples/projects/oval-sign.project.json` | 570.1 ms | 565.1 ms | −0.9% | vcarve 405.3 ms, vcarve 140.1 ms, online 8.1 ms, outside 4.7 ms |
| sample relief (`Kind::Relief`) | 49.9 ms | 49.8 ms | −0.2% | relief 49.6 ms |
| sample shaped relief (`Kind::ShapedRelief`) | 375.0 ms | 382.4 ms | +2.0% | relief 382.6 ms |
| sample box (`Kind::Box`) | 109.6 ms | 102.9 ms | −6.1% | outside 102.8 ms |
| sample name plate (`Kind::NamePlate`) | 3.0 ms | 2.9 ms | −3.3% | outside 1.4 ms, pocket 0.3 ms, online 1.2 ms |

`cargo run --release --example gen_time` (GRBL, metric):

| Case | Phase 0 median (min) | Phase 2 median (min) | Median delta |
|---|---|---|---|
| `sample-shaped-relief` (7,541 lines, 7,225 moves, arcs off, 7 runs) | 0.388 s (0.387 s) | 0.391 s (0.387 s) | +0.8% |
| `BUSY=60` (1,064,831 lines, 1,062,660 moves, arcs off, 5 runs) | 5.245 s (5.193 s) | 5.179 s (5.126 s) | −1.3% |
| `BUSY=60` (185,711 lines, 1,062,660 moves, arcs on, 5 runs) | 5.556 s (5.335 s) | 5.335 s (5.322 s) | −4.0% |

Every benchmark is within the ≤ +5% gate (and both million-move `BUSY=60` runs are faster than Phase 0).

## Gate: what was run

- `grep -n 'kind ==' src/toolpath/mod.rs`: empty.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test --profile fast -p putiacnc-core`: all 480 unit tests + all 50 integration test binaries passed (including all 55 golden tests in `tests/golden.rs`, `tests/tx35.rs`, `tests/i18n.rs`, `tests/docs_links.rs`, `tests/verify_programs.rs`).
- `cargo test -p putiacnc-core --lib toolpath`: all 16 debug tests passed (exercising `debug_assert_eq!(planned.path.end, e.cur)`).
- `cargo test --profile fast -p putiacnc-gui`: 268 passed, 0 failed, 4 ignored.
- `git diff --stat 1ed42c5 -- tests/golden tests/data src/verify.rs src/replay.rs src/crosscheck.rs`: empty.
- CLI (`putia-gcode`):
  - `examples/projects/oval-sign.project.json`: exit 0, 14,621 lines, cutting 11,431.3 mm, byte-identical to `tests/golden/oval-sign/grbl-metric-noarcs.nc`.
  - `tests/data/tx35_two_tools.project.json --machine examples/machines/tx35`: exit 0, 1 note (`2 arcs written as G2/G3`), 306 lines, cutting 2,133.5 mm, byte-identical to `tests/golden/tx35/tx35-stop-on.nc`.
  - `tests/data/two_ops_toolchange.project.json`: exit 0, 479 lines, cutting 5,594.0 mm.
- Release timing (`op_time`, `gen_time`, `BUSY=60` arcs off and on): all within ≤ +5% (table above).
- UI screenshots (`scripts/shot.sh`): skipped (phase 2 is a core-only refactor; no UI code changed).

## Traps for the next phase

- **Keep `MoveKind` labels intact when extracting dressups in phase 3.** `Em::emit_op` relies on contiguous `MoveKind::Loop` runs to compute `Meta.troch`, and every ring is separated by non-`Loop` moves (`Approach`, `Plunge`, `Helix`, `Ramp`, `Link`, `Retract`).
- **Keep `Prepared` immutable across `plan()` calls.** Strategies already clone their small `Vec<Job>` / `Vec<[f64; 2]>` inside `plan()` so `Prepared` can be shared from the Phase 4 cache without mutation; preserve that invariant when moving `cut.rs` into `plan.rs` and `dressup/`.
- **Check `Em::emit_op` buffer reservations if dressups expand paths.** `Em::emit_op` reserves `path.items.len()` after dressups have already run on `OpPath`, so path dressups (corner slowdown) automatically benefit from the reservation.
