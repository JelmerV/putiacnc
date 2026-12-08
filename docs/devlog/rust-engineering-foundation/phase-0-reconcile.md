# R0.0 — Baseline Reconciliation and Inventory

[Index](README.md) · [Program Phase Ledger](../rust-modernization/phase-ledger.md) · [Next: Benchmarks & Closeout](phase-2-benchmarks.md)

Reconciled `main` at `0cf87c4de446164f61d2f6f02dd9469cc87f752c` against all active pull requests, existing architecture specifications, toolchain/CI configuration, production safety lints, dependencies, and formatting diff scope. No production code behavior changed.

## 1. Environment and toolchain

- **Baseline SHA:** `0cf87c4de446164f61d2f6f02dd9469cc87f752c` (`main` = `origin/main`)
- **Declared MSRV:** `rust-version = "1.89"` (`Cargo.toml` and `gui/Cargo.toml`), Rust 2021 edition
- **Measured local toolchain (`rustbox`):** `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1`, `rustfmt 1.11.0-stable`, `clippy 0.1.100`
- **Host / container OS:** Linux `6.12.118+deb13-rt-amd64`, Intel Core i5-9500 @ 3.00 GHz (6 host cores; `rustbox` runs with `--cpus 4 --memory 4g`), `xvfb-run` + ImageMagick (`import`/`convert`) available for `scripts/shot.sh`
- **CI configuration (`.github/workflows/ci.yml`):**
  - Linux matrix: `unit` (`--lib --bins --no-fail-fast` + `clippy --all-targets -- -D warnings`) and `integration` (`--test '*' --no-fail-fast` + `--doc`), both with `--locked` and `CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_TEST_OPT_LEVEL=1`.
  - Native smoke: Windows (`stable`) required on non-docs PRs; macOS (`1.99.1`, `continue-on-error: true`, manual `workflow_dispatch` only due to `objc2 0.4` incompatibility with Rust 1.100 on macOS).
  - No workspace `rustfmt` CI gate currently enabled.

## 2. Reconciliation against existing sprints and open PRs

Full details are maintained in the [Program Phase Ledger](../rust-modernization/phase-ledger.md). Key findings:

1. **`three-step-workflow` is complete (phases 0–11 landed on `main`)** via PRs #50, #55, #59, #60, #63–#65, #72, #74 (`d77ed81`). Both `docs/devlog/README.md` and `docs/devlog/extensible-architecture/README.md` had stale status prose claiming phases 5–11 were still open; `docs/devlog/README.md` is now reconciled.
2. **Active open PRs (`#82`–`#85`):** Stacked `vcarve-opt/phase-0` through `vcarve-opt/phase-3` (`effa160`) touching:
   - `src/toolpath/cache.rs`, `src/toolpath/mod.rs`
   - `src/toolpath/strategy/{draw,drill,flute,inlay,mod,photo,pocket,profile,relief,vcarve}.rs`, `src/toolpath/strategy/vcarve/*`
   - `tests/motion.rs`, `tests/vcarve_optimization.rs`, `tests/golden/**`, `tests/data/vcarve_*`
   - **Action:** Serialize R4 and `src/toolpath/*` refactors after `#82`–`#85` land, and record R0.3 global workspace formatting as **blocked** (see §6).
