# Devlog: Workspace & Interaction Design

The sprint after the rebrand's design system: the layout and workflow of the workspaces (shell, Design, Operations,
Simulation/Export) and one interaction pattern per kind of choice, starting from a UX audit. Proposed 11 Dec 2026 from the
visual review of the rebrand's phase 8; nothing is implemented yet.

[Spec](spec.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| U0: UX audit | Task walk-throughs, ranked friction points with screenshots | | reviewed by the maintainer | open |
| U1: workspace shell | Header, status bar, panels that narrow and collapse to a rail | | small-window and large-font sweep states clean | open |
| U2: design workspace | Drawing tools, selection overlay, shape inspector | | editable at 1354 × 640 | open |
| U3: operations workspace | Operation card rows, number fields, long translations | | every row readable at 1.0 and 1.5 text scale in three languages | open |
| U4: simulation and export | Preview controls, replay, checks and export in one order | | one place to export | open |
| U5: interaction consistency | Toggles, help, keyboard and focus order, empty states through the component variants | | gallery and style lints cover every variant | open |

Next: U0.

## Open problems carried forward

- The observations that seed U0 are in the spec's *Background* table.
