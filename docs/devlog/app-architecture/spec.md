# A responsive, safe and decoupled app: safe writes, jobs, shared data, drawing at scale and a split `App` — Design Specification

29 Nov 2026 · draft for review (@Jelmer) · sprint folder `docs/devlog/app-architecture/`

<!-- Kept up to date as phases land: a phase that builds something differently says so in an "As built (phase n)" paragraph
     where it applies, and in its own phase file. -->

## Summary

On 29 Nov 2026 the maintainer supplied a review of how well the code scales: a general list of Rust shortcuts ("vibecode" patterns)
and their fixes, then a review of `gui/src/main.rs` that calls `App` a God Object with I/O and polling on the render thread. This
spec checks each claim against the code (v0.8.0, 339a613) and against measurements, and turns what holds into phases.

Half of the review is advice for an async web service and does not apply to a desktop egui app: there is no async runtime, no lock
contention, no request routing, and an immediate-mode UI is built on one thread by design. Part of the rest is already done: the
workers already return results over `mpsc` channels that the frame reads with `try_recv`. The settings writes it singles out take
0.02 to 0.36 ms. **Measuring found larger problems the review missed**:

| | Found | Measured |
|---|---|---|
| A | The 2D view rebuilds and re-tessellates every toolpath move on every frame | 136 ms a frame (7 fps) with 5,000 shapes; 34 ms with 2,000 |
| B | The project file is written in place (`std::fs::write`): a full disk or a crash during Save leaves it truncated | The project, G-code exports, the setup sheet, settings, tool libraries, machines and `putia-gcode`'s output; only workspaces, recovery and the updater use a temporary file |
| C | Every 3 s the UI thread runs four to seven `gsettings`/`gdbus` processes to follow the desktop theme | 2 ms each (19 ms worst) here; `gdbus` waits on the session bus |
| D | Save and Export block the window until the toolpath is generated. Save waits only to embed the G-code in the project file, and nothing reads it back | 276 ms for the oval sign; as long as the generation for big jobs (7.5 s measured for one) |
| E | A finished toolpath is copied on the UI thread to start the checks | 617 ms for 3.5 million moves |
| F | Every undo step copies the 3D relief | 96 MB held by 60 steps at the import's limit |

The review's structural point stands, for different reasons than it gives. `App` has 200 public fields and 115 functions take
`&mut App`. The cost is not lost parallelism. It is coupling: any window can change anything, a test must build the whole app, and
every phase session edits `main.rs` and `app/mod.rs`, so they conflict.

After this sprint:

- no file the app writes can be left half-written, and a crash leaves a report;
- the UI thread waits for no process, network or generation, and background work runs through one `Job` type that wakes the window;
- big data (the relief, the toolpath) is shared, not copied;
- the 2D view draws 5,000 shapes with their toolpath at 30 frames a second or better;
- `App` is a handful of parts with one job each, and windows take the parts they use.

**What "scalable" means here.** Bigger jobs (more shapes, larger reliefs, longer programs) without the window stalling or memory
growing. More features without each one touching `App`. Phase sessions that can run side by side without conflicting. It does not
mean more concurrent users, servers or horizontal scaling.

**First target:** phase 1, safe writes (B). It is the smallest phase and the only one that protects work the user cannot get back.

## The review, claim by claim

Evidence is from v0.8.0 (339a613); counts leave out `#[cfg(test)]` modules and the test-only files (`fuzz.rs`, `audit.rs`,
`walkthrough.rs`, `perf.rs`, `tips.rs`, `disabled_lint.rs`). Measurements are in "Background".

**The general table**

