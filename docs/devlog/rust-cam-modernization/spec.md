# R4 — CAM engine modernization — Design Specification

2026-12-07 · proposed · baseline `0cf87c4de446164f61d2f6f02dd9469cc87f752c` · see the [program specification](../rust-modernization/spec.md) for shared contracts, dependency gates and execution rules.

## Summary and ownership

Make the CAM orchestration explicit, typed, cancellable and reusable without changing cutting behavior. Preserve `Strategy`, `OpPath`, `PathBuilder`, `Program`, `Em::emit_op`, post packages, source maps and independent readback. `toolpath-architecture-followup` owns phases 0–2 analytical V-carve coverage, phases 3–4 strategy metadata/context (shared with typed settings), and curve geometry/native arc phases 5–8. `toolpath-pipeline` owns Bore. The active depth-aware V-carve algorithm and finishing behavior belong to a separate feature spec/PR, not this refactor. Do not create a competing planner or kernel. Sequence overlapping work by file ownership and integrate the feature's new reference baseline before structural extraction when necessary.

## R4.0 — Contracts and safety characterization

Inspect `src/toolpath/{mod,cache,oppath,plan,geom,emit,strategy,dressup}` and `program.rs`, `post/`, `verify.rs`, `replay.rs`, `crosscheck.rs`, `toolnum.rs`. Map each stage's inputs/outputs, machine-limit resolution, coordinate systems, safe Z, linking, passes, feed caps, tool roles, source map, timing, note ordering, cancellation and failure behavior. Inventory strategy reads against `OpKey`/plan start position and stale marks; missing dependencies are separate bug fixes with regression tests. Add analytical assertions for toolpath geometry, cut/rapid safety under modeled constraints, depth limit, invalid inputs, machine switching, ATC, cached/uncached and deterministic order. Use actual replayed text where applicable. Existing analytical V-carve owner tests are mandatory; coordinate their execution with feature branch. Characterize rounding (`to_fixed`, `to_fixed_exact`, decimal inputs and extreme values) before touching code; don't alter tie behavior. Golden equality remains necessary, not sufficient.

## R4.1 — Structured diagnostics and cancellation

Extend existing `GenError` and `Note`/`NoteCode` rather than adding duplicate diagnostic systems. Introduce stable internal categories and contextual fields (operation ID/index, tool, invalid input, geometry, post, verification, cancelled), with source errors where meaningful. Keep public string wrappers for callers until migrated; localize at presentation boundary, and preserve existing visible text/ordering for structural PRs. Follow existing descriptor/typed-note ownership in follow-up phases 3–4. Thread cancellation through planning as well as preparation; evaluate loops in path ordering, linking, clearing, relief, dressups, rendering and verification. Use cooperative checks at bounded useful intervals, check before cache publication and final output, distinguish cancellation from failure/empty result. Cache only complete valid prepared/planned values; never commit partial geometry. Preserve existing stale-job semantics and parallel ordering. Where an external geometry/post call cannot be interrupted, document max observed latency and bounded-work alternative. Test cancel before/during each expensive stage, no cache poisoning, subsequent valid regeneration, no stale export, exact output when not cancelled. Remove blanket toolpath `unwrap_used` allowance incrementally; for truly infallible operations document local invariants, otherwise return error. Validate public rounding precision domain without changing valid output. Test hostile numeric cases, indexing and empty paths; do not replace errors with silent default cuts.

## R4.2 — Typed prepared state and cache context

Existing `Prepared.inner: Arc<dyn Any + Send + Sync>` requires per-strategy downcast. Choose at phase review between (A) associated-type `TypedStrategy` with one erased adapter at the registry/cache boundary, or (B) a closed prepared enum if strategies are intentionally closed and simpler. Default preference A for static extension ergonomics; no runtime native plugins implied. Illustrative contract:

```rust
trait TypedStrategy: Send + Sync {
    type Prepared: Send + Sync + 'static;
    fn prepare(&self, input: &ResolvedInput<'_>, cancel: &Cancel)
        -> Result<Self::Prepared, GenError>;
    fn plan(&self, prepared: &Self::Prepared, input: &ResolvedInput<'_>,
            from: [f64; 3], cancel: &Cancel) -> Result<Planned, GenError>;
}
```

