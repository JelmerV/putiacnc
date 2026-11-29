# Intuitive design workflow scope

[index](README.md)

Reuse existing geometry and editing actions while making their relationships and consequences easier to see:

1. Used by operation chips beside selection properties, with navigation, attach and detach.
2. Bidirectional hover emphasis for geometry, operations and paths.
3. Cutting direction arrows, start markers and machining labels from generated moves.
4. Temporary alignment guides and clear-gap measurements while moving.
5. Drag operation ordering with insertion feedback, edge scrolling and undo.
6. Named operation presets that can drive selected geometry without copying it.
7. Quiet save state and recovery-copy age.
8. Searchable Ctrl+K command palette with keyboard execution.
9. Stock, zero, operations, tools, time and warning review before exporting.
10. Numeric-unit/calculation help and Escape restoring the original value.

Each improvement is a separate commit. Test each behavior, then run workspace tests, Clippy, a real CLI flow and a native UI walkthrough. Generated reference snapshots must remain unchanged.

## Phase 2

1. Geometry names and an object list: name outlines ("Outer edge", "Mounting holes", "Lettering"); find, select, hide and lock them
   without hunting on the canvas.
2. Named undo history: actions such as "Resize rectangle" or "Detach from Pocket", with a preview of what undo will affect.
3. Multi-operation editing: select several operations and change shared settings together; "Mixed" where their values differ.
4. Machining start points: drag a start marker along an outline, with a live preview of the resulting entry and travel moves.
5. Every unavailable action explains why: "Select a closed outline", "Choose a compatible cutter".
6. The workspace remembered per project: view position, split orientation, expanded operation cards, visibility settings.
7. Preset changes shown: whether an operation still matches its preset, with explicit actions to reapply the preset or update it.
8. Geometry dependency warnings: before deleting an outline, the operations that lose it, with "Detach from this operation" beside
   deleting everywhere.
9. Stale-toolpath feedback: after editing geometry or settings, the previous paths visibly marked as updating.
10. Project comparison with the last saved version: moved shapes, changed depths, different cutters, reordered operations.

Each improvement is a separate commit with its decision in the core crate and a test; G-code of projects that do not use the new start
points must not change.
