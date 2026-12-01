# Phase 3: Dressups and precedence table (commits f036fe9 – 9189a22)

[Index](README.md) · previous: [Phase 2](phase-2-strategies.md) · next: [Phase 4](phase-4-cache.md)

Extracts lead-in/out (`lead.rs`), entry (`entry.rs`: helix, ramp, plunge, link at depth), tabs (`tabs.rs`) and corner slowdown (`corner_slow.rs`) out of `cut.rs` into `src/toolpath/dressup/`, renames `cut.rs` to `plan.rs` with `Role` replacing ad-hoc flags on `Job`, and puts the cut-slot precedence table in `dressup::choose_cut` / `choose_depth` with an exhaustive table-driven unit test. Corner slowdown runs as a true `OpPath` → `OpPath` path dressup over labelled flat `MoveKind::Cut` runs. Gate: no golden file or snapshot changed (`git diff --stat 1ed42c5 -- tests/golden tests/data` is empty), no reader changed (`git diff --stat 1ed42c5 -- src/verify.rs src/replay.rs src/crosscheck.rs` is empty), `dressup/` reads only `Role` and `DressupSettings` (never operation kinds or emitter/post types), and release timing stays within ≤ +5% of the Phase 0 baseline.

## What moved where

| File | Lines | Contents |
|---|---|---|
| `src/toolpath/dressup/mod.rs` | 325 | `Role` (`Profile { inside }`, `Line`, `PocketRing { gen, entry, skin, loops }`, `Finish`, `Other`), `DressupSettings`, `CutSlots`, `DepthEntry` (`Tabs`, `Helix`, `Ramp { level_lap }`, `Plunge`), precedence table (`choose_cut`, `tabs_due`, `inner_plunge`, `choose_depth`), `emit_body` / `trochoid`, and table-driven precedence unit test |
| `src/toolpath/dressup/lead.rs` | 79 | `Lead`, `make_lead`, `emit_in`, `emit_out` |
| `src/toolpath/dressup/entry.rs` | 144 | `Helix`, `fit_helix`, `try_link`, `initial_prev_z`, `emit_approach`, `emit_helix`, `emit_ramp` |
| `src/toolpath/dressup/tabs.rs` | 108 | `resolve_intervals`, `emit_pass`, `assign_manual` |
| `src/toolpath/dressup/corner_slow.rs` | 121 | `apply(&mut OpPath, reach, slow)`, `apply_items(&mut Vec<Item>, reach, slow)` (`OpPath` → `OpPath` path dressup splitting flat `MoveKind::Cut` runs, skipping runs adjacent to `TabUp`/`TabDown`), `slow_moves`, and path-dressup unit test |
| `src/toolpath/plan.rs` | 430 | Renamed from `cut.rs`; `Job` carries `role: Role` (replacing `pocket`, `gen`, `troch`, `skin`, `entry`) + `Job::is_guard()`; `OpCtx::dressups() -> DressupSettings`; `mk_jobs`, `run_jobs`, `finish_pass`, `cut` (fills fixed dressup slots via `dressup::*`), `finish_depths`, `by_pass` |
| `src/toolpath/strategy/profile.rs` | 178 | Uses `plan::*` and `Role::Profile { inside }`; applies `dressup::corner_slow::apply(&mut path, ...)` on `OpPath` |
| `src/toolpath/strategy/pocket.rs` | 207 | Uses `plan::*`, `Role::PocketRing { .. }` and `Role::Finish`; applies `dressup::corner_slow::apply_items(&mut b.items, ...)` before `emit_rest` |
| `src/toolpath/strategy/mod.rs`, `inlay.rs`, `vcarve.rs` | — | Updated imports from `cut` to `plan` and `dressup::Role` |
| `src/toolpath/mod.rs` | 888 | Wires `mod dressup; mod plan;`, updates dependency lint to cover `plan.rs` and `dressup/*.rs`, and adds `dressups_never_read_operation_kinds` |

## Decisions / deviations from the spec

