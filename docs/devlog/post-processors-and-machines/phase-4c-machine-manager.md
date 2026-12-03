# Phase 4c: the machine manager's Post and Tool rack tabs, Test post, the G-code link

[Index](README.md) · previous: [Phase 4b](phase-4b-tx35.md) · next: [Phase 5 plan](phase-5-plan.md)

The machine-bound posts get their user interface. The machine manager has three tabs (Machine, **Post**, **Tool rack**), a **Test post**
window, a question when a project's copy of its post differs from the installed one, an import window for `.putiamachine` files (File →
Import machine… / Export machine…), capability warnings in the export window, and the G-code tab and the 3D preview linked through the source
map. Every decision is in the core with a test; the windows draw and call it. Gate: no G-code changed (`git diff --stat 2b426fb -- tests/golden
tests/data` is empty).

## What each window calls in the core

| Window | Core |
|---|---|
| Post tab: the post picked | `machines::set_post` (keeps the property values the new post shares, of a kind it accepts and not its default; drops and names the others) |
| Post tab: Customise… | `Store::customise(ms, id, replace)` (writes the built-in's `post.toml` into the folder, switches to `"post": "local"`; `Customised::Exists` when a `post.toml` is there and `replace` is false) and `Store::use_own_post` (keep the one in the folder) |
| Post tab: Open folder, Reload | `Store::folder_of`; `Store::reload` (the folder's post files onto the list machine, notes when a local post has none) |
| Post tab: capabilities, errors | `post::describe::caps_summary`; `machines::post_issues` (the load error with file, line and fix; a missing or changed copy; values the post refuses) |
| Properties form | `Package::properties_in_file_order`, `post::props::parse_input` / `input_text` / `is_length`, `Package::check_prop` (the engine's `prop_values` uses the same `props::check`), `Package::prop_one_line`, `machines::set_prop` |
| Test post | `post::check::check_machine` (also what `check_post` calls for a machine folder) and `post::check::post_source` |
| Tool rack tab | `toolnum::rack_problems`, `free_slot`, `sorted` (and `same`, the clash rule `resolve` uses) |
| Tool manager's slot | `toolnum::slot_of` |
| The question at open | `machines::post_difference`, `apply_keeping_post` (`installed_post_note` is built on `post_difference` too) |
| Safe Z | `machines::DEFAULT_SAFE_Z` in `Store::load`, `Store::import`, `Machines::import` and `adopt`; `Machines::adopt_from_project` |
| G-code tab ↔ 3D preview | `Output.source`, `Output::insert_lines`, `gcodelink::event_lines` / `step_for_line` / `lines_for_step` |
| Export window | `post::describe::export_info` (name, extension, line ending, warnings) |
| Import window | `machines::preview_import`, `Store::import`, `Store::import_replacing`; export: `machines::export_folder` |

## Decisions

- **A value equal to the post's default is not stored** (`machines::set_prop`, as phase 4a had it; `props::carry_over` does the same when the
  post changes). `machine.json` holds only what differs, a setting switched on and off again gives back the same bytes, and a machine follows
  its post's default when the post's author changes it (a Reload then changes the G-code). The alternative, storing every value the form
  shows, would freeze the defaults of the day into every machine and make a changed default invisible.
- **One check for the form and the export.** `post::props::check` (through `Package::check_prop`) decides whether a value fits a property:
  its kind (a whole number is fine for a number), a finite number, one line for a text a template writes in a line. The engine's `prop_values`
  calls it and words the export's error with the machine and post names; the form shows the short message (`PropProblem::message`) under the
  field and never saves a refused value. Lengths: only the well-known `park_z` is known to be one (mm, work Z, `props::is_length`); it is shown
  and typed in the app's length units (an inch value rounded to a micrometre). A post's other numbers have no unit PutiaCNC knows.
- **The order of the form** is the manifest's (`Package::prop_at`, `properties_in_file_order`). `properties()` stays by name, as before:
  the `--check-post` summary and the tests that pin it are unchanged.
- **The phase 4a controls moved into the form.** "G-code output for", line numbers, arcs, the start and end code and "Copy test lines" left
  the Machine tab for the Post tab: one control per setting.
- **Customise** copies the built-in's text unchanged, name included (`(PutiaCNC - GRBL)` stays), so the G-code is the same until the file is
  edited (tested on a generated program). It writes `post.toml` itself because `Store::save` never overwrites one; a file that is already in
  the folder (a machine customised before, then put back on a built-in) is replaced only after asking, or kept.
- **Reload reads the post files only**, not `machine.json`: the list in memory is the app's (it is saved over `machine.json`), and Reload is
  for a post edited in the folder.
- **The installed post against the project's copy.** When a project opens and `post_difference` finds a difference (the installed machine
  selects a built-in now, or its own post has other files), the installed post is applied at once, as before, and the question opens: "Use the
  machine's current post" (nothing more to do, a banner says which is in use), "Keep the project's post" (`apply_keeping_post`: the post, its
  values and its package stay the project's, the rest of the machine follows the list), or closed without an answer (the old banner: the
  installed one is used). "Keep" is remembered in the session (`App.kept_post`) so that closing the machine manager or editing the rack does
  not take it away; picking a machine or changing that machine's post on the Post tab ends it. There are no dates to show (the copy carries a
  hash, not a time), so the window shows both posts' names and hashes, the installed folder, how many lines of each file differ (a
  longest-common-subsequence count) and which settings differ.
