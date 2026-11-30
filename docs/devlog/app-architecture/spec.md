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
| D | Save and Export block the window until the toolpath is generated | 276 ms for the oval sign; as long as the generation for big jobs (7.5 s measured for one) |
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
| Blocking `std::fs` in `async fn` → `tokio::fs` | The app has no `async fn` and no runtime of its own. `cargo tree` shows async crates only under `rfd`, the file-dialog library: its desktop-portal code (`ashpd`, `zbus`, `async-io`) blocks on them inside, and the app already runs its dialogs on a worker thread. `tokio` is in `Cargo.lock` but not built on Linux | **Does not apply.** The real form, blocking work on the UI thread, is C and D | Phase 2 |
| Monolithic god functions → traits | The generator's 570-line `generate_with` and 125-line `cut()` | **Applies, already planned**: the toolpath-pipeline sprint (`Strategy`, dressups). In the GUI the god is a struct, not a function | [toolpath-pipeline](../toolpath-pipeline/spec.md); phase 5 here |
| `.clone()` everywhere → borrows, `Arc` | 280 `.clone()` calls in the core and 411 in the GUI, mostly ids and names. The ones that cost: E, F; a 5,000-shape project clone is 7 ms. `Backdrop.img` is already an `Arc<str>` | **Partly**: three targeted `Arc`s, no sweep | Phase 3a |

**Tooling and modularisation**

| Claim | What the code does | Verdict | Where |
|---|---|---|---|
| rust-analyzer, `cargo clippy`, `cargo tree` | Clippy with `-D warnings` is a CI gate | **Already done** | — |
| Isolate the entry point | `main.rs`'s start closure holds 27 environment lookups for screenshot scenes, `App::new` 68 more (125 in the GUI); `App::new` also reads machines, tool libraries, workspaces and settings from disk | **Applies** | Phase 4 |
| Data access behind a trait | Each store writes its own way: plain `fs::write` (project, settings, tool libraries, machines) or temp-and-rename (workspaces, recovery). Tests already get a temporary config folder per process (`toolmgr::config_dir`) | **Partly**: one atomic writer and a writer thread; no trait, because nothing needs a mock | Phase 1 |
| Separate routing from logic | `ARCHITECTURE.md`'s rule: the core decides, the GUI draws. Exceptions found: `add_setting_warnings` finds the operation by parsing the generator's note text (`"⚠ Op 3: …"`); `poll_checks` works out which clamps are hit | **Applies, small** | Clamp hits: phase 5b. Structured notes: handed to the pipeline sprint |

**The review of `gui/src/main.rs`**

