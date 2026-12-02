# Devlog: a responsive, safe and decoupled app

The sprint that answers the maintainer's scalability review of 29 Nov 2026. Measured against the code, half of the review is advice for
async web services and does not apply to a desktop egui app. Measuring found larger problems the review missed: the 2D view redraws
every toolpath move every frame (136 ms a frame with 5,000 shapes), files are written in place (a failed save truncates the project),
the theme is read from `gsettings` on the UI thread every 3 s, Save blocks until the toolpath is generated, and big toolpaths and
reliefs are copied where they could be shared. The sprint fixes those first. Then it splits the 200-field `App` into parts that
windows take as parameters, so features and phase sessions stop colliding in `main.rs` and `app/mod.rs`. No phase changes the G-code
or a file format, except one, decided by the maintainer: project files stop embedding a copy of the G-code that nothing reads. The spec's "The
review, claim by claim" says, for each point of the review, whether it applies, and where.

**Status: done (phases 0–6 implemented on branch `app-architecture`).**
The order relative to the [toolpath-pipeline](../toolpath-pipeline/README.md) sprint is in the spec's "Roadmap".

[Spec](spec.md) · [prompts](prompts/README.md) · phases: the table below.

| Phase | What it does | PR | Gate | Status |
|---|---|---|---|---|
| [0: baseline](phase-0-baseline.md) | The spec's measurements as `perf.rs` cases, reference screenshots, lint tests with today's counts | | only new tests | done |
| [1: safe writes](phase-1-safe-writes.md) | `persist::write_atomic` for every file, the write times measured with `fsync`; panic hook and crash banner | | persist and lint tests; goldens unchanged | done |
| [2a: jobs](phase-2a-jobs.md) | `Job<T>` and every worker on it; `Arc<Output>`; no timed polling; the idle tick as `housekeeping`; the theme check as a job on it | | the `thread::spawn` lint; theme and repaint-delay tests | done |
| [2b: no waiting](phase-2b-no-waiting.md) | Save without waiting (the embedded G-code dropped); Export and Setup sheet from a snapshot, buttons waiting with a reason | | frames under 50 ms while exporting during a generation | done |
| [3a: shared data](phase-3a-shared-data.md) | `Relief.hm` behind `Arc`; shared generation input | | file format unchanged | done |
| [3b: drawing at scale](phase-3b-drawing-at-scale.md) | `edit_ver`; cached object rows; the 2D toolpath step by step (runs, half-pixel merge, a cached mesh only if needed) | | 5,000 shapes ≤ 33 ms a frame | done |
| [4: scenes](phase-4-scenes.md) | `PUTIACNC_*` hooks out of `gui/src/app/` into `scenes.rs`; `App::new` unchanged | | screenshot sweep identical | done |
| [5a: document](phase-5a-document.md) | `Document` out of `App`, as a pilot for the split | | no behaviour change; a report for the decision on 5b–5e | done |
| [5b: toolpaths](phase-5b-toolpaths.md) | `Toolpaths` out of `App`, clamp hits computed in core | | no behaviour change; allowlist 106 → 100 | done |
| [5c: libraries](phase-5c-libraries.md) | `Libraries` out of `App` | | no behaviour change; allowlist 100 → 89 | done |
| [5d: tool windows](phase-5d-tool-windows.md) | `ToolWindows` out of `App` (`OffsetTool`, `CombineTool`, `AlignTool` grouped) | | no behaviour change; allowlist 89 → 81 | done |
| [5e: canvas & chrome](phase-5e-canvas-chrome.md) | `CanvasState` and `Chrome` out of `App` (`App` now 8 part fields) | | no behaviour change; allowlist 81 → 67 | done |
| [6: lints](phase-6-lints.md) | `unwrap_used` and `expect_used` denied outside tests, `total_cmp`, two crate-wide `allow`s removed | | clippy clean; goldens unchanged | done |

Next: none (all phases complete; `src/toolpath.rs` keeps its local `#[allow(clippy::unwrap_used)]` until the [toolpath-pipeline](../toolpath-pipeline/README.md) sprint moves it).

## Decisions

| Date | Phase | Decision | Why |
|---|---|---|---|
| 29 Nov 2026 | proposed | No async runtime, no message enum for edits, no `Dialog` trait, no storage trait | None of them fixes a measured problem; each costs a rewrite or indirection |
| 29 Nov 2026 | proposed | Split `App` by owner into parts with methods, not into loose fields | Windows call `App`'s edit methods (`preview`, `run_tool`, `touch`), not only its fields |
| 29 Nov 2026 | proposed | Fix the measured problems (writes, waits, copies, 2D drawing) before the split | They protect work and responsiveness now; the split is structural |
| 30 Nov 2026 | decided (maintainer) | Keep the idle tick, and keep following the desktop theme on it, with the check as a job off the UI thread | The tick also drives autosave, the workspace write and the recovery copy's age; on it, the theme check is a few lines. Replaces the same day's "read once at start" |
| 30 Nov 2026 | proposed (review of the draft) | No writer thread: the small writes stay synchronous and in order, measured with `fsync` in phase 1 | A queue, error routing, flush at quit and a split `machines::Store::save` were to be built against a pause nobody has measured |
| 30 Nov 2026 | decided (maintainer) | Save stops embedding the G-code | Nothing reads the copy, and it was Save's only reason to wait; parity with the browser app is not a goal |
| 30 Nov 2026 | proposed (review of the draft) | Export writes a snapshot taken when its button is pressed | The snapshot is the toolpath that was checked; today an edit made during the file dialog is written without its warnings |
| 30 Nov 2026 | proposed (review of the draft) | `Job` without version or cancel flag; `App::new` unchanged; 5a as a pilot for the split | Only the generation would use them; 91 calls of `App::new`; the split's cost is known only after the first part |

## Where the code lives

- **Atomic persistence**: `src/persist.rs`, enforced by `tests/persist_lint.rs`.
- **Crash reports & banner**: `gui/src/crash.rs`.
- **Background jobs & housekeeping**: `gui/src/jobs.rs`, `gui/src/app/session.rs` (`housekeeping`), `gui/src/theme.rs`.
- **Memos & cached 2D meshes**: `gui/src/memo.rs`, `gui/src/canvas/mod.rs`, `gui/src/objlist.rs`.
- **Startup scene hooks**: `gui/src/scenes.rs` (`Scenes::from_env`, `App::with`).
- **Parts of `App`**:
  - `gui/src/app/document.rs` (`Document`, zero `egui`)
  - `gui/src/app/toolpaths.rs` (`Toolpaths`, `ToolpathState`, `ToolpathJobs`, `ExportJobs`, `Findings`, clamp hits via `src/checks.rs::clamp_hits`)
  - `gui/src/app/libraries.rs` (`Libraries`)
  - `gui/src/app/tool_windows.rs` (`ToolWindows`, `OffsetTool`, `CombineTool`, `AlignTool`)
  - `gui/src/app/canvas_state.rs` (`CanvasState`, `Overlays`, `SnapGrid`, `ShapeOptions`)
  - `gui/src/app/chrome.rs` (`Chrome`, `Windows`)
- **Clippy & architecture lints**: `clippy.toml`, `gui/src/app_lint.rs`.

## Open problems carried forward

- `src/toolpath.rs` keeps a local `#[allow(clippy::unwrap_used)]` on `pub mod toolpath;` in `src/lib.rs` (and two local `too_many_arguments` allows) until the [toolpath-pipeline](../toolpath-pipeline/README.md) sprint refactors it.
