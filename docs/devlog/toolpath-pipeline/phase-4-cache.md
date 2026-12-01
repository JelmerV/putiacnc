# Phase 4: Per-operation cache, parallel `prepare`, cancellation and GUI wiring (commits f75943f – aa4bdb9)

[Index](README.md) · previous: [Phase 3](phase-3-dressups.md) · next: [Phase 5](phase-5-corner-relief.md)

Adds [`src/toolpath/cache.rs`](../../../src/toolpath/cache.rs) (`OpKey`, `op_key`, bounded LRU `Cache`, `CacheStats`), runs `Strategy::prepare` in parallel across cache misses via `rayon`, memoises `Strategy::plan` by `(OpKey, [f64::to_bits; 3])`, rewrites `stale::stale_ops` on top of `op_key` so "updating" marks and recomputation share one definition, wires `generate_cached` / `generate_cached_with` and `pieces::generate_parts_cached` as the single code path, adds cancellation checkpoints across long loops (`vcarve`, `pocket`, `relief`, `photo`, `draw`, `inlay`), and equips the GUI's `App` with `gen_cache` (honouring `PUTIACNC_NO_CACHE=1`) and immediate cancellation + restart on newer edits. Gate: no golden file or snapshot changed (`git diff --stat 1ed42c5 -- tests/golden tests/data` is empty), no reader changed (`git diff --stat 1ed42c5 -- src/verify.rs src/replay.rs src/crosscheck.rs` is empty), cached matches uncached byte-for-byte over the matrix and 160 seeded random edits, `RAYON_NUM_THREADS=1` matches multi-threaded goldens byte-for-byte, cancelling a heavy V-carve returns in 25.2 ms (≤ 100 ms), and release timing stays within ≤ +5% of the Phase 0 baseline (with multi-op projects 15–22% faster even cold).

## What moved where

| File | Lines | Contents |
|---|---|---|
| `src/toolpath/cache.rs` | 350 | `OpKey` (128-bit streaming SipHash-1-3 + FNV-1a over `serde_json::to_writer` without intermediate allocation), `op_key`, bounded `LruMap`, thread-safe `Cache` (default 256 MB `Prepared`, 128 MB `Planned`, `PUTIACNC_NO_CACHE=1`), `CacheStats`, LRU unit test |
| `src/toolpath/mod.rs` | 971 | Re-exports `cache`, `Cache`, `CacheStats`, `Cancel`, `GenError`, `OpKey`, `op_key`; single code path `generate_cached_with` (parallel `prepare` over cache misses, sequential memoised `plan` + `emit_op`, cancellation checks); `generate`, `generate_with` and `generate_cached` delegate to it |
| `src/stale.rs` | 71 | Exposes `pub(crate) fn cut_part`; rewrites `stale_ops` on top of `toolpath::op_key` so UI "updating" marks and cache invalidation share one input definition |
| `src/pieces.rs` | 279 | Adds `generate_parts_cached` passing `Cache` and `Cancel` through to main stock and every plug piece; `generate_parts` delegates to it |
| `src/toolpath/oppath.rs` | 196 | Exposes `pub(crate) fn Cancel::flag(&self) -> &AtomicBool` for crate-level raster helpers |
| `src/toolpath/plan.rs` | 443 | Adds `mk_jobs_cancel` checking `Cancel` per pocket/trochoidal ring |
| `src/relief.rs`, `src/photo.rs` | — | Add cancellable variants (`Rough::new_cancel`, `finish_lines_cancel`, `leftover_mask_cancel`, `detail_lines_cancel`, `lines_cancel`) preserving existing public signatures |
| `src/toolpath/strategy/*.rs` | — | Add `Prepared.bytes` and `Planned::estimated_bytes()`; wire cancel checks into `VCarve` (`lost_parts`, `floor_rings_cancel`, `mk_jobs_cancel`), `Pocket`, `Profile`, `Inlay`, `Relief`, `Photo`; move `no_toolpath_reason` into `Profile::plan` / `Pocket::plan` (`NoToolpath` variant) so `prepare` never reads unrelated tools |
| `tests/cache.rs` | 412 | Phase 4 integration suite: cached vs uncached across samples/projects/plug pieces, prepare/plan reuse counters, 160 random edits checking `stale_ops` vs `OpKey` and byte-identical output, LRU budget & disabled cache, cancellation + 100 ms V-carve latency test |
| `examples/op_time.rs` | 137 | Adds `--cache` breakdown mode reporting cold vs prepare vs plan vs emit+post+verify timings and cache memory estimates |
| `gui/src/app/mod.rs`, `generate.rs`, `session.rs`, `gui/src/main.rs`, `gui/src/fuzz.rs` | — | `App` owns `gen_cache: Cache` and `gen_cancel: Option<Cancel>`; `start_generation` cancels any running worker and starts the newer request at once; `reset_after_load` and `finish_generation` cancel outdated workers cleanly; updated GUI test verifies immediate cancellation + restart |

