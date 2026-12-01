//! Editing the drawing: history steps, delete, duplicate, offset, combine, nudge, snapping.
use putiacnc_core::i18n::{tr, tr_f};
use super::*;

impl App {
    /// Records that `project.data` changed (invalidating edit-keyed UI caches).
    pub fn bump_edit_ver(&mut self) { self.doc.bump_edit_ver(); }

    /// Returns a shared snapshot of `project.data` for the current `edit_ver`, cloning at most once per edit.
    pub fn edit_snapshot(&mut self) -> std::sync::Arc<ProjectData> { self.doc.edit_snapshot() }

    /// Runs the non-Document follow-ups after a `Document` edit (banner note cleanup, empty-op notice, toolpath invalidation).
    pub fn after_doc_edit(&mut self) {
        self.clear_fixed_notes();
        self.note_empty_ops();
        self.tp.gen_pending = true;
    }

    /// Call after any change to the project.
    pub fn touch(&mut self) {
        self.doc.mark_edited();
        self.after_doc_edit();
    }

    /// Drops the banner sentences whose problem has been fixed (the drawing fits, the contours are joined, the text is outlines).
    fn clear_fixed_notes(&mut self) {
        if self.notes.is_empty() { return; }
        if self.error.is_none() { self.notes.clear(); return; }
        let d = &self.doc.project.data;
        let done: Vec<String> = self.notes.iter().filter(|(until, _)| match *until {
            NoteUntil::Fits(g) => match shapes::bbox_many(d.loops.iter().filter(|l| l.grp == Some(g))) {
                Some(b) => (b[2] - b[0]) <= d.stock.w + 1e-6 && (b[3] - b[1]) <= d.stock.h + 1e-6,
                None => true,
            },
            NoteUntil::Closed(g) => !d.loops.iter().any(|l| l.grp == Some(g) && putiacnc_core::cleanup::is_open_path(l)),
            NoteUntil::NotText(g) => !d.groups.iter().any(|x| x.id == g && x.text.is_some()),
        }).map(|(_, s)| s.clone()).collect();
        if done.is_empty() { return; }
        self.notes.retain(|(_, s)| !done.contains(s));
        if let Some(mut e) = self.error.take() {
            let level = self.banner_level_with(&e);
            for s in &done { e = e.replacen(s.as_str(), "", 1); }
            let e = e.split_whitespace().collect::<Vec<_>>().join(" ");
            if !e.is_empty() { self.banner_level = level.map(|l| (l, e.clone())); self.error = Some(e); }
        }
    }

    /// An operation that has lost its last shape stays, with all its settings, so the shapes can be redrawn and put back with
    /// "Use selected shapes" in the operation. The status bar says so once, when it happens; the trash icon removes the operation.
    /// A 3D relief works on the model, not on shapes, so it is never counted.
    pub(super) fn note_empty_ops(&mut self) {
        let d = &self.doc.project.data;
        let empty: Vec<i64> = d.ops.iter().filter(|o| o.p.kind != "relief" && o.p.kind != "photo" && !d.loops.iter().any(|l| l.uses_operation(o.id))).map(|o| o.id).collect();
        let fresh: Vec<i64> = empty.iter().copied().filter(|id| !self.empty_ops.contains(id)).collect();
        if !fresh.is_empty() {
            let name = |id: i64| d.ops.iter().position(|o| o.id == id).map(|k| format!("{} ({})", k + 1, crate::panels::operation_name(&d.ops[k]))).unwrap_or_default();
            self.note = Some(if fresh.len() == 1 {
                tr_f("Operation {op} has no shapes now but keeps its settings: select shapes and press \"Use selected shapes\" in it", &[("op", &name(fresh[0]))])
            } else {
                tr_f("{n} operations have no shapes now but keep their settings", &[("n", &fresh.len())])
            });
        }
        self.empty_ops = empty;
    }

    /// Undo the last change of any kind (Edit menu, Ctrl+Z).
    pub fn do_undo(&mut self) { self.step(Scope::All, true); }
    pub fn do_redo(&mut self) { self.step(Scope::All, false); }
    /// Undo the last change to the drawing, leaving stock, operations, tools and the rest alone (toolbar).
    pub fn do_undo_drawing(&mut self) { self.step(Scope::Drawing, true); }
    pub fn do_redo_drawing(&mut self) { self.step(Scope::Drawing, false); }

