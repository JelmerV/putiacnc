# Devlog

What was built, why, and what the next person has to know: one folder per piece of work, one file per phase, written when
the phase lands. It is history, not a guide. An entry describes the code as it was at its commit; for how things work now,
read `ARCHITECTURE.md`, the spec and the guides in [`docs/`](../README.md).

| Folder | Work | Spec |
|---|---|---|
| [`post-processors/`](post-processors/README.md) | The post-processor plugin system and machine-bound posts: golden files, the IR, the post engine, tool numbers, machine folders, the TX-35 package, the machine manager (phases 0–4c) | [`post-processor-spec.md`](../post-processor-spec.md) |

## Writing an entry

- One file per phase, named `phase-<n>-<short-name>.md` so the folder lists in order. A fix to a phase after it merged goes
  at the end of that phase's file as its own `##` section (with the date or "After phase n" in the title), not in a new file.
- The phase is the `#` title, then the line of links (index, previous, next), then one paragraph: what changed and the gate.
- The sections the entries share: what moved where, decisions, the gate and what was run, timing, tests added, open
  problems, traps for the next phase. Leave out the ones that have nothing to say.
- Pictures of a phase go in `screenshots/<phase>/` beside the files.
- Add the new file to its folder's README and give the previous file a `next:` link.
