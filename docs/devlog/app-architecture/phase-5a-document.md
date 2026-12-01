# Phase 5a: `Document` (pilot)

[Index](README.md) · previous: [Phase 4](phase-4-scenes.md) · next: [Phase 5b](phase-5b-toolpaths.md) · [Spec](spec.md)

The open project's state now lives in `gui/src/app/document.rs` (`pub struct Document`, `App.doc`), with zero `egui`/`eframe` types, scripted field renames, an explicit `&mut App` allowlist in `gui/src/app_lint.rs`, and the first 9 functions moved off `&mut App` (115 → 106).

## What changed

- **`gui/src/app/document.rs`**:
  - Extracted `pub struct Document` holding `path`, `project`, `hist`, `sel`, `modified`, `saved_data`, `edit_ver`, `edit_snap`, `sel_memo`, and `obj_count_memo`, along with `SelInfo` and `SelKey`.
  - Moved pure document methods onto `Document`: `bump_edit_ver`, `mark_edited`, `edit_snapshot`, `sel_locked`, `loop_locked`, `loop_hidden`, `new_shape_layer`, `stamp_layer`, `pick_shape`, `unit_of`, `text_siblings`, `sel_info`, and `total_object_count` (with thin forwarding methods on `App` and `App::after_doc_edit()` for banner-note cleanup, empty-operation notice, and `gen_pending = true`).
  - Added `app_lint::document_has_no_egui` asserting `gui/src/app/document.rs` references neither `egui` nor `eframe`.
- **Migrated 9 functions off `&mut App` (115 → 106)**:
  - `gui/src/shortcuts.rs`: `window(ctx, open: &mut bool)`
  - `gui/src/about.rs`: `window(ctx, open: &mut bool, icon: &mut Option<TextureHandle>, gl_info: &str)`
  - `gui/src/compareui.rs`: `status_label(ui, doc: &Document, compare_open: &mut bool, ...)`
  - `gui/src/panels/mod.rs`: `notes_panel(ui, doc: &mut Document)`
  - `gui/src/canvas/trim.rs`: `join_after_trim(doc: &mut Document, ...)` and `trim_click(doc: &mut Document, trim_extend: bool, ...) -> bool`
  - `gui/src/startpt.rs`: `drag_to(doc: &mut Document, ...) -> bool` and `reset(doc: &mut Document, ...) -> bool`
  - `gui/src/align.rs`: `align_selection(doc: &mut Document, ...) -> bool`
- **`gui/src/app_lint.rs`**:
  - Replaced the numeric `baseline_mut_app_functions` ceiling (115) with `mut_app_functions_allowlist` listing all 106 remaining `(file, fn_name)` pairs; fails on both new unlisted functions and stale entries.

## Pilot report (for Phases 5b–5e)

- **Borrow conflicts**:
  - None in production code. The single struct destructure in `gui/src/panels/project.rs:353` split cleanly as `let App { doc: Document { project, sel, .. }, collapsed, tab_edit, show_clamps, solo_op, op_sel, prefs, .. } = app;`.
  - The return-`bool` pattern (`if edit_fn(&mut app.doc, ...) { app.after_doc_edit(); }`) cleanly avoids passing `&mut App` when a pure document edit needs to trigger toolpath invalidation (`gen_pending`) and banner-note cleanup afterwards.
- **What still takes `&mut App` (106 functions)** and which upcoming sub-phase unlocks each group:
  - **Toolpath/checks/export/time/3D windows (~19 functions)**: `checkui.rs` (5), `exportui.rs` (3), `timeui.rs` (1), `view3d.rs` (6), `viewcube.rs` (1), `compareui::window` (1), `histui::window` (1), `delask::window` (1) → unlocked by **5b (`Toolpaths`)** and **5e (`Chrome`)**.
  - **Library & machine windows (~21 functions)**: `toolmgr.rs` (9), `machmgr.rs` (6), `posttab.rs` (3), `racktab.rs` (1), `testpost.rs` (1), `machimport.rs` (1), `postask.rs` (1) → unlocked by **5c (`Libraries`)**.
  - **Tool windows & preview (~20 functions)**: `align.rs` (2), `array.rs`, `boxgen.rs`, `cleanup.rs`, `combine.rs`, `corners.rs`, `editpoints.rs`, `fingers.rs`, `imagechoice.rs`, `model3d.rs`, `nest.rs`, `offset.rs`, `picrelief.rs`, `preview.rs`, `reliefgen.rs`, `surface.rs`, `text.rs` (3), `trace.rs`, `app/edit::run_tool` → unlocked by **5d (`ToolWindows`)**.
  - **Canvas, panels & chrome (~46 functions)**: `canvas/*.rs` (17), `dynin.rs` (2), `panels/*.rs` (12), `commands.rs` (3), `csd.rs`, `prefwin.rs`, `presetui.rs`, `recovery.rs`, `setup.rs`, `tour.rs`, `update.rs` → unlocked by **5e (`CanvasState` & `Chrome`)**.