| Claim | What the code does | Verdict | Where |
|---|---|---|---|
| `.unwrap()`/`.expect()` → `Result` and `?` | About 72 `unwrap` and 4 `expect` in the core, 41 and 2 in the GUI; about a dozen are `partial_cmp(…).unwrap()`, which panics on NaN. A panic in the generator thread is already caught and shown ("internal error"). A panic on the UI thread closes the window without a report; the 30 s autosave limits the loss | **Partly.** Not every `unwrap` should become a `Result`: one after a check is right as `expect("why it cannot fail")` | Phase 6 (lint, `total_cmp`); phase 1 (panic hook) |
| `Arc<Mutex<State>>` everywhere → channels | `Mutex` in five places: the post package cache, the i18n cache, the colour picker's custom colours, the 3D view's GL resources (egui's paint callback must be `Send + Sync`), recovery's counter. App state is never behind a lock | **Does not apply** | — |
| Blocking `std::fs` in `async fn` → `tokio::fs` | The app has no `async fn` and no runtime of its own. `cargo tree` shows async crates only under `rfd`, the file-dialog library: its desktop-portal code (`ashpd`, `zbus`, `async-io`) blocks on them inside, and the app already runs its dialogs on a worker thread. `tokio` is in `Cargo.lock` but not built on Linux | **Does not apply.** The real form, blocking work on the UI thread, is C and D | Phases 2a, 2b |
| Monolithic god functions → traits | The generator's 570-line `generate_with` and 125-line `cut()` | **Applies, already planned**: the toolpath-pipeline sprint (`Strategy`, dressups). In the GUI the god is a struct, not a function | [toolpath-pipeline](../toolpath-pipeline/spec.md); phase 5 here |
| `.clone()` everywhere → borrows, `Arc` | 280 `.clone()` calls in the core and 411 in the GUI, mostly ids and names. The ones that cost: E, F; a 5,000-shape project clone is 7 ms. `Backdrop.img` is already an `Arc<str>` | **Partly**: three targeted `Arc`s, no sweep | Phase 3a |

**Tooling and modularisation**

| Claim | What the code does | Verdict | Where |
|---|---|---|---|
| rust-analyzer, `cargo clippy`, `cargo tree` | Clippy with `-D warnings` is a CI gate | **Already done** | — |
| Isolate the entry point | `main.rs`'s start closure holds 27 environment lookups for screenshot scenes, `App::new` 68 more (125 in the GUI); `App::new` also reads machines, tool libraries, workspaces and settings from disk | **Applies** | Phase 4 |
| Data access behind a trait | Each store writes its own way: plain `fs::write` (project, settings, tool libraries, machines) or temp-and-rename (workspaces, recovery). Tests already get a temporary config folder per process (`toolmgr::config_dir`) | **Partly**: one atomic write function; no trait, because nothing needs a mock | Phase 1 |
| Separate routing from logic | `ARCHITECTURE.md`'s rule: the core decides, the GUI draws. Exceptions found: `add_setting_warnings` finds the operation by parsing the generator's note text (`"⚠ Op 3: …"`); `poll_checks` works out which clamps are hit | **Applies, small** | Clamp hits: phase 5b. Structured notes: handed to the pipeline sprint |

**The review of `gui/src/main.rs`**

| Claim | What the code does | Verdict | Where |
|---|---|---|---|
| 1. `&mut self` locks the whole state, so the UI cannot be split across threads | egui builds the interface on one thread by design; drawing 5,000 shapes takes 0.9 ms. Heavy work already runs on worker threads (ten `thread::spawn` sites). The coupling is real: 200 public fields, 115 functions take `&mut App` | **Wrong reason, right target**: split `App` for coupling, testability and fewer merge conflicts, not threads | Phase 5 |
| 2. Synchronous I/O on the render thread (`save_machines`, `save_tool_libs`) | 0.02 ms (machines: unchanged files are skipped), 0.36 ms (tool libraries), 0.18 ms (settings), run once after a change, not every frame | **Overstated.** Phase 1 makes the writes atomic (with `fsync`) and measures them on real disks. They stay on the UI thread, where they land in order, unless that measurement shows a pause. The real waits are C and D | Phases 1, 2b |
| 3. Frame-rate-coupled polling | Results already come back over `mpsc` channels read with `try_recv`, which is the proposed fix. What remains: 16 timed repaint requests (30 to 650 ms), some for animation, some only to notice a finished worker; `trace.rs` already wakes the window from its worker | **Mostly done** | Phase 2a finishes it |
| 4. Linter suppressions | Crate-wide `allow`s in both crates. With `too_many_arguments` and `type_complexity` removed, clippy reports 10 and 9 warnings. The other six `allow`s are style choices explained at the top of `main.rs` | **Applies, small** | Phase 6 |
| Fix 1: pass data payloads, `offset::dialog(ctx, &mut self.toolpaths, &self.settings)` | A window does not only read fields: it calls `App`'s edit methods (`preview`, `run_tool`, `touch`, the history). The Offset window uses 11 `App` members, 3 of them methods. Loose fields cannot carry those; parts with methods can | **Applies, in another shape** | Phase 5 |
| Fix 2: message passing for I/O | The settings writes are small, rare and must land in order, which a synchronous call gives without a queue. The big writes are the G-code exports | **Partly**: exports run as jobs; settings stay synchronous unless phase 1's measurement says otherwise | Phases 1, 2b |
| Fix 3: event-driven updates through `Receiver` | Already the pattern | **Already done**; phase 2a makes it uniform | Phase 2a |

## Background: measured at v0.8.0

A temporary test in the GUI crate (removed; phase 0 makes it permanent), with the `fast` profile (release without LTO), 4 cores, this
container. A frame is the CPU side the program runs each frame: `App::ui_frame` and egui's tessellation, the same harness as
`gui/src/perf.rs`. The GPU is not measured.

**The 2D frame.** An outside profile on a grid of 8 mm squares, stock 1200 × 800 mm, window 1500 × 900:

| Shapes | Generation | Frame at rest (median / max) | Frame while the toolpath updates (median / max) | Project clone |
|---|---|---|---|---|
| 500 | 88 ms | 13.5 / 17.7 ms | 15.0 / 40.0 ms | 0.08 ms |
| 2,000 | 466 ms | 34.3 / 37.7 ms | 39.8 / 86.1 ms | 0.26 ms |
| 5,000 | 1,791 ms | 136.5 / 167.3 ms | 171.4 / 317.3 ms | 7.2 ms |

Where the 5,000-shape frame goes (median of 15; build + tessellate):

| Shown | Build | Tessellate |
|---|---|---|
| everything | 85.1 ms | 74.3 ms |
| without the toolpath lines | 30.7 | 2.5 |
| without the left panel | 54.5 | 60.6 |
| without the right panel | 82.4 | 66.6 |
| the shapes alone (no panels, no toolpath) | 0.9 | 1.8 |
| the shapes alone, all selected | 21.0 | 2.0 |
| the 3D preview tab | 58.3 | 27.6 |

The toolpath lines cost about 125 ms of the 160: `canvas/mod.rs` calls `painter.line_segment` once per move (lines 1006–1028),
without culling or caching, and egui tessellates each one every frame. The 3D view already joins runs of moves into one
`Shape::line` (`view3d.rs`, line 562). The left panel costs about 30 ms: the object list is virtualised (`show_rows`), but
`objects::rows` and the search filter are worked out again every frame (`objlist.rs`, lines 26 and 33). The stale-operation check
that runs while the toolpath updates costs 0.01 ms, so it is not a problem.

**Other measurements**

| What | Measured | Note |
|---|---|---|
| Save (`write_project`) right after an edit | oval sign 276 ms, relief from shapes 174 ms | `finish_generation` waits on the UI thread; for a 7.5 s generation, Save waits 7.5 s |
| Toolpath handed to the checks thread | 617 ms | Pocket of 200 circles, 1 mm cutter: 3,501,268 moves, 3,508,486 lines, generated in 7.5 s. `apply_generated` clones the `Output` on the UI thread |
| A relief at the import limit (600,000 cells, 1.6 MB of text) | clone 0.21 ms; 60 undo steps hold 96 MB of the same text | Memory, not time |
| Settings writes | tool libraries 0.36 ms, machines 0.02 ms, settings 0.18 ms | Local disk |
| Theme check, each process | `gsettings` 2 ms median, 19 ms worst; `gdbus` 7.6 ms (no session bus here) | Four processes every 3 s; seven when the desktop's colour scheme says "default" |
| STL import, 25 MB, 500,000 triangles | read and parse 40 ms, preview 63 ms, import 64 ms | Not a problem; stays on the UI thread |
| Clippy without the two `allow`s | `too_many_arguments` 10, `type_complexity` 9 | Some may count one function twice (binary and test build) |

**Where the code blocks the goals**

| Where | What it does | Why it blocks |
|---|---|---|
| `gui/src/app/mod.rs` (`App`, 200 fields) | All state in one struct: document, toolpath, settings, the open/closed flag and values of every window | Every window and test depends on all of it; every phase edits the file |
| 115 functions taking `&mut App` | 45 window functions called in a fixed list in `ui_frame`, panels, canvas helpers | Nothing says what a window may change |
| `files.rs` (`write_project`, split files, setup sheet), `toolpath.rs` `write_program`, `prefs::save`, `toolmgr::save_tool_libs`, `machines.rs` (`write_if_changed`, the post export), `putia-gcode` | `std::fs::write`, which truncates the file first | A failed write loses the old file |
| `files.rs` lines 102, 384, 395, 410, 446 | `finish_generation()`: a blocking `recv` on the UI thread. Save waits only to embed the G-code (`p.data.gcode`, line 451), which neither the app, `putia-gcode` nor any test reads back (`tests/tx35.rs` clears it) | The window freezes for as long as the generation takes |
| `main.rs` (theme check every 3 s) | `theme::detect_mode` runs `gsettings` and `gdbus` and waits | The UI thread waits on processes and D-Bus |
| `generate.rs` `apply_generated` | `self.output.clone()` for the checks thread | A copy of millions of moves on the UI thread |
| `canvas/mod.rs` lines 992–1040 | One `line_segment` per move, every frame | Frame time grows with the toolpath |
| `objlist.rs` line 26 | `objects::rows(d)` every frame | Frame time grows with the shapes |
| `model.rs` `Relief.hm: String` | The height map's text in every copy of the project | Undo and generation copies |
| ten `thread::spawn` sites, 16 timed repaints | Each worker made by hand; some polled on a timer | No shared way to wake the window or notice a worker that died |
| `main.rs` and `App::new` | Screenshot scenes set from 95 environment lookups | Start-up and state building mixed with test hooks |

## Goals and non-goals

**Goals**

1. **Nothing half-written.** Every file the app and `putia-gcode` write goes through `persist::write_atomic`: the reader sees the old
   file or the new one, never part of one. A failed write leaves the old file as it was.
2. **A crash leaves a report.** A panic writes a report (version, thread, message, place, backtrace) to the config folder; after a panic
   on the UI thread, the next start says so beside the recovery offer.
3. **The UI thread never waits on a process, the network or a generation.** The theme check runs as a job on the idle tick. Save
   does not wait for the toolpath (once the embedded G-code goes, phase 2b); Export waits for it without blocking frames.
4. **One way to run background work.** `Job<T>` spawns, returns the result and wakes the window, nothing more. `thread::spawn`
   appears only in `jobs.rs`. No timed repaint exists only to notice a finished worker; the idle tick stays, as the clock of one
   housekeeping step.
5. **Big data is shared.** `Relief.hm` is an `Arc<str>`, the toolpath outputs are `Arc<Output>`, and the generation input is shared
   with the worker. The file format does not change.
6. **The 2D view scales.** In the `perf.rs` harness (release, CPU side), 5,000 shapes with their toolpath take at most 33 ms a frame
   (median) at rest and 40 ms while updating or with everything selected; 2,000 shapes take at most 20 ms. The targets are confirmed
   in phase 0.
7. **`App` is a few parts.** `App` holds about 12 fields, each a struct with one job. A window function takes the parts it uses;
   `&mut App` stays only on an allowlist with a reason for each entry (115 functions today; the end target is set after phase 5a).
8. **Start-up without test hooks.** `App::new` reads no environment variable. The screenshot scenes live in `gui/src/scenes.rs`.
9. **Lint debt paid.** `clippy::unwrap_used` is denied outside tests; NaN-prone sorts use `total_cmp`; the crate-wide
   `too_many_arguments` and `type_complexity` `allow`s are gone.
10. **No behaviour change.** `git diff --stat main -- tests/golden tests/data` is empty after every phase. The screenshot sweep is
    identical except where a phase says why. The fuzz, audit, walkthrough and layout tests pass. The one intended change, to
    confirm: project files no longer embed the G-code (phase 2b).

**Non-goals**

- An async runtime (tokio). There is no async I/O to do; threads and channels already do the work.
- Building the interface on several threads. egui is immediate mode on one thread, and the interface builds in milliseconds once A
  is fixed.
- A message or command enum for every edit (Elm, MVU, ECS). Undo works on snapshots and edits go through methods. Rewriting about
  26,000 lines of window code would have no measured gain.
- A `Dialog` trait or window registry. Its method would still need the state it changes, so it adds indirection without decoupling.
- A storage trait to mock the file system. Tests already run on a temporary config folder.
- New crates. The two-crate rule stays, as the pipeline sprint also decided.
- Moving import (SVG, DXF, STL, pictures) off the UI thread. Measured at under 0.2 s for a 25 MB STL.
- Changing what the app does, the file formats or the G-code, except dropping the embedded G-code (to confirm, phase 2b).

## Architecture

```
                     UI thread: one egui frame                                       other threads
  ┌──────────────────────────────────────────────────────────────────┐
  │ App                                                              │      Job<T>  (jobs.rs)
  │   doc:    Document     project, path, history, selection,        │◄──── generation · checks · split export · export writes
  │                        edit_ver, saved copy                      │      trace · text · file dialogs · update check
  │   gen:    Toolpaths    Arc<Output>, pieces, versions, checks     │      recovery · theme check
  │   lib:    Libraries    tool libraries, machines, stores          │        each: result on a channel, then
  │   canvas: CanvasState  view, drag, mode, drawing options,        │        ctx.request_repaint()
  │                        ghost, derived caches                     │
  │   tools:  ToolWindows  Offset, Combine, Array, Nest, …           │
  │   v3:     view3d::State                                          │
  │   chrome: Chrome       settings, theme, desktop, banner,         │
  │                        panels, which windows are open            │
  │   jobs, updater, recovery, setup, tour                           │
  │   housekeeping(), on the idle tick (3 s; 30 s unfocused):        │
  │     autosave · workspace write · start a theme check job         │
  └──────────────────────────────────────────────────────────────────┘
```

Rules that keep it that way:

- **Only the UI thread changes `App`.** Workers get owned or `Arc`-shared inputs and send results back.
- **The UI thread waits for no process, generation or big write.** Processes (the theme check), generations and G-code exports run as
  jobs. Small files (settings, tool libraries, machines, workspaces, the project) are written on the UI thread through `persist`, in
  order; phase 1 measures them. Reading files on an explicit user action (Open, Import) stays on the UI thread (measured as fast
  enough).
- **One clock for timed work.** The idle tick drives the `housekeeping` step: autosave, the delayed workspace write, the theme check.
  A new timed task joins it instead of asking for its own wake-up.
- **Derived data is keyed by a version.** `doc.edit_ver` moves on every change to the project, `gen.out_ver` on every new toolpath.
  A cache keyed by them is never stale.
- **Windows take parts.** A window function's parameters say what it may change. `&mut App` needs an allowlist entry (a lint test,
  in the style of `disabled_lint.rs`).
