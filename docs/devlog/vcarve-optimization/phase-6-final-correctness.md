# Phase 6 final: correctness and integration pass

Last pass of the V-carve optimization sprint, on top of the stabilization (`phase-6-stabilization.md`). It adds no
machining feature and starts no Phase 7. It closes five safety findings (Workstream A), runs the full gates and benchmarks
(B), and moves the whole sprint onto current `main` as one integration branch (C).

## Workstream A: findings

Each issue was reproduced before it was fixed. None proved invalid; two of them also exposed gaps in the oracle (A5).

### A1. Full-retract fallback was trusted, not validated

**Reproduced:** `select_transition` fell back to lift → traverse at safe Z → plunge whenever no stay-down or partial link
was legal, and wrapped that path in a `ValidatedTransition` without checking it. A clamp under the traverse, a safe Z above
the machine's Z travel, an entry outside X/Y travel, or a holder that reaches the stock at the entry depth all produced
a "validated" retract.

**Fix (`stock/transition.rs`, `stock/obstacles.rs`):**
- Candidates are now plain `TransitionPath`s. A `ValidatedTransition` can be built only by `validate_transition` (stay-down,
  backtrack, partial links) or `validate_full_retract`.
- The retract is the real emitted sequence: a vertical lift to safe Z, a traverse at safe Z, a rapid approach that stops
  `0.5 mm` above the stock top, then the plunge. `validate_full_retract` refuses any rapid that moves horizontally or downward at
  or below the stock. It then checks every segment with `ObstacleChecker::full_retract_move_hazard`:
  - configuration: `ConfigViolation::SafeZBeyondTravel` (with known Z travel) and `ConfigViolation::SafeZBelowStock`;
  - no non-finite coordinates;
  - machine X/Y travel, checked only when travel is known;
  - holder stick-out against the entry depth (`entry_depth + Z_CLEAR_MARGIN >= stick`);
  - clamps against the cutter/shank body and the holder (`checks::clamp_contact_seg`, in the same frame as `checks::run`).
- **Unknown machine information is a separate outcome.** If the travel, holder or clamp data is missing (`MachineKnowledge::Unknown(Travel | Holder | Clamps)`),
  a retract with no known hazard becomes `Transition::UnverifiedRetract`. That is a different type from `ValidatedTransition`:
  no stay-down links are used, and the op gets a note: *"Op n: the machine's travel is not known, so the V-carve retracts
  to safe Z between cuts without checking machine travel, and uses no stay-down links."* (or the holder/clamp variant)
- **A known unsafe configuration is a structured failure.** If no candidate is legal, `select_transition` returns
  `Err(TransitionFailure { from, to, hazard: RetractHazard })`. The route scorer counts that schedule as infinitely expensive
  and tries the others. If every schedule is illegal, the error reaches the operation:
  *"Op 1: no safe move between V-carve cuts from X… Y… to X… Y…: the tool runs into clamp 1 even at safe Z"*
- `plan()` also refuses up front when the holder check is on and the V-bit or flat mill would cut deeper than its stick-out
  (*"Op n: … sticks out s mm below its holder but cuts d mm into the stock: the holder would reach the stock."*).

**Tests:** `stock::tests::full_retract_validated_with_known_machine`,
`full_retract_unknown_machine_is_unverified_not_validated`,
`full_retract_known_hazards_fail_with_structured_reason` (Z travel, X travel, clamp under the traverse, clamp with an unknown
machine, stick-out), and `clamp_blocking_retract_also_blocks_short_link`.

### A2. `GuardSeg::carved_z` over-claimed depth past a sloping segment's end

**Reproduced:** for a flat tool, the swept depth at a point was taken from the segment point at the *clamped* projection.
Beyond the end of a sloping segment, that claimed the end depth over the whole disc around the end. The analytic reference
at (10.5, 1) over a segment from z = −1 to z = −1.2 is −1.1236 mm; the old code gave −1.2 mm, about 0.08 mm too deep.

**Fix (`arc_guard.rs`):** the flat tool's contact interval is solved exactly as `[t_u − h, t_u + h] ∩ [0, 1]`, with
`t_u` the *unclamped* projection and `h = sqrt(R² − d²)/L`. The deepest Z is taken over that interval. The cone branch uses
the unclamped stationary point the same way. `carved_z` is now test-only; production code calls `carved_z_within(x, y, erode)`.

