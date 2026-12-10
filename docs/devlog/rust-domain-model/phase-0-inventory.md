# R2.0 — Domain model and ID inventory

Part of the combined R2.0 / R3.0 / extensible-architecture phase 0 preparation, at `main` `4230f55` (2026-12-10). The coordinating log, decisions and roadmap are in [`../extensible-architecture/phase-0-baseline.md`](../extensible-architecture/phase-0-baseline.md). A static source audit (path:line at `4230f55`; "#98" = the open PR integrating #87). Gaps marked G* are tests to write; the ones already written are listed in the baseline log, section 4.

Baseline: `origin/main` 4230f55 (branch ai/fervent-fermi-adsqjl). PR #98 read with `git show FETCH_HEAD:src/toolpath/input.rs` (branch
ai/compassionate-rubin-d59iqd). Read-only, no cargo run. Line numbers are from 4230f55 unless marked #98.
"Verified" means I read the code. "Inference" means I reasoned from the code and did not run anything.

---

## 0. Headline facts

| # | Fact | Evidence |
|---|---|---|
| F1 | Operation ids and layer ids are **`i64`**, not u32. Shape/Part/instance ids are **`u64`**. Group/user-group/array/finger ids are `i64`. | model.rs:44-45,47,51-53,71,101,213,239-240,266,584,716,804,820,826,833-837,850 |
| F2 | Only the **shape namespace** has an allocator, normalization and a reserved range (`ids.rs`). Operation, layer, group, user-group and array ids each come from a duplicated `max+1` formula, with no normalization on load. | ids.rs:51-76; shapes/ops.rs:449,513; surface.rs:44; op_presets.rs:84; model.rs:182; arrays.rs:170,181; shapes/ops.rs:661,698; parts.rs:233 |
| F3 | **`oid` is lowered by undo** (it sits in the "rest" undo scope and is restored), so an operation id can be handed out again. This contradicts the doc comment at model.rs:61 ("it only grows, like `oid`"). | history.rs:36,212-215 (`cur.oid = oid`); allocation `oid.max(max op id)+1` shapes/ops.rs:449 |
| F4 | The meaning of a tool slot depends on the operation kind: `tool2` is the inlay flat, the V-carve clearing mill **or the relief roughing tool**; `rest` is the pocket rest tool **or the relief detail tool**. The 0/1/2 slot is rebuilt from these fields in at least 7 places. | model.rs:590-612; toolpath/mod.rs:421-426; cache.rs:101-104; checks.rs:100-104; sim.rs:54; replay.rs:151-154; #98 input.rs:263-268; summary.rs:184-192 |
| F5 | `Move` stores the slot as two bools `alt`/`det`. Both can be true; `which()` makes `det` win. | moves.rs:23-35; emit.rs:181-197 |
| F6 | `load_project` still converts a legacy field: `job.air` is moved onto every operation and then cleared. The R2 spec keeps this on purpose ("Preserve air-cut conversion"). #98 `OpEnv.air` still carries `job.air`, which is always false after a load. | lib.rs:83-84; #98 input.rs:133-135,143 |
| F7 | Strings that should be a closed vocabulary are compared inconsistently. `Stock.zm`: toolpath, emit, GUI and replay test `== "top"` (anything else means height mode), but `setupsheet::z_zero` tests `== "h"` (anything else means top). For an unknown `zm` the setup sheet says "top surface" while the G-code uses `t - zh`. | toolpath/mod.rs:374,864; emit.rs:230; replay.rs:146; setupsheet.rs:91-93 |

---

## 1. Domain model inventory (persisted tree)

Legend: **P** = persisted; **V** = persisted but view state (outside undo and fingerprints); **C** = persisted counter; **R** = runtime only.
"Closed?" means a closed string vocabulary. "Num?" means a numeric range is needed but nothing checks it at load (only `toolpath::sanity`
checks at generate time, toolpath/mod.rs:284-299). Serde: the crate has no `deny_unknown_fields` on the project tree, so unknown keys are
dropped silently (only post manifests deny them: post/manifest.rs:58ff).

### 1.1 ProjectFile (model.rs:17-23)
| field | type | serde | kind | default/sentinel | invariant (where) | notes |
|---|---|---|---|---|---|---|
| app | String | required | P | must be `"putia-cnc"` | lib.rs:81 refuses any other value | |
| v | u32 | default | P | 0; new files write 1 (shapes/construct.rs:219) | **never checked** on load | there is no version policy yet (R2.4) |
| name | String | default | P | "" | — | |
| data | ProjectData | required | P | | | |

