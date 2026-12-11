# Workspace & Interaction Design — Design Specification

11 Dec 2026 · proposed at the end of the rebrand sprint's phase 8 (PR #105)

## Summary

The rebrand gave PatioCNC a shared design system: tokens, type and icon scales, focus and disabled states, and reusable
component variants (`gui/src/theme/components.rs`), with a development gallery that shows them (`PATIOCNC_COMPONENT_GALLERY=1`).
It deliberately left the *layout and workflow* of the workspaces alone: the project tree, workspace navigation, operation
editing, the property inspector and simulation/export were out of its scope. This sprint looks at those, one workspace at a
time, from an audit of how people actually move through a job. Its first concrete target is an audit (U0) that turns the
observations below into a ranked list with screenshots, before any layout changes.

## Background

The observations come from the phase 8 visual review (`docs/devlog/rebrand-patiocnc/phase-8-finalization.md`), at 1354 × 640,
1500 × 900 and 1920 × 1000, light and dark, display scale 1.5, an 18 px UI font, Italian and the pseudo-locale:

| Where | What was seen | Why it is not a styling fix |
|---|---|---|
| Operation card, Depth / Pass row (`gui/src/panels/project/cards/mod.rs`) | At the default font the two number boxes get 40 px each, of which the step arrows take 16; a value like `17.55` has its text shrunk. The row's fixed parts (labels, units, "18 passes", reset) use 312 of 409 px | The row's width budget and what the card shows on one line are property-inspector design |
| Right panel, narrow windows (`csd::fit_panels`) | Below canvas + both panels the whole Operations panel disappears instead of narrowing; with a larger UI font that already happens at 1500 px | Panel collapse rules are workspace-shell layout |
| Selection overlay on the canvas (X/Y/W/H, Name, Used by) | In a 1354 × 640 window it covers a third of the drawing and the toolbar's second row | Where the inspector of a shape lives is a Design-workspace decision |
| Long translations (pseudo-locale, +40 %) | Everything wraps except the pass count at the right edge of the Depth row, which is clipped | Same row budget as above |
| Hover help | Some tips are paragraphs (e.g. *Advanced options*), shown wherever the pointer stops | Help density and placement are interaction design |
| Toggles | Segmented buttons (Round / Dogbone / T-bone), check boxes and radio buttons express similar choices in different places | Choosing one pattern per kind of choice changes the editing workflow |
| Export / simulation | Play, speed and time sit bottom-left, *Toolpaths* / *Rapids* at the bottom of both views, *Export G-code…* in the header and again in the panel | The order of the export steps is workflow |

## Goals and non-goals

Goals:

1. A UX audit with tasks (draw a sign, add three operations, check and export) timed on the current build, with the friction
   points ranked by how often and how badly they hit.
2. Each workspace keeps working at 1354 × 640 with both panels visible or deliberately collapsed, at a 1.5 text scale, and in
   the pseudo-locale, with no clipped text (checked by `scripts/shot-sweep.py`).
3. One interaction pattern per kind of choice (on/off, one of a few, one of many, a number with a unit), drawn from
   `theme::components`.
4. No change to CAM behaviour, file formats or golden outputs.

Non-goals: a new UI framework, a docking system, themes beyond light/dark/desktop, a redesign of the brand.

## Roadmap

| Phase | What | Gate | Status |
| --- | --- | --- | --- |
| U0: UX audit | Task walk-throughs on the current build, screenshots of every friction point, a ranked list and the measures that decide U1–U5 (window sizes, text scale, languages) | the audit and its screenshots reviewed by the maintainer | open |
| U1: workspace shell | Header, status bar and side panels: panels narrow and then collapse to a rail instead of vanishing; the status line split into what matters at each step | the sweep's small-window and large-font states show both panels or a rail; no clipped header | open |
| U2: design workspace | The drawing tools, the selection overlay and the shape inspector: where shape properties live, overlay size in small windows | the overlay never covers the toolbar; shapes editable at 1354 × 640 | open |
| U3: operations workspace | The operation cards: a width budget per row, number fields that keep readable values, long translations that wrap instead of clipping, advanced options | every card row passes at the default and 1.5 text scale in English, Italian and the pseudo-locale | open |
| U4: simulation and export | The 3D preview controls, the replay, checks and the export step in one order; one place for *Export G-code…* | export reachable in one obvious place; replay controls grouped | open |
| U5: interaction consistency | Toggles, help text, keyboard paths, focus order and empty states across the workspaces, using the component variants; the gallery grows with any new variant | the gallery shows every variant used; the style lints cover the new ones | open |

Each phase lands on its own with light and dark screenshots of the windows it touches, `cargo nextest run --workspace` and
Clippy clean, and `git diff -- tests/data tests/golden` empty.

## Risks and decisions

| Risk | Mitigation |
|---|---|
| Layout changes break the many GUI layout tests (panel widths, header fit) | Change the tests with the layout, phase by phase, saying why in each commit |
| A workflow change surprises existing users | U0 measures first; each phase keeps the old path until the new one is reviewed |
| The sprint grows into a framework | Non-goal above; new pieces go in `theme::components` and the gallery, nowhere else |

## Sources

- `docs/devlog/rebrand-patiocnc/phase-8-finalization.md` (the visual review and its screenshots)
- `gui/src/theme/components.rs`, `gui/src/gallery.rs`, `gui/src/style_lint.rs`
- `scripts/shot-sweep.py`, `scripts/shot.sh`, `docs/testing.md`
