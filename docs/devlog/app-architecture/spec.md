# A responsive, safe and decoupled app — Design Specification

30 Nov 2026 · draft for review (@Jelmer) · sprint folder `docs/devlog/app-architecture/`

<!-- Kept up to date as phases land: a phase that builds something differently says so in an "As built (phase n)" paragraph
     where it applies, and in its own phase file. -->

## Summary

This sprint answers the maintainer's scalability review of 29 Nov 2026: a list of Rust shortcuts and their fixes, and a review of
`gui/src/main.rs`. Checked against the code and measured, about half of the review is advice for async web services that does not
apply to a desktop egui app, and part of the rest is already done. Measuring found bigger problems that the review missed:

| | Problem | Measured |
|---|---|---|
| A | The 2D view rebuilds and re-tessellates every toolpath move on every frame | 136 ms a frame with 5,000 shapes; 34 ms with 2,000 |
| B | Most files are written in place (`std::fs::write`), so a failed save truncates the project | Project, exports, setup sheet, settings, tool libraries, machines, `putia-gcode` |
| C | To follow the desktop theme, the UI thread runs four to seven `gsettings`/`gdbus` processes every 3 s | 2 ms each, 19 ms worst, here |
| D | Save and Export block until the toolpath is generated. Save waits only to embed G-code that nothing reads | 276 ms for the oval sign; 7.5 s for a big job |
| E | A finished toolpath is copied on the UI thread for the checks | 617 ms for 3.5 million moves |
| F | Every undo step copies the 3D relief | 96 MB for 60 steps at the import limit |

The review's structural point stands, for another reason: `App` has 200 public fields and 115 functions take `&mut App`. The cost
is coupling and merge conflicts, not lost parallelism. "Scalable" here means bigger jobs without stalls or memory growth, and
features and phase sessions that do not all edit `App` and `main.rs`. It does not mean servers or concurrent users.

**First target:** phase 1, safe writes. It is small, and it is the only phase that protects work the user cannot get back.

## The review, claim by claim

| Claim | What the code does | Verdict (phase) |
|---|---|---|
| `unwrap` → `Result` | About 72 `unwrap` calls in the core and 41 in the GUI outside tests; about 12 `partial_cmp().unwrap()` panic on NaN; a UI-thread panic leaves no report | Partly: a lint, `expect` with a reason, `total_cmp`, a panic hook (1, 6) |
| `Arc<Mutex>` everywhere | Five small mutexes (caches, GL resources); the app state is never locked | Does not apply |
| Blocking I/O in `async fn` | No `async fn` and no runtime; async crates appear only inside `rfd`, the file-dialog library | Does not apply; the real form is C and D (2a, 2b) |
| God functions → traits | `generate_with` and `cut()` | Already planned in the [toolpath-pipeline](../toolpath-pipeline/spec.md) sprint |
| `.clone()` everywhere | Only E and F cost anything | Partly: three targeted `Arc`s (2a, 3a) |
| Isolate the entry point | 95 environment lookups for screenshot scenes in `main.rs` and `App::new` | Applies (4) |
| Data access behind a trait | Tests already get a config folder per process | Partly: one atomic write function, no trait (1) |
| `&mut self` blocks concurrency | egui builds the UI on one thread by design; 5,000 shapes alone take 0.9 ms; heavy work already runs on threads | Wrong reason, right target: split `App` to cut coupling (5) |
| Disk I/O in the frame | 0.02–0.36 ms, once after a change, not every frame | Overstated; measured again with `fsync` (1) |
| Polling in the frame | Workers already use channels and `try_recv`; some timed repaints exist only to notice a finished worker | Mostly done (2a) |
| Clippy `allow`s | 10 `too_many_arguments` and 9 `type_complexity` warnings behind them | Applies, small (6) |
| Fix 1: pass fields to windows | Windows call `App`'s edit methods (`preview`, `run_tool`, `touch`), not just its fields | Applies, as parts with methods (5) |
| Fix 2: channels for I/O | The small writes must stay in order; exports are the big writes | Partly (1, 2b) |
| Fix 3: event-driven results | Already the pattern | Done; made uniform (2a) |

## Background

Measured at v0.8.0 (339a613, before the pure-Rust geometry merge) with a temporary test: the `fast` profile, 4 cores, the CPU side of
a frame as `gui/src/perf.rs` measures it. Phase 0 makes these measurements permanent and repeats them.