- **Edge cases noticed in the rename script**:
  - Rust range expressions like `start..self.project` required a lookbehind allowing `..` while excluding single `.` field access (`(?<!(?<!\.)\.|\w)`).
  - `gui/src/array.rs` binds `let a = &app.array;` and accesses `a.path` (`ArrayTool::path`), which was the sole local-variable name collision across all 61 rewritten files.

## Rename script used

```python
#!/usr/bin/env python3
"""Rewrite App.<field> accesses into App.<part>.<field> across gui/src/."""
import pathlib, re, sys

def find_impl_app_spans(src: str) -> list[tuple[int, int]]:
    spans, pat, n = [], re.compile(r"\bimpl\s+(?:eframe::App\s+for\s+)?(?:crate::app::)?App\b[^{;]*\{"), len(src)
    for m in pat.finditer(src):
        i, depth = m.end(), 1
        while i < n and depth > 0:
            c = src[i]
            if c == "/" and i + 1 < n and src[i + 1] == "/":
                i = src.find("\n", i); i = n if i < 0 else i; continue
            if c == "/" and i + 1 < n and src[i + 1] == "*":
                d, i = 1, i + 2
                while i < n and d > 0:
                    if src[i:i+2] == "/*": d += 1; i += 2
                    elif src[i:i+2] == "*/": d -= 1; i += 2
                    else: i += 1
                continue
            if c == '"':
                i += 1
                while i < n:
                    if src[i] == "\\": i += 2
                    elif src[i] == '"': i += 1; break
                    else: i += 1
                continue
            if c == "{": depth += 1
            elif c == "}": depth -= 1
            i += 1
        spans.append((m.end(), i))
    return spans

def rewrite_source(src: str, part: str, fields: list[str]) -> str:
    field_alt = "|".join(re.escape(f) for f in fields)
    re_var = re.compile(rf"(?<!(?<!\.)\.|\w)(app|a|(?:r|rig)\.app)\.({field_alt})\b(?!\s*\()")
    re_self = re.compile(rf"(?<!(?<!\.)\.|\w)self\.({field_alt})\b(?!\s*\()")
    impl_spans, out, i, n, code_start = find_impl_app_spans(src), [], 0, len(src), 0
    def flush(end: int) -> None:
        nonlocal code_start
        if end <= code_start: return
        seg, base = src[code_start:end], code_start
        seg = re_var.sub(rf"\1.{part}.\2", seg)
        if impl_spans:
            seg = re_self.sub(lambda m: f"self.{part}.{m.group(1)}" if any(s <= base + m.start() < e or s <= base < e for s, e in impl_spans) else m.group(0), seg)
        out.append(seg); code_start = end
    while i < n:
        c = src[i]
        if c == "/" and i + 1 < n and src[i + 1] == "/":
            flush(i); j = src.find("\n", i); j = n if j < 0 else j; out.append(src[i:j]); i = code_start = j; continue
        if c == "/" and i + 1 < n and src[i + 1] == "*":
            flush(i); j, d = i + 2, 1
            while j < n and d > 0:
                if src[j:j+2] == "/*": d += 1; j += 2
                elif src[j:j+2] == "*/": d -= 1; j += 2
                else: j += 1
            out.append(src[i:j]); i = code_start = j; continue
        if c == "r" and (i == 0 or not (src[i-1].isalnum() or src[i-1] == "_")):
            j = i + 1
            while j < n and src[j] == "#": j += 1
            if j < n and src[j] == '"':
                hashes = j - (i + 1); flush(i); end_tok = '"' + "#" * hashes; k = src.find(end_tok, j + 1)
                j = (k + len(end_tok)) if k >= 0 else n; out.append(src[i:j]); i = code_start = j; continue
        if c == '"':
            flush(i); j = i + 1
            while j < n:
                if src[j] == "\\" and j + 1 < n: j += 2
                elif src[j] == '"': j += 1; break
                else: j += 1
            out.append(src[i:j]); i = code_start = j; continue
        i += 1
    flush(n)
    return "".join(out)
```

Invocation for Phase 5a:
`python3 rename_app_part.py doc app/document.rs,app_lint.rs,array.rs path project hist sel modified saved_data edit_ver edit_snap sel_memo obj_count_memo`

## Gate

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `app_lint::document_has_no_egui`, `app_lint::mut_app_functions_allowlist` (106 entries, down from 115), `app_lint::no_env_reads_in_app`, `app_lint::threads_only_in_jobs`: pass.
- `disabled_lint::*`, `align::*`, `startpt::*`, `compareui::*`, `about::*`, `canvas::interaction_tests::*`, `app::shared_geometry_tests::*`, `fuzz::*`, `docs_links`: pass.
- Goldens untouched (`tests/golden`, `tests/data`).