- **The safe Z quirk.** A machine of the list always has a safe Z: one loaded without (`Store::load`, the migration of an old list, both
  imports, `adopt`) gets `DEFAULT_SAFE_Z` (5 mm, what the form showed for `None` anyway). The GUI's `fill_machine_from_job` no longer fills it
  from the open project (it still fills the units). A project's own machine copy without one is adopted with that project's safe Z
  (`adopt_from_project`): it is the project the machine came with. `normalize` and `Machines::repair` are unchanged, so a project copy and the
  CLI's `--machine` folder behave as before (generation reads `job.safe`).
- **The source map after summary, split and pieces.** `Output.source` keeps `Rendered.source`; the lines added afterwards go through
  `Output::insert_lines`, which inserts `None` entries: the summary header (numbered programs are numbered again, the map is unchanged by that),
  a split file's top comments and its "After this file" line. A plug piece renames its stock comment in place: the line keeps its event. Tested
  by re-rendering each output's program with its post and finding every post line, with its event, in the output in order (numbered, split per
  tool and per operation, plug piece, TX-35).
- **The line ↔ step link.** `replay` still makes the preview's steps from the text (each knows its line). `gcodelink` links them through the
  source map: an event is one place, so every line of the event of the step in progress is highlighted (a TX-35 tool change is `M06T11` and
  `G43H11`), a click on any of its lines goes to just before its first step, and a line without an event (header, split comments, the machine's
  own code) stands for itself. The 3D preview draws the steps of the highlighted lines in amber (the selection blue disappeared against
  operation 1's colour). Nothing in the link reads the dialect.
- **The export window** opens when the program can be split or the post has something to say (`export_info` warnings), so a one-operation
  TX-35 job shows its warnings too. The ATC warning lists the slots and offsets the program's `ToolChange` events carry (what the G-code
  writes); the first-use warning appears only for a split export of a tool changer with a tool numbered by first use (phase 3's open problem).
- **Import replacing a machine**: the old machine leaves the list, its folder goes to `machines/.deleted/` like a deleted machine's, and the
  file is imported with the same id. Adding as a new machine is the old behaviour (a new id, a numbered name).
- **Tool ids are never shown.** The rack, the import window and the tool manager name a tool by its name and size; a tool the library does not
  have is "a tool not in this library". The rack's picker offers the project's own tools first (a library can hold two tools of one name).
- **Translations.** Every new text and the untranslated texts of phases 3 to 4b (verify, the cross-check, the summary, the park note) are in
  `locales/template.json` and `locales/it.json` (1957 of 1957 translated). The titles of the built-ins' and the TX-35's properties are marked
  for translation (`posttab::TITLES`, a test checks the list is complete) and shown through `tr_dyn`; a post's own titles are shown as written.
  The Italian that wants a second opinion is in `locales/it-review.csv` (the `review` table with the doubt in the Note column), a convention
  now described in `docs/translating.md`.

## What moved where

- `src/toolpath.rs`: `Output.source`, `Output::insert_lines`. `src/summary.rs` (`add_header`) and `src/split.rs` add their lines through it.
- `src/gcodelink.rs` (new).
- `src/post/props.rs` (new): `PropProblem`, `check`, `Package::check_prop`, `prop_one_line`, `properties_in_file_order`, `is_length`,
  `parse_input`, `input_text`, `carry_over`. `src/post/engine.rs`: `prop_values` uses `props::check`. `src/post/manifest.rs`: `Package.prop_at`.
- `src/post/describe.rs` (new): `caps_summary`, `line_ending_name`, `ExportInfo`, `export_info`.
- `src/post/check.rs`: `check_machine`, `post_source`; `check_post` calls `check_machine` for a machine folder.
- `src/toolnum.rs`: `same`, `RackProblem`, `rack_problems`, `slot_of`, `free_slot`, `sorted`; `resolve` finds clashes with `same`.
- `src/machines.rs`: `DEFAULT_SAFE_Z`, `fill_list_defaults`, `Machines::adopt_from_project`, `set_post`, `PostIssue`, `post_issues`,
  `Customised`, `Store::customise` / `reload` / `use_own_post` / `import_replacing`, `PostDifference`, `post_difference`, `apply_keeping_post`,
  `ImportPreview`, `preview_import`; `installed_post_note` built on `post_difference` (same text); `read_post_files`.
- GUI: `machmgr.rs` (the tabs, `MachTab`, the trimmed Machine form, the ⚠ mark in the list, `sync_machine` with the question,
  `answer_post_question`, `post_changed`, `machine_edited` honouring "keep", `import_machine_dialog` / `export_machine_dialog`), new
  `posttab.rs`, `racktab.rs`, `testpost.rs`, `postask.rs`, `machimport.rs`, `walkthrough.rs` (tests); `toolmgr.rs` (the slot in the list and
  the "Rack slot" row); `exportui.rs` (post info and warnings, `post_info` cached per output); `app/files.rs` (when the export window opens);
  `view3d.rs` (`step_lines`, `current_gcode_lines`, `gcode_source`, the amber steps); `panels/mod.rs` (the highlighted range);
  `panels/menu.rs` (Import machine…, Export machine…); `app/mod.rs` (the new state and `PUTIACNC_MACH_TAB`, `MACH_SEL`, `TEST_POST`,
  `IMPORT_MACHINE`, `GCODE_LINE`, `TOOL_SEL=id:`); `audit.rs` and `tips.rs` (below).
- `scripts/shot-sweep.py`: eight states (Post tab TX-35 and GRBL, Tool rack, Test post, the tool manager's slots, the export window of the
  TX-35, the import window, a TX-35 G-code line with its step).
- Docs: this section, the spec's "As built (phase 4c)", `docs/testing.md`, `docs/translating.md`, `docs/posts/authoring.md`, `ARCHITECTURE.md`,
  `examples/machines/tx35/README.md` (install by import, the rack and the settings in the app).

## Tests added in phase 4c

- `src/gcodelink.rs`: the source map after the summary (numbered, mm and inch), split files (per tool and per operation) and a plug piece;
  the TX-35 program: the tool change one event of two lines, a modal move its own step, every step's highlight holding its line and a click
  coming back to the event's first step, `on_open` one event; lines without an event.
- `src/post/props.rs`: the form's check is the export's (kinds, a whole number for a number, NaN, unknown, one line, enum), the export's
  messages for the same values; a field read in mm and inches; the values carried over between GRBL, the TX-35, Mach3 and Marlin; the file order.
- `src/post/describe.rs`: the capabilities of the five built-ins, the TX-35 and a no-arcs post without an extension; the export warnings for
  the TX-35 (slots and offsets, no comments, nothing more in a split with rack slots), GRBL (none), Mach3 numbered by first use (slots, and the
  per-file numbers only when split), Marlin, a no-arcs post, a post that does not load.
- `src/post/check.rs`: Test post and `--check-post` are one function (equal reports on the TX-35 folder), a built-in machine with its values,
  the source shown, a broken post's error.
- `src/toolnum.rs`: each row's problems, the messages naming other rows by slot, the clash `resolve` refuses, `slot_of`, `free_slot`, `sorted`.
- `src/machines.rs` (`tests_4c`): a machine loaded without a safe Z, an import, a project's own machine; Customise (folder made, same G-code,
  the question, keep, replace, refused on a local post and without a folder); Reload, a broken edit's issue with file and line, a missing file,
  refused values and `set_post` clearing them; the difference between two posts (names, hashes, lines, settings) and the CLI note; keeping the
  project's post; the import preview, replacing a machine (one machine, the id kept, the old folder aside), a broken post in the preview.
