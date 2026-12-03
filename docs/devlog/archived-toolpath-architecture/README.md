# Devlog: plugin architecture

> Historical proposal, preserved while reconciling the remaining branches. Its original phase table is a record of the proposal, not current sprint status.
> Current plans and completed work are tracked in [three-step-workflow](../three-step-workflow/README.md),
> [extensible-architecture](../extensible-architecture/README.md) and [toolpath-pipeline](../toolpath-pipeline/README.md).
> Follow the current [AGENTS.md](../../../AGENTS.md) working rules; compatibility proposals here are not authorization to add legacy readers.

Toolpath strategies as modules behind one trait (`ToolpathStrategy`), between a geometry IR and the existing `Program` → post
pipeline, so a new strategy (first: V-carve along the medial axis) plugs in without touching the emitter, the posts, the read-back
or the window. Starts from the review of v0.8.0 (8cd152a) in the spec.

[Spec](spec.md) · [skeleton](skeleton/src/lib.rs) (compiled reference for phase 2, not a workspace member) · phases: the table below.

| Phase | What it did | PR | Gate | Status |
|---|---|---|---|---|
| 0: coverage | | | goldens added, none changed | open |
| 1: decoupling | | | no golden change | open |
| 2: trait API | | | byte-identical goldens per PR | open |
| 3: IR | | | same `pts` from every importer | open |
| 4: `vcarve_mat` | | | existing goldens unchanged | open |

Next: phase 0. Read the spec's "Background" table first.

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 2026-11-29 | spec | Compile-time strategy registry, no native runtime plugins | no stable Rust ABI; the serde-able boundary keeps WASM open |
| 2026-11-29 | spec | Keep Clipper and µm polylines; add bulge polylines beside them | goldens stay put; arcs survive import |

## Where the code lives

- `skeleton/` — the strategy trait, context, toolpath IR, lowering to `Program`, a post trait, drill and medial-axis V-carve
  examples; `cargo test --manifest-path docs/devlog/archived-toolpath-architecture/skeleton/Cargo.toml`.