- **`Role::Finish` vs `Role::Profile { inside }` on finishing passes.** A `Profile` finishing pass (`w_leave`) keeps `Role::Profile { inside }` so it continues to receive lead, helix, tabs, ramp and corner slowdown identically to v0.8.0. A `Pocket` finishing pass (`w_leave`) uses `Role::Finish` (no lead, no helix, no ring linking, ramps like a closed contour, receives corner slowdown), matching the previous `Job { pocket: false, gen: 0 }` under `c.kind == "pocket"`.
- **Path dressup `corner_slow` skips runs adjacent to `TabUp`/`TabDown`.** `corner_slow::apply` scans maximal contiguous runs of flat `MoveKind::Cut` moves of length ≥ 3 (replacing `pts[1..]` via `slow_moves`, zero overhead when `slow <= 0.0`). Skipping runs touching `MoveKind::TabUp` or `MoveKind::TabDown` preserves the v0.8.0 rule that `tab_pass` never slows corners, without leaking tab knowledge into `plan.rs`. In `Pocket::plan`, `corner_slow::apply_items(&mut b.items, ...)` runs after main + finish / `by_pass` and before `emit_rest` because rest machining runs with `slow = 0.0`.
- **Two-part precedence table (`choose_cut` + `choose_depth`).** Separating per-cut decisions (steps 1–3: `allow_lead`, `allow_helix`, `allow_link`, `allow_tabs`, `allow_trochoid`) from per-depth decisions (steps 4–7: `DepthEntry::{Tabs, Helix, Ramp { level_lap }, Plunge}`) keeps geometry checks (`make_lead`, `fit_helix`, `try_link`, `resolve_intervals`) cleanly decoupled from pure precedence rules while still matching all 7 rows of the spec table.
- **Committed in incremental parts.** `f036fe9` (create `src/toolpath/dressup/` with `Role`, precedence table, `lead`, `entry`, `tabs`, `corner_slow` and unit tests), `9189a22` (rename `cut.rs` → `plan.rs`, wire fixed dressup slots and `corner_slow` path dressup, remove `Job` ad-hoc flags, add `dressups_never_read_operation_kinds` lint).

## Tests added

- `toolpath::dressup::tests::precedence_table_covers_every_role_and_option_combination`: exhaustive table-driven test over all 9 `Role` variants × `lead` × `helix` × `ramp` × `tabs` × stepover (45% / 50%) × depths + open paths, verifying steps 1–7 of the precedence table (including `Ramp { level_lap }` for pockets with plunging inner rings vs normal closed contours, and tabs overriding helix/ramp below `tab_top`).
- `toolpath::dressup::corner_slow::tests::path_dressup_splits_sharp_corners_and_preserves_end_point`: verifies `corner_slow::apply` splits flat `MoveKind::Cut` runs at sharp corners, preserves `OpPath.end` and non-`Cut` moves, leaves tab-adjacent runs untouched, and is a no-op when `slow <= 0.0`.
- `toolpath::tests::dressups_never_read_operation_kinds`: scans every file in `src/toolpath/dressup/` and fails if any mentions `OpParams`, `.p.kind`, or any of the 11 operation kind strings.

## Timing

