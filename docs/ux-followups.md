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