    pub(super) fn step(&mut self, s: Scope, undo: bool) {
        let before = self.doc.project.data.clone();
        if !self.doc.hist.step(&mut self.doc.project.data, s, undo) { return; }
        // a placed text is selected as a whole, but its letters may be more or fewer after the step: follow the text, not the indices
        let is_text = |d: &ProjectData, g: i64| d.groups.iter().any(|x| x.id == g && x.text.is_some());
        let mut texts: Vec<i64> = self.doc.sel.iter().filter_map(|&i| before.loops.get(i).and_then(|l| l.grp)).filter(|&g| is_text(&before, g)).collect();
        texts.sort_unstable();
        texts.dedup();
        // the same for the groups made with Edit > Group
        let mut ugs: Vec<i64> = self.doc.sel.iter().filter_map(|&i| before.loops.get(i).and_then(|l| l.ug)).collect();
        ugs.sort_unstable();
        ugs.dedup();
        let others: std::collections::BTreeSet<usize> = self.doc.sel.iter().copied().filter(|&i| {
            let l = before.loops.get(i);
            !l.and_then(|l| l.grp).is_some_and(|g| texts.contains(&g)) && !l.and_then(|l| l.ug).is_some_and(|g| ugs.contains(&g))
        }).collect();
        self.doc.sel = others;
        self.after_history();
        let d = &self.doc.project.data;
        for g in texts.into_iter().filter(|&g| is_text(d, g)) {
            self.doc.sel.extend(d.loops.iter().enumerate().filter(|(_, l)| l.grp == Some(g)).map(|(k, _)| k));
        }
        for g in ugs { self.doc.sel.extend(d.loops.iter().enumerate().filter(|(_, l)| l.ug == Some(g)).map(|(k, _)| k)); }
    }

    pub(super) fn after_history(&mut self) {
        shapes::repair_refs(&mut self.doc.project.data);
        let n = self.doc.project.data.loops.len();
        self.doc.sel.retain(|&i| i < n);
        self.apply_lib_tools();
        let cur = self.libs.machines.def.clone();
        self.doc.project.data.machine = Some(self.libs.machines.resolve(&self.doc.project.data.machine.as_ref().map(|m| m.id.clone()).unwrap_or(cur)).clone());
        self.apply_machine_job();
        self.touch();
    }

    pub fn delete_selection(&mut self) {
        if self.doc.sel.is_empty() { return; }
        // shapes on a locked layer stay: say so, and delete the rest of the selection
        let d = &self.doc.project.data;
        let kept: Vec<usize> = self.doc.sel.iter().copied().filter(|&i| d.loops.get(i).is_some_and(|l| d.shape_locked(l))).collect();
        if !kept.is_empty() {
            self.doc.sel.retain(|i| !kept.contains(i));
            self.say(Level::Info, putiacnc_core::i18n::tr_n(kept.len() as u64, "{n} shape on a locked layer was not deleted.", "{n} shapes on a locked layer were not deleted."));
            if self.doc.sel.is_empty() { self.doc.sel = kept.into_iter().collect(); return; }
        }
        self.doc.hist.record(&self.doc.project.data);
        for &i in self.doc.sel.iter().rev() { self.doc.project.data.loops.remove(i); }
        let removed: Vec<usize> = self.doc.sel.iter().copied().collect();
        shapes::tabs_after_delete(&mut self.doc.project.data.ops, &removed);
        self.doc.sel.clear();
        // the tools that work on the selection have nothing left to work on
        self.close_tool_windows();
        self.touch();
    }

    /// Closes the windows of the tools that work on the selection.
    pub fn close_tool_windows(&mut self) {
        self.align_open = false; self.combine_open = false; self.array.open = false; self.nest.open = false; self.offset_open = false; self.corners.open = false; self.clean.open = false; self.fingers.open = false; self.boxgen.open = false; self.surface.open = false; self.reliefgen.open = false; self.surface.spec = None;
    }

    /// Shows `msg` in the banner at the given level.
    pub fn say(&mut self, level: Level, msg: String) {
        self.banner_level = Some((level, msg.clone()));
        self.error = Some(msg);
    }

