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
| `rebrand-patiocnc` | **Open; phase 0 done, phases 1–4 implemented (10 Dec 2026), phases 5, 7 and 8 implemented (11 Dec 2026), phase 9 final visual polish and the samples' PatioCNC lettering (12 Dec 2026)** | Decisions D1–D8 locked (D4 revised in phase 5); crates, formats, UI, packaging renamed; icons, banners, social preview and product language; app styling system with brand theme and bundled fonts (phase 7); neutral surfaces, quieter controls, operation-card stripe, restrained operation colours; samples engrave PatioCNC with their goldens in an isolated commit (phase 9) | Atomic rename event; do not mix with structural refactors or global formatting. D8: phases 1–4 land right after phase 0, **before R2.1a resumes**. Phase 7 lands before phase 6 (the GitHub cutover). |

## 2. Modernization program status (R0–R6)

| Sprint / Phase | Status | Prerequisites | Overlap / Blockers | Next action |
|---|---|---|---|---|
| **R0.0** Reconcile & inventory | **Done** (`1789645`) | `main` @ `0cf87c4` | None | Complete; see `rust-engineering-foundation/phase-0-reconcile.md` |
| **R0.1** Engineering standards | **Done** (`1789645`) | R0.0 | None | Complete; `docs/engineering/*` + `AGENTS.md` updated |
| **R0.2** Baseline benchmarks | **Done** (`c73f8ff`) | R0.0 | None | Complete; `examples/bench_baseline.rs` + `baseline-metrics.json` committed |
| **R0.3** Formatting boundary | **Done** | #95 and #98 merged | No open overlapping PRs at the formatting boundary | Workspace-wide `rustfmt` with required CI enforcement. See [R0.3 phase record](../rust-engineering-foundation/phase-3-formatting.md). |
| **R0.4** Verification policy & closeout | **Done** (`c73f8ff`) | R0.0–R0.3 | None | Complete; `.github/ci/README.md` updated + deliberate lint failure detection verified |
| **R1.0** Contract freeze & characterization | **Done** (`df42a84`) | R0.0–R0.2 | Zero overlap with `vcarve-opt` | Complete; `audit.rs` `OpKind::ALL`, recursive `opkind_cards`, canvas drag/cancel tests |
| **R1.1** Project panel split (Lane A) | **Done** (`a329dea`) | R1.0 | Zero overlap with `vcarve-opt` | Complete; `gui/src/panels/project/{mod,placement,imports,operations,cards/*}.rs` |
| **R1.2** Canvas phase split (Lane B) | **Done** (`075d439`) | R1.0 | Zero overlap with `vcarve-opt` | Complete; `gui/src/canvas/{mod,interact,render}.rs` (read-only `&App` render phase) |
| **R1.3** Core module boundaries (Lane C) | **Done** (`b2b984e`) | R1.0 | Zero overlap with `vcarve-opt` | Complete; `src/shapes/*` and `src/machines/*` with stable public facades |
| **R1.4** Shared helper audit | **Done** (`b728bac`) | R1.0 | Keep `src/replay.rs` independent; `src/toolpath/mod.rs` `zt` deferred past `vcarve-opt` | Complete; `Stock::work_zero_xy` / `top_z` consolidated across GUI + `setupsheet` + `emit` |
| **R1.5** R1 integration gate & docs | **Done** (branch tip) | R1.1–R1.4 | None | Complete; `ARCHITECTURE.md`, `docs/testing.md`, devlog updated + full exact-SHA gate run |
| **R2** Typed domain model | **R2.0 done (2026-12-10, with R3.0 and extensible phase 0); R2.1a implemented** | Three-step 0–11 (done) + R0 + R1 | Coordinate `model.rs` / `opkind.rs` serially | R2.1b-core `ObjectId`, then the order in [§3](#3-architecture-roadmap-r2--r3--extensible-after-phase-0); R3.0 and extensible phase 0 are done too (the R3 row below predates them) |
| **R3** Application architecture | Ready after R2 contracts | Three-step 0–11 (done!) + `extensible-architecture` 0 | Serial over `document.rs` / `history.rs` | Execute `extensible-architecture` phase 0–1 + R3.0 use-case inventory |
| **R4** CAM engine modernization | **R4.3 implemented (merge pending, #87 integration PR); R4.0–R4.2, R4.4, R4.5 open** | R0 + `vcarve-opt` merge (#95, done) | Exclusive lane on `src/toolpath/{input,cache,pipeline,strategy/*}` until the #87 integration PR merges | After that merge: R4.1 structured diagnostics (lets locale leave the prepare key), R4.2 typed prepared state and per-kind environments, R4.3 remainder (stage timing/allocation vs R0, thread-count determinism) |
| **R5** Performance & reliability | Ready after R0.2 baseline | R0.2 | Coordinate per-lane file ownership | Profile-driven `LoopData` borrowed point iterator (Lane A) & hostile/property extensions |
| **R6** Automation & extensibility | Waiting on R2/R3/R4 | R2 + R3 + R4 | Needs stable command/diagnostic contracts | Start R6.0 CLI/JSON contract design after R3.2 |

## 3. Architecture roadmap: R2 / R3 / extensible after phase 0

Written 2026-12-10 on `main` @ `4230f55`. It is the result of the combined R2.0 / R3.0 / extensible-architecture phase 0 preparation
([`phase-0-baseline.md`](../extensible-architecture/phase-0-baseline.md); the decisions K1–K14 and M1–M15 cited below are there).
This section gives the order. Each phase's spec stays its implementation authority. Dependencies are stated per contract, so R3
does not wait for all of R2 to finish.

### 3.1 Status after phase 0

| Phase | Status | Evidence |
|---|---|---|
| R2.0 inventory and invariants | **done** (this PR) | [`rust-domain-model/phase-0-inventory.md`](../rust-domain-model/phase-0-inventory.md), [`persistence-inventory.md`](../rust-domain-model/persistence-inventory.md), `tests/arch_{ids,persistence,settings}.rs` |
| R3.0 use-case inventory | **done** (this PR) | [`rust-application-architecture/phase-0-inventory.md`](../rust-application-architecture/phase-0-inventory.md), `tests/arch_history.rs`, `tests/history_memory.rs` |
| Extensible phase 0 | **done**, with the outstanding items in its §8 (screenshots, repeated benchmark runs, `docs/legacy.md`) | [`phase-0-baseline.md`](../extensible-architecture/phase-0-baseline.md), [`phase-0-settings-registries.md`](../extensible-architecture/phase-0-settings-registries.md) |
| Every phase below | open | |

### 3.2 Order (contract-level dependencies)

```
R2.1a OperationId/LayerId ──► M3, M5 (done)     ──┐
        │                                          │
        └──► R2.1b-core ObjectId ──► Ext 1a edit vocabulary + apply ──► Ext 1b journal/scopes (M1) ──► Ext 1c gestures/saved id (M4)
                    │                                                                                     │
                    └──► R2.1c SyntheticId                  Ext 2a storage swap + pilot P1–P5 + R2.1b-sel ◄┘
                                                                     │
R2.1d ToolRole + mode enums (M6) ──► Ext 7a ──► 7b (Draw, Drill; needs #98) ──► 7c ──► 7d (needs Ext 3) ──► 7e (M15)
                                                                     │
Ext 8.0 tests/legacy.md ──► 8.1 ──► 8.2 ──► 8.3 (M10, M11, M14) ─────┤      8.4 (after #98 and 8.2), 8.5–8.7
                                                                     ▼
                                        Ext 2b/2c/2d ──► Ext 3 ──► Ext 4 ──► Ext 5 (needs 2, 3, 4) ; Ext 6 (needs 3, 4)
R3.2a commands (after 2a) ──► R3.2b generate/export revision (after #98) ──► R6.0
R2.2 geometry vocabulary: any time after R2.1b-core, serial with model.rs work, before toolpath-followup 5
Ext 9 putia-verify: after neutral types are carved out of model (F22); independent of 1–8
R4.1/4.2: after #98; consume ResolvedOp per kind from 7b on
```

### 3.3 Phase table

| Phase | Authority | Needs (contracts) | Slices | Files / ownership | Parallel restrictions | Acceptance | Merge after |
|---|---|---|---|---|---|---|---|
| **R2.1a** typed `OperationId`/`LayerId` ([implemented](../rust-domain-model/phase-1a-typed-ids.md)) | R2 spec R2.1; plan in R2.0 inventory §8 | K1, K3 | #106 and completion PR | `src/{ids,model,shapes/ops,parts,expand,multiop,op_presets,surface,deps,objects,selection,document}.rs`, mechanical GUI plumbing | no other `model.rs`/`ids.rs` migration at the same time; may run while #98 is open (rebase onto it if it merges first) | `arch_*` behavior unchanged with typed test values; wire byte-identical; `fingerprint`/`op_key` stable (pin before the change); goldens unchanged | `main` (#98 not required) |
| **R2.1a-fix** (already implemented) | M3, M5 | phase 0 | #99 | `src/history.rs` (`restore` = max for counters), `src/shapes/ops.rs` (prune `p.layers`, `active_layer`), load refusal of duplicate/zero op ids | serial with R2.1b | the characterization tests for F4/F5/F7 flipped, with the decision cited | R2.1a |
| **R2.1b-core** `ObjectId` | R2.1 | R2.1a | one PR | `ids.rs`, `model.rs` id fields, `parts.rs`, `expand.rs` (`ShapeRef`), `selection.rs` internals; `Document.sel` stays `u64` | serial over `model.rs` | as R2.1a, plus `arch_ids` | R2.1a |
| **R2.1b-sel** typed selection | R2.1, R3 | R2.1b-core, Ext 2a | inside Ext 2a | `document.rs`, about 490 GUI call lines | with Ext 2a only | GUI history and selection tests | Ext 2a |
| **R2.1c** `SyntheticId` | R2.1 | R2.1b-core | one PR | `expand.rs`, canvas render picking | no toolpath edits; #98's expansion use is read-only | no synthetic id persisted or selected (R2.0 G9) | R2.1b-core |
| **R2.1d** `ToolRole` + `dir`/`zr`/`zm`/tool-shape enums | R2.1 (part 2) | M6, K7 | role PR, then an enums PR | neutral `src/role.rs` or `model.rs`; `moves.rs`, `checks.rs`, `sim.rs`, `summary.rs`; strategies only with the R4 owner after #98 | `replay.rs` keeps its own copy (independence) | every mode tested; F10 fixed only with approval; goldens unchanged | #98 (for the strategy hunks) |
| **R2.2** geometry vocabulary | R2 spec R2.2 | R2.1b-core | small PRs | `clip`, `shapes`, `parts`, one `S = 1000.0` constant | not with toolpath-followup 5 | no precision or allocation regression | R2.1b-core |
| **Ext 1a** edit vocabulary + atomic apply | extensible §4.1, phase 1a; contract in R3.0 §5 with K2 | R2.1a, R2.1b-core | one PR | new `src/document/edit.rs` (`document.rs` → `src/document/mod.rs`) | no production `History` change; no other `document.rs` work | H1 (every change inverts, rollback, invalid ids or positions, no-op) | R2.1b-core |
| **Ext 1b** journal, footprints, scoped undo, budget | extensible 1b | Ext 1a, M1 | one PR | `src/history/` (new journal module beside today's `History`) | serial | H2 (seeded sequences), conflict and refusal tests, memory accounting vs §2 of the baseline log | Ext 1a |
| **Ext 1c** gestures + saved identity + syncs | extensible 1c | Ext 1b, M4 | one PR | `src/document/` | serial | H3 | Ext 1b |
| **Ext 2a** storage swap, private delta adapter, pilot P1–P5 | extensible 2a; R3.0 §5.4, §6 (K8) | Ext 1c, M7 | adapter PR, then pilot PR | `src/history.rs`, `src/document/`, new `src/commands.rs`, `gui/src/app/{edit,actions}.rs`, `gui/src/exportui.rs`, `gui/src/canvas/interact.rs` | exclusive on document, history and the GUI app root | every existing history test plus `arch_history` (re-pinned only with decisions); first GUI screenshots | Ext 1c |
| **Ext 2b / 2c / 2d** | extensible 2b–2d; R3.0 §6 order | Ext 2a | operations and the side-panel mega-closure (F19), then tools/layers/arrays/Parts, generators/imports/presets, gestures, perf | as in R3.0 §6 | one family per PR | adapter call count shrinks to 0; §4.4 budget or an approved revision | in order |
| **R3.2a** application commands | R3 spec R3.2; R3.0 §7 (K13) | Ext 2a | one PR | `src/commands.rs`, CLI adoption optional | | GUI and headless equivalence for P1–P5 | Ext 2a |
| **R3.2b** generate/export requests with revision | R3.2 | #98, R3.2a | one PR | `gui/src/app/{generate,files}.rs`, core request types | not while R4 is in the pipeline | stale completion and export refused; `edit_snapshot` shared | #98 |
| **Ext 3** `FieldKind`/renderer + tool registry, Offset pilot | extensible 3 (K5) | Ext 2 (the tool commits through `apply`) | one PR | `src/settings.rs`, `src/tools.rs`, GUI renderer | no card changes at the same time as 7d | E1, E2 | Ext 2c |
| **Ext 4 / 5 / 6** | extensible 4–6 (K12) | Ext 3 (and Ext 2 for 5) | per the spec | per the spec | 5 removes the `refit_fingers` frame hook (F20); 4 moves GUI-side geometry into core (F21) | E3, G1, I1 | in order |
| **Ext 7a** settings audit as tests | extensible 7a = R2.3 (K4, K6) | none (tests and metadata only) | one PR | `src/opkind.rs` (`Setting::fields`, `spec`), tests | serial with other `opkind.rs` edits | every serde key covered; mismatches in F16 pinned | `main` |
| **Ext 7b–7d** `ResolvedOp`, pilot Draw then Drill, other kinds, forms | extensible 7b–7d = R2.3 | #98 merged, 7a, R2.1d (roles) for 7c; Ext 3 for 7d | per family | new `src/opsettings.rs`; strategy leaves with the R4 owner; `OpInput.params` → `ResolvedOp` | one kind family per PR; V-carve with the V-carve owner | goldens byte-identical, cached = uncached, no strategy reads `o.p.` | #98 |
| **Ext 7e** storage decision | M15 | 7c | decision record | — | — | written decision | 7c |
| **Ext 8.0–8.7** persistence boundary | extensible 8 = R2.4; slices in the persistence inventory §6 (K10, K11) | 8.0: none; 8.3: M10, M11, M14; 8.4: #98 + 8.2; 8.5: M8 separately; 8.6: M12 | as listed | `src/persistence/{mod,compat}.rs`, `src/lib.rs`, `docs/legacy.md` | 8.4 touches toolpath (R4 owner) | L1; goldens and TX-35 untouched | 8.0 any time |
| **Ext 9** `putia-verify` | extensible 9 = R3.4 (K12) | neutral types out of `model` (`Units`, `Event`, `Xyz`, `Move`, `Motion`), `ReplayContext` | 9a–9c | `crates/`, `tests/independence.rs` → metadata check | no overlap with R5 `replay`/`verify` edits (#96) | C1 | after #96 |
| **R4** | rust-cam-modernization | #98; `ResolvedOp` per kind from 7b | per its spec | `src/toolpath/**` | exclusive toolpath lane | per its spec | #98 |
| **R6** | rust-automation | R3.2a/b, R4 diagnostics | per its spec | | | | R3.2b |

### 3.4 What can proceed while #87/#98 is being integrated

Safe now, because none of it touches `src/toolpath/**`, `stale.rs`, `cache.rs` or the R5 files:

- R2.1a (rebase its `model.rs` hunk if #98 merges first).
- Ext 7a (tests and `opkind` metadata).
- Ext 8.0 (tests, fixtures, `docs/legacy.md`).
- Bug PRs for M8 (GUI save, `gui/src/app/files.rs`) and M12 (config files) once approved.

Then R2.1b-core and Ext 1a in that order. Wait for #98: Ext 7b–7d, R2.1d strategy hunks, slice 8.4, R3.2b, R4.
