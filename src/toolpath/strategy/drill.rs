//! Drill operation: nearest-first hole ordering and peck drilling.
use crate::clip::Path;
use crate::i18n::tr_f;
use crate::model::*;
use super::super::emit::Em;

pub(in crate::toolpath) fn prepare_drill(
    mine: &[&LoopData], open: &[Path], dia: f64, start: [f64; 2], pre: &str, notes: &mut Vec<String>,
) -> Vec<[f64; 2]> {
    let mut holes: Vec<[f64; 2]> = Vec::new();
    let (mut wide, mut odd) = (0, 0);
    for l in mine.iter().filter(|l| l.closed() && l.pts.len() / 2 > 2) {
        let Some(b) = crate::shapes::bbox(l) else { continue };
        holes.push([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
        if (b[2] - b[0]).max(b[3] - b[1]) > dia * 1.1 + 1e-6 { wide += 1; }
        if !crate::shapes::is_circle(l) && !crate::shapes::is_point(l) { odd += 1; }
    }
    if wide > 0 { notes.push(tr_f("{pre}{n} hole(s) are wider than the tool, so they will come out the tool's size (use Pocket or Profile inside to cut them to size).", &[("pre", &pre), ("n", &wide)])); }
    if odd > 0 { notes.push(tr_f("{pre}{n} shape(s) are not circles; drilled at their centre.", &[("pre", &pre), ("n", &odd)])); }
    if !open.is_empty() { notes.push(tr_f("{pre}{n} open path(s) skipped.", &[("pre", &pre), ("n", &open.len())])); }
    // visit the holes in a short order: always the nearest one next, starting from where the tool is
    let mut from = start;
    let mut left = std::mem::take(&mut holes);
    while !left.is_empty() {
        let k = (0..left.len()).min_by(|&a, &b| {
            let (da, db) = ((left[a][0] - from[0]).hypot(left[a][1] - from[1]), (left[b][0] - from[0]).hypot(left[b][1] - from[1]));
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        }).unwrap();
        from = left.remove(k);
        holes.push(from);
    }
    holes
}

pub(in crate::toolpath) fn emit_drill(e: &mut Em, data: &ProjectData, holes: &[[f64; 2]], zs: &[f64], z0: f64, sz: f64, plunge: f64) {
    let hop = data.job.safe.min(1.0);
    for (idx, h) in holes.iter().enumerate() {
        e.pn = 0;
        e.rapid(None, None, Some(if idx > 0 { z0 + hop } else { sz }));
        e.rapid(Some(h[0]), Some(h[1]), None);
        e.rapid(None, None, Some(z0 + 1.0));
        for (i, &z) in zs.iter().enumerate() {
            e.pn = i + 1;
            e.feed(None, None, Some(z0 + z), plunge);
            if i + 1 < zs.len() {
                // peck: out of the hole to clear the chips, then back down to just above the bottom
                e.rapid(None, None, Some(z0 + 1.0));
                e.rapid(None, None, Some(z0 + z + 0.3));
            }
        }
        e.rapid(None, None, Some(z0 + hop));
    }
    e.rapid(None, None, Some(sz));
}
