//! Which operations of a toolpath an edit has made out of date. The window keeps the last toolpath on screen while the new one is worked
//! out (so it does not blink off with every change); the operations listed here are drawn as "updating", the others are still exactly what
//! will be cut. Operations are named by their index in the project the toolpath was made from (`Move::op`).
use crate::model::{LoopData, ProjectData};
use std::collections::BTreeSet;

/// What of a shape decides its toolpath (its name, eye and lock do not).
fn cut_part(l: &LoopData) -> CutPart<'_> { (l.c, &l.pts, l.rc, l.cr, l.el, l.pt, l.start) }

type CutPart<'a> = (u8, &'a Vec<i64>, Option<f64>, Option<f64>, Option<f64>, Option<f64>, Option<f64>);
/// The shapes an operation cuts, as far as their toolpath goes.
fn shapes_of(d: &ProjectData, op: i64) -> Vec<CutPart<'_>> { d.loops.iter().filter(|l| l.uses_operation(op)).map(cut_part).collect() }

/// The operations (indices into `made_from.ops`) whose cutting may differ in `now`. Everything, when what all operations share changed
/// (stock, job, machine, 3D model); otherwise each operation whose settings, cutters, place in the order or shapes changed, and every one
/// that was removed.
pub fn stale_ops(made_from: &ProjectData, now: &ProjectData) -> BTreeSet<usize> {
    let all = || (0..made_from.ops.len()).collect();
    if made_from.stock != now.stock || made_from.job != now.job || made_from.machine != now.machine || made_from.relief != now.relief { return all(); }
    let mut out = BTreeSet::new();
    for (k, o) in made_from.ops.iter().enumerate() {
        let Some((j, n)) = now.ops.iter().enumerate().find(|(_, x)| x.id == o.id) else { out.insert(k); continue };
        // the preset link is only a name: it changes nothing that is cut
        let same_settings = { let (mut a, mut b) = (n.p.clone(), o.p.clone()); a.preset = None; b.preset = None; a == b };
        if j != k || !same_settings { out.insert(k); continue; }
        let tools = |d: &ProjectData| -> Vec<crate::model::Tool> { d.tools.iter().filter(|t| t.id == o.p.tool || o.p.tool2.as_ref() == Some(&t.id) || o.p.rest.as_ref() == Some(&t.id)).cloned().collect() };
        if tools(made_from) != tools(now) { out.insert(k); continue; }
        if made_from.loops != now.loops && shapes_of(made_from, o.id) != shapes_of(now, o.id) { out.insert(k); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes;

    fn d() -> ProjectData { crate::load_project(include_str!("../tests/data/two_ops_toolchange.project.json")).unwrap().data }

    #[test]
    fn only_the_operations_an_edit_touches_are_out_of_date() {
        let a = d();
        assert!(stale_ops(&a, &a).is_empty());
        let mut b = a.clone();
        b.ops[1].p.depth += 1.0;
        assert_eq!(stale_ops(&a, &b), [1].into());
        let mut b = a.clone();
        let first = b.loops.iter().position(|l| l.uses_operation(a.ops[0].id)).unwrap();
        shapes::translate(&mut b.loops[first], 3.0, 0.0);
        assert_eq!(stale_ops(&a, &b), [0].into(), "the shape of the first operation moved");
        let mut b = a.clone();
        b.loops[first].name = "Pocket outline".into();
        b.loops[first].lock = true;
        assert!(stale_ops(&a, &b).is_empty(), "a name or a lock does not change what is cut");
        let mut b = a.clone();
        b.loops[first].start = Some(0.5);
        assert_eq!(stale_ops(&a, &b), [0].into());
        let mut b = a.clone();
        b.stock.t += 1.0;
        assert_eq!(stale_ops(&a, &b), [0, 1].into(), "the stock is everyone's");
        let mut b = a.clone();
        b.ops.swap(0, 1);
        assert_eq!(stale_ops(&a, &b), [0, 1].into(), "the order changed");
        let mut b = a.clone();
        b.ops.remove(1);
        assert_eq!(stale_ops(&a, &b), [1].into(), "a removed operation's path goes");
        let mut b = a.clone();
        let t = b.ops[0].p.tool.clone();
        b.tools.iter_mut().find(|x| x.id == t).unwrap().dia += 1.0;
        assert!(stale_ops(&a, &b).contains(&0));
    }
}
