# Plugin architecture — Design Specification

2026-11-29 · drafted from a review of `main` at 8cd152a (v0.8.0)

## Summary

Make a toolpath strategy a module that plugs in without touching the generator's emitter, the posts, the read-back or the window.
Three stages with typed data between them: geometry IR → strategy (`ToolpathStrategy`) → emission (the existing `Program` IR and
`post::Post`). The first concrete target: a V-carve along the medial axis (`vcarve_mat`) added as one new module and one registry
line, with no golden file of an existing operation changing.

The review's main finding: the crate split the brief asks for already exists. `putiacnc-core` has no egui dependency, `putia-gcode`
is a headless consumer, and emission is already decoupled (`program::Program` → `post::Post`, read back independently by
`verify`/`crosscheck`). The coupling that blocks pluggable strategies sits elsewhere: inside `toolpath.rs`, in the stringly-typed
operation kind, and in a handful of GUI files that still decide things.

## Background

### Where the boundaries already hold (v0.8.0)

| Boundary | Where | State |
|---|---|---|
| Window ↔ core | `gui/` depends on `putiacnc-core`; core has no GUI dependency | holds |
| Headless use | `src/bin/putia-gcode.rs`, `tests/cli.rs` | holds |
| Generator ↔ text | `program::{Program, Event}` (48-byte events, IR), `post::Post` + `Caps`, template engine, packages | holds |
| Text ↔ check | `verify`, `replay`, `crosscheck` read the final text only (rule in `ARCHITECTURE.md`) | holds, enforced by review only |
| Safety net | `tests/golden.rs` + `tests/golden/` (every example × dialect × mm/in × arcs × split), `random_projects` (5000 seeds in release), `replay`, `crosscheck` | strong |

### What blocks pluggable strategies

| # | Problem | Evidence | Why it blocks |
|---|---|---|---|
| A1 | One function plans, dispatches and emits | `toolpath::generate_with`, `src/toolpath.rs:1902-2474` (573 lines): machine-limit clamping, `if kind == …` dispatch, inline V-carve/inlay/drill planning, post render, read-back | A new strategy means editing this function |
| A2 | Strategies write straight into the emitter | Strategy code reads or writes `Em` state ~98 times (`e.pn` 13, `e.ev` 12, `e.cur` 12, `e.alt` 10, `e.moves` 7, `e.link_ok`, `e.last_ring`, `e.troch` event ranges) | No pure "plan" step to test, cache or swap |
| A3 | The operation kind is a free string | 235 `kind == "…"` / `"pocket" =>` checks in 19 files: `gui/src/panels/project.rs` 77, `src/toolpath.rs` 55, `src/checks.rs` 20, `src/shapes.rs` 15, `src/setupsheet.rs` 15, `src/multiop.rs` 9 … The add-operation bar is a fixed array (`panels/project.rs:299`) | Each new kind needs edits across the GUI, checks, summary, setup sheet |
| A4 | One parameter bag for every kind | `model::OpParams`: ~45 fields; `tool2` = inlay flat / V-carve clear / relief rough, `rest` = pocket corner cutter / relief detail ball | No per-strategy schema, no type safety, no generic form |
| A5 | Fixed three tools per operation | `Move.alt`/`Move.det`, `Move::slot() = op * 3 + which` (`sim.rs`), `checks::tool_of(d, op, which)` | A strategy with a fourth tool does not fit |
| A6 | Diagnostics are translated prose | `Output.notes: Vec<String>` via `tr_f` (108 calls in `toolpath.rs`, 26 in `checks.rs`); `gui/src/units.rs::localize` re-parses the text to turn "12 mm" into inches; core depends on `sys-locale` | Front ends parse strings; a strategy cannot add a note without touching translations |
| A7 | Decisions in GUI files | `gui/src/nest.rs::nest_selection` (outline/hole classification by containment depth, placement), `gui/src/array.rs::array_selection` (arc-length parametrisation, polar copies), `gui/src/align.rs::align_selection` (align, distribute), `gui/src/osnap.rs` (snap points, segment intersection); their tests need an `App` | Breaks the "decisions in core with a test" rule; not reachable headless |
| A8 | No command layer | 301 direct writes to `project.data` in ~25 GUI files, 81 `hist.record*` and 94 `touch()` calls, each site remembering both | Edits are not reproducible headless, not scriptable |
| A9 | Shape identity is a vector index | `TabPt.l: usize`, `App.sel: BTreeSet<usize>`, `shapes::tabs_after_delete` remaps indices | Fragile references for anything stored per shape |
| A10 | Curves are lost at import | DXF ARC/CIRCLE/bulge/SPLINE and SVG curves are flattened to `LoopData.pts: Vec<i64>` (µm polyline); posts re-fit arcs afterwards (`arcs::fit_items_from`) | Offsets and arcs are approximations of approximations |
| A11 | Whole-project regeneration | `gui/src/app/generate.rs::start_generation` clones the project and regenerates every operation; old results are dropped, not cancelled; `stale.rs` already knows which operations changed | Cost grows with every operation; heavy strategies (MAT, relief) make it worse |
| A12 | Small smells in the hot path | Used tools found by `serde_json::to_string(&d.ops).contains(tool_id)` (`toolpath.rs:1916`); `Tool.shape: String` parsed by `ShapeKind::parse` | Symptoms of A3/A4 |

