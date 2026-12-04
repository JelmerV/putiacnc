# Phase 2: the document in the core

[Index](../README.md) · [Specification](spec.md) · [Previous: phase 1](phase-1-shape-ids.md)

Phase 2 moves `Document` from `gui/src/app/document.rs` into the core crate (`src/document.rs`) and makes it the only writer of the
project. Its `file: ProjectFile` is private. It has no `&mut ProjectData` accessor, and `edit` and `edit_continuous` are its only
mutation closures. Every user edit in the GUI now goes through them via `App::edit` / `App::edit_continuous`, so every edit is one
undo step and nothing is left out of history. Goldens and the sample JSON are unchanged.

## What moved where

- `src/document.rs` (new): `Document` with its project, history, selection, `edit_ver`, the shared edit snapshot, path, unsaved flag
  and saved copy.
  - `edit(label, f) -> (R, Changed)`: one discrete step, named `label` or by `changes::label`. An edit that changes nothing records
    nothing and keeps `edit_ver`. After `f` it runs `ids::normalize` and `shapes::repair_refs`.
  - `edit_continuous(label, f)` / `end_continuous()`: one undo step per gesture.
    - A frame's `Changed` comes from `history::part_fingerprints` (no allocation), so a drag back towards the start is a change too
      and bumps `edit_ver`.
    - `end_continuous` drops a gesture that ended where it began. The redo list is kept and the unsaved flag goes back to what it was.
  - `undo` / `redo(scope) -> Option<Changed>`: close an open gesture first, then normalize ids (`sid` is never lowered), repair
    references and prune the selection.
  - View state, which gets no undo step, no edit version and no unsaved change: `set_active_op`, `set_hidden_ops`,
    `toggle_hidden_op`.
  - Narrow syncs from the libraries: `sync_tools`, `sync_machine`. Each bumps `edit_ver` when it changed something and marks the
    project unsaved only when asked; neither records an undo step.
  - Previews: `take_scratch` / `restore_scratch`. Scratch edit versions have bit 63 set, so no memo keyed on a real version matches
    a preview.
  - `replace(file, path)` is the load path (open, new, recovery, samples). It builds a fresh `Document::new`, but the edit version
    keeps counting up, so memos never take the new project for the old one.
  - Read accessors and the query helpers that used to live on the GUI document: `sel_locked`, `loop_locked*`, `loop_hidden`,
    `new_shape_layer`, `stamp_layer`, `pick_shape`, `unit_of`, `text_siblings`. Free `*_in(&ProjectData)` versions exist for
    use inside an edit closure.
- `src/fingerprint.rs` (new): the `Fp` hasher and a serde `Serializer` over it, so any `Serialize` value can be fingerprinted
  without allocating.
- `src/history.rs`: `drawing_eq` / `rest_eq` are public. `part_fingerprints` destructures `ProjectData` field by field (the relief
  height map and backdrop image are hashed by address and length).
- `tests/history_fields.rs` goes through `Document`. `tests/document_lint.rs` (new) reads `src/document.rs` and fails on a public
  function that returns `&mut ProjectData` / `&mut ProjectFile` or takes a closure over them, other than `edit` and
  `edit_continuous`. It also has a self-test.
- `gui/src/app/document.rs` is gone. `gui/src/app/doc_memos.rs` (new) holds `DocMemos` (`sel_memo`, `obj_count_memo`), keyed on
  `doc.edit_ver()` and the selection, plus `App::sel_info` / `App::total_object_count`.
- `gui/src/app/edit.rs`:
  - `App::edit` / `App::edit_continuous` wrap the document's and call `App::after_edit(&Changed)`, which holds what `touch()` did:
    clear fixed notes, note emptied operations, ask for a new toolpath. `after_edit` does nothing while `canvas.previewing` is set.
  - `touch()`, `bump_edit_ver()`, `run_tool`'s snapshot comparison and every `hist.record*` / `push` call are removed.
  - `after_history` re-applies the library tools and the machine with `sync_tools` / `sync_machine` (not undoable, not unsaved).
- User choices became undoable edits: `set_machine`, the post question's *Keep the project's*, a library switch, and a tool delete
  that reassigns operations. The automatic syncs use the narrow methods.
- The canvas (moves, resizes, rotates, nodes, tabs, start points), the selection bar fields and the rotate field use
  `edit_continuous`. `main.rs` calls `doc.end_continuous()` at the end of a frame when the pointer is up and no widget has keyboard
  focus. Tool windows, menus, the command palette, scenes, presets and the delete prompt use `edit`.
- The operations and project panel (`panels/project.rs`) runs its widgets through one `edit_continuous` per frame (see
  "Deviations"). The project name goes through `Document::set_name`. The eye goes through `set_hidden_ops` / `toggle_hidden_op`.
  Card selection goes through `set_active_op`.
- `gui/src/app_lint.rs`: `document_has_no_egui` is retired, since the core has no egui dependency and the compiler enforces that. In
  its place, `the_document_lives_in_the_core` fails if `gui/src/app/document.rs` comes back or the GUI defines a `struct Document`.
- Tests: GUI test fixtures that used to write `doc.project.data` directly now go through `App::edit`, or through the test-only
  `App::set_up(f)`. `set_up` builds the next `ProjectFile` and loads it with `Document::replace`, the way opening a file does, for
  fixtures that must start with an empty history.

## Bugs found and fixed on the way

