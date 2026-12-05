# Unified Objects Panel — Specification

Replace the separate **Layers** and **Objects** sections of the left sidebar with a single compact, hierarchical **Objects** panel where layers act as expandable containers for their objects.

## Goals and design principles

- **One hierarchy:** Merge Layers and Objects into one compact, expandable Objects tree so layer ownership is immediately visible.
- **Keep the 3-step workflow:** Preserve `Design` / `Operations` / `Export` ([`three-step-workflow/spec.md`](../three-step-workflow/spec.md)); the unified panel sits in the left sidebar of `Design` and `Operations` alongside `Machine`/`Stock`/`Imported` (Design) and `Machine & Stock`/`Clamps` (Operations).
- **Geometry vs. machining:** Layers and objects organize geometry only. Hiding a layer or an individual object hides it from the 2D canvas and picking, never from toolpaths or G-code.
- **Minimal visual clutter:** Keep rows single-line and compact; prefer subtle indicators, geometry icons, and context menus over permanent redundant bars or per-row delete buttons.
- **Preserve stability:** Keep project JSON serialization, stable shape IDs (`LoopData::id`), selection units (`selection::unit_of`), undo/redo, and machining operation assignments intact.

## Design decisions

### 1. Cross-layer groups (explicit destination, never silent reassignment)
- Grouping shapes that already share one layer (`selection::group`) succeeds immediately with no prompt.
- Grouping shapes that span multiple layers (`selection::group_layers(d, sel).len() > 1`) refuses silent reassignment in core (`selection::group` returns `None`) and opens a compact layer-choice dialog (`groupask`) in the GUI, committing via `selection::group_on_layer(d, sel, target_layer)` as one undo step.
- Pre-existing or hand-edited files containing cross-layer groups are never silently assigned to their first shape's layer: [`objects::LayerRef::Mixed`](../../../src/objects.rs) places them in an explicit **Mixed layers** bucket at the bottom of the tree (shown only when non-empty) so users can resolve them by dragging onto a layer or choosing *Move to layer*.
- Moving shapes between layers (`objects::move_to_layer`) always expands through `selection::unit_of` so groups and placed texts stay whole.

### 2. Active drawing layer indicator
- Remove the blue selection-style background tint from layer headers so active drawing layer and object selection can never be confused.
- Mark the active drawing layer subtly on the layer row itself: a crisp left accent bar plus a small accent pen icon (`Icon::Pen`) on the active layer row (clicking a layer row sets it as the active drawing layer without altering object selection; right-click also offers *Set as active drawing layer*).
- Avoid redundant permanent `"Draw on: …"` footer bars.
- Expanding/collapsing layers is transient UI state and never mutates `ProjectData::layers` (preserving the empty-`layers` serialization invariant for single-layer projects).

### 3. Compact single-line object rows
- Indented under their parent layer, each object row shows:
  - A typed geometry icon (`objects::RowKind`: Point, Circle, Ellipse, Rectangle, Line, Open path, Shape, Text, Group).
  - The object's label (user name, placed text name, or auto-generated kind + number).
  - Compact muted detail only when informative (operation names, plus shape count for groups), eliminating redundant `"Circle 1 · Circle"` text while keeping full kind/layer/operation info in the hover tooltip.
  - Right-aligned eye and lock toggles. Inherited visibility/locking (from layer or locked import) renders visibly muted/dimmed with an explicit tooltip explaining the source.

### 4. Interactions
- **Double-click** renames both layers and objects consistently.
- **Selection:** Click selects an object; Ctrl/Cmd+click toggles membership; Shift+click extends selection. Hovering an object row highlights its shapes on the 2D canvas (`hoverlink`).
- **Drag-and-drop:** Dragging an object row (or any row of a multi-selection) onto a layer header or onto any object inside a target layer moves the dragged unit(s) to that layer in one undo step, with visual drop highlighting, edge auto-scroll, and `Esc` to cancel.
- **Context menus:**
  - Layer row: *Set as active drawing layer*, *Select all objects on layer*, *Rename*, *Hide/Show layer*, *Lock/Unlock layer*, and *Delete layer* (disabled with explanation on Layer 1).
  - Object row: *Rename*, *Move to layer ▸* (when multiple layers exist), *Hide/Show*, *Lock/Unlock*, plus *Group* / *Ungroup* when applicable.

