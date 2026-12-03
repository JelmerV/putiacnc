# Devlog: pluggable post-processors and machines

The sprint that made the post-processor and the machine pluggable: the generator writes an IR, a post package turns it into
G-code, and each machine, a folder of its own, picks its post (a built-in or its own package) and has its tool rack. The
first target was the TX-35 tool changer: rack slots in `M06 T#`, `G43 H#` after every change, and its own header and footer.
Up to phase 4c the phase logs were one file, `docs/implementation-log.md`; its history is `git log -- docs/implementation-log.md`.
The spec was `docs/post-processor-spec.md` until it moved here; `git log --follow spec.md` has its history.

**Status through phase 4c: shipped in v0.8.0.** The phase 4c gate passed on 28 Nov 2026 (no G-code changed; the app's export and
`putia-gcode`'s are the same bytes for the TX-35); the pre-release cleanup that followed is logged at the end of
[phase 4c](phase-4c-machine-manager.md#after-the-sprint-pre-release-cleanup). Phase 5 is implemented in a draft pull request. Phase 6 remains open. [Draft PR #29](https://github.com/JelmerV/putiacnc/pull/29)

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it did | PR | Gate | Status |
|---|---|---|---|---|
| [0: golden files](phase-0-golden-files.md) | Froze the G-code of v0.7.6: 6 projects × 5 dialects × mm / inch × arcs off / on, compared byte for byte. | [#1](https://github.com/JelmerV/putiacnc/pull/1) | deterministic over runs, threads and locales | done |
| [1: the IR](phase-1-ir.md) | The emitter pushes events into a `Program`; a canonical renderer writes today's text from it. | [#2](https://github.com/JelmerV/putiacnc/pull/2) | no golden changed | done |
| [2: the post engine](phase-2-post-engine.md) | Post packages (TOML manifest, templates checked at load); the five dialects as built-in packages; arcs fitted on the events. At the end: Marlin's dwell in milliseconds, a fix after the phase ([#4](https://github.com/JelmerV/putiacnc/pull/4)). | [#3](https://github.com/JelmerV/putiacnc/pull/3) | no golden changed | done |
| [3: tool numbers](phase-3-tool-numbers.md) | `T#` and `H#` from the tool rack, the tool or the order of use; `verify` reads the post's format; the motion cross-check and the ATC checks. | [#5](https://github.com/JelmerV/putiacnc/pull/5) | no existing golden changed | done |
| [4a: machine-bound posts](phase-4a-machine-posts.md) | The machine picks the post; properties; a folder per machine; `.putiamachine`; `putia-gcode --machine` and `--check-post`. At the end: the review fixes of 28 Nov 2026. | [#7](https://github.com/JelmerV/putiacnc/pull/7) | no built-in output changed | done |
| [4b: the TX-35](phase-4b-tx35.md) | The TX-35 tool changer as a machine folder, compared with its VCarve output; five safety fixes, each with a blocking check. | [#9](https://github.com/JelmerV/putiacnc/pull/9) | no built-in golden changed | done |
| [4c: the machine manager](phase-4c-machine-manager.md) | The Post and Tool rack tabs, Test post, the installed-post question, machine import and export, the G-code tab linked to the preview. Screenshots in [`screenshots/phase-4c/`](screenshots/phase-4c/). At the end: the pre-release cleanup of v0.8.0 (no legacy readers). | [#10](https://github.com/JelmerV/putiacnc/pull/10) | no G-code changed | done |
| [5: Rhai plan](phase-5-plan.md) | Reconcile the scripting spec and set gates for sandboxed loading, handlers and export. | | design fits the existing post and machine snapshot contracts | done |
| [5a: sandboxed loading](phase-5a-rhai-sandbox.md) | Compile the snapshot's script and validate handler declarations in a restricted Rhai engine. | | loader and sandbox tests | done |
| [5b: scripted handlers](phase-5b-rhai-handlers.md) | Dispatch Rhai functions through the post engine with typed context, formatted blocks and output limits. | | handler tests, existing goldens and verifier independence | done |
| [5c: package and export integration](phase-5c-rhai-export.md) | Check scripts through machine archives, Test post and CLI export. Document script authoring. | | export and archive integration, workspace tests and clippy | done |
| 6 | Scope to be filled in (see the spec's roadmap). | | | open, after v0.8.0 |

Side pull requests: [#4](https://github.com/JelmerV/putiacnc/pull/4) Marlin's dwell in milliseconds (logged at the end of
phase 2), [#6](https://github.com/JelmerV/putiacnc/pull/6) CI on Rust 1.100 and the Pages workflow parked,
[#8](https://github.com/JelmerV/putiacnc/pull/8) Marlin plug files name the piece.

The [phase 5 plan](phase-5-plan.md) accounts for the [traps from phase 4c](phase-4c-machine-manager.md#traps-for-phase-5-rhai).

## Decisions

The decisions that shape the next phases; the full tables are in the spec ("Risks and decisions") and the phase files.

| Date | Phase | Decision | Why |
|---|---|---|---|
| 27 Nov 2026 | before 0 | A fork with no upstream-compatibility constraint: the built-ins become post packages, `job.post` goes | large refactors are allowed |
| 27 Nov 2026 | before 0 | Posts live with the machine: a machine folder with `post.toml`, no global post registry | a post belongs to one controller |
| 27 Nov 2026 | before 0 | The Autodesk post model (handlers, modal groups, properties, capabilities) with templates as shorthand; Rhai for logic | simple posts stay readable; scripts only where needed |
| 27 Nov 2026 | before 0 | User posts are mm only; `M5` before every `M06` on the TX-35 (`stop_spindle_before_tool_change`, default on) | no unit handling in templates; safety does not rest on the changer's macro |
| 28 Nov 2026 | 4a | A machine's own post is stored in the project's machine copy (its files and their SHA-256) | the same G-code anywhere, no file access while generating |
| 28 Nov 2026 | 4a | Line numbers, arcs, start and end code are well-known post properties; an unknown property name is an export error | a typo cannot leave a setting at its default unnoticed |
| 28 Nov 2026 | 4a review | Preserving legacy settings and machines is no longer a requirement | the owner's scope correction |
| 28 Nov 2026 | 4b | The generator writes the `M5` before a change and the spindle start after it; the first move after a change is X and Y, then Z; `park_z` sets the park height | every post writes a tool change safely |
| 28 Nov 2026 | 4c | A property value equal to the post's default is not stored; one check (`post::props::check`) for the form and the export | a changed default reaches every machine; form and export cannot disagree |
| 29 Nov 2026 | cleanup | Settings and machine lists from before v0.8.0 are not carried over; old projects open, their machine is chosen again; nothing old is read as GRBL | the maintainer's decision for v0.8.0: no legacy readers |

## Where the code lives

| Path | What |
|---|---|
| `src/program.rs` | The IR: `Program`, `Meta`, `Event` |
| `src/post/` | The `Post` trait and `Caps`; the package (`manifest.rs`, `template.rs`, `text.rs`), the engine (`engine.rs`), the built-ins (`builtin.rs`, `builtin/`), picking a machine's post (`machine.rs`), properties (`props.rs`), `--check-post` (`check.rs`), the words for the machine manager (`describe.rs`) |
| `src/toolnum.rs`, `src/crosscheck.rs`, `src/verify.rs` | Tool numbers and length offsets; the motion cross-check; the ATC checks in the independent read-back |
| `src/machines.rs`, `src/gcodelink.rs` | Machine folders and `.putiamachine`; the G-code tab ↔ 3D preview link through the source map |
| `src/bin/putia-gcode.rs` | The CLI: `--machine`, `--check-post` |
| `gui/src/posttab.rs`, `racktab.rs`, `testpost.rs`, `postask.rs`, `machimport.rs`, `walkthrough.rs` | The machine manager's Post and Tool rack tabs, Test post, the installed-post question, the import window, the phase 4c walk-through |
| `examples/machines/tx35/` | The TX-35 machine folder and its post |
| `tests/golden.rs`, `tests/golden/` | The golden matrix (phase 0 onwards) |
| `tests/tx35.rs`, `tests/data/tx35/` | The TX-35 output against its VCarve files (reference fixtures, never edited) |
| `tests/tool_rack.rs`, `tests/post_exports.rs`, `tests/cli.rs` | Tool numbers, exports through posts, the CLI (`tests/arc_fitter.rs`, which proved phase 2, was removed in the cleanup) |

## Open problems carried forward

From the newest phases; each phase file has its own list under "Open problems".

- Not yet tried on the TX-35 itself: an air cut 20 mm above the stock with offsets active, then two tools on scrap (spec,
  Verification item 6; [phase 4b](phase-4b-tx35.md)).
- The TX-35's work area and rapid rate are placeholders; the time estimate leaves out the changer's own moves
  ([phase 4b](phase-4b-tx35.md)).
- `ReadBack.m6_clears` trusts the changer's macro to lift before it moves; nothing checks that ([phase 4b](phase-4b-tx35.md)).
- A comment-free post (the TX-35) plays as one operation in the 3D preview, because `replay` reads operations from comments
  ([phase 4c](phase-4c-machine-manager.md)).
- "Keep the project's post" lasts for the session only; the difference summary counts lines but does not show them
  ([phase 4c](phase-4c-machine-manager.md)).
