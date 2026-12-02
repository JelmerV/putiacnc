# PutiaCNC Post-Processor Plugin System — Design Specification

Nov 27, 2026 · @Jelmer

## Summary

The fork splits PutiaCNC's G-code stage in two: the toolpath generator emits a neutral program (an intermediate representation, IR), and a swappable **post-processor** turns it into text for one controller. Posts follow the Autodesk (Fusion/Inventor) model: event handlers, format and modal objects, declared capabilities and user-editable properties. Simple posts need only templates; anything with logic uses Rhai handlers. Each post lives with its machine configuration.

The first target is the TX-35 automatic tool changer (ATC) machine, whose VCarve post needs three things PutiaCNC cannot do today:

- `M06 T#` (tool change) with the** rack slot** number, not the order of first use.
- `G43 H#` (length offset) after every tool change, so each tool cuts at the right depth.
- A fixed header (`G28` (machine home), `G53 G0 Z0` (Z fully up), `G43 H` (length offset)) and footer that the post defines, not the generator.

This is a fork with no upstream-compatibility constraint, so large refactors are in scope. Scope is the core crate (`src/`), the machine manager and export UI, and the `putia-gcode` CLI. User posts are mm only. Machine control, 4/5-axis and cutter compensation stay out.

## Background: G-code today (v0.7.6)

Toolpath generation and G-code text are one step: `toolpath::generate(&ProjectData, Units) -> Output` writes finished text lines as it walks the operations. Dialects are `if` branches inside that step.

| Where | What it does | Why it blocks a plugin system |
| --- | --- | --- |
| `struct Em` in `src/toolpath.rs` | The emitter: `go()` formats `G0` (rapid move) / `G1` (cutting move) words, feed, decimals and units straight into `Vec<String>` | Number formatting and modal rules are hard-coded |
| `mach` / `marlin` flags | Branches for header, tool change (`T# M6` (tool change) vs `M0` (program pause) with a message), spindle (`M3` (spindle on) vs operator prompt), end (`M30` / `M2` (program end) / none) | Every new controller means more branches in a 2,535-line file |
| `select_tool()` | Numbers tools 1, 2, 3… in order of first use | No rack slot, no `G43 H#` (length offset) |
| `spin_wait()` | Writes `G4 P<seconds>` (dwell pause) | Fanuc-style controllers read `P` as milliseconds |
| `arcs::fit_arcs()` | Rewrites finished text lines into `G2` / `G3` (arc moves) | Works on text, so it is tied to one text format |
| `Machine.start_code` / `end_code` | Free lines inserted after the setup lines and before program end | Cannot replace the header or tool-change block, cannot use variables |
| `replay`, `verify`, `summary`, `split` | Read the G-code text back for the 3D preview, safety checks, summary and per-tool files | Their parsers expect today's dialects |

The text readers are deliberate: `ARCHITECTURE.md` says `replay` and `verify` share no code with `toolpath` "so they catch its mistakes". The design keeps that independence.