- `gui/src/machmgr.rs`: the question (installed in use, dismissed → warning banner), keeping the project's post until the post changes, "Use
  the machine's" with its banner, the safe Z not taken from the open project, the rack and the post tab reaching the project.
- `gui/src/walkthrough.rs`: the walk-through (below). `gui/src/posttab.rs`: every shipped title is translated. `gui/src/audit.rs`: 16 new
  states, each in mm and inches at 1500×1000 and 1354×640 (57 in all). `gui/src/tips.rs`: the Post tab of GRBL and the TX-35, the Tool rack tab,
  the tool manager's slot row; "Line numbers" left the Machines window test (it is a setting of the post now).

## The walk-through

`gui/src/walkthrough.rs` drives the `App` as a user would, with frames of the whole window drawn between the steps, in a config folder of
its own: File → Import machine… with the `.putiamachine` of `examples/machines/tx35` (the import window shows TX-35 ATC, its own post, two
rack slots, no machine with that id; Import installs it in `machines/tx35`, opens the machine manager on it); `tests/data/tx35_two_tools.project.json`
opened (its copy is the installed post: no question); the Tool rack emptied, then two slots added with the job's tools picked from the
library by name (T11 6 mm, T10 3 mm; no row problem, the project's copy has them); `park_z` typed as "high" (refused, not saved) and "31.5"
(saved, on the project's copy); Test post opened (its report: `property park_z = 29.52, the machine's: 31.5`, `G43H1` in the program);
Export G-code… as one file; `putia-gcode tests/data/tx35_two_tools.project.json --machine <the installed folder> -o cli.nc`. The two files are
the same bytes, CR LF after every line, with `M06T11`, `G43H11` and the park `G0Z31.500`, `G0X0.000Y0.000`, `M30`. It passes.

## Gate: what was run

- `cargo test --workspace`: 51 test binaries, 882 passed, 0 failed, 12 ignored (phase 4b: 859). `cargo clippy --workspace --all-targets --
  -D warnings`: clean. `git diff --stat 2b426fb -- tests/golden tests/data`: empty (no golden, notes file or snapshot changed).
- CLI: `putia-gcode tests/data/tx35_two_tools.project.json --machine examples/machines/tx35 -o out`: exit 0, the arcs note only, "306 lines,
  cutting 2133.5 mm", the same bytes as `tests/golden/tx35/tx35-stop-on.nc`. `--check-post examples/machines/tx35`: exit 0, the capabilities
  and the four properties with the machine's values, 31 program lines, the dropped-dwell note.
- The walk-through (above): the app's export and `putia-gcode`'s are the same bytes.
- UI, `cargo build -p putiacnc-gui` and `scripts/shot.sh` (each picture with a fresh `PUTIACNC_CONFIG_DIR`, `machines/tx35` copied in where
  the TX-35 is installed; the pictures are in [`screenshots/phase-4c/`](screenshots/phase-4c/)), opened and checked: the Post tab of a GRBL machine (the built-in,
  "manual tool change, XY arcs, mm and inches, LF .nc", line numbers, arcs and the start/end code as settings), of the TX-35 (its own post,
  "ATC, G43 H, XY arcs, no dwell, no comments, mm, CRLF .nc", its four settings in the file's order, `park_z` 29.52 mm and, with
  `PUTIACNC_UNITS=in`, 1.1622 in) and of a broken TX-35 post (`machines/tx35/post.toml, line 12: unknown variant `spiral`…`, "This machine
  cannot export until this is fixed.", ⚠ in the list); Test post for the TX-35 (`post.toml` beside the 31-line program, the summary above);
  the Tool rack tab with T11 6 mm and T10 3 mm; the tool manager with `T11`/`T10` in the list and "Rack slot T11, H11 on "TX-35 ATC"";
  the question (both posts, hashes, the folder, the two differences); the export window of the TX-35 project (post, `.nc, CRLF line endings`,
  the tool-changer warning with `T11/H11, T10/H10` and the no-comments warning); the import window (new, and replacing with its question,
  tools of an empty library shown as "a tool not in your library"); a G-code line selected with its step drawn in amber in the 3D preview for
  GRBL (`G1 Y55.873`, line 36) and for the TX-35 (`Y54.600`, line 20, a modal move without a motion word).
- `scripts/shot-sweep.py --only dialog-machines,dialog-tools,tab-gcode,3d-paused,dialog-test-post,dialog-export,dialog-import,3d-gcode-line`
  (12 states at 1354×640 and 1500×900) against a baseline taken with `main`'s binary: no problem in any picture; the G-code tab and the paused
  3D preview unchanged; changed where intended (the Machine tab's tabs and the post controls gone from it, the tool window's slot row, the new
  states).

## Open problems

- **Two tools of one name in a library**: the rack's picker shows both alike (the job's own are offered first). A library tool that differs
  from the project's in id only is a second tool to the rack.
- **"Keep the project's post" lasts for the session**: reopening the project asks again (the project's copy is saved with it; the installed
  folder is not changed). Saving the answer in the project would need a field of its own.
- **The difference summary counts lines**, it does not show them; a short diff view would help a post author.
- **Reload reads only the post files**: a `machine.json` edited by hand while the app runs is overwritten by the app's next save, as before.
- **The 3D preview's operations on a comment-free post**: `replay` learns the operation from the `(Operation k: …)` comments, so a TX-35
  program plays as one operation (one colour, hiding an operation hides none). The source map could tell `replay`'s steps their events'
  operations, but `replay` is meant to read the text alone; left as it is.
- **Test post renders in the machine's G-code units**: an inch machine with a user post shows the inch refusal, which is what `--check-post
  --imperial` prints for it.
- The export window caches its post info per output version and number of property values; a change that keeps both (a value edited to
  another value) shows the new warnings after the next generation, which every edit starts anyway.

## Traps for phase 5 (Rhai)

- **`post_issues` and the form assume a TOML package.** A `post.rhai` must give its properties (`PropDef`, with their place in the file for
  `properties_in_file_order`) and its load errors with file and line the same way, or the Post tab shows nothing useful.
- **The source map must stay the engine's.** `gcodelink`, the cross-check (the machine's own code) and `Output::insert_lines` rely on
  `Rendered.source` being one entry per line written by the engine; a Rhai handler must not be able to write lines past it or set it.
- **`props::check` is the only gate for property values**: a Rhai post reading `props` must go through `prop_values` too, or the form and the
  export disagree.
- **`check_machine` is the Test post**: whatever a Rhai post needs to render the test program (its scripts) must come from the machine's
  `PostPackage.files`, never from the folder at render time, or Test post and the export can differ.
- **Customise copies the built-in's TOML**; a built-in that becomes Rhai needs Customise to copy every file of the package.
- **The import window and `preview_import`** load the post to say whether it loads: loading a Rhai script must be safe on an untrusted file
  (no file or network access, a time limit) before it is shown in that window.

## After the sprint: pre-release cleanup

29 Nov 2026, before v0.8.0. The maintainer's decision: **settings and machine lists from before v0.8.0 are not carried over**. Old
project files still open (their drawing, tools and operations), but their machine is not converted; the person chooses it again.
Nothing old may be read silently as GRBL. So the readers that turned old values into new ones went, and what is left refuses them by
name.

What was removed, and why:

- **The machine list's move into folders** (`Store::migrate_legacy`, `LEGACY_FILE`, the `machines.json.bak` files) and **`migrate()`**
  (the dialect name to `builtin:<name>`; `numbered`, `arcs`, `startCode`, `endCode` to properties). A config folder that still holds a
  `machines.json` starts with the default machine and one note naming the file; the file is never changed.
- **`migrate_project`** and `Job.legacy_post` / `legacy_numbered`, the `Machine.legacy_*` fields. An old project loads (serde ignores
  the old keys); its machine copy is kept as it was. `machines::old_machine_note` gives "This project was made with an older version of
  PutiaCNC: choose its machine again", the app shows it as a banner and neither adopts the old machine nor puts another on the project,
  `putia-gcode` prints it as a `note:`. An old project without a machine copy whose job names a dialect or line numbers gets a machine
  copy with no post, for the same reason.
- **`Dialect::from_post` and `builtin_ref`**, which read any old dialect name (and anything unknown as GRBL). `Machine.post` is
  `"builtin:<name>"` or `"local"`; anything else, none included, is `PostChoice::Invalid`: an export error naming the value
  (`post::machine::invalid_post`), a machine folder left out of the list with a note, an import refused.
- **The old JSON machine file** (`Machines::from_json`/`to_json`, `export_machine`, `import`, the `.json` branch of File → Import
  machine…): `.putiamachine` is the format. **`DIALECTS` and `dialect_name`**: the Post tab and the setup assistant list `Dialect::ALL`
  (`Dialect::name` is the package's name), and the assistant writes `"builtin:<name>"`; the machine catalogue says `"builtin:grbl"`.
- Three preference keys only versions before the fork wrote (`tool_len_in`, `mach_len_in`, `mach_speed_idx`).
- `tests/fixtures/old-format/` and the tests that proved the migration; in their place `tests/fixtures/old-project/` (two project files
  from history, v0.7.6 and v0.7.0) and tests that an old project opens with the note and cannot export until a machine is chosen (core,
  app, CLI), that an old `machines.json` is ignored, and that an old post value is refused with its name.
- Kept: the project-wide air-cut switch still moves onto each operation when a project loads. Dropping it would turn what was meant as
  an air cut into a real cut.

Also in the cleanup, none of it changing G-code: the text arc fitter became a test helper (`arcs::text`) and `tests/arc_fitter.rs`, which
proved phase 2, went (the goldens cover the event fitter); a few unused functions; the comments that narrated the phases were rewritten
to describe the code; the fork's identity (this repository for links and the update check, the app id `io.github.jelmerv.putiacnc`,
the About window's fork line); the docs brought up to date; version 0.8.0 and `CHANGELOG.md`.

The project inputs that used old keys or values were rewritten to the current form (the machine catalogue, 11 files in `tests/data/`
and one screenshot project), and `putia-gcode` on all 28 project inputs writes the same bytes before and after. Every file under
`tests/golden/` and every `tests/data/*.snapshot.*` is byte-identical.
