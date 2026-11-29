# Phase 2 — names, history, intent and feedback

[index](README.md) · [spec](spec.md) · previous: [phase 1](phase-1-workflow.md)

Ten more usability improvements, one commit each, on top of phase 1 (PR #13): shapes get names and an object list, undo steps get
names and a preview, several operations are edited together, the start of a profile is dragged along its outline, greyed-out controls
say why, each project reopens with its workspace, operations show whether they still match their preset, deleting asks which operations
lose geometry, out-of-date toolpaths are marked as updating, and the design is compared with its last saved version. The gate: the
workspace tests and Clippy with warnings denied, the golden G-code unchanged, the CLI on real projects, and each window looked at in the
app with `scripts/shot.sh`.

## The ten commits

| # | Commit | What the user gets | Core (tested) | Window |
|---|---|---|---|---|
| 1 | b3a86d4 | Names for shapes ("Outer edge"); an Objects section that finds, selects, hides and locks them; F2 / Rename… | `objects` | `objlist.rs`, name field in the selection bar |
| 2 | 1ee874a | Every undo step named ("Resize rectangle", "Detach from Pocket"); Edit → History… (Ctrl+H) previews what going back changes | `changes`, `history` labels | `histui.rs`, Edit menu, toolbar tips |
| 3 | 6ef7dcb | Ctrl/Shift+click operation headers; their shared settings in one card, "Mixed" where they differ | `multiop` | `multiopui.rs` |
| 4 | 232611b | A start marker on a profile's shape, dragged along the outline; entry and travel previewed | `LoopData::start`, `shapes::point_at_fraction`, `toolpath::apply_starts` | `startpt.rs` |
| 5 | 013eac3 | Every greyed-out control explains why ("Select a closed outline", "Choose a compatible cutter") | `why` | `widgets::why_ui`, `icon_button_why`, `item_why`, `disabled_lint.rs` |
| 6 | 8ad96d8 | A project reopens with its view, split, folded cards, visibility and tab | `workspace` | `wsui.rs` |
| 7 | 6aa3f1b | "Matches preset" / "Changed from preset: depth" with Reapply, Update, Unlink | `op_presets::status`, `reapply`, `update_from` | `presetui::status_line` |
| 8 | 18ed44e | Before deleting used geometry: which operations lose it, with "Detach from this operation" | `deps` | `delask.rs` |
| 9 | a4d1045 | Only the operations an edit touched are drawn grey while the new toolpath is worked out, with a badge | `stale` | canvas, status bar |
| 10 | b4cd9c7 | File → Compare with saved…: moved shapes, depths, cutters, reordering | `changes::diff`, `summary` | `compareui.rs` |

![The object list](screenshots/phase-2/1-object-list.png)

## Decisions and deviations

- **Built on phase 1, not beside it.** The request said these ten "started in different commits under pr13". They had not: PR #13
  holds a different ten (Used-by chips, hover links, cut cues, guides, drag order, presets, save status, command palette, export review,
  numeric Escape). This branch starts from #13's head because items 7, 8 and 5 extend its presets, Used-by detach and command palette.
- **Names and flags live on the shape** (`LoopData::name`, `hide`, `lock`), written only when set, so old projects save byte for byte. The
  eye and lock feed the existing `shape_hidden` / `shape_locked`, so every rule that respects a hidden or locked layer respects a hidden
  or locked object (not drawn, not picked, not moved; still cut). A group or placed text is one row; its name sits on its first shape.
- **Undo names are worked out, not typed at 78 call sites.** `changes::label` names a step from the change itself when it is
  classified; commands whose change alone would read vaguely (mirror, offset, align, import...) give their own name with
  `History::record_named`. The same `changes::diff` serves the History preview and the comparison with the saved file.
- **Shapes have no stable id**, so `changes::match_shapes` aligns the two lists (equal shapes first, then an edit-distance alignment of
  the rest, by position when the lists are too long to align). Operations and cutters are matched by id.
- **A start point is a fraction of the way round the outline**, not a position, so it survives moving, sizing, turning and mirroring.
  The generator turns each outside/inside/on-line ring to begin at the point nearest a start point within 1.5 tool radii (+ stock to
  leave + 2 mm), in either cut direction. Pockets ignore start points (their rings are ordered and entered by the clearing logic).
- **Disabled reasons are enforced by a test.** egui never shows `on_disabled_hover_text` on an `add_enabled_ui` block (its response is
  the enabled parent's), so two of phase 1's reasons never appeared; `widgets::why_ui` shows them. `disabled_lint.rs` reads the window
  code and fails on any control that can be greyed out without a reason; it found 67.
- **The workspace is the user's, not the design's**: `workspaces.json` in the settings folder, keyed by the project's full path, the 40
  used last. Project files and G-code are untouched. It is written after two seconds without change, and at once before another project
  opens, after saving and when the window closes.
- **The preset link is a name in `OpParams::preset`** rather than a field on `Operation` (112 struct literals). It is excluded from the
  match check and from "out of date"; a new operation never inherits it from the one it copies its settings from.
- **"Last saved version" is the project as it stood at the last open or save**, kept in memory (`App::saved_data`), not the file on
  disk: the app adds tools and machine data when it loads a file, and comparing with the raw file would report those as changes. A file
  changed on disk by another program is therefore not seen.
- **Out-of-date toolpaths per operation.** The app now keeps the project each toolpath was made from; `stale::stale_ops` compares it with
  the project now. This also fixed the 2D colours and hover of a toolpath drawn after operations were reordered.

## Gate and what was run

- `cargo test --workspace --no-fail-fast`: 979 passed, 0 failed, 12 ignored (the same 12 as before).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. It needed two fixes to code from phase 1 that this toolchain flags
  (a `drop` of a closure in a widgets test; items after a test module in `hoverlink.rs`) and one of mine (in a separate commit).
- Golden G-code: `cargo test --test golden` 42 passed; `git diff ed7ba05 -- tests/golden tests/data` is empty.
- CLI: `putia-gcode` on `tests/data/two_ops_toolchange`, `outside_holes`, `examples/projects/oval-sign` and
  `docs/screenshot-projects/sign-mm` writes byte-identical G-code before (ed7ba05) and after this phase (exit 0, 482 lines, 5594.2 mm,
  8.5 min for the first). The sign with a start point at 0.71 of the outline: the entry moves to X21.534 Y21.002 (it was X204.413
  Y13.418), the cutting length stays 15995.0 mm, and the independent reader (`verify::trace`) finds no hazard (`tests/start_points.rs`).
- In the app (`scripts/shot.sh`, 1500×900), each picture opened and checked: the object list and the name in the selection bar; the
  History window with its preview (moved shape emphasised, its old place dashed); the multi-operation card with "Mixed"; the start
  marker with the generated start following it; a restored workspace (split stacked, G-code tab, sections folded, rapids on); the preset
  line "Changed from preset Outline 18 mm: depth"; the delete question naming two operations; the grey updating pocket with its badge;
  the comparison with the saved file.

![History preview](screenshots/phase-2/2-history-preview.png)
![Several operations](screenshots/phase-2/3-multi-operation.png)
![Start marker](screenshots/phase-2/4-start-marker.png)
![Delete question](screenshots/phase-2/8-delete-question.png)
![Updating](screenshots/phase-2/9-updating.png)
![Comparison](screenshots/phase-2/10-compare.png)

## Tests added

Core: `objects::tests` (4), `changes::tests` (8), `history` labels (1), `multiop::tests` (4), `shapes::start_tests`,
`tests/start_points.rs` (2), `why::tests` (2), `workspace::tests` (3), `op_presets` status/reapply/update and no inherited link (2),
`deps::tests`, `stale::tests`. App: `objlist` (2), `histui`, `multiopui` (2), `startpt` (2), `disabled_lint` (3: the lint, its own
cases, and a reason really appearing over a greyed-out block and button), `wsui`, `delask` (2), `gen_tests::while_a_new_toolpath…`,
`compareui`.

Screenshot switches added: `PUTIACNC_SHOW_HISTORY` (`=demo` makes three named steps), `PUTIACNC_HISTORY_HOVER=n`,
`PUTIACNC_DEMO_EDITS`, `PUTIACNC_OP_SEL=1,2`, `PUTIACNC_DELETE_ASK`, `PUTIACNC_STALE_DEMO=k`, `PUTIACNC_SHOW_COMPARE`.

## Open problems

- The new interface texts fall back to English: `locales/it.json` has 389 of 2393 texts to translate (63 of 2070 at phase 1's head; phase 1 had not run `putia-i18n extract`, so its own new texts are among the 326 added).
- Not captured in a picture: a hover tooltip of a greyed-out control (`shot.sh` cannot hover; the `disabled_lint` test checks it), the
  start marker while dragged (the entry preview), and History/compare hover on a real pointer (the `PUTIACNC_HISTORY_HOVER` switch
  shows the same preview).
- Deleting an imported drawing from the Imported section still deletes without the question (it removes the drawing as a whole).
- The 3D preview has no "updating" mark of its own; the 2D view, the status bar and the operation cards show it.
- Start points apply to profiles only; a pocket's entry is still chosen by the clearing logic.

## Traps for the next phase

- `add_enabled_ui(...).response.on_disabled_hover_text(...)` compiles and does nothing. Use `widgets::why_ui`; the lint enforces it.
- A test that presses Del now meets the delete question when operations use the shapes; call `delete_selection` to delete on purpose.
- `Move::op` indexes the operations of the project the toolpath was made from (`App::out_from`), which may differ from the list now.
