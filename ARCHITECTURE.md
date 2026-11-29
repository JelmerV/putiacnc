# How PutiaCNC is put together

Two Rust crates in one workspace.

| Crate | Folder | What it is |
|---|---|---|
| `putiacnc-core` | `src/` | Everything that is not a window: the project model, geometry, toolpaths, G-code, checks, undo history, selection rules. Binary `putia-gcode` (project JSON in, G-code out with the machine's post; `--check-post` lints a post). |
| `putiacnc-gui` | `gui/src/` | The egui/eframe window. Binary `putiacnc`. |

The rule that keeps this manageable: **anything that decides something lives in the core crate, with a test.**
The GUI draws, reads the mouse and keyboard, and calls core functions. If you find yourself writing an `if` that
changes the project inside a drawing function, it probably belongs in core.

## Data

- A project is `ProjectFile { data: ProjectData, .. }` (`src/model.rs`), saved as JSON. The structs mirror the file
  format of the old browser app, so old projects still load.
- Lengths are millimetres; feeds are mm/min. Loop points are integers in 1/1000 mm.
- `ProjectData` holds the stock, `loops` (every drawn shape), `groups` (placed text and imports), `ops` (operations),
  `tools`, `clamps`, the optional 3D `relief`, and the machine.
- Each `LoopData` has `ops: Vec<i64>`: operation IDs referencing the same editable geometry. The legacy JSON `op` number is accepted (0 = none); shared geometry uses an array. Membership edits affect only the chosen operation. Split exports intersect memberships before generation, so a shared outline cannot leak another operation into a file.
- Two kinds of group exist on a shape (`LoopData`): `grp` (a placed text or an import) and `ug` (made with Edit > Group).
  They are selected, moved and copied as one unit; `selection::unit_of` is the single place that decides this.

## Core crate (`src/`)

| Module | Job |
|---|---|
| `model` | The data structures above, with serde defaults for old files. |
| `shapes` | Making and changing shapes, per-operation defaults, `add_operation` / `add_inlay`, `GroupCopies` (fresh group ids when copying), tabs bookkeeping. |
| `clip` | A thin safe wrapper over Clipper 6.4 for offsets and boolean operations. |
| `arcs` | Fits runs of short straight cuts that lie on a circle as arcs (`fit_items`, on the numbers as written; `fit_arcs` reads text into the same items). The post engine uses it. |
| `trim`, `cleanup` | The Trim and Extend tool; the Clean up command for imported drawings (joins paths, drops duplicates, finds open contours). |
| `svg`, `dxf`, `bitmap`, `text` | Importers and the font-to-outline code. |
| `toolpath` | `generate(&ProjectData, Units) -> Output`: profile, pocket, V-carve, drill, inlay, tabs, lead-in; the emitter pushes the program as events, with the move list and a time estimate. It writes with the post of the project's machine copy (`post::for_machine`) and its property values, reads the post's capabilities (manual or automatic tool change, who runs the spindle, work offsets) and holds no dialect branches. |
| `program` | The intermediate representation between the generator and the text (`Program`, `Event`, `docs/devlog/post-processors-and-machines/spec.md`). |
| `post` | Post-processors (phase 2 of the spec): the `Post` trait and `Caps`, the engine that loads a post package (TOML manifest, `manifest.rs`; templates checked at load, `template.rs`) and renders a program with it (`engine.rs`: arc fitting, handlers, word modes, start/end code, line numbers, a source map), number formats and text filters (`text.rs`), and the five built-in dialects as embedded packages (`builtin/<name>/post.toml`). `machine.rs` picks a machine's post (its built-in, or its own package carried in the machine copy) and `check.rs` lints one (`putia-gcode --check-post`, and the machine manager's Test post: `check_machine`). `props.rs` holds the one check of a property value that the export and the machine manager's form share, reads a form field in the app's units and carries values over when a machine's post changes; `describe.rs` says what a post means in words (its capabilities in one line, the export window's warnings). How to write one: `docs/posts/authoring.md`. |
| `gcodelink` | The link between a line of the G-code tab and a step of the 3D preview, through the source map (`Output.source`, kept in step when the summary, a split or a plug piece adds lines): the same for every post, without reading its dialect. |
| `machines` | The machine list: one folder per machine under `<config dir>/machines/` (`machine.json`, and `post.toml` for a post of its own; `index.json` keeps the order and the default), the move of an old `machines.json` into folders, settings saved before phase 4a in the new form (`migrate`), and a machine as one `.putiamachine` zip. What the machine manager decides is here too: a machine's post changed (`set_post`), Customise and Reload (`Store::customise`, `reload`), what stops a machine from exporting (`post_issues`), a project's copy of a post against the installed one (`post_difference`), the import preview and replacing a machine. |
| `relief` | The 3D model roughing, finishing and detail (rest machining) passes. |
| `rest` | Rest machining of pockets: what the main cutter leaves (the pocket minus the pocket "opened" by the cutter) and the area a smaller cutter must visit. |
| `joints` | Dogbone corner reliefs and finger joints, and the box plates. |
| `pieces`, `split` | Inlay plugs on a separate piece of stock; one program split into several files (per tool or per operation). |
| `feeds` | Feeds and speeds by material, tool and machine stiffness. |
| `linetext` | Single-line (Hershey) text for pen drawing. |
| `sim` | Material-removal simulation on a height field: each cutting move is stamped into a grid with the tool's profile, which the 3D preview shows. |
| `checks` | Reads the generated toolpath and reports what would go wrong: clamp collisions, depth beyond the stock, and so on. |
| `replay`, `verify`, `summary` | The G-code text read back: as steps for the 3D preview, as an independent safety check, and as a plain summary of what the program will do. Neither shares code with `toolpath`, so they catch its mistakes. |
| `setup`, `sample`, `surface`, `setupsheet` | First-run setup (machine and starter tools); the sample projects (name plate, finger-joint box) made to fit the user's machine; the Surface tool (a pocket over the whole stock with a wide cutter); the printable setup sheet (HTML). |
| `history` | Undo and redo as project snapshots, each tagged Drawing / Project / Both, so the toolbar and the Edit menu can step differently, and named ("Resize rectangle"): by the command, or by `changes::label` when the step is classified. |
| `selection` | Selection units, group and ungroup. |
| `objects` | What things are called: operation kinds and names, shape kinds, the object list's rows (one per selection unit, with name, kind, operations, eye and lock), its search, naming, hiding and locking. |
| `changes` | What changed between two states of a project, in words (shapes matched by alignment; operations and cutters by id): the history's step names and preview, and the comparison with the saved file (`diff`, `label`, `summary`, `affected`). |
| `multiop` | Editing several operations at once: which settings they share, their common value or Mixed, setting one value on all. |
| `why` | Why an action is unavailable, as the greyed-out control says it; the window greys a control out exactly when this gives a reason. |
| `workspace` | Each project's window arrangement (view, split, folded cards, what is shown, tab), kept in `workspaces.json` in the settings folder. |
| `deps` | What deleting shapes takes from each operation, and detaching them from one operation instead. |
| `stale` | Which operations of the toolpath on screen an edit has made out of date. |
| `machines`, `toollib` | Machine definitions and the tool library. |

