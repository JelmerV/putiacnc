# R3.0 — Document mutation, history and application API inventory

Part of the combined R2.0 / R3.0 / extensible-architecture phase 0 preparation, at `main` `4230f55` (2026-12-10). The coordinating log, decisions and roadmap are in [`../extensible-architecture/phase-0-baseline.md`](../extensible-architecture/phase-0-baseline.md). A static source audit (path:line at `4230f55`). "Verified" = read in code, "inference" = reasoned from it; tests written since are listed in the baseline log, section 4.


---------------------------------------------------------------------------------------------------------------------------
## 1. Current Document API (verified, `src/document.rs`)

| Item | Where | Exact behaviour |
|---|---|---|
| State | 39-54 | `file: ProjectFile` (private, 42), `hist: History`, `sel: BTreeSet<u64>`, `edit_ver: u64`, `edit_snap: Option<(u64, Arc<ProjectData>)>`, `edit_fp` (fingerprint cache), `continuous: Option<ContinuousEdit{before_modified}>`, `path`, `modified: bool`, `saved: Option<ProjectData>` |
| `Changed {drawing, rest}` | 17-27 | which half changed; no per-entity detail |
| `new(file, path)` | 63-78 | `ids::normalize` + `shapes::repair_refs`, empty history/selection, clean, `edit_ver = 0` |
| `replace(file, path)` | 82-87 | new document but `edit_ver` carried + bumped (never lowers) |
| `file()/data()` | 89-90 | read-only |
| `edit_snapshot()` | 93-100 | `Arc<ProjectData>` cloned at most once per `edit_ver` (read snapshot for workers/exports) |
| `edit(label, FnOnce(&mut ProjectData)->R) -> (R, Changed)` | 130-144 | closes open gesture; clones whole project as `before` (132); runs closure; `fix_up` = `ids::normalize`+`shapes::repair_refs` (121-124, 134); compares drawing/rest (135); if changed: `hist.push(before)`, label, `classify`, `bump`, `modified = true`. No-op = no step, no bump |
| `edit_continuous(label, f)` | 155-184 | one gesture frame. First changing frame takes the snapshot (reusing `edit_snapshot` Arc, 158/169), sets `hist.open`, records `before_modified`. Detects change via `part_fingerprints` (159-166), fix_up only if fp changed. Every changing frame bumps `edit_ver`, sets `modified` |
| `end_continuous()` | 199-211 | gesture back at start (drawing_eq && rest_eq vs snapshot) → pop entry, keep redo, restore `modified = before_modified`; else `classify` → one step |
| `undo/redo(scope) -> Option<Changed>` | 215-231 | closes gesture; `hist.step`; fix_up; prunes selection to `ids::all_ids` (225-226); bump; **`modified = true` always** (228) |
| View setters | 234-241 | `set_active_op`, `set_hidden_ops`, `toggle_hidden_op`: no step, no bump, no dirty |
| `sync_tools(tools, mark_dirty_if_changed) -> usize` | 247-257 | `toollib::reassign_missing(ops)` + `d.tools = tools`; no history; bump if changed; dirty only if asked |
| `sync_machine(m, keep_post, mark_dirty)` | 263-276 | `machines::apply_to_project`/`apply_keeping_post`; compares `(machine, job.safe)`; no history |
| `take_scratch()/restore_scratch(orig)` | 280-294, 317 | preview: swap in clone with empty history and `edit_ver | SCRATCH_VER` (36); restore returns scratch data, original untouched |
| `session(data)/follow(other)` | 299-314 | Part editor sub-document (own history), `follow` moves `edit_ver` past it |
| Selection | 322-325 | `selection()`, `set_selection`, `sel_mut()` — unrestricted, **not validated on set, not pruned by `edit`** (only by undo/redo) |
| Save state | 327-348 | `edit_ver()`, `dirty()`, `clear_dirty()`, `mark_dirty()` (bump+flag), `mark_saved(path)` (path, flag off, `capture_saved_data`), `set_path`, `saved_data()`, `capture_saved_data()` — all public, unrestricted |
| Queries | 352-399 | `sel_locked`, `loop_locked(_ref)`, `loop_hidden`, `new_shape_layer`, `stamp_layer`, `pick_shape`, `pick_feature`, `unit_of`, `text_siblings` |

Scope: `history::Scope { Drawing, All }` (`src/history.rs:12`). Drawing part = loops, groups, layers, active_layer, arrays,
parts, instances, backdrop, relief; Rest = stock, job, machine, ops, tools, clamps, notes, oid; neither = `act`,
`hidden_ops`, `sid` (`history.rs:31-42`, exhaustive destructuring is the compile-time guard; also `tests/history_fields.rs`).

ID allocator high water: `ProjectData::sid` (`model.rs:63`). `ids::fresh` (`ids.rs:72-77`), `ids::normalize` keeps
`sid >= max id` and `< EXPANDED_ID` (`ids.rs:51-69`), `history::restore` does `cur.sid = cur.sid.max(snap.sid)` (`history.rs:202`).
**Operation id counter `oid` is in Rest and IS restored (lowered) by undo** (`history.rs:210`); op ids are
`max(oid, max op id) + 1` (`shapes/ops.rs:449`). Layer/group/array ids are "max+1" style (e.g. `files.rs:377` group id) and
also not monotonic across undo.

## 2. History (verified, `src/history.rs`)

