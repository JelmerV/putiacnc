# PutiaCNC Modular Architecture — Design Specification

Nov 28, 2026 · decisions D1–D8 accepted

## Summary

PutiaCNC's core/GUI split works, and the post-processor system ([its spec](../post-processors-and-machines/spec.md)) is
already a real plugin design. Everything else is wired by hand: a new tool, operation setting or importer touches the window loop, the `App`
struct, the menu and several string comparisons. This specification makes the rest of the program as extendable as
the posts, in ten phases (0–9) that change no G-code of an existing project.

The architecture rests on six ideas:

1. A **`Document`** owns the project. Every change goes through it as an **`Edit`**: a list of typed changes to items
   with **stable ids**.
2. **Undo per command.** When an edit is applied, the document records the inverse of what it changed. History memory
   follows the size of the change, not the size of the project. This replaces whole-project snapshots.
3. **Three domains: Setup → Design → Operations.** Operations *select* shapes instead of shapes naming their operation.
   This is what makes a two-step workflow (Design tab, Operations tab) possible.
4. **Registries of traits** for the open sets: `ShapeTool`, `CanvasTool`, `Generator`, `Importer`, `ImportPass`,
   `Check`, `CanvasOverlay`. An **enum** for the closed set of operation kinds.
5. **One settings schema** shared by tools, generators, operation kinds and post properties, rendered by one generic form.
6. **Crate boundaries** that turn the rules in `ARCHITECTURE.md` into compile errors.

All backward compatibility and migration code is **legacy code** (§1.7). It is kept in marked places behind a `legacy`
cargo feature and listed in `docs/legacy.md`, so a later major version can delete it in one step. The last release
before that major version is the way to migrate old files.

The acceptance test for the whole design is an extension: fitting the joints of a downloaded drawing to the stock
thickness (the slotfit feature set). It must land as new modules plus registry lines, without touching `main.rs`, `App`
or the menu code (Verification, T19).

## Background: the structure today (main after post phase 4c and PR #11, 29 Nov 2026)

