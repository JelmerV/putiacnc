//! Undo and redo: snapshots of the project, each tagged with the part of it the edit touched, so the toolbar can step
//! back through drawing changes only while the Edit menu steps back through everything.
use crate::backdrop::Backdrop;
use crate::model::{Clamp, GridArray, Job, Layer, LoopData, Machine, Operation, ProjectData, Relief, ShapeGroup, Stock, Tool};

/// Which part of the project an edit touched.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Drawing, Project, Both }

/// What an undo or redo command works on: the drawing (the shapes) only, or every change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope { Drawing, All }

impl Kind {
    fn matches(self, s: Scope) -> bool { s == Scope::All || self != Kind::Project }
}

pub struct Entry {
    /// The project as it was before the edit (undo) or after it (redo).
    pub snap: ProjectData,
    /// Worked out once the edit is finished; `None` while it may still be going on.
    pub kind: Option<Kind>,
    /// What the step did, as the history shows it ("Resize rectangle"): given by the command that made it, or worked out from the
    /// change itself when the step is classified (`changes::label`). It goes with the step to the redo list and back.
    pub label: Option<String>,
}

/// The drawing: the shapes, their groups, the layers (and which one is active) and the live arrays.
type Drawing<'a> = (&'a Vec<LoopData>, &'a Vec<ShapeGroup>, &'a Vec<Layer>, &'a i64, &'a Vec<GridArray>);
/// The rest of the project: stock, job, machine, operations, cutters, clamps, backdrop, 3D model, notes and the operation ids.
type Rest<'a> = (&'a Stock, &'a Job, &'a Option<Machine>, &'a Vec<Operation>, &'a Vec<Tool>, &'a Vec<Clamp>, &'a Option<Backdrop>, &'a Option<Relief>, &'a String, &'a i64, &'a i64);

/// The project taken apart into the two parts an edit can touch. Every field is named (no `..`), so a new field of `ProjectData` does
/// not compile until it is placed here, and in `restore`. The G-code and the operations the 3D preview hides are in neither part:
/// changing them is not an undo step of its own.
fn parts(d: &ProjectData) -> (Drawing<'_>, Rest<'_>) {
    let ProjectData { loops, groups, layers, active_layer, arrays, stock, job, machine, ops, tools, clamps, backdrop, relief, notes, act, oid, gcode: _, hidden_ops: _ } = d;
    ((loops, groups, layers, active_layer, arrays), (stock, job, machine, ops, tools, clamps, backdrop, relief, notes, act, oid))
}

fn drawing_eq(a: &ProjectData, b: &ProjectData) -> bool { parts(a).0 == parts(b).0 }
fn rest_eq(a: &ProjectData, b: &ProjectData) -> bool { parts(a).1 == parts(b).1 }

/// Undo/redo as whole-project snapshots (projects are small, this is simple and robust). Each edit is
/// classified as a change to the drawing, to the rest of the project, or both, so that the toolbar can
/// undo drawing edits only while the Edit menu and Ctrl+Z undo every change.
#[derive(Default)]
pub struct History {
    pub undo: Vec<Entry>,
    pub redo: Vec<Entry>,
    /// True while a continuous edit (a drag or a text edit) has already been recorded.
    pub open: bool,
}

impl History {
    pub fn record(&mut self, d: &ProjectData) { self.push(d.clone()); }
    /// Record a snapshot taken before an edit.
    pub fn push(&mut self, before: ProjectData) {
        self.undo.push(Entry { snap: before, kind: None, label: None });
        if self.undo.len() > 60 { self.undo.remove(0); }
    }
    /// Record a snapshot taken before an edit, with the name the command gives it.
    pub fn push_named(&mut self, before: ProjectData, label: impl Into<String>) {
        self.push(before);
        if let Some(e) = self.undo.last_mut() { e.label = Some(label.into()); }
    }
    pub fn record_named(&mut self, d: &ProjectData, label: impl Into<String>) { self.push_named(d.clone(), label); }
    /// Names the last step, if it has no name yet (a command that recorded its snapshot through a helper names it afterwards).
    pub fn name_last(&mut self, label: impl Into<String>) {
        if let Some(e) = self.undo.last_mut().filter(|e| e.label.is_none()) { e.label = Some(label.into()); }
    }
    /// Record once per continuous edit gesture.
    pub fn record_once(&mut self, d: &ProjectData) {
        if !self.open { self.record(d); self.open = true; }
    }

