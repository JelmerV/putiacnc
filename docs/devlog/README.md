# Devlog

What was built, why, and what the next person has to know. One folder per sprint: its spec, one file per phase written when
the phase lands, and the prompts the phase sessions ran with. It is history, not a guide. An entry describes the code as it
was at its commit; for how things work now, read `ARCHITECTURE.md` and the guides in [`docs/`](../README.md).

Test commands in entries before the [build-speed](build-speed/README.md) sprint (2026-12) name one test binary per file,
such as `cargo test --test golden` or `cargo test --test vcarve_optimization`. Since then every file of `tests/` except
`tests/i18n.rs` is a module of one `integration` binary: the same tests run with `cargo test --test integration golden::`
(or `vcarve_optimization::`). `cargo test --test '*'` still selects every integration test. The current commands are in
`AGENTS.md`.

| Sprint | Work | Dates | Status | Shipped in | Spec |
|---|---|---|---|---|---|
| [`i18n/`](i18n/README.md) | The interface in other languages: `tr()`, `locales/`, Italian first | 2026-11-11 (dce1bf8) – 2026-11-13 (102055a) | steps 0–6 and 8 done; step 7 (review of the Italian) in progress | v0.7.0 | [`i18n/plan.md`](i18n/plan.md) |
| [`post-processors-and-machines/`](post-processors-and-machines/README.md) | Pluggable post-processors and machines: golden files, the IR, the post engine, tool numbers, machine folders and `.putiamachine`, the TX-35 package, the machine manager | 2026-11-27 (9149491) – 2026-11-28 (40433ea) | done (phases 0–4c and the pre-release cleanup); 5 and 6 open, after v0.8.0 | v0.8.0 | [`post-processors-and-machines/spec.md`](post-processors-and-machines/spec.md) |
| [`intuitive-workflow/`](intuitive-workflow/README.md) | Twenty usability improvements following shared geometry: phase 1 (links, cues, presets, palette, export review), phase 2 (names and object list, named history, multi-operation editing, start points, disabled reasons, workspaces, preset state, delete warnings, updating toolpaths, comparison) | 2026-11-28 – 2026-11-29 | phases 1 and 2 implemented and checked | v0.8.0 | [`spec.md`](intuitive-workflow/spec.md) |
| [`toolpath-pipeline/`](toolpath-pipeline/README.md) | The pipeline's front made pluggable: operation kinds as strategies, lead/entry/tabs/corner slowdown as shared dressups, a per-operation cache with cancellation; then corner relief (dogbone, T-bone) and a Bore operation | 2026-11-30 – | phases 0–5 done; phase 6 open | | [`spec.md`](toolpath-pipeline/spec.md) |
| [`app-architecture/`](app-architecture/README.md) | The answer to the scalability review: atomic writes and a crash report, background jobs that wake the window, shared big data, the 2D view at 5,000 shapes, then `App` split into parts | 2026-11-29 – 2026-12-01 | phases 0–6 implemented and checked | | [`spec.md`](app-architecture/spec.md) |
| [`three-step-workflow/`](three-step-workflow/README.md) | The document underneath (stable shape ids, `Document` in core with no `&mut ProjectData` accessor), then the three-step UI (`Design` / `Operations` / `Export` and topbar Undo/Redo in the header bar, paused sketching generation, pick-safe Operations, one action list, operation cards from the core), then Mirror-copy and linked Parts (`PartDef` + `PartInstance`, in-place edit, one expansion with live arrays); operations by layer optional | 2026-12-01 – 2026-12-05 | phases 0–11 done (#50, #55, #59, #60, #63–#65, #72, #74) | | [`spec.md`](three-step-workflow/spec.md) |
| [`app-setup-backup/`](app-setup-backup/README.md) | One file with the whole app setup: the settings, the tool libraries, the machines with their tool racks and their own posts, and the remembered workspaces. *File → Export app setup…* and *File → Import app setup…*, also in the Preferences window | 2026-12-04 – | Phases 0–2 implemented in [PR #79](https://github.com/JelmerV/putiacnc/pull/79) | | [`spec.md`](app-setup-backup/spec.md) |
| [`vcarve/`](vcarve/README.md) | Floor eligibility, pass depth, segment Voronoi carving and residual floor coverage | 2026-12-03 | phases 1–3 | | [Phase 1](vcarve/phase-1-baseline.md) |
| [`extensible-architecture/`](extensible-architecture/README.md) | Extending PutiaCNC without a second architecture: a typed reversible edit journal instead of undo snapshots, explicit tool/canvas tool/importer/generator/check/overlay registries, dependency-driven generators, typed operation payloads on the existing `OpKind` table, compatibility isolated at the persistence boundary, the independent G-code reader as a crate boundary | proposed 2026-12-03 | proposed; prerequisites landed (three-step 0–11 done) | | [`spec.md`](extensible-architecture/spec.md) |
| [`toolpath-architecture-followup/`](toolpath-architecture-followup/README.md) | Hardening the merged medial-axis V-carve with analytical, replayed-G-code tests, then a curve representation that keeps circular arcs through import, design editing and selected CAM operations: the optional medial graph seam, strategy descriptors and typed notes, restricted strategy context and cache dependencies, curve primitives and bounded flattening, curve-aware DXF/SVG import and one authoritative geometry, a native arc pilot through the existing pipeline, and a geometry-kernel decision gate | proposed 2026-12-03; baseline `4740b6b` | phases 4, 4b (#87) and 4c (integration with the V-carve planner) implemented, merge pending; phases 0–3 and 5–8 open, phase 6c waits for stable `Document`/Parts, phase 7 for Bore | | [`spec.md`](toolpath-architecture-followup/spec.md) |

| [`fluting/`](fluting/README.md) | A Flute operation: depth along a path (constant, ramp, taper in and out) and woven patterns (rises, zigzags, stitches) | 2026-12-04 | phase 1 (core and card) done; phase 3 open | | [`spec.md`](fluting/spec.md) |
| [`rebrand-patiocnc/`](rebrand-patiocnc/README.md) | Rebrand the fork to PatioCNC: crates and binaries (`patiocnc-core`, `patiocnc`, `patio-gcode`, `patio-i18n`), app id and config folder, file formats (`.patio`, `.patiomachine`), G-code headers, UI copy and translations, packaging and CI, visual assets, GitHub repo cutover and the app's brand theme and fonts (preserving GPL-3.0 and upstream attribution; PutiaCNC files and settings imported) | proposed 2026-12-03; phase 0 2026-12-10; phases 1–4 2026-12-10 | phase 0 done (#103); phases 1–4 implemented (#104); phases 5, 7 and 8 implemented 2026-12-11, phase 9 (final visual polish, samples) 2026-12-12 (#105); phase 6 open | | [`spec.md`](rebrand-patiocnc/spec.md) |
| [`workspace-interaction-design/`](workspace-interaction-design/README.md) | Workspace & Interaction Design, after the rebrand's design system: UX audit (U0), workspace shell (U1), design workspace (U2), operations workspace (U3), simulation and export (U4), interaction consistency (U5) | proposed 2026-12-11 | proposed | | [`spec.md`](workspace-interaction-design/spec.md) |
| [`unified-objects-panel/`](unified-objects-panel/README.md) | Merge Layers and Objects into one compact, virtualized hierarchical Objects panel with explicit cross-layer grouping, distinct active-layer indicator, geometry icons, drag-and-drop, context menus, and object-count/import/hidden-object fixes | 2026-12-04 | done (phases 1–2) | | [`spec.md`](unified-objects-panel/spec.md) |
| [`rust-modernization/`](rust-modernization/README.md) | Coordinating program (R0–R6): engineering foundation, structural modernization, typed domain model, application architecture, CAM engine, performance & reliability, automation & extensibility ([phase ledger](rust-modernization/phase-ledger.md)) | 2026-12-08 – | R0 (0–2, 4) & R1 (0–5) implemented; R2.0, R3.0 and extensible-architecture phase 0 done ([log](extensible-architecture/phase-0-baseline.md)); R2.1a next | | [`spec.md`](rust-modernization/spec.md) |
| [`rust-engineering-foundation/`](rust-engineering-foundation/README.md) | R0: baseline reconciliation, engineering standards, reproducible benchmarks, formatting boundary, verification policy | 2026-12-10 | phases 0–4 done | | [`spec.md`](rust-engineering-foundation/spec.md) |
| [`rust-structural-modernization/`](rust-structural-modernization/README.md) | R1: split `panels/project.rs`, `canvas/mod.rs`, `src/shapes.rs`, `src/machines.rs`, and consolidate duplicated stock-origin helpers | 2026-12-08 | phases 0–5 done | | [`spec.md`](rust-structural-modernization/spec.md) |
| [`vcarve-optimization/`](vcarve-optimization/README.md) | V-carve machining and toolpath optimization: independent analytical oracle and baseline, endpoint-aware routing, rough-first / complete-variable-depth-finish depth planning, and medial graph preservation and traversal, stock-aware linking, floor clearing, trajectory simplification | 2026-12-07 (`0cf87c4`) – 2026-12-09 | phases 0–6, stabilization and final pass done; merged as #95 (`4230f55`) | | [`spec.md`](vcarve-optimization/spec.md) |
| [`build-speed/`](build-speed/README.md) | Shorter PR checks and a faster agent loop: one integration test binary, the test profile in `Cargo.toml`, nextest in CI with Clippy beside it, the slowest test split, an agent setup script | 2026-12-09 – 2026-12-10 | phases 0–8 done (phase 3 kept nothing); PR #97 | | [`spec.md`](build-speed/spec.md) |

The sprint on the architecture's pluggability is [`toolpath-pipeline/`](toolpath-pipeline/README.md): the toolpath stage's
strategies and dressups. Plugin systems that run user code (Rhai post handlers, generator scripts) build on it and on the post sprint's
phase 5. The app's own structure (safe writes, background jobs, drawing big projects, `App` in parts) is
[`app-architecture/`](app-architecture/README.md); its spec gives the order of those two sprints. The staged workflow and linked parts
sprint ([`three-step-workflow/`](three-step-workflow/README.md)) builds on both (now landed: `app-architecture` 0–6 and
`toolpath-pipeline` 0–5); its spec says why. The sprint after it,
[`extensible-architecture/`](extensible-architecture/README.md), makes extension points explicit on top of the same `Document`,
registries and settings table; it starts from `main` once the three-step sprint has finished, one phase per session.
The fork rebranding sprint ([`rebrand-patiocnc/`](rebrand-patiocnc/README.md)) is independent and can land either before or after
`three-step-workflow` (never in parallel), ahead of the first public release tag.

## Historical architecture proposals

The remaining branches contained two different proposals under the same `plugin-architecture/` path. Both are preserved separately:

- [Application extension proposal](archived-plugin-architecture/README.md), including its original runner instructions.
- [Toolpath strategy proposal](archived-toolpath-architecture/README.md), including its standalone reference skeleton.

These are historical references. The active sprint table above remains the source of current status.

[`toolpath-architecture-followup/`](toolpath-architecture-followup/README.md) continues the V-carve work from `main` at `4740b6b`
without a second architecture. Phase 0 changes no production behaviour, phase 1 is the only recommended immediate V-carve-specific
work, and the curve-preserving geometry (phases 5 onward) proceeds separately from the document and settings migrations. Phases 3–4
are contribution checklists for the three-step and extensible-architecture sprints, phase 6c waits for stable `Document`/Parts
contracts and phase 7 for the toolpath-pipeline Bore phase; it starts from `main` (or the assigned integration branch), one phase
per session.

## Writing an entry

- Starting a new sprint: copy [`TEMPLATE/`](TEMPLATE/README.md) to `docs/devlog/<topic>/` (short topic name, no date), write
  `spec.md` first, one phase file per phase, the session prompts in `prompts/`, update this table when a phase lands.
- One file per phase, named `phase-<n>-<short-name>.md` so the folder lists in order. A fix to a phase after it merged goes
  at the end of that phase's file as its own `##` section (with the date or "After phase n" in the title), not in a new file.
- The phase is the `#` title, then the line of links (index, previous, next), then one paragraph: what changed and the gate.
- The sections the entries share: what moved where, decisions and deviations from the spec, the gate and what was run,
  timing, tests added, open problems, traps for the next phase. Leave out the ones that have nothing to say.
- Pictures of a phase go in `screenshots/<phase>/` inside the sprint's folder.
- Add the new file to the sprint's README (with its pull request and status) and give the previous file a `next:` link.
- Relative links between these files are checked by `tests/docs_links.rs`: a moved file whose links are not updated fails
  `cargo test`.
