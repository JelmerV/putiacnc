//! The open project document: file path, project data, undo/redo history, selection, save state,
//! and edit-keyed memos.
//!
//! `Document` intentionally depends only on `putiacnc_core` and `std` (no `eframe`/`egui` types)
//! so project edits can be reasoned about and tested independently of UI state.

use putiacnc_core::history::History;
use putiacnc_core::model::{LoopData, ProjectData, ProjectFile};
use putiacnc_core::shapes;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Cached summary of the current selection, keyed by `(edit_ver, sel)`.
#[derive(Default, Clone)]
pub struct SelInfo {
    pub bbox: Option<[f64; 4]>,
    pub handles_apply: bool,
    pub locked: bool,
    pub hidden: Vec<u64>,
    pub obj_count: usize,
    pub valid_sel_count: usize,
    /// When the selection is a single object, its shape ids and fallback display label.
    pub single_unit: Option<(Vec<u64>, String)>,
}

/// Key for `sel_memo`: compares `(edit_ver, sel)` by borrowing without allocating on cache hits.
#[derive(Clone, PartialEq, Eq)]
pub struct SelKey {
    pub edit_ver: u64,
    pub sel: BTreeSet<u64>,
}

impl PartialEq<(u64, &BTreeSet<u64>)> for SelKey {
    fn eq(&self, other: &(u64, &BTreeSet<u64>)) -> bool {
        self.edit_ver == other.0 && &self.sel == other.1
    }
}

/// Whether `l` is locked, by its own flag or by its group's.
fn loop_locked_ref_in(d: &ProjectData, l: &LoopData) -> bool {
    d.shape_locked(l) || l.grp.is_some_and(|g| d.groups.iter().any(|x| x.id == g && x.locked))
}

/// Whether shape `id` is locked, by its own flag or by its group's. Free rather than a `Document` method so that
/// [`Document::sel_info`] can call it from a closure that must not borrow the document the memo lives in.
fn loop_locked_in(d: &ProjectData, id: u64) -> bool {
    d.loops.iter().find(|l| l.id == id).is_some_and(|l| loop_locked_ref_in(d, l))
}

/// Whether shape `id` sits on a hidden layer (not drawn, not picked, not in a selection box).
fn loop_hidden_in(d: &ProjectData, id: u64) -> bool {
    d.loops.iter().find(|l| l.id == id).is_some_and(|l| d.shape_hidden(l))
}

