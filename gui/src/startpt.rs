//! The start marker: with one closed shape selected that a profile cuts, a round "S" marker sits on its outline where the cut begins.
//! Dragging it slides it along the outline (it cannot leave it) and sets the shape's start point; the toolpath is worked out again while
//! dragging, and the travel into the start and the first stretch of the cut are drawn emphasised so the new entry can be judged at once.
//! A double click puts the start back to automatic. Where the start is and how the toolpath uses it are decided in the core
//! (`LoopData::start`, `shapes::point_at_fraction`, `toolpath::apply_starts`).
use crate::app::{App, Mode, View};
use eframe::egui::{self, Color32, Pos2, Stroke};
use putiacnc_core::i18n::tr;
use putiacnc_core::shapes;

const PROFILES: [&str; 3] = ["outside", "inside", "online"];

/// The shape whose start marker is shown: the one selected shape, closed, unlocked, cut by a profile.
pub fn target(app: &App) -> Option<usize> {
    if app.canvas.mode != Mode::Select || app.doc.sel.len() != 1 || app.canvas.node_edit.is_some() || app.canvas.tab_edit.is_some() { return None; }
    let i = *app.doc.sel.iter().next()?;
    let d = &app.doc.project.data;
    let l = d.loops.get(i)?;
    if !l.closed() || l.pt.is_some() || app.loop_locked(i) || d.shape_hidden(l) { return None; }
    d.ops.iter().any(|o| l.uses_operation(o.id) && PROFILES.contains(&o.p.kind.as_str())).then_some(i)
}

/// Where the cut of shape `i` begins now: its start point, else the plunge of the toolpath nearest to its outline, put on the outline.
pub fn position(app: &App, i: usize) -> Option<[f64; 2]> {
    let d = &app.doc.project.data;
    let l = d.loops.get(i)?;
    if let Some(p) = l.start.and_then(|f| shapes::point_at_fraction(l, f)) { return Some(p); }
    let ops: Vec<usize> = d.ops.iter().enumerate().filter(|(_, o)| l.uses_operation(o.id) && PROFILES.contains(&o.p.kind.as_str())).map(|(k, _)| k).collect();
    let plunge = app.tp.state.output.as_ref().and_then(|out| {
        out.moves.iter().filter(|m| ops.contains(&m.op) && m.cut && m.from[2] > m.to[2] + 1e-6 && (m.to[0] - m.from[0]).hypot(m.to[1] - m.from[1]) < 1e-6)
            .map(|m| ([m.to[0], m.to[1]], shapes::dist_to_loop(l, [m.to[0], m.to[1]])))
            .min_by(|a, b| a.1.total_cmp(&b.1)).map(|(p, _)| p)
    });
    match plunge { Some(p) => shapes::fraction_at(l, p).map(|(_, q)| q), None => shapes::point_at_fraction(l, 0.0) }
}

/// The start marker under screen point `p`, if there is one there.
pub fn hit(app: &App, view: &View, p: Pos2) -> Option<usize> {
    let i = target(app)?;
    (view.w2s(position(app, i)?).distance(p) <= 10.0).then_some(i)
}

/// Slides the start of shape `i` to the point of its outline nearest to `w` (one undo step per drag). Returns `true` when changed.
pub fn drag_to(doc: &mut crate::app::Document, i: usize, w: [f64; 2]) -> bool {
    let Some((f, _)) = doc.project.data.loops.get(i).and_then(|l| shapes::fraction_at(l, w)) else { return false };
    if doc.project.data.loops[i].start.is_some_and(|s| (s - f).abs() < 1e-6) { return false; }
    doc.hist.record_once(&doc.project.data);
    doc.project.data.loops[i].start = Some(f);
    doc.mark_edited();
    true
}

/// Puts the start of shape `i` back to automatic. Returns `true` when changed.
pub fn reset(doc: &mut crate::app::Document, i: usize) -> bool {
    if doc.project.data.loops.get(i).is_none_or(|l| l.start.is_none()) { return false; }
    doc.hist.record(&doc.project.data);
    doc.project.data.loops[i].start = None;
    doc.mark_edited();
    true
}

/// The marker, and while it is dragged or hovered the travel into the start and the first stretch of the cut from it.
pub fn draw(painter: &egui::Painter, view: &View, app: &App, accent: Color32, hover: Option<Pos2>) {
    let Some(i) = target(app) else { return };
    let Some(p) = position(app, i) else { return };
    let s = view.w2s(p);
    let dragging = matches!(app.canvas.drag, crate::app::Drag::Start { .. });
    let hot = dragging || hover.is_some_and(|h| h.distance(s) <= 10.0);
    if hot { entry_preview(painter, view, app, i, p, accent); }
    let fill = if app.doc.project.data.loops[i].start.is_some() { accent } else { Color32::WHITE };
    let ink = if app.doc.project.data.loops[i].start.is_some() { Color32::WHITE } else { accent };
    painter.circle_filled(s, if hot { 9.0 } else { 7.5 }, fill);
    painter.circle_stroke(s, if hot { 9.0 } else { 7.5 }, Stroke::new(1.5_f32, accent));
    painter.text(s, egui::Align2::CENTER_CENTER, "S", egui::FontId::proportional(10.0), ink);
    if hot && !dragging {
        let tip = if app.doc.project.data.loops[i].start.is_some() { tr("Start point: drag along the outline to move it, double-click for automatic") } else { tr("Automatic start: drag along the outline to choose where the cut begins") };
        let g = painter.layout_no_wrap(tip.to_string(), egui::FontId::proportional(11.0), accent);
        let r = egui::Rect::from_min_size(s + egui::vec2(12.0, 10.0), g.size()).expand(3.0);
        painter.rect_filled(r, 3.0, painter.ctx().style().visuals.window_fill);
        painter.galley(s + egui::vec2(12.0, 10.0), g, accent);
    }
}

