# Files written by PutiaCNC

Kept to prove that PatioCNC opens what PutiaCNC (this fork before the rebrand, or upstream) wrote, translated in one step at load
into the current format (rebrand decision D2, `src/legacy.rs`, rows L-PUTIA-xx of `docs/legacy.md`), and that it never writes the
old names back. Do not rewrite them in the current format: their old names are what they are for.

| File | What it is | Twin in the current format |
|---|---|---|
| `two_ops_toolchange.putia` | a project (`"app": "putia-cnc"`, `.putia` extension) | `tests/data/two_ops_toolchange.project.json` |
| `tools.json` | an exported tool library (`"app": "putia-cnc-tools"`) | `libraries/amana.json` (its first two tools) |

The `.putiamachine`, `.putiabackup` and recovery cases are built in their tests from current files, renamed.
