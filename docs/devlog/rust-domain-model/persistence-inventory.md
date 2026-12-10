# R2.4 / extensible phase 8 — Persistence and compatibility inventory

Part of the combined R2.0 / R3.0 / extensible-architecture phase 0 preparation, at `main` `4230f55` (2026-12-10). The coordinating log, decisions and roadmap are in [`../extensible-architecture/phase-0-baseline.md`](../extensible-architecture/phase-0-baseline.md). A static source audit (path:line at `4230f55`). The characterization tests the text mentions (`tests/arch_persistence.rs`, `tests/arch_ids.rs`) are now committed and pass.

---

## 1. Compatibility and normalization rule inventory

Classes: **HIST** = historical data migration or detection · **VAL** = current-format validation or normalization · **OPT** = default for a
user-authored optional setting · **EFF** = effective runtime default · **MACH** = machine-specific computation · **DER** = derived runtime
data · **DEAD** = dead code.
Owners: **compat** = persistence-boundary compat module · **validate** = current-format validate/normalize stage · **wire** = serde wire
DTO/adapters · **resolve** = domain resolve (R2.3) · **keep** = leave where it is.

### 1a. Project file (`*.putia`, `.putiacnc`, `.json`, `"app":"putia-cnc"`)

| id | location | what it does | class | existing test | owner | risk if moved |
|---|---|---|---|---|---|---|
| P01 | src/lib.rs:81 | Refuses `app != "putia-cnc"` ("This is not a PutiaCNC project file."). Runs **after** the full serde decode, so a non-project gives the serde error first. | VAL | arch_persistence `a_file_of_another_app_or_without_data_is_refused` | validate (identify stage) | low |
| P02 | src/lib.rs:77-80; src/opkind.rs:184-188, 196-212 | An unknown op `type` fails the decode. A second raw parse (`first_unknown_type`) then names the op: `Operation {n} has an unknown type "{kind}".` | VAL | src/toolpath/mod.rs:781 `unknown_operation_kind_is_refused_with_its_name` | validate (keep message byte-identical) | med: callers and tests match the exact string |
| P03 | src/lib.rs:71 doc; no `deny_unknown_fields` on any project struct (grep: only src/post/manifest.rs has it) | Unknown keys are ignored on load and dropped on save: `data.gcode`, top `exported`, `data.v`, `job.post`, `job.numbered`, `tabPts[].l`, machine `numbered`/`arcs`. | VAL (policy) | gui/src/app/files.rs:686-701 (`gcode`); machines/mod.rs:552 (machine `arcs`) | wire (document as policy) | med: the old-shape detectors (P05, P07) depend on these keys being ignorable |
| P04 | src/lib.rs:83-84 | **Air cut:** when `job.air` is true, every op gets `p.air=true`, then `job.air=false`. | HIST (safety) | tests/air.rs:20 (load only: no G-code equality, no save round trip, no CLI) | compat | **high**: if this is lost, an old air-cut project cuts stock |
| P05 | src/lib.rs:85-87, 95-104 | A file with no `data.machine` whose raw `job` has `post` or `numbered` gets `Machine{post:None,..default}`, so it fails closed at export and is never read as GRBL. This is a third raw parse of the text. | HIST (detection; fail-closed) | src/machines/mod.rs:518-560; arch_persistence | compat | **high**: a silent GRBL default if lost |
| P06 | src/model.rs:425-428 (`post: Option<String>`); src/post/machine.rs:38-69 (`choice`, `invalid_post`); src/machines/mod.rs:48-56 (`old_machine_note`) | The old machine copy (`post` missing, `""` or `"mach"`) is kept unconverted. Export refuses it and names the value. Callers raise the note. | VAL + HIST diagnostic | machines/mod.rs:461; tests/cli.rs:254; gui/src/machmgr.rs:773 | keep (post side, read-only); note text → compat | high: the export guard must stay in post/ |
| P07 | src/model.rs:794-800 (`TabPt.s` has `#[serde(default)]`); src/shapes/ops.rs:76-80; src/machines/mod.rs:58-116 (`old_tab_note`, a raw parse) | **Old index-anchored tabs** `{"l":i,"u","v"}`: serde drops `l`, `s` becomes 0, and `repair_refs` removes the tab. The result is `tab_pts = Some([])`. Callers compute the note from the raw text (gui/src/app/files.rs:16, src/bin/putia-gcode.rs:64). | HIST (drop + warn) | tests/ids.rs:259; gui/src/app/files.rs:765; machines/mod.rs:571 | compat (detection + note); the drop stays as VAL | **high**, see K1 |
| P08 | src/model.rs:823-869 (`operation_ids`, `rename="op"`, `alias="ops"`) | `op` is read as a scalar (0 = none) or an array. Ids are de-duplicated and sorted, and 0 is dropped. Writes `0`, `id` or `[..]`, so files with one op stay byte-stable. The alias `"ops"` appears in no fixture and no test (grep), and its origin is unknown (history squashed at e4d3c1f). | VAL (dual wire form written by current code); alias `ops` = HIST/possibly DEAD | tests/shared_geometry.rs:38 | wire (keep adapter); alias: decide in a reviewed PR | med: the byte stability of the goldens' inputs |
| P09 | src/ids.rs:51-68, called at src/lib.rs:88 and src/document.rs:64 | Shape/Part/instance ids that are 0, reserved or duplicated get fresh ids. `sid` is clamped. Deterministic and idempotent. `oid` is never raised (ids.rs does not touch it). | VAL | tests/ids.rs (several), src/ids.rs:91+ | validate | med: the order relative to P10 (see §4) |
| P10 | src/shapes/ops.rs:59-84 (+ `parts::repair_refs`, `arrays::prune`); src/lib.rs:89; src/document.rs:65 | Drops dangling op refs on shapes, `hidden_ops` and `act`. Drops tabs that anchor to missing shapes or shapes the op does not use. Prunes Part refs and orphan arrays. | VAL | parts tests; arch_persistence `load_repairs_dangling_references` | validate | med |
| P11 | src/model.rs:20 (`v: u32`, default 0); src/shapes/construct.rs:219 (writes 1) | **No version marker in practice.** `v` passes through and is never read (grep `\.v` shows no check). Fixtures hold 1 (examples, hardware_*, parts) or 2 (browser-exported tests/data). | VAL (opaque) | none | identify stage (document: "not a version") | low |
| P12 | src/model.rs:612 (`#[serde(rename="type", default)] kind`) + opkind.rs:23 (`#[default] Outside`) | A **missing** `type` silently becomes Profile outside. `first_unknown_type` skips a missing type (opkind.rs:205, `Option`). | VAL/OPT, but it changes machining | none | **fixed after Phase 0 (M11)**: refused, "Operation {n} has no type." (`opkind::first_missing_type`) | was med: a silent reinterpretation (spec §8 forbids it) |
| P13 | src/model.rs:285-287 (`TextSpec.kerning` default false, "texts made before it existed have it off"); new texts set true (gui/src/text.rs:96) | A historical meaning carried by a default. It only affects re-setting text: the stored outlines are points. | HIST (semantic default) | none | wire (comment marker) | low |
| P14 | src/model.rs:595-601 `vcarve_clear_pass` ("older projects keep using the smaller of the operation and tool limits") | `flat_pass` → `pass_depth` → `tool.pd`, capped at `tool.pd`. | EFF | vcarve tests | resolve | med: changes G-code |
| P15 | src/model.rs passim (`d_climb`, `ramp`=true, `d_wood`, `d_ll`, `d_top`, `d_clamp_h`=20, `d_hatch_angle`=45, `ninety`, `Machine::default`) | Defaults for optional current fields. | OPT, **not legacy** | golden fixtures implicitly | wire | med: wire-level defaults that change machining |
| P16 | `skip_serializing_if` throughout model.rs; src/objects.rs:854 test | Writes optional fields only when they are set, so older-shaped files keep their bytes. | VAL (write policy) | objects.rs:845; sample.rs:571 (relief only) | wire | med: byte stability |
| P17 | gui/src/app/files.rs:603-610 `write_project` | Before saving: `name` := file stem, and `tools.retain` keeps only **`o.p.tool`**. Second tools (`tool2` = inlay/V-carve flat/relief finishing, `rest` = pocket rest/relief detail) are **dropped from the saved project**. | DER (save transform in the GUI); **bug** | none | save adapter (core); the fix changes saved bytes and needs approval | **high**, see K2 |
| P18 | gui/src/app/files.rs:9-10, 628-633 | Opens `.putia`, `.putiacnc` and `.json`. Save As forces `.putia`. Save keeps the existing path. | VAL (GUI) | files.rs:637, 652 | keep (GUI) | low |
| P19 | src/document.rs:63-65 | `Document::new` runs `ids::normalize` and `repair_refs` again: the same work as load, done twice. | VAL (duplicated) | files.rs:765 (no dirty after open) | validate (one owner; Document keeps a debug assert) | low |
| P20 | src/model.rs:557-560 `layer_of`; model.rs:748-760 `work_zero_xy_for` | An unknown layer id counts as layer 0. An unknown `zr` gives (0,0). | EFF tolerance | model.rs:917-965 | keep / resolve | low |
| P21 | src/model.rs:1-3, 43; machines/mod.rs:183; toollib.rs:1, 68, 261 | Comments: "mirror the JSON that the browser app exports" and "same rules as browser app". | stale doc (contradicts AGENTS.md) | — | rewrite comments | none |

