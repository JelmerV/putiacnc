# Devlog: extensible architecture

Making PutiaCNC inexpensive to extend without inventing a second architecture. Instead of whole-project undo snapshots,
the document records reversible typed edits in a journal; instead of hand-wired menus, dialogs and frame callbacks, tools,
canvas tools, importers, generators, checks and overlays declare themselves in ordered compile-time registries; instead of a
frame hook refitting parametric designs, a generator runs from its declared dependencies inside one undoable edit. Typed
per-kind operation settings replace the flat `OpParams` payload, existing format-compatibility policy moves to the
persistence boundary, and one required crate boundary (`putia-verify` reading G-code independently) is enforced by the
dependency graph. It builds on the strategy/post registries, `Job<T>`, `ToolWindows` and the three-step `Document`, and
replaces none of them.

**Status: phase 0 done (2026-12-10), together with R2.0 and R3.0;** see [phase-0-baseline.md](phase-0-baseline.md). The P0
prerequisites are met: three-step 0–11, app-architecture 0–6 and toolpath-pipeline 0–5 are all on `main`. The order of the
phases, and which R2 typed-id slices they need, is in the [phase ledger §3](../rust-modernization/phase-ledger.md#3-architecture-roadmap-r2--r3--extensible-after-phase-0).
Phase 7 is the same assignment as R2.3, phase 8 is R2.4 and phase 9 is R3.4. See the spec's §2 and §12: one phase per session, no
concurrent agents on `Document`, history, the model or settings serialization.

Prerequisites (see [spec §2](spec.md#2-preconditions-and-sequencing)):
- [three-step-workflow](../three-step-workflow/README.md) phases 5–11 (**open**; phases 0–4 done: #50, #55, #59);
- [app-architecture](../app-architecture/README.md) 0–6 and [toolpath-pipeline](../toolpath-pipeline/README.md) 0–5 (**done**).

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| 0: baseline | verify P0 on merged main, inventory every edit/history/tool/generator/importer/setting path, baseline fixtures and history benchmarks, dependency cycle audit, this folder | this PR ([log](phase-0-baseline.md)) | existing CI green, measurements reproducible, no production behavior change | done (outstanding: screenshots, repeated benchmark runs, `docs/legacy.md`, see log §8) |
| 1: edit engine | `src/edit.rs`: typed changes, preconditions, inverse construction, validation and rollback; journal entries, scope conflicts, budget, redo rules; gesture coalescing and save/sync semantics | | new core engine tested, no change to GUI history yet, no public raw mutable document API | open |
| 2: migrate writers | journal behind `Document`; migrate shapes, operations, tabs, tools/machine, layers/groups, arrays, Parts, generators, imports, presets and gestures; delete retained snapshots and the temporary adapter | | existing scope/gesture/GUI tests and G-code goldens pass; release budget met; no whole-project snapshots in history | open |
| 3: settings pilot | typed `FieldSpec`/values with a common egui renderer beside phase 5's `Setting` table; object-safe tool contract and ordered registry; Offset as pilot | | Offset identical in GUI and headless; no new `App` field or frame/menu branch | open |
| 4: tool host | `ToolHost` and dialog shell; port combine, alignment, cleanup, corners, array/nest, fingers/box, text, surface, relief; canvas tool and overlay registries | | tool/canvas tests and stage screenshots pass; a new tool needs only its module, registration and tests | open |
| 5: generators | generator registry and dependency index; port `refit_fingers` headless; stock-thickness refit in one undoable command; no idle-frame regeneration | | headless stock-thickness test, undo restores stock and geometry, redo does not rerun the generator, goldens unchanged | open |
| 6: importers | SVG/DXF, bitmap and STL/OBJ importers, import passes, drawing/CAM checks as registry entries over the existing adapters | | same imports and diagnostics as baseline; a new importer needs only its module and registration | open |
| 7: typed payloads | audit `OpParams`, then typed per-kind payloads (Drill/Draw first, then profile/pocket, V-carve/inlay/plug, relief/photo) on the existing flat wire format and `OpKind` | | fixtures round-trip with stable wire keys, exhaustive settings coverage, goldens pass | open |
| 8: persistence | `docs/legacy.md` inventory; compatibility detection into one persistence boundary; consolidate serde adapters; no legacy reader | | every supported fixture loads/saves with the same G-code and diagnostics; TX-35 untouched | open |
| 9: crates | neutral reader types and a `putia-verify` crate; metadata-graph rules with negative tests; measured build times | | `putia-verify` cannot compile against post/CAM/facade; read-back and goldens pass | open |
| 10: proof | slotfit pilot as a fixture-based, opt-in extension; `docs/extensions.md` with one example per extension point; remove transition shims | | pilot added by modules and registrations only; full CI, CLI smoke and UI verification pass | open |

Next:
- phase 1a, after R2.1a and R2.1b-core ([kickoff](../rust-modernization/prompts/next-extensible-1a-edit-engine.md));
- in parallel with it, the test-only slices 7a ([kickoff](../rust-modernization/prompts/next-extensible-7a-settings-audit.md)) and
  8.0 ([kickoff](../rust-modernization/prompts/next-extensible-8.0-persistence-tests.md)).

Decisions M1–M15 are in [phase-0-baseline.md §7](phase-0-baseline.md#7-maintainer-decisions-needed).

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 2026-12-03 | spec | Typed reversible change journal; no retained whole-project undo snapshots | Snapshot memory and diff cost grow with the project; "Risks and decisions" in the spec |
| 2026-12-03 | spec | Compile-time registries (static slices or builder functions), no runtime discovery | No new dependency, no runtime plugin surface; explicit ordering and duplicate-ID checks |
| 2026-12-03 | spec | Consume the three-step `Document`, IDs, action catalogue and `OpKind`; do not build parallel ones | One document, one ID space, one settings table |
| 2026-12-03 | spec | Required crate boundary is the independent G-code reader only; other splits optional | Measured value required before a split; avoid a ten-crate rewrite |
| 2026-12-03 | spec | Keep the no-legacy-reader policy; isolate existing compatibility decisions instead | `AGENTS.md` rejects old readers; a feature flag or migration utility needs separate approval |

## Where the code lives

The paths below are the planned locations named in the spec; phase 0 confirms them against the merged code.

| Path | What |
|---|---|
| `src/edit.rs` (or `src/document/edit.rs`) | typed changes, inverses, validation, rollback |
| `src/history.rs` → `src/history/` | journal entries, scope conflicts, budgets, redo |
| `src/tools.rs` | object-safe tool contract and ordered registry |
| `src/generators.rs` | generator registry and dependency index |
| `src/importers.rs` | importer and import-pass registries |
| `src/checks.rs` (exists) | today's drawing/CAM checks; gains the stage-tagged registry |
| `src/settings.rs` (`FieldSpec`) | typed settings values and validators beside `OpKind`/`Setting` |
| `tests/tools.rs`, `tests/settings.rs` | the acceptance tests E2 and S1 in spec §10 |
| `crates/putia-verify` | independent G-code reader; today `verify`/`crosscheck` live in the core |
| `gui/src/app/tools/` | `ToolHost`, dialog shell, canvas tool and overlay registries |
| `docs/extensions.md`, `docs/legacy.md` | extension examples; compatibility inventory |

## Open problems carried forward

- Phase 0 verified `4230f55` (the spec's baseline refs predate #50).
- Inactive-setting retention on a kind switch: today only the three profile sides switch kind, and only `p.kind` is written, so
  every other value is kept. Values leak instead through `add_operation`, which clones the last operation's params (M13). Phase 7
  keeps the flat store as the retained draft (K4).
