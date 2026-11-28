# Phase 2: the post engine and the built-in packages

[Index](README.md) · previous: [Phase 1](phase-1-ir.md) · next: [Phase 3](phase-3-tool-numbers.md)

The generator asks the job's post what the controller can do (`Caps`) and holds no dialect branches; a post engine renders the
program with a *post package* (TOML manifest, templates checked at load); the five built-in dialects are such packages, embedded
in the binary; the canonical renderer of phase 1 is gone. Arcs are fitted on the events. Gate: no golden or snapshot changed
(`git diff --stat main -- tests/golden tests/data` is empty).

## What moved where

- `src/post/mod.rs` (new): the `Post` trait, `Caps` (`ArcSupport`, `ToolChangeMode`, `SpindleCtl`, `DwellUnit`, `CommentStyle`,
  `wcs_count`, `max_line_len`; `Caps::wcs_name`, `Caps::tool_change_halts`), `PropDef` / `PropKind` / `PropValue`, `PostCtx`,
  `Rendered` (lines, source map, extension, line ending, notes, and the arc counts for the generator's notes), `LineEnding`,
  `PostError` (file, line, message with the fix). `number_lines` and `stop_message` live here now and are re-exported at
  `toolpath::` as before (`summary` and `replay` use those paths). `test_program(&caps)`: the fixed test program of the spec
  (every event kind, two tools, an arc, a stop), made the way the generator would for those capabilities.
- `src/post/manifest.rs` (new): `Package::load(file, src)`. `serde` with `deny_unknown_fields` everywhere and `toml::Spanned`
  for line numbers; the `format_version` is read first, on its own, so that a newer manifest is refused for its version and not
  for a key this engine does not know. Defaults for `[caps]`, `[format]`, `[words]`, `[modal]` and every handler.
- `src/post/template.rs` (new): templates parsed and checked once, at load, per handler: words, variables, filters, flags,
  properties, `?` lines, whole-line and inline comments, the whitespace that goes with a placeholder.
- `src/post/engine.rs` (new): `Package::render_program` (below).
- `src/post/text.rs` (new): `Format` (decimals, inch decimals, trimmed or padded, length), `push_num`, the filters
  `comment_text` (what `toolpath::tool_label` did; `tool_label` now calls it) and `plain_text` (what `marlin_stop` did to the
  message), `comment_line` and `machine_line` (what `marlin_comment` did, for any comment style).
- `src/post/builtin.rs` and `src/post/builtin/{grbl,grblhal,fluidnc,mach,marlin}/post.toml` (new): `Dialect` (moved from
  `program.rs`), `builtin(d)` (loaded once, `OnceLock`; a built-in that does not load panics, and the lint test fails first),
  `for_job(&job)`. grblHAL and FluidNC are GRBL's file with another name.
- `src/program.rs`: `Meta.dialect` is gone (the post is the dialect); new events `OperationStart { index, name }` (name = the
  operation's kind), `OperationEnd { index }` and `Arc(Box<ArcTo>)` (no generator emits it yet; `ArcTo` has `write_feed` like
  `Feed`); `Event::is_marker`.
- `src/arcs.rs`: the fitter's core is `fit_items(&[Item], dec, k, max_sweep) -> Vec<Fitted>` on numbers; `fit_arcs` and
  `fit_arcs_mapped` read text lines into the same items and write the arcs (same text as before). `xy` is public (the engine
  reads non-move lines with it), `max_sweep(degrees)`.
- `src/toolpath.rs`: `Em` has `manual_spindle` and `atc` from the caps instead of `marlin` and `mach`; the `mach` parameter of
  `select_tool`, `select_pen`, `rest_pass`, `relief_op`, `photo_op` and `draw_op` is gone. `generate()` takes the post with
  `post::for_job(&data.job)`, writes `PutiaCNC - <post name>`, resolves the work offset with `caps.wcs_name(job.wcs)`, pushes
  the operation markers, rounds a requested dwell, renders with `post.render(…)` (an error becomes the generator's error) and
  adds the post's notes after the arc notes.
- `src/model.rs`: `Job::wcs_count()` reads the job's built-in post (`caps.wcs_count`), so the GUI's work-offset choice and the
  summary's "Zero" row follow the same source. `DIALECTS` stays for the GUI; a test pins each post's name to its label.
  `Job::mach()` and `Job::marlin()` stay (the GUI's export window hides the work offset on Marlin); the generator uses neither.
- `examples/check_post.rs` (new): lints a package (a path or `builtin:<name>`) and prints the test program it writes; phase 4a
  turns it into `putia-gcode --check-post`.
- `docs/posts/authoring.md` (new): the package format with the GRBL built-in as the worked example, and the TX-35 sketch.
- `Cargo.toml`: `toml = "1"` (std, parse, serde; already in the lock through the GUI). `THIRD-PARTY-LICENSES.txt` lists `toml` and
  `serde_spanned` (now runtime dependencies of the core; the GUI had them only as build dependencies, which cargo-about skips),
  in the Apache-2.0 block of the other toml-rs crates (same licence text). `locales`: one new note string, with its Italian.

## The ten dialect decisions of phase 1, as capabilities

| # | Before (phase 1) | Now |
|---|---|---|
| 1 | no spin-up wait on Marlin | `Em.spin` is 0 when `spindle = manual` or `dwell = none`; the pen's requested `G4` is not tied to either (Marlin keeps it, as the goldens freeze; in milliseconds since the change after phase 2) |
| 2 | Marlin: `Stop("Start the spindle at N rpm, then resume")` | the same when `spindle = manual` |
| 3 | Marlin: no `SpindleOff` | `spindle = manual` |
| 4 | a stop before a tool change except on Mach3; Marlin's message "Stop the spindle and change tool…" | a stop when `tool_change = manual`, that message when also `spindle = manual`; the pen's stop keeps its message ("Change tool to the pen …") as before |
| 5 | Marlin: "Stop the spindle. " before a pause message (spindle used) | `spindle = manual` |
| 6 | Marlin: `Stop("Stop the spindle, then resume")` at the end | `spindle = manual` |
| 7 | the first comment names the dialect | `post.name()` (the five names are the `DIALECTS` labels) |
| 8 | `Job::wcs_name` (Mach 9 systems, Marlin 1, others 6) | `caps.wcs_name(job.wcs)` with `wcs_count` 9 / 1 / 6; Marlin's `on_open` writes none |
| 9 | `Move.stop`: a `ToolChange` halts on Mach3 | `Event::halts(caps.tool_change_halts())`, i.e. `tool_change = atc` |
| 10 | tool numbers: order of first use | unchanged (phase 3) |

`grep -nE 'mach|marlin|dialect' src/toolpath.rs` now finds only `machine` and the word "machining" (rest machining notes): no
branching (`… | grep -v machine` prints only the seven "machining" lines).

## The engine

`Package::render_program(&Program, &PostCtx) -> Rendered`, in the order the generator ran its steps before the IR:

1. **Arc plan.** With `Meta.arcs`, the whole program; else only the trochoidal ranges; nothing when `caps.arcs = none` (with a
   note). The events become fitter items: a `Feed` that gives X and/or Y and no Z is a cut (its F given = `write_feed`), any
   other move gives its X and Y, and any other event is rendered (scratch state) and its lines read the way the text fitter read
   them: a comment line gives nothing, another line the X and Y words in it (`arcs::xy`). An event that writes no line (the
   built-ins' operation markers) is not there for the fitter, so it does not break a run. The numbers are the post's: the X/Y
   format's `value()` (mm → output units → `to_fixed`), the I format's decimals for the centre. Fitting comes **before**
   rendering because a post with modal words must render the arcs in order (a run of modal `X… Y…` lines replaced after
   rendering by `G3 …` would leave the next modal line reading as an arc).
2. **Events**, in order, each through its handler; a fitted arc through `on_circular` at the event of its first cut (its X and
   Y are the fitter's end point and its I/J the fitter's centre, both already in output units), the cuts it replaces only move
   the tracked position. The engine keeps the full current position in work mm (`{X:park}`, modal and `always` axes, the centre
   of an `Arc` event), the text each modal word last wrote and the last motion code; it forgets the modal state at
   `OperationStart`, `ToolChange` and `Stop` (Fusion's `forceAny` at a section), which the built-ins never notice (their words
   are `as_given` or `always`, every motion code `always`).
3. **The machine's own lines**: the start code before the first line of the event at `Meta.start_at`, the end code before the
   last line, after the fitting so it never sees them; whole-line `(…)` in them written in the comment style (Marlin's `;`).
4. **Line numbers** (`N10`, step 10) over everything, then `caps.max_line_len` (a longer line is an error).

Safety rule: a `SpindleOn`, `SpindleOff`, `Stop` or (with `atc`) `ToolChange` that the package renders as no line at all is a
`PostError`, never a silent gap; so is a spindle event sent to a `spindle = manual` post, and an `Arc` event before X and Y are
known. Properties come from `PostCtx.props` (a missing key takes the default; a value of the wrong type is an error); the
generator passes none yet. `S` in `on_section_tool` is the speed of the `SpindleOn` that follows the change (before the next
move); `next_tool.*` come from the next `ToolChange` in the program (the IR has no `next`).

## Word modes, the feed and number formats

- **Axis words.** `as_given`: written exactly when the event's `Xyz` gives the axis, the emitter's raw-value rule as phase 1 kept
  it; the built-ins use it. `modal`: written when the formatted text differs from what the word last wrote (and after a reset,
  above). `always`: the full position on every move. The spec's `modal = true` is `mode = "modal"`; a word with neither is
  `always`.
- **The feed: `write_feed` kept** (the second option of the task). `Feed.write_feed` is the feed's "given" flag, like an axis in
  `to`; the built-ins' F is `as_given`, so F is written exactly where the emitter decided, identical by construction. The
  emitter's rule stays in one place (it needs it anyway: a cut that changes no axis and no feed is not pushed) with its resets at
  `select_tool`, `select_pen` and `op_pause`, even where they write nothing. Not chosen: a reset event plus a modal F in the
  engine. To be identical it would have to compare the raw values as the emitter does (a text comparison writes F once for 800.01
  and 800.04, both `F800`), it would duplicate the emitter's rule, and the reset events would land in the trochoidal windows. A
  user post's `modal` F compares the text and forgets at a section, a tool change and a stop, which needs no extra event.
- **Number formats** (`[format]`): rounding with `toolpath::to_fixed` (JavaScript's ties), then the shortest form exactly like
  `toolpath::num` (`trim = true`, "0" for -0) or padded decimals (`trim = false`: `X74.232`, `Z14.280`, `F2500.0`; never `-0.000`).
  `length = true` divides by 25.4 in inch output before rounding, with `inch_decimals`; the built-ins: xyz 3 / 4, feed 1 / 2,
  `rpm` and `seconds` not rounded (`S18000.5`, `P2`). The order work mm → output units → `to_fixed` → text is unchanged.
- **Dwells.** A requested dwell is rounded to 0.01 s in the generator (`to_fixed(w, 2)`, a value: the time estimate never counted
  it), so `on_dwell` prints one way (`seconds` not rounded); the spin-up wait stays as given.

## The general features the built-ins needed (never dialect code)

| Built-in need | General feature |
|---|---|
| Marlin's `;` comments, also in the machine's start/end code | `caps.comments = "semicolon"`: whole-line `(…)` of templates and of the machine's code written `; …` (trimmed) |
| Marlin's stop text (`marlin_stop`) | the `plain` filter: `M0 {message\|plain}` |
| tool names in comments (`tool_label`) | the `comment` filter: `{tool.name\|comment}` |
| Mach3's `T1 M6 (Tool 1: name)` | inline comments: a `(…)` that ends a command line, written in the comment style |
| GRBL's `M0 ; message` next to paren comments | `;` is plain text in a template |
| the three setup blocks, `M2` / `M30` / `(End of program)` | `on_open` and `on_close` templates; `{X:park} {Y:park}` |
| line numbers, the machine's start and end code | engine steps 3 and 4, for every package |

## Arc fitter status: the IR fitter is in use

The built-ins fit with `arcs::fit_items` on the events (above); the text fitter is a wrapper over the same core and is used only
by tests. `tests/arc_fitter.rs` runs phase 1's pipeline (text fitter on the arc-free text written with paren comments, then
Marlin's comment rewrite; the trochoidal ranges from the back) against the engine for 17 projects (the example, the five samples,
the ten snapshot and hardware projects, the trochoidal case) in GRBL, Mach3 and Marlin, mm and inch, arcs on and off: identical,
22,593 arcs over whole programs and 3,258 in trochoidal ranges. The goldens agree byte for byte as well. Two details are kept
on purpose so that it stays identical by construction (both phase 4a items, see Open problems): the fitter's position is
unknown at the start of a range until both X and Y have been seen, as in the text; and it reads X/Y words from the text of
non-move lines, as the text fitter did.

## Spec changes (`docs/post-processor-spec.md`)

- IR: an "As built (phases 1 and 2)" paragraph (Setup, the markers, no `next`, `write_feed`, boxed `Arc`, `u32` numbers, Meta).
- "Arcs are fitted on the IR": done, by the engine; the text fitter is a wrapper.
- `Rendered` has the two arc counts; the caps enum is `ToolChangeMode` in the code.
- "How the generator uses capabilities": `spindle = manual` also means no `SpindleOff`, no spin-up wait and the "Stop the
  spindle" messages, and keeps a requested dwell; `atc` makes the change a halt; `wcs_count` and the post's name rows; the two
  phase 3 rows are marked phase 3, with the warning not for the built-in Mach3.
- Template rules: written out (word modes and formats, `{G}`, variables, filters, the whitespace rule, left-out lines, `?!`,
  comment styles, inline comments, `;` as text, `S{S}` is an error, load and render errors, line numbers and machine code).
- Handlers: defaults as built: `on_section` writes nothing (the generator's operation comments do), `on_section_tool` writes
  only the tool part (the stop, `M5` and `M3 S` are their own events), `on_command` is one template with `?flag:` lines,
  `on_close` writes the park and `M30` (`M5` is the `SpindleOff` before it); flags per handler.
- The TX-35 manifest: `trim = false` on `xyz` and `feed` (VCarve writes `X74.232`, `Z14.280`, `F2500.0`). With that it loads as
  printed and renders the test program in VCarve's form (test `the_tx35_manifest_of_the_spec_loads_and_renders` reads it from the
  spec itself).

## Equivalence beyond the goldens

Besides the goldens and `tests/arc_fitter.rs`, a temporary test (not committed) wrote `generate()`'s output for the 300 random
projects of `tests/random_projects.rs` (seeds 0 to 299) in all 5 dialects, mm and inch, arcs off and on, with the G-code, the
notes, the times, the move count and every `Move.stop` flag, once on `main` and once on this branch: 6,000 files each,
byte-identical (`diff -r` empty). To reach the corners the goldens do not, a third of the projects got a tool named
"X5 Y-3 cutter", a quarter a pause message "move X10 Y2 away (clamp)" on every operation (X/Y words in Mach3's tool lines and in
GRBL stop messages, which the fitter reads), and a seventh start and end code. The files hold 1,345,140 arc lines and 11,572
stops; 100 of them are the same refusal message on both sides.

## Gate: what was run

- `cargo test --workspace`: 47 test binaries, 743 passed, 0 failed, 11 ignored (phase 1: 46 binaries, 717). `git diff --stat main
  -- tests/golden tests/data` is empty: no golden file and no snapshot changed.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `grep -nE 'mach|marlin|dialect' src/toolpath.rs`: only lines with `machine` and seven with "rest machining"; with
  `| grep -v machine`, only the seven "machining" lines. No dialect branch.
- CLI: `putia-gcode examples/projects/oval-sign.project.json -o …` and with `--imperial`: exit 0, "14813 lines, cutting 11465.8 mm,
  estimated 38.0 min", no `note:` lines (the golden notes files are empty), the same bytes as
  `tests/golden/oval-sign/grbl-metric-noarcs.nc` and `grbl-imperial-noarcs.nc`.
- UI: `cargo build -p putiacnc-gui`, `scripts/shot.sh -e PUTIACNC_TAB_GCODE=1 tests/data/two_ops_toolchange.project.json`: the
  G-code tab shows "G-code (482 lines)" with the summary header, `(PutiaCNC - GRBL)`, `G21 G90 G17 G94 G54`, `G0 Z5`,
  `(Tool: 1/8in flat end mill)`; "What this will do" reads one pause for the tool change and 5594 mm of cutting; the status bar
  482 lines and 5594.2 mm, as the CLI writes for that project.
- `cargo run --example check_post -- builtin:grbl` writes exactly the test program shown in `docs/posts/authoring.md`; the spec's
  TX-35 manifest renders in VCarve's form; a package with `P{P}` is refused with its file, line and fix (exit 1).

## Timing

Release build (LTO), this 4-core container, `cargo run --release --example gen_time`, `main` (756f6c4) and this branch built
side by side and run alternately on the idle machine, two rounds; median of 9 runs (5 for the big ones), minimum in brackets.

| Program | main | branch | branch / main |
|---|---|---|---|
| sample-shaped-relief (GRBL, mm, arcs off): 7,541 lines, 7,225 moves | 0.164 / 0.161 s (0.154) | 0.154 / 0.161 s (0.146) | 0.94 / 1.00 |
| `BUSY=60`: 1,051,919 lines, 1,049,748 moves, arcs off | 1.547 / 1.605 s (1.471) | 1.627 / 1.534 s (1.521) | 1.05 / 0.96 |
| the same with arcs on (196,343 lines) | 1.836 / 1.850 s (1.742) | 1.665 / 1.771 s (1.576) | 0.91 / 0.96 |

Interpreting the templates per event costs nothing measurable against the toolpath geometry: within the run-to-run noise
(5 %) with arcs off, and arcs on is a little faster because the fitter takes numbers from the events instead of parsing every
line. Nothing is near the 1.3× that would need a closer look. An event is still 48 bytes (`Arc` is boxed), so `Output.clone()`
is unchanged. The built-in packages are parsed once, at first use.

## Open problems

- **Marlin's dwell unit.** Marlin reads `G4 P` as milliseconds; the built-in wrote the pen's dwell in seconds (`G4 P0.13`), as
  PutiaCNC always did and the goldens froze, so on Marlin the pen waited 0.13 ms. Fixed after phase 2 as a reviewed golden change:
  see [After phase 2: Marlin's dwell in milliseconds](#after-phase-2-marlins-dwell-in-milliseconds) below.
- **The fitter reads X/Y words in text.** To stay identical, the engine reads non-move lines with `arcs::xy`, as the text fitter
  did: a GRBL stop "M0 ; move X10 away" or a Mach3 line "T1 M6 (Tool 1: X5 bit)" sets the fitter's idea of X, and a run of cuts
  that follows before a move gives X again is fitted from that wrong start (its arc carries the fitter's end point, not the
  tool's). No golden and no random program showed a difference, but it is wrong in principle. Phase 4a: take the position from
  the IR only (a reviewed change; add a golden case that shows it first). The same goes for the fitter not knowing the position
  at the start of a range until X and Y have both been seen.
- **`caps.dwell = "none"` drops a requested dwell silently** (`{P}` has no value, so the line is left out). Only a user post can
  have it; it deserves a note.
- **User posts in inch.** Only formats with `length = true` are converted; the spec says user posts are mm only, so phase 4a
  should refuse inch output for a non-built-in package (or require `length` on the X/Y/Z/I/J/F formats).
- **The TX-35 sketch** shows what phase 4a has to settle: the generator's `SpindleOn` also reaches `on_command` (`M3 S18000` after
  the template's `S18000M03`), its `SpindleOff` before a change doubles `?stop_spindle_before_tool_change: M5`, `{Z:park}` writes
  the current height (the IR's park has no Z), and the tool numbers are the order of first use until phase 3.
- `caps.max_line_len` stops the export (an error), not a note; a long comment would block it. Revisit when a post uses it.
- Unchanged from phase 1: `summary`, `split` and `pieces` still edit the text after `generate()`, so `Output.lines` and
  `Output.program` differ for their outputs; the summary reads the text (the `M3` line and the `G4` after it, `M0` messages).
- `model::DIALECTS` names and the posts' names are two lists (a test pins them equal) until phase 4a moves the choice to the
  machine; `Job::mach()` and `Job::marlin()` remain for the GUI only.

## Traps for phase 3 (tool numbers)

- **The built-in Mach3 / LinuxCNC is an ATC post** (`tool_change = "atc"`, no `G43`): it writes `T{tool.number}` with today's
  order-of-first-use numbers. The spec's "ATC: every used tool must have a number, else an export error" and "ATC without length
  offsets: warning" would break every Mach3 job or add a note to every Mach3 program (a golden `.notes.txt` change). Phase 3
  needs a way for Mach3 to keep order-of-first-use numbers and no warning (a capability, e.g. `tool_numbers = "first_use"`, or a
  rule that only applies to user posts).
- `ToolRef.number` is set in `select_tool` / `select_pen` from `ToolSt.ids` (order of first use, pens included); `length_offset`
  is always `None`, so `{tool.offset}` is the number. Phase 3 resolves both there; the post only reads them.
- `on_section_tool` is driven by `ToolChange` events, not by `OperationStart` (an operation can have up to three tools: inlay,
  relief, rest pass). `next_tool.*` comes from the next `ToolChange` in the program; `{S}` there from the `SpindleOn` after it.
- With `atc`, a `ToolChange` that a package renders as nothing is an error (`must_write`); with `manual` it may write nothing
  (the stop before it carries the message).
- The operation markers are not counted in the trochoidal windows (8 events before the loops, markers skipped) and an empty
  operation has none (`Em::end_op` takes back an `OperationStart` with nothing after it). Any new event that writes no line for
  the built-ins must be skipped there too, or the fitter's window shrinks.
- Modal state is forgotten at `OperationStart`, `ToolChange` and `Stop`; the built-ins do not notice, a user post with modal
  words does (it writes them again).
- Template line numbers in errors assume no line-continuation backslashes inside a multi-line TOML string.

## Tests added in phase 2

- `src/post/tests.rs`: the phase 1 renderer's tests with unchanged expectations (the two-tool program in every dialect, mm and
  inch; start/end code and line numbers with their source entries; every event's lines; a fitted arc's source; trochoidal ranges
  only, also a range that starts at the loops; stops read back, Marlin's empty message `M0 `); the operation markers write nothing
  and do not break a run; every handler's default; a TX-35-style package (modal words, padded numbers, modal G1, no comments, no
  dwell, `{S}M03`, `G43H#`); the three word modes for axes and for F; the motion group with and without `always`; `?` lines with
  properties, flags, negation and machine values; tool variables and flags; dwell units; the three comment styles with inline
  comments and the machine's code; an `Arc` event (mm, inch, the default helix template, an unknown start); `{Z:park}` and braces;
  `arcs = "none"` with its note and a smaller sweep; every load error with its file and line (version, syntax, unknown keys and
  sections, wrong types, caps ranges, properties, formats, words, the motion group, templates in single and multi-line strings);
  the render errors (spindle on a manual post, a stop / spindle / ATC change that writes nothing, a line too long); the lint of
  every built-in (loads twice to the same result, name = `DIALECTS` label, renders the test program in mm and inch with an arc
  and the right stops); the built-ins' capabilities and work offsets against `Job::wcs_name`; `Dialect::from_post`; the TX-35
  manifest read from the spec. The whole-program dialect tests of phase 1 (`mod generated`) moved here unchanged.
- `src/post/template.rs`: parsing (leads, conditions, comment and inline lines, park, properties) and every template error,
  including `P{P}`. `src/post/text.rs`: number formats (trimmed, padded, inch, raw, ties, `-0`), both filters, comment styles.
- `src/program.rs`: the new events do not halt; only the markers are markers.
- `tests/arc_fitter.rs`: the IR fitter against the text fitter on the golden programs (above).

## After phase 2: Marlin's dwell in milliseconds

A change of its own, after phase 2 and outside the phases (which must not change output). The Marlin built-in wrote a requested
dwell (a Draw operation's pen-down rest, `OpParams::dwell`) as `G4 P<seconds>`, e.g. `G4 P0.13` for 0.13 s. Marlin's `G4`
reads `P` as **milliseconds** (`S` as seconds), so the machine waited 0.13 ms instead of 0.13 s. GRBL, grblHAL, FluidNC and
Mach3 / LinuxCNC read `P` as seconds, so their output stays as it was. Phases 0 to 2 froze it on purpose; it is fixed here.

- **The package** (`src/post/builtin/marlin/post.toml`): `[caps] dwell = "milliseconds"` (the engine passes seconds × 1000
  to `{P}`) and `P = { format = "milliseconds" }` with `milliseconds = { decimals = 0 }`. Whole milliseconds, because Marlin
  reads `P` as a whole number and seconds × 1000 is not always one in floating point (2.01 s gives 2009.9999999999998, which
  the `seconds = {}` format would print in full). The format is not a length, so inch output writes the same number.
  `on_dwell` stays `G4 {P}`. `G4 S{P}` (seconds) was not possible: a word writes its own letter, so that would be `G4 SP0.13`.
  Marlin's spin-up wait is never emitted (`spindle = manual`), so the pen's requested dwell is the only `G4` the post writes.
- **The 3D preview** (`src/replay.rs`): it read every `G4 P` as seconds, so `G4 P130` would have played as a 130 s wait per
  pen-down. It now reads `P` the way the controller does: milliseconds when the job's dialect is Marlin (`Job::marlin()`),
  seconds otherwise. This is a fact about the controller, from the model; `replay` still shares no code with `toolpath` or the
  posts. `summary` reads a `G4` only right after `M3`, which Marlin never writes, and `verify` does not read `G4`.
- **Goldens.** `UPDATE_GOLDEN=1 cargo test --test golden` changed two files, three lines each, all `G4 P0.13` → `G4 P130`:
  `pen/marlin-metric-noarcs.nc` and `pen/marlin-imperial-noarcs.nc`. `pen-tool-change/marlin-*` have no `G4` (no spin-up wait
  on Marlin, and that case sets no pen dwell); the `G4 P1` in `opt-start-end-code*/marlin-*` is the machine's own start code,
  written as given. No `.notes.txt` and no snapshot in `tests/data` changed.
- **Tests.** `post::tests::marlin_dwells_in_whole_milliseconds` (0.13, 2.01, 0.125 and 30 s, mm and inch, against the other
  built-ins' seconds); `marlin_metric` and `the_builtins_capabilities` updated; `tests/replay.rs`
  `a_pens_rest_is_read_in_the_unit_of_the_controller` (a pen rest of 0.25 s on GRBL, Mach3 and Marlin: the text, and a 0.25 s
  wait in the replay on all three; it fails with 250 s on Marlin without the replay change).
