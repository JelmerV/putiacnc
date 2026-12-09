# R5.0–R5.2 — Independent Performance, Profiling, and Reliability Sprint

[Index](README.md) · [Specification](spec.md) · [Pipeline baseline JSON](baseline-pipeline.json) · [Pipeline candidate JSON](candidate-pipeline.json) · [Workload baseline JSON](baseline-workloads.json) · [Workload candidate JSON](candidate-workloads.json)

## 1. Exact revisions, scope, and conflict boundaries

- **Base `main` SHA:** `4230f55aac5009ae7cef9c83e9d150ae46bea29c` (includes R0 #89, R1 #93, and V-carve optimization #95).
- **Candidate commits on `modernization/r5-perf-reliability`:**
  1. `846bd72` — `bench(r5): add reproducible R5 core workload benchmark harness` ([`examples/bench_r5.rs`](../../../examples/bench_r5.rs))
  2. `c079c94` — `perf(r5): zero-alloc geometry queries and AABB-pruned Parts hit-testing` ([`src/shapes/mod.rs`](../../../src/shapes/mod.rs), [`src/shapes/query.rs`](../../../src/shapes/query.rs), [`src/parts.rs`](../../../src/parts.rs))
  3. `c37ab04` — `perf(r5): eliminate per-line heap allocations in verify::read and replay::replay` ([`src/verify.rs`](../../../src/verify.rs), [`src/replay.rs`](../../../src/replay.rs))
  4. `a04886a` — `perf(r5): cache pre-tessellated 3D preview toolpath mesh in view3d` ([`gui/src/view3d.rs`](../../../gui/src/view3d.rs))
  5. `a9190bf` — `test(r5): add independent geometry, boundary, hostile, and operational property tests` ([`tests/r5_properties.rs`](../../../tests/r5_properties.rs))
- **Zero overlap with active workstreams:** None of the restricted files (`src/model.rs`, `src/ids.rs`, `src/opkind.rs`, `src/document.rs`, `src/history.rs`, `src/persist.rs`, `src/toolpath/*`, `src/post/*`, `src/stale.rs`, `ARCHITECTURE.md`, `tests/cache.rs`, `tests/vcarve_*.rs`, `docs/devlog/rust-modernization/phase-ledger.md`) were modified. PR #87 (`ai/vibrant-wozniak-2igzwv`) and the R2/R3 architecture workstreams have zero merge conflicts with this PR.
- **Zero golden or machining behavior changes:** `git diff --stat origin/main -- tests/data tests/golden` is empty, and all 7 `bench_baseline` fixtures produce byte-identical `gcode_sha256` digests, move counts, line counts, and output sizes.

## 2. Measurement environment and reproduction commands

- **Host OS / Kernel:** Linux x86_64 (`6.12.118+deb13-rt-amd64`)
- **CPU:** Intel Core i5-9500 @ 3.00 GHz (6 physical cores; `rustbox` cgroup quota gives `rayon_threads = 4`)
- **RAM:** 7.6 GiB host RAM
- **Toolchain:** `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)`
- **Build profile:** `--locked --release` (`opt-level = 3`, `lto = true`)
- **Repetitions & isolation:** 5 repetitions per workload (3 on `grid-5k-shapes` in `bench_baseline`), executed sequentially on an idle host with no concurrent Cargo/CPU tasks. All timings measure **Rust CPU execution time**, strictly separated from estimated CNC machining time.
- **Peak memory method:** Linux `/proc/self/status` `VmHWM` (and `VmRSS` delta for undo history).

Reproduce on any machine:

```bash
# 1. Core CAM pipeline & cache baseline (R0 harness)
cargo run --locked --release --example bench_baseline -- --runs 5 --json /tmp/pipeline.json

# 2. Expanded R5 workload suite (persistence, transforms, hit-testing, Parts/arrays, SVG/DXF, cleanup, verify/replay, sim, checks, history memory)
cargo run --locked --release --example bench_r5 -- --runs 5 --json /tmp/workloads.json

# 3. GUI 3D & 2D frame-time benchmarks (single-threaded for clean CPU isolation)
cargo test --locked --release -p putiacnc-gui --bin putiacnc perf:: -- --test-threads=1 --nocapture
cargo test --locked --release -p putiacnc-gui --bin putiacnc perf::frame_times_2d_at_scale -- --ignored --test-threads=1 --nocapture
```

> [!NOTE]
> In `examples/bench_baseline.rs`, `build_array_parts_fixture` and `build_grid_fixture` call `shapes::blank_project()` without overriding wall-clock tool IDs (unlike `build_sample_fixture`), so their `fixture_sha256` reflects the timestamped tool IDs while their geometry and generated `gcode_sha256` are 100% deterministic.

## 3. Phase A — Refreshed R5.0 baselines vs final candidate

### 3.1 Core pipeline (`examples/bench_baseline.rs`, `--release`, 5 runs)

| Fixture | Moves / Bytes | Cold median (base → cand) | Warm median (base → cand) | Single-op edit (base → cand) | Readback `verify+crosscheck+replay` (base → cand) | G-code SHA-256 |
|---|---:|---:|---:|---:|---:|---|
| `small-cli` | 527 / 12.7 KB | `2.530 → 2.362 ms` (`-6.6%`) | `0.940 → 0.799 ms` (`-15.0%`) | — | `0.446 → 0.240 ms` (`-46.2%`) | `ccbb9365f53e` (identical) |
| `mixed-toolchange` | 446 / 8.4 KB | `1.274 → 1.142 ms` (`-10.4%`) | `0.683 → 0.551 ms` (`-19.3%`) | `1.025 → 0.892 ms` (`-13.0%`) | `0.355 → 0.181 ms` (`-49.0%`) | `1abd65420584` (identical) |
| `tx35-atc` | 354 / 5.9 KB | `1.663 → 1.594 ms` (`-4.1%`) | `1.076 → 1.006 ms` (`-6.5%`) | `1.614 → 1.529 ms` (`-5.3%`) | `0.259 → 0.161 ms` (`-37.8%`) | `1cb4ec631367` (identical) |
| `complex-vcarve` | 30,494 / 719.1 KB | `1018.995 → 1009.719 ms` (`-0.9%`) | `53.331 → 44.588 ms` (`-16.4%`) | `57.595 → 48.257 ms` (`-16.2%`) | `25.441 → 13.177 ms` (`-48.2%`) | `b2a68b2b5c3c` (identical) |
| `large-relief` | 7,225 / 111.5 KB | `149.092 → 146.678 ms` (`-1.6%`) | `10.996 → 8.120 ms` (`-26.2%`) | — | `6.222 → 2.333 ms` (`-62.5%`) | `f1a21912d5d6` (identical) |
| `array-parts-expand` | 21,382 / 469.9 KB | `2350.161 → 2276.643 ms` (`-3.1%`) | `33.308 → 27.232 ms` (`-18.2%`) | `2348.786 → 2273.257 ms` (`-3.2%`) | `16.848 → 8.213 ms` (`-51.3%`) | `7226474c42bf` (identical) |
| `grid-5k-shapes` | 505,000 / 12.48 MB | `1024.121 → 904.197 ms` (`-11.7%`) | `935.851 → 800.660 ms` (`-14.4%`) | — | — | `260639c8844d` (identical) |

- **Cache behavior (unchanged):** 0 prepare misses and 0 plan misses on warm unchanged runs across all 7 fixtures; single-op edit invalidates only the edited operation's `OpKey`.
- **Cooperative cancellation (`large-relief`, 8 ms delay, 5 runs):** 5/5 cancelled cleanly; latency `0.942 ms` median / `0.950 ms` p95 → `0.860 ms` median / `0.894 ms` p95.
- **Peak RSS (`bench_baseline`):** `292,532 KiB` → `293,440 KiB` (`+0.3%`, within measurement noise).
- **Note on `complex-vcarve` vs pre-V-carve R0 (`0cf87c4`):** PR #95 reduced moves from `39,757` to `30,494` (`-23.3%`) and output bytes from `914.7 KB` to `719.1 KB`, while cold Rust generation rose from `375.0 ms` to `1019.0 ms` (deferred to CAM owner).

### 3.2 Expanded R5 workloads (`examples/bench_r5.rs`, `--release`, 5 runs)

All 27/27 deterministic checksums matched identically between baseline (`846bd72`) and candidate (`a9190bf`).

| Workload | Category | Baseline median (IQR) | Candidate median (IQR) | Candidate p95 | Delta | Status |
|---|---|---:|---:|---:|---:|---|
| `project_load_small` | persist | `0.035 ms` (`0.004`) | `0.034 ms` (`0.004`) | `0.036 ms` | `-2.9%` | unchanged |
| `project_save_small` | persist | `0.011 ms` (`0.001`) | `0.011 ms` (`0.001`) | `0.012 ms` | `0.0%` | unchanged |
| `project_load_oval` | persist | `0.992 ms` (`0.008`) | `0.975 ms` (`0.007`) | `0.976 ms` | `-1.7%` | unchanged |
| `project_save_oval` | persist | `0.512 ms` (`0.006`) | `0.507 ms` (`0.003`) | `0.510 ms` | `-1.0%` | unchanged |
| `project_load_5k` | persist | `4.030 ms` (`0.535`) | `3.897 ms` (`0.562`) | `4.444 ms` | `-3.3%` | inconclusive |
| `project_save_5k` | persist | `0.919 ms` (`0.020`) | `0.868 ms` (`0.021`) | `0.889 ms` | `-5.5%` | unchanged |
| `shapes_bbox_many_5k` | geometry | `3.809 ms` (`0.035`) | `3.626 ms` (`0.099`) | `3.669 ms` | `-4.8%` | unchanged |
| `shapes_transform_5k` | geometry | `10.480 ms` (`0.122`) | `10.614 ms` (`0.515`) | `10.867 ms` | `+1.3%` | unchanged (`edit.rs` reverted) |
| `shapes_corner_count_5k` | geometry | `0.290 ms` (`0.051`) | `0.305 ms` (`0.041`) | `0.346 ms` | `+5.2%` | inconclusive |
| **`hittest_pick_50x5k`** | hittest | **`414.307 ms`** (`0.221`) | **`40.127 ms`** (`0.572`) | `40.595 ms` | **`-90.3%` (`10.3×`)** | **Opt 1** |
| `hittest_touches_box_50x5k` | hittest | `24.416 ms` (`0.492`) | `22.975 ms` (`0.144`) | `23.079 ms` | `-5.9%` | Opt 1 |
| `hittest_inside_box_50x5k` | hittest | `24.389 ms` (`0.322`) | `28.778 ms` (`0.435`) | `28.901 ms` | `+18.0%` | code-layout drift (unchanged fn) |
| **`hittest_nearest_on_loop_5k`** | hittest | **`8.020 ms`** (`0.010`) | **`5.923 ms`** (`0.008`) | `5.925 ms` | **`-26.1%`** | **Opt 1** |
| `expand_cutting_100inst_10x10` | expand | `1.182 ms` (`0.022`) | `1.108 ms` (`0.021`) | `1.129 ms` | `-6.3%` | Opt 1 |
| `expand_display_100inst_10x10` | expand | `1.167 ms` (`0.006`) | `1.096 ms` (`0.011`) | `1.103 ms` | `-6.1%` | Opt 1 |
| **`parts_bbox_100inst`** | expand | **`10.297 ms`** (`0.009`) | **`9.010 ms`** (`0.005`) | `9.014 ms` | **`-12.5%`** | **Opt 1** |
| **`parts_pick_instance_50x100`** | hittest | **`125.605 ms`** (`0.044`) | **`0.964 ms`** (`0.004`) | `0.967 ms` | **`-99.2%` (`130.3×`)** | **Opt 1** |
| `import_svg_1k_paths` | import | `7.125 ms` (`0.083`) | `7.119 ms` (`0.057`) | `7.157 ms` | `-0.1%` | unchanged |
| `import_dxf_2k_loose_lines` | import | `8.900 ms` (`0.018`) | `8.890 ms` (`0.005`) | `8.891 ms` | `-0.1%` | unchanged |
| `cleanup_loose_ends_1k` | cleanup | `24.236 ms` (`0.028`) | `24.097 ms` (`0.008`) | `24.100 ms` | `-0.6%` | deferred candidate |
| `cleanup_clean_join_1k` | cleanup | `17.064 ms` (`0.026`) | `17.011 ms` (`0.017`) | `17.022 ms` | `-0.3%` | deferred candidate |
| **`verify_crosscheck_oval`** | verify | **`14.985 ms`** (`0.020`) | **`7.537 ms`** (`0.026`) | `7.556 ms` | **`-49.7%` (`1.99×`)** | **Opt 2** |
| **`replay_oval`** | verify | **`9.743 ms`** (`1.351`) | **`6.142 ms`** (`2.762`) | `8.569 ms` | **`-37.0%` (`1.59×`)** | **Opt 2** |
| `sim_advance_oval` | sim | `67.163 ms` (`0.026`) | `67.419 ms` (`0.244`) | `67.661 ms` | `+0.4%` | unchanged |
| **`verify_crosscheck_520k_lines`** | verify | **`244.454 ms`** (`0.046`) | **`119.400 ms`** (`0.564`) | `119.903 ms` | **`-51.2%` (`2.05×`)** | **Opt 2** |
| **`replay_520k_lines`** | verify | **`184.102 ms`** (`5.843`) | **`121.454 ms`** (`10.198`) | `131.572 ms` | **`-34.0%` (`1.52×`)** | **Opt 2** |
| `checks_run_oval_with_clamp` | checks | `172.608 ms` (`2.020`) | `177.980 ms` (`1.980`) | `179.877 ms` | `+3.1%` | unchanged |
| `history_memory_60x1k_relief` | memory | `40.83 ms`, `1` relief buf, `21,562 KiB` loops, `24,964 KiB` RSS Δ | `39.84 ms`, `1` relief buf, `21,562 KiB` loops, `25,028 KiB` RSS Δ | — | unchanged | R3 deferred |
| **Peak RSS (`bench_r5`)** | memory | `245,124 KiB` | **`235,720 KiB`** | — | **`-3.8%` (`-9.2 MiB`)** | **improved** |

> [!NOTE]
> `inside_box` (`src/shapes/query.rs`) and `bbox` were not modified; `hittest_inside_box_50x5k` varied between `23.96 ms` (Opt 1 build) and `28.78 ms` (final LTO build) due to whole-program LTO loop alignment on the unchanged `bbox` loop (labeled inconclusive / code-layout variance).

### 3.3 GUI frame latency (`gui/src/perf.rs`, `--release`, `--test-threads=1`)

| Scenario | Baseline (`4230f55`) | Candidate (`a04886a`) | Delta |
|---|---:|---:|---:|
| **3D 12-circle (212,532 moves) idle** | `46.8 ms` med / `47.4 ms` p95 / `47.8 ms` max (`4.9` build + `42.0` tess) | **`5.6 ms` med / `6.2 ms` p95 / `6.9 ms` max** (`3.1` build + `2.6` tess) | **`-88.0%` (`8.36×`)** |
| **3D 12-circle catching up** | `50.5 ms` med / `58.3 ms` p95 / `227.5 ms` max (`3.5 s` total) | **`35.7 ms` med / `44.3 ms` p95 / `198.6 ms` max (`2.4 s` total)** | **`-29.3%` med (`-31.4%` total)** |
| **3D 12-circle playing 200×** | `17.1 ms` med / `22.7 ms` p95 / `43.5 ms` max | `20.2 ms` med / **`22.3 ms` p95 / `25.1 ms` max** | p95 `-1.8%`, max `-42.3%` |
| **Split view idle (2D / 3D / split)** | `1.7 / 46.6 / 15.2 ms` | **`1.7 / 12.6 / 7.7 ms`** | **3D `-73.0%`, split `-49.3%`** |
| **2D 500 shapes at rest** | `2.6 ms` med / `2.9 ms` p95 | `2.6 ms` med / `2.6 ms` p95 | `0.0%` |
| **2D 2,000 shapes at rest** | `8.2 ms` med / `8.3 ms` p95 | `8.4 ms` med / `8.7 ms` p95 | `+2.4%` (noise) |
| **2D 5,000 shapes at rest** | `7.7 ms` med / `8.9 ms` p95 | `7.8 ms` med / `8.0 ms` p95 | `+1.3%` (p95 `-10.1%`) |
| **2D 5,000 shapes updating / all selected** | `8.1 / 11.3 ms` med (`39.1 / 38.7` p95) | `7.3 / 11.1 ms` med (`37.1 / 40.3` p95) | `-9.9% / -1.8%` |
| **Export responsiveness during generation** | max `9.6 ms` | max `8.8 ms` | unchanged |
| **Undo memory (60 steps + 1.5 MB relief)** | `1` unique `Arc<str>` buffer (`1.5 MB`) | `1` unique `Arc<str>` buffer (`1.5 MB`) | unchanged |

## 4. Phase B & C — Ranked bottlenecks, implemented improvements, and reverted probe

### Retained Optimization 1 (`c079c94`) — Zero-allocation geometry queries & AABB-pruned Parts hit-testing

- **Bottleneck:** `shapes::dist_to_loop`, `point_in_loop`, `touches_box`, `nearest_on_loop`, `point_at_fraction`, and `fraction_at` allocated a fresh `Vec<[f64; 2]>` on every call; `shapes::pick_where` scanned all shapes without bounding-box rejection (`414.3 ms` for 50 picks across 5k shapes = `8.29 ms` per pick); `parts::pick_feature` ran full `expand::for_display` + cloned every instance shape twice (`125.6 ms` for 50 picks across 100 instances); `parts::part_bbox` cloned all `LoopData` via `shape_world`; `shape_world`/`shape_local` recomputed `sin_cos()` per vertex.
- **Solution:** Added `shapes::iter_points` (borrowed zero-alloc iterator, no `model.rs` edits), converted all read-only geometry queries in `src/shapes/query.rs` to zero-allocation slice indexing with squared-distance inner loops (guarded against overflow on `>= 1e100` inputs), added sound AABB + area pruning to `pick_where`, precomputed `(sin, cos)` once per instance in `shape_world`/`shape_local`/`part_bbox`, and added O(1) conservative world-AABB pruning to `parts::pick_feature`.
- **Correctness & verification:** Bit-for-bit identical checksums across all `bench_r5` workloads; focused unit test `zero_alloc_queries_match_reference_semantics_and_edge_cases` + 180-probe brute-force equivalence oracle `hittest_pruning_matches_naive_oracle_on_dense_and_arrayed_parts` in `tests/r5_properties.rs`.
- **Rollback path:** `git revert c079c94` (isolated to `src/shapes/{mod,query}.rs` and `src/parts.rs`).

### Retained Optimization 2 (`c37ab04`) — Zero-per-line-allocation independent G-code readback & replay

- **Bottleneck:** `verify::read` allocated `words: Vec`, `g: Vec<i64>`, and `m: Vec<i64>` plus multiple substring scans on every line (`244.5 ms` on 520k lines); `replay::replay` allocated `words: Vec`, `code: String` (even on comment-free lines), and `pieces: Vec<[f64; 3]>` on every linear move without pre-sizing output vectors (`184.1 ms` on 520k lines). Together this added `> 2.6M` heap allocations per 520k-line readback and slowed every `toolpath::generate` call's internal cross-check.
- **Solution:** Reused caller-local scratch buffers (`w`, `stripped`, `comments`, `code_buf`, `cur_comment`, `m_codes`), replaced `g`/`m` `Vec`s in `verify::read` with stack flags in a single pass, fast-pathed comment-free lines as borrowed `&str`, pre-sized `Replay::{moves, info}`, and emitted linear and arc segments directly without temporary `pieces: Vec`. Strictly preserved `tests/independence.rs` (zero shared code with `toolpath` or `post`).
- **Measured impact:** `-49%` to `-62%` on `verify+crosscheck`, `-34%` to `-40%` on `replay`, `-14%` to `-26%` on warm `generate_cached`, and `-9.2 MiB` peak RSS on `bench_r5`.
- **Rollback path:** `git revert c37ab04` (isolated to `src/verify.rs` and `src/replay.rs`).

### Retained Optimization 3 (`a04886a`) — Pre-tessellated 3D preview toolpath mesh cache

- **Bottleneck:** `gui/src/view3d.rs::preview` projected and submitted all 212,532 moves as fresh `Shape::line` primitives every frame even when idle, spending `42.0 ms/frame` in egui CPU tessellation (`46.8 ms` total idle median, `21 FPS`).
- **Solution:** Added a bounded single-entry `Arc<Cached3dToolpathMesh>` cache per `part` in egui temp memory, keyed on `(gen, part, done, camera params, rect, ppp, dark, overlays.toolpath, overlays.rapids, hover_ops, sim.skip, pen_dia)`, matching 2D's `feathering: moves.len() <= 20_000` policy and reusing scratch `PathShape` buffers. Active in-progress pen strokes render outside the cache so smooth playback never thrashes it.
- **Measured impact:** 3D idle median dropped **`46.8 → 5.6 ms` (`-88.0%` / `8.36×`)**; idle tessellation dropped **`42.0 → 2.6 ms` (`-93.8%`)**; catch-up dropped `50.5 → 35.7 ms` (`3.5 s → 2.4 s`); split-view idle dropped `15.2 → 7.7 ms` (`-49.3%`).
- **Visual & correctness evidence:** Xvfb screenshot comparison (`scripts/shot.sh`, `outside_holes.project.json`, `PUTIACNC_STEP=export`, `PUTIACNC_PLAY=0.6`, `1500×900`) confirmed **exact 0 changed pixels** across the `1500×860` viewport; unit test `toolpath_3d_mesh_cache_reuses_on_idle_and_invalidates_on_view_change` verifies `Arc::ptr_eq` reuse and invalidation on orbit/overlay changes; `app_lint::mut_app_functions_allowlist` unchanged.
- **Rollback path:** `git revert a04886a` (isolated to `gui/src/view3d.rs`).

### Rejected / reverted probe (documented per R5 policy)

- **`src/shapes/edit.rs` in-place pair reversal in `mirror_x` / `mirror_y`:** Replacing the two-`Vec` collect/reverse with `pts.as_chunks_mut::<2>().0.reverse()` regressed `shapes_transform_5k` from `10.48 ms` to `13.22 ms` (`--release`) and `10.78 ms → 13.42 ms` (`--profile fast`), because glibc's L1-hot slab reuse + linear writes beat two-ended in-place swaps on 5,000 shapes. **Reverted immediately** (`src/shapes/edit.rs` is untouched in the PR).

## 5. Phase D — Independent reliability & property coverage

Added [`tests/r5_properties.rs`](../../../tests/r5_properties.rs) (11 deterministic tests, `~3.4 s` debug runtime):
1. `geometry_transform_inverse_and_translation_invariance` (120 seeded shapes: bbox containment, exact integer translate round-trip, distance & containment translation invariance, rotate round-trip `<= 0.003 mm`, `to_world`/`to_local` `< 1e-9`, `shape_world`/`shape_local` + start-point round-trip).
2. `geometry_mirror_winding_and_part_placement_semantics` (80 seeded polygons: winding preservation under mirror, double-mirror identity, `parts::mirror_placement` involution).
3. `geometry_integer_boolean_identities_and_determinism` (60 seeded pairs: commutativity, inclusion-exclusion `A∪B + A∩B = A + B`, difference identity `A\B + A∩B = A`, exact determinism).
4. `geometry_degenerate_empty_and_overflow_coordinates_never_panic` (empty, odd-length, 1-pt, zero-area, `i64::MAX/4`, `NaN`/`Inf`/`1e200` probes across all query/cleanup/clip APIs).
5. `hittest_pruning_matches_naive_oracle_on_dense_and_arrayed_parts` (100 dense shape probes + 80 rotated/mirrored/arrayed/hidden Part probes against brute-force oracle).
6. `project_save_load_roundtrip_preserves_complex_data_and_gcode` (shared ops, layers, live arrays, Parts, clamps, byte-identical G-code + 0 hazards).
7. `malformed_json_and_duplicate_or_dangling_references_fail_safely` (malformed JSON returns `Err`; duplicate IDs & missing Part/op/layer/array refs normalize cleanly).
8. `hostile_svg_and_dxf_inputs_stay_bounded_and_never_panic` (malformed XML/SVG, `1e309`/`NaN`, binary DXF, cyclic `INSERT` blocks, huge bulges/splines, bounded `< 2 s`).
9. `operational_cancellation_never_publishes_partial_output` (pre-cancelled `< 50 ms` + mid-flight worker cancellation).
10. `operational_empty_inputs_and_recovery_after_rejected_input` (empty op safety + shared `Cache` recovery after `dia = 1e300` rejection).
11. `resource_budgets_cap_grid_arrays_and_number_expressions` (`arrays::MAX_CELLS = 10_000` cap on `u32::MAX × u32::MAX` + `number::evaluate` length/depth/finiteness caps).

No panics or soundness bugs were discovered in the tested independent subsystems.

## 6. Phase E — Realistic budgets and CI cadence

Comparing R5.0 aspirations against measured reality on Intel i5-9500 (`4` Rayon threads, `--release`):

| Metric | Aspirational target (R5.0) | Measured on candidate | Recommended status / threshold |
|---|---|---|---|
| 2D 5,000-shape idle viewport | p95 `<= 16.7 ms` (60 FPS) | **`7.8 ms` median / `8.0 ms` p95** | **Verified passing** (keep `<= 33 ms` assertion in `perf.rs` for slower hardware) |
| 3D 212k-move idle preview | smooth 60 FPS (`<= 16.7 ms`) | **`5.6 ms` median / `6.2 ms` p95** (was `46.8 ms`) | **Verified passing** (keep `< 150 ms` CI-safe assertion in `perf.rs`) |
| Cooperative cancel latency (`large-relief`) | p95 `<= 100 ms` | **`0.86 ms` median / `0.89 ms` p95** | **Verified passing** (uninterruptible `i_overlay`/Voronoi library calls remain fixture-dependent) |
| Warm unchanged cache reuse | `0` prep misses, `0` plan misses | **`0 / 0` across all 7 fixtures** | **Verified hard invariant** |
| Single-op edit invalidation | only edited op misses prepare | **Verified (`3h/1m` oval, `1h/1m` mixed/tx35/parts)** | **Verified hard invariant** |
| Performance PR regression budget | `<= 10%` median time & RSS on dedicated host | Advisory only on hosted CI runners | **Advisory trend report**; never fail hosted CI on absolute wall-clock noise |

**Recommended measurement cadence:**
- **Every PR (fast CI):** existing `unit + clippy`, `integration` (including `tests/r5_properties.rs`, ~3.4 s), `doc`, Windows smoke. Zero extra slow benchmark jobs on every commit.
- **Performance PRs (manual/local before merge):** run `bench_baseline`, `bench_r5`, and `perf::` in `--release` on the same idle host before & after, archiving JSON deltas in devlog.
- **Scheduled / workflow-dispatch:** keep extended `random_projects`, `hostile`, `fuzz`, and advisory `bench_baseline`/`bench_r5` JSON trend captures.

## 7. Deferred architecture-dependent optimization assignments

All bottlenecks below live in restricted subsystems owned by active R2/R3/R4 or PR #87 workstreams. Each is ready for implementation once its owning interface stabilizes:

| Priority | Owner / Subsystem | Relevant code | Measured bottleneck (`4230f55` → `a9190bf`) | Proposed solution | Required verification |
|---|---|---|---|---|---|
| **P1** | **CAM / Post (R4 + post owner)** | `src/toolpath/emit.rs`, `src/post/engine.rs` | `grid-5k-shapes` warm regeneration is **`800.7 ms`** despite 100% prepare & plan cache hits (520,011 lines formatted & cross-checked every warm call) | Cache rendered `Rendered` / `Output` lines keyed on `(Program digest, PostCtx)` or stream `String` formatting into a single reusable arena instead of 520k `String` allocations; avoid re-running `plan_arcs` when `arcs = false` | `bench_baseline --only grid-5k-shapes`, `tests/golden.rs`, `tests/verify_programs.rs`, `tests/post_exports.rs`, byte-identical `gcode_sha256` |
| **P2** | **CAM Pocket (R4)** | `src/toolpath/strategy/pocket.rs` | `array-parts-expand` cold & single-op pocket edit takes **`2,276 ms`** for 36 identical circular pockets (25 array copies + 11 Part holes) | Deduplicate congruent pocket islands by local geometry / cache per-shape inward offset rings before translating to each placement | `bench_baseline --only array-parts-expand`, `tests/golden.rs`, `tests/verify_programs.rs`, `tests/parts.rs` |
| **P3** | **CAM V-carve (R4)** | `src/toolpath/strategy/vcarve/*` | `complex-vcarve` cold generation is **`1,010 ms`** (up from `375 ms` pre-PR #95 due to stock-evidence grid + floor candidate evaluation) | Profile `vcarve::stock::evidence` and `floor.rs` candidate evaluation; reuse raster buffers across floor strategies | `tests/vcarve_optimization.rs`, `tests/vcarve_flat.rs`, `bench_baseline --only complex-vcarve`, unchanged oracle violations = 0 |
| **P4** | **Domain + App (R2/R3)** | `src/model.rs`, `src/history.rs`, `src/toolpath/strategy/*` | 60 single-shape edits on 1k shapes use **`21.6 MiB` loop storage (`25.0 MiB` RSS Δ)**; `LoopData::path()` allocates `Vec<[i64; 2]>` in CAM strategies | Share immutable geometry via `Arc` or delta journal in R3 `History`; add `LoopData::iter_pts()` in R2 `model.rs` and migrate CAM callers | `perf::undo_memory_with_relief_baseline`, `bench_r5 --only history_memory`, `tests/history_fields.rs`, `tests/document_lint.rs` |
| **P5** | **Checks / Cleanup (Independent follow-up)** | `src/checks.rs`, `src/cleanup.rs` | `checks_run_oval_with_clamp` takes **`178.0 ms`** (`67 ms` `Sim` + `110 ms` per-sample overcut/clamp checks); `cleanup::loose_ends` is O(N²) (`24.1 ms` for 1k segments, runs live when Clean Up dialog is open) | Precompute `ToolGeo` per op in `checks::run` + bbox-prune `clamp_contact_seg` & `Guard::violates`; use a uniform spatial hash grid in `cleanup::loose_ends` and `cleanup::clean` join | `tests/checks_samples.rs`, `tests/checks_sweep.rs`, `tests/hostile.rs`, `bench_r5 --only cleanup` / `checks` |
| **P6** | **App Robustness (R5.3)** | `gui/src/jobs.rs`, `gui/src/app/generate.rs`, `gui/src/recovery.rs` | R5.3 operational audit (worker panic/disconnect, cancellation storms, project switch mid-generation, atomic backup failure recovery) | Complete R5.3 after R3 application/job interfaces settle | Focused GUI job-storm & recovery fault-injection tests |

## 8. Verification evidence (exact final candidate `a9190bf`)

| Gate | Command | Result |
|---|---|---|
| Formatting | `rustfmt --check examples/bench_r5.rs tests/r5_properties.rs src/shapes/mod.rs src/shapes/query.rs` | **PASS** (exit 0) |
| Golden & reference immutability | `git diff --stat origin/main -- tests/data tests/golden` | **PASS** (0 files changed) |
| Workspace Clippy | `cargo clippy --locked --workspace --all-targets -- -D warnings` | **PASS** (0 warnings) |
| Unit & bin tests | `cargo test --locked --workspace --lib --bins --no-fail-fast` | **PASS** (`730` core + `390` GUI = `1,120` passed, `0` failed, `6` ignored) |
| Doc tests | `cargo test --locked --workspace --doc` | **PASS** (exit 0) |
| Integration tests | `cargo test --locked --profile fast --workspace --test '*' --no-fail-fast` | **PASS** (`64` suites, `375` passed, `0` failed, `10` ignored; includes `golden`, `docs_links`, `independence`, `r5_properties`, `vcarve_optimization`, `verify_programs`, `replay`, `tx35`, `random_projects`, `hostile`) |
| CLI smoke (`putia-gcode`) | `outside_holes.project.json`, `two_ops_toolchange.project.json`, `tx35_two_tools.project.json` (`--machine examples/machines/tx35`) | **PASS** (`557 lines / 2.1 min`, `479 lines / 8.5 min`, `306 lines / 1.0 min` with expected `2 arcs written as G2/G3` note; exit 0) |
| 3D GUI screenshot verification | `scripts/shot.sh -w 1500x900 -e PUTIACNC_STEP=export -e PUTIACNC_PLAY=0.6 tests/data/outside_holes.project.json` (before vs after Opt 3) | **PASS** (exact `0` changed pixels across `1500×860` viewport) |
| Native Windows / macOS smoke | GitHub Actions CI (`Build and smoke (windows)`) | Pending CI run on PR; macOS native smoke unavailable locally (`skipped`) |
