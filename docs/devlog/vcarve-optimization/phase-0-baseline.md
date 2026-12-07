# Phase 0 — Baseline, analytical oracle and safety baseline

Index: [vcarve-optimization](README.md) · [spec](spec.md) · next: pending (`phase-1-routing-basics.md`)

Pinned `main` at `0cf87c4de446164f61d2f6f02dd9469cc87f752c` (no production toolpath changes, existing goldens unchanged). Added an independent analytical distance-field, swept-cutter envelope, and continuous prior-sweep stepdown oracle with 14 deterministic benchmark fixtures and reproducible JSON benchmark output in `tests/vcarve_optimization.rs`.

## Source baseline and environment

- **Base commit (`main`)**: `0cf87c4de446164f61d2f6f02dd9469cc87f752c` (`The app setup backup: the whole setup in one file, and back in one click (#79)`)
- **Pinned V-carve blobs**:
  - `src/toolpath/strategy/vcarve.rs` = `793200460505fa27266b276cfb789babc6075f3a`
  - `src/toolpath/strategy/vcarve/medial.rs` = `8e29e436c8edf0715f6c483ac37183b632f5b570`
- **Host**: Linux Ubuntu 24.04, 2 vCPU, 7.8 GiB RAM, `rustc 1.100.0`, `cargo 1.100.0`
- **Existing V-carve / architecture follow-up state**: `docs/devlog/toolpath-architecture-followup/` is proposed only (no analytical tests or medial graph seam merged on `main` yet), so Phase 0 establishes the analytical oracle directly in `tests/vcarve_optimization.rs`, and Phase 3 will supply the shared private medial graph seam.

## Benchmark configuration (fixed across phases 0–3)

All benchmark fixtures run on the same explicit machine (`bench_machine()` in `tests/vcarve_optimization.rs`):
- Post: `builtin:grbl`, Metric (`Units::Metric`), arcs off
- `rapid = 3000 mm/min`, `tsc = 1.0`, `safe = 5.0 mm`, `spin_up = 2.0 s`
- Axis rates: `rate = 3000`, `rate_y = 3000`, `rate_z = 800 mm/min`
- Acceleration: `accel = 300`, `accel_y = 300`, `accel_z = 100 mm/s²`, `junction = 0.01 mm`
- Generation times: median of 5 cold (`Cache::with_budget(256 MiB, 128 MiB)`) and 5 warm runs in `--profile fast` (`opt-level = 3, lto = false, incremental = true` from `Cargo.toml`).

Command:
```sh
cargo test --locked --profile fast --test vcarve_optimization vcarve_benchmarks -- --ignored --nocapture
```

## Independent oracle and fixed per-fixture tolerances

The oracle in `tests/vcarve_optimization.rs` shares no geometry or tool-profile code with `toolpath`:
- **Region distance field**: independent even-odd ray-cast and exact point-to-segment distance directly from `LoopData::path()`.
- **Swept-cutter envelope**: continuously sampled along every replayed cutting move (`replay::replay`, step <= 0.15 mm); verifies `signed_clearance + 0.012 >= required_radius` for both V-bit (`(-z) * tan(angle/2)`) and flat end mill (`r_mill + (-z) * tan(angle/2) + wall_stock`).
- **Continuous stepdown**: exact analytical prior-sweep index (`PriorSweepIndex` + `SweptSeg::carved_z`) evaluates the deepest Z previously removed at `(x, y)` before each new move and asserts `fresh_axial <= pass_depth + 0.015 mm` continuously along plunges, ramps, and variable-depth segments.
- **Per-fixture undercut limits** (fixed at Phase 0 before optimization):
  - `rectangle_40x20`: overcut < 0.02 mm, undercut < 0.08 mm (checked at 0.5 mm and 0.25 mm grids + analytical center depth `-10.0 +/- 0.02 mm`).
  - `circle_20` (uncapped, capped V-bit, capped flat mill): overcut < 0.03 mm, undercut < 0.16 mm.
  - `asymmetric_tree`, `mixed_width_0_to_6`, `two_deep_lobes`, `diamond`: overcut < 0.04 mm, undercut < 0.12 mm.
  - `acute_star`, `island_and_nested`: overcut < 0.04 mm, undercut < 0.16 mm.
  - `dense_polygon_text` (60° V-bit, `1 / tan(30°) = 1.732`): overcut < 0.04 mm, undercut < 0.24 mm (baseline measured 0.2027 mm on narrow 60° capped floor cusp due to existing `0.24 * tan(30°)` floor spacing + `0.02 mm` thinning + `0.006 mm` radial margin; NOT a safety bug).
  - `decorative_panel`: overcut < 0.04 mm, undercut < 0.20 mm.
  - `large_floor_with_mill` / `large_floor_vbit_only`: overcut < 0.04 mm, undercut < 0.16 / 0.18 mm.

## Baseline metrics (Phase 0, current `main` at `0cf87c4`)

All times are deterministic estimates from `motion::retime` + `cap_speed` on `bench_machine()` (not physical CNC cycle times). Generation timings (`Cold ms`, `Warm ms`) are measured medians of 5 runs on this host (`--profile fast`). All 14 fixtures recorded `0` envelope violations and `0` stepdown violations.