    fn banner_level_with(&self, msg: &str) -> Option<Level> {
        self.banner_level.as_ref().filter(|(_, m)| m == msg).map(|(l, _)| *l)
    }

    /// The level of the message now in the banner.
    pub fn banner_level_now(&self) -> Level {
        match (&self.banner_level, &self.error) {
            (Some((l, m)), Some(e)) if m == e => *l,
            _ => Level::Error,
        }
    }

    /// The Text window with whatever it was doing: a text being edited goes back as it was.
    pub fn close_text_window(&mut self) {
        if !self.text.open && self.text.edit.is_none() { return; }
        self.text.open = false; self.text.edit = None; self.text.angle = 0.0; self.text.rest = [1.0, 0.0, 0.0, 1.0];
    }

    pub fn tool_window_open(&self, w: ToolWin) -> bool {
        match w {
            ToolWin::Align => self.align_open,
            ToolWin::Offset => self.offset_open,
            ToolWin::Array => self.array.open,
            ToolWin::Nest => self.nest.open,
            ToolWin::Corners => self.corners.open,
            ToolWin::Combine => self.combine_open,
            ToolWin::Clean => self.clean.open,
            ToolWin::Fingers => self.fingers.open,
            ToolWin::Box => self.boxgen.open,
            ToolWin::Surface => self.surface.open,
            ToolWin::Relief => self.reliefgen.open,
        }
    }

    /// The button of a tool: closes its window when it is open, opens it (and closes the others) when it is not.
    pub fn toggle_tool_window(&mut self, w: ToolWin) {
        if self.tool_window_open(w) { self.close_tool_windows(); } else { self.open_tool_window(w); }
    }

    /// Safety net for any way of opening a tool window: when more than one is open, the one opened last stays.
    pub fn one_tool_window(&mut self) {
        const ALL: [ToolWin; 11] = [ToolWin::Align, ToolWin::Offset, ToolWin::Array, ToolWin::Nest, ToolWin::Corners, ToolWin::Combine, ToolWin::Clean, ToolWin::Fingers, ToolWin::Box, ToolWin::Surface, ToolWin::Relief];
        let open: Vec<ToolWin> = ALL.into_iter().filter(|w| self.tool_window_open(*w)).collect();
        if open.len() > 1 {
            let newest = open.iter().copied().find(|w| !self.tool_wins_seen.contains(w)).unwrap_or(open[open.len() - 1]);
            self.open_tool_window(newest);
        }
        self.tool_wins_seen = ALL.into_iter().filter(|w| self.tool_window_open(*w)).collect();
    }

    /// Opens the window of a selection tool. Only one tool is active at a time, so every other tool window closes, the Text tool too.
    pub fn open_tool_window(&mut self, w: ToolWin) {
        self.close_tool_windows();
        if self.mode == Mode::Text { self.mode = Mode::Select; }
        self.close_text_window();
        match w {
            ToolWin::Align => self.align_open = true,
            ToolWin::Offset => self.offset_open = true,
            ToolWin::Array => self.array.open = true,
            ToolWin::Nest => self.nest.open = true,
            ToolWin::Corners => self.corners.open = true,
            ToolWin::Combine => self.combine_open = true,
            ToolWin::Clean => { self.clean.open = true; self.clean.msg.clear(); }
            ToolWin::Fingers => self.fingers.open = true,
            ToolWin::Box => self.boxgen.open = true,
            ToolWin::Surface => self.surface.open = true,
            ToolWin::Relief => self.reliefgen.open = true,
        }
    }

    /// Runs a tool that changes the selected shapes and shows its message, if any. True when the drawing changed, so the
    /// tool's window can close; when nothing happened it stays open for new values.
    /// The tools that change or replace the selected shapes: they leave locked ones alone.
    pub fn changes_selection(tool: &str) -> bool { matches!(tool, "corners" | "combine" | "offset" | "fingers" | "nest") }

    pub fn run_tool(&mut self, tool: &'static str, f: impl FnOnce(&mut App) -> Option<String>) -> bool {
        let before = self.doc.project.data.loops.clone();
        self.tool_note = None;
        if Self::changes_selection(tool) && self.sel_locked() {
            self.tool_note = Some((tool, tr("Some of the selected shapes are locked (their layer or drawing): unlock them first.").into()));
            return false;
        }
        let msg = f(self);
        let changed = self.doc.project.data.loops != before;
        // a result that only matters while the window is open stays in the window; a note about what was done goes to the banner
        if let Some(m) = msg { if changed { self.say(Level::Info, m); } else { self.tool_note = Some((tool, m)); } }
        changed
    }

