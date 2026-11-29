# Intuitive editing walkthrough

1. Select an outline. In **Used by**, open an operation, add another existing operation, then detach one. Check only that link changes, the drawing still has one outline, and undo restores the link. Mixed selections show `(some)` where appropriate.

2. Hover operation headers and outline edges. Related geometry, paths and operation cards are emphasised, including every link of a shared outline. Move away and check emphasis disappears without changing selection, Solo, or the project.

3. Select an operation’s outline. Direction arrows and a labelled start point follow the actual generated cut, with its cut side and climb/conventional setting. Toggle them from View. Verify rapid/plunge moves get no arrows and repeated passes do not flood the view.

4. Drag a selected shape past the edges and centres of another. Object snapping aligns either axis; dashed guides and nearest non-overlapping gaps appear only during the move. Toggle View → Alignment guides and spacing, then undo the move.

5. Drag an operation’s type icon to another card or a list edge. Check the insertion marker, edge scrolling, resulting execution order and scroll target. Undo once restores the whole order; Escape or dropping outside cancels. Arrow buttons still work.

6. Right-click an outline operation header → Save as preset, name it, then select geometry and apply it from Operation presets. Check links to older operations survive, cutter settings are preserved, and undo removes the added operation. Reopen the app to check presets persist; delete a preset using ×.

7. Open an existing project: the status begins Saved. Edit it: Unsaved changes. Hover to see recovery pending/writing/copy age; disable recovery and confirm the tooltip says Recovery off. Save and check Saved returns. A failed write must never claim a successful recovery copy.

8. Ctrl+K opens Command palette; type “flip”, “add pocket”, “change stock” or “zoom”. Use arrows and Enter, then undo an edit. Empty selections disable shape actions. Escape closes without changing the active drawing tool, and typing must not trigger canvas shortcuts.

9. Export a one-operation and a multi-operation job. Review stock, XY/Z zero, WCS, ordered operations, cutters, depths, estimated times and unresolved warnings before choosing a file. Review warnings opens the existing findings list. Split filenames and plug files retain their existing behavior.

10. Hover length and other numeric fields for units, accepted calculations/fractions and editing keys. Type a calculation, use Up/Down, then Escape: the exact pre-edit value returns. Enter/Tab still apply; Shift uses ten increments; wheel/drag never edits a value.

## Validation performed

- Full workspace suite passed (12 existing ignored tests); no G-code snapshots were changed.
- Focused tests passed for membership clicks, hover expiry, generated-motion cues, alignment/gap calculations and guide rendering, reorder slots, preset cutter reuse, recovery status, command search/keyboard execution, export files/review, and numeric editing.
- The native walkthrough found an Escape/focus interaction in the real selection bar. A regression test now drives that bar together with canvas shortcuts; Escape restores geometry and preserves selection. It was retested in the rebuilt native app.
- Native checks also covered shared links, hover/cut cues, moves and drag reorder/undo, saving/applying a preset, recovery age and save feedback, command search/run/undo, and the export review. Recovery and presets use a disposable test configuration.
- CLI generation of the legacy two-operation fixture produced 482 lines, 5594.2 mm cutting, and an estimated 8.5 minutes; the output includes G54, the two expected cutters and the tool-change instructions.
- Clippy passed with warnings denied. The desktop file chooser remains outside this walkthrough because the test desktop has no file portal; existing-file save and the export review were exercised, and export writing is covered by integration tests.
