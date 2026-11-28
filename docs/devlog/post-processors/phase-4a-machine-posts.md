# Phase 4a: machine-bound posts, properties, folders, `.putiamachine`, the CLI

[Index](README.md) · previous: [Phase 3](phase-3-tool-numbers.md) · next: [Phase 4b](phase-4b-tx35.md)

The machine decides the post. A machine names a built-in (`"post": "builtin:grbl"`) or has its own package (`"post": "local"`);
its property values (`post_props`) reach the templates, the engine and the checks; each machine is a folder; a machine travels as
one `.putiamachine` file; `putia-gcode` takes `--machine` and `--check-post`. Gate: no built-in output changed (one new golden case,
and one reviewed change in it from the arc fitter, below). The TX-35 package is phase 4b; the GUI work (post tab, properties form,
test post, tool rack tab) is phase 4c.

## What moved where

- `src/model.rs`: `Machine.post` holds a post reference (`"builtin:<name>"` | `"local"`); new `Machine.post_props:
  BTreeMap<String, PropValue>` and `Machine.post_package: Option<PostPackage>` (`{ folder, files, hash }`). The old keys are read
  into `legacy_numbered`, `legacy_arcs`, `legacy_start_code`, `legacy_end_code` (`skip_serializing`: read, never written), and
  `Job.post` / `Job.numbered` into `Job.legacy_post` / `legacy_numbered` the same way. `Job::wcs_count`, `wcs_name`, `marlin`,
  `mach` and `dialect_name` are gone; `ProjectData` has `machine_or_default`, `post_caps`, `post_name`, `wcs_count`, `wcs_name`,
  `numbered` and `dwell_p_seconds`, all from the machine copy's post. `Machine::default()` is `builtin:grbl` with no properties.
- `src/post/machine.rs` (new): `for_machine(&Machine) -> Result<MachinePost, String>`, the one place that picks the post;
  `choice` (what a `post` value names: the old dialect names read as their built-ins, an unknown `builtin:<name>` is an error),
  `package_hash`, `load_package` (cached by content), `machine_label`. `src/post/check.rs` (new): `check_post(target, units)`.
- `src/post/mod.rs`: `PropValue` is serde (`untagged`: plain JSON values); `PropKind::expected`, `PropValue::kind_name`; the
  well-known names `LINE_NUMBERS`, `ARCS`, `START_CODE`, `END_CODE` beside `STOP_SPINDLE_BEFORE_TOOL_CHANGE` (`WELL_KNOWN` with
  their types); `Post::writes_inches` (default false; `Package` returns true for the built-ins) and `inch_refused`; `Rendered`
  gains `numbered`, `start_lines`, `end_lines`; `builtin_ref`, `Dialect::from_key`, `Dialect::post_ref`; `for_job` is gone.
- `src/post/manifest.rs`: `Package.builtin` (set by `builtin()`), `Package.prop_in_line` (which properties a template writes with
  `{prop.key}`), the type check of well-known names at load. The five built-in manifests have `[properties]` `line_numbers`, `arcs`,
  `start_code`, `end_code` (with titles and defaults false / "").
- `src/post/engine.rs`: line numbers, arcs over the whole program and the machine's code come from those properties;
  `prop_values` refuses unknown names, wrong types and a multi-line value a template writes in one line, naming the machine; the
  dropped-dwell note; the arc fitter's position from the program (below). `src/program.rs`: `Meta.numbered`, `arcs`, `start_code`
  and `end_code` are gone (`units`, `wcs`, `start_at`, `troch` stay).
- `src/toolpath.rs`: `generate` normalizes the machine copy, takes `for_machine` and passes `post_props` to `generate_with`, which
  refuses inches for a post that does not write them; `Output` gains `numbered`, `extension`, `line_ending` and the methods
  `program_text`, `file_path`, `write_program`; the start/end note counts what the post put in.
