# Devlog

What was built, why, and what the next person has to know. One folder per sprint, one file per phase of it, written when the
phase lands. It is history, not a guide. An entry describes the code as it was at its commit; for how things work now, read
`ARCHITECTURE.md`, the specs and the guides in [`docs/`](../README.md).

| Sprint | Work | Spec |
|---|---|---|
| [`post-processors-and-machines/`](post-processors-and-machines/README.md) | Pluggable post-processors and machines: golden files, the IR, the post engine, tool numbers, machine folders and `.putiamachine`, the TX-35 package, the machine manager (phases 0–4c) | [`post-processor-spec.md`](../post-processor-spec.md) |

The next sprint, on the architecture's pluggability and plugin systems, gets its own folder here (for example
`plugin-architecture/`) with its own README, and a row in this table.

## Writing an entry

- A new sprint: a new folder named after its work, with a README that links its spec and lists its phases.
- One file per phase, named `phase-<n>-<short-name>.md` so the folder lists in order. A fix to a phase after it merged goes
  at the end of that phase's file as its own `##` section (with the date or "After phase n" in the title), not in a new file.
- The phase is the `#` title, then the line of links (index, previous, next), then one paragraph: what changed and the gate.
- The sections the entries share: what moved where, decisions, the gate and what was run, timing, tests added, open
  problems, traps for the next phase. Leave out the ones that have nothing to say.
- Pictures of a phase go in `screenshots/<phase>/` inside the sprint's folder.
- Add the new file to the sprint's README and give the previous file a `next:` link.
