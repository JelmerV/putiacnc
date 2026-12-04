# Phase 2: Unified Objects panel and visual verification

[Index](README.md) · [Spec](spec.md) · previous: [Phase 1](phase-1-core.md)

Replaced the separate Layers and Objects sidebar sections with a single virtualized hierarchical **Objects** panel in `gui/src/objlist.rs`, added the explicit cross-layer grouping dialog in `gui/src/groupask.rs`, synced translations (`locales/`), and visually verified the result across 8 screenshot states in light and dark themes.

## What changed

- **`gui/src/objlist.rs`:**
  - Unified expandable layer/object tree rendered via `ScrollArea::show_rows` over a memoized `objects::Tree` keyed on `(edit_ver, query, collapsed_ver)`.
  - Distinct active drawing layer indicator: subtle 3 px left accent bar + small accent pen icon (`Icon::Pen`) instead of a blue selection fill; clicking a layer sets `active_layer` without altering object selection.
  - Compact single-line object rows with typed geometry icons (`icons::row_kind_icon`), omitting redundant geometry kind labels while retaining operation names and group counts inline (full metadata in tooltips).
  - Visually dimmed/muted inherited eye and lock toggles (`icons::row_toggle_button`) when hidden/locked by the parent layer or a locked import.
  - Consistent double-click-to-rename for both layers and objects, right-click context menus (*Set as active drawing layer*, *Select all objects on layer*, *Rename*, *Move to layer ▸*, *Hide/Show*, *Lock/Unlock*, *Group/Ungroup*, *Delete layer*), Shift-range & Ctrl-toggle multi-selection, and undoable drag-and-drop between layers (supporting single units, multi-selections, dropping onto layer headers or any child row inside a layer, edge auto-scroll, and `Esc` cancel).
  - Explicit **Mixed layers** bucket (with right-click *Move all to layer*) shown only when legacy/hand-edited cross-layer groups exist.
  - Integrated `three-step-workflow` Linked Parts (`TreeItem::PartsHeader`, collapsible `Parts` section with nested `Part` / `PartInstance` rows, `Icon::Scissors` skip-cutting toggle, distinct Part vs. instance inline renaming, `Objects & Parts (N)` title) and layer-based operation badges (`Cut by {ops}` + hover explanation on layer headers).
  - Search auto-expands matching layers and Parts and restores previous collapse state when cleared.
- **`gui/src/groupask.rs`:**
  - Destination-layer modal dialog triggered by `App::group_selection` when selected shapes span multiple layers, committing `selection::group_on_layer` as one undo step.
- **`gui/src/icons.rs` & `gui/src/colorpick.rs`:**
  - Added `Icon::Circle`, `Icon::OpenPath`, `Icon::Group`, `row_kind_icon`, compact 22 px `row_toggle_button`, and compact 18 px `colorpick::swatch`.
- **`gui/src/layers.rs`, `gui/src/panels/project.rs`, `gui/src/app/doc_memos.rs`, `gui/src/scenes.rs`:**
  - Removed the legacy separate Layers panel section, wired unified `objlist::section` and `PanelAction`, aligned status bar and operation counts via `ProjectData::unit_count_of` (including placed Part instances), and added `PUTIACNC_OBJ_QUERY` for screenshot testing.

## Visual verification and polish

Captured and inspected 9 screenshots via `scripts/shot.sh` covering:
1. Simple 1-layer project (light).
2. Multiple layers with empty and populated layers (light).
3. Selected objects on Layer 1 with Layer 2 as active drawing layer (light).
4. Hidden and locked layers alongside individually hidden/locked objects (light).
5. Grouped objects, imported SVG contours, placed text, and a legacy mixed-layer group (light).
6. Search results (`PUTIACNC_OBJ_QUERY=mounting`) auto-expanding matching layers (light).
7. Large imported drawing (625 shapes across 4 layers) confirming virtualization and count consistency (light).
8. Operations step in dark mode with selected object and different active drawing layer.
9. Linked Parts fixture (`tests/data/parts.project.json`) showing the `Parts` section, indented Part instances, scissors skip toggle, and `Objects & Parts` title.

Visual inspection caught and led directly to fixes for:
- Status bar count mismatch on imported SVG/DXF drawings (`unit_count_of` fix: `"1 shape"` → `"625 shapes"`) and Parts-only drawings (`total_object_count` includes `d.instances.len()`).
- Search clear `×` button alignment, `Mixed layers` / `Parts` count alignment with layer counts, right-side scrollbar clearance, selected-row secondary text/icon contrast in dark and light modes, and keeping placed-text labels upright.

## Follow-up items (out of scope)

- Operation enable/disable toggle (`Operation.enabled`) separate from 3D-preview `hidden_ops`.
- Optional canvas color-by-layer display mode in the Operations step.
- Broader sidebar layout restructuring (e.g., folding `Imported` into the Objects hierarchy).