### Data structures: verdict

- **Serializable:** yes. Everything in `model` is serde with defaults; the file format is stable and compact (µm integers).
- **Agnostic enough for a trait system:** no. `OpParams` is a union of every kind's settings, the kind is a string, tools are
  addressed by fixed slots, shapes by index, and the strategy's inputs are the whole `ProjectData`.
- **Keep:** the µm integer polyline as storage and Clipper input (exact, deterministic, pinned by the goldens), `Program`/`Event`,
  `post::Post`, `ReadBack`.

## Goals and non-goals

Goals:

1. A strategy is a type implementing `ToolpathStrategy`; it receives only `MachiningContext`, `GeometrySet` and its own typed
   params, and returns a `Toolpath` and `Diagnostic`s. Checked: strategies compile in a module that cannot name `ProjectData`,
   `Em`, `Program` or `post` (crate boundary, phase 2).
2. Adding a strategy touches its module and one registry line. Checked: the `vcarve_mat` PR's diff outside its module is the
   registry line, its golden file, and test registrations.
3. Every existing operation writes byte-identical G-code and notes through every phase until a phase says otherwise. Checked:
   golden matrix and snapshots unchanged.
4. Air cuts, feeds after custom values and machine limits, tool changes, modal axes and feeds, time estimate: one place
   (`lower`), applied to every strategy alike.
5. No `kind == "…"` outside the strategy modules and the storage layer. Checked: a lint test like `disabled_lint.rs`.
6. Editing one operation re-plans only that operation; a newer edit cancels a running plan.

Non-goals:

- Runtime-loaded native plugins (dylib/`abi_stable`): no stable Rust ABI, unsafe to load, hard to test. The data boundary is
  serde-able so a WASM host can be added later; not in this sprint.
