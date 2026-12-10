# Phase 0 — Baseline and integration contracts (combined with R2.0 and R3.0)

2026-12-10 · branch `ai/fervent-fermi-adsqjl` · verified base `main` @ `4230f55` · no production code changed.

One assignment covered the overlapping preparation work of three specifications. Each requirement is listed once below with
the place it is answered.

- [R2.0 (typed domain model)](../rust-domain-model/spec.md)
- [R3.0 (application architecture)](../rust-application-architecture/spec.md)
- [extensible-architecture phase 0](spec.md#phase-0--baseline-and-integration-contracts-s)

The detailed inventories are separate files. This log holds what they do not:

- the verified baseline;
- the measurements and test evidence;
- the deduplicated findings;
- the contract decisions that reconcile the inventories;
- one owner per overlapping requirement;
- the maintainer decisions still open;
- what remains outstanding.

The dependency and execution roadmap is in the [phase ledger §3](../rust-modernization/phase-ledger.md#3-architecture-roadmap-r2--r3--extensible-after-phase-0).
The kickoff prompts for the next phases are in [`../rust-modernization/prompts/`](../rust-modernization/prompts/).

| Document | Covers |
|---|---|
| [`rust-domain-model/phase-0-inventory.md`](../rust-domain-model/phase-0-inventory.md) | R2.0: the whole persisted `ProjectData` tree (fields, serde, sentinels, units, invariants), coordinate frames, tool roles, duplicated state, mutation sites, the ID audit (namespaces, allocators, references, undo), type proposals with consumers, the **R2.1a pilot**, `ProjectData` dependency reduction against #98's `OpInput` |
| [`rust-domain-model/persistence-inventory.md`](../rust-domain-model/persistence-inventory.md) | R2.4 / extensible phase 8: about 50 compatibility and normalization rules classified, a format matrix per file family, today's code mapped onto the target load pipeline, ordering invariants, archived-code check, fixture gaps, slices 8.0–8.7, proposed `docs/legacy.md` rows |
| [`rust-application-architecture/phase-0-inventory.md`](../rust-application-architecture/phase-0-inventory.md) | R3.0: the exact `Document`/`History` behaviour, about 60 mutation paths classified, the bypass audit, the **typed edit journal contract** (R3.1 / extensible §4), the writer migration order and the 5-command pilot, the minimal R3.2 application API |
| [`phase-0-settings-registries.md`](phase-0-settings-registries.md) | the 52-field `OpParams` matrix, inactive values, presets, write-backs, tool roles, validation owners, **one plan for R2.3 and extensible phase 7**, `FieldSpec` = `Setting::spec()`, the registry inventory with one owner each, job contracts, the verifier boundary, the module dependency graph |
| [`phase-0-characterization.md`](phase-0-characterization.md) | every new characterization test and what it pins, the surprises it asserts, the gaps it could not test |

## 1. Baseline verified

| Item | State (checked 2026-12-10 through the GitHub API and the tree) |
|---|---|
| `main` | `4230f55`: V-carve optimization #95 merged on R1 #93 and R0 #89 |
| PR #87 (explicit computational inputs, staged pipeline) | **open, not merged**, head `2114f2e`. PR #98 (`ai/compassionate-rubin-d59iqd`) integrates it onto `4230f55` and is also open. This work read #98's `src/toolpath/input.rs` and changed none of its files. |
| PR #96 (R5 performance) | open. It owns `examples/bench_r5.rs` and `tests/r5_properties.rs`, and touches `src/parts.rs`, `src/shapes/{mod,query}.rs`, `src/replay.rs`, `src/verify.rs`. This work did not touch them or any shared benchmark file. |
| P0 (three-step 0–11, app-architecture 0–6, toolpath-pipeline 0–5) | Present in code: core `Document` with no `&mut ProjectData` accessor (`src/document.rs`, `tests/document_lint.rs`), `ids` with the reserved `EXPANDED_ID` range, `PartDef`/`PartInstance`, one `expand`, `ACTIONS`, the `OpKind`/`Setting` table, `Job<T>`, `STRATEGIES`. Extensible phase 0's prerequisite is met; the README's "blocked on three-step 5–11" is stale. |
| The saved-ID discrepancy (spec "Verify all P0 gates … resolve the saved ID discrepancy") | Resolved by tests. Shape ids round-trip exactly through every checked-in project. `sid` keeps its high-water mark through delete, undo, save and reload (`arch_ids`). The discrepancies left are not shape ids: `oid` is lowered by undo, operation and layer ids are never normalized, and `PartInstance.part` is not renumbered (findings F4–F6). |
| Toolchain / host | rustc 1.97.0 (`rust-version` 1.89), Intel Xeon @ 2.30 GHz, 4 vCPU, Linux 6.18 container |

## 2. Measurements (extensible phase 0 / acceptance row H4)

Run with `cargo test --locked --release -p putiacnc-core --test history_memory -- --ignored --nocapture`, release profile. The project is N
separate 4-point rectangles. Single-shape nudge through `Document::edit` (60 samples, 20 at 100k), then the same number of
`undo(All)` and `redo(All)`, then single-shape `edit_continuous` frames.

| shapes | edit median/p95 ms | undo median/p95 ms | redo median/p95 ms | continuous frame median/p95 ms | saved-copy ms | one snapshot (est. MiB) | retained after 60 edits (est. MiB) |
|---|---|---|---|---|---|---|---|
| 1,000 | 0.292 / 0.421 | 0.363 / 0.457 | 0.265 / 0.328 | 0.131 / 0.149 | 0.063 | 0.35 | 21.12 |
| 10,000 | 3.030 / 3.502 | 4.456 / 6.197 | 3.560 / 4.960 | 1.766 / 1.853 | 0.802 | 3.51 | 210.64 |
| 100,000 | 34.553 / 38.025 | 53.217 / 56.071 | 43.337 / 55.012 | 20.540 / 22.318 | 17.583 | 35.10 | 701.93 |

The "retained" column was measured after 20 edits at 100k (fewer samples); 60 snapshots would be about 2.1 GiB. The estimator
counts each shape's struct and its point, operation-id and name buffers. It omits allocator overhead and the fixed fields, so it
is a lower bound. `Relief::hm` and `Backdrop::img` are `Arc<str>` and are not copied, so large-blob sharing already holds in the
snapshot design. One run, no repeat statistics: treat the numbers as an order of magnitude.

What the journal must beat:

- **Latency:** the §4.4 target (single-shape apply/undo/redo p95 ≤ 5 ms at 100k) is missed by about 7–11× today. The cost is the
  whole-project clone, the two equality passes in `edit` and `fix_up` (`ids::normalize` builds a `HashSet` of every id; `ids::fresh`
  calls `all_ids`, which is O(N) per allocation).
- **Memory:** retained bytes for a fixed-size edit grow linearly with untouched shapes. The ratio 100k vs 1k is about 100×; the
  target is ≤ 1.1×.

The worker snapshot (`edit_snapshot`, an `Arc` clone per revision) and the saved comparison copy (`capture_saved_data`, 17.6 ms at
100k) are separate costs outside history. GUI generation clones the whole project again per run (`gui/src/app/generate.rs:60`)
instead of sharing `edit_snapshot()`.

**Not measured here, deliberately:** generation and pipeline timing. R0's `examples/bench_baseline.rs` and #96's
`examples/bench_r5.rs` own those. History benchmarks are journal-specific, so they live in `tests/history_memory.rs`, which no R5
file uses. The R5 owner is asked to keep it out of their harness rather than duplicate it.

## 3. Tests and gates

New tests, all passing; they pin behaviour only:

- `tests/arch_persistence.rs` (19)
- `tests/arch_ids.rs` (13)
- `tests/arch_history.rs` (19)
- `tests/arch_settings.rs` (17)
- `tests/history_memory.rs` (1, plus 1 ignored measurement)

The other new file is `scripts/modgraph.py`, a reproducible module-graph audit (`python3 -I scripts/modgraph.py . [edges.json]`).

| Gate on the final candidate (`b88262a`; the only later commit writes these results into this file) | Result |
|---|---|
| `cargo test --locked -p putiacnc-core --test arch_ids --test arch_persistence --test arch_history --test arch_settings --test history_memory` | 13 + 19 + 19 + 17 + 1 passed (1 ignored) |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` (on `b88262a`) | clean |
| `cargo test --locked --workspace --lib --bins --no-fail-fast` (on `b88262a`) | 1116 passed, 0 failed, 6 ignored |
| `cargo test --locked --workspace --test '*' --no-fail-fast` (on `b88262a`) | 433 passed, 0 failed, 11 ignored |
| `cargo test --locked --workspace --doc` (on `b88262a`) | passed (the workspace has 0 doc tests) |
| `git diff 4230f55 -- tests/data tests/golden src gui Cargo.toml Cargo.lock` | empty: no golden, fixture, production or manifest change |

There is no CLI or GUI check, because no production code changed. The real-project CLI exports and the screenshot baseline are
listed under outstanding (§8).

## 4. Findings (deduplicated across the inventories)

"Pinned" means a committed test asserts today's behaviour. "Verified" means read in code. "Inference" means not executed. The
inventory commits fixed no finding. Afterwards F1 was fixed by #100, and F2–F10 were fixed in this PR's follow-up commit, each with
the test that pinned it flipped to the new behaviour (see "Fixed after the inventory" below the table). F11–F23 stay on the roadmap.

### Safety and data loss

| # | Finding | Status | Where |
|---|---|---|---|
| F1 | **GUI Save drops the second tools.** The saved project keeps only tools named in `p.tool`. `tool2` (V-carve flat floor, inlay flat, relief roughing) and `rest` (pocket rest, relief detail) are left out. Elsewhere, or with the CLI, the program changes: "flat end mill is not in the tool list", "rest machining skipped". | **fixed** by #100 (`tests/save_tools.rs`) | persistence §1f |
| F2 | **Old positional tabs: the part is cut free and the warning disappears after one save.** | **fixed** (M9): evenly spaced tabs, note reworded (`arch_persistence::old_positional_tabs_become_evenly_spaced_tabs_…`) | persistence L-04 |
| F3 | **Scoped undo does not detect conflicts**, and repairs after undo/redo are not recorded. A Drawing undo of a mixed step overwrites later operation-only steps. A drawing undo then redo permanently loses a tab added later. | **fixed** (M1): the drawing scope refuses such a step (`arch_history::a_drawing_undo_refuses_…`, `…_would_drop_a_later_tab_is_refused`) | R3.0 §5.3 |
| F4 | **Undo lowers `oid`**, so an undone operation id is handed out again. A surviving Drawing redo can then link shapes to a different operation. | **fixed** (M3): `restore` keeps the larger `oid` (`arch_history::undo_never_lowers_the_operation_counter_…`) | R2.0 F3, §6.3 |
| F5 | **Layer ids are `max+1` and `p.layers` is not repaired after undo or load**, so an operation can silently start cutting a new layer that reused an id. | **fixed** (M3): `repair_refs` forgets missing layers (`arch_settings::a_layer_that_does_not_exist_is_forgotten_…`) | R2.0 G5 |
| F6 | **`ids::normalize` renumbers a colliding Part but not `PartInstance.part` / `PartTabPt.s`.** Load then silently deletes the Part and its instances, or drops the Part tab. | **fixed** (M10): references follow the renumbered Part or Part shape (`arch_ids`, `ids::tests`) | R2.0 §6 |
| F7 | **Duplicate or zero operation ids are never normalized.** Two operations with one id both cut the shapes linked to it. | **fixed** (M5): refused on load (`arch_history::duplicate_or_missing_operation_ids_are_refused_on_load`) | R2.0 G1 |
| F8 | **A missing operation `type` silently becomes Outside profile.** An unknown type is refused. | **fixed** (M11): refused on load (`arch_persistence`) | persistence P12 |
| F9 | **Config files that fail to parse are overwritten with defaults.** Presets live in `settings.json`, so one bad preset wipes the settings; an unreadable tool library is replaced by the starter library. | **fixed** (M12): set aside as `<name>.unreadable` with a warning (`persist::tests`) | persistence §1c–1d |
| F10 | **For an unknown `Stock.zm`, the setup sheet says "top surface" while the G-code uses height mode.** | **fixed**: the sheet decides like `Stock::top_z` (`setupsheet::tests`) | R2.0 F7 |

#### Fixed after the inventory

The maintainer decisions of §6 were applied as recommended, in one follow-up commit on this branch. Each pinned test was rewritten
to the new behaviour and says `fixed (phase-0 baseline Fn, decision Mn)`. No golden file changed.

- **F2 (M9).** `load_project` clears the manual tab list of an operation whose old positional tabs (`l` keys) could not be kept,
  so the operation falls back to evenly spaced tabs instead of cutting the part free. The note now says so. This converts an old
  value into a current one, which AGENTS.md "No legacy readers" otherwise forbids: it is the fail-safe choice for a part that
  would be cut loose, and it is flagged for review in the PR.
- **F3 (M1).** `History::next` refuses a drawing-scope step that changed both parts while a later rest-only step is still on the
  list (the Edit menu takes them back in order). `Document::step` also refuses a drawing step after which the reference repair
  would change the rest, such as dropping a later manual tab. `Document::step_refused` and `why::drawing_step` tell the toolbar
  why; the GUI shows a warning.
- **F4 (M3).** `history::restore` keeps the larger `oid`, like `sid`; `oid` left the rest half of `history::parts`.
- **F5 (M3).** `shapes::repair_refs` forgets a shape's, an operation's and the active layer reference to a layer that is gone.
- **F6 (M10).** `ids::normalize` points instances at their renumbered Part, and Part tabs at their renumbered Part shape, when no
  other Part (shape) kept the old id.
- **F7 (M5), F8 (M11).** `load_project` refuses an operation with id 0, a repeated id, and an operation without a type, naming
  the operation by its place.
- **F9 (M12).** `persist::read_config` moves an unreadable `settings.json` or `tool-libraries.json` aside to
  `<name>.unreadable` (then `-2`, ...); the app starts from the defaults and says where the file went.
- **F10.** `setupsheet::z_zero` decides like `Stock::top_z`: only `"top"` is the top surface.

### Semantics and architecture

| # | Finding | Where |
|---|---|---|
| F11 | The air-cut migration does not reach CAM. `job.air` is cleared on load, but 11 production sites still read it (`toolpath`, `cache`, `summary`, `setupsheet`), and #98 carries it into `OpEnv.air`. It is live only for projects built in code. | persistence C01; R2.0 C9 |
| F12 | `ProjectFile.v` is written and never read, so there is no project version policy. Unknown keys are dropped on save everywhere except `post.toml` (pinned). | persistence §2 |
| F13 | `add_operation` clones the last operation's params into new operations of any kind: `tab_pts`, `piece`, `surf`, pen and clearing settings (pinned). Two foreign settings still change output: `w_leave` on On-line profiles, and `flat` in `prepare_cut` (verified; inference for the output effect). | settings §1.2 |
| F14 | Every inactive field is in the cache key, on `main` and in #98. Over-invalidation only. | settings §1.2 |
| F15 | The GUI writes resolved values into the document. The relief depth is written while its card is drawn (`operations.rs:587`), and multi-edit sets `dMan` on every operation. | settings §1.4 |
| F16 | Four settings vocabularies disagree: `opkind::Setting`, `multiop::Field`, `changes::SETTINGS` (15 keys missing) and the strategy literals. | settings §1.6 |
| F17 | The tool-slot role (main/second/detail) depends on the kind and is rebuilt in at least 7 places in 4 encodings. `ToolRole` must live in a neutral module, because `moves`/`replay` may not import `toolpath`. | R2.0 §3 |
| F18 | Dirty is a flag: undo/redo always set it, even back at the saved data (pinned). A sync made during a drag becomes part of the drag's step (pinned). | R3.0 §5.3 |
| F19 | The whole side panel writes raw fields inside one per-frame `edit_continuous` closure (`gui/src/panels/project/mod.rs:287-334`), so discrete operation actions can merge into an open typing gesture. This is the largest writer-migration item. | R3.0 §3 |
| F20 | Esc does not cancel a canvas drag. `refit_fingers` runs from the frame loop and re-applies right after Ctrl+Z of a thickness change. Generation has no revision check; it is safe only because one job slot is replaced. | R3.0 §3, settings §3.3 |
| F21 | GUI-side code decides geometry or G-code, against AGENTS.md "core logic in `src/`": box depth `t+0.2` and layout, nest hole classification, align math, import placement, finger refit, text shadow. | settings §5 |
| F22 | Module graph: 70 core modules, 261 production edges. One strongly connected group spans 31 modules, including `model`, `opkind`, `post` and `toolpath`, with 19 two-way pairs. The edges that block any split below CAM are `model → post` (`model.rs:393-414`) and `opkind → toolpath` (`opkind.rs:426`). The verifier is independent only for direct imports: `crosscheck → program → model::Units → model → post` and `replay → dwell_p_seconds → post`. `tests/independence.rs` checks direct paths only. | settings §3.4, §4 |
| F23 | The CLI edits a raw `ProjectData`, not `Document`. That is legitimate under A1, but it contradicts the doc comment at `document.rs:7-8`. | R3.0 §4 |

## 5. Contract decisions (coordinator, binding for the next phases unless the maintainer overrides)

These reconcile the four inventories. Where they disagreed, the decision below wins, and the inventory text is superseded on that
point.

| # | Decision | Reconciles |
|---|---|---|
| K1 | **One name per id family: `ObjectId`** (shapes, Parts, Part shapes, instances share one namespace), `OperationId`, `LayerId`, plus a separate `SyntheticId` for expansion. Extensible §4.1's `ShapeId` means `ObjectId`. | R2.1 vs extensible §4.1 |
| K2 | **The journal uses the R2.1 newtypes, not aliases.** R3.0 §5.1 sketches `pub type OpId = i64` aliases; those are dropped. The edit engine (extensible 1a) starts after R2.1a (`OperationId`, `LayerId`) and R2.1b-core (the `ObjectId` type and model fields, with `Document.sel` still `BTreeSet<u64>`). Typed selection (R2.1b-sel) is done with writer migration 2a. | R3.0 §5.1 vs R2.0 §8 |
| K3 | Ids keep their integer widths and wire forms: `i64` for operations and layers, `u64` for objects, through `#[serde(transparent)]`. JSON, history fingerprints and cache-key bytes stay identical. Wire 0 = absence is mapped at the serde adapter (`Option<OperationId>`). `LayerId::FIRST` (0) is a real layer. | R2.0 §8 |
| K4 | **The flat `OpParams` stays the single persisted and editable store.** It already preserves inactive values, which is what extensible §5.2's "draft" asks for. Typed payloads come in as a validated `ResolvedOp` view, built once per generation input, which replaces `params: OpParams` inside #98's `OpInput`. Changing the stored representation is gate 7e, a maintainer decision. | R2.3 vs extensible §5.2 |
| K5 | **One settings vocabulary:** `FieldSpec` is `Setting::spec()`, and `Setting` is the operation field key. Tool parameters (phase 3) use the same `FieldKind` and renderer with their own keys. Phase 3 lands `FieldKind` and the renderer (Offset pilot); 7d reuses them. | extensible §5.1 vs `opkind` |
| K6 | **Typed-payload pilot: Draw, then Drill.** Draw owns 5 exclusive fields and skips `prepare_cut`. Drill forces `CommonCutSettings`. The R2.3 spec's example "Drill or Profile" is narrowed to this. | R2.3 vs extensible 7a |
| K7 | **The tool-role mapping moves into 7c** as `ToolRoles`, replacing `second_tool`/`detail_tool`/`flat_mill` and the cache-key tuple. The neutral `ToolRole` enum (R2.1d) comes first, in `model` or a new neutral module, never under `toolpath`. | R2.1 vs R2.3 vs R4 |
| K8 | **One history system throughout.** Phase 1 builds the engine headless with production `History` untouched. Phase 2a swaps storage to journal entries, and `Document::edit`/`edit_continuous` become the *private* delta adapter: the transient `before` clone is diffed into `Vec<Change>`, and only the inverse is retained. There is no public `edit_raw`; the adapter call sites shrink under a lint to 0 by the end of phase 2. | extensible §4.1 vs R3.1 |
| K9 | **Saved state becomes a content identity** (`part_fingerprints` at save/open), introduced in phase 1c. It changes behaviour, so it is gated on decision M4. Until then, the flag semantics are pinned. | extensible §4.2 vs today |
| K10 | **Target load pipeline:** decode → identify (sniff today, a version policy later) → migrate supported historical shapes (`persistence::compat`, every rule tagged `compat(L-xx)`) → `validate_and_normalize` (`ids::normalize` then `repair_refs`, in that order) → domain. Save goes through a core `to_wire` (name from the file stem, tool pruning moved out of the GUI) and the existing `persist::write_atomic`. There is one public loader, and `load_project` keeps its signature. | R2.4 vs extensible §8 |
| K11 | **What counts as legacy.** These are current format, not legacy: the scalar/array `op` encoding, id normalization, reference repair, optional-field defaults, `.putiacnc`/`.json` names. These are the only historical rules: air-cut (L-01), the dialect machine copy (L-02), unreferenced posts (L-03), old positional tabs (L-04), `machines.json` (L-05), the `ops` alias (L-07, under review), workspace keys (L-15), and the tool `sys` fill (L-17). | persistence §1 |
| K12 | **One owner per registry, and R3.3 adds only integration:** tool and canvas registries (extensible 3–4), generators (5), importers and checks (6), and the `putia-verify` crate (9). The verifier extraction first needs neutral `Units`/`Event`/`Xyz`/`Move`/`Motion` types and a caller-built `ReplayContext`. A metadata graph check must replace the direct-path-only `tests/independence.rs`. | R3.3 vs extensible 3–6, 9 |
| K13 | **Application API (R3.2):** typed free functions in a core `src/commands.rs` over `&mut Document`, returning `Outcome { value, changed, revision }`, plus core `GenerateRequest`/`ExportRequest` carrying the revision and an `Arc` snapshot. `ACTIONS` stays the only GUI action and shortcut source, and `Job<T>` stays GUI-side. No event bus, no dependency injection, no plugin runtime. | R3.2 |
| K14 | **Narrow read views, one resolution layer.** #98's `toolpath::input` is the CAM resolution layer. The non-CAM readers (`sim`, `summary`, `setupsheet`, `split`, `checks`) get borrowed projections in core (stock zero, `ToolRoles`, operation shapes, `machine_of` moved to `machines`) that `input::resolve` also calls. Rejected: a copying `ProjectView` struct, a second resolved-settings type beside `OpInput`, and any CAM view used by the verifier or replay. | R2.0 §9 vs #98 |

## 6. One owner per overlapping requirement

| Requirement | Owner (implements) | Contributes contracts or tests only |
|---|---|---|
| Typed ids `OperationId`/`LayerId`/`ObjectId`/`SyntheticId`, `ToolRole`, mode enums | **R2.1** (a, a-fix, b-core, b-sel, c, d) | extensible 1–2 (consume), R4 (`ToolRole` in strategies) |
| Edit engine, journal, gestures, saved identity | **extensible 1** (= R3.1) | R3.0 contract (this log, K2/K8/K9) |
| Writer migration, snapshot retirement | **extensible 2** (= R3.1) | R3.2 commands (pilot P1–P5) |
| Geometry vocabulary | **R2.2** | toolpath-followup 5–8 own the curves |
| Settings `FieldKind`/renderer, tool registry | **extensible 3** | R3.3 integration |
| Tool host, canvas tools, overlays | **extensible 4** | |
| Dependency generators (fingers refit out of the frame loop) | **extensible 5** | |
| Importers, import passes, checks | **extensible 6** | |
| Typed operation payloads, `ResolvedOp`, form reuse | **extensible 7 = R2.3**: one assignment, slices 7a–7e | R4 consumes `ResolvedOp` in `OpInput` |
| Persistence boundary, compat, `docs/legacy.md` | **extensible 8 = R2.4**: slices 8.0–8.7 | |
| `putia-verify` crate, graph check | **extensible 9 = R3.4** | R5 independence tests |
| Application command/query API | **R3.2** | extensible 2 (commands call `apply`) |
| Generation/export job revision contract | **R3.2b** | R4 (pipeline), toolpath-followup |
| Resolved strategy contracts, typed prepared state | **R4** | R2.3 view (K4) |
| External CLI/JSON automation | **R6** | R3.2 API |
| Performance harnesses | **R5** | history benchmark here (`tests/history_memory.rs`) |

## 7. Maintainer decisions needed

Each item below is a behaviour change, a format change, or both. Only the items marked "blocks" stop the next slice.

| # | Decision | Recommendation | Blocks |
|---|---|---|---|
| M1 | When a scoped undo conflicts with later edits: refuse with a reason and offer global undo (spec), or keep today's silent overwrite and repair (F3) | refuse | extensible 1b |
| M2 | Should Esc cancel a canvas drag (restore the pre-drag state, no history step)? | yes, as a named UX change in 2c | extensible 2c only |
| M3 | Make the counters monotonic (`oid`, and layer/array/group ids, like `sid`), and have `repair_refs` prune `p.layers` and reset a dangling `active_layer` (F4, F5) | yes. The layer counter needs no new persisted field if `repair_refs` prunes. | R2.1a-fix (the pilot itself does not need it) |
| M4 | Dirty by content identity, so undoing back to the saved data counts as clean (F18) | yes | extensible 1c |
| M5 | Duplicate or zero operation ids on load: keep, renumber, or refuse (F7) | refuse with a message naming the operation (fail closed) | R2.1a-fix |
| M6 | String modes as enums: preserve unknown strings verbatim on re-save, or canonicalize them | preserve (no wire change) | R2.1d |
| M7 | Should `edit` prune the selection the way undo does? | yes | extensible 2a |
| M8 | Fix F1 (keep `tool2`/`rest` tools on save) | yes, urgent. Saved bytes change for affected projects. | none (independent bug PR) |
| M9 | F2: fail closed on old positional tabs (refuse to export until tabs are placed again), or keep the warning persistent | fail closed | slice 8.2 |
| M10 | F6: renumber `PartInstance.part`/`PartTabPt.s` together with the Part | yes | slice 8.3 |
| M11 | F8: refuse a missing operation `type` like an unknown one | yes | slice 8.3 |
| M12 | F9: keep an unparsable config file aside and warn, instead of overwriting it | yes | slice 8.6 |
| M13 | F13: should `add_operation` stop inheriting cross-kind settings? | stop for kind-exclusive fields | 7a characterization, then 7b |
| M14 | Project version policy (`v`): refuse newer files, or keep reading them | refuse newer, read older per the compat list | slice 8.3 |
| M15 | Gate 7e: keep the flat `OpParams` store, or move to a tagged payload | decide after 7c, on evidence | 7e |

## 8. Outstanding (not done in this phase, stated plainly)

| Item | Why | Next owner |
|---|---|---|
| Baseline GUI screenshots of representative tools and cards (extensible phase 0 checklist) | Not captured: no GUI change in this phase, and Xvfb capture needs `libxkbcommon-x11-0`, which was not checked here. Capture them at the first phase that touches the GUI (2a or 3). | extensible 2a / 3 |
| History benchmark with repeated runs and p95 over several processes | One run recorded (§2). The §4.4 numbers are a baseline, not a budget. | extensible 1b / 2d |
| `docs/legacy.md` | Rows are proposed (persistence inventory §6). The file is phase 8's deliverable (slice 8.0), so it is not written here to avoid a second authority. | extensible 8.0 |
| Persistence fixture gaps G1–G13 that need new fixture files, among them the air-cut initial safe-Z check (F11) | Need a reviewed fixture under `tests/fixtures/` | extensible 8.0 |
| GUI-only characterization: kind-change combo follow-ups, Part edit sessions, `write_project` pruning (F1), canvas Esc, `refit_fingers` | GUI-side or needs a GUI rig | extensible 2a, slice 8.5 |
| Gesture cancel | There is no cancel API to characterize; the only behaviour is net-zero return (covered by `document.rs` unit tests) | extensible 1c |
| Real-project CLI export check | Not run: no production change in this PR | first production PR |
| Comments citing browser-app parity (`model.rs:1-3`, `toollib.rs:68`, `machines/mod.rs:184`) | Stale history comments. Left alone to keep this PR free of production-file edits. | the next PR that edits those files |

## 9. Parallel-work rules learned here

- PR #98 also edits `docs/devlog/README.md`, `phase-ledger.md` and `ARCHITECTURE.md`. This PR changes only lines #98 does not
  touch, so either can merge first.
- No production file is touched until #98 merges, except by R2.1a. R2.1a may proceed while #98 is open: it touches `model.rs`,
  `ids.rs`, `shapes/ops.rs`, `parts.rs`, `expand.rs` and `multiop.rs`; #98 touches `model.rs` too, in `Limits`/`Machine::hold`.
  Rebase R2.1a after #98 or coordinate the `model.rs` hunk. Phase 7b/7c (`OpInput.params`) waits for #98.
