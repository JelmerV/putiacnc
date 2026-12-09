# Rust Modernization Program — Phase Ledger

Reconciled against `main` at `0cf87c4de446164f61d2f6f02dd9469cc87f752c` on 2026-12-08.

**Update 2026-12-09 (later):** the V-carve integration merged as #95 (`main` @ `4230f55`). PR #87 (explicit computational inputs and the staged pipeline) is integrated onto it in one replacement PR ([`phase-4c-vcarve-integration.md`](../toolpath-architecture-followup/phase-4c-vcarve-integration.md)); merge pending. R4.3 is implemented by it (pending merge); R4.0–R4.2, R4.4 and R4.5 are open.

**Update 2026-12-09:** the `vcarve-optimization` stack (#82–#85, #88, #91, #92, #94) is replaced by one integration branch cut from `main` at `1082740` (after R0 #89 and R1 #93), carrying phases 0–6, the stabilization and the final correctness pass ([`phase-6-final-correctness.md`](../vcarve-optimization/phase-6-final-correctness.md)). The rows below that wait on `#82–#85` now wait on that one PR.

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
| `vcarve-optimization` *(one integration PR)* | **Merged** | #95 (`4230f55`), replacing #82–#85, #88, #91, #92, #94 | PR #87's conflicts (`stale.rs`, `toolpath/mod.rs`, `strategy/vcarve.rs`) and semantic overlaps are resolved in the #87 integration PR ([phase 4c](../toolpath-architecture-followup/phase-4c-vcarve-integration.md)). |
| `extensible-architecture` | **Open (0–10)** *(unblocked)* | Spec at `4740b6b` (#54) | Owns journal/edit engine (1–2), registries & dependencies (3–6), typed operation payloads (7), persistence boundary (8), `putia-verify` crate boundary (9), extension proof (10). Previously listed as blocked on three-step 5–11; now unblocked. |
| `toolpath-architecture-followup` | **Open; phases 4, 4b, 4c implemented, merge pending** | Spec at `ad9a55b` (#56); #87 → integration PR | Owns analytical V-carve tests (0–2), strategy descriptors/context (3–4: restricted context and input hardening implemented by #87, integrated with #95 in phase 4c), curve primitives/import/native arcs/kernel gate (5–8). |
| `post-processors-and-machines` | **0–4c done; 5–6 open** | Shipped in v0.8.0 | Post engine, packages, TX-35, machine folders, and Rhai sandbox (`rhai = "=1.27.0"`) are live. |
| `rebrand-patiocnc` | **Open (not started)** | Spec ready | Atomic rename event; do not mix with structural refactors or global formatting. |

## 2. Modernization program status (R0–R6)

| Sprint / Phase | Status | Prerequisites | Overlap / Blockers | Next action |
|---|---|---|---|---|
| **R0.0** Reconcile & inventory | **Done** (`1789645`) | `main` @ `0cf87c4` | None | Complete; see `rust-engineering-foundation/phase-0-reconcile.md` |
| **R0.1** Engineering standards | **Done** (`1789645`) | R0.0 | None | Complete; `docs/engineering/*` + `AGENTS.md` updated |
| **R0.2** Baseline benchmarks | **Done** (`c73f8ff`) | R0.0 | None | Complete; `examples/bench_baseline.rs` + `baseline-metrics.json` committed |
| **R0.3** Formatting boundary | **Blocked (dated 2026-12-08)** | Active PR coordination | 6,678 `rustfmt` hunks workspace-wide; the V-carve PR (#95) has landed, the #87 integration PR is still open over `src/toolpath/*` | Run the global `cargo fmt --all` commit after the #87 integration PR merges; all newly touched/split files formatted with `rustfmt` |
| **R0.4** Verification policy & closeout | **Done** (`c73f8ff`) | R0.0–R0.3 | None | Complete; `.github/ci/README.md` updated + deliberate lint failure detection verified |
| **R1.0** Contract freeze & characterization | **Done** (`df42a84`) | R0.0–R0.2 | Zero overlap with `vcarve-opt` | Complete; `audit.rs` `OpKind::ALL`, recursive `opkind_cards`, canvas drag/cancel tests |
| **R1.1** Project panel split (Lane A) | **Done** (`a329dea`) | R1.0 | Zero overlap with `vcarve-opt` | Complete; `gui/src/panels/project/{mod,placement,imports,operations,cards/*}.rs` |
| **R1.2** Canvas phase split (Lane B) | **Done** (`075d439`) | R1.0 | Zero overlap with `vcarve-opt` | Complete; `gui/src/canvas/{mod,interact,render}.rs` (read-only `&App` render phase) |
| **R1.3** Core module boundaries (Lane C) | **Done** (`b2b984e`) | R1.0 | Zero overlap with `vcarve-opt` | Complete; `src/shapes/*` and `src/machines/*` with stable public facades |
| **R1.4** Shared helper audit | **Done** (`b728bac`) | R1.0 | Keep `src/replay.rs` independent; `src/toolpath/mod.rs` `zt` deferred past `vcarve-opt` | Complete; `Stock::work_zero_xy` / `top_z` consolidated across GUI + `setupsheet` + `emit` |
| **R1.5** R1 integration gate & docs | **Done** (branch tip) | R1.1–R1.4 | None | Complete; `ARCHITECTURE.md`, `docs/testing.md`, devlog updated + full exact-SHA gate run |
| **R2** Typed domain model | **Next ready** | Three-step 0–11 (done) + R0 + R1 | Coordinate `model.rs` / `opkind.rs` serially | Start with R2.0 field/ID/invariant inventory & R2.1a `OperationId`/`LayerId` pilot |
| **R3** Application architecture | Ready after R2 contracts | Three-step 0–11 (done!) + `extensible-architecture` 0 | Serial over `document.rs` / `history.rs` | Execute `extensible-architecture` phase 0–1 + R3.0 use-case inventory |
| **R4** CAM engine modernization | **R4.3 implemented (merge pending, #87 integration PR); R4.0–R4.2, R4.4, R4.5 open** | R0 + `vcarve-opt` merge (#95, done) | Exclusive lane on `src/toolpath/{input,cache,pipeline,strategy/*}` until the #87 integration PR merges | After that merge: R4.1 structured diagnostics (lets locale leave the prepare key), R4.2 typed prepared state and per-kind environments, R4.3 remainder (stage timing/allocation vs R0, thread-count determinism) |
| **R5** Performance & reliability | Ready after R0.2 baseline | R0.2 | Coordinate per-lane file ownership | Profile-driven `LoopData` borrowed point iterator (Lane A) & hostile/property extensions |
| **R6** Automation & extensibility | Waiting on R2/R3/R4 | R2 + R3 + R4 | Needs stable command/diagnostic contracts | Start R6.0 CLI/JSON contract design after R3.2 |
