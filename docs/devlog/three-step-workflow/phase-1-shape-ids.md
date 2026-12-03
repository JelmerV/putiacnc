# Phase 1: shape ids

[Index](../README.md) · [Specification](spec.md)

Phase 1 gives every shape a stable id, so a shape keeps its identity when the shape list is reordered, and everything that points at a
shape (the selection, manual tabs, changes, live arrays) points at that id instead of a list position. The work is in progress: the core
and the GUI compile, the core test suite is green (including the golden matrix), and a number of GUI tests that were written for the old
index-based selection still fail and are listed below.

## What moved where

- `src/ids.rs` (new): the stable id module. Real ids live in `1..EXPANDED_ID`; `EXPANDED_ID` starts the range that expansion reserves for
  the synthetic shapes it makes, so a real shape can never be mistaken for an expanded one. `ProjectData::sid` is the last id handed out
  (`fresh`), and `normalize` gives every shape a unique valid id (deterministic, idempotent, never lowering the counter).
- `src/model.rs`: `LoopData.id` (the stable id, never saved in the project file) and `ProjectData.sid` (the counter).
- `src/toolpath/cache.rs`: `op_key` clears `tab_pts` and hashes the tabs of each shape by their `(u, v)`, never by a shape id, so the key
  is invariant under a shape rename or a reordering of the shape list.
- `src/arrays.rs`: expansion gives its synthetic shapes provenance-derived ids (`expanded_id`), so an expanded copy has the same id on
  every expansion.
- `src/shapes.rs`: `rotate_selection` and `mirror_selection` take `&BTreeSet<u64>`; `add_operation`, `add_inlay`, `assign_to_op` and
  `edit_operation_shapes` take a set of shape ids; `delete_shapes` returns the removed shapes' ids and drops the tabs anchored to
  them.
- `src/history.rs`: the shape-id counter `sid` is a view field: undo never lowers it and it belongs to neither undo scope.
- `src/changes.rs`, `src/deps.rs`, `src/objects.rs`, `src/selection.rs`, `src/why.rs`, `src/rest.rs`, `src/split.rs`, `src/svg.rs`: a change
  names the shapes it touches by id.
- The GUI (`gui/src/**`): the selection is `BTreeSet<u64>` of shape ids throughout. Canvas dragging, the object list, the layers, the
  text tool, clean-up, nest, array, delask, the panels and the tools all address shapes by id.

## Bugs found and fixed on the way

- `retain_operation_geometry`, `delete_shapes` and `put_plug_on_piece` removed shapes by id. A program built without `ids::normalize`
  gives every shape the default id 0, so the removal took every shape with it. The per-tool export then had no shapes at all and failed
  with "No toolpath. Op 1 has no shapes." (7 golden cases). The removal is now by list position, so shapes that share an id are not
  removed together.
- `ids::normalize` handed out ids from 1 even when the file already used higher ids, so a second run could shuffle them. It now hands out
  ids above everything in use and is idempotent.

## Tests

Green:

- `cargo test -j 2 -p putiacnc-core --lib`: 536 passed.
- `cargo test -j 2 -p putiacnc-core --test golden`: 59 passed (the 7 cases that failed on the shape removal bug pass again; no golden
  file changed).
- `cargo test -j 2 -p putiacnc-core --test history_fields`: 3 passed.
- `cargo check -j 2 --workspace --all-targets`: clean, with no clippy warnings.

Still failing (all in the GUI crate, all the same cause: the test or the code still addresses shapes by list position):

- `app::combine_app_tests`, `app::edit::duplicate_tests`, `app::gen_tests`, `app::history_tests`, `app::offset_tests` (3),
  `app::shared_geometry_tests` (3)
- `array::tests::copies_follow_a_path_and_turn_with_it`
- `canvas::draw::guide_tests`, `canvas::interaction_tests` (2)
- `commands::tests::enter_runs_the_filtered_command_before_text_edit_consumes_it`
- `delask::tests` (2), `fuzz::a_few_random_sequences_of_actions_leave_the_project_sound`
- `histui::tests::the_preview_of_a_step_lists_its_changes_and_the_shapes_it_touches`
- `text::tests` (2)

The `layers` and `objlist` tests are already migrated and pass.

## Deviations and traps

- The golden matrix needed no change, but the programmatic golden builders (`tests/golden.rs`) and `sample::fill_kind` build projects
  without `ids::normalize`, so their shapes share id 0. That is now safe (removal is by position), but a project that reaches the core
  with unset ids is still worth normalising at the boundary.
- `sid` is deliberately not restored by undo. A restored shape keeps the id it had, so ids are never handed out twice.

## Next

Finish the GUI test migration for the groups listed above, then phase 2: `Document` in the core as the only writer, with narrow
`sync_tools`/`sync_machine` and no unrestricted mutation closure.