| Claim | What the code does | Verdict | Where |
|---|---|---|---|
| 1. `&mut self` locks the whole state, so the UI cannot be split across threads | egui builds the interface on one thread by design; drawing 5,000 shapes takes 0.9 ms. Heavy work already runs on worker threads (ten `thread::spawn` sites). The coupling is real: 200 public fields, 115 functions take `&mut App` | **Wrong reason, right target**: split `App` for coupling, testability and fewer merge conflicts, not threads | Phase 5 |
| 2. Synchronous I/O on the render thread (`save_machines`, `save_tool_libs`) | 0.02 ms (machines: unchanged files are skipped), 0.36 ms (tool libraries), 0.18 ms (settings), run once after a change, not every frame | **Overstated.** Phase 1 adds `fsync`, which is slower (milliseconds on a hard disk, more under a virus scanner), so writes move to a writer thread then. The real waits are C and D | Phases 1, 2 |
| 3. Frame-rate-coupled polling | Results already come back over `mpsc` channels read with `try_recv`, which is the proposed fix. What remains: 16 timed repaint requests (30 to 650 ms), some for animation, some only to notice a finished worker; `trace.rs` already wakes the window from its worker | **Mostly done** | Phase 2 finishes it |
| 4. Linter suppressions | Crate-wide `allow`s in both crates. With `too_many_arguments` and `type_complexity` removed, clippy reports 10 and 9 warnings. The other six `allow`s are style choices explained at the top of `main.rs` | **Applies, small** | Phase 6 |
| Fix 1: pass data payloads, `offset::dialog(ctx, &mut self.toolpaths, &self.settings)` | A window does not only read fields: it calls `App`'s edit methods (`preview`, `run_tool`, `touch`, the history). The Offset window uses 11 `App` members, 3 of them methods. Loose fields cannot carry those; parts with methods can | **Applies, in another shape** | Phase 5 |
| Fix 2: message passing for I/O | Yes for writes, with the plan made on the UI thread so in-memory state (machine folder names) stays right | **Applies** | Phase 1 |
| Fix 3: event-driven updates through `Receiver` | Already the pattern | **Already done**; phase 2 makes it uniform | Phase 2 |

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
| `files.rs` lines 102, 384, 395, 410, 446 | `finish_generation()`: a blocking `recv` on the UI thread | The window freezes for as long as the generation takes |
| `main.rs` (theme check every 3 s) | `theme::detect_mode` runs `gsettings` and `gdbus` and waits | The UI thread waits on processes and D-Bus |
| `generate.rs` `apply_generated` | `self.output.clone()` for the checks thread | A copy of millions of moves on the UI thread |
| `canvas/mod.rs` lines 992–1040 | One `line_segment` per move, every frame | Frame time grows with the toolpath |
| `objlist.rs` line 26 | `objects::rows(d)` every frame | Frame time grows with the shapes |
| `model.rs` `Relief.hm: String` | The height map's text in every copy of the project | Undo and generation copies |
| ten `thread::spawn` sites, 16 timed repaints | Each worker made by hand; some polled on a timer | No shared way to wake, cancel or drop a stale result |
| `main.rs` and `App::new` | Screenshot scenes set from 95 environment lookups | Start-up and state building mixed with test hooks |

## Goals and non-goals

**Goals**

1. **Nothing half-written.** Every file the app and `putia-gcode` write goes through `persist::write_atomic`: the reader sees the old
   file or the new one, never part of one. A failed write leaves the old file as it was.
2. **A crash leaves a report.** A panic writes a report (version, thread, message, place, backtrace) to the config folder; after a panic
   on the UI thread, the next start says so beside the recovery offer.
3. **The UI thread never waits on a process, the network or a generation.** The desktop theme is read once at start, not every 3 s.
   Save and Export wait for the toolpath without blocking frames.
4. **One way to run background work.** `Job<T>` spawns, returns the result, wakes the window, drops a stale result by version and
   carries a cancel flag. `thread::spawn` appears only in `jobs.rs` and the writer. No timed repaint exists only to notice a finished
   worker.
5. **Big data is shared.** `Relief.hm` is an `Arc<str>`, the toolpath outputs are `Arc<Output>`, and the generation input is shared
   with the worker. The file format does not change.
6. **The 2D view scales.** In the `perf.rs` harness (release, CPU side), 5,000 shapes with their toolpath take at most 33 ms a frame
   (median) at rest and 40 ms while updating or with everything selected; 2,000 shapes take at most 20 ms. The targets are confirmed
   in phase 0.
7. **`App` is a few parts.** `App` holds about 12 fields, each a struct with one job. A window function takes the parts it uses;
   `&mut App` stays only on an allowlist with a reason for each entry (115 functions today, at most 15 at the end).
8. **Start-up without test hooks.** `App::new` reads no environment variable. The screenshot scenes live in `gui/src/scenes.rs`.
9. **Lint debt paid.** `clippy::unwrap_used` is denied outside tests; NaN-prone sorts use `total_cmp`; the crate-wide
   `too_many_arguments` and `type_complexity` `allow`s are gone.
10. **No behaviour change.** `git diff --stat main -- tests/golden tests/data` is empty after every phase. The screenshot sweep is
    identical except where a phase says why. The fuzz, audit, walkthrough and layout tests pass.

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
- Changing what the app does, the file formats or the G-code.