- **2D frame** (an outside profile on a grid of 8 mm squares, median): 13.5 ms with 500 shapes, 34.3 ms with 2,000, 136.5 ms with
  5,000. Of the 5,000-shape frame's 160 ms (build plus tessellation), the toolpath lines take about 125 ms: `canvas/mod.rs` calls
  `line_segment` once per move, while the 3D view already joins runs of moves (`view3d.rs:562`). The left panel takes about 30 ms,
  because `objects::rows` runs every frame (`objlist.rs:26`). The shapes alone take 3 ms.
- **Save** right after an edit waits in `finish_generation` (`files.rs`, lines 102, 384, 395, 410 and 446). It waits only to write
  `p.data.gcode` (line 451), which nothing reads back: `load_project` ignores it, `putia-gcode` generates its own G-code, and recovery
  and `tests/tx35.rs` clear it.
- **Toolpath hand-off:** `apply_generated` clones the `Output` for the checks thread. The app only reads an `Output`; the core adds
  the header and the split-file comments before the app gets it.
- **Relief:** a 600,000-cell height map is 1.6 MB of base64 in every copy of the project. `Backdrop.img` is already an `Arc<str>`.
- **Idle wake-up:** `request_repaint_after` (every 3 s, or 30 s when the window is not focused) drives the theme check, the recovery
  autosave, the workspace write 2 s after a view change, and the age of the recovery copy in the status bar.
- **Not problems:** settings writes (0.02–0.36 ms), the stale-operation check (0.01 ms), STL import (167 ms for 25 MB).

## Goals and non-goals

1. Every file that the app and `putia-gcode` write is replaced atomically. A failed write keeps the old file.
2. A panic writes a report, and after a UI-thread panic the next start says so.
3. The UI thread never waits on a process, the network or a generation.
4. Background work runs through one `Job<T>` type that wakes the window; `thread::spawn` appears only in `jobs.rs`.
5. The relief and the toolpath are shared through `Arc`, not copied. File formats do not change.
6. In `perf.rs` (release build), the 2D frame with 5,000 shapes takes at most 33 ms (median), and at most 40 ms while the toolpath
   updates or with everything selected; with 2,000 shapes it takes at most 20 ms. Phase 0 confirms these targets.
7. `App` is a few parts, and windows take the parts they use. A function that takes `&mut App` must be on an allowlist, which only
   shrinks.
8. `App::new` reads no environment variable.
9. `clippy::unwrap_used` is denied outside tests, float sorts use `total_cmp`, and the two crate-wide `allow`s are gone.
10. No behaviour change: goldens and the screenshot sweep are unchanged. The one intended change: project files no longer embed the
    G-code (phase 2b, decided by the maintainer on 30 Nov 2026).

**Non-goals:** an async runtime; building the UI on several threads; a message enum for every edit; a `Dialog` trait; a storage
trait; new crates; moving imports off the UI thread; an egui upgrade.

## Architecture

```
  UI thread (one egui frame)                                          other threads
  ┌─────────────────────────────────────────────────────────────┐
  │ App                                                         │◄── Job<T>: generation · checks · exports · trace · text
  │   doc  Document     project, history, selection, edit_ver   │    file dialogs · update · recovery · theme check
  │   gen  Toolpaths    Arc<Output>, pieces, checks             │    (result on a channel, then ctx.request_repaint())
  │   lib  Libraries    tool libraries, machines                │
  │   canvas, tools, v3, chrome (settings, theme, banner, …)    │
  │   housekeeping() on the idle tick: autosave · workspace     │
  │                  write · start a theme check                │
  └─────────────────────────────────────────────────────────────┘
```

- Only the UI thread changes `App`. Jobs get owned or `Arc`-shared inputs and send their results back.
- The UI thread starts no process, and waits on no generation and no big write. Small files are written on it, in order, through
  `persist`.
- Timed work runs on one clock: the idle tick runs `housekeeping()`, and a new timed task joins it instead of asking for its own
  wake-up.
- Derived data is cached by `edit_ver` (the project) or `out_ver` (the toolpath).
- Windows take parts. A function that takes `&mut App` needs an allowlist entry with a reason.
- The core still decides. Logic the split finds in the GUI moves to the core, with a test.

## Phases

**0: Baseline.** `perf.rs` cases for the measurements above: the 2D frame at 500, 2,000 and 5,000 shapes (at rest, updating, all
selected), the Export wait, the `Output` hand-off, and undo memory with a relief. Also a finer timing split of the left panel, the
screenshot sweep kept as the reference, and lint tests that record today's counts. Only new tests.

