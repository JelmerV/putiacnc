# Phase 4: explicit computational inputs (restricted strategy context)

[Index](README.md) · previous: phase 3 (open) · next: [Phase 4b](phase-4b-input-hardening.md)

A strategy no longer gets the whole project: `OpInput` lost its `data: &ProjectData` and `machine: &Machine` fields. Every operation's
inputs are resolved once, before any operation is prepared, by the new `src/toolpath/input.rs` (`resolve`, `resolve_all`), and the
cache key is a hash of that resolved input and nothing else (`cache::key_of`), so a value a strategy reads cannot be missing from the
key and a value none reads cannot invalidate a cached operation. Gate: cached = uncached output (the existing `tests/cache.rs`
suites), strategy tests run headless, every golden and fixture unchanged (`git diff --stat -- tests/` empty, and byte-identical
`putia-gcode` output on every project in `tests/data/` and `examples/projects/` against a release build of the starting commit), no
GUI or post dependency added, generation time within noise of the baseline.

Starting point: `main` at `0cf87c4` (after #79, #80, #81). Phase 3 (descriptors and typed notes) is still open; this phase does not
depend on its descriptors, only on `Strategy::prepare`/`plan` taking an `OpInput`, which already existed.

## The audit: what each strategy read

Before the change, besides its operation, shapes and tools, a strategy reached into `input.data` and `input.machine`:

| Read | Who | Was it in `op_key`? | Now |
|---|---|---|---|
| `data.stock.t` (depth warning, inlay plug depth, relief depth cap) | `prepare_cut` (profile, pocket, V-carve, drill, inlay), flute, inlay, relief, photo | yes | `OpEnv::stock_t` |
| `data.stock.w`, `.h` (model fits on the stock) | relief, photo | yes | `OpEnv::stock_w`, `stock_h` |
| `data.job.safe`, `data.job.air` | every strategy | yes | `OpEnv::safe`, `air` |
| `machine` limits (custom feeds held, `custom_tool`) | `prepare_cut`, flute, inlay, relief, photo, V-carve clearing tool | yes (plus `rigid`, never read) | `OpEnv::limits` (`model::Limits`) |
| `data.relief` | relief, photo | yes, for those kinds | `OpInput::relief`, `Some` only for those kinds |
| `data.loops` filtered by the operation id (start points) | profile, flute | yes (`cut_part` has `start`) | `plan::start_points(&input.shapes)` |
| `data.loops` by tab shape id (`tab_resolve`) | profile | yes, as `(u, v)` per shape | `OpInput::manual_tabs`, resolved to points |
| `data.tools`, the whole library ("your … fits" advice) | `no_toolpath_reason` (pocket, profile inside), from `plan` | **no** | `OpInput::alternatives`, keyed by name and diameter |
| `op.id` | profile, flute (the two reads above) | no (ids never decide a cut) | gone: strategies get `OpInput::params: OpParams` |

The library read was the one hidden dependency: it went unnoticed only because a plan that produces nothing is never memoised.
Machine `rigid` was keyed but read by no strategy; it is no longer in the key.

## What moved where

| File | What |
|---|---|
| `src/toolpath/input.rs` (new) | `OpInput`, `OpTools`, `OpEnv`, `resolve`, `resolve_all`, and `relief_depth(&ProjectData, …)` for the window (moved from `strategy/relief.rs`) |
| `src/toolpath/cache.rs` | `key_of(&OpInput)` hashes every field; `op_key(data, machine, k, units)` is now expand + resolve + `key_of`; new `op_keys` resolves a project once |
| `src/toolpath/mod.rs` | `generate_cached_with` resolves each operation once and keys it from that input (it used to expand the project again inside `op_key` for every operation); `custom_tool` takes `&Limits` |
| `src/model.rs` | `Limits` (rpm/feed/plunge limits) with `hold`/`hold_text`; `Machine::hold`, `hold_text` delegate, `Machine::limits()` |
| `src/stale.rs` | `stale_ops` uses `op_keys` (two resolutions instead of two expansions per operation) |
| `src/toolpath/strategy/*.rs`, `plan.rs`, `oppath.rs` | read `input.params`, `input.env`, `input.relief`, `input.manual_tabs`, `input.alternatives`; `start_points` takes the shapes, `no_toolpath_reason` the alternatives, `PathBuilder::pause` and `prepare_jobs` an `&OpParams` |

## Decisions

- **The key is derived from the input, not maintained beside it.** `key_of` serializes `OpInput`'s fields in order. Adding a field to
  `OpInput` without hashing it is the only way to reintroduce a hidden dependency, and the struct's doc says so.
- **`OpParams` is cloned once per operation and generation**, with `preset` and `tab_pts` cleared, instead of borrowing the
  `Operation`. The old key already cloned and cleared it; now the strategy sees exactly what is hashed and cannot read a tab's shape id
  or the operation's id and name.
- **Manual tabs are resolved to points in the resolver.** The key hashes the points (ID-invariant, in tab order) rather than the
  `(u, v)` per shape; the same edits change it (moving, adding, removing a tab, moving its shape) and the same do not (renaming ids,
  reordering or deleting unrelated shapes). `None` still differs from `Some([])`.
- **Advice tools are keyed narrowly.** Only Pocket and Profile inside resolve `alternatives` (the only kinds `no_toolpath_reason`
  words), and only tools of the main tool's kind with a diameter; the key takes their name and diameter. Adding a flat end mill can
  re-prepare a pocket; adding a ball nose cannot.
- **Locale and units stay in the key** (notes are translated and formatted at prepare time), as the spec requires until notes are
  locale-neutral.
- **No temporary adapter was needed**: every strategy migrated in this phase, so the architecture check has no exception.

## Tests added

- `toolpath::tests::strategies_read_only_their_resolved_inputs`: no `ProjectData`, `Machine`, `input.data`, `input.machine`,
  `Document`, `crate::expand` or `crate::parts` in the non-test code of `strategy/**`, `dressup/**`, `plan.rs`, `geom.rs`, `oppath.rs`
  (whole words). Checked by planting `fn _leak(_: &crate::model::ProjectData)` in `strategy/vcarve/medial.rs`: the test fails naming it.
- `cache::tests::every_resolved_input_changes_the_key`: V-bit angle, flat depth, clearing pass depth, clearing stock, wall stock, both
  custom feed sets, selected geometry, start point, a tool shared by two operations, safe height, air, stock thickness, machine feed
  limit and a same-kind library tool each change exactly the keys of the operations that read them. Checked by dropping `OpEnv` and
  the alternatives from `key_of`: the test fails.
- `cache::tests::values_no_strategy_reads_keep_the_key`: shape name and lock, an unused shape, the operation's name and preset link,
  a ball nose added to the library, work zero and WCS, machine rapid, size, rigidity and post.
- `cache::tests::the_relief_model_is_keyed_only_for_relief_operations`, `cache::tests::op_keys_resolves_the_same_keys_as_op_key` (also
  on a live array).

## The gate and what was run

- `cargo test --locked --workspace --no-fail-fast`: 1408 passed, 0 failed, 15 ignored.
- `cargo clippy --locked --workspace --all-targets -- -D warnings`: clean.
- `git diff --stat -- tests/`: empty (no golden, snapshot or fixture changed).
- `putia-gcode` (release) on the 17 projects in `tests/data/*.project.json` and `examples/projects/`: G-code, stdout (the `note:`
  lines) and exit codes byte-identical to a release build of `0cf87c4` (`diff -r` empty; every exit code 0).
- UI not checked with `scripts/shot.sh`: no window changed (the GUI only calls `toolpath::relief_depth`, whose signature is unchanged).

## Timing

Same host (4 cores), release builds, `examples/gen_time`:

| Case | `0cf87c4` median | this phase median |
|---|---|---|
| shaped-relief golden case (N=9) | 0.114 s | 0.108 s |
| `BUSY=60` pocket, about a million moves (N=5) | 2.610 s, then 2.646 s | 2.639 s |

Within run-to-run noise; no regression beyond the 5 % limit. Projects with live arrays or Parts gain more than these plain cases show:
`op_key` used to expand the project again for every operation, both in generation and in `stale_ops`.

## Open problems and traps for the next phase

- `generate_cached_with` still clones the whole project when the machine has limits, to hold every used tool (the "held to the
  machine's limits" notes come from that pass). Holding could move into the resolver now that tools are resolved per operation; it
  was left alone because those notes are emitted per tool, not per operation.
- `relief_depth(&ProjectData, …)` stays public for the window's relief card; it is a thin wrapper over the strategy's own
  `depth_of(relief, stock_t, params)`.
- Phase 3's descriptors will want to declare the inputs a kind reads (relief, alternatives); today the resolver decides by `OpKind`
  in two small `matches!`.

## After phase 4: generation orchestration in stages

`generate_cached_with` was one 230-line function. It is now a short orchestrator over the stages in the new `src/toolpath/pipeline.rs`.
Each stage is a function with a typed result and takes only what the stages before it made:

| Stage | Function | Result |
|---|---|---|
| 1. resolve the job | `resolve_job`: inlay conflicts, `expand::cutting`, `sanity`, machine normalized, inches refused on a post without them, used tools held to the limits | `Job { data: Cow<ProjectData>, machine, notes }` |
| 2. start the program | `start_program` (`new_emitter` for the post's capabilities, project-wide notes, header comments, setup, first lift) | `Started { em, notes, start_at }` |
| 3. prepare | `prepare_ops`: every operation resolved and keyed once, cache hits taken, misses prepared (in parallel when there are several) | `Vec<PreparedOp { input, key, strategy, prep }>` |
| 4. plan and emit | `plan_and_emit`: in order, plan memo by `(key, from)`, emit, notes and tab marks; the first failing operation in order is the error | `Emitted { notes, marks, any, ts }` |
| 5. finish | `finish_program`: no-toolpath error, spindle stop, park, tool numbers and length offsets | `Program` |
| 6. render | `render`: the post writes the text, its notes | `Rendered` |
| 7. verify | `verify`: `read_back`, the independent reader (`verify`, `crosscheck`, ATC checks) | notes, or the error that stops the export |
| 8. retime | `retime`: acceleration-aware move times | total and cutting time |

`Target { post, props, units }` is what stages 2 and 5 to 7 write for. Nothing changed in behaviour. The cancellation checks sit where
they were: after `sanity`, before the single miss or each parallel miss, after preparing, before every operation, after the last
operation, before render and before read-back. A finished prepare still stays in the cache when a later operation fails or the run is
cancelled. Strategy errors are still reported in operation order, and the reader still shares no code with the generator. The test
helper `oppath_end_matches_emitter_position_across_ops_and_posts` now builds its emitter with `pipeline::new_emitter` instead of a
copy of the struct literal.

Tests added: `pipeline::tests::the_first_failing_operation_is_the_error_and_finished_prepares_stay_cached` (also runs the stages by
hand and checks their keys against `op_keys`) and `pipeline::tests::a_cancelled_generation_stops_before_preparing`.

Gate: `cargo test --locked --workspace --no-fail-fast` 1410 passed, 0 failed; clippy clean; release `putia-gcode` output on the 17
projects byte-identical to `0cf87c4`; `gen_time` medians relief 0.109 s, `BUSY=60` 2.676 s (base build on the same run: 2.619 s, within
noise).
