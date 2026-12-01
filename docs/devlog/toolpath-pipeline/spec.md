# Pluggable toolpath pipeline: strategies, dressups and a per-operation cache — Design Specification

29 Nov 2026 · draft for review (@Jelmer) · sprint folder `docs/devlog/toolpath-pipeline/`

<!-- Kept up to date as phases land: a phase that builds something differently says so in an "As built (phase n)" paragraph
     where it applies, and in its own phase file. -->

## Summary

The post-processor sprint split the end of the pipeline: the generator writes a neutral program (`Program`, the IR) and a post turns
it into text. This sprint splits the front. Today every operation kind is a branch of one 570-line function (`generate_with` in
`src/toolpath.rs`), and each branch pushes events into the emitter while it is still deciding geometry. Lead-in, helical entry,
ramping, holding tabs and corner slowdown are interleaved in one 125-line `cut()` function, and their precedence is an implicit
`if` chain. After this sprint:

- each operation kind is a **strategy** in its own module, registered in one list;
- a strategy returns the operation's own toolpath (an `OpPath`: labelled moves, before the emitter's modal rules) instead of writing
  events;
- lead-in/out, entry (helix, ramp, plunge, linking at depth), tabs and corner slowdown are **dressups**, shared by every strategy whose
  cuts they apply to, with their precedence in one table;
- the expensive, position-free part of each operation is **cached**, so an edit regenerates only the operations it changed, and a
  newer edit **cancels** a generation that is still running.

The first concrete target, the user-visible proof that the dressup layer works: **corner relief (dogbone, T-bone) as an option of the
Profile and Pocket operations**. It follows the cutter (a different cutter, a different relief) and leaves the drawing alone, where
today's dogbones are drawn into the shapes by Modify → Fillet and chamfer. The last phase adds a **Bore** operation (helical boring of
holes wider than the cutter) as a new strategy, to prove that a new kind is one module and one registry line, and to send true arcs
from the generator through the pipeline for the first time.

The refactor phases (0 to 4) change no G-code: every golden file stays byte for byte the same, as the post sprint's phases 1 and 2
proved their refactor.

## Where the comparison fits

The sprint was chosen from a comparison of seven CAM packages (Vectric VCarve Pro, FreeCAD CAM, Autodesk Fusion, LightBurn and
MillMage, PureCutCNC, FreazyKam, Kiri:Moto) that the maintainer supplied on 29 Nov 2026. The comparison says it was written without
access to this repository, so several of the gaps it lists are already closed in v0.8.0. Each suggestion against this fork:

