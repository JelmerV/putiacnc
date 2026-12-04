# Devlog: plugin architecture

> Historical proposal, preserved while reconciling the remaining branches. Its original phase table is a record of the proposal, not current sprint status.
> Current plans and completed work are tracked in [three-step-workflow](../three-step-workflow/README.md),
> [extensible-architecture](../extensible-architecture/README.md) and [toolpath-pipeline](../toolpath-pipeline/README.md).
> Follow the current [AGENTS.md](../../../AGENTS.md) working rules; compatibility proposals here are not authorization to add legacy readers.

The sprint that makes the rest of PutiaCNC as extendable as its posts.
- **What changes for the user:** a Design tab and an Operations tab, operations that pick their shapes by list, layer or
  group, undo and redo per tab, and corner reliefs set on the operation instead of drawn.
- **What changes in the code:**
  - a `Document` with stable shape ids that every change goes through;
  - undo per command (recorded inverse changes instead of whole-project snapshots);
  - registries for tools, generators, importers, checks and overlays;
  - typed operation kinds and one settings schema;
  - crates that enforce the rules in `ARCHITECTURE.md`;
  - all legacy and migration code behind a `legacy` feature, so a later major version can drop it.
- **Acceptance test:** an extension, fitting the joints of a downloaded drawing to the stock thickness. It has to land
  as new modules and registry lines only.

[Spec](spec.md) · [runner](runner.md) (the instructions the phase sessions run with) · [prompts](prompts/README.md) ·
phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| 0: baseline | Round-trip test over the fixtures, the architecture test's skeleton, a large-project generator, today's history memory measured; the `legacy` feature, `docs/legacy.md`, today's migration code listed and marked | | T7 (round trip), T8, T20 | open |
| 1: document and undo | `ShapeId`, `Blob`, `Document`, `Edit`, transactions, per-command history, revisions; the 76 undo call sites moved (in parts) | | T1–T6, T8; no golden changed | open |
| 2: domains | Setup / Design / Operations, operations select shapes (`ShapeSel`), tabs by id, `gcode` out of the document, `ProjectFile.v` = 2, `op` written for one release, the recovery copy keyed by revisions | | T7, T8, T13, T20 | open |
| 3: shape tools | `ShapeTool`, the registry, `ToolHost`, the dialog shell, menus from the registry; every tool ported (in parts) | | T9–T11 | open |
| 4: two tabs | Design and Operations tabs, scoped toolbar undo, `CanvasTool`; `edit_raw` removed | | T15, T18 | open |
| 5: generators | Provenance, `Generator`, regeneration inside `apply`; fingers, box and text; `refit_fingers` deleted | | T12 | open |
| 6: operation kinds | `OpKind`, one module per kind, the settings schema and generic form, post properties on it | | T7, T15, T16 | open |
| 7: corner reliefs | Corner reliefs as an operation setting; the box and finger tools set it | | T14; reviewed new goldens | open |
| 8: crates | The crate split | | T15 | open |
| 9: app | `App` split, `Jobs` | | T17, T18 | open |

Next: phase 0. Start from the spec's Roadmap and §1.7 (legacy code).

## Decisions

Taken before phase 0; the full table is in the spec ("Decisions and risks").

| Date | Phase | Decision | Why |
|---|---|---|---|
| 28 Nov 2026 | before 0 | D1: undo records inverse changes in the document, not snapshots and not hand-written commands | memory follows the change, not the project; one implementation of every inverse, testable by properties |
| 28 Nov 2026 | before 0 | D2: corner reliefs are an operation setting; Design never reads Operations | a change of tool cannot leave reliefs out of date; the drawing keeps the intended corners |
| 28 Nov 2026 | before 0 | D3: references from operations to shapes are weak | scoped undo and deletes cannot leave a broken project |
| 28 Nov 2026 | before 0 | D4, D5: registries compiled in as explicit lists; enums for closed sets, traits for open ones | no stable ABI in Rust; one `match` per closed set |
| 28 Nov 2026 | before 0 | D6: `op` is written in today's form for one release after phase 2 | the version before phase 2 still reads new files |
| 28 Nov 2026 | before 0 | D7: history defaults 500 entries, 256 MiB, selection restored | |
| 28 Nov 2026 | before 0 | D8: all backward compatibility and migration code is legacy code, behind the `legacy` feature and listed in `docs/legacy.md`; a later major version drops it, and the last release before it is the migration path | a simpler code base after the major version |
| 29 Nov 2026 | before 0 | The spec builds on PR #11's shared geometry: operations keep "one shape, several operations" and take over the list from the shape | PR #11 landed after the spec's first draft |

## Where the code lives

Filled in as phases land.

| Path | What |
|---|---|
| | |

## Open problems carried forward

None yet.
