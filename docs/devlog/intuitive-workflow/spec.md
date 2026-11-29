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
