# Three-step workflow and linked parts — Design Specification

1 Dec 2026 · draft for review (@Jelmer) · sprint folder `docs/devlog/three-step-workflow/`

<!-- Kept up to date as phases land: a phase that builds something differently says so in an "As built (phase n)" paragraph
     where it applies, and in its own phase file. -->

## Summary

This sprint reshapes PutiaCNC around a **three-step workflow** (`Design` → `Operations` → `Export`), similar in spirit to a 3D slicer,
while keeping the steps loosely coupled so users can move back and forth without losing work. It lands **after** the
[toolpath-pipeline](../toolpath-pipeline/spec.md) and [app-architecture](../app-architecture/spec.md) sprints, building directly on
per-operation caching with cancellation and the split `App` (`Document`, `Toolpaths`, `Libraries`, `ToolWindows`, `CanvasState`,
`Chrome`, `scenes.rs`).

Two ideas land together because they reinforce each other:

1. **Three-step UI/UX (`Design` / `Operations` / `Export`).** The segmented step switcher moves into the centre of the window header
   bar (`csd::header`), reclaiming the vertical height of the old `2D design | 2D + 3D | 3D preview` strip. Each step shows only the
   chrome it needs: **Design** hides the right panel and pauses toolpath generation so drawing is calm and wide; **Operations** opens
   both side panels with a pick-safe 2D canvas (plus an optional `2D + 3D` split toggle), Clamps, and live cached toolpaths;
   **Export** gives the full 3D simulation beside one right panel (`Export`, `G-code`, `Notes`).
2. **Linked Parts (`PartDef` + `PartInstance`) and Mirror-copy.** Designs can be turned into reusable Parts whose shapes carry their
   operation links, manual tabs and start points in local coordinates. Duplicating, arraying or mirror-copying a Part places linked
   instances whose operations follow automatically; double-clicking an instance edits the Part in place and updates every normal and
   mirrored sibling live; *Make unique* detaches one instance when it needs independent edits or operations. Plain shapes also gain
   **Mirror-copy** with symmetric tab and start-point mirroring.