**Tests:** `flat_carved_z_matches_analytic_reference_on_sloping_segments_and_endpoints` (endpoint discs, sloping
segments, against a brute-force reference sweep) and `cone_carved_z_matches_…`.

### A3. Accepted arcs claimed stock removal outside the real sweep

**Reproduced:** an accepted post arc was committed to `StockEvidence` as its chords, at full cutter radius. A chord lies
inside the arc, so the swept disc along a chord bulges past the true sweep by up to the sagitta. The chord count was also capped
at 256 by silently growing the sagitta.

**Fix:** `arc_chords()` returns `ArcChords { pts, dev }`, where `dev` is the sagitta plus the rounded start/end radius
mismatch (`|r1 − r0|`). It is a proven bound on the distance from any chord point to the real arc. Chords are committed with
`GuardSeg::with_slack(dev)`, which erodes the evidence conservatively:
- a flat tool claims radius `R − dev`;
- a cone claims a surface raised by `dev / tan(θ/2)`.

The cap is now 4096 chords. An arc that would need more is refused rather than coarsened.

**Tests:** `arc_chords_deviation_bounds_the_true_arc` (includes r = 50 000, which hits the cap) and
`accepted_arc_evidence_stays_inside_the_true_sweep`.

### A4. Post-fitted arcs were only checked for walls and stepdown

**Fix:** `VCarveArcGuard::accept_arc` now revalidates the arc itself, with every bound widened by `dev`:
- walls at `req_r + dev`, and the shank where the depth passes the flute length;
- clamps against the cutter body (`body_r + dev`), and the holder against clamps and stock;
- machine X/Y travel, or the stock footprint when travel is unknown;
- per-tool obstacle data for the flat mill (`flat_obstacles`);
- eroded engagement queries for stepdown.

An arc is refused if any of these applies:
- the tool is not modelled;
- holder data is unknown while the holder check is on;
- a clamp is invalid;
- the per-arc sample budget (`MAX_SAMPLES_PER_ARC` = 20 000) or the per-program evaluation budget (`MAX_GUARD_EVALS`) would be exceeded.

A refused arc gets the existing local linear `G1` fallback.

**Tests:** `arc_guard_rejects_clamp_holder_travel_shank_unmodelled_tool_and_budget`, and the existing sagitta/boundary/prior-pass tests.

### A5. Oracle negative controls

The independent replay oracle (`tests/vcarve_optimization.rs`, built on `replay::replay` and sharing no code with `toolpath`)
was strengthened. Two of its own gaps were found and fixed:
- **Same-pass traverses escaped the transition check.** A horizontal move only counted as a link when it opened a pass, so a
  lift followed by a traverse inside one pass was never checked. A horizontal move is now a link when it opens the pass *or*
  directly follows a lift. The negative control proves the old rule missed the case.
- **Replay arc chords over-claimed removal.** `replay` chords arcs at 0.01 mm. Arc-derived pieces now carry that chord deviation
  into the envelope, stepdown and prior-sweep checks, like A3 does in the generator.

Further changes:
- carving for flat tools uses the exact interval;
- a machine Z reach check;
- units are taken from the program (`G20`).

`oracle_negative_controls_detect_every_documented_hazard` corrupts a clean program, or the machine/work-origin it is read
against, and requires the oracle to flag each documented hazard:

| Hazard | Control |
|---|---|
| Low rapid through stock | rapid moved below the stock top |
| Same-pass transition | lift + traverse inside one pass over uncleared stock |
| Short transition | 0.3 mm traverse diving 2.6 mm |
| Wall overcut | cut pushed past the wall envelope |
| Unsafe full retract | clamp under the retract traverse; holder against a clamp |
| Machine travel | Z travel 20 mm, X travel 100 mm |
| Insufficient stick-out | stick-out 2 mm for a 3 mm deep cut |
| Shank | flute 0.5 mm, shank Ø30 below the flute |
| Non-default work origin | origin `c` program is clean, then read with the wrong origin and flagged |
| Metric/imperial arcs | arc output (`fixture_circle_20(Some(3.0), true)`) in both units, I/J negated and flagged |

## Behaviour changes

- A V-carve now **refuses with a structured error** instead of writing a program when any of these applies:
  - a clamp sits over its moves;
  - the holder would reach the stock;
  - safe Z exceeds the machine's Z travel;
  - an entry lies outside X/Y travel.

  Before, those programs were written with only a separate checks warning.