- `src/machines.rs`: `migrate`, `migrate_project`, `bool_prop` / `text_prop` / `set_prop`, `project_copy`, `apply_to_project` (what
  the GUI's `apply_machine_job` did, now core), `installed_post_note`, `config_dir` (the GUI's `toolmgr::config_dir` calls it),
  `Store` (load, save, import), `read_folder`, `machine_json`, `export_folder`, `zip_files`, `installed`. `normalize` migrates too.
- `src/sha256.rs` (new): the golden harness's SHA-256 moved into the core (the harness calls it).
- `src/lib.rs`: `load_project` calls `migrate_project`. `src/summary.rs` numbers its header when `Output.numbered`; `src/setupsheet.rs`
  and `src/replay.rs` ask the project (`post_caps`, `dwell_p_seconds`); `src/setup.rs` gives a catalogue machine its built-in ref.
- `src/bin/putia-gcode.rs`: rewritten (below). `examples/check_post.rs` deleted (`--check-post` replaces it).
- GUI: `machmgr.rs` loads and saves through `Store`, the dialect picker writes the post ref (and offers the machine's own post when
  its folder has one), the line-number and arcs switches and the start/end code boxes write `post_props` (greyed out when the post has
  no such property), `apply_machine_job` / `set_machine` / `sync_machine` / `machine_edited` use `apply_to_project`; Export writes a
  `.putiamachine`, "From a file…" reads `.putiamachine` and old `.json`. `exportui.rs` and `app/files.rs` use the post's extension
  and `Output::program_text`; the work-offset picker hides when the controller has one system; the G-code tab names the post.
- `Cargo.toml`: `zip = { version = "9", default-features = false, features = ["deflate-flate2"] }`. New in the lock: `zip`,
  `constant_time_eq`, `typed-path`, `zeroize`, `zeroize_derive`, and (macOS/BSD only) `nix` with its build dependency `cfg_aliases`;
  `flate2`, `crc32fast`, `indexmap`, `memchr` and `getrandom` were there. `THIRD-PARTY-LICENSES.txt`: `zip` and `nix` as MIT blocks,
  the other four in the generic Apache-2.0 block (all are dual- or triple-licensed with Apache-2.0); `cfg_aliases` is a build
  dependency (skipped, `about.toml`). Header counts updated. `locales`: the new texts (untranslated; they fall back to English).

## Folder layout

```
<config dir>/                 PUTIACNC_CONFIG_DIR, else ~/.config/putiacnc (Linux), %APPDATA%\PutiaCNC, ~/Library/Application Support/PutiaCNC
  machines.json.bak           the old list, kept (never deleted); .bak2, ... when a backup exists
  machines/
    index.json                {"v": 2, "def": "<default machine id>", "order": ["<folder>", ...]}
    m1/machine.json           a Machine (pretty JSON, trailing newline), without post_package
    tx35/machine.json         "post": "local", "post_props": {...}, "toolTable": [...]
    tx35/post.toml            the machine's own post (later post.rhai)
    .deleted/<folder>         machines deleted from the list, with everything in them
```

