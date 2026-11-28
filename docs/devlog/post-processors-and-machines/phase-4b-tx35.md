# Phase 4b: the TX-35 package, safe on the real machine

[Index](README.md) · previous: [Phase 4a](phase-4a-machine-posts.md) · next: [Phase 4c](phase-4c-machine-manager.md)

The TX-35 tool changer ships as a machine folder with its own post, [`examples/machines/tx35/`](../../../examples/machines/tx35), compared
with its VCarve output. Five safety faults of the phase 4a output were fixed in the generator and the engine, generally and by
capability, each with a blocking check in `verify` (or the cross-check) so that it cannot come back. Gate: no built-in golden or
snapshot changed; one new golden directory (`tests/golden/tx35/`).

## Step 0: tests and the real config folder

Commit aac8b51 (before this phase) gave the GUI tests a per-process temporary config folder (`toolmgr::config_dir` under `cfg(test)`).
Run with `HOME` pointed at an empty folder, the GUI tests still left `~/.cache` behind: `App::new` reads the desktop's theme with
`gsettings` and `gdbus` (`gui/src/theme.rs`), and GLib creates `~/.cache`. On a GNOME desktop they would also have read the
developer's dark/light choice and font size. Under `cfg(test)` the theme now asks nothing (`theme::run` returns `None`: the defaults,
as on a computer without GNOME and as on CI). Checked again at the end: the GUI test binary and every core test binary, run with an
empty `HOME` and no `XDG_CONFIG_HOME`, leave the folder empty (the CLI tests set their own `PUTIACNC_CONFIG_DIR`).

## Reproduction (before)

