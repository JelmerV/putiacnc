# Devlog: pluggable toolpath pipeline

The sprint that makes the front of the pipeline pluggable, as the post-processor sprint did for the end. Each operation kind becomes
a strategy in its own module. Lead-in, entry (helix, ramp, plunge, linking at depth), tabs and corner slowdown become dressups shared
by every strategy. The expensive part of each operation is cached, so an edit regenerates only what it changed and a newer edit cancels
older work. The refactor phases change no G-code. The first new behaviour is corner relief (dogbone, T-bone) as an operation option,
then a Bore operation as the first strategy added through the registry. The scope was chosen from a comparison of seven CAM packages:
the spec's "Where the comparison fits" says, for each suggestion, whether it is done already, in this sprint, or later.

**Status: in progress (started 30 Nov 2026).** Phases 0–5 are done; phase 6 (Bore) next.

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| [0: coverage](phase-0-coverage.md) | Golden option cases for every path `cut()` takes that no golden file reaches yet; a per-operation timing example; baseline numbers | #21 | only new golden files, deterministic | done |
| [1: modules](phase-1-modules.md) | `src/toolpath.rs` becomes `src/toolpath/`, moves only | #21 | no golden changed | done |
| [2: strategies](phase-2-strategies.md) | `OpPath`, the `Strategy` trait and registry; the emitter alone writes events | #21 | no golden changed, timing ≤ +5 % | done |
| [3: dressups](phase-3-dressups.md) | Lead, entry, tabs and corner slowdown out of `cut()`; the precedence table | #21 | no golden changed, timing ≤ +5 % | done |
| [4: cache](phase-4-cache.md) | `prepare` / `plan`, the per-operation cache, parallel prepare, cancellation; the app uses them | #21 | no golden changed; cached = uncached | done |
| [5: corner relief](phase-5-corner-relief.md) | Dogbone and T-bone on Profile and Pocket, following the cutter | #21 | no existing golden changed | done |
| 6: bore | The Bore operation (helical, no loose core); arcs from the generator | | no existing golden changed | open (may move) |

Next: phase 6 (Bore operation through the strategy registry). Start from [Traps for the next phase](phase-5-corner-relief.md#traps-for-the-next-phase).

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 29 Nov 2026 | proposed | Two crates stay; modules and a dependency test instead of a workspace split | The two-crate rule already separates deciding from drawing |
| 29 Nov 2026 | proposed | Fixed dressup slots with a precedence table, not a free stack | Options stay switches on the operation; no order can be wrong |
| 29 Nov 2026 | proposed | No geometry library change in this sprint | The refactor proves itself by byte-identical goldens |
| 30 Nov 2026 | phase 2 | Packed `Seg` (40 B, `pass: u32`, axis mask) and upfront `Em` buffer reservation | Keeps million-move `OpPath` compact (`Item` 48 B) and avoids `Vec` reallocations in `Em::emit_op`; `Draw` allows > 65,535 strokes |
| 1 Dec 2026 | phase 3 | Two-part precedence (`choose_cut` + `choose_depth`), `Role::Finish` for pocket finish passes, `corner_slow` as `OpPath` → `OpPath` skipping tab-adjacent runs | Keeps geometry checks separate from precedence rules, preserves exact v0.8.0 finish/tab behaviour, and establishes the path-dressup contract |
| 1 Dec 2026 | phase 4 | Streaming 128-bit `OpKey` (no JSON alloc), `Arc` LRU for `Prepared` (256 MB) + `Planned` (128 MB), `no_toolpath_reason` in `plan()` | Fast key hashing even on large reliefs, zero-copy hits on million-move plans, and editing an unrelated tool never invalidates cached operations |
| 1 Dec 2026 | phase 5 | `Job.relief_r` stamped by strategies on wall-to-size jobs; `corner_relief` matches `1..pts.len()` and emits `MoveKind::Relief` in body, ramp and tab passes | Keeps dressups blind to operation kinds, relieves seam corners once inside lead-in/out arcs, steps down cleanly on ramped cuts, and respects wrapped tabs |

## Where the code lives

| Path | What |
|---|---|
| `src/toolpath/mod.rs` | Public types, `ToolGeo`, `tool_label`, `generate` / `generate_with` / `generate_cached` / `generate_cached_with` (parallel `prepare` + memoised `plan`), `read_back`, re-exports, Phase 2 & 3 tests |
| `src/toolpath/cache.rs` | `OpKey`, `op_key`, bounded LRU `Cache`, `CacheStats` (`PUTIACNC_NO_CACHE=1`) |
| `src/toolpath/oppath.rs` | `Cancel`, `GenError`, `OpPath`, `Item`, packed `Seg`, `MoveKind`, `PathBuilder` |
| `src/toolpath/emit.rs` | `Em`, `Em::emit_op`, `ToolSt`, `select_tool`, `select_pen`, work-zero formatting |
| `src/toolpath/geom.rs` | Offsets, thinning, polyline/ring helpers, `inside_eo`, `narrowest_width` |
| `src/toolpath/plan.rs` | `Job` (with `Role` and `relief_r`), `OpCtx`, `mk_jobs`, `mk_jobs_cancel`, `run_jobs`, `finish_pass`, `cut` (fills fixed dressup slots), `finish_depths`, `by_pass` |
| `src/toolpath/dressup/` | `Role`, `DressupSettings`, precedence table (`mod.rs`), `lead.rs`, `entry.rs` (helix, ramp, plunge, link), `tabs.rs`, `corner_relief.rs` (dogbone & T-bone), `corner_slow.rs` (`OpPath` → `OpPath`) |
| `src/toolpath/strategy/` | `Strategy` trait, `STRATEGIES` registry, `prepare_cut`, and per-kind modules (`draw.rs`, `drill.rs`, `inlay.rs`, `photo.rs`, `pocket.rs`, `profile.rs`, `relief.rs`, `vcarve.rs`) |
| `src/stale.rs` | `cut_part` and `stale_ops` built on `toolpath::op_key` |
| `tests/cache.rs` | Phase 4 cached-vs-uncached, reuse-counter, random-edit `stale_ops`/key, LRU and cancellation tests |
| `tests/corner_relief.rs` | Phase 5 `Sim` + `verify` tests for dogbone and T-bone relief and dressup interactions |
| `examples/op_time.rs` | Per-operation, whole-project and `--cache` prepare/plan/memory benchmark |
| `tests/golden/opt-*/` | Phase 0 & Phase 5 byte-exact coverage for `cut()`, operation branches, and corner relief |

## Open problems carried forward

None yet. The spec's "Open questions" lists what the phases must decide.
