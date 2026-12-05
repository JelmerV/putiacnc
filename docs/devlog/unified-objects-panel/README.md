# Devlog: Unified Objects panel

Merges the separate **Layers** and **Objects** sections in the left sidebar into one compact, virtualized hierarchical **Objects** panel, while fixing object-count, SVG/DXF import naming, cross-layer grouping, and hidden-object export warning bugs.

[Spec](spec.md) · phases: the table below.

| Phase | What it did | PR | Gate | Status |
|---|---|---|---|---|
| [1: Core tree model and bug fixes](phase-1-core.md) | Flat-virtualizable `objects::Tree`, explicit cross-layer group API, `object_count`/`unit_count_of` & import naming fixes, hidden-object export warning | | Core tests, `tests/layers.rs`, golden unchanged | done |
| [2: Unified Objects panel](phase-2-gui.md) | Expandable layer/object tree in left panel, distinct active-layer indicator, geometry icons, drag-and-drop, context menus, cross-layer group dialog, screenshot verification | | Workspace tests, `disabled_lint`, `i18n`, perf check, visual screenshot review | done |

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 2026-12-04 | Spec | Never silently reassign layers on cross-layer grouping; require explicit destination layer | Prevents silent side effects, especially with future layer-based operations (`three-step-workflow` Phase 11) |
| 2026-12-04 | Spec | Represent legacy mixed-layer groups explicitly in a `Mixed layers` bucket | Avoids silently assigning mixed groups to their first shape's layer while letting users resolve them cleanly |
| 2026-12-04 | Spec | Active drawing layer uses left accent bar + small pen icon instead of blue selection fill or permanent footer bar | Visually distinct from object selection with minimal chrome |
| 2026-12-04 | Spec | Keep double-click = Rename for both layers and objects; put Select-all and Delete in context menu | Consistent muscle memory and less horizontal clutter |

## Where the code lives

| Path | What |
|---|---|
| `src/objects.rs` | `RowKind`, `LayerRef`, `TreeItem`, `Tree`, `tree()`, `move_to_layer()`, `select_layer()`, `delete_layer()`, search & naming |
| `src/selection.rs` | `group_layers()`, `group_on_layer()`, refusing silent cross-layer `group()` |
| `src/model.rs` | `ProjectData::object_count` deduplicating `ug` |
| `src/summary.rs` | Export warning for individually hidden objects (`Hidden objects`) |
| `gui/src/objlist.rs` | Unified virtualized Objects tree, drag-and-drop, context menus, search, active-layer indicator |
| `gui/src/groupask.rs` | Destination-layer prompt when grouping shapes across multiple layers |
| `gui/src/layers.rs` | Shared layer helpers and layer behavior tests |
| `gui/src/icons.rs` | Geometry icons for object rows |