| Where | What it does | Why it blocks extension |
|---|---|---|
| `App` in `gui/src/app/mod.rs` | 188 public fields, including every tool's state (`offset_mm`, `combine_op`, `poly_sides`, `fingers`, `boxgen`…) | Each tool adds fields to the shared state. Nothing can be tested without the window state. |
| `main.rs:317-344`, `panels/menu.rs` | A fixed list of about 30 `dialog(ctx, &mut App)` calls and a hand-written menu | A new tool touches `main.rs`, `app/mod.rs`, `menu.rs` and `audit.rs`. |
| `LoopData` in `src/model.rs:629` | The shape also carries `ops` (the operations that use it, saved as `op`: a number, or an array when shared, since PR #11), `fj` (how its fingers were cut) and `rc`/`cr`/`el`/`pt` | Tool-specific fields on the core type. The shape names its operations, so an operation cannot select shapes by a rule (a layer, a group), and every design edit has to look after operation membership. |
| `App.sel`, `Ghost.hide`, `TabPt.l` (resolved by `shapes::tab_resolve`), check findings | Shapes referred to by their `usize` index in `loops` | Every reference breaks when shapes are deleted or reordered. |
| `OpParams` in `src/model.rs:453` | `kind: String` plus about 45 flat fields for every kind | Checks like `kind == "pocket"` are spread over `toolpath.rs` (2,551 lines), `panels/project.rs`, `sim`, `checks`, `shapes` and `audit`. |
| `History` in `src/history.rs` | Up to 60 whole-`ProjectData` snapshots. `classify` compares each snapshot with the next one, field by field, after the fact. 76 `hist.record*` call sites in `gui/src`. | Each snapshot clones the relief height map (`Relief.hm`, a base64 `String`), the stored `gcode` text and every shape. The backdrop picture is already behind an `Arc<str>` "shared between the undo steps", a sign the cost has been felt. |
| `App::refit_fingers` (`gui/src/fingers.rs:71`) | Called every frame. Re-cuts fingers when `stock.t` changes. | A core decision living in the GUI. Each regenerable feature would need its own hook. |
| `gui/src/corners.rs:91` | Dogbone takes the cutter diameter from the operation the shapes are in | Drawing tools read machining data, so design and operations are tangled. |
| `gui/src/recovery.rs` (PR #11) | Every 10–600 s, clones the whole project, serialises it and hashes it to find out whether it changed, then writes a recovery copy | The same whole-project cost as the snapshots, to answer "did anything change?" |
| One core crate | `verify`/`replay` must not share code with `toolpath` (by convention) | Nothing enforces it. |

## Goals and non-goals

**Goals**

1. A new shape tool, generator, importer, import pass, check, overlay or operation setting lands as new modules plus
   one registry line each. It needs no edits to `main.rs`, `App`, the menu code or any `match` outside its own module.
2. Undo memory and time grow with what a command changed, not with the size of the project.
3. A two-step workflow: a **Design** tab for geometry and an **Operations** tab for machining, preview and export.
4. Every decision lives in a core crate with a test. Tools run and are tested without egui.
5. The architectural rules are enforced by crate dependencies and tests, not by review.
6. No phase changes the G-code of an existing project, except opt-in features with reviewed golden files.
7. Every project file that opens today still opens, with the same result.

**Non-goals**

- Loading plugins at runtime (dylib, WASM or a scripting language for tools). Rust has no stable ABI. Extensions that
  can be data use TOML packages, as posts do. Code extensions are compiled in.
- Undo that survives closing the program, and collaborative editing.
- An entity-component system or a fully event-sourced project.
- Changes to the post-processor system (its own spec), beyond sharing the settings schema.
- New user features beyond what validates the design. The joint-fitting extension gets its own spec.
- Files written after phase 2 opening fully in older versions. For one release they also write `op` on each shape in
  today's form, so the version before phase 2 reads them (D6).
- Reading old formats forever. Migration code lives until the major version that drops it (§1.7, D8).

## Architecture

```
                 ┌──────────────── putia-app (no egui) ────────────────┐
  gui (egui) ───►│ Document · History · ToolHost · Jobs · Workspace     │
  CanvasTool,    └──────┬───────────────────┬──────────────────┬───────┘
  ToolUi,               │                   │                  │
  CanvasOverlay    putia-tools          putia-cam ─────► putia-post ──► text ──► putia-verify
                   ShapeTool,           OpKind modules,  (engine,                (replay, verify,
                   Generator,           toolpath, sim,    packages)               summary)
                   ImportPass           checks, feeds         │                      │
                        │                   │                 └──► putia-ir ◄────────┘
                        └──► putia-model ◄──┘                     (Program, Event)
                               │      ▲
                               ▼      └── putia-io (svg, dxf, bitmap, fonts, models)
                           putia-geom (clip, arcs, offsets, trim)
```

The domains depend one way: **Setup → Design → Operations**. Design reads Setup (the stock thickness). Operations read
both. Design never reads Operations, apart from the exceptions listed in R-DOM-4.

### 1. Data model

#### 1.1 Stable ids

- `LoopData.id: ShapeId(u64)`, serialised as `id`. Operations, groups and layers keep their existing `i64` ids. Tools
  keep their string ids.
- On load, shapes without an id get `1..n` in file order. The document keeps `next_id`. Ids are never reused within a
  document, not even after delete, undo and a new shape.
- Paste, duplicate, import, array and generators allocate fresh ids through `Document::alloc_shape_id`.
- Every reference to a shape uses its `ShapeId`: selection, preview, manual tabs (`TabPt.l` becomes `TabPt.shape`),
  check findings and provenance.
- Shapes are stored in an `IndexMap<ShapeId, LoopData>`, which keeps the drawing order and gives lookup by id.

#### 1.2 Three domains

```rust
pub struct ProjectData {
    #[serde(flatten)] pub setup:  Setup,  // stock, job, machine, tools, clamps, notes
    #[serde(flatten)] pub design: Design, // loops, groups, layers, active_layer, backdrop, relief (the model)
    #[serde(flatten)] pub ops:    Ops,    // ops, act, hidden_ops
}
```

`#[serde(flatten)]` keeps the JSON layout as it is. Two fields leave the document:
- The id counters (`oid`, and `next_id` for shapes) are owned by `Document`. They are still saved.
- `gcode` is derived data. It is written at save from the current `Output`, as `files.rs:431` does now, but it is not
  document state and is never in the history.

#### 1.3 Operations select shapes

```rust
pub struct Operation { pub id: i64, pub shapes: ShapeSel, #[serde(flatten)] pub kind: OpKind }
pub enum ShapeSel { Ids(Vec<ShapeId>), Layer(i64), Group(i64) }
impl ShapeSel { pub fn resolve(&self, d: &Design) -> Vec<ShapeId>; } // in drawing order; unknown ids are skipped
```

- References are **weak**. An id with no shape is skipped by generation and by the UI, but kept in the file. Undoing
  the delete brings the shape back into the operation.
- A shape may be in several operations, for example a pocket and a profile of the same outline.
- Shared geometry (one shape in several operations) exists since PR #11, as `LoopData.ops`. This design keeps that
  behaviour and turns the reference round: the operation holds the list. `tests/shared_geometry.rs` must keep passing,
  adapted to `ShapeSel` but with the same assertions.
- Migration (legacy, §1.7): when a file's operations have no `shapes`, each operation gets `ShapeSel::Ids` with the
  shapes whose `op` holds its id, in file order. Both forms of `op` are read: a number (0 = none) and an array. The order
  of shapes inside an operation stays as it is today, so the G-code does not change.
- `LoopData.ops` and its serde module (`model::operation_ids`) leave the model. They are kept only for this migration
  and for the writing below.
- Writing it (legacy, D6): for one release after phase 2, a saved file also writes `op` on each shape in today's form
  (a number, or an array when shared), listing the operations that select it, so the version before phase 2 reads the
  file. On load, `shapes` wins when present. The release after that stops writing `op`.

#### 1.4 Provenance

Shapes made by a generator are a `ShapeGroup` with a provenance:

```rust
pub struct Provenance { pub generator: String, pub params: serde_json::Value, pub made: u64 }
```

`made` hashes the members' geometry in the group's own frame, so moving a group does not make it stale. Provenance
replaces `LoopData.fj` (finger joints) and `ShapeGroup.text` (`TextSpec`). Both are read from old files and converted
(legacy, §1.7).

#### 1.5 Large data

Large immutable data is a `Blob`, an `Arc<[u8]>` or `Arc<str>`: the relief height map, the backdrop picture and an
imported model. Cloning one, into an edit or the history, copies a pointer. It is serialised as today (base64).

#### 1.6 Typed operations

```rust
#[serde(tag = "type", rename_all = "lowercase")]
pub enum OpKind { #[serde(rename = "outside")] ProfileOut(ProfileP), #[serde(rename = "inside")] ProfileIn(ProfileP),
                  Online(OnlineP), Pocket(PocketP), Vcarve(VcarveP), Drill(DrillP), Inlay(InlayP), Plug(PlugP),
                  Relief(ReliefP), Draw(DrawP) }
```

- Each `…P` struct flattens a shared `OpCommon` (depth, tool, tabs, air, pause, name, colour…) plus its own fields.
- The JSON stays flat: `type` and the fields at the same level, the same keys as today.
- A `LegacyOpParams` (the current struct, kept in `model::legacy`) reads fields an old file has that the new kind does
  not use. They are dropped with a debug log (legacy, §1.7).

#### 1.7 Legacy code

Legacy code is any code whose only job is to read, convert or write an older format. Its rules:

- **One place per crate.** Every crate that reads old formats has a `legacy` module. Code that cannot move there (a
  serde `alias`, a field kept only for reading) is marked where it stands.
- **Behind a feature.** Every legacy item is under `#[cfg(feature = "legacy")]` (or `cfg_attr` for serde attributes).
  The feature is on by default, and CI also checks the build without it.
- **Marked and listed.** Each item carries a comment `// LEGACY(<version added>): <what it reads or writes>` and has a
  row in `docs/legacy.md`: the item, where it is, the format it serves, and the version that added it.
- **Format version.** `ProjectFile.v` (1 today) becomes 2 when phase 2 lands and goes up with every format change.
  Without the `legacy` feature, a file with an older `v` is refused with a message that names the last version that
  reads it: "Open and save this file in PutiaCNC X.Y first."
- **The migration path.** The last release before the major version reads every old format and writes the current one.
  It should also offer a batch upgrade on the command line: `putia-gcode --upgrade <files…>`, which rewrites each file
  in the current format after keeping a `.bak`.
- **What is not legacy.** A `#[serde(default)]` for a field that is simply optional stays. Only defaults, aliases and
  conversions that exist for older files are legacy.

Legacy items from this spec:

| Item | Phase | What it does |
|---|---|---|
| Ids for shapes without one | 1 | assigns `1..n` in file order |
| `TabPt.l` (shape index) | 2 | converted to `TabPt.shape` |
| `LoopData.op` read (number or array, `model::operation_ids`) | 2 | converted to `ShapeSel::Ids` |
| `LoopData.op` write | 2 | written in today's form for one release only (D6) |
| `gcode` read | 2 | read and ignored |
| `LoopData.fj`, `ShapeGroup.text` | 5 | converted to `Provenance` |
| `LegacyOpParams` | 6 | reads the flat operation struct |
| drawn dogbones (optional) | 7 | an offer to turn them into sharp corners plus the operation setting (§6) |

Phase 0 also lists and marks the migration code that exists today: `machines::migrate`, `migrate_project`,
`migrate_legacy` (the move of `machines.json` into folders), the settings saved before phase 4a, and the defaults and
renames kept for the old browser app's files.

### 2. Document and edits

```rust
pub enum Key   { Shape(ShapeId), Group(i64), Layer(i64), Op(i64), Tool(String), Clamp(usize), Field(Field) }
pub enum Field { Stock, Job, Machine, Notes, Backdrop, Relief, ActiveLayer, ActiveOp, HiddenOps }
pub enum Value { Shape(LoopData), Group(ShapeGroup), Layer(Layer), Op(Operation), Tool(Tool), Clamp(Clamp),
                 Stock(Stock), Job(Job), Machine(Option<Machine>), Notes(String), Backdrop(Option<Backdrop>),
                 Relief(Option<Relief>), Id(i64), Ids(Vec<i64>) }
pub enum Change {
    Insert  { key: Key, at: u32, value: Value },
    Remove  { key: Key },
    Replace { key: Key, value: Value },
    Move    { key: Key, to: u32 },   // reorder within its collection
}
pub struct Edit { pub label: Label, pub changes: Vec<Change>, pub select: Option<Vec<ShapeId>>, pub notes: Vec<Note> }

impl Document {
    pub fn data(&self) -> &ProjectData;                          // there is no &mut ProjectData outside putia-model
    pub fn apply(&mut self, e: Edit) -> Result<Applied, EditError>; // one command = one history entry
    pub fn begin(&mut self, label: Label);                       // a gesture: drag, slider, typing in a field
    pub fn update(&mut self, e: Edit) -> Result<(), EditError>;  // applied live, merged into the open transaction
    pub fn commit(&mut self);
    pub fn cancel(&mut self);                                    // Esc: back to the state before `begin`
    pub fn undo(&mut self, s: Scope) -> bool;
    pub fn redo(&mut self, s: Scope) -> bool;
    pub fn revs(&self) -> Revs;                                  // { setup, design, ops }
    pub fn alloc_shape_id(&mut self) -> ShapeId;
}
```

- Typed builders keep call sites short: `Edit::new(label).replace_shape(id, l).set_stock(s)`.
- `apply` checks every key and position before it changes anything, so an edit applies whole or not at all.
- Afterwards the invariants hold: ids are unique, every collection is in order, and the selection holds only existing ids.
- **Transition bridge.** `Document::edit_raw(label, |d: &mut ProjectData| …)` works out the `Change`s by comparing the
  keyed collections before and after (by id and `PartialEq`). The 76 existing call sites can move over in one step and
  already get per-command history memory. Its cost is one comparison pass over the project, which is acceptable for a
  while. It is removed by the end of phase 4 (R-DOC-5).

### 3. History: undo per command

**Entries.** One entry per command or gesture:

```rust
struct Entry { label: Label, inverse: Vec<Change>, domains: DomainSet, atomic: bool,
               sel_before: Vec<ShapeId>, sel_after: Vec<ShapeId>, bytes: usize }
```

- `inverse` is recorded by `apply`: the old value of every replaced or removed item, and a `Remove` for every insert.
  An entry stores **one side only**.
- Undo applies `inverse`. While doing so, the document records the inverse of *that* (the current values), which
  becomes the redo entry.
- `domains` is computed from the keys. `atomic` is set when the entry holds changes made by regeneration (§5).

**Merging inside a transaction.** Changes to the same key merge. The oldest "before" value always wins:

| First | Then | Result |
|---|---|---|
| Insert(v1) | Replace(v2) | Insert(v2) |
| Insert | Remove | nothing |
| Replace(v1) | Replace(v2) | Replace(v2), inverse = value before v1 |
| Replace | Remove | Remove, inverse = value before the replace |
| Remove | Insert(v) at the same key | Replace(v) |
| Move | Move | one Move to the last position, inverse = first position |

A drag applies an `update` every frame and commits on release. This replaces `record_once` and `History.open`.

**Scopes.** These keep today's toolbar/Edit-menu behaviour and extend it to the two tabs:
- `Scope::All` is Ctrl+Z and the Edit menu. `Scope::Design` and `Scope::Ops` are the toolbar of each tab.
- A scoped undo takes the newest entry that touches its domain.
- If that entry also touches another domain and is not atomic, it is split. Only this domain's changes are undone, and
  the rest stays in place as an entry, as `History::step` does today.
- An atomic entry is only undone whole, and only by `Scope::All` or by the scope of its cause.
- This is safe because the domains' keys never overlap, and the references between domains (`ShapeSel` ids, tab
  anchors) are weak.

**Rules.**
- Undo and redo never run generators. The inverse already holds the regenerated state.
- A new entry clears the redo entries whose domains overlap it (today's rule).
- Selection: undo restores `sel_before` and redo restores `sel_after`, each filtered to ids that exist.
- Modified flag: `modified = position != saved_position`. Undoing back to the saved state clears it. A redo branch
  that held the saved state and was discarded makes the file modified until the next save.
- Limits: at most `max_entries` (default 500) and `max_bytes` (default 256 MiB). The oldest entries go first. The
  newest entry is always kept, even if it is over the budget.
- `bytes` counts the heap size of the stored values (`Value::heap_size`). A `Blob` counts at full size when it enters
  the history.
- Not in the history: the view, a change of selection alone, preferences, the machine and tool library folders, and
  derived results.

**Revisions.** Every applied change, including undo and redo, raises the revision of its domain. Generation, checks,
previews and caches are keyed by `Revs`. A result for older revisions is dropped. This replaces `out_ver` and the
"latest request wins" checks scattered in `generate.rs`. The recovery copy (`gui/src/recovery.rs`) is written when
`Revs` differ from those of the last copy, instead of cloning, serialising and hashing the whole project to find out.

**Alternatives considered** (D1):
- Snapshots with structural sharing (`imbl`/`im`): memory would be fine, but every `Vec` API in the code base changes,
  and `classify` would still compare whole projects.
- Command objects with hand-written undo: every tool writes its own inverse logic, and every mistake is an undo that
  does not restore.
- Inverse changes recorded by the document (chosen): one piece of code computes every inverse, and it can be tested
  with properties (T1).

### 4. Tools and registries

```rust
pub trait ShapeTool: Sync {
    const ID: &'static str;
    type Params: Default + Clone + Hash + Serialize + DeserializeOwned + Settings;
    fn workspace(&self) -> Workspace;            // Design | Operations | Both
    fn style(&self) -> ToolStyle;                // Once (OK / Cancel) | Repeat (Apply / Close)
    fn menu(&self) -> MenuPlace;                 // menu, position, shortcut
    fn available(&self, doc: &Document, sel: &[ShapeId]) -> Result<(), Why>;   // a greyed-out item and its reason
    fn run(&self, doc: &Document, sel: &[ShapeId], p: &Self::Params) -> Result<Edit, Why>; // pure
}
```

- A type-erased `DynShapeTool` takes its params as `serde_json::Value`, for the registry, menus, offers and the CLI.
- `pub fn builtin_tools() -> &'static [&'static dyn DynShapeTool]` is an explicit list, in menu order. No
  `inventory`/`linkme`.
- **Preview** draws the `Edit` that `run` returns: added shapes as the ghost, replaced and removed shapes faded.
  **Apply** passes that same `Edit` to `Document::apply`. The preview is cached by (tool, params hash, `revs.design`,
  selection).
- A tool's `Edit` may include changes to operations: the box's "Create the outside cut", Surface, Photo V-carve and
  the inlay. Those tools register as `Both` or `Operations`.
- GUI: `trait ToolUi { fn settings(&mut self, ui: &mut Ui, p: &mut Params, ctx: &UiCtx) }`, with a default
  implementation from the settings schema (§7). One **dialog shell** draws the frame, buttons, Esc, note line and
  preview switch for every tool.
- `ToolHost` keeps each tool's state (params, open, last note) in a map by tool id. Tool fields leave `App`.
- `trait CanvasTool` (GUI) covers the interactive tools: drawing, node editing, trim, tabs, measure.
  `fn input(&mut self, ev: &CanvasEvent, doc: &Document, view: &View) -> Option<Edit>` plus an overlay. The palette is
  built from its registry.

### 5. Generators and regeneration

```rust
pub enum Dep { StockThickness, StockSize, Tool(String), ToolOf(i64), Layer(i64) }
pub enum Regen { Done(Edit), Stale, Unfit(String) }
pub trait Generator: Sync {
    fn id(&self) -> &'static str;
    fn depends_on(&self, params: &Value) -> Vec<Dep>;
    fn regenerate(&self, params: &Value, group: &ShapeGroup, members: &[&LoopData], doc: &Document) -> Regen;
}
```

`Document::apply` works out which `Dep`s the applied changes touched. For example, `Field::Stock` with a new `t` is
`StockThickness`. It then runs every group whose provenance depends on them:
- `Done`: its changes are appended to the same transaction and the entry is marked `atomic`.
- `Stale`: the group loses its provenance. This happens when the members' hash no longer matches `made`, i.e. someone
  edited the shapes.
- `Unfit`: a warning note, and the shapes stay as they are.

Regeneration runs to a fixed point and stops with an error after 4 rounds. Built-ins: finger joints (from
`refit_fingers`), the box, text, text along a shape, and relief from shapes.

### 6. Operations

- `putia-cam` has one module per kind (`pocket.rs`, `vcarve.rs`, …). Each implements
  `trait KindGen { fn generate(&self, ctx: &GenCtx, shapes: &[&LoopData], p: &Self::P, out: &mut Program); fn tools(..); fn validate(..); }`.
- `toolpath::generate` dispatches on `OpKind` in one `match`.
- Behaviour shared by several kinds is a modifier used by those kinds: tabs, lead-in, ramp, helix, finishing pass,
  rest machining, corner reliefs.
- **Corner reliefs are an operation setting** (D2): `corners: Off | Dogbone | TBone | Auto` and `allowance` on Profile
  (inside and outside) and Pocket.
  - The kind adds reliefs to its region for its own tool before offsetting, using `joints::reliefs`.
  - `Auto` places T-bones from joint annotations in the provenance when it finds them, and dogbones otherwise.
  - Off by default, so existing projects do not change.
  - The drawing keeps the intended sharp corners, and a change of tool can never leave reliefs out of date.
  - What this changes elsewhere:
    - The **Dogbone mode of Fillet and chamfer** stays, for drawings exported as geometry. Its "Tool of the operation"
      option goes, because a design tool does not read operations (R-DOM-4). It takes a typed diameter or a tool from
      the project's tools (Setup).
    - The **box generator** and the **finger joint tool** stop drawing reliefs. When they create the outside cut, they
      set `corners` on that operation instead.
    - Projects with **drawn dogbones** keep them. Optionally, a later offer (legacy, §1.7) uses the relief matcher to
      turn them back into sharp corners and set the operation setting.

### 7. Settings schema

```rust
pub struct Field { pub key: &'static str, pub label: &'static str, pub kind: FieldKind, pub advanced: bool, pub help: &'static str }
pub enum FieldKind { Length { min: f64, max: f64 }, Angle, Percent, Count { min: i64, max: i64 }, Bool,
                     Choice(&'static [(&'static str, &'static str)]), ToolRef { shapes: &'static [&'static str] }, Text }
pub trait Settings: Serialize + DeserializeOwned + Default { fn schema() -> &'static [Field]; }
```

- The schema is written by hand, with no derive macro at first. A test checks it against the serde form (T16).
- Used by `ShapeTool::Params`, generator params, the `…P` operation structs and post properties. The post manifest's
  property definitions convert to `Field`.
- One generic form in the GUI renders a schema in the user's units (`units.rs`) and languages (`i18n`). Hand-written
  forms stay where the layout matters, such as the operation card's top rows.

### 8. Extension points

| Registry | Trait | Crate | Built-ins today |
|---|---|---|---|
| Shape tools | `ShapeTool` | putia-tools | offset, array, combine, fillet/chamfer/dogbone, align, mirror, nest, finger joint, clean up, box, surface, relief from shapes |
| Canvas tools | `CanvasTool` | gui | select, line, rectangle, ellipse, polygon, point, text placement, node edit, trim/extend, tabs, measure |
| Generators | `Generator` | putia-tools | fingers, box, text, text along a shape, relief from shapes |
| Importers | `Importer { exts, import(bytes) -> Imported }` | putia-io | svg, dxf, bitmap (trace), stl/obj |
| Import passes | `ImportPass { run(&Imported, &Document) -> Vec<Note \| Offer> }` | putia-tools | open-contours notice |
| Checks | `Check { run(&Output, &ProjectData) -> Vec<Finding> }` | putia-cam | the checks in `checks.rs` |
| Canvas overlays | `CanvasOverlay` | gui | loose ends, clamp hits, check markers, simplify dots |
| Posts | `Post` (exists) | putia-post | the five built-in dialects, TX-35 |

- Each registry is an explicit function, in display order. Ids are unique (T10).
- An `Offer { text, tool: &'static str, params: Value }` shows in the banner with one button. The button opens the
  tool with those params and its preview. An offer never applies anything by itself.

### 9. Crates

| Crate | Holds | May depend on |
|---|---|---|
| `putia-geom` | clip, arcs, trim, offsets, geometry helpers | clipper-sys |
| `putia-model` | model, ids, legacy reading, `Document`, `Edit`, `History`, settings schema | geom |
| `putia-io` | svg, dxf, bitmap, fonts and text outlines, linetext, models | model, geom |
| `putia-tools` | shape operations, joints, cleanup, nest, generators, the shape tool registry, import passes | model, geom, io |
| `putia-ir` | `Program`, `Event` | — |
| `putia-post` | post engine, packages, check | ir |
| `putia-cam` | toolpath, kind modules, relief, rest, sim, checks, feeds, pieces, split | model, geom, ir, post |
| `putia-verify` | replay, verify, summary, cross-check | ir |
| `putia-app` | runs the document, `ToolHost`, jobs, sessions and files, machines and tool libraries, setup, samples, setup sheet | all of the above |
| `putiacnc-core` | a facade that re-exports, for the CLI and during migration | all of the above |
| `putiacnc-gui` | egui only | app (and the facade) |

**Forbidden dependencies** (T15):
- `putia-verify` on cam, post or tools.
- Any crate other than `putiacnc-gui` on egui or eframe.
- `putia-model` on io, tools or cam.
- `putia-geom` on model.
- `putia-tools` on cam.

### 10. App and GUI

```rust
pub struct App { doc: Document, view: ViewState, ws: Workspace, tools: ToolHost, jobs: Jobs, prefs: Prefs, ui: UiState }
```

- `ViewState`: cameras, zoom and the visibility toggles. `UiState`: banners, open windows and file dialogs.
- **Jobs**: `jobs.submit(kind, revs, f)` runs `f` on a worker thread with a cancel token. The latest job of each kind
  wins, and a result for older `revs` is dropped. Used for generation, checks, tracing, heavy generators and (later)
  joint detection.

**Workspaces:**

| | Design | Operations |
|---|---|---|
| Left panel | stock (setup card), layers, imported drawings | stock and clamps (setup cards), machine |
| Canvas | edits geometry; drawing tools | shows the design without editing it; clicks pick shapes for an operation; tabs |
| Right panel | properties of the selection (size, position, provenance params) | operations list and card, G-code, info |
| Views | 2D | 2D / split / 3D preview |
| Toolbar undo | `Scope::Design` | `Scope::Ops` |
| Menus | tools with `Workspace::Design`/`Both` | tools with `Workspace::Operations`/`Both`, Export |

Switching tabs keeps the 2D view, the zoom and the selection. Generation keeps running in the background in both tabs.

## Requirements

**Document**
- **R-DOC-1** Every change to project data goes through `Document::apply` or a transaction. `putia-model` gives no
  `&mut ProjectData` outside itself (after phase 4).
- **R-DOC-2** Every shape has a `ShapeId`, unique in the document, stable across save and load, and never reused.
  Old files get `1..n` in file order.
- **R-DOC-3** `apply` is atomic. An invalid edit changes nothing and returns an error naming the key.
- **R-DOC-4** Each domain's revision rises on every change to it, undo and redo included. Derived results are keyed by
  revisions.
- **R-DOC-5** `edit_raw` exists only during phases 1–4. No call is left after phase 4.

**History**
- **R-HIST-1** One command is one entry. One gesture (drag, slider, typing in a field until it loses focus) is one entry.
- **R-HIST-2** Undo, then redo, of any entry gives back exactly the same data (equal serde JSON).
- **R-HIST-3** An entry takes at most 2 × the heap size of the changed values + 512 bytes, whatever the size of the
  untouched data.
- **R-HIST-4** Applying, undoing or redoing a single-shape entry in a 100,000-shape project takes at most 5 ms (release
  build, excluding generation).
- **R-HIST-5** The history is bounded by `max_entries` (500) and `max_bytes` (256 MiB). The oldest entries go first;
  the newest is always kept.
- **R-HIST-6** Scoped undo (All, Design, Operations) splits non-atomic entries by domain and undoes atomic entries only
  whole. No order of scoped undos and redos panics, breaks an invariant, or makes `toolpath::generate` fail.
- **R-HIST-7** Undo and redo never run generators.
- **R-HIST-8** The modified flag comes from the history position compared with the saved position.
- **R-HIST-9** Undo restores the selection from before the command, and redo the one after (existing ids only).
- **R-HIST-10** Esc during a gesture cancels it. The data is as before the gesture, and no entry is added.
- **R-HIST-11** A new entry clears the redo entries whose domains overlap it.

**Domains**
- **R-DOM-1** Every `ProjectData` field belongs to exactly one domain (§1.2).
- **R-DOM-2** Operations refer to shapes through `ShapeSel`. Unknown ids are skipped by generation and the UI, and kept
  in the file.
- **R-DOM-3** A shape can be in several operations, each with its own settings and tabs (as since PR #11).
- **R-DOM-4** Design tools and generators read Setup and Design only. The listed exceptions write operations and do not
  read them: the box's outside cut, Surface, Photo V-carve, inlay, the samples.

**Tools**
- **R-TOOL-1** Every shape tool has an id, a workspace, a style, `available` (with a reason when not), and a pure `run`
  that returns an `Edit`.
- **R-TOOL-2** The preview shows exactly the `Edit` that Apply commits, for the same params and the same revision.
- **R-TOOL-3** Menus, the palette and the shortcut list are built from the registries. Adding a tool changes no file
  outside its own modules and the registry lists.
- **R-TOOL-4** The dialog shell applies the button rules: Once has OK/Cancel, Repeat has Apply/Close, and Esc closes.
- **R-TOOL-5** Tool state lives in `ToolHost`, not in `App` fields.

**Generators**
- **R-GEN-1** Provenance replaces `fj` and `ShapeGroup.text`. Both are read from old files and give the same shapes.
- **R-GEN-2** A change to a dependency regenerates every group that depends on it, in the same history entry.
- **R-GEN-3** A group whose members were edited loses its provenance (stale). Moving the group does not count as an edit.
- **R-GEN-4** Unfit leaves the shapes as they are and shows a warning.

**Operations**
- **R-OP-1** Operation kinds are an enum, and the file layout is unchanged.
- **R-OP-2** Each kind's generation is in its own module. No string comparison of operation kinds is left (`kind == "`).
- **R-OP-3** Corner reliefs are an operation setting, off by default. The box generator and the finger joint tool set
  it on the operations they create instead of drawing reliefs.

**Settings and extension**
- **R-SET-1** Every settings type has a schema whose keys match its serde keys.
- **R-SET-2** The generic form renders a schema in the user's units and language. Post properties use the same form.
- **R-EXT-1** Every registry in §8 exists, with unique ids, in display order.
- **R-EXT-2** An import pass can return offers. An offer opens its tool with a preview and never applies by itself.

**Crates and UI**
- **R-CRATE-1** The dependency rules of §9 hold.
- **R-UI-1** There is a Design tab and an Operations tab. The setup cards are in both. Switching keeps the view, zoom and
  selection.
- **R-UI-2** The toolbar undo in each tab uses that tab's scope. Ctrl+Z and the Edit menu use `Scope::All`.

**Compatibility**
- **R-COMP-1** Every project in `tests/data`, `examples/projects` and the samples loads. Its G-code is byte-identical to
  the golden files in every phase. The one exception is phase 7, and only for projects made fresh by the sample, box or
  finger joint code: their reliefs move from the drawing into the operation, so their goldens change, each with its
  reason. Saved projects keep their drawn reliefs and their output.
- **R-COMP-2** Save → load → save gives identical JSON. Converting an old file loses no field that is read today.

**Legacy code**
- **R-LEG-1** Every piece of code that exists only for an older format is under the `legacy` feature, carries a
  `LEGACY(<version>)` marker and has a row in `docs/legacy.md`. The markers and the rows match.
- **R-LEG-2** The workspace builds, and passes the tests that use current-format files, without the `legacy` feature.
- **R-LEG-3** Without the `legacy` feature, a file with an older `ProjectFile.v` is refused with a message naming the
  release that converts it. It is never half read.
- **R-LEG-4** `ProjectFile.v` goes up with every change to the file format. Phase 2 sets it to 2.
- **R-LEG-5** The last release before a major version that drops legacy code reads every older format, and offers
  `putia-gcode --upgrade`.

## Verification

Every phase passes `cargo test --workspace`, clippy with `-D warnings`, the golden tests, and the tests below that apply
to it.

| # | Test | Where | What it checks | Covers |
|---|---|---|---|---|
| T1 | History properties | `tests/history_props.rs` | Seeded random command sequences on every fixture project: add, move, resize, delete and duplicate shapes; groups and layers; stock and machine changes; add, edit, reorder and delete operations; tools. Commands come from `gui/src/fuzz.rs`'s actions, moved into core as `Edit`s. After each sequence: undo all equals the start (JSON), redo all equals the end, and random scoped undo/redo keeps the invariants and lets `toolpath::generate` succeed. 1,000 seeds in CI, 100,000 with `--ignored`. | R-HIST-2, -6, -11, R-DOC-3 |
| T2 | History memory | `tests/history_memory.rs` | A synthetic project with 100,000 rectangles, an 8 MB relief and a backdrop. 1,000 single-shape moves leave `History::bytes()` at most 1,000 × (2 × the shape's heap size + 512). A stock-thickness change is at most 4 KB. Moving the relief does not count the height map twice. The limits drop the oldest entries first. | R-HIST-3, -5 |
| T3 | History speed | `#[ignore]` perf test, numbers in `docs/testing.md` | Apply, undo and redo of a single-shape entry in the T2 project: at most 5 ms each (release). | R-HIST-4 |
| T4 | History units | `src/history.rs` (putia-model) | Every row of the merge table; gesture commit and cancel; splitting by domain; atomic entries; the redo-clearing rule; the saved marker; restoring the selection; the bytes count. | R-HIST-1, -7…-11 |
| T5 | Existing history tests | `src/history.rs` | Today's scope tests, rewritten for entries, with the same intent. | R-HIST-6 |
| T6 | Ids | `tests/ids.rs` | Old files get `1..n` in order; ids are stable across save and load; paste, import, duplicate and generators get fresh ids; an id is never reused after delete → undo → new shape. | R-DOC-2 |
| T7 | Compatibility | `tests/compat.rs` | Round trip of every fixture; old flat operations → `OpKind` → the same JSON; `fj`/`text` → provenance → identical regenerated shapes; `LoopData.op` → `ShapeSel` with the same order. | R-COMP-2, R-GEN-1, R-OP-1 |
| T8 | Golden files | `tests/golden.rs` (exists) | Byte-identical G-code in every phase except 7. | R-COMP-1 |
| T9 | Tool contract | `tests/tools.rs` | For every registered shape tool on generated selections of the fixtures: an `available` error has a non-empty reason; `run` twice gives the same result; `apply(run())` then undo gives the same JSON; the preview edit equals the applied edit. | R-TOOL-1, -2 |
| T10 | Registries | `tests/registry.rs` | Unique ids in every registry; every tool once in the menu model of its workspace; unique shortcuts. | R-EXT-1, R-TOOL-3 |
| T11 | Dialog audit | `gui/src/audit.rs` (extended) | Every tool from the registry drawn in the shell in every size and unit: the button labels, row and order for its style; Esc closes. | R-TOOL-4 |
| T12 | Regeneration | `tests/regen.rs` | Changing `stock.t` through the document re-cuts the fingers and the box in the same entry, and one undo restores both; edited members → stale; a thickness that does not fit → warning, shapes unchanged; the round limit. | R-GEN-2…-4, R-HIST-7 |
| T13 | Operations select shapes | `tests/ops_select.rs`, `tests/shared_geometry.rs` | The shared-geometry tests of PR #11 pass unchanged in what they assert (both operations generated, own settings and tabs, split exports); a `Layer` selector picks up a shape added later; a deleted shape is skipped and comes back into the operation after undo. | R-DOM-2, -3 |
| T14 | Reliefs in operations | `tests/corner_ops.rs` | Phase 7: an operation's relief on a sharp-cornered shape matches dogbones drawn with `joints::reliefs` for the same tool, within 0.01 mm (Hausdorff distance between the toolpaths); with the setting off the goldens are unchanged; a box made after phase 7 (sharp plates, `corners` set on its outside cut) cuts the same as a box made before it, within the same tolerance. | R-OP-3 |
| T15 | Architecture | `tests/arch.rs` | Parses every crate's `Cargo.toml` against §9's rules; a source scan for `kind == "` (after phase 6) and `edit_raw` (after phase 4). | R-CRATE-1, R-OP-2, R-DOC-5 |
| T16 | Settings schema | `tests/settings.rs` | For every `Settings` type, the schema keys equal the serde keys of its default value; `Length` fields convert in inches. | R-SET-1 |
| T17 | Jobs | `src/jobs.rs` (putia-app) | With fake jobs: the latest wins, a cancelled job's result is dropped, a result for older revisions is dropped. | R-DOC-4 |
| T18 | UI | `scripts/shot.sh`, `scripts/shot-sweep.py`, `layout_tests`, `fuzz.rs` | Both tabs (light and dark, mm and inches) by screenshot, looked at; fuzz with tab switches; the flow import DXF → edit → Operations → export, and the same through `putia-gcode`. | R-UI-1, -2 |
| T19 | Extension acceptance | review, plus the joint-fit tests | When joint fitting lands: the diff adds modules and registry lines only; a 3 mm box, detected and fitted to 6 mm, equals a box generated at 6 mm. | Goal 1 |
| T20 | Legacy code | `tests/legacy.rs`, CI | CI runs `cargo check --workspace --no-default-features` and the tests that use current-format files without `legacy`. A source scan checks that every `LEGACY(` marker has a row in `docs/legacy.md` and every row has a marker, that each marker sits under `cfg(feature = "legacy")`, and that the old field names (`fj`, `op` on a shape, `TabPt.l`, the flat operation fields) appear only in legacy code. A file with `v` = 1 is refused without the feature, with the message, and opens with it. | R-LEG-1…-4 |

## Roadmap

Each phase merges only when its gate passes. Phases 1–6 and 8–9 change no G-code. From phase 0 on, every phase that adds
legacy code marks it and lists it (R-LEG-1); T20 is part of every gate.

| Phase | Content | Gate |
|---|---|---|
| 0 | Baseline: round-trip test over the fixtures; skeleton of the architecture test; a generator for the synthetic large project; today's history memory measured on it and written into `docs/testing.md`; the `legacy` feature, `docs/legacy.md`, and today's migration code listed and marked (§1.7) | T7 (round trip), T8, T20 |
| 1 | `ShapeId`, `Blob`, `Document`, `Edit`, transactions, per-command `History` with revisions; all 76 `hist.record*` sites moved to `edit_raw` or typed edits | T1–T6, T8 |
| 2 | The three domains, `ShapeSel` and its migration; `TabPt` by id; `gcode` out of the document; `ProjectFile.v` = 2; `op` written in today's form for one release (D6); the recovery copy keyed by `Revs` | T7, T8, T13, T20 |
| 3 | `ShapeTool`, the registry, `ToolHost`, the dialog shell, menus from the registry; port Offset and Fingers first, then every tool | T9–T11 |
| 4 | Design and Operations tabs, scoped toolbar undo, `CanvasTool`; `edit_raw` removed | T15 (`edit_raw`), T18 |
| 5 | Provenance, `Generator`, regeneration in `apply`; fingers, box and text moved; `refit_fingers` deleted | T12 |
| 6 | `OpKind`, kind modules, the settings schema and generic form, post properties on the same form | T7, T15, T16 |
| 7 | Corner reliefs as an operation setting; the box and finger joint tools set it instead of drawing reliefs; Dogbone in Fillet and chamfer without "Tool of the operation" | T14, reviewed new goldens |
| 8 | The crate split | T15 |
| 9 | `App` split, `Jobs` | T17, T18 |

**Order relative to the post work.** Post phase 4c is merged. The post sprint's phases 5 (Rhai handlers) and 6 are open.
- Phases 0–5 hardly touch `src/post/` and can start now.
- Phase 2 changes how `toolpath.rs` collects each operation's shapes (one place).
- Phase 6 puts post properties on the shared settings schema. If post phase 5 is in progress at the same time, phase 6
  converts the properties through an adapter in `src/post/props.rs` and leaves the engine alone, so the two do not edit
  the same code.

## Decisions and risks

**Decisions**

| # | Decision | Status |
|---|---|---|
| D1 | Undo records inverse changes in the document (§3), not snapshots and not hand-written commands | Accepted |
| D2 | Corner reliefs are an operation setting (§6). Design never reads Operations; the Dogbone drawing tool takes a typed diameter or a project tool. | Accepted |
| D3 | References from operations to shapes are weak (skipped when missing, kept in the file) | Accepted |
| D4 | Registries are compiled in, as explicit lists. No dynamic loading. | Accepted |
| D5 | Enums for closed sets (operation kinds, domains, keys); traits for open sets (tools, generators, importers, checks, overlays) | Accepted |
| D6 | For one release after phase 2, files also write `op` on each shape in today's form (a number, or an array when shared, as since PR #11), so the version before phase 2 reads them. On load, `shapes` wins when present. Marked as legacy code (§1.7). | Accepted |
| D7 | History defaults: 500 entries, 256 MiB, selection restored | Accepted |
| D8 | All backward compatibility and migration code is legacy code: behind the `legacy` feature, marked, listed in `docs/legacy.md` (§1.7). A later major version drops it all; the last release before it is the migration path. | Accepted |

**Risks**

| Risk | Impact | Mitigation |
|---|---|---|
| A ported call site misses a change | Undo leaves part of an edit in place | `edit_raw` compares the whole project during the move; T1 fuzzing; `&mut ProjectData` private after phase 4 |
| A bug in the inverse logic | A corrupted project after undo | One implementation for all edits; T1 property tests; in debug builds, invariants checked after every apply and undo, and every 50th entry compared with a full snapshot |
| Scoped undo surprises users | "Undo did not undo what I expected" | Entries have labels ("Undo Move 3 shapes"), shown on the buttons' hover; atomic entries are never split |
| Back and forth between the two tabs feels slow | People stop using the Operations tab | Layer and group selectors; switching keeps the view; generation keeps running; check with users after phase 4 |
| Changing an operation's kind loses the other kinds' settings (the flat struct keeps them today) | Small loss of settings | Keep the last params of each kind in the operation for the session; decide in phase 6 whether to save them |
| The crate split causes churn | Long-lived branches | Done last; the `putiacnc-core` facade keeps paths working |
| Conflicts with the post work | Merge pain in `toolpath.rs` and `src/post/` | Order as in the roadmap; phase 6 touches post properties only through an adapter while post phase 5 is open |
| The build without `legacy` stops compiling, or legacy code spreads unmarked | The major version becomes a hunt instead of a deletion | CI checks the build without the feature; T20 matches markers, list and old field names in every gate |
| Users skip the last pre-major release | Their old files no longer open | The refusal message names the release to use; `putia-gcode --upgrade` converts folders of files; the release notes say it |