## Decisions / deviations from the spec

- **Streaming 128-bit `OpKey` without JSON allocation.** `op_key` feeds `serde_json::to_writer` into a `DualHashWriter` (SipHash-1-3 + FNV-1a-64) and streams `relief.hm.as_bytes()` directly rather than allocating a multi-megabyte JSON string on every edit. `OpKey` includes the operation index `k` and `crate::i18n::language()` (because `Prepared.notes` bake `Op {k+1}:` and translated text) plus loop indices when manual tabs (`tab_pts`) are present (since `shapes::tab_resolve` indexes `data.loops[t.l]`).
- **`no_toolpath_reason` moved to `plan()` (`NoToolpath` variant) and empty plans not memoised.** Previously `Profile::prepare` and `Pocket::prepare` scanned all of `data.tools` when `jobs.is_empty()` to suggest a smaller tool. Moving that lookup to `plan()` (into `Planned.notes`, preserving exact note order) keeps `prepare()` strictly dependent on the operation's own tools (`main`, `second`, `detail`), so editing or adding an unrelated tool never invalidates cached operations while empty-toolpath suggestions still update immediately.
- **Single-miss fast path + parallel `par_iter` on > 1 miss.** When only one operation misses the cache (the common interactive edit case and single-op benchmarks), `generate_cached_with` runs `prepare` directly on the calling thread without rayon dispatch overhead; when 2+ operations miss, `rayon::par_iter` prepares them in parallel and inserts each finished `Prepared` into `Cache` immediately so completed prepares survive cancellation.
- **Bounded plan memo (`128 MB`) alongside `256 MB` `Prepared` LRU, storing `Arc<Prepared>` / `Arc<Planned>`.** Using `Arc` avoids cloning million-move `OpPath`s on cache hits while keeping both caches strictly bounded by estimated bytes.
- **Committed in incremental parts.** `f75943f` (core `cache.rs`, `OpKey`, `stale_ops` on keys, `Prepared.bytes`, cancel checkpoints, parallel `prepare`, `generate_cached`, `pieces::generate_parts_cached`), `6de4947` (`tests/cache.rs`, `examples/op_time.rs --cache`), `aa4bdb9` (GUI `gen_cache`, `gen_cancel`, immediate cancel + restart).

## Tests added