**1: Safe writes and a crash report.**
- `src/persist.rs`:
  - `write_atomic(path, bytes)` writes a temporary file in the same folder, syncs it and renames it over the target; on Unix it also
    syncs the folder. Symlinks are resolved and permissions kept. On Windows a failed rename is retried three times, 50 ms apart.
  - `write_if_changed(path, bytes)` skips the write when the file already holds those bytes.
  - `write_atomic_with(path, f)` does the same for streams (a zip, a download).
- Every writer uses it: the project, `write_program`, split files, the setup sheet, tool libraries, machines, settings, workspaces,
  recovery, the updater's download, the `.putiamachine` and library exports, and `putia-gcode`.
- `tests/persist_lint.rs` fails on `fs::write`, `File::create` or a writing `OpenOptions` anywhere else. Its allowlist: the recovery
  lock file and `putia-i18n`.
- Writes stay synchronous on the UI thread, which keeps them in order. Phase 1 measures each writer with `fsync` on real disks
  (Linux, and Windows with its virus scanner on). A writer above 16 ms at the 95th percentile moves to a job, with one job per file at
  a time.
- Tool libraries switch to `write_if_changed`: today every project load rewrites them.
- Panic hook: writes `crash-<time>.txt` to the config folder (version, OS, thread, message, place, backtrace), then runs the previous
  hook. After a main-thread panic, the next start shows a banner with an *Open folder* button.

**2a: Jobs, the shared toolpath, the idle tick and the theme.**
- `gui/src/jobs.rs`: `Job<T>` is a result channel plus a wake-up. It offers `spawn(ctx, name, f)`, `poll()` (which returns `Ready`,
  `Running` or `Lost`) and `wait()` (for tests and `finish_generation` only).
  - It has no version, since a version travels in the result, and no cancel flag: the pipeline sprint's phase 4 captures its `Cancel`
    in the job's closure.
  - `App` holds an `egui::Context`. `App::new` creates a default one, and `main` sets the window's.
- Moved onto `Job`: generation, checks, split export, trace, text outlines, file dialogs, the update check and download, and the
  recovery scan and write. Timed repaints remain only for things that move on screen and for the idle tick, each with a comment.
- `App.output` becomes `Option<Arc<Output>>` and `PiecePart.output` becomes `Arc<Output>`; the checks job gets the `Arc`.
- `housekeeping()` owns the idle tick (3 s, or 30 s unfocused) and lists its clients.
- Theme: `theme.rs` gets `read_desktop() -> Desktop`, which runs the processes, and a pure `for_mode(mode, &Desktop) -> Theme`.
  - The desktop is read once before the window opens.
  - On the tick, a job reads it again. Only one check runs at a time, so a hung `gdbus` call holds back only the next check. The
    frame applies a change when the job returns.
  - A theme choice in Preferences applies at once, with no process.

**2b: Save and Export without waiting.**
- Save stops embedding the G-code (**decided by the maintainer, 30 Nov 2026**). The `gcode` field goes from `ProjectData`, and so
  do its users: `write_project`, recovery's clearing of it, `shapes::blank_project` and `tests/tx35.rs`.
  - Old files that have the key still open, because keys this version does not know are ignored. This is not a legacy reader:
    nothing is converted.
  - Save no longer calls `finish_generation`. It never waits, stays synchronous, and needs no new state.
  - The files of big jobs shrink by the size of their program (about 100 MB for the 3.5-million-line pocket).
  - `CLAUDE.md` rules out parity with the old browser app and compatibility with older versions, so no reader of the copy has to be
    kept. A CHANGELOG line says the key is gone; Export is how to get the G-code.
- Export: the window opens at once. *Export…* is greyed out, with its reason and a spinner, until the toolpath and its checks are
  current.
  - Pressing it takes a snapshot of the `Arc<Output>`s (plus `out_from` for split files), and a job writes them.
  - Today, an edit made while the file dialog is open is exported without its warnings being shown.
- Setup sheet: greyed out, with its reason, while the toolpath updates. It takes the same snapshot and is written on the UI thread
  (the page is small).

**3a: Shared project data.** `Relief.hm` becomes an `Arc<str>`. serde's `rc` feature is already on, so the JSON does not change; a
test checks the sample projects. `gen_from` and `out_from` become `Arc<ProjectData>`.

