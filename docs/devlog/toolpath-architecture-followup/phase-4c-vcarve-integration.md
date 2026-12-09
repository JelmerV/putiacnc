# Phase 4c: explicit inputs integrated with the V-carve planner

[Index](README.md) · previous: [Phase 4b](phase-4b-input-hardening.md) · next: phase 5 (open)

PR #87 (phases [4](phase-4-restricted-context.md) and [4b](phase-4b-input-hardening.md)) was written against `main` at `0cf87c4`.
The V-carve optimization (#95) then landed and made the V-carve plan read the machine, the clamps and the motion model. This phase
brings #87 onto post-#95 `main` and extends #87's resolved inputs to cover everything #95's planner and post arc guard read. It
changes no cutting behaviour. It keeps all of #87's architecture and all of #95's machining, safety, verification and caching
guarantees.

| | SHA |
|---|---|
| Starting `main` (after #95) | `4230f55aac5009ae7cef9c83e9d150ae46bea29c` |
| PR #87 head (`ai/vibrant-wozniak-2igzwv`, base `0cf87c4`) | `2114f2e376a555bb314df64a715ad78002ce415f` |
| Integration merge | `ef416d6` (the #87 commits `1bdd81a`, `356c5e0`, `2114f2e` kept as published) |
| Integration tests | `05c4099` |
| Retime order fix | `d834630` |

The behaviour baseline is post-#95 `main`, not #87's historical `0cf87c4`.

## Why a replacement branch

This session could push only to its own branch (`ai/compassionate-rubin-d59iqd`), not to #87's. The branch is a real merge of #87's
head into `main`. No published commit is rewritten, and #87's three commits appear unchanged in the history. The integration PR
replaces #87. #87 itself is left open for its author to close.

## Conflicts

**Textual** (as the trial merge predicted):

| File | Resolution |
|---|---|
| `src/stale.rs` | #87's `op_keys` (one resolution per project). #95's special case (a clamp edit marks every V-carve stale) is dropped, because the fingerprint now carries the clamps (below). |
| `src/toolpath/mod.rs` | #87's eight-stage orchestrator. #95's four generator changes (arc contexts, `plan_motion_key`, `cancel` passed to `plan`, `render_guarded`) move into `pipeline.rs`. `diff 0cf87c4 4230f55 -- src/toolpath/mod.rs` shows these were the only changes #95 made to that function. |
| `src/toolpath/strategy/vcarve.rs` | #95's medial graphs (`medial::graphs`) with #87's `o = &input.params`; `stickout_check` kept in `plan`. |

**Semantic** (merged without a conflict, wrong all the same):

- `vcarve.rs` (`o.p.vcarve_floor_cusp()`, `input.data`, `input.machine`), `vcarve/depth.rs`, `route.rs`, `arc_guard.rs` and
  `stock/obstacles.rs` read `ProjectData` and `Machine`, which #87 removed from `OpInput`.
- `cache.rs` merged two key schemes: #87's `key_of` (hash of `OpInput`) and #95's `plan_motion_key`, a hand-written list of
  machine fields and `data.clamps`.
- `toolpath::zero_offsets`: #87 dropped the re-export, and the R1 test `model::work_zero_xy_agrees_with_emitter_zero_offsets` needs it.
  It is now re-exported for tests only.
- The architecture check `strategies_read_only_their_resolved_inputs` cut every file at its first `#[cfg(test)]`. In `route.rs` that
  attribute is on an import at line 10, so most of the route planner was never checked. The same was true of `arc_guard.rs`,
  `floor.rs` and `stock/evidence.rs` (a test-only method). It is fixed (below).
- The other strategies (`draw`, `drill`, `flute`, `inlay`, `photo`, `pocket`, `profile`, `relief`) and `strategy/mod.rs` merged
  without a conflict. They read only what they read at `0cf87c4`, and #95 did not touch what they read.

## The read sets, audited

Each V-carve read was traced to the stage that makes it. The table gives the field each read now comes from.

| Read | Where | Stage | Now from |
|---|---|---|---|
| V-bit and flat tool (dia, angle, stick, flute, shank, feeds), custom feeds, depths, pass depths, wall stock, floor cusp | `prepare`, `plan`, arc context | prepare | `OpInput.tools`, `.params` (prepare key) |
| stock thickness, safe height, air cut (`z0`, `sz`) | `prepare_cut` (kept in `VCarveReady`) | prepare | `OpEnv` (prepare key) |
| machine feed/spindle limits | `custom_tool`, `cut_tool` | prepare | `OpEnv.limits` (prepare key) |
| raw machine copy: present or not, raw X/Y/Z travel | `ObstacleChecker::new`, `ArcObstacles::new` | plan, render | `PlanEnv.raw` (plan key) |
| effective X/Y/Z travel | `ObstacleChecker`, `ArcObstacles` | plan, render | `PlanEnv.travel` |
| holder on, holder diameter | `ObstacleChecker`, `ArcObstacles`, `stickout_check` | plan, render | `PlanEnv.holder_on`, `.holder` |
| stock thickness; stock width/height (arc reach without known travel) | `ObstacleChecker`; `ArcObstacles` | plan, render | `PlanEnv.stock` |
| clamps (all of them, valid or not) | `ObstacleChecker`, `ArcObstacles` | plan, render | `PlanEnv.clamps` |
| rapid, tsc, `rates()` (rate, rate_y, rate_z), `motion()` (accel, accel_y, accel_z, junction) | `MotionCost`, `TimeEvalSink`, `estimate_items_time`, route scoring | plan | `PlanEnv.motion: MotionEnv` |
| tool start position | `plan` | plan | `from` (plan memo) |

The non-V-carve strategies' plans read nothing beyond the prepare key and `from`. Their `PlanEnv` is `None`, and the plan key is a
constant for them.

## The resolved input contract

`src/toolpath/input.rs`, beside #87's `OpEnv`, `Contour`, `HeightMap`, `OpTools` and `ToolChoice`:

- **`RawMachine { travel: [f64; 3], holder_on, holder }`**: the project's machine copy before `machines::normalize`, values exactly as
  entered (zero, negative and non-finite included).
- **`MotionEnv { rapid, tsc, rates, motion }`**: built by `MotionEnv::of(&Machine)` from `Machine::rates()` and `Machine::motion()`, the
  functions the emitter and `motion::retime` use. It is not a second motion model. `motion::Motion` now derives `Serialize`.
- **`PlanEnv { raw: Option<RawMachine>, travel, holder_on, holder, stock: [w, h, t], clamps, motion }`**: `PlanEnv::of(data, machine)`.
  `raw` is `None` when no machine is selected. The effective values may still be normalization's defaults: **a machine is never
  taken as known because normalization filled in its travel.** The missing / zero / invalid / known distinction stays with the
  planner (`MachineKnowledge`, `UnknownMachineInfo`, `ConfigViolation`, `UnverifiedRetract`, `TransitionFailure`, all unchanged).
- **`OpInput.plan: Option<PlanEnv>`**, `#[serde(skip)]`. It is set only for the kinds that read it (`input::reads_plan_env`: V-carve), by
  the single `resolve` pass. The resolver is the only boundary where `ProjectData` and `Machine` become planning inputs.

Consumers: `ObstacleChecker::new(&PlanEnv, tool, z0, sz)` (borrows the clamps), `ArcObstacles::new(&PlanEnv, tool)` (one per tool, so the
V-bit and the flat clearing tool each keep their own holder, stick-out, shank and flute checks), `MotionCost::new(&MotionEnv, …)`, every
route function that took `&Machine` (now `&MotionEnv`), `depth::emit_depth_plan(…, &PlanEnv, …)`, `stickout_check(&PlanEnv, …)` and
`arc_ctx_from_prepared(&Prepared, &OpInput)`. A V-carve without its `PlanEnv` is an internal error, never a reason to plan without
the checks.

## Stage-specific keys

`src/toolpath/cache.rs`. Each key has one definition, the serialization of the resolved input. No hand-written field list is left:
`plan_motion_key` is removed.

| Key | Definition | Caches |
|---|---|---|
| `prep_key(&OpInput)` | hash of `(language, OpInput)`; the serialization skips `plan` | `Prepared` |
| `plan_key(&OpInput)` | hash of `OpInput.plan` (`null` for kinds without one) | with `prep_key` and the exact start position: `Planned` |
| `fingerprint(&OpInput)` | hash of `(prep_key, plan_key)` | nothing: the public `OpKey` of `op_key`/`op_keys`, which `stale_ops` compares |

So a clamp, holder, travel or motion edit re-plans the V-carve and keeps its prepared geometry. A tool or depth edit re-prepares.
Other operations keep their entries as long as their own keys and start positions are unchanged. `op_key` keeps its documented
meaning ("every input `prepare` and `plan` read, apart from `from`"). On `main` that meaning had quietly become false: `op_key` there
missed the plan inputs, and `stale_ops` patched the gap only for clamps. The internal keys have their own names, so no caller's
meaning changed.

`stale_ops` still marks every operation when stock, job or machine change. Otherwise it compares fingerprints, so the preview never
shows an operation as current after an edit that invalidates its plan or its safety proof. Removal, reordering, stable ids, Parts,
arrays and manual tabs behave as before (#87's tests).

Locale: the language stays in `prep_key`, because cached notes are translated text. It reaches the plan memo through `prep_key`.

Failed and cancelled plans: `strat.plan(…)?` returns before `insert_plan`, so they are never memoised (unchanged).

`prepare` must never read `plan`, because `plan` is not in the prepare key. The source check `no_prepare_reads_the_planning_inputs`
enforces this, and the cached-versus-uncached tests catch any slip at runtime.

## The pipeline

#87's stages are unchanged: `resolve_job → start_program → prepare_ops → plan_and_emit → finish_program → render → verify → retime`.
The project is expanded and resolved once. Cache misses are prepared in parallel. Operations are planned in order, each from the
tool's actual position.

- `PreparedOp` carries `key` (prepare key) and `plan_key`. `prepare_ops` builds one `PlanEnv` per job and hands it to `resolve`.
- `plan_and_emit` passes `cancel` to `plan`. For each V-carve operation it rebuilds the post arc guard's context (`VCarveOpArcCtx`) from
  the prepared geometry (cached or fresh) and the operation's current `PlanEnv`, so a context never goes stale. The context is built
  before the plan, as on `main`. A V-carve that produced a toolpath but has no context is refused. `Emitted.arc_ctxs` holds the
  contexts by operation index.
- `render(program, job, to, arc_ctxs, notes)` uses `post.render_guarded` with `VCarveArcGuard::new(ox, oy, zt, arc_ctxs)` whenever
  any context exists, with the same work offsets the emitter used. Otherwise it uses `post.render`, as before. Post behaviour for
  programs without a V-carve is unchanged.

**Stock evidence ordering is unchanged.** Within the operation, `VCarve::plan` still runs flat clearing, then V-bit roughing by level,
then floor finishing, then the complete variable-depth final engraving. It records the clearing moves after they are emitted, and the
depth planner checkpoints, commits or rolls back. That is all inside `plan`, which this phase changed only to read `PlanEnv`. The post
guard keeps its own evidence: it rebuilds prior removal in program order from the linear moves it observes and the arcs it accepts,
in `VCarveArcGuard`, unchanged.

## Tests and negative controls

New tests in `tests/vcarve_optimization.rs` (with the independent oracle and replay), `tests/i18n.rs`, `cache.rs` and `toolpath::tests`:

| Test | Proves |
|---|---|
| `integration_every_planning_input_invalidates_only_the_vcarve_plan` | For about 45 edits, the warm cache equals no cache (text, source map, notes in order, moves with times, cutting time, tab marks, or the same failure), and the stage counters are exact: plan inputs (no machine, raw zero/negative travel, X/Y/Z travel, holder on, holder without a diameter, rapid, tsc, each axis rate, each acceleration, junction, a clamp added, removed, moved in X/Y, resized, raised, made invalid) give 0 prepares and 1 plan; V-bit stick-out/flute/shank, depth and flat depth give (1, 1); the shared flat tool's stick-out/flute/shank, safe height, stock, air and machine limits give (2, 2); names and an unused shape give (0, 0); imperial too. A coarse full invalidation fails these counts. |
| `integration_selecting_a_machine_with_the_default_numbers_replans` | no machine → a machine with exactly the normalized default numbers: the plan is made again and the travel becomes known |
| `integration_an_edit_that_makes_the_cached_plan_unsafe_is_refused_warm_as_cold` | after a successful generation, holder on (stick-out shorter than the depth), a clamp taller than safe Z across the links, or Z travel below the stock: the warm cache refuses with the same structured failure as a cold run; a low clamp in the gap is routed around, oracle-clean |
| `integration_missing_machine_retracts_to_safe_z_cold_and_warm` | the existing note, and no low link between the pockets, cold and warm |
| `integration_mixed_matrix_cold_warm_and_uncached_agree` | pocket, V-carve and flat clearing tool (tool changes), lower-left and centred origin, arcs on and off, metric and imperial: cold, fully warm (0, 0) and uncached agree; oracle clean |
| `integration_guarded_render_keeps_unprovable_vcarve_arcs_linear` | a rounded-tip V-bit (whose sweep the guard cannot model) keeps every arc linear, while a pocket in the same program keeps its arcs, cold and warm, metric and imperial |
| `i18n::languages_switch_and_fall_back_to_english` (extended) | English → Italian re-prepares and re-plans, cached notes equal uncached, the G-code is the same; back to English, everything is served from the cache |
| `cache::tests::planning_inputs_change_only_the_plan_key` | each plan input (and each clamp field) changes the V-carve's plan key and fingerprint, never its prepare key or any key of the pocket; `accel_y` without `accel` changes nothing (the motion model ignores it) |
| `toolpath::tests::no_prepare_reads_the_planning_inputs` | no `prepare` body reads `.plan` or `plan_env(` |
| `toolpath::tests::strategies_read_only_their_resolved_inputs` (fixed) | stops only at the test module (`#[cfg(test)] mod`), so single test-only items no longer end the check |

All of #95's tests pass unchanged on the integrated code, including `phase4_cache_invalidation_for_obstacles_and_metric_imperial_replay`,
`stabilize_adversarial_transitions_clamps_holder_shank_and_missing_machine`, `oracle_negative_controls_detect_every_documented_hazard`,
the floor-cusp and trajectory simplification tests, and the stock, retract, holder, shank, arc guard and swept-stock unit tests.
Only their constructors changed (`PlanEnv::of(&data, &machine)`, `MotionEnv::of(&machine)`).

**Negative controls** (each mutation applied to the integration commit, run, then reverted):

| Mutation | Caught by |
|---|---|
| `PlanEnv.clamps` `#[serde(skip)]` | `integration_every_planning_input…`, `integration_an_edit_that_makes_the_cached_plan_unsafe…` |
| `PlanEnv.raw` `#[serde(skip)]` | `integration_selecting_a_machine_with_the_default_numbers_replans` |
| `PlanEnv.motion` `#[serde(skip)]` | `integration_every_planning_input…` |
| `op_keys` returns the prepare key (stale ignores plan inputs) | `phase4_cache_invalidation_for_obstacles_and_metric_imperial_replay` |
| `render` always calls `post.render` (guard bypassed) | `integration_guarded_render_keeps_unprovable_vcarve_arcs_linear` |
| arc contexts dropped and the missing-context refusal disabled | `integration_guarded_render_keeps_unprovable_vcarve_arcs_linear` |
| `fn _leak(_: &crate::model::Machine)` after the imports of `route.rs` (missed by the old check) | `strategies_read_only_their_resolved_inputs` |
| V-carve `prepare` reads `input.plan` | `no_prepare_reads_the_planning_inputs` |

The planner's clearance proofs are not shared with the oracle. `tests/independence.rs` is unchanged and passes.

## Equivalence with post-#95 `main`

- `git diff 4230f55 -- tests/data tests/golden`: empty. No golden, snapshot or fixture changed, and the full golden matrix passes.
- Release `putia-gcode` (`main` at `4230f55` against this branch at `05c4099`, and again at `d834630`) on the 17 projects in `tests/data/*.project.json` and
  `examples/projects/` (`vcarve_circle`, `oval-sign`, `two_ops_toolchange`, `tx35_two_tools`, …), metric and imperial: `diff -r` empty
  across 135 files (G-code including plug pieces, the `note:` output in order, stderr, exit codes: 33 programs, and the same refusal for
  `tx35_two_tools --imperial`).
- The cached-versus-uncached and cold-versus-warm comparisons above cover source maps, move times, notes and failures.

- **One difference found and fixed.** The V-carve benchmark table (below) showed `time_min` and `waits_min` differing from `main` in the
  last bit on 8 of the 14 fixtures. The CLI comparison could not show it, because it prints the time rounded. The cause was #87's own
  stage 8: it wrote the acceleration retime as `time + after - before`, while `main` adds `time + (after - before)`. `d834630`
  restores `main`'s order. `toolpath::pipeline::tests::retime_adds_only_the_change` pins it and fails on the re-associated sum (checked).

## Benchmarks

`cargo test --locked --release --test vcarve_optimization vcarve_benchmarks -- --ignored --nocapture`, run back to back on the same
machine: `main` at `4230f55` (worktree, its own target directory), then this branch at `d834630`. Both runs: `ok`. The median of
5 cold and 5 warm generations is shown, in ms. "Other metrics" compares every non-timing field bit for bit: time, cut, travel,
waits, the flat/rough/finish split, lengths, plunges, retracts, runs, motion commands, G-code bytes, over/undercut, floor error,
engagement, stepdown excess, all oracle violation counters (all 0 in both), and prepared and planned bytes.

| Fixture | cold `main` | cold branch | warm `main` | warm branch | time (min) | motion cmds | other metrics |
|---|---:|---:|---:|---:|---:|---:|---|
| `rectangle_40x20_pd2.5` | 0.49 | 0.59 | 0.128 | 0.133 | 0.4826 | 58 | identical |
| `circle_20_uncapped` | 27.02 | 28.25 | 1.380 | 1.641 | 1.3890 | 857 | identical |
| `circle_20_flat3_mill` | 310.61 | 307.66 | 1.335 | 1.285 | 0.8705 | 986 | identical |
| `asymmetric_tree` | 2.02 | 2.11 | 0.530 | 0.550 | 0.7411 | 317 | identical |
| `mixed_width_0_to_6` | 0.71 | 0.83 | 0.142 | 0.146 | 0.4896 | 69 | identical |
| `two_deep_lobes` | 1.05 | 1.04 | 0.220 | 0.215 | 0.8157 | 117 | identical |
| `diamond` | 1.81 | 1.68 | 0.184 | 0.181 | 0.4951 | 102 | identical |
| `decorative_panel` | 105.25 | 104.10 | 4.445 | 4.495 | 7.0801 | 3256 | identical |
| `large_floor_with_mill` | 10.29 | 10.31 | 0.389 | 0.395 | 3.7453 | 322 | identical |
| `large_floor_vbit_only` | 33.66 | 33.01 | 0.701 | 0.696 | 33.3576 | 834 | identical |
| `acute_star` | 320.56 | 308.22 | 6.938 | 6.281 | 5.7770 | 5747 | identical |
| `island_and_nested` | 38.04 | 47.76 | 2.396 | 3.187 | 6.2429 | 1865 | identical |
| `disconnected_48` | 16.80 | 16.45 | 0.929 | 0.923 | 2.8828 | 530 | identical |
| `dense_polygon_text` | 110.12 | 110.47 | 8.104 | 8.313 | 11.4942 | 6951 | identical |

Summed over the fixtures: cold 978.4 → 972.5 ms, warm 27.8 → 28.4 ms. Median ratio (branch / `main`): cold 0.996, warm 1.013, within
the 5 % the spec allows. Single fixtures vary between runs: `island_and_nested` was 38.04 → 39.36 cold and 2.396 → 2.544 warm in the
earlier run on `05c4099` (whose other metrics also matched, except for the last-bit time difference fixed above), against 47.76 / 3.187
here. That is run-to-run noise on a shared container, not a trend. The warm path now hashes `PlanEnv` (clamps, travel, motion) for
each V-carve, which is a few microseconds. No benchmark baseline was regenerated.


## Gates

All gates ran on **`a29c89a`** (code as in the PR, plus this devlog with the gate results still pending). The only later commit
changes this file. Each gate used CI's settings (`CARGO_PROFILE_{DEV,TEST}_OPT_LEVEL=1`, `…_DEBUG=line-tables-only`,
`CARGO_INCREMENTAL=0`, `--locked`) on Linux.

| Gate | Result |
|---|---|
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass (on `d834630` it flagged a `type_complexity` in the new cache test, fixed in `e0c8efd`) |
| `cargo test --locked --workspace --lib --bins --no-fail-fast` | pass on the second run: core 737 passed, 1 ignored; GUI 389 passed, 5 ignored. The first run on the same commit failed one GUI test, `panels::bottom::bar_tests::the_bottom_bars_fit_in_every_step` ("Copy" overlapping a G-code preview line). The GUI is byte-identical to `main` (`git diff 4230f55 -- gui` is empty), and the test passed 10/10 alone and 20/20 under CPU stress. It renders only four frames while generation runs on a thread, so it is timing-dependent on `main` too. Not fixed here (out of scope). |
| `cargo test --locked --workspace --test '*' --no-fail-fast` | pass: 63 test binaries, 372 passed, 0 failed, 10 ignored (`docs_links`, `golden`, `independence`, `cache`, `vcarve_optimization` and `i18n` included) |
| `cargo test --locked --workspace --doc` | pass |
| `cargo test --locked --release --test vcarve_optimization vcarve_benchmarks -- --ignored` | pass. Every non-timing metric is bit-identical to `main` on all 14 fixtures. Median timing ratio: cold 0.976, warm 1.008. |
| `git diff 4230f55 -- tests/data tests/golden` | empty |
| Release CLI equivalence (above, rebuilt at `d834630`, the last code change) | 135 files identical, exit codes identical |
| R0 baseline `cargo run --locked --release --example bench_baseline -- --runs 5` (`main` against `a29c89a`) | `gcode_sha256` identical on all 7 fixtures. Cold median: small-cli 2.02 → 1.98, mixed-toolchange 1.19 → 1.23, tx35-atc 1.37 → 1.34, complex-vcarve 914 → 882, large-relief 158 → 151, array-parts 2094 → 2054, grid-5k 791 → 735 ms. Warm and edit times are equal or lower. Peak RSS 297 624 → 296 592 KiB. Cancellation median 0.65 → 0.45 ms. `fixture_sha256` of the two generated fixtures differs between two runs of the same binary on either side, so the harness is not deterministic there and this is not a branch difference. |

Not run here: the Windows build and smoke jobs (CI only), and a GUI screenshot (no window changed). The macOS build is not part of CI.

## Remaining limitations and R4 work (not started here)

- **Locale in the prepare key.** It can leave only once notes are typed and translated when the output is assembled (spec R5, phase 3
  typed notes).
- **Coarse common environment.** `OpEnv` keys stock width and height for every kind, although only relief, photo and the V-carve plan
  read them. That is unchanged from `main`. Narrowing it per kind is R4.2 work.
- **`Prepared.inner: Arc<dyn Any>`** still needs a downcast in `plan` and `arc_ctx_from_prepared`. Typed prepared state is R4.2.
- **`input.rs` and `pipeline.rs`** keep #87's long-line style. The workspace-wide `rustfmt` is R0.3's, after this merge.
- **`GenError::Failed(String)`.** Structured diagnostics (R4.1) are open. The new internal errors are plain strings.
- **R4.3** (generation orchestration) is implemented by #87's pipeline as integrated here. What the spec asks beyond it (stage timing
  and allocation measurements against R0, determinism across thread counts) is not done.
- **R4.4** (shared machining primitives) and **R4.5** are untouched.