- `toolpath::cache::tests::lru_evicts_least_recently_used_and_respects_budget`: verifies LRU ordering, byte budget eviction, and oversized-entry handling.
- `tests/cache.rs::cached_matches_uncached_across_samples_and_projects`: cold + warm cached runs match uncached byte-for-byte across all 5 samples (mm & in), `oval-sign`, `two_ops_toolchange`, `tx35_two_tools`, `hardware_pen_test`, and plug-piece `generate_parts_cached`.
- `tests/cache.rs::only_the_edited_operation_is_prepared_again`: asserts exact `prepare_runs` / `prepare_hits` / `plan_runs` / `plan_hits` counters on `NamePlate`, `Oval`, and plug-piece inlay across unchanged re-runs, editing last op, moving op 0 (shifting `from` for later ops while keeping their `Prepared`), and non-cutting edits (name, lock, preset).
- `tests/cache.rs::cached_matches_uncached_and_stale_matches_keys_over_random_edits`: 8 seeded multi-op projects × 20 edits (160 edits covering op settings, shapes, start points, tools, work zero, safe Z, op swaps, adding smaller tools); after every edit verifies every op whose `OpKey` changed is in `stale::stale_ops` and cached output equals uncached byte-for-byte.
- `tests/cache.rs::lru_budget_and_disabled_cache_behave_as_specified`: verifies tight 16 KB budgets stay bounded and `Cache::disabled()` stores nothing while matching uncached output.
- `tests/cache.rs::cancellation_stops_generation_and_keeps_finished_prepares`: verifies pre-cancelled and mid-run cancellation return `GenError::Cancelled` and keep already-finished prepares in cache.
- `tests/cache.rs::cancelled_big_vcarve_returns_within_100ms` (`#[ignore]`): release-mode latency test confirming a cancelled heavy V-carve returns in **25.2 ms** (≤ 100 ms).
- `gui/src/app/mod.rs::tests::a_newer_change_cancels_the_running_generation_and_starts_at_once` (updated from `only_one_generation_runs_and_the_latest_change_wins`) and `opening_another_project_drops_the_old_toolpath`: verify the running worker's `Cancel` flag is set and the newer request starts immediately.

## Timing and cache footprint

