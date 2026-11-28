# Devlog: pluggable post-processors and machines

The sprint that made the post-processor and the machine pluggable: the generator writes an IR, a post package turns it into
G-code, and each machine, a folder of its own, picks its post (a built-in or its own package) and has its tool rack. What each
phase of [`docs/post-processor-spec.md`](../../post-processor-spec.md) did, what it found and what the next phase has to know.
Up to phase 4c this was one file, `docs/implementation-log.md`; its history is `git log -- docs/implementation-log.md`.

| Phase | What it did | Gate |
|---|---|---|
| [0: golden files](phase-0-golden-files.md) | Froze the G-code of v0.7.6: 6 projects × 5 dialects × mm / inch × arcs off / on, compared byte for byte. | deterministic over runs, threads and locales |
| [1: the IR](phase-1-ir.md) | The emitter pushes events into a `Program`; a canonical renderer writes today's text from it. | no golden changed |
| [2: the post engine](phase-2-post-engine.md) | Post packages (TOML manifest, templates checked at load); the five dialects as built-in packages; arcs fitted on the events. At the end: Marlin's dwell in milliseconds, a fix after the phase. | no golden changed |
| [3: tool numbers](phase-3-tool-numbers.md) | `T#` and `H#` from the tool rack, the tool or the order of use; `verify` reads the post's format; the motion cross-check and the ATC checks. | no existing golden changed |
| [4a: machine-bound posts](phase-4a-machine-posts.md) | The machine picks the post; properties; a folder per machine; `.putiamachine`; `putia-gcode --machine` and `--check-post`. At the end: the review fixes of 28 Nov 2026. | no built-in output changed |
| [4b: the TX-35](phase-4b-tx35.md) | The TX-35 tool changer as a machine folder, compared with its VCarve output; five safety fixes, each with a blocking check. | no built-in golden changed |
| [4c: the machine manager](phase-4c-machine-manager.md) | The Post and Tool rack tabs, Test post, the installed-post question, machine import and export, the G-code tab linked to the preview. Screenshots in [`screenshots/phase-4c/`](screenshots/phase-4c/). | no G-code changed |

Next: phase 5 (Rhai). Start from [Traps for phase 5](phase-4c-machine-manager.md#traps-for-phase-5-rhai) at the end of phase 4c.