    pub fn duplicate_selection(&mut self) {
        if self.doc.sel.is_empty() { return; }
        self.doc.hist.record_named(&self.doc.project.data, putiacnc_core::i18n::tr("Duplicate"));
        let mut new = Vec::new();
        let mut gc = shapes::GroupCopies::new(&self.doc.project.data.loops);
        let mut text_copies: std::collections::HashMap<i64, Option<i64>> = Default::default();
        for &i in &self.doc.sel {
            let mut l = self.doc.project.data.loops[i].clone();
            gc.apply(&mut l); // a copy of a group is a group of its own
            // a copy of a placed text is a text of its own (listed in the panel, editable); a copy of an imported drawing's shape is loose
            l.grp = l.grp.and_then(|g| *text_copies.entry(g).or_insert_with(|| shapes::copy_text_group(&mut self.doc.project.data, g)));
            new.push(l);
        }
        let start = self.doc.project.data.loops.len();
        self.doc.project.data.loops.extend(new);
        let src: Vec<usize> = self.doc.sel.iter().copied().collect();
        for (k, &i) in src.iter().enumerate() { shapes::tabs_copy(&mut self.doc.project.data.ops, i, start + k); }
        self.doc.sel = (start..self.doc.project.data.loops.len()).collect();
        self.touch();
    }

    /// Grows (or shrinks) the selected closed shapes by `dist` mm. With `keep` the originals stay and the
    /// results are added; otherwise a result replaces its original. Returns a note when something was skipped.
    pub fn offset_selection(&mut self, dist: f64, keep: bool) -> Option<String> {
        if self.doc.sel.is_empty() || dist.abs() < 1e-9 { return None; }
        self.doc.hist.record_named(&self.doc.project.data, putiacnc_core::i18n::tr("Offset"));
        let (mut skipped, mut vanished) = (0, 0);
        let mut added: Vec<putiacnc_core::model::LoopData> = vec![];
        let mut replaced: Vec<usize> = vec![];
        let mut removed: Vec<usize> = vec![];
        let sel: Vec<usize> = self.doc.sel.iter().copied().collect();
        for i in sel {
            let l = self.doc.project.data.loops[i].clone();
            if !l.closed() { skipped += 1; continue; }
            let res = shapes::offset_loop(&l, dist);
            if res.is_empty() { vanished += 1; continue; }
            if keep { added.extend(res); }
            else if res.len() == 1 { self.doc.project.data.loops[i] = res.into_iter().next().unwrap(); replaced.push(i); }
            else { removed.push(i); added.extend(res); }
        }
        removed.sort_unstable();
        for &i in removed.iter().rev() { self.doc.project.data.loops.remove(i); }
        shapes::tabs_after_delete(&mut self.doc.project.data.ops, &removed);
        let shift = |i: usize| i - removed.iter().filter(|&&r| r < i).count();
        let start = self.doc.project.data.loops.len();
        self.doc.project.data.loops.extend(added);
        self.doc.sel = replaced.iter().map(|&i| shift(i)).chain(start..self.doc.project.data.loops.len()).collect();
        self.touch();
        let mut notes = vec![];
        if skipped > 0 { notes.push(putiacnc_core::i18n::tr_n(skipped as u64, "{n} open shape cannot be offset", "{n} open shapes cannot be offset")); }
        if vanished > 0 { notes.push(putiacnc_core::i18n::tr_nf(vanished as u64, "{n} shape is too small to shrink by {d} mm", "{n} shapes are too small to shrink by {d} mm", &[("d", &dist.abs())])); }
        if notes.is_empty() { None } else { Some(notes.join("; ") + ".") }
    }

