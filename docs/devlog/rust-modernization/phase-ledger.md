# Rust Modernization Program — Phase Ledger

Reconciled against `main` at `0cf87c4de446164f61d2f6f02dd9469cc87f752c` on 2026-12-08.

## 1. Existing sprints reconciled against `main`

| Sprint | Actual status on `main` | Key SHAs / PRs | Reconciliation & ownership impact |
|---|---|---|---|
| `app-architecture` | **Done (0–6)** | Merged prior to `54b9401` | `Job<T>`, `App` sub-structs (`Chrome`, `Toolpaths`, `CanvasState`, `Libraries`), `app_lint.rs` (`&mut App` allowlist, `#![deny(clippy::unwrap_used, clippy::expect_used)]`) are live. Extend them; do not recreate. |
| `toolpath-pipeline` | **Phases 0–5 done; phase 6 (Bore) open** | Merged prior to `54b9401` | `STRATEGIES`, dressups, `OpPath`, `Em::emit_op`, LRU `Cache`, `Cancel` are live. Phase 6 (Bore) remains independent feature work. |
| `three-step-workflow` | **Done (0–11)** *(devlog index was stale)* | #50 (`54b9401`), #55 (`6566103`), #59 (`24a0fff`), #60 (`7eb1db1`), #63–#65/#72/#74 (`d77ed81`) | **All 12 phases are merged on `main`!** `ids.rs`, core `Document`, three-step shell, `ACTIONS`, `opkind` settings table, Mirror-copy, Parts (`PartDef`/`PartInstance`), unified `expand`, and layer operations are live. This **unblocks** `extensible-architecture`, R2, and R3 prerequisites that previously waited on three-step phases 5–11. |
| `unified-objects-panel` | **Done (1–2)** | #75 (`0a9562e`) | Hierarchical Objects & Layers panel landed. `gui/src/objlist.rs` (1,369 lines) is stable. |
| `fluting` | **Phase 1 done; phase 3 open** | #76 (`cbafd0d`) | `OpKind::Flute` registered in `STRATEGIES`, `opkind`, and `gui/src/panels/flutecard.rs`. Must be preserved by R1.1 project panel split and R2/R4 inventories. |
| `app-setup-backup` | **Done (0–2)** | #79 (`0cf87c4`) | `src/backup.rs` and `gui/src/backup.rs` landed on `main`. |
| Canvas UX fixes | **Done** | #77 (`e50cbb3`), #78 (`46339b0`) | Single snap resolver (`gui/src/canvas/snap.rs`) and drag modifiers (`Shift` constrain, `Alt`/`Ctrl` suspend snap) are live on `main` with `snap_tests.rs`. R1.2 must preserve these exact semantics. |
| `vcarve-optimization` *(active PR stack)* | **Open PRs #82–#85** | `origin/vcarve-opt/phase-0` (`5c6db46`), `phase-1` (`4179c88`), `phase-2` (`80c4daf`), `phase-3` (`effa160`) | **Active conflict surface:** touches `src/toolpath/cache.rs`, `src/toolpath/mod.rs`, `src/toolpath/strategy/{draw,drill,flute,inlay,mod,photo,pocket,profile,relief,vcarve}.rs`, `src/toolpath/strategy/vcarve/*`, `tests/motion.rs`, `tests/golden/**`, `docs/devlog/README.md`. **Do not touch these files in parallel**, and **defer R0.3 global workspace `rustfmt`** until `#82–#85` land or rebase. |
| `extensible-architecture` | **Open (0–10)** *(unblocked)* | Spec at `4740b6b` (#54) | Owns journal/edit engine (1–2), registries & dependencies (3–6), typed operation payloads (7), persistence boundary (8), `putia-verify` crate boundary (9), extension proof (10). Previously listed as blocked on three-step 5–11; now unblocked. |
| `toolpath-architecture-followup` | **Open (0–8)** | Spec at `ad9a55b` (#56) | Owns analytical V-carve tests (0–2, coordinate with `vcarve-opt` #82–#85), strategy descriptors/context (3–4), curve primitives/import/native arcs/kernel gate (5–8). |
| `post-processors-and-machines` | **0–4c done; 5–6 open** | Shipped in v0.8.0 | Post engine, packages, TX-35, machine folders, and Rhai sandbox (`rhai = "=1.27.0"`) are live. |
| `rebrand-patiocnc` | **Open (not started)** | Spec ready | Atomic rename event; do not mix with structural refactors or global formatting. |

## 2. Modernization program status (R0–R6)

| Sprint / Phase | Status | Prerequisites | Overlap / Blockers | Next action |
|---|---|---|---|---|
| **R0.0** Reconcile & inventory | In progress | `main` @ `0cf87c4` | None | Complete baseline test evidence + exceptions inventory |
| **R0.1** Engineering standards | In progress | R0.0 | None | Land `docs/engineering/*` + `AGENTS.md` rules |
| **R0.2** Baseline benchmarks | In progress | R0.0 | None | Run `--release` `bench_baseline` + `gui::perf` and commit JSON report |
| **R0.3** Formatting boundary | **Blocked (dated 2026-12-08)** | Active PR coordination | 6,678 `rustfmt` hunks workspace-wide, overlapping active open PRs #82–#85 (`vcarve-opt/phase-0..3`) | Defer global `cargo fmt --all` commit until `#82–#85` land or owners agree to rebase; format all newly touched/split files with `rustfmt` |
| **R0.4** Verification policy & closeout | In progress | R0.0–R0.3 | None | Update `.github/ci/README.md`, test deliberate failure detection, close R0 |
| **R1.0** Contract freeze & characterization | Ready (after R0.1/R0.2) | R0.0–R0.2 | Zero overlap with `vcarve-opt` | Characterize `project.rs`, `canvas/mod.rs`, `shapes.rs`, `machines.rs`, capture screenshots |
| **R1.1** Project panel split (Lane A) | Ready (after R1.0) | R1.0 | Zero overlap with `vcarve-opt` | Split `gui/src/panels/project.rs` into `panels/project/*`; recurse subdir check in `tests/opkind_cards.rs` |
| **R1.2** Canvas phase split (Lane B) | Ready (after R1.0) | R1.0 | Zero overlap with `vcarve-opt` | Split `gui/src/canvas/mod.rs` into input/interact/render phases preserving snap/modifier semantics |
| **R1.3** Core module boundaries (Lane C) | Ready (after R1.0) | R1.0 | Zero overlap with `vcarve-opt` | Split `src/shapes.rs` and `src/machines.rs` with stable public facades |
| **R1.4** Shared helper audit | Ready (after R1.1–R1.3) | R1.1–R1.3 | Keep `src/replay.rs` independent | Consolidate `Stock::work_zero_xy` / `top_z` across GUI + `setupsheet` + `emit` |
| **R1.5** R1 integration gate | Pending | R1.1–R1.4 | None | Full CI parity + CLI + screenshots + `ARCHITECTURE.md` update |
| **R2** Typed domain model | Ready after R1 (disjoint inventory/pilot eligible) | Three-step 0–11 (done!) + R0 | Coordinate `model.rs` / `opkind.rs` serially | Start with R2.0 inventory & ID/enum pilot (`OperationId`/`LayerId`/stock enums) |
| **R3** Application architecture | Ready after R2 contracts | Three-step 0–11 (done!) + `extensible-architecture` 0 | Serial over `document.rs` / `history.rs` | Execute `extensible-architecture` phase 0–1 + R3.0 use-case inventory |
| **R4** CAM engine modernization | **Partially blocked on `vcarve-opt` #82–#85** | R0 + `vcarve-opt` merge | Direct overlap on `src/toolpath/{mod,cache,strategy/*}` | Wait for `#82–#85` integration checkpoint before touching `src/toolpath/*` |
| **R5** Performance & reliability | Ready after R0.2 baseline | R0.2 | Coordinate per-lane file ownership | Profile-driven `LoopData` borrowed point iterator (Lane A) & hostile/property extensions |
| **R6** Automation & extensibility | Waiting on R2/R3/R4 | R2 + R3 + R4 | Needs stable command/diagnostic contracts | Start R6.0 CLI/JSON contract design after R3.2 |
