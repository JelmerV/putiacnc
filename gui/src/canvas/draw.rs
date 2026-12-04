//! Helpers for the drawing tools: shapes from a drag, snapping the end point, move targets.
use super::*;

/// The polygon or star dragged out from its centre: the first corner follows the pointer, Shift points it straight up.
pub(super) fn poly_from_drag(app: &App, centre: [f64; 2], to: [f64; 2], shift: bool, op: i64) -> Option<putiacnc_core::model::LoopData> {
    let (dx, dy) = (to[0] - centre[0], to[1] - centre[1]);
    let r = (dx * dx + dy * dy).sqrt();
    let angle = if shift { std::f64::consts::FRAC_PI_2 } else { dy.atan2(dx) };
    let inner = if app.canvas.shapes.poly_star { Some(app.canvas.shapes.poly_inner / 100.0) } else { None };
    shapes::new_polygon(centre, r, angle, app.canvas.shapes.poly_sides.round() as usize, inner, op)
}

/// The ring of drill points dragged out from its centre (first hole at the pointer, Shift = straight up).
pub(super) fn ring_from_drag(app: &App, centre: [f64; 2], to: [f64; 2], shift: bool, op: i64) -> Vec<putiacnc_core::model::LoopData> {
    if app.canvas.shapes.point_grid { return shapes::point_grid(centre, to, app.canvas.shapes.grid_cols.round() as usize, app.canvas.shapes.grid_rows.round() as usize, op); }
    let (dx, dy) = (to[0] - centre[0], to[1] - centre[1]);
    let r = (dx * dx + dy * dy).sqrt();
    let angle = if shift { std::f64::consts::FRAC_PI_2 } else { dy.atan2(dx) };
    shapes::bolt_circle(centre, r, angle, app.canvas.shapes.point_count.round() as usize, app.canvas.shapes.point_sweep, op)
}

/// Matching corners for both the live preview and the committed shape.
pub(super) fn draw_corners(app: &App, a: [f64; 2], b: [f64; 2], shift: bool, alt: bool) -> ([f64; 2], [f64; 2]) {
    shapes::drag_corners(a, b, shift && matches!(app.canvas.mode, Mode::Rect | Mode::Ellipse), alt && matches!(app.canvas.mode, Mode::Rect | Mode::Ellipse) && !(app.canvas.mode == Mode::Ellipse && app.canvas.shapes.circle_mode))
}

/// The modifier keys while something is dragged on the canvas: Shift constrains (a straight line, 15° turns),
/// Alt or Ctrl (Cmd on a Mac) suspends snapping to the grid, to other shapes and to the alignment guides.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct DragKeys { pub constrain: bool, pub free: bool }

impl DragKeys {
    pub(super) fn of(m: Modifiers) -> Self { DragKeys { constrain: m.shift, free: m.alt || m.command } }
}

/// A dragged point: free with Alt or Ctrl held, otherwise snapped like any other point.
pub(super) fn drag_snap(app: &App, p: [f64; 2], keys: DragKeys) -> [f64; 2] { if keys.free { p } else { app.snap(p) } }