3. **Recent landed features on `main`:** `unified-objects-panel` (#75), `fluting` phase 1 (`OpKind::Flute`, #76), drag modifiers (#77), unified canvas snap resolver (#78), `app-setup-backup` (#79), responsive setup sheet (#80–#81).
   - **Audit gap found:** `gui/src/audit.rs::cards_in_one_language` lists 11 `OpKind` variants and omits the newly landed `OpKind::Flute`. Addressed in R1.0 characterization.

## 3. Codebase scale and hotspot inventory

299 `.rs` files across `src/`, `gui/src/`, `tests/`, `examples/` (86,402 lines; 4.83 MB). Top production hotspots:

| File | Lines | Size | Modernization owner |
|---|---:|---:|---|
| `src/shapes.rs` | 1,974 | 99.5 KB | **R1.3 Lane C** (zero `vcarve-opt` overlap) |
| `gui/src/panels/project.rs` | 1,877 | 150.3 KB | **R1.1 Lane A** (zero `vcarve-opt` overlap) |
| `gui/src/canvas/mod.rs` | 1,744 | 110.8 KB | **R1.2 Lane B** (zero `vcarve-opt` overlap) |
| `src/machines.rs` | 1,452 | 88.0 KB | **R1.3 Lane C** (zero `vcarve-opt` overlap) |
| `gui/src/objlist.rs` | 1,369 | 73.4 KB | Follow-on candidate only if needed |
| `gui/src/view3d.rs` | 1,254 | 72.4 KB | Follow-on candidate only if needed |
| `gui/src/text.rs` | 1,252 | 73.4 KB | Follow-on candidate only if needed |
| `gui/src/widgets.rs` | 1,096 | 66.1 KB | Follow-on candidate only if needed |
| `src/parts.rs` | 1,038 | 58.5 KB | R2/R3 coordination |
| `src/relief.rs` | 1,012 | 55.3 KB | R4/R5 |
| `src/toolpath/mod.rs` | 933 | 54.3 KB | **R4.3** (serialized after `vcarve-opt` #82–#85) |
| `src/model.rs` | 857 | 55.6 KB | **R2** (serial) |
| `src/document.rs` | 835 | 39.2 KB | **R3** / `extensible-architecture` (serial) |

## 4. Production safety, lints, and exceptions inventory

All four crate roots (`src/lib.rs`, `src/bin/putia-gcode.rs`, `src/bin/putia-i18n.rs`, `gui/src/main.rs`) enforce `#![deny(clippy::unwrap_used, clippy::expect_used)]` (verified by `gui/src/app_lint.rs::the_deny_attribute_covers_every_crate_root`), with `clippy.toml` allowing `.unwrap()`/`.expect()` in tests only.

### Production `.unwrap()` (8 total — all inside `src/toolpath/` under `src/lib.rs:64 #[allow(clippy::unwrap_used)]`)

| Risk | Site | Analysis & R4 action |
|---|---|---|
| **High (public API)** | `src/toolpath/mod.rs:166,170` (`to_fixed_exact`) | `pub fn to_fixed(v: f64, dec: usize)` delegates to `to_fixed_exact` which formats `{:.40}`, slices `&fp[..dec]`, indexes `fp.as_bytes()[dec]`, and parses `u128`. Safe for internal callers (`dec <= 6`, `|v| < 1e22`), but panics if a caller passes `dec >= 40` or `ip.len() + dec > 38`. Validate/clamp `dec` and eliminate `.unwrap()` in R4.1 without changing tie-breaking (half-up) or valid output. |
| **Medium** | `src/toolpath/dressup/tabs.rs:127`, `src/toolpath/geom.rs:21` | `partial_cmp(...).unwrap()` inside sort/min — panics on `NaN`. Replace with `f64::total_cmp` in R4.1. |
| **Low (internal invariant)** | `src/toolpath/dressup/corner_slow.rs:52` | `seg.x().unwrap()` / `seg.y().unwrap()` after filtering moves with finite XY. Replace with explicit `let (Some(x), Some(y))` pattern in R4.1. |
| **Low (internal invariant)** | `src/toolpath/dressup/mod.rs:203,204` | `cum.last().unwrap()` on a non-empty vec initialized with `vec![0.0]`. Track running `total: f64` directly in R4.1. |
| **Low (internal invariant)** | `src/toolpath/strategy/drill.rs:83` | `min_by(...).unwrap()` after non-empty guard. Use `total_cmp` + `let Some(...)` in R4.1. |

### Other production exceptions

- **Production `.expect()`:** **0** (enforced by `app_lint::no_expect_outside_tests`).
- **Production `panic!` / `unreachable!`:** **6**
  - `src/i18n.rs:35` and `src/post/builtin.rs:43`: compile-time embedded JSON / built-in TOML invariants (acceptable startup invariants, tested by CI).
  - `src/backup.rs:439` and `src/toolpath/dressup/corner_slow.rs:29,53,57`: `unreachable!()` on exhaustively guarded arms.
- **Production `unsafe`:** **3** — all OpenGL `glow` calls (`gui/src/about.rs:118`, `gui/src/view3d.rs:1013,1079`). None in `putiacnc-core`.
- **Lint `#[allow(...)]` attributes:** 2 crate-level style lists (`src/lib.rs:3-4`, `gui/src/main.rs:6-7`), 1 module-level `unwrap_used` (`src/lib.rs:64`), 2 `dead_code` (`src/post/manifest.rs:78`, `src/toolpath/dressup/mod.rs:27`), and 22 local `clippy::too_many_arguments` (mostly geometry/egui layout helpers).

## 5. Dependency audit (`Cargo.lock`: 507 packages / 443 unique)

- **Core (`Cargo.toml`):** 13 direct dependencies (`serde`, `serde_json`, `i_overlay 9.2.1`, `usvg 0.45.1`, `ttf-parser 0.25.1`, `visioncortex 0.9.3`, `image 0.25.10`, `rayon 1.12.0`, `boostvoronoi 0.12.1`, `sys-locale 0.3.2`, `toml 1.1.8`, `zip 9.9.0`, `rhai =1.27.0`). Pure Rust; no C/C++ build required.
- **GUI (`gui/Cargo.toml`):** `eframe 0.27.2`, `rfd 0.15.4`, `ureq 2.12.1` + `native-tls 0.2.18` (requires `libssl-dev` on Linux), `open 5.4.4`, `png 0.17.16`, `fontdb 0.23.0`, `raw-window-handle 0.6.2`, `clipboard-rs 0.3.5`, `roxmltree 0.20.0`, platform crates (`x11rb`, `wayland-client`, `winresource`, `objc 0.2.7`).
- **Notable findings (audit only — no upgrades in R0):**
  - `rhai = "=1.27.0"` is intentionally pinned for post-processor AST validation/sandbox auditing. Keep pinned.
  - Duplicate minor/major versions in lockfile: `image` (`0.24.9` + `0.25.10`), `png` (`0.17.16` + `0.18.1`), `raw-window-handle` (`0.5.2` + `0.6.2`) — driven by `eframe 0.27` ecosystem.
  - `objc 0.2.7` / `objc2 0.4` drives the macOS Rust `1.99.1` CI pin noted in `.github/workflows/ci.yml`.

## 6. R0.3 Formatting boundary decision — **Blocked (2026-12-08)**

Running `cargo fmt --all -- --check` against `0cf87c4` reports **6,678 diff hunks** across the entire workspace, including every file actively modified by open pull requests **#82–#85** (`vcarve-opt/phase-0..3`).

Per [R0.3 specification](spec.md#r03--formatting-boundary-exclusive-workspace-lane):
- A global `cargo fmt --all` commit and required workspace CI fmt check are **deferred / blocked** until `#82–#85` land or owners coordinate a rebase boundary.
- All newly created files and modules extracted in R1+ must be formatted with standard `rustfmt` (`rustfmt --check <files>`), without introducing formatting noise in files overlapping `vcarve-opt`.

## 7. Existing architectural guard tests verified

- `tests/independence.rs`: verifier/replay/crosscheck/moves independence from `toolpath`/`post` and Part/array expansion isolation.
- `tests/document_lint.rs`: no `&mut ProjectData`/`&mut ProjectFile` escape hatches on `Document`.
- `tests/opkind_cards.rs`: operation cards match `opkind` table and panels contain no `OpKind` comparisons.
- `tests/docs_links.rs`: every relative Markdown/HTML link resolves to an existing file.
- `tests/persist_lint.rs` & `tests/history_fields.rs`: persistence atomicity and history scope coverage.
- `gui/src/app_lint.rs`: `Job::spawn` thread exclusivity, no `env::var` in `app/`, `&mut App` allowlist, `#![deny(clippy::unwrap_used, clippy::expect_used)]`, `ACTIONS` exclusivity in menus/palette.
- `gui/src/disabled_lint.rs`: every disabled control carries a hover reason.