## Architecture

```
                     UI thread: one egui frame                                       other threads
  ┌──────────────────────────────────────────────────────────────────┐
  │ App                                                              │      Job<T>  (jobs.rs)
  │   doc:    Document     project, path, history, selection,        │◄──── generation (+ the pipeline's cache, Cancel)
  │                        edit_ver, saved copy                      │      checks · split export · Save · trace · text
  │   gen:    Toolpaths    Arc<Output>, pieces, versions, checks     │      file dialogs · update check · recovery
  │   lib:    Libraries    tool libraries, machines, stores          │        each: result on a channel, then
  │   canvas: CanvasState  view, drag, mode, drawing options,        │        ctx.request_repaint()
  │                        ghost, derived caches                     │
  │   tools:  ToolWindows  Offset, Combine, Array, Nest, …           │────► Writer (writer.rs)
  │   v3:     view3d::State                                          │        Write { path, bytes } → persist::write_atomic
  │   chrome: Chrome       settings, theme, banner, panels,          │        latest per path wins; errors come back
  │                        which windows are open                    │
  │   jobs, writer, updater, recovery, setup, tour                   │
  └──────────────────────────────────────────────────────────────────┘
```

Rules that keep it that way:

- **Only the UI thread changes `App`.** Workers get owned or `Arc`-shared inputs and send results back.
- **The UI thread does not write files or start processes.** Writes go through the writer; the desktop is read once, before the
  window opens; long work runs as a `Job`. Reading files on an explicit user action (Open, Import) stays on the UI thread (measured as fast enough).
- **Derived data is keyed by a version.** `doc.edit_ver` moves on every change to the project, `gen.out_ver` on every new toolpath.
  A cache keyed by them is never stale.
- **Windows take parts.** A window function's parameters say what it may change. `&mut App` needs an allowlist entry (a lint test,
  in the style of `disabled_lint.rs`).
- **The core still decides.** Nothing that decides moves into the GUI. What phase 5 finds deciding in the GUI moves to the core with
  a test.

## Safe writes and the writer (phase 1)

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

**The writer** (`gui/src/writer.rs`): one thread with a queue of `Write { path, bytes, topic }`. A new request for a path replaces one
still queued for it, so only the latest bytes are written. Each write uses `persist::write_atomic`. A failure comes back as a message
on `topic`, shown where it is shown today (`tool_msg`, `mach_msg`, the banner). Settings, tool libraries, workspaces and machines go
through it. Before the window closes, `Writer::flush` waits up to 2 s so the last settings land.

