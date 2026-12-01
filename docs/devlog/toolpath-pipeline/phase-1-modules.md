# Phase 1: `src/toolpath.rs` becomes `src/toolpath/` (commits 43f89cb – 9bb7a87)

[Index](README.md) · previous: [Phase 0](phase-0-coverage.md) · next: [Phase 2](phase-2-strategies.md)

Splits the 2,695-line `src/toolpath.rs` into a directory of focused modules (`mod.rs`, `emit.rs`, `geom.rs`, `cut.rs`, and `strategy/{draw,drill,inlay,photo,pocket,profile,relief,vcarve}.rs`) as pure moves, keeping every float expression, ordering rule and public re-export intact. Gate: no golden file or snapshot changed (`git diff --stat 1ed42c5 -- tests/golden tests/data` is empty), no reader changed (`git diff --stat 1ed42c5 -- src/verify.rs src/replay.rs src/crosscheck.rs` is empty), and the initial move commit `43f89cb` records `src/toolpath.rs => src/toolpath/mod.rs` at 87% similarity under `git diff -M`.

## What moved where

| File | Lines | Contents |
|---|---|---|
| `src/toolpath/mod.rs` | 814 | Public types (`Move`, `TabMark`, `Output`, `OpTime`, `Timing`, `ToolGeo`, `ShapeKind`), formatting (`to_fixed`, `num`), `no_shapes_note` / `is_no_shapes_note`, `air_lift`, `custom_tool`, `sanity`, `generate`, `generate_with`, `read_back`, re-exports (`finish_depths`, `relief_depth`, `tool_label`, `zero_offsets`, `zero_text`, `inside_eo`) and unit tests |
| `src/toolpath/emit.rs` | 233 | `Em`, `ToolSt`, `select_tool`, `select_pen`, `op_pause`, `zero_offsets`, `zero_label`, `zero_text`, `tool_label` |
| `src/toolpath/geom.rs` | 127 | `S`, `off_raw`, `clean_paths`, `off`, `dist2`, `nearest_order`, `component_of`, `group_by_component`, `path_f`, `point_at`, `inside_eo`, `start_mid_edge`, `nearest_on_ring`, `ring_from`, `narrowest_width` |
| `src/toolpath/cut.rs` | 678 | `Job`, `OpCtx`, `mk_jobs`, `entry`, `finish_depths`, `finish_pass`, `ring_order`, `run_jobs`, `tab_iv`, `tab_pass`, `assign_manual_tabs`, `Helix`, `make_helix`, `helix_steps`, `Lead`, `make_lead`, `start_points`, `apply_starts`, `path_from`, `flat_run`, `trochoid`, `slow_moves`, `cut`, `no_toolpath_reason` |
| `src/toolpath/strategy/mod.rs` | 9 | Submodule declarations for the eight operation-kind files |
| `src/toolpath/strategy/draw.rs` | 202 | `draw_op`, `chord_inside`, `dedupe_edges`, `hatch_lines` |
| `src/toolpath/strategy/relief.rs` | 248 | `RELIEF_LEAVE`, `relief_depth`, `relief_op` |
| `src/toolpath/strategy/photo.rs` | 69 | `photo_op` |
| `src/toolpath/strategy/inlay.rs` | 148 | `emit_rings`, `inlay_op` (`inlay` and `plug`) |
| `src/toolpath/strategy/vcarve.rs` | 186 | `lost_parts`, `floor_left`, `floor_rings`, `FlatClear`, `prepare_vcarve`, `emit_vcarve` |
| `src/toolpath/strategy/drill.rs` | 54 | `prepare_drill`, `emit_drill` |
| `src/toolpath/strategy/pocket.rs` | 65 | `rest_pass`, `try_rest_fallback`, `emit_pocket` |
| `src/toolpath/strategy/profile.rs` | 50 | `prepare_jobs`, `emit_by_pass`, `emit_profile` |
| `locales/template.json` | — | Reordered 63 existing keys (`putia-i18n extract`) because `i18n_tools::scan` lists strings in sorted file-path order; zero texts added or removed |