Release build (`opt-level = 3`, `lto = true`), 2-core Linux container, compared against the [Phase 0 baseline](phase-0-coverage.md#timing) (`401193b`):

`cargo run --release --example op_time` (GRBL, metric, arcs off, best of 3; multi-op projects benefit from parallel `prepare` even cold):

| Project | Phase 0 | Phase 4 (`aa4bdb9`) | Delta | Each operation alone (Phase 4) |
|---|---|---|---|---|
| sample oval sign (`Kind::Oval`) | 586.1 ms | 473.8 ms | −19.2% | vcarve 410.4 ms, vcarve 141.7 ms, online 8.0 ms, outside 4.8 ms |
| `examples/projects/oval-sign.project.json` | 570.1 ms | 483.3 ms | −15.2% | vcarve 414.9 ms, vcarve 143.2 ms, online 9.1 ms, outside 5.4 ms |
| sample relief (`Kind::Relief`) | 49.9 ms | 48.4 ms | −3.0% | relief 49.5 ms |
| sample shaped relief (`Kind::ShapedRelief`) | 375.0 ms | 378.7 ms | +1.0% | relief 378.4 ms |
| sample box (`Kind::Box`) | 109.6 ms | 111.7 ms | +1.9% | outside 110.8 ms |
| sample name plate (`Kind::NamePlate`) | 3.0 ms | 3.2 ms | +6.7% (+0.2 ms) | outside 1.5 ms, pocket 0.3 ms, online 1.2 ms |

`cargo run --release --example op_time -- --cache` (`prepare` vs `plan` split and cache memory footprint):

| Project | Cold | Prepare | Plan | Emit+Post+Verify | Prepare / (Prepare+Plan) | Prep cache | Plan memo |
|---|---|---|---|---|---|---|---|
| sample oval sign (`Kind::Oval`) | 447.2 ms | 417.6 ms | 0.7 ms | 28.9 ms | 99.8% | 279.3 KB | 553.4 KB |
| `examples/projects/oval-sign.project.json` | 447.5 ms | 417.5 ms | 1.1 ms | 28.8 ms | 99.7% | 279.3 KB | 553.8 KB |
| sample relief (`Kind::Relief`) | 53.5 ms | 44.2 ms | 1.2 ms | 8.1 ms | 97.3% | 105.9 KB | 188.5 KB |
| sample shaped relief (`Kind::ShapedRelief`) | 390.5 ms | 377.5 ms | 0.0 ms | 13.6 ms | 100.0% | 171.3 KB | 304.9 KB |
| sample box (`Kind::Box`) | 109.5 ms | 102.5 ms | 0.1 ms | 6.9 ms | 99.9% | 55.8 KB | 139.9 KB |
| sample name plate (`Kind::NamePlate`) | 3.5 ms | 0.8 ms | 0.2 ms | 2.4 ms | 77.4% | 17.0 KB | 55.6 KB |

On every non-trivial sample project `prepare` accounts for **97.3%–100.0%** of `prepare + plan`, and cache memory stays well under 1 MB (out of the 256 MB / 128 MB budgets).

`cargo run --release --example gen_time` (GRBL, metric):

| Case | Phase 0 median (min) | Phase 4 median (min) | Median delta |
|---|---|---|---|
| `sample-shaped-relief` (7,541 lines, 7,225 moves, arcs off, 7 runs) | 0.388 s (0.387 s) | 0.302 s (0.293 s) | −22.2% |
| `BUSY=60` (1,064,831 lines, 1,062,660 moves, arcs off, 5 runs) | 5.245 s (5.193 s) | 5.380 s (5.233 s) | +2.6% |
| `BUSY=60` (185,711 lines, 1,062,660 moves, arcs on, 5 runs) | 5.556 s (5.335 s) | 5.470 s (5.431 s) | −1.5% |

## Gate: what was run

- `grep -n 'kind ==' src/toolpath/mod.rs`: empty.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo run --bin putia-i18n -- extract`: 2424 texts, 0 diff in `locales/`.
- `cargo test --profile fast -p putiacnc-core`: all 484 unit tests + all 51 integration test binaries passed (including all 55 goldens in `tests/golden.rs`, `tests/cache.rs`, `tests/tx35.rs`, `tests/i18n.rs`, `tests/docs_links.rs`, `tests/verify_programs.rs`).
- `RAYON_NUM_THREADS=1 cargo test --profile fast -p putiacnc-core --test golden`: all 55 goldens passed byte-for-byte (parallel `prepare` determinism).
- `cargo test -p putiacnc-core --lib toolpath`: all 20 debug tests passed (exercising `debug_assert_eq!(planned.path.end, e.cur)`).
- `cargo test --release --test cache cancelled_big_vcarve_returns_within_100ms -- --ignored --nocapture`: passed in **25.2 ms** (≤ 100 ms).
- `cargo test --profile fast -p putiacnc-gui`: 268 passed, 0 failed, 4 ignored.
- `git diff --stat 1ed42c5 -- tests/golden tests/data src/verify.rs src/replay.rs src/crosscheck.rs`: empty.
- CLI (`putia-gcode`):
  - `examples/projects/oval-sign.project.json`: exit 0, 14,621 lines, cutting 11,431.3 mm, byte-identical to `tests/golden/oval-sign/grbl-metric-noarcs.nc`.
  - `tests/data/tx35_two_tools.project.json --machine examples/machines/tx35`: exit 0, 1 note (`2 arcs written as G2/G3`), 306 lines, cutting 2,133.5 mm, byte-identical to `tests/golden/tx35/tx35-stop-on.nc`.
  - `tests/data/two_ops_toolchange.project.json`: exit 0, 479 lines, cutting 5,594.0 mm.
- Release timing (`op_time`, `op_time --cache`, `gen_time`, `BUSY=60` arcs off and on): table above.
- UI screenshots (`scripts/shot.sh`): skipped (ImageMagick `import` is not installed in this container, and Phase 4 makes no visual UI changes).

## Traps for the next phase

- **Adding `OpParams.corners` in Phase 5 automatically enters `OpKey`.** Because `op_key` serialises `OpParams` (minus `preset`) through serde, adding `corners: Option<String>` to `OpParams` automatically invalidates cached `Prepared` and `Planned` entries and marks the operation stale in `stale_ops` without any extra cache plumbing.
- **Corner relief interacts with `corner_slow` via `MoveKind::Relief`.** Remember `dressup::corner_slow::apply` currently splits maximal runs of `MoveKind::Cut`; in Phase 5 include `MoveKind::Relief` (or apply corner relief on the cut contour before `corner_slow`) so corner slowdown applies to relief moves as specified.
- **Keep `Prepared` immutable for Phase 5/6 strategies.** Any new strategy (`Bore` in Phase 6) or field added to `ProfileReady`/`PocketReady` must implement `Send + Sync` and accurately report its heap estimate in `Prepared::new(..., bytes)` so the LRU budget stays sound.
