# Devlog: pluggable toolpath pipeline

The sprint that makes the front of the pipeline pluggable, as the post-processor sprint did for the end. Each operation kind becomes
a strategy in its own module. Lead-in, entry (helix, ramp, plunge, linking at depth), tabs and corner slowdown become dressups shared
by every strategy. The expensive part of each operation is cached, so an edit regenerates only what it changed and a newer edit cancels
older work. The refactor phases change no G-code. The first new behaviour is corner relief (dogbone, T-bone) as an operation option,
then a Bore operation as the first strategy added through the registry. The scope was chosen from a comparison of seven CAM packages:
the spec's "Where the comparison fits" says, for each suggestion, whether it is done already, in this sprint, or later.

**Status: proposed (29 Nov 2026), not started.** The decisions at the end of the spec are to be confirmed by the maintainer first.

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| 0: coverage | Golden option cases for every path `cut()` takes that no golden file reaches yet; a per-operation timing example; baseline numbers | | only new golden files, deterministic | open |
| 1: modules | `src/toolpath.rs` becomes `src/toolpath/`, moves only | | no golden changed | open |
| 2: strategies | `OpPath`, the `Strategy` trait and registry; the emitter alone writes events | | no golden changed, timing ≤ +5 % | open |
| 3: dressups | Lead, entry, tabs and corner slowdown out of `cut()`; the precedence table | | no golden changed | open |
| 4: cache | `prepare` / `plan`, the per-operation cache, parallel prepare, cancellation; the app uses them | | no golden changed; cached = uncached | open |
| 5: corner relief | Dogbone and T-bone on Profile and Pocket, following the cutter | | no existing golden changed | open |
| 6: bore | The Bore operation (helical, no loose core); arcs from the generator | | no existing golden changed | open (may move) |

Next: confirm the spec's decisions, then phase 0. Start from the spec's "Background" (the golden coverage gap) and "Roadmap".

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 29 Nov 2026 | proposed | Two crates stay; modules and a dependency test instead of a workspace split | The two-crate rule already separates deciding from drawing |
| 29 Nov 2026 | proposed | Fixed dressup slots with a precedence table, not a free stack | Options stay switches on the operation; no order can be wrong |
| 29 Nov 2026 | proposed | No geometry library change in this sprint | The refactor proves itself by byte-identical goldens |

## Where the code lives

Filled in as phases land; the target layout is in the spec ("Module layout").

## Open problems carried forward

None yet. The spec's "Open questions" lists what the phases must decide.