- Changing the project file format. New keys are additive; old files load unchanged; nothing is converted (CLAUDE.md, "No legacy
  readers").
- Replacing Clipper or the post engine.
- Changing `verify`/`replay` (they stay independent; the crate split only makes the rule compile-checked).

## Architecture

```
            import (svg, dxf, text, bitmap)
                        │ geom IR (bulge polylines, mm)
                        ▼
ProjectData ──► resolve(op) ──► GeometrySet + MachiningContext + params (JSON object of the op)
                                          │
                                          ▼
                        StrategyRegistry.get(kind).plan_value(…)      ◄── one module per strategy
                                          │ Toolpath (passes of steps; symbolic Z and feeds; ToolRole)
                                          ▼
                        lower (today's Em): air lift, feeds, tool changes, modal axes, Move list, time
                                          │ Program (existing IR)
                                          ▼
                        post::Post::render (existing engine + packages) ──► text ──► verify / crosscheck (unchanged)
```

Crates after the sprint (`putiacnc-core` stays as a facade that re-exports, so `gui/` and the CLI imports do not change):

| Crate | Holds | May depend on |
|---|---|---|
| `putiacnc-program` | `Program`, `Event`, `ToolRef`, `Xyz` | — |
| `putiacnc-geom` | geom IR, `Kernel` (Clipper wrapper `clip`), arcs | — |
| `putiacnc-cam` | context, `Toolpath`, strategies, registry, `lower` | program, geom |
| `putiacnc-post` | `Post`, `Caps`, engine, packages, `ReadBack` description | program |
| `putiacnc-verify` | `verify`, `replay`, `crosscheck` reader | program (for `crosscheck` only) |
| `putiacnc-io` | svg, dxf, text, bitmap → geom IR | geom |
| `putiacnc-project` | model, shapes, history, changes, selection, `edit` commands | geom, cam, post, io |

`putiacnc-verify` not depending on `putiacnc-cam` or `putiacnc-post` turns the independence rule from a review rule into a
compile error.

## Phase 1: Decoupling

The crate boundary exists; this phase removes the decisions still in `gui/`, gives the core one entry for edits, and makes core
output data instead of prose.

1. **Move GUI decisions into core, tests with them** (A7).
   - `gui/src/nest.rs::nest_selection` → `nest::parts_of(&ProjectData, &[Vec<usize>]) -> Vec<nest::Part>` and
     `nest::apply(&mut ProjectData, &units, &Fitting)`; the dialog keeps reading the form and calling these.
   - `gui/src/array.rs::array_selection` → `array::{grid, circular, along}(…) -> Vec<Step>` and `array::apply`.
   - `gui/src/align.rs::align_selection` → `alignment::{align, distribute}` (next to the existing `alignment::correction`).
   - `gui/src/osnap.rs::find` → `snap::find` (pure geometry; the GUI passes the pointer and tolerance).
   - The `#[cfg(test)]` cases move to core and stop needing an `App`; the GUI keeps one smoke test per dialog.
2. **A command layer** (A8): `edit::Command` (enum or trait) with `apply(&mut ProjectData) -> Result<Applied, String>` and a
   `label()`; `App::run(cmd)` is the only place that calls `hist.record_named` and `touch()`. Migrate file by file, starting with
   the files of step 1, then `app/edit.rs`, `fingers.rs`, `corners.rs`, `layers.rs`, `text.rs`. Drags (`canvas/mod.rs` resize and
   rotate) keep `record_once` semantics through `App::run_continuous`.
3. **Structured diagnostics** (A6): `Diagnostic { code, severity, op, args: [(name, Arg::Length | Count | Percent | Text)] }` for
   generation, `checks`, `pieces`, `split`. Front ends format: `tr(code)` plus unit-aware argument formatting. English mm
   formatting must reproduce today's notes byte for byte (the golden matrix compares notes). Then delete `gui/src/units.rs::localize`
   and move `sys-locale` out of the core.
4. **Split the leaf crates** that are already clean: `putiacnc-program`, `putiacnc-post`, `putiacnc-verify`, `putiacnc-io`, with the
   `putiacnc-core` facade. `putiacnc-cam` waits for phase 2 (it is `toolpath.rs`).
5. **Generation service**: `cam::Generator { cancel: CancelToken }` used by both `App::start_generation` and the CLI; a newer
   edit cancels the running one instead of discarding its result later.

Gate: no golden change; `gui/src/fuzz.rs` (random action sequences) passes; history step names unchanged; `cargo tree` shows
`putiacnc-verify` without `putiacnc-post`.

## Phase 2: The trait API

### Types

Compiled and tested against `putiacnc-core` 0.8.0 in [`skeleton/`](skeleton/src/strategy.rs) (8 tests; see "Verification").

```rust
pub trait ToolpathStrategy: Send + Sync + 'static {
    /// The strategy's settings: a typed view of the operation's JSON object (same keys as `OpParams`).
    type Params: Serialize + DeserializeOwned + Default + Send + Sync;
    fn descriptor(&self) -> &'static StrategyDescriptor;
    /// Pure: same inputs, same Toolpath. No I/O, no globals, no locale.
    fn plan(&self, ctx: &MachiningContext, geom: &GeometrySet, params: &Self::Params, diag: &mut Diagnostics)
        -> Result<Toolpath, StrategyError>;
}

/// Object-safe face for the registry; blanket-implemented for every ToolpathStrategy. Checks tools against the descriptor,
/// deserializes params, checks cancellation, then calls plan.
pub trait DynStrategy: Send + Sync {
    fn descriptor(&self) -> &'static StrategyDescriptor;
    fn default_params(&self) -> serde_json::Value;
    fn plan_value(&self, ctx: &MachiningContext, geom: &GeometrySet, params: &serde_json::Value, diag: &mut Diagnostics)
        -> Result<Toolpath, StrategyError>;
}

pub struct StrategyDescriptor {
    pub id: &'static str,                     // the "type" key in the project file
    pub label: &'static str,
    pub geometry: GeometryNeeds,              // closed / open / points
    pub tools: &'static [ToolRequirement],    // role + accepted ToolShapes + required
    pub params: &'static [ParamField],        // key, label, help, kind (Length/Percent/Angle/Bool/Choice), optional
}
```

```rust
pub struct MachiningContext {
    pub op_index: usize,
    pub stock: StockBox,          // w, h, t; z = 0 at the top
    pub heights: Heights,         // safe, hop (no air lift: lower adds it)
    pub depth: f64,
    pub pass_depth: f64,
    pub tools: ToolSet,           // Primary / Secondary / Detail: ToolSpec with typed ToolShape, feeds already resolved
    pub direction: CutDirection,
    pub tolerance: f64,
    pub cancel: CancelToken,      // Arc<AtomicBool>; ctx.check_cancel()? in long loops
}
```

```rust
pub enum Z { Clear, At(f64) }                       // At: relative to the stock top
pub enum FeedClass { Cut, Plunge, Scaled(f64) }     // resolved to mm/min by lower
pub enum Step {
    Rapid { xy: Option<[f64; 2]>, z: Option<Z> },
    Plunge { z: f64 },
    Feed { to: [f64; 3], feed: FeedClass },
    Arc { to: [f64; 3], center: [f64; 2], cw: bool, feed: FeedClass },
    Dwell { seconds: f64 },
}
pub struct Pass { pub tool: ToolRole, pub number: u32, pub lap: bool, pub steps: Vec<Step> }
pub struct Toolpath { pub passes: Vec<Pass>, pub tab_marks: Vec<TabMark> }
```

Rules:

- Symbolic heights and feeds keep air cuts, custom feeds, machine limits and the time estimate out of every strategy (goal 4).
- `ToolRole` replaces `Move.alt`/`det` and the fixed three slots (A5); `Move` carries `tool: ToolRole`, `sim` keys slots by
  `(op, role)`.
- `ToolpathBuilder` has the emitter's verbs (`retract`, `hop`, `rapid_xy`, `plunge`, `cut`), so a helper moves over by replacing
  `&mut Em` with `&mut ToolpathBuilder`.
- Strategy-to-strategy reuse is composition through plain functions (`cam::pocket::rings(region, tool, …)`), not inheritance.
- Storage: `OpParams` gains `#[serde(flatten)] ext: serde_json::Map<String, Value>`, so a strategy's new keys survive load and save
  without editing `OpParams`. The file format does not change; `"type"` is the registry id.

### Steps

1. Add the types and `lower` (the current `Em`, fed from `Toolpath`). `generate_with` asks the registry first and falls back to the
   old branch. No strategy migrated. Gate: no golden change.
2. Extract one strategy per PR, simplest first: `drill` → profile (`outside`, `inside`, `online`: tabs, lead, helix, start points)
   → `pocket` (rest, adaptive, trochoidal, finish pass) → `vcarve` → `inlay`/`plug` → `draw` → `photo` → `relief`. Per strategy,
   replace each `Em` state read:
   - `e.cur` linking decisions → the builder's own position;
   - `e.troch` event ranges → a `Pass` flag `arc_fit`, turned into `Meta.troch` ranges by `lower`;
   - `e.moves.len() > before` → `!toolpath.is_empty()`;
   - `e.lead_skipped` / `e.helix_skipped` → diagnostics;
   - pass comments (`e.pn`, `e.lap`) → `Pass.number`, `Pass.lap`.
   Gate per PR: golden matrix and snapshots byte-identical, `random_projects` 5000 seeds clean, `replay` tests pass.
3. Split `putiacnc-cam` once `toolpath.rs` holds only `lower` and the frame (goal 1 becomes a compile check).
4. Descriptor-driven window and reports: the add-operation bar lists `registry.descriptors()`; the operation card draws the
   shared settings from `ParamField`s and keeps a per-id GUI hook for custom widgets; tool pickers filter by
   `ToolRequirement.accepts`; `checks`, `setupsheet`, `summary`, `multiop`, `why` ask the descriptor. Gate: the kind-string lint
   (goal 5), `tips` tests, `scripts/shot-sweep.py` with no unexplained picture change.
5. Per-operation cache keyed by a hash of (params JSON, `GeometrySet`, `ToolSet`, `Heights`, tolerance), driven by `stale.rs`.
   Gate: editing one of ten operations calls `plan` once (counting test).

## Phase 3: IR standardisation

### Geometry IR

- `Contour { verts: Vec<Vertex { p: [f64; 2], bulge: f64 }>, closed }`: lines and circular arcs (bulge = tan(sweep/4), the DXF
  `LWPOLYLINE` convention). Arcs map 1:1 to G2/G3 and to arc-aware offsetting.
- `GeometrySet { closed, open, points }` with `ShapeRef { id, contour, start }`: what an operation cuts, deduplicated and resolved.
- `Kernel` trait (`offset`, `boolean`, `area`, `simplify`) at the µm integer boundary; the first implementation is today's `clip`
  (Clipper 6.4), so the goldens do not move.
- Storage (additive, forward-safe): `LoopData` keeps `pts` as the flattened polyline every reader understands and gains an optional
  exact form `curve: Option<Vec<Vertex>>`. Generation prefers `curve`; a v0.8 build opening a newer file sees `pts`, as today.
  Every `shapes::*` transform updates both, or drops `curve`.
- Stable shape ids (A9): `LoopData.id: u64`, assigned when missing; `TabPt` and selections refer to ids. An id is assigned to every
  shape, it is not a conversion of an old value.

### Crates

| Crate | Use | Verdict |
|---|---|---|
| `clipper-sys` (Clipper 6.4, in use) | offsets, booleans on µm integers | keep as the kernel: exact, deterministic, pinned by the goldens |
| `kurbo` (already in `Cargo.lock` through `usvg`) | Bézier/arc types, tolerance-driven flattening, arc ↔ cubic | adopt for import and curve utilities |
| `cavalier_contours` | offsets and booleans of bulge polylines, keeping arcs | evaluate behind `Kernel` for profile/pocket; adopt per strategy only with deliberate, explained golden changes |
| `boostvoronoi` | segment Voronoi diagram on integer input (µm fits) | adopt for the medial axis (`vcarve_mat`) |
| `centerline` | medial axis built on `boostvoronoi` | evaluate; take only if maintained, otherwise keep the filtering in-house |
| `i_overlay` | pure-Rust integer booleans (and offsets in recent versions) | evaluate as a `Kernel` that removes the C++ toolchain and Clipper's exception-abort guard (`clip.rs`, `LIMIT`) |
| `geo-types` / `geo` | GIS-style f64 polygons, no arcs | edge adapter only (feature-gated), not the internal IR |
| `lyon` | GPU tessellation for rendering | not for the IR; the egui painter does not need it |
| `dxf` | full DXF reader | not now: the in-house reader (`src/dxf.rs`, tested) covers the entities; revisit on a missing entity |

Pin exact versions when each is adopted; each adoption is its own PR with the kernel behind a trait.

### Bridging importers to the IR

- `dxf`: ARC, CIRCLE, LWPOLYLINE/POLYLINE bulges → arc vertices directly; ELLIPSE, SPLINE → `kurbo` flattening (or biarcs) within
  `tolerance`; INSERT transforms applied to vertices and bulges (a mirror flips the bulge sign, as `flip()` already handles).
- `svg`: `usvg` normalises everything to lines, quads and cubics; cubics → biarcs within tolerance (exact arcs where the cubic is
  an arc approximation), else flatten.
- `text`: glyph quads → flatten as today, or biarcs.
- `bitmap`: traced polylines, unchanged.
- Every importer returns `Imported { contours, layers, size, diagnostics }`; the project layer turns contours into `LoopData`
  (`pts` + `curve`).

Gate: importing every file in `tests/data` and `examples/` gives the same `pts` as before (flattening unchanged); goldens unchanged
until a strategy opts in to arcs.

## Feature feasibility: V-carve along the medial axis

What is added:

1. `cam/strategies/vcarve_mat.rs` — `impl ToolpathStrategy for VCarveMat<M: MedialAxis>`: depth = r / tan(half angle), capped by
   the operation depth, the cone's full depth and the flat depth; one continuous cut per branch, nearest-first, staying down where
   branches meet at the same depth. Descriptor: closed geometry; `Primary` ∈ {V-bit, engraving, taper}, optional `Secondary` = flat
   (floor clearing); one param `flat`.
2. `MedialAxis` provider: `boostvoronoi` on the region's segments (µm integers), keep interior edges, drop edges from
   concave-vertex noise (an angle/Δr filter at `tolerance`), discretise parabolic edges, radius = distance to the edge's site.
3. Floor clearing with `ToolRole::Secondary` by calling `cam::pocket::rings` on the region offset by the V-bit's reach at the
   flat depth (composition).
4. One registry line; one golden file `tests/golden/vcarve_mat/…`; the kind added to `random_projects`.

What does not change, and why:

| Part | Why it is untouched |
|---|---|
| Post engine, packages, `Caps` | they consume `Program`; `lower` writes the same events for any strategy |
| `lower` (emitter) | it knows steps, roles and feed classes, not kinds; air cut, limits, tool changes come free |
| `verify`, `replay`, `crosscheck` | they read the text |
| `sim`, `checks`, 3D preview | they read `Move`s (with `ToolRole`) |
| Operation card, add-operation bar, tool pickers | drawn from the descriptor (after phase 2 step 4) |
| Existing goldens | the new kind cannot reach them; an unchanged matrix is the proof of non-interference |

Proof today: [`skeleton/src/tests.rs`](skeleton/src/tests.rs), `vcarve_mat_goes_through_the_existing_post_and_checker`. A strategy
that did not exist when `putiacnc-core` 0.8.0 was written is chosen by its `"type"` from the operation's JSON, planned, lowered,
written by the unchanged built-in GRBL post (`post::for_machine(&Machine::default())`) and read back by the unchanged
`verify::read` + `crosscheck::Checker`, with `git diff src/` empty. The output, a 40 × 20 mm rectangle with a 90° V-bit:

```
G0 Z5
(Tool: v90)
M3 S18000
(Pass 1)
G1 Z0 F300
G1 X10 Y10 Z-10 F1200
(Pass 2)
G1 X30
(Pass 3)
G1 X40 Y0 Z0
(Pass 4)
G0 Z1
G0 X30 Y10
G1 Z-10 F300
G1 X40 Y20 Z0 F1200
(Pass 5)
…
```

Limit of the proof: the window part holds only after phase 2 step 4. Today a new kind still needs edits in
`gui/src/panels/project.rs` (77 kind checks).

## Verification

| Goal | How |
|---|---|
| 1 | phase 2 step 3: strategies in `putiacnc-cam`, which cannot depend on `putiacnc-project` or `putiacnc-post` |
| 2 | the `vcarve_mat` PR's diff |
| 3 | `cargo test --test golden` byte-identical per PR; `UPDATE_SNAPSHOTS`/`UPDATE_GOLDEN` only in a PR that says why, per file |
| 4 | `skeleton` test `air_cut_is_applied_once_for_every_strategy`; in the crate, `tests/air.rs` over every registered kind |
| 5 | a lint test that greps for kind literals outside `cam/strategies/` and `model.rs` |
| 6 | a counting test on the cache; a cancel test (`skeleton`: `cancelling_stops_a_plan`) |

The skeleton: `cargo test --manifest-path docs/devlog/archived-toolpath-architecture/skeleton/Cargo.toml` (not a workspace member; 8 tests;
clippy `-D warnings` clean on 2026-11-29).

## Roadmap

| Phase | What | Gate | Status | PR |
| --- | --- | --- | --- | --- |
| 0 | Coverage: a golden case for every option branch that phase 2 moves (list them from `toolpath.rs`), generation timing baseline | goldens added, none changed | open | |
| 1 | Decoupling: GUI decisions to core, command layer, structured diagnostics, leaf crates, generation service | no golden change, fuzz passes, `cargo tree` shows the DAG | open | |
| 2 | Trait API: types and `lower`, strategies extracted one per PR, `putiacnc-cam`, descriptor-driven window, per-op cache | per PR: byte-identical goldens, 5000 random seeds | open | |
| 3 | IR: geom IR and `Kernel`, `curve` beside `pts`, stable shape ids, importers keep arcs | importers give the same `pts`; goldens unchanged | open | |
| 4 | `vcarve_mat` with `boostvoronoi`, floor clearing, golden, random projects | existing goldens unchanged; new golden reviewed | open | |

## Risks and decisions

| Risk | Impact | Mitigation |
|---|---|---|
| Extraction changes G-code subtly (move order, modal feed, pass comments) | wrong cuts | one strategy per PR; byte-identical goldens; `random_projects` 5000 seeds in release |
| `#[serde(flatten)]` on `OpParams` changes what is saved for files with unknown keys (now kept, not dropped) | file churn | a test that loads and saves every example and compares |
| Symbolic `FeedClass` cannot express a strategy's feed | blocked strategy | `Scaled(k)`; add classes, never raw mm/min in strategies |
| Crate split churns imports | merge pain | the `putiacnc-core` facade re-exports; split after the code is already separated |
| MAT noise on flattened curves | spurious branches, gouges | prune by angle/Δr; depth never exceeds the true distance to the edge; simulator check like the current V-carve accuracy test |
| Phase 5 of the previous sprint (Rhai post handlers) overlaps | duplicated plugin mechanisms | Rhai stays for posts; strategies are Rust (performance); WASM only if user strategies are asked for |

| Date | Question | Decision | Effect |
|---|---|---|---|
| 2026-11-29 | Runtime plugins? | No: compile-time registry; serde-able boundary keeps WASM possible | no `abi_stable`/`libloading` |
| 2026-11-29 | `lyon`/`geo` as the IR? | No: bulge polylines in-house, Clipper kernel, `kurbo` for curves, `geo-types` only at the edge | goldens stay put |
| 2026-11-29 | New V-carve under `"vcarve"`? | New id `vcarve_mat`; switch the default only after its golden is reviewed | old projects keep their G-code |

## Sources

- Code: `src/toolpath.rs`, `src/model.rs`, `src/program.rs`, `src/post/mod.rs`, `src/clip.rs`, `src/dxf.rs`, `src/svg.rs`,
  `gui/src/panels/project.rs`, `gui/src/app/generate.rs`, `gui/src/{nest,array,align,osnap,units}.rs`, at 8cd152a.
- `ARCHITECTURE.md`, `docs/testing.md`, `docs/devlog/post-processors-and-machines/spec.md`.
- Skeleton: [`skeleton/`](skeleton/src/lib.rs).