- With no machine (or no holder/clamp data), V-carve uses unverified full retracts and adds an op note saying so.
- 1.6 % of fitted arcs in the V-carve golden suites revert to the `G1` moves they replace (see below).

Tests changed in intent, not tolerance:
- `checks::a_vcarve_over_a_clamp_is_found` now expects the structured clamp error.
- The phase 4 clamp test moves its second pocket so the clamp is clear of the cuts.
- Stabilization tests 2b (Z travel 20 < 12 + 16) and 2d (stick-out 2 < depth 3) expect structured failures. 2b also checks
  that the cached error equals a fresh one, and that `prepare` stays warm.

## Golden snapshots

80 files change: every `*-arcs*` output of the V-carve suites `oval-sign` and `sample-oval`. **Reason:** arcs are now
checked against their true deviation bound and the full obstacle set, so 165 of 10,230 arcs (1.6 %) fall back to the linear
`G1` moves they stand for. A script checked that:
- no arc is added or altered;
- all non-motion lines are identical;
- the notes differ only in the arc count.

No no-arcs file, no other suite and nothing in `tests/data` changed.

## Benchmarks

All three checkpoints were built in `--release` and run one after another, on an otherwise idle container, with the same harness: the final
`tests/vcarve_optimization.rs`, the 14 fixtures and `bench_machine()`. To compile at P0, its three `flat_cusp` tests were
compiled out; the benchmark function is unchanged. P0 = `5c6db46`, stabilization = `9b215a6`, final = `03b6bc6` (the sprint
tip; its V-carve code is identical on the integration branch).

> Estimated machine times come from the `motion` retiming model on `bench_machine()`. They are not physical cycle times
> or surface-finish claims, and those still need a coupon on hardware.

| Fixture | P0 (min) | Stab (min) | Final (min) | Final vs P0 | Final vs Stab | Undercut P0 → Final (mm) | Cmds P0 → Stab → Final |
|---|---:|---:|---:|---:|---:|---:|---:|
| `rectangle_40x20_pd2.5` | 0.583 | 0.483 | 0.483 | -17.3% | +0.0% | 0.0060 → 0.0060 | 38 → 58 → 58 |
| `circle_20_uncapped` | 1.202 | 1.389 | 1.389 | +15.6% | +0.0% | 0.0068 → 0.0068 | 2437 → 857 → 857 |
| `circle_20_flat3_mill` | 0.889 | 0.871 | 0.871 | -2.1% | +0.0% | 0.0375 → 0.0375 | 1804 → 986 → 986 |
| `asymmetric_tree` | 1.076 | 0.741 | 0.741 | -31.1% | +0.0% | 0.0070 → 0.0070 | 510 → 317 → 317 |
| `mixed_width_0_to_6` | 0.747 | 0.490 | 0.490 | -34.5% | +0.0% | 0.0301 → 0.0301 | 96 → 69 → 69 |
| `two_deep_lobes` | 1.154 | 0.816 | 0.816 | -29.3% | +0.0% | 0.0061 → 0.0061 | 138 → 117 → 117 |
| `diamond` | 0.816 | 0.495 | 0.495 | -39.3% | +0.0% | 0.1110 → 0.1110 | 139 → 102 → 102 |
| `decorative_panel` | 9.043 | 7.080 | 7.080 | -21.7% | +0.0% | 0.0550 → 0.0646 | 5461 → 3256 → 3256 |
| `large_floor_with_mill` | 3.757 | 3.745 | 3.745 | -0.3% | +0.0% | 0.0349 → 0.0333 | 345 → 322 → 322 |
| `large_floor_vbit_only` | 33.415 | 33.358 | 33.358 | -0.2% | +0.0% | 0.1000 → 0.1000 | 1091 → 834 → 834 |
| `acute_star` | 6.931 | 5.777 | 5.777 | -16.7% | +0.0% | 0.1267 → 0.1267 | 5914 → 5747 → 5747 |
| `island_and_nested` | 7.793 | 6.243 | 6.243 | -19.9% | +0.0% | 0.0395 → 0.0395 | 2546 → 1865 → 1865 |
| `disconnected_48` | 3.691 | 2.883 | 2.883 | -21.9% | +0.0% | 0.0060 → 0.0060 | 578 → 530 → 530 |
| `dense_polygon_text` | 9.061 | 11.494 | 11.494 | +26.9% | +0.0% | 0.2027 → 0.1271 | 5955 → 6951 → 6951 |
| **Total** | 80.159 | 75.864 | 75.864 | -5.4% | +0.0% | | |
| **Total excl. `large_floor_vbit_only`** | 46.744 | 42.506 | 42.506 | -9.1% | +0.0% | | |

