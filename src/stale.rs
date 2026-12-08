//! Which operations of a toolpath an edit has made out of date. The window keeps the last toolpath on screen while the new one is worked
//! out (so it does not blink off with every change); the operations listed here are drawn as "updating", the others are still exactly what
//! will be cut. Operations are named by their index in the project the toolpath was made from (`Move::op`).
use crate::model::{LoopData, ProjectData, Units};
use std::collections::BTreeSet;

/// What of a shape decides its toolpath (its name, eye and lock do not).
pub(crate) fn cut_part(l: &LoopData) -> CutPart<'_> { (l.c, &l.pts, l.rc, l.cr, l.el, l.pt, l.start) }

pub(crate) type CutPart<'a> = (u8, &'a Vec<i64>, Option<f64>, Option<f64>, Option<f64>, Option<f64>, Option<f64>);

/// The operations (indices into `made_from.ops`) whose cutting may differ in `now`. Everything, when what all operations share changed
/// (stock, job, machine); otherwise each operation whose [`crate::toolpath::OpKey`] or place in the order changed, and every one
/// that was removed. Built on the same [`crate::toolpath::op_key`] definition as the per-operation cache so "updating" marks and
/// recomputation cannot disagree.
pub fn stale_ops(made_from: &ProjectData, now: &ProjectData) -> BTreeSet<usize> {
    let all = || (0..made_from.ops.len()).collect();
    if made_from.stock != now.stock || made_from.job != now.job || made_from.machine != now.machine { return all(); }
    let made_exp = crate::expand::cutting(made_from);
    let now_exp = crate::expand::cutting(now);
    let (made_from, now) = (made_exp.as_ref(), now_exp.as_ref());
    let mut machine = now.machine_or_default().into_owned();
    crate::machines::normalize(&mut machine);
    let clamps_changed = made_from.clamps != now.clamps;
    let mut out = BTreeSet::new();
    for (k, o) in made_from.ops.iter().enumerate() {
        let Some((j, _)) = now.ops.iter().enumerate().find(|(_, x)| x.id == o.id) else { out.insert(k); continue };
        if j != k { out.insert(k); continue; }
        if clamps_changed && o.p.kind == crate::opkind::OpKind::VCarve {
            out.insert(k);
            continue;
        }
        let ka = crate::toolpath::op_key(made_from, &machine, k, Units::Metric);
        let kb = crate::toolpath::op_key(now, &machine, j, Units::Metric);
        if ka != kb { out.insert(k); }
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

    #[test]
    fn live_array_edits_mark_only_affected_operations_stale() {
        let mut a = d();
        let first = a.loops.iter().position(|l| l.uses_operation(a.ops[0].id)).unwrap();
        let g = crate::model::GridArray { cols: 2, rows: 1, sx: 5.0, sy: 5.0, ..Default::default() };
        crate::arrays::create(&mut a, &[first], g);
        assert!(stale_ops(&a, &a).is_empty());

        let mut b = a.clone();
        b.arrays[0].sx += 3.0;
        assert_eq!(stale_ops(&a, &b), [0].into(), "changing the live array spacing affects only op 0");

        let cache = crate::toolpath::Cache::new();
        let out_a = crate::toolpath::generate_cached(&a, Units::Metric, &cache, &crate::toolpath::Cancel::never()).unwrap();
        let out_b_cached = crate::toolpath::generate_cached(&b, Units::Metric, &cache, &crate::toolpath::Cancel::never()).unwrap();
        let out_b_fresh = crate::toolpath::generate(&b, Units::Metric).unwrap();
        assert_ne!(out_a.gcode(), out_b_cached.gcode());
        assert_eq!(out_b_cached.gcode(), out_b_fresh.gcode());
    }
}
