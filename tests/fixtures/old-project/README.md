# Projects saved by versions before 0.8.0

Kept to prove that an old project still opens (its drawing, tools and operations) but that its machine is not converted: it opens
with a note, and cannot export until a machine is chosen (`machines::old_machine_note`, tested in `src/machines.rs` and
`tests/cli.rs`). Do not rewrite them in the current format: being old is what they are for.

- `rack_two_tools-v0.7.6.project.json`: `tests/data/rack_two_tools.project.json` as it was at 02e9921 (version 0.7.6, before the
  machines moved into folders): the job holds the dialect (`"post": "mach"`) and so does the machine copy.
- `slow_inlay-v0.7.0.project.json`: `tests/data/slow_inlay.json` as the upstream app saved it, at 8c552f5 (version 0.7.0): the machine
  copy holds `"post": ""` (GRBL in those versions) and `"numbered": false`.