| Checkpoint | Cold gen sum (ms) | Warm gen sum (ms) | Prep cache (KB) | Plan cache (KB) | Motion cmds | Oracle violations (8 counters) | Max stepdown excess (mm) |
|---|---:|---:|---:|---:|---:|---:|---:|
| P0 `5c6db46` | 341.9 | 25.8 | 372.7 | 1066.9 | 27,052 | 0 | 0.0000 |
| Stabilization `9b215a6` | 717.7 | 20.0 | 728.6 | 869.5 | 22,011 | 0 | 0.0038 |
| Final `03b6bc6` | 689.8 | 19.3 | 728.6 | 869.5 | 22,011 | 0 | 0.0038 |

Peak RSS (`VmHWM`): P0 18.9 MiB, stabilization 19.4 MiB, final 19.2 MiB.

**Reading it:**
- Machine time, motion commands and quality are identical between the stabilization and the final pass, on every fixture.
  The final pass changes what is *proven*, not the plans: the fixtures have no clamps, no post arcs, a known machine and enough
  stick-out. All 8 oracle hazard counters are 0 at all three checkpoints, under the strengthened oracle. Its max stepdown excess
  is 0.0038 mm, against a limit of 0.02 mm.
- Against P0 the sprint stands at -5.4 % estimated time (-9.1 % without the V-bit-only floor) and -18.6 % motion commands. The
  two regressions against P0 are deliberate: `dense_polygon_text` (+26.9 %) now finishes the narrow-letter floors that P0 left
  0.20 mm undercut, and `circle_20_uncapped` (+15.6 %) follows the complete variable-depth finish.
- Cold generation sums are 690 ms (final) and 718 ms (stabilization), so the final pass costs nothing measurable. Against P0's
  342 ms, the sprint's added planning (graph traversal, stock evidence, floor strategies) roughly doubles cold generation. Warm
  regeneration is faster than P0 (19.3 vs 25.8 ms).
- Where the final pass does act, the arc output: `examples/projects/oval-sign` exported with arcs (FluidNC, metric, release
  CLI, 3 runs each) takes 0.70–0.78 s on both checkpoints. 373 → 370 arcs; machine time unchanged at 48.1 min. In the golden
  matrix, 165 of 10,230 arcs fall back to `G1` (above).

## Workstream C: integration onto `main`

`main` moved past the sprint's base (`0cf87c4`) with R0 (#89) and R1 (#93). Meanwhile the sprint was stacked as draft PRs
#82–#85, #88, #91, #92 and #94. Branch `ccr-0be64703-s5u7mc` starts at `origin/main` (`1082740`) and cherry-picks the 12 sprint commits
in order (phases 0, 1 ×2, 2, 3, stage A ×2, 4, 5, 6, stabilization, final). It replaces that PR stack.

- Conflicts and how they were resolved:
  - `docs/devlog/README.md` (phase 0): both rows kept.
  - `src/shapes.rs` and `gui/src/panels/project.rs` (phase 5), which R1 split into modules. The `flat_cusp: None` defaults went into
    `src/shapes/ops.rs`. The *Floor cusp* row went into `gui/src/panels/project/cards/advanced.rs`, after *Wall stock*, with
    `opkind::clearing_tool(p, tools)` in place of the old local.
- **No phase lost, duplicated or reverted:** outside those four files, every file in the integration tree equals either
  `origin/main` or the sprint tip (`03b6bc6`, verified per file). In the V-carve paths (`src/toolpath`, `tests`, `locales`, this devlog)
  the only differences from the sprint tip are R1's `Stock::work_zero_xy` helper in `emit.rs` and R1's `tests/opkind_cards.rs`
  characterization, both taken from `main`.
- R0.3 (the workspace-wide `rustfmt` commit) waited on this stack. It is unblocked once this PR lands. Every `.rs` file
  this sprint adds is `rustfmt`-clean: a formatting-only commit at the tip formats `depth.rs`, `floor.rs`, `graph.rs`, `route.rs`,
  `simplify.rs` and `tests/vcarve_optimization.rs`. Apart from whitespace, it only adds or removes braces around closure and match-arm bodies (checked by script).