    /// Work out what each recorded edit changed by comparing it with the state after it. Edits that
    /// changed nothing are dropped, and a new edit forgets the redo steps of the same scope.
    pub fn classify(&mut self, cur: &ProjectData) {
        if self.undo.iter().all(|e| e.kind.is_some()) { return; }
        let n = self.undo.len();
        let mut drop = vec![];
        for i in 0..n {
            if self.undo[i].kind.is_some() { continue; }
            let after = if i + 1 < n { &self.undo[i + 1].snap } else { cur };
            let before = &self.undo[i].snap;
            let (d, p) = (!drawing_eq(before, after), !rest_eq(before, after));
            let label = (self.undo[i].label.is_none() && (d || p)).then(|| crate::changes::label(before, after));
            match (d, p) {
                (false, false) => drop.push(i),
                (true, false) => self.undo[i].kind = Some(Kind::Drawing),
                (false, true) => self.undo[i].kind = Some(Kind::Project),
                (true, true) => self.undo[i].kind = Some(Kind::Both),
            }
            if label.is_some() { self.undo[i].label = label; }
            if let Some(k) = self.undo[i].kind {
                self.redo.retain(|r| match k { Kind::Both => false, Kind::Drawing => r.kind == Some(Kind::Project), Kind::Project => r.kind == Some(Kind::Drawing) });
            }
        }
        for i in drop.into_iter().rev() { self.undo.remove(i); }
    }

    /// One undo (`undo`) or redo step of the given scope on `cur`: puts back the part of the project that the step's edit
    /// touched and records the state it replaced on the opposite list. False when there was nothing to step to.
    pub fn step(&mut self, cur: &mut ProjectData, s: Scope, undo: bool) -> bool {
        self.classify(cur);
        let list = if undo { &mut self.undo } else { &mut self.redo };
        let Some(i) = Self::find(list, s) else { return false };
        let e = list.remove(i);
        let mut kind = e.kind.unwrap_or(Kind::Both);
        // the toolbar leaves the stock, operations and the rest alone: of a step that changed both, it takes back the drawing half, and
        // the other half stays in the list for the Edit menu (taking the whole step would put a stale project back at the next undo)
        if s == Scope::Drawing && kind == Kind::Both {
            list.insert(i, Entry { snap: e.snap.clone(), kind: Some(Kind::Project), label: e.label.clone() });
            kind = Kind::Drawing;
        }
        let before = cur.clone();
        restore(cur, e.snap, kind);
        let other = if undo { &mut self.redo } else { &mut self.undo };
        other.push(Entry { snap: before, kind: Some(kind), label: e.label });
        true
    }

    /// The name of undo step `i` (an index into `undo`), worked out now if the step is still open. `cur` is the project as it is.
    pub fn undo_label(&self, i: usize, cur: &ProjectData) -> String {
        let Some(e) = self.undo.get(i) else { return String::new() };
        if let Some(l) = &e.label { return l.clone(); }
        let after = self.undo.get(i + 1).map_or(cur, |n| &n.snap);
        crate::changes::label(&e.snap, after)
    }
    /// The name of redo step `i` (an index into `redo`).
    pub fn redo_label(&self, i: usize) -> String { self.redo.get(i).and_then(|e| e.label.clone()).unwrap_or_default() }

