# PutiaCNC — Extensible Architecture, Design Specification

**Status:** proposed, ready for phased review and implementation · 3 December 2026  
**Repository location:** `docs/devlog/extensible-architecture/spec.md` (sprint page: [README.md](README.md))  
**Scope:** command history, extension registries, generator lifecycle, typed settings, compatibility boundaries and incremental crate extraction.  
**Baseline:** the draft was written against `main` at `8a52cce95bedd0217547d82cf00dc844dac3940a`; that commit is an ancestor of the current `main` (`c6b65d2`, V-carve paths and flat clearing, 2026-12-03). Three-step phases 0–1 are merged (`54b9401`, #50) and phase 2 is written on `feat/three-step-phase2` (`f84dad7`). Recheck these refs before implementation. This is a new proposal, not a claim that the tasks have been implemented or approved.

## 1. Summary

Make PutiaCNC inexpensive to extend without creating a second application architecture. An extension should add a module, a registration and tests, not modify a collection of unrelated menus, application fields, frame callbacks and document mutation sites. The existing strategy/post registries and background-job system remain the foundations for CAM and export. The three-step workflow remains the foundation for user interaction and project ownership.

The new work is to:

1. Replace retained whole-project undo snapshots with reversible, typed document edits, preserving the existing undo scopes and atomic compound edits.
2. Make tool, canvas tool, importer, generator, check and overlay extension points explicit, with shared settings and a single action catalogue.
3. Regenerate parametric designs from declared dependencies within the originating edit, rather than from GUI frame callbacks.
4. Extend the planned operation-kind/settings table into a type-safe settings model and reuse a common form contract across extensions.
5. Enforce the important dependency boundaries with small crate extractions, starting with independently reading and verifying generated G-code.
6. Isolate existing format-compatibility policy at the persistence boundary, with clear diagnostics and tests; do not restore obsolete readers.

### 1.1 What to carry forward from `adoring-allen`

| Original proposal | Existing/planned work | Decision for this sprint |
|---|---|---|
| Command-based undo | Snapshot history on main; atomic scopes in three-step phase 0; central edit boundary in phase 2 | Implement inverse edit journal after those gates |
| Stable shape IDs and central `Document` | Three-step phases 1–2 (phase 1 currently unfinished) | Consume, audit and complete there; do not create a second ID or document system |
| Shape/canvas tools and importer/overlay registries | `ToolWindows`, hand-wired dialogs, `App::import_file`; three-step phase 3 action list planned | New extension contracts; reuse action list and existing Jobs |
| Generator provenance and dependency tracking | Existing finger/text metadata and frame-driven finger refit | New core regeneration contract; preserve persisted data/behaviour first |
| Typed operation settings | Three-step phase 5 introduces `OpKind` and `Setting` metadata | Complete that phase first; add typed per-kind payloads, validated settings and reusable form adapters here |
| Separate crates | Current core + GUI split; `tests/independence.rs` source guard | New, staged extraction of justified boundaries; not a ten-crate rewrite |
| Legacy behind a feature | `AGENTS.md` explicitly rejects old readers and backward compatibility | Isolate existing safety/compatibility decisions; default behaviour unchanged. Feature flag or migration utility requires separate approval |
| Operation-owned shape selectors and layer/group filters | Shared geometry and optional layer operations in existing workflow spec | Defer to three-step phase 11 or separate model decision; do not invert associations here |
| Corner relief as operation settings | Toolpath pipeline phase 5 landed (#21) | Reuse existing implementation; no duplicate corner relief system |
| App split and jobs | App-architecture phases 0–6 landed (#26) | Reuse `Job<T>`, `ToolWindows`, document and other app parts; no replacement |

### 1.2 Non-goals

- Runtime native plugins, WASM, a new scripting language, or an ECS; compiled-in Rust extensions first. Existing sandboxed Rhai post packages remain supported and unchanged.
- Replacing the current CAM `Strategy`/`OpPath`/dressup pipeline or post engine. Medial-axis V-carve, Bore and machining algorithms are separate work; do not change output under the guise of architecture.
- Two-step UI, new undo scopes, changing project semantics, or a new file-format version by default.
- Replacing the entire GUI with generic forms; retain specialised layout, interactive canvas tools and existing translations.
- Persistent undo across app restarts, collaboration, or backward-compatibility with the old browser app.
- Extracting crates solely to achieve an arbitrary crate count.

## 2. Preconditions and sequencing

### P0 — finish the existing foundations (not part of this sprint)

- [x] Integrate the current three-step phase 0 only after its full gate, including the outstanding release-mode performance baseline. Retain the new authorised live-array and mirrored-start goldens. *(Landed: `Three step workflow (#50)`, phase 0 log at `54b9401`.)*
- [x] Finish phase 1 on `feat/three-step-phase1`: migrate GUI tests and code from list indices to stable IDs. Verify save/load: the authoritative phase 1 spec requires JSON `id` and `sid` to persist, but the current phase log describes `LoopData.id` as never saved. Treat this as a discrepancy to resolve with a round-trip test, not a new design decision. *(Landed in #50. The discrepancy is resolved on main: `LoopData.id` and `ProjectData.sid` are both `#[serde(default)]` fields, the phase 1 log states they are saved, and `tests/ids.rs::samples_and_example_projects_round_trip_with_exact_ids` asserts ids and `sid` survive a save/load round trip. No new work needed; phase 0 re-checks it.)*
- [x] Complete phase 2: one core `Document`, private project, no unrestricted public mutable access outside approved mutation boundaries, narrow system-sync methods, drawing/rest `Changed` notifications, gestures and snapshot caching. The phase 2 spec contains closure examples despite its prose about unrestricted mutation; reconcile at that boundary, then replace any remaining broad mutation closure in this sprint. *(Written but unmerged on `feat/three-step-phase2`: `b4b7400` puts `Document` in the core, `f84dad7` routes every GUI edit through it.)* *(Landed in #55.)*
- [ ] Complete phases 3–5: three-step UI, common action catalogue, typed generation notes, `OpKind`, settings table. *(Phases 3–4 landed in #59: the steps, the action list (`gui/src/app/actions.rs`) and typed generator notes (`toolpath::Note`). Phase 5, operation cards from the core, is open.)* Finish Bore in its own pipeline phase if scheduled before typed payload migration.
- [ ] Complete linked Parts/mirror-copy/shared expansion (phases 6–10) before replacing the history representation or modifying persisted settings/provenance. Phase 11 is optional and not a blocker. If scheduled later, every new extension must use the final shape/Part API rather than a parallel selector system.
- [ ] All preconditions are merged into current main, full CI is green, and the branch under development has no pending merge of overlapping architecture work.

A maintainer may reorder independent read-only registry pilots earlier, but must not run concurrent agents on `Document`, history, the model or settings serialization. Default schedule: finish the three-step sprint, then start this one from main.

## 3. Target architecture and invariants

```text
GUI (egui)                                 CLI / headless tests
  action catalogue / tool host / overlays     commands / import / export
                 \                           /
                  v                         v
       application edit coordinator (no egui)
         tool plans / dependency regeneration / jobs adapters
                    | typed atomic edit
                    v
         Document -> journal + selection + revisions
                    | immutable snapshot
         +----------+----------+
         |                     |
  CAM strategies/dressups    persistence + importers
         | Program / Event
         v
       post engine ----------> G-code text ----------> independent verifier/replay
```

**A1.** Only `Document` commits user project mutations. A tool computes a plan against a read-only revision, and cannot commit it itself. Headless project builders may construct `ProjectData` outside a live document; do not forbid that legitimate use.

**A2.** All domain writes are typed, validated and reversible. A failed command changes no project, history, selection or dirty state. Allocator gaps from rejected reservations are permitted only if documented and never reused.

**A3.** Preserve `Scope::Drawing` and `Scope::All`; compound drawing/rest edits are never split. `act`, `hidden_ops` and other view fields retain the classification in the final three-step specification. Selection is filtered to valid items; it is not itself a history-producing edit.

**A4.** Stable IDs and expansion provenance are the existing ones, including reserved synthetic IDs and the monotonic counter. Never allocate persistent IDs for expanded toolpath/display copies. Maintain shape order and tab/start-point mappings.

**A5.** Background jobs use immutable snapshots; stale results cannot mutate the live document. An edit bumps the existing revision on every effective change, including interactive gestures and undo/redo. Reuse existing cache invalidation contracts; do not hash raw IDs into manufacturing keys that were intentionally ID-invariant.

**A6.** Geometry/CAM decisions are testable without egui. Registry IDs and field keys are stable machine-readable identifiers, not translated labels. No extension uses an arbitrary mutable `App` or mutable project reference as a service locator.

**A7.** Existing project and G-code fixtures remain valid according to the current loader policy. All existing G-code goldens stay byte-identical unless a separate, explicitly authorised behaviour-change PR explains each change.

## 4. Document commands and undo journal

### 4.1 API and edit types

Illustrative interfaces (adapt names to the merged three-step code, not a second model):

```rust
pub struct Edit {
    pub label: EditLabel,
    pub changes: Vec<Change>,
    pub selection_after: Option<Selection>,
}

pub enum Change {
    InsertShape { at: usize, shape: LoopData },
    ReplaceShape { id: ShapeId, shape: LoopData },
    RemoveShape { id: ShapeId },
    MoveShape { id: ShapeId, to: usize },
    SetStock(Stock),
    SetJob(Job),
    // Typed insert/replace/remove/reorder for groups, layers, operations,
    // tools, clamps, arrays, PartDefs, PartInstances and other persisted items.
    // Explicit variants for backdrop, relief, notes and remaining mutable fields.
}

impl Document {
    pub fn apply(&mut self, edit: Edit) -> Result<Changed, EditError>;
    pub fn begin_gesture(&mut self, label: EditLabel) -> Result<(), EditError>;
    pub fn update_gesture(&mut self, edit: Edit) -> Result<Changed, EditError>;
    pub fn commit_gesture(&mut self) -> Result<Changed, EditError>;
    pub fn cancel_gesture(&mut self) -> Result<Changed, EditError>;
    // Preserve existing undo/redo, view setters, read access and narrow sync API.
}
```

`ShapeId`, `Selection`, `Changed`, `Scope` and other types refer to the final foundation equivalents. Do not introduce a second incompatible public type where an alias/newtype already exists. A `Change` uses typed entities, not a JSON patch or mismatched `Key`/`Value` pair. Replacements retain identity; only inserts allocate new IDs. Maintain stable ID-to-position lookup or a transaction-local index; measure lookup cost before changing ordered storage. For collections without stable keys (e.g. clamps if still positional), initially replace the affected collection as one typed value rather than inventing unrelated IDs. Use deterministic ordered anchors and recorded original position for reordering; never guess an undo position.

Planning reads a document revision and builds an edit. A small journal transaction records the inverse of each applied change and rolls back in reverse order on validation or application error. Validate compound final state (not necessarily every transient state), validate IDs, reserved ranges, references, selection and geometry constraints; stale edit preconditions fail explicitly. All implicit normalization, orphan cleanup and tab/reference repairs resulting from a user command must be included in the edit/inverse. No unjournaled repair after commit. Undo/redo must likewise validate and leave the document unchanged on failure.

During migration only, a **private** adapter may derive deltas from a before/after comparison at the existing edit boundary. It must not be a new public `edit_raw` or `&mut ProjectData` API. Migrate by feature family, keep temporary snapshot history only for an explicitly tracked transition, and remove both adapter and snapshot fallback at the end of phase 2. Read-only snapshots for workers, save/export and the saved comparison window remain valid and are not undo entries.

### 4.2 History storage

```rust
struct Entry {
    label: EditLabel,
    inverse: Vec<Change>,
    scope: Kind, // Drawing, Project/Rest, Both; existing classification
    footprint: Footprint,
    selection_before: Selection,
    selection_after: Selection,
    estimated_bytes: usize,
}
```

Each entry stores one reversible side; undo applies it in reverse logical order and constructs the redo entry from the values actually replaced. Do not run generators during undo or redo; regenerated shapes and provenance are already part of the journal. A no-op is no entry. Selection metadata is restored only for still-existing items; include its memory in accounting, avoiding full large selection copies per gesture where unchanged.

`Footprint` records entity/field keys changed, reference dependencies and collection-order changes. Scoped undo cannot silently clobber later edits: before undoing a non-tail entry, check its footprint against intervening entries. Disjoint edits can commute; if an overlap cannot be proven safe, refuse the scoped operation with a reason and offer global undo. Test this against all existing scope behaviours; any intentional new refusal requires a documented UX decision. Apply the same rule to scoped redo. Compound edits remain atomic; a drawing undo cannot restore only their geometry half. New edits invalidate incompatible redo entries (including dependency/ordering conflicts); retain unrelated redo where the existing semantics permit. Never allow a partial undo to corrupt operations, manual tabs, arrays or Parts.

System synchronization is not ordinary undo. For `sync_tools`/`sync_machine`, preserve existing dirty-state policy and no-history behavior; explicitly reconcile affected journal references or invalidate only unsafe entries and report it. Never overwrite external library contents by replaying a project edit. Persisted system changes still participate in saved-state detection. Track saved state by a documented content/state identity, not merely undo stack length (branching and scoped undo make a numeric cursor insufficient). Stale asynchronous save completions must not clear dirty for subsequent edits.

### 4.3 Continuous gestures

Keep oldest inverse and newest value per key, with structural ordering preserved. Required cases: insert→replace; insert→remove (no-op); replace→replace; replace→remove; remove→insert including position; reorder→reorder; mixed edits; invalid update after a valid update; cancellation. One drag/slider/text gesture = one entry. Esc restores exact pre-gesture content and selection, with no history entry; revision remains monotonic and invalidates previews. An ID allocated during a cancelled gesture is not reused. Returning to the original state produces no entry. Closing a document or starting an unrelated edit deterministically commits/cancels the open gesture following existing UX.

### 4.4 Memory and timing

- Proposed defaults: combined undo+redo limit 500 entries and estimated retained bytes 256 MiB; retain newest oversized entry alone and expose the over-budget condition. Preserve current defaults until the new limit policy is reviewed. Evict oldest safe entries without invalidating dependent surviving journal state.
- Account for changed geometry, metadata, keys, ordering, selection and heap allocations. `Arc` blobs such as relief maps/backdrops must not be charged as copies on every edit; count unique retained allocations consistently and conservatively. Publish what the estimator measures, including overhead it omits. Keep the saved comparison snapshot and worker snapshots outside the history metric and measure them separately.
- Release-mode target: single-shape apply/undo/redo p95 ≤ 5 ms at 100k simple shapes, excluding CAM and rendering, and median/p95 benchmark at 1k/10k/100k. This is a proposed target to measure on a recorded host, not a demonstrated result. If not met, profile index lookup, normalization, reference validation, comparison and snapshot invalidation; fix before claiming completion or obtain explicit approval of a revised budget.
- For fixed-size edits and fixed-size selections, retained journal bytes must be essentially independent of the number of untouched shapes; test 1k vs 100k and report the ratio (target ≤ 1.1×, excluding fixed project storage). Test 1,000 moves, bounded history, large shared blobs and large compound edits. Do not promise constant-time insert/delete in a `Vec`; measure and document separately.

## 5. Settings and registry contracts

### 5.1 One settings vocabulary, typed values

Reuse phase 5's `OpKind` and `Setting` as authoritative for operation visibility, disabled reasons, ranges, grouping and follow-up changes. Extend metadata only where needed for the common form contract:

```rust
pub struct FieldSpec {
    pub key: FieldKey,
    pub label: MessageKey,
    pub help: Option<MessageKey>,
    pub kind: FieldKind, // length, angle, speed, percent, integer, bool, choice, tool, text, ...
    pub group: FieldGroup,
}
```

Defaults, visibility and validation may depend on the typed settings and read-only context; use accessors/adapters rather than arbitrary strings evaluated as code. Store canonical units (mm, degrees etc. as the existing field requires), convert only in UI, and validate finite numbers, bounds, cross-field conditions, tool compatibility and enum values in core. Distinguish reject vs clamp according to current behaviour. Each field's setter yields a validated change or a typed error; the UI cannot mutate invalid project settings directly. One shared renderer for common controls; preserve custom rows and localised labels/help. No derive macro or new reflection dependency in the first version.

Use typed parameter structs for each extension; an object-safe adapter erases the type only at registry/CLI/settings boundaries. JSON may be used there for exchange, not as the internal machining parameter model. Validate deserialization, unknown keys/IDs and required fields; do not allow unvalidated values into execution.

### 5.2 Typed operation payloads (new after phase 5)

Phase 5 already provides a closed `OpKind` enum and settings table. Do not create a competing enum or duplicate the registry. Incrementally replace the flat `OpParams` payload with common values plus per-kind typed options (e.g. profile, pocket, V-carve, drill, inlay/plug, relief/photo, draw and Bore if present). Shared option groups belong only to the kinds/dressups that support them. Keep `kind()` derived from the payload rather than allowing a mismatched kind and payload. Retain current top-level operation identity and tool assignments according to the existing model.

Start with typed read views/accessors and one pilot kind, then introduce the tagged payload behind a centralized serde adapter preserving today's wire keys, casing, default/omission behavior and existing unknown-value policy. Do not silently drop fields meaningful to any existing supported workflow (kind switching, presets, cache keys, copied operations, project load/save). Explicitly inventory inactive fields currently retained when switching kinds. If a kind switch presently restores previous values, keep a separate typed draft or preserved inactive-field representation until a maintainer approves removing that behaviour. For invalid or historical values, follow the current loader policy and emit diagnostics; do not invent conversion rules. Test `None` versus empty manual tabs, secondary clearing/rest tools, and every setting used by V-carve and other strategies. Preserve cache semantics including ID-invariant manual-tab keys.

`Strategy::settings()` and the GUI card use the same descriptors. Existing post property types/manifest validators remain authoritative; adapt them to common controls and messages, not a new post schema. Include a schema/serde key test and exhaustive kind coverage. The enum is a closed compiled-in set, so adding a new operation still requires its enum variant, strategy registration and tests; do not falsely promise one line only.

### 5.3 Extension registry conventions

Explicit ordered Rust registries (`static` slices or builder functions), no runtime discovery, proc macro, `inventory` or `linkme`. Each descriptor has stable ID, translated display name, order, capabilities, stage applicability, action ID/shortcut where relevant, and typed error reason for unavailable states. Validate duplicate IDs and shortcut conflicts. Registries are the source for action metadata, not a second action catalogue: phase 3's action model consumes tool descriptors and keeps built-in global actions. One descriptor maps to one action; aliases/shortcuts resolve the same command.

| Registry | Contract | Initial modules / examples |
|---|---|---|
| Shape tools (core) | `available(ctx)`, `plan(ctx, params) -> Result<ToolPlan, Why>` | Offset, combine, align, mirror, array, nest, clean, corners, fingers, box, surface, relief, text as suitable |
| Canvas tools (GUI) | typed pointer/key events and read-only document/view -> UI state, overlay or planned edit | Select/draw/measure, node editing, trim/extend, tab placement |
| Generators (core) | dependencies and deterministic regeneration plan | Fingers first, then box/text and relief where existing semantics support it |
| Importers (core) | extensions, probe, parse bytes -> typed imported artifact | SVG/DXF first, bitmap, STL/OBJ according to existing support |
| Import passes (core) | inspect imported artifact and context -> findings/offers | Open contours, later joint-fit suggestions |
| Checks (core) | explicit stage, immutable input -> typed findings | Drawing and CAM checks; independent verification remains separate |
| Overlays (GUI) | readonly overlay context -> drawing primitives | Loose ends, clamp hits, check markers, simplify dots |
| CAM strategies and posts | existing contracts | Keep existing registry/engine and sandbox |

A core tool receives a restricted `ToolContext` (selection, read-only design, stock and permitted operation context), plus validated typed settings. It returns an edit plan, diagnostics and preview data. Do not consume document IDs while computing a preview: plan using temporary local handles, resolve them to fresh stable IDs once on commit. Cache preview by tool ID, validated parameters, relevant document revision and selection; invalidate on any change to an input. Apply commits the exact current plan, or recomputes and shows a fresh preview if stale; never apply stale geometry. Use existing `Job<T>` for expensive work, with cancellation and revision checks. Tests compare preview/commit geometry and selection/reference effects; no GUI requirement for core plans.

GUI `ToolHost` owns per-tool state and handles dialog lifecycle, preview, OK/Cancel or Apply/Close and Esc. A small registry adapter may wrap existing dialogs while porting them individually; do not force interactive tools into modal dialogs. Retire duplicated `ToolWindows` fields as each tool is migrated, preserving global app parts. One central dispatcher replaces the hard-coded dialog call list. Menus/palette/audit use the registered actions and tools. Workspace availability follows Design/Operations/Export and existing action rules, not the old two-tab proposal.

## 6. Dependency-driven generators

### 6.1 Contract

```rust
pub trait DynGenerator: Sync {
    fn id(&self) -> GeneratorId;
    fn dependencies(&self, params: &ValidatedParams) -> Vec<Dependency>;
    fn regenerate(&self, ctx: &GeneratorContext, group: GroupId,
                  params: &ValidatedParams) -> Result<RegenPlan, RegenError>;
}
```

Dependencies are typed (stock thickness, stock dimensions, explicit tool/operation properties where allowed, source shapes or groups). Generator plans declare output identity and correspondence between old and new members. Geometry unchanged or edited in place retains IDs; new members allocate IDs; deleted members and affected tabs, associations and Parts are handled by the same document transaction. Never silently attach a machining operation or tab to a different outline. Respect the current part-local coordinate rules, selection and transform semantics.

The application edit coordinator owns generator execution, using a staged read-only view of the proposed document. `Document` owns atomic commit and journal; it must not depend on concrete generators. A simple first implementation can use a restricted scratch state for the small subset of edits that require regeneration, but ordinary single-shape edits must not clone the full project. A generator cannot call back into live `Document::apply` or mutate history.

- Compute dependencies touched by the originating edit. Regenerate matching groups in deterministic order against the staged state. Attach their edits to that same transaction; an originating edit plus regeneration produces one undo entry.
- Detect dependency cycles before applying. For the first version prohibit cycles and use topological order; cap generated edits/work and abort the entire command on unexpected errors or non-convergence. Do not retry indefinitely.
- Preserve existing finger/text metadata and persistence. Initially adapt `FingerSpec` and `ShapeGroup.text` to the new registry; introduce versioned generic provenance only if necessary for a new generator, with a separate format review and no lossy conversion of supported projects.
- Track source geometry fingerprint in the group's own coordinate frame so translating/rotating an entire group does not look like a manual edit. A manual member edit either marks the generator stale or detaches it, with visible reason and no automatic overwrite. Preserve existing behavior during the pilot; new automatic regeneration of box/text/relief is opt-in until specified.
- For a geometry-fit failure, follow the existing feature's behavior first; for new generators use typed `Unfit` finding, retain previous geometry, and identify stale output. If stale output could cut an unintended part, block export until the user regenerates or explicitly detaches/accepts the frozen geometry. Test this path rather than silently proceeding.
- Heavy work runs as an existing cancellable job. The initiating edit and its generated geometry commit together only when the matching revision is still current. No half-applied generator edits on cancellation or worker failure. For continuous gestures, coalesce and compute at an appropriate existing UX boundary; do not generate repeatedly on unrelated frames. The originating gesture still gets a single history entry.
- Undo/redo replay recorded results without invoking generators. Import previews and offers never modify the live project.

### 6.2 Import and overlay contracts

Importers declare file types, deterministic priority and optional content probes. Route file dialogs, drag/drop, startup file opening and CLI import entry points (where supported) through the same format catalogue. Return typed artifacts (`Drawing`, `Bitmap`, `Model`, or the existing equivalent) with units, bounds and diagnostics; do not assume all file formats return 2D shapes. Preserve existing placement, grouping, origin, trace/backdrop choices and error handling. Limit input sizes and respect existing parsing safety limits. No parser directly writes a project or executes an offer. Import passes provide typed findings or offers to open an existing tool with validated params; a user must explicitly apply it.

Overlays read immutable view/document/output context. Give each overlay explicit stage, visibility predicate and deterministic layer order; reuse existing canvas render primitives and cache keys. Overlay drawing does not create edits, trigger generation, change selection or run expensive work per frame. Interactive hit-testing stays in the canvas tool contract; preserve precedence when overlays overlap.

Checks use typed findings and explicit inputs for drawing-only vs CAM output checks. Do not merge the independent G-code verifier into this registry's CAM implementation: a UI adapter can display its results but the reader remains separate.

## 7. Crate boundaries (incremental, evidence-driven)

The current two-crate workspace is deliberately retained during feature refactors. Moving modules before their interfaces stabilize is likely to add merge conflicts and circular dependencies. Extract only after a dependency audit; keep the root `putiacnc-core` package, its library import path and `putia-gcode` / `putia-i18n` binaries as a facade. Existing CI commands and release packaging must continue to work.

### 7.1 Required first boundary: independent G-code reader

A compile-time boundary is particularly valuable for CNC verification: a generator or post bug must not hide behind a shared interpreter in the verifier. Existing `tests/independence.rs` is a useful guard but currently checks selected source paths, not transitive dependencies. Move independent parsing/replay/verification/crosscheck and any relevant read-side summary logic after auditing imports; do not move generator-written summaries blindly. The current model exposes post-derived `dwell_p_seconds()` / capabilities; passing the whole model to a new reader crate would transitively import the post engine. Instead pass a neutral, plain `ReplayContext`/`VerificationContext` built at the caller boundary, containing only controller facts (including dwell units), coordinates, tool metadata, offsets and other required input. The reader independently parses final G-code; it never receives emitter events or source maps as a substitute for parsing. Crosscheck may separately receive expected neutral IR for comparison.

### 7.2 Proposed dependency layers

Names are proposed workspace package names; arrows mean allowed direct dependencies (not call direction). Adopt in small extraction PRs; no cyclic dependencies, no production dependency on the facade from extracted crates.

| Package / layer | Responsibility | Allowed local dependencies |
|---|---|---|
| `putia-types` | Neutral units, moves, controller facts, minimal shared value types; no generator decisions | None |
| `putia-ir` (if needed separately) | `Program`, `Event`, neutral expected-output contract | types |
| `putia-verify` | Independent G-code parser, verifier and replay | types, ir only for expected-output comparison |
| `putia-geom` | Pure geometry, clipping, arcs, offsets, trim, low-level paths | types |
| `putia-model` (optional later) | Model, IDs, edit journal, settings values | types, geom only as needed |
| `putia-io` (optional later) | Import decoding and persistence format adapters | types, geom, model |
| `putia-tools` (optional later) | Tool plans, generators, shape operations and import passes | types, geom, model, io as needed |
| `putia-post` (optional later) | Post manifests, capabilities, renderer, Rhai sandbox | types, ir; neutral post context |
| `putia-cam` (optional later) | Strategies, dressups, cache, CAM planning | types, geom, model, ir; post only at explicit export boundary if necessary |
| `putiacnc-core` | Existing public facade, CLI, application coordinator, remaining modules | extracted packages as needed |
| `putiacnc-gui` | egui presentation, events, dialogs, overlays | core facade and appropriate public contracts |

Do not create all these packages by default. First extract the smallest neutral types/IR needed by the reader, then the reader. Next extract geometry only if a real dependency or compile-time benefit is demonstrated. Model/tool/io/post/CAM extraction is a separate optional decision after measurements and cycle audit. The original model references post types and methods; those are not clean crate boundaries until moved behind neutral data and explicit adapters. Likewise separate geometry from model-specific operations; never create a dependency back to core. An application crate is unnecessary while the facade can own orchestration without egui.

### 7.3 Enforce the dependency graph

Use `cargo metadata --locked --format-version 1` in a CI test/script to inspect direct and transitive local production dependencies, including target-specific/optional features used in supported builds. No `putia-verify` path to CAM, post, tools or facade; no non-GUI local package depends on egui/eframe; no geometry-to-model or model-to-GUI dependency. Negative fixtures must prove the check detects forbidden transitive dependencies. Test-only dependencies may be explicitly allowlisted; they cannot leak into production. Keep the existing independence source guard while extracting and adapt its paths; verify that no facade re-export or neutral type embeds post/CAM code. Preserve `rust-version = 1.89`, feature flags, licenses, and the Rhai sandbox tests. Use `Cargo.lock` updates only for intentional workspace changes.

## 8. Persistence and legacy isolation

**Current policy wins:** `AGENTS.md` says no legacy readers, no browser parity and no promise of backward compatibility. The old proposal's default-on `legacy` feature, dual writing and batch migration are not approved requirements. Do not implement them as part of this sprint.

Nevertheless, some existing behavior is compatibility- or safety-specific (e.g. old machine/dialect detection and project-wide air-cut handling in `src/lib.rs::load_project`, machine warnings, and the planned manual-tab warning). Inventory these precisely. Moving them must not make an older air-cut project cut stock, silently select a post, or discard a warning. A malformed file and a supported older file are different cases.

- Add a `persistence`/`project_format` module with a current-format parser/serializer and a narrow `compat` module for existing compatibility diagnostics and approved behavior. Choose the exact location after the crate audit; no second public loader. Preserve current `load_project`/`save_project` facade signatures and callers.
- Inventory in `docs/legacy.md`: file family and version/shape, source location, rationale (required current format, safety guard, historical compatibility, dead code), existing behavior, test, removal decision. Include project files, machine packages, preferences and presets; do not classify normal optional fields as legacy.
- Mark only actual compatibility logic with a consistent comment and reference to inventory; isolate ad hoc serde aliases/defaults when doing so preserves supported semantics. Keep dual-read/write additions out unless separately approved. Document any necessary normalization for valid current files (including stable-ID allocation) as current-format handling, not legacy.
- Validate load paths for unsupported posts/types and older positional manual tabs using the current policy and clear diagnostics. Reject future schema versions only according to an explicitly reviewed version policy; never silently reinterpret a machining-affecting field. Keep persisted version/keys unchanged unless a separate approved format change is necessary.
- Reuse atomic writes. No bulk rewrite of user files, auto-conversion of obsolete formats, or `.bak` migration command without explicit approval and backup/recovery tests.
- Tests pin existing behavior across fixtures, project save/load and CLI/GUI notes, with special coverage of air-cut safety and old machine selection. A feature to compile out compatibility handling is optional follow-up only after a removal policy and release path are approved; the default safety guards must remain.

## 9. Implementation roadmap — one phase at a time

Estimated sizes are relative (S = small, M = medium, L = large); split L phases into the listed sub-PRs. The exact paths below refer to current/planned locations and may move with the three-step implementation. Phase 0 verifies and updates the map. All checkboxes are deliberately unchecked. Each sub-PR must be usable and pass its gate before the next; avoid long-running conflicting agents.

| Phase | Deliverable | Depends on | Size |
|---|---|---|---|
| 0 | Baseline, dependency inventory and contract tests | P0 | S |
| 1 | Typed edits + journal engine, tested in core | 0 | L |
| 2 | Switch document and all user edit paths to journal | 1 | L |
| 3 | Shared settings primitives + shape-tool registry pilot | 2 | M |
| 4 | Tool host, shape/canvas tools and overlays | 3 | L |
| 5 | Generator registry and atomic regeneration | 2, 3, 4 | L |
| 6 | Importer, import-pass and check registries | 3, 4 | M |
| 7 | Typed per-kind operation payloads and shared form adapters | 2, 3 | L |
| 8 | Persistence compatibility isolation | 0; after 5/7 for final cleanup | M |
| 9 | Enforce independent reader boundary through crates | 0; after model interfaces settle | L |
| 10 | Extension acceptance demonstration and cleanup | 1–9 | M |

### Phase 0 — Baseline and integration contracts (S)

**Deliverable:** reproducible measurements and an agreed map, not a feature refactor.

- [ ] Verify all P0 gates on the actual merged main; record SHA and current sprint statuses. Resolve the saved ID discrepancy with round-trip tests.
- [ ] Inventory every document edit, history/sync path, gesture, generator/frame hook, tool/dialog/menu/shortcut, importer/overlay/check, setting field, persisted file and compatibility hook. Map existing modules to proposed ownership. Record which settings and inactive values must be preserved.
- [ ] Add baseline fixture round-trip tests and history benchmarks (1k/10k/100k shapes, fixed selections, large Arc blobs); measure current snapshots, saved/worker snapshots separately. Record hardware, Rust version, release profile, sample sizes and median/p95.
- [ ] Record existing scoped undo/redo and dirty-state behavior, including intervening operation edits, library sync, asynchronous save and Parts; capture baseline GUI screenshots for representative tools/cards. Inventory dependency cycles with `cargo metadata` and import audit.
- [ ] Add `docs/devlog/extensible-architecture/README.md` and phase log; update `docs/devlog/README.md` without duplicating other sprint plans.

**Gate:** all existing CI passes; baseline tests and measurements reproducible; no production behavior changes. Review and resolve any contradiction before proceeding.

### Phase 1 — Typed edit engine and journal (L)

**1a — edit vocabulary and transactional apply**

- [ ] Add `src/edit.rs` (or `src/document/edit.rs`), typed changes, preconditions, inverse construction, validation and rollback. Reuse final stable IDs and `Changed`/selection types. Cover all persisted fields and Parts, arrays, manual tabs and reference repairs.
- [ ] Add headless unit tests for every change, duplicate/invalid IDs, invalid positions/references, rollback of partially staged changes, no-op detection and deterministic ordering.

**1b — inverse history and scope safety**

- [ ] Add journal entries, inverse generation, memory accounting, footprints, scope conflict detection, safe eviction and redo rules under `src/history/` or equivalent.
- [ ] Add seeded property tests for undo-all/redo-all and random scoped undo/redo interleaved with edits, including mixed compound commands. Compare normalized persisted project and relevant selection; explicitly exclude monotonic counters/view fields from equality where required and assert them separately.
- [ ] Add tests for conflict/refusal behavior and history budget limits; record any UX decision necessary for conflicted scoped undo.

**1c — gesture and sync semantics**

- [ ] Implement journal gesture coalescing, cancellation and net-zero detection. Cover all cases in §4.3.
- [ ] Integrate save identity and no-history library synchronization in testable coordinator/document helpers; cover stale save completion, same-length history branches, sync/undo and dirty flag transitions.

**Gate:** new core engine is tested without changing production GUI history yet; no regression in existing history or goldens. No public raw mutable document API added. Record the temporary coexistence plan and removal deadline (phase 2).

### Phase 2 — Migrate document writers and retire snapshots (L)

- [ ] 2a: integrate journal behind the existing `Document` entry point; migrate basic shape creation, editing, copy/delete, move/reorder and selection. Temporarily use the private delta adapter for unported families only.
- [ ] 2b: migrate operations, tabs, tools/machine choices, layers/groups, arrays, Parts, generators' existing edits, imports, presets and compound commands. Ensure reference repairs are journaled; retain existing history labels and comparison window behavior.
- [ ] 2c: migrate canvas gestures, property fields, GUI menu/palette, CLI/headless and fuzz paths. Remove temporary adapter, retained undo snapshots and broad edit closures. Update history UI to read journal labels/changes rather than reconstructing full snapshots.
- [ ] 2d: measure and optimize ID lookup, validation and journal retention. Add architecture lint prohibiting production raw project mutation and snapshot history fallback, allowing local read-only snapshot builders and approved constructors.

**Gate:** existing scope tests, random sequences, gesture tests, full GUI tests, and G-code goldens pass. Release measurements satisfy §4.4 or explicitly revised approved budget. No whole-project snapshots in history; no unported adapter calls. Keep read-only worker/export and saved comparison snapshots. Verify UI undo/redo via screenshots and real project CLI output.

### Phase 3 — Shared settings and tool registry pilot (M)

- [ ] Introduce typed `FieldSpec`/values, context and validators alongside phase 5's existing `Setting` table. Build a common egui renderer for length/angle/count/bool/choice/tool/text controls using existing number fields, units and i18n.
- [ ] Define object-safe core tool contract and typed adapter, ordered registry, stable IDs and availability reasons. Integrate with phase 3 action catalogue without duplicated shortcuts or menu metadata.
- [ ] Port Offset as pilot: `available`, typed params, pure plan, preview/commit, undo. Use existing geometry implementation; add no new behavior.
- [ ] Add tests for schema keys/defaults, finite/range validation, deterministic plans, stale previews, selection, metric/imperial controls, duplicate IDs and shortcut conflicts.

**Gate:** Offset behaves identically in GUI and headless tests; adding a pilot tool does not add fields to `App` or new frame/menu dispatch branches; preview and applied geometry match. Existing tool UI remains functional.

### Phase 4 — Tool host, canvas tools, overlays (L)

- [ ] 4a: implement GUI `ToolHost` and common dialog shell (once/repeat semantics, close/Esc, notes, preview); port combine, alignment, cleanup and corners. Retire corresponding `ToolWindows` fields as each migrates.
- [ ] 4b: port array/nest, fingers/box, text, surface and relief as appropriate; preserve custom interactive windows and background jobs. Port remaining special dialogs via explicit registered adapters or document justified non-tool exceptions (e.g. file dialog/preferences).
- [ ] 4c: define canvas event and tool registry; migrate select, draw, measure, node edit, trim and tabs in small PRs, preserving hit precedence, hover/cancel and current stage restrictions. Reuse document gestures.
- [ ] 4d: introduce overlay registry and migrate loose ends, clamp hits, check markers, simplify dots and other existing overlays. Keep explicit paint ordering and cache behavior. Remove old duplicate dispatch paths; audit `gui/src/main.rs`, `gui/src/app/tool_windows.rs`, menus, palette and `audit.rs`.

**Gate:** tool contract tests, all tool-dialog and canvas tests, screenshots across Design/Operations/Export and existing performance frame gates pass. Adding a simple tool/overlay requires its module, registration and tests/localization only; no unrelated `App` fields or hand-wired menu/frame changes.

### Phase 5 — Dependency-driven generators (L)

- [ ] 5a: add generator registry, typed dependency index, plan ordering, transaction coordinator and cycle/error handling. Add core tests for deterministic ordering, cancellation, stale revision, no-op and bounds.
- [ ] 5b: port existing `gui/src/fingers.rs::refit_fingers` logic to a headless generator adapter. Use current finger metadata and preserve existing results. Remove frame-driven regeneration once the dependency path is proven. Stock thickness changes trigger exactly the intended refit in one undoable command.
- [ ] 5c: adapt box, text, text-along-path and relief generators where appropriate. Separate explicit regeneration from automatic dependency-driven behavior; preserve existing file fields and user-visible behavior. Introduce generic provenance only with an approved persisted contract.
- [ ] 5d: test stable output/member IDs, manual edit stale/detach, whole-group transformations, Part/local-frame behavior, dependency failures, tab/reference repair and undo/redo without recomputation. For heavy jobs, test stale/cancelled plans and atomic commit.

**Gate:** headless stock-thickness test reproduces finger refit, undo restores stock and geometry together, redo is deterministic and does not rerun generator; existing goldens unchanged. No generator mutation from idle frame callbacks. Any new behavior/export blocker is separately reviewed and tested.

### Phase 6 — Importers, import passes and checks (M)

- [ ] Register SVG/DXF first; use one catalogue for supported extension filters, format dispatch and `App::is_drawing`/startup/drop paths. Keep existing import/place code as adapters initially.
- [ ] Register bitmap and STL/OBJ model input via typed artifacts; retain trace/backdrop/model UI choices. No parsing in a GUI widget; no project edits inside decoders.
- [ ] Register open-contour inspection as an import pass returning a finding/offer; ensure clicking an offer opens the appropriate preview and never auto-applies it.
- [ ] Register existing core drawing/CAM checks with explicit stage and typed notes; keep independent verifier as separate reader, with UI result adapter only.
- [ ] Test each supported format and dispatch path, ambiguous extensions, malformed/oversize input, stable ordering, placement and undo of imports. Add registry uniqueness and coverage tests.

**Gate:** same supported imports and diagnostics as baseline; original fixtures and screenshots unchanged; new importer needs module + registration/tests, without edits to individual dialog/dispatch branches. Unsupported inputs fail clearly.

### Phase 7 — Typed operation payloads and form reuse (L)

- [ ] 7a: audit every `OpParams` field, its kinds, cache inputs, default, wire key, serde omit rule, unit, UI dependencies and kind-switch/preset retention. Add typed read accessors for one simple kind (Drill or Draw) and schema parity tests.
- [ ] 7b: pilot tagged typed payload for that kind; preserve on-disk flat representation with centralized serializer/deserializer and existing `OpKind`/strategy registry. Validate save/load, kind switching, presets, copy and cache; no unsupported legacy conversion.
- [ ] 7c: port profile/pocket, then V-carve/inlay/plug, then relief/photo and any remaining kind/Bore. Group shared settings only when their semantics match. Validate clearing tool and flat depth handling, rest tools, tabs, ramp/helix, corner relief, custom feeds, etc. Each kind family is its own PR with full goldens.
- [ ] 7d: adapt operation-card fields and existing post property forms to shared renderer/accessors; keep custom layout where needed and the authoritative post validator. Remove duplicate string checks/flat-field adapters after the last kind.

**Gate:** supported project fixtures round-trip with expected semantics and stable wire keys; unknown kinds rejected as specified; exhaustive settings coverage and UI kind-switch tests; cache invariance and all G-code goldens pass. No strategy receives an invalid/mismatched payload. No silent loss of inactive values.

### Phase 8 — Persistence and compatibility boundary (M)

- [ ] Add `docs/legacy.md` inventory and tests of current behavior before moving code. Separate optional current fields from historical workarounds and safety guards.
- [ ] Move approved existing compatibility detection/diagnostics into the persistence boundary; retain one public loader. Preserve air-cut handling, old machine and tab warnings; cover CLI and GUI separately.
- [ ] Consolidate serde adapters from phase 7 and any approved provenance work. Review unsupported versions/errors and preserve atomic save. Remove demonstrably dead legacy code only in an explicitly reviewed PR.
- [ ] Add test/lint linking compatibility markers to inventory; update format documentation, `AGENTS.md` only where actual rules changed, and phase log. Do not add a legacy feature, migration reader or conversion command.

**Gate:** every supported fixture loads/saves, same G-code and diagnostics, no silent machining behavior change, unsupported inputs handled according to documented policy. No changes to reference TX-35 data.

### Phase 9 — Compile-time dependency boundaries (L)

- [ ] 9a: map dependencies of `verify`, `replay`, `crosscheck`, `moves`, `program` and any read-side summary. Define minimal neutral reader inputs; prove equivalent replay/verification with independent parser tests, including dwell units and custom posts.
- [ ] 9b: extract required neutral types/IR and independent reader crate in small mechanical PRs; leave public re-exports in `putiacnc-core`. Keep test data and CLI/package names stable. Update independent-source lint and enforce metadata graph rules with negative tests.
- [ ] 9c: measure clean/incremental build time, dependency graph and tests. Evaluate pure geometry extraction; only implement if a concrete benefit and no dependency cycle are established. Record optional follow-up splits separately; no blanket ten-crate migration.
- [ ] Run supported CI/packaging workflows (Linux/macOS/Windows as applicable), CLI smoke and representative GUI exports; test the Rhai sandbox and existing package authoring checks after dependency changes.

**Gate:** `putia-verify` cannot compile against post/CAM/facade through its production dependency graph; independent read-back and all goldens pass; CLI and GUI package names/API remain usable. Build-time metrics and any deferred split documented.

### Phase 10 — Prove extension ergonomics (M)

- [ ] Add a test-only or explicitly opt-in joint-fitting (slotfit) extension pilot, following the original proposal's acceptance target: analyse an imported drawing, propose a tool with validated stock-thickness/clearance settings, preview a reversible edit, and display diagnostics/overlay. Do not claim production-ready joint detection or ship automatic geometry changes as part of this architecture task.
- [ ] A fixture-based minimal implementation may recognise a clearly defined simple rectangular slot; document limitations, reject ambiguous geometry, preserve other shapes and require explicit Apply. A full slotfit feature has its own specification and accuracy tests.
- [ ] Record all files changed by the extension. Allowed: extension modules, explicit registry entries, localization, tests/fixtures/docs. Not allowed: new central `App` field, manual dialog/frame/menu branch, bespoke mutation path, or new general-purpose schema engine. A failure is an architecture finding to fix or document, not a reason to waive the gate.
- [ ] Write `docs/extensions.md` with small examples: shape tool, generator, importer, overlay, settings field and strategy/post extension; include headless test and preview/undo example.
- [ ] Remove transition shims and dead dispatch paths, reconcile docs and final dependency graph, summarize measurements and open follow-ups. Confirm no duplicate document/ID/settings/action system remains.

**Gate:** pilot can be added by extension modules and registrations with undo/redo, validation, preview and test coverage; full CI, CLI smoke and UI verification pass. Architecture acceptance checklist below is green or explicitly deferred by maintainer.

## 10. Verification and acceptance matrix

Use the actual current `AGENTS.md` and `.github/workflows/ci.yml` as the source for exact CI commands. At the inspected baseline:

```bash
cargo test --locked --workspace --lib --bins --no-fail-fast
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --test '*' --no-fail-fast
cargo test --locked --workspace --doc
```

During development run focused tests first (`cargo test --locked -p putiacnc-core --test golden`, named unit tests, GUI crate tests), then all gates before merge. Install Linux GUI dependencies using `.github/ci/install-linux-deps.sh` and `AGENTS.md`. Do not skip GUI tests because the core passes. Use `scripts/shot.sh`/`scripts/shot-sweep.py` as documented in `docs/testing.md` and inspect screenshots; a missing screenshot is a failure, not a pass. Run representative CLI exports against `tests/data` and check exit code, diagnostics and G-code. Never regenerate golden files to hide a failure; preserve reference TX-35 fixtures. Record any separately authorized golden update with the exact behavior change.

| ID | Acceptance test | Proposed location / method | Phase |
|---|---|---|---|
| H1 | All typed changes invert exactly; invalid compound edits rollback | edit/document unit tests | 1–2 |
| H2 | 1,000 deterministic seeded mixed command sequences in CI; longer ignored stress run; scopes, arrays, Parts, references | `tests/history_props.rs` | 1–2 |
| H3 | Coalescing, cancellation, no-op, redo invalidation, selection, sync and saved-state identity | history/document tests | 1–2 |
| H4 | Retained memory ratio, bounded history, shared blobs, 100k shape timing | `tests/history_memory.rs`, release benchmark | 0, 2 |
| E1 | Registry IDs/shortcuts unique, deterministic order and availability reasons | `tests/registry.rs` + GUI audit | 3–6 |
| E2 | Tool plan determinism, preview/commit equivalence, stale revision rejection and undo | `tests/tools.rs` | 3–4 |
| E3 | Dialog lifecycle, stage visibility, gestures, overlays and frame timing | GUI tests, screenshots, release perf | 4 |
| G1 | Dependency refit atomic, stable IDs, stale/unfit/cycle/cancel handling, undo without rerun | `tests/regen.rs` | 5 |
| I1 | All file types, malformed input, placement, import offers never auto-apply | `tests/import_registry.rs` | 6 |
| S1 | Exhaustive typed kind/setting schema coverage, defaults/ranges, wire round trip, inactive params, cache and presets | `tests/settings.rs` + existing cache/golden tests | 7 |
| L1 | Existing format behavior, safe air-cut, old-machine/tab diagnostics, atomic save | `tests/persistence_policy.rs` + CLI/GUI tests | 8 |
| C1 | Reader has no transitive dependency on generator/post; graph check detects violations | `tests/independence.rs`, metadata CI guard | 9 |
| X1 | Existing fixture G-code byte-identical; current full CI green | existing golden matrix and CI | every phase |
| X2 | New extension without central mutable-state/dispatch edits | slotfit pilot and file-change audit | 10 |

### Definition of done for every phase/PR

- [ ] Start from intended branch and verified prerequisite SHA; work is scoped to one phase/subphase.
- [ ] New tests demonstrate the feature and a meaningful failure case; all required checks run and pass.
- [ ] Existing G-code goldens and reference fixtures unchanged unless explicit separate approval exists.
- [ ] CLI/UI behavior checked at the level a user experiences it; skipped checks are named and prevent a completion claim if required.
- [ ] Record changed files, decisions/deviations, test commands/results, performance data where relevant and remaining risks in `phase-N-*.md`.
- [ ] Update sprint index/status and architecture/testing/extension docs where needed. No speculative documentation marked implemented.
- [ ] Open a PR containing only the phase's work. Resolve review and CI before marking it complete or proceeding to a dependent phase. Do not merge failed/incomplete work to main. Delete feature branch after integration; do not keep editing squash-merged branches.

## 11. Decisions and review checkpoints

These are proposed defaults in this new spec; they do not override maintainer decisions or the existing three-step spec.

| Decision | Default | Review needed |
|---|---|---|
| History approach | Typed reversible change journal; no full retained undo snapshots | Phase 1 contract review |
| Undo scope | Preserve Drawing/All; atomic compound changes; safe refusal when dependency conflict cannot commute | Confirm any changed refusal UX in phase 1 |
| History budgets | 500 entries / 256 MiB proposed; existing defaults until accepted | Phase 0/1 measurements |
| ID and file model | Existing three-step IDs/Parts; no new parallel model | Resolve phase 1 persistence discrepancy before P0 |
| Settings | Closed kind enum + typed payloads, current flat wire format | Review inactive settings/kind-switch behavior before phase 7 |
| Plugins | Explicit compile-time registries, no runtime native plugins | No extra dependency without justification |
| Provenance | Adapt existing metadata first; no automatic lossy conversion | Separate approval for new persisted data or new auto-regeneration behavior |
| Legacy | Existing no-reader policy; isolate present safety/diagnostics | Separate approval for removal, feature flag or upgrade utility |
| Crates | Neutral inputs + independent verifier required; remaining splits optional | Review dependency audit and measured value |
| Slotfit | Minimal opt-in acceptance pilot only | Full feature and accuracy spec separate |

## 12. Suggested coding-agent prompt

Run this for one subphase at a time, substituting the phase ID. Do not give the entire sprint to a single agent as an implementation request.

```text
Implement only phase <ID> of docs/devlog/extensible-architecture/spec.md.
Read AGENTS.md, ARCHITECTURE.md, docs/testing.md, the current sprint logs,
and the prerequisite three-step/toolpath specs before editing.

1. Verify main/integration SHA and phase prerequisites. If a prerequisite
   is missing or a design contradicts existing code/spec, report it and stop
   instead of implementing another subsystem or silently changing semantics.
2. Inspect the affected modules and tests; write a short concrete task list.
3. Implement the smallest complete change, with focused tests first.
4. Run the exact phase gate and CI commands. Do not regenerate existing G-code
   goldens to make failures disappear. Check CLI/UI output where relevant.
5. Update the phase devlog with commands, results, remaining risks, and any
   deviation from this spec. Create a PR limited to this phase.
6. Report incomplete work honestly. Do not advance to the next phase or
   merge a failing PR. No unrelated cleanup or formatting sweeps.
```

## 13. Source references and limitations

- Original proposal: [archived plugin-architecture spec](../archived-plugin-architecture/spec.md) (first written on `claude/adoring-allen-m5fltl` at `d5ed0cd`; the archived spec is the same text) — extension registries, reversible edits, generator dependency model, settings and crate proposals.
- [Current `AGENTS.md` at baseline](https://github.com/JelmerV/putiacnc/blob/8a52cce95bedd0217547d82cf00dc844dac3940a/AGENTS.md) — no legacy readers, testing, independence, phase gates.
- [Current architecture](https://github.com/JelmerV/putiacnc/blob/8a52cce95bedd0217547d82cf00dc844dac3940a/ARCHITECTURE.md) and [core manifest](https://github.com/JelmerV/putiacnc/blob/8a52cce95bedd0217547d82cf00dc844dac3940a/Cargo.toml).
- [Three-step workflow spec](https://github.com/JelmerV/putiacnc/blob/8a52cce95bedd0217547d82cf00dc844dac3940a/docs/devlog/three-step-workflow/spec.md) — authoritative IDs/document/actions/settings/Parts prerequisites.
- [Phase 0 guard log](https://github.com/JelmerV/putiacnc/blob/93b6c4a767bc4fab7e963056768b403b07eaeae5/docs/devlog/three-step-workflow/phase-0-guards.md); [phase 1 work-in-progress log](https://github.com/JelmerV/putiacnc/blob/0db4b945c32a2d5589ca138159649a4ba1e88da8/docs/devlog/three-step-workflow/phase-1-shape-ids.md).
- [App architecture PR #26](https://github.com/JelmerV/putiacnc/pull/26), [toolpath pipeline PR #21](https://github.com/JelmerV/putiacnc/pull/21) and [Rhai posts PR #29](https://github.com/JelmerV/putiacnc/pull/29) — already integrated foundations.
- [Current history](https://github.com/JelmerV/putiacnc/blob/8a52cce95bedd0217547d82cf00dc844dac3940a/src/history.rs), [tool-window state](https://github.com/JelmerV/putiacnc/blob/8a52cce95bedd0217547d82cf00dc844dac3940a/gui/src/app/tool_windows.rs), [independence guard](https://github.com/JelmerV/putiacnc/blob/8a52cce95bedd0217547d82cf00dc844dac3940a/tests/independence.rs) and [current model](https://github.com/JelmerV/putiacnc/blob/8a52cce95bedd0217547d82cf00dc844dac3940a/src/model.rs).

This specification was reconciled against retrieved source, branch logs and existing specifications; it is not an exhaustive dependency audit, implemented patch, or independent build/test result. Proposed APIs are illustrative and must be adjusted to the merged foundations. Performance targets are acceptance criteria to measure, not current measurements. No repository changes were made when drafting this file.
