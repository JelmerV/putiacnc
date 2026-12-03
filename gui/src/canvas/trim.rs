//! The Trim and Extend tool.
use super::*;

pub(super) enum TrimHover { Trim(u64, putiacnc_core::trim::TrimPlan), Extend(u64, putiacnc_core::trim::ExtendPlan), Nothing }

/// What a click at `w` would trim or extend: the shape nearest the pointer (open ones only when extending).
pub(super) fn trim_hover(app: &App, w: [f64; 2], tol: f64) -> Option<TrimHover> {
    trim_hover_doc(&app.doc, app.canvas.shapes.trim_extend, w, tol)
}

fn trim_hover_doc(doc: &crate::app::Document, trim_extend: bool, w: [f64; 2], tol: f64) -> Option<TrimHover> {
    let loops = &doc.project.data.loops;
    let t = loops.iter().enumerate()
        .filter(|(_, l)| !shapes::is_point(l) && (!trim_extend || !l.closed()))
        // a hidden shape cannot be seen to be trimmed, and a locked one is not to be changed
        .filter(|(_, l)| !doc.project.data.shape_hidden(l) && !doc.loop_locked_ref(l))
        .map(|(i, l)| (i, l.id, shapes::dist_to_loop(l, w)))
        .filter(|(_, _, d)| *d <= tol)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(i, id, _)| (i, id))?;
    Some(if trim_extend {
        match putiacnc_core::trim::plan_extend(loops, t.0, w) { Some(p) => TrimHover::Extend(t.1, p), None => TrimHover::Nothing }
    } else {
        match putiacnc_core::trim::plan_trim(loops, t.0, w) { Some(p) => TrimHover::Trim(t.1, p), None => TrimHover::Nothing }
    })
}

/// After a trim, the pieces whose ends meet (the cut points of two shapes trimmed against each other)
/// become one path, closed when it comes round, and the result is selected, so what you see is what you get.
pub(super) fn join_after_trim(doc: &mut crate::app::Document, t: usize, n_before: usize) {
    let n = doc.project.data.loops.len();
    // the pieces made now: the one in the shape's place (if the shape is still there) and the appended ones
    let mut made: std::collections::BTreeSet<usize> = (n_before..n).collect();
    if n >= n_before { made.insert(t); }
    made.retain(|&i| i < n);
    let tol = 0.01;
    let loops = &doc.project.data.loops;
    let ends = |l: &putiacnc_core::model::LoopData| -> Vec<[f64; 2]> {
        if l.closed() || l.pts.len() < 4 || l.pt.is_some() { return Vec::new(); }
        let k = l.pts.len();
        vec![[l.pts[0] as f64 / shapes::S, l.pts[1] as f64 / shapes::S], [l.pts[k - 2] as f64 / shapes::S, l.pts[k - 1] as f64 / shapes::S]]
    };
    let mine: Vec<[f64; 2]> = made.iter().flat_map(|&i| ends(&loops[i])).collect();
    let mut scope = made.clone();
    for (j, l) in loops.iter().enumerate() {
        if made.contains(&j) { continue; }
        if ends(l).iter().any(|e| mine.iter().any(|m| (m[0] - e[0]).hypot(m[1] - e[1]) <= tol)) { scope.insert(j); }
    }
    let opts = putiacnc_core::cleanup::Options { join: true, duplicates: false, tiny: false, tol };
    let (res, removed, _) = putiacnc_core::cleanup::clean(&doc.project.data.loops, Some(&scope), opts);
    let remap = |i: usize| i - removed.iter().filter(|&&r| r < i).count();
    doc.sel = made.iter().filter(|i| !removed.contains(i)).filter_map(|&i| res.get(remap(i)).map(|l| l.id)).collect();
    if res != doc.project.data.loops {
        let gone: Vec<u64> = removed.iter().filter_map(|&i| doc.project.data.loops.get(i).map(|l| l.id)).collect();
        shapes::tabs_drop(&mut doc.project.data.ops, &gone);
        doc.project.data.loops = res;
    }
}

/// Applies a Trim or Extend click directly to `doc`; returns `true` when the document changed.
pub(super) fn trim_click(doc: &mut crate::app::Document, trim_extend: bool, w: [f64; 2], tol: f64) -> bool {
    let hover = trim_hover_doc(doc, trim_extend, w, tol);
    let id = match &hover { Some(TrimHover::Trim(id, _)) | Some(TrimHover::Extend(id, _)) => *id, _ => return false };
    let Some(t) = putiacnc_core::ids::positions(&doc.project.data, &std::collections::BTreeSet::from([id])).first().copied() else { return false };
    match hover {
        Some(TrimHover::Trim(_, plan)) => {
            let pieces = putiacnc_core::trim::trimmed_shapes(&doc.project.data.loops[t], &plan);
            doc.hist.record(&doc.project.data);
            let n_before = doc.project.data.loops.len();
            let mut it = pieces.into_iter();
            match it.next() {
                // the first piece takes the shape's place, so every other shape keeps its position
                Some(first) => { doc.project.data.loops[t] = first; doc.project.data.loops.extend(it); }
                None => {
                    let gone = doc.project.data.loops[t].id;
                    doc.project.data.loops.remove(t);
                    shapes::tabs_drop(&mut doc.project.data.ops, &[gone]);
                }
            }
            join_after_trim(doc, t, n_before);
            doc.mark_edited();
            true
        }
        Some(TrimHover::Extend(_, plan)) => {
            let r = putiacnc_core::trim::extended_shape(&doc.project.data.loops[t], &plan);
            doc.hist.record(&doc.project.data);
            doc.project.data.loops[t] = r;
            doc.sel.clear();
            doc.mark_edited();
            true
        }
        _ => false,
    }
}
