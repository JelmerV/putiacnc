# Phase 1: Core tree model and bug fixes

[Index](README.md) · [Spec](spec.md) · next: [Phase 2](phase-2-gui.md)

Built the flat-virtualizable hierarchical tree model in `src/objects.rs`, enforced explicit destination layers for cross-layer grouping in `src/selection.rs`, fixed selectable unit counting across imported geometry and user groups in `src/model.rs`, and closed the export warning gap for individually hidden objects in `src/summary.rs`.

## What changed

- **`src/objects.rs`:**
  - Added `RowKind` (typed geometry/unit kind for UI icons independent of translations) and `LayerRef` (`Single(i64)` / `Mixed(Vec<i64>)`) so legacy/hand-edited cross-layer groups are never silently collapsed to their first shape's layer.
  - Added `TreeItem` (`Layer`, `MixedHeader`, `Object`) and `Tree` built by `objects::tree(d, query, collapsed_layers)` — auto-expanding matching layers during search while leaving `collapsed_layers` untouched so clearing search restores prior expansion state.
  - Added core mutations/queries: `objects::move_to_layer` (expands via `selection::unit_of`), `objects::select_layer` (whole units, skipping hidden), `objects::delete_layer` (refuses Layer 0, moves shapes to Layer 0, resets `active_layer`), and `objects::layer_object_count`.
  - Fixed SVG/DXF import shape rows so individual contours keep their geometry kind and numbering instead of labeling every shape `"<file> · Import of 1"`, while remaining searchable by import filename in `row_matches`.
  - Fixed `row_matches` to search every layer of a `Mixed` group.
- **`src/selection.rs`:**
  - Added `selection::group_layers(d, sel)` and `selection::group_on_layer(d, sel, layer_id)`.
  - `selection::group` now refuses silent layer reassignment (returns `None` when shapes span multiple layers), keeping single-layer grouping immediate and zero-friction.
- **`src/model.rs`:**
  - Updated `ProjectData::object_count` to deduplicate user groups (`l.ug`).
  - Added `ProjectData::unit_count_of` (deduplicating placed text and user groups while counting individual SVG/DXF import contours individually, matching `objects::rows`) and wired it into `src/deps.rs`.
- **`src/summary.rs`:**
  - Added the `"Hidden objects"` export warning row when operations cut shapes hidden via `LoopData::hide` on a visible layer, alongside the existing `"Hidden layers"` warning.

## Tests added

- `src/objects.rs`: `imported_svg_shapes_keep_geometry_kind_and_remain_searchable_by_filename`, `tree_groups_objects_by_layer_respects_collapse_and_auto_expands_on_search`, `mixed_layer_legacy_groups_are_not_silently_assigned_and_move_whole_unit`, `select_layer_and_delete_layer_preserve_units_and_skip_hidden`.
- `src/selection.rs`: `grouping_across_layers_requires_explicit_destination_layer`.
- `tests/layers.rs`: `an_individually_hidden_object_is_still_cut_and_warned`.