| Aspect | Evidence | Behaviour |
|---|---|---|
| Storage | `Entry { snap: ProjectData, kind: Option<Kind>, label }` 18-26 | whole-project snapshot per step (Arc'd `Backdrop::img` / `Relief::hm` shared, not copied) |
| Limit | `push` 116-119 | undo capped at 60 (`remove(0)`); **redo uncapped**; `step` pushes onto the other list without cap (171-172). With scoped redo retention total retained snapshots can exceed 60 |
| Memory accounting | none | `tests/history_memory.rs` pins cap + whole-project nature and measures (ignored, release) |
| Classification | `classify` 137-159 | per entry: compare with next snapshot or current → Drawing/Project/Both; no-op entries dropped; label via `changes::label` if unnamed |
| Redo invalidation | 154-156 | a new Drawing step drops Drawing+Both redo, keeps Project redo; a new Project step keeps Drawing redo; a Both step drops all |
| Scoped undo | `find` 191 = `rposition(kind matches scope)`; `Kind::matches` 15 | Drawing scope skips only pure-Project entries; Both entries are taken whole (atomic) |
| Restore | `restore` 199-212 | puts back the WHOLE half (all drawing fields or all rest fields) of the snapshot; view fields untouched; sid never lowered |
| Redo entry | 169-172 | `before = cur.clone()` (state replaced), same kind and label |
| Conflict/refusal | none | no refusal exists. Conflicts are "resolved" afterwards by `Document::fix_up` (`repair_refs`), whose rest-side repairs are **not recorded** in any entry (see §8 G1) |
| Coalescing | `Document::edit_continuous` + `hist.open` | one snapshot per gesture; `record_once` (131-133) is legacy-style helper |
| Esc cancel | none in Document | canvas Esc only sets `canvas.drag = Drag::None` (`gui/src/canvas/mod.rs:109-110`); shapes stay where dragged, gesture closes on pointer release into one step. Numeric fields restore their own value so the gesture nets to zero (`widgets.rs:1094`, test `canvas/handles.rs:387`) |

GUI wrappers: `App::edit`/`edit_continuous` (`gui/src/app/edit.rs:19-31`) add `after_edit` (gen_pending, banner notes;
38-45). `App::step` (102-130) wraps undo/redo, re-expands text/group selection, then `after_history` (134-146) re-runs
`doc.sync_tools`/`sync_machine` (library stays master, no step). Gestures are closed once per frame at
`gui/src/main.rs:383` (`!pointer.any_down() && !wants_keyboard_input()`).

## 3. Mutation path audit (R3.0 inventory)

Legend: class = PU persistent undoable / CT compound transaction / CG continuous gesture / NS non-undoable persistent sync /
TV transient view-selection / RQ read-only query / BG background computation-export. "repair" = what fix_up/command repairs:
T tabs (`tab_pts`, Part tabs), O op membership (`loops.ops`), L layers, P parts/instances orphan, A arrays prune.
All `edit` paths get `fix_up` (O, T-drop, hidden/act, P, A) automatically (`shapes/ops.rs:59-86`, `parts.rs:276-286`).
`op.p.layers` is **not** repaired by `repair_refs` (only by `delete_layer`, `model.rs:191`).

| Use case | Entry point | Document API | Scope (Kind) | Class | Extra repair in command | Test coverage |
|---|---|---|---|---|---|---|
| Draw shape (rect/ellipse/poly/line) | `canvas/draw.rs:131`, `canvas/mod.rs finish_poly`, `dynin.rs:124`, `App::add_loop edit.rs:419-433` | `edit(None)` | Drawing | PU | layer stamp | `canvas/mod.rs` interaction_tests |
| Place points | `canvas/interact.rs:791` | `edit` | Drawing | PU | — | partial (snap tests) |
| Move drag (selection / instances) | `interact.rs:503-530` `parts::translate_selection` | `edit_continuous` (incremental deltas) | Drawing | CG | — | `canvas/mod.rs` Rig tests; core `document.rs:580-615` |
| Resize drag | `interact.rs:337-365` (restores `orig` each frame + `fit_to_bbox`) | `edit_continuous` | Drawing | CG | — | `handles.rs:233+` |
| Rotate drag / rotate popup | `interact.rs:366-415`, `canvas/handles.rs:35` | `edit_continuous` (`rotate_selection` moves tabs) | Both when tabs | CG | T follow | `document.rs:669`, `history.rs:424` |
| Selection bar W/H/X/Y, name, used-by | `canvas/handles.rs:208-215` | `edit_continuous` | Drawing/Both | CG | `usedby::apply` | `handles.rs:387` (Esc restores) |
| Backdrop / relief / clamp drag | `interact.rs:432,453,472,490` | `edit_continuous` | Drawing (clamps: Project) | CG | — | none specific |
| Node drag / arrow / delete / insert point | `canvas/nodes.rs:115` / 77 / 69 / 136, `editpoints.rs:17,27` | CG / `edit` per key press (no coalescing) | Drawing | CG/PU | — | none for undo |
| Start point drag / reset | `startpt.rs:71,75` / `81,84` (`parts::set_feature_start`) | `edit_continuous` / `edit` | Drawing | CG/PU | — | `startpt.rs:151-186` |
| Manual tab drag / add / remove | `canvas/tabs.rs:64,69` / `84,86` / `95,96` | CG / `edit` | Project (`tab_pts`) or Drawing (Part tabs) | CG/PU | — | none for undo |
| Nudge (arrows) | `App::nudge edit.rs:401-406` | `edit` per press | Drawing | PU | — | none |
| Mirror / mirror-copy / rotate by | `edit.rs:347-391` | `edit(label)` | Both (tabs) | CT | T follow | `document.rs:669` |
| Delete selection | `edit.rs:146-160` (`delete_shapes`+`parts::delete_instances`) | `edit(None)` + `sel_mut().clear()` | Drawing/Both | CT | T drop (`tabs_drop`), A prune, P orphan cleanup | `app/mod.rs:241,507`; `shapes/ops.rs` delete_tests |
| Delete-ask detach | `delask.rs:79` `deps::detach` | `edit` | Both | CT | O | `delask.rs:113` |
| Duplicate | `edit.rs:238-268` | `edit("Duplicate")` | Drawing | CT | group/text copy | `app/mod.rs` tests |
| Copy/paste | **no internal shape clipboard**; Paste = clipboard SVG/picture import `files.rs:264` → `place_import` | `edit("Import …")` | Drawing | CT | layers/groups created | none for paste |
| Offset / combine / corners / clean / align / trim / nest | `edit.rs:273,320`, `corners.rs:39,142`, `cleanup.rs:45`, `align.rs:38`, `canvas/trim.rs:71,90`, `nest.rs:89` | `edit(label)` (via `run_tool`, `edit.rs:223-236`) | Drawing/Both | CT | combine remaps tabs | `app/mod.rs:266-330`, `align.rs`, `nest.rs` |
| Tool preview (all dialogs) | `preview.rs:54-58` | `take_scratch`/`restore_scratch` | n/a | TV (scratch) | — | `preview.rs:92` |
| Group / ungroup / group-on-layer | `text.rs:394,401`, `groupask.rs:107` | `edit` | Drawing | PU | — | `groupask.rs` tests |
| Layers: move to layer / delete layer | `layers.rs:69-82` (`LayerEdit` enum 18-36), confirm window 85-113 (stale check `ask.version != edit_ver` 87) | `edit(label)` | Drawing (+op.p.layers Rest when deleting) | CT | L (`delete_layer` clears op.p.layers) | `layers.rs:116+` |
| Layer add/rename/hide/lock/colour, object rename/hide/lock, imports section | panel `objlist::section`, `imports_section` inside `panels/project/mod.rs:287-334` | `edit_continuous` (whole-panel closure) | Drawing | CG | — | `layers.rs` tests |
| Operations: add (panel) | `panels/project/operations.rs:210` | inside panel `edit_continuous` | Both | CG-wrapped discrete | O assign, `oid` bump | `app/mod.rs:388` |
| Operations: add (palette/menu) | `app/actions.rs:141-147` | `edit(None)` | Both | CT | O | tips/tests |
| Operations: reorder (drag/up/down) | `operations.rs:716-731` | panel `edit_continuous` | Project | CG-wrapped discrete | — | `compareui.rs:98` (indirect) |
| Operations: remove | `operations.rs:766-772` `shapes::remove_operation` | panel `edit_continuous` | Both | CG-wrapped CT | O, T, hidden/act | `document.rs:704`, `app/mod.rs:414` |
| Operations: settings / kind change | cards `panels/project/cards/mod.rs:240` (`p.kind = k`, raw) | panel `edit_continuous` | Project | CG | none | many generation tests; no undo-specific |
| Operations: use selected shapes / part tabs / preset reapply-unlink | `operations.rs:733-764` | panel `edit_continuous` | Both | CG-wrapped | O | partial |
| Preset save link / apply preset / plug piece | `panels/project/mod.rs:380-385`, `presetui.rs:14`, `mod.rs:394` | `edit(None)` | Project/Both | PU/CT | — | `app/mod.rs:536+` |
| Stock / clamps cards | `panels/project/mod.rs:288-293` | panel `edit_continuous` | Project | CG | refit_fingers frame hook may follow | `app/mod.rs:348` |
| Notes | `panels/mod.rs:256` | `edit_continuous("Notes")` | Project | CG | — | `app/mod.rs:425` |
| WCS | `exportui.rs:69` | `edit` | Project | PU | — | `exportui.rs:327` |
| Active op / hidden ops | `panels/mod.rs:394-396`, `panels/project/mod.rs:343-364`, `checkui.rs:133`, `view3d.rs:852`, `scenes.rs:557` | view setters | none | TV | — | `document.rs:758` |
| Machine choice (user) | `machmgr.rs:112 set_machine`, `91` keep post | `edit(None)` `apply_to_project` | Project | PU | — | `machmgr.rs:637+` |
| Machine follow (library edit, lib switch, undo) | `machmgr.rs:68,75,201`, `edit.rs:136-142`, `session.rs:104` | `sync_machine` | Project fields, no step | NS | — | `document.rs:772` |
| Tools follow library | `toolmgr.rs:43-53,56-59,63-68,131`, `edit.rs:133-135` | `sync_tools` | Project fields, no step | NS | reassign_missing | `document.rs:772` |
| Library switch reassign | `toolmgr.rs:130,338` | `edit(None)` reassign + `sync_tools` | Project | PU + NS | — | partial |
| Setup assistant | `setup.rs:75-101` | `set_machine` (edit) + `apply_lib_tools` + `clear_dirty` | Project | PU then dirty cleared | — | `setup.rs:645,727` |
| Arrays (create/edit/flatten/remove) | `array.rs:115-255` | `edit(label)` | Drawing | CT | A prune | `array.rs` tests |
| Parts: make/unique/break/skip | `part_edit.rs:98,106,113,123` | `edit(label)` | Drawing (+ tabs) | CT | P, T | `tests/parts.rs:126`; `part_edit.rs:170` |
| Part editor session | `part_edit.rs:45-76` | `session`, swap docs, `follow`, then one `edit("Edit part …")` via `commit_session` | Drawing | CT (session history discarded) | P | `part_edit.rs:170` |
| Fingers create | `fingers.rs:63-74` | `edit("Finger joints")` | Drawing/Both | CT | T drop | `fingers.rs:216+` |
| Fingers refit (frame hook) | `main.rs:215` → `fingers.rs:86-111` | joins open gesture via `edit_continuous`, else separate `edit` | Drawing | generator hook | — | `fingers.rs:235` (no undo test) |
| Box / text / relief / surface generators | `boxgen.rs:46`, `text.rs:303,372`, `reliefgen.rs:32`, `surface.rs:24-30` (**`*p = d` whole-project assignment**) | `edit(label)` | Drawing / Both | CT | — | `text.rs`, `surface` tests |
| Imports SVG/DXF/backdrop/STL/bitmap | `files.rs:350-406` `place_import`, `317`, `343`, `main.rs:371` (Photo op) | `edit(label)` | Drawing (+Project for Photo op) | CT | creates layers/groups | `files.rs` tests |
| Open / New / Sample | `files.rs:13-35`, `session.rs:58-88` | `replace` + `reset_after_load` (`sync_tools`/`sync_machine`, conditional `mark_dirty`) + `capture_saved_data` | n/a | NS (history reset) | normalize+repair at `new` | `files.rs:652+`, `tests/ids.rs` |
| Recovery restore | `files.rs:64-70` | `replace` + `mark_dirty` | n/a | NS | — | `recovery.rs:203` |
| Recovery writer | `recovery.rs` (`Job`) | reads data | — | BG | — | `recovery.rs` tests |
| Save | `files.rs:603-622 write_project` (synchronous, on poll of async dialog, `files.rs:132-138`) | `mark_saved` (does NOT close an open gesture) | — | save completion | filters tools to used | `files.rs:652,729` |
| Session restore (window/workspace) | `session.rs:1-54`, `restore_workspace` | none | — | TV | — | session tests |
| App setup backup restore | `gui/src/backup.rs:261,273`, `src/backup.rs` | sets `keep_project_tools/machine` only; config files, not project | — | NS (config) | — | `src/backup.rs` tests |
| Undo/redo, History window | `edit.rs:97-130`, `histui.rs:113-117` (loops `do_undo` n times), preview reads `e.snap` (`histui.rs:14-22`) | `undo/redo` | scope | — | prune selection | `document.rs`, `history.rs`, `app/mod.rs:348-455` |
| Generation | `generate.rs:54-73` (clones data, **not** `edit_snapshot`), `apply_generated 142` | read | — | BG | — | `app/mod.rs:486`, toolpaths tests |
| G-code export | `files.rs:444-492` (snapshot of `out_from` + output) | read | — | BG | — | `exportui.rs` tests |
| Drawing export | `files.rs:209-240` (`edit_snapshot`) | read | — | BG | — | — |
| CLI `putia-gcode` | `src/bin/putia-gcode.rs:62-83` | **no Document**: `load_project`, raw `machines::apply_to_project(&mut proj.data)`, `generate_parts` | — | headless builder (A1 legit), never persisted | — | `tests/cli*`/golden |
| Scenes (env hooks) | `scenes.rs:383-609` | `edit`, `mark_dirty`, setters | various | dev hooks | — | screenshots |

Non-Document "writers" in GUI tests only: `tips.rs`, `perf.rs`, `fuzz.rs`, `walkthrough.rs`, `audit.rs` (`app_lint.rs:15-24`).

## 4. Bypass audit (verified)

- No `&mut ProjectData` escape: `file` is private; `tests/document_lint.rs:25-57` rejects pub fns returning `&mut
  ProjectData/ProjectFile` or taking mutation closures other than `edit`/`edit_continuous`; `app_lint.rs:296-309` forbids a GUI
  `struct Document`. The lint is textual on `src/document.rs` only.
- Effective broad mutation surfaces that the journal must retire:
  1. `edit`/`edit_continuous` closures themselves (unrestricted `&mut ProjectData`). Worst case: the **whole side panel runs
     inside one `edit_continuous` closure every frame** (`panels/project/mod.rs:287-334`), so stock, clamps, every op card,
     op add/remove/reorder/kind, object list and imports write raw fields from egui widgets.
  2. Whole-project replacement inside `edit`: `surface.rs:30` (`*p = d`), test helper `App::set_up` (`edit.rs:9-16`, cfg(test)).
  3. Unrestricted public save-state mutators: `mark_dirty`, `clear_dirty`, `set_path`, `capture_saved_data`, `sel_mut`,
     `set_selection` (no validation).
  4. CLI mutates a raw `ProjectData` (allowed by spec A1 as headless builder; not a live document).
- `&mut App` allowlist: 67 entries (`app_lint.rs:313-382`), many are mutation sites (dialogs, panels, canvas).

## 5. Typed edit journal contract (R3.1 / extensible §4, phases 1–2)

### 5.1 Types (new `src/document/edit.rs` + `src/document/journal.rs`; `document.rs` becomes `src/document/mod.rs`)

```rust
// ids: reuse existing primitive types; aliases only (no incompatible newtypes; spec §4.1)
pub type ShapeId = u64; pub type PartId = u64; pub type InstanceId = u64;          // share the sid space (ids.rs:27-36)
pub type OpId = i64; pub type LayerId = i64; pub type GroupId = i64; pub type ArrayId = i64; pub type ToolId = String;

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    // ---- Drawing half (history::parts().0) ----
    InsertShape { at: usize, shape: LoopData },          // shape.id must be fresh (> sid high-water at plan time or allocated by apply)
    ReplaceShape { id: ShapeId, shape: LoopData },        // identity kept; carries loops.ops / lay / grp / ug / arr / start / fj
    RemoveShape { id: ShapeId },
    MoveShape { id: ShapeId, to: usize },
    InsertGroup { at: usize, group: ShapeGroup }, ReplaceGroup { id: GroupId, group: ShapeGroup }, RemoveGroup { id: GroupId },
    InsertLayer { at: usize, layer: Layer }, ReplaceLayer { id: LayerId, layer: Layer }, RemoveLayer { id: LayerId },
    MoveLayer { id: LayerId, to: usize },
    SetActiveLayer(LayerId),
    InsertArray { at: usize, array: GridArray }, ReplaceArray { id: ArrayId, array: GridArray }, RemoveArray { id: ArrayId },
    InsertPart { at: usize, part: PartDef }, ReplacePart { id: PartId, part: PartDef }, RemovePart { id: PartId },
    InsertInstance { at: usize, inst: PartInstance }, ReplaceInstance { id: InstanceId, inst: PartInstance },
    RemoveInstance { id: InstanceId }, MoveInstance { id: InstanceId, to: usize },
    SetBackdrop(Option<Backdrop>),                         // Backdrop::img is Arc<str>: cloning shares
    SetRelief(Option<Relief>),                             // Relief::hm Arc: shared
    // ---- Rest half (history::parts().1) ----
    SetStock(Stock), SetJob(Job), SetMachine(Option<Machine>),
    InsertOp { at: usize, op: Operation }, ReplaceOp { id: OpId, op: Operation }, RemoveOp { id: OpId }, MoveOp { id: OpId, to: usize },
    SetTools(Vec<Tool>),                                   // synced wholesale by the library; keep collection-level
    SetClamps(Vec<Clamp>),                                 // positional, no ids: whole collection (spec §4.1)
    SetNotes(String),
    SetOpCounter(i64),                                     // `oid`; see decision D3
    // ---- neither half ----
    RaiseShapeCounter(u64),                                // sid; inverse is a no-op (never lowered: history.rs:202)
}

impl Change {
    /// Exhaustive mapping kept in lock-step with `history::parts` (compile error on a new ProjectData field).
    pub fn half(&self) -> Half;                            // Half::{Drawing, Rest, Counter}
    fn footprint(&self, d: &ProjectData) -> Footprint;     // writes + reference reads (below)
}

pub struct Edit { pub label: Option<String>, pub changes: Vec<Change>, pub selection_after: Option<BTreeSet<u64>> }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    NoSuchEntity(EntityKey), DuplicateId(EntityKey), BadPosition { coll: Coll, at: usize, len: usize },
    ReservedId(u64), DanglingRef { from: EntityKey, to: EntityKey }, StaleRevision { planned: u64, current: u64 },
    GestureState(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntityKey { Shape(u64), Group(i64), Layer(i64), ActiveLayer, Array(i64), Part(u64), Instance(u64), Backdrop, Relief,
                     Stock, Job, Machine, Op(i64), Tools, Clamps, Notes, OpCounter }
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Coll { Shapes, Groups, Layers, Arrays, Parts, Instances, Ops }

pub struct Footprint {
    pub writes: BTreeSet<EntityKey>,
    /// Reference dependencies: TabPt.s→Shape, loops.ops→Op, lay/op.p.layers→Layer, grp→Group, arr→Array,
    /// instance.part→Part, PartTabPt→(part shape, Op), op.p.tool→Tools.
    pub reads: BTreeSet<EntityKey>,
    pub order: BTreeSet<Coll>,
}
```

### 5.2 Document entry points (extend, do not compete)

```rust
pub struct Revision(pub u64);                              // == edit_ver (incl. SCRATCH_VER bit for scratch docs)
pub struct Applied { pub changed: Changed, pub revision: Revision }

impl Document {
    pub fn revision(&self) -> Revision;
    /// Atomic: validate → stage on the live data with per-change inverses → fix_up as typed changes (repairs are appended
    /// to the edit, never run unjournaled) → validate final state → commit entry. On Err: rollback inverses in reverse order;
    /// data, history, selection, dirty, revision unchanged (A2). Closes an open gesture first (as `edit` does: document.rs:131).
    pub fn apply(&mut self, edit: Edit) -> Result<Applied, EditError>;
    pub fn apply_at(&mut self, planned: Revision, edit: Edit) -> Result<Applied, EditError>; // stale plan → StaleRevision
    pub fn begin_gesture(&mut self, label: Option<&str>);
    pub fn update_gesture(&mut self, edit: Edit) -> Result<Changed, EditError>;   // coalesce: oldest inverse, newest value per key
    pub fn commit_gesture(&mut self) -> Changed;           // == end_continuous semantics (net-zero → no entry, flag restored)
    pub fn cancel_gesture(&mut self) -> Changed;           // restore pre-gesture content + selection, no entry, revision bumps
    pub fn try_undo(&mut self, scope: Scope) -> Result<Changed, StepError>;     // StepError::{Nothing, Conflict{ reason, blocking: Vec<usize> }}
    pub fn try_redo(&mut self, scope: Scope) -> Result<Changed, StepError>;
    // kept with today's signatures (thin wrappers): edit, edit_continuous, end_continuous, undo, redo, view setters,
    // sync_tools, sync_machine, take_scratch/restore_scratch, session/follow, replace, mark_saved, edit_snapshot.
}
```

Journal entry (spec §4.2 mapped to code): `struct JournalEntry { label: Option<String>, kind: history::Kind, inverse: Vec<Change>,
footprint: Footprint, sel_before: Option<BTreeSet<u64>>, sel_after: Option<BTreeSet<u64>>, bytes: usize }`. Keep
`history::Kind`, `Scope`, `undo_label/redo_label/next_label` API so `histui.rs`, `actions.rs:310-311` keep working; `histui::preview`
(`histui.rs:14-22`) currently diffs against `e.snap` → give it `History::preview_state(i) -> ProjectData` (apply inverses to a clone)
or `changes::Change`s computed from the inverse.

### 5.3 Semantics vs current behaviour

| Concern | Current (verified) | Journal contract |
|---|---|---|
| Atomic apply | closure mutates in place; a panic leaves partial data, no step (`document.rs:133`) | staged + rollback; `Err` leaves everything unchanged |
| Repairs | `fix_up` after edit/undo/redo; repairs inside `edit` are captured by the snapshot; after undo/redo the rest-side repairs are lost (G1) | repairs computed as typed changes and included in the entry/its redo; no unjournaled repair (spec §4.1) |
| Scoped undo | Drawing scope skips pure Project entries, restores whole drawing half; no conflict check | non-tail undo: check entry.footprint (writes ∪ reads) against intervening entries' footprints; disjoint → commute; overlap → `Conflict` (UX decision D1). Both entries stay atomic |
| Redo invalidation | by Kind only (`history.rs:155`) | by footprint overlap (writes/reads/order) — must stay at least as permissive as today for disjoint cases (tests `history.rs:543`, `app/mod.rs:436`) |
| Coalescing | one snapshot per gesture, net-zero detection by equality | per-key oldest-inverse/newest-value; net-zero → no entry; keep `before_modified` restore |
| Cancel (Esc) | not supported for canvas drags (`canvas/mod.rs:109`) | `cancel_gesture`; switching canvas Esc to it is a UX change (D2) |
| Selection | not stored; pruned on undo/redo only | `sel_before/after` restored filtered to live ids; edit with `selection_after` |
| ID allocator | `sid` monotonic; `oid` restored by undo (reuse hazard G2) | `RaiseShapeCounter` never inverted; `oid` decision D3 (recommend monotonic like sid) |
| Saved identity | bool `modified`; undo always sets it (`document.rs:228`); save doesn't close gesture (G5) | `saved_fp: Option<(u64,u64)>` = `part_fingerprints` at save/open; `dirty() = fingerprints() != saved_fp` (cached per revision); non-dirtying syncs rebase `saved_fp` when clean. Behaviour change: undo back to saved → clean (D4) |
| Sync | no-history writes of tools/machine/job.safe/op.tool; snapshot undo reverts them, GUI re-syncs (`edit.rs:134-146`) | not journaled; journal entries touching `Tools`/`Machine` must not replay library contents: on sync, rewrite affected inverses' `SetTools/SetMachine` to the synced value or mark them non-restorable (report) |
| Memory | ≤60 whole snapshots (+ uncapped redo) | per-entry `bytes` (reuse `loop_bytes` approach from `tests/history_memory.rs`), Arc blobs counted once by pointer; keep 60-entry cap until budget review (spec 500/256 MiB proposed) |
| Revision | `edit_ver` bumps on every effective change, syncs, replace, mark_dirty | unchanged; `Revision` is a view of `edit_ver` |

### 5.4 Coexistence during migration (private delta adapter)

Recommended shape (single history system from phase 2a on):
1. Phase 1: engine (`Change` apply/inverse/validate, journal, footprints, gestures, saved identity) built and tested headless;
   `History` untouched in production.
2. Phase 2a: `History` storage switches to `JournalEntry` only. `Document::edit`/`edit_continuous` keep their signatures but
   become the **private adapter**: the existing `before` clone (`document.rs:132`, `take_snapshot` 187) is diffed against the
   post-`fix_up` state into `Vec<Change>` (match by stable id; reuse `changes::match_shapes` `changes.rs:82` idea), and the
   *derived inverse* is retained — the snapshot is transient. So there is never a second retained history; the adapter is
   `fn derive(before: &ProjectData, after: &ProjectData) -> Vec<Change>` with `pub(crate)` or private visibility (no `edit_raw`).
3. Ported writers call `apply`/gesture API directly; adapter call count is tracked by a lint (count of `edit(`/`edit_continuous(`
   call sites, shrinking allowlist like `app_lint.rs:313`), reaching 0 at end of phase 2 when `edit`/`edit_continuous` are deleted
   and `document_lint.rs:53` is updated.
Risk: `diff`-derived changes are only as good as id-matching; clamps/tools are whole-collection; ProjectData whole replacements
(`surface.rs:30`) are fine under diff but should be ported early.

### 5.5 Must NOT change

Scope semantics (`Kind::matches`), atomic Both entries, view fields not undoable (`act`, `hidden_ops`), sid never lowered,
reserved `EXPANDED_ID` range, history labels (`changes::label` names, command labels), `Changed` drawing/rest reporting,
revision monotonic incl. `replace` and scratch `SCRATCH_VER`, `edit_snapshot` sharing, scratch/session behaviour, sync no-history +
dirty flags (`mark_dirty_if_changed`), Part-editor single "Edit part" step, gesture net-zero → no step + flag restore + redo kept,
G-code goldens, project file format (no new persisted fields for the journal).

## 6. Migration sequence and pilot

| Order | Feature family | Writers | Gate |
|---|---|---|---|
| 1a/1b/1c | engine only | none | headless H1/H2/H3 tests, `tests/history_memory.rs` baseline unchanged, document_lint unchanged |
| 2a-0 | storage swap + adapter | all (`edit`/`edit_continuous` → adapter) | every existing core+GUI history test passes unchanged; §8 characterization tests pass or are deliberately re-pinned with a decision |
| 2a-1 | pilot (below) | 5 commands | equivalence test: same final data/history labels/Changed via adapter vs typed path |
| 2a-2 | shapes basic | draw, points, duplicate, mirror, rotate-by, delete, nudge, node edits | adapter call-site count drops; tab-follow tests (`document.rs:669`) pass |
| 2b-1 | operations + tabs | split the side-panel mega-closure (`panels/project/mod.rs:287`) into returned intents (add/remove/reorder/use/preset/settings) applied via commands; manual tabs, start points | op tests in `app/mod.rs`, `tests/golden` byte-identical |
| 2b-2 | tools/machine choices, layers/groups, arrays, Parts, Part editor commit | `set_machine`, lib switch reassign, `LayerEdit`, `array.rs`, `part_edit.rs` | `tests/parts.rs:126`, layers tests |
| 2b-3 | generators + imports + presets | fingers (move refit out of frame hook into the stock edit = extensible phase 5), box, text, relief, surface, `place_import`, backdrop/relief/STL | fingers undo test (G9) |
| 2c | gestures + property fields, CLI/fuzz | canvas drags → begin/update/commit/cancel; selection bar; notes | GUI Rig tests, screenshots; remove adapter, `edit`/`edit_continuous`, update `document_lint.rs` |
| 2d | perf | — | §4.4 release measurements |

**Pilot set (2a-1)** — small, covers each risk once:

| # | Command | Current entry | Changes | Why |
|---|---|---|---|---|
| P1 | `set_job_wcs(doc, wcs)` | `exportui.rs:69` | `SetJob` | simplest Rest value change; dirty/revision/label |
| P2 | `translate_selection(doc, ids, dx, dy)` | `edit.rs:401-406` (`parts::translate_selection`) | `ReplaceShape`/`ReplaceInstance` | discrete Drawing; selection kept |
| P3 | `delete_selection(doc, ids)` | `edit.rs:146-160` | `RemoveShape`, `ReplaceOp` (tab_pts), `RemoveArray`, `RemoveInstance`/`RemovePart` | compound + reference repair captured; Both atomic under both scopes |
| P4 | `add_operation(doc, ids, kind) -> OpId` | `actions.rs:141-147` → `shapes::add_operation` | `InsertOp`, `ReplaceShape` (ops), `SetOpCounter` | compound Both; id allocation (D3) |
| P5 | Move drag gesture | `canvas/interact.rs:503-530` | `begin/update/commit` with `ReplaceShape` | coalescing, net-zero, (cancel behind D2) |

Files: `src/document.rs` → `src/document/{mod,edit,journal}.rs`, `src/history.rs`, new `src/commands.rs` (core command fns),
`gui/src/app/edit.rs`, `gui/src/app/actions.rs`, `gui/src/exportui.rs`, `gui/src/canvas/interact.rs`, `tests/document_lint.rs`.
Tests: `tests/journal.rs` (H1 per-change invert/rollback), `tests/history_props.rs` (seeded sequences incl. P1–P5), existing
`document.rs` tests, `history_fields.rs`, `tests/parts.rs`, GUI `app/mod.rs` history tests, Rig drag tests.

## 7. Minimal application API (R3.2)

Typed free functions over `&mut Document` (no giant enum, no bus/DI/plugin runtime). Core, no egui.

```rust
// src/commands.rs
pub struct Outcome<T = ()> { pub value: T, pub changed: Changed, pub revision: Revision }
#[derive(Debug)] pub enum CommandError { Refused(String /* why::* text key */), Edit(EditError), Nothing }

pub fn translate(doc: &mut Document, ids: &BTreeSet<u64>, dx: f64, dy: f64) -> Result<Outcome, CommandError>;
pub fn delete(doc: &mut Document, ids: &BTreeSet<u64>) -> Result<Outcome<Vec<u64>>, CommandError>;   // refuses locked (why::editable)
pub fn add_shapes(doc: &mut Document, shapes: Vec<LoopData>) -> Result<Outcome<Vec<u64>>, CommandError>; // stamps layer, fresh ids
pub fn add_operation(doc: &mut Document, ids: &BTreeSet<u64>, kind: OpKind) -> Result<Outcome<i64>, CommandError>; // why::add_operation, tool_missing
pub fn set_operation(doc: &mut Document, id: i64, params: OpParams) -> Result<Outcome, CommandError>;
pub fn remove_operation(doc: &mut Document, id: i64) -> Result<Outcome, CommandError>;
pub fn set_stock(doc: &mut Document, stock: Stock) -> Result<Outcome, CommandError>;
pub fn choose_machine(doc: &mut Document, m: &Machine) -> Result<Outcome, CommandError>;            // undoable (machmgr.rs:112)
pub fn undo(doc: &mut Document, scope: Scope) -> Result<Outcome, CommandError>;

// src/application/jobs.rs (core; GUI wraps in gui::jobs::Job<T>)
pub struct GenerateRequest { pub revision: Revision, pub data: Arc<ProjectData>, pub units: Units }
impl GenerateRequest { pub fn capture(doc: &mut Document, units: Units) -> Self /* doc.edit_snapshot() */; }
pub struct GenerateDone { pub revision: Revision, pub result: Result<Vec<PartOutput>, GenError> }
pub fn generate(req: &GenerateRequest, cache: &GenCache, cancel: &Cancel) -> GenerateDone;   // wraps pieces::generate_parts_cached
pub struct ExportRequest { pub revision: Revision, pub output: Arc<Output>, pub pieces: Vec<PiecePart>, pub data: Arc<ProjectData>, pub split: Split, pub units: Units }
pub fn export(req: &ExportRequest, path: &Path) -> Result<Vec<PathBuf>, String>;              // body of files.rs:476-490
```

Mapping of existing pieces:
- `ACTIONS` (`gui/src/app/actions.rs`): stays the only GUI metadata/shortcut source; `why` fns already delegate to core `why::*`
  (`actions.rs:113-140`) → reuse as `CommandError::Refused`. `run` closures call `App` methods that become thin adapters
  (banner text, closing tool windows, selection set-from-outcome).
- `Job<T>` (`gui/src/jobs.rs:29-80`): stays GUI-side; it carries `GenerateRequest/Done`. Generation currently clones data
  (`generate.rs:60`) — switch to `edit_snapshot()` (shared Arc) and store `revision` in `gen_from`; the single `gen_job` slot +
  cancel on restart (`generate.rs:56`) already prevents stale completion overwriting newer output. Export snapshot
  (`files.rs:452-465`) should carry the revision of `out_from`. With PR #87 merged, `GenerateRequest` should carry the resolved
  `OpInput` cache key rather than raw data (read #98 when integrating).
- CLI `putia-gcode`: may stay a headless builder (A1); optional R3.2 adoption = `Document::new` + `choose_machine` + `GenerateRequest`.
- Stays in GUI: dialogs, file pickers, path state, tool windows and previews (`take_scratch`), canvas picking/snapping/drag state,
  view toggles, banners/notes, `after_edit` gen scheduling, library/machine managers' stores and their sync policy decisions.

## 8. Characterization gaps (tests to write against core `Document` unless noted)

Helper: `fn doc() -> Document` as in `document.rs:423-428`; `doc_with_manual_tabs` (`document.rs:646-666`) for op id 1 + tabs.

| ID | Behaviour to pin (current) | Exact calls / assertion |
|---|---|---|
| G1 | **Scoped undo with an intervening op-tab edit loses the tab permanently** (defect; rest-side repair not recorded) | `d=doc_with_manual_tabs(); d.edit(None,|p|p.loops.push(new_rect([120.,10.],[150.,40.],0.,1)));` let s=last id; `d.edit(None,|p|p.ops[0].p.tab_pts.as_mut().unwrap().push(tab_anchor(&p.loops,s,[130.,10.]).unwrap()));` `d.undo(Scope::Drawing)` → tabs 2; `d.redo(Scope::Drawing)` → shape back, **tabs still 2** (not 3); `d.undo(Scope::All)` then `d.redo(Scope::All)` → still 2 |
| G2 | **Op id reuse after undo + retained Drawing redo relinks shapes to a different op** (inference, mechanism verified `history.rs:210`, `ops.rs:449`, `history.rs:155`) | `d=doc(); d.edit(None,|p|{shapes::add_operation(p,&[id0].into(),OpKind::Outside);})` (Both, op id k); `d.edit(None,|p|p.loops.push(new_circle(..,0)))` (Drawing); `d.undo(All); d.undo(All);` `d.edit(None,|p|{p.oid+=1;let id=p.oid;p.ops.push(Operation{id,name:"B".into(),p:default_op_params(&p.tools[0].id)})})` → assert new id == k and `can_redo(Drawing)`; `d.redo(Drawing)` → assert `loops[0].ops == [k]` (shape now in op "B") |
| G3 | Undo back to the saved point stays dirty | `d.edit(.. stock.w+=1); d.mark_saved("a"); d.edit(.. stock.w+=1); d.undo(All);` assert `d.dirty()` and `history::rest_eq(d.data(), d.saved_data().unwrap())` |
| G4 | Redo to the saved point stays dirty | `d.edit(+1); d.undo(All); d.mark_saved("a"); d.redo(All); d.undo(All);` assert `d.dirty()` |
| G5 | Save during an open gesture then return to start → reports clean although data ≠ saved (defect) | `d.edit_continuous(None,|p|translate(&mut p.loops[0],5.,0.)); d.mark_saved("a"); d.edit_continuous(None,|p|translate(..,-5.,0.)); d.end_continuous();` assert `!d.dirty()` and `d.data() != d.saved_data().unwrap()` |
| G6 | `edit` does not prune the selection; undo does | `d.set_selection([id].into()); d.edit(None,|p|p.loops.retain(|l|l.id!=id));` assert contains id; `d.undo(All); d.redo(All);` assert not contains (pruned at 225) |
| G7 | A sync during an open gesture is folded into the gesture step | `d.edit_continuous(move); d.sync_tools(fewer,false); d.end_continuous(); d.undo(All);` assert `d.data().tools` == original full list |
| G8 | Headless undo reverts a prior sync (GUI re-syncs in `after_history`) | `d.edit(stock); d.sync_tools(fewer,false); d.undo(All);` assert tools == full list, `history().undo.len()==0` |
| G9 | **Fingers refit frame hook re-applies after undo, so Ctrl+Z cannot pass the refit (GUI)** | in `gui/src/fingers.rs` tests: create fingers at t=3 (`finger_selection`), `a.edit(None,|d|d.stock.t=6.); a.refit_fingers(); let n=a.doc.history().undo.len(); a.do_undo(); a.refit_fingers();` assert `undo.len()==n`, `stock.t==6.`, `!can_redo(All)` |
| G10 | Drawing redo survives a Project edit; Both redo is dropped by any edit (Document level) | `d.edit(drawing); d.undo(All); d.edit(stock);` assert `can_redo(Drawing)`; `d=doc_with_manual_tabs(); d.edit(mirror(Both)); d.undo(All); d.edit(notes);` assert `!can_redo(All)` |
| G11 | Total retained snapshots can exceed 60 (redo uncapped) | 5 drawing edits, `undo(All)`×5, then 60 stock edits: assert `undo.len()==60 && redo.len()==5` |
| G12 | No atomicity on panic inside `edit` | `catch_unwind(AssertUnwindSafe(|| d.edit(None,|p|{p.stock.w=1.;panic!()})))`; assert `stock.w==1.`, `undo.is_empty()`, `edit_ver` unchanged, `!dirty()` |
| G13 | Undo/redo always mark dirty, even when restoring the opened state | `Document::new(...)`, `edit; clear_dirty()... ` → after `undo(All)` `dirty()==true` (pins `document.rs:228`) |
| G14 | Esc during a canvas move drag keeps the moved shape and records one step (GUI) | `canvas/mod.rs` `Rig`: press, drag 20 px, key Escape, release; assert shape moved and `history().undo.len()==1` |
| G15 | Panel op-remove joins an open typing gesture (one step) | core analogue: `d.edit_continuous(|p|p.ops[0].p.depth+=1.); d.edit_continuous(|p|{shapes::remove_operation(p,1);}); d.end_continuous();` assert one undo entry, `undo(All)` restores op with original depth |
| G16 | `sid` monotonic but `oid` lowered by undo | `d.edit(add op); let o=d.data().oid; d.undo(All);` assert `d.data().oid < o` while `sid` ≥ before |
| G17 | Part session: no commit when session history empty; `follow` raises revision | `let s=d.session(sub); ... d.follow(&s)` assert `d.edit_ver() > s.edit_ver() & !SCRATCH_VER - 1` and no history entry |
| G18 | Drawing undo leaves dangling `op.p.layers` (not repaired) | `d.edit(|p|{let l=p.add_layer("A");})`; `d.edit(|p|p.ops[0].p.layers=vec![l])`; `d.undo(Drawing)` (layer gone) assert `ops[0].p.layers==[l]` |

## Key findings / surprises

1. History is whole-project snapshots, 60-step undo cap, redo uncapped, no memory accounting, **no conflict detection**:
   scoped undo "resolves" conflicts with unrecorded `repair_refs`, which can permanently drop manual tabs (G1).
2. Op ids are not monotonic (`oid` restored by undo) → id reuse can relink shapes to a different operation via retained Drawing
   redo (G2). The spec's A4 only names the shape counter.
3. The entire side panel (stock, clamps, all op cards, op add/remove/reorder/kind, objects, imports) mutates raw fields inside
   one per-frame `edit_continuous` closure (`panels/project/mod.rs:287`); discrete op actions coalesce with an open typing
   gesture (G15). This is the largest single migration item.
4. Dirty is a bool, not content identity: undo always dirties (`document.rs:228`), undo-to-saved stays dirty (G3), save during a
   gesture can be "un-dirtied" wrongly (G5). Save is synchronous (no async stale-completion case exists today).
5. Esc does not cancel canvas drags (state stays moved); only numeric fields self-restore. `cancel_gesture` is new UX.
6. `refit_fingers` is a per-frame generator hook (`main.rs:215`) that re-applies after undo when the thickness change was a
   separate step (G9) — confirms extensible phase 5's motivation.
7. Selection is unvalidated on set and not pruned by `edit` (G6); undo does not restore selection.
8. Generation clones the project per run (`generate.rs:60`) instead of `edit_snapshot()`; results are keyed by data (`out_from`),
   not revision; stale completion is prevented structurally by the single job slot.
9. Prior art to reuse: `LayerEdit` (`layers.rs:18-36`) is already a typed command with a stale-revision check (`layers.rs:87`);
   `why::*` is already a core availability/refusal vocabulary; `ACTIONS` is the single action registry.

## Spec-vs-code contradictions

| Spec / doc claim | Code | Note |
|---|---|---|
| `document.rs:7-8`: "The GUI, the CLI, tests and fuzz runs all edit a project through it" | CLI never uses `Document` (`putia-gcode.rs:62-83`) | CLI is a legit headless builder (A1); fix the doc comment or adopt `Document` in R3.2 |
| Extensible §4.2 "preserve existing dirty-state policy" + "track saved state by content identity" | current policy is a bool that undo always sets | these conflict; needs decision D4 |
| Extensible §4.3 "Esc restores exact pre-gesture content" as a requirement | today canvas Esc doesn't restore | new behaviour, not preservation (D2) |
| Extensible §4.2 "stale asynchronous save completions must not clear dirty" | save is synchronous (`files.rs:603-622`) | requirement is future-proofing only |
| Extensible §4.2 / A3 "compound edits never split", "Never allow a partial undo to corrupt … manual tabs" | Drawing undo with intervening Project tab edit drops tabs (G1) | existing defect to pin before migration |
| Extensible README "frame hook refitting" / spec phase 5 | refit already joins an open gesture (`fingers.rs:109`) but still frame-driven | consistent; G9 shows remaining trap |
| R3 spec "Preserve stable IDs (including allocator high-water mark)" | only `sid` is a high-water mark; `oid`, layer/group/array ids are max+1 and reusable | decide D3 |
| Extensible §4.4 "Preserve current defaults" (60) vs proposed 500/256 MiB | 60 undo, redo unbounded | measure first (history_memory.rs) |

Decisions needed before phase 1 merge: **D1** conflicted scoped undo → refuse with reason (spec) vs current silent repair;
**D2** canvas Esc → cancel gesture; **D3** make `oid` (and layer/group/array ids) monotonic, not undone; **D4** dirty by
content identity (undo-to-saved = clean).