The spec's TX-35 manifest in a machine folder (post local, rack T11/T10) with `putia-gcode tests/data/rack_two_tools.project.json
--machine <folder>`: exit 0, no notes, and the text the task describes. It is kept byte for byte as `tests/fixtures/tx35-phase4a/`
(`rack_two_tools.nc` CRLF, with the manifest and machine that made it; `.gitattributes` keeps the bytes).

## The five fixes and their checks

| | Fault (phase 4a) | Cause | Fix | Check (blocking) |
|---|---|---|---|---|
| a | `G0Z5.000` before the first `M06T11` / `G43H11`: a work Z with no length offset | the generator's first lift at `meta.start_at` comes before the first tool change | with `caps.length_offset` the generator writes no first lift; the post's header lifts in machine coordinates (`G53 G0 Z0`) | `AtcCheck`, with `length_offset`: no line that writes a work Z (not `G53`/`G28`) before the first `M6` and its `G43` (after an `M6` the existing "G43 before the first Z move" check speaks) |
| b | `G0X78.413Y21.588Z5.000` after every `M06`: X, Y and Z together from the changer's height | the engine's modal reset at a `ToolChange` wrote every known axis on the next move | the generator, with `length_offset`, splits the first move after every tool change (`Em.rearm`, `Em::go`): a `Rapid` with X and Y both, then a `Rapid` with Z alone to the operation's safe height (a cut that would come first is preceded by both over the point the tool is at); the engine never adds an axis to a move after a reset (below) | `AtcCheck`, with `length_offset`: between an `M6` and the first move that writes Z, no motion line writes Z with X or Y |
| c | `M5` before the first `M06` (the spindle never ran) and `M5`, `M5` before the second | the generator's `SpindleOff` and the template's `?stop_spindle_before_tool_change: M5` both wrote one | the generator decides by the well-known property when the post has it (`Em::stop_for_change`): on an `atc` post, one `SpindleOff` when the property is on and the spindle runs (`ToolSt.r`), none when it is off; a post without the property keeps the old rule (Mach3 goldens unchanged). The package's `on_section_tool` writes no `M5`; the engine's rule that a `SpindleOff` writing nothing is an error stays | `AtcCheck`, property on: no `M6` while the spindle runs (phase 3) and no `M5` right before an `M6` that finds the spindle stopped (written twice, or before a spindle that never ran); property off: no `M5` right before an `M6`. "Right before": since the last move, spindle start or `M0`/`M1` (new `Fact::Pause`), so a pause's `M5` is not counted. A post without the property is not judged |
| d | `S12000M03` and `M3 S12000` for one tool | the template's `{S}M03` in `on_section_tool` and the generator's `SpindleOn` through the default `on_command` | in the package: `on_section_tool` writes the tool only, `on_command ?spindle_on: {S}M03`; the rule is in `docs/posts/authoring.md` ("One spindle start and one stop per tool") | `AtcCheck`: an `M3`/`M4` while the spindle runs at the same speed (`Fact::Spindle` carries the `S` in effect), with no `M5` or `M6` since, is a second start |
| e | `G0Z5.000` at the end: the park wrote the height it was at | `ProgramEnd.park` had no Z | the well-known property `park_z` (number, mm, work Z): the generator puts it into `ProgramEnd.park` (never below the last lift; a note when it raises it), `on_close` writes `G0{Z:park}` before `G0{X:park}{Y:park}`; built-ins have no such property, unchanged. With `atc` the generator also lifts to it before every tool change (VCarve lifts to its home Z there; `Em::leave_for_change`) | the cross-check takes a park with a height as two moves: up to it first, then across (`Checker.lifted`); across first, both at once or no height fail |

On the old output (`tests/tx35.rs`, `the_phase_4a_program_is_refused_by_the_new_checks`): `AtcCheck` now collects every failure
(`failures()`; `finish()` still returns the first) and reports seven on the fixture: (a) line 6, (c) line 8 (the `M5` on line 7 before a
spindle that never ran) and line 254 (the second `M5` on 253), (d) lines 11 and 257, (b) lines 12 and 258. (e) is shown on the
fixture's last lines by `crosscheck::tests::a_park_with_a_height_goes_up_first_then_across` (`G0Z5.000`, `M5`, `G0X0.000Y0.000`
against a park at 29.52: refused at the `G0X0.000Y0.000`).

## Engine rules changed (general; only user posts with modal words notice)

- **A modal reset never adds an axis to a move.** The engine forgets its modal words at a tool change and a stop (the changer or the
  operator may have moved the machine). A forgotten axis is now written again on the next move along it only: X and Y with a move that
  gives X or Y (both are written then, the other one restated), Z with a move that gives Z. Before, the next move wrote every known axis
  (`G0X…Y…Z5.000` after `M06`, and `G0X60.200Y39.800Z29.520` for a lift after an `M0`). The park's words (`{X:park}`) are not under
  the rule. One rule covers both cases, so no separate "Z unknown after a tool change" state was kept (it was tried first).
- **A section start resets nothing.** It was Fusion's `forceAny`; nothing moves at a section start, and VCarve's modal words go on
  across toolpaths. Without this the lift before the second tool (the first move after operation 2's `OperationStart`) restated X and Y.
- **A cut that moves no axis writes no line when F is `modal`**: the next cut writes the feed (`X21.588F800.0`), as VCarve does. The
  built-ins (F `as_given`) still write `G1 F800` (golden-checked).
- `post::test_program` follows the generator for `length_offset` (no first lift, Z alone after each change's X/Y): it is the program
  `--check-post` prints and phase 4c's "Test post" shows. No built-in has `length_offset`, so their test programs are unchanged.

## The generator, in detail

- `Em.length_offset`, `Em.rearm`: `tool_change(tool, number, sz)` sets `rearm` and takes the tool to be at the operation's safe height
  `sz` from then on (where the split move brings it; not the park height it went up to before the change, and for an air-cut first
  operation not the job's lower safe Z, so the first move is never a detour over X0 Y0). `go` splits the next move that moves anything.
  `put` is the old bookkeeping of `go` (pass comment, halt, event, `Move`, time); the two new rapids have `Move`s (the second may be zero
  long, like a feed-only cut), so every move event but the first lift and the park still has one.
- `Em.stop_prop` (`post::bool_prop_of`: `None` when the post has no such property), `Em.change_z` (`post::number_prop`, only with
  `atc`), `Em::leave_for_change` (safe height, park height, stop) in `select_tool` and `select_pen`.
- `toolpath::zero_text` is the stock comment's zero part, shared with the summary.

## `verify` and the cross-check

- `ReadBack.m6_clears` (set by a package with `tool_change = "atc"`): an `M6` leaves the tool clear above the work, so the first
  sideways move after it is not a "nolift" hazard. Without it every TX-35 program (and VCarve's own `G54 X0 Y0` after `M06T11`) got the
  note. The built-in Mach3 lifts before its first `M6`, so its hazards do not change. `Fact::Spindle` has the line's text and the `S`
  in effect; `Fact::Pause` is new (`M0`, `M1`); the cross-check ignores both.
- `AtcExpect.stop_before_change` is an `Option<bool>` (the post has the property or not).
- The check (b) and the work-Z check (a) apply with `length_offset` only, where the generator guarantees the order; the built-in Mach3
  (no `G43`) keeps its order (see open problems).

## `summary::describe` reads tool-changer text

A word reader of its own (`summary::words`, `read`): letters and numbers with or without spaces, comments and a stop's message left
out, the motion carried over lines without a G. So the spindle (`S18000M03`, `M3S14000`), the tool changes (`M06T10`), the depth (modal
`Z-1.500`), the end (`G0Z29.520`, `G0X0.000Y0.000`) and bare `M0` pauses ("an M0 with no message") are read. A post that writes no
comments gets the "Zero" row from the project (`zero_text`). When the text writes `G43` (no built-in does) the "Tools" row lists each
tool as loaded, `T11 6 mm flat end mill at 14000 rpm, then T10 3 mm flat end mill at 18000 rpm`, and a "Tool rack" row (a warning) asks
to check the slots and the measured offsets (`T11/H11, T10/H10`). Built-in summaries are unchanged: the summary header is in every
golden file of every built-in, and they all pass.

## The package

`examples/machines/tx35/`: `machine.json` (`"post": "local"`, `inches: false`, the rack T11 → `tx35-6mm-flat`, T10 → `tx35-3mm-flat`,
`post_props` for the two switches; work area and rapid rate are placeholders, said in `notes` and the README), `post.toml` (the spec's
manifest, now the same file: `the_tx35_manifest_of_the_spec_is_the_shipped_one`), `README.md` (controller, output, settings, the rack by
hand until phase 4c, what was tested, what to check on the machine, limits). Properties: `stop_spindle_before_tool_change` (on),
`preselect_next_tool` (off), `arcs` (on: needed, a package without it fits only trochoidal loops and VCarve writes arcs), `park_z`
(29.52). Not `line_numbers`, `start_code`, `end_code`. `on_open` writes `{wcs}` where VCarve writes `G54` (the same for a G54 job).

The comparison project `tests/data/tx35_two_tools.project.json` is `rack_two_tools` (a pocket, then an outside profile of a circle
with a ramped entry) with VCarve's speeds (T11 6 mm at 14000 rpm, T10 3 mm at 18000 rpm), VCarve's feeds (2500 plunge, 2500 / 5000
cut), VCarve's safe Z (14.28), and the folder's machine as its copy (written by the ignored test `write_the_comparison_project`; a
test fails when the copy and the folder differ).

## The comparison with VCarve (`tests/tx35.rs`)

The package's file (`Output::program_text`, CRLF checked on every line) against `vcarve/flower.nc` and `logo.nc`, both with the
property on and off. Normalised on both sides: spaces; `M03` as `M3`; a spindle start as `M3S<rpm>` in either word order; VCarve's
first feed move (`FIRST_FEED_MOVE`, after a rapid or a feed change) writes `G1`, F and its axes again even when they are in effect,
the package only when they change, so a repeated `G1`, F or axis is left out (both restate after `M06`). The package's own text loses
nothing to this (asserted). Then: the header word for word; every tool-change block (from after the last cut to the first Z-alone move
after the `M06`, X/Y numbers as `#`) line for line; the footer line for line; every move line against the rules of VCarve's move
blocks (letters in the order G X Y Z I J F and no others, X/Y/Z/I/J with 3 decimals and F with 1, padded; `G0`/`G2`/`G3` on every
line; `G1` only when the motion changes; a line without G only after `G1`; I and J on every arc and only there; no F on a rapid),
which all three VCarve files keep too; I/J from the arc's start on our arcs and on flower.nc's four. Allowed, listed in the test
(`ALLOWED`): `M5` before each `M06` (property on), the first tool without `G54 X0 Y0` and with `M06`/`G43`/spindle before the first move,
an `M5` before the park. Anything else fails and prints both normalised blocks side by side (tested by making six wrong texts).