## PR #87 (explicit computational inputs): conflicts and what it must keep

PR #87 replaces `OpInput { data, machine, … }` with a resolved, serializable `OpInput { params, shapes: Vec<Contour>, tools:
OpTools (owned), env: OpEnv, … }`, and keys the cache by hashing that input. A trial merge onto this branch conflicts in
`src/stale.rs`, `src/toolpath/mod.rs` and `src/toolpath/strategy/vcarve.rs`. Eleven more files overlap but merge cleanly
(`cache.rs`, `model.rs`, `strategy/{mod,draw,drill,flute,inlay,photo,pocket,profile,relief}.rs`). It stays a separate integration. When it is rebased, the
following V-carve dependencies must survive, or V-carve loses safety proofs or cache correctness:

1. **Machine constraints in the resolved input.** `OpEnv` now carries only stock w/h/t, safe Z, air, and `Limits` (rpm/feed/plunge).
   V-carve also reads:
   - whether a machine is chosen at all (the raw `data.machine` is `Some`); that drives `MachineKnowledge::Unknown(Travel)` and the
     unverified-retract path;
   - travel `x`, `y`, `z`: retract validation, arc guard reach, `ConfigViolation::SafeZBeyondTravel`;
   - `holder_on` and holder diameter/stick-out: holder vs stock and clamps, and the op-level stick-out refusal;
   - `data.clamps`, which `ObstacleChecker` and `ArcObstacles` both read;
   - motion parameters `rapid`, `tsc`, `accel{,_y,_z}`, `rate{,_y,_z}`, `junction`: the route scorer's machine-time estimate.

   Either add these to `OpEnv` (or a V-carve-specific `OpEnv` extension), or keep a read-only machine/clamp view in `OpInput`. Do not
   rebuild them from `Limits`.
2. **Cache keys.** For V-carve plans, `plan_motion_key` (in `cache.rs`) hashes the motion parameters (`rapid`, `tsc`, rates,
   accelerations, `junction`), the held machine's travel and holder, the raw `data.machine` travel/holder (so "no machine" differs
   from a machine with the same numbers), and the clamps. The operation key covers the stock and the safe/air flags. If #87 makes the hash of `OpInput` the only key, every field above must
   be in `OpInput`'s serialization. Otherwise a clamp or travel edit would serve a stale plan that was proven against the old
   obstacles. `tests/vcarve_optimization.rs` (the stabilization 2b cached-vs-fresh error check, and the phase 4 obstacle cache-key tests)
   catches this; run it after the rebase.
3. **Render stage.** `arc_ctx_from_prepared(prep, op, data, machine)` builds `ArcObstacles` for both the V-bit and the flat mill
   at render time, for the post arc guard. #87's pipeline orchestration must still give that stage the same machine/clamp/stock
   view, or a resolved equivalent. It must also keep the order: plan → emit (committing `StockEvidence`) → post arc fitting checked against
   that evidence.
4. **Stock evidence ordering.** `StockEvidence` is operation-local, and it is committed in emission order (flat clearing → V-rough →
   floor finish → V-finish). The arc guard reads the committed sweeps. A pipeline that parallelizes or reorders stages within one
   operation would break the proofs.
5. **`Contour` instead of `&LoopData`.** V-carve's `prepare` reads shapes only through `CutSetup`. #87's `Contour` wrapper keeps
   `pts()`, `closed()` and `path()`, so this part is mechanical.
6. **`stale.rs`.** The conflict is only in how op keys are listed. Keep #87's `op_keys`, but make sure it covers the V-carve plan
   key's inputs (point 2).

## Gates run on the integration commit

On the integration tree (`2d83209`, plus this devlog and the removal of a debug print from the oracle):

| Gate | Command | Result |
|---|---|---|
| Unit | `cargo test --locked --workspace --lib --bins --no-fail-fast` | pass (exit 0) |
| Clippy | `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass, 0 warnings |
| Integration, golden and independent replay oracle | `cargo test --locked --workspace --test '*' --no-fail-fast` | pass (exit 0): `golden`, `vcarve_optimization` (including `oracle_negative_controls_detect_every_documented_hazard`), `independence`, `replay`, `verify_programs` |
| Doc tests | `cargo test --locked --workspace --doc` | pass |
| CLI smoke | `putia-gcode tests/data/vcarve_circle.project.json` | exit 0, `Effective V-carve depth limit: 3 mm`, 5250 lines, 5.9 min |
| | `putia-gcode examples/projects/oval-sign.project.json` | exit 0, both ops note the unknown machine travel (the project has `machine: null`), 34064 lines, 59.6 min, the same as the stabilization |
| | `putia-gcode tests/data/two_ops_toolchange.project.json` | exit 0, 479 lines, 8.5 min |
| | `vcarve_circle` + a clamp over the carving | exit 1, no file: *"Op 1: no safe move between V-carve cuts from X54.99 Y40.38 to X63.73 Y35.31: the tool runs into clamp 1 even at safe Z"* |
| | `vcarve_circle` with Z travel 20, safe Z 10 | exit 1, no file: *"… stock thickness plus safe Z needs 22.00 mm of Z travel, the machine has 20.00 mm"* |
| Benchmarks | `cargo test --release --test vcarve_optimization vcarve_benchmarks -- --ignored` | above; 0 oracle violations |
| Re-gate after the formatting commit | clippy (workspace, all targets), `cargo test --locked -p putiacnc-core --lib`, `cargo test --locked -p putiacnc-core --test '*'`, doc tests | pass: 1091 passed, 0 failed, 11 ignored (core lib + every integration suite, golden and oracle included); GUI code untouched by that commit (389 GUI unit tests passed in the full run) |