The dialect setting also lives in two places (`Machine.post` and the project's `job.post`), with values `""` (GRBL), `grblhal`, `fluidnc`, `mach`, `marlin`.

## Goals and non-goals

**Goals**

1. The TX-35 ATC machine runs a multi-tool job from PutiaCNC with the right rack slot and `G43 H#` (length offset) on every tool change. Output matches its VCarve post except one deliberate change: `M5` (spindle stop) before every `M06` (tool change), so safety does not rest on the controller's tool-change macro.
2. Built-in dialects (GRBL, grblHAL, FluidNC, Mach3/LinuxCNC, Marlin) keep their output unless a change is intended and reviewed through the golden files.
3. A user adds or adapts a controller by editing the post in that machine's configuration: no recompiling, no Rust.
4. Posts cannot touch files, the network or the project: a post only turns a program into text.
5. The toolpath generator holds no dialect branches.
6. `verify` still checks the final text on its own, so a bad post cannot slip a wrong move past the safety checks.

**Non-goals**

- Staying mergeable with upstream PutiaCNC. Upstream fixes are cherry-picked when useful.
- Inch output in user posts (built-in posts keep the inch support they have).
- Sending G-code to the machine (streaming, jogging, probing).
- 4th/5th axis, cutter compensation (`G41`/`G42`), canned drill cycles. The IR leaves room for them; no post uses them in this plan.
- Running Vectric `.pp` or Fusion `.cps` files directly. A `.pp` converter is a stretch item.

## Architecture

Generation becomes two stages joined by the IR. The generator asks the machine's post what the controller supports, emits events, and the post renders them; nothing above the post knows a G-code letter.

&#91;embedded content: G-code pipeline after the split · generator, IR, post, read-back\]

The safety check reads the final text, never the IR, so it stays independent of both the generator and the post. The move list, time estimate and 3D preview come from the IR; the source map ties each text line back to its event for the G-code panel.

## Intermediate representation

The IR is a flat list of events in a new module `src/program.rs`. All values are in mm, mm/min and seconds, absolute work coordinates; posts convert and format.

```rust
pub struct Program {
    pub meta: Meta,            // job name, stock, units wanted, wcs, machine id, used tools
    pub events: Vec<Event>,
}

pub enum Event {
    Comment { text: String, kind: CommentKind },       // Info, Operation, Pass, Warning
    OperationStart { index: usize, name: String, kind: OpKind },
    OperationEnd { index: usize },
    ToolChange { tool: ToolRef, next: Option<ToolRef> }, // next = for ATC pre-select
    SpindleOn { rpm: f64, dir: Dir },
    SpindleOff,
    Dwell { seconds: f64, why: DwellWhy },             // SpinUp, Requested
    Rapid { to: Xyz },
    Feed { to: Xyz, feed: f64, kind: FeedKind },        // Cut, Plunge, Ramp, Lead, Retract
    Arc { to: Xyz, center: [f64; 2], cw: bool, feed: f64 }, // helical when to.z changes
    Stop { message: String, optional: bool },
    ProgramEnd { park: Option<Xyz> },
}

pub struct ToolRef {
    pub id: String, pub name: String, pub number: u16, pub length_offset: Option<u16>,
    pub dia: f64, pub shape: String,
}

pub struct Xyz { pub x: Option<f64>, pub y: Option<f64>, pub z: Option<f64> } // None = unchanged
```

Design rules:

- **Intent, not syntax.** The generator says `ToolChange` and `SpindleOn`; whether that becomes `T5 M6` (tool change), `M0 (Change tool…)` (program pause) or an operator prompt on Marlin is the post's choice. Today's `select_tool()` logic for each dialect moves into the posts.
- **Every event keeps its index.** Posts return which event each output line came from (a source map). The 3D preview, the G-code panel and the time breakdown use that map instead of parsing the user's dialect.
- **Arcs are fitted on the IR**, not on text. The post engine fits runs of `Feed` events (`arcs::fit_items_from`) on the numbers the post writes (output units, rounded by its X/Y format), before it renders, and writes each arc through `on_circular`; `caps.arcs = none` fits nothing. Since phase 2 this is the only fitter in use; `arcs::fit_arcs` is a thin wrapper that reads text into the same items, and a test compares the two on every golden program. Since phase 4a the fitter's position comes from the program's moves only (where the tool is at the start of a range included), never from X/Y words in the text of a stop message or a tool name, as the text fitter read them (golden case `arc-start-after-stop`).
- **Times stay with the generator.** The `Move` list and time estimate are built from the IR, so they do not depend on the post.

**As built (phases 1 and 2).** `src/program.rs` differs from the sketch above where today's output needed it (details in `docs/devlog/post-processors-and-machines/`, phases 1 and 2): an `Event::Setup` for the setup block (`on_open`); `OperationStart { index, name }` (name = the operation's kind) and `OperationEnd { index }`, while the operation's description stays `Comment` events; `ToolChange { tool }` without `next` (the engine finds the next tool); `SpindleOn { rpm }` without a direction; `Feed { to, feed, write_feed }` without `kind`, where `write_feed` gives the feed the way `to` gives axes (the generator's modal rule); `Arc(Box<ArcTo>)` (boxed, so an event stays 48 bytes; the generator writes none yet); `ToolRef.number` is a `u16` and `length_offset` an `Option<u16>` since phase 3 (resolved from the machine's tool table, the tool or the order of first use; `ToolRef.from` says which); `Xyz` is three numbers and a mask. `Meta` holds the units, the resolved work offset, `start_at` and the trochoidal ranges; line numbers, arcs over the whole program and the machine's start and end code are properties of the post since phase 4a (`line_numbers`, `arcs`, `start_code`, `end_code`). A requested dwell is rounded to 0.01 s by the generator (a value, not a format). Since phase 4b `ProgramEnd.park` has a Z when the post has the well-known property `park_z`, and with `caps.length_offset` there is no first lift (the first move after each `ToolChange` is a `Rapid` with X and Y, then one with Z alone).

## Post-processor interface

Every post, built-in or user-made, implements one trait in `src/post/mod.rs` and declares what the controller can do. The generator reads the capabilities before it generates; the post renders after.

```rust
pub trait Post: Send + Sync {
    fn name(&self) -> &str;                 // shown in the machine manager
    fn caps(&self) -> &Caps;
    fn properties(&self) -> &[PropDef];     // user options, Fusion-style
    fn render(&self, prog: &Program, ctx: &PostCtx) -> Result<Rendered, PostError>;
    fn read_back(&self, units: Units) -> verify::ReadBack;  // phase 3: how verify reads the text (plain data)
    fn writes_inches(&self) -> bool { false }  // phase 4a: the built-ins only; the generator refuses inches for any other post
}

pub struct Caps {
    pub arcs: ArcSupport,          // None | Xy | Helical
    pub max_arc_sweep: f64,        // degrees; longer arcs are split (Fusion: maximumCircularSweep)
    pub tool_change: ToolChange,   // Manual (stop + message) | Atc
    pub tool_numbers: ToolNumbers, // FirstUse | Required (phase 3; default Required with Atc, FirstUse with Manual)
    pub length_offset: bool,       // writes G43 H# itself
    pub spindle: SpindleCtl,       // Controlled | Manual (operator starts it)
    pub dwell: DwellUnit,          // Seconds | Milliseconds | None (controller waits)
    pub comments: CommentStyle,    // Paren | Semicolon | None
    pub wcs_count: u8,             // 6 = G54-G59, 9 adds G59.1-.3
    pub max_line_len: Option<usize>,
}

pub struct PropDef { pub key: String, pub title: String, pub kind: PropKind, pub default: PropValue }
// PropKind: Bool | Int | Number | Text | Enum(Vec<String>)

pub struct PostCtx<'a> {
    pub machine: &'a Machine,
    pub props: &'a BTreeMap<String, PropValue>,   // values saved with the machine (Machine.post_props; plain JSON values)
    pub safe_z: f64,
}

pub struct Rendered {
    pub lines: Vec<String>,
    pub source: Vec<Option<usize>>,   // event index per line
    pub extension: String,            // "nc", "gcode", "tap"
    pub line_ending: LineEnding,      // Lf | Crlf
    pub notes: Vec<String>,           // warnings raised by the post
    pub troch_arcs: usize,            // arcs fitted (for the generator's notes)
    pub arcs: usize,
    pub numbered: bool,               // phase 4a: the line_numbers property was on
    pub start_lines: usize,           // phase 4a: lines of start_code / end_code put in
    pub end_lines: usize,
}
```

One engine implements the trait: it loads a post package (manifest, templates, optional Rhai script), described in the next section. Units are always mm in user posts. (Phase 2: `ToolChange` here is the enum `ToolChangeMode` in the code, so that it does not clash with the event; `Package` is the engine's type; `post::test_program(&caps)` is the fixed test program.)

**How the generator uses capabilities**

| Capability | Generator behaviour |
| --- | --- |
| `arcs = None` | No arc fitting; trochoidal loops stay as short lines with a warning (the post engine fits, so the post writes the note) |
| `tool_change = Manual` | Emits a `Stop` with the "change tool, touch off Z0" message before `ToolChange` (today's GRBL behaviour) |
| `tool_change = Atc` | No stop, and the machine stands still at the `ToolChange` (`Move.stop`; Mach3 / LinuxCNC today). The ATC checks run on the final text (Verification, item 3) |
| `tool_numbers = Required` (default with `Atc`) | Every used tool must have a number (rack slot or `Tool.number`), else an export error naming each tool without one |
| `tool_numbers = FirstUse` (default with `Manual`; the built-in Mach3 / LinuxCNC) | A tool without a rack slot or number of its own is numbered by order of first use, skipping the numbers the program's numbered tools have |
| `length_offset = false` with `Atc` and `Required` | Warning "every tool after the first relies on the controller's own tool length handling" (not with `FirstUse`: the built-in Mach3 / LinuxCNC, whose notes must not change) |
| `length_offset = true` (phase 4b) | No first lift: a work Z means nothing before the first tool's `G43`, so the post's `on_open` lifts in machine coordinates (`G53 G0 Z0`). After every `ToolChange` the first move is split: a `Rapid` with X and Y both (wherever they were) at the height the changer left the tool, then a `Rapid` with Z alone down to the operation's safe height; a rapid is done by the two, a cut that would come first is preceded by both over the point the tool is at |
| the property `stop_spindle_before_tool_change`, with `Atc` (phase 4b) | A post that has it decides the stop before a tool change: on, one `SpindleOff` while the spindle runs (none before the first tool, none after a pause that stopped it); off, none (the controller's macro stops it). A post without it (Mach3 / LinuxCNC) gets the stop as before |
| the property `park_z` (phase 4b) | `ProgramEnd.park` gets the Z (work mm, never below the last lift, a note when raised); with `Atc` every tool change starts with a lift to it (Vectric's home Z) |
| `spindle = Manual` | `SpindleOn` becomes a `Stop` asking the operator, no `SpindleOff` and no spin-up `Dwell`; the tool-change and pause messages start "Stop the spindle", the end is a stop "Stop the spindle, then resume" (today's Marlin behaviour). A requested `Dwell` (a pen's) stays |
| `dwell = None` | No spin-up `Dwell` events |
| `wcs_count` | The work offset: the job's choice when the controller has it, else G54 |
| the post's name | The first comment: `(PutiaCNC - <name>)` |

**Built-in posts are post packages too.** GRBL, grblHAL, FluidNC, Mach3/LinuxCNC and Marlin ship as packages embedded in the binary (`include_str!`), run by the same engine as user posts. That dogfoods the format, removes the Rust dialect code, and lets any built-in be copied and customised.

**Posts belong to the machine.** A machine either names a built-in (`"post": "builtin:grbl"`) or carries its own package in its folder (`"post": "local"`). There is no global post registry; sharing a post means sharing the machine folder or copying its post files into another machine. A machine whose post fails to load cannot export, and says why. As built (phase 4a): `post::for_machine(&Machine)` is the one place that picks the post, from the project's machine copy; `toolpath::generate` uses it with the copy's `post_props`, so the whole program, split files, plug pieces, the GUI's generator and the checks all write with the same post. The old dialect names ("", "mach", ...) read as the built-ins they were; an unknown `builtin:<name>` is an error, never GRBL.

## Post packages: Autodesk model, template shorthand

A post is a small package: a TOML manifest, text templates for simple handlers, and an optional Rhai script for handlers that need logic. The structure follows the Autodesk post engine used by Fusion and Inventor CAM, because it is the most widely known model and it handles modal codes and user options properly. The Vectric idea that survives is the no-code template for simple machines.

| Feature | Vectric `.pp` | Autodesk `.cps` (Fusion, Inventor) | PutiaCNC |
| --- | --- | --- | --- |
| Structure | Named text blocks | JavaScript entry functions: `onOpen`, `onSection`, `onLinear`, `onCircular`, `onClose`… | Same events as Rhai handlers; a template per handler as shorthand |
| Modal G codes | Separate `FIRST_FEED_MOVE` / `FEED_MOVE` blocks | `createModal` drops repeated codes | Modal groups in the manifest; no "first" blocks |
| Number formats | `VAR` lines: letter, modal flag, decimals | `createFormat` / `createVariable` objects | `[format]` and `[words]` tables |
| User options | Edit the file | `properties`, shown in the post dialog | `[properties]`, edited in the machine manager, saved with the machine |
| Capabilities | Implied by the blocks present | `allowedCircularPlanes`, `allowHelicalMoves`, `maximumCircularSweep` | `[caps]`, read by the generator before it runs |
| Tool context | `[T]` | `tool.number`, `tool.lengthOffset`, `getNextSection()` | `event.tool`, `event.next_tool`, `event.flags.first`, `event.flags.has_next` |
| Machine commands | One block each | `onCommand(COMMAND_STOP_SPINDLE)` etc. | `on_command` with named commands |
| Errors | None | `error()`, `warning()` | `error()` stops export; `warning()` adds an export note |

**Package layout** (in the machine's folder, see Machine profile):

```
machines/tx35/
  machine.json     # work area, rapid rates, tool rack, property values
  post.toml        # manifest: caps, properties, formats, modal groups, templates
  post.rhai        # optional: handlers that override templates
```

**The TX-35 manifest as an example** (as shipped in phase 4b: `examples/machines/tx35/post.toml`, the test `the_tx35_manifest_of_the_spec_is_the_shipped_one` keeps the two the same):

```toml
# The TX-35 automatic tool changer, as its VCarve post writes it (tests/data/tx35/TX-35_ATC.pp; README.md beside this file).
# Differences from VCarve on purpose: M5 before every M06 (stop_spindle_before_tool_change, default on), the first tool loaded
# before the first move, an M5 before the park at the end, and a feed on the first line (start_feed).

[post]
format_version = 1
name = "TX-35 ATC"
extension = "nc"
line_ending = "crlf"

[caps]
arcs = "xy"               # G2/G3 in the XY plane; a helical ramp stays straight moves
max_arc_sweep = 180
tool_change = "atc"       # M06 T#: the controller changes the tool
tool_numbers = "required" # every tool needs a rack slot (machine.json "toolTable") or a number of its own
length_offset = true      # G43 H# after every M06: no work Z before it, and after it X/Y first, then Z alone
spindle = "controlled"
dwell = "none"            # the controller waits for the spindle speed
comments = "none"

[properties]              # values in machine.json "post_props"
stop_spindle_before_tool_change = { type = "bool", default = true, title = "Stop spindle (M5) before M06" }
preselect_next_tool = { type = "bool", default = false, title = "Pre-select next tool after M06" }
arcs = { type = "bool", default = true, title = "Arcs (G2/G3) for circles and rounded corners" }
park_z = { type = "number", default = 29.52, title = "Park height at the end (mm, work Z)" }
start_feed = { type = "number", default = 5000, title = "Feed set on the first line (mm/min): the controller has a feed before the first move" }

[format]                  # trim = false keeps the zeros VCarve writes: X74.232, Z14.280, F2500.0
xyz  = { decimals = 3, trim = false }
feed = { decimals = 1, trim = false }
rpm  = { decimals = 0 }

[words]                   # modal = written only when the value changes
X = { format = "xyz", modal = true }
Y = { format = "xyz", modal = true }
Z = { format = "xyz", modal = true }
I = { format = "xyz", incremental = true }
J = { format = "xyz", incremental = true }
F = { format = "feed", modal = true }
S = { format = "rpm" }

[modal]                   # G1 only when the motion changes; G0, G2 and G3 on every move
motion = { codes = ["G0", "G1", "G2", "G3"], always = ["G0", "G2", "G3"] }

[templates]
on_open = """
G0 G28 G91 F{prop.start_feed}
{wcs}
G17 G80 G49 G0 G40 G90
G53 G0 Z0
G21
"""
# the tool only: the M5 before it and the spindle start after it are the program's own events (on_command)
on_section_tool = """
M06T{tool.number}
?preselect_next_tool: T{next_tool.number}
G43H{tool.offset}
"""
on_rapid    = "{G}{X}{Y}{Z}"
on_linear   = "{G}{X}{Y}{Z}{F}"
on_circular = "{G}{X}{Y}{I}{J}{F}"
on_command = """
?spindle_on: {S}M03
?spindle_off: M5
?stop: M0
?optional_stop: M1
"""
on_close = """
G0{Z:park}
G0{X:park}{Y:park}
M30
"""
```

Differences from VCarve on purpose: `M5` before every `M06` (the spindle stop is the program's own `SpindleOff`, written by `on_command ?spindle_off`, only with `stop_spindle_before_tool_change` on and the spindle running; none before the first tool); the first tool is loaded by `on_section_tool` before the first move, so there is no `G54 X0 Y0` between `M06`, `G43` and the spindle start; an `M5` before the park at the end; and a feed on the first line (`start_feed`, `F5000`), so the controller has one before the first move. All four are safe; Z stays up throughout: the header lifts in machine coordinates (`G53 G0 Z0`), the program writes no work Z before the first `G43`, and after every `M06` the tool goes across at the changer's height, then down on Z alone. The spindle start is `on_command ?spindle_on` (`{S}M03`), not part of `on_section_tool`, so it is written once per tool. `park_z` is the height of the park at the end and of the lift before every tool change (VCarve's home Z: 29.52 above a 14.28 safe Z in its jobs).

**Template rules.** (Reference with examples: `docs/posts/authoring.md`.)

- `{X}`-style words come from `[words]`: X Y Z (target; `{X:park}` the park position), I J (arc centre from its start), F, S, P (dwell in the `caps.dwell` unit). Each has a format from `[format]` (`decimals`, `inch_decimals`, `trim`, `length`; rounding as `toolpath::to_fixed`, never `-0`) and a mode: `as_given` (written when the event gives it: the axes the move changes, the feed when `Feed.write_feed`; the built-ins' rule), `modal` (`modal = true`: written when its text changes, and after a tool change or a stop again on the next move along it: X and Y on a move across, Z on a move up or down, so that a reset never adds an axis to a move; phase 4b: a section start resets nothing) or `always` (the default). `S{S}` is an error: the word writes its letter.
- `{G}` comes from the modal group `motion` (G0 G1 G2 G3; codes in `always` are written on every move).
- `{name}` is a variable (`units`, `wcs`, `text`, `message`, `section.number`, `section.name`, `tool.number`, `tool.offset`, `tool.name`, `next_tool.*`, `prop.<key>`); `{name|comment}` and `{name|plain}` filter it (safe in a comment; a plain message for controllers that show everything after `M0`).
- A placeholder with no value takes the whitespace before it; a line whose placeholders all have no value is left out. A cut that moves no axis (it only sets the feed) writes no line when F is `modal`: the next cut writes the feed (phase 4b, VCarve's form).
- A line starting `?name:` is written only when that property or flag is true, `?!name:` only when it is false.
- A whole-line `( … )` is a comment and an ending `( … )` an inline comment, both written in `caps.comments` style (`(…)`, `; …`, nothing), also for whole-line comments in the machine's start and end code. `;` is plain text in a template (GRBL's `M0 ; message`).
- Nothing else: no loops, no expressions. Unknown keys, words, formats, properties, variables, filters, flags or handlers, and a word or variable used where it has no value, are load errors with the file, the line and the fix. A spindle start or stop, an operator stop, or (with `atc`) a tool change that a template renders as nothing is a render error.
- Line numbers (`N10`, step 10) and the machine's start code (before the first lift) and end code (before the last line) are added by the engine after everything else, for a package that has the properties `line_numbers`, `start_code` and `end_code` (phase 4a; the built-ins have them).
- Property values come from the machine (`post_props`), else the package's defaults. A machine value of the wrong type, or for a name the package does not have, is an export error naming the machine, the property and the type it must be (an unknown name is an error rather than a note: a mistyped name would leave a setting the person believes is on at its default). Six names are read by PutiaCNC itself and must have their type: `line_numbers`, `arcs`, `stop_spindle_before_tool_change` (bool), `start_code`, `end_code` (text), `park_z` (number; phase 4b). A value written with `{prop.name}` must be one line, whether it comes from the manifest default or the machine.

**Handlers**

| Handler | Called | Default when not defined |
| --- | --- | --- |
| `on_open` | Once, at the setup (after the two header comments) | `{units} G90 G17 {wcs}`: units, `G90` (absolute coordinates), `G17` (XY plane), the work offset |
| `on_section(s)` | Each operation start | Nothing (the generator writes the operation's description as `Comment` events) |
| `on_section_tool(s)` | Each `ToolChange`: the first tool, and when the tool changes (flags `first`, `has_next`) | Per `caps`: manual `(Tool: name)` (the `Stop` before it asked the operator); atc `T# M6 (Tool #: name)`, plus `G43 H#` (length offset) with `length_offset`. `M5` and `M3 S` are the separate `SpindleOff` / `SpindleOn` events around it, so a template that starts or stops the spindle here writes it twice (refused by the export, phase 4b) |
| `on_section_end(s)` | Each operation end, after its pause | Nothing |
| `on_rapid` / `on_linear` / `on_circular` | Each move (a fitted arc through `on_circular`) | `{G} {X} {Y} {Z}`, `{G} {X} {Y} {Z} {F}`, `{G} {X} {Y} {Z} {I} {J} {F}` |
| `on_dwell(d)` | Spin-up or requested pause (flags `spin_up`, `requested`) | `G4 {P}` (dwell pause) in the `caps.dwell` unit |
| `on_command(c)` | `spindle_on`, `spindle_off`, `stop`, `optional_stop`, `coolant_on`, `coolant_off`, as `?flag:` lines of one template | `M3 {S}` (spindle on), `M5` (spindle stop), `M0 ({message})` (program pause), `M1` (optional pause), `M8` (coolant on), `M9` (coolant off) |
| `on_comment(t)` | Comments (flags `info`, `operation`, `pass`, `warning`) | `({text})`, written per `caps.comments` |
| `on_close` | The `ProgramEnd` | `G0 {X:park} {Y:park}`, `M30` (program end); `M5` is the `SpindleOff` before it. With `park_z` the park has a Z: write `G0 {Z:park}` first (the cross-check requires up, then across) |

**Rhai handlers.** A local package may carry a single `post.rhai` alongside `post.toml`. A function named
for a handler overrides that handler's template, including the default template if the manifest omits it. Each
handler takes two arguments, `event` and `ctx`. Scripts define functions at the top level and can call their own
helpers. The manifest still declares capabilities, properties, formats, motion modes and the fallback templates.

```rhai
fn on_section_tool(event, ctx) {
    if event.tool.number > 99 { error("TX-35 rack has no slot above 99"); }
    block("M06T{tool.number}");
    if ctx.props.preselect_next_tool && event.flags.has_next { block("T{next_tool.number}"); }
    block("G43H{tool.offset}");
}
```

The event and context are values for one call. The context includes the validated property values, units and work
offset. `block()` takes a single template line and expands it through the engine's existing words, filters
and modal rules. A script can also emit a comment, raise a warning note or stop the export with an error.
The engine assigns source events and adds line numbers and machine start/end code. For arc fitting, a
scripted non-motion event is a boundary. This lets the fitter plan from the IR and run the script just once,
during rendering. A fitted run is presented to `on_circular`.

The package loader compiles the snapshot's script without executing it. Rendering has no filesystem, network
or process APIs and bounds script source, evaluation, recursion, data sizes and output. A script failure discards
the render, and the same independent G-code checks still run before export. See [the phase 5 plan](phase-5-plan.md)
and [the authoring guide](../../posts/authoring.md).

## Tool numbers and length offsets

The same cutter can sit in slot 3 on one machine and slot 7 on another, so the slot belongs to the machine, not the tool. The machine gets a tool table; the tool keeps an optional default.

```rust
// model.rs — Tool, new optional fields (serde default = old files still load)
#[serde(default, skip_serializing_if = "Option::is_none")] pub number: Option<u16>,
#[serde(default, skip_serializing_if = "Option::is_none")] pub length_offset: Option<u16>,

// model.rs — Machine, new field
#[serde(default, rename = "toolTable", skip_serializing_if = "Vec::is_empty")]
pub tool_table: Vec<ToolSlot>,

pub struct ToolSlot { pub tool_id: String, pub number: u16, pub length_offset: Option<u16> }
```

**Resolving a tool's number** at generate time, first match wins:

1. The machine's `tool_table` entry for that tool id (the generator reads the project's copy of the machine, `ProjectData.machine`).
2. The tool's own `number`.
3. Order of first use (today's behaviour), only for posts with `tool_numbers = "first_use"`. These numbers skip every number already taken in this program by a tool resolved in steps 1 and 2.

The capability `tool_numbers` (`[caps]`) decides step 3: `"required"` (the default with `tool_change = "atc"`) makes a used tool that resolves to step 3 an export error naming each such tool; `"first_use"` (the default with `"manual"`) numbers it. The built-in Mach3 / LinuxCNC is an ATC post that sets `"first_use"`, so its output does not change. Two different used tools resolving to the same number is an error with every post. Loading the wrong cutter is worse than not exporting.

`length_offset` defaults to the resolved number (`H5` (offset register) for `T5` (tool number)), which is the usual Fanuc/Mach convention and what the TX-35 post expects. As built: the rack entry's `length_offset` when the number came from the rack, else the tool's own `length_offset`, else the number. The numbers are resolved once the generator has walked every operation (`src/toolnum.rs`), because the skip in step 3 needs every tool the program uses; each file of a split program is resolved on its own.

**UI:** the machine manager gets a "Tool rack" tab listing slots with a tool picker per slot; the tool manager shows each tool's slot on the selected machine. The setup sheet lists slot and H number per tool, so the operator can check the rack before pressing start.

## Machine profile, UI and CLI

**Machine profile.** Each machine becomes a folder under `<config dir>/putiacnc/machines/<id>/` holding `machine.json` and, for a custom post, `post.toml` and `post.rhai`. `machine.json` gains `post` (`"builtin:<name>"` or `"local"`), `post_props` (the property values) and the tool rack. The project's `job.post` is dropped: the project points at a machine, and the machine decides. Legacy machine and settings preservation is not a requirement for this milestone; older installations may need their machines configured again.

**Portability.** Exporting a machine writes its whole folder as one `.putiamachine` zip, post included, so importing it on another computer gives the same G-code. A project opened without its machine asks to import the machine or pick another.

**As built (phase 4a).**

- **Folders.** `<config dir>/machines/<folder>/machine.json` (the `Machine`: today's fields plus `post`, `post_props` and `toolTable`) and, for `"post": "local"`, `post.toml` (later `post.rhai`) beside it. A new machine's folder is named after its id (letters, digits, `.`, `-`, `_`; numbered when taken); the folder name and the id may differ (an import into a taken folder). `machines/index.json` keeps the order of the list and the default machine (`{"v": 2, "def": "<id>", "order": [folders]}`); a folder added by hand comes after the listed ones; a folder whose `machine.json` does not read is left alone and noted. A machine deleted from the list has its folder moved to `machines/.deleted/` (never deleted). Saving writes `machine.json` only when it changed and never overwrites a folder's `post.toml` (the folder is where the post is edited); it writes the post files of a machine whose folder has none yet (a copy, an import). Core: `machines::Store` (load, save, import), `machines::read_folder`, `machines::export_folder`.
- **Legacy scope.** Preserving legacy machine lists, settings, dialect choices or interrupted legacy migrations is not an acceptance criterion. Existing compatibility readers remain as best-effort helpers for old examples and fixtures; they do not promise equivalent output or recovery for old configurations. Current machine folders, project copies and `.putiamachine` packages remain supported.
- **Where a local post lives at generate time: in the project's machine copy.** `Machine.post_package` holds the package's files and their SHA-256 (`post::package_hash`: each file's name, length and text). Choosing a machine copies it into the project (`machines::apply_to_project`; the package only with `"post": "local"`). Why: a project then gives the same G-code on any computer and in any later session, generating does no file access (the background generator, the split files and the CLI read nothing from disk), and a post edited in the folder cannot change a project silently between two exports. The machine folder is where the post is edited; when the project's copy differs from the installed machine's selected post or its package content, `putia-gcode` notes it and uses the copy, and the app takes the folder's when the project is opened and says so (the "update the project?" prompt is phase 4c). A copy whose files no longer match their hash, a copy with no `post.toml`, a `"post": "local"` with no copy, and a package that does not load are export errors naming the machine, the folder and the problem; there is never a silent fall back to a built-in. Loaded packages are cached by content.
- **Files.** Summary and split annotations use the selected post's comment style (`paren`, `semicolon`, or omitted for `none`), including built-ins. `post.extension` must be empty or a portable filename suffix (an alphanumeric first character, letters/digits/`_`/`-`/internal dots; no paths or trailing dot); invalid suffixes fail lint and export with the manifest line. `Output::program_text` writes a program with its post's line ending: CRLF after every line for a `crlf` post (as VCarve writes the TX-35's files), the summary header and the comments of `split` and `pieces` included; an `lf` post's lines joined by LF with no newline after the last (byte for byte what PutiaCNC always wrote). `Output::file_path` adds the post's extension to a name without one. The CLI and the GUI export both use them.
- **`.putiamachine`**: a zip of the folder's files at the top level (deflated, fixed date, so the same folder gives the same bytes). Import accepts the files at the top or all in one folder (that folder names the new one), takes a new id when the id is taken and numbers a taken name and folder, refuses the whole file for a path outside the folder (absolute, a drive, `..`, a backslash, a link), leaves other files out with a note, limits sizes, and imports a post that does not load as it is with a note. Export refuses a folder whose `machine.json` does not read, whose post does not load, or that uses its own post and has none.
- **User posts are mm only**: `Post::writes_inches` is true for the built-ins only, and the generator (and `--check-post --imperial`) refuses an inch program for any other post with a message, instead of the cross-check's refusal of mm numbers under `G20`.

**Machine manager**

- **Post tab** per machine: pick a built-in, or "Customise" to copy the built-in into the machine folder as an editable package.
- **Properties form** generated from `[properties]`: checkboxes, numbers, dropdowns, with each property's title.
- **Capability summary** in one line ("ATC, G43 H (length offset), XY arcs, mm").
- **Test post** renders a fixed test program (every event type, two tool changes, an arc, a stop) beside the post source, with "Open folder" and "Reload".
- Load errors listed with file, line and the fix.

**G-code panel and 3D preview** follow the source map: clicking a line selects its step, whatever the dialect.

**Export window** uses the post's extension and line ending, and shows capability warnings (for example "this post has no arcs: circles are written as short lines") before saving.

**As built (phase 4c).** Every decision is in the core with a test; the windows draw and call it.

- **Machine manager**: three tabs, Machine (the old form without the post), **Post** and **Tool rack**. The Post tab picks one of the five
  built-ins or the machine's own post (`machines::set_post`: the property values the new post shares are kept, the others dropped and
  named), **Customise…** (`Store::customise`: the built-in's `post.toml` written into the machine's folder, the machine switched to
  `"post": "local"`; the text is the built-in's, name included, so the G-code is the same until the file is edited; a `post.toml` already
  there is replaced only after asking, or kept with "Use the one in the folder", `Store::use_own_post`), **Open folder** (`Store::folder_of`
  in the file manager), **Reload** (`Store::reload`: the folder's post files onto the list machine, and through `apply_to_project` onto the
  project), the capabilities in one line (`post::describe::caps_summary`, e.g. "ATC, G43 H, XY arcs, no dwell, no comments, mm, CRLF .nc"),
  and what stops the machine from exporting (`machines::post_issues`: the load error with its file, line and fix, or a value the post refuses;
  the machine is marked ⚠ in the list).
- **Properties form** from `[properties]`, in the manifest's order (`Package::properties_in_file_order`): bool → checkbox, int/number → a
  field (a length such as `park_z` in the app's units, `post::props::is_length`), enum → drop-down, text → a multi-line field (one line when a
  template writes it in a line); each with its title (translated for the built-ins' and the TX-35's) and its help on the control and the title.
  A value is read by `post::props::parse_input` and saved only when `Package::check_prop` accepts it, the same check the export makes
  (`prop_values` uses it); a refused value is shown at its field and never saved. A value equal to the post's default is not stored
  (`machines::set_prop`): the machine keeps what differs, and follows the post's default when the post changes it. The phase 4a switches for
  line numbers, arcs and the start/end code are this form now.
- **Test post** (a window): the post's `post.toml` beside the test program it writes, both read-only with line numbers, and above them the
  capabilities, the settings with the machine's values, the notes or the error: the report of `post::check::check_machine`, the function
  `putia-gcode --check-post <folder>` prints (a test asserts they are equal).
- **Tool rack tab**: a row per slot with the tool (picked from the library, shown by shape, name and size, never by id), the slot (`T`) and an
  optional `H`; add, remove, sort by slot; `toolnum::rack_problems` shows a slot two rows share, a tool in two rows, slot 0 and a tool the
  library lacks at the row (the clash rule is `toolnum::same`, which `resolve` uses too). The tool manager shows each tool's slot on the
  project's machine, with a button to the tab.
- **The project's copy against the installed post**: when a project opens whose copy differs (`machines::post_difference`: both names and
  hashes, the folder, the lines of each file that differ, the settings that differ), the app asks "Use the machine's current post / Keep the
  project's post". While the question is open, and when it is closed without an answer, the installed post is in use (the old rule) and the
  banner says so; "Keep" holds (`machines::apply_keeping_post`: the rest of the machine, rack and safe Z included, is the installed one's)
  until another machine is picked or the machine's post is changed on the Post tab. `installed_post_note` (the CLI's note) reads the same
  facts.
- **Safe Z**: a machine of the list always has one; a machine loaded without one gets `machines::DEFAULT_SAFE_Z` (5 mm), never the safe Z
  of the project that is open (`Store::load`, imports; a project's own machine copy takes that project's, `adopt_from_project`).
- **G-code tab and 3D preview**: `Output.source` (the post's `Rendered.source`) is kept on the output and shifted by
  `Output::insert_lines` when the summary header and the split comments are added (their lines have no event; a plug piece renames its
  stock line in place). `gcodelink` links a line to the preview's steps through it: every line of the event of the step in progress is
  highlighted, a click on any line of an event goes to just before that event's first step, and the 3D preview draws the steps of the
  highlighted lines in amber. `replay` still reads the text for the preview itself; nothing reads the dialect for the link.
- **Export window**: the post's name, extension and line ending, and `post::describe::export_info`'s warnings before saving: no arcs; a tool
  changer: check the rack's slots and measured offsets, with the slots the program writes (`T11/H11, T10/H10`); no spindle control; no
  comments; and for a tool changer with tools numbered by first use, in a split export, that each file is numbered on its own. The window
  opens when there is something to choose or to say. The save dialog proposes the post's extension; files are written by
  `Output::program_text`.
- **File → Import machine… / Export machine…**: the import window shows what a `.putiamachine` holds (`machines::preview_import`: the
  machine, its post and whether it loads, its settings, its rack by tool name) and, when a machine of the list has its id, asks to replace it
  (`Store::import_replacing`: the old folder goes to `machines/.deleted/`) or add it as a new machine; a post that does not load is imported
  as it is and the machine is marked. Export writes the project's machine.

**CLI**

```bash
putia-gcode project.json --machine ~/.config/putiacnc/machines/tx35 -o job.nc
```

```bash
putia-gcode --check-post ~/.config/putiacnc/machines/tx35
```

The second command lints a post and prints the rendered test program, for use in a post library's CI.

As built (phase 4a): `putia-gcode project.json [--machine <folder>] [--imperial] [-o out]`: `--machine` uses that folder's machine (its post, properties and tool rack) instead of the project's copy, as choosing it in the app does; `-o` without an extension takes the post's. `putia-gcode --check-post <folder | post.toml | builtin:name> [--imperial]` (`post::check::check_post`): a machine folder checks its own post (or the built-in it names) with the machine's property values, a folder with `post.toml` or a manifest path checks that package. Errors go to stderr with exit code 1 (2 for a wrong command line) and no file is written; every file of a program with plug pieces is made before the first is written.

## Verification

The refactor touches the code that decides where a spinning cutter goes, so every phase has a test gate.

1. **Golden files (phase 0, before any refactor).** Generate G-code for every project in `examples/` and the built-in samples, in every built-in dialect, and commit the output under `tests/golden/`. A test regenerates and compares byte for byte. Refactors are free, but any golden change needs a reviewed reason in the commit.
2. **Independent read-back.** `verify` keeps parsing the *final* text, not the IR. It becomes dialect-aware through a small read-only description built from the package (`verify::ReadBack`: comment style, I/J incremental, line numbers, motion codes always or modal, dwell unit, decimals of the axes, which tool numbers are pens), passed in as plain data, and gains a cross-check: the parsed motion must match the IR's motion events in order (`Rapid`, `Feed`, `Arc`, the first lift and the `ProgramEnd` park), paired by order and never through the source map. Tolerance (phase 3): half a unit of the output's last decimal, in mm, plus 1e-9 (0.0005 mm for 3 decimals; 0.0254 × 0.5 × 10⁻⁴ mm for 4-decimal inches); a fitted arc must end within that, with every point of the run it replaces within the fitter's tolerance (`arcs::ON_CIRCLE`, 0.005 mm) plus the rounding of the point, start and centre. A post that drops, reorders or mis-scales a move fails export, naming the line, its text and the expected position. Phase 4b: a park with a height (`park_z`) is two moves for the check, up to the height first, then across; across first, both at once or no height fail.
3. **ATC safety checks** on the final text when `tool_change = atc`:
   - the spindle is stopped (`M5`, spindle stop) before every `M6` (tool change) when the stop property is on (the well-known property name `stop_spindle_before_tool_change`, read from `PostCtx.props`, else the package's default); phase 4b: by exactly one `M5` (an `M5` right before an `M6` that finds the spindle stopped is a stop written twice, or one before the first tool), and with the property off no `M5` right before an `M6` ("right before": since the last move, spindle start or `M0`/`M1`);
   - every `M6` (tool change) is followed by a length offset before the first Z move, when `length_offset = true`; phase 4b: also no Z move in work coordinates before the first `M6` and its `G43`, and after every `M6` X and Y first: the first move that moves Z moves Z alone;
   - the spindle is running before every cutting move; phase 4b: and starts once per tool (an `M3` while it runs at that speed, with no `M5` or `M6` since, is refused);
   - every T number matches the resolved rack slot of the tool the IR says is cutting (as built: the `T` in effect at the k-th `M6` is the k-th `ToolChange`'s number, the number of `M6` equals the number of `ToolChange` events, and every `T` word is one of the program's tools, which leaves room for a pre-selected next tool).
4. **Post engine tests.** Each handler, modal group, word format, `?property:` line and Rhai helper has a unit test. The TX-35 package rendered for a fixed two-tool project is compared with a VCarve file for the same job; the only allowed differences are `M5` (spindle stop) before `M06` (tool change) and the first-tool ordering. The original VCarve post is committed as a fixture. As built (phase 4b): there are no VCarve projects, so `tests/tx35.rs` compares structurally: `tests/data/tx35_two_tools.project.json` (two tools at VCarve's speeds, T11 at 14000 rpm and T10 at 18000 rpm, VCarve's safe Z, a circle) on `examples/machines/tx35`, as the file is written (CR LF), against `vcarve/flower.nc` and `logo.nc` after normalising spaces, `M3`/`M03`, the word order of a spindle start and VCarve's first feed move (it writes `G1`, F and its axes again even when they are in effect): the header, every tool-change block and the footer line for line, the word style of every move (letters in the order G X Y Z I J F, decimals, modal words, I/J from the start), with three allowed differences: `M5` before each `M06` (property on), the first tool without `G54 X0 Y0` and with `M06`/`G43`/spindle before the first move, an `M5` before the park. `tests/golden/tx35/` holds the program with the property on and off.
5. **Sandbox tests.** A Rhai handler cannot open files, reach the network or loop forever; each case has a test.
6. **On the machine.** Before the TX-35 post is called done: an air cut 20 mm above the stock with offsets active, then a two-tool job on scrap, checking depth after the tool change.

## Roadmap

Phase 4 is the milestone that matters: the TX-35 runs a multi-tool job. Phases 0–2 are refactors that change no output, so the golden files prove them safe before any new behaviour lands.

Status on 29 Nov 2026: phases 0–4c done and shipped in **v0.8.0**, after the pre-release cleanup at the end of
[phase 4c](phase-4c-machine-manager.md#after-the-sprint-pre-release-cleanup); phases 5 and 6 are open (`TODO.md`). Each phase's log is in
this folder (linked from the phase number).

| Phase | What | Gate | Status | PR |
| --- | --- | --- | --- | --- |
| [0](phase-0-golden-files.md) | Golden files: the G-code of v0.7.6 frozen, byte for byte | the goldens are deterministic | done | [#1](https://github.com/JelmerV/putiacnc/pull/1) |
| [1](phase-1-ir.md) | The IR inside the emitter; a canonical renderer writes today's text | no golden changed | done | [#2](https://github.com/JelmerV/putiacnc/pull/2) |
| [2](phase-2-post-engine.md) | The post engine and post packages; the built-in dialects as packages; arcs fitted on the events | no golden changed | done | [#3](https://github.com/JelmerV/putiacnc/pull/3) |
| [3](phase-3-tool-numbers.md) | Tool numbers and length offsets from the tool rack; `verify` reads the post's format; the motion cross-check and the ATC checks | no existing golden changed | done | [#5](https://github.com/JelmerV/putiacnc/pull/5) |
| [4a](phase-4a-machine-posts.md) | Machine-bound posts, properties, machine folders, `.putiamachine`, the CLI | no built-in output changed | done | [#7](https://github.com/JelmerV/putiacnc/pull/7) |
| [4b](phase-4b-tx35.md) | The TX-35 package; safe tool changes and their checks | no built-in golden changed | done | [#9](https://github.com/JelmerV/putiacnc/pull/9) |
| [4c](phase-4c-machine-manager.md) | The machine manager's Post and Tool rack tabs, Test post, machine import, the G-code link | no G-code changed | done | [#10](https://github.com/JelmerV/putiacnc/pull/10) |
| — | Pre-release cleanup: legacy readers and migration removed, dead code, fork identity, docs, version 0.8.0 | no G-code changed | done (v0.8.0) | this release's PR |
| [5](phase-5-plan.md) | Rhai handlers for the logic templates cannot express, in subphases 5a–5c | sandbox, handler and export tests, existing goldens | implemented | [Draft #29](https://github.com/JelmerV/putiacnc/pull/29) |
| 6 | To be filled in: the original roadmap was an embedded diagram that did not survive the export to this file | | open, after v0.8.0 | |

Side pull requests during the sprint: [#4](https://github.com/JelmerV/putiacnc/pull/4) Marlin writes a requested dwell as `G4 P<milliseconds>` (a reviewed output
change, logged at the end of phase 2), [#6](https://github.com/JelmerV/putiacnc/pull/6) CI (clippy on Rust 1.100, the Pages workflow parked, actions updated), [#8](https://github.com/JelmerV/putiacnc/pull/8)
Marlin plug files name the piece and summaries read the zero in both comment styles.

Each phase merges only when its gate passes; dates are left open until phase 0 shows how many example projects and dialect combinations the goldens cover.

## Risks and decisions

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Refactor changes output by accident | Wrong cuts on users' machines | Golden files before any change; every golden diff needs a reviewed reason |
| Arc fitting on IR differs from text fitting | Subtle arc changes | Keep the text fitter until the IR fitter matches all goldens (done: the text fitter is a test helper now, `arcs::text`) |
| A machine's post is wrong (bad T tool number, missing G43 length offset) | Crash into stock or wrong tool | ATC checks in `verify`; motion cross-check; air-cut advice in the export notes |
| Fork drifts from upstream | Upstream bug fixes and features missed | Watch upstream releases; cherry-pick fixes in geometry and CAM by hand |
| Rhai handlers become the default for everything | Posts get hard to read and review | Built-in posts use templates wherever they can; scripts only where logic is needed |
| Post format frozen too early | Posts break on upgrade | `format_version` in every manifest; loader rejects unknown versions with a clear message |

**Decisions (27 Nov 2026)**

| Question | Decision | Effect on the plan |
| --- | --- | --- |
| Fork or upstream contribution? | Fork, with no compatibility constraint | Large refactors allowed; built-ins become post packages; `job.post` dropped |
| Where do posts live? | With the machine configuration | Machine folders with `post.toml`; no global post registry |
| Script language? | Rhai | Rhai handlers are part of the post model, not an afterthought |
| `M5` (spindle stop) before `M06` (tool change) on the TX-35? | Yes: do not rely on the tool-change macro | Property `stop_spindle_before_tool_change`, default on; checked by `verify` |
| Inch support in user posts? | No, mm only | No unit handling in templates or handlers |
| Post model to follow? | Autodesk (Fusion/Inventor), with Vectric-style templates as shorthand | Handlers, modal groups, properties, capabilities |

**Decisions (28 Nov 2026, phase 4b)**

| Question | Decision | Effect on the plan |
| --- | --- | --- |
| Who writes the `M5` before an `M06`? | The generator (`SpindleOff`, through `on_command`), decided by the post's `stop_spindle_before_tool_change` | One `M5` per change; none with the property off (VCarve's form); the engine's rule that a `SpindleOff` must write a line stays |
| Who starts the spindle after an `M06`? | The generator's `SpindleOn` (`on_command ?spindle_on`); `on_section_tool` writes the tool only | One start per tool; the TX-35 writes `{S}M03` in `on_command` |
| The first move after a tool change with length offsets | The generator splits it: X and Y at the changer's height, then Z alone; no first lift before the first tool | Every post writes it safely; the engine never adds an axis to a move after a reset |
| The park height | The well-known property `park_z` → `ProgramEnd.park` with Z; also the lift before every ATC tool change | The cross-check checks it as a real move, up first; built-ins unchanged |
| Matching VCarve's word style | Modal words go on across a section start; a feed-only cut has no line of its own with a modal F | Only user posts with modal words notice; built-in output unchanged |

**Decisions (28 Nov 2026, phase 4a)**

| Question | Decision | Effect on the plan |
| --- | --- | --- |
| Where does a machine's own post live at generate time? | In the project's machine copy: the package's files and their SHA-256 | Same G-code anywhere, no file access while generating; a copy that differs from the installed folder is reported (prompt in 4c) |
| A property name the post does not have? | An export error naming the machine and the property | A typo cannot leave a setting at its default unnoticed |
| Line numbers, arcs, start and end code? | Well-known properties of the post (`line_numbers`, `arcs`, `start_code`, `end_code`) | A user post that leaves them out has no such setting; the machine manager greys the control out |
| Line endings in a file? | CRLF on every line for a `crlf` post; an `lf` post as before (no newline after the last line) | No built-in file changes |
| The arc fitter's position | From the program's moves only | One reviewed golden change (`arc-start-after-stop`) |

**Licence.** The fork stays GPL-3.0-or-later, as PutiaCNC is. The OpenCNC TX-35 VCarve post is not confidential, so it is committed as a test fixture and the TX-35 package can ship with the fork.

## Sources

- [tonyrh/putiacnc](https://github.com/tonyrh/putiacnc): source read at v0.7.6 (`ARCHITECTURE.md`, `src/toolpath.rs`, `src/model.rs`)
- [PutiaCNC releases](https://github.com/tonyrh/putiacnc/releases)
- [Rhai scripting language](https://rhai.rs)
- `TX-35_G-Code_ATC_Arcs_mm_.tap.pp`: the machine's VCarve post-processor
- [Autodesk CAM post processor reference: entry functions](https://cam.autodesk.com/posts/reference/entry_functions.html)
