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

## PR #75 stabilization

Layer moves from the Objects and canvas menus and the Objects drag-and-drop use the same validation. A move requires an entire visible, unlocked selection unit and a visible, unlocked destination. The import lock applies to every contour from that import. Cross-layer grouping uses the same rules in its existing destination dialog. Removing a layer relocates its contents to the first layer, so a lock on the contents or either layer blocks the removal. A hidden layer can still be removed.

The dialogs show each affected operation and the number of machining shapes it gains or loses before applying the edit. The comparison uses the cutting expansion, so direct assignments, layer assignments, Linked Parts, repeated copies and skipped instances follow the same rules as export. Moving, grouping or removing the layer is one history step, and shape IDs stay with the geometry. Export includes hidden-object and hidden-layer warnings for layer-assigned paths, including those from placed Parts.

Shift-click tracks the anchor by object or Part ID. If the anchor disappears from the current view, the clicked row starts a new range. Hiding a layer deselects any complete mixed-layer selection unit that touches it. An external Rename opens the Objects section, expands the target's container and scrolls the target into view. It clears an incompatible search. An instance-only match keeps the parent Part visible as context and excludes unrelated siblings.

The Objects total counts each drawing selection unit once and each placed instance once. Layer totals count only drawing units in that layer, and mixed-layer units have their own total. The Parts section counts Part definitions represented by the displayed rows, and each Part lists its number of placements. An instance counts whether visible or hidden and whether it is cut or skipped.

The document-derived index is reused across search and expansion changes. It shares a selection-unit index across all rows so placed text and user groups can be resolved without rescanning the drawing for each one. The layer, object and section headers have separate renderers.

### Verification

- Reproduced the undocumented scene variable and missing bundled glyph at PR head `8c9f774`. Regression tests on that head also failed for locked unit movement, instance-only search, hidden layer assignments, the filtered Shift anchor, offscreen rename, mixed-group deselection and grouping before machining review. The event tests send pointer and keyboard input through egui.
- Built the desktop binary and inspected ten native Xvfb captures at 1500×900. Both themes covered a single layer, a 24-layer project with a search active, a mixed-layer group with long layer and object names, Linked Parts, and a 1,200-contour fixture with SVG import metadata. The large fixture was loaded as a saved project. The import dialog itself was outside the visual pass.
- Exported a real project with the CLI, then exported the same geometry assigned by layer with both kinds of hidden geometry. The second G-code header showed both warnings. The machine instructions compared byte for byte.
- Synchronized the PR branch with `main` at `4febc25` to resolve the icon and locale conflicts and restore pull request CI. Both icon sets and the alphabetical catalog order from `main` are retained.
- A follow-up GUI regression reproduced a false empty-operation notice after a confirmed move. The notice now checks effective assignments for drawing geometry and Parts with at least one cut placement. The move test verifies that only the losing operation is reported as empty.
- `cargo test --locked --workspace --doc` and `cargo clippy --locked --workspace --all-targets -- -D warnings` passed. `cargo fmt --all -- --check` still reports repository-wide formatting differences, including in unchanged files. The starting PR head reported the same baseline formatting issue.
- GitHub Actions passed Linux unit, integration, and doc tests, Clippy, and the Windows CLI and GUI smoke checks. The local golden matrix also matched all existing snapshots. The PR contains no golden fixture changes relative to `main`. [GitHub Actions run 189](https://github.com/JelmerV/putiacnc/actions/runs/47497155763)
- A separate dark-theme capture of the `#2` search showed the parent Part with only the matching instance below it.
- In the local `cargo test --locked --workspace --all-targets` run, the updater test hit a sandbox permission error binding its loopback server. The same test passed on a retry with loopback access. The GitHub Actions run completed the workspace checks with no failures.