| Fixture | Est. time (min) | Cut (mm) | Redundant (mm) | Rapid (mm) | Runs | Plunges | Retracts | Motion cmds | Max overcut (mm) | Max undercut (mm) | Cold (ms) | Warm (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `rectangle_40x20_pd2.5` | 0.583 | 536.60 | 205.37 | 37.78 | 1 | 1 | 1 | 38 | 0.0000 | 0.0060 | 0.20 | 0.13 |
| `circle_20_uncapped` | 1.202 | 460.41 | 297.15 | 73.97 | 1 | 4 | 1 | 2437 | 0.0000 | 0.0068 | 31.02 | 5.72 |
| `circle_20_flat3_mill` | 0.889 | 536.12 | 423.49 | 113.34 | 6 | 7 | 4 | 1804 | 0.0000 | 0.0375 | 434.40 | 3.70 |
| `asymmetric_tree` | 1.076 | 1066.25 | 509.56 | 37.78 | 1 | 1 | 1 | 510 | 0.0004 | 0.0070 | 1.57 | 1.18 |
| `mixed_width_0_to_6` | 0.747 | 723.05 | 442.08 | 41.12 | 1 | 1 | 1 | 96 | 0.0000 | 0.0301 | 0.67 | 0.26 |
| `two_deep_lobes` | 1.154 | 1101.74 | 650.82 | 41.12 | 1 | 1 | 1 | 138 | 0.0000 | 0.0061 | 0.82 | 0.37 |
| `diamond` | 0.816 | 372.49 | 52.27 | 254.37 | 15 | 12 | 12 | 139 | 0.0000 | 0.1110 | 0.74 | 0.34 |
| `decorative_panel` | 9.043 | 8696.93 | 6114.38 | 1136.74 | 65 | 119 | 28 | 5461 | 0.0000 | 0.0550 | 23.74 | 11.72 |
| `large_floor_with_mill` | 3.757 | 4514.26 | 3337.80 | 543.55 | 28 | 10 | 10 | 345 | 0.0000 | 0.0349 | 2.73 | 0.71 |
| `large_floor_vbit_only` | 33.415 | 39092.58 | 333.66 | 147.30 | 204 | 3 | 2 | 1091 | 0.0000 | 0.1000 | 3.43 | 1.82 |
| `acute_star` | 6.931 | 5687.59 | 3983.73 | 495.13 | 45 | 149 | 21 | 5914 | 0.0000 | 0.1267 | 101.69 | 11.40 |
| `island_and_nested` | 7.793 | 8370.59 | 5113.11 | 1240.42 | 66 | 82 | 32 | 2546 | 0.0000 | 0.0395 | 14.84 | 5.28 |
| `disconnected_48` | 3.691 | 2236.66 | 940.22 | 1148.13 | 48 | 48 | 48 | 578 | 0.0000 | 0.0060 | 3.45 | 1.53 |
| `dense_polygon_text` | 9.061 | 8380.42 | 5100.60 | 698.64 | 56 | 136 | 29 | 5955 | 0.0000 | 0.2027 | 46.99 | 11.73 |

### Existing `tests/vcarve_flat.rs` decorative fixture on default machine

- `mixed_width_decoration_with_an_island_and_flat_floor`: `paths=71 cut=9992.24mm rapid=1284.60mm plunges=126 time=8.059min` (fresh current-main baseline, compared to historical `phase-3-medial-axis.md` 6.490 min prior to subsequent floor-coverage fixes).

## Proposed phase thresholds (confirmed at Phase 0)

- **Phase 1**: `disconnected_48` travel time reduced by >= 15%; no unexplained estimated time regression on core fixtures; >2,000-path ordering bounded and deterministic; motion-key cache invalidation verified.
- **Phase 2**: `mixed_width_0_to_6` and `two_deep_lobes` redundant roughing XY reduced by >= 20% and estimated cycle time reduced by >= 10%; complete final 0–6 mm variable-depth traversal after roughing; zero stepdown or envelope regressions.
- **Phase 3**: synthetic weighted tree attains exact `2L - diameter`; `asymmetric_tree` repeated required-edge travel reduced by >= 25% vs Phase 2 DFS; diamond spine continuous final traversal preserved.

## Gate and verification

- Existing golden snapshots unchanged (`cargo test --locked --profile fast --test golden`: 63/63 passed; zero production code edits).
- All 7 Phase 0 oracle/safety/determinism tests pass (`cargo test --locked --test vcarve_optimization`: 7/7 passed; `0` envelope violations, `0` stepdown violations, `0` `verify::trace` hazards across all fixtures).
- `tests/vcarve_flat.rs` (15/15), `tests/vcarve_limits.rs` (1/1), `tests/docs_links.rs` (2/2), and `cargo clippy --locked -p putiacnc-core --test vcarve_optimization -- -D warnings` pass.
- CLI export check: `putia-gcode tests/data/vcarve_circle.project.json -o /tmp/phase0_vcarve_circle.nc` exited 0 with `note: Op 1: Effective V-carve depth limit: 3 mm.` and `5354 lines, cutting 4009.7 mm, estimated 6.6 min`.
- Status: **locally validated**; full CI (Linux unit/integration/doc/clippy + Windows smoke) launched via stacked draft PR against `main`.

## Traps for Phase 1

- `op_key` currently does not hash `machine.rapid`, `tsc`, `rate*`, `accel*`, or `junction`. Keying `CacheState::plan` by `(OpKey, MotionKey, from_bits)` keeps `Prepared` geometry warm when only machine motion parameters change while properly invalidating V-carve `Planned` routes.
- `Strategy::plan` does not currently accept `&Cancel`; add `cancel: &Cancel` across the 9 internal strategies so Phase 1–3 routing loops are cancellable.
