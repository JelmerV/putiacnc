# Phase 6: mirror-copy

[Index](README.md) · [Specification](spec.md) · [Previous: phase 5](phase-5-cards.md)

**Status: done, on branch `feat/three-step-phase6`, in review.**

A mirrored copy of the selection, placed beside it, in one step: Modify → Mirror → *Copy left to right* / *Copy top to bottom*, the
same two rows in the right-click menu's Mirror submenu, and the command palette ("Mirror-copy horizontally" / "vertically").

## What changed

- **`shapes::mirror_copy_selection(d, sel, left_right, gap) -> Vec<u64>`** (core):
  - The mirror line lies `gap / 2` beyond the selection's right edge (left to right) or top edge (top to bottom). So the copy sits
    `gap` mm from the original, never overlaps it, and lines up with it along the other axis.
  - The copies get fresh ids (`ids::fresh`). They keep their operations (`ops`), layer and finger-joint link. Grouped shapes make a
    group of their own (`GroupCopies`, which also clears `arr`).
  - Start points follow through `mirror_x` / `mirror_y`, which already measure them again after a mirror (phase 0).
  - Manual tabs are copied to the copy's id with `u → 1 − u` (left to right) or `v → 1 − v` (top to bottom), as
    `arrays::push_copies` does for the mirrored cells of an array.
  - A locked or empty selection makes nothing (`why::editable`). The ids it returns become the selection.
- **The gap** is the Array tool's last spacing: `gap_x` left to right, `gap_y` top to bottom (5 mm until the Array tool is used).
- **Actions** `MirrorCopyX` and `MirrorCopyY` (`gui/src/app/actions.rs`) are greyed out with `why::editable`'s reason, in any step,
  like Duplicate. `App::mirror_copy_selection` makes one undo step ("Mirror-copy left to right" / "top to bottom").

## Decisions taken in the phase

| Decision | Why |
|---|---|
| A mirrored copy of a placed text is loose shapes (no `TextSpec` group) | Its letters read backwards, which the text settings cannot say: editing the copied text would rebuild it unmirrored. Duplicate still copies a text as a text |
| The actions sit in the existing Mirror submenus, under a separator | One place for mirroring. The flat Modify menu stays as it is |
| `editable_why` (the core reason) instead of the GUI's own `free_why` | The rule lives in the core; both say the same thing |

## Tests

- `shapes::mirror_copy_tests` (unit), in both directions:
  - the copies' ids are fresh and unique, and they become the result;
  - they sit `gap` from the original, aligned with it;
  - every point has its mirror image;
  - the start point is the mirror image of the original's;
  - operations and layer are kept, and the copies make a new group of their own;
  - the tabs are flipped across the mirror, and the original keeps its own;
  - a locked or empty selection makes nothing;
  - a mirrored text is loose shapes.
- `tests/mirror_copy.rs` (simulation). An L-shaped profile with two manual tabs and a start point is generated alone, then its
  mirror copy alone (the original deleted), in both directions. Both programs pass `verify`. The cutting points of the copy are the
  mirror images of the original's within 0.05 mm, at the same depths. The corner arcs are split into segments from the end the tool
  starts at, and climb milling runs the copy the other way round, so their in-between points differ by up to 0.03 mm. Every
  simulated point cut to full depth in the original is cut to depth at its mirror image. Moving the mirror line by 0.5 mm fails the
  test, so it is not vacuous.
- `app::edit::duplicate_tests::mirror_copy_places_the_copy_at_the_array_spacing_selects_it_and_undoes_in_one_step` (GUI):
  - the action uses the Array tool's gap and selects the copy;
  - one Undo removes the copy;
  - on a locked shape the action is greyed out and does nothing.

## Verification

- `cargo clippy --locked --workspace --all-targets -- -D warnings`: clean.
- `cargo test --locked --workspace --no-fail-fast`: 1238 passed, 0 failed, 15 ignored (the dialog audit, `layout_tests`, the action
  list tests and the i18n template check included).
- Goldens: `git diff --stat origin/main -- tests/golden tests/data examples/projects` is empty.
- Screenshot (`scripts/shot.sh`, Design step, everything selected, right-click menu open on its Mirror submenu): the submenu shows
  *Left to right*, *Top to bottom*, *Copy left to right* and *Copy top to bottom*.

## Open problems carried forward

None.