    /// Replaces the selected closed shapes by their union, difference, intersection or exclusion.
    /// Returns a message when nothing could be done or something was left out.
    pub fn combine_selection(&mut self, op: shapes::BoolOp, keep: bool, swap: bool) -> Option<String> {
        let idx: Vec<usize> = self.doc.sel.iter().copied().filter(|&i| self.doc.project.data.loops.get(i).is_some_and(|l| l.closed())).collect();
        let open = self.doc.sel.len() - idx.len();
        if idx.len() < 2 { return Some(tr("Select at least two closed shapes.").into()); }
        let result = { let refs: Vec<&putiacnc_core::model::LoopData> = idx.iter().map(|&i| &self.doc.project.data.loops[i]).collect(); shapes::combine(&refs, op, swap) };
        if result.is_empty() { return Some(tr("Nothing is left: the shapes do not overlap that way.").into()); }
        self.doc.hist.record_named(&self.doc.project.data, putiacnc_core::i18n::tr("Combine shapes"));
        if !keep {
            for &i in idx.iter().rev() { self.doc.project.data.loops.remove(i); }
            shapes::tabs_after_delete(&mut self.doc.project.data.ops, &idx);
        }
        let start = self.doc.project.data.loops.len();
        self.doc.project.data.loops.extend(result);
        self.doc.sel = (start..self.doc.project.data.loops.len()).collect();
        self.touch();
        if open > 0 { Some(putiacnc_core::i18n::tr_n(open as u64, "{n} open shape was left out.", "{n} open shapes were left out.")) } else { None }
    }

    /// True when a selected shape belongs to a locked imported drawing or is on a locked layer.
    pub fn sel_locked(&self) -> bool { self.doc.sel_locked() }

    /// True when this shape belongs to a locked imported drawing or is on a locked layer.
    pub fn loop_locked(&self, i: usize) -> bool { self.doc.loop_locked(i) }

    /// Mirrors the selection about its own centre, left to right or top to bottom (Modify menu).
    pub fn mirror_selection(&mut self, left_right: bool) {
        if self.doc.sel.is_empty() || self.sel_locked() { return; }
        self.rotate_mode = false;
        self.doc.hist.record_named(&self.doc.project.data, if left_right { putiacnc_core::i18n::tr("Mirror left to right") } else { putiacnc_core::i18n::tr("Mirror top to bottom") });
        let sel = self.doc.sel.clone();
        let d = &mut self.doc.project.data;
        let tabs0 = shapes::tab_positions(&d.loops, &d.ops, &sel);
        if shapes::mirror_selection(&mut d.loops, &mut d.ops, &sel, left_right, &tabs0) { self.touch(); }
    }

    /// Turns the selection by `deg` degrees (counter-clockwise is positive) about the centre of its box (Modify menu).
    pub fn rotate_selection_by(&mut self, deg: f64) {
        if self.doc.sel.is_empty() || self.sel_locked() { return; }
        let d = &self.doc.project.data;
        let Some(b) = shapes::bbox_many(self.doc.sel.iter().filter_map(|&i| d.loops.get(i))) else { return };
        self.rotate_mode = false;
        self.rot_pivot = None;
        self.doc.hist.record_named(&self.doc.project.data, putiacnc_core::i18n::tr_f("Rotate {deg}°", &[("deg", &deg)]));
        let sel = self.doc.sel.clone();
        let d = &mut self.doc.project.data;
        let tabs0 = shapes::tab_positions(&d.loops, &d.ops, &sel);
        shapes::rotate_selection(&mut d.loops, &mut d.ops, &sel, [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], deg, &tabs0);
        self.touch();
    }

    /// Shows the rotate handles and the angle field for the selection, like a double click on it (Modify menu).
    pub fn start_rotate(&mut self) {
        if self.doc.sel.is_empty() || self.sel_locked() { return; }
        self.mode = Mode::Select;
        self.rot_sel = self.doc.sel.clone();
        self.rot_pivot = None;
        self.rotate_mode = true;
    }

    pub fn nudge(&mut self, dx: f64, dy: f64) {
        if self.doc.sel.is_empty() || self.sel_locked() { return; }
        self.rotate_mode = false;
        self.doc.hist.record(&self.doc.project.data);
        for &i in &self.doc.sel { shapes::translate(&mut self.doc.project.data.loops[i], dx, dy); }
        self.touch();
    }