### 1.2 ProjectData (model.rs:25-64)
| field | type | serde | kind | sentinel | unit/frame | invariant enforced (where) | closed? | num? |
|---|---|---|---|---|---|---|---|---|
| stock | Stock | required | P | — | stock mm | sanity at generate (toolpath/mod.rs:287) | — | yes |
| job | Job | default | P | | | `job.air` folded into ops on load (lib.rs:84) | | |
| machine | Option<Machine> | default, skip None | P | None = default machine (`machine_or_default` model.rs:388) | | `machines::normalize` only on the generate path (#98 input.rs:23-27) | | yes |
| ops | Vec<Operation> | default | P | | | op ids **not** normalized (no dedupe, no zero check) | | |
| tools | Vec<Tool> | default | P | | | Tool ids **not** deduped; `toollib::normalize_tool` is **not** run on project load (only for libraries) | | yes |
| loops | Vec<LoopData> | default | P | | 1/1000 mm ints, stock frame | ids normalized (ids.rs:51) | | |
| groups | Vec<ShapeGroup> | default, skip empty | P | | | id = max+1 (shapes/ops.rs:698; parts.rs:233; sample.rs:85; gui text.rs:329; gui app/files.rs:377) | | |
| clamps | Vec<Clamp> | default, skip empty | P | | stock mm | positional (no id) | | yes |
| backdrop | Option<Backdrop> | default, skip None | P | | stock mm | | | |
| relief | Option<Relief> | default, skip None | P | | stock mm | | | yes |
| notes | String | default, skip empty | P | | | | | |
| act | i64 | default | **V** | 0 = none | op id | repaired to the first op if dangling, `0` kept (shapes/ops.rs:67-69) | | |
| oid | i64 | default | **C** (in the rest undo scope!) | 0 | last op id handed out | **lowered by undo** (history.rs:212-215) | | |
| hidden_ops | Vec<i64> | default, skip empty | **V** | | op ids | dangling ids pruned (shapes/ops.rs:66); not deduped on load | | |
| layers | Vec<Layer> | default, skip empty | P | layer 0 is implicit while not listed (model.rs:48-50,152-156) | | duplicate/negative ids **not** normalized | | |
| active_layer | i64 | default, skip 0 | P (drawing scope) | 0 = first layer | LayerId | reset to 0 only in `remove_layer` (model.rs:193); a dangling value after undo is not repaired | | |
| arrays | Vec<GridArray> | default, skip empty | P | | | dropped by `arrays::prune` when no originals remain (arrays.rs:232-238) | | |
| parts | Vec<PartDef> | default, skip empty | P | | part-local | orphans removed (parts.rs:270-273) | | |
| instances | Vec<PartInstance> | default, skip empty | P | | | dangling `part` removed (parts.rs:277-278) | | |
| sid | u64 | default, skip 0 | **C** (outside undo; `max` on restore) | 0 | last ObjectId handed out | `< EXPANDED_ID`, `>=` every id (ids.rs:51-68; history.rs:208-210) | | |

### 1.3 Stock (model.rs:326-337) / PlugPiece (model.rs:765-777)
| field | type | serde | default | unit | invariant | closed? | num? |
|---|---|---|---|---|---|---|---|
| w,h,t | f64 | required | — | mm | sanity at generate: finite, ≤1e5 (toolpath/mod.rs:287) | | >0 not enforced |
| mat | String | default "wood" | "wood" | look only | — | open (look) | |
| cut | String | default, skip empty | "" = not set | `feeds::MATERIALS` id | — | closed (feeds table) | |
| zr | String | default "ll" | "ll" | XY work zero | none; unknown means `ll` in 5 separate matchers (model.rs:349-358, emit.rs:222, setupsheet.rs:25, gui exportui.rs:81, replay.rs:98) | **closed: ll/lr/ul/ur/c** | |
| zm | String | default "top" | "top" | Z zero | none; unknown is height mode everywhere except setupsheet.rs:92 (see F7) | **closed: top/h** | |
| zh | f64 | default | 0 | mm above the bottom (only when zm≠top) | — | | 0..t not enforced |
| PlugPiece x,y | f64 | required | | mm, drawing frame (beside the stock) | | | |
| PlugPiece same | bool | default, skip false | false | true = takes the main stock's size and zero (`effective` model.rs:781) | | | |

### 1.4 Job (model.rs:373-379)
| field | type | serde | default | invariant | notes |
|---|---|---|---|---|---|
| safe | f64 | default | 0; blank project 5 | sanity ≤1e4 | duplicated by `Machine.safe` (copied into it by machines/mod.rs:158-163) |
| air | bool | default | false | **legacy**: moved onto ops and cleared on load (lib.rs:84) | still read at toolpath/mod.rs:372, cache.rs:111, #98 OpEnv |
| wcs | u8 | default, skip 0 | 0 = G54 … 8 = G59.3 | `post_caps().wcs_name` falls back to G54 when out of range (model.rs:406) | closed index 0..9 |

### 1.5 Machine snapshot (model.rs:417-471), PostPackage (474-482), ToolSlot (493-501)
| field | type | serde | sentinel | invariant | closed? |
|---|---|---|---|---|---|
| id, name, notes | String | default | "" | `machines::normalize` gives an empty id a new id (machines/mod.rs:194) | open |
| rapid, tsc, x,y,z | f64 | required | | normalize: finite, (0,1e6], else a default (machines/mod.rs:185-193); #98 `RawMachine` keeps the raw value | |
| post | Option<String> | default, skip None | None = error at export | only `"builtin:<grbl/grblhal/fluidnc/mach/marlin>"` or `"local"` (`post::machine::choice`); pre-0.8 values are refused (model.rs:425-428) | **closed + "local"** |
| post_props | BTreeMap<String,PropValue> | skip empty | missing = the post's default | the manifest validates | open (manifest-defined) |
| post_package | Option<PostPackage> | skip None | | hash = `post::package_hash(files)` | |
| safe, rpm_min/max, feed_max, plunge_max, spin_up(`spinUp`), holder, accel*, rate*, junction | Option<f64> | skip None | None = no limit / default | spin_up clamped to 0..60 (model.rs:505) | num |
| inches | Option<bool> | skip None | None = keep the current choice | | |
| holder_on (`holderOn`) | bool | skip false | | | |
| rigid | String | skip empty | "" = light | `feeds::RIGIDITY` | **closed: light/medium/heavy** |
| tool_table (`toolTable`) | Vec<ToolSlot> | skip empty | empty = no rack | problems reported, not enforced (toolnum.rs:103-115) | |
| ToolSlot.tool_id | String | required | | references `Tool.id` | |
| ToolSlot.number / length_offset | u16 / Option<u16> | | 0 = "no tool" on most controllers (warning only); None offset = number | toolnum.rs:76-87 | |

### 1.6 Tool (model.rs:534-567)
| field | type | serde | sentinel | unit | closed? | notes |
|---|---|---|---|---|---|---|
| id | String | required | "" is filled by `normalize_tool` (toollib only) | library id | open | **this is what an operation references** |
| name, notes | String | default | | | open | |
| sys | String | default | "" = guessed from the diameter | display system | **closed: mm/in** (toollib.rs:71-73) | |
| shape | String | default "flat" | | | **closed: flat/ball/bull/vbit/engrave/taper/arc/pen** (toollib.rs:8-11) | unknown: toollib makes it "flat" (toollib.rs:74); `toolpath::ShapeKind::parse` makes it Flat (toolpath/mod.rs:193-195); "pen" has no ShapeKind (it becomes Flat), so `t.shape == "pen"` is string-tested 14× |
| angle | f64 | default 60 | | deg | | |
| flutes | u32 | default 2 | | | | |
| dia, rpm, feed, plunge, so(% dia), pd | f64 | required | | mm, rpm, mm/min, %, mm | | sanity at generate (toolpath/mod.rs:289-292) |
| tip, arc, flute, shank, stick | f64 | default, skip 0 | **0 = unknown/none/same as cutter** | mm | | |
| concave | bool | skip false | | | | |
| color | Option<String> | skip None | None = dark ink | "#rrggbb" | | |
| number / length_offset | Option<u16> | skip None | None = unnumbered / = the number | T#/H# | | see §3 |

### 1.7 Operation (model.rs:582-588) and OpParams (614-720)
| field | type | serde (wire key) | sentinel/default | unit | closed? | num? / notes |
|---|---|---|---|---|---|---|
| Operation.id | i64 | required | 0 is possible but no shape can reference it (`uses_operation` model.rs:871) | OperationId | | not normalized |
| Operation.name | String | skip empty | "" = derived label (`objects::operation_name`) | | | |
| kind | OpKind | `type`, default Outside | an unknown string is refused (opkind.rs:187; lib.rs:77-79) | | enum ✔ | |
| dir | String | default "climb" | `"conv"` = conventional, **anything else = climb** (strategy/mod.rs:243; inlay.rs:102; vcarve.rs:322; changes.rs:194) | | **closed: climb/conv** | |
| depth | f64 | required | | mm | | sanity ≤1e4 |
| ramp, tabs | bool | default true / false | | | | |
| tool | String | default | "" = no tool | Tool.id | | |
| air, surf | bool | skip false | | | | |
| rest | Option<String> | skip None | Pocket: rest tool; **Relief: detail tool** | Tool.id | | kind-dependent, F4 |
| pass_depth (`passD`) | Option<f64> | | None = tool.pd | mm | | |
| lead (`leadR`), cslow (`cornerSlow`) | Option<f64> | | None = off | mm, % | | |
| corners | Option<String> | | None = round | | **closed: dogbone/tbone**; unknown = round (strategy/mod.rs:255-258) | |
| tab_n/w/h (`tabN/W/H`) | Option<f64> | | | count, mm | | |
| tab_pts (`tabPts`) | Option<Vec<TabPt>> | | **None = evenly spaced; Some([]) = manual with none placed** (model.rs:640-642; cache.rs:91-92) | | | |
| flat, flat_pass/stock/cusp (`flatPass/Stock/Cusp`) | Option<f64> | | non-positive or non-finite = unset (model.rs:597-609) | mm | | |
| tool2 | Option<String> | `tool2` | Inlay/Plug flat; V-carve clear (used only when flat>1e-6); **Relief roughing** | Tool.id | | F4 |
| fit | Option<f64> | | | mm | | |
| piece | Option<PlugPiece> | | | | | |
| d_man (`dMan`), r_off (`rOff`), f_off (`fOff`) | bool | skip false | | | | |
| r_leave, r_so, f_so, d_so, w_leave, f_pass, helix_d/a, adaptive_so, troch_so | Option<f64> | camelCase renames | None = default; `f_pass` Some(0) = whole depth (model.rs:685-688) | mm / % / deg | | |
| helix, adaptive, troch | bool | skip false | | | | |
| f_dir (`fDir`) | Option<String> | | None = "x" | | **closed: x/y/xy** (relief.rs:228; photo.rs:74-82) | |
| pause | Option<String> | | **Some("") = standard message; None = no pause** | | | |
| custom, custom2 | Option<CustomFeeds> | | None = follow tool; non-positive values ignored (model.rs:751-759) | | | there is no custom feed for the detail tool |
| lift, join, dwell | Option<f64> | | None = 2 mm / always lift / none | mm, s | | |
| hatch | Option<Hatch> | | | | | |
| repeat | Option<u32> | | None = once | | | |
| preset | Option<String> | | name link only, removed from the cache key (cache.rs:87) | | open | |
| layers | Vec<i64> | skip empty | empty = none | LayerId | | pruned only in `remove_layer` (model.rs:191) — **not in repair_refs** |
| flute | Option<flute::Flute> | | None = default flute | | tagged enum `mode` (flute.rs:50) | |

Hatch (723-737): angle deg (default 45), gap Option mm, cross, outline (default true). CustomFeeds (741-747): rpm/feed/plunge/so Option<f64>.

### 1.8 LoopData (shapes) (model.rs:817-853)
| field | type | serde | sentinel | unit | invariant (where) |
|---|---|---|---|---|---|
| id | u64 | default, skip 0 | 0 = not given yet; `>= EXPANDED_ID` = synthetic | ObjectId | unique across the shape+Part+instance namespace (ids.rs:51) |
| c | u8 | default | **any nonzero = closed** (model.rs:881) | | — |
| ops | Vec<i64> | **`op`, alias `ops`, `with=operation_ids`** | wire scalar 0 = []; scalar n = [n]; arrays: 0s dropped, sorted, deduped on read (model.rs:856-868) | OperationId set | sorted+dedup on read, in `add_operation` (875) and in repair_refs (shapes/ops.rs:61-65) |
| rc | Option<f64> | skip None | Some = rectangle; value = the corner radius used | mm | |
| cr | Option<f64> | skip None | Some(≠0) = circle flag (construct.rs:179-181) | flag | |
| el | Option<f64> | skip None | Some = ellipse flag (construct.rs:51) | flag | |
| pt | Option<f64> | skip None | Some = drill point flag (construct.rs:94) | flag | |
| grp | Option<i64> | skip None | | ShapeGroup id, scoped per container (top level or each PartDef) | not repaired when dangling |
| ug | Option<i64> | skip None | | user group id | fresh = max(top-level ug)+1 (shapes/ops.rs:661) |
| lay | Option<i64> | skip None | **None and Some(0) both mean the first layer**; a dangling id counts as the first layer (model.rs:158-161) | LayerId | not normalized |
| fj | Option<FingerSpec> | skip None | | | FingerSpec.id i64, `edges` 0/1/2 = flat/tabs/slots (model.rs:806) |
| name | String | skip empty | "" = unnamed | | |
| hide, lock | bool | skip false | | | |
| start | Option<f64> | skip None | None = the generator chooses | fraction 0..1 of the perimeter | range not enforced |
| arr | Option<i64> | skip None | | GridArray id | dangling links cleared by arrays::prune (arrays.rs:236) |
| pts | Vec<i64> | required | | 1/1000 mm, flat X,Y pairs; stock frame (top level) or part-local (PartDef) | sanity ≤1e9 at generate (toolpath/mod.rs:294); odd length not checked (`chunks_exact` drops the last value) |

### 1.9 Other persisted leaves
| struct | fields (type, serde) | ids/refs | frame/unit | notes |
|---|---|---|---|---|
| Layer (99-107) | id i64, name, color "#rrggbb" (skip empty), hidden, locked | LayerId | | id = max+1 (model.rs:182) → **ids are reused after a delete** |
| GridArray (69-90) | id i64; cols,rows u32; sx,sy f64; centres; rowShift/colShift; mirColX/Y, mirRowX/Y, revX/Y (renamed) | ArrayId = max+1 (arrays.rs:170,181) | mm | cells capped at MAX_CELLS (arrays.rs:29) |
| Clamp (201-205) | x,y,w,h f64; height default 20 | no id | stock lower-left mm; height above the stock top | |
| PartDef (211-221) | id u64 (skip 0), name, loops, groups, tabs | ObjectId (shared) | **part-local** mm / 1/1000 mm; origin = bbox centre at creation, rounded to 1 µm (parts.rs:110) | |
| PartTabPt (225-234) | op i64, s u64, x,y f64 | op = OperationId, s = ObjectId of a Part shape | part-local mm | dropped by parts::repair_refs when unlinked (parts.rs:283) |
| PartInstance (237-261) | id u64 (skip 0), part u64, name, x,y, rot_deg (skip 0), mirror, arr Option<i64>, hide, skip, lock | ObjectId; part→PartDef.id; arr→ArrayId | stock mm; rot CCW deg, canonical [0,360), mirror before rotate (model.rs:246-250; parts.rs:24-36) | `hide` (not drawn) ≠ `skip` (not cut) |
| ShapeGroup (264-273) | id i64, name, locked, text Option<TextSpec> | GroupId; the same id can exist in d.groups and a PartDef's groups (make_part copies a shared group, parts.rs:136-140) | | |
| TextSpec (277-301) | content, font, size, spacing, word_spacing, kerning, align (enum), flow (enum), radius, arc_deg (default 90), arc_in, fit_width (0 = by hand), shadow [f64;2], path Vec<[f64;2]>, outside | | mm (stock or part-local; path moved in parts.rs:139,236,451) | |
| Relief (304-324) | name, nx,ny usize, res, zmax, hm Arc<str> (base64 u16 LE), x,y, scale, edge | | stock mm; zmax at scale 1 | fingerprinted by pointer (history.rs:81-91) |
| Backdrop (backdrop.rs:15-30) | name, x,y,w, aspect, opacity (default), visible (default true), locked, img Arc<str> | | stock mm | never cut |
| TabPt (794-799) | s u64 (skip 0), u,v f64 | s = ObjectId (0 = not given yet; dropped by repair) | u,v = fraction of the shape's bbox, y up | |
| FingerSpec (802-815) | id i64, edges [u8;4], width, clearance, depth, dog/undercut Option | finger id is per cut, not allocated centrally | mm | |
| Flute (flute.rs:23-41) | profile (tagged `mode`), rise/side Option<Wave>, fit (default true), fade, alt | | | |

### 1.10 Runtime-only state (R)
| item | where | holds |
|---|---|---|
| Document.sel: BTreeSet<u64> | document.rs:43 | ObjectIds (shapes, instances, Part shapes; SelItem resolves the kind, selection.rs:11-30) |
| Document.edit_ver / edit_snap / edit_fp / hist / continuous / saved | document.rs:39-54 | revision, snapshots, undo |
| History.Entry.snap: ProjectData | history.rs:18-26 | whole-project snapshots, ≤60 (history.rs:117) |
| Expanded / ShapeRef / CellId / DisplayExpanded | expand.rs:26-51,108 | synthetic shapes with `id >= EXPANDED_ID`, provenance (shape, instance, cell, skipped) |
| Move.op: usize, alt/det | moves.rs:10-28 | operation **index** (not id), slot as two bools |
| Item::Tool{which:u8} | toolpath/oppath.rs:46-48 | slot 0/1/2 |
| ResolvedTools [Option<(Tool,_)>;3] | toolpath/strategy/mod.rs:66 | slot-indexed array |
| GUI op_sel: BTreeSet<i64>; canvas.solo_op: Option<i64> | gui multiopui.rs:27; canvas/render.rs:536 | op ids |
| stale_ops -> BTreeSet<usize> | stale.rs:16 | op **indices** |

---

## 2. Coordinate systems and units

| frame | representation | origin/axes | conversions (cite) |
|---|---|---|---|
| Stock space mm (f64) | Stock, Clamp, PartInstance x/y, Relief x/y, Backdrop, TabPt via bbox | lower-left stock corner, Y up | |
| Integer polygon (i64, 1/1000 mm) | LoopData.pts, clip::Path | same frame as the container | `S = 1000.0` is **defined 5 times**: shapes/mod.rs:34, bitmap.rs:12, rest.rs:7, toolpath/geom.rs:4 (pub(super)), svg.rs:11; `parts::to_i` parts.rs:66-67 |
| Part-local mm / 1/1000 mm | PartDef.loops/tabs/groups.text.path | Part origin = bbox centre when made | `parts::to_world`/`to_local` (parts.rs:24-37); `shape_world`/`shape_local` (parts.rs:63, 394); mirror reverses closed winding (parts.rs:69-73) |
| Plug piece drawing frame | PlugPiece x,y | piece lower-left in the drawing; G-code uses the piece's own zero | `PlugPiece::effective/stock` model.rs:781-787 |
| Work / G-code coordinates | Em.ox/oy/zt | XY zero from zr: `Stock::work_zero_xy` (model.rs:342-360) = `toolpath::emit::zero_offsets` (emit.rs:218-220); Z0 = top, or `t - zh` | Z offset written inline 3× instead of using `Stock::top_z` (model.rs:364): toolpath/mod.rs:374,864; replay.rs:146 (replay **must** stay independent: correct to duplicate). GUI labels: exportui.rs:81-82 |
| Machine coordinates | park Z `change_z = PARK_Z - zt` | | toolpath/mod.rs:378 |
| Output units | `model::Units {Metric, Imperial}`; factor 25.4 | | model.rs:884-890; emitter `ku`; `Machine.inches` (None = keep the choice) |
| GUI display units | `ui.disp_in` (inches display), values stay mm | | gui app/chrome.rs:97-101; app/session.rs:69 |
| Screen pixels (f32, Y down) | egui Pos2 | `View{scale,offset,origin}` | `View::w2s` / `s2w` gui/src/app/mod.rs:48-55 (f64→f32) |
| Relief height map | u16 cells, res mm/cell at scale 1, zmax mm for 65535 | lower-left at (x,y) | model.rs:303-324 |
| Shape-relative fractions | `start` (perimeter 0..1), TabPt u,v (bbox 0..1) | | shapes/ops.rs:12-33 |

---

## 3. Tool roles and tool resolution

**How an operation names a tool:** by **library id string** (`Tool.id`) in `p.tool`, `p.tool2`, `p.rest` (model.rs:621,628,653). It never uses
a tool number or a name. The `T#` number is resolved later and only at generate time (`toolnum::resolve`, toolnum.rs:28-61), first match
wins: machine rack `ToolSlot{tool_id→number}` → `Tool.number` → first use (only with `tool_numbers="first_use"`; `"required"` refuses).
`H#` is the slot's offset, else the tool's offset, else the number.

**Role → field mapping (verified):**
| slot (`which`) | accessor | Pocket | Inlay/Plug | V-carve | Relief | other kinds |
|---|---|---|---|---|---|---|
| 0 main | `p.tool` | main | V-bit | V-bit | **finish** ball | main |
| 1 second | `OpParams::second_tool()` model.rs:592 | `rest` (rest machining) | `tool2` flat | `tool2`, **even when flat≤0** (`flat_mill()` model.rs:594 requires flat>1e-6; vcarve.rs:300,360 warn) | `tool2` **roughing** | `tool2` if set |
| 2 detail | `OpParams::detail_tool()` model.rs:611 | — | — | — | `rest` | — |

Emission order (verified): relief emits slot 1 (rough, relief.rs:306) → 0 (finish, :351) → 2 (detail, :382). Pocket rest = slot 1 (pocket.rs:106).
V-carve clearing = slot 1 (vcarve.rs:586). Inlay = slot 1 then 0, or 0 then 1 (inlay.rs:215-233).

**Places that rebuild slot→tool (must agree):**
| site | form |
|---|---|
| toolpath/mod.rs:421-426, 887-888 | `OpTools{main,second,detail}` |
| toolpath/cache.rs:101-104 | `(main, second, detail)` held, then hashed |
| #98 input.rs:263-268 | `OpTools{main,second,detail}` held by `cut_tool` |
| checks.rs:100-104 | `tool_of(d, op_index, which: usize)` with `match which {0,1,_}` |
| sim.rs:54 | `[tool, second, detail]`, slot = op*3+which (moves.rs:34) |
| replay.rs:151-154 | labels `(main, second, detail)` (independent reader: may only use model) |
| summary.rs:184-192 | per-kind hand-written (`tool2` / `flat_mill` / `rest`) |
| emit.rs:181-197 | `tools[*which as usize]`, then `alt = which==1; det = which==2` |
| gui view3d.rs:601-602,730,1129 | `checks::tool_of(d, op, which)` |
| #98 input.rs:295-314 `held_tool_notes` | finds the tools an operation uses by **substring search in serialized ops JSON** (`used.contains("\"id\"")`): fragile, since an op name/pause message equal to a tool id counts as use (inference) |

---

## 4. Derived state, duplicated representations, compatibility fields

| item | representations | risk |
|---|---|---|
| Op↔shape membership | `LoopData.ops` (link) **and** `OpParams.layers` (by layer); merged only in `expand::cutting` (expand.rs:166-175) and `ProjectData::op_cuts/cut_by` (model.rs:163-165) | two sources of truth by design. GUI must use `op_cuts`, not `uses_operation` (14 gui `op_cuts` uses vs 24 `uses_operation`) |
| First layer | `lay: None` vs `Some(0)`; layer 0 listed or not | normalization absent; `group_on_layer` writes None for 0 (selection.rs:164) |
| Op id wire encoding | scalar `op: n`, array `op: [..]`, alias key `ops` (fixture tests/data/flute_column.project.json uses `"ops": [1]`) | tested (tests/shared_geometry.rs:38-47) |
| Op identity | `Operation.id` (references, hidden_ops, act) **vs index `k`** (moves, events, cache key `k`, stale_ops, checks::tool_of, split groups, notes "Op k+1") | conversions are scattered; `retain_operation_geometry` keeps the list so indices stay stable (shapes/ops.rs:782-806) |
| Tool slot | `Item::Tool{which:u8}`, `Move{alt,det}`, `ResolvedTools[3]`, `checks which: usize` | 4 encodings of one 3-valued role |
| Kind | `OpKind` enum (string on the wire) | already enum ✔ |
| Safe Z | `Job.safe` and `Machine.safe` (copied by machines/mod.rs:158-163) | |
| Air cut | `Job.air` (legacy, cleared on load) and `OpParams.air` | Job.air still in the cache key and #98 OpEnv |
| Shape kind tags | `rc/cr/el/pt` Option<f64> flags | read through `is_rect/is_circle/is_point` |
| Machine normalized vs raw | `machine_of` normalizes; #98 PlanEnv keeps `RawMachine` | intentional (#98 input.rs:145-155) |
| Browser-history fields | `act`/`oid` ("browser app bookkeeping" model.rs:43), module doc "mirror the JSON that the browser app exports" (model.rs:1-3), toollib "same rules as the browser app" (toollib.rs:68) | history only (AGENTS.md: no parity goal) |
| Legacy load conversions still present | `job.air → op.air` (lib.rs:84); pre-0.8 `job.post/numbered` → machine with `post: None` so that export refuses (lib.rs:85-87,95-104); index-anchored tabs dropped + note (repair_refs; machines::old_tab_note) | the first is allowed by the R2 spec; the others fail closed |

---

## 5. Ownership and mutation sites

`Document` (document.rs) is the only writer: the field is private, there is no `&mut` accessor, and `tests/document_lint.rs` checks this.
Write API: `edit(label, FnOnce(&mut ProjectData))` (130), `edit_continuous` (155), `undo/redo` (215-217), view setters `set_active_op`
(234), `set_hidden_ops` (236), `toggle_hidden_op` (238), `sync_tools` (247), `sync_machine` (263), and the scratch helpers `take_scratch/session/
follow/restore_scratch` (280-317). After every change it runs `fix_up = ids::normalize + shapes::repair_refs` (118-121). Selection setters are
`set_selection/sel_mut` (323-325). `sel` is pruned to live ids **only after undo/redo** (209-211), not after `edit`.

Functions taking `&mut ProjectData` (called inside `edit` closures), by src file: parts 21, shapes/ops 8, arrays 7, sample 6, objects 6,
document 4, selection 3, op_presets 3, ids 3, history 2, checks 2, post/tests 2, surface 1, multiop 1, machines/mod 1, machines/manager 1, deps 1,
changes 1. Also `&mut d.loops/&mut d.ops` slices (e.g. `shapes::mirror_selection/rotate_selection`, tests/ids.rs:162-165).

`.edit(`/`.edit_continuous(` call sites: 392 in gui/src (19 continuous). Largest: app/mod.rs 45, layers.rs 35, nest.rs 25, array.rs 18,
text.rs 17, fingers.rs 15, app/edit.rs 14, tips.rs 13, scenes.rs 12. GUI closures mutate fields directly (e.g. `d.oid += 1` in scenes.rs:428 and
main.rs:529, which **bypass the op-id formula**: test/screenshot scenes only).

| subsystem | writes |
|---|---|
| ids | loops/parts/instances ids, sid |
| shapes::ops | ops (add/remove/reorder/inlay), loops.ops, tab_pts, act, hidden_ops, oid |
| parts | parts, instances, loops (make/break), groups, tabs, ops (commit_session replaces **all** ops, layers, active_layer: parts.rs:440-470) |
| arrays | arrays, loops.arr, instances.arr |
| model (ProjectData impl) | layers, active_layer, loops.lay, ops.p.layers |
| selection | loops.ug, loops.lay |
| objects | layer_move, visibility, names |
| op_presets / multiop / surface / deps | ops params / new ops / loops links |
| machines / Document::sync_* | machine, job.safe, tools |
| history::restore | everything except act, hidden_ops; sid via max |

---

## 6. ID audit

### 6.1 Namespaces
| id family | type | namespace / allocator | allocation rule | load normalization | reserved | wire | tests |
|---|---|---|---|---|---|---|---|
| Shape (`LoopData.id`) | u64 | **ObjectId namespace** (shared) | `ids::fresh`: next free after `sid`, wraps to 1 (ids.rs:18-24,71-76) | `ids::normalize`: 0, ≥EXPANDED_ID, later duplicates reassigned in slot order (shapes → each Part id + its shapes → instances), first keeps its id; sid clamped (ids.rs:51-68) | 0 = none; `[1<<63, u64::MAX]` synthetic | u64, skip 0 | ids.rs:112-207; tests/ids.rs:75-213 |
| Part (`PartDef.id`) | u64 | ObjectId | `ids::fresh` (parts.rs:144) | same pass | same | | tests/parts.rs:161-177 |
| Part shape (`PartDef.loops[].id`) | u64 | ObjectId; **keeps its id when moved into a Part** (make_part) | | same pass | | | tests/parts.rs:161 |
| Instance | u64 | ObjectId | `ids::fresh` (parts.rs:146) | same pass; instances whose `part` id no longer exists are **deleted** by repair (tests/parts.rs:175-176) | | | |
| Synthetic (expansion) | u64 | `EXPANDED_ID | fnv(inst, arr, col, row, src)`, collisions → +1 (expand.rs:57-69) | deterministic per project | never saved: `normalize` reassigns any stored one; tabs ≥EXPANDED_ID dropped (shapes/ops.rs:77) | ≥1<<63 | not persisted | tests/ids.rs:176-181 (only array copies; **no instance-shape case**) |
| Operation | i64 | own; `oid` high-water mark | `oid = max(oid, max op id) + 1`, written 4× (shapes/ops.rs:449,513; surface.rs:44; op_presets.rs:84) | **none** (0, negative, duplicates kept) | 0 = none in `op` scalar, `act` | `op` scalar or array; `act`, `hidden_ops`, `PartTabPt.op` | shared_geometry.rs:38-47 (scalar/array + malformed array) |
| Layer | i64 | own | `max(layer ids)+1` (model.rs:182) → **reuse after delete** | none | 0 = first layer (a **real** layer, not absence) | `lay`, `active_layer`, `p.layers` | tests/layers.rs; expand.rs:314-352 |
| ShapeGroup (`grp`) | i64 | per container (d.groups, each PartDef.groups) | max+1 at 5 sites | none | | | — |
| User group (`ug`) | i64 | top-level loops only | `GroupCopies` max(ug)+1 (shapes/ops.rs:660-670) | none | | | |
| GridArray | i64 | own | max+1 (arrays.rs:170,181) → reuse | prune dangling (arrays.rs:232) | | | arrays.rs tests |
| Tool | String | library ids `new_id("t")` | | no dedupe in a project | "" = no tool | | tool_rack.rs |
| Machine | String | `new_id("m")` | | | | | |
| FingerSpec.id | i64 | per finger cut | joints | | | | |

### 6.2 References and their repair
| reference | target | repaired by | rule |
|---|---|---|---|
| LoopData.ops (top level) | Operation.id | shapes/ops.rs:61-65 | drop 0/unknown, sort, dedup |
| PartDef.loops[].ops | Operation.id | parts.rs:280 | same |
| hidden_ops | Operation.id | shapes/ops.rs:66 | drop unknown |
| act | Operation.id | shapes/ops.rs:67-69 | unknown → first op (0 stays 0) |
| TabPt.s | ObjectId (top-level shape, linked to the op) | shapes/ops.rs:72-81 | drop 0, ≥EXPANDED, gone, unlinked |
| PartTabPt.(op,s) | op + Part shape | parts.rs:281-283 | drop unless the shape exists and uses the op |
| PartInstance.part | PartDef.id | parts.rs:277-278 | **delete the instance** |
| PartDef without instances | — | parts.rs:270-273 | delete |
| LoopData.arr / PartInstance.arr | GridArray.id | arrays.rs:232-238 | clear; arrays without originals deleted |
| OpParams.layers | Layer.id | **only `remove_layer`** (model.rs:191) | **not repaired after undo** |
| LoopData.lay | Layer.id | read-time fallback (`layer_of` model.rs:158-161) | dangling = first layer |
| active_layer | Layer.id | only `remove_layer` | dangling after a drawing undo is kept |
| LoopData.grp | ShapeGroup.id | none | dangling ignored (`unit_of` etc.) |
| ToolSlot.tool_id / p.tool/tool2/rest | Tool.id | none (reported: toolnum `UnknownTool`; strategies note a missing tool) | |
| Document.sel | ObjectId | document.rs:209-211 after undo/redo only | |
| Expanded TabPt (Part tabs) | synthetic ids | made per expansion (expand.rs:151-157) | |

### 6.3 Undo/redo and ids
- Snapshots are whole `ProjectData`, restored per scope (Drawing vs Rest). `act`/`hidden_ops` are never restored; `sid` = max(cur, snap)
  (history.rs:204-217).
- **References cross scopes**: drawing data (`loops.ops`, `lay`) points into rest data (`ops`), and rest data (`tab_pts.s`, `p.layers`,
  `PartTabPt`) points into drawing data. A single-scope undo can leave a dangling reference. `repair_refs` fixes op/shape references, but
  **not `p.layers`** and not `active_layer`.
- **ID reuse via scope-split undo (inference, needs tests):**
  (a) Ops: `oid` is restored by a Rest undo, so after "add op N (Project) → undo All" the next op gets N again. A Drawing redo entry that
  still links shapes to the old N then re-links them to the **new, different** op N. Mechanism: classify keeps Drawing redo entries when
  the new edit is Project-only, history.rs:157-159.
  (b) Layers: "add layer L (Drawing) → op cuts L (Project) → Drawing undo" removes L, but the op keeps `layers=[L]`. The next `add_layer`
  returns L again (max+1), so the op silently cuts the new layer. That is exactly what `remove_layer` documents it prevents (model.rs:186-187).

### 6.4 GAPS (behaviour not characterized by a test) — each is ready to write as a test
| # | Gap | Setup → expectation (current behaviour or the decision needed) |
|---|---|---|
| G1 | Duplicate operation ids on load | JSON with two ops `id:5` and one shape `op:5` → `generate` cuts the shape in **both** ops today. Pin the current behaviour, or decide to refuse/renumber (behaviour change: maintainer decision). |
| G2 | Operation id 0 / negative on load | op `id:0` with a shape `op:0` → the shape has `ops=[]` (deserializer drops 0), so the op has no shapes. op `id:-3`, shape `op:-3` → linked (uses_operation only rejects 0). Pin it. |
| G3 | Op id reuse after a Rest undo | Document: add op (no selection) → undo(All) → add op again ⇒ assert the new id ≠ the old id. **Fails today** if F3 holds; decide whether `oid` moves out of the undo scope like `sid`. |
| G4 | Drawing redo re-links to a reused op id | scenario 6.3(a) via `Document` |
| G5 | `p.layers` dangling after a Drawing undo, and layer id reuse | scenario 6.3(b); assert the op does not cut the new layer |
| G6 | `active_layer` dangling after a Drawing undo | add layer, set active, undo(Drawing) of add-layer only → `active_layer` points nowhere; the next new shape's `lay` |
| G7 | Duplicate / negative layer ids on load | two `Layer{id:3}`; `lay: Some(0)` vs None round trip (save writes `lay:0`? — `skip_serializing_if` is Option::is_none, so `Some(0)` is written as `"lay":0`) |
| G8 | `tests/ids.rs::assert_valid_ids` checks only top-level loops | extend to Parts / Part shapes / instances under random edits (make_part, break_into_shapes, duplicate_instance, commit_session) |
| G9 | Synthetic ids never reach selection/persistence through the Document | expand.rs unit tests already cover the range and stability (expand.rs:254-276, 403 `ids_of_other_shapes_stay_when_an_instance_is_added_or_skipped`). Missing: an integration test that GUI-like picking (`Document::pick_shape` on an instance/array copy) never puts an id ≥ EXPANDED_ID into `Document.sel`, and that `save_project` after `for_cutting` use writes none (tests/ids.rs:176-181 covers array copies only) |
| G10 | Selection is not pruned after `edit` | `set_selection({s}); edit(delete s)` → `selection()` still holds s. Decide whether `edit` prunes (as undo does). |
| G11 | Duplicate `Tool.id` in a project | two tools with the same id → `find` takes the first; toolnum treats them as one tool. Pin it. |
| G12 | Group-id reuse | delete text group 3, place new text → gets id 3 again (max+1); fine unless a dangling `grp` exists in a Part/undo snapshot. Characterize `break_into_shapes` group remap. |
| G13 | Array id reuse across scope undo | analogous to G5 with `arr` |
| G14 | `act` = 0 stays 0 while ops exist | load `act:0` with ops → `act` stays 0 (repair only replaces non-zero dangling). Pin it. |
| G15 | Scalar wire encoding stability | save a shape with exactly one op ⇒ `"op": n` (not `[n]`); zero ops ⇒ `"op": 0` (always written: no skip). Partly covered (shared_geometry.rs:40); add the 0 case. |
| G16 | `ops` alias with a scalar | `"ops": 3` and `"ops": [3]` both load; when both `op` and `ops` are present → serde duplicate-field error? Pin it. |
| G17 | Unknown `zm` / `zr` / `dir` / `corners` / `f_dir` / `shape` | per-mode table: G-code, setup sheet, GUI label and replay agree (F7 already disagrees for `zm`). |
| G18 | `p.tool2` set on a V-carve with no flat depth | the cache key includes the second tool (cache.rs:103) although it is unused; editing that tool invalidates the op (over-invalidation, not wrong output). Pin it or fix it when ToolRole lands. |
| G19 | Operation identity vs index | `hidden_ops` (ids) ↔ view3d `hid: Vec<bool>` (indices), reorder_operation keeps hidden state. |

---

## 7. Proposed type improvements (only where a real invariant exists)

Counts are grep line counts (src / gui / tests) at 4230f55.

| type | current | actual invariant | proposed | consumers (approx) | serialization | migration deps | verification |
|---|---|---|---|---|---|---|---|
| **OperationId** | `i64` in Operation.id, LoopData.ops, act, hidden_ops, PartTabPt.op, multiop `&[i64]`, gui op_sel/solo_op | identifies an op; 0 is the wire "none" sentinel only; ids are unique within a project (not enforced, G1) | `struct OperationId(i64)`, `#[serde(transparent)]`; absence = `Option<OperationId>`; one allocator `ProjectData::new_operation_id()` | uses_operation 61/24/6, add_operation 52/22/34, first_operation 20/8/3, set/remove_operation 18/7/6, `.act` 36/18/33, hidden_ops 24/16/10, op-id-ish `o.id` ≈89/87/6 | transparent ⇒ identical JSON, identical `fingerprint::Fp` words and `cache::op_key` bytes (the key hashes params via serde_json, cache.rs:81-88) | none; must precede R3 journal typed edits (extensible §4.1) | round-trip fixtures byte-equal; golden unchanged; G1-G4, G15-G16 |
| **LayerId** | `i64` in Layer.id, lay, active_layer, p.layers | 0 = first layer (**valid**, never "absence"); a dangling id reads as 0 | `struct LayerId(i64)` transparent, `LayerId::FIRST`; `lay: Option<LayerId>` kept (wire) but read only via `layer_of() -> LayerId` | `.lay` 41/24/7, active_layer 24/12/6, p.layers 15/5/0, layer_of 17/12/1, add_layer 16/16/5, layer_mut 7/15/7 | transparent | after OperationId (shares the model.rs edit) | G5-G7 |
| **ObjectId** (shared shape/Part/instance) | `u64` in LoopData.id, PartDef.id, PartInstance.id/part, TabPt.s, PartTabPt.s, ShapeRef, Document.sel, selection fns | persisted ∈ [1, EXPANDED_ID); one namespace; `0` = not given yet (pre-normalize) | `struct ObjectId(NonZeroU64)`? No: 0 transiently exists (code-made shapes before normalize, shapes/ops.rs:784-786, `GroupCopies::apply` sets 0). Proposal: `ObjectId(u64)` with `ObjectId::UNSET`, allocation only via `ids::fresh`, `is_persisted()`; `Document.sel: BTreeSet<ObjectId>` | `sel_mut/selection/set_selection` 9/488/0, ids::fresh/normalize/all_ids 58/51/34, EXPANDED_ID 35/2/15, `BTreeSet<u64>` signatures across selection/parts/objects/why/deps | transparent | after the Op/Layer pilot; needs R3 agreement (selection type crosses the GUI) | G8-G10, the expansion provenance tests |
| **SyntheticId** | same `u64`, distinguished by the top bit | ≥EXPANDED_ID, never persisted, never selected | separate `struct SyntheticId(u64)` returned by `expand::expanded_id`; `Expanded` loops keep `LoopData.id: u64` (internal), but `ShapeRef`/display APIs expose `SyntheticId` vs `ObjectId` | expand.rs, toolpath (via expanded loops), canvas/render.rs:531 | not serialized | after ObjectId | a test that no SyntheticId reaches `ProjectFile` JSON or `sel` |
| **Resolved refs** `SelItem` | enum of u64s (selection.rs:11-18) | kind follows from the project | `SelItem{Shape(ObjectId), Instance(ObjectId), PartShape{part,shape}}` | selection.rs | R | with ObjectId | |
| **ToolRole** | `u8` (Item::Tool), `usize` (checks/view3d), `bool alt/det` (Move), `[_;3]` | three slots: Main/Second/Detail; never alt∧det | `enum ToolRole{Main=0,Second=1,Detail=2}` in a **neutral module** (`model` or new `src/role.rs`; `moves`/`replay` must not import toolpath: tests/independence.rs:11-13); `OpParams::tool_for(role) -> Option<&str>` as the single mapping; `Move.role: ToolRole` (1 byte, same size as 2 bools) | Item::Tool + `.tool(n,…)` 21/0/0, `.alt` 25/16/54, `.det` 9/0/4, `which` in checks/sim/view3d | none (runtime); `Move` is not persisted | R4 owns strategies: coordinate; #98 `OpTools` should index by role | sim/summary/checks equality; golden unchanged; G18 |
| **CutDirection** | `dir: String` "climb"/"conv", unknown = climb | 2 values | `enum CutDirection{Climb, Conventional}` with an adapter: read "conv"→Conv, **any other string → Climb** (current policy), write "climb"/"conv" | `.dir` 3/14/6 + `== "conv"` 4 sites | custom serde keeps unknown-string behaviour; note it re-serializes an unknown as "climb" (a wire change for hostile files: needs approval, or keep the raw string in a private field) | R2.3/extensible 7a | every-mode round trip |
| **StockOriginXY** | `zr: String` | ll/lr/ul/ur/c, unknown = ll | enum + one `work_zero_xy`; replace the label matchers at emit.rs:222, setupsheet.rs:25, gui exportui.rs:81 (**replay.rs:98 stays separate**) | `.zr` 20/3/8 | same unknown-value caveat | | model.rs stock_origin_tests extended |
| **StockOriginZ** | `zm: String` + `zh` | top or h(zh), unknown = h for CAM | `enum ZZero{Top, AboveBottom(f64)}` view (accessor), wire unchanged; **fixes F7** by making setupsheet use the same accessor | `.zm` 10/7/7 | wire unchanged if done as an accessor | | unknown-zm test (G17) |
| **ToolShape** | `shape: String` | 8 values (toollib.rs:8-11); unknown = flat | extend the existing `toolpath::ShapeKind` (no Pen today) into a model-level `ToolShape` with Pen; one parse | `.shape ==` 78/27/20 | accessor first (wire string kept); Tool is also in libraries (`putia-cnc-tools`) | toollib, opkind::tool_fits | per-shape tests |
| CornerRelief / FinishDir | `corners`, `f_dir` Option<String> | closed | enums (the dressup enum exists: strategy/mod.rs:255-258) | few | adapter | R2.3 per-kind | |
| OpTarget/OpIndex | `usize` op index in Move/Event/stale/checks/cache | index ≠ id | `struct OpIndex(usize)` — **optional**; justified only if id/index mixups are found; none found → defer | | | | |

**Do NOT newtype (and why):**
| primitive | reason |
|---|---|
| Tool.id / ToolSlot.tool_id (String) | open, user/library-generated, already a typed role by field; a `ToolId(String)` adds no enforced invariant (no existence check possible at the type level) — reconsider with R2.3 resolved views |
| Machine.id, post `"builtin:…"`/"local" | already validated by `post::machine::choice` (fail closed); post_props are manifest-defined (open) |
| Stock.mat, cut, rigid, Tool.sys, names, notes, colors | display/look or table lookups; invalid = cosmetic |
| ShapeGroup id, ug, FingerSpec.id, GridArray.id | local, per-container namespaces with simple max+1; no cross-module confusion found. Revisit ArrayId only if G13 shows a bug |
| f64 lengths/feeds/percent (`so`, `pd`, `depth`…) | R2.2 says do not wrap all f64; validate at the R2.3 resolved-view boundary instead |
| `c: u8` closed, `rc/cr/el/pt` flags | changing the wire is out of scope; an accessor enum `ShapeTag` could come later, but there is no invariant to enforce |
| Job.wcs u8 | already an index with a safe fallback |
| `oid`/`sid` counters | high-water marks, not identities; keep them raw, private to the allocator functions |

---

## 8. R2.1a pilot — typed `OperationId` and `LayerId`

### 8.1 Types (new file `src/ids.rs` section, or `src/ids/op.rs`; re-exported from `ids`)
```rust
/// An operation's identity (`Operation::id`). Persisted as the bare integer. Absence is `Option<OperationId>`; the wire value 0
/// (`LoopData.op`, `act`) is mapped to `None`/empty at the serde adapters and never constructed as an `OperationId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct OperationId(i64);

impl OperationId {
    /// The id a file or a test names; `None` for the wire "none" value 0.
    pub const fn from_wire(v: i64) -> Option<Self> { if v == 0 { None } else { Some(Self(v)) } }
    pub const fn get(self) -> i64 { self.0 }
}

/// A drawing layer. `LayerId::FIRST` (0) is a real layer, always present (`ProjectData::all_layers`), never "no layer".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct LayerId(i64);

impl LayerId {
    pub const FIRST: LayerId = LayerId(0);
    pub const fn from_wire(v: i64) -> Self { Self(v) }   // every integer is a layer id; unknown ones read as FIRST via layer_of
    pub const fn get(self) -> i64 { self.0 }
}
```
- No `From<i64>`/`Deref`/`PartialEq<i64>` (they would hide raw comparisons). `Display` = the integer (it feeds labels like "op 7" today, if any).
- Note: transparent deserialization of `Operation.id = 0` still gives `OperationId(0)`. Because of G1/G2, the pilot **does not** claim
  "non-zero, unique" at the type level. That needs `ids::normalize_operations` (renumber or refuse), which is a behaviour change gated on a
  maintainer decision (§10, D1).

### 8.2 Allocators (replace the 4 duplicated formulas)
- `ProjectData::new_operation_id(&mut self) -> OperationId` = today's `oid.max(max op id) + 1` (keeps the output identical); use it at
  shapes/ops.rs:449, 513-514 (two ids), surface.rs:44/56, op_presets.rs:84. GUI scenes.rs:428 and main.rs:529 (test scenes) switch to it.
- `ProjectData::add_layer` already allocates (model.rs:180-185): return `LayerId`.

### 8.3 Fields and functions the pilot changes (keep it to model + ops lifecycle + multiop)
| file | change |
|---|---|
| src/model.rs | `Operation.id: OperationId`; `LoopData.ops: Vec<OperationId>` + `operation_ids` adapter (scalar/array/alias, drop 0 via `from_wire`, sort, dedup); `uses_operation/first_operation(-> Option<OperationId>)/add/remove/set_operation`; `PartTabPt.op: OperationId`; `act: Option<OperationId>` with a `zero_is_none` adapter (always written, 0 for None, as today); `hidden_ops: Vec<OperationId>`; `Layer.id: LayerId`; `LoopData.lay: Option<LayerId>`; `active_layer: LayerId` (skip when FIRST); `OpParams.layers: Vec<LayerId>`; all `ProjectData` layer/op methods (model.rs:151-197) typed |
| src/ids.rs | the type definitions; allocator helpers |
| src/shapes/ops.rs | repair_refs (59-85), add_operation/add_inlay (449-525), edit_operation_shapes, remove_operation, retain_operation_geometry(`&[OperationId]`), reorder_operation, tab_resolve(op), tab_positions |
| src/parts.rs | repair_refs(`ops: &[OperationId]`), commit_session, make_part tab capture |
| src/expand.rs | by-layer linking (166-175), Part tab filter (`t.op == o.id`) |
| src/multiop.rs | `ids: &[OperationId]` (43-81) |
| src/op_presets.rs, src/surface.rs, src/deps.rs (`detach(op)`), src/objects.rs (`operation_name_of`, layer_move), src/selection.rs (group_layers, group_on_layer) | signatures |
| src/document.rs | `set_active_op(Option<OperationId>)`, `set_hidden_ops(Vec<OperationId>)`, `toggle_hidden_op(OperationId)` |
| src/history.rs, src/changes.rs | compile-through only (types are Eq/Serialize) |
| GUI | mechanical: `op_sel: BTreeSet<OperationId>`, `solo_op: Option<OperationId>`, layer panel ids. Estimated ~90 op lines and ~66 layer lines in gui/src (§7). |

**Stays raw at the wire / outside the pilot:** `oid: i64` counter; JSON shapes (transparent); `Move.op`/`Event` indices (usize); `cache::op_key`
(hashes the index plus serialized params: bytes unchanged); `stale_ops` indices; toolpath strategy code (R4/V-carve owned: #98 `OpInput.params`
carries `layers` already cleared, so strategies see no LayerId); `linetext/text::*_loops(op: i64)` constructors may take `Option<OperationId>`
(0 = none today) — include them only if the compiler forces it.

### 8.4 Tests to add with the pilot
1. Wire: `op` 0 / n / [a,b] / [2,0,1,2] / alias `ops` scalar and array → typed values, and save output byte-identical (extend tests/shared_geometry.rs:38).
2. `act` 0 ↔ None round trip; hidden_ops round trip; `active_layer` FIRST omitted.
3. All examples/projects and tests/data/*.project.json: `save(load(x)) == save(load(save(load(x))))`, and generate output identical before/after
   (golden suite unchanged: no UPDATE_SNAPSHOTS).
4. `fingerprint` and `cache::op_key` stability: same values for a fixture before and after (pin hashes in a test written **before** the type change).
5. Allocator: `new_operation_id` equals the old formula, including `oid` < max op id (op_presets.rs:110-112 already asserts 151).
6. Characterization tests G1, G2, G3 (marked with the current outcome), G5, G6, G7, G14, G15, G16.
7. A layer op-assignment test: `remove_layer` prunes `p.layers`; a by-layer op cuts Part shapes once (expand.rs:314 already covers this; keep it).

### 8.5 Explicitly out of the pilot
ObjectId/SyntheticId; ToolRole; string enums; operation-id normalization/refusal on load (D1); moving `oid` out of the undo scope (D2); repairing
`p.layers`/`active_layer` in `repair_refs` (D3); any GUI refactor beyond type plumbing; R3 journal types.

### 8.6 Sequence afterwards
1. **R2.1a-fix** (after decisions D2/D3): `oid` behaves like `sid` (restore = max), `repair_refs` prunes `p.layers` and resets a dangling
   `active_layer`; flip the G3/G5/G6 tests to the desired behaviour.
2. **R2.1b ObjectId**: type in ids.rs; `LoopData.id/PartDef.id/PartInstance.id/part/TabPt.s/PartTabPt.s: ObjectId`; `ids::fresh -> ObjectId`;
   `Document.sel: BTreeSet<ObjectId>` (the R3 owner signs off: 488 GUI call lines); `SelItem` typed.
3. **R2.1c SyntheticId**: `expand::expanded_id -> SyntheticId`; `ShapeRef{shape: ObjectId, synthetic: SyntheticId,…}`; a test that synthetic ids are never
   persisted or selected (G9).
4. **R2.1d ToolRole** + enum/accessors for dir/zr/zm/shape (R2.1 part 2): one `OpParams::tool_for(ToolRole)`; replace 7 role maps; `Move.role`.
   Coordinate with R4 and #98 `OpTools`.

---

## 9. ProjectData dependency reduction

`ProjectData` is named in **47 src files** and **24 gui files** (`grep -l`). The GUI also reads it through `doc.data()` **958 times** across 70+ files
(app/mod.rs 67, text.rs 59, layers.rs 41, part_edit.rs 39, machmgr.rs 35…).

### 9.1 Classification (src)
| class | modules | what they actually need |
|---|---|---|
| **Aggregate owners (legitimate)** | document, history, ids, expand, model (impl), lib (load/save), shapes/construct (blank), parts, arrays, shapes/ops, selection, objects, changes (diff labels), sample, op_presets, surface, deps, why, multiop, machines (apply_to_project), post/tests, checks (findings over everything) | whole tree, or mutation inside `Document::edit` |
| **Generation pipeline (owner = toolpath)** | toolpath/mod.rs, cache.rs, plan.rs, strategy/mod.rs (main: `OpInput.data`), strategy/vcarve.rs, vcarve/{depth,arc_guard,stock/mod,stock/obstacles}.rs, strategy/relief.rs | on #98 these are replaced by `OpInput{params, manual_tabs, shapes: Vec<Contour>, tools: OpTools, alternatives, relief: HeightMap, env: OpEnv, plan: PlanEnv}`; `OpInput` has **no** `data` field (#98 input.rs:223-248) |
| **Narrow readers that take the whole project** | replay (stock zero, machine rapid/tsc/rates, dwell unit, per-op tool names: replay.rs:140-154); sim (stock size + per-op 3 tools: sim.rs:47-70); setupsheet (stock, zero, tools, ops); summary (ops, tools, stock); split (ops+tools: split.rs:51-119); pieces (clones the project per piece: pieces.rs:24-30); stale (cut parts per op); drawing_export (loops+selection); flute::longest_path (loops of one op); post/describe (machine+ops); toolnum (Machine+Tool only ✔); gcodelink/rest (tests only) | stock view, machine view, op→tools view, op→shapes view |

### 9.2 Proposed narrow read views (coordinated with #98)
Rule: **one resolution layer**. #98's `toolpath::input` is the CAM resolution layer. The views below are borrowed projections in core
(`src/model/view.rs` or `src/query.rs`) that #98's `resolve` and the non-CAM readers both call, so no second copy of the project exists.

| view | shape | replaces | consumers | relation to #98 |
|---|---|---|---|---|
| `StockView<'a>` (or methods on `Stock`) | `size()`, `work_zero_xy()`, `z_zero() -> ZZero`, `top_z()` | inline `zm=="top"` (toolpath/mod.rs:374,864), setupsheet z_zero, emit labels, gui exportui/stock panel | toolpath emit, setupsheet, summary, GUI | `OpEnv::new(&Stock, …)` (#98 input.rs:140) already takes `&Stock`: feed it from the same accessor. **replay keeps its own copy** (independence) |
| `OpTools::resolve(&OpParams, &[Tool]) -> [Option<&Tool>; 3]` by `ToolRole` | single slot mapping | toolpath/mod.rs:421-426, cache.rs:101-104, checks::tool_of, sim.rs:54, summary.rs:184-192, view3d | sim, checks, summary, split, setupsheet, GUI | #98 `resolve` (input.rs:263-268) builds `OpTools` from it, then holds them (`cut_tool`); **replay may not call toolpath**, so this must live in `model`/neutral module |
| `op_shapes(&ProjectData /*expanded*/, OperationId) -> impl Iterator<&LoopData>` | `loops.filter(uses_operation)` | 5+ copies (toolpath/mod.rs:420, #98 input.rs:276, cache.rs:93, stale, flute::longest_path, plan::start_points) | as listed | #98 wraps each in `Contour` |
| `MachineView` = `machine_of(data)` + `post_caps()` | normalized machine | `data.machine.clone().unwrap_or_default()` in replay.rs:141 (replay normalizes nothing, by design?) | toolpath, summary, describe | #98 already has `machine_of` (input.rs:23-27) and `MotionEnv`/`RawMachine`: move `machine_of` out of toolpath to `machines` so non-CAM readers can share it |
| `LayerQuery` (methods already on ProjectData: `layer_of`, `op_cuts`, `cut_by`, `shape_hidden/locked`) | keep it, typed with LayerId | GUI raw `.lay` reads (24) | GUI canvas/objlist/layers | expand consumes it; OpInput sees none |
| `Selection` resolved view (`selection::items`) | `Vec<SelItem>` | GUI ad-hoc `d.loops.iter().filter(sel.contains)` | GUI | R3 |

GUI: the biggest wins are read-only panels that need one slice (stock panel → `Stock`+`Clamp`; tool lists → `&[Tool]`; layers.rs → layers +
`layer_object_count`). That is R3 work; R2 should provide only the typed query functions above, not new GUI state.

**Do not:** add a `ProjectView` struct that copies fields; give #98 a second "resolved settings" type that duplicates `OpInput`; make
replay/verify use any of the CAM views (tests/independence.rs).

---

## 10. Decisions needed (maintainer)
| D | Question | Options |
|---|---|---|
| D1 | Duplicate/zero operation ids on load | keep (pin G1/G2) / renumber like shapes (changes output for such files) / refuse with a message (fail closed) |
| D2 | `oid` restored by undo (F3) | make it monotonic like `sid` (history `restore` = max), fixing G3/G4 |
| D3 | `p.layers`/`active_layer` repair | prune in `repair_refs`, or a monotonic layer counter (would add a persisted field: a format change) |
| D4 | String→enum for dir/zr/zm/shape: keep unknown strings verbatim on re-save? | adapter with preserved raw (no wire change) vs canonicalize (wire change for hostile files only) |
| D5 | Should `edit` prune the selection like undo does (G10)? | |

---

## Key findings / surprises
1. IDs are `i64` (ops, layers) and `u64` (objects). The typed ids must keep these integer widths on the wire.
2. `oid` can go down on undo, so operation ids can be reused. That contradicts model.rs:61, and a Drawing redo can then re-link shapes to the wrong operation (inference, G3/G4).
3. Layer ids are max+1 and `p.layers` is not repaired after undo, so an operation can silently cut a new layer that reused an old id. `remove_layer` documents that it prevents this, but only for direct deletes (G5).
4. Operation ids get no load normalization at all. Duplicate ids make one shape link to several operations (G1).
5. The role fields `tool2`/`rest` change meaning per kind (relief: `tool2` = roughing, `rest` = detail). The 0/1/2 slot mapping is duplicated in ≥7 places plus 4 encodings (u8, usize, two bools, array index). `ToolRole` must live in a neutral module because replay/moves use it.
6. `Stock.zm` unknown-value handling disagrees between the setup sheet and the G-code (F7). The XY-zero label matchers are duplicated in 4 non-replay places.
7. `S = 1000.0` is defined 5 times. `Stock::top_z()` exists, but the generator re-derives it inline twice.
8. `Document.sel` is pruned after undo/redo but not after `edit`.
9. #98 `held_tool_notes` finds used tools by substring search on serialized ops JSON. #98 `OpEnv.air` carries `job.air`, which `load_project` always clears.
10. `ProjectFile.v` is written but never checked. No struct in the project tree denies unknown fields.

## Contradictions (spec ↔ code)
| # | Spec/doc says | Code does |
|---|---|---|
| C1 | model.rs:61: "`sid` … only grows, like `oid` for operations" | `history::restore` sets `cur.oid = oid` (history.rs:212-215); oid is in the Rest undo scope (history.rs:36) |
| C2 | model.rs:186-187: a deleted layer's operations stop cutting it "so a later layer that gets the same id is not cut" | true only through `remove_layer`; a scope-split undo bypasses it (no repair of `p.layers`) |
| C3 | R2 spec R2.1: "`ToolRole` should replace numeric 0/1/2 … preserving compact representation" | the 0/1/2 slot also exists as `Move{alt,det}` bools and `checks which: usize`; `tool2`/`rest` are kind-dependent, so a role is not one field |
| C4 | R2 spec R2.0: start from "`shapes.rs`" | it is a module directory `src/shapes/{mod,construct,edit,ops,query}.rs` |
| C5 | extensible spec §4.1 uses `ShapeId` | R2.1 asks for a shared `ObjectId` (shapes, Parts, Part shapes and instances share one namespace, ids.rs:26-36). Pick one name before R3 journal types |
| C6 | AGENTS.md "No legacy readers" | `load_project` converts `job.air` (lib.rs:84). The R2 spec explicitly says to preserve it, so it is a sanctioned exception and should be listed in a legacy inventory (extensible §8 `docs/legacy.md`, which **does not exist** yet) |
| C7 | model.rs:1-3 "structs mirror the JSON that the browser app exports"; toollib.rs:68 and machines/mod.rs:184 "same rules as the browser app" | AGENTS.md: browser parity is not a goal. These are stale history comments, not requirements |
| C8 | R2 spec R2.1 "Start with `OperationId` and `LayerId` in localized APIs" | `Operation.id`/`LoopData.ops` are read in ~180 op-id lines across src and gui (§7), so a field-type flip is not local. The pilot in §8 limits core edits to model/ids/shapes::ops/parts/expand/multiop plus mechanical GUI plumbing |
| C9 | #98 input.rs:133-134 calls `OpEnv.air` "the old project-wide air-cut flag" (live) | after `load_project` it is always false (lib.rs:84); it only matters for projects built in code |