**3b: Drawing at scale.**
- `edit_ver` on `App`, bumped by `touch()`, undo, redo, open and new. The fuzz test fails when the project changes without it.
- `Memo` caches: the object rows and search keyed by `(edit_ver, query)`, and the selection handles keyed by
  `(edit_ver, selection)`.
- The 2D toolpath, in steps, stopping as soon as goal 6 holds:
  1. Each run of moves with one style becomes one `Shape::line`, culled to the view.
  2. Points closer than half a pixel are merged.
  3. Only if needed: a cached, tessellated `Mesh`, keyed by `out_ver`, the stale operations, the solo and hovered operation, the style
     and the zoom, and translated on pan. egui 0.27 copies a mesh shape every frame.
  4. Last resort: a GL line buffer.

**4: Scenes out of start-up.**
- All `PUTIACNC_*` hooks of `main.rs` and `gui/src/app/` move to `scenes.rs`: `Scenes::from_env`, one documented field per variable.
- `App::with(arg, &Scenes)` applies each scene where it applies today, before or after the start-up file opens.
- `App::new(arg)` becomes `App::with(arg, &Scenes::default())`, so its 91 call sites stay.
- Tests: no `env::var` under `gui/src/app/`, and `Scenes` matches `docs/testing.md`.

**5a–5e: The parts of `App`.** One part per sub-phase. A script does the renames and is kept in the phase log, methods move with
their fields, windows switch to taking parts, and the allowlist (`gui/src/app_lint.rs`) shrinks.

| | Part | Holds |
|---|---|---|
| 5a | `Document` | path, project, history, selection, `modified`, the saved copy, `edit_ver`; `touch`, undo and redo, `run_tool`, the edits |
| 5b | `Toolpaths` | outputs, pieces, versions, the generation and checks jobs, clamp hits (computed in the core) |
| 5c | `Libraries` | tool libraries, machines and their stores |
| 5d | `ToolWindows` | one struct per tool window (Offset, Combine and Align grouped like `ArrayTool`) |
| 5e | `CanvasState`, `Chrome` | view, drag, drawing options, ghost; settings, theme, banner, panels, which windows are open |

5a is a pilot. Its log reports what still takes `&mut App` and which borrow conflicts came up. The maintainer then decides on 5b–5e
and sets the allowlist's end target. `Document` holds no egui type.

**6: Lints.**
- `clippy.toml` sets `allow-unwrap-in-tests`, and both crates get `#![deny(clippy::unwrap_used)]`; `expect` with a reason is allowed.
- Float sorts use `total_cmp`.
- The crate-wide `too_many_arguments` and `type_complexity` allows are removed; each site gets a struct, a type alias or a local
  `allow` with a reason.
- `src/toolpath.rs` waits until the pipeline sprint has moved it.

## Verification

Every phase runs `cargo test --workspace` and clippy, checks that the goldens are unchanged
(`git diff --stat main -- tests/golden tests/data`), runs the CLI flow on `tests/data/` and `examples/projects/`, and, for GUI
phases, runs `scripts/shot.sh`, as `CLAUDE.md` asks. In addition:

| Phase | Proof |
|---|---|
| 1 | Persist tests (a failed write keeps the old file, no temporary file is left); the lint; write times in the log; a screenshot of the banner |
| 2a | The `thread::spawn` lint; the theme tests; the requested repaint delay when idle is at most 3 s |
| 2b | Release test: Export during a generation of more than 1 s keeps every frame under 50 ms and writes the snapshot; Save right after an edit returns at once; a saved project has no `gcode` key, and an old file with one still opens |
| 3a | The samples' JSON is unchanged; undo memory is measured |
| 3b | The goal 6 limits in `perf.rs`; 2D screenshots at rest are identical |
| 4, 5 | The screenshot sweep is identical; the lint tests pass |
| 6 | Clippy is clean with the new settings |

By hand (the maintainer):
- Drag a shape for 30 s: no stutter.
- Switch the desktop theme: the app follows within 3 s.
- Save on a full disk: the old file survives.
- Export right after an edit: the window keeps answering.
- Leave a changed project alone for a minute: a recovery copy appears.

## Roadmap