Adapter owns any downcast, validates strategy identity and returns a structured invariant error if mismatched; it cannot make heterogeneous runtime cache pairing fully compile-time safe. Keep cache byte accounting, notes, shared `Arc` ownership, no duplicate prepare storage, plan memo keyed by relevant input plus exact start position. Bind resolved inputs from R2 and follow-up restricted context; declare or derive cache dependencies from what a strategy can read. No full ProjectData exposure in migrated strategy APIs unless justified; prefer narrow views. Keep one strategy descriptor/settings catalogue and exhaustive `OpKind` coverage. Pilot one simple strategy, then a multi-tool strategy, then migrate remaining strategies in disjoint leaf PRs after adapter contract freeze. Tests: wrong-state rejection at boundary, cached/uncached equality, per-field invalidation, memory budget and deterministic ordering.

## R4.3 — Generation orchestration (exclusive toolpath root lane)

Refactor `generate_cached_with` (~240 lines) into explicit steps using existing types and names where practical: (1) expand/validate/resolved machine and inputs; (2) resolve keys/strategies and prepare misses in parallel; (3) plan sequentially from actual previous tool position, emit with existing emitter; (4) finish program/tool-number resolution/timing; (5) post-render and independent readback/crosscheck. Stage interfaces expose only needed context. Replace parallel vectors (`inputs`, `keys`, `strats`, `preps`) with per-operation work records or a typed equivalent that maintains operation order and error behavior. Do not reorder operations, cache miss behavior, notes, machine limits or post calls. Preserve machine capabilities, modal rules, safe retract/park, tool rack, work zero and output source mapping. No new IR, no duplicate emitter; use current `OpPath` and `Program`. Add tests for empty/failed/mixed operations, cache disabled/enabled, deterministic output across thread counts, source map length and line references, tool changes and independent readback. Keep root orchestration small enough to read as a pipeline; measure allocations and stage times against R0.

## R4.4 — Reusable machining primitives (extract only proven common semantics)

Inventory `plan.rs` job/ordering/cut routines, `geom`, `dressup`, pocket/profile/V-carve/relief and `rest.rs`. Identify repeated responsibilities, not merely identical syntax: depth schedule, path ordering and entry choice, safe linking/clearance, clearing regions/stock allowance, rest machining, finishing and feed caps. Document mathematical contracts, tolerances, coordinate frames, preconditions, returned guarantees, cancellation and failure. Extract one primitive at a time after two compatible callers or a clear tested need. Keep operation-specific safety decisions local; a V-bit variable radius is not a flat endmill radius. A shared depth scheduler must preserve operation-specific final pass and pass-depth policy. Linking must distinguish known cleared volume from fresh material; never assume XY clearance alone implies safe 3D passage. Preserve `dressup` roles and precedence. Do not introduce a universal DAG/stock simulator unless justified by a separate design. For depth-aware V-carve, align shared interfaces after its approved feature behavior (shallow roughing then full-depth finishing) is tested; do not rewrite or duplicate the algorithm here. Compare G-code and independent analytical properties; no optimization changes in extraction commits. Later intentional optimizations require explicit feature specs and approved fixture changes.

## R4.5 — Curve/kernel coordination and closeout

Track follow-up phases 5–8 for one authoritative curve model, bounded flattening, imports and native arc pilot. They remain independent feature work with their own correctness gates; do not block R4 refactor on a complete curve kernel. Bore similarly retains existing owner. Verify post capability and reader independence after any IR extension. Document new generation stages, cancellation boundaries, cache-key semantics and diagnostics contract; remove migration shims only after consumer audit.

## Roadmap and gates

| Phase | Gate | Work ownership |
|---|---|---|
| 0 | Analytical tests/fixture baseline, active V-carve reconciliation | test lane; existing follow-up 0–2 |
| 1a | Structured diagnostics/rounding tests and localized errors | shared API lane |
| 1b | Cancellable planning and no partial cache/export | shared API lane, then disjoint loops |
| 2a | Typed adapter pilot + restricted input/cache contract | R2/follow-up 3–4 coordination |
| 2b | All strategies migrated, no per-kind downcasts | parallel leaf lanes after contract freeze |
| 3 | Staged root pipeline + deterministic output | exclusive root |
| 4 | One shared primitive per reviewed slice, safety proof | disjoint where proven |
| 5 | Full gates and docs; separate feature status ledger | integration |

Full test suite, exact golden outputs for structural changes, TX-35 immutability, cached equivalence, independent replay/crosscheck and ATC tests, benchmark measurements and cancellation latency are mandatory. Run CLI export for mixed-tool and V-carve fixtures; inspect text and notes. No machining on real hardware required for purely structural changes; any actual safety/behavior feature requiring hardware must explicitly report whether validation occurred. No claims that simulation proves real machine safety.