- **The core still decides.** Nothing that decides moves into the GUI. What phase 5 finds deciding in the GUI moves to the core with
  a test.

## Safe writes and a crash report (phase 1)

**`src/persist.rs`** (core, so the CLI shares it):

```rust
/// Writes `bytes` to `path` so that a reader sees the old file or the new one, never part of one: a temporary file in the same folder
/// (`.<name>.tmp-<pid>-<n>`), written, flushed and synced, then renamed over `path`; on Unix the folder is synced too. On failure the
/// temporary file is removed and `path` is untouched.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()>;
/// Like `write_atomic`, but does nothing when the file already holds `bytes`. True when it wrote.
pub fn write_if_changed(path: &Path, bytes: &[u8]) -> io::Result<bool>;
/// The same for a writer that streams (a zip, a download): `f` writes into the temporary file, which then replaces `path`.
pub fn write_atomic_with(path: &Path, f: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()>;
```

- The temporary file is in the target's folder, so the rename never crosses file systems.
- A symlinked target is resolved first, so the link stays a link. On Unix the new file gets the old file's permissions.
- Windows: `std::fs::rename` replaces an existing file, but fails while another program holds it open without delete sharing (an
  editor, a virus scanner). It is retried three times, 50 ms apart; then the error is returned and the old file stays. The message
  says the file is in use by another program.

