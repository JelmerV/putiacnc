# R3 — Application architecture and command contracts — Design Specification

2026-12-07 · proposed · baseline `0cf87c4de446164f61d2f6f02dd9469cc87f752c` · see the [program specification](../rust-modernization/spec.md) for shared contracts, dependency gates and execution rules.

## Summary and ownership

Make document mutations and headless workflows accessible through a single application boundary while retaining the existing `Document`, `History`, action registry and Jobs. This sprint is an integration addendum to `extensible-architecture` phases 1–6, 9–10; those phases remain implementation authority. Do not implement a parallel journal or tool host. Confirm applicable three-step phases, R2 IDs/settings contracts and owner phase ledger first. R1 GUI restructuring may proceed on disjoint paths but must not introduce new competing mutation interfaces.

## R3.0 — Application use-case inventory

Map mutation sites and user workflows across `src/document.rs`, `history.rs`, `changes.rs`, `selection.rs`, `workflow.rs`, `gui/src/app/{actions,edit,files,part_edit,generate,session}.rs`, canvas, panels and CLI. Classify persisted edits, transient view/selection state, library synchronization, scratch/preview edits, generation requests and export. Define which actions are undoable and which are not. Reuse existing drawing/all scopes and atomic compound edits. Test current undo/redo conflict/refusal behavior before changing storage. No blanket conversion of view state to commands.

## R3.1 — Typed edit journal (extensible phases 1–2)

Extend the existing Document transaction entry point with typed reversible edits as specified by the owner. Commands describe intent; journal entries describe concrete forward/inverse mutations, not GUI callbacks. Apply validated compound edits atomically; on failure state/history/dirty/revision must not partially change. Make dependent generator updates part of the originating edit. Preserve stable IDs (including allocator high-water mark), undo/redo scope, coalescing for continuous drags, and saved-state semantics. Do not serialize a full project per edit indefinitely. Measure memory and latency against R0; only retire existing snapshot storage after all supported writers migrate and equivalence is demonstrated. Do not regress large image/relief handling; reuse shared payloads and bounded history budgets. Preserve current document scratch/session behavior and expose explicit begin/update/commit/cancel where useful. Test inverse operations, nested/compound edit rollback, conflict-aware scoped undo, branch redo invalidation, selection/remap, saved-state fingerprint, session restore and repeated edits. Gate: no unrestricted persistent mutation bypass and no competing history systems.

## R3.2 — Shared application API (new integration contract)

Define a narrow core-facing API using typed commands and queries over the existing Document. Example only:

```rust
struct CommandOutcome { revision: DocumentRevision, changed: Changed }
fn execute(&mut self, command: DocumentCommand)
    -> Result<CommandOutcome, CommandError>;
fn query(&self, query: DocumentQuery) -> Result<QueryResult, QueryError>;
```

Use typed request/response methods instead of a giant enum if clearer. Distinguish application use cases from reversible edits; `Generate`/`Export` are jobs/requests, not undo entries. Queries are read-only and do not silently mutate or generate. Generation consumes an immutable document snapshot/revision and cancellation token. Completion contains revision and result; stale completion cannot replace newer output or export. Export captures the requested current revision and fails on stale/cancelled/invalid output, preserves machine/post/rack settings, and reports diagnostics. Keep GUI dialogs, path picking, window state, interaction state, OS notifications and rendering outside core. A headless adapter must not link egui. Start with create/transform/delete geometry, assign/update operation, generation and export; use actual existing APIs where sufficient. Do not add a daemon, event bus or generic DI container.

## R3.3 — Registries and dependencies (extensible phases 3–6)

Use existing action catalogue as the only GUI action metadata/shortcut source. Add or complete tool/canvas/importer/generator/check/overlay registry contracts in existing owner phases. A registry describes extension identity, supported input, settings, validation, invocation and diagnostics; static registration first. Keep extension interfaces narrow, explicit, testable and synchronous unless background jobs are required. Separate pure domain actions from GUI adapters. Maintain one settings schema (`OpKind` or common setting vocabulary as appropriate). Dependency-driven parametric updates (finger joints, text, Parts and future generators) occur deterministically in the originating edit, not frame callbacks. Define dependency identity, change detection, cycle refusal, bounded recomputation and rollback on failure. Preserve authoritative geometry, shared arrays/Parts expansion and provenance; do not create new parallel geometry. Add a generator pilot with edit/undo/cache tests and an importer pilot with invalid input diagnostics. One new tool should require registration, implementation, tests and translations, not unrelated switches. Extension examples must be maintained as tests or realistic fixtures, not unused demos.

## R3.4 — Compile-time boundaries and extension proof (extensible phases 9–10)

First extract independent G-code reader/verification where the owner spec requires it. Design minimal neutral records/adapter contracts; no dependency from verifier back to generator/post or reuse of their parsing/coordinate logic. Keep existing independence tests, then add a workspace dependency check that fails on a forbidden edge. Consider further crates only when a dependency/distribution boundary is demonstrated (e.g. no GUI or OS deps for headless core). No circular dependencies or duplicated domain model. Benchmark build/runtime overhead. Demonstrate one new operation or tool/importer pilot through the same command/registration contracts; do not invent a speculative plug-in runtime.

## Roadmap and verification

| Phase | Owner/gate |
|---|---|
| 0 | Mutation/use-case audit, existing phase ledger and fixture tests |
| 1 | Extensible 1–2; journal/undo migration, rollback and performance proof |
| 2a | Typed core API pilot, GUI and headless equivalence |
| 2b | Generation/export job revision and failure semantics |
| 3a | Extensible 3–4; settings, tool/canvas/overlay registry pilot |
| 3b | Extensible 5–6; deterministic dependency and importer/check pilot |
| 4 | Extensible 9–10; independent crate boundary and extension proof |
| 5 | Integration gate; delete transitional adapters after consumer audit |

R3.1 and R3.2 must agree on mutation contracts before writer migration; R3.3 registry pilots can prepare tests in parallel on distinct paths. R4 owns CAM pipeline internals. R6 owns external CLI schemas. Tests must cover GUI/CLI behavior, replay of deterministic command sequences, transactional rollback, stale job rejection, operation settings, file round trips and exact golden output. Preserve UI focus and shortcut behavior via headless walkthrough/screenshots. Report memory changes for history and stable revision/cache behavior. No feature changes hidden in journal conversion.