| Suggestion (source) | PutiaCNC v0.8.0 | Verdict |
|---|---|---|
| Machine-independent IR between generator and post (FreeCAD) | Done: `Program` / `Event` (`src/program.rs`), post sprint phase 1 | Already done |
| Declarative posts: templates, typed properties, separate from the machine (Fusion, FreazyKam) | Done: post packages (TOML manifest, templates, properties), machine folders, `.putiamachine` | Already done |
| Arcs checked on the numbers as written (PureCutCNC) | Done: the post engine fits arcs on the rounded output numbers (`arcs::fit_items_from`) | Already done |
| Verify the exported text independently (PureCutCNC) | Done: `verify`, `crosscheck`, `AtcCheck` read only the final text and share no code with the generator | Already done |
| Verify against the real GRBL 1.1 and LinuxCNC parsers (PureCutCNC) | Not done: our own reader only | **Later**: proposed as the post sprint's phase 6, whose scope is unwritten (see "Later sprints") |
| Headless CLI for CI and batch export (Kiri:Moto) | Done: `putia-gcode` (project in, G-code out, `--machine`, `--check-post`) | Already done |
| Strategies separate from stackable **dressups** on a shared toolpath (FreeCAD) | Not done: options interleaved in `cut()` | **This sprint**, phases 2 and 3 |
| **Cached operation outputs**, partial regeneration (MillMage), background work with cancellation (FreazyKam, PureCutCNC) | Background thread, but the whole project every time, and no cancellation | **This sprint**, phase 4 |
| Corner relief (dogbone, T-bone) as a toolpath pass that stops where the cutter touches the corner (PureCutCNC, FreeCAD Dogbone dressup) | Only as a geometry edit (`joints::dogbones`, `joints::reliefs`) | **This sprint**, phase 5: the first target |
| Helical boring without a loose core (PureCutCNC) | Drill warns about holes wider than the cutter | **This sprint**, phase 6 |
| Ramps and helices start just above the previous level, not at safe Z (PureCutCNC) | Done: the approach goes to 0.5 mm above the stock, a pocket ring ramps from the depth above | Already done |
| Vector validator (VCarve) | Mostly done: Clean up (open contours, duplicates, joining), "no toolpath" reasons; self-intersections are not reported | Later, small |
| Feeds and speeds by material with a hard feed ceiling (FreazyKam) | Done in part: `feeds.rs`, `Machine::hold`. `hold` lowers the feed to `feed_max` but not the spindle speed, so the chip load drops | **Later**, small: keep the chip load (see "Later sprints") |
| Engagement-aware feed, constant-engagement adaptive (PureCutCNC, Fusion) | Simple adaptive and trochoidal clearing exist; no engagement model | Later: the first path dressup after this sprint |
| Medial-axis (Voronoi) V-carve (PureCutCNC, FreazyKam) | Ring-based V-carve, 0.03 mm mean error; slow on big carves (`TODO.md`) | Later: a V-carve sprint |
| Pure-Rust geometry (cavalier_contours, clipper2-rust, i_overlay); arc-preserving contours | Clipper 6.4 through `clipper-sys` (C++) behind `src/clip.rs`; integer µm polylines in the model | Later: a geometry sprint. Every golden file would change, so it cannot share a sprint with a refactor that proves itself by unchanged goldens |
| True-shape nesting (jagua-rs) | Bounding-box shelves (`nest.rs`) | Later |
| Layer-driven operations, toolpath templates (MillMage, VCarve) | Operation presets exist (intuitive-workflow phase 1) | Later; `OpInput` (below) leaves room for a shape selector |
| Fixed tab layout per operation, expressions in fields (Fusion) | Number fields need rework (issue #11, `TODO.md`) | Later: a UX sprint |
| Nine-crate workspace | Two crates; "the core decides, the GUI displays" | **Not taken**: modules in the core crate and a dependency test give the same separation without workspace churn |
| Unit newtypes (`Mm`, `MmPerMin`) | One unit everywhere (mm, mm/min, s); posts convert at the end | **Not taken** now: the mm/s against mm/min bug the comparison cites from FreeCAD cannot happen here, and newtypes across 51,000 lines would be churn without a known bug. New types document their units |
| GPU height-field simulation | Decided against in `TODO.md` (untestable without a GPU) | Not taken |
| STEP import through OpenCASCADE | — | Not taken: brings C++ back, against the pure-Rust direction |
| Plasma, laser, rotary | — | Not taken for now: outside the hobby-router focus |
| Generator scripts (VCarve Gadgets) | — | Later: on the Rhai sandbox of the post sprint's phase 5, calling this sprint's strategy interface |

## Background: how an operation becomes events today (v0.8.0, 8cd152a)

`toolpath::generate_with` checks the project, sets up the emitter `Em`, then walks the operations. For each one it picks a branch by
`o.p.kind` (11 kinds, `objects::OP_KINDS`: outside, inside, online, pocket, vcarve, drill, inlay, plug, relief, photo, draw). The branch
computes the geometry and pushes moves into `Em` as it goes. `Em` turns each move into an `Event`, a `Move` (for the time estimate,
the simulation and the 3D preview) and a pass comment.

| Where | What it does | Why it blocks the goal |
|---|---|---|
| `generate_with` (lines 1902–2474) | One loop over operations with inline branches for every kind, from tool checks to inlay rings | A new kind means another branch in a 2,623-line file; nothing can be computed for one operation alone |
| `struct OpCtx` | Carries every option of every kind (tabs, lead, helix, slow, trochoidal, adaptive…) | Options are not owned by what uses them |
| `cut()` (lines 1075–1197) | For every profile and pocket path: lead, helix (with a start moved to the middle of the longest edge), linking at depth, the approach, then per depth tabs, helix, ramp or plunge, then lead-out | Their precedence is the order of an `if` chain; inlay, V-carve, relief and photo have their own entry code and never get these options |
| `Em` read in the middle of a strategy | Ordering starts from `e.cur`; ring linking reads `e.last_ring` and `e.link_ok`; pass numbers are `e.pn` / `e.lap`; trochoidal ranges are absolute event indices (`e.troch`); tab marks and the skipped-lead and skipped-helix counts are pushed into `Em` | A strategy cannot run without the emitter, so it cannot be cached or run in parallel |
| `gui/src/app/generate.rs` | Regenerates the whole project (`pieces::generate_parts`) on a worker thread after every change; a change waits for the running generation to finish | An edit to a 9 ms profile waits for 225 ms of unchanged V-carve (measured below); there is no way to stop superseded work |
| `stale::stale_ops` | Already knows which operations an edit changed (for the "updating" marks) | Used for display only; its rule and a cache key could drift apart |
| `joints::dogbones` / `reliefs` | Corner reliefs as new shapes in the drawing | The drawing changes; a different cutter needs the reliefs drawn again |
| Drill | A hole wider than the cutter gets a warning (`drill_warns_about_holes_wider_than_the_tool`) | No way to cut it with that cutter |
| `Event::Arc` | The post engine renders it and `crosscheck` reads it, but the generator writes none | Circles the generator knows exactly are written as short lines and fitted back |

**Measured cost of regenerating everything** (release build, 4 cores, best of 3; whole project against each operation generated
alone, GRBL, metric):

| Project | Whole project | Each operation alone |
|---|---|---|
| sample oval sign (`sample::Kind::Oval`) | 246 ms | V-carve 136, V-carve 89, on line 10, profile 9 |
| `examples/projects/oval-sign.project.json` | 253 ms | V-carve 137, V-carve 95, on line 10, profile 9 |
| sample shaped relief | 133 ms | relief 153 |
| sample box | 13 ms | profile 13 |
| sample name plate | 2 ms | profile 1, pocket 0, on line 1 |

The whole project costs about the sum of its operations, so the emitter's share is small and the geometry is where the time goes.
Changing the oval sign's profile costs 246 ms today and should cost about 10 ms. Big V-carves and reliefs take seconds (`TODO.md`:
"a big V-carve takes long"); there the gap is seconds per edit.

**Golden coverage of what the refactor touches.** The golden matrix (`tests/golden/`) runs the samples (outside, pocket, on line,
V-carve, relief) and the option cases. The snapshots in `tests/data/` add evenly spaced tabs, ramping and a pocket with an island.
**Lead-in, helical entry, corner slowdown, the finishing pass, adaptive clearing, manual tabs, start points, open lines over several
depths, drilling with pecks and the V-carve flat floor reach no byte-level golden file.** Their feature tests (`tests/lead.rs`,
`helix.rs`, `corner_slow.rs`, `finish_pass.rs`, `adaptive.rs`, `start_points.rs`, …) check properties, not bytes. Phase 0 closes this
before any code moves.

## Goals and non-goals

**Goals**

1. Each operation kind is a `Strategy` in its own module, found through one registry. `generate_with` holds no `kind ==` branch. A new
   kind is a module, a registry entry and its operation card.
2. Lead-in/out, entry (helix, ramp, plunge, linking at depth), tabs and corner slowdown are dressups. Each lives in its own module,
   reads no operation kind, and applies to any cut whose role it serves. Their precedence is one table in the code, with a test.
