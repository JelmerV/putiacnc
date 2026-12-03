//! One edit per field of `ProjectData`, so the history's two parts stay exhaustive: a new field does not compile until it is
//! given a place here, and the drawing/rest fields make one undo step that restores them while the view fields (`act`,
//! `hidden_ops`, `sid`) make none and are left alone by undo and redo.
use putiacnc_core::backdrop::Backdrop;
use putiacnc_core::history::{self, History, Kind, Scope};
use putiacnc_core::model::*;
use putiacnc_core::shapes;

fn project() -> ProjectData {
    let mut d = shapes::blank_project().data;
    d.loops.clear();
    d.loops.push(shapes::new_circle([20.0, 20.0], 5.0, 0));
    d
}

type FieldEdit = (&'static str, Kind, fn(&mut ProjectData));

/// Every compared field of `ProjectData`, once, with an edit that changes only that field and the part it belongs to.
///
/// The `let ProjectData { .. } = d` below names every field, so this file stops compiling when a new one is added: place it
/// in `Drawing`, in `Rest`, or in `View` (a field that is not an undo step), and add its edit. That check is the point of
/// this test; the edits themselves only prove the split is what it says.
fn one_field_edits() -> Vec<FieldEdit> {
    let d = project();
    // Every field of ProjectData, named. The `_` ones are not compared by the history.
    let ProjectData {
        stock: _, job: _, machine: _, ops: _, tools: _, loops: _, groups: _, clamps: _, backdrop: _, relief: _, notes: _,
        act: _, oid: _, hidden_ops: _, layers: _, active_layer: _, arrays: _, sid: _,
    } = &d;

    vec![
        // Drawing
        ("loops", Kind::Drawing, |d| d.loops.push(shapes::new_circle([50.0, 20.0], 5.0, 0))),
        ("groups", Kind::Drawing, |d| d.groups.push(ShapeGroup { id: 1, name: "logo.svg".into(), locked: false, text: None })),
        ("layers", Kind::Drawing, |d| { d.add_layer("Cut"); }),
        ("active_layer", Kind::Drawing, |d| d.active_layer = 1),
        ("arrays", Kind::Drawing, |d| d.arrays.push(GridArray { id: 1, ..GridArray::default() })),
        ("backdrop", Kind::Drawing, |d| {
            d.backdrop = Some(Backdrop {
                name: "photo.png".into(), x: 0.0, y: 0.0, w: 100.0, aspect: 0.5, opacity: 0.4, visible: true, locked: false,
                img: std::sync::Arc::from(""),
            })
        }),
        ("relief", Kind::Drawing, |d| {
            d.relief = Some(Relief {
                name: "model.stl".into(), nx: 1, ny: 1, res: 1.0, zmax: 1.0, hm: std::sync::Arc::from(""), x: 0.0, y: 0.0, scale: 1.0, edge: false,
            })
        }),
        // Rest
        ("stock", Kind::Project, |d| d.stock.w += 10.0),
        ("job", Kind::Project, |d| d.job.safe += 1.0),
        ("machine", Kind::Project, |d| d.machine = Some(Machine::default())),
        ("ops", Kind::Project, |d| {
            let p = shapes::default_op_params(&d.tools[0].id);
            d.ops.push(Operation { id: 1, name: String::new(), p });
        }),
        ("tools", Kind::Project, |d| d.tools[0].dia += 1.0),
        ("clamps", Kind::Project, |d| d.clamps.push(Clamp { x: 0.0, y: 0.0, w: 10.0, h: 10.0, height: 20.0 })),
        ("notes", Kind::Project, |d| d.notes = "Use the 6 mm cutter".into()),
        ("oid", Kind::Project, |d| d.oid = 7),
    ]
}

type ViewEdit = (&'static str, fn(&mut ProjectData));

/// The view fields: changing one is not an undo step and undo leaves it as it is.
fn view_edits() -> Vec<ViewEdit> {
    // `sid` is the shape-id counter: it only ever grows, so undo never lowers it and it is not part of either scope.
    vec![("act", |d| d.act = 7), ("hidden_ops", |d| d.hidden_ops = vec![1]), ("sid", |d| d.sid += 1)]
}

#[test]
fn every_compared_field_is_one_undo_step_that_restores_its_part() {
    let covered: Vec<&str> = one_field_edits().iter().map(|(n, _, _)| *n).collect();
    assert_eq!(covered.len(), 15, "one edit per compared field: loops, groups, layers, active_layer, arrays, backdrop, relief, stock, job, machine, ops, tools, clamps, notes, oid");
    assert_eq!(view_edits().len(), 3, "and one per view field: act, hidden_ops, sid");

    for (name, kind, edit) in one_field_edits() {
        let mut d = project();
        let before = d.clone();
        let mut h = History::default();
        h.record(&d);
        edit(&mut d);
        assert_ne!(d, before, "{name}: the edit changes the project");
        let after = d.clone();
        h.classify(&d);
        assert_eq!(h.undo.len(), 1, "{name}: one undo step");
        assert_eq!(h.undo[0].kind, Some(kind), "{name}: the part it belongs to");
        assert_eq!(h.can_undo(Scope::Drawing), kind == Kind::Drawing, "{name}: the toolbar undoes drawing edits only");

        let s = if kind == Kind::Drawing { Scope::Drawing } else { Scope::All };
        assert!(h.step(&mut d, s, true), "{name}: undone");
        assert_eq!(d, before, "{name}: the drawing/rest field is put back");
        assert_eq!(h.redo[0].kind, Some(kind), "{name}: the redo entry carries the same part");
        assert!(h.step(&mut d, s, false), "{name}: redone");
        assert_eq!(d, after, "{name}: and forward again");
    }
}

#[test]
fn drawing_and_rest_fields_go_back_together_but_a_view_field_is_not_a_step() {
    for (name, edit) in view_edits() {
        let mut d = project();
        let mut h = History::default();
        h.record(&d);
        edit(&mut d);
        h.classify(&d);
        assert!(h.undo.is_empty(), "{name}: changing only a view field leaves no step");
        assert!(!h.can_undo(Scope::All) && !h.can_undo(Scope::Drawing), "{name}: nothing to undo");

        // A view change made next to a real one is not touched by that step's undo and redo.
        let mut d = project();
        let mut h = History::default();
        h.record(&d);
        edit(&mut d);
        d.loops.push(shapes::new_circle([60.0, 20.0], 3.0, 0));
        let view = (d.act, d.hidden_ops.clone(), d.sid);
        h.classify(&d);
        assert_eq!(h.undo.len(), 1, "{name}: only the drawing field is a step");
        assert!(h.step(&mut d, Scope::All, true));
        assert_eq!((d.act, d.hidden_ops.clone(), d.sid), view, "{name}: undo does not touch a view field");
        assert_eq!(d.loops.len(), 1, "{name}: the drawing change goes back");
        assert!(h.step(&mut d, Scope::All, false));
        assert_eq!((d.act, d.hidden_ops.clone(), d.sid), view, "{name}: redo does not touch it either");
        assert_eq!(d.loops.len(), 2);
    }
}

/// The parts are exhaustive and disjoint: `restore` for each `Kind` puts back exactly the fields of that part.
#[test]
fn restore_puts_back_exactly_the_fields_of_its_part() {
    let cur = project();
    let mut snap = cur.clone();
    for (_, _, edit) in one_field_edits() { edit(&mut snap); }
    for (_, edit) in view_edits() { edit(&mut snap); }
    for kind in [Kind::Drawing, Kind::Project, Kind::Both] {
        let mut want = cur.clone();
        for (_, part, edit) in one_field_edits() {
            if kind == Kind::Both || kind == part { edit(&mut want); }
        }
        // The view fields are never restored: they stay as `cur` has them. `sid` is not restored either, but it only ever
        // grows: restoring never lowers the shape-id counter.
        want.sid = want.sid.max(snap.sid);
        let mut got = cur.clone();
        history::restore(&mut got, snap.clone(), kind);
        assert_eq!(got, want, "{kind:?}");
    }

    // Undo never lowers the counter, even when the snapshot's is smaller.
    let mut got = cur.clone();
    got.sid = snap.sid + 3;
    history::restore(&mut got, snap.clone(), Kind::Both);
    assert_eq!(got.sid, snap.sid + 3, "restore never lowers the shape-id counter");
}