- **Fixtures that pointed at missing operations or shape id 0.** Every edit now runs `repair_refs` and `ids::normalize`. A fixture
  that put shapes in operation 1 without making that operation, or selected `[0]`, now loses the link or selects nothing. The
  fixtures in `fingers`, `corners`, `text`, `canvas::handles` and `preview` make their operation and use real ids.
- **`fuzz` and view state.** Hiding an operation changes `hidden_ops`, which is view state and does not move `edit_ver`. The fuzz
  check "data changed without `edit_ver` advancing" now compares the project without its view fields (`act`, `hidden_ops`, `sid`).
- **Load and edit version.** `reset_after_load` used to bump the edit version. `Document::replace` bumps it now, and
  `memo_key_tests::clear_on_load_…` checks that a load moves it.

## Deviations and traps

- **Widgets edit the project inside a lazy continuous edit, not a copy.** The spec asks the operations panel, stock card, layers and
  objects lists to edit a copy and commit it. Cloning the panel's data every frame costs a full project clone at 5,000 shapes.
  `edit_continuous` now opens its gesture lazily instead:
  - A frame that changes nothing costs one fingerprint. It takes no snapshot and opens no gesture. The fingerprint from before the
    frame is kept per edit version (`edit_fp`, cleared by `bump` like `edit_snap`), so it is the one the last frame or undo/redo
    left.
  - The first frame that changes something opens the gesture. The state from before that frame comes from the shared
    `edit_snapshot()` when it is current, so a gesture costs at most one clone.

  The panel therefore runs its widget code (one closure) through `edit_continuous` every frame. It still has one writer and one undo
  step per gesture, and it needs no 1,300-line rewrite into copies. Test:
  `document::tests::a_continuous_frame_that_changes_nothing_opens_no_gesture`.
- A discrete button in the panel (add, remove, reorder an operation) lands in the panel's continuous edit, which `main.rs` closes at
  the end of the frame. A click is still one undo step, as before.
- `Document::replace` is used where the spec says "build a `ProjectFile` and call `Document::new`", because `replace` is `new` plus
  a monotonic edit version.
- `act` and `hidden_ops` are view state. When an edit closure changes only them (a tab-placing button setting the active
  operation), the change stays, without a step or a version bump.

## Tests and verification

Run on the PR branch after merging main (Linux 6.12, Intel i5-9500, 6 cores; builds in the ai-dev Rust image with 3 jobs).

- `cargo test --workspace --locked`: 1,195 passed, 0 failed, 15 ignored (the release perf gates), including `golden`,
  `history_fields`, `document_lint`, `docs_links`, `independence`, and in the GUI `fuzz`, `audit`, `walkthrough`, `app_lint`,
  `layout_tests`, `preview` and `memo_key_tests`.
- `cargo clippy --locked --workspace --all-targets -- -D warnings`: no warnings.
- Goldens and sample JSON: `git diff --stat main -- tests/golden tests/data examples/projects` is empty.
- `app_lint`'s `&mut App` allowlist is unchanged against main.
- CLI flow: `putia-gcode` on every `tests/data/*.project.json` and `examples/projects/*.project.json` exits 0. The only `note:`
  lines are the expected ones (the old tab anchors in `old_tab_anchors`, the relief detail-tool share, G2/G3 arcs on the TX-35,
  V-bit walls and V-carve depth limits).
- `--release` perf (`cargo test -p putiacnc-gui --release frame_times_2d_at_scale -- --ignored --nocapture`), 5,000 shapes /
  505,000 moves, medians of 3:

  | | at rest | updating | all selected |
  |---|---|---|---|
  | main (phase 1 + #53/#54) | 11.8 ms | 11.4 ms | 12.6 ms |
  | branch before the fix below | 14.1 ms | 13.7 ms | 15.6 ms |
  | branch | 12.1 ms | 11.4 ms | 12.9 ms |
  | interleaved rerun, main / branch | 13.3 / 9.3 ms | 12.0 / 10.6 ms | 13.8 / 12.8 ms |

  The first branch run missed the `max(5%, 1.0 ms)` budget by 1.3 to 2.0 ms. The breakdown put it in the left panel (0.3 → 1.8 ms)
  and the objects list (0.1 → 1.4 ms): both run through `edit_continuous` every frame, and each call fingerprinted the whole project
  twice. Two fixes, both in the core:
  - `Document` keeps the fingerprints per edit version, so a frame hashes the project once
    (`the_kept_fingerprint_follows_every_kind_of_change` checks it after edits, syncs, undo, redo, view changes, scratch and
    replace).
  - `Fp` hashes into four lanes that take the words in turn, so neighbouring multiplies run in parallel
    (`the_order_of_words_counts_in_every_lane`).

  After that, left is 0.7 ms and the objects list 0.4 ms, and all three medians are within budget of main. Single runs on this host
  vary by 2 to 4 ms (tessellation and `updating` jitter), so the table gives medians of three.
- 20-frame continuous drag on 5,000 shapes through `Document::edit_continuous` (`a_5000_shape_drag_is_one_snapshot_and_one_undo_step`,
  release): 24.5 ms in all, one retained snapshot, one undo step.
- Screenshot sweep (`scripts/shot-sweep.py`, quick, 66 states): baseline taken with the main binary, then the
  branch: no problems in the pictures, and one state over 0.3 % (`dialog-test-post` at 1354x640, 0.4 %), where the only difference
  is the random `/tmp/tmp.*` folder of the test machine in the dialog text. Otherwise identical.

## Next

Phase 3: the three-step shell and the action list.