3. Phases 0 to 4 change no G-code: every file in `tests/golden/` and `tests/data/` stays byte for byte the same, notes included.
   Generation time stays within +5 % (`examples/gen_time.rs`, and the per-operation timing example phase 0 adds).
4. An edit regenerates only the operations whose inputs changed; the others reuse their cached geometry and are only planned and
   emitted again. The result is byte for byte what a full regeneration gives.
5. A newer edit cancels a running generation within about the time of one operation's slowest loop iteration; what finished stays
   in the cache.
6. Corner relief (dogbone, T-bone) on Profile inside, Profile outside and Pocket, computed from the cutter, without changing the drawing.
7. A Bore operation cuts holes wider than its cutter with a helix and no loose core. Where the machine writes arcs it writes them as
   real `G2`/`G3` arcs.
8. `verify`, `replay` and `crosscheck` stay independent of the generator and read only the text. They do not change, except to read
   helical arcs in phase 6 if they cannot yet (in their own code).

**Non-goals**

- New crates or a workspace split.
- Any change to `src/clip.rs` or a different geometry library (a later sprint).
- Arc-preserving contours in the model.
- User-written strategies or dressups (Rhai), or loading plugins from files: the trait is the extension point those will call later.
- Keeping the cache on disk between sessions.
- Changing what an existing option does. A bug found while moving code gets its own commit, with the golden change reviewed and its reason
  given, outside the refactor phases.
- Engagement-aware feed, constant-engagement adaptive, medial-axis V-carve, nesting, a new operation panel layout.
- Anything that talks to the machine.

## Architecture

```
ProjectData
  │ for each operation k, in order
  ▼
OpInput  (the operation, its shapes, its tools after the machine's limits, stock, job, units) ──key──► Cache
  │ Strategy::prepare            expensive, position-free: offsets, rings, rasters          ▲ hit: skip prepare
  ▼                                                                                          │
Prepared  (Arc, cached by key) ───────────────────────────────────────────────────────────────┘
  │ Strategy::plan(from)         cheap, from where the tool is: order, start points, which rings link
  ▼
Cuts ──► cut dressups: lead · entry (helix | ramp | plunge | link) · body (tabs, corner relief, trochoid loops)
  ▼
OpPath  (labelled moves, notes, tab marks, end point)
  │ path dressups: corner slowdown (later: engagement feed)
  ▼
emit (Em): axes written, modal feed, pass comments, tool changes, spindle, Move list, time ──► Program ──► post ──► text
                                                                                                         │
                                                         verify · crosscheck · replay read the text ◄────┘ (unchanged)
```

Rules that keep it that way:

- **Only the emitter writes `Event`s.** Strategies and dressups produce `OpPath`. They never see `Em`, `Event` or the post. A test reads
  the `use` lines of `src/toolpath/strategy/` and `src/toolpath/dressup/` and fails on `crate::post`, `crate::program::Event` or
  `emit::Em`, the way `gui/src/disabled_lint.rs` reads window code.
- **Dressups read roles, not kinds.** A dressup sees a cut's `Role` (profile, line, pocket ring, finishing pass…) and its own settings.
  It never reads `o.p.kind`.
- **Fixed slots, not a free stack.** FreeCAD lets the user stack dressups in any order, and some orders are wrong. Here the options
  are switches on the operation, so the pipeline fixes the order (lead, entry, body, path) and a table decides which dressup fills a
  slot when several could.
- **Everything is in `putiacnc-core`**, with tests, as `ARCHITECTURE.md` asks. The GUI only gets a cache handle and a cancel flag.

### Module layout (after phases 1 and 2)

| Module | Holds |
|---|---|
| `src/toolpath/mod.rs` | `generate`, `generate_with`, `generate_cached`: the walk over operations through the registry, the notes, `Output` |
| `src/toolpath/emit.rs` | `Em`, moved, and `emit(&OpPath)`: the only writer of events, moves and times |
| `src/toolpath/oppath.rs` | `OpPath`, `Item`, `Seg`, `MoveKind` |
| `src/toolpath/strategy/` | the `Strategy` trait and registry (`mod.rs`); `profile.rs` (outside, inside, on line), `pocket.rs` (rings, adaptive, trochoidal, rest), `vcarve.rs`, `drill.rs`, `inlay.rs` (inlay, plug), `draw.rs`, `relief.rs`, `photo.rs`; later `bore.rs` |
| `src/toolpath/plan.rs` | `Cut`, `Role`, ordering (nearest first, inside before outside, `ring_order`), linking at depth |
| `src/toolpath/dressup/` | the slots and the precedence table (`mod.rs`); `lead.rs`, `entry.rs` (helix, ramp, plunge, link), `tabs.rs`, `corner_slow.rs`; later `corner_relief.rs` |
| `src/toolpath/geom.rs` | the shared helpers: `off`, `off_raw`, `path_f`, `point_at`, `nearest_on_ring`, `ring_from`, … |
| `src/toolpath/cache.rs` | `OpKey`, `Cache`, `Cancel` |

## The operation's toolpath (`OpPath`)

What a strategy and its dressups decided, in operation order, before the emitter applies the modal rules. All values are mm, mm/min
and seconds, in stock coordinates (what the code calls `x`, `y`, `z` before `Em::go` subtracts the zero offsets).