Release build (`opt-level = 3`, `lto = true`), 2-core Linux container, compared against the [Phase 0 baseline](phase-0-coverage.md#timing) (`401193b`):

`cargo run --release --example op_time` (GRBL, metric, arcs off, best of 3):

| Project | Phase 0 | Phase 3 (`9189a22`) | Delta | Each operation alone (Phase 3) |
|---|---|---|---|---|
| sample oval sign (`Kind::Oval`) | 586.1 ms | 577.3 ms | −1.5% | vcarve 412.5 ms, vcarve 145.0 ms, online 8.1 ms, outside 4.8 ms |
| `examples/projects/oval-sign.project.json` | 570.1 ms | 573.9 ms | +0.7% | vcarve 416.3 ms, vcarve 141.5 ms, online 8.0 ms, outside 4.9 ms |
| sample relief (`Kind::Relief`) | 49.9 ms | 48.6 ms | −2.6% | relief 49.0 ms |
| sample shaped relief (`Kind::ShapedRelief`) | 375.0 ms | 335.1 ms | −10.6% | relief 333.0 ms |
| sample box (`Kind::Box`) | 109.6 ms | 112.8 ms | +2.9% | outside 111.3 ms |
| sample name plate (`Kind::NamePlate`) | 3.0 ms | 3.1 ms | +3.3% | outside 1.6 ms, pocket 0.3 ms, online 1.2 ms |

`cargo run --release --example gen_time` (GRBL, metric):

| Case | Phase 0 median (min) | Phase 3 median (min) | Median delta |
|---|---|---|---|
| `sample-shaped-relief` (7,541 lines, 7,225 moves, arcs off, 7 runs) | 0.388 s (0.387 s) | 0.397 s (0.389 s) | +2.3% |
| `BUSY=60` (1,064,831 lines, 1,062,660 moves, arcs off, 5 runs) | 5.245 s (5.193 s) | 5.366 s (5.320 s) | +2.3% |
| `BUSY=60` (185,711 lines, 1,062,660 moves, arcs on, 5 runs) | 5.556 s (5.335 s) | 5.441 s (5.356 s) | −2.1% |

Every benchmark stays within the ≤ +5% gate.

## Gate: what was run

- `grep -n 'kind ==' src/toolpath/mod.rs`: empty.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo run --bin putia-i18n -- extract`: 2424 texts, 0 diff in `locales/template.json`.
- `cargo test --profile fast -p putiacnc-core`: all 483 unit tests + all 50 integration test binaries passed (including all 55 golden tests in `tests/golden.rs`, `tests/tx35.rs`, `tests/corner_slow.rs`, `tests/tabs.rs`, `tests/trochoidal.rs`, `tests/i18n.rs`, `tests/docs_links.rs`, `tests/verify_programs.rs`).
- `cargo test -p putiacnc-core --lib toolpath`: all 19 debug tests passed (exercising `debug_assert_eq!(planned.path.end, e.cur)`).
- `cargo test --profile fast -p putiacnc-gui`: 268 passed, 0 failed, 4 ignored.
- `git diff --stat 1ed42c5 -- tests/golden tests/data src/verify.rs src/replay.rs src/crosscheck.rs`: empty.
- CLI (`putia-gcode`):
  - `examples/projects/oval-sign.project.json`: exit 0, 14,621 lines, cutting 11,431.3 mm, byte-identical to `tests/golden/oval-sign/grbl-metric-noarcs.nc`.
  - `tests/data/tx35_two_tools.project.json --machine examples/machines/tx35`: exit 0, 1 note (`2 arcs written as G2/G3`), 306 lines, cutting 2,133.5 mm, byte-identical to `tests/golden/tx35/tx35-stop-on.nc`.
  - `tests/data/two_ops_toolchange.project.json`: exit 0, 479 lines, cutting 5,594.0 mm.
- Release timing (`op_time`, `gen_time`, `BUSY=60` arcs off and on): all within ≤ +5% (table above).
- UI screenshots (`scripts/shot.sh`): skipped (phase 3 is a core-only refactor; no UI code changed).

## Traps for the next phase

- **Profile/Pocket `prepare` vs `plan` split for Phase 4 caching.** `Profile` and `Pocket` already run `prepare_cut` (and `mk_jobs`, plus `rest::prepare` for pockets) in `prepare()` and clone their `Prepared` payloads in `plan()`, so Phase 4 can share `Prepared` across cached plans without mutating it. Watch `cancel` checks inside `mk_jobs` / pocket ring offsets, V-carve rings, relief rasters and photo rows so cancellation meets the 100 ms target.
- **Note ordering when parallelising `prepare`.** `prepare` runs in parallel across cache misses, then `plan` and `emit_op` run in operation order. Merge `Prepared.notes` and `Planned.notes` in the exact operation order used today so `.notes.txt` goldens stay byte-identical.
- **Phase 5 corner relief slot.** `dressup::emit_body` is the single body-slot entry point for closed/open flat passes (and `tabs::emit_pass` for tabbed passes); Phase 5 corner relief plugs in right beside tabs on wall roles (`Role::Profile`, `Role::Finish`, outermost `Role::PocketRing` / `skin`) and labels moves `MoveKind::Relief` so `corner_slow::apply` can include them automatically.