## GUI crate (`gui/src/`)

`main.rs` owns the window and the frame loop: it lays out the panels and calls into the modules below.
`app/` is the shared state (`App`) and what changes it.

| Module | Job |
|---|---|
| `app/mod.rs` | The `App` struct, the drag states, `Mode`, and the tests that exercise `App` as a whole. |
| `app/session.rs`, `files.rs`, `generate.rs`, `edit.rs` | New / load / preferences; opening, importing, saving, exporting; background toolpath generation and the checks; delete, duplicate, offset, combine, undo steps, snapping. |
| `canvas/` | The 2D drawing: `mod.rs` (the big `canvas()` function and keys), `palette.rs` (tool palette, options bar, zoom card), `handles.rs`, `tabs.rs`, `nodes.rs`, `trim.rs`, `rulers.rs`, `draw.rs`. |
| `panels/` | `menu.rs`, `bottom.rs` (the bottom bar), `dialogs.rs` (status bar, confirm), `project.rs` (project and operations panels), `stock.rs` (stock and clamps cards). |
| `view3d.rs`, `viewcube.rs` | The 3D preview and its cube card. |
| `preview.rs` | The "ghost" previews for tools that change the drawing: the tool runs on a scratch copy, what it would change is drawn over the canvas, and applying does exactly that. |
| `model3d.rs` | The Import 3D model dialog (pick which axis is up). |
| `zoomcard.rs` | The zoom card (2D and 3D). |
| `text.rs`, `array.rs`, `offset.rs`, `combine.rs`, `corners.rs`, `align.rs`, `trace.rs`, `cleanup.rs` | The dialogs and popovers of the tools of the same name (Text, Array and copy, Offset, Combine, Fillet and chamfer, Align, bitmap trace, Clean up). |
| `toolmgr.rs`, `machmgr.rs`, `toolpick.rs` | Tool and machine managers, the tool picker. |
| `posttab.rs`, `racktab.rs`, `testpost.rs` | The machine manager's Post tab (the post, Customise, Open folder, Reload, the settings form) and Tool rack tab, and the Test post window. |
| `postask.rs`, `machimport.rs` | The question when a project's copy of its machine's post differs from the installed one; the import window of File → Import machine…. |
| `fingers.rs`, `boxgen.rs`, `surface.rs` | The Finger joint, Box and Surface windows. |
| `setup.rs`, `tour.rs` | The setup assistant (first run) and the quick tour. |
| `exportui.rs`, `timeui.rs`, `units.rs`, `tips.rs` | The export window (split into files); the time breakdown; messages from the core rewritten in the user's units; hover help. |
| `audit.rs`, `fuzz.rs`, `perf.rs`, `walkthrough.rs` | Tests only: the walk-through of phase 4c driven through the `App` (install, rack, settings, Test post, export = `putia-gcode`); every dialog drawn and checked in every size and unit; random sequences of user actions; frame time of the 3D preview with big toolpaths. |
| `checkui.rs`, `osnap.rs`, `dynin.rs` | The warnings chip, list and 3D markers; object snap; typed values while drawing. |
| `objlist.rs`, `histui.rs`, `multiopui.rs`, `startpt.rs` | The Objects section of the left panel; the History window; the card for several selected operations; the start marker of a profile's shape. |
| `delask.rs`, `compareui.rs`, `wsui.rs` | The question before deleting shapes operations use; the comparison with the saved version; restoring each project's workspace. |
| `disabled_lint.rs` | Tests only: reads the window code and fails on a control that can be greyed out without saying why. |
| `icons.rs`, `theme.rs`, `widgets.rs`, `csd.rs`, `about.rs`, `update.rs`, `prefs.rs`, `shortcuts.rs` | Drawn icons, colours, shared widgets, the window header, About, update check, preferences, the shortcut list. |

## How a change reaches the machine

1. An edit records a snapshot in `App.hist`, changes `project.data`, and calls `App::touch()`.
2. `touch()` marks the toolpath stale. `generate.rs` starts a worker thread that runs `toolpath::generate`
   on a copy of the project; only the latest request wins, and a result for an old project is dropped.
3. When the result arrives, `checks::run` is started in another thread on the same data.
4. The G-code panel, the 3D preview and Export all use that `Output`. Saving or exporting never uses an old one.

## Adding a feature

- Put the decision in core with a unit test (`#[cfg(test)]` in the module, or a file in `tests/`).
- If it changes G-code, add or update a golden test (`tests/golden.rs`, see `docs/testing.md`).
- Keep the window code to drawing and input. New dialogs get their own file in `gui/src/`.
- Run `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` (CI does both).