```rust
pub struct OpPath {
    pub items: Vec<Item>,
    /// Where the tool is after the last item (the planner's position, which must equal the emitter's).
    pub end: [f64; 3],
}

pub enum Item {
    Move(Seg),
    Comment { kind: CommentKind, text: String },
    /// Use the operation's tool `which` (0 its tool, 1 its second tool, 2 the relief's detail tool); the emitter writes the change,
    /// the spindle and its wait as `select_tool` / `select_pen` do today. `safe_z`: the operation's safe height.
    Tool { which: u8, safe_z: f64 },
    /// The operation's pause (`op_pause`) and other stops.
    Stop { message: String },
    /// A requested dwell (a pen-down rest).
    Dwell { seconds: f64 },
}

pub struct Seg {
    pub rapid: bool,
    /// The axes as the strategy gave them; `None` stays where it is. The emitter resolves `None` against its own position, exactly as
    /// `Em::go` does with `x.unwrap_or(self.cur[0])` today. This is what keeps the refactor byte for byte.
    pub to: [Option<f64>; 3],
    /// mm/min, already scaled (corner slowdown writes the slowed feed here).
    pub feed: f64,
    pub kind: MoveKind,
    /// 1-based depth pass, 0 = approach (today `Em.pn`).
    pub pass: u16,
    /// The levelling lap after ramped passes (today `Em.lap`).
    pub lap: bool,
    /// Phase 6: a circular move (centre, direction); `None` = straight.
    pub arc: Option<SegArc>,
}

pub enum MoveKind { Approach, Plunge, Helix, Ramp, LeadIn, Cut, LeadOut, Link, TabUp, TabDown, Relief, Loop, Retract }
```

Rules:

- **The emitter keeps every modal rule.** Which axes are written, when the feed is written (`write_feed`), the pass comments, the split
  first move after a tool change with length offsets (`rearm`), halts before a move, the feed capped by the machine's rates, the `Move`
  list and the time. None of this moves into strategies.
- **`MoveKind::Loop` replaces `Em.troch` bookkeeping.** The emitter computes the trochoidal event ranges from the labels with today's rule
  (eight non-marker events back from the first loop move, never before the end of the last range), so `Meta.troch` comes out the same.
- **Tab marks, skipped leads and skipped helices** are returned with the plan (`Planned.marks`, counts), and the walk adds them up.
  The notes keep today's text and order.
- An arc (`Seg.arc`, phase 6) is emitted as `Event::Arc` when the post may write it (below), and as the same short lines the helical
  entry uses today otherwise. The `Move` list always gets short straight pieces, because the simulation, the checks and the 3D
  preview stamp straight moves.

**As built (phase 2):** `Seg` packs `[f64; 3]` with an axis bitmask (`mask: u8`, accessed via `x()` / `y()` / `z()`) and uses `pass: u32`
(since `Draw` allows up to 200,000 hatch lines × 20 repeats), keeping `size_of::<Seg>() == 40` and `size_of::<Item>() == 48`. `Planned`
also carries `tools: [Option<(Tool, Option<usize>)>; 3]` (for custom feeds and 4-decimal rest/flat-floor tool-change diameters) and
`produced: bool`. `Em::emit_op` pre-reserves `ev` and `moves` from `path.items.len()`. See [phase 2](phase-2-strategies.md).

## Strategies

```rust
pub trait Strategy: Send + Sync {
    /// The `OpParams.kind` values it serves.
    fn kinds(&self) -> &'static [&'static str];
    /// Checks and the expensive, position-free work (offsets, rings, rasters). Pure: the same input gives the same result, on any
    /// thread. Notes it raises go in `Prepared.notes`. Checks `cancel` in its long loops.
    fn prepare(&self, input: &OpInput, cancel: &Cancel) -> Result<Prepared, GenError>;
    /// From where the tool is (`from`): the order, the start points, the cuts and their dressups, as an `OpPath`.
    fn plan(&self, prep: &Prepared, input: &OpInput, from: [f64; 3]) -> Result<Planned, GenError>;
}

pub struct OpInput<'a> {
    pub k: usize,                       // the operation's index
    pub op: &'a Operation,
    pub shapes: Vec<&'a LoopData>,      // the shapes it uses (later: a selector by layer)
    pub tools: OpTools<'a>,             // its tools after `Machine::hold` and its custom feeds
    pub data: &'a ProjectData,          // stock, job, relief model
    pub machine: &'a Machine,
    pub units: Units,                   // notes and comments carry values in the output units
}

pub struct Prepared { pub notes: Vec<String>, pub inner: Arc<dyn Any + Send + Sync> }   // each strategy downcasts its own
pub struct Planned { pub path: OpPath, pub notes: Vec<String>, pub marks: Vec<TabMark>, pub lead_skipped: usize, pub helix_skipped: usize }
pub enum GenError { Failed(String), Cancelled }

pub static STRATEGIES: &[&dyn Strategy] = &[&Profile, &Pocket, &VCarve, &Drill, &Inlay, &Draw, &Relief, &Photo];
```

Rules:

- Every kind in `objects::OP_KINDS` has exactly one strategy (test). An unknown kind is refused with a message that names it. Today it
  falls through to the inside-profile branch of `mk_jobs`. That is a silent conversion, which the repository's no-legacy rule forbids.
- What happens before the operations (the sanity check, `Machine::hold` with its notes, the stock-size notes, the header comments, the
  setup) and between them (`end_op`, `OperationStart`) stays in `generate_with`.
- The split between `prepare` and `plan` follows the cost. For profile and pocket, `prepare` is `mk_jobs` and the region; `plan` is
  `run_jobs`, the start points and the cuts. For V-carve, relief and photo, nearly everything is `prepare`. Phase 4's log shows, for
  each sample project, that `prepare` takes 90 % or more of each operation's time.

## Cuts and dressups

The planner turns a strategy's paths into `Cut`s, and the cut builder (what `cut()` is today) turns each cut into moves by filling the
slots.

```rust
pub struct Cut {
    pub pts: Vec<[f64; 2]>,     // in cutting direction; a closed path repeats its first point (as `path_f`)
    pub closed: bool,
    pub depths: Vec<f64>,       // the depth passes (one for a pocket ring: rings go depth by depth)
    pub role: Role,
}

pub enum Role {
    Profile { inside: bool },                                      // a profile around or inside shapes
    Line,                                                          // on the line (open or closed)
    PocketRing { gen: usize, entry: bool, skin: bool, loops: bool }, // a pocket ring; `loops` = cut as trochoidal loops
    Finish,                                                        // the finishing pass of the walls
    Other,                                                         // V-carve and inlay rings, relief lines, drawing strokes: no dressup applies
}
```