UI: `scripts/shot.sh -e PUTIACNC_STEP=operations -e PUTIACNC_OP=1` on `vcarve_circle` with `flat: 1` and `flatCusp: 0.05`.
The card draws and reads *Advanced options (1 on)*: the ported setting is read and counted. Like *Wall stock*, the row itself is
drawn only with the options unfolded, and no `PUTIACNC_*` switch unfolds them. That drawn row is checked by the GUI unit test
`card_rows_follow_the_core_table` against `tests/data/op_card_rows.json` (passed).

## After phase 6: emitted-movement safety follow-up (after PR #95)

**Reproduced:** an uninterrupted V-bit cut through a clamp produced only a general-purpose `checks::run` warning; generation
still accepted the path. Separately, a malformed clamp before a valid blocking clamp caused full-retract validation to report
unknown clamp data without checking the valid obstacle.

**Fix:** immediately after `Em::emit_op`, generation audits the exact emitted move slice for each V-carve operation. It checks
the selected V-bit or flat mill against known machine travel, each well-formed clamp, cutter/shank geometry, and enabled holder
constraints. This includes emitter-added tool-change/rearm moves, uninterrupted cutting segments, plunges, and final retracts.
A proven collision is a structured generation refusal; missing machine information keeps the conservative unverified-retract
fallback, and does not change the separate general-purpose warnings. Malformed clamps still make clamp knowledge incomplete
(so novel links remain blocked), but no longer suppress checking the other well-formed clamps.

**PR #87 input and cache obligations:** retain machine-presence state (so no machine remains distinct from a selected machine),
travel limits, motion parameters used by route scoring, holder enablement/diameter/stick-out, clamps, stock and safe-Z/air flags,
and both resolved V-carve tools in the explicit computational input. The operation and motion cache keys must cover every such
serialized dependency, including secondary flat-mill selection and geometry; otherwise edits can reuse a plan built against
different obstacles or tools. The emitted-move audit itself must run on every generation's actual emitted slice, rather than
being treated as a cached plan result. Keep render-time arc-guard inputs and stock-evidence emission ordering as listed above.

**Focused regressions:** `emitted_secondary_tool_moves_check_cuts_plunges_and_final_retracts`,
`full_retract_known_hazards_fail_with_structured_reason`, and
`vcarve_generation_refuses_clamped_uninterrupted_cutting_paths` pass. The integration case asserts structured generation
refusal separately from the generic warning.

**Follow-up verification:** `cargo test --locked --workspace --test '*' --no-fail-fast` passed, including the 63-test
golden target, replay and the V-carve integration suite; no golden files changed. Doc tests passed. The full unit/bin gate
reported unrelated failures in the T-bone floating-point assertion and two GUI tests (Windows path-separator expectation
and a duplicate generated machine id). The standard Clippy gate is blocked by existing `needless_return` (`src/persist.rs`)
and `unused_mut` (`gui/src/wmstate.rs`) lints; all other Clippy checks passed when those two existing lints were allowed.