| Phase | Gate | Effort | Status | PR |
| --- | --- | --- | --- | --- |
| 0 Baseline | only new tests; numbers in the log | S | open | |
| 1 Safe writes, crash report | persist and lint tests; goldens unchanged | S–M | open | |
| 2a Jobs, `Arc<Output>`, tick, theme | `thread::spawn` lint; theme and repaint tests; sweep identical | M | open | |
| 2b Save and Export without waiting | the Export-during-generation test; goldens unchanged | S–M | open | |
| 3a Shared project data | JSON unchanged | S | open | |
| 3b Drawing at scale | goal 6 limits; screenshots identical | M | open | |
| 4 Scenes | sweep identical; env lint | S | open | |
| 5a Document (pilot) | no behaviour change; report for 5b–5e | M | open | |
| 5b–5e Other parts | no behaviour change; the allowlist shrinks | L | open | |
| 6 Lints | clippy clean; goldens unchanged | S | open | |

S is about one session, M two or three, L more.

**Order with the toolpath-pipeline sprint:**
1. This sprint's phases 0, 1, 2a and 2b. Phase 2a gives the pipeline's phase 4 a `Job` to run the generation in.
2. The pipeline's phases 0–4. Its phases 0–3 touch only `src/toolpath*`, so they can run beside this sprint's 3a and 3b.
3. This sprint's phases 3a, 3b, 4 and 5.
4. The pipeline's phases 5 and 6, which add operation-card controls; this sprint's split must not land between them.
5. This sprint's phase 6.

## Risks and decisions

| Risk | Mitigation |
| --- | --- |
| The `App` split reorders effects within a frame | No-change gate (fuzz, audit, walkthrough, layout tests, identical sweep); scripted renames; 5a as a pilot |
| Merge conflicts during 5a–5e | Short sub-phases; no other GUI phase open meanwhile; the rename script can be run again on a branch |
| `fsync` makes a write slow | Phase 1 measures it; a slow writer moves to a job |
| A Windows rename fails because another program holds the file | Retries; the old file stays; the message says the file is in use |
| A program outside this repository reads the embedded G-code | Decided by the maintainer; none is known; parity with the browser app is not a goal (`CLAUDE.md`); a CHANGELOG line |
| A theme check hangs on D-Bus (up to 25 s) | It runs as a job; the next check waits for it |
| A new timed task bypasses `housekeeping()` | The architecture rule; every timed repaint carries a comment |
| An edit skips `touch()` | The fuzz guard names the action |
| `total_cmp` orders -0.0 before +0.0 | The golden gate; a changed golden is investigated, not regenerated |

| Decision | Choice |
| --- | --- |
| Async runtime, message enum, `Dialog` trait, storage trait, new crates | None: none of them fixes a measured problem |
| How `App` is split | By owner, into parts with methods, not into loose fields; 5a decides the rest |
| A writer thread for the settings files | No: the writes stay synchronous and in order unless phase 1 measures them above a frame |
| `Job` | A channel and a wake-up only; no version, no cancel flag |
| The idle tick | Kept as the clock of `housekeeping()` (maintainer, 30 Nov 2026) |
| The desktop theme | Follows the desktop live, checked by a job on the tick (maintainer, 30 Nov 2026) |
| Save | Stops embedding the G-code, so it never waits (maintainer, 30 Nov 2026) |
| Export | Writes a snapshot taken when *Export…* is pressed |
| The 2D toolpath | Runs and merging first; a mesh cache only if needed; GL last |
| `App::new` | Keeps its signature; scenes come in through `App::with` |
| Structured generator notes (`add_setting_warnings` parses text) | Handed to the pipeline sprint's phase 2 |

## Open questions

- Should `Document` move to the core, so the CLI and tests can edit a project without the GUI?
- Once reliefs are shared, should the history be bounded by size instead of 60 steps?

## Sources

- The review the maintainer supplied on 29 Nov 2026.
- The code at 339a613: `gui/src/main.rs`, `gui/src/app/` (`mod.rs`, `generate.rs`, `files.rs`, `edit.rs`, `session.rs`), `canvas/mod.rs`,
  `objlist.rs`, `theme.rs`, `recovery.rs`, `wsui.rs`, `toolmgr.rs`, `prefs.rs`, `view3d.rs`, `perf.rs`, `fuzz.rs`, `src/machines.rs`,
  `src/history.rs`, `src/model.rs`.
- [`ARCHITECTURE.md`](../../../ARCHITECTURE.md), [`docs/testing.md`](../../testing.md) and the
  [toolpath-pipeline spec](../toolpath-pipeline/spec.md).
- Measurements: a temporary test in the GUI crate (removed), one clippy run with the two `allow`s taken out, and the theme processes
  timed with Python's `subprocess`.