A new machine's folder is named after its id (letters, digits, `.`, `-`, `_`, others `_`, not starting with a dot, numbered when
taken); the id lives in `machine.json`, so folder and id may differ. Read: `index.json`'s order, then other folders by name (a
folder added by hand); a folder without `machine.json` is skipped, one whose `machine.json` does not read is left alone and noted,
a `machine.json` without an id gets `m-<folder>`, a second folder with the same id gets a new id (noted). Saved: `machine.json`
only when its bytes change, `index.json` likewise, post files only into a folder that has no `post.toml` yet (never overwritten:
the folder is where the post is edited), the folder of a machine that left the list moved to `.deleted/`. Each machine's
`PostPackage.folder` becomes `machines/<folder>` (a label for messages; not a path on this computer, so a shared project says
nothing about the sender's home folder).

## Migration rules

- **Machine list** (`Store::load`, the first time: no `index.json`, no machine folder, a `machines.json`): `Machines::from_json`
  (which migrates each machine), save into folders, rename `machines.json` to `machines.json.bak`. A list that does not read is left
  as it is (noted) and the app starts with the default machine; a failed save keeps the old file where it is. A second load finds
  the folders and changes nothing (test: every file's bytes before and after); an old `machines.json` that turns up again later is
  ignored once folders exist.
- **A machine** (`migrate`, also inside `normalize`): `post` `""`/`grblhal`/`fluidnc`/`mach`/`marlin` → `builtin:<key>`, anything
  else that is not a reference → `builtin:grbl` (as `Dialect::from_post` always read it), none → the old project's `job.post`, else
  GRBL; `builtin:*` and `local` are kept. `numbered` → `line_numbers`, `arcs` → `arcs`, `startCode` → `start_code`, `endCode` →
  `end_code`, each only when it differs from the built-in's default (false, blank) and the machine has no value of its own yet.
  Idempotent (test).
- **A project** (`migrate_project`, in `load_project`): the machine copy's post from its own `post`, else `job.post`, else GRBL; its
  `line_numbers` from `job.numbered` (the generator read the job's, not the machine's, so that is what the project's G-code had). A
  project without a machine copy gets one (`Machine::default()` without a post, then migrated) only when its job set a dialect or line
  numbers. Saved again, neither `job.post`, `job.numbered` nor the old machine keys are written.
- **Not kept**: a machine saved with no dialect at all (lists from before the dialect moved onto the machine) took the first
  project's on `main` (`fill_machine_from_job`); moved into a folder it is GRBL. The fixture's second machine shows it on
  `rack_two_tools` (a Mach3 project): `tests/machine_folders.rs` checks it is the one difference. `fill_machine_from_job` still fills
  a missing safe Z and units.

## Where a local post lives at generate time, and why

In the project's machine copy: `Machine.post_package` with the files and their SHA-256 (`package_hash`: each file's name, length and
text in name order). `apply_to_project` copies the machine into the project with its package only when it uses it (`project_copy`).
`for_machine` loads the package from those files (cached by content), so generating reads no file: the background generator, the
split files, the plug pieces and the CLI write the same program on any computer and in any later session, and a post edited in the
folder cannot change a saved project between two exports. The folder is where the post is edited. A mismatch with the installed
folder of the same machine id: `putia-gcode` prints a note and uses the project's copy (`installed_post_note`, `machines::installed`
reads the folders without writing); the app keeps its rule for every machine setting (the list wins when a project opens) and says
so in a warning; asking is phase 4c. Errors, each naming the machine and the folder: `"post": "local"` with no copy, a copy whose
files no longer match their hash (hand-edited project), a copy without `post.toml`, a package that does not load (with its file,
line and fix), an unknown `builtin:<name>`. Never a fall back to a built-in.

## Properties

`post_props` reach `?name:` lines and `{prop.name}` (the engine had both since phase 2) and `PostCtx`; a property left out takes
its default. Unknown names are an **error** (not a note): a typo in a hand-edited `machine.json` would otherwise leave a setting the
person believes is on (`stop_spindle_before_tool_change`, `preselect_next_tool`) at its default without a word. Type errors name
the machine, the property, the value with its kind and what the post wants (`one of "a", "b"` for an enum); an `int` value is fine
for a `number`. A text a template writes with `{prop.x}` must be one line (a line break would be a line the source map, the
numbering and the checks do not know); `start_code` and `end_code` are lines by nature and are put in by the engine. Five names are
read by PutiaCNC and must have their type at load: `line_numbers`, `arcs`, `stop_spindle_before_tool_change` (bool), `start_code`,
`end_code` (text). `stop_spindle_before_tool_change` now comes from the machine through `generate` (test with the test ATC package
as a machine's own post: the default refuses the text that changes tools with the spindle running, `false` in `post_props`
exports, and the split files and plug pieces follow).

## CLI and the output file

`putia-gcode project.json [--machine <folder>] [--imperial] [-o out]`: `--machine` reads the folder (`read_folder`, its notes as
`note:` lines) and puts its machine on the project (`apply_to_project`: post, properties, tool rack, safe Z); `-o` without an
extension takes the post's (`Output::file_path`); every file (plug pieces too) is made before the first is written. Without
`--machine`, a project copy of a local post that differs from the installed one is noted. `putia-gcode --check-post <folder |
post.toml | builtin:name> [--imperial]`: capabilities and properties (with the machine's values) on stderr, the test program on
stdout, errors with file, line and fix. Errors go to stderr as `error: …` with exit 1 (2 for a wrong command line: an unknown
option, a missing value, two projects), and no file is written.

`Output::program_text` is the file: CRLF after every line for a `crlf` post, the summary header and the split/pieces comments
included; an `lf` post as before (LF between lines, none after the last), so no built-in file changes. `gcode()` stays LF-joined
for the G-code tab, the clipboard and the goldens. The GUI export and the CLI both write `program_text`.

## Small engine items

- **User posts in inch**: refused before anything is generated, `machine "X": its post "Y" writes millimetres only (…)`
  (`generate_with` and `check_post`), not in the engine, so the engine's unit tests can still render a test package in inches.
- **`caps.dwell = "none"`**: a requested dwell is left out and the post notes how many (`This post cannot dwell …: 2 requested
  pauses (G4) were left out.`); the arc plan's scratch renders do not count.
- **The arc fitter's position comes from the program only.** A non-move line breaks a run (as it did) but gives no X/Y; a range
  starts from the program's position before it (`arcs::fit_items_from`). The golden case `arc-start-after-stop` was added first,
  generated by the unchanged fitter (commit 4e3a1ac): two profiles round the same circle with a pause "move X10 Y2 away" between, the
  second starting where the first ended (no XY move after the stop). With the fix (commit 9e86115) four files change, three lines each:
  the old fitter started operation 2 from the stop's "X10 Y2", could not fit from there, wrote the first cut as `G1` and fitted from its
  end; now operation 2 is written exactly as operation 1. Same circle either way, and both pass the cross-check; from a stale start that
  lay on the circle the old fit would have written a wrong centre. Marlin (its plain message says "X 10") and the notes did not
  change. The phase 2 test that pinned "a range that starts at its loops waits for X and Y" now expects the known position.

## Old files

- Projects (`tests/data`, `examples/projects`) load, save without `job.post`, `job.numbered` and the old machine keys, and save again to
  the same bytes (`tests/tool_rack.rs`). A machine copy gains `"post": "builtin:grbl"` (or its dialect's) when saved.
- The old machine list (`tests/fixtures/old-format/machines.json`) loads (`Machines::from_json` migrates) and moves into folders
  (`src/machines.rs`, `tests/machine_folders.rs`); it no longer saves byte for byte (the old test changed to the new rule). The tool
  library still saves byte for byte.
- Machine files exported before (`putia-cnc-machine` JSON) still import (`Machines::import` migrates).
- Not the other way: an older PutiaCNC reading a project saved by this one finds no `job.post` and reads `"post": "builtin:mach"` as an
  unknown dialect, so it writes GRBL (the fork has no such compatibility constraint; noted for the release notes).

## Equivalence beyond the goldens

- The 300 random projects of phases 2 and 3 (seeds 0 to 299, 5 dialects, mm and inch, arcs off and on, a third with "X5 Y-3" in every
  tool name, a quarter with a pause "move X10 Y2 away (clamp)" on every operation, a seventh with start and end code), through a
  temporary test (not committed) on `main` and on this branch with the fitter fix: 6,000 files each, `diff -r` empty (G-code, notes,
  times, move count, every `Move.stop`; 1,345,140 arc lines, 13,848 stop lines, the same 100 refusals). The fitter change shows only in
  the constructed golden case.
- Every `tests/data` and `examples/projects` project, mm and inch, with `putia-gcode` of `main` and of this branch: identical files
  and notes (the only difference: `error:` before the message for the `.snapshot.json` files, which are not projects).

## Timing

Release build, this container, `gen_time`, `main` and this branch alternately, two rounds (median of 7, 5 for the big ones):
sample-shaped-relief 0.140 / 0.139 s on `main`, 0.136 / 0.157 s here; `BUSY=60` arcs off 1.476 / 1.509 s against 1.495 / 1.477 s;
arcs on 1.781 / 1.506 s against 1.634 / 1.587 s. Within the run-to-run noise: picking the post (a machine clone, `normalize`, a
static lookup or a cached package) costs nothing measurable.

## Gate: what was run

- `cargo test --workspace`: 50 test binaries, 828 passed, 0 failed, 12 ignored (phase 3: 48, 796). `cargo clippy --workspace
  --all-targets -- -D warnings`: clean.
- `git diff --stat main -- tests/golden tests/data`: only `tests/golden/arc-start-after-stop/` (10 files, new) and its row in
  `tests/golden/README.md`; no existing golden, notes file or snapshot changed.
- Migration: `tests/machine_folders.rs` (temp config dir with the old `machines.json`: folders, backup, a second load and save change
  no byte; every test project on each moved machine writes what it writes on the old machine through `load_project`). By hand: those
  52 programs (13 projects x 2 machines x mm/inch) with `main`'s `putia-gcode` and this branch's: identical; with `--machine` on the
  folders the app made from that file, 48 identical and 4 explained (`rack_two_tools`: `--machine` brings the folder machine's empty
  tool rack, so `T1`/`T2` instead of the project's `T5`/`T7`; and the dialect-less machine is GRBL, above).
- CLI: a temp folder with `two_ops_toolchange`'s machine as `"post": "local"` and the GRBL built-in's `post.toml`: `--machine … -o
  local` writes `local.nc`, the same 9,270 bytes as the built-in (also for `pocket_island` and `rack_two_tools`, Mach3, in
  `tests/cli.rs`). `--check-post builtin:grbl|grblhal|fluidnc|mach|marlin`: exit 0, 32/32/32/33/30 lines (GRBL's is the program in
  `docs/posts/authoring.md`, checked by the test); a broken package: exit 1, `…/broken/post.toml:5: on_dwell: {P} writes its letter
  itself: write {P}, not P{P}`, nothing on stdout. A project whose machine says `"post": "local"` with no copy: exit 1, `error: machine
  "My CNC machine" uses its own post ("post": "local"), but this project carries no copy of it: …`, no file.
- UI: `cargo build -p putiacnc-gui`; `PUTIACNC_CONFIG_DIR=<copy of the old machines.json> scripts/shot.sh -e PUTIACNC_SHOW_MACHINES=1
  tests/data/rack_two_tools.project.json`: the app moved the list into folders (`m1`, `m2`, the project's machine; `machines.json.bak`),
  the Machines window lists "My CNC machine", "Second" and the project's "My CNC machine (2)" (in use), "G-code output for" reads Mach3 /
  LinuxCNC, the footer the migration note. `scripts/shot.sh -e PUTIACNC_TAB_GCODE=1 tests/data/rack_two_tools.project.json`: "Output for
  Mach3 / LinuxCNC", "G-code (480 lines)", `T5 M6 (Tool 5: 1/8in flat end mill)` after `G0 Z5`, status bar 480 lines and 5594.2 mm: as in
  phase 3.

## Tests added in phase 4a

- `src/machines.rs`: old lists in the new form (dialects, properties, nonsense, an unknown built-in kept), migration once and keeping
  a machine's own values, an old project gets a machine copy only when needed (and saves without the old keys), properties read, set
  and kept minimal; folders: the old list moved once (bytes, backup, index, a second load and save, an old file turning up again), a
  broken list and an existing backup, save/read/order/hand-made folders/broken folders/deletion to `.deleted`, a `.putiamachine` round
  trip (same bytes, same post hash, same G-code, taken id and folder, a restart), paths outside the folder (five forms), not a zip, no
  or a bad `machine.json`, one top folder and extra files, a broken post imported and reported but not exported, the installed-post
  note and `project_copy`.
- `src/post/machine.rs`: post choice (references, old names, unknown), built-in or own package (and the cache), missing, broken,
  changed and incomplete packages naming machine and folder, the hash.
- `src/post/check.rs`: every built-in, an unknown built-in. `src/sha256.rs`: the standard vectors and two padding cases.
- `src/post/tests.rs`: properties from the machine in templates (bool, number, enum, text, an int for a number), wrong types and
  unknown names naming machine, property and type (also on a built-in), one-line values, well-known names' types at load, the
  dropped-dwell note (and arcs around a dwell not counting twice), the fitter ignoring X/Y in a stop and in a Mach3 tool line, a range
  starting from the program's position; the existing tests set line numbers, arcs and start/end code through properties; the built-ins'
  properties pinned.
- `tests/cli.rs`: a built-in's copy as the machine's own post gives the same bytes and notes (three projects), missing/broken/empty
  own post and bad command lines (exit codes, messages, no file), `-o` without extension, stdout, a CRLF `.tap` post (CRLF on every
  line, the same lines), `--check-post` on every built-in (the doc's program), a broken package, a machine folder with its values and
  a mistyped property, inch refused for a user post; the installed-post note.
- `tests/machine_folders.rs`: the migration gate above (and an ignored helper, `MIGRATE_CONFIG=<dir>`).
- `tests/tool_rack.rs`: a user post refused in inches (replaces the phase 3 test that saw the cross-check refuse it), an unknown
  property is an error, the spindle-stop property from the machine through `generate`, the old machine list loads in the new form.
- `tests/golden.rs`: the case `arc-start-after-stop`; the harness puts its machine on through `apply_to_project` with properties.
- `gui/src/machmgr.rs`: the manager's post ref, line-number property, rack and own package reach the project copy and the G-code;
  back on a built-in the copy carries no package.

## Open problems

- **The app's list wins** when a project opens (`sync_machine`, as for every machine setting): a project copy of a local post that
  differs from the folder's is replaced, with a warning. Phase 4c's prompt should ask, as the spec says.
- **Switching a machine's post** keeps its `post_props`: a property the new post does not have is then an export error. The built-ins
  share their four properties, so the 4a picker never hits it; 4c's post tab must drop or carry over values when the post changes.
- **`--machine` replaces the project's tool rack** with the folder machine's (the rack belongs to the machine). Right by the spec, but
  a project made on a rack-less copy of a machine loses its slots on the command line; worth a note in the CLI help if it bites.
- **A machine saved with no dialect** becomes GRBL when moved into a folder (on `main` it took the first project's).
- **Older builds** read a project saved by this one as GRBL (no `job.post`, an unknown `builtin:` dialect).
- **Two folders with one machine id** (a folder copied by hand) give the second a new id each load until the app saves; the CLI reads
  read-only, so its id is not stable there. `installed_post_note` matches by id only.
- **GUI tests write the real config dir** (`App::new` loads and saves the machine folders under `config_dir()`), as they wrote
  `machines.json` before. CI runs in a throwaway home; locally, set `PUTIACNC_CONFIG_DIR`.
- **`ProjectData::post_caps` falls back to GRBL's caps** when the machine's post does not load (for the window only: the work-offset
  picker then offers G54 to G59); the export fails with the reason.
- **`replay` asks the model for the dwell unit** (`dwell_p_seconds`, from the post's `caps.dwell`), which loads the machine's package
  (manifest and templates, not the engine): a fact about the controller, as `Job::marlin()` was. If that ever matters, pass the unit in.
- `Machines::to_json` (the old list format) is now only used by tests, and `Machines::export_machine` (old JSON export) by none; kept
  for the old import path's tests.
- The start/end note counts the lines the post put in: a `comments = "none"` post leaves comment lines of the machine's code out and
  does not count them.

## Traps for phase 4b (the TX-35 package)

- **Ship it as a machine folder**: `machine.json` with `"post": "local"`, the rack (`toolTable`), `inches: false` (a user post is mm
  only: an inch machine refuses to export), `post_props` for `stop_spindle_before_tool_change` and `preselect_next_tool`; `post.toml`
  beside it, `line_ending = "crlf"`, `extension = "tap"` if VCarve's name is wanted. Compare `Output::program_text` (CRLF) with the
  VCarve files, not `gcode()` (LF); the goldens use `gcode()`.
- **Leave out `line_numbers`, `arcs`, `start_code`, `end_code`** unless the TX-35 wants them: the machine manager greys those controls
  out, and a value in `post_props` for a name the package lacks is an export error. `arcs` left out still fits trochoidal loops.
- **Still open from phases 2 and 3**: the generator's `SpindleOn` also reaches `on_command` (`M3 S18000` after `S18000M03`), its
  `SpindleOff` before a change doubles `?stop_spindle_before_tool_change: M5`, `{Z:park}` writes the current height (the IR's park
  has no Z; a real park height needs `ProgramEnd.park` with Z, or the cross-check refuses the text), and VCarve's `G54 X0 Y0` after
  `G53 G0 Z0` trips the "nolift" hazard (keep the spec's order).
- **`Store::save` never overwrites `post.toml`**: phase 4c's "Customise" must write the copied built-in itself, and "Reload" must re-read
  the folder (`read_folder`) and put the new package on the list machine and, by `apply_to_project`, on the project.
- **`PostPackage.folder` is a label** (`machines/<folder>`), not a path; `Store::folder_of(id)` gives the real folder.
- The tool rack tab (4b/4c) edits the list machine; `machine_edited` → `apply_to_project` puts it on the project copy, as for every
  other machine setting.


## Phase 4a review fixes (28 Nov 2026)

Scope correction from the owner: preserving legacy settings and machines is no longer a requirement. The two review findings about
legacy dialect migration and interrupted legacy migration are removed from the acceptance criteria. The old comparative migration
gate (`tests/machine_folders.rs`) is removed. Existing compatibility readers and unit tests remain as best-effort support for old
examples and fixtures; the migration observations above describe the original implementation, not a release guarantee.

The four remaining review findings are fixed:

- Inline property defaults take the same validation path as machine overrides, including enum defaults and the CR/LF check. A
  semicolon comment cannot hide a newline followed by an untracked command through a default. Multiline `start_code` remains valid
  when it is not interpolated inside a template line.
- `post.extension` is checked when the manifest loads, with its source line. Empty means no suffix; otherwise it is a portable file
  suffix beginning with an ASCII letter/digit and containing letters/digits, `_`, `-` or internal dots, without a trailing dot.
  A path such as `../tap` fails both lint and export with exit 1 instead of reaching `Path::with_extension` and panicking.
- `installed_post_note` compares the effective post selection: unused local files beside an installed built-in do not suppress the
  warning for a project's local post with the same file hash. The CLI keeps the project's copy and reports the selected built-in;
  GUI synchronization shows its existing warning before using the installed selection.
- `Output.comments` carries the selected post's comment style into `summary::add_header` and split annotations. `none` adds no
  annotations; `semicolon` uses semicolon comments; numbering and CRLF remain consistent for whole, split and plug-piece programs.

**Reviewed golden change:** 89 Marlin `.nc` files change only whole-line summary/split comments from `(text)` to `; text` (with the
comment contents trimmed as the post engine already does). Every changed line was checked against that exact transformation;
line counts, executable commands, moves, notes, other built-in snapshots and all `tests/data/tx35/` reference fixtures are unchanged.
This intentionally corrects Marlin's exported comment syntax; the earlier no-output-change statement does not cover this fix.

Regression coverage: post-engine defaults/enum defaults and portable suffixes; real CLI lint/export failures with no file written;
CLI and GUI post-switch warnings with unchanged package files; whole, per-operation, per-tool and separate-plug exports using
semicolon/no comments, continuous line numbers and uniform CRLF (`tests/post_exports.rs`).

Validation after the review fixes:

- `cargo test --workspace`: 50 test binaries, 833 passed, 0 failed, 11 ignored (the removed legacy gate included one ignored helper).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. `cargo build -p putiacnc-gui`: passed.
- Real `putia-gcode --check-post` and project exports reject the multiline-default and path-extension reproductions with exit 1,
  no output file. A `comments = "none"` export contains neither a summary nor parenthesized annotations.
- The built GUI opened a current-format local-post project while the installed machine selected `builtin:mach` with the same
  retained `post.toml`. The visible warning banner reported the change and the G-code panel showed Mach3 / LinuxCNC.