## Decisions / deviations from the spec

- **Per-kind files live directly under `src/toolpath/strategy/`.** Placing them at their target path in phase 1 avoids a second file move in phase 2 when the `Strategy` trait and registry arrive.
- **Shared cut/dressup helpers sit in `src/toolpath/cut.rs` for now.** `mk_jobs`, `run_jobs`, `cut()`, lead, helix, tabs, corner slowdown and trochoids remain verbatim in `cut.rs` until phase 2 (`OpPath` + `plan.rs`) and phase 3 (`dressup/`).
- **Split into four move commits.** `43f89cb` (`mod.rs`, `emit.rs`, `geom.rs`), `62eddbf` (`cut.rs`), `8be0be5` (`strategy/{draw,relief,photo}.rs`), `2e1ca12` (`strategy/{inlay,vcarve,drill,pocket,profile}.rs`), plus `9bb7a87` (`locales/template.json` order refresh).

## Gate: what was run

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test -p putiacnc-core --lib`: 474 passed, 0 failed.
- `cargo test -p putiacnc-core --test golden`: 55 passed, 0 failed (all existing goldens + all 14 phase 0 cases byte-identical).
- All 49 other integration test binaries in `tests/*.rs` (including `tests/tx35.rs`, `tests/i18n.rs`, `tests/docs_links.rs`, `tests/verify_programs.rs`): all passed, 0 failed.
- `cargo test --profile fast -p putiacnc-gui`: 268 passed, 0 failed, 4 ignored (the full debug run also passed all GUI tests except `audit::operation_cards_do_not_run_out_of_the_panel`, which exceeded the 10-minute command cap on 2 cores in unoptimized debug mode and passed under `--profile fast`).
- `git diff --stat 1ed42c5 -- tests/golden tests/data src/verify.rs src/replay.rs src/crosscheck.rs`: empty.
- CLI:
  - `putia-gcode examples/projects/oval-sign.project.json -o /tmp/oval.nc`: exit 0, 14,621 lines, cutting 11,431.3 mm, byte-identical to `tests/golden/oval-sign/grbl-metric-noarcs.nc`.
  - `putia-gcode tests/data/tx35_two_tools.project.json --machine examples/machines/tx35 -o /tmp/tx35.nc`: exit 0, 1 note (`2 arcs written as G2/G3`), 306 lines, cutting 2,133.5 mm, byte-identical to `tests/golden/tx35/tx35-stop-on.nc`.
  - `putia-gcode tests/data/two_ops_toolchange.project.json -o /tmp/two.nc`: exit 0, 479 lines, cutting 5,594.0 mm.
- UI screenshots (`scripts/shot.sh`): skipped (phase 1 is a pure core module split; no UI code changed).

## Traps for the next phase

- **`locales/template.json` depends on file path order.** Moving any `tr()` / `tr_f()` / `tr_n()` / `tr_nf()` call between files changes the key order that `tests/i18n.rs` (`the_template_lists_every_text_in_the_code`) expects; re-run `cargo run --bin putia-i18n -- extract` whenever messages move across files.
- **Keep `src/toolpath/mod.rs` re-exports intact.** External crates and tests import `toolpath::{Move, TabMark, Output, OpTime, Timing, ToolGeo, ShapeKind, to_fixed, num, finish_depths, relief_depth, no_shapes_note, is_no_shapes_note, number_lines, stop_message, generate, generate_with}` and `pub(crate)` helpers `toolpath::{inside_eo, tool_label, zero_offsets, zero_text}`.
- **`Em` is still coupled to `cut.rs` and `strategy/`.** Phase 2 replaces those direct `Em` calls with `OpPath` and adds the dependency test forbidding `crate::post`, `crate::program::Event` and `emit::Em` inside `strategy/` and `dressup/`.