The slots, in order:

| Slot | Dressups | Applies to |
|---|---|---|
| Lead | lead-in/out arcs (`lead.rs`) | closed `Profile` cuts with a lead radius, when there is room |
| Entry | helix, ramp, plunge, link at depth (`entry.rs`) | every cut; plunge is the fallback |
| Body | tabs (`tabs.rs`), corner relief (`corner_relief.rs`, phase 5), trochoidal loops | tabs: closed `Profile` and `Line` cuts; relief: wall cuts (below); loops: `PocketRing { loops }` |
| Path | corner slowdown (`corner_slow.rs`) | flat cutting runs of `Profile`, `PocketRing` and `Finish` cuts |

Corner slowdown splits the flat cutting runs and slows the moves near sharp turns, as `slow_moves` does today. Its contract is a
transformation of labelled moves (`OpPath` → `OpPath`), so the dressups after this sprint can be path dressups too: engagement feed,
boundary clipping, drag-knife offsets.

**Precedence, as the code decides it in v0.8.0 (`cut()`), to be kept exactly in phase 3:**

| Order | Decision | Condition |
|---|---|---|
| 1 | **Lead** chosen for the cut | closed, not a pocket ring, lead radius > 0 (Profile outside / inside only); no room → counted in "lead skipped" |
| 2 | **Helix** chosen for the cut | helix on; no lead; closed; more than 3 points; Profile outside / inside, or a pocket's first ring per piece or trochoidal entry ring. No room at the start → try the middle of the longest edge, which then becomes the start; still none → counted in "helix skipped" |
| 3 | **Link at depth** instead of the approach | pocket ring, gen > 0, not an entry ring; no lead or helix; tabs off; one depth; more than 3 points; ramp off or stepover ≤ 45 %; near the ring just cut at this depth, and the way over stays inside the slot that ring left |
| 4 | per depth: **tabs** | tabs on, closed, depth below the tab top, path long enough for a tab: a straight plunge, then the pass lifted over each tab (inside the lead arcs when there are any) |
| 5 | per depth: **helix** | chosen in 2: spiral down from the depth above, one flat turn, then the pass |
| 6 | per depth: **ramp** | ramp on, no lead, closed, more than 2 points, and not an inner pocket ring when stepover ≤ 45 % (those plunge into their parent's slot): the pass sloped down from the depth above; a levelling lap after the last depth (a pocket with plunging inner rings: after every depth) |
| 7 | per depth: **plunge** | everything else; an open line runs back and forth, each depth starting where the last one ended |

The table becomes `dressup::choose(cut, settings) -> Slots` with a table-driven test over every combination of lead, helix, ramp, tabs,
stepover side of 45 % and role. One thing it shows: a depth pass below the tab top plunges straight even when helix or ramp is on.
Making that pass ramp would change G-code, so it is listed under "Open questions" and not done in this sprint.

**As built (phase 3):** The precedence table is split into `dressup::choose_cut` (steps 1–3, returning `CutSlots`) and
`dressup::choose_depth` (steps 4–7, returning `DepthEntry`), decoupling pure precedence from geometry checks (`lead::make_lead`,
`entry::fit_helix`, `entry::try_link`, `tabs::resolve_intervals`). `Profile` finishing passes keep `Role::Profile { inside }`, while
`Pocket` finishing passes use `Role::Finish`. `corner_slow::apply` / `apply_items` runs as an `OpPath` → `OpPath` path dressup over
flat `MoveKind::Cut` runs, skipping runs adjacent to `TabUp`/`TabDown`. See [phase 3](phase-3-dressups.md).

## Cache and cancellation

- **The key.** `OpKey` hashes everything `prepare` reads: the strategy's kind; the operation's settings without `preset` (a name only);
  the cut parts of its shapes (the tuple `stale::cut_part` defines: points, closed flag, corner radius, …, start); its tools after
  `Machine::hold` and its custom feeds; the stock; the job; the relief model for relief operations; the machine fields strategies read
  (limits, rigidity); the units. It is serialised (serde_json) and hashed. It never leaves the process.
- **One definition.** `stale::stale_ops` is rewritten on top of the same input set, so the "updating" marks and the recomputation cannot
  disagree. A test applies random edits (the actions of `gui/src/fuzz.rs`, in the core) and checks that every operation whose key
  changed is reported stale.
- **What is cached.** `Prepared`, per key, in a bounded LRU (by an estimate of its size, default 256 MB). The plan is memoised by
  `(key, from)`, with `from` compared bit for bit. An operation after an edited one usually starts from the same point and reuses its
  whole plan, and its geometry is reused when the point moved.
- **Parallel prepare.** Before the in-order walk, the operations that miss the cache are prepared in parallel (rayon, already a
  dependency). Plan and emit stay sequential: each starts where the previous one ended. `prepare` is pure, so the result is the same
  with one thread or many (test: the golden matrix with `RAYON_NUM_THREADS=1` and with the default).
- **Cancellation.** `Cancel(Arc<AtomicBool>)`, checked between operations and every few hundred iterations in the long loops (V-carve
  rings, relief rasters, pocket ring offsets, photo rows). A cancelled run returns `GenError::Cancelled`. Prepares that finished stay in
  the cache.
- **API.** `generate_cached(data, units, &Cache, &Cancel)`; `generate` and `generate_with` call it with a fresh cache and a flag that is
  never set, so the CLI, the tests and the app run one code path. `pieces::generate_parts` passes the cache through to the plug pieces.
- **GUI.** `App` owns the `Cache`. `start_generation` sets the running job's flag and starts the new request at once, instead of waiting
  for the running one to finish. `PUTIACNC_NO_CACHE=1` turns the cache off, to rule it out in a bug report.
- Not cached: the checks (`checks::run`) and the post. Both run after the walk, as today.

**As built (phase 4):** `OpKey` is a 128-bit streaming hash (SipHash-1-3 + FNV-1a via `serde_json::to_writer`, streaming `relief.hm` bytes directly)
that also includes the operation index `k`, active locale (for translated notes) and loop indices when manual tabs are present. `Cache` stores
`Arc<Prepared>` (256 MB LRU) and `Arc<Planned>` (128 MB LRU, keyed by `(OpKey, [f64::to_bits; 3])`), and `Profile`/`Pocket` compute
`no_toolpath_reason` in `plan()` so editing unrelated tools never invalidates cached `Prepared` entries. `stale::stale_ops` builds on `op_key`.
`App` holds `gen_cache` (honouring `PUTIACNC_NO_CACHE=1`) and `gen_cancel`, cancelling any running worker immediately on newer edits. See
[phase 4](phase-4-cache.md).

## Corner relief (the first target)

**For the user.** Profile inside, Profile outside and Pocket get a **Corners** row: *Round* (today, the default), *Dogbone*, *T-bone*.
It is stored as `OpParams.corners: Option<String>` (`"dogbone"`, `"tbone"`, JSON key `corners`). When absent, nothing changes, so no
existing file's G-code changes. The drawing stays as it is. The 2D and 3D views show the relief because it is in the moves. Modify →
Fillet and chamfer keeps its dogbones, which change the drawing (useful for a DXF sent elsewhere). Its help points to the operation
option for the non-destructive way.

**Rules.**

- **Which corners.** The inside corners of the design on the side the operation cuts, found as `joints` finds them (interior angle
  between `MIN_ANGLE` 5° and `MAX_ANGLE` 140°): for a pocket and an inside profile, the corners of the shapes; for an outside profile,
  the notches of the part. A corner already rounded to the cutter's radius or more gets none.
- **Which pass.** The pass that cuts the wall to size: the finishing pass when the operation has one (`w_leave`), otherwise every depth
  pass of the wall cut (the profile, a pocket's outermost ring, or the trochoidal skin ring). Rings inside a pocket never get one.
- **The move.** At the toolpath vertex that belongs to the corner, out and back along a straight line at the cut's feed, labelled
  `MoveKind::Relief`:
  - *Dogbone*: along the bisector towards the corner, by `L = r · (1 / sin(θ/2) − 1)` (θ the corner's interior angle, `r` the cutter
    radius; 0.414 r at 90°). The cutter's edge reaches the corner point and goes no further.
  - *T-bone*: parallel to one wall, by the smallest `t > 0` with `|v + t·d − P| = r` (`v` the vertex, `d` the direction, `P` the
    corner). That is `r` at 90°. The notch goes into the longer of the two walls.
- **With other options.** Corner slowdown applies to the relief moves like any cut. A corner inside a tab is cut at the tab's height
  (the relief follows the body's Z). With lead-in, the relief is in the body, between the arcs.
- **Not on** V-carve, drill, inlay, on-line, draw, relief or photo operations. The row is not shown there, and the core ignores the
  setting, as it ignores lead-in on a pocket today.

**Tests.** Units for `L` at 60°, 90° and 120°, and for the T-bone's wall choice. A simulation test (`sim`): a 40 × 20 mm pocket with a
6 mm cutter, dogbone and T-bone, cuts full depth in the cell 0.1 mm inside each design corner along its bisector; with *Round* the
cell there is left uncut (the control). The same with a finishing pass and with tabs. `verify` passes. The golden option cases
`opt-corners-dogbone` and `opt-corners-tbone` (a pocket and an inside profile with a 90° and a 60° corner), in every dialect.

**As built (phase 5):** `dressup::corner_relief` finds inside corners on the cutter side (`5°..=140°`, walking past collinear nodes so
T-bone compares full wall lengths) and matches `1..pts.len()` against wall-to-size jobs (`Job.relief_r` stamped by `prepare_jobs` /
`emit_by_pass`). `MoveKind::Relief` out-and-back moves run in `emit_body`, `emit_ramp` (horizontally at each ramped corner's Z), and
`tabs::emit_pass` (at `ztab` when inside a tab, including wrapped seam tabs), and `corner_slow` treats `Cut | Relief` together while
preserving `MoveKind`. Verified by 4 unit tests, 6 `Sim` + `verify` tests in `tests/corner_relief.rs`, `opt-corners-dogbone` /
`opt-corners-tbone` across all 5 dialects, and GUI `tips`/`audit`/`disabled_lint`/`i18n`. See [phase 5](phase-5-corner-relief.md).

## Bore (a new strategy through the registry)

**For the user.** A new operation kind `bore`, *Bore (helical)*, for circles: cutter, depth, pass depth, helix angle. The Drill
operation's note about holes wider than the cutter suggests it.

**Rules.**

- **Holes.** Closed shapes that are circles, by the Drill operation's circle test; other shapes are skipped with a note. With hole
  diameter `D` and cutter diameter `d`: `D ≤ 1.02 d` → skipped with a note to use Drill. The tool centre runs on the radius
  `ρ = (D − d) / 2`.
- **Small holes** (`ρ ≤ 0.45 d`: the cutter covers the centre, so no core is left). One helix from 0.5 mm above the stock to full depth.
  The pitch per turn is `min(pass depth, 2πρ · tan(helix angle))` (helix angle by default 3°, as the helical entry). Then one flat turn
  at the bottom, a move to the centre at depth (off the wall), and up to the safe height.
- **Large holes** (`ρ > 0.45 d`). At each depth pass, a helix down at the radius `0.45 d` inside the part already cleared, then rings
  outwards at the cutter's stepover, the last one at `ρ`. No core is left at any depth, so nothing comes loose at breakthrough.
- **Arcs.** Rings and flat turns are XY arcs, split at the post's `max_arc_sweep` (180° for the built-ins, so two halves per turn).
  The helix is an arc with Z only for a post that declares `arcs = "helical"` (none of the built-ins does today); otherwise it is
  short lines at the helical entry's tolerance (`helix_steps`). Arcs are written only when the post may write them (`caps.arcs` not
  `none`) **and** its well-known `arcs` property is on ("Arcs (G2/G3) for circles and rounded corners", off by default in the
  built-ins). A post without that property, or with it off, gets short lines, like the rest of its program.
- The strategy is one module (`strategy/bore.rs`), one registry entry and one operation card. It uses no dressup, so it shows that a
  strategy can own its entry.

**Tests.** Units (`ρ`, pitch, turns, the small/large rule); simulation: the bored hole's diameter within 0.05 mm of `D` at the top and
the bottom, flat floor, no core; `verify` and `crosscheck` accept the arcs; the golden case `opt-bore` (one small and one large hole,
4 mm through and 6 mm blind) in every dialect, arcs off and on. If `verify` or `replay` cannot read a helical arc, they learn it in
their own code, with a test.

## UI

- The operation card: the Corners row (Profile inside and outside, Pocket) and the Bore card, in `gui/src/panels/project.rs`. Every new
  control has hover help (`gui/src/tips.rs` checks it) and a reason when it is greyed out (`why`, checked by `disabled_lint.rs`). The
  dialog audit draws the new card in mm and inches.
- New interface text goes through `tr()` and gets its Italian translation (`docs/translating.md`).
- Generation keeps today's "updating" marks. Nothing else in the window changes for phases 0 to 4.

## Verification

| Goal | Proof |
|---|---|
| 1 Strategies | Every `OP_KINDS` entry has one strategy; an unknown kind is refused with its name; the dependency test on `strategy/` and `dressup/`; `grep -n 'kind ==' src/toolpath/mod.rs` finds nothing |
| 2 Dressups | The table-driven precedence test; the option cases of phase 0 unchanged |
| 3 No G-code change (0–4) | `git diff --stat main -- tests/golden tests/data` is empty after phases 1 to 4 (phase 0 only adds files); timing within +5 % (`examples/gen_time.rs`, `BUSY=60`, and phase 0's per-operation example) |
| 4 Cache | Cached against uncached, byte for byte, over the golden matrix and the random projects (`tests/random_projects.rs`) with a seeded sequence of edits; a counter shows that only the edited operation is prepared again; stale marks against keys |
| 5 Cancel | A cancelled generation of a big V-carve returns within 100 ms of the flag (release, ignored test); the app starts the newer request at once (`gui/src/app/mod.rs` test) |
| 6 Corner relief | Units, simulation, goldens, `verify`; screenshot of the card and the 3D preview |
| 7 Bore | Units, simulation, goldens with arcs off and on, `verify` and `crosscheck`; screenshot |
| 8 Readers independent | `git diff main -- src/verify.rs src/replay.rs src/crosscheck.rs` is empty, except for helical arcs in phase 6 |

As `CLAUDE.md` asks, each phase also runs the CLI flow (`putia-gcode` on `tests/data/*.project.json` and `examples/projects/`, the exit
code and the `note:` lines; `tests/tx35.rs` unchanged against the VCarve files) and, for phases 4 to 6, the app under `scripts/shot.sh`.
On the machine (the maintainer): an air cut, then corner relief and a bore on scrap. A square peg of the nominal size must go into a
dogboned pocket, and a dowel into a bored hole.

## Roadmap

Each phase merges only when its gate passes and lands in order. Phases 0 to 4 are refactors that change no output, so the golden files
prove them before the new behaviour of 5 and 6.

| Phase | What | Gate | Status | PR |
| --- | --- | --- | --- | --- |
| [0](phase-0-coverage.md) | Byte coverage of what the refactor touches. Option cases: lead-in (outside, inside), helix (profile, pocket), corner slowdown, finishing pass, adaptive, manual tabs, start points, an open line over several depths, drill with pecks, V-carve flat floor, tabs with lead, tabs with helix, ramp with stepover above and below 45 %. `examples/op_time.rs` (each operation's time). The baseline numbers in the log | only new golden files; deterministic over runs, threads and locales | done | |
| [1](phase-1-modules.md) | `src/toolpath.rs` becomes `src/toolpath/` (`mod.rs`, `emit.rs`, `geom.rs`, `cut.rs`, one file per kind under `strategy/`), moves only | no golden changed; `git diff -M` shows moved code | done | |
| [2](phase-2-strategies.md) | `OpPath`, the `Strategy` trait and the registry: strategies return `OpPath`, the emitter alone writes events; the planner's position; unknown kinds refused | no golden changed; timing ≤ +5 % | done | |
| [3](phase-3-dressups.md) | Dressups: lead, entry (helix, ramp, plunge, link), tabs, corner slowdown out of `cut()`; the precedence table in code, with its test | no golden changed | done | |
| [4](phase-4-cache.md) | `prepare` / `plan`, the cache, parallel prepare, cancellation; `stale` on keys; the app uses them | no golden changed; cached = uncached; only the edited operation prepared again | done | |
| 5 | Corner relief (dogbone, T-bone) on Profile and Pocket | no existing golden changed; new cases; simulation test; screenshot | open | |
| 6 | The Bore operation; arcs from the generator | no existing golden changed; new case; readers accept it; screenshot | open (may move to the next sprint without blocking the close) | |

## Risks and decisions

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Moving float expressions changes a last digit | Golden drift, or a refactor that hides a real change | Phases 1–4 are no-change gates; expressions move verbatim, never "simplified"; phase 0 first covers every path `cut()` takes |
| The planner's position differs from the emitter's | Wrong ordering or linking, and goldens change | `OpPath.end` is checked against `Em.cur` after every operation (debug assertion and a test over the matrix); note `Em::tool_change` setting `cur[2] = sz` with length offsets |
| A stale cache entry is used | A toolpath of an older drawing | One input definition for key and `stale`; the cached-against-uncached test; `PUTIACNC_NO_CACHE=1`; saving and exporting still go through `finish_generation` |
| Memory: big reliefs and V-carves held in the cache, plan memo doubling huge paths | The app grows | LRU by estimated bytes; the plan memo bounded too; numbers in phase 4's log |
| Parallel prepare is not deterministic | Different G-code on another machine | `prepare` is pure; the matrix with one thread and many |
| Notes come out in another order | The golden `.notes.txt` changes | Notes from `prepare` and `plan` are merged in today's order, a trap listed for phase 2 |
| Scope creep from the comparison's list | The sprint never closes | "Where the comparison fits" decides each item; anything else is a later sprint |
| Corner relief wrong at odd angles | A part that does not fit | Angle limits from `joints`; simulation at 60°, 90°, 120°; an air cut and a test piece |
| A controller rejects the new arcs | A program that stops | Arcs only with the `arcs` property on; split at `max_arc_sweep`; helices as lines unless the post declares `helical`; real-parser checks are proposed next |

**Decisions to confirm at the start of the sprint (proposed 29 Nov 2026)**

| Question | Proposed decision | Effect on the plan |
| --- | --- | --- |
| New crates? | No: modules in `putiacnc-core` and a dependency test | No workspace churn; the two-crate rule stays |
| A free dressup stack, or fixed slots? | Fixed slots with a precedence table | Options stay switches; no order can be wrong |
| What is cached? | `prepare` (position-free) by key; `plan` memoised by start point | Editing operation k does not redo k + 1's geometry |
| An unknown operation kind? | Refused, naming it | Follows the no-legacy rule; today it is cut as an inside profile |
| Unit newtypes? | No; new types say their units in their docs | No churn without a known bug |
| Replace Clipper in this sprint? | No | The goldens stay byte for byte, as the refactor's proof |
| Corner relief: toolpath or drawing? | Toolpath option; the geometry tool stays | Non-destructive, follows the cutter |
| Bore: a Drill option or its own kind? | Its own kind | Proves the registry; Drill stays simple |
| T-bone: notch into the longer or the shorter wall? | The longer wall | One option instead of two; revisit after a test piece |

## Open questions

- Should a depth pass below the tab top ramp or helix in, instead of plunging straight (the precedence table, step 4)? It would change
  G-code for every project with tabs and ramp or helix on, so it is a reviewed golden change of its own, after phase 3.
- When operation k's end point moves, operation k + 1's ordering can change, but `stale_ops` does not mark k + 1 as updating. After
  phase 4 the plan memo knows; should the "updating" marks include it?
- Should the built-in posts declare `arcs = "helical"`? GRBL, grblHAL, FluidNC and LinuxCNC document helical `G2`/`G3`; the real-parser
  checks (below) should confirm it first. It is a post change with its own golden review.

## Later sprints (from the comparison), in the order proposed

1. **Real controller parsers** (post sprint, phase 6): run the golden matrix through GRBL 1.1's G-code parser built for the host and
   LinuxCNC's standalone interpreter in CI, beside `verify`. Independent of this sprint, so it can run in parallel.
2. **Keep the chip load at a machine limit.** `Machine::hold` lowers the feed to `feed_max` and leaves the spindle speed, so the chip
   load falls and the cutter rubs. Lower the speed too (`n = F_max / (z · f_z)`, not below `rpm_min`, with a note). A reviewed golden
   change.
3. **Engagement-aware feed** as the first path dressup (a 2D cleared-area mask per depth; slower feed where the cutter is buried, shown
   darker in the preview), then a constant-engagement adaptive clearing.
4. **Geometry kernel**: a pure-Rust boolean and offset behind `src/clip.rs` (i_overlay or a Clipper2 port; check each licence against
   GPL-3.0-or-later), compared with tolerances instead of bytes, then without the C++ compiler; arc-preserving contours after that.
5. **V-carve** by the medial axis (boostvoronoi, BSL-1.0) instead of rings 0.3 mm apart.
6. **Nesting by outline** (jagua-rs, MPL-2.0) instead of bounding-box shelves.
7. **Operations by layer and toolpath templates**, building on the operation presets.
8. **Double-sided work**: registration holes or dowels (`TODO.md`).
9. **Generator scripts** (parametric shapes, joints) on the Rhai sandbox of the post sprint's phase 5.

## Sources

- The CAM comparison the maintainer supplied on 29 Nov 2026 (in Dutch): Vectric VCarve Pro, FreeCAD CAM (dressups, ToolBit model),
  Autodesk Fusion CAM, LightBurn and MillMage (cached operation outputs), PureCutCNC (corner relief, helical boring, parser
  validation), FreazyKam (feeds and speeds, background threads), Kiri:Moto. It was written without access to this repository.
- Code read at v0.8.0 (8cd152a): `src/toolpath.rs` (`generate_with`, `cut`, `mk_jobs`, `run_jobs`, `tab_pass`, `flat_run`, `Em`),
  `src/program.rs`, `src/stale.rs`, `src/joints.rs`, `src/clip.rs`, `src/model.rs` (`Machine::hold`, `OpParams`), `src/post/mod.rs`
  (`ArcSupport`, `max_arc_sweep`), the built-in `post.toml` files, `gui/src/app/generate.rs`, `tests/golden/README.md`.
- [`ARCHITECTURE.md`](../../../ARCHITECTURE.md), [`docs/testing.md`](../../testing.md), the post sprint's
  [spec](../post-processors-and-machines/spec.md) (the IR, the phase-by-phase refactor with golden gates).
- Timing: a throwaway program on this container (release, 4 cores) that generates each sample project whole and each operation alone;
  phase 0 turns it into `examples/op_time.rs`.