/// Pure document state owned by [`crate::app::App`].
pub struct Document {
    pub path: String,
    pub project: ProjectFile,
    pub hist: History,
    pub sel: BTreeSet<u64>,
    /// The project has unsaved changes. Private so that it cannot be set apart from `edit_ver`: read it with
    /// [`Document::dirty`] and set it with [`Document::set_dirty`] / [`Document::mark_edited`].
    modified: bool,
    /// The project as it was when it was last opened or saved, to compare the design with (`compareui.rs`); `None` for one never saved.
    pub saved_data: Option<ProjectData>,
    /// Monotonic counter incremented whenever `project.data` changes (edits, undo/redo, open, new).
    pub edit_ver: u64,
    /// Lazily captured `Arc<ProjectData>` snapshot for the current `edit_ver` (avoids per-frame clones).
    pub edit_snap: Option<(u64, Arc<ProjectData>)>,
    pub sel_memo: crate::memo::Memo<SelKey, Arc<SelInfo>>,
    pub obj_count_memo: crate::memo::Memo<u64, usize>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        Self {
            path: String::new(),
            project: shapes::blank_project(),
            hist: History::default(),
            sel: BTreeSet::new(),
            modified: false,
            saved_data: None,
            edit_ver: 0,
            edit_snap: None,
            sel_memo: Default::default(),
            obj_count_memo: Default::default(),
        }
    }

    /// Records that `project.data` changed (invalidating edit-keyed UI caches).
    pub fn bump_edit_ver(&mut self) {
        self.edit_ver = self.edit_ver.wrapping_add(1);
        self.edit_snap = None;
    }

    /// Marks the document edited (`edit_ver` incremented and `modified` set).
    pub fn mark_edited(&mut self) {
        self.bump_edit_ver();
        self.modified = true;
    }

    /// Whether the project has unsaved changes.
    pub fn dirty(&self) -> bool {
        self.modified
    }

    /// Sets the unsaved-changes flag **and** invalidates the edit-keyed caches (`edit_ver`), because the flag is only ever
    /// changed together with `project.data`. Every callsite that used to write `doc.modified` directly goes through here.
    pub fn set_dirty(&mut self, dirty: bool) {
        self.bump_edit_ver();
        self.modified = dirty;
    }

    /// Forgets unsaved changes without pretending the data changed (opening, saving, or undoing the change): the caller has
    /// already reset or captured `project.data`, so the caches must not be invalidated again.
    pub fn clear_dirty(&mut self) {
        self.modified = false;
    }

    /// Records that `project.data` changed while the unsaved-changes flag is decided by the caller (a startup migration, a
    /// machine list that the project follows). The edit-keyed caches must still be invalidated.
    pub fn note_data_changed(&mut self) {
        self.bump_edit_ver();
    }

    /// Restores the dirty flag, `edit_ver`, and cached snapshot after a scratch run (such as a tool preview) that puts
    /// `project.data` back unchanged, so previewing does not invalidate edit-keyed caches.
    pub fn restore_dirty_state(&mut self, dirty: bool, edit_ver: u64, edit_snap: Option<(u64, Arc<ProjectData>)>) {
        self.modified = dirty;
        self.edit_ver = edit_ver;
        self.edit_snap = edit_snap;
    }

    /// Returns a shared snapshot of `project.data` for the current `edit_ver`, cloning at most once per edit.
    pub fn edit_snapshot(&mut self) -> Arc<ProjectData> {
        if let Some((ver, snap)) = &self.edit_snap {
            if *ver == self.edit_ver {
                return Arc::clone(snap);
            }
        }
        let snap = Arc::new(self.project.data.clone());
        self.edit_snap = Some((self.edit_ver, Arc::clone(&snap)));
        snap
    }

    /// True when a selected shape belongs to a locked imported drawing or is on a locked layer.
    pub fn sel_locked(&self) -> bool {
        if self.sel.is_empty() { return false; }
        let d = &self.project.data;
        d.loops.iter().filter(|l| self.sel.contains(&l.id)).any(|l| {
            d.shape_locked(l) || l.grp.is_some_and(|g| d.groups.iter().any(|x| x.id == g && x.locked))
        })
    }

    /// True when this shape belongs to a locked imported drawing or is on a locked layer.
    pub fn loop_locked(&self, id: u64) -> bool {
        loop_locked_in(&self.project.data, id)
    }

    /// True when shape `l` belongs to a locked imported drawing or is on a locked layer.
    pub fn loop_locked_ref(&self, l: &LoopData) -> bool {
        loop_locked_ref_in(&self.project.data, l)
    }

    /// A shape on a hidden layer: not drawn, not picked, not in a selection box.
    pub fn loop_hidden(&self, id: u64) -> bool {
        loop_hidden_in(&self.project.data, id)
    }

    /// The layer a new shape goes on (none = the first layer).
    pub fn new_shape_layer(&self) -> Option<i64> {
        let d = &self.project.data;
        (d.active_layer != 0 && d.layers.iter().any(|l| l.id == d.active_layer)).then_some(d.active_layer)
    }

    pub fn stamp_layer(&self, ls: &mut [LoopData]) {
        let lay = self.new_shape_layer();
        for l in ls {
            l.lay = lay;
        }
    }

    /// The shape under a point of the drawing, hidden layers left out.
    pub fn pick_shape(&self, p: [f64; 2], tol: f64) -> Option<u64> {
        let d = &self.project.data;
        shapes::pick_where(&d.loops, p, tol, |l| !d.shape_hidden(l)).and_then(|i| d.loops.get(i)).map(|l| l.id)
    }

    /// Shape ids belonging to the same text or user group as `seed`.
    pub fn unit_of(&self, seed: &[u64]) -> Vec<u64> {
        putiacnc_core::selection::unit_of(&self.project.data, seed)
    }

    /// All shapes belonging to the same unit (text or group) as shape `id`.
    pub fn text_siblings(&self, id: u64) -> Vec<u64> {
        self.unit_of(&[id])
    }

    /// Cached properties of the current selection, recomputed only when `edit_ver` or `sel` changes.
    pub fn sel_info(&mut self) -> Arc<SelInfo> {
        // the memo is a plain field, so it is borrowed mutably here: the key and the closure must therefore name
        // the other fields directly (`sel`, `data`) instead of reaching for `self`, which would alias the memo.
        let (edit_ver, sel, data) = (self.edit_ver, &self.sel, &self.project.data);
        let key = (edit_ver, sel);
        Arc::clone(self.sel_memo.get_by(
            &key,
            |(v, s)| SelKey { edit_ver: *v, sel: (*s).clone() },
            || {
                if sel.is_empty() {
                    return Arc::new(SelInfo::default());
                }
                let picked: Vec<&LoopData> = data.loops.iter().filter(|l| sel.contains(&l.id)).collect();
                let valid_sel_count = picked.len();
                let bbox = shapes::bbox_many(picked.iter().copied());
                let locked = picked.iter().any(|l| loop_locked_ref_in(data, l));
                let handles_apply = !locked && picked.iter().any(|l| !shapes::is_point(l));
                let hidden: Vec<u64> = picked.iter().filter(|l| data.shape_hidden(l)).map(|l| l.id).collect();
                let obj_count = ProjectData::object_count(picked.iter().copied());
                let single_unit = if obj_count == 1 {
                    let sel_vec: Vec<u64> = sel.iter().copied().collect();
                    let unit = putiacnc_core::selection::unit_of(data, &sel_vec);
                    if unit.len() == sel.len() && putiacnc_core::selection::unit_count(data, sel) == 1 {
                        let row = putiacnc_core::objects::rows(data).into_iter().find(|r| r.shapes == unit);
                        let fallback = row.as_ref().map_or_else(String::new, |r| {
                            if r.named { String::new() } else { r.label.clone() }
                        });
                        Some((unit, fallback))
                    } else {
                        None
                    }
                } else {
                    None
                };
                Arc::new(SelInfo { bbox, handles_apply, locked, hidden, obj_count, valid_sel_count, single_unit })
            },
        ))
    }

    /// Cached total number of objects in `project.data.loops`, keyed by `edit_ver`.
    pub fn total_object_count(&mut self) -> usize {
        *self.obj_count_memo.get(self.edit_ver, || ProjectData::object_count(&self.project.data.loops))
    }
}