**The fixtures' README is wrong about arcs**: only `flower.nc` has arcs (four `G2`, not five); `logo.nc` and `LL_logo.nc` have none
(the README says one each). Checked by the test; the fixture folder is read-only, so the README stays as it is.

**Exact remaining differences from VCarve** (beyond the three allowed ones), none of them in the compared blocks:

- What the generator cuts: there are no VCarve projects, so the toolpaths differ (move for move only the form is compared). In
  particular PutiaCNC plunges with `G0Z0.500`, `G1Z0.000F<plunge>`, then steps down per pass, where VCarve feeds down from the safe
  height (`G1Z9.200F2500.0`); PutiaCNC ramps at the cut feed, VCarve at the plunge feed with the cut feed after the ramp.
- VCarve's first-feed-move quirk: it writes `G1`, F and unchanged axes again (`G1X88.239Y172.581Z-2.000` then `G1X88.021Y172.697Z-2.000`);
  the package writes them only when they change (the task's "modal G1, F only when it changes"). F after an `M06` is written by both.
- The spindle start of the first tool is `S14000M03` (VCarve's header: `M3S14000`), and `G43H11` (VCarve's header: `G43 H11`).
- PutiaCNC's arcs are fitted from short cuts (at most 180°, one tolerance); VCarve writes the arcs of its toolpaths.
- The safe Z and the park height are the job's and the machine's settings; the comparison project uses VCarve's (14.28 and 29.52), so
  the blocks compare with their numbers.

## Golden

`tests/golden/tx35/`: `tx35-stop-on.nc` and `tx35-stop-off.nc` (306 and 305 lines, CRLF, as `putia-gcode` writes them; the CLI test
checks the bytes are the same) with their notes (the arcs note only). Reviewed line by line: the VCarve header; `M06T11`, `G43H11`,
`S14000M03` with no M5 and no Z before; `G0X77.000Y23.000` then `G0Z14.280`; the pocket (6 mm tool, 20-80 × 20-60 rectangle, offsets
23-77 × 23-57, stepover 2.4 = 40 %, passes at Z-1.5 and Z-3, F2500 not repeated on the second pass); `G0Z14.280`, `G0Z29.520`, `M5`
(only in `-on`), `M06T10`, `G43H10`, `S18000M03`, `G0X120.272Y26.503`, `G0Z14.280`; F2500 restated after the change, the helical ramp
at F5000 as straight `X Y Z` lines to Z-3; the last lap as two `G3` arcs (I/J from the start: centre X120 Y40, radius 13.5 = 12 + the
tool's 1.5) and a closing `G1`; `G0Z14.280`, `M5`, `G0Z29.520`, `G0X0.000Y0.000`, `M30`. The two files differ by that one `M5`.

## Gate: what was run

- `cargo test --workspace`: 51 test binaries (with the doc tests), 859 passed, 0 failed, 12 ignored (phase 4a: 50, 833, 11).
  `cargo clippy --workspace --all-targets -- -D warnings`: clean. `git status tests/golden tests/data`: only the new
  `tests/golden/tx35/`, `tests/data/tx35_two_tools.project.json` and the golden README's row; no built-in golden, notes file or snapshot
  changed, and `tests/data/tx35/` is untouched.
- The reproduction, rerun with the spec's manifest (now byte for byte `examples/machines/tx35/post.toml`) and rack T11/T10 on
  `rack_two_tools`: exit 0, the arcs note only (the package has the `arcs` property, on); `M06T11`, `G43H11`, `S12000M03`,
  `G0X78.413Y21.588`, `G0Z5.000` (nothing before `G43H11` but the header's `G53 G0 Z0`); `G0Z5.000`, `G0Z29.520`, `M5`, `M06T10`,
  `G43H10`, `S10000M03`, `G0X120.295Y25.003`, `G0Z5.000`; the end `G0Z5.000`, `M5`, `G0Z29.520`, `G0X0.000Y0.000`, `M30`. With the
  property off: no `M5` before either `M06` (the one `M5` is before the park).
- `putia-gcode tests/data/tx35_two_tools.project.json --machine examples/machines/tx35 -o out`: exit 0, one `note:` line (2 arcs written
  as G2/G3), "306 lines, cutting 2133.5 mm, estimated 1.0 min", `out.nc` of 5865 bytes with 306 CR LF, 306 LF and 306 CR (CR LF after
  every line, nothing else), the same bytes as `tests/golden/tx35/tx35-stop-on.nc`. `--check-post examples/machines/tx35`: exit 0, the
  capabilities and the four properties (with the machine's values) on stderr, the 31-line test program on stdout in VCarve's form; its
  one note is the test program's requested dwell, which a `dwell = "none"` post leaves out.
- UI: `cargo build -p putiacnc-gui`; `PUTIACNC_CONFIG_DIR=<folder with machines/tx35> scripts/shot.sh -e PUTIACNC_TAB_GCODE=1
  tests/data/tx35_two_tools.project.json`: Machine "TX-35 ATC", "Output for TX-35 ATC", "What this will do": Zero (lower-left corner,
  top surface, in G54), Start (14000 rpm, then X77.000 Y23.000), Tools ("T11 6 mm flat end mill at 14000 rpm, then T10 3 mm flat end
  mill at 18000 rpm. 1 tool change (M6)."), Tool rack (the warning, T11/H11, T10/H10), Cutting (Z -3, 2133 mm, 1 min), End (Z 29.52,
  spindle stop, X0.000 Y0.000); the note about the arcs; "G-code (306 lines)" starting with VCarve's header, `M06T11`, `G43H11`,
  `S14000M03`, `G0X77.000Y23.000`, `G0Z14.280`; status bar 306 lines and 2133.49 mm, as the CLI. The first picture showed `G0Z5.000`:
  the app fills a machine's missing safe Z from the project open when the list loads (the start-up project's 5 mm), and in the app the
  machine decides the safe Z. `machine.json` now has `"safe": 14.28` (VCarve's TX-35 jobs); the second picture matches the CLI.
- Step 0: every test binary (the 49 of the core and the GUI's) run with `HOME` at an empty folder, no `XDG_CONFIG_HOME` and no
  `PUTIACNC_CONFIG_DIR`: all pass and the folder stays empty (before the fix the GUI tests left `~/.cache`).

## What moved where

- `src/post/mod.rs`: `PARK_Z`, `WELL_KNOWN` has six names, `bool_prop_of`, `number_prop`; `test_program` with `length_offset`.
- `src/post/engine.rs`: the three engine rules above. `src/post/manifest.rs`: `ReadBack.m6_clears`.
- `src/toolpath.rs`: `Em.length_offset`, `rearm`, `stop_prop`, `change_z`; `go`/`put`; `tool_change(.., sz)`, `stop_for_change`,
  `leave_for_change`; no first lift with `length_offset`; the park Z; `zero_text`.
- `src/verify.rs`: `ReadBack.m6_clears`, `Fact::Spindle { text, s }`, `Fact::Pause`, `AtcExpect.stop_before_change: Option<bool>`, the
  new `AtcCheck` checks, `AtcCheck::failures`. `src/crosscheck.rs`: the park in two moves (`Want` holds its `Xyz` by value).
- `src/summary.rs`: the word reader, `racked_tools`, the "Tool rack" row, bare `M0`, the zero from the project.
- `gui/src/theme.rs`: no desktop queries under `cfg(test)`.
- `examples/machines/tx35/`, `tests/data/tx35_two_tools.project.json`, `tests/fixtures/tx35-phase4a/`, `tests/tx35.rs`,
  `tests/golden/tx35/` (and `golden_tx35` in `tests/golden.rs`), `locales/template.json` (new texts, untranslated: English).

## Tests added in phase 4b

- `tests/tx35.rs`: the project carries the folder's machine; the comparison with VCarve (on and off) and that it fails on six wrong
  texts; the style rules on ten bad lines; the five safety properties on the package's text and program (on and off); the phase 4a
  output refused (seven failures); a pause before the change (one `M5`); pre-selecting the next tool; a park below the safe height
  (raised, noted, no lift down before a change); an air-cut first operation (no detour); split files per tool and per operation; the
  summary rows; `putia-gcode` (exit 0, only the arcs note, CRLF on every byte, the golden's bytes); `--check-post`.
- `src/verify.rs`: `m6_clears` (and VCarve's file without hazards with it); no work Z before the first tool change (and once, and not
  without length offsets); X/Y before Z after `M6` (a ramp after the first Z move is fine); one `M5` per change (doubled, before the
  first, property off, a pause, no property); one spindle start per tool (and VCarve's file passes); the new facts.
- `src/crosscheck.rs`: a park with a height (passes up then across; across first, both at once, no height fail; a park without a height
  as before).
- `src/post/tests.rs`: the spec's manifest is the shipped one and renders VCarve's form; X/Y again but never Z after a tool change; a
  section start keeps the modal words; a feed-only cut with a modal F (and the built-in's `G1 F800`); the TX-style test program and the
  word-mode test updated for the reset rule (two lines each, both intended).
- `tests/golden.rs`: `golden_tx35`; `tests/tool_rack.rs`: the old-format test skips the new rack project, as it skipped `rack_*`.

## Open problems

- **The built-in Mach3 / LinuxCNC** (`atc`, no `G43`, no stop property) keeps its order after `T# M6` (its X/Y rapid as given, then
  the operation's Z) and the generator's `M5` before every change even after a pause (`M5`, `M0`, `M5`): golden-frozen. Checks (a), (b)
  and the `M5` count apply only to posts with `length_offset` or the property.
- The TX-35 controller is not named in the repository; the README lists what the VCarve post assumes. The machine's work area and
  rapid rate are placeholders.
- The time estimate does not count the changer's own moves, nor the way down from the changer's height after a change (the program
  takes the tool to be at the safe height after it).
- A comment-free post writes a pause as a bare `M0`: the operator sees no message on the controller (the summary lists it).
- `ReadBack.m6_clears` trusts the tool changer's macro to lift before it moves; a macro that does not would not be caught by any check.
- Not tested on the machine: see the PR's checklist (air cut 20 mm above the stock with offsets active, then two tools on scrap).

## Traps for phase 4c

- **The "Tool rack" tab** must write the rack to the list machine and, through `apply_to_project`, to the project copy; the TX-35
  README tells people to edit `toolTable` by hand until then.
- **The properties form** gets four properties from the TX-35 (`stop_spindle_before_tool_change`, `preselect_next_tool`, `arcs`,
  `park_z`); `park_z` is a number in mm, work Z. The phase 4a switches for `arcs` are live for this post; line numbers and start/end
  code are greyed out (it has no such properties).
- **"Test post"** shows `post::test_program`, which now follows the length-offset rules; keep it in step with the generator if the
  approach after a tool change changes again.
- **Modal words** no longer reset at a section start, and a reset writes an axis again only on a move along it: a user post that relied
  on the full position at every section (Fusion style) does not get it. If one needs it, it should be a manifest option, not a return to
  the old rule (the old rule wrote combined moves).
- **A pen on a length-offset post** goes through the same split approach (`select_pen`) but is untested on a machine.
- The new texts of `verify`, the cross-check, the summary and the park note are untranslated (they fall back to English).