    /// The name of the step the next undo (or redo) of this scope would take back, if there is one.
    pub fn next_label(&self, cur: &ProjectData, s: Scope, undo: bool) -> Option<String> {
        if undo { Self::find(&self.undo, s).map(|i| self.undo_label(i, cur)) } else { Self::find(&self.redo, s).map(|i| self.redo_label(i)) }
    }

    pub fn find(list: &[Entry], s: Scope) -> Option<usize> { list.iter().rposition(|e| e.kind.is_none_or(|k| k.matches(s))) }
    pub fn can_undo(&self, s: Scope) -> bool { Self::find(&self.undo, s).is_some() }
    pub fn can_redo(&self, s: Scope) -> bool { Self::find(&self.redo, s).is_some() }
}

/// Put back the part of `snap` that an edit of this kind changed; the other part stays as it is in `cur`. The parts are the ones
/// `parts` compares. Every field is named (no `..`), so a new field of `ProjectData` does not compile until it is placed.
pub fn restore(cur: &mut ProjectData, snap: ProjectData, kind: Kind) {
    let ProjectData { loops, groups, layers, active_layer, arrays, stock, job, machine, ops, tools, clamps, backdrop, relief, notes, act, oid, gcode, hidden_ops } = snap;
    if kind != Kind::Project {
        cur.loops = loops; cur.groups = groups; cur.layers = layers; cur.active_layer = active_layer; cur.arrays = arrays;
    }
    if kind != Kind::Drawing {
        cur.stock = stock; cur.job = job; cur.machine = machine; cur.ops = ops; cur.tools = tools; cur.clamps = clamps;
        cur.backdrop = backdrop; cur.relief = relief; cur.notes = notes; cur.act = act; cur.oid = oid;
        // not compared, but they go back with the operations they belong to, as they always have
        cur.gcode = gcode; cur.hidden_ops = hidden_ops;
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::{arrays, shapes};

    fn project_with_a_circle() -> ProjectData {
        let mut d = shapes::blank_project().data;
        d.loops.clear();
        d.loops.push(shapes::new_circle([20.0, 20.0], 5.0, 0));
        d
    }

    /// One edit for every field the history compares, each changing only that field, with the part of the project it belongs to.
    fn one_field_edits() -> Vec<(&'static str, Kind, fn(&mut ProjectData))> {
        vec![
            ("loops", Kind::Drawing, |d| d.loops.push(shapes::new_circle([50.0, 20.0], 5.0, 0))),
            ("groups", Kind::Drawing, |d| d.groups.push(ShapeGroup { id: 1, name: "logo.svg".into(), locked: false, text: None })),
            ("layers", Kind::Drawing, |d| { d.add_layer("Cut"); }),
            ("active_layer", Kind::Drawing, |d| d.active_layer = 1),
            ("arrays", Kind::Drawing, |d| d.arrays.push(GridArray { id: 1, ..GridArray::default() })),
            ("stock", Kind::Project, |d| d.stock.w += 10.0),
            ("job", Kind::Project, |d| d.job.safe += 1.0),
            ("machine", Kind::Project, |d| d.machine = Some(Machine::default())),
            ("ops", Kind::Project, |d| { let p = shapes::default_op_params(&d.tools[0].id); d.ops.push(Operation { id: 1, name: String::new(), p }); }),
            ("tools", Kind::Project, |d| d.tools[0].dia += 1.0),
            ("clamps", Kind::Project, |d| d.clamps.push(Clamp { x: 0.0, y: 0.0, w: 10.0, h: 10.0, height: 20.0 })),
            ("backdrop", Kind::Project, |d| d.backdrop = Some(Backdrop { name: "photo.png".into(), x: 0.0, y: 0.0, w: 100.0, aspect: 0.5, opacity: 0.4, visible: true, locked: false, img: "".into() })),
            ("relief", Kind::Project, |d| d.relief = Some(Relief { name: "model.stl".into(), nx: 1, ny: 1, res: 1.0, zmax: 1.0, hm: String::new(), x: 0.0, y: 0.0, scale: 1.0, edge: false })),
            ("notes", Kind::Project, |d| d.notes = "Use the 6 mm cutter".into()),
            ("act", Kind::Project, |d| d.act = 7),
            ("oid", Kind::Project, |d| d.oid = 7),
        ]
    }

    #[test]
    fn an_edit_of_any_one_compared_field_is_one_undo_step_and_undoing_it_puts_the_old_value_back() {
        for (name, kind, edit) in one_field_edits() {
            let mut d = project_with_a_circle();
            let old = d.clone();
            let mut h = History::default();
            h.record(&d);
            edit(&mut d);
            assert_ne!(d, old, "{name}: the edit changes the project");
            let new = d.clone();
            h.classify(&d);
            assert_eq!(h.undo.len(), 1, "{name}: one undo step");
            assert_eq!(h.undo[0].kind, Some(kind), "{name}: the part it belongs to");
            assert_eq!(h.can_undo(Scope::Drawing), kind == Kind::Drawing, "{name}: the toolbar undoes drawing edits only");
            let s = if kind == Kind::Drawing { Scope::Drawing } else { Scope::All };
            assert!(h.step(&mut d, s, true), "{name}: undone");
            assert_eq!(d, old, "{name}: the undo puts the old value back");
            assert!(h.step(&mut d, s, false), "{name}: redone");
            assert_eq!(d, new, "{name}: the redo puts the new value back");
        }
    }

    #[test]
    fn restore_puts_back_the_part_of_its_kind_and_keeps_the_other_part_as_it_is() {
        let edits = one_field_edits();
        let cur = project_with_a_circle();
        let mut snap = cur.clone();
        for (_, _, edit) in &edits { edit(&mut snap); }
        snap.gcode = "G0 X0\n".into();
        snap.hidden_ops = vec![1];
        for kind in [Kind::Drawing, Kind::Project, Kind::Both] {
            let mut want = cur.clone();
            for (_, part, edit) in &edits { if kind == Kind::Both || kind == *part { edit(&mut want); } }
            // not compared, but they go back with the operations
            if kind != Kind::Drawing { want.gcode = snap.gcode.clone(); want.hidden_ops = snap.hidden_ops.clone(); }
            let mut d = cur.clone();
            restore(&mut d, snap.clone(), kind);
            assert_eq!(d, want, "{kind:?}");
        }
    }

    #[test]
    fn undoing_a_drawing_step_that_changed_shapes_and_layers_puts_both_back() {
        let mut d = project_with_a_circle();
        let old = d.clone();
        let mut h = History::default();
        h.record(&d);
        let id = d.add_layer("Engrave");
        d.active_layer = id;
        d.loops.push(LoopData { lay: Some(id), ..shapes::new_circle([50.0, 20.0], 5.0, 0) });
        arrays::create(&mut d, &[1], GridArray::default());
        h.classify(&d);
        assert_eq!(h.undo[0].kind, Some(Kind::Drawing));
        assert!(h.step(&mut d, Scope::Drawing, true));
        assert_eq!(d, old, "shapes, layers, the active layer and the array all go back");
    }

    #[test]
    fn the_toolbar_takes_back_the_whole_drawing_half_of_a_step_that_changed_both() {
        let mut d = project_with_a_circle();
        let old = d.clone();
        let mut h = History::default();
        h.record(&d);
        let id = d.add_layer("Engrave");
        d.loops[0].lay = Some(id);
        d.stock.w += 10.0;
        let w = d.stock.w;
        h.classify(&d);
        assert_eq!(h.undo[0].kind, Some(Kind::Both));
        assert!(h.step(&mut d, Scope::Drawing, true));
        assert_eq!((&d.loops, &d.layers), (&old.loops, &old.layers), "the shape and the layer go back");
        assert_eq!(d.stock.w, w, "the stock change stays for the Edit menu");
        assert!(h.step(&mut d, Scope::All, true));
        assert_eq!(d, old);
    }

    #[test]
    fn the_drawing_scope_skips_project_changes_and_the_all_scope_does_not() {
        let mut d = project_with_a_circle();
        let mut h = History::default();
        h.record(&d);
        d.loops.push(shapes::new_circle([50.0, 20.0], 5.0, 0)); // a drawing edit
        h.record(&d);
        d.stock.w += 10.0; // then a project edit
        let w = d.stock.w;
        assert!(h.step(&mut d, Scope::Drawing, true));
        assert_eq!(d.loops.len(), 1, "the drawing edit is undone");
        assert_eq!(d.stock.w, w, "the stock change stays");
        assert!(h.step(&mut d, Scope::All, true));
        assert_eq!(d.stock.w, w - 10.0, "the all-scope step goes back through the stock change");
    }

    #[test]
    fn redo_puts_the_undone_edit_back() {
        let mut d = project_with_a_circle();
        let mut h = History::default();
        h.record(&d);
        d.loops.push(shapes::new_circle([50.0, 20.0], 5.0, 0));
        assert!(h.step(&mut d, Scope::All, true));
        assert_eq!(d.loops.len(), 1);
        assert!(h.can_redo(Scope::All));
        assert!(h.step(&mut d, Scope::All, false));
        assert_eq!(d.loops.len(), 2);
        assert!(!h.step(&mut d, Scope::All, false), "nothing left to redo");
    }

    #[test]
    fn an_edit_that_changed_nothing_leaves_no_step() {
        let mut d = project_with_a_circle();
        let mut h = History::default();
        h.record(&d);
        assert!(!h.step(&mut d, Scope::All, true));
        assert!(!h.can_undo(Scope::All));
    }

    #[test]
    fn steps_carry_their_names_to_redo_and_back() {
        let mut d = project_with_a_circle();
        let mut h = History::default();
        h.record(&d);
        shapes::translate(&mut d.loops[0], 5.0, 0.0);
        assert_eq!(h.next_label(&d, Scope::All, true).as_deref(), Some("Move circle"), "named while the step is still open");
        h.record_named(&d, "Mirror horizontally");
        shapes::translate(&mut d.loops[0], 0.0, 1.0);
        assert_eq!(h.undo_label(1, &d), "Mirror horizontally", "a command's own name wins");
        assert!(h.step(&mut d, Scope::All, true));
        assert_eq!(h.redo_label(0), "Mirror horizontally");
        assert_eq!(h.next_label(&d, Scope::All, true).as_deref(), Some("Move circle"));
        assert!(h.step(&mut d, Scope::All, false));
        assert_eq!(h.undo_label(1, &d), "Mirror horizontally");
        assert_eq!(h.undo[0].label.as_deref(), Some("Move circle"), "classified with its name");
    }

    #[test]
    fn only_the_last_sixty_steps_are_kept() {
        let mut d = project_with_a_circle();
        let mut h = History::default();
        for _ in 0..70 { h.record(&d); d.stock.w += 1.0; }
        assert_eq!(h.undo.len(), 60);
    }

    #[test]
    fn a_new_drawing_edit_forgets_the_redo_of_drawing_edits_but_keeps_project_redo() {
        let mut d = project_with_a_circle();
        let mut h = History::default();
        h.record(&d); d.stock.w += 5.0; // project edit
        assert!(h.step(&mut d, Scope::All, true)); // undone: a project redo exists
        h.record(&d); d.loops.push(shapes::new_circle([60.0, 20.0], 3.0, 0)); // a new drawing edit
        h.classify(&d);
        assert!(h.can_redo(Scope::All), "the stock redo survives a drawing edit");
        assert!(!h.can_redo(Scope::Drawing));
    }
}
