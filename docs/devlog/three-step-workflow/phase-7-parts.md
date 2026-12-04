# Phase 7: core Parts and one expansion

[Index](README.md) · [Specification](spec.md) · [Previous: phase 6](phase-6-mirror-copy.md)

**Status: done, on branch `feat/three-step-phase7` (stacked on phase 6, #63), in review.**

Linked Parts exist in the core. A Part is a set of shapes defined once, in its own coordinates. Instances place it on the stock:
moved, turned, mirrored, skipped or hidden. Live arrays and Parts go through one expansion, with a separate entry point for cutting
and for drawing. The strategies, the posts and the readers never see a Part: they get plain shapes, so a Part cuts exactly as its
shapes would. There is no user interface for Parts yet (phase 8). A project that holds Parts opens, draws its instances as live
copies and exports.

## What changed

- **Model** (`src/model.rs`):
  - `PartDef { id, name, loops, groups, tabs }`, `PartTabPt { op, s, x, y }` (a manual tab in the Part's own millimetres) and
    `PartInstance { id, part, name, x, y, rot_deg, mirror, arr, hide, skip, lock }`.
  - `ProjectData.parts` and `.instances` are omitted from the JSON when empty, so projects without Parts write the same JSON.
  - Both are drawing fields in `history.rs` (fingerprinted, restored, and in `tests/history_fields.rs`).
- **Ids** (`src/ids.rs`): Parts, their shapes and instances share the shape id space. `normalize` covers them all (it renumbers `0`,
  ids at or above `EXPANDED_ID` and repeats, and keeps `sid` below `EXPANDED_ID`), and so does `fresh`. `all_ids` lists every id;
  `Document` prunes the selection against it after undo and redo.
- **`src/parts.rs`**:
  - Transforms: `to_world` / `to_local` (mirror first, then the turn, then the move), `canonical_rot`, `quarter_turn`.
  - `shape_world(inst, l)`, a Part shape as it is placed:
    - it reverses a closed loop under a mirror, so a profile keeps its climb or conventional direction;
    - it measures the start point again on the placed loop;
    - it keeps the rounded-corner and ellipse data only for quarter turns.
  - `make_part(d, sel, name)`:
    - the Part's origin is the centre of the selection's box, rounded to a micrometre;
    - manual tabs become `PartTabPt`s;
    - a group moves into the Part;
    - a text's path is shifted into the Part's coordinates;
    - the selection is replaced by one instance at the same place, so nothing moves and the G-code stays the same.
  - `duplicate_instance`, `mirror_instances`, `mirror_copy_instances` and `make_unique`. `make_unique` gives an instance its own copy
    of the Part (named "… (copy)", with fresh ids and its tabs remapped).
  - `break_into_shapes(d, inst)`:
    - the instance's placed shapes become top-level shapes with fresh ids;
    - groups are copied with fresh ids;
    - the Part's tabs come along only for operations with manual tabs;
    - a text stays a text on an unmirrored instance (its path moved). On a mirrored one it becomes plain outlines, as in phase 6;
    - a Part left with no instance is removed (`cleanup_orphans`).
  - `repair_refs`, called by `shapes::repair_refs`: drops instances of a missing Part, operations that are gone and tabs of shapes
    that no longer use their operation, then removes orphan Parts.
  - `inlay_conflicts` and `inlay_refused` (see Inlays below).
- **`src/expand.rs`**, one expansion with two entry points:
  - **`for_cutting`** (and `cutting`, without provenance): array copies of shapes, the shapes of every instance (real instances
    first, then array copies of instances), and the Part tabs (only for operations with `tabs` on and manual `tab_pts`; for an
    automatic-tab operation the Part's manual tabs are not added).
    - A skipped instance, and every array copy of one, makes no shape and no tab. A hidden instance is cut.
    - The result has no `arrays`, `parts` or `instances` left, so expanding twice is expanding once.
    - A project with none of them comes back borrowed and unchanged.
  - **`for_display`**: only the synthetic shapes (array copies and instance shapes), each with a `ShapeRef { shape, instance, cell,
    skipped }`. A skipped instance is included and marked; a hidden instance, shape or layer is left out.
  - **Expanded ids** come from a hash of `(instance or 0, array or 0, column, row, source shape)` with `EXPANDED_ID` set. With no
    instance the hash is the old array hash, so every array id, cache key and golden stays as it was.
  - A live array may hold shapes and instances together. Its pitch and mirror centre use their joint box (`originals_bbox`).
- **Callers moved to the expansion.** `arrays::expand` and `arrays::copies` are gone. Their users call `expand::cutting` or
  `expand::for_display`:
  - core: `toolpath/mod.rs`, `toolpath/cache.rs`, `checks.rs`, `pieces.rs`, `stale.rs`, `setupsheet.rs`, `shapes::add_inlay` and
    `put_plug_on_piece`;
  - GUI: `preview.rs` and the canvas.

  `arrays::flatten` turns array copies of instances into real instances. `arrays::remove` and `prune` know instances.
- **Inlays.** A plug is made for one placement of its pocket, so:
  - On a Part with one cut instance, the pocket is the Part's. The plug is a top-level shape built from the instance's placed pocket,
    beside it, and `put_plug_on_piece` rebuilds it from there (`shapes::pocket_shapes`).
  - On a Part with more than one cut instance, or on an original of a live array with more than one cell, generation and
    `pieces::generate_parts` stop with a message naming the operation and the Part or array, and the way out (Break into shapes,
    Flatten). `why::add_operation` greys the Inlay buttons with the same reason.
- **Selection** (`src/selection.rs`): `SelItem { Shape, Instance, PartShape { part, shape } }`, worked out from an id (`item`,
  `items`).
- **Labels, warnings, objects:**
  - `changes::label` names the steps: "Make Part", "Break into shapes", "Edit part Bracket", "Place Bracket #4", "Move …",
    "Delete …", "Skip cutting …" and "Cut …".
  - `deps::instance_impact` says what deleting instances takes from each operation ("loses 1 instance (2 remain)", "loses the part
    Bracket").
  - `objects::instance_label` gives an instance's name, else its Part's name, numbered when the Part is placed more than once.
  - `why::picked` sees Part shapes.
- **The canvas** draws instance shapes like live array copies (dashed and muted, from `for_display`). A skipped instance is drawn
  fainter. Picking, highlighting and editing instances come in phases 8 and 9.
- **Fixture** `tests/data/parts.project.json`:
  - Part "Bracket": an outline with a manual-tab profile (two `PartTabPt`s), a pocket and two drilled holes;
  - instances: as drawn, turned 90° and mirrored;
  - the first instance also sits in a live 1 × 2 grid, so there are four placements.

## Decisions taken in the phase

| Decision | Why |
|---|---|
| `Document` keeps its selection as `BTreeSet<u64>`; `SelItem` is derived from the id (the spec has `BTreeSet<SelItem>`) | Ids are unique across shapes, Part shapes and instances (`ids::normalize`), so the id alone says which kind it is. Changing the set's type would touch every selection user in the GUI for no information gained. Phase 8 can switch if the Part edit mode needs it |
| `for_display` returns only the synthetic shapes, not the top-level ones | The canvas already draws the top-level shapes with their handles. The synthetic ones join its existing live-copy pass |
| Text on a mirrored instance becomes plain outlines when the instance is broken into shapes | The same rule as phase 6: a mirrored text reads backwards, which `TextSpec` cannot say |
| A Part's manual tabs apply only to operations with manual tabs; an automatic-tab operation spaces its own | The rule of the spec. A Part tab on an automatic-tab operation would be lost or doubled |
| The cache-reuse test puts Part B's operation first | A plan is cached per start point. An operation after one whose cuts change starts somewhere else, so its plan is redone by design. Its `op_key` and its prepared shapes are reused either way |
| `checks::drawing` gets no "every instance skipped" finding yet | Nothing can skip an instance before the phase 8 interface. It belongs with the Skip cutting control |

## Tests

- `src/parts.rs`:
  - the transforms round-trip, the mirror placement, winding and start point under a mirror, rounded corners kept only on quarter
    turns;
  - `make_part` moves the shapes into the Part and keeps their ids and operations, and its tabs become `PartTabPt`s;
  - duplicate, mirror-copy and make unique;
  - `break_into_shapes`, with groups, texts and tabs;
  - `repair_refs`;
  - the inlay rules.
- `src/expand.rs`:
  - placement with tabs, and stable saved ids;
  - idempotence;
  - skip and hide for cutting and display;
  - automatic-tab operations take no Part tabs;
  - a grid of an instance cuts as hand-placed instances, and a grid of a shape and an instance together lays both out about
    their joint box;
  - ids stay when an instance is added.
- `src/selection.rs`: `SelItem` for each kind.
- **`tests/parts.rs`** (integration):
  - the fixture cuts line for line as its instances broken into shapes, `verify` finds no hazard, and each operation cuts four
    placements;
  - every cut point of the mirrored instance lies on a cut of the normal one, mirrored, and the other way round (profile, pocket and
    pecks);
  - on a Part B with its own manual-tab operation, adding, moving, skipping or deleting an instance of Part A keeps the operation's
    `op_key`, and `generate_cached` reuses its prepared and planned entries;
  - Make Part, then Break into shapes, on shapes with manual tabs, undone and redone through `Document` under `Scope::Drawing` and
    `Scope::All`: one step each, no tab lost, no orphan Part, no doubled shape;
  - ids `0`, `EXPANDED_ID`, `u64::MAX` and repeats on Parts, Part shapes, instances and `sid` load as unique ids below
    `EXPANDED_ID`;
  - inlay on a one-instance turned Part: the plug sits beside the placed instance and rebuilds onto a piece. A second instance makes
    the button greyed out and the export fail with the Part's name;
  - step labels and `deps::instance_impact`.
- `tests/independence.rs`: the strategies, the dress-ups, the posts, `verify`, `replay`, `crosscheck` and `moves` may not reach
  `parts`, `arrays` or `expand`.
- `tests/history_fields.rs`: `parts` and `instances` are drawing fields.
- New golden case **`parts`** (`tests/golden/parts/`, all five dialects, with and without per-tool files). Its notes are empty, so
  the read-back and the cross-check generation runs on every output pass.

## Verification

- `cargo clippy --locked --workspace --all-targets -- -D warnings`: clean.
- `cargo test --locked --workspace --no-fail-fast`: 1262 passed, 15 ignored, 1 failed: `tests/hostile.rs`, seed 134. The new
  fixture in `tests/data/` shifts which project each seed picks, and seed 134 now sets `dSo = 1e300` on `relief-ledges`. That
  overflowed `relief::detail_lines` (`j + step_cells`), a bug that was already there. `finish_lines` had the same flaw, with
  `usize::MAX as i64` going negative, which would loop forever. Both now saturate and stop at the last row. A unit test
  (`a_step_wider_than_the_field_cuts_the_first_and_last_rows_only`) covers them, and `hostile_values_in_sample_projects` passes.
- Goldens: `cargo test --test golden` (60 cases) passes, and `git diff --stat origin/main -- tests/golden tests/data` shows only the
  new `tests/golden/parts/` and `tests/data/parts.project.json`. Every existing snapshot is byte-identical.
- CLI: `putia-gcode tests/data/parts.project.json` exits 0 with no `note:` line (801 lines, 3383.8 mm of cutting, 3.2 min).
  Operation 1 has two passes for each of the four placements.
- Screenshots (`scripts/shot.sh` on the fixture):
  - Design: the four placements drawn dashed: the grid pair, the turned one and the mirrored one, with the pocket on the mirrored
    side.
  - Operations: the profiles with their tabs, the pockets and the holes cut on every placement, the start-point arrows running the
    mirrored profile in the climb direction.

  The first Design shot showed "Operation 1 has no shapes" for all three operations: `checks::drawing` counted top-level shapes
  only. It now reads `expand::cutting`, tested by `design_counts_the_shapes_of_placed_parts_as_shapes_of_their_operations`.

## Open problems carried forward

- No interface for Parts yet: Make Part, the Objects & Parts list, Skip cutting and the edit mode are phase 8. Picking an instance
  on the canvas, and tabs and start points on placed instances, are phase 9.
- The "every instance skipped" drawing check waits for the Skip cutting control (phase 8).
- The operation cards count top-level shapes and tabs only ("0 shapes", "0 tabs" for an operation on a Part): phase 9, with the
  picking of Part features.
