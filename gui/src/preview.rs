//! Previews for the tools that change the drawing: the tool is run for real on a scratch copy, what it would change is kept as a
//! "ghost" drawn over the canvas, and everything is put back. Applying then does exactly what the ghost showed.
use crate::app::App;
use putiacnc_core::model::LoopData;
use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};

/// Drawings with more shapes than this get no preview: comparing before and after would make typing sluggish.
const MAX_SHAPES: usize = 2000;

#[derive(Default)]
pub struct Ghost {
    /// Which tool the ghost belongs to ("" when there is none).
    pub owner: &'static str,
    key: u64,
    /// What the tool would add or change.
    pub loops: Vec<LoopData>,
    /// Shapes of the drawing the tool would replace or remove: drawn faded while the ghost shows.
    pub hide: BTreeSet<usize>,
    /// What the tool says about the result (shapes too small, nothing to do...).
    pub note: Option<String>,
}

impl Ghost {
    pub fn clear(&mut self) { *self = Ghost::default(); }
    pub fn clear_if(&mut self, owner: &str) { if self.owner == owner { self.clear(); } }
    pub fn note_of(&self, owner: &str) -> Option<&str> { if self.owner == owner { self.note.as_deref() } else { None } }
}

impl App {
    /// Shows what `run` (a tool's real apply) would do. `params` are the tool's settings: the preview is redone when they, the
    /// selection or the selected shapes change, and left alone otherwise.
    pub fn preview(&mut self, owner: &'static str, params: &[u64], run: impl FnOnce(&mut App) -> Option<String>) {
        if !self.canvas.preview_on { self.canvas.ghost.clear_if(owner); return; }
        // locked shapes are not changed, so there is nothing to show
        if App::changes_selection(owner) && self.sel_locked() { self.canvas.ghost.clear_if(owner); return; }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        owner.hash(&mut h);
        params.hash(&mut h);
        self.doc.project.data.loops.len().hash(&mut h);
        for &id in &self.doc.sel {
            id.hash(&mut h);
            if let Some(l) = self.doc.project.data.loops.iter().find(|l| l.id == id) { l.pts.hash(&mut h); l.c.hash(&mut h); }
        }
        let key = h.finish();
        if self.canvas.ghost.owner == owner && self.canvas.ghost.key == key { return; }
        if self.doc.project.data.loops.len() > MAX_SHAPES {
            self.canvas.ghost = Ghost { owner, key, note: Some(putiacnc_core::i18n::tr("Too many shapes for a preview.").into()), ..Default::default() };
            return;
        }
        // run the tool on a scratch copy and put everything it touches back afterwards
        let before = self.doc.project.data.clone();
        let (sel, modified, edit_ver, edit_snap, gen_pending, note, error) = (
            self.doc.sel.clone(),
            self.doc.dirty(),
            self.doc.edit_ver,
            self.doc.edit_snap.clone(),
            self.tp.state.gen_pending,
            self.ui.note.clone(),
            (self.ui.error.clone(), self.ui.banner_level.clone()),
        );
        let hist = std::mem::take(&mut self.doc.hist);
        let msg = run(self);
        let after = std::mem::replace(&mut self.doc.project.data, before);
        self.doc.hist = hist;
        self.doc.sel = sel;
        self.doc.restore_dirty_state(modified, edit_ver, edit_snap);
        self.tp.state.gen_pending = gen_pending; self.ui.note = note; (self.ui.error, self.ui.banner_level) = error;
        // what changed: shapes only in the result are the ghost, shapes only in the drawing are faded
        let orig_len = self.doc.project.data.loops.len();
        let before_exp = putiacnc_core::arrays::expand(&self.doc.project.data);
        let after_exp = putiacnc_core::arrays::expand(&after);
        let mut used = vec![false; after_exp.loops.len()];
        let mut hide = BTreeSet::new();
        for (i, l) in before_exp.loops.iter().enumerate() {
            match after_exp.loops.iter().enumerate().position(|(k, a)| !used[k] && a == l) {
                Some(k) => used[k] = true,
                None if i < orig_len => { hide.insert(i); }
                None => {}
            }
        }
        let loops: Vec<LoopData> = after_exp.into_owned().loops.into_iter().zip(used).filter(|(_, u)| !*u).map(|(l, _)| l).collect();
        self.canvas.ghost = Ghost { owner, key, loops, hide, note: msg };
    }
}

pub fn bits(v: f64) -> u64 { v.to_bits() }

#[cfg(test)]
mod tests {
    use super::*;
    use putiacnc_core::shapes;

    #[test]
    fn a_preview_shows_the_result_and_leaves_the_project_alone() {
        let mut a = App::new(None);
        a.doc.project.data.loops.clear();
        a.doc.project.data.loops.push(shapes::new_poly(&[[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0]], true, 0).unwrap());
        a.doc.sel = [0].into_iter().collect();
        a.tools.array.cols = 3.0;
        let (before, undo, modified, edit_ver) = (a.doc.project.data.clone(), a.doc.hist.undo.len(), a.doc.dirty(), a.doc.edit_ver);
        a.preview("array", &[3], |x| x.array_selection());
        assert_eq!(a.canvas.ghost.loops.len(), 2, "two more copies are shown");
        assert!(a.canvas.ghost.hide.is_empty(), "an array keeps its originals");
        assert!(a.doc.project.data == before, "the drawing is untouched");
        assert_eq!(a.doc.hist.undo.len(), undo, "nothing to undo");
        assert_eq!(a.doc.dirty(), modified);
        assert_eq!(a.doc.edit_ver, edit_ver, "a preview must not invalidate edit-keyed caches");
        assert_eq!(a.doc.sel.len(), 1);
        // a tool that replaces the shape fades the original
        a.preview("corners", &[1], |x| x.corner_selection(shapes::CornerKind::Chamfer, 2.0));
        assert_eq!(a.canvas.ghost.hide.len(), 1);
        assert_eq!(a.canvas.ghost.loops.len(), 1);
        assert_eq!(a.doc.edit_ver, edit_ver, "a replacing preview must also keep edit_ver unchanged");
        // switched off: no ghost
        a.canvas.preview_on = false;
        a.preview("corners", &[2], |x| x.corner_selection(shapes::CornerKind::Chamfer, 2.0));
        assert!(a.canvas.ghost.loops.is_empty());
    }
}