**Machines.** `Store::save` both decides (new folder names, recorded in `self.folders` and in each package's `folder`) and writes, and
`write_if_changed` reads every file to compare. It is split in the core:

```rust
/// What saving the list takes: decides the folder of a new machine (and records it), compares with what this store last wrote
/// (kept in memory, not read back from disk) and returns only the changes.
pub fn plan(&mut self, ms: &mut Machines) -> Vec<FsOp>;
pub enum FsOp { CreateDir(PathBuf), Write(PathBuf, String), Rename(PathBuf, PathBuf) }
/// Carries the operations out (on the writer thread); the first error is returned, the rest still run.
pub fn apply(ops: &[FsOp]) -> Result<(), String>;
```

Tests: a new machine gets its folder and an index entry; an unchanged list plans nothing; a removed machine's folder goes aside; a
plan applied to an empty folder and read back gives the same list.

**The project save, in this phase**, still runs on the UI thread, but atomically. Phase 2 moves it to a `Job`.

**Panic hook** (`main.rs`): `std::panic::set_hook` writes `crash-<yyyymmdd-hhmmss>.txt` to the config folder (version, OS, thread
name, message, place, `Backtrace::force_capture()`), then calls the previous hook. After a panic on the main thread, the next start
shows a banner beside the recovery offer: "PutiaCNC closed unexpectedly last time. The report is in the settings folder." with an
*Open folder* button. A worker panic is only recorded, because the window already says the toolpath could not be generated. Test: a
panic on a named thread with a temporary config folder writes one report naming the thread.

## Jobs, the theme once, and Save without waiting (phase 2)

**`gui/src/jobs.rs`**

```rust
pub struct Job<T> { rx: Receiver<T>, ver: u64, cancel: Cancel, started: Instant }
pub enum Poll<T> { Ready(T), Running, Lost }
impl<T: Send + 'static> Job<T> {
    /// Runs `f` on a named worker thread; when it returns, the window is woken (`ctx.request_repaint()`), so nothing polls on a timer.
    pub fn spawn(ctx: &egui::Context, name: &str, ver: u64, f: impl FnOnce(&Cancel) -> T + Send + 'static) -> Self;
    /// The result once: Ready, Running, or Lost (the worker panicked; the panic hook has the report).
    pub fn poll(&mut self) -> Poll<T>;
    pub fn ver(&self) -> u64;
    pub fn cancel(&self);
    /// Blocks until the result arrives: tests and `finish_generation` only, never window code.
    pub fn wait(self) -> Option<T>;
}
```

- `Cancel` (`Arc<AtomicBool>`) is defined in the core, `src/cancel.rs`, in this phase. The pipeline sprint's phase 4 uses it for
  `generate_cached` instead of defining its own.
- `App` keeps an `egui::Context` (from `CreationContext`; `egui::Context::default()` in tests), so jobs started outside a frame (at
  start-up, from tests) can wake the window.
- Moved onto `Job`: generation, checks, split export, trace, text outlines, file dialogs, the update check and download, the recovery
  scan and write. The `gen_rx`, `checks_rx` and `split_job` types become `Job<…>`, which also removes three of the nine
  `type_complexity` warnings.
- Timed repaints remain only where something on screen moves (playback, a spinner, a fading note). Each remaining one has a comment
  saying what moves.

**Save and Export without blocking.** The five window-code callers of `finish_generation` (`files.rs`) become pending actions:
`Pending::Save`, `Pending::Export(path, split)`, `Pending::SetupSheet(path)`. Each frame checks the action. If the toolpath matches the
project, the action runs; if not, the status bar says "Saving… (waiting for the toolpath)" and the action runs when it arrives. The
project is not locked meanwhile. A file always holds a project and the toolpath made from that same project, as they were when
they matched. Serialising and writing run as a `Job`: the embedded G-code of a big job is a large string. `modified` is cleared only
when the saved `edit_ver` is still the current one; an edit during the save keeps the title's `*`. *Save then quit* quits after the
job reports success. `finish_generation` and `regenerate` stay for tests.

**The desktop theme, once at start.** The app stops following the desktop while it runs; a change shows after a restart (decided
by the maintainer, 30 Nov 2026). `theme.rs` splits in two:

```rust
/// What the desktop asks for: dark or light, the accent colour, the font size. Starts the gsettings/gdbus processes; called once,
/// before the window opens.
pub fn read_desktop() -> Desktop;
/// The theme for the Preferences choice ("system", "light", "dark") on that desktop. Starts no process.
pub fn for_mode(mode: &str, desktop: &Desktop) -> Theme;
```

- `App` keeps the `Desktop` it read, so the Preferences choice applies at once without a process. Today start-up reads the desktop
  twice (`App::new`'s `detect()` and `apply_prefs`'s `detect_mode`), and Preferences reads it again on each change; afterwards it is
  read once.
- The check every 3 s in `ui_frame` goes, and with it the idle wake-up (`request_repaint_after`: 3 s, or 30 s while not focused).
- **Trap:** that wake-up also kept two timed things running in an idle window. Without it, an edit followed by no input would not be
  autosaved until the next mouse move. So each schedules its own: the recovery autosave asks to be woken when its next save is due
  (while the project is modified), and the delayed workspace write (2 s after the last change) does the same.
- Tests: `for_mode` for each choice on a dark and a light desktop. After an edit, the frame's requested repaint delay
  (`FullOutput.viewport_output[ROOT].repaint_delay`) is at most the time to the next autosave.

## Shared data (phase 3a)

- `Relief.hm: Arc<str>`. serde's `rc` feature is already on (`Cargo.toml`) and `Backdrop.img` already works this way, so a project
  saves byte for byte as before (test: the samples' JSON before and after are equal). Undo steps and generation inputs share one copy.
- `App.output: Option<Arc<Output>>` and `PiecePart.output: Arc<Output>`. The checks thread gets the `Arc`. Code that changes an `Output`
  after generation (the summary header, split files) works on its own copy or uses `Arc::make_mut`; the phase log lists each place.
- `gen_from` and `out_from` become `Option<Arc<ProjectData>>`: one copy of the generation input, shared with the worker.
- Measured after: the hand-off to the checks takes under 1 ms for 3.5 million moves (was 617 ms); 60 undo steps hold one relief
  (was 96 MB).

## Drawing at scale (phase 3b)

- **`edit_ver: u64`** on `App` (moved into `Document` in phase 5a). `touch()`, undo, redo, open, new and the samples increment it. In
  test builds, the fuzz test checks after every action that the project did not change without `edit_ver` moving, and names the
  action that skipped `touch()`.
- **Cached derived data.** A small `Memo<K, T>` (recompute when the key changes). The object list's rows and its search result are
  keyed by `(edit_ver, query)`, and selection handles and bounds by `(edit_ver, selection)`. Phase 0's finer split of the left panel
  decides what else to cache.
- **The 2D toolpath layer**, in three steps:
  1. Runs of consecutive moves with the same style become one `Shape::line`, as in the 3D view. Runs outside the visible rectangle are
     left out.
  2. Before caching, points closer than half a pixel at the current zoom are merged. The line looks the same, and the layer's size is
     bounded by what the screen can show, not by the number of moves (3.5 million moves would otherwise make a mesh of hundreds of MB).
  3. The layer is tessellated once into an `egui::Mesh`, with epaint's `Tessellator` and the options egui uses. The key is
     `(out_ver, stale operations, solo operation, hovered operation, opacity, rapids shown, pens, zoom)`. A pan translates the mesh. A
     zoom shows the old mesh scaled until the wheel has been still for 100 ms, then rebuilds it.

  If the three steps miss the targets of goal 6, the fallback is a GL line buffer drawn in a paint callback, as the 3D view's wood
  already is. The phase log records which was taken, with numbers.
- **Gate:** new `perf.rs` cases (5,000 and 2,000 shapes at rest, updating and all selected), checked in release builds like the
  existing limits. 2D screenshots at rest are identical to before (`shot.sh` on the oval sign, the box and a 2,000-shape project).

## Scenes out of start-up (phase 4)

- Every `PUTIACNC_*` hook in `main.rs`'s start closure and in `App::new` moves to `scenes::apply(&mut App, &Scenes)`. `Scenes` is read
  once from the environment (`Scenes::from_env`), one field per variable, each with its doc comment.
- `App::new(start: Start)` takes `Start { arg: Option<String>, config: Option<PathBuf>, ctx: egui::Context }`. It builds the state,
  reads the settings files from `start.config` and reads no environment variable.
- The hooks inside running code (`PUTIACNC_STALE_DEMO` in `generate.rs`, `PUTIACNC_CHECK_SHOW` in `poll_checks`,
  `PUTIACNC_DEBUG_CHECKS`) read `app.scenes` instead of the environment.
- A test checks that every variable `docs/testing.md` lists is a field of `Scenes`, and the reverse. Another fails on `env::var` under
  `gui/src/app/`, except the config folder override.
- **Gate:** the screenshot sweep (`scripts/shot-sweep.py`) is identical to before.

## The parts of `App` (phases 5a to 5e)

One part per sub-phase. Each sub-phase moves the fields (renames by a script, kept in the phase log so a branch in flight can run it
again), moves the methods that use only those fields onto the part, then changes the window functions that now need only parts. No
behaviour change; the `&mut App` allowlist shrinks each time.

| Sub-phase | Part | Fields (today's names) | Methods it takes | Windows that stop taking `&mut App` (examples) |
|---|---|---|---|---|
| 5a | `doc: Document` | `path, project, hist, modified, saved_data, sel, op_sel, edit_ver` | `touch` (its banner work returns to the caller), `record*`, undo and redo, `run_tool` (returns its message), `sel_locked`, `changes_selection`, the edits of `edit.rs` | `histui`, `compareui`, `delask` |
| 5b | `gen: Toolpaths` | `output, pieces, out_ver, summary, gen_error, gen_pending, gen_job, gen_started, gen_from, out_from, gen_ms, checks, checks_ver, check_parts, clamp_hits, checks_job, split_job, empty_ops, export_ack` | `generate.rs`; the clamp hits move to the core (`checks::clamp_hits(&[Finding])`, with a test) | `timeui`, `checkui` (mostly) |
| 5c | `lib: Libraries` | `tool_libs, libs_dirty, machines, mach_store, machines_dirty, kept_post` | `save_tool_libs`, `save_machines` (through the writer), `sync_tools`, `sync_machine` | parts of `toolmgr`, `racktab` |
| 5d | `tools: ToolWindows` | the loose ones grouped into structs like `ArrayTool`: `OffsetTool {open, mm, inward, keep}`, `CombineTool {open, op, keep, swap}`, `AlignTool {open, btn}`; the existing `clean, text, trace, pic, model3d, picrelief, array, nest, corners, fingers, surface, reliefgen, boxgen`; `tool_note, tool_wins_seen` | `one_tool_window`, `open_tool_window`; `preview` takes `(&mut Document, &mut Ghost)` | `offset`, `combine`, `cleanup`, `array`, `corners`, `fingers`, `surface`, `boxgen`, `nest` |
| 5e | `canvas: CanvasState` and `chrome: Chrome` | Canvas: the view (`scale, offset, fit_*`, the palette and canvas edges), `drag`, `node_*`, `mode`, `rotate_*`, `poly`, `measure`, snapping, the drawing tools' options (`circle_*`, `rect_radius`, `poly_*`, `point_*`, `grid_*`), `dyn_in`, `pick_cycle`, `ctx_menu`, `zoom_act`, `tab_edit`, `tab_drag`, `ghost`, `preview_on`, the textures. Chrome: `prefs, prefs_saved, theme, theme_mode`, the banner (`error, banner_level, note, notes`), `pending, dlg, after_save, quit_ok, want_quit, last_title`, the panels and `show_*`, `tab, view_tab`, the `*_open` flags, the display units, workspaces | `say`, `sync_prefs`, `remember_workspace` | `about`, `shortcuts`, `prefwin` |

After 5e, `App` holds `doc, gen, lib, canvas, tools, v3, chrome, jobs, writer, updater, recovery, setup, tour` and the
`scenes`. `Document` holds no egui type, so it could later move to the core (an open question).

**The allowlist** (`gui/src/app_lint.rs`, test only): reads every `fn` outside `gui/src/app/` whose parameters include `&mut App` or
`&App`, and compares the list with the test's own list, which gives a reason for each entry. A function not in the list fails, and so
does an entry whose function no longer takes `App` (so the list only shrinks). Expected at the end, at most 15: the menu and header,
the command palette, the keyboard handling, the machine manager, the export window, the setup assistant and tour. These coordinate
several parts by design.

## Verification

| Goal | Proof |
|---|---|
| 1 Nothing half-written | `persist` unit tests: a failed write leaves the old file and no temporary file; symlinks and permissions kept. `tests/persist_lint.rs`. Machine `plan`/`apply` tests |
| 2 Crash report | The hook test; a screenshot of the banner (`PUTIACNC_*` scene for a pending report) |
| 3 No waits on the UI thread | Release test: Save pressed during a generation of over 1 s; every frame under 50 ms; the file holds the matching G-code; an edit during the wait keeps `modified`. `theme::for_mode` tests; an idle window with unsaved changes asks to be woken in time for its autosave |
| 4 One job type | The lint test counts `thread::spawn` (only in `jobs.rs` and `writer.rs`); each remaining timed repaint has a comment saying what moves |
| 5 Shared data | Samples' JSON unchanged; measured hand-off and undo memory in the phase log |
| 6 2D at scale | New `perf.rs` limits (release); screenshots at rest identical |
| 7 `App` in parts | `app_lint.rs`; field count of `App` in each phase log |
| 8 Start-up | The `env::var` lint under `gui/src/app/`; the `Scenes` ↔ `docs/testing.md` test; the sweep identical |
| 9 Lints | `cargo clippy --workspace --all-targets -- -D warnings` with the new settings |
| 10 No behaviour change | Goldens unchanged; `cargo test --workspace` (fuzz, audit, walkthrough, layout); the sweep compared with phase 0's pictures |

As `CLAUDE.md` asks, each phase also runs the CLI flow (`putia-gcode` on `tests/data/*.project.json` and `examples/projects/`: the exit
code and the `note:` lines), and for every phase that touches the GUI, the app under `scripts/shot.sh`. By hand on a desktop (the
maintainer): drag a shape for half a minute (no stutter every 3 s); switch between light and dark in Preferences (applies at once)
and on the desktop (applies after a restart); fill a small disk and save (the old project survives);
save a big job and keep editing (the window answers, the title keeps `*`).

## Roadmap

Each phase merges only when its gate passes, and the phases land in order. Effort: S = about a session, M = two or three, L = more.

| Phase | What | Gate | Effort | Status | PR |
| --- | --- | --- | --- | --- | --- |
| 0 | Baseline: the measurements above as `perf.rs` cases (2D at 500, 2,000 and 5,000 shapes; updating; all selected; the Save wait; the `Output` hand-off; undo memory with a relief) and a finer split of the left panel; the screenshot sweep's pictures kept as the reference; the lint tests with today's counts | only new tests and files; numbers in the log | S | open | |
| 1 | `persist` (atomic writes) for every writer; the writer thread; machines `plan`/`apply`; the panic hook and the next-start banner | persist and lint tests; goldens unchanged; screenshot of the banner | M | open | |
| 2 | `Job<T>` and `Cancel` (core); every worker on it; timed polling removed; the desktop theme read once at start (autosave and the workspace write get their own wake-ups); Save, Export and Setup sheet as pending actions on a job | the Save-during-generation test; the `thread::spawn` lint; sweep identical | M | open | |
| 3a | `Relief.hm: Arc<str>`, `Arc<Output>`, shared generation input | file format unchanged; measured hand-off and memory | S | open | |
| 3b | `edit_ver` and its fuzz guard; cached object rows; the 2D toolpath layer (runs, half-pixel merge, cached mesh) | the goal-6 limits in `perf.rs`; screenshots at rest identical | M | open | |
| 4 | `scenes.rs`, `App::new(Start)` | sweep identical; the env lint; `Scenes` ↔ `docs/testing.md` | S | open | |
| 5a–5e | `App` split into parts, one per sub-phase | no behaviour change; the allowlist shrinks; field count in the log | L (M each) | open | |
| 6 | `unwrap_used` denied outside tests (`clippy.toml`: `allow-unwrap-in-tests`), `total_cmp`, the two crate-wide `allow`s removed | clippy clean; goldens unchanged | S | open | |

**With the toolpath-pipeline sprint.** Both sprints touch `gui/src/app/generate.rs`, and both have phases that edit much of the GUI or
`src/toolpath.rs`. Proposed order:

1. This sprint's phases 0, 1, 2. Phase 1 protects data; phase 2 gives the pipeline's phase 4 a `Job` and a `Cancel` to plug into.
2. Pipeline phases 0 to 4. Its phases 0 to 3 touch only `src/toolpath*` and can run beside this sprint's 3a and 3b, which touch only
   the GUI and `model.rs`.
3. This sprint's 3a, 3b, 4 and 5a to 5e, before pipeline phases 5 and 6 add operation-card controls, so the split does not land
   between them.
4. Pipeline phases 5 and 6, then this sprint's phase 6 (after the pipeline has moved `src/toolpath.rs`; until then phase 6 leaves
   that file to the pipeline with a module-level `allow`).

## Risks and decisions

| Risk | Impact | Mitigation |
| --- | --- | --- |
| The `App` split reorders effects within a frame (code moved to satisfy the borrow checker) | Subtle behaviour changes | No-change gate: the fuzz test compares random sequences, plus audit, walkthrough, layout and an identical sweep; renames by script; one sub-phase at a time |
| Merge conflicts with branches in flight during 5a–5e | Lost work, painful merges | Short sub-phases, no other GUI phase open meanwhile, the rename script in the log to re-run on a branch |
| The writer loses the last settings at quit or in a crash | A setting reverts | `flush` at quit (up to 2 s); queued writes are at most a second old, about what today's "write when the mouse is up" risks |
| A rename fails on Windows (file held open) | Save fails | Retries; the old file stays; the message says another program holds the file |
| `fsync` is slow on a hard disk or network folder | A pause on Save in phase 1 | Settings go through the writer in phase 1; the project save moves to a job in phase 2 |
| Non-blocking Save changes when `modified` is cleared | A title without `*` over unsaved edits | `edit_ver` rule and its test |
| An edit skips `touch()`, so `edit_ver` does not move | A stale cached object list | The fuzz guard names the action |
| The 3 s idle wake-up goes with the theme check | An idle window with unsaved changes is not autosaved, and the workspace not written, until the next input | Each schedules its own wake-up; the repaint-delay test |
| The cached toolpath mesh grows with huge programs | Memory | Half-pixel merge before caching; vertex count in the phase log for the 3.5-million-move case |
| `total_cmp` orders -0.0 before +0.0, where `partial_cmp` says equal | A stable sort reorders, and G-code changes | The golden gate; a change is investigated, never regenerated without a reason |
| Points of the review not taken come up again | Re-litigation | "The review, claim by claim" is the record |

**Decisions to confirm at the start of the sprint (proposed 29 Nov 2026)**

| Question | Proposed decision | Effect on the plan |
| --- | --- | --- |
| An async runtime? | No | Threads, channels and `Job` |
| A command or message enum for every edit? | No: edits stay methods on `Document`, undo stays snapshots | The split instead of a rewrite |
| A `Dialog` trait or registry? | No | Windows take parts as parameters |
| A storage trait for tests? | No: one atomic writer; tests keep the per-process config folder | `persist.rs` |
| New crates? | No | Modules in the GUI crate; `Cancel` and `persist` in the core |
| Writes off the UI thread? | Yes, one writer thread, the latest write per path wins | Phase 1 |
| Save while the toolpath is still generating? | It waits as a pending action; the file holds a project and its matching toolpath | Phase 2 |
| 2D toolpath: cached mesh or GL? | Cached mesh with merging first, since it works headless and `perf.rs` can measure it; GL only if it misses the target | Phase 3b |
| `unwrap` policy | Denied outside tests; `expect` with a reason is allowed; `total_cmp` for floats | Phase 6 |
| Structured generator notes (`add_setting_warnings` parses text) | Handed to the pipeline sprint's phase 2, which already reorders the notes | Not in this sprint |
| Follow the desktop theme while the app runs? | No: read once at start; a desktop change shows after a restart. **Decided by the maintainer, 30 Nov 2026** | No watcher thread; phase 2 removes the 3 s check |

## Open questions

- Should `Document` (project, history, selection, edits) move to the core, so that the CLI could run edit scripts and tests could edit
  without the GUI?
- Once reliefs are shared, should the history be bounded by size instead of 60 steps?
- Does a long "Saving…" need a Cancel button?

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
