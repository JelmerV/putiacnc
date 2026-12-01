# Phase 2a: jobs, shared toolpath, idle tick and async theme

[Index](README.md) · previous: [Phase 1](phase-1-safe-writes.md) · next: [Phase 2b](phase-2b-no-waiting.md) · [Spec](spec.md)

Every background worker in the GUI now runs through `Job<T>`, toolpaths are shared via `Arc<Output>`, timed polling loops are gone, `housekeeping()` owns the single idle tick, and desktop theme detection runs off the UI thread.

## What changed

- **`gui/src/jobs.rs`**:
  - `Job<T>` wraps an `mpsc::Receiver<T>` and spawns a named worker thread with an RAII `WakeOnDrop` guard calling `ctx.request_repaint()`, waking the window as soon as the worker finishes or unwinds.
  - Exposes `spawn(ctx, name, f)`, `poll() -> Poll<T>` (`Ready`, `Running`, `Lost`), and `wait()` (tests and `finish_generation` only).
  - `App` holds `pub ctx: egui::Context` (default in `App::new`, replaced with `cc.egui_ctx.clone()` in `main.rs`).
- **All 11 GUI worker spawns moved onto `Job<T>`**:
  - Toolpath generation (`gui/src/app/generate.rs`)
  - Toolpath checks (`gui/src/app/generate.rs`)
  - Split G-code export (`gui/src/app/files.rs`)
  - File dialogs (`gui/src/app/files.rs`)
  - Recovery startup scan and autosave writer (`gui/src/recovery.rs`)
  - Updater release check and AppImage download (`gui/src/update.rs`)
  - Bitmap trace (`gui/src/trace.rs`)
  - Text outlines (`gui/src/text.rs`)
  - Background 3D simulation prep (`gui/src/view3d.rs`)
  - Periodic desktop theme probe (`gui/src/app/session.rs`)
- **Timed polling removed**:
  - Removed all `request_repaint_after` calls that existed only to poll background threads (`main.rs`, `files.rs`, `exportui.rs`, `update.rs`, `trace.rs`, `text.rs`, `view3d.rs`).
  - Remaining `request_repaint_after` calls are strictly for on-screen animations/timers (spinners, toast expiry, updating badge, 3D debounce/playback, start-up window restore) and the single idle tick in `housekeeping()`, each documented with a comment.
- **Shared `Arc<Output>`**:
  - `App.output: Option<Arc<Output>>` and `PiecePart.output: Arc<Output>`.
  - Background checks (`generate.rs`) and 3D simulation prep (`view3d.rs`) receive `Arc::clone` instead of copying full `Output` vectors.
- **`App::housekeeping(&mut self, ctx)` (`gui/src/app/session.rs`)**:
  - Owns the single idle wake-up tick (3 s focused, 30 s unfocused) and documents its three clients: desktop theme job, recovery autosave/age, and periodic workspace layout save.
- **Async desktop theme (`gui/src/theme.rs`)**:
  - Added `Desktop`, `read_desktop() -> Desktop`, and pure `for_mode(mode, &Desktop) -> Theme`.
  - Read once at start-up; re-read on a background `Job` (at most one in flight) from `housekeeping()`.
  - Choosing a theme in Preferences applies immediately via `for_mode` with no subprocess.
- **`gui/src/app_lint.rs`**:
  - Tightened `threads_only_in_jobs`: `thread::spawn` and `thread::Builder` may appear only in `gui/src/jobs.rs`.

## Gate

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `app_lint::threads_only_in_jobs`: passes (all thread creation lives in `gui/src/jobs.rs`).
- `jobs::tests::*`, `theme::tests::*`, `icon_tests::idle_repaint_delay_is_at_most_three_seconds_when_focused`: pass.
- `recovery::`, `update::`, `exportui::`, `gen_tests::`, `walkthrough::`, `disabled_lint::`, `perf::output_handoff_baseline`: all 44 tests pass.
- Goldens untouched (`tests/golden`, `tests/data`).