### 5. Search
- Search filters across object names, geometry kinds, operation names, all layers of an object (including every layer of a mixed-layer group), and imported filenames.
- Non-empty search auto-expands matching layers and hides layers with zero matches (unless the layer's own name matches the query).
- Because collapse state (`HashSet<i64>`) is never mutated by search, clearing the search query automatically restores the user's prior expansion state.
- Pressing `Enter` in the search box selects all visible matching objects.

### 6. Performance and virtualization
- `objects::tree(d, query, collapsed_layers)` produces a pre-flattened `Tree { rows, items, matched_rows, .. }` memoized in the GUI on `(edit_ver, query, collapsed_ver)`.
- Rendering uses `egui::ScrollArea::show_rows` over `tree.items`, keeping per-frame work $O(\text{visible rows})$ for 5,000+ shape drawings (`gui/src/perf.rs`).

### 7. Bug fixes included in scope
- **Object count consistency:** Deduplicate user groups (`l.ug`) in `ProjectData::object_count` and derive layer counts from the same unit model as the tree.
- **Imported geometry naming:** Individual shapes of SVG/DXF imports (`ShapeGroup` with `text: None`) keep their geometry kind and numbering (`Circle 1`, `Shape 2`, …) instead of every contour displaying `"<file> · Import of 1"`, while remaining searchable by import filename.
- **Complete group selection:** `objects::select_layer` selects whole selection units and skips hidden units.
- **Mixed-layer search:** `objects::row_matches` checks every layer in `LayerRef::Mixed`.
- **Hidden-object export warning:** `summary::describe` warns when operations cut individually hidden objects (`l.hide`), in addition to hidden layers.

## Interaction with `three-step-workflow`

- **Phases 7–10 (`Objects & Parts`):** `objects::TreeItem` is a flat enum of display rows (`Layer`, `MixedHeader`, `Object`). Future `PartInstance` and `PartFeature` variants can plug into `TreeItem` without changing the virtualized scroll loop or selection/hover plumbing.
- **Phase 11 (`OpParams.layers` — operations by layer):** Because layers are now container headers in the Objects tree, layer-assigned operations can appear directly on layer rows in the Operations step, and dragging objects into a layer will naturally enroll them. Requiring an explicit destination layer for cross-layer grouping prevents silent operation reassignment once layer-based operations exist.

## Out of scope (follow-up improvements)

The following items are intentionally deferred to separate sprints:
- **Operation enable/disable (`Operation.enabled` / suppress):** Separating 3D-preview hiding (`hidden_ops`) from excluding an operation from G-code generation.
- **Canvas color-by-layer mode:** Optional display mode to override operation colors with layer colors in the Operations step.
- **Broader layout restructuring:** Integrating `Imported` (backdrop, 3D relief, SVG/DXF scale cards) into the Objects panel or changing the 3-step panel layout.

## Phases and acceptance criteria

| Phase | Scope | Acceptance gate |
|---|---|---|
| **1: Core tree model and bug fixes** | `src/objects.rs` (`RowKind`, `LayerRef`, `TreeItem`, `Tree`, `tree`, `move_to_layer`, `select_layer`, `delete_layer`), `src/selection.rs` (`group_layers`, `group_on_layer`, refusing silent cross-layer `group`), `src/model.rs` (`object_count` for `ug`), `src/summary.rs` (`Hidden objects` warning) | Core unit tests, `tests/layers.rs`, `tests/golden.rs` byte-identical, `clippy -D warnings` |
| **2: Unified Objects panel & visual verification** | `gui/src/objlist.rs`, `gui/src/layers.rs`, `gui/src/groupask.rs`, `gui/src/icons.rs`, `gui/src/panels/project.rs`, `locales/` sync, GUI/perf/lint tests, screenshot sweep & visual review | All workspace tests, `disabled_lint`, `app_lint`, `tests/i18n.rs`, `gui/src/perf.rs` benchmark, and visual inspection of screenshots across all key states |
