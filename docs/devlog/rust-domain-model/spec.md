# R2 — Typed domain model — Design Specification

2026-12-07 · proposed · baseline `0cf87c4de446164f61d2f6f02dd9469cc87f752c` · see the [program specification](../rust-modernization/spec.md) for shared contracts, dependency gates and execution rules.

## Summary and prerequisites

Decouple the Rust domain from historical JSON field names, enforce meaningful types and resolve strategy settings once. The existing `extensible-architecture` phases 7–8 own typed operation payloads and persistence; this sprint supplies migration slices, domain invariants and acceptance requirements for those phases. Finish applicable `three-step-workflow` settings and stable-ID/Parts gates first. Use the existing `opkind` catalogue, `Document`, `ids`, `expand`, `fingerprint` and `toolpath/cache` rather than adding parallel models. Coordinate R3 history and R4 context changes before shared model edits.

## R2.0 — Inventory and invariants

Map all persisted and runtime model fields, defaults, sentinel values, ID allocation rules, string domains, units, inactive settings and read/write sites. Start from `src/model.rs`, `ids.rs`, `opkind.rs`, `shapes.rs`, `expand.rs`, `selection.rs`, `persist.rs`, `history.rs`, `fingerprint.rs`, `toolpath/cache.rs`. Record allowed representations and actual error/default behavior; identify contexts where a negative/zero value is valid. Build fixture matrix for supported current files, older files accepted under existing policy, arrays/Parts, machine/post packages, custom feeds, presets, missing settings, malformed and hostile values. Preserve air-cut conversion and fail-closed post handling; no restored legacy readers.

## R2.1 — IDs and named domain values (small slices)

Introduce newtypes with appropriate `Copy`, `Eq`, `Ord`, `Hash`, serde transparent encoding and conversion/access methods at wire boundaries. Start with `OperationId` and `LayerId` in localized APIs; keep sentinel meaning explicit at conversion. Shapes, Parts, Part shapes and instances share one ID namespace, so use a shared `ObjectId` plus typed resolved references where needed, not independent allocators. Synthetic IDs must remain separate from persisted IDs; enforce the existing reserved range and normalization policy. Preserve stable selection and cache identity. Avoid types with public raw constructors where invariants are required; do not make zero invalid at a boundary that deliberately represents absence. Migrate one subsystem at a time; compile errors should guide updates. Test scalar/array membership, duplicate/zero normalization, undo, copying, expansion provenance, layer operation assignments and stable keys. Do not retain duplicate ID fields.

Replace string modes with enums or validated domain values for cut direction, stock XY/Z reference, tool shape and other closed vocabularies. Do not assume a closed enum for user-extensible values such as tool/post names. `ToolRole` should replace numeric 0/1/2 internally, preserving compact representation and emitted behavior. Unknown values must follow the documented current policy or an explicitly approved stricter boundary, not silently choose a different machining mode. Keep wire strings exactly as supported. Introduce canonical stock-origin/coordinate helpers used by GUI and CAM only where semantics match; verifier continues independently. Test every mode, metric/imperial conversion and edge cases.

## R2.2 — Geometry vocabulary, not a second geometry kernel

Establish named point/vector/bounds/transform types or small wrappers where they prevent frame/unit mistakes. Specify stock-space millimetres, part-local millimetres, screen pixels, machine/work offsets, and integer polygon coordinates (1/1000 mm). Keep existing robust integer boolean engine and representation initially; provide allocation-free point iteration where appropriate, plus checked conversions and explicit rounding policies. Validate finite/range constraints before conversion; preserve existing tolerance/rounding of valid inputs. Use `BoundingBox` fields instead of magic indexes at selected interfaces. Do not wrap all f64 values or add a new geometry authority. Curve-preserving geometry remains `toolpath-architecture-followup` phases 5–8. Tests: transform inverse, mirror/winding and tabs, degenerate/empty geometry, invalid values, integer overflow limits, expansion equivalence and exact goldens.

## R2.3 — Typed operation payloads (owner: extensible phase 7)

`OpParams` currently has many unrelated optional fields. Define a validated resolved internal operation view, with common settings and per-kind payload, then migrate strategies one by one. Keep the existing persisted flat representation initially; do not invent a second editable operation collection. A possible contract (names illustrative):

```rust
struct ResolvedOperation<'a> {
    id: OperationId,
    common: CommonCutSettings<'a>,
    settings: ResolvedStrategySettings,
}
enum ResolvedStrategySettings {
    Profile(ProfileSettings), Pocket(PocketSettings), VCarve(VCarveSettings),
    Drill(DrillSettings), Inlay(InlaySettings), Relief(ReliefSettings),
    // include every actual registered kind; shared payloads where justified
}
```

Differentiate user-authored optional values, defaulting and machine-limited effective values; do not write resolved values back accidentally. Reuse `OpKind`/`Setting` metadata as the source for setting availability, constraints/defaults and UI/CLI forms. Explicitly decide per kind how inactive values survive kind changes, preset application and round trips; preserve current behavior unless approved otherwise. Centralize tool selection semantics (pocket rest, V-carve flat clearing, relief detail) and validate roles. Resolve once per generation input; avoid cloning full projects per operation. Migrate one pilot kind (e.g. Drill or Profile), then a representative multi-tool kind, then remaining kinds; coordinate active V-carve work. R4 should consume these resolved views, not raw unrelated options. Test every kind/default/override, conditional activation, ranges, cache keys, persisted values, multi-operation editing, presets, no stale output and unknown-kind refusal.

## R2.4 — Persistence boundary (owner: extensible phase 8)

Introduce DTO/wire adapters only where internal types diverge from supported file format. Use Serde rename/default/custom adapters to preserve current encoding; don't retain permanent dual authorities. Load -> decode -> validate/normalize according to established policy -> domain; save -> wire conversion -> existing atomic persistence. Move format compatibility rules to this boundary, not planners/renderers. Document schema/version policy and all deliberately supported representations. For incompatible future migrations require explicit approval, recovery/backup plan and independent fixtures; no format migration merely to rename Rust fields. Keep machine snapshot portability and post hash semantics.

## Roadmap and gates

| Phase | Gate |
|---|---|
| 0 | Audited field/ID/format/setting inventory; fixed fixture expectations |
| 1a | ID pilot and stable ID/expansion/undo tests |
| 1b | Enum/role pilot, exact wire round trip and coordinate tests |
| 2 | Named geometry interfaces, no precision or allocation regression |
| 3a | One typed strategy pilot and metadata/form agreement |
| 3b | Per-kind migrations; cache and golden equality |
| 4 | Persistence owner phase landed; fixture and malformed input tests |
| 5 | Full program gates; remove obsolete transitional adapters |

Use R3/R4 owner agreement for every signature migration. Prefer separate PRs for IDs, enum types, geometry wrappers and typed payloads. Types that cannot show a concrete invariant or readability benefit are out of scope. Compare cached/uncached results, operation membership, source mapping, machine safety and full CLI outputs at each integration. No goldens changed for type refactors. Completion requires actual integration into consumers, not types that are declared and never used.