**What moves onto it:** the project save (`files.rs` `write_project`), the G-code export (`toolpath.rs` `write_program`), split files
and setup sheet (`files.rs`), tool libraries (`toolmgr.rs`), machines (`machines.rs` `write_if_changed`, `Store::save`, the post
export), settings (`prefs::save`, `prefs::modify`), workspaces (`workspace.rs`, which already renames), recovery (`recovery.rs`, which
already syncs), the updater's download (`update.rs`, already a temporary file), the `.putiamachine` and library exports, and
`putia-gcode`'s output. A lint test, `tests/persist_lint.rs`, reads `src/` and `gui/src/` outside `#[cfg(test)]` code and `persist.rs`,
and fails on `fs::write(`, `File::create(` or a writing `OpenOptions`, naming the file and line. Its allowlist, each with a reason:
the recovery lock file (a lock, not data) and `putia-i18n` (a developer tool that writes the repository's `locales/`).

**Where the writes run: on the UI thread, as today.** The small files (settings, tool libraries, machines, workspaces, and the project
once it no longer embeds its G-code, phase 2b) are written synchronously through `persist`.

- They are small: a project with a relief and a backdrop is a few MB; the rest are KB.
- They are rare: written after a change, never every frame.
- They must land in order, and a synchronous call guarantees that without a queue.
- Measured today: 0.02 to 0.36 ms each. The `fsync` that atomicity adds costs more. Phase 1 measures every writer with `fsync` on real
  disks (the maintainer's computer, and a Windows computer with its virus scanner on) and logs the numbers.
- A writer that takes more than a frame (16 ms) at the 95th percentile moves to a job, one job per file at a time, so writes to one
  file stay in order. Otherwise nothing more is built.
- The tool libraries switch to `write_if_changed`, as the machines already use: today `sync_tools` marks the libraries changed on
  every project load, so an unchanged library is rewritten.

The big writes (G-code exports, which can be 100 MB) run as jobs in phase 2b.

*Not chosen: a writer thread* (the first draft of this spec). It needed a queue keeping per-file order, errors routed back to the
window that caused them, a flush at quit, and `machines::Store::save` split into a plan and its application, because `save` also
decides folder names that the window reads back. That is a lot to build against a pause nobody has measured; the measurement comes
first.

**Panic hook** (`main.rs`): `std::panic::set_hook` writes `crash-<yyyymmdd-hhmmss>.txt` to the config folder (version, OS, thread
name, message, place, `Backtrace::force_capture()`), then calls the previous hook. After a panic on the main thread, the next start
shows a banner beside the recovery offer: "PutiaCNC closed unexpectedly last time. The report is in the settings folder." with an
*Open folder* button. A worker panic is only recorded, because the window already says the toolpath could not be generated. Test: a
panic on a named thread with a temporary config folder writes one report naming the thread.

## Jobs, the shared toolpath, the idle tick and the theme (phase 2a)

**`gui/src/jobs.rs`**

```rust
pub struct Job<T> { rx: Receiver<T> }
pub enum Poll<T> { Ready(T), Running, Lost }
impl<T: Send + 'static> Job<T> {
    /// Runs `f` on a named worker thread; when it returns, the window is woken (`ctx.request_repaint()`), so nothing polls on a timer.
    pub fn spawn(ctx: &egui::Context, name: &str, f: impl FnOnce() -> T + Send + 'static) -> Self;
    /// The result once: Ready, Running, or Lost (the worker panicked; the panic hook has the report).
    pub fn poll(&mut self) -> Poll<T>;
    /// Blocks until the result arrives: tests and `finish_generation` only, never window code.
    pub fn wait(self) -> Option<T>;
}
```

- `Job` holds only the channel and the wake-up. A job that needs a version puts it in its result, as the checks already do. Dropping a
  `Job` drops its result. Cancelling belongs to the pipeline sprint's phase 4: its `Cancel` flag is captured by the generation job's
  closure, so `Job` needs no flag of its own. (The first draft gave `Job` a version and a `Cancel`; only the generation would have
  used them.)
- `App` keeps an `egui::Context`, so jobs started outside a frame (at start-up, from tests) can wake the window. `App::new` makes a
  `Context::default()`, and `main` replaces it with the window's (`cc.egui_ctx`). The 91 calls of `App::new` (mostly tests) stay
  as they are.
- Moved onto `Job`: generation, checks, split export, trace, text outlines, file dialogs, the update check and download, the recovery
  scan and write. `gen_rx`, `checks_rx` and `split_job` become `Job<…>`, which also removes three of the nine `type_complexity`
  warnings. A lint test finds `thread::spawn` only in `jobs.rs`.
- Timed repaints remain for what moves on screen (playback, a spinner, a fading note) and for the idle tick. Each has a comment saying
  which.

**The toolpath is shared.** `App.output: Option<Arc<Output>>` and `PiecePart.output: Arc<Output>`. The app only reads an `Output`:
the summary header and the split files' comments are added in the core (`pieces.rs`, `split.rs`) before it arrives (checked at
339a613). So this is a change of type, not of behaviour. The checks job gets the `Arc` instead of a copy: under 1 ms for 3.5 million
moves, where the copy took 617 ms. Phase 2b's export snapshot needs it too, which is why it is here and not in 3a.

**The idle tick stays, as the clock of one housekeeping step.** Even when nothing happens, the frame asks to be woken every 3 s, or
30 s while the window is not focused. That wake-up has more clients than the theme check:

| Client | Where | What it needs the tick for |
|---|---|---|
| Recovery autosave | `recovery.rs` `tick` | Due every 30 s by default (10 to 600) while the project has unsaved changes; an idle window must still save |
| Delayed workspace write | `wsui.rs` `remember_workspace` | Written 2 s after the last change to the view |
| Age of the recovery copy | status bar ("Recovery copy 12s ago") | Counts up while idle |
| Theme check | `main.rs`, every 3 s | Follows the desktop |

- The wake-up and the code that runs on it become one named step, `housekeeping(ctx)`, which lists its clients. A new timed task goes
  there instead of asking for a wake-up of its own.
- The first draft removed the tick and had to give autosave and the workspace write their own wake-ups. That is easy to forget for the
  next timed task, and an idle window that never autosaves fails silently.
- Cost: one frame per 3 s. That is 0.5 % of a core at the 15 ms a frame that phase 3b aims for, and 4.5 % at today's 136 ms with 5,000
  shapes. While unfocused, the autosave can come up to 30 s late, as today.

**The theme follows the desktop, as today, but off the UI thread** (decided by the maintainer, 30 Nov 2026). `theme.rs` splits in two:

```rust
/// What the desktop asks for: dark or light, the accent colour, the font size. Starts the gsettings/gdbus processes.
pub fn read_desktop() -> Desktop;
/// The theme for the Preferences choice ("system", "light", "dark") on that desktop. Starts no process.
pub fn for_mode(mode: &str, desktop: &Desktop) -> Theme;
```

- At start, `read_desktop` runs once before the window opens, so the first frame has the right colours. Today start-up reads the
  desktop twice (`App::new`'s `detect()` and `apply_prefs`'s `detect_mode`).
- On the tick, when 3 s have passed and no check is running, `housekeeping` starts a job that runs `read_desktop`. When it returns a
  `Desktop` that differs from the one kept, the frame applies `for_mode`. A check that hangs (a `gdbus` call can wait for D-Bus's
  25 s timeout) holds back the next check, not the window.
- A change of the Preferences choice applies `for_mode` to the kept `Desktop` at once, with no process. Today each change starts them.
- Tests: `for_mode` for each choice on a dark and a light desktop. A desktop that changes (through the `#[cfg(test)]` stub that
  `theme.rs` already has for `run`) reaches the frame through the job. When focused and idle, the frame's requested repaint delay
  (`FullOutput.viewport_output[ROOT].repaint_delay`) is at most 3 s.
- Not chosen:
  - Reading only at start: the maintainer chose it first, then kept live following once the tick stayed for its other clients.
  - A long-lived watcher thread: the tick and a job do the same with less code.
  - Listening for the desktop portal's `SettingChanged` signal: it needs an async D-Bus client in the app, and it misses desktops
    without the portal, such as Cinnamon, whose theme name `theme.rs` reads with `gsettings`.

## Save and Export without waiting (phase 2b)

**Save.** Save waits for the toolpath for one reason. `write_project` puts the G-code into the project file (`p.data.gcode =
o.gcode()`, `files.rs` line 451), so that the file never carries the G-code of an older drawing. Nothing reads that copy:

- `load_project` ignores it;
- `putia-gcode` generates its own;
- recovery clears it before saving a snapshot;
- `tests/tx35.rs` clears it before comparing;
- no document describes it.

**Proposed, to confirm: Save stops writing it.** The `gcode` field goes from `ProjectData`. Old files that have it still open, because
keys this version does not know are ignored (`ARCHITECTURE.md`, "Data"). Then:

- Save never waits, and needs no new state.
- Save stays synchronous: serialising a project without its G-code takes milliseconds.
- The files of big jobs shrink by the size of their program (about 100 MB for the 3.5-million-line pocket).
- The risk is a program outside this repository that reads the copy. None is known; a CHANGELOG line says the field is gone.

*If the copy must stay*, the fallback: Save becomes a pending action that runs when the toolpath matches the project, while the status
bar says "Saving… (waiting for the toolpath)". Serialising and writing run as a job. `modified` is cleared only if the saved `edit_ver`
is still current, so an edit made while waiting keeps the title's `*`. *Save then quit* quits after the job reports success.

**Export.** Export needs the toolpath and, for the warning question, its checks. Today `export_gcode_dialog` and the file dialog's
callback both call `finish_generation`, which blocks. Instead:

- *Export G-code…* (menu, Ctrl+E, the G-code tab's button) opens the export window at once. While the toolpath or its checks are being
  updated, its *Export…* button is greyed out with that reason (the `why` rule, checked by `disabled_lint.rs`) and a spinner. The
  warning question comes up when the checks are in.
- Pressing *Export…* takes a snapshot: the `Arc<Output>`s on screen and, for split files, the project they were made from
  (`out_from`). The file dialog follows, and the files are written from the snapshot as a job.
- So the export writes the toolpath that was on screen, and checked, when the button was pressed. Today an edit made while the file
  dialog is open is generated and written without its warnings being shown.
- *Setup sheet…* is greyed out, with the reason, while the toolpath updates, and takes the same snapshot when chosen. The page is small
  and is written on the UI thread.
- `finish_generation` and `regenerate` stay, for tests.

## Shared project data (phase 3a)

- `Relief.hm: Arc<str>`. serde's `rc` feature is already on (`Cargo.toml`) and `Backdrop.img` already works this way, so a project
  saves byte for byte as before (test: the samples' JSON before and after are equal). Undo steps and generation inputs share one copy:
  60 undo steps hold one relief instead of 96 MB of copies.
- `gen_from` and `out_from` become `Option<Arc<ProjectData>>`, shared with the generation job: one copy of the project per generation
  instead of two (7 ms each at 5,000 shapes).
- `Arc<Output>` is in phase 2a.

## Drawing at scale (phase 3b)

- **`edit_ver: u64`** on `App` (moved into `Document` in phase 5a). `touch()`, undo, redo, open, new and the samples increment it. In
  test builds, the fuzz test checks after every action that the project did not change without `edit_ver` moving, and names the
  action that skipped `touch()`.
- **Cached derived data.** A small `Memo<K, T>` (recompute when the key changes). The object list's rows and its search result are
  keyed by `(edit_ver, query)`, and selection handles and bounds by `(edit_ver, selection)`. Phase 0's finer split of the left panel
  decides what else to cache.
- **The 2D toolpath layer.** Each step is measured, and the work stops as soon as goal 6's targets hold:
  1. Runs of consecutive moves with the same style become one `Shape::line`, as in the 3D view, and runs outside the visible rectangle
     are left out.
  2. Points closer than half a pixel at the current zoom are merged. The line looks the same, and the work per frame is bounded by what
     the screen can show, not by the number of moves.
  3. Only if 1 and 2 miss the targets: the layer is tessellated once into an `egui::Mesh` (epaint's `Tessellator`, with egui's
     options).
     - The cache key is `(out_ver, stale operations, solo operation, hovered operation, opacity, rapids shown, pens, zoom)`.
     - A pan translates the mesh; a zoom rebuilds it once the wheel has been still for 100 ms.
     - In egui 0.27, `Shape::Mesh` owns its mesh, so the cached mesh is copied into every frame; step 2 keeps that copy small.
     - The cached build can also drop a pass whose XY path repeats the previous pass of the same operation (depth passes, which the 2D
       view draws on top of each other).
  4. Only if 3 misses: a GL line buffer drawn in a paint callback, as the 3D view's wood is. It is the last resort because the headless
     `perf.rs` harness cannot measure it.

  The phase log records which steps were needed, with numbers. Upgrading egui (where a mesh shape can be shared instead of copied) is
  a separate decision, not part of this sprint.
- **Gate:** new `perf.rs` cases (5,000 and 2,000 shapes at rest, updating and all selected), checked in release builds like the
  existing limits. 2D screenshots at rest are identical to before (`shot.sh` on the oval sign, the box and a 2,000-shape project).

## Scenes out of start-up (phase 4)

- Every `PUTIACNC_*` hook in `main.rs`'s start closure and in `gui/src/app/` (`App::new`; `session.rs`: language, units, fractions,
  speed unit, tab) moves to `gui/src/scenes.rs`. `Scenes` is read once from the environment (`Scenes::from_env`), one field per
  variable, each with its doc comment. The few hooks in window modules (`machmgr.rs`, `about.rs`) may follow; they are not part of the
  gate.
- `App::with(arg, &Scenes)` builds the state and applies each scene where it applies today. Some apply before the start-up file opens
  (the view, hidden panels) and most after (selection, open windows), and the order changes the screenshots.
- `App::new(arg)` stays, as `App::with(arg, &Scenes::default())`, so its 91 calls (mostly tests) do not change. `main` calls
  `App::with(arg, &Scenes::from_env())`. (The first draft changed `App::new`'s signature, which would have touched all 91.)
- The hooks inside running code (`PUTIACNC_STALE_DEMO` in `generate.rs`, `PUTIACNC_CHECK_SHOW` in `poll_checks`,
  `PUTIACNC_DEBUG_CHECKS`) read `app.scenes` instead of the environment.
- A test checks that every variable `docs/testing.md` lists is a field of `Scenes`, and the reverse. Another fails on `env::var` under
  `gui/src/app/`.
- **Gate:** the screenshot sweep (`scripts/shot-sweep.py`) is identical to before.

## The parts of `App` (phases 5a to 5e)

One part per sub-phase. Each sub-phase moves the fields (renames by a script, kept in the phase log so a branch in flight can run it
again), moves the methods that use only those fields onto the part, then changes the window functions that now need only parts. No
behaviour change; the `&mut App` allowlist shrinks each time.

**5a is a pilot.** `Document` has the clearest edges and the most callers. Its log reports how many window functions still take
`&mut App`, which borrow conflicts the move hit, and how they were solved. From that the maintainer decides whether 5b to 5e go ahead
as planned, change or stop, and sets the allowlist's end target. The operations panel (`panels/project.rs`, 1,547 lines) touches
nearly every part and may stay on the list.

| Sub-phase | Part | Fields (today's names) | Methods it takes | Windows that stop taking `&mut App` (examples) |
|---|---|---|---|---|
| 5a | `doc: Document` | `path, project, hist, modified, saved_data, sel, op_sel, edit_ver` | `touch` (its banner work returns to the caller), `record*`, undo and redo, `run_tool` (returns its message), `sel_locked`, `changes_selection`, the edits of `edit.rs` | `histui`, `compareui`, `delask` |
| 5b | `gen: Toolpaths` | `output, pieces, out_ver, summary, gen_error, gen_pending, gen_job, gen_started, gen_from, out_from, gen_ms, checks, checks_ver, check_parts, clamp_hits, checks_job, split_job, empty_ops, export_ack` | `generate.rs`; the clamp hits move to the core (`checks::clamp_hits(&[Finding])`, with a test) | `timeui`, `checkui` (mostly) |
| 5c | `lib: Libraries` | `tool_libs, libs_dirty, machines, mach_store, machines_dirty, kept_post` | `save_tool_libs`, `save_machines`, `sync_tools`, `sync_machine` | parts of `toolmgr`, `racktab` |
| 5d | `tools: ToolWindows` | the loose ones grouped into structs like `ArrayTool`: `OffsetTool {open, mm, inward, keep}`, `CombineTool {open, op, keep, swap}`, `AlignTool {open, btn}`; the existing `clean, text, trace, pic, model3d, picrelief, array, nest, corners, fingers, surface, reliefgen, boxgen`; `tool_note, tool_wins_seen` | `one_tool_window`, `open_tool_window`; `preview` takes `(&mut Document, &mut Ghost)` | `offset`, `combine`, `cleanup`, `array`, `corners`, `fingers`, `surface`, `boxgen`, `nest` |
| 5e | `canvas: CanvasState` and `chrome: Chrome` | Canvas: the view (`scale, offset, fit_*`, the palette and canvas edges), `drag`, `node_*`, `mode`, `rotate_*`, `poly`, `measure`, snapping, the drawing tools' options (`circle_*`, `rect_radius`, `poly_*`, `point_*`, `grid_*`), `dyn_in`, `pick_cycle`, `ctx_menu`, `zoom_act`, `tab_edit`, `tab_drag`, `ghost`, `preview_on`, the textures. Chrome: `prefs, prefs_saved, theme, theme_mode`, the banner (`error, banner_level, note, notes`), `pending, dlg, after_save, quit_ok, want_quit, last_title`, the panels and `show_*`, `tab, view_tab`, the `*_open` flags, the display units, workspaces | `say`, `sync_prefs`, `remember_workspace` | `about`, `shortcuts`, `prefwin` |

After 5e, `App` holds `doc, gen, lib, canvas, tools, v3, chrome, jobs, updater, recovery, setup, tour` and the
`scenes`. `Document` holds no egui type, so it could later move to the core (an open question).

**The allowlist** (`gui/src/app_lint.rs`, test only): reads every `fn` outside `gui/src/app/` whose parameters include `&mut App` or
`&App`, and compares the list with the test's own list, which gives a reason for each entry. A function not in the list fails, and so
does an entry whose function no longer takes `App` (so the list only shrinks). Some functions coordinate several parts by design and
stay: the menu and header, the command palette, the keyboard handling, the setup assistant and tour. How many others stay is known
only after 5a.

## Verification

| Goal | Proof |
|---|---|
| 1 Nothing half-written | `persist` unit tests: a failed write leaves the old file and no temporary file; symlinks and permissions kept. `tests/persist_lint.rs`. The write times with `fsync` in phase 1's log |
| 2 Crash report | The hook test; a screenshot of the banner (`PUTIACNC_*` scene for a pending report) |
| 3 No waits on the UI thread | Release test: Export pressed during a generation of over 1 s; every frame under 50 ms; the button waits with its reason; the file holds the toolpath that was on screen when it was pressed. Save right after an edit returns without waiting. A changed desktop reaches the frame through the theme job |
| 4 One job type | The lint test finds `thread::spawn` only in `jobs.rs`; each remaining timed repaint has a comment saying what moves, or is the idle tick; the repaint-delay test |
| 5 Shared data | Samples' JSON unchanged; the checks hand-off and undo memory measured in the phase logs |
| 6 2D at scale | New `perf.rs` limits (release); screenshots at rest identical |
| 7 `App` in parts | `app_lint.rs`; field count of `App` in each phase log |
| 8 Start-up | The `env::var` lint under `gui/src/app/`; the `Scenes` ↔ `docs/testing.md` test; the sweep identical |
| 9 Lints | `cargo clippy --workspace --all-targets -- -D warnings` with the new settings |
| 10 No behaviour change | Goldens unchanged; `cargo test --workspace` (fuzz, audit, walkthrough, layout); the sweep compared with phase 0's pictures |

As `CLAUDE.md` asks, each phase also runs the CLI flow (`putia-gcode` on `tests/data/*.project.json` and `examples/projects/`: the exit
code and the `note:` lines), and for every phase that touches the GUI, the app under `scripts/shot.sh`. By hand on a desktop (the
maintainer):

- drag a shape for half a minute (no stutter every 3 s);
- switch the desktop between light and dark (the app follows within 3 s);
- fill a small disk and save (the old project survives);
- export a big job right after an edit (the window answers, the button waits);
- leave a changed project untouched for a minute (a recovery copy appears).

## Roadmap

Each phase merges only when its gate passes, and the phases land in order. Effort: S = about a session, M = two or three, L = more.

| Phase | What | Gate | Effort | Status | PR |
| --- | --- | --- | --- | --- | --- |
| 0 | Baseline: the measurements above as `perf.rs` cases (2D at 500, 2,000 and 5,000 shapes; updating; all selected; the Export wait; the `Output` hand-off; undo memory with a relief) and a finer split of the left panel; the screenshot sweep's pictures kept as the reference; the lint tests with today's counts | only new tests and files; numbers in the log | S | open | |
| 1 | `persist` (atomic writes) for every writer, their times measured with `fsync`; tool libraries through `write_if_changed`; the panic hook and the next-start banner | persist and lint tests; goldens unchanged; screenshot of the banner | S–M | open | |
| 2a | `Job<T>` and every worker on it; `Arc<Output>`; timed polling removed; the idle tick as `housekeeping`; `read_desktop`/`for_mode` and the theme check as a job | the `thread::spawn` lint; the theme and repaint-delay tests; sweep identical | M | open | |
| 2b | Save without waiting (the embedded G-code dropped, to confirm, or the pending-action fallback); Export and Setup sheet from a snapshot, their buttons waiting with a reason | the Export-during-generation test; goldens unchanged | S–M | open | |
| 3a | `Relief.hm: Arc<str>`; shared generation input | file format unchanged; undo memory measured | S | open | |
| 3b | `edit_ver` and its fuzz guard; cached object rows; the 2D toolpath layer, step by step until the targets hold | the goal-6 limits in `perf.rs`; screenshots at rest identical | M | open | |
| 4 | `scenes.rs`; `App::with(arg, &Scenes)`, `App::new` unchanged | sweep identical; the env lint; `Scenes` ↔ `docs/testing.md` | S | open | |
| 5a | `Document`, as a pilot for the split | no behaviour change; the allowlist shrinks; a report for the decision on 5b–5e | M | open | |
| 5b–5e | The other parts, as decided after 5a | no behaviour change; the allowlist shrinks; field count in the log | L (M each) | open | |
| 6 | `unwrap_used` denied outside tests (`clippy.toml`: `allow-unwrap-in-tests`), `total_cmp`, the two crate-wide `allow`s removed | clippy clean; goldens unchanged | S | open | |

**With the toolpath-pipeline sprint.** Both sprints touch `gui/src/app/generate.rs`, and both have phases that edit much of the GUI or
`src/toolpath.rs`. Proposed order:

1. This sprint's phases 0, 1, 2a and 2b. Phase 1 protects data. Phase 2a gives the pipeline's phase 4 a `Job` to run the generation
   in; its `Cancel` is captured by the job's closure.
2. Pipeline phases 0 to 4. Its phases 0 to 3 touch only `src/toolpath*` and can run beside this sprint's 3a and 3b, which touch only
   the GUI and `model.rs`.
3. This sprint's 3a, 3b, 4 and 5a to 5e, before pipeline phases 5 and 6 add operation-card controls, so the split does not land
   between them.
4. Pipeline phases 5 and 6, then this sprint's phase 6 (after the pipeline has moved `src/toolpath.rs`; until then phase 6 leaves
   that file to the pipeline with a module-level `allow`).

## Risks and decisions

| Risk | Impact | Mitigation |
| --- | --- | --- |
| The `App` split reorders effects within a frame (code moved to satisfy the borrow checker) | Subtle behaviour changes | No-change gate: the fuzz test compares random sequences, plus audit, walkthrough, layout and an identical sweep; renames by script; one sub-phase at a time; 5a as a pilot |
| Merge conflicts with branches in flight during 5a–5e | Lost work, painful merges | Short sub-phases, no other GUI phase open meanwhile, the rename script in the log to re-run on a branch |
| `fsync` makes a settings write slow on some disks or under a virus scanner | A short pause after a change | Phase 1 measures every writer; one above a frame at the 95th percentile moves to a job |
| A rename fails on Windows (file held open) | Save fails | Retries; the old file stays; the message says another program holds the file |
| Dropping the embedded G-code breaks a program outside this repository that reads it | That program finds no G-code in the project | Confirmed by the maintainer first; none is known; a CHANGELOG line; Export writes the G-code |
| (Fallback only, if the embedded G-code stays) Save as a pending action clears `modified` too early | A title without `*` over unsaved edits | The `edit_ver` rule and its test |
| A theme check hangs on D-Bus (up to 25 s) | None for the window | It runs as a job; the next check waits for it to return |
| A new timed task asks for its own wake-up instead of joining `housekeeping` | Wake-ups spread out again, and one is forgotten | The rule in "Architecture"; each timed repaint carries a comment, which the review checks |
| An edit skips `touch()`, so `edit_ver` does not move | A stale cached object list | The fuzz guard names the action |
| The cached toolpath mesh (step 3, if needed) is copied every frame in egui 0.27 | Frame time grows with the mesh | The half-pixel merge first; vertex count and copy time in the phase log |
| `total_cmp` orders -0.0 before +0.0, where `partial_cmp` says equal | A stable sort reorders, and G-code changes | The golden gate; a change is investigated, never regenerated without a reason |
| Points of the review not taken come up again | Re-litigation | "The review, claim by claim" is the record |

**Decisions (proposed 29 Nov 2026, revised 30 Nov 2026; to confirm at the start of the sprint unless marked)**

| Question | Decision | Effect on the plan |
| --- | --- | --- |
| An async runtime? | No | Threads, channels and `Job` |
| A command or message enum for every edit? | No: edits stay methods on `Document`, undo stays snapshots | The split instead of a rewrite |
| A `Dialog` trait or registry? | No | Windows take parts as parameters |
| A storage trait for tests? | No: one atomic write function; tests keep the per-process config folder | `persist.rs` |
| New crates? | No | Modules in the GUI crate; `persist` in the core |
| A writer thread for the settings files? | No: the writes stay synchronous and in order. Phase 1 measures them with `fsync`; a writer above a frame at the 95th percentile moves to a job | No queue, no flush at quit, `machines::Store::save` unchanged |
| What does `Job` carry? | A result channel and the wake-up; no version, no cancel flag | Versions live in results; cancelling is the pipeline's, captured in the closure |
| The idle wake-up | Kept, as the clock of `housekeeping`; timed tasks join it | Autosave and the workspace write keep working with no wake-ups of their own |
| Follow the desktop theme while the app runs? | Yes, as today, but the check runs as a job on the idle tick; the desktop is read once before the window opens; the Preferences choice starts no process. **Decided by the maintainer, 30 Nov 2026**, after first choosing to read it only at start | No watcher thread; no process on the UI thread |
| Save while the toolpath is still generating? | Save stops embedding the G-code that nothing reads, so it never waits (**to confirm**); fallback: a pending action | Phase 2b |
| Export while the toolpath is still generating? | The window opens; its button waits with a reason; the export writes the snapshot taken when the button was pressed | Phase 2b |
| The 2D toolpath | Runs and the half-pixel merge first; the cached mesh only if they miss the targets; GL last | Phase 3b |
| `App::new`'s signature | Unchanged (91 calls); scenes come in through `App::with` | Phase 4 |
| Split `App` all the way? | 5a first, as a pilot; 5b–5e decided from its log; the allowlist's end target set then | Phases 5a–5e |
| `unwrap` policy | Denied outside tests; `expect` with a reason is allowed; `total_cmp` for floats | Phase 6 |
| Structured generator notes (`add_setting_warnings` parses text) | Handed to the pipeline sprint's phase 2, which already reorders the notes | Not in this sprint |

## Open questions

- Should `Document` (project, history, selection, edits) move to the core, so that the CLI could run edit scripts and tests could edit
  without the GUI?
- Once reliefs are shared, should the history be bounded by size instead of 60 steps?

## Sources

- The review the maintainer supplied on 29 Nov 2026: a table of Rust shortcuts and their fixes (`unwrap`, `Arc<Mutex>`, blocking I/O in
  async code, god functions, clones), tooling and modularisation advice, and a review of `gui/src/main.rs` (the `&mut self` God Object,
  I/O and polling in `ui_frame`, the clippy `allow`s) with three fixes (data payloads, channels, event-driven updates).
- Code read at v0.8.0 (339a613): `gui/src/main.rs`, `gui/src/app/` (`mod.rs`, `generate.rs`, `files.rs`, `edit.rs`, `session.rs`),
  `gui/src/preview.rs`, `canvas/mod.rs`, `objlist.rs`, `theme.rs`, `recovery.rs`, `toolmgr.rs`, `machmgr.rs`, `prefs.rs`, `model3d.rs`,
  `view3d.rs`, `perf.rs`, `fuzz.rs`; `src/machines.rs` (`Store::save`, `write_if_changed`), `src/history.rs`, `src/model.rs`
  (`Relief`), `src/workspace.rs`.
- [`ARCHITECTURE.md`](../../../ARCHITECTURE.md), [`docs/testing.md`](../../testing.md), the
  [toolpath-pipeline spec](../toolpath-pipeline/spec.md) (cache and cancellation, its phase 4).
- Measurements: a temporary test module in the GUI crate (removed), the `fast` profile, 4 cores, on the container this spec was written
  in; clippy run once with the two `allow`s taken out; the theme processes timed with Python's `subprocess`. Phase 0 turns them into
  permanent `perf.rs` cases.
