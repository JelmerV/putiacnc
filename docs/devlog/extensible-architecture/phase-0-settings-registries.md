# Extensible phase 0 / R2.3 / R3.3 — Settings, registries and dependency inventory

Part of the combined R2.0 / R3.0 / extensible-architecture phase 0 preparation, at `main` `4230f55` (2026-12-10). The coordinating log, decisions and roadmap are in [`phase-0-baseline.md`](phase-0-baseline.md). A static source audit (path:line at `4230f55`; "#98" = the open PR integrating #87). The module graph is reproducible with `python3 -I scripts/modgraph.py . [edges.json]` (method in the script header and section 4 below).


`tests/arch_settings.rs` pins kind-change, preset and inheritance behaviour; it agrees with what I found below.

---

## 1. Settings

### 1.1 Settings matrix (`OpParams`, `src/model.rs:615-720`, 52 fields)

Common facts. They apply to every row, so the table leaves them out:
- **Cache key on main.** The whole `OpParams` is hashed except `preset`. `tab_pts` is hashed separately, as `(u,v)` per shape (`src/toolpath/cache.rs:86-98`). So every inactive field is in the key.
  #98 (`input.rs:270-273`) also clears `layers` but still hashes the full flat `params` (inactive fields included).
- **Profile Type-box switch.** The box offers only Outside, Inside and On line (`opkind.rs:110-127`), and only `p.kind = k` is written (`gui/src/panels/project/cards/mod.rs:239-241`). **Every field is kept.**
- **Preset.** `reusable()` (`src/op_presets.rs:15`) drops `tab_pts`, `piece`, `surf`, `pause`, `preset` and `layers`. Every other field is captured, compared and applied.
  `tool`, `tool2` and `rest` are copied by value; a conflicting id gets `<id>-preset-n` (`op_presets.rs:66-80`).
  Kinds that support presets: Out, In, On, Pocket, Drill, VCarve, Draw (`op_presets.rs:12`).
- **New operation (`shapes::add_operation`, `src/shapes/ops.rs:330-447`).** It **clones the last operation's params** and clears only `pause`, `preset` and `layers`, then does the per-kind fix-ups shown in the "add-op" column. Inlay is different: it starts fresh from `default_op_params` (`ops.rs:489-505`).

Legend. **Strat**: strategy readers; `cut` = the shared preamble `prepare_cut` (`src/toolpath/strategy/mod.rs:164-262`), used by profile, pocket, vcarve, drill and inlay. **UI**: `C` = `gui/src/panels/project/cards/mod.rs`, `A` = `cards/advanced.rs`, `R` = `cards/picture_relief.rs`, `F` = `gui/src/panels/flutecard.rs`, `M` = `gui/src/multiopui.rs`.

| field | wire key | type | kinds (`opkind::shows`, `opkind.rs:384-414`) | conditional on | default when unset (table / strategy) | unit | preset | add-op | Strat | UI |
|---|---|---|---|---|---|---|---|---|---|---|
| kind | type | `OpKind` (string) | all | - | Outside (serde default) | - | yes | set from the button; a profile request keeps the last profile side | `find` (all), profile, inlay | C (Type box) |
| dir | dir | String climb/conv | all; greyed for Drill/Relief/Photo/Draw/Flute (`why_off` :444) | - | "climb" | - | yes | inherit | cut :243 (`rev`), inlay, vcarve | C, M (cut kinds only) |
| depth | depth | f64 (required) | all | Relief with `!d_man`: follows the model height | 3.0 (`default_op_params`) | mm; range Photo 0.05–50, Draw 0–20, else 0.01–1000 (`range` :507) | yes | Draw→0; from a pen→3.0; Photo→1.5 | cut :201, draw, flute, photo, pocket, relief (`relief_depth`) | C, R, F, M (literal 0.01–1000) |
| ramp | ramp | bool (default true) | Out/In/On/Pocket/Inlay/Plug | greyed when a lead is set (Out/In) | true | - | yes | inherit | cut :242, inlay | C, M |
| tool | tool | String id | all (Relief only with `!f_off`) | `tool_fits` (`opkind.rs:144`) | first library tool | id | yes, by value | per-kind pick: pen / ball / V-bit / narrowest cone | via `OpTools.main` (`toolpath/mod.rs:423`) | C, R |
| tabs | tabs | bool | the three profiles | - | false | - | yes | cleared for Draw/Relief/Flute/Photo | cut :237 | C, M (Out/In only) |
| air | air | bool | all | - | false (`job.air` folded in at load, `lib.rs:84`) | - | yes | Draw→false | cut :202, draw, flute, photo, relief | A, M (all but Draw) |
| surf | surf | bool | **no Setting** (set by the Surface tool, `surface.rs:51`) | - | false | - | **no** | **inherited** (never cleared) | none; `checks.rs:355` | none |
| rest | rest | `Option<String>` | Pocket (corners cutter); Relief with `!f_off` (detail cutter) | main tool flat (pocket) or ball (relief) (`tools_allow` :421) | None | id | yes | cleared for Flute/Photo | pocket (`OpTools.second`), relief (`OpTools.detail`) | C, R |
| pass_depth | passD | `Option<f64>` | all but Draw/Photo; Relief only with `!r_off` | Inlay/Plug/Relief: per tool2 | None → `tool.pd`; table 1.0 | mm | yes | Draw/Photo→None; Relief→2.0 | cut :222, flute, inlay, pocket, relief, vcarve | C, R, M |
| lead | leadR | `Option<f64>` | Out/In | - | None; switched on → `default_lead(dia)` = max(dia, 1), or 3 with no tool | mm, 0.2–100 | yes | cleared for Draw/Relief/Flute/Photo | cut :249 (ignored for On) | A |
| cslow | cornerSlow | `Option<f64>` | Out/In/Pocket | - | None; switched on → 60 | %; UI 10–95, strategy accepts 0<p<100 | yes | inherit | cut :250 | A |
| corners | corners | `Option<String>` dogbone/tbone | Out/In/Pocket | - | None = round | - | yes | inherit | cut :254 | C |
| tab_n / tab_w / tab_h | tabN / tabW / tabH | `Option<f64>` | profiles with tabs on | evenly spaced tabs when `tab_pts` is None | `Some(4)`, `Some(5)`, `Some(2)` in `default_op_params`; strategy falls back to the same literals (:236, :248) | count / mm / mm | yes | inherit | cut | C |
| tab_pts | tabPts | `Option<Vec<TabPt>>` | profiles with tabs on | `Some` = manual placement | None | (u,v) 0..1 plus shape id | **no** | **inherited**: the next fix-up empties it, but manual mode stays on | profile :144 | `canvas/tabs.rs`, C |
| flat | flat | `Option<f64>` | VCarve | > 1e-6 turns on `flat_mill()` (`model.rs:594`) | None; `on_change(Tool2)` writes depth/2 (`opkind.rs:629`) | mm | yes | cleared for Flute/Photo | cut :224 (**reads it for every kind**), vcarve | C |
| flat_pass | flatPass | `Option<f64>` | VCarve | needs `flat_mill` and a flat clearing tool with pd (`clearing_tool` :437) | None → passD → tool.pd, held to tool.pd (`model.rs:597`) | mm | yes | Photo→None | vcarve via `vcarve_clear_pass` | C |
| flat_stock | flatStock | `Option<f64>` | VCarve | same as flat_pass | None = 0; `on_change` turns ≤0 into None | mm | yes | Photo→None | `vcarve_wall_stock` | A |
| flat_cusp | flatCusp | `Option<f64>` | VCarve | flat > 0 and a sharp cone (`tools_allow` :425 calls `toolpath::ToolGeo`) | None = 0.12 / 0.065 | mm | yes | Photo→None | `vcarve_floor_cusp` | A |
| tool2 | tool2 | `Option<String>` | Inlay/Plug (flat), VCarve ("Clear with"), Relief with `!r_off` (rough) | VCarve: used only when flat > 0 | None | id | yes | Draw/Flute/Photo→None; Relief→flat closest to 6 mm | `OpTools.second` for every non-pocket kind (`model.rs:592`), vcarve | C, R |
| fit | fit | `Option<f64>` | Plug | - | None → 0.05 (`inlay.rs:97`); `add_inlay` sets 0.05 | mm, 0–2 | yes (Plug not preset-supported) | Inlay path | inlay | C |
| piece | piece | `Option<PlugPiece>` | Plug (PieceStock row only when set) | - | None | mm | **no** | inherited | `pieces.rs:14` (only for Plug) | C |
| d_man | dMan | bool | Relief (no row of its own; set by a Depth edit, `on_change` :634) | - | false | - | yes | Photo→false | relief :16 | R; **M writes true for every kind** (`multiopui.rs:77`) |
| r_off / f_off | rOff / fOff | bool | Relief (Rough / Finish rows) | - | false | - | yes | Photo→false | relief | R |
| r_leave | rLeave | `Option<f64>` | Relief with `!r_off` | - | None → 0.3, held to 0–5 (`relief.rs:104`) | mm | yes | inherit | relief | R |
| r_so | rSo | `Option<f64>` | Relief with `!r_off` | - | None → rough tool's `so`; table 40 | % | yes | inherit | relief | R |
| f_so | fSo | `Option<f64>` | Relief with `!f_off`; Photo | - | Relief: tool `so` (table 10); Photo: 100, held to 20–400; `on_change` turns 100 into None | % | yes | Photo→None | photo, relief | R |
| helix | helix | bool | Out/In/Pocket | greyed when a lead is set (not Pocket) | false | - | yes | Flute→false | cut :244 | A, M |
| helix_d / helix_a | helixD / helixA | `Option<f64>` | when helix is on | - | 100 / 3, held to 20–400 / 0.5–45 | % / deg | yes | inherit | cut :245 | A |
| adaptive / adaptive_so | adaptive / adaptiveSo | bool / `Option<f64>` | Pocket (Clearing row) | - | false / 12, held to 2–40 | % | yes | inherit | cut :239-240 | A |
| troch / troch_so | troch / trochSo | bool / `Option<f64>` | Pocket, not adaptive | - | false / 20, held to 3–60 | % | yes | inherit | cut :251-252 | A |
| w_leave | wLeave | `Option<f64>` | Out/In/Pocket | main tool flat or ball | None; switched on → 0.2 | mm, 0–2 | yes | inherit | profile :56 (kind-gated) **and :126 (not gated)** | C |
| f_pass | fPass | `Option<f64>` | walls and w_leave set | - | None = auto; 0 = whole depth | mm | yes | inherit | cut :235, profile, pocket | C |
| f_dir | fDir | `Option<String>` x/y/xy | Relief with `!f_off`; Photo | - | "x" | - | yes | Photo→None | photo, relief | R |
| d_so | dSo | `Option<f64>` | Relief with `!f_off` and rest set | - | detail tool's `so` | % | yes | inherit | relief | R |
| pause | pause | `Option<String>` | all | - | None | - | **no** | cleared | emitter (`oppath`), not a strategy | A |
| custom | custom | `Option<CustomFeeds>` | all but Draw; Relief only with `!f_off` | - | None | rpm, mm/min, % | yes | Draw→None | cut :196, flute, photo, relief | A, R |
| custom2 | custom2 | `Option<CustomFeeds>` | shown only for Relief with `!r_off`; written by `on_change(Custom)` when `two_tools` (Inlay/Plug/VCarve with a flat mill) | - | None | same as custom | yes | Draw/Photo→None | inlay, relief, vcarve | A, R |
| lift | lift | `Option<f64>` | Draw | - | None → 2, never above the safe height (`draw.rs:57`) | mm | yes | cleared when leaving a pen | draw | C |
| hatch | hatch | `Option<Hatch>` | Draw (HatchLines row when set) | - | None | deg / mm | yes | **inherited by non-Draw kinds** | draw | C |
| join | join | `Option<f64>` | Draw | - | None = 0 (off); switched on → 0.5 | mm | yes | inherited | draw | C |
| repeat | repeat | `Option<u32>` | Draw | - | None → 1, held to 1–20; `on_change` turns ≤1 into None | count | yes | inherited | draw | C |
| dwell | dwell | `Option<f64>` | Draw | - | None = 0; ≤0 → None; strategy caps at 30 | s | yes | inherited | draw | C |
| preset | preset | `Option<String>` | all (row only when Some) | - | None | - | link only | cleared | none | C (presetui) |
| layers | layers | `Vec<i64>` | all but Relief/Photo | - | [] | ids | **no** | cleared | `expand::for_cutting` | C |
| flute | flute | `Option<Flute>` (short keys) | Flute | - | None → `Flute::default` (written by add-op) | mixed | yes (Flute not preset-supported) | kept; doc says so (`model.rs:717-719`) | flute | F |

One false positive in the scan: `join` also appears in `post/check`. That is an unrelated `.join`.

### 1.2 Inactive values are kept today (exact code)

- **Profile side switch.** `if let Some(k) = OpKind::parse(&kind_s) { p.kind = k; }` (`cards/mod.rs:239-241`). Nothing else changes. Non-profile kinds cannot be switched at all: `choices()` returns only the kind itself (`opkind.rs:110-127`).
- **Changing kind** in practice means making a new operation. `add_operation` clones the last op (`ops.rs:336-338`). So pocket, V-carve and pen fields **carry over into unrelated kinds** unless a per-kind block clears them.
  Inherited this way, and never cleared: `surf`, `tab_pts`, `piece`, `hatch`, `join`, `repeat`, `dwell`, `adaptive*`, `troch*` and others.
- **Clearing combo.** Choosing Rings sets `adaptive = troch = false` and keeps `adaptive_so` / `troch_so` (`advanced.rs:304`).
- **Options switched off** write None (lead, cslow, w_leave, join). No hidden copy is kept.
- **Save/load** round-trips every inactive field (`skip_serializing_if` only skips None or false).
- **Inactive values that still change output today:**
  - `w_leave` on an On-line profile widens the start-point snap reach (`profile.rs:126`, not gated; the finishing pass at :56 is gated).
  - `flat` is read by `prepare_cut` for every kind (`strategy/mod.rs:224`); a profile with a ball/V tool gets `depth.min(flat)`. That is inference from the line, not run.
  - `repeat` and `dwell` are read only by `draw.rs`; `tests/arch_settings.rs` pins that none of the probed foreign settings (repeat and dwell included) changes an outside profile's G-code with a flat end mill.

### 1.3 How presets are applied

- **`apply(d, sel)`** (`op_presets.rs:84`): a **new** operation. Its name is the preset's name; its params are the preset's minus the project-owned fields; it is linked to the selected shapes, and `d.act` is set to it.
- **`reapply(d, id)`** (:91): replaces `p` whole, but puts back `tab_pts`, `piece`, `surf`, `pause` and `layers`. It keeps the op name and **resets the kind to the preset's**.
- **Tools.** Tools are matched by value (`same_cutter`, everything except the id). If the preset names a cutter it does not carry, it refuses: None / false.
- **`status`** compares *all* reusable fields, inactive ones included. Cutters are compared by value.
- **Label mismatch.** `presetui.rs:20` says "Presets are available for outline operations", but `supported` also allows VCarve and Draw.

### 1.4 User-authored vs resolved values (write-backs found)

| site | writes |
|---|---|
| `gui/src/panels/project/operations.rs:587-591` | **While drawing an expanded card**, writes `toolpath::relief_depth()` into `p.depth` for a Relief with `!d_man`. A frame-driven document edit of a resolved value. Collapsed cards are not updated, so the stored depth depends on what is open in the UI. The cache key changes; the output does not. |
| `opkind::on_change(Tool2)` `opkind.rs:629` | `flat = depth/2` (a derived value, intended) |
| card toggles: `advanced.rs:330,349`, `cards/mod.rs:398,480` | switching an option on writes `Some(default)`. Lead writes `default_lead(tool dia)`, a value that depends on the tool, frozen at that moment. |
| editing a number field | always writes `Some(v)`, even when it equals the default. Only Repeat, Dwell, FlatStock, FlatCusp and the Photo stepover go back to None (`on_change` :637-649). |
| `multiopui.rs:77` | depth edit sets `d_man = true` on **every** selected op, pockets included. It is persisted (`dMan:true`) and changes the cache key. The rule duplicates `on_change`. |
| `add_operation` | inherits values the user typed into the previous operation |

Defaults live in three places that must agree: `opkind::default` (`opkind.rs:539`), the strategy literals (`strategy/mod.rs:236-252`, `relief.rs:104`, `draw.rs:57,124`, `photo.rs:59`, `inlay.rs:97`), and `default_op_params` (`ops.rs:235`).
`default()` mixes "value when unset" and "value when switched on": `Join` 0.5 is the switched-on value, while the strategy treats None as 0.

### 1.5 Which field holds which tool role

| field | role | resolver |
|---|---|---|
| `tool` | main (finishing tool for Relief) | `OpTools.main` |
| `rest` | Pocket: corners / rest cutter; Relief: detail ball | `second_tool()` when Pocket (`model.rs:592`); `detail_tool()` when Relief (:611) |
| `tool2` | Inlay/Plug: flat end mill; VCarve: clearing mill (only with flat > 0, `flat_mill()` :594); Relief: roughing mill | `second_tool()` for every non-pocket kind |

- Validation is split. The UI hides Rest when the main tool is not flat (`tools_allow`). The strategy separately refuses with a note: "rest machining needs flat end mills" (`pocket.rs:70`). A hidden rest tool still produces that note.
- For a VCarve with no flat depth, `tool2` is still resolved as `second` and hashed in the cache key (`cache.rs:102`).
- Nothing clears a role when the main tool changes.

### 1.6 Who validates, clamps and reports

| layer | does |
|---|---|
| load (`lib.rs:76-90`) | refuses an unknown `type` (`opkind::first_unknown_type`); folds in air cut; `repair_refs`. **No range or finite check on op params.** |
| opkind | ranges, defaults, visibility, greyed reasons, `on_change` normalization. Used only by the GUI. |
| GUI widgets | hold the typed value to `opkind::range` (card); `multiopui` uses its own literals. |
| strategies | refuse non-positive values (`strategy/mod.rs:204` "check tool, depth and feed values"); hold to ranges again with their own literals; emit notes (`Note`/`NoteCode`). |
| `checks.rs` | after generation, on the output moves (`run` :171); `drawing` (:367) for Design. |
| GUI `toolpaths.rs:191` | merges warning-level generator notes into the findings list, de-duplicating DepthExceedsStock against TooDeep/Spoilboard (presentation policy). |

### 1.7 UI and CLI form reuse

- None today. The CLI (`src/bin/putia-gcode.rs:37-40`) has no settings arguments.
- Four separate settings vocabularies exist:
  1. `opkind::Setting` (rows)
  2. `multiop::Field` (`multiop.rs:24`; its own `applies()`, which **disagrees with `shows`**: Tabs leaves out On line, Ramp leaves out Inlay/Plug, Depth leaves out VCarve/Flute/Draw/Relief/Photo, Direction leaves out VCarve/Inlay/Plug)
  3. `changes::SETTINGS` (`changes.rs:170`: wire key, label and value kind; 15 keys missing, e.g. `flatCusp`, `fPass`, `rSo`, `adaptiveSo`, `layers`, `flute`, which become "other settings")
  4. the strategy literals
- The card is written by hand per Setting; `rec()` lets `tests/opkind_cards.rs` check the drawn rows against `tests/data/op_card_rows.json`.

---

## 2. One plan for R2.3 and extensible Phase 7

The two specs conflict:
- R2.3 (`rust-domain-model/spec.md:23-40`): a *resolved internal view*; keep the flat persisted format; no second editable collection.
- Extensible §5.2 (`extensible-architecture/spec.md:185-191`): *replace* the flat payload with a tagged payload behind a serde adapter, and keep a typed draft if a kind switch restores values.

Resolution: **the flat `OpParams` stays the single persisted and editable store.** It already *is* the "preserved inactive-field draft" that §5.2 asks for. Typed payloads come in as **validated resolved views** consumed by strategies, the cache key, `multiop` and `changes`. Changing the stored representation becomes a separate maintainer decision gate (7e), taken on evidence.

| slice | deliverable | gate |
|---|---|---|
| **7a. Inventory and metadata** | (1) Commit the §1.1 matrix as a test-backed table: `Setting::fields() -> &[WireKey]`, `Setting::spec() -> FieldSpec` (§2.3). (2) Every one of the 52 `OpParams` keys maps to exactly one Setting, or is marked `project_owned` (`surf`, `tab_pts`, `piece`, `pause`, `preset`, `layers`) or `derived` (`d_man`). (3) Derive `changes::SETTINGS` labels/`Val` and `multiop::Field::applies` from the table; record the current mismatches as characterization tests first. (4) Characterize the inactive-value behaviours of §1.2. | schema test: every serde key is covered; `op_card_rows.json` unchanged; goldens byte-identical |
| **7b. Pilot: Draw** (then Drill) | `ResolvedOp { id, common: CommonSettings, kind: KindSettings }`, built by `resolve(&OpParams, &OpTools, &OpEnv) -> Result<ResolvedOp, Vec<Diag>>` in core (a new `src/opsettings.rs`, or next to `opkind`). `KindSettings::Draw(DrawSettings { lift, hatch: Option<HatchSettings>, join, repeat, dwell })` holds **effective** values; the user-authored `Option`s stay in `OpParams`. `draw.rs` reads only `ResolvedOp`. Then Drill: `KindSettings::Drill(DrillSettings { peck })` plus `CommonCutSettings`, so `prepare_cut` takes the common struct. | Draw/Drill goldens byte-identical; a source check that `draw.rs`/`drill.rs` read no `o.p.`; preset/new-op/round-trip tests; resolve-once proven |
| **7c. Port the other kinds** | Profile+Pocket (shared `WallSettings`: corners, w_leave, f_pass, helix, cslow; tabs only for profiles; clearing only for Pocket). Then VCarve (coordinate with #95 follow-ups), Inlay/Plug, Relief/Photo, Flute. The tool-role resolver moves here (`ToolRoles { main, second: Role, detail }`) and replaces `second_tool`/`detail_tool`/`flat_mill` plus the cache-key tool tuple. **Cache key** = hash of `ResolvedOp`, which lands on #87's `OpInput` (replace `params: OpParams` at `input.rs:229`). Inactive fields then stop invalidating; that is a perf-only change, no output change. | per family PR: full goldens; cached = uncached; ID-invariant manual-tab key kept (`cache.rs:419`) |
| **7d. Form reuse** | Shared renderer for `FieldKind` controls in `gui/src/panels/project/cards/`; `multiopui` uses the same specs and `opkind::range` (drop the literal 0.01–1000, route `d_man` through `on_change`). The setters `set(Setting, value) -> Result<Change, FieldError>` live in core and also feed the CLI/R6 when that comes. Post property forms adapt to the same controls (the post validator stays authoritative). | card rows fixture unchanged; screenshots; multi-edit tests |
| **7e. Decision gate** (maintainer) | Keep the flat store forever, or switch to `{common, payload: tagged, retained}`. Write-backs to remove before or at 7e: the relief-depth write in `operations.rs:587`, `d_man` on non-reliefs, and inheritance through `add_operation` (is cross-kind inheritance intended?). | written decision; no silent loss of inactive values |

### 2.1 Pilot kind (from the matrix)

- **Draw.** It owns 5 exclusive fields: `lift`, `hatch`, `join`, `repeat`, `dwell`. No other kind reads them.
  - It does **not** use `prepare_cut`: it is a separate code path (`draw.rs:46-125`), so the blast radius is small.
  - It has a single tool (a pen). Its depth range depends on the kind (0–20, zero allowed), which tests kind-specific constraints on a common field.
  - It has `on_change` normalizations (Repeat, Dwell) and is preset-supported, so the preset path gets exercised.
  - It has the cross-kind inheritance bug class: `hatch`, `join`, `repeat` and `dwell` are inherited by non-Draw ops.
- **Drill** has **zero** exclusive fields (Shapes, Layers, Dir greyed, Tool, Depth, Peck = passD, Air, Pause, Custom). Its payload would be empty. It is good *second*, to force `CommonCutSettings` through `prepare_cut`, but proves nothing about per-kind payloads.
- **Profile** (the R2.3 example) touches the most shared fields and the ungated `w_leave` read. It is a poor first pilot.

### 2.2 Shape of the typed payload on the flat wire format

```rust
// src/opsettings.rs (core). Wire = OpParams unchanged; this is a view.
pub struct ResolvedOp { pub id: OperationId, pub kind: OpKind, pub common: CommonSettings, pub kind_settings: KindSettings, pub tools: ToolRoles }
pub struct CommonSettings { pub depth: f64, pub air: bool, pub dir: CutDir, pub custom: Option<CustomFeeds> /* main */, }
pub enum KindSettings { Profile(ProfileSettings), Pocket(PocketSettings), VCarve(VCarveSettings), Drill(DrillSettings),
    Inlay(InlaySettings), Plug(PlugSettings), Relief(ReliefSettings), Photo(PhotoSettings), Draw(DrawSettings), Flute(FluteSettings) }
impl KindSettings { pub fn kind(&self) -> OpKind } // the kind comes from the payload (§5.2)
pub fn resolve(p: &OpParams, tools: &OpTools, env: &OpEnv) -> Result<ResolvedOp, Vec<Diag>>;
```

- Profile has 3 sides on one payload, matching the `STRATEGIES` grouping (`strategy/mod.rs:120-130`).
- No serde on `ResolvedOp` other than `Serialize`, for the cache key.
- The per-kind constructors read only the fields the Setting table says the kind shows. That makes "the strategy reads only active fields" enforceable by construction.
- To keep goldens identical, the ungated reads (`profile.rs:126` `w_leave`, `strategy/mod.rs:224` `flat`) need an explicit characterization decision: either keep them as `ProfileSettings::start_reach_leave` with a comment, or get an authorised golden change.

### 2.3 FieldSpec vs Setting: one vocabulary

- **`Setting` is the `FieldKey` for operations.** It should not be a parallel key set.
- `FieldSpec` (§5.1) = `Setting::spec()`, returning `{ key: Setting, wire: &'static [&'static str], label (from opkind::label or a fixed key), help (opkind::tip), kind: FieldKind (from changes::Val + unit), group (opkind::group) }`.
  - `range`, `default`, `shows`, `why_off` and `on_change` stay as the functions they are today; FieldSpec does not copy them.
- Three cases need explicit modelling:
  - **row → several fields**: Clearing → `adaptive` + `troch`; Custom → struct; TabLayout → `tab_n`/`w`/`h`/`pts`.
  - **one field → several rows by kind**: `rest` is Rest or the detail tool; `tool2` has 3 labels (`opkind::label` :579).
  - **fields with no row**: `surf`, `d_man`, `preset`.
- For non-operation extensions (Offset in Phase 3), FieldSpec keys come from the tool's own static `&[FieldSpec]`. The same `FieldKind` and renderer are used, so there is one settings vocabulary with two key namespaces (operation Settings, tool fields).
- Phase 3 must therefore land `FieldKind` and the renderer *first*, with Offset as the pilot. 7d reuses them.

---

## 3. Registries

### 3.1 Inventory of existing registries

| catalogue | where | shape | notes |
|---|---|---|---|
| ACTIONS | `gui/src/app/actions.rs:170` (`ActionId` :13, `Action` :89) | static slice: id, label, keys, step, group, palette, `why: fn(&App)`, `run: fn(&mut App, &Context)` | the only source for menus, palette, shortcuts and the header. Takes `&mut App` as a service locator (A6). |
| STRATEGIES | `src/toolpath/strategy/mod.rs:120`; `find` :133 | `&[&dyn Strategy]` (prepare/plan/kinds/settings) | `settings()` defaults to `opkind::settings` (:112); no strategy overrides it; test at `toolpath/mod.rs:775` |
| OpKind::ALL / Setting::ROWS | `src/opkind.rs:48`, `:339` | closed enums | `Card` picks the card body (:170) |
| Post builtins | `src/post/builtin.rs:9-12` (`Dialect::ALL`), `builtin()` :39; `post::machine::for_machine` `machine.rs:117` | enum plus packages | the WELL_KNOWN props table is at `post/mod.rs:103` |
| Tool windows | `gui/src/app/mod.rs:142` (`ToolWin`, 11 variants); state in `gui/src/app/tool_windows.rs:41-67` (one field per tool); `is_open` :97, `close_selection` :71 | hand-written fields | **the dispatch is a hard-coded call list** at `gui/src/main.rs:306-372` (offset, align, cleanup, combine, array, nest, editpoints, corners, fingers, surface, reliefgen, boxgen, text, trace, imagechoice, model3d, picrelief) |
| Canvas tools | `gui/src/app/mod.rs:27` (`Mode`: 10 variants); the ACTIONS `Tool*` entries call `choose_tool` | enum match in `canvas/*` | tab editing is a separate `tab_edit` state |
| Importers | `gui/src/app/files.rs`: `is_drawing` :348, `is_model` :321, `is_bitmap` :262, `import_file` :356 (svg/dxf, chosen by the `.dxf` suffix), dialog filters :203/:247/:257 | strings repeated in 4+ places | dispatch exists 3 times: `main.rs:217-221` (drop: drawing / model / bitmap / open), `app/mod.rs:208-211` (startup: **no bitmap branch**), `scenes.rs:415` |
| Checks | `src/checks.rs`: `run` (CAM, on `Output.moves`) :171, `drawing` (Design) :367, `shapes_outside_stock` :351 and `stock_exceeds_machine` :361 (called from `toolpath/mod.rs:384-389`); `Kind` :51 | functions plus one enum | GUI merge at `app/toolpaths.rs:191` |
| Overlays | `gui/src/app/canvas_state.rs:11` (`Overlays` bools); painted inline in `gui/src/canvas/render.rs::paint` (:86; the function is about 1300 lines): machine area :153, clamps/clamp_hits :272-279, badges :442, ghost :625, toolpath :906/1042, cut cues :1043, start points :1078, loose ends :1222, simplify dots :1234, axes :1375, rulers :1387 | inline `if` blocks | **per-frame work**: `loose_ends` over all loops every frame (:1223); simplify clones *all* loops every frame (:1241) |
| Generators | finger refit `gui/src/fingers.rs:82-111`, called **every frame** from `main.rs:216`; core geometry in `joints::refit`. Box: `gui/src/boxgen.rs:17-67` (core `joints::box_panels`/`layout`). Text: `gui/src/text.rs:182-205` (loops), `place` :290 (core `text::text_loops`, `along_shape`, `linetext`). Relief from shapes: `gui/src/reliefgen.rs:23` (core `reliefshapes::from_shapes`). Surface: `gui/src/surface.rs:23` (core `surface::add_surfacing`) | ad hoc | metadata: `LoopData.fj: FingerSpec` (`model.rs:803`), `ShapeGroup.text: TextSpec` |
| Previews | `gui/src/preview.rs:33`: runs the real `&mut App` apply on `doc.take_scratch()`, keyed by hashed params + selection + selected pts | GUI | the way A6 is broken today |
| Background jobs | `gui/src/jobs.rs:29` `Job<T>` (thread + mpsc + `WakeOnDrop`); users: `app/generate.rs` (gen :62, checks :178), `files.rs` (dialogs ×2), `session.rs`, `recovery.rs` ×2, `text.rs` (fonts), `trace.rs`, `update.rs` ×2, `view3d.rs:86` | - | see §3.3 |

### 3.2 Proposed registries: one owner each (reconciles extensible §5.3 and Phases 3-6 with R3.3)

Owner rule: **the extensible phases own each registry**. R3.3 adds only the integration contract: the action catalogue stays the only metadata source, and the core API sits under it. There is no second registry anywhere. ACTIONS consumes descriptors: one descriptor gives one `ActionId`.

| registry | seam today | what it replaces | minimal contract | first pilot | depends on |
|---|---|---|---|---|---|
| Shape tool (core) + ToolHost (GUI) | `App::*_selection` methods (`app/edit.rs:270,312`, `corners.rs:20`, `fingers.rs:41`, `nest.rs:30`, `array.rs:128`) + `ToolWindows` fields + the `main.rs:306-372` list + `preview.rs` | per-tool `App` methods that build edits inside `self.edit` closures; the hard-coded dialog list; `&mut App` previews | `id`, `available(&ToolCtx) -> Result<(), Why>`, `fields() -> &[FieldSpec]`, `plan(&ToolCtx, &Params) -> Result<ToolPlan{edits, new_sel, notes, preview_loops}, Why>`; `ToolCtx` = read-only `&ProjectData` + selection + stock | **Offset** (`app/edit.rs:270-309`: pure, already isolated, 61-line dialog) | journal Phase 1-2 for `ToolPlan → typed edit`; until then a plan can apply through `Document::edit`. FieldSpec (§2.3). |
| Canvas tool (GUI) | `Mode` enum plus matches in `canvas/interact.rs`, `draw.rs`, `palette.rs`; ACTIONS `Tool*` | `Mode` match arms | `on_event(&CanvasCtx, Event) -> CanvasOut{overlay, plan?, cursor}` | Measure (read-only, no edit) | journal gestures (Phase 1c) for editing tools |
| Importer (core) | `files.rs:348-367` + filters + 3 dispatch sites; core parsers `svg::import`, `dxf::import`, `bitmap`, `relief` | extension strings repeated, plus the missing startup bitmap branch | `id`, `extensions`, `probe(bytes)`, `parse(bytes) -> Result<Artifact{Drawing \| Bitmap \| Model}, Diag>`. Placement (`place_import` :369-419: centre on stock, layer mapping) moves to a core `plan_import(&ProjectData, Drawing) -> ToolPlan` | SVG/DXF | none for parse; journal for commit |
| Import pass (core) | `place_import` open-contour note (`files.rs:378-382`) | inline note plus overlay toggle | `inspect(&Artifact, &ProjectData) -> Vec<Finding/Offer{tool_id, params}>` | open contours → offer Clean up | importer registry, tool registry |
| Check (core) | `checks::run`, `checks::drawing`, `toolpath/mod.rs:384-389`, GUI merge `toolpaths.rs:191` | function calls and the GUI de-duplication | `stage: Drawing \| Cam`, `run(&CheckInput) -> Vec<Finding>`; `CheckInput::Cam` = (data, Output) | `drawing` checks | none. Must not take in `verify` (§6.2). |
| Overlay (GUI) | inline blocks in `render.rs::paint` | `Overlays` bools plus inline code | `id`, `stage`, `visible(&ViewCtx)`, `order`, `paint(&ViewCtx, &Painter)`, with an `edit_ver`-keyed cache for any computation | loose ends (fixes the per-frame `loose_ends`) | none |
| Generator (core) | `fingers.rs:82` frame hook; text regeneration in `text.rs:303-318` (id correspondence when the letter count is the same); box `boxgen.rs` (one-shot) | the frame callback `main.rs:216` | §6.1 `DynGenerator`: `dependencies`, `regenerate(ctx, group, params) -> RegenPlan` | fingers ← stock thickness | journal Phase 2 (atomic originating edit), coordinator |
| Strategy, posts | existing | - | unchanged | - | - |

### 3.3 Background job contracts (verified)

- **`Job<T>`** (`jobs.rs:29-83`) carries no revision. "Stale" is handled by the caller.
- **Generation** (`generate.rs:56-75`):
  - It cancels the previous job's `Cancel` and drops its `Job`. Dropping the `Receiver` throws away the old result.
  - It snapshots with `Arc::new(self.doc.data().clone())`: a **full project clone per generation**.
  - `poll_generation` (:78) applies whatever arrives. There is no revision compare; correctness depends on replace-on-start. The start revision `doc.edit_ver()` exists (:34) but is not stamped on the result.
- **Checks job** (:178-185) stamps `out_ver` and compares on poll (:194). That is the only versioned job.
- **view3d `Prep`** keys on `PrepKey` (`view3d.rs:86`).
- Contract to adopt (R3.2 / A5): `JobResult<T> { revision: DocumentRevision, value: T }`; drop the result if `revision != doc.edit_ver()`. Tool previews would use the same for an expensive `plan`.

### 3.4 Independent verifier boundary (`putia-verify`)

Imports, verified (`scripts/modgraph.py . edges.json` and reading the files):

| module | local deps (production) | what pulls in more |
|---|---|---|
| `verify.rs` | `i18n` (:18) | none; already neutral. `ReadBack` is *defined* here, and the posts build it (`post/mod.rs:70`, `post/manifest.rs:411`). |
| `crosscheck.rs` | `i18n`, `verify`, `program::{Event, Xyz}` (:25), `arcs::ON_CIRCLE` (:49) | `program.rs:15` → `model::Units` → `model` → `post` (`model.rs:393-414`) → `toolpath`. **Transitively reaches post and toolpath.** |
| `replay.rs` | `model::{ProjectData, Stock}` (:16), `moves`, `motion` (:250) | `data.dwell_p_seconds()` (:149) → `model.rs:409` → `post::for_machine`/`Caps`. `replay` calls into the post engine at run time. |
| `moves.rs` | none | - |
| `motion.rs` | `model::Machine`, `moves` | `model` |

- `tests/independence.rs:11-13` checks **direct** paths only (READERS = verify, replay, crosscheck, moves; FORBIDDEN = toolpath, post). It passes, even though crosscheck and replay reach post through `model`.
- What extraction needs:
  - **`putia-types`**: `Units`, `Xyz`, `Event` (from `program.rs`), `ON_CIRCLE`, a `Move` record, `Rates`/`Motion`.
  - A neutral `ReplayContext { stock: (w,h,t), rapid, tsc, rates, motion: Option<Motion>, dwell_p_seconds, op_labels: Vec<(String, Option<String>, Option<String>)> }`, built by the caller from `ProjectData`. This replaces `replay(lines, &ProjectData)` (`replay.rs:140`).
  - `i18n` must come along or be injected; it is a leaf (no deps).
  - Callers to adapt: `toolpath/mod.rs:589-595`, `rest.rs:148`, `gcodelink.rs:119`, GUI (1 file uses `replay`, 1 uses `verify`).

---

## 4. Dependency inventory (verified)

**Method.** `scripts/modgraph.py`:
- Each file under `src/` (minus `src/bin`) belongs to its top-level module.
- Comments and literals are stripped; `#[cfg(test)] mod {}` blocks are removed by brace matching for the production graph.
- An edge comes from `crate::X` tokens, including `use crate::{..}` groups, and `super::X` in files directly under `src/`.
- Intra-module edges are dropped. SCCs by Tarjan.

**Results.** 70 modules. Production: 261 edges. With tests: 337 edges.
- **One giant SCC, 31 modules (production):** arrays backdrop changes checks crosscheck document expand flute history ids machines model motion objects opkind parts photo pieces post program relief selection shapes sim stale summary text toollib toolnum toolpath why. With tests it grows to 41.
- **Mutual (2-cycle) edges, production, 19:**

| pair | A→B | B→A |
|---|---|---|
| model ↔ post | `src/model.rs:393` (`post_caps`), ×13 | `src/post/check.rs:5`, ×12 |
| model ↔ opkind | `model.rs:4` | `opkind.rs:17` |
| opkind ↔ toolpath | `opkind.rs:426` (`ToolGeo` in `tools_allow`) | `toolpath/cache.rs:6`, ×15 |
| opkind ↔ shapes | `opkind.rs:658` (`default_op_params` in `settings()`) | `shapes/ops.rs:5` |
| opkind ↔ pieces | `opkind.rs:666` | `pieces.rs:9` |
| post ↔ toolpath | `post/describe.rs:7` | `toolpath/mod.rs:6`, ×18 |
| checks ↔ toolpath | `checks.rs:11` | `toolpath/mod.rs:384` |
| machines ↔ post | `machines/manager.rs:8`, ×37 | `post/check.rs:30` |
| flute ↔ model / flute ↔ toolpath | `flute.rs:446` / `:459` | `model.rs:719` / `strategy/flute.rs:2` |
| model ↔ text | `model.rs:288` | `text.rs:4` |
| stale ↔ toolpath | `stale.rs:33` | `toolpath/cache.rs:97` |
| arrays ↔ expand, arrays ↔ shapes, expand ↔ parts, expand ↔ shapes, parts ↔ shapes, parts ↔ why, objects ↔ selection | see the script output | |

- **Fan-in** (distinct importing modules, production): model 47, i18n 34, shapes 24, opkind 17, toolpath 11, expand 10, post 9, ids 7, toollib 7, machines 7, clip 7, program 7.
- **Fan-out:** toolpath 22, setupsheet 12, sample 11, shapes 11.
- **Imports of `model`:** 47 of 70 modules. 42 files in 31 modules name `ProjectData`.
- **Leaves** (no local deps): i18n, arcs, clip, moves, number, sha256, fingerprint, nest, ... (see EDGES in the script output). `verify` depends only on i18n.
- **GUI → core** (production tokens / files): i18n 159/88, model 134/61, opkind 61/18, parts 40/15, shapes 37/32, checks 37/8, ids 35/19, why 27/7, toolpath 23/9, machines 23/12, post 22/8, toollib 20/11, ... (full list in `modgraph.out`). Root re-exports are also used: `Units`, `ProjectData`, `load_project`, `save_project`, `Output`.
- **cargo metadata** (`--no-deps`): 2 workspace packages.
  - `putiacnc-core 0.8.0` (`Cargo.toml`): lib `putiacnc_core`, bins `putia-gcode` and `putia-i18n`, 20 examples, 80+ test targets.
  - `putiacnc-gui 0.8.0` (`gui/Cargo.toml`): bin `putiacnc` plus a build script.
  - The only local path dependency is gui → putiacnc-core.

Consequence for §7.2 layers: `model` cannot become `putia-model` while `model → post` (the `post_caps`, `dwell_p_seconds` and `numbered` methods at `model.rs:393-414`) and `model → flute/text/opkind/backdrop` exist. `opkind → toolpath` and `opkind → shapes/pieces` also need to be cut before settings metadata can sit below CAM.

---

## 5. Application seams: what each GUI tool calls into core

| tool | GUI | core call | GUI-side logic that decides geometry or G-code |
|---|---|---|---|
| Offset | `app/edit.rs:270` | `shapes::offset_loop`, `tabs_drop`, `ids::normalize` | the replace / add / remove plan (moderate) |
| Combine | `app/edit.rs:312` | `shapes::combine` | small |
| Align | `gui/src/align.rs:30-75` | `parts::selection_bbox`, `translate_selection` | **all the align and distribute math is in the GUI** (finding) |
| Array | `gui/src/array.rs:128` | `arrays::create_for`, `flatten`, `remove` | grid / circular / path logic partly in the GUI |
| Nest | `gui/src/nest.rs:30-100` | `nest::nest`, `nest_shapes`, `parts::*` | **finding**: part outline / hole / island classification by containment parity, and the "through hole" rule (Inside op with depth ≥ stock t) (:45-70) |
| Corners | `gui/src/corners.rs:20` | `shapes::round_corners`, `set_corner_radius` | detaching text groups (:39-50) |
| Fingers | `gui/src/fingers.rs:41,82` | `joints::make_fingers`, `refit` | **finding**: refit orchestration plus `FingerSpec.id` allocation in the GUI; refit runs from the frame loop (`main.rs:216`) |
| Box | `gui/src/boxgen.rs:17-67` | `joints::box_panels`, `layout`, `reliefs`, `shapes::add_operation` | **finding**: placement origin and gap (12 mm or 4×dia, :20-25), and **operation depth `b.t + 0.2` (:59): a G-code decision in the GUI** |
| Text | `gui/src/text.rs:182-205,290-349` | `text::text_loops`, `along_shape`, `linetext::line_text_loops` | **finding**: shadow offset geometry (:192-196); regeneration id-correspondence rule (:303-318) |
| Relief from shapes | `gui/src/reliefgen.rs:23` | `reliefshapes::from_shapes` | none (good example) |
| Surface | `gui/src/surface.rs:23` | `surface::add_surfacing`, `defaults`, `suggest_tool` | none (good example) |
| Import | `gui/src/app/files.rs:356-419` | `svg::import`, `dxf::import`, `cleanup::open_count` | **finding**: placement (centre on stock, else origin) and layer mapping in the GUI |
| Op card | `cards/*` | `opkind::*` | none since phase 5, apart from §1.4: relief depth write-back (`operations.rs:587`), `multiopui` literals and `d_man` |
| Preview | `gui/src/preview.rs:33` | - | runs the real apply with `&mut App` on scratch data (A6) |

---

## Key findings and surprises

1. **Inactive values travel between kinds through `add_operation`, not through the Type box.** Every new operation clones the last one (`ops.rs:336`). `surf`, `tab_pts` (manual mode), `piece`, `hatch`, `join`, `repeat`, `dwell` and the pocket clearing options leak into unrelated kinds. The Type box only switches between profile sides and keeps everything.
2. **Inactive values change output today:**
   - `w_leave` widens the start-point reach for On-line profiles (`profile.rs:126`).
   - `prepare_cut` reads `flat` for every kind (`strategy/mod.rs:224`).
   - `repeat`/`dwell` do not (read only by `draw.rs`; pinned by `tests/arch_settings.rs`).
   Typed payloads must reproduce these or get an authorised golden change.
3. **Every inactive field is in the cache key** (main and #87/#98 alike). Hashing `ResolvedOp` fixes that with no output change.
4. **The GUI writes resolved values into the document:** relief depth while a card is drawn (`operations.rs:587-591`), and `dMan:true` onto pockets from multi-edit (`multiopui.rs:77`).
5. **Four settings vocabularies disagree:** `opkind::Setting`, `multiop::Field`, `changes::SETTINGS`, and the strategy literals. Strategy clamps duplicate `opkind::range` by hand. `cslow` is held to 10–95 in the UI but accepted at 0–100 by the strategy.
6. **GUI-side geometry and G-code decisions break AGENTS.md "core logic in src/":**
   - box op depth `t+0.2` and layout (`boxgen.rs:20-59`)
   - nest hole classification (`nest.rs:45-70`)
   - align math (`align.rs:30-75`)
   - import placement (`files.rs:369-419`)
   - finger refit orchestration in the frame loop (`fingers.rs:82`, `main.rs:216`)
   - text shadow and id correspondence (`text.rs:192,303`)
7. **Per-frame overlay work:** loose ends and the simplify preview clone all loops every frame (`render.rs:1223,1241`).
8. **The generation job carries no revision.** It relies on replace-on-start, plus a full project clone per run (`generate.rs:66`). Only the checks job is versioned.
9. **The verifier is not independent transitively.** crosscheck → program → model → post → toolpath, and replay → `model.dwell_p_seconds` → post engine. `tests/independence.rs` checks direct paths only. `verify.rs` itself is clean (i18n only).
10. **One 31-module SCC** contains `model`, `opkind`, `post` and `toolpath`. `opkind → toolpath` (`ToolGeo`, `opkind.rs:426`) and `model → post` (`model.rs:393-414`) are the edges that block any crate split below CAM.
11. **Importer dispatch is duplicated,** and the startup path ignores bitmaps (`app/mod.rs:208-211` vs `main.rs:217-221`).

## Where the specs disagree with the code

| spec says | code | evidence |
|---|---|---|
| Ext §5.2: "If a kind switch presently restores previous values, keep a typed draft" | a kind switch exists only between profile sides and keeps everything; "restores" never happens, because only the kind field is written | `cards/mod.rs:239`, `opkind.rs:110` |
| Ext §5.2 / Phase 7b: replace the flat payload | R2.3: keep the flat persisted format, add a resolved view | `rust-domain-model/spec.md:25`, `extensible-architecture/spec.md:187` |
| `opkind.rs:1-10`: "The GUI holds no rule of its own about which kind shows what" | `multiop::Field::applies` is a second, disagreeing rule set (in core, used by `multiopui`) | `multiop.rs:28-38` |
| `opkind.rs:6`: card in `gui/src/panels/project.rs` | the card now lives in `gui/src/panels/project/cards/` | file layout |
| `Strategy::settings()`: "a strategy and its card cannot disagree" | strategies read fields outside their kind's rows (`flat`, `w_leave`, `f_pass` through the shared preamble) | `strategy/mod.rs:224,235`, `profile.rs:126` |
| Ext §7.1 and `tests/independence.rs` header: readers share no code with toolpath/post | true for direct imports; false transitively (`model`) | §3.4 |
| Ext §5.3: "Registries are the source for action metadata" | ACTIONS is the source; there are no tool descriptors yet. `ToolWin` and ACTIONS are separate lists | `actions.rs:170`, `app/mod.rs:142` |
| A5: stale results cannot mutate | generation has no revision check (replace-on-start makes it work in practice) | `generate.rs:78-85` |
| `presetui.rs:20` "Presets are available for outline operations" | VCarve and Draw are supported too | `op_presets.rs:12` |
| `model.rs:719` flute "Kept when the kind changes, so switching back restores it" | a Flute op cannot switch kind (`choices()` returns only itself); the value is kept only by inheritance through `add_operation` | `opkind.rs:118-126` |