**First end-to-end target:** draw a multi-operation part (outer profile + pocket + drill holes) in **Design**, turn it into a Part,
duplicate and mirror-copy it across the stock, configure its operations and clamps in **Operations** (checking with `2D + 3D` split),
inspect the simulation and export G-code in **Export** — then jump back to **Design**, double-click one instance to resize its pocket,
return to **Operations**/**Export**, and see every normal and mirrored instance's toolpath update together.

## Background

Today (v0.8.0, with `toolpath-pipeline` and `app-architecture` assumed finished before this sprint starts), every project opens into
one all-at-once workspace:

| Where | What it does today | Why it blocks the goal |
|---|---|---|
| `gui/src/main.rs` (`show_left`, `show_right`) | Shows both `LEFT_W` (394 px) and `RIGHT_W` (440 px) side panels at once in every view mode | 834 px of permanent chrome crowds both sketching and 3D inspection, and mixes setup, drawing, operations and G-code on one screen |
| `gui/src/view3d.rs` (`tab_strip`, `ViewTab`) | Dedicated top strip (`2D design | 2D + 3D | 3D preview`) below the header bar | Switches viewport geometry only, not workflow stage, and spends ~36 px of vertical height |
| `gui/src/csd.rs` (`header`) | Menus on the left, centred full project title, panel toggles + window buttons on the right | Header centre is passive text while the mode switcher sits on a second row |
| `gui/src/app/generate.rs` (`touch`, `start_generation`) | Regenerates toolpaths immediately after every drawing edit | While sketching or laying out shapes, background generation and stale markers churn even when the user is not looking at toolpaths |
| `gui/src/canvas/mod.rs` | Dragging a selected shape moves it in every 2D mode | When clicking outlines to attach operations, place tabs or drag start points, it is easy to accidentally nudge geometry |
| `src/shapes.rs` (`mirror_selection`), `gui/src/app/edit.rs` | `mirror_selection` flips shapes in place; `duplicate_selection` copies flat `LoopData` (preserving `ops` and tabs) | No Mirror-copy action; plain copies drift apart on later edits; mirrored shapes do not mirror `LoopData.start` |
| `src/model.rs` (`LoopData`, `ShapeGroup`, `TabPt`) | Flat `loops` with `ug` (user group) and `grp` (import/text group); `TabPt.l` indexes `loops` directly | No definition/instance model for linked Parts; editing one copy of a repeated or mirrored part cannot update its siblings |
| `src/workspace.rs` (`Workspace`) | Stores `view: "design" | "split" | "preview"` and `right_tab: "ops" | "gcode" | "notes"` | Tied to the old 3-view / single-right-panel model |

## Goals and non-goals

**Goals**

1. **Header step switcher.** `Design | Operations | Export` sits centred in `csd::header`, removing the `viewtabs` strip. Compact
   project name (`name •`) sits beside the menus on wide windows and drops gracefully on narrow windows. Switching steps via clicks
   or `Ctrl+1` / `Ctrl+2` / `Ctrl+3` never loses edits or selection.
2. **Stage-focused chrome.**
   - **Design:** left panel only (`Project`, `Machine`, `Stock`, `Imported & Text`, `Layers`, `Objects & Parts`, `Backdrop`), full 2D
     drawing tools, right panel hidden.
   - **Operations:** both side panels (`Left`: compact Machine/Stock summary chip with 1-click jump to Design, `Clamps`,
     `Objects & Parts`, `Layers`; `Right`: `Operations`, `Presets`, multi-op card) and an optional `2D + 3D` split toggle.
   - **Export:** full 3D simulation viewport + right panel only (`Export`, `G-code`, `Notes` tabs) and bottom playback bar.
3. **Quiet sketching.** Edits in **Design** mark toolpaths stale and cancel any in-flight generation, but do not start a new generation
   until the user enters **Operations** or **Export** (or invokes Export / Setup sheet directly).
4. **Pick-safe Operations canvas.** In **Operations**, normal clicking/dragging selects shapes or part features, pans, drags manual
   tabs, drags start points, or moves clamps without accidentally nudging geometry. Moving, mirroring or duplicating whole Parts /
   instances stays available via an explicit Arrange handle / context menu / keyboard; invoking any drawing or modify tool jumps to
   **Design** preserving selection.
5. **Mirror-copy for plain shapes.** Both in-place Mirror and Mirror-copy (left-to-right, top-to-bottom) preserve `ops`, copy and
   mirror manual tabs, and mirror `LoopData.start` symmetrically.
6. **Linked Parts (`PartDef` + `PartInstance`).** A selection (or imported SVG/DXF via a one-click *Convert to Part* button) becomes a
   named Part in local coordinates. Duplicating, mirror-copying, arraying or nesting a Part creates or transforms linked instances
   whose operations, tabs and start points follow automatically.
7. **In-place Part editing & cross-instance Operations.** Double-clicking an instance in **Design** enters in-place Part edit mode
   (other shapes dimmed, `"Editing part: <name> (N instances) · Done"` bar) where all geometry edits update every sibling live.
   Clicking a feature inside a Part in **Operations** selects and highlights that feature across all instances; attaching/detaching
   operations, placing tabs or dragging start points applies across all instances. *Make unique* and *Break into shapes* cleanly
   detach an instance.
8. **Core decides; strategies and posts stay untouched.** Stage rules (`src/workflow.rs`) and Part geometry/expansion (`src/parts.rs`)
   live in `putiacnc-core` with unit tests. `toolpath` strategies, dressups, posts, `verify`, `replay` and `crosscheck` read expanded
   shapes without part-specific branches.
9. **Zero change for existing projects.** Projects with empty `parts`/`instances` generate byte-for-byte identical G-code across the
   entire golden matrix (`tests/golden/` and `tests/data/`).
10. **Quality gates hold across all 3 steps.** `layout_tests` (all languages, mm/in), `disabled_lint`, `tips`, `audit`, `fuzz`,
    `docs_links` and `scripts/shot-sweep.py` pass for every step.

**Non-goals**

- Nested parts (a Part containing other Parts): Parts are flat collections of shapes and text groups.
- Parametric sketch constraints or dimensions.
- Per-instance operation override matrices (skipping one operation on one instance without *Make unique*).
- Hard-locking steps or wizard modals that block jumping from **Design** straight to **Export**.
- Legacy readers migrating old `workspaces.json` `view` strings (`AGENTS.md`: no legacy readers; missing/unknown fields simply take
  defaults).
- Removing `ug` (Edit → Group) or `grp` (imported drawings / text): plain groups stay lightweight; Parts are opt-in.
- Redesigning number fields across every operation card (issue #11 in `TODO.md` stays separate).

## Architecture

```
  Window header (csd::header)
  ┌───────────────────────────────────────────────────────────────────────────────────┐
  │ Menus · Project •          [ Design | Operations | Export ]          Panels · Win │
  └───────────────────────────────────────────────────────────────────────────────────┘

  Stage policy (putiacnc_core::workflow)
  ┌──────────────────────────┬──────────────────────────────┬─────────────────────────┐
  │ Step::Design             │ Step::Operations             │ Step::Export            │
  │ Left panel only          │ Left + Right panels          │ Right panel only        │
  │ Full 2D draw/edit canvas │ Pick-safe 2D (+ opt. 2D+3D)  │ Full 3D simulation      │
  │ Generation: PAUSED       │ Generation: LIVE (cached)    │ Generation: LIVE/GATE   │
  │ Edit Part in-place       │ Pick Part features globally  │ Summary/Checks/G-code   │
  └──────────────────────────┴──────────────────────────────┴─────────────────────────┘

  Data & toolpath expansion (putiacnc_core::parts)
  ProjectData { loops, parts: Vec<PartDef>, instances: Vec<PartInstance>, ops, ... }
        │
        ├──► parts::expand(&ProjectData)  (no-op pass-through when instances is empty)
        │      • top-level loops (ShapeRef::Top(i))
        │      • per PartInstance: mirror → rotate → translate local loops,
        │        fix closed-loop winding on odd mirror, mirror start points,
        │        project PartTabPt → synthetic TabPt per instance
        ▼
  ExpandedProject ──► toolpath::generate_cached (strategies, dressups, OpKey cache)
                  ──► stale::stale_ops (same expanded input key)
                  ──► Program ──► post ──► G-code ──► verify / crosscheck / replay
```

Rules that keep the boundaries clean:

- **Core owns every rule.** Which step allows which canvas drag, when a shortcut auto-switches to `Design`, whether generation should
  run, how a Part transforms points/winding/tabs/start points, what deleting an instance or Part takes from operations, and what
  changed in Undo history all live in `putiacnc-core`.
- **Strategies and posts never know about Parts.** `parts::expand` turns `ProjectData` into flat `LoopData`s and `TabPt`s before
  `OpInput` and `OpKey` are built. Moving or mirroring one `PartInstance` changes the expanded shapes only for the operations that
  reference that Part's local shapes, so the `toolpath-pipeline` cache skips every untouched operation.
- **No `verify` / `replay` / `crosscheck` sharing.** They still read only the final G-code text.
- **Built on `app-architecture`'s `App` split.** `Step` and `ops_split` live in `Chrome` (UI state), Part edit context (`editing_part:
  Option<PartEditCtx>`) lives in `CanvasState`, and `PartDef`/`PartInstance` mutations live on `Document` (calling `putiacnc_core::parts`).

## The three-step UI/UX

### Header bar (`gui/src/csd.rs`)

The header keeps the app's own client-side decorations on every platform (Linux, Windows and macOS alike; the native macOS title bar
once planned in `TODO.md` is dropped). Two references shape it:

- **OrcaSlicer:** the stages of the job are big, centred tabs in the top bar (*Prepare* / *Preview* there; `Design` / `Operations` /
  `Export` here), and the stage's main action sits at the right end of the same bar (*Slice plate* / *Print plate* there). Here the
  action button follows the step: nothing in **Design**, **Generate** (only while toolpaths are stale or deferred) in **Operations**,
  **Export G-code…** in **Export**.
- **Visual Studio Code:** a custom title bar with the menus at the left, a compact centre item, and small **layout toggles** at the
  right (primary side bar, secondary side bar, panel) before the window buttons. Here the panel toggles keep that form and only show
  the panels the active step has; the Command palette (`Ctrl+K`) gets a small search button beside the step tabs, the way VS Code's
  *Command Center* sits in its title bar.

```
Wide window (≥ ~960 px):
[ File Edit Draw Modify Generate View Help ]  My Sign •   ( Design | Operations | Export ) [⌕]   [Export G-code…] [◧][◨]  ─ □ ×

Medium window (~760–960 px):
[ File Edit Draw Modify Generate View Help ]              ( Design | Operations | Export ) [⌕]   [Export…] [◧][◨]  ─ □ ×

Narrow window (680–760 px, or long translations such as Italian):
Row 1: [ ☰ ]  ( Design | Operations | Export )                                             [◧][◨]  ─ □ ×
```

- **Step switcher:** segmented tab control with three items: `Design`, `Operations`, `Export`, centred on the window.
  - **Operations badge:** subtle dot when toolpaths are stale (edited in **Design** since last generation) or spinner while updating.
  - **Export badge:** warning count pill when `checks` has unresolved findings (amber/red, matching `checkui`).
  - **Shortcuts (decided):** `Ctrl+1` → Design, `Ctrl+2` → Operations, `Ctrl+3` → Export, listed in `shortcuts.rs`, the Command palette
    (`commands.rs`) and the `View` menu. On macOS `Ctrl` reads `Cmd`, as everywhere in the app.
- **Step action (OrcaSlicer):** one primary button at the right end, before the layout toggles: **Generate** in **Operations** (shown
  only while toolpaths are stale, with the spinner while they update), **Export G-code…** in **Export** (greyed out with its reason
  while generation or the checks run). Hidden first when the window narrows; `Ctrl+E` always works.
- **Command palette button (VS Code):** a small search icon right of the step tabs opens `Ctrl+K`; hidden on narrow windows.
- **Project name:** compact `"<name> •"` placed right after the menu bar when there is at least 80 px between menus and the centred
  switcher; elided with `…` and hidden first as the window narrows. Full title still appears in the OS window title and `Project` card.
- **Layout toggles (VS Code):** show only the toggle(s) that exist in the active step (left toggle in **Design**; both toggles in
  **Operations**; right toggle in **Export**).
- **Narrow fallback:** below about 760 px (or when the Italian menus do not fit) the menus fold into one `☰` button, as VS Code does in
  a narrow window, so the step tabs stay on the single header row instead of needing a second one.
- **Removed:** the dedicated `TopBottomPanel::top("viewtabs")` strip in `gui/src/main.rs` is gone, reclaiming ~36 px vertically.

### Panels, canvas and bars per step

| Area | Step 1: `Design` | Step 2: `Operations` | Step 3: `Export` |
|---|---|---|---|
| **Left panel** (`LEFT_W`) | Shown: `Project` (name), `Machine`, `Stock`, `Imported & Text`, `Layers`, `Objects & Parts`, `Backdrop` | Shown: compact `Machine & Stock` summary chip (click → jump to Design), `Clamps`, `Objects & Parts`, `Layers` | Hidden |
| **Right panel** (`RIGHT_W`) | Hidden | Shown: `Operations` (add-op buttons, `Presets`, multi-op card, op cards; no `G-code`/`Notes` tabs) | Shown: tabs `Export` · `G-code` · `Notes` |
| **Central viewport** | 2D canvas + floating drawing tool palette, options bar, selection bar, object snap & guides | 2D canvas (pick-safe) + optional `2D + 3D` Split toggle (`Side by side` / `Stacked`) | Full 3D material-removal simulation + view cube + zoom card |
| **Toolpaths in 2D** | Hidden by default (still toggleable from bottom bar; drawn muted if stale) | Shown by default, live-updated via cache | N/A (3D view) |
| **Bottom toolbar** | Undo/Redo, 2D view toggles (Grid, Snap, Guides, Machine area, Toolpaths) | Undo/Redo, Arrange toggle, `2D + 3D` Split toggle (+ orientation), 2D/3D view toggles (Toolpaths, Rapids, Clamps, Cut cues) | 3D playback scrubber, Play/Pause/Restart, Speed, Rapids & Toolpaths toggles |
| **Top warning banners** | Message banner only (import/fit notes, errors) | Message banner + clamp-hit bar + checks summary bar | Message banner + clamp-hit bar + checks summary bar |

### Details of each step

#### Step 1: `Design`
- **Focused on geometry and job setup:** Machine and Stock live here because Stock bounds and Machine work area define the drawing
  board. `Imported & Text` keeps its placement controls and gains a *Convert to Part* action per imported group.
- **Paused generation:** Calling `Document::touch()` marks toolpaths stale, signals `Cancel` on any in-flight generation job, and
  records `gen_deferred = true` without spawning a new job. Sketching, resizing, boolean combines and dragging stay completely silent.
- **Used-by visibility without clutter:** Selecting a shape that already belongs to operations still shows compact read-only operation
  chips in the selection bar; clicking a chip jumps to **Operations** and scrolls to that operation card.

#### Step 2: `Operations`
- **Machine & Stock chip:** Top of the left panel shows a compact 2-line card (e.g. `TX-35 · 200 × 120 × 18 mm · Wood · Z top`) with
  an *Edit in Design* link, so the user never wonders what stock/machine is active without duplicating the full forms.
- **Clamps live here:** Clamps are hold-down geometry that affects toolpath clearance; placing/editing them beside Operations and
  live clamp-collision markers makes immediate sense (and they remain visible in **Export**'s 3D view).
- **Pick-safe canvas (core rule in `workflow::canvas_policy`):**
  - Default drag on empty space = box-select; middle/right-drag = pan.
  - Clicking a shape or a feature inside a `PartInstance` selects it (never starts a move drag!).
  - Direct-manipulation handles that *are* active in **Operations**: manual holding tabs (`tab_edit`), profile start-point `S` marker
    (`startpt`), and Clamp drag/resize handles.
  - Moving, rotating, duplicating or mirroring whole `PartInstance`s or top-level shapes is available via:
    1. an explicit **Arrange** toggle (`A` or toolbar pill) that enables drag-to-move/rotate/duplicate on the canvas, or
    2. right-click context menu / keyboard (`Ctrl+D`, Mirror, Mirror copy, arrow nudge when Arrange is on).
  - Triggering any drawing/modify tool (`R`, `E`, `L`, `T`, `N`, `X`, Offset, Combine, Fillet, Fingers, Box, etc.) or clicking *Edit in
    Design* switches immediately to `Step::Design` while preserving `sel` and camera position.
- **Optional `2D + 3D` split:** A single toggle in the bottom bar opens the 3D preview beside or below the 2D canvas (reusing the
  existing `split_vertical` preference), giving instant visual feedback while tuning depths, V-carve flat floors, or tabs.

#### Step 3: `Export`
- **Full 3D preview + single Export sidebar** with three tabs:
  - **`Export` tab (default):**
    - Compact **Operations** collapsible list (read-only names, cutters, times, per-op visibility eye and Solo toggle for 3D
      inspection; clicking an op's edit icon jumps to **Operations** on that card).
    - **Checks & Warnings** list (inline findings with *Show in 3D* jump buttons; zero-warning green confirmation when clean).
    - **What this will do** (`summary::describe`: stock, XY/Z zero, WCS picker, plug-piece selector, tools in order, total time).
    - Primary **`Export G-code…`** button (waiting with spinner + reason while generation/checks run, per `app-architecture` Phase 2b)
      and **`Setup sheet…`** button pinned to the bottom.
  - **`G-code` tab:** Line viewer linked to the 3D replay scrubber (`gcodelink`), Copy button, Export button, plug-piece selector.
  - **`Notes` tab:** Project free-form notes (`ProjectData.notes`), also printed on the Setup sheet.
- **Direct export from anywhere:** `Ctrl+E` and `File → Export G-code…` still work from **Design** or **Operations**; if toolpaths
  are stale (e.g. deferred in **Design**), opening Export immediately kicks off generation and shows the existing waiting state.

## Linked Parts and Mirror-copy

### Data model (`src/model.rs`)

Existing projects with flat `loops` stay completely valid; Parts add three optional fields on `ProjectData`:

```rust
// Additions to ProjectData
#[serde(default, skip_serializing_if = "Vec::is_empty")]
pub parts: Vec<PartDef>,
#[serde(default, skip_serializing_if = "Vec::is_empty")]
pub instances: Vec<PartInstance>,
#[serde(default, skip_serializing_if = "is_zero_i64")]
pub pid: i64,
```

```rust
/// A reusable design definition in local coordinates (origin at its initial bounding-box centre).
/// Its shapes carry operation links (`LoopData.ops`), layers, names and start points just like top-level loops.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PartDef {
    pub id: i64,
    pub name: String,
    /// Shapes belonging to this part, in local coordinates (1/1000 mm integers).
    #[serde(default)]
    pub loops: Vec<LoopData>,
    /// Placed text or imported sub-groups inside this part (local group ids).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<ShapeGroup>,
    /// Manual holding tabs anchored to shapes of this part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<PartTabPt>,
}

/// A manual holding tab anchored to a shape inside a `PartDef`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct PartTabPt {
    /// Operation id this tab belongs to.
    pub op: i64,
    /// Index into `PartDef::loops`.
    pub l: usize,
    /// Local position in mm (relative to the PartDef origin), projected to the nearest point on the transformed outline.
    pub x: f64,
    pub y: f64,
}

/// One placed copy of a `PartDef` on the stock.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PartInstance {
    pub id: i64,
    pub part_id: i64,
    /// Optional per-instance label; empty shows `<PartDef.name> #N` when multiple instances exist.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// World placement of the PartDef's local origin, in mm.
    pub x: f64,
    pub y: f64,
    /// Counter-clockwise rotation in degrees around the local origin.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rot_deg: f64,
    /// Mirror across the local Y axis (left-to-right flip) before rotation.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mirror_x: bool,
    /// Mirror across the local X axis (top-to-bottom flip) before rotation.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mirror_y: bool,
    /// Hidden from the 2D canvas (like `LoopData.hide`: operations still cut it).
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide: bool,
    /// Not cut: every operation leaves this instance out of the toolpath, the 3D simulation and the G-code, while it stays drawn
    /// (greyed, with a "not cut" mark). Like LightBurn's per-layer *Output* switch, and separate from `hide`, so a hidden instance is
    /// never silently skipped and a skipped one is never invisible.
    #[serde(default, skip_serializing_if = "is_false")]
    pub skip: bool,
    /// Locked against move/rotate/mirror/delete.
    #[serde(default, skip_serializing_if = "is_false")]
    pub lock: bool,
}
```

Why `PartTabPt` stores local `(x, y)` mm instead of bounding-box `(u, v)`: under an arbitrary rotation `rot_deg`, an axis-aligned
bounding box changes shape, whereas transforming a local `(x, y)` point through the exact instance affine and projecting onto the
transformed loop's bounding box `(u, v)` is exact for every rotation and mirror combination.

### Transform, winding, start-point and tab rules (`src/parts.rs`)

For a `PartInstance` with `(x, y, rot_deg, mirror_x, mirror_y)`:

1. **Point transform `to_world(inst, [lx, ly])`:**
   - Mirror first: `mx = if inst.mirror_x { -lx } else { lx }`, `my = if inst.mirror_y { -ly } else { ly }`.
   - Rotate CCW by `θ = rot_deg.to_radians()`: `(rx, ry) = (mx cos θ − my sin θ, mx sin θ + my cos θ)`.
   - Translate: `(rx + x, ry + y)`, rounded to 1/1000 mm integers (`(v * 1000.0).round() as i64`) when writing `LoopData.pts`.
2. **Inverse transform `to_local(inst, [wx, wy])`:**
   - Subtract `(x, y)`, rotate by `−θ`, then apply the same mirror signs. Used by in-place Part edit mode so canvas clicks, snaps,
     handles and drags map accurately even on a rotated and mirrored instance.
3. **Winding on odd reflection (`odd_mirror = mirror_x ^ mirror_y`):**
   - A single-axis mirror flips polygon orientation. For every closed loop (`c != 0`), reverse point order (matching
     `shapes::mirror_x` / `mirror_y`) so the generator's climb/conventional milling direction stays physically consistent on mirrored
     instances.
   - Open paths (`c == 0`) keep their point order.
4. **Start point (`LoopData.start`):**
   - `LoopData.start` is a fraction `s ∈ [0, 1)` along the outline from point 0.
   - When a closed loop's points are reversed (`odd_mirror`), `s` maps to `(1.0 - s).rem_euclid(1.0)` (fixing the same mirror symmetry
     for plain shapes in `shapes::mirror_x` / `mirror_y` as well!).
5. **Shape metadata (`rc`, `cr`, `el`, `pt`):**
   - `cr` (circle) and `pt` (drill point) survive any rigid transform + mirror.
   - `rc` (rectangle) and `el` (ellipse) survive when `rot_deg` is a multiple of 90° (within `1e-6°`); otherwise cleared to `None`,
     matching plain-shape rotation today.
6. **Manual tabs (`PartTabPt` → `TabPt`):**
   - For each `PartTabPt { op, l, x, y }` on the `PartDef`, transform `(x, y)` through `to_world(inst, [x, y])`, then convert into the
     expanded loop's bounding-box `(u, v)` as `TabPt { l: expanded_idx, u, v }` on operation `op`.
   - Adding or removing a manual tab on any instance in **Operations** converts the click through `to_local(inst, click)` and updates
     `PartDef.tabs`, so all sibling instances immediately get the mirrored/rotated tab.
7. **Expansion (`parts::expand`):**
   - When `data.instances.is_empty()`, returns borrowed/pass-through view of `data.loops` and `data.ops` with zero allocation or
     reordering — guaranteeing byte-identical G-code for all existing projects.
   - When instances exist, builds an `Expanded { loops: Vec<LoopData>, provenances: Vec<ShapeRef>, op_tabs: BTreeMap<i64, Vec<TabPt>> }`
     where `ShapeRef` is either `Top(usize)` or `Part { instance_id, part_id, local_idx }`.
   - Both `toolpath::generate_cached` (constructing `OpInput.shapes` and `OpKey`) and `stale::stale_ops` consume `parts::expand`.
   - An instance with `skip` set contributes no shapes and no tabs to the expansion, so no operation cuts it; the 2D canvas still
     draws it, greyed with a "not cut" mark. `hide` has no effect on the expansion (visual only, as `LoopData.hide` and hidden
     layers). When every instance of a Part is skipped, its operations get the existing "no shapes" note, naming the Part.
8. **Inlay and plug on a multi-instance Part (refused):**
   - An Inlay pocket or plug operation (`inlay`, `plug`) that uses a shape of a Part with more than one non-skipped instance is
     refused at generation with a note naming the operation and the Part: *"Inlay on part 'Side panel' (3 instances): break the
     instances into shapes first (right-click → Break into shapes)."* The export stops, as for any operation error.
   - The decision lives in `parts.rs` (`parts::inlay_conflicts`), with a test, and `why::add_operation` greys out the Inlay button with
     the same reason while such a feature is selected, so the user meets it before generating.
   - A Part with one instance (or all but one skipped) is allowed: its plug follows that single instance.

### Part operations and user flows

| Action | Trigger | Core behaviour (`src/parts.rs` / `Document`) |
|---|---|---|
| **Make Part** | `Edit → Make Part` (`Ctrl+Shift+P`), right-click menu, or *Convert to Part* on an imported SVG/DXF card | Moves selected top-level loops (and any text groups they use) into a new `PartDef` centred at their joint bbox centre `(cx, cy)`; converts their `TabPt`s to `PartTabPt`s; inserts one `PartInstance` at `(cx, cy)`. Keeps every `ops` link intact. |
| **Duplicate Part** | `Ctrl+D`, `Edit → Duplicate`, Array tool (`array.rs`) | Creates new `PartInstance`(s) with the same `part_id` and shifted/rotated placement. All operations, tabs and start points follow automatically. |
| **Mirror / Mirror-copy** | `Modify → Mirror` (in-place) and `Modify → Mirror copy` (keep original), right-click menu, `Ctrl+K` | On `PartInstance`: flips `mirror_x` or `mirror_y` (and adjusts `rot_deg = -rot_deg` plus world position around selection bbox centre); Mirror-copy inserts a new `PartInstance` instead of mutating. On plain shapes: Mirror-copy clones loops (keeping `ops`), mirrors points/tabs/`start`, and keeps originals. |
| **Nest on stock** | `Modify → Nest on the stock` (`nest.rs`) | Treats each `PartInstance` as a single rigid footprint and updates its `(x, y, rot_deg)` without breaking the link. |
| **In-place Part edit** | Double-click a `PartInstance` in **Design**, or *Edit part* button, or `Enter` | Opens `PartEditCtx { part_id, instance_id }` in **Design**. Canvas dims non-part shapes, shows a top edit bar `"Editing part: <name> (N instances) [Done · Esc]"`, and routes all draw/select/node/offset/combine/delete tools to `PartDef.loops` through `to_local`/`to_world`. All sibling instances redraw live on every frame. |
| **Select Part feature (Operations)** | Click a shape inside a `PartInstance` in **Operations** | Selects `SelItem::PartLoop { part_id, local_idx }` (or multiple with `Shift+Click`). Highlights that feature on *every* instance of `part_id` on the canvas, with `"Part feature · N instances"` in the selection bar. Attaching/detaching ops, dragging `S` start point, or placing tabs edits `PartDef`. |
| **Skip cutting** | Scissors toggle on the instance's row in `Objects & Parts` (beside the eye and the lock), right-click → *Don't cut this instance* | Sets `PartInstance.skip`. The instance stays drawn (greyed, "not cut" mark) and every operation leaves it out; the Export tab's summary lists skipped instances so nothing is left out unnoticed. One undo step (`"Skip cutting Side panel #2"`). |
| **Make unique** | Right-click `PartInstance` → *Make unique*, or Objects & Parts panel | Clones `PartDef` to a new `id` (name `"<name> (copy)"`) and repoints the selected instance(s) to it. Operations remain attached (user can then edit geometry or detach ops independently). |
| **Break into shapes** | Right-click `PartInstance` → *Break into shapes* | Replaces the instance with its expanded `LoopData`s in `ProjectData.loops` and converts its `PartTabPt`s back to `TabPt`s. |
| **Delete instance / Part** | `Del` on an instance or inside Part edit mode | `deps::impact` counts how many instances remain: deleting 1 of 3 instances notes `"<Op> loses 1 instance (2 remain)"`; deleting the last instance warns that operations lose the part and deletes the orphaned `PartDef`. |

### Selection model (`src/selection.rs`)

Today selection is `BTreeSet<usize>` (indices into `ProjectData.loops`). With Parts, core introduces a small typed selection set:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SelItem {
    /// A top-level shape in `ProjectData.loops`.
    Loop(usize),
    /// A whole placed `PartInstance` (by `instance.id`) — used in Design and Operations Arrange mode.
    Instance(i64),
    /// A specific local shape inside a `PartDef` — used in Operations picking and in-place Part edit mode.
    PartLoop { part_id: i64, local_idx: usize },
}
```

In **Design** (outside Part edit mode), `SelItem::Loop` and `SelItem::Instance` are selectable. Inside Part edit mode, selection is
scoped to `SelItem::PartLoop { part_id, .. }` for the active `part_id`. In **Operations**, normal picking produces `SelItem::Loop` and
`SelItem::PartLoop`; Arrange mode picks `SelItem::Instance` and `SelItem::Loop`.

### Core & GUI module map

| Crate / Module | Responsibility |
|---|---|
| `src/workflow.rs` *(new)* | `Step` (`Design`, `Operations`, `Export`), `CanvasPolicy` (pick-safe vs. draw/arrange), `GenPolicy` (paused vs. live), shortcut/action → auto-switch decision, `why` helpers per step |
| `src/parts.rs` *(new)* | `make_part`, `duplicate_instance`, `mirror_instances`, `make_unique`, `break_into_shapes`, `to_world` / `to_local`, `expand` (leaves skipped instances out), `inlay_conflicts`, `part_bbox`, `cleanup_orphans` |
| `src/model.rs` | `PartDef`, `PartInstance` (`hide`, `skip`, `lock`), `PartTabPt`, `ProjectData.{parts, instances, pid}` |
| `src/shapes.rs` | `mirror_copy_selection` for plain shapes; symmetric `LoopData.start` mirroring in `mirror_x`/`mirror_y` |
| `src/selection.rs` | `SelItem`, unit expansion for top-level groups and Part instances |
| `src/objects.rs` | Unified `Objects & Parts` tree rows (Part instances with expandable features / instance count badge, search, hide, skip cutting, lock, rename) |
| `src/deps.rs` | Dependency impact for deleting Part instances or shapes inside a Part |
| `src/changes.rs` | Human-readable undo/diff labels (`"Make Part"`, `"Mirror copy Side panel"`, `"Edit part Side panel"`, `"Skip cutting Side panel #2"`) |
| `src/stale.rs` & `src/toolpath/` | Consume `parts::expand(&ProjectData)` for `OpKey` and `OpInput.shapes` |
| `src/workspace.rs` | `step: String` (`"design"` / `"operations"` / `"export"`), `ops_split: bool`, `export_tab: String` |
| `gui/src/csd.rs` | Header after OrcaSlicer and VS Code: centred 3-step switcher, step action button, Command Center button, compact project name beside menus, step-aware layout toggles, menus folding into `☰` when narrow |
| `gui/src/main.rs` | Remove `viewtabs`; lay out left/right/central panels per `Step`; enforce paused generation in `Design` |
| `gui/src/panels/` | Step-aware left panel (`Design` vs. `Operations` with Machine/Stock chip + Clamps), `Operations` right panel, `Export` right panel (`Export` / `G-code` / `Notes`) |
| `gui/src/canvas/` | Pick-safe `Operations` mode + Arrange toggle; in-place Part edit mode overlay + live sibling rendering; cross-instance feature highlight |
| `gui/src/scenes.rs` | `PUTIACNC_STEP=design|operations|export`, `PUTIACNC_OPS_SPLIT=1`, `PUTIACNC_EDIT_PART=1` for deterministic screenshots |

## Verification

Every phase runs `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `tests/docs_links.rs`, CLI runs
with `putia-gcode`, and `scripts/shot.sh` / `scripts/shot-sweep.py` for GUI phases.

| Goal | Proof |
|---|---|
| 1 Header switcher | `csd` layout unit tests at 1440, 960, 760 and 680 px in English, Italian and pseudo-locale; screenshots of all 3 steps |
| 2 Stage chrome | `layout_tests` passes for `Design`, `Operations` (plain + split) and `Export` (all 3 tabs) across `en`, `it`, `pseudo` and mm/in |
| 3 Quiet sketching | GUI test: edits in `Design` mark stale and spawn 0 generation jobs; switching to `Operations` or `Export` spawns 1 job immediately |
| 4 Pick-safe Operations | GUI canvas test: click-drag over a shape in `Operations` selects without moving `pts`; dragging a tab/start-point/clamp works; pressing `R` switches to `Design` keeping selection |
| 5 Mirror-copy | Core unit tests for `mirror_copy_selection` (ops, tabs, mirrored `start`); simulation test verifying identical mirrored cut geometry |
| 6 Linked Parts | Core unit tests for `to_world`/`to_local` round-trip at arbitrary rotations + `mirror_x`/`mirror_y`, winding orientation, mirrored start points, rotated+mirrored tabs; a skipped instance gives no moves while a hidden one still does; Inlay on a 2-instance Part is refused with the note, on a 1-instance Part allowed; simulation test (`sim`) cutting a pocket+profile Part normal, rotated 90° and mirrored; CLI `putia-gcode` on a multi-instance Part fixture with `verify` + `crosscheck` passing |
| 7 In-place edit & cross-instance ops | GUI walkthrough test: create Part → duplicate + mirror-copy → switch to Operations → attach Profile + Pocket + tabs → return to Design → double-click mirrored instance → resize pocket → verify both instances' toolpaths & `sim` update identically; *Make unique* detaches one |
| 8 Core decides | Dependency check: `src/toolpath/strategy/` and `src/post/` contain no `parts` imports; all stage and part rules tested in `putiacnc-core` |
| 9 Existing projects unchanged | `git diff --stat main -- tests/golden tests/data` is empty for every existing golden snapshot |
| 10 Quality gates | `disabled_lint`, `tips`, `audit`, `fuzz` (extended with Part actions and step switching) and `scripts/shot-sweep.py` all green |

By hand (the maintainer):
- Walk through a real multi-part sign or cabinet-side job: **Design** (import SVG → Convert to Part → mirror-copy left/right sides) →
  **Operations** (assign pocket + profile + tabs + clamps, check `2D + 3D` split) → **Export** (scrub 3D simulation, inspect warnings,
  export G-code).
- Jump back to **Design**, double-click the *mirrored* side, tweak a hole position, jump to **Export**, verify both sides moved
  symmetrically and the export passes `verify` / air cut.

## Roadmap

**Prerequisite:** Both [toolpath-pipeline](../toolpath-pipeline/spec.md) and [app-architecture](../app-architecture/spec.md) are
finished first, so this sprint builds on cached cancellable toolpaths and the split `App`.

Each phase lands in order only when its gate passes.

| Phase | What | Gate | Effort | Status | PR |
|---|---|---|---|---|---|
| 0 | **Three-step shell & header switcher:** `src/workflow.rs`, `Step` switcher centred in `csd::header` (`Design \| Operations \| Export`), step action button and Command Center button, VS Code-style layout toggles, `Ctrl+1`/`Ctrl+2`/`Ctrl+3`, compact project name beside menus, remove `viewtabs`, update `workspace.rs` & `scenes.rs`, step-scoped side panels (`Design` left only, `Operations` left+right+split, `Export` right only with `Export \| G-code \| Notes`) | `layout_tests` green across all 3 steps/languages/units; shortcut-clash test; goldens unchanged; screenshots of all 3 steps | M | open | |
| 1 | **Stage ergonomics:** paused generation in `Design` with auto-start on `Operations`/`Export`; pick-safe `Operations` canvas + Arrange toggle + jump-to-Design; Machine/Stock summary chip & Clamps in `Operations` left panel; consolidated `Export` tab (Summary, Checks, read-only op visibility, WCS, Export/Setup sheet) | paused-gen and pick-safe tests pass; goldens unchanged; walkthrough & screenshots | M | open | |
| 2 | **Mirror-copy & symmetric start points (plain shapes):** `shapes::mirror_copy_selection`, symmetric `LoopData.start` on mirror, Modify menu / context menu / `Ctrl+K` entries | unit + `sim` tests for mirrored ops/tabs/start points; existing goldens unchanged | S | open | |
| 3 | **Core Parts engine:** `PartDef`, `PartInstance` (with `hide` and `skip`), `PartTabPt`, `src/parts.rs` (create, transform, inverse, winding, tabs, start points, expand with skipped instances left out, `inlay_conflicts`, make unique, break into shapes), `SelItem`, integration with `toolpath`, `stale`, `deps`, `objects`, `changes`, `why`, and `putia-gcode` CLI | core unit + `sim` + `verify`/`crosscheck` tests on rotated & mirrored Parts; skip and inlay-refusal tests; existing goldens byte-identical | M–L | open | |
| 4 | **Design step Part UX:** Make Part (`Ctrl+Shift+P`), *Convert to Part* on imports, Duplicate / Mirror-copy / Array / Nest for `PartInstance`, `Objects & Parts` list (eye, lock, *Skip cutting* scissors), *Make unique* & *Break into shapes*, and **In-place Part edit mode** with live sibling preview | GUI walkthrough + fuzz tests with Parts; screenshots of Part list & in-place edit bar | L | open | |
| 5 | **Operations step Part UX:** click feature inside Part → cross-instance selection & highlight, attach/detach ops, shared manual tabs & start-point dragging across normal/rotated/mirrored instances, hover emphasis, dependency delete warnings | end-to-end GUI + `sim` test editing a mirrored Part and verifying all instances update; screenshots | M | open | |
| 6 | **Polish & discoverability:** narrow-window header (menus folding into `☰` at `680 px` and in Italian), updated Quick Tour (`tour.rs`), Command Palette (`Ctrl+K`) & `shortcuts.rs` updates, Italian translations, full `shot-sweep.py` / `audit` / `fuzz` pass | full CI + `shot-sweep.py` clean; zero missing translations or hover tips | S–M | open | |

S is about one session, M two or three, L more.

## Risks and decisions

| Risk | Impact | Mitigation |
|---|---|---|
| Header bar crowds at 680 px or in Italian (menus + project name + 3 tabs + step action + layout toggles + window buttons) | Overlapped text or clipped tabs | Hide in order: project name, Command Center button, step action button; then fold the menus into `☰` (VS Code). Automated `csd` width tests in `en`, `it`, `pseudo` at 680 / 760 / 960 / 1440 px |
| The step action button duplicates Export in the Export tab | Two buttons doing one thing | Both call the same `Action::Export`; the header one is hidden on narrow windows, the panel one is always there |
| Floating-point drift during in-place editing of a rotated/mirrored `PartInstance` | Points creep by 1 µm on repeated drags | Store `PartDef.loops` in canonical local integer µm; apply `to_local` only to pointer delta / click positions, never round-tripping all vertices through world space |
| `TabPt.l` indices shift if a Part is expanded inconsistently | Tabs jump to wrong shapes | `PartTabPt` lives on `PartDef` by local index + local `(x, y)` mm and is projected freshly during `parts::expand` |
| `OpKey` misses a Part instance move/mirror/skip | Cached stale toolpath | `OpKey` hashes the expanded shapes of `OpInput` (including transformed points, start points, projected tabs and skipped instances), verified by cached-vs-uncached tests |
| A skipped instance is forgotten | A part missing from the job | The instance stays drawn with a "not cut" mark, and the Export tab's summary lists every skipped instance |
| Inlay operation applied to a multi-instance Part | Ambiguous plug placement | Refused (decided): note at generation and greyed-out Inlay button until the instances are broken into shapes |
| Existing screenshot hooks (`PUTIACNC_VIEW`) break `shot-sweep.py` | Broken visual regression checks | Update `scenes.rs` and `scripts/shot-sweep.py` in Phase 0 alongside removing `ViewTab` |

### Decisions confirmed (1 Dec 2026)

| Question | Decision | Effect on the plan |
|---|---|---|
| Prerequisite order | Finish [toolpath-pipeline](../toolpath-pipeline/spec.md) and [app-architecture](../app-architecture/spec.md) first | This sprint targets the cached pipeline and split `App` (`Document`, `Toolpaths`, `CanvasState`, `Chrome`, `scenes.rs`) |
| Step naming & placement | `Design` / `Operations` / `Export` tabs centred in `csd::header`, removing `viewtabs` | Reclaims ~36 px vertically; slicer-like top-level navigation |
| Project name & Notes | Compact project name beside header menus (dropped on narrow windows); `Notes` stays as a tab in `Export` | Keeps header clean without adding a new card; Notes remain easy to reach beside G-code & Setup sheet |
| Side panels per step | **Design:** left only; **Operations:** left (`Clamps`, `Objects & Parts`, `Layers`, Machine/Stock chip) + right (`Operations`); **Export:** right only (`Export`, `G-code`, `Notes`) | Maximises canvas in Design and 3D viewport in Export while keeping object/clamp picking handy during Operations |
| `2D + 3D` split view | Optional toggle inside **Operations**; **Export** is full 3D simulation + Export/G-code/Notes | Keeps fast 2D+3D feedback while tuning operations without cluttering Design or Export |
| Generation in **Design** | Paused while in **Design**; auto-starts when entering **Operations** or **Export** (or exporting directly) | Quiet, stutter-free sketching; fast catch-up via the per-operation cache |
| Setup placement | Machine & Stock in **Design** (+ compact summary chip in **Operations**); Clamps in **Operations** (visible in **Export**) | Setup lives where it is used instead of repeating across panels |
| Operations canvas edits | Pick-safe by default; moving/mirroring/duplicating whole Parts/instances via Arrange handle / menu / keys; drawing tools jump to **Design** keeping selection | Prevents accidental nudges while picking outlines, without feeling locked |
| Linked Parts model | `PartDef` + `PartInstance` (flat, no nested parts); operations apply across all instances automatically; *Make unique* detaches one instance | Clean transform math, zero strategy/post coupling, predictable mental model |
| Editing inside a Part | In-place Part edit mode (double-click instance → dimmed surroundings + `"Done"` bar, live sibling preview); clicking a feature in **Operations** selects it across all instances | Prevents accidental edits to siblings while making part editing feel direct |
| Imported SVG/DXF | Stay plain groups by default, with a one-click *Convert to Part* button (plus `Ctrl+Shift+P` for any selection) | Existing import workflows stay unchanged; Parts are opt-in and one click away |
| Inlay on a multi-instance Part | Refused with a note and a greyed-out Inlay button: *Break into shapes* first. A single (non-skipped) instance is allowed | No ambiguous plug placement; one rule in `parts::inlay_conflicts` with a test |
| Hide vs. not cutting an instance | `PartInstance.hide` stays visual only (like `LoopData.hide` and layers); a separate `PartInstance.skip` (*Skip cutting*, scissors toggle in `Objects & Parts`) leaves the instance out of every operation, like LightBurn's per-layer *Output* switch | Nothing is skipped by accident, nothing skipped is invisible; the Export summary lists skipped instances |
| Header on macOS and toolbar style | The native macOS title bar planned in `TODO.md` is dropped; the app's own header is used on every platform. Layout follows OrcaSlicer (centred stage tabs, the stage's main action at the right) and VS Code (menus left, Command Center button, layout toggles right, menus folding into `☰` when narrow) | One header for all platforms; one row even at 680 px |
| Shortcuts | `Ctrl+1` / `Ctrl+2` / `Ctrl+3` for the steps and `Ctrl+Shift+P` for Make Part, implemented as proposed (all free in `gui/src/shortcuts.rs` at v0.8.0) | Phase 0 adds the step keys; phase 4 adds Make Part; a test fails if two commands share a key |

## Open questions

None left at the time of writing. If a shortcut above is claimed by `toolpath-pipeline` or `app-architecture` before phase 0, phase 0
says so in its log and picks the next free key.

## Sources

- Maintainer requirements and design decisions (1 Dec 2026).
- Code inspected at v0.8.0: `gui/src/main.rs`, `gui/src/csd.rs`, `gui/src/view3d.rs`, `gui/src/panels/` (`mod.rs`, `project.rs`,
  `bottom.rs`), `gui/src/app/edit.rs`, `gui/src/array.rs`, `gui/src/wsui.rs`, `gui/src/shortcuts.rs`, `src/model.rs`, `src/shapes.rs`,
  `src/selection.rs`, `src/objects.rs`, `src/deps.rs`, `src/workspace.rs`.
- [`ARCHITECTURE.md`](../../../ARCHITECTURE.md), [`TODO.md`](../../../TODO.md),
  [intuitive-workflow spec](../intuitive-workflow/spec.md), [toolpath-pipeline spec](../toolpath-pipeline/spec.md) and
  [app-architecture spec](../app-architecture/spec.md).