    /// The layer a new shape goes on (none = the first layer).
    pub fn new_shape_layer(&self) -> Option<i64> { self.doc.new_shape_layer() }
    pub fn stamp_layer(&self, ls: &mut [putiacnc_core::model::LoopData]) { self.doc.stamp_layer(ls); }
    /// A shape on a hidden layer: not drawn, not picked, not in a selection box.
    pub fn loop_hidden(&self, i: usize) -> bool { self.doc.loop_hidden(i) }
    /// The shape under a point of the drawing, hidden layers left out.
    pub fn pick_shape(&self, p: [f64; 2], tol: f64) -> Option<usize> { self.doc.pick_shape(p, tol) }

    pub fn add_loop(&mut self, mut l: putiacnc_core::model::LoopData) {
        self.doc.hist.record(&self.doc.project.data);
        l.lay = self.new_shape_layer();
        self.doc.project.data.loops.push(l);
        self.doc.sel.clear();
        // drawing a shape hands control back to the select tool
        self.mode = Mode::Select;
        self.poly.clear();
        self.doc.sel.insert(self.doc.project.data.loops.len() - 1);
        self.touch();
    }

    /// The object snap point near `p`, if object snap is on and one is close.
    pub fn object_snap(&self, p: [f64; 2]) -> Option<crate::osnap::Hit> {
        if !self.osnap_on { return None; }
        let st = &self.doc.project.data.stock;
        crate::osnap::find(&self.doc.project.data.loops, &self.snap_skip, (st.w, st.h), p, self.snap_tol_mm)
    }

    pub fn snap(&self, p: [f64; 2]) -> [f64; 2] {
        if let Some(h) = self.object_snap(p) { return h.p; }
        self.grid_snap(p)
    }

    pub fn grid_snap(&self, p: [f64; 2]) -> [f64; 2] {
        if self.snap_on && self.snap_mm > 1e-6 {
            [(p[0] / self.snap_mm).round() * self.snap_mm, (p[1] / self.snap_mm).round() * self.snap_mm]
        } else { p }
    }
}

/// The grid size every project starts with: 1 mm, or 1/32 in in inch mode.
const GRID_MM: f64 = 1.0;
const GRID_IN_MM: f64 = 25.4 / 32.0;

impl App {
    /// A grid size nobody has changed follows the display units: 1 mm in millimetres, 1/32 in in inches. A size the user chose is kept.
    pub fn sync_grid_units(&mut self) {
        if self.grid_units_in == Some(self.disp_in) { return; }
        let was_in = self.grid_units_in.unwrap_or(false);
        self.grid_units_in = Some(self.disp_in);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        if self.disp_in && near(self.snap_mm, GRID_MM) { self.snap_mm = GRID_IN_MM; }
        else if !self.disp_in && was_in && near(self.snap_mm, GRID_IN_MM) { self.snap_mm = GRID_MM; }
    }
}

#[cfg(test)]
mod grid_unit_tests {
    use super::*;

    #[test]
    fn the_default_grid_follows_the_display_units() {
        let mut a = App::new(None);
        a.disp_in = false;
        a.grid_units_in = None;
        a.snap_mm = 1.0;
        a.sync_grid_units();
        assert_eq!(a.snap_mm, 1.0);
        a.disp_in = true;
        a.sync_grid_units();
        assert!((a.snap_mm - 25.4 / 32.0).abs() < 1e-9);
        a.disp_in = false;
        a.sync_grid_units();
        assert_eq!(a.snap_mm, 1.0);
        // a size the user chose stays
        a.snap_mm = 5.0;
        a.disp_in = true;
        a.sync_grid_units();
        assert_eq!(a.snap_mm, 5.0);
    }
}

#[cfg(test)]
mod duplicate_tests {
    use super::*;
    #[test]
    fn duplicate_stays_in_place_and_selects_only_the_copy() {
        let mut a = App::new(None);
        a.doc.project.data.loops = vec![shapes::new_rect([10.0,20.0], [30.0,60.0], 0.0, 0)];
        a.doc.sel = [0].into_iter().collect();
        a.duplicate_selection();
        assert_eq!(a.doc.project.data.loops[0].pts, a.doc.project.data.loops[1].pts);
        assert_eq!(a.doc.sel, [1].into_iter().collect());
        a.nudge(5.0,0.0);
        assert_eq!(shapes::bbox(&a.doc.project.data.loops[0]).unwrap()[0], 10.0);
        assert_eq!(shapes::bbox(&a.doc.project.data.loops[1]).unwrap()[0], 15.0);
    }
}