/// Options of the active drawing tool, in a second bar under the palette so the palette itself stays compact.
/// Where the selection's lower-left corner goes while it is dragged: the key points of its box
/// (corners, edge middles, centre) jump to a nearby snap point, otherwise the corner follows the grid.
/// Shift constrains it to the horizontal, the vertical or a 45° diagonal through where it was picked up; Alt or Ctrl (Cmd) moves it freely,
/// with no grid, object snap or alignment guides.
pub(super) fn move_target(app: &App, start: [f64; 2], anchor: [f64; 2], applied: [f64; 2], cur: [f64; 2], keys: DragKeys) -> [f64; 2] {
    let delta = [cur[0] - start[0], cur[1] - start[1]];
    if keys.free || keys.constrain { app.canvas.snap_hit.set(None); }
    if keys.constrain {
        let (delta, axis) = putiacnc_core::alignment::constrain(delta);
        let mut target = [anchor[0] + delta[0], anchor[1] + delta[1]];
        if keys.free { return target; }
        use putiacnc_core::alignment::DragAxis;
        // only the coordinate that moves follows the grid and the alignment guides: the other stays where the drag started
        let g = app.grid_snap(target);
        match axis {
            DragAxis::Horizontal => target[0] = g[0],
            DragAxis::Vertical => target[1] = g[1],
            DragAxis::Diagonal => { let m = g[0] - target[0]; target = [g[0], target[1] + m]; }
            DragAxis::AntiDiagonal => { let m = g[0] - target[0]; target = [g[0], target[1] - m]; }
        }
        if app.canvas.snap.osnap_on && app.ui.prefs.alignment_guides.unwrap_or(true) && matches!(axis, DragAxis::Horizontal | DragAxis::Vertical) {
            if let Some(mut b) = shapes::bbox_many(app.doc.data().loops.iter().filter(|l| app.doc.selection().contains(&l.id))) {
                let offset = [target[0] - anchor[0] - applied[0], target[1] - anchor[1] - applied[1]];
                for a in 0..2 { b[a] += offset[a]; b[a + 2] += offset[a]; }
                let c = putiacnc_core::alignment::correction(b, &alignment_boxes(app), app.canvas.snap.tol_mm);
                let a = if axis == DragAxis::Horizontal { 0 } else { 1 };
                target[a] += c[a];
            }
        }
        return target;
    }
    if keys.free { return [anchor[0] + delta[0], anchor[1] + delta[1]]; }
    let mut best: Option<([f64; 2], f64, crate::osnap::Hit)> = None;
    if app.canvas.snap.osnap_on {
        if let Some(b) = shapes::bbox_many(app.doc.data().loops.iter().filter(|l| app.doc.selection().contains(&l.id))) {
            // the box is already at `applied`; this is where it would be with the full drag
            let (ox, oy) = (delta[0] - applied[0], delta[1] - applied[1]);
            let (mx, my) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            for q in [[b[0], b[1]], [mx, b[1]], [b[2], b[1]], [b[0], my], [mx, my], [b[2], my], [b[0], b[3]], [mx, b[3]], [b[2], b[3]]] {
                let q = [q[0] + ox, q[1] + oy];
                if let Some(h) = app.object_snap(q) {
                    let c = [h.p[0] - q[0], h.p[1] - q[1]];
                    let d = c[0].hypot(c[1]);
                    if best.is_none_or(|(_, bd, _)| d < bd) { best = Some((c, d, h)); }
                }
            }
        }
    }
    app.canvas.snap_hit.set(best.map(|b| b.2));
    match best {
        Some((c, _, _)) => [anchor[0] + delta[0] + c[0], anchor[1] + delta[1] + c[1]],
        None => {
            let mut target=app.grid_snap([anchor[0]+delta[0],anchor[1]+delta[1]]);
            if app.canvas.snap.osnap_on && app.ui.prefs.alignment_guides.unwrap_or(true) {
                if let Some(mut b)=shapes::bbox_many(app.doc.data().loops.iter().filter(|l|app.doc.selection().contains(&l.id))) {
                    let offset=[target[0]-anchor[0]-applied[0],target[1]-anchor[1]-applied[1]];
                    for axis in 0..2 { b[axis]+=offset[axis];b[axis+2]+=offset[axis]; }
                    let c=putiacnc_core::alignment::correction(b,&alignment_boxes(app),app.canvas.snap.tol_mm);
                    target[0]+=c[0];target[1]+=c[1];
                }
            }
            target
        },
    }
}

pub(super) fn alignment_boxes(app:&App)->Vec<[f64;4]>{
    app.doc.data().loops.iter().filter(|l|!app.doc.selection().contains(&l.id)&&!app.doc.data().shape_hidden(l)).filter_map(shapes::bbox).collect()
}
pub(super) fn paint_alignment(ui:&Ui,app:&App,painter:&egui::Painter,view:&View){
    if !matches!(app.canvas.drag,Drag::Move{..}) || !app.ui.prefs.alignment_guides.unwrap_or(true){return;}
    let Some(b)=shapes::bbox_many(app.doc.data().loops.iter().filter(|l|app.doc.selection().contains(&l.id)))else{return};
    let col=app.ui.theme.shape_selected();
    for g in putiacnc_core::alignment::guides(b,&alignment_boxes(app),0.01){
        let a=view.w2s(g.from);let b=view.w2s(g.to);
        egui::Shape::dashed_line(&[a,b],Stroke::new(1.0_f32,col),5.0,4.0).into_iter().for_each(|s|{painter.add(s);});
        if g.gap {let distance=(g.to[0]-g.from[0]).hypot(g.to[1]-g.from[1]);let text=crate::widgets::fmt_len(ui,distance);let galley=painter.layout_no_wrap(text,egui::FontId::proportional(11.0),col);let at=a.lerp(b,0.5)-galley.size()/2.0;painter.rect_filled(Rect::from_min_size(at-Vec2::splat(2.0),galley.size()+Vec2::splat(4.0)),2.0,app.ui.theme.view());painter.galley(at,galley,col);}
    }
}

#[cfg(test)]mod guide_tests{
 use super::*;
 #[test]fn movement_displays_gaps_only_during_the_drag(){
  let ctx=egui::Context::default();let mut app=App::new(None);app.edit(None,|d|d.loops=vec![shapes::new_rect([0.0,0.0],[10.0,10.0],0.0,0),shapes::new_rect([30.0,0.0],[40.0,10.0],0.0,0)]);let first=app.doc.data().loops[0].id;app.doc.sel_mut().insert(first);
  let view=View{scale:2.0,offset:Vec2::new(10.0,100.0),origin:Pos2::ZERO};
  for moving in [true,false]{app.canvas.drag=if moving{Drag::Move{start:[0.0;2],anchor:[0.0;2],applied:[0.0;2]}}else{Drag::None};
   let out=ctx.run(Default::default(),|ctx|{egui::CentralPanel::default().show(ctx,|ui|paint_alignment(ui,&app,ui.painter(),&view));});
   let gap=out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="20 mm"));assert_eq!(gap,moving);
  }
 }
}