/// The rapid into the plunge nearest to the start, and the first cutting moves after it, from the toolpath worked out last.
fn entry_preview(painter: &egui::Painter, view: &View, app: &App, i: usize, p: [f64; 2], accent: Color32) {
    let Some(out) = app.tp.state.output.as_ref().filter(|_| !app.gen_stale()) else { return };
    let d = &app.doc.project.data;
    let l = &d.loops[i];
    let ops: Vec<usize> = d.ops.iter().enumerate().filter(|(_, o)| l.uses_operation(o.id) && PROFILES.contains(&o.p.kind.as_str())).map(|(k, _)| k).collect();
    let Some(k) = out.moves.iter().enumerate()
        .filter(|(_, m)| ops.contains(&m.op) && m.cut && m.from[2] > m.to[2] + 1e-6 && (m.to[0] - m.from[0]).hypot(m.to[1] - m.from[1]) < 1e-6)
        .min_by(|a, b| (a.1.to[0] - p[0]).hypot(a.1.to[1] - p[1]).total_cmp(&(b.1.to[0] - p[0]).hypot(b.1.to[1] - p[1]))).map(|(k, _)| k) else { return };
    let w2s = |q: [f64; 3]| view.w2s([q[0], q[1]]);
    // the travel: the rapids just before the plunge
    let mut j = k;
    let mut travel = Vec::new();
    while j > 0 && !out.moves[j - 1].cut { j -= 1; travel.push(&out.moves[j]); }
    for m in travel { painter.extend(egui::Shape::dashed_line(&[w2s(m.from), w2s(m.to)], Stroke::new(2.0_f32, accent.gamma_multiply(0.8)), 6.0, 4.0)); }
    // the first 25 mm of cutting at that depth, thick, ending in an arrow
    let mut left = 25.0;
    let mut last = None;
    for m in out.moves[k + 1..].iter().take_while(|m| m.cut) {
        let len = (m.to[0] - m.from[0]).hypot(m.to[1] - m.from[1]);
        if len < 1e-9 { continue; }
        painter.line_segment([w2s(m.from), w2s(m.to)], Stroke::new(4.0_f32, accent));
        last = Some((w2s(m.from), w2s(m.to)));
        left -= len;
        if left <= 0.0 { break; }
    }
    if let Some((a, b)) = last {
        let dir = (b - a).normalized();
        let n = egui::vec2(-dir.y, dir.x);
        painter.add(egui::Shape::convex_polygon(vec![b + dir * 8.0, b + n * 5.0, b - n * 5.0], accent, Stroke::NONE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut a = App::new(None);
        a.doc.project = putiacnc_core::load_project(include_str!("../../tests/data/outside_holes.project.json")).unwrap();
        a.doc.sel = [0].into_iter().collect();
        a
    }

    #[test]
    fn the_marker_belongs_to_one_selected_profile_shape_and_slides_along_it() {
        let mut a = app();
        assert_eq!(target(&a), Some(0));
        a.doc.sel = [0, 1].into_iter().collect();
        assert_eq!(target(&a), None, "two shapes: no marker");
        a.doc.sel = [0].into_iter().collect();
        let b = shapes::bbox(&a.doc.project.data.loops[0]).unwrap();
        // drag to a point beside the middle of the bottom edge: the start lands on the edge
        let n = a.doc.hist.undo.len();
        drag_to(&mut a.doc, 0, [(b[0] + b[2]) / 2.0, b[1] - 5.0]);
        drag_to(&mut a.doc, 0, [(b[0] + b[2]) / 2.0 + 1.0, b[1] - 5.0]);
        let p = position(&a, 0).unwrap();
        assert!((p[1] - b[1]).abs() < 1e-6 && (p[0] - ((b[0] + b[2]) / 2.0 + 1.0)).abs() < 1e-6, "{p:?}");
        assert_eq!(a.doc.hist.undo.len(), n + 1, "one drag is one undo step");
        a.doc.hist.open = false;
        a.doc.hist.classify(&a.doc.project.data);
        assert!(a.doc.hist.undo_label(n, &a.doc.project.data).starts_with("Move start point of"));
        reset(&mut a.doc, 0);
        assert!(a.doc.project.data.loops[0].start.is_none());
        a.do_undo();
        assert!(a.doc.project.data.loops[0].start.is_some(), "undo brings the start back");
    }

    #[test]
    fn a_locked_shape_or_a_pocket_has_no_marker() {
        let mut a = app();
        a.doc.project.data.loops[0].lock = true;
        assert_eq!(target(&a), None);
        a.doc.project.data.loops[0].lock = false;
        a.doc.project.data.ops[0].p.kind = "pocket".into();
        assert_eq!(target(&a), None);
    }
}