#[cfg(test)]
mod dirty_tracking_tests {
    use super::*;

    #[test]
    fn setting_the_dirty_flag_always_bumps_the_edit_version() {
        let mut d = Document::new();
        let v0 = d.edit_ver;
        d.set_dirty(true);
        assert!(d.dirty());
        assert_ne!(d.edit_ver, v0, "set_dirty must invalidate the edit-keyed caches");
        let v1 = d.edit_ver;
        d.set_dirty(false);
        assert!(!d.dirty());
        assert_ne!(d.edit_ver, v1, "clearing it with a data change still invalidates");
        // the cache-invalidating snapshot follows the version
        let v2 = d.edit_ver;
        d.note_data_changed();
        assert!(d.edit_ver > v2 && !d.dirty(), "a data change the caller reports does not touch the flag");
    }

    #[test]
    fn clearing_the_flag_without_a_data_change_keeps_the_edit_version() {
        let mut d = Document::new();
        d.set_dirty(true);
        let v = d.edit_ver;
        d.clear_dirty();
        assert!(!d.dirty());
        assert_eq!(d.edit_ver, v, "saving or opening does not pretend the data changed again");
    }
}

#[cfg(test)]
mod memo_no_refcell_tests {
    use crate::app::App;

    /// Finding 1d: the selection/timing/stale memos were wrapped in `RefCell` so they could be read through `&self`,
    /// which paid a runtime borrow check to buy exclusivity the callers already had. They are plain fields now and
    /// the readers take `&mut self`; the caching behaviour must be unchanged.
    #[test]
    fn sel_info_reuses_its_cache_and_recomputes_after_an_edit() {
        let mut a = App::new(None);
        a.open(&format!("{}/../tests/data/two_ops_toolchange.project.json", env!("CARGO_MANIFEST_DIR")));
        a.doc.sel = [0].into_iter().collect();

        let first = a.sel_info();
        let again = a.sel_info();
        assert!(std::sync::Arc::ptr_eq(&first, &again), "an unchanged key must reuse the memoized Arc");

        a.touch();
        let after = a.sel_info();
        assert!(!std::sync::Arc::ptr_eq(&first, &after), "a new edit_ver must recompute");
        assert_eq!(after.obj_count, first.obj_count, "the same selection, so the same answer");
    }

    /// The object count is keyed on `edit_ver` alone, like `sel_info`.
    #[test]
    fn the_object_count_is_memoized_per_edit_version() {
        let mut a = App::new(None);
        a.open(&format!("{}/../tests/data/two_ops_toolchange.project.json", env!("CARGO_MANIFEST_DIR")));
        let n = a.total_object_count();
        assert_eq!(a.total_object_count(), n);
        a.doc.project.data.loops.clear();
        a.touch();
        assert_eq!(a.total_object_count(), 0, "an edit invalidates the count");
    }
}
