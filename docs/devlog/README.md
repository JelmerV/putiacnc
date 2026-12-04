# Devlog

What was built, why, and what the next person has to know. One folder per sprint: its spec, one file per phase written when
the phase lands, and the prompts the phase sessions ran with. It is history, not a guide. An entry describes the code as it
was at its commit; for how things work now, read `ARCHITECTURE.md` and the guides in [`docs/`](../README.md).

| Sprint | Work | Dates | Status | Shipped in | Spec |
|---|---|---|---|---|---|
| [`i18n/`](i18n/README.md) | The interface in other languages: `tr()`, `locales/`, Italian first | 2026-11-11 (dce1bf8) – 2026-11-13 (102055a) | steps 0–6 and 8 done; step 7 (review of the Italian) in progress | v0.7.0 | [`i18n/plan.md`](i18n/plan.md) |
| [`post-processors-and-machines/`](post-processors-and-machines/README.md) | Pluggable post-processors and machines: golden files, the IR, the post engine, tool numbers, machine folders and `.putiamachine`, the TX-35 package, the machine manager | 2026-11-27 (9149491) – 2026-11-28 (40433ea) | done (phases 0–4c and the pre-release cleanup); 5 and 6 open, after v0.8.0 | v0.8.0 | [`post-processors-and-machines/spec.md`](post-processors-and-machines/spec.md) |
| [`intuitive-workflow/`](intuitive-workflow/README.md) | Twenty usability improvements following shared geometry: phase 1 (links, cues, presets, palette, export review), phase 2 (names and object list, named history, multi-operation editing, start points, disabled reasons, workspaces, preset state, delete warnings, updating toolpaths, comparison) | 2026-11-28 – 2026-11-29 | phases 1 and 2 implemented and checked | v0.8.0 | [`spec.md`](intuitive-workflow/spec.md) |
| [`toolpath-pipeline/`](toolpath-pipeline/README.md) | The pipeline's front made pluggable: operation kinds as strategies, lead/entry/tabs/corner slowdown as shared dressups, a per-operation cache with cancellation; then corner relief (dogbone, T-bone) and a Bore operation | 2026-11-30 – | phases 0–5 done; phase 6 open | | [`spec.md`](toolpath-pipeline/spec.md) |
| [`app-architecture/`](app-architecture/README.md) | The answer to the scalability review: atomic writes and a crash report, background jobs that wake the window, shared big data, the 2D view at 5,000 shapes, then `App` split into parts | 2026-11-29 – 2026-12-01 | phases 0–6 implemented and checked | | [`spec.md`](app-architecture/spec.md) |
| [`three-step-workflow/`](three-step-workflow/README.md) | The document underneath (stable shape ids, `Document` in core with no `&mut ProjectData` accessor), then the three-step UI (`Design` / `Operations` / `Export` and topbar Undo/Redo in the header bar, paused sketching generation, pick-safe Operations, one action list, operation cards from the core), then Mirror-copy and linked Parts (`PartDef` + `PartInstance`, in-place edit, one expansion with live arrays); operations by layer optional | proposed 2026-12-01, updated 2026-12-02 | phases 0–4 done (phase 2: #55, phase 3: #57, phase 4: #58); phase 5 next | | [`spec.md`](three-step-workflow/spec.md) |
| [`vcarve/`](vcarve/README.md) | Floor eligibility, pass depth, segment Voronoi carving and residual floor coverage | 2026-12-03 | phases 1–3 | | [Phase 1](vcarve/phase-1-baseline.md) |
| [`extensible-architecture/`](extensible-architecture/README.md) | Extending PutiaCNC without a second architecture: a typed reversible edit journal instead of undo snapshots, explicit tool/canvas tool/importer/generator/check/overlay registries, dependency-driven generators, typed operation payloads on the existing `OpKind` table, compatibility isolated at the persistence boundary, the independent G-code reader as a crate boundary | proposed 2026-12-03 | proposed; blocked on the three-step sprint (phase 2 on `feat/three-step-phase2`) | | [`spec.md`](extensible-architecture/spec.md) |

| [`rebrand-patiocnc/`](rebrand-patiocnc/README.md) | Rebrand the fork to PatioCNC: crates and binaries (`patiocnc-core`, `patiocnc`, `patio-gcode`, `patio-i18n`), app id and config folder, file formats (`.patio`, `.patiomachine`), G-code headers, UI copy and translations, packaging and CI, visual assets, and GitHub repo cutover (preserving GPL-3.0 and upstream attribution) | proposed 2026-12-03 | spec ready, not started | | [`spec.md`](rebrand-patiocnc/spec.md) |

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