### 1b. Machine package (`<config>/machines/<f>/machine.json` + `post.toml`/`post.rhai`, `index.json`, `.putiamachine`)

| id | location | what it does | class | test | owner | risk |
|---|---|---|---|---|---|---|
| M01 | src/machines/mod.rs:9-12; store.rs:22, 204-219 | `<config>/machines.json` (before 0.8.0) is never read. One note while no machine folders exist. The file is never touched. | HIST (refusal diagnostic) | store.rs:690-715 | compat (note) | low |
| M02 | store.rs:151-162 (`parse_folder`) + post/machine.rs:63 | A machine whose post is not a reference is refused ("…older than 0.8.0: choose the machine again…"). Applies to folder load, `.putiamachine` import and backup validation. | VAL + HIST message | store tests; cli.rs | keep | med |
| M03 | store.rs:163-166; mod.rs:183-233 `normalize` | Empty id → `m-<folder>`. Fail-open clamps: rapid/tsc/x/y/z out of range → default; `safe` ≤0 → 5, capped at 200; bad limits → None; rpm min/max swapped. | VAL (repair; affects machining) | mod.rs:635 | validate | med: a `safe` clamp is silent |
| M04 | src/machines/manager.rs:20-26 `fill_list_defaults` (called store.rs:281) | `safe: None` → `DEFAULT_SAFE_Z`, written back into the list and saved. | EFF written back | none found | resolve (do not persist) | low |
| M05 | mod.rs:356-373 `adopt` / `adopt_from_project` | Never adopts an invalid-post copy. A copy with `safe: None` takes the project's `job.safe`. | VAL | mod.rs:647, 461 | keep | low |
| M06 | store.rs:49-58 (`Index.v` default 0, not checked); store.rs:334-337 (writes `v:2`); backup.rs:254 (requires `v==2`) | Version markers disagree: a normal load accepts any `v`, a backup restore needs exactly 2. | VAL (asymmetric) | backup tests | validate (one policy) | low |
| M07 | mod.rs:34-46, 308 (`Machines{v}`, `one()`, derive Serialize/Deserialize) | Grep finds no serde (de)serialization of `Machines` in production. The struct is built in memory only. | **DEAD (probable; confirm by removing the derive)** | — | remove in a reviewed PR | none |
| M08 | src/post/manifest.rs:11-12, 58-131, 157-161, 220-225 | Exact `format_version = 1`, read first. `deny_unknown_fields` everywhere. The only strict file family. | VAL | post tests | keep (out of scope: post/**) | — |
| M09 | model.rs:470-487 (`PostPackage`), post/machine.rs:76-87 (`package_hash`), mod.rs:146-153 (`project_copy`), mod.rs:167-181 (`installed_post_note`) | The project carries a snapshot of the machine's own post with its hash, so it writes the same G-code on any computer. | VAL (portability contract) | tests/tx35.rs:69; cli.rs:219, 281 | keep (hash semantics frozen) | high if changed |
| M10 | gui/src/machmgr.rs:120-124 `fill_machine_from_job` | Library machine `inches: None` ← the current UI unit, written back into the library. | DER written back | none | resolve | low |

### 1c. Preferences and operation presets (`settings.json`)

| id | location | what it does | class | test | owner | risk |
|---|---|---|---|---|---|---|
| S01 | gui/src/prefs.rs:16-19 (`#[serde(default)]` on the struct) | Every key is optional. Unknown keys are ignored. No version. | OPT/VAL | prefs.rs:142 | keep | low |
| S02 | gui/src/prefs.rs:101-117 | **Any parse error → `Settings::default()`**. `save`/`modify` then overwrite the file. `operation_presets: Vec<Preset{params: OpParams}>` (prefs.rs:21; op_presets.rs:11), so one preset with an unknown op `type` or a type change wipes **all** settings and presets. | VAL fail-open (data loss) | none | validate (per-entry tolerant decode or refuse-and-keep) | med |
| S03 | prefs.rs:43 `setup_done: Option<bool>` ("absent in settings saved by older versions") | Missing means not set. | OPT | — | keep | none |
| S04 | gui/src/app/session.rs:116 (`selection_anchor.unwrap_or(6)`) + src/selection.rs:183 ("6 is the lower-left corner used by older versions") | An effective default with a historical reason. | EFF | — | keep | none |
| S05 | session.rs:113-130 (theme filter, `snap_mm` range filter …) | Range checks when the settings are applied. | EFF | — | keep | none |
| S06 | src/op_presets.rs:15 `reusable` | Fields that belong to a project (`tab_pts`, `piece`, `surf`, `pause`, `preset`, `layers`) are never stored in or compared with a preset. | VAL | op_presets tests | keep | low |

### 1d. Tool library (`tool-libraries.json`, export/import `putia-cnc-tools`)

| id | location | what it does | class | test | owner | risk |
|---|---|---|---|---|---|---|
| T01 | src/toollib.rs:171-195 | `app == "putia-cnc-toollibs"` is required. `v` is **not** checked. All struct fields are required (no serde default). | VAL | toollib.rs:433 | validate | low |
| T02 | gui/src/toolmgr.rs:24-26 + 32-39; gui/src/main.rs:379 | **Parse failure → seed library**, saved by the next `libs_dirty` (set by `sync_tools` on every project load). The user's library file is silently replaced. | VAL fail-open (data loss) | none | validate (refuse and keep the file aside) | med |
| T03 | toollib.rs:62-88 `normalize_tool` (`sys:""` → `infer_sys`) | Clamps and fills. Runs on library load, import and merge, but **not** on project tools in the CLI path, so GUI and CLI tools can differ. | VAL | toollib tests | validate | low |
| T04 | toollib.rs:261-283 | Interchange format `putia-cnc-tools` (`v` ignored, at most 500 tools). | VAL | toollib tests | keep | low |
| T05 | toollib.rs:288-296 `reassign_missing`, via document.rs:247-257 on GUI load | An op whose tool is missing is re-pointed to the first library tool, and the project is marked dirty. This changes machining (the GUI only). | DER (GUI) | gui tests | keep (document) | med |

### 1e. Session, workspace, recovery, backup

| id | location | what it does | class | test | owner | risk |
|---|---|---|---|---|---|---|
| W01 | src/workspace.rs:20-40, 128 | `#[serde(default)]`. The old `view`/`right_tab` are dropped, not converted. An unknown `step` opens Design. | HIST (non-conversion) + OPT | workspace.rs:124 | keep | none |
| W02 | workspace.rs:54-57 | A damaged `workspaces.json` → empty, overwritten later. | VAL fail-open | workspace.rs:96 | keep (low value) | none |
| R01 | gui/src/recovery.rs:10-11, 30-35 | `format == "putia-recovery-v1"` exactly. The embedded project is re-run through `load_project(save_project(..))`, so it gets the same migrations. The serde decode of the embedded `ProjectFile` comes first, so an unknown op type gives a raw serde error, not the P02 message. | VAL | recovery tests in the gui crate (not enumerated) | keep; call the facade | low |
| R02 | gui/src/recovery.rs:114; src/persist.rs:132 | `write_atomic_checked` stops a stale autosave from committing. | VAL | persist.rs:243 | keep | — |
| B01 | src/backup.rs:69-73 | Manifest `app == "putiacnc-setup"` and `v <= 1`. A newer file is refused ("from a newer version"). **The only family with an explicit future-version refusal.** | VAL | backup tests | keep (model for the project policy) | — |
| B02 | backup.rs:191-209 vs toollib.rs:191 | A restore is stricter than a normal load (`v==1`, unique ids, non-empty libraries). | VAL (asymmetric) | backup tests | validate | low |
| B03 | backup.rs:226-260 | Machines are validated through `parse_folder` + `for_machine` (+ `load_package`), and the index must have `v==2`. | VAL | backup tests | keep | — |
| B04 | backup.rs:178 | `settings.json` in a backup is only checked to be a JSON object. | VAL | — | keep | low |

### 1f. Compatibility that leaks into normal execution (CAM / GUI / reports)

| id | location | leak | class | owner |
|---|---|---|---|---|
| C01 | `job.air` read **after** load has cleared it: src/toolpath/mod.rs:372, 862 (`sz_init` +10); strategy/mod.rs:202; strategy/relief.rs:105; photo.rs:50; draw.rs:54; flute.rs:84; toolpath/cache.rs:112 (cache key); src/summary.rs:264; src/setupsheet.rs:187. **PR #98** carries it further: input.rs:134-143 `OpEnv.air` ("the old project-wide air-cut flag"), pipeline.rs:77. | Dead state in the file path but a live API for any in-memory `ProjectData`. **Inference:** `sz_init` is raised by 10 mm only when `job.air`, so a migrated project (job.air=false, all ops air) may start at a different initial Z than the same data before migration. No test compares the two. | HIST leak → resolve (remove after the compat stage guarantees `job.air==false`) |
| C02 | src/toolpath/strategy/vcarve/floor.rs:20-23, 49, 171 ("matches legacy 0.24·tn / 0.13·tn", "backward-compatible default residual quality") | Defaults kept so the goldens do not change. | EFF; keep (out of scope: toolpath/**) |
| C03 | src/objects.rs:12, 61, 148, 893 | A "Mixed layers" bucket for legacy or hand-edited groups that span layers. | GUI presentation of tolerated data; keep |
| C04 | the `Some([])` vs `None` tab semantics at toolpath/dressup/tabs.rs:115 and profile.rs:143-148 | After P07 an op with `tabs=true` and `tab_pts=Some([])` cuts **no tabs** (every job's `iv` is None). Automatic tabs (`tabN`) are not used. | consequence of HIST; see K1 |
| C05 | diagnostics are not part of the load result: `old_tab_note` (gui/src/app/files.rs:16; src/bin/putia-gcode.rs:64), `old_machine_note` (gui/src/machmgr.rs:53; putia-gcode.rs:75) | Each caller must remember to call them on the raw text. Recovery restore and samples do not (harmless today: their data is already migrated). | compat should return the notes |

---

## 2. Supported-format and compatibility matrix

| family | file | shape/version marker | older shapes accepted (how) | refused (message) | unknown fields | atomic write |
|---|---|---|---|---|---|---|
| Project | `*.putia` (also `.putiacnc`, `.json`; files.rs:9-10) | `app=="putia-cnc"` (lib.rs:81). `v` is opaque, unchecked (model.rs:20). No `format` field. | `job.air` → per-op (lib.rs:84). `job.post`/`numbered` without a machine → machine with no post (lib.rs:85). Old machine copy (`post` none/`""`/`"mach"`) kept, export refused (post/machine.rs:63). Positional tabs `tabPts[].l` dropped + note (shapes/ops.rs:76; machines/mod.rs:61). `op` scalar or array, alias `ops` (model.rs:825). Embedded `gcode` ignored (files.rs:694). Missing `type` → outside (model.rs:612). | not putia-cnc: "This is not a PutiaCNC project file." · bad JSON or missing required field: "Not a valid project file: {e}" · unknown op type: "Operation {n} has an unknown type \"{kind}\"." · export of an old machine: "machine \"X\": its post \"mach\" is not a post of this PutiaCNC (…). It was made with a version of PutiaCNC older than 0.8.0: choose the machine again…" | ignored, dropped on save | GUI: `persist::write_atomic` (files.rs:610). CLI never saves projects. Recovery: `write_atomic_checked` (recovery.rs:114) |
| Recovery snapshot | `<config>/recovery/*.putia-recovery` | `format=="putia-recovery-v1"` exact (recovery.rs:32) | none | "Unknown recovery format" | ignored | write_atomic_checked |
| Machine folder | `machine.json` (+ `post.toml`, `post.rhai`) | none on `machine.json`. `index.json` `v` written 2, read any (store.rs:52, 335) | the old `machines.json` list is **not read**, with a note (store.rs:213-219). Old keys (`numbered`, `arcs`) ignored. | invalid post: "{label}/machine.json: machine \"X\": it names no post …older than 0.8.0…" (store.rs:160-162). Bad JSON: "not a machine ({e})" (store.rs:158-159). The folder is left out and noted (store.rs:259). | ignored | `persist::write_if_changed` (store.rs:117-121) |
| Post manifest | `post.toml` | `[post] format_version = 1` exact (manifest.rs:12, 220-225) | none | missing or other version, named with the line | **deny_unknown_fields** (manifest.rs:58-131) | via the machine folder |
| `.putiamachine` | zip | contents as a machine folder | none | path traversal, size limits, invalid post (store.rs:509-569) | ignored | write_atomic (GUI) |
| Tool library store | `tool-libraries.json` | `app=="putia-cnc-toollibs"`; `v` written 1, not checked (toollib.rs:193) | `sys:""` → inferred (toollib.rs:72) | "Not a PutiaCNC tool library store." (the GUI then **replaces it with seeds**, T02) | ignored | write_if_changed (toolmgr.rs:38) |
| Tool library export | `putia-cnc-tools` | `app` | — | "This is not a PutiaCNC tool library file." | ignored | write_atomic (toolmgr.rs:109) |
| Settings + presets | `settings.json` | none | every field optional (prefs.rs:17-19) | parse error → **defaults, then overwritten** (S02) | ignored | write_atomic (prefs.rs:108) |
| Workspaces | `workspaces.json` | none | `view`/`right_tab` dropped (workspace.rs:128) | damaged → empty | ignored | write_atomic (workspace.rs:62) |
| Setup backup | `.putiabackup` zip | manifest `app`, `v<=1` (backup.rs:69-73) | `v < 1` accepted | newer: "This setup backup is from a newer version of PutiaCNC." · path/size/index errors (backup.rs:117-260) | settings: any object | journalled staged restore (backup.rs:390-440) |

The atomic writer is `src/persist.rs:83-157`: a temp file in the same folder, `sync_all`, rename, and on Unix a parent-directory fsync. It
keeps symlinks and permissions. On Windows it retries the rename three times. It is enforced by `tests/persist_lint.rs`.

---

## 3. Target persistence pipeline mapped onto today's code

| target stage | today | gap / leak |
|---|---|---|
| **Decode** | `serde_json::from_str::<ProjectFile>` (lib.rs:77). The domain structs are the wire structs (model.rs). | No separate DTO. Information the old shapes need is lost at decode, so three extra raw parses recover it: `first_unknown_type` (opkind.rs:196), `job_names_a_dialect` (lib.rs:95), `old_tab_note` (machines/mod.rs:61, called by the caller). |
| **Identify representation** | `app` check after decode (lib.rs:81). The old shapes are found by sniffing keys (P05, P07). `v` is ignored. | No version policy. A file with `"v":99` loads. |
| **Migrate (supported historical)** | air (lib.rs:84). Synthesize a post-less machine copy (lib.rs:85-87). Positional tabs are dropped by the generic repair (shapes/ops.rs:76), not by a migration. | The tab drop is hidden in VAL. Its warning is not returned and is lost after the first save (K1). |
| **Validate & normalize** | `ids::normalize` (lib.rs:88), `shapes::repair_refs` (lib.rs:89), repeated in `Document::new` (document.rs:64-65). The machine post is **not** validated at load; that happens lazily at export (`post::for_machine`) and in callers' notes. GUI only: `sync_tools`/`reassign_missing`, `sync_machine`/`adopt_from_project` (gui/src/app/session.rs:101-105, machmgr.rs:52-90). | GUI-only fix-ups change data after load (T05, M10, M04), so the CLI and GUI see different effective projects. |
| **Construct domain** | `ProjectFile` is returned as-is; `Document::new` wraps it. | — |
| **Save → current wire** | `save_project` = `serde_json::to_string` (lib.rs:106): compact, no normalization (it writes reserved ids if given). The GUI transforms first (files.rs:603-610: name, tool prune). | The save transform lives in the GUI and drops second tools (K2). |
| **Atomic persist** | `persist::write_atomic` (files.rs:610). | OK. |

### Ordering and invariants (verified from code)

1. **Decode must ignore unknown keys** (P03). If it does not, `job.post`/`numbered` and `tabPts[].l` refuse instead of being detected.
   Any `deny_unknown_fields` on project types breaks P05 and P07.
2. **Identify (`app`) before migrate.** Today identify comes after decode (fine, but the error message differs for non-projects).
3. **Air migration** must (a) run before anything reads ops (cache, Document, GUI), (b) clear `job.air` so the next save is per-op and
   idempotent, and (c) happen in the single loader that recovery also uses (recovery re-runs `load_project`: recovery.rs:33).
4. **Dialect detection needs the raw `job` object.** The `Job` struct (model.rs:373-379) has no `post`/`numbered`. In the target, a wire
   `JobDto` with optional legacy fields (decoded, then discarded) replaces the second parse. It must run only when `data.machine` is absent,
   and must never set `post` to a value.
5. **Positional tabs:** detect from the raw `tabPts[]` entries that have `l` and no `s` **before** decode drops `l`. The drop must come
   before `repair_refs` sees them (or equivalently `s=0` → dropped), and the note must go into a load report.
6. **`ids::normalize` before `repair_refs`.** `repair_refs` builds `HashMap<id, &LoopData>` (shapes/ops.rs:70-71); duplicate ids would
   collapse and keep the wrong shape's tabs. Normalize keeps the first occurrence of an id (ids.rs:59), so a tab anchored to a duplicate
   resolves to the first shape.
7. **Inside `repair_refs`:** prune op refs on shapes (62-64) **before** tab pruning, which checks `uses_operation` (79). Then
   `parts::repair_refs`, then `arrays::prune`.
8. **The machine post is never resolved at load.** The fail-closed check stays at export (post/machine.rs) and in the notes. A migration
   must never fill `post`.
9. Normalize is **idempotent** (ids.rs:50) and load→save→load gives the same data (tests/ids.rs:216 for examples; arch_persistence
   for all fixtures). Save does not normalize, so the loader must stay the only normalizer.

---

## 4. Archived and experimental code

| item | where | in the production graph? | evidence |
|---|---|---|---|
| Strategy skeleton crate `strategy-skeleton` | docs/devlog/archived-toolpath-architecture/skeleton/ (Cargo.toml + src/*.rs) | **No** | Root Cargo.toml:9-10 `members = ["gui"]` only. The skeleton Cargo.toml has its own empty `[workspace]` (excluded). It depends on `putiacnc-core` (path); nothing depends on it. Grep for `skeleton`/`archived` in Cargo.toml, `*.rs`, `.github`, `scripts` finds no reference (the `skeleton` hits in bitmap.rs and vcarve are algorithm words). No `#[path]` attribute in src or gui/src. |
| Archived plugin architecture | docs/devlog/archived-plugin-architecture/ (README, spec, runner, prompts) | No (docs only) | README banner: "Historical proposal… not authorization to add legacy readers". |
| Other `archive`/`experimental`/`legacy` dirs | none (find, excluding target/.git) | — | Only `tests/fixtures/old-project` (intentional fixtures) and `tests/golden`. |
| Dead code candidates | `Machines.v`, `one()` and the serde derives on `Machines` (machines/mod.rs:34-46, 308); the `alias="ops"` (model.rs:825) | Compiled, unused at runtime | Grep finds no (de)serialization of `Machines` and no `"ops":` shape key in fixtures or tests. Confirm with the compiler/coverage before removing. |
| Module list | src/lib.rs:6-128 | All `pub mod` are production; none is experimental | — |

---

## 5. Fixtures and required tests

### 5a. Existing project fixtures and their loaders (grep)

| fixture | shape notes | loaded by |
|---|---|---|
| tests/data/outside_holes.project.json | v2, browser export, `exported`, `data.v` | air.rs, tabs.rs, lead.rs, feeds.rs … (11 tests), gui files.rs |
| two_ops_toolchange.project.json | v2 | shared_geometry.rs, cache.rs, pause.rs … + many gui tests |
| old_tab_anchors.project.json | v2, `tabPts[{l,u,v}]` | tests/ids.rs:259, gui files.rs:765 |
| hardware_m0_aircut.project.json | v1, **per-op** `air:true` (job.air false) | hardware_m0.rs, split.rs, post_exports.rs |
| hardware_pen_test.project.json | v1, per-op air | draw.rs, cache.rs |
| parts.project.json | v1, Parts and Part tabs | parts.rs, golden.rs |
| rack_two_tools / tx35_two_tools | `builtin:mach` / `local` + post_package | tool_rack.rs, tx35.rs, golden.rs, cache.rs |
| tabs, imperial_center, vbit_profile, vcarve_circle, pocket_island, outside_ramp | golden snapshots | golden.rs:18 (by name) |
| flute_column, relief-ledges, slow_inlay.json, holder_clamp.json | — | flute.rs, relief_rapids.rs, hostile.rs; holder_clamp: no direct reference found |
| tests/fixtures/old-project/rack_two_tools-v0.7.6, slow_inlay-v0.7.0 | before 0.8.0: `job.post`, machine `post:"mach"`/`""`, `numbered` | machines/mod.rs:461, cli.rs:254, gui machmgr.rs |
| examples/projects/oval-sign.project.json | v1 | sample.rs:100, tests/ids.rs:216, cache.rs |
| tests/fixtures/tx35-phase4a/{machine.json, post.toml} | machine package | tx35-related tests |

**No fixture has `job.air:true`.** It is only synthesized in tests/air.rs:21. **No fixture has a missing `type`, the `"ops"` key, or a
`job.post` without a machine copy** (the last only inline in machines/mod.rs:520).

### 5b. Gaps: tests to add (characterization; must pass on current main without code changes)

Already covered by `tests/arch_persistence.rs`: round trip and byte-idempotent save for every checked-in
project, unknown keys dropped, `op` wire forms, dangling repair, air on load, job dialect → machine without post, save does not normalize,
old fixtures unconverted. **Still missing:**

| # | fixture / input | assertion |
|---|---|---|
| G1 | **New fixture** `tests/fixtures/old-project/air_cut_job.project.json` (outside_holes with `job.air:true`; do not edit tests/data) | (a) `load_project` → all `ops[].p.air`, `job.air==false`. (b) `generate` G-code == G-code of the same project with per-op air set by hand (pins C01 `sz_init`; **if it differs, record it, do not fix**). (c) save→load keeps per-op air. (d) CLI `putia-gcode` exit 0, max Z ≥ safe+10 on cutting moves. (e) a GUI test: open → `doc.data().ops` all air, not dirty, or dirty as observed. |
| G2 | old_tab_anchors.project.json | After load: `ops[0].p.tabs==true && tab_pts==Some([])`, and `generate` cuts **no tab lifts** (no moves at `-(depth-tabH)` on the profile). Then save→reload: `old_tab_note(saved)==None` (pins K1: the warning is lost after a save). |
| G3 | an inline op with `"type"` missing | P12 is decided (refused) and pinned by `arch_persistence::an_operation_without_a_type_refuses_the_file_and_names_it`; a fixture is no longer needed. |
| G4 | an inline loop with `"ops":[1,2]` (alias) | Loads like `"op":[1,2]` and saves as `"op"` (pins the alias before any removal decision). |
| G5 | outside_holes with `"v":99` and `"v":0` | Both load (pins "no version policy", P11). |
| G6 | a project whose op uses `tool2` (inlay or V-carve flat) or `rest`: GUI test via `App::save` to a temp path | Saved JSON `data.tools` lacks the second tool (**pins K2 as a characterization**; flip it when it is fixed with approval). CLI on the saved file: notes contain "not in the tool list". |
| G7 | rack_two_tools-v0.7.6 through **recovery** (`Snapshot` with that project embedded) | Restore keeps `post:"mach"`; `old_machine_note` is Some after `Action::Recover`. |
| G8 | tx35_two_tools.project.json | load→save→load: `machine.post_package.hash == package_hash(files)` and is unchanged; CLI output bytes are identical before and after the round trip (snapshot portability). |
| G9 | `settings.json` with one preset whose `params.type` is `"spiral"` | Characterize S02: `prefs::load()` returns the default (all settings lost). GUI crate, temp config dir. |
| G10 | `tool-libraries.json` with a missing `cur` | Characterize T02: `load_tool_libs()` gives the seed library; after `save_tool_libs` the file is overwritten. |
| G11 | a `.putiabackup` whose `machines/index.json` has `v:1` | Refused (backup.rs:254), while `Store::load` accepts the same index (M06). |
| G12 | every tests/data project: `load_project(text)` vs `Document::new(load_project(text))` | Equal data (P19: the double normalize is a no-op on loaded data). |
| G13 | outside_holes with an op `"type": 5` (non-string) | Error text is `Operation 1 has an unknown type "5".` (opkind.rs:208). |

---

## 6. Implementation-ready slices (R2.4 / extensible phase 8)

| slice | goal | files | steps | tests | gate | must NOT do |
|---|---|---|---|---|---|---|
| **8.0 Inventory + characterization** | Pin behaviour before moving anything | `docs/legacy.md` (coordinator), tests G1-G13 (+ land arch_persistence.rs) | Add fixture G1 under tests/fixtures/old-project with a README row. Write the tests. Record surprising results as `// characterization:` comments. | G1-G13 | all pass on unchanged main; no golden diff | change production code; edit tests/data or tx35 |
| **8.1 Load report (diagnostics into the loader)** | One place produces the old-shape notes | src/lib.rs, new `src/persistence/{mod,compat}.rs` (or `project_format`), callers gui/src/app/files.rs:16, putia-gcode.rs:64 | Add `pub fn load_project_with_report(json) -> Result<(ProjectFile, Vec<Note>), String>`. Keep `load_project` as `.map(|r| r.0)`. Move `old_tab_note` detection into compat (keep `machines::old_tab_note` as a re-export or delegate). `old_machine_note` stays a data query (it is valid on saved data). | the existing ids.rs:259 and files.rs:765 unchanged; new: report contains the tab note | identical CLI stderr and GUI banner text | add a second public loader that skips migrations; change note wording |
| **8.2 Compat module** | Isolate HIST rules with markers | src/lib.rs:83-104 → `persistence/compat.rs` | Move air (P04) and dialect detection (P05) verbatim. Replace the second raw parse with a raw `serde_json::Value` probe (or a wire `JobDto` with optional `post`/`numbered`), done once. Tag each rule `// compat(L-xx): see docs/legacy.md`. | G1, machines/mod.rs:518, cli.rs:254, air.rs | goldens byte-identical; the same errors | convert old machines; set any `post`; add a `legacy` feature |
| **8.3 Current-format validate stage** | One normalizer | `persistence/mod.rs`, src/document.rs:63-65 | `validate_and_normalize(&mut ProjectData)` = `ids::normalize` + `repair_refs` in that order. `Document::new` calls it, or asserts that it was already applied (debug). Decide P12 (missing `type`) and P11 (version policy) with the maintainer, and record the decisions in legacy.md. | G3, G5, G12, tests/ids.rs | no behaviour change unless a decision is approved | reorder normalize and repair; silently refuse files that load today |
| **8.4 Remove the `job.air` leak** | CAM never sees the historical flag | toolpath/** (owner: R4/PR #98; coordinate), summary.rs:264, setupsheet.rs:187 | After 8.2 guarantees `job.air==false` post-load, delete the reads (C01), or keep `Job.air` only in the wire DTO. Needs the G1(b) result first: if the G-code differs, decide which is correct. | G1, golden, cache tests | goldens identical | touch toolpath without the R4 owner; change saved bytes (`"air":false` is always written: Job.air has no skip, model.rs:376) |
| **8.5 Save adapter in core** | The save transform belongs to core | gui/src/app/files.rs:603-610 → `persistence::to_wire(&ProjectFile, path_stem)` | Move the name-from-stem and tool pruning to core. **Fix K2 (also keep `tool2`/`rest`) only in a separately approved PR**, because it changes saved bytes. | G6 (flipped after approval), files.rs tests | save bytes identical before the fix | change the format; prune more |
| **8.6 Config-file fail-open safety** | Stop silent overwrites | gui/src/prefs.rs:101, gui/src/toolmgr.rs:24, src/toollib.rs | On a parse error, keep the file aside (`settings.json.unreadable-<ts>`) and warn, instead of defaulting and overwriting; or decode presets one entry at a time. Requires approval (spec §8: no bulk rewrite of user files). | G9, G10 | no change to valid files | auto-convert; delete user files |
| **8.7 Dead code + markers lint** | Clean up | machines/mod.rs:34-46, model.rs:825, `tests/legacy_markers.rs` | Remove the `Machines` serde derive and `v` if the compiler agrees. Decide the `ops` alias (G4). Add a test that every `compat(L-xx)` marker matches a row in docs/legacy.md and the reverse. | new lint test | clippy + tests | remove the `op` scalar form (current) |

### `docs/legacy.md` proposed rows (the coordinator writes the file)

Columns: id · family · version/shape · source · rationale (required-current / safety-guard / historical / dead) · behaviour · test ·
decision.

| id | family | shape | source | rationale | behaviour | test | decision |
|---|---|---|---|---|---|---|---|
| L-01 | project | `job.air:true` | lib.rs:84 | safety guard (historical) | moved to every op, cleared | air.rs:20 (+G1) | keep forever |
| L-02 | project | `job.post`/`numbered` without `machine` | lib.rs:85-104 | safety guard | machine copy without a post → export refused | machines/mod.rs:518 | keep |
| L-03 | project / machine | `machine.post` none/`""`/dialect | post/machine.rs:49-69; machines/mod.rs:52 | safety guard | kept, note, export refused | mod.rs:461, cli.rs:254 | keep |
| L-04 | project | `tabPts[].l` without `s` | model.rs:796; shapes/ops.rs:76; machines/mod.rs:61 | historical (dropped) | dropped + note; **after Phase 0 (M9)** the manual list is cleared, so the op cuts evenly spaced tabs | ids.rs:259, files.rs:765, arch_persistence | keep; decide whether to persist the warning (K1) |
| L-05 | machine list | `<config>/machines.json` | store.rs:22, 213 | historical (not read) | note, file untouched | store.rs:690 | keep |
| L-06 | project | `op` scalar vs array | model.rs:855-869 | **required current** | both written | shared_geometry.rs:38 | keep (not legacy) |
| L-07 | project | `op` alias `ops` | model.rs:825 | historical/dead? | read as `op` | none (G4) | review |
| L-08 | project | missing op `type` | model.rs:612 | required-current default (affects machining) | → Outside | none (G3) | decide |
| L-09 | project | `v` | model.rs:20 | required current (opaque) | ignored, round-tripped | none (G5) | write the version policy |
| L-10 | project | unknown keys (`gcode`, `exported`, `data.v`) | lib.rs:71 | required-current policy | ignored, dropped | files.rs:686 | keep |
| L-11 | project | `TextSpec.kerning` missing | model.rs:285-287 | historical meaning in a default | false | none | keep |
| L-12 | project | ids 0/dup/reserved | ids.rs:51 | required-current normalization | renumbered | tests/ids.rs | keep (not legacy) |
| L-13 | project | dangling refs | shapes/ops.rs:59 | required-current normalization | pruned | parts tests | keep (not legacy) |
| L-14 | project file name | `.putiacnc`, `.json` | files.rs:9, 628 | required current | open; Save As → `.putia` | files.rs:637, 652 | keep |
| L-15 | workspace | `view`, `right_tab` | workspace.rs:128 | historical (dropped) | ignored | workspace.rs:124 | keep |
| L-16 | settings | `setup_done` missing, `selection_anchor` 6 | prefs.rs:43; selection.rs:183 | optional default | — | prefs.rs:142 | not legacy (list as an exclusion) |
| L-17 | tool lib | `sys:""` | toollib.rs:72 | historical fill | inferred | toollib tests | keep |
| L-18 | backup | manifest `v>1` | backup.rs:72 | required-current version policy | refused | backup tests | keep (model) |
| L-19 | machine index | `v` | store.rs:52/335; backup.rs:254 | required current, inconsistent | 2 written / any read / 2 required in a backup | G11 | unify |
| L-20 | machines | `Machines.v` | machines/mod.rs:34-46 | dead | — | — | remove |
| L-21 | CAM | `job.air` reads | toolpath/mod.rs:372 … | leak | see C01 | G1 | remove after 8.2 |
| L-22 | post | `format_version` | post/manifest.rs:12 | required current (strict) | exact | post tests | keep |

---

## Key findings / surprises

- **K1 (safety): positional-tab projects lose their tabs and, after one save, their warning.** `tabPts[{l,u,v}]` → `s=0` → dropped →
  `tab_pts=Some([])` → `assign_manual` sets no tab interval on any job (toolpath/dressup/tabs.rs:115), and automatic tabs are not used.
  The part is cut free. The only safeguard is the note, which is computed from raw `l` keys (machines/mod.rs:93). After a save, `l` is
  gone, so reopening shows no warning while `tabs:true` still cuts none. The test pins `Some([])` (tests/ids.rs:270-274) but not the
  G-code and not the save→reopen case.
- **K2 (bug, affects machining and portability): GUI Save drops second tools.** gui/src/app/files.rs:608-609 keeps only `o.p.tool`.
  Inlay/V-carve flat (`tool2`) and pocket rest/relief detail (`rest`) cutters leave the file. On another computer or in the CLI:
  "the flat end mill is not in the tool list: the V-bit clears the floor" (vcarve.rs:302) and "rest machining skipped" (pocket.rs:67).
  On the same machine the GUI hides it because `sync_tools` takes tools from the library. No test covers it.
- **K3: the `job.air` migration is not end-to-end clean.** CAM, the cache key, the summary and the setup sheet still read `job.air` in 11
  production sites. PR #98 makes it part of `OpEnv`. `sz_init` gets +10 only from `job.air`, so the migrated and unmigrated G-code may
  differ in the initial safe Z (inference, test G1b).
- **K4: no project version policy.** `v` is never read (it passes through as 1 or 2). Old shapes are found by sniffing keys with three
  extra raw parses. Only the setup backup refuses newer files.
- **K5: fail-open overwrites of user config.** A `settings.json` that fails to parse (including through `OpParams` inside presets) or an
  unreadable `tool-libraries.json` is replaced by defaults and then written over automatically (prefs.rs:101-117; toolmgr.rs:24 + main.rs:379).
- **K6: CLI and GUI see different effective projects.** The GUI re-points ops with missing tools (reassign_missing), replaces project tools
  with library tools, writes `inches`/`safe` defaults back into the machine library, and normalizes tools. The CLI uses the raw project.
- **K7: `Document::new` repeats load's normalization** (document.rs:64-65). That is harmless, but there is no single owner.
- **K8: a missing op `type` silently becomes Profile outside** (model.rs:612). An unknown type is refused, a missing one is not.
- Version markers disagree: `index.json` (`v:2` written, any read, 2 required in a backup), `Machines.v=1` (dead), `ToolLibs.v` (not
  checked except in a backup).

## Spec-vs-code contradictions

| spec / doc | code |
|---|---|
| AGENTS.md "No legacy readers… Do not add a reader that turns an old value into a current one" | lib.rs:84 (air) and lib.rs:85-87 (synthesizes a machine copy) are readers of old values. They are sanctioned only by extensible spec §8 ("approved behavior") and ARCHITECTURE.md:23. |
| ARCHITECTURE.md:23 "The one conversion left is the project-wide air-cut switch" | Also: the job dialect → machine copy without a post (lib.rs:85), and positional tabs dropped (shapes/ops.rs:76). |
| AGENTS.md "No parity with the old browser app" | model.rs:1-3 "mirror the JSON that the browser app exports"; machines/mod.rs:183 and toollib.rs:68 "same rules as the browser app"; toollib.rs:261 "browser app's format". |
| Extensible spec §8 "never silently reinterpret a machining-affecting field" | missing `type` → Outside (P12, refused since the Phase 0 follow-up); machine `safe` ≤0 → 5 silently (mod.rs:211-216); GUI reassigns missing tools (T05). |
| Extensible spec §8 "Moving them must not … discard a warning" | Today the tab warning disappears after the first save (K1): the discarding already happens, not because of a move. |
| R2.4 "Move format compatibility rules to this boundary, not planners/renderers" | `job.air` lives in planners and renderers (C01), and PR #98 adds it to `OpEnv`. |
| Extensible spec §8 "Keep persisted version/keys unchanged" + R2.4 "Document schema/version policy" | There is no schema/version policy to keep: `v` is opaque (P11). Any policy is a new decision. |
| docs/testing.md:257 calls `op` "the file's legacy `op` value"; ARCHITECTURE.md:41 says "legacy JSON `op` number" | The current save still writes the scalar form (model.rs:866). It is required current format, not legacy. |